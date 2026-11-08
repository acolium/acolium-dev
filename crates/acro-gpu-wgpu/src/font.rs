use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::{Arc, Mutex};

use ab_glyph::{Font, FontArc, FontRef, FontVec, GlyphId, PxScale, ScaleFont};
use acro_geometry::Size;
use acro_layout::{LetterSpacingRequest, TextMeasurer};
use acro_text::{
    FontFaceId, ShapedGlyph, ShapedRun, ShapedText, TextDirection, TextRange,
    apply_shaped_letter_spacing,
};
use harfrust::{Buffer, ClusterLevel, Direction, Feature, ShapeOptions, ShaperFont, Tag};

const MAX_SHAPING_CACHE_BYTES: usize = 4 * 1024 * 1024;
const MAX_SHAPING_CACHE_RUNS: usize = 4_096;
const MAX_CACHED_SOURCE_BYTES: usize = 64 * 1024;
const MAX_FALLBACK_FACES: usize = 8;
const MAX_FALLBACK_FONT_BYTES: usize = 32 * 1024 * 1024;
const MAX_FALLBACK_FACE_SCANS: usize = 512;
const FIRST_FALLBACK_FACE_ID: u32 = 5;

#[derive(Clone, Copy)]
struct FontShapeRequest {
    font_size: f32,
    font_weight: u16,
    italic: bool,
    direction: TextDirection,
    letter_spacing: f32,
    disable_optional_ligatures: bool,
}

#[derive(Clone)]
pub struct SystemFont {
    regular: Arc<FontFace>,
    bold: Arc<FontFace>,
    italic: Arc<FontFace>,
    bold_italic: Arc<FontFace>,
    database: Arc<fontdb::Database>,
    fallback_faces: Arc<Mutex<FallbackFontCache>>,
    shaping_cache: Arc<Mutex<ShapingCache>>,
}

#[derive(Clone)]
pub(super) struct FontFace {
    pub id: FontFaceId,
    pub raster: FontArc,
    face_index: u32,
    database_id: fontdb::ID,
}

struct FontData(FontArc);

impl AsRef<[u8]> for FontData {
    fn as_ref(&self) -> &[u8] {
        self.0.font_data()
    }
}

#[derive(Default)]
struct FallbackFontCache {
    faces: Vec<FallbackFontEntry>,
    // A failed coverage probe may be retried for text without its missing character.
    // At most MAX_FALLBACK_FACE_SCANS distinct face IDs are retained here.
    tested_face_status: HashMap<fontdb::ID, FallbackProbe>,
    retained_bytes: usize,
}

struct FallbackFontEntry {
    database_id: fontdb::ID,
    face: Option<Arc<FontFace>>,
}

#[derive(Clone, Copy)]
enum FallbackProbe {
    /// The candidate cannot shape text containing this character.
    MissingCharacter(char),
    /// The candidate was selected, could not be loaded, or exceeded the retention budget.
    Done,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShapingCacheStats {
    pub hit_count: usize,
    pub miss_count: usize,
    pub cached_run_count: usize,
    pub retained_bytes: usize,
    pub fallback_face_count: usize,
    pub fallback_retained_bytes: usize,
}

#[derive(Debug)]
pub enum FontError {
    NoSansSerifFace,
    InvalidFontData,
}

impl std::fmt::Display for FontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSansSerifFace => f.write_str("no system sans-serif font was found"),
            Self::InvalidFontData => f.write_str("the selected system font is invalid"),
        }
    }
}

impl std::error::Error for FontError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ShapingCacheKey {
    text_hash: u64,
    font_size: u32,
    font_face: FontFaceId,
    direction: TextDirection,
    letter_spacing_bits: u32,
    disable_optional_ligatures: bool,
}

struct ShapingCacheEntry {
    text: Arc<str>,
    shaped: Arc<ShapedText>,
    retained_bytes: usize,
}

#[derive(Default)]
struct ShapingCache {
    entries: HashMap<ShapingCacheKey, Vec<ShapingCacheEntry>>,
    insertion_order: VecDeque<(ShapingCacheKey, Arc<str>)>,
    stats: ShapingCacheStats,
}

impl ShapingCache {
    fn get(&mut self, key: ShapingCacheKey, text: &str) -> Option<Arc<ShapedText>> {
        let result = self
            .entries
            .get(&key)
            .and_then(|entries| entries.iter().find(|entry| entry.text.as_ref() == text))
            .map(|entry| Arc::clone(&entry.shaped));
        if result.is_some() {
            self.stats.hit_count = self.stats.hit_count.saturating_add(1);
        } else {
            self.stats.miss_count = self.stats.miss_count.saturating_add(1);
        }
        result
    }

    fn insert(&mut self, key: ShapingCacheKey, text: &str, shaped: Arc<ShapedText>) {
        if text.len() > MAX_CACHED_SOURCE_BYTES {
            return;
        }
        if self
            .entries
            .get(&key)
            .is_some_and(|entries| entries.iter().any(|entry| entry.text.as_ref() == text))
        {
            return;
        }
        let retained_bytes = text.len().saturating_add(
            shaped_glyph_count(&shaped).saturating_mul(std::mem::size_of::<ShapedGlyph>()),
        );
        if retained_bytes > MAX_SHAPING_CACHE_BYTES {
            return;
        }

        while self.stats.cached_run_count >= MAX_SHAPING_CACHE_RUNS
            || self.stats.retained_bytes.saturating_add(retained_bytes) > MAX_SHAPING_CACHE_BYTES
        {
            if !self.evict_oldest() {
                return;
            }
        }

        let text: Arc<str> = Arc::from(text);
        self.entries
            .entry(key)
            .or_default()
            .push(ShapingCacheEntry {
                text: Arc::clone(&text),
                shaped,
                retained_bytes,
            });
        self.insertion_order.push_back((key, text));
        self.stats.cached_run_count = self.stats.cached_run_count.saturating_add(1);
        self.stats.retained_bytes = self.stats.retained_bytes.saturating_add(retained_bytes);
    }

    fn evict_oldest(&mut self) -> bool {
        while let Some((key, text)) = self.insertion_order.pop_front() {
            let mut removed_entry = false;
            let mut removed_bytes = 0;
            let mut remove_key = false;
            if let Some(entries) = self.entries.get_mut(&key) {
                if let Some(index) = entries
                    .iter()
                    .position(|entry| Arc::ptr_eq(&entry.text, &text))
                {
                    removed_entry = true;
                    removed_bytes = entries.swap_remove(index).retained_bytes;
                }
                remove_key = entries.is_empty();
            }
            if remove_key {
                self.entries.remove(&key);
            }
            if removed_entry {
                self.stats.cached_run_count -= 1;
                self.stats.retained_bytes -= removed_bytes;
                return true;
            }
        }
        false
    }
}

fn shaped_glyph_count(shaped: &ShapedText) -> usize {
    shaped.runs.iter().map(|run| run.glyphs.len()).sum()
}

impl SystemFont {
    pub fn load_default() -> Result<Self, FontError> {
        let mut database = fontdb::Database::new();
        database.load_system_fonts();
        let regular = Arc::new(load_face(
            &database,
            fontdb::Weight::NORMAL,
            fontdb::Style::Normal,
            1,
        )?);
        let bold = Arc::new(load_face(
            &database,
            fontdb::Weight::BOLD,
            fontdb::Style::Normal,
            2,
        )?);
        let italic = Arc::new(load_face(
            &database,
            fontdb::Weight::NORMAL,
            fontdb::Style::Italic,
            3,
        )?);
        let bold_italic = Arc::new(load_face(
            &database,
            fontdb::Weight::BOLD,
            fontdb::Style::Italic,
            4,
        )?);
        Ok(Self {
            regular,
            bold,
            italic,
            bold_italic,
            database: Arc::new(database),
            fallback_faces: Arc::new(Mutex::new(FallbackFontCache::default())),
            shaping_cache: Arc::new(Mutex::new(ShapingCache::default())),
        })
    }

    pub(super) fn font_for(&self, font_weight: u16, italic: bool) -> &FontFace {
        match (font_weight >= 600, italic) {
            (false, false) => &self.regular,
            (true, false) => &self.bold,
            (false, true) => &self.italic,
            (true, true) => &self.bold_italic,
        }
    }

    pub(super) fn visit_unshaped_glyphs<E>(
        &self,
        text: &str,
        font_size: f32,
        font_weight: u16,
        italic: bool,
        mut visit: impl FnMut(usize, &FontFace, Option<GlyphId>, f32) -> Result<(), E>,
    ) -> Result<f32, E> {
        if !font_size.is_finite() || font_size <= 0.0 {
            return Ok(0.0);
        }
        let font = self.font_for(font_weight, italic);
        let scale = font.raster.as_scaled(PxScale::from(font_size));
        let mut advance = 0.0;
        let mut previous = None;
        for (byte_offset, character) in text.char_indices() {
            if character == '\t' {
                previous = None;
                visit(byte_offset, font, None, advance)?;
                continue;
            }
            let glyph = font.raster.glyph_id(character);
            if let Some(previous) = previous {
                advance += scale.kern(previous, glyph);
            }
            visit(byte_offset, font, Some(glyph), advance)?;
            advance += scale.h_advance(glyph);
            previous = Some(glyph);
        }
        Ok(advance)
    }

    pub(super) fn font_by_id(&self, id: FontFaceId) -> Option<Arc<FontFace>> {
        if let Some(face) = [&self.regular, &self.bold, &self.italic, &self.bold_italic]
            .into_iter()
            .find(|face| face.id == id)
        {
            return Some(Arc::clone(face));
        }
        let index = usize::try_from(id.get().checked_sub(FIRST_FALLBACK_FACE_ID)?).ok()?;
        let mut cache = self
            .fallback_faces
            .lock()
            .expect("fallback font cache mutex poisoned");
        self.fallback_face_at(&mut cache, index, None)
    }

    pub fn shaping_cache_stats(&self) -> ShapingCacheStats {
        let mut stats = self
            .shaping_cache
            .lock()
            .expect("font shaping cache mutex poisoned")
            .stats;
        let fallback = self
            .fallback_faces
            .lock()
            .expect("fallback font cache mutex poisoned");
        stats.fallback_face_count = fallback
            .faces
            .iter()
            .filter(|entry| entry.face.is_some())
            .count();
        stats.fallback_retained_bytes = fallback.retained_bytes;
        stats
    }

    pub fn trim_memory(&self) {
        *self
            .shaping_cache
            .lock()
            .expect("font shaping cache mutex poisoned") = ShapingCache::default();
        let mut fallback = self
            .fallback_faces
            .lock()
            .expect("fallback font cache mutex poisoned");
        for entry in &mut fallback.faces {
            entry.face = None;
        }
        fallback.retained_bytes = 0;
    }

    fn shape_text(&self, text: &str, options: FontShapeRequest) -> Option<Arc<ShapedText>> {
        let font_size = if options.font_size.is_finite() {
            options.font_size.max(0.0)
        } else {
            0.0
        };
        let face = self.font_for(options.font_weight, options.italic);
        let key = shaping_cache_key(
            text,
            font_size,
            face.id,
            options.direction,
            options.letter_spacing,
            options.disable_optional_ligatures,
        );
        if let Some(shaped) = self
            .shaping_cache
            .lock()
            .expect("font shaping cache mutex poisoned")
            .get(key, text)
        {
            return Some(shaped);
        }

        let primary = shape_with_face(
            face,
            text,
            font_size,
            options.direction,
            options.disable_optional_ligatures,
        )?;
        let mut shaped = if primary
            .runs
            .iter()
            .flat_map(|run| &run.glyphs)
            .any(|glyph| glyph.glyph_id == 0)
        {
            Arc::new(self.shape_with_fallback(text, options, primary)?)
        } else {
            Arc::new(primary)
        };
        if options.letter_spacing != 0.0
            && !apply_shaped_letter_spacing(
                Arc::make_mut(&mut shaped),
                text,
                options.letter_spacing,
            )
        {
            return None;
        }
        self.shaping_cache
            .lock()
            .expect("font shaping cache mutex poisoned")
            .insert(key, text, Arc::clone(&shaped));
        Some(shaped)
    }

    fn shape_with_fallback(
        &self,
        text: &str,
        options: FontShapeRequest,
        primary: ShapedText,
    ) -> Option<ShapedText> {
        let primary_face = Arc::clone(self.primary_font_for(options.font_weight, options.italic));
        let primary_metrics = primary_face
            .raster
            .as_scaled(PxScale::from(options.font_size));
        let primary_ascent = primary_metrics.ascent();
        let primary_descent = primary_metrics.descent().abs();
        let mut primary = primary;
        let glyphs = &mut primary.runs.first_mut()?.glyphs;
        let mut segments: Vec<(Arc<FontFace>, Range<usize>)> = Vec::new();

        let source_len = u32::try_from(text.len()).unwrap_or(u32::MAX);
        for (source_start, source_end, is_missing) in fallback_cluster_groups(glyphs, source_len) {
            let start = usize::try_from(source_start).ok()?;
            let end = usize::try_from(source_end).ok()?.min(text.len());
            let cluster = text.get(start..end)?;
            let face = if is_missing {
                self.fallback_font_for(cluster, options.italic)
                    .unwrap_or_else(|| Arc::clone(&primary_face))
            } else {
                Arc::clone(&primary_face)
            };

            if let Some((_, last_range)) = segments.last_mut().filter(|(last_face, last_range)| {
                last_face.id == face.id && last_range.end == start
            }) {
                last_range.end = end;
            } else {
                segments.push((face, start..end));
            }
        }

        if options.direction == TextDirection::RightToLeft {
            segments.reverse();
        }

        let mut runs = Vec::with_capacity(segments.len());
        let mut advance = 0.0;
        let mut line_height: f32 = 0.0;
        let mut ascent: f32 = 0.0;
        let mut descent: f32 = 0.0;
        for (face, range) in segments {
            let shaped = shape_with_face(
                &face,
                text.get(range.clone())?,
                options.font_size,
                options.direction,
                options.disable_optional_ligatures,
            )?;
            advance += shaped.advance;
            line_height = line_height.max(shaped.line_height);
            ascent = ascent.max(shaped.ascent);
            descent = descent.max(shaped.descent);
            for mut run in shaped.runs {
                run.source_range.start = run.source_range.start.saturating_add(range.start as u32);
                for glyph in &mut run.glyphs {
                    glyph.cluster.start = glyph.cluster.start.saturating_add(range.start as u32);
                }
                runs.push(run);
            }
        }
        Some(ShapedText {
            runs,
            advance,
            line_height,
            ascent,
            descent,
            primary_ascent,
            primary_descent,
        })
    }

    fn primary_font_for(&self, font_weight: u16, italic: bool) -> &Arc<FontFace> {
        match (font_weight >= 600, italic) {
            (false, false) => &self.regular,
            (true, false) => &self.bold,
            (false, true) => &self.italic,
            (true, true) => &self.bold_italic,
        }
    }

    fn fallback_font_for(&self, text: &str, italic: bool) -> Option<Arc<FontFace>> {
        let mut cache = self
            .fallback_faces
            .lock()
            .expect("fallback font cache mutex poisoned");
        for index in 0..cache.faces.len() {
            if let Some(face) = self.fallback_face_at(&mut cache, index, Some(text)) {
                return Some(face);
            }
        }
        if cache.faces.len() >= MAX_FALLBACK_FACES {
            return None;
        }

        let requested_style = if italic {
            fontdb::Style::Italic
        } else {
            fontdb::Style::Normal
        };
        let primary_face_ids = [
            self.regular.database_id,
            self.bold.database_id,
            self.italic.database_id,
            self.bold_italic.database_id,
        ];
        for style_matches in [true, false] {
            for candidate in self.database.faces() {
                if (candidate.style == requested_style) != style_matches
                    || primary_face_ids.contains(&candidate.id)
                {
                    continue;
                }
                let previous_status = cache.tested_face_status.get(&candidate.id).copied();
                if !fallback_candidate_needs_probe(
                    previous_status,
                    text,
                    cache.tested_face_status.len() >= MAX_FALLBACK_FACE_SCANS,
                ) {
                    continue;
                }
                let database_id = candidate.id;
                cache
                    .tested_face_status
                    .insert(database_id, FallbackProbe::Done);
                // Retry a previously rejected face using a borrowed font view: a
                // negative coverage result need not copy the entire font file.
                if matches!(previous_status, Some(FallbackProbe::MissingCharacter(_))) {
                    let coverage = self.database.with_face_data(database_id, |data, index| {
                        FontRef::try_from_slice_and_index(data, index)
                            .map(|font| missing_character_for_font(&font, text))
                    });
                    match coverage {
                        Some(Ok(Some(character))) => {
                            cache
                                .tested_face_status
                                .insert(database_id, FallbackProbe::MissingCharacter(character));
                            continue;
                        }
                        Some(Ok(None)) => {}
                        Some(Err(_)) | None => continue,
                    }
                }
                let face_id = FontFaceId::new(
                    FIRST_FALLBACK_FACE_ID.saturating_add(cache.faces.len() as u32),
                )?;
                let Ok(face) = load_face_by_id(&self.database, database_id, face_id) else {
                    continue;
                };
                if let Some(character) = face.first_unsupported_character(text) {
                    cache
                        .tested_face_status
                        .insert(database_id, FallbackProbe::MissingCharacter(character));
                    continue;
                }
                let retained_bytes = face.raster.font_data().len();
                if cache.retained_bytes.saturating_add(retained_bytes) > MAX_FALLBACK_FONT_BYTES {
                    continue;
                }
                let face = Arc::new(face);
                cache.retained_bytes += retained_bytes;
                cache.faces.push(FallbackFontEntry {
                    database_id,
                    face: Some(Arc::clone(&face)),
                });
                return Some(face);
            }
        }
        None
    }

    fn fallback_face_at(
        &self,
        cache: &mut FallbackFontCache,
        index: usize,
        required_text: Option<&str>,
    ) -> Option<Arc<FontFace>> {
        let entry = cache.faces.get(index)?;
        if let Some(face) = &entry.face {
            return required_text
                .is_none_or(|text| face.supports(text))
                .then(|| Arc::clone(face));
        }

        let database_id = entry.database_id;
        let face_id =
            FontFaceId::new(FIRST_FALLBACK_FACE_ID.saturating_add(u32::try_from(index).ok()?))?;
        let face = Arc::new(load_face_by_id(&self.database, database_id, face_id).ok()?);
        if required_text.is_some_and(|text| !face.supports(text)) {
            return None;
        }
        let retained_bytes = face.raster.font_data().len();
        if cache.retained_bytes.saturating_add(retained_bytes) > MAX_FALLBACK_FONT_BYTES {
            return None;
        }
        cache.retained_bytes += retained_bytes;
        cache.faces.get_mut(index)?.face = Some(Arc::clone(&face));
        Some(face)
    }
}

/// A negative font-coverage result excludes only texts containing its absent character.
/// Completed or invalid candidates are not re-probed, while a distinct-ID cap still applies
/// to candidates never tested before.
fn fallback_candidate_needs_probe(
    status: Option<FallbackProbe>,
    text: &str,
    distinct_limit_reached: bool,
) -> bool {
    match status {
        Some(FallbackProbe::MissingCharacter(character)) => !text.contains(character),
        Some(FallbackProbe::Done) => false,
        None => !distinct_limit_reached,
    }
}

/// Groups the expendable primary glyphs by source cluster with no heap scratch.
///
/// The primary glyph order is not used after fallback begins: each resulting segment is
/// shaped anew. Sorting that owned buffer avoids scanning all glyphs for every cluster.
fn fallback_cluster_groups(
    glyphs: &mut [ShapedGlyph],
    source_len: u32,
) -> impl Iterator<Item = (u32, u32, bool)> + '_ {
    glyphs.sort_unstable_by_key(|glyph| glyph.cluster.start);
    let mut remaining: &[ShapedGlyph] = glyphs;
    std::iter::from_fn(move || {
        let start = remaining.first()?.cluster.start;
        let mut group_end = 0;
        let mut missing = false;
        while let Some(glyph) = remaining.get(group_end) {
            if glyph.cluster.start != start {
                break;
            }
            missing |= glyph.glyph_id == 0;
            group_end += 1;
        }
        remaining = &remaining[group_end..];
        let end = remaining
            .first()
            .map_or(source_len, |glyph| glyph.cluster.start);
        Some((start, end, missing))
    })
}

fn shaping_cache_key(
    text: &str,
    font_size: f32,
    font_face: FontFaceId,
    direction: TextDirection,
    letter_spacing: f32,
    disable_optional_ligatures: bool,
) -> ShapingCacheKey {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    ShapingCacheKey {
        text_hash: hasher.finish(),
        font_size: font_size.to_bits(),
        font_face,
        direction,
        letter_spacing_bits: letter_spacing.to_bits(),
        disable_optional_ligatures,
    }
}

fn shape_with_face(
    face: &FontFace,
    text: &str,
    font_size: f32,
    direction: TextDirection,
    disable_optional_ligatures: bool,
) -> Option<ShapedText> {
    if font_size <= 0.0 || text.len() > u32::MAX as usize {
        return None;
    }
    let source: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(FontData(face.raster.clone()));
    let font = harfrust::Font::new(source, face.face_index)?;
    let units_per_em = f32::from(font.units_per_em());
    if units_per_em <= 0.0 {
        return None;
    }

    let mut buffer = Buffer::new();
    buffer.push_str(text);
    buffer.set_direction(match direction {
        TextDirection::LeftToRight => Direction::LeftToRight,
        TextDirection::RightToLeft => Direction::RightToLeft,
    });
    buffer.set_cluster_level(ClusterLevel::MonotoneGraphemes);
    buffer.guess_segment_properties();
    if !buffer.allocation_successful() {
        return None;
    }
    let shaper_font = ShaperFont::new(&font);
    if disable_optional_ligatures {
        let features = [
            Feature::new(Tag::new(b"liga"), 0, ..),
            Feature::new(Tag::new(b"clig"), 0, ..),
            Feature::new(Tag::new(b"dlig"), 0, ..),
            Feature::new(Tag::new(b"hlig"), 0, ..),
        ];
        harfrust::shape(
            &shaper_font,
            &mut buffer,
            ShapeOptions::new().features(&features),
        )
        .ok()?;
    } else {
        harfrust::shape(&shaper_font, &mut buffer, ShapeOptions::new()).ok()?;
    }
    if !buffer.allocation_successful() {
        return None;
    }

    let byte_len = u32::try_from(text.len()).ok()?;
    let infos = buffer.glyph_infos();
    let positions = buffer.glyph_positions();
    if infos.len() != positions.len() {
        return None;
    }
    let mut cluster_starts = infos
        .iter()
        .map(|info| info.cluster.min(byte_len))
        .collect::<Vec<_>>();
    cluster_starts.sort_unstable();
    cluster_starts.dedup();
    let scale = font_size / units_per_em;
    let mut advance = 0.0;
    let glyphs = infos
        .iter()
        .zip(positions)
        .map(|(info, position)| {
            let cluster_start = info.cluster.min(byte_len);
            let cluster_index = cluster_starts
                .binary_search(&cluster_start)
                .unwrap_or(cluster_starts.len());
            let cluster_end = cluster_starts
                .get(cluster_index + 1)
                .copied()
                .unwrap_or(byte_len);
            let x_advance = position.x_advance as f32 * scale;
            advance += x_advance;
            ShapedGlyph {
                glyph_id: info.glyph_id,
                cluster: TextRange {
                    start: cluster_start,
                    len: cluster_end.saturating_sub(cluster_start),
                },
                x_advance,
                x_offset: position.x_offset as f32 * scale,
                y_offset: position.y_offset as f32 * scale,
            }
        })
        .collect::<Vec<_>>();
    let scaled = face.raster.as_scaled(PxScale::from(font_size));
    let line_height = (scaled.ascent() - scaled.descent() + scaled.line_gap()).max(font_size);
    let ascent = scaled.ascent();
    let descent = scaled.descent().abs();

    Some(ShapedText {
        runs: vec![ShapedRun {
            font_face: face.id,
            direction,
            source_range: TextRange {
                start: 0,
                len: byte_len,
            },
            glyphs,
        }],
        advance: advance.abs(),
        line_height,
        ascent,
        descent,
        primary_ascent: ascent,
        primary_descent: descent,
    })
}

fn load_face(
    database: &fontdb::Database,
    weight: fontdb::Weight,
    style: fontdb::Style,
    face_id: u32,
) -> Result<FontFace, FontError> {
    let id = database
        .query(&fontdb::Query {
            families: &[fontdb::Family::SansSerif],
            weight,
            stretch: fontdb::Stretch::Normal,
            style,
        })
        .ok_or(FontError::NoSansSerifFace)?;
    load_face_by_id(
        database,
        id,
        FontFaceId::new(face_id).expect("font face IDs are nonzero"),
    )
}

fn load_face_by_id(
    database: &fontdb::Database,
    database_id: fontdb::ID,
    face_id: FontFaceId,
) -> Result<FontFace, FontError> {
    database
        .with_face_data(database_id, |data, index| -> Result<FontFace, FontError> {
            let raster = FontVec::try_from_vec_and_index(data.to_vec(), index)
                .map(FontArc::new)
                .map_err(|_| FontError::InvalidFontData)?;
            Ok(FontFace {
                id: face_id,
                raster,
                face_index: index,
                database_id,
            })
        })
        .and_then(Result::ok)
        .ok_or(FontError::InvalidFontData)
}

fn missing_character_for_font(font: &impl Font, text: &str) -> Option<char> {
    text.chars().find(|character| {
        !matches!(*character, '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
            && !character.is_control()
            && font.glyph_id(*character).0 == 0
    })
}

impl FontFace {
    fn first_unsupported_character(&self, text: &str) -> Option<char> {
        missing_character_for_font(&self.raster, text)
    }

    fn supports(&self, text: &str) -> bool {
        self.first_unsupported_character(text).is_none()
    }
}

impl TextMeasurer for SystemFont {
    fn measure(&self, text: &str, font_size: f32) -> Size {
        self.measure_styled(text, font_size, 400, false)
    }

    fn shape_styled(
        &self,
        text: &str,
        font_size: f32,
        font_weight: u16,
        italic: bool,
        direction: TextDirection,
    ) -> Option<Arc<ShapedText>> {
        self.shape_text(
            text,
            FontShapeRequest {
                font_size,
                font_weight,
                italic,
                direction,
                letter_spacing: 0.0,
                disable_optional_ligatures: false,
            },
        )
    }

    fn shape_styled_for_letter_spacing(
        &self,
        text: &str,
        font_size: f32,
        font_weight: u16,
        italic: bool,
        direction: TextDirection,
        letter_spacing: LetterSpacingRequest,
    ) -> Option<Arc<ShapedText>> {
        self.shape_text(
            text,
            FontShapeRequest {
                font_size,
                font_weight,
                italic,
                direction,
                letter_spacing: if letter_spacing.apply_to_glyphs {
                    letter_spacing.value
                } else {
                    0.0
                },
                disable_optional_ligatures: letter_spacing.value != 0.0,
            },
        )
    }

    fn measure_styled(&self, text: &str, font_size: f32, font_weight: u16, italic: bool) -> Size {
        if let Some(shaped) = self.shape_text(
            text,
            FontShapeRequest {
                font_size,
                font_weight,
                italic,
                direction: TextDirection::LeftToRight,
                letter_spacing: 0.0,
                disable_optional_ligatures: false,
            },
        ) {
            return Size::new(shaped.advance, shaped.line_height);
        }

        let size = if font_size.is_finite() {
            font_size.max(0.0)
        } else {
            0.0
        };
        let font = self.font_for(font_weight, italic);
        let scaled = font.raster.as_scaled(PxScale::from(size));
        let mut width: f32 = 0.0;
        let mut previous = None;
        for character in text.chars() {
            let glyph = font.raster.glyph_id(character);
            if let Some(previous) = previous {
                width += scaled.kern(previous, glyph);
            }
            width += scaled.h_advance(glyph);
            previous = Some(glyph);
        }
        Size::new(
            width.max(0.0),
            (scaled.ascent() - scaled.descent() + scaled.line_gap()).max(size),
        )
    }

    fn measure_unshaped_styled(
        &self,
        text: &str,
        font_size: f32,
        font_weight: u16,
        italic: bool,
    ) -> Size {
        if !font_size.is_finite() || font_size <= 0.0 {
            return Size::new(0.0, 0.0);
        }
        let face = self.font_for(font_weight, italic);
        let scale = face.raster.as_scaled(PxScale::from(font_size));
        let advance = self
            .visit_unshaped_glyphs(text, font_size, font_weight, italic, |_, _, _, _| {
                Ok::<(), std::convert::Infallible>(())
            })
            .unwrap_or_else(|never| match never {});
        Size::new(
            advance.max(0.0),
            (scale.ascent() - scale.descent() + scale.line_gap()).max(font_size),
        )
    }

    fn measure_unshaped_caret_advance(
        &self,
        text: &str,
        byte_offset: usize,
        font_size: f32,
        font_weight: u16,
        italic: bool,
    ) -> f32 {
        if !text.is_char_boundary(byte_offset) {
            return 0.0;
        }
        if byte_offset == text.len() {
            return self
                .measure_unshaped_styled(text, font_size, font_weight, italic)
                .width;
        }

        let mut caret_advance = None;
        let result = self.visit_unshaped_glyphs(
            text,
            font_size,
            font_weight,
            italic,
            |source_offset, _, _, advance| {
                if source_offset == byte_offset {
                    caret_advance = Some(advance);
                }
                Ok::<(), std::convert::Infallible>(())
            },
        );
        result.unwrap_or_else(|never| match never {});
        caret_advance.unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
    use acro_layout::{LetterSpacingRequest, TextMeasurer};
    use acro_text::{FontFaceId, ShapedGlyph, ShapedText, TextDirection, TextRange};

    use super::{
        FallbackProbe, FontData, ShapingCache, SystemFont, fallback_candidate_needs_probe,
        fallback_cluster_groups, missing_character_for_font, shaping_cache_key,
    };

    #[test]
    fn borrowed_coverage_probe_matches_owned_face_glyph_coverage() {
        let font = SystemFont::load_default().expect("system font");
        let face = &font.regular;
        let matched = font
            .database
            .with_face_data(face.database_id, |data, index| {
                let borrowed = FontRef::try_from_slice_and_index(data, index)
                    .expect("borrowed primary font parses");
                for sample in ["Acrolium", "Ω", "𐐀", "👩‍💻", "\u{200d}", "\n"] {
                    assert_eq!(
                        missing_character_for_font(&borrowed, sample),
                        face.first_unsupported_character(sample)
                    );
                }
            });
        assert!(matched.is_some());
    }

    #[test]
    fn fallback_candidate_negative_coverage_is_text_specific_even_at_scan_cap() {
        assert!(fallback_candidate_needs_probe(None, "β", false));
        assert!(!fallback_candidate_needs_probe(None, "β", true));
        let failed_on_beta = Some(FallbackProbe::MissingCharacter('β'));
        assert!(!fallback_candidate_needs_probe(failed_on_beta, "β", false));
        assert!(!fallback_candidate_needs_probe(failed_on_beta, "αβ", true));
        assert!(fallback_candidate_needs_probe(failed_on_beta, "α", true));
        assert!(!fallback_candidate_needs_probe(
            Some(FallbackProbe::Done),
            "α",
            false
        ));
    }

    #[test]
    fn fallback_clusters_group_missing_glyphs_without_duplicate_or_order_assumptions() {
        let glyph = |start: u32, missing: bool| ShapedGlyph {
            glyph_id: if missing { 0 } else { 7 },
            cluster: TextRange { start, len: 1 },
            x_advance: 1.0,
            x_offset: 0.0,
            y_offset: 0.0,
        };

        for count in [0_usize, 1, 2, 3, 8, 31, 128] {
            let mut glyphs = (0..count)
                .map(|index| glyph(((index * 37 + 11) % 41 * 3) as u32, index % 5 == 2))
                .collect::<Vec<_>>();
            let mut starts = glyphs
                .iter()
                .map(|glyph| glyph.cluster.start)
                .collect::<Vec<_>>();
            starts.sort_unstable();
            starts.dedup();
            let reference = starts
                .iter()
                .copied()
                .enumerate()
                .map(|(index, start)| {
                    let end = starts.get(index + 1).copied().unwrap_or(128);
                    let missing = glyphs
                        .iter()
                        .any(|glyph| glyph.cluster.start == start && glyph.glyph_id == 0);
                    (start, end, missing)
                })
                .collect::<Vec<_>>();

            let grouped = fallback_cluster_groups(&mut glyphs, 128).collect::<Vec<_>>();
            assert_eq!(grouped, reference);
            assert!(
                glyphs
                    .windows(2)
                    .all(|pair| { pair[0].cluster.start <= pair[1].cluster.start })
            );
        }

        let mut glyphs = [
            glyph(9, false),
            glyph(2, false),
            glyph(2, true),
            glyph(2, false),
        ];
        assert_eq!(
            fallback_cluster_groups(&mut glyphs, 16).collect::<Vec<_>>(),
            [(2, 9, true), (9, 16, false)]
        );
    }

    #[test]
    fn shaping_cache_evicts_zero_payload_runs_consistently() {
        let mut cache = ShapingCache::default();
        let key = shaping_cache_key(
            "",
            16.0,
            FontFaceId::new(1).unwrap(),
            TextDirection::LeftToRight,
            0.0,
            false,
        );
        cache.insert(
            key,
            "",
            Arc::new(ShapedText {
                runs: Vec::new(),
                advance: 0.0,
                line_height: 0.0,
                ascent: 0.0,
                descent: 0.0,
                primary_ascent: 0.0,
                primary_descent: 0.0,
            }),
        );
        cache.insert(
            key,
            "",
            Arc::new(ShapedText {
                runs: Vec::new(),
                advance: 0.0,
                line_height: 0.0,
                ascent: 0.0,
                descent: 0.0,
                primary_ascent: 0.0,
                primary_descent: 0.0,
            }),
        );
        assert_eq!(cache.stats.cached_run_count, 1);
        assert_eq!(cache.stats.retained_bytes, 0);

        assert!(cache.evict_oldest());
        assert_eq!(cache.stats.cached_run_count, 0);
        assert_eq!(cache.stats.retained_bytes, 0);
        assert!(!cache.evict_oldest());
    }

    #[test]
    fn harfrust_source_shares_the_raster_face_byte_storage() {
        let font = SystemFont::load_default().expect("system sans-serif font");
        let raster_bytes = font.regular.raster.font_data();
        let shaping_source = FontData(font.regular.raster.clone());

        assert_eq!(shaping_source.as_ref().as_ptr(), raster_bytes.as_ptr());
        assert_eq!(shaping_source.as_ref().len(), raster_bytes.len());
    }

    #[test]
    fn system_font_shapes_ligature_combining_and_supplementary_text() {
        let font = SystemFont::load_default().expect("system sans-serif font");
        let office = font
            .shape_styled("office", 16.0, 400, false, TextDirection::LeftToRight)
            .expect("Latin text shapes");
        assert!(office.runs[0].glyphs.len() <= "office".chars().count());
        assert!(office.advance > 0.0);
        assert!(office.ascent.is_finite() && office.ascent > 0.0);
        assert!(office.descent.is_finite() && office.descent > 0.0);

        let pair = font
            .shape_styled("To", 16.0, 400, false, TextDirection::LeftToRight)
            .unwrap();
        let separate = font
            .shape_styled("T", 16.0, 400, false, TextDirection::LeftToRight)
            .unwrap()
            .advance
            + font
                .shape_styled("o", 16.0, 400, false, TextDirection::LeftToRight)
                .unwrap()
                .advance;
        assert!(pair.advance < separate);

        let combining = font
            .shape_styled("Cafe\u{301}", 16.0, 400, false, TextDirection::LeftToRight)
            .expect("combining text shapes");
        assert!(
            combining.runs[0]
                .glyphs
                .iter()
                .any(|glyph| { glyph.cluster == acro_text::TextRange { start: 3, len: 3 } })
        );

        let supplementary = font
            .shape_styled("𐐀", 16.0, 400, false, TextDirection::LeftToRight)
            .expect("supplementary text shapes");
        assert_eq!(supplementary.runs[0].glyphs.len(), 1);

        let emoji = font
            .shape_styled("👩‍💻", 16.0, 400, false, TextDirection::LeftToRight)
            .expect("emoji sequence shapes");
        assert!(!emoji.runs[0].glyphs.is_empty());
        assert!(emoji.runs.iter().all(|run| {
            run.source_range.start + run.source_range.len <= "👩‍💻".len() as u32
                && run
                    .glyphs
                    .iter()
                    .all(|glyph| glyph.cluster.start + glyph.cluster.len <= "👩‍💻".len() as u32)
        }));
    }

    #[test]
    fn letter_spacing_disables_optional_ligatures_and_uses_a_distinct_cache_entry() {
        let font = SystemFont::load_default().expect("system sans-serif font");
        let ordinary = font
            .shape_styled("fi", 16.0, 400, false, TextDirection::LeftToRight)
            .unwrap();
        let without_optional_ligatures = font
            .shape_styled_for_letter_spacing(
                "fi",
                16.0,
                400,
                false,
                TextDirection::LeftToRight,
                LetterSpacingRequest {
                    value: 2.0,
                    apply_to_glyphs: false,
                },
            )
            .unwrap();
        let tracked = font
            .shape_styled_for_letter_spacing(
                "fi",
                16.0,
                400,
                false,
                TextDirection::LeftToRight,
                LetterSpacingRequest {
                    value: 2.0,
                    apply_to_glyphs: true,
                },
            )
            .unwrap();
        let group_count = |shaped: &ShapedText| {
            shaped
                .runs
                .iter()
                .map(|run| {
                    run.glyphs
                        .iter()
                        .map(|glyph| glyph.cluster)
                        .collect::<Vec<_>>()
                        .windows(2)
                        .filter(|pair| pair[0] != pair[1])
                        .count()
                        + usize::from(!run.glyphs.is_empty())
                })
                .sum::<usize>()
        };
        let groups = group_count(&without_optional_ligatures);

        assert!(groups >= 2);
        assert!(groups >= group_count(&ordinary));
        assert_eq!(group_count(&tracked), groups);
        assert_eq!(tracked.advance, without_optional_ligatures.advance + 2.0);
        assert_eq!(font.shaping_cache_stats().cached_run_count, 3);

        font.shape_styled_for_letter_spacing(
            "fi",
            16.0,
            400,
            false,
            TextDirection::LeftToRight,
            LetterSpacingRequest {
                value: 2.0,
                apply_to_glyphs: true,
            },
        )
        .unwrap();
        assert!(font.shaping_cache_stats().hit_count > 0);
    }

    #[test]
    fn unshaped_measurement_uses_the_renderer_glyph_positions() {
        let font = SystemFont::load_default().expect("system sans-serif font");
        let text = "To\tfi";
        let mut positions = Vec::new();
        let renderer_advance = font
            .visit_unshaped_glyphs(text, 16.0, 400, false, |offset, _, glyph, advance| {
                positions.push((offset, glyph, advance));
                Ok::<(), std::convert::Infallible>(())
            })
            .unwrap();
        let measured_advance = font.measure_unshaped_styled(text, 16.0, 400, false).width;

        assert_eq!(positions.len(), 5);
        assert_eq!(measured_advance, renderer_advance);
        let o_position = positions
            .iter()
            .find(|(offset, glyph, _)| *offset == 1 && glyph.is_some())
            .expect("the second glyph has a cursor position")
            .2;
        let tab_position = positions
            .iter()
            .find(|(offset, glyph, _)| *offset == 2 && glyph.is_none())
            .expect("the tab boundary has a cursor position")
            .2;
        assert_eq!(
            font.measure_unshaped_caret_advance(text, 1, 16.0, 400, false),
            o_position
        );
        assert_eq!(
            font.measure_unshaped_caret_advance(text, 2, 16.0, 400, false),
            tab_position
        );
        assert_eq!(
            font.measure_unshaped_caret_advance(text, text.len(), 16.0, 400, false),
            renderer_advance
        );
        assert_eq!(
            font.measure_unshaped_caret_advance("Té", 2, 16.0, 400, false),
            0.0
        );
    }

    #[test]
    fn system_font_shapes_arabic_with_right_to_left_clusters() {
        let font = SystemFont::load_default().expect("system sans-serif font");
        let shaped = font
            .shape_styled("مرحبا", 18.0, 400, false, TextDirection::RightToLeft)
            .expect("Arabic text shapes");

        assert_eq!(shaped.runs[0].direction, TextDirection::RightToLeft);
        assert!(shaped.runs[0].glyphs.len() <= "مرحبا".chars().count());
        assert!(shaped.advance > 0.0);
        let raster = &font.font_for(400, false).raster;
        let nominal_glyphs = "مرحبا"
            .chars()
            .map(|character| u32::from(raster.glyph_id(character).0))
            .collect::<std::collections::HashSet<_>>();
        assert!(
            shaped.runs[0]
                .glyphs
                .iter()
                .any(|glyph| !nominal_glyphs.contains(&glyph.glyph_id))
        );
    }

    #[test]
    fn missing_primary_glyph_uses_a_bounded_installed_fallback_face() {
        let font = SystemFont::load_default().expect("system sans-serif font");
        let primary = font.font_for(400, false).id;
        let primary_raster = &font.font_for(400, false).raster;
        let candidates = ['\u{1f600}', '\u{1f680}', '\u{4e2d}', '\u{3042}', '\u{ac00}'];
        let mut selected = None;

        for character in candidates {
            if primary_raster.glyph_id(character).0 != 0 {
                continue;
            }
            let text = format!("A{character}");
            let shaped = font
                .shape_styled(&text, 18.0, 400, false, TextDirection::LeftToRight)
                .expect("fallback candidate shapes");
            if shaped.runs.iter().any(|run| run.font_face == primary)
                && shaped.runs.iter().any(|run| run.font_face != primary)
            {
                selected = Some(shaped);
                break;
            }
        }

        let selected = selected.expect("an installed font covers a missing primary glyph");
        assert!(selected.runs.iter().all(|run| {
            font.font_by_id(run.font_face).is_some()
                && run.glyphs.iter().all(|glyph| glyph.glyph_id != 0)
        }));
        assert!(selected.ascent.is_finite() && selected.ascent > 0.0);
        assert!(selected.descent.is_finite() && selected.descent > 0.0);
        let (expected_ascent, expected_descent) = selected
            .runs
            .iter()
            .map(|run| {
                let face = font.font_by_id(run.font_face).unwrap();
                let scaled = face.raster.as_scaled(PxScale::from(18.0));
                (scaled.ascent(), scaled.descent().abs())
            })
            .fold(
                (0.0_f32, 0.0_f32),
                |(ascent, descent), (next_ascent, next_descent)| {
                    (ascent.max(next_ascent), descent.max(next_descent))
                },
            );
        assert_eq!(selected.ascent, expected_ascent);
        assert_eq!(selected.descent, expected_descent);
        let primary_metrics = font
            .primary_font_for(400, false)
            .raster
            .as_scaled(PxScale::from(18.0));
        assert_eq!(selected.primary_ascent, primary_metrics.ascent());
        assert_eq!(selected.primary_descent, primary_metrics.descent().abs());
        let cache = font
            .fallback_faces
            .lock()
            .expect("fallback font cache mutex poisoned");
        assert!(cache.faces.len() <= super::MAX_FALLBACK_FACES);
        assert!(cache.retained_bytes <= super::MAX_FALLBACK_FONT_BYTES);
    }

    #[test]
    fn shaping_cache_reuses_identical_runs_with_a_hard_capacity_bound() {
        let font = SystemFont::load_default().expect("system sans-serif font");
        let first = font
            .shape_styled("Acrolium", 16.0, 400, false, TextDirection::LeftToRight)
            .unwrap();
        let second = font
            .shape_styled("Acrolium", 16.0, 400, false, TextDirection::LeftToRight)
            .unwrap();

        assert!(Arc::ptr_eq(&first, &second));
        let stats = font.shaping_cache_stats();
        assert_eq!(stats.hit_count, 1);
        assert_eq!(stats.miss_count, 1);
        assert_eq!(stats.cached_run_count, 1);
        assert!(stats.retained_bytes <= super::MAX_SHAPING_CACHE_BYTES);
    }

    #[test]
    fn shaping_cache_trim_releases_entries_and_allows_repopulation() {
        let font = SystemFont::load_default().expect("system sans-serif font");
        font.shape_styled("warm cache", 16.0, 400, false, TextDirection::LeftToRight)
            .unwrap();
        assert_eq!(font.shaping_cache_stats().cached_run_count, 1);

        font.trim_memory();

        let trimmed = font.shaping_cache_stats();
        assert_eq!(trimmed.cached_run_count, 0);
        assert_eq!(trimmed.retained_bytes, 0);
        font.shape_styled("warm cache", 16.0, 400, false, TextDirection::LeftToRight)
            .unwrap();
        let restored = font.shaping_cache_stats();
        assert_eq!(restored.cached_run_count, 1);
        assert_eq!(restored.miss_count, 1);
    }

    #[test]
    fn trim_releases_optional_fallback_faces_and_restores_stable_ids() {
        let font = SystemFont::load_default().expect("system sans-serif font");
        let primary = font.font_for(400, false).id;
        let primary_raster = &font.font_for(400, false).raster;
        let candidates = ['\u{1f600}', '\u{1f680}', '\u{4e2d}', '\u{3042}', '\u{ac00}'];
        let mut selected = None;

        for character in candidates {
            if primary_raster.glyph_id(character).0 != 0 {
                continue;
            }
            let text = character.to_string();
            let shaped = font
                .shape_styled(&text, 18.0, 400, false, TextDirection::LeftToRight)
                .expect("fallback candidate shapes");
            if let Some(run) = shaped.runs.iter().find(|run| run.font_face != primary) {
                selected = Some((text, run.font_face));
                break;
            }
        }

        let (text, fallback_id) =
            selected.expect("an installed font covers a missing primary glyph");
        let before = font.shaping_cache_stats();
        assert!(before.fallback_face_count > 0);
        assert!(before.fallback_retained_bytes > 0);

        font.trim_memory();
        let cold = font.shaping_cache_stats();
        assert_eq!(cold.cached_run_count, 0);
        assert_eq!(cold.retained_bytes, 0);
        assert_eq!(cold.fallback_face_count, 0);
        assert_eq!(cold.fallback_retained_bytes, 0);

        assert_eq!(font.font_by_id(fallback_id).unwrap().id, fallback_id);
        let restored_for_existing_scene = font.shaping_cache_stats();
        assert_eq!(restored_for_existing_scene.fallback_face_count, 1);
        assert!(restored_for_existing_scene.fallback_retained_bytes > 0);

        font.trim_memory();
        font.trim_memory();
        let repeatedly_trimmed = font.shaping_cache_stats();
        assert_eq!(repeatedly_trimmed.fallback_face_count, 0);
        assert_eq!(repeatedly_trimmed.fallback_retained_bytes, 0);

        let reshaped = font
            .shape_styled(&text, 18.0, 400, false, TextDirection::LeftToRight)
            .expect("fallback restores after trim");
        assert!(reshaped.runs.iter().any(|run| run.font_face == fallback_id));
        let after = font.shaping_cache_stats();
        assert_eq!(after.fallback_face_count, 1);
        assert!(after.fallback_retained_bytes > 0);
        assert_eq!(after.cached_run_count, 1);

        font.trim_memory();
        font.trim_memory();
        let final_cold = font.shaping_cache_stats();
        assert_eq!(final_cold.cached_run_count, 0);
        assert_eq!(final_cold.fallback_face_count, 0);
        assert_eq!(final_cold.fallback_retained_bytes, 0);
        let primary_font_bytes = [&font.regular, &font.bold, &font.italic, &font.bold_italic]
            .iter()
            .map(|face| face.raster.font_data().len())
            .sum::<usize>();
        eprintln!(
            "primary font bytes={} fallback retained bytes: before={} trimmed={} restored={} final={}",
            primary_font_bytes,
            before.fallback_retained_bytes,
            cold.fallback_retained_bytes,
            after.fallback_retained_bytes,
            final_cold.fallback_retained_bytes
        );
    }

    #[test]
    fn system_font_contains_fixture_and_list_marker_glyphs() {
        let font = SystemFont::load_default().expect("system font should be available");
        let raster = &font.font_for(400, false).raster;
        assert_ne!(raster.glyph_id('©').0, 0);
        assert_ne!(raster.glyph_id('€').0, 0);
        assert_ne!(raster.glyph_id('•').0, 0);
    }
}
