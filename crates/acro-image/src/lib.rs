#![forbid(unsafe_code)]
//! Bounded, immutable decoded image resources shared by paint and render.

use std::collections::HashMap;
use std::collections::HashSet;
use std::io::Cursor;
use std::num::NonZeroU64;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub const MAX_ENCODED_IMAGE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_IMAGE_SOURCE_BYTES: usize = 4096;
const MAX_IMAGE_DIMENSION: u32 = 4096;
const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_IMAGES_PER_COLLECTION: usize = 64;
pub const MAX_TOTAL_DECODED_IMAGE_BYTES: usize = 32 * 1024 * 1024;
const RESOURCE_INDEX_BITS: u32 = 6;
const RESOURCE_INDEX_MASK: u64 = (1 << RESOURCE_INDEX_BITS) - 1;
const MAX_COLLECTION_ID: u64 = u64::MAX >> RESOURCE_INDEX_BITS;
static NEXT_COLLECTION_ID: AtomicU64 = AtomicU64::new(1);

/// A decoder-supported image encoding; bytes must carry the matching signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

/// An image slot scoped to one immutable [`ImageResources`] collection.
///
/// The collection component is part of equality and hashing so renderer caches
/// cannot confuse equal slot numbers from different documents/resource sets.
/// The low six bits encode the zero-based slot, matching the collection's hard
/// limit of 64 decoded images; the remaining bits provide a process-unique
/// collection identity without increasing the handle beyond eight bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageResourceId(NonZeroU64);

impl ImageResourceId {
    #[must_use]
    pub const fn get(self) -> u32 {
        ((self.0.get() & RESOURCE_INDEX_MASK) as u32) + 1
    }

    fn from_index(collection_id: u64, index: usize) -> Option<Self> {
        if collection_id == 0
            || collection_id > MAX_COLLECTION_ID
            || index >= MAX_IMAGES_PER_COLLECTION
        {
            return None;
        }
        let encoded = (collection_id << RESOURCE_INDEX_BITS) | u64::try_from(index).ok()?;
        NonZeroU64::new(encoded).map(Self)
    }

    const fn index(self) -> usize {
        (self.0.get() & RESOURCE_INDEX_MASK) as usize
    }

    const fn collection_id(self) -> u64 {
        self.0.get() >> RESOURCE_INDEX_BITS
    }
}

fn next_collection_id() -> u64 {
    NEXT_COLLECTION_ID
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            (current < MAX_COLLECTION_ID).then_some(current + 1)
        })
        .expect("image resource collection ID space exhausted")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageInfo {
    pub id: ImageResourceId,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedImage {
    width: u32,
    height: u32,
    rgba8: Arc<[u8]>,
}

impl DecodedImage {
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    #[must_use]
    pub fn rgba8(&self) -> &[u8] {
        &self.rgba8
    }

    #[must_use]
    pub fn decoded_bytes(&self) -> usize {
        self.rgba8.len()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageResources {
    collection_id: u64,
    images: Arc<[DecodedImage]>,
    sources: Arc<HashMap<Arc<str>, ImageResourceId>>,
    decoded_bytes: usize,
}

impl Default for ImageResources {
    fn default() -> Self {
        Self {
            collection_id: 0,
            images: Arc::from([]),
            sources: Arc::new(HashMap::new()),
            decoded_bytes: 0,
        }
    }
}

impl ImageResources {
    #[must_use]
    pub fn get(&self, id: ImageResourceId) -> Option<&DecodedImage> {
        (id.collection_id() == self.collection_id)
            .then(|| self.images.get(id.index()))
            .flatten()
    }

    #[must_use]
    pub fn resolve(&self, source: &str) -> Option<ImageInfo> {
        let id = *self.sources.get(source)?;
        let image = self.get(id)?;
        Some(ImageInfo {
            id,
            width: image.width,
            height: image.height,
        })
    }

    #[must_use]
    pub fn stats(&self) -> ImageResourceStats {
        ImageResourceStats {
            resource_count: self.images.len(),
            decoded_bytes: self.decoded_bytes,
        }
    }

    /// Reports retained image payload and table storage, excluding allocator/hash-bucket metadata.
    /// The snapshot may allocate a temporary pointer set to count shared pixel buffers once.
    #[must_use]
    pub fn memory_stats(&self) -> ImageResourceMemoryStats {
        let source_entry_capacity_bytes = self
            .sources
            .capacity()
            .saturating_mul(std::mem::size_of::<(Arc<str>, ImageResourceId)>());
        let source_key_payload_bytes = self
            .sources
            .keys()
            .map(|source| source.len())
            .fold(0usize, usize::saturating_add);
        let mut counted = HashSet::with_capacity(self.images.len());
        let decoded_pixel_bytes = self.images.iter().fold(0usize, |total, image| {
            if counted.insert(Arc::as_ptr(&image.rgba8)) {
                total.saturating_add(image.decoded_bytes())
            } else {
                total
            }
        });
        ImageResourceMemoryStats {
            image_record_table_bytes: self
                .images
                .len()
                .saturating_mul(std::mem::size_of::<DecodedImage>()),
            source_entry_capacity_bytes,
            source_key_payload_bytes,
            decoded_pixel_bytes,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageResourceStats {
    pub resource_count: usize,
    pub decoded_bytes: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageResourceMemoryStats {
    pub image_record_table_bytes: usize,
    /// A lower-bound estimate for entries; hash bucket/control storage is excluded.
    pub source_entry_capacity_bytes: usize,
    /// Sum of source-name lengths in this collection; other snapshots may share these strings.
    pub source_key_payload_bytes: usize,
    pub decoded_pixel_bytes: usize,
}

impl ImageResourceMemoryStats {
    #[must_use]
    pub fn accounted_bytes(self) -> usize {
        self.image_record_table_bytes
            .saturating_add(self.source_entry_capacity_bytes)
            .saturating_add(self.source_key_payload_bytes)
            .saturating_add(self.decoded_pixel_bytes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageError {
    UnsupportedFormat,
    FormatMismatch,
    InvalidData,
    SourceTooLarge,
    InputTooLarge,
    DimensionsTooLarge,
    DecodedImageTooLarge,
    ResourceLimit,
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::UnsupportedFormat => "image format is not PNG or JPEG",
            Self::FormatMismatch => "encoded image does not match its declared format",
            Self::InvalidData => "image data is invalid or unsupported",
            Self::SourceTooLarge => "image source identifier exceeds the byte limit",
            Self::InputTooLarge => "encoded image exceeds the input byte limit",
            Self::DimensionsTooLarge => "image dimensions exceed the per-axis limit",
            Self::DecodedImageTooLarge => "decoded image exceeds the byte limit",
            Self::ResourceLimit => "image resource collection exceeds its bound",
        })
    }
}

impl std::error::Error for ImageError {}

#[derive(Debug)]
pub struct ImageResourcesBuilder {
    collection_id: u64,
    images: Vec<DecodedImage>,
    sources: HashMap<Arc<str>, ImageResourceId>,
    decoded_bytes: usize,
}

impl Default for ImageResourcesBuilder {
    fn default() -> Self {
        Self {
            collection_id: next_collection_id(),
            images: Vec::new(),
            sources: HashMap::new(),
            decoded_bytes: 0,
        }
    }
}

impl ImageResourcesBuilder {
    /// Adds bounded encoded bytes after validating their declared format against the signature.
    pub fn push_encoded_with_format(
        &mut self,
        source: &str,
        declared_format: ImageFormat,
        bytes: &[u8],
    ) -> Result<ImageResourceId, ImageError> {
        if source.len() > MAX_IMAGE_SOURCE_BYTES {
            return Err(ImageError::SourceTooLarge);
        }
        if bytes.len() > MAX_ENCODED_IMAGE_BYTES {
            return Err(ImageError::InputTooLarge);
        }
        let actual_format = encoded_format(bytes).ok_or(ImageError::UnsupportedFormat)?;
        if actual_format != declared_format {
            return Err(ImageError::FormatMismatch);
        }
        if let Some(id) = self.sources.get(source) {
            return Ok(*id);
        }
        self.push_encoded(source, bytes)
    }

    pub fn push_encoded(
        &mut self,
        source: &str,
        bytes: &[u8],
    ) -> Result<ImageResourceId, ImageError> {
        if let Some(id) = self.sources.get(source) {
            return Ok(*id);
        }
        if source.len() > MAX_IMAGE_SOURCE_BYTES {
            return Err(ImageError::SourceTooLarge);
        }
        if bytes.len() > MAX_ENCODED_IMAGE_BYTES {
            return Err(ImageError::InputTooLarge);
        }
        if self.images.len() >= MAX_IMAGES_PER_COLLECTION {
            return Err(ImageError::ResourceLimit);
        }
        let image = decode(bytes)?;
        if self.decoded_bytes.saturating_add(image.decoded_bytes()) > MAX_TOTAL_DECODED_IMAGE_BYTES
        {
            return Err(ImageError::ResourceLimit);
        }
        let id = ImageResourceId::from_index(self.collection_id, self.images.len())
            .ok_or(ImageError::ResourceLimit)?;
        self.decoded_bytes += image.decoded_bytes();
        self.images.push(image);
        self.sources.insert(Arc::from(source), id);
        Ok(id)
    }

    /// Adds an image decoded by a caller-owned bounded worker.
    pub fn push_decoded(
        &mut self,
        source: &str,
        image: DecodedImage,
    ) -> Result<ImageResourceId, ImageError> {
        if source.len() > MAX_IMAGE_SOURCE_BYTES {
            return Err(ImageError::SourceTooLarge);
        }
        if let Some(id) = self.sources.get(source) {
            return Ok(*id);
        }
        if self.images.len() >= MAX_IMAGES_PER_COLLECTION {
            return Err(ImageError::ResourceLimit);
        }
        if self.decoded_bytes.saturating_add(image.decoded_bytes()) > MAX_TOTAL_DECODED_IMAGE_BYTES
        {
            return Err(ImageError::ResourceLimit);
        }
        let id = ImageResourceId::from_index(self.collection_id, self.images.len())
            .ok_or(ImageError::ResourceLimit)?;
        self.decoded_bytes += image.decoded_bytes();
        self.images.push(image);
        self.sources.insert(Arc::from(source), id);
        Ok(id)
    }

    /// Creates an immutable point-in-time view while leaving the builder available for later results.
    #[must_use]
    pub fn snapshot(&self) -> ImageResources {
        ImageResources {
            collection_id: self.collection_id,
            images: self.images.clone().into(),
            sources: Arc::new(self.sources.clone()),
            decoded_bytes: self.decoded_bytes,
        }
    }

    #[must_use]
    pub fn finish(self) -> ImageResources {
        ImageResources {
            collection_id: self.collection_id,
            images: self.images.into(),
            sources: Arc::new(self.sources),
            decoded_bytes: self.decoded_bytes,
        }
    }
}

/// Decodes one PNG or JPEG input while enforcing the image crate's byte and dimension limits.
pub fn decode_image(bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    if bytes.len() > MAX_ENCODED_IMAGE_BYTES {
        return Err(ImageError::InputTooLarge);
    }
    decode(bytes)
}

/// Decodes one input after checking its declared format against its encoded signature.
pub fn decode_image_with_format(
    bytes: &[u8],
    declared_format: ImageFormat,
) -> Result<DecodedImage, ImageError> {
    if bytes.len() > MAX_ENCODED_IMAGE_BYTES {
        return Err(ImageError::InputTooLarge);
    }
    let actual_format = encoded_format(bytes).ok_or(ImageError::UnsupportedFormat)?;
    if actual_format != declared_format {
        return Err(ImageError::FormatMismatch);
    }
    decode(bytes)
}

fn decode(bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    match encoded_format(bytes).ok_or(ImageError::UnsupportedFormat)? {
        ImageFormat::Png => decode_png(bytes),
        ImageFormat::Jpeg => decode_jpeg(bytes),
    }
}

fn encoded_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageFormat::Png)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        Some(ImageFormat::Jpeg)
    } else {
        None
    }
}

fn checked_output_size(width: u32, height: u32) -> Result<usize, ImageError> {
    if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return Err(ImageError::DimensionsTooLarge);
    }
    let bytes = usize::try_from(width)
        .ok()
        .and_then(|width| {
            usize::try_from(height)
                .ok()
                .and_then(|height| width.checked_mul(height))
        })
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(ImageError::DecodedImageTooLarge)?;
    if bytes > MAX_IMAGE_BYTES {
        return Err(ImageError::DecodedImageTooLarge);
    }
    Ok(bytes)
}

fn decode_png(bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    let limits = png::Limits {
        bytes: MAX_IMAGE_BYTES,
    };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::ALPHA | png::Transformations::STRIP_16,
    );
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let mut reader = decoder.read_info().map_err(|_| ImageError::InvalidData)?;
    let (width, height) = (reader.info().width, reader.info().height);
    let expected_size = checked_output_size(width, height)?;
    let output_size = reader
        .output_buffer_size()
        .ok_or(ImageError::DecodedImageTooLarge)?;
    if output_size > MAX_IMAGE_BYTES || output_size > expected_size {
        return Err(ImageError::DecodedImageTooLarge);
    }
    let mut input = vec![0; output_size];
    let info = reader
        .next_frame(&mut input)
        .map_err(|_| ImageError::InvalidData)?;
    let output_size = checked_output_size(info.width, info.height)?;
    let pixel_size = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err(ImageError::InvalidData),
    };
    if info.bit_depth != png::BitDepth::Eight
        || info.line_size < info.width as usize * pixel_size
        || info.buffer_size() > input.len()
    {
        return Err(ImageError::InvalidData);
    }
    let mut rgba = Vec::with_capacity(output_size);
    for row in input[..info.buffer_size()].chunks_exact(info.line_size) {
        for pixel in row.chunks_exact(pixel_size).take(info.width as usize) {
            match info.color_type {
                png::ColorType::Grayscale => {
                    rgba.extend_from_slice(&[pixel[0], pixel[0], pixel[0], 255])
                }
                png::ColorType::GrayscaleAlpha => {
                    rgba.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]])
                }
                png::ColorType::Rgb => rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]),
                png::ColorType::Rgba => rgba.extend_from_slice(pixel),
                png::ColorType::Indexed => return Err(ImageError::InvalidData),
            }
        }
    }
    if rgba.len() != output_size {
        return Err(ImageError::InvalidData);
    }
    Ok(DecodedImage {
        width: info.width,
        height: info.height,
        rgba8: Arc::from(rgba.into_boxed_slice()),
    })
}

fn decode_jpeg(bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;

    let options = DecoderOptions::new_safe()
        .set_max_width(MAX_IMAGE_DIMENSION as usize)
        .set_max_height(MAX_IMAGE_DIMENSION as usize)
        .jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(
        zune_jpeg::zune_core::bytestream::ZCursor::new(bytes),
        options,
    );
    decoder
        .decode_headers()
        .map_err(|_| ImageError::InvalidData)?;
    let (width, height) = decoder.dimensions().ok_or(ImageError::InvalidData)?;
    let output_size = checked_output_size(width as u32, height as u32)?;
    if decoder.output_buffer_size() != Some(output_size) {
        return Err(ImageError::DecodedImageTooLarge);
    }
    let rgba = decoder.decode().map_err(|_| ImageError::InvalidData)?;
    if rgba.len() != output_size {
        return Err(ImageError::InvalidData);
    }
    Ok(DecodedImage {
        width: width as u32,
        height: height as u32,
        rgba8: Arc::from(rgba.into_boxed_slice()),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Arc;

    use super::{
        DecodedImage, ImageError, ImageFormat, ImageResourceId, ImageResourcesBuilder,
        MAX_IMAGE_SOURCE_BYTES, MAX_IMAGES_PER_COLLECTION, decode_image_with_format,
    };

    fn tiny_png() -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer
                .write_image_data(&[255, 0, 0, 255, 0, 255, 0, 128])
                .unwrap();
        }
        bytes
    }

    #[test]
    fn decodes_png_to_bounded_immutable_rgba_resources() {
        let mut builder = ImageResourcesBuilder::default();
        let id = builder
            .push_encoded("memory:red-green.png", &tiny_png())
            .unwrap();
        let resources = builder.finish();
        let image = resources.get(id).unwrap();
        assert_eq!((image.width(), image.height()), (2, 1));
        assert_eq!(image.rgba8(), &[255, 0, 0, 255, 0, 255, 0, 128]);
        assert_eq!(resources.resolve("memory:red-green.png").unwrap().id, id);
        assert_eq!(resources.stats().decoded_bytes, 8);
        let memory = resources.memory_stats();
        assert_eq!(memory.decoded_pixel_bytes, 8);
        assert_eq!(
            memory.image_record_table_bytes,
            std::mem::size_of::<DecodedImage>()
        );
        assert!(
            memory.source_entry_capacity_bytes
                >= std::mem::size_of::<(Box<str>, ImageResourceId)>()
        );
        assert_eq!(
            memory.source_key_payload_bytes,
            "memory:red-green.png".len()
        );
    }

    #[test]
    fn rejects_unsupported_and_over_dimension_png_inputs_before_frame_decode() {
        let mut builder = ImageResourcesBuilder::default();
        assert_eq!(
            builder.push_encoded("memory:unknown", b"not an image"),
            Err(ImageError::UnsupportedFormat)
        );

        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 5000, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&vec![255; 5000 * 4]).unwrap();
        }
        assert_eq!(
            builder.push_encoded("memory:too-wide.png", &bytes),
            Err(ImageError::DimensionsTooLarge)
        );
    }

    #[test]
    fn decodes_jpeg_fixture_to_rgba_with_intrinsic_dimensions() {
        let mut builder = ImageResourcesBuilder::default();
        let id = builder
            .push_encoded(
                "memory:intrinsic.jpg",
                include_bytes!("../../../tests/fixtures/intrinsic.jpg"),
            )
            .unwrap();
        let resources = builder.finish();
        let image = resources.get(id).unwrap();
        assert_eq!((image.width(), image.height()), (32, 16));
        assert_eq!(image.rgba8().len(), 32 * 16 * 4);
        assert!(image.rgba8().chunks_exact(4).all(|pixel| pixel[3] == 255));
        assert_eq!(resources.resolve("memory:intrinsic.jpg").unwrap().id, id);
    }

    #[test]
    fn declared_image_format_must_match_the_encoded_signature() {
        let mut builder = ImageResourcesBuilder::default();
        assert_eq!(
            builder.push_encoded_with_format(
                "memory:mismatch.png",
                ImageFormat::Png,
                include_bytes!("../../../tests/fixtures/intrinsic.jpg"),
            ),
            Err(ImageError::FormatMismatch)
        );

        let id = builder
            .push_encoded_with_format("memory:valid.png", ImageFormat::Png, &tiny_png())
            .unwrap();
        assert_eq!(id.get(), 1);
        assert_eq!(
            builder.push_encoded_with_format("memory:valid.png", ImageFormat::Jpeg, &tiny_png()),
            Err(ImageError::FormatMismatch)
        );
        assert_eq!(builder.finish().stats().resource_count, 1);
    }

    #[test]
    fn decoded_images_publish_immutable_snapshots_with_stable_collection_ids() {
        let bytes = tiny_png();
        let decoded = decode_image_with_format(&bytes, ImageFormat::Png).unwrap();
        let mut builder = ImageResourcesBuilder::default();
        let first_id = builder.push_decoded("memory:first", decoded).unwrap();
        let first_snapshot = builder.snapshot();

        let decoded = decode_image_with_format(&bytes, ImageFormat::Png).unwrap();
        let second_id = builder.push_decoded("memory:second", decoded).unwrap();
        let second_snapshot = builder.snapshot();

        assert_eq!(first_id.get(), 1);
        assert_eq!(second_id.get(), 2);
        assert_eq!(first_snapshot.resolve("memory:first").unwrap().id, first_id);
        assert!(first_snapshot.resolve("memory:second").is_none());
        assert_eq!(
            second_snapshot.resolve("memory:first").unwrap().id,
            first_id
        );
        assert_eq!(
            second_snapshot.resolve("memory:second").unwrap().id,
            second_id
        );
    }

    #[test]
    fn retained_snapshots_share_source_name_payloads() {
        let decoded = decode_image_with_format(&tiny_png(), ImageFormat::Png).unwrap();
        let mut builder = ImageResourcesBuilder::default();
        let mut snapshots = Vec::with_capacity(MAX_IMAGES_PER_COLLECTION);
        let mut source_names = Vec::with_capacity(MAX_IMAGES_PER_COLLECTION);
        for index in 0..MAX_IMAGES_PER_COLLECTION {
            let suffix = format!("{index:08}");
            let source = format!(
                "{}{suffix}",
                "x".repeat(MAX_IMAGE_SOURCE_BYTES - suffix.len())
            );
            builder.push_decoded(&source, decoded.clone()).unwrap();
            source_names.push(source);
            snapshots.push(builder.snapshot());
        }

        let mut unique_source_keys = HashSet::with_capacity(MAX_IMAGES_PER_COLLECTION);
        for snapshot in &snapshots {
            for source in snapshot.sources.keys() {
                unique_source_keys.insert(Arc::as_ptr(source) as *const ());
            }
        }
        assert_eq!(unique_source_keys.len(), MAX_IMAGES_PER_COLLECTION);

        for (index, source) in source_names.iter().enumerate() {
            let first_snapshot = &snapshots[index];
            let first_key = first_snapshot
                .sources
                .get_key_value(source.as_str())
                .unwrap()
                .0;
            for snapshot in snapshots.iter().skip(index) {
                let retained_key = snapshot.sources.get_key_value(source.as_str()).unwrap().0;
                assert!(Arc::ptr_eq(first_key, retained_key));
            }
        }
        assert_eq!(
            snapshots
                .last()
                .unwrap()
                .memory_stats()
                .source_key_payload_bytes,
            MAX_IMAGES_PER_COLLECTION * MAX_IMAGE_SOURCE_BYTES
        );
    }

    #[test]
    fn memory_stats_count_shared_pixel_backing_once() {
        let decoded = decode_image_with_format(&tiny_png(), ImageFormat::Png).unwrap();
        let mut builder = ImageResourcesBuilder::default();
        builder.push_decoded("memory:one", decoded.clone()).unwrap();
        builder.push_decoded("memory:two", decoded).unwrap();
        let resources = builder.finish();

        assert_eq!(resources.stats().decoded_bytes, 16);
        assert_eq!(resources.memory_stats().decoded_pixel_bytes, 8);
    }

    #[test]
    fn duplicate_sources_share_resources_and_source_names_are_bounded() {
        let mut builder = ImageResourcesBuilder::default();
        let bytes = tiny_png();
        let id = builder.push_encoded("memory:shared", &bytes).unwrap();
        assert_eq!(builder.push_encoded("memory:shared", b"ignored"), Ok(id));
        assert_eq!(
            builder.push_encoded(&"x".repeat(MAX_IMAGE_SOURCE_BYTES + 1), &bytes),
            Err(ImageError::SourceTooLarge)
        );
        assert_eq!(builder.finish().stats().resource_count, 1);
    }

    #[test]
    fn resource_ids_are_scoped_to_their_immutable_collection() {
        let bytes = tiny_png();
        let mut first = ImageResourcesBuilder::default();
        let first_id = first.push_encoded("memory:first", &bytes).unwrap();
        let first = first.finish();
        let mut second = ImageResourcesBuilder::default();
        let second_id = second.push_encoded("memory:second", &bytes).unwrap();
        let second = second.finish();

        assert_eq!(first_id.get(), 1);
        assert_eq!(second_id.get(), 1);
        assert_ne!(first_id, second_id);
        assert!(first.get(first_id).is_some());
        assert!(second.get(second_id).is_some());
        assert!(first.get(second_id).is_none());
        assert!(second.get(first_id).is_none());
    }
}
