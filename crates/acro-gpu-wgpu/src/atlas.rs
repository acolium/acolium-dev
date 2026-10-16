use std::collections::HashMap;

use ab_glyph::{Font, GlyphId, PxScale, point};
use acro_text::FontFaceId;

pub(super) const ATLAS_SIZE: u32 = 2048;
const ATLAS_BYTES: usize = ATLAS_SIZE as usize * ATLAS_SIZE as usize;
const MAX_CACHED_GLYPHS: usize = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GlyphKey {
    id: GlyphId,
    pixel_size: u16,
    font_face: FontFaceId,
}

impl GlyphKey {
    fn new(id: GlyphId, pixel_size: u16, font_face: FontFaceId) -> Self {
        Self {
            id,
            pixel_size,
            font_face,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct AtlasGlyph {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub bearing_x: f32,
    pub bearing_y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct AtlasUploadRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct AtlasFull;

#[derive(Default)]
pub(super) struct GlyphAtlas {
    pixels: Vec<u8>,
    glyphs: HashMap<GlyphKey, AtlasGlyph>,
    x: u32,
    y: u32,
    row_height: u32,
    used_width: u32,
    used_height: u32,
    rasterization_count: usize,
    dirty_texel_bytes: usize,
    dirty_upload_regions: Vec<AtlasUploadRegion>,
}

impl GlyphAtlas {
    pub fn begin_rebuild(&mut self) {
        if self.pixels.is_empty() {
            self.pixels.resize(ATLAS_BYTES, 0);
            self.x = 1;
            self.y = 1;
            self.row_height = 0;
            self.used_width = 1;
            self.used_height = 1;
        }
        self.rasterization_count = 0;
        self.dirty_texel_bytes = 0;
        self.dirty_upload_regions.clear();
    }

    pub fn clear(&mut self) {
        if self.pixels.is_empty() {
            self.pixels.resize(ATLAS_BYTES, 0);
        } else {
            self.pixels.fill(0);
        }
        self.glyphs.clear();
        self.x = 1;
        self.y = 1;
        self.row_height = 0;
        self.used_width = 1;
        self.used_height = 1;
        self.rasterization_count = 0;
        self.dirty_texel_bytes = 0;
        self.dirty_upload_regions.clear();
    }

    pub fn release(&mut self) {
        *self = Self::default();
    }

    pub fn glyph(
        &mut self,
        raster_font: &impl Font,
        id: GlyphId,
        pixel_size: u16,
        font_face: FontFaceId,
    ) -> Result<Option<AtlasGlyph>, AtlasFull> {
        let key = GlyphKey::new(id, pixel_size, font_face);
        if let Some(glyph) = self.glyphs.get(&key) {
            return Ok(Some(*glyph));
        }
        if self.glyphs.len() >= MAX_CACHED_GLYPHS {
            return Err(AtlasFull);
        }

        let glyph =
            id.with_scale_and_position(PxScale::from(f32::from(pixel_size)), point(0.0, 0.0));
        let Some(outline) = raster_font.outline_glyph(glyph) else {
            return Ok(None);
        };
        let bounds = outline.px_bounds();
        let width = bounds.width().max(0.0) as u32;
        let height = bounds.height().max(0.0) as u32;
        if width == 0 || height == 0 {
            return Ok(None);
        }

        if self.x + width + 1 >= ATLAS_SIZE {
            self.x = 1;
            self.y = self.y.checked_add(self.row_height + 1).ok_or(AtlasFull)?;
            self.row_height = 0;
        }
        if self.y + height + 1 >= ATLAS_SIZE {
            return Err(AtlasFull);
        }

        let atlas_x = self.x;
        let atlas_y = self.y;
        let row_bytes = ATLAS_SIZE as usize;
        outline.draw(|x, y, coverage| {
            let index = (atlas_y as usize + y as usize) * row_bytes + atlas_x as usize + x as usize;
            self.pixels[index] = (coverage.clamp(0.0, 1.0) * 255.0).round() as u8;
        });
        self.rasterization_count += 1;
        self.dirty_texel_bytes = self
            .dirty_texel_bytes
            .saturating_add(width as usize * height as usize);
        self.mark_dirty_upload_region(atlas_x, atlas_y, width, height);

        let atlas_glyph = AtlasGlyph {
            x: atlas_x,
            y: atlas_y,
            width,
            height,
            bearing_x: bounds.min.x,
            bearing_y: bounds.min.y,
        };
        self.glyphs.insert(key, atlas_glyph);
        self.x += width + 1;
        self.row_height = self.row_height.max(height);
        self.used_width = self.used_width.max(self.x.min(ATLAS_SIZE));
        self.used_height = self.used_height.max(self.y + self.row_height + 1);
        Ok(Some(atlas_glyph))
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels[..self.used_height as usize * ATLAS_SIZE as usize]
    }

    pub fn used_extent(&self) -> (u32, u32) {
        (self.used_width, self.used_height)
    }

    pub fn glyph_count(&self) -> usize {
        self.glyphs.len()
    }

    pub fn glyph_capacity(&self) -> usize {
        self.glyphs.capacity()
    }

    pub fn capacity_bytes(&self) -> usize {
        self.pixels.capacity()
    }

    pub fn rasterization_count(&self) -> usize {
        self.rasterization_count
    }

    pub fn dirty_texel_bytes(&self) -> usize {
        self.dirty_texel_bytes
    }

    pub fn dirty_upload_regions(&self) -> &[AtlasUploadRegion] {
        &self.dirty_upload_regions
    }

    fn mark_dirty_upload_region(&mut self, x: u32, y: u32, width: u32, height: u32) {
        let region_x = x.saturating_sub(1);
        let region_y = y.saturating_sub(1);
        let region_right = (x + width + 1).min(ATLAS_SIZE);
        let region_bottom = (y + height + 1).min(ATLAS_SIZE);
        if let Some(region) = self
            .dirty_upload_regions
            .last_mut()
            .filter(|region| region_y == region.y)
        {
            let left = region.x.min(region_x);
            let top = region.y.min(region_y);
            let right = (region.x + region.width).max(region_right);
            let bottom = (region.y + region.height).max(region_bottom);
            *region = AtlasUploadRegion {
                x: left,
                y: top,
                width: right - left,
                height: bottom - top,
            };
        } else {
            self.dirty_upload_regions.push(AtlasUploadRegion {
                x: region_x,
                y: region_y,
                width: region_right - region_x,
                height: region_bottom - region_y,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use ab_glyph::{Font, GlyphId};

    use acro_text::FontFaceId;

    use super::{
        ATLAS_BYTES, AtlasFull, AtlasGlyph, AtlasUploadRegion, GlyphAtlas, GlyphKey,
        MAX_CACHED_GLYPHS,
    };
    use crate::font::SystemFont;

    #[test]
    fn cache_key_tracks_selected_face_instead_of_equivalent_weight_values() {
        let regular = GlyphKey::new(GlyphId(7), 16, FontFaceId::new(1).unwrap());
        let regular_500 = GlyphKey::new(GlyphId(7), 16, FontFaceId::new(1).unwrap());
        let bold_600 = GlyphKey::new(GlyphId(7), 16, FontFaceId::new(2).unwrap());
        let bold_900 = GlyphKey::new(GlyphId(7), 16, FontFaceId::new(2).unwrap());

        assert_eq!(regular, regular_500);
        assert_eq!(bold_600, bold_900);
        assert_ne!(regular, bold_600);
        assert_ne!(
            bold_600,
            GlyphKey::new(GlyphId(7), 16, FontFaceId::new(4).unwrap())
        );
    }

    #[test]
    fn release_drops_atlas_and_cache_capacity_and_is_idempotent() {
        let mut atlas = GlyphAtlas::default();
        atlas.clear();
        atlas.glyphs.insert(
            GlyphKey::new(GlyphId(7), 16, FontFaceId::new(1).unwrap()),
            AtlasGlyph {
                x: 1,
                y: 1,
                width: 1,
                height: 1,
                bearing_x: 0.0,
                bearing_y: 0.0,
            },
        );
        assert!(atlas.capacity_bytes() >= ATLAS_BYTES);
        assert!(atlas.glyph_capacity() > 0);

        atlas.release();
        atlas.release();

        assert_eq!(atlas.capacity_bytes(), 0);
        assert_eq!(atlas.glyph_capacity(), 0);
        assert_eq!(atlas.glyph_count(), 0);
        assert_eq!(atlas.used_extent(), (0, 0));

        atlas.clear();
        assert!(atlas.capacity_bytes() >= ATLAS_BYTES);
        assert_eq!(atlas.used_extent(), (1, 1));
    }

    #[test]
    fn dirty_texel_bytes_count_only_new_glyph_pixels_per_rebuild() {
        let mut atlas = GlyphAtlas::default();
        atlas.clear();
        let font = SystemFont::load_default().expect("system font should be available");
        let face = font.font_for(400, false);
        let glyph_id = face.raster.glyph_id('A');

        let glyph = atlas
            .glyph(&face.raster, glyph_id, 18, face.id)
            .expect("atlas has capacity")
            .expect("A has an outline");
        let dirty_bytes = glyph.width as usize * glyph.height as usize;
        assert_eq!(atlas.dirty_texel_bytes(), dirty_bytes);

        atlas
            .glyph(&face.raster, glyph_id, 18, face.id)
            .expect("cached glyph lookup succeeds");
        assert_eq!(atlas.dirty_texel_bytes(), dirty_bytes);

        atlas.begin_rebuild();
        assert_eq!(atlas.dirty_texel_bytes(), 0);
        atlas
            .glyph(&face.raster, glyph_id, 18, face.id)
            .expect("cached glyph lookup succeeds");
        assert_eq!(atlas.dirty_texel_bytes(), 0);
    }

    #[test]
    fn dirty_upload_regions_merge_glyphs_on_the_same_atlas_row_with_gutters() {
        let mut atlas = GlyphAtlas::default();
        atlas.clear();
        let font = SystemFont::load_default().expect("system font should be available");
        let face = font.font_for(400, false);
        let first = atlas
            .glyph(&face.raster, face.raster.glyph_id('A'), 18, face.id)
            .expect("atlas has capacity")
            .expect("A has an outline");
        let second = atlas
            .glyph(&face.raster, face.raster.glyph_id('B'), 18, face.id)
            .expect("atlas has capacity")
            .expect("B has an outline");

        assert_eq!(
            atlas.dirty_upload_regions(),
            &[AtlasUploadRegion {
                x: 0,
                y: 0,
                width: second.x + second.width + 1,
                height: first.height.max(second.height) + 2,
            }]
        );

        atlas.begin_rebuild();
        assert!(atlas.dirty_upload_regions().is_empty());
        atlas
            .glyph(&face.raster, face.raster.glyph_id('A'), 18, face.id)
            .expect("cached glyph lookup succeeds");
        assert!(atlas.dirty_upload_regions().is_empty());
    }

    #[test]
    fn dirty_upload_regions_split_when_glyph_packing_wraps_to_another_row() {
        let mut atlas = GlyphAtlas::default();
        atlas.clear();
        let font = SystemFont::load_default().expect("system font should be available");
        let face = font.font_for(400, false);
        let glyph_id = face.raster.glyph_id('A');

        for pixel_size in 10..=100 {
            atlas
                .glyph(&face.raster, glyph_id, pixel_size, face.id)
                .expect("atlas has capacity");
        }

        let regions = atlas.dirty_upload_regions();
        assert!(regions.len() >= 2);
        assert!(regions.windows(2).all(|pair| pair[0].y < pair[1].y));
    }

    #[test]
    fn begin_rebuild_retains_cached_glyphs_and_resets_only_frame_counts() {
        let mut atlas = GlyphAtlas::default();
        atlas.clear();
        let key = GlyphKey::new(GlyphId(7), 16, FontFaceId::new(1).unwrap());
        let glyph = AtlasGlyph {
            x: 1,
            y: 1,
            width: 1,
            height: 1,
            bearing_x: 0.0,
            bearing_y: 0.0,
        };
        atlas.glyphs.insert(key, glyph);
        atlas.rasterization_count = 1;
        let pixel_capacity = atlas.capacity_bytes();
        let glyph_capacity = atlas.glyph_capacity();

        atlas.begin_rebuild();

        assert_eq!(atlas.glyphs.get(&key).copied(), Some(glyph));
        assert_eq!(atlas.glyph_count(), 1);
        assert_eq!(atlas.rasterization_count(), 0);
        assert_eq!(atlas.capacity_bytes(), pixel_capacity);
        assert_eq!(atlas.glyph_capacity(), glyph_capacity);
    }

    #[test]
    fn cache_rejects_new_entries_at_its_hard_bound() {
        let mut atlas = GlyphAtlas::default();
        let glyph = AtlasGlyph {
            x: 1,
            y: 1,
            width: 1,
            height: 1,
            bearing_x: 0.0,
            bearing_y: 0.0,
        };
        for id in 0..MAX_CACHED_GLYPHS {
            atlas.glyphs.insert(
                GlyphKey::new(GlyphId(id as u16), 16, FontFaceId::new(1).unwrap()),
                glyph,
            );
        }
        assert_eq!(atlas.glyph_count(), MAX_CACHED_GLYPHS);

        let font = SystemFont::load_default().expect("system font should be available");
        let face = font.font_for(400, false);
        let raster_font = &face.raster;
        assert!(matches!(
            atlas.glyph(&raster_font, GlyphId(0), 17, face.id),
            Err(AtlasFull)
        ));
        assert_eq!(atlas.glyph_count(), MAX_CACHED_GLYPHS);
    }
}
