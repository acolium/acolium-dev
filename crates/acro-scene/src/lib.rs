#![forbid(unsafe_code)]
//! Retained-scene boundary between document paint and GPU backends.

use acro_geometry::Point;
use acro_image::{DecodedImage, ImageResourceId, ImageResourceStats, ImageResources};
use acro_paint::LinkHitRegion;
use acro_paint::{DisplayCommand, DisplayList};
use acro_style::Color;
use acro_text::{ShapedText, ShapedTextId, TextResourceId, TextResources};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct SceneGeneration(u64);

impl SceneGeneration {
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneResourceStats {
    pub command_count: usize,
    pub command_capacity: usize,
    pub link_hit_region_count: usize,
    pub link_hit_region_capacity: usize,
    pub text_resource_count: usize,
    pub text_source_bytes: usize,
    pub text_source_capacity_bytes: usize,
    pub shaped_text_count: usize,
    pub shaped_glyph_count: usize,
    pub image_resource_count: usize,
    pub image_decoded_bytes: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    generation: SceneGeneration,
    commands: Vec<DisplayCommand>,
    text_sources: TextResources,
    image_resources: ImageResources,
    link_hit_regions: Vec<LinkHitRegion>,
}

impl Scene {
    #[must_use]
    pub const fn generation(&self) -> SceneGeneration {
        self.generation
    }

    #[must_use]
    pub fn commands(&self) -> &[DisplayCommand] {
        &self.commands
    }

    #[must_use]
    pub fn text_source(&self, id: TextResourceId) -> Option<&str> {
        self.text_sources.source(id)
    }

    #[must_use]
    pub fn shaped_text(&self, id: ShapedTextId) -> Option<&ShapedText> {
        self.text_sources.shaped_text(id)
    }

    #[must_use]
    pub fn image_resource(&self, id: ImageResourceId) -> Option<&DecodedImage> {
        self.image_resources.get(id)
    }

    #[must_use]
    pub fn link_hit_regions(&self) -> &[LinkHitRegion] {
        &self.link_hit_regions
    }

    #[must_use]
    pub fn hit_test_link_region(
        &self,
        point: Point,
        scroll_offset: Point,
    ) -> Option<&LinkHitRegion> {
        let document_point = Point::new(point.x + scroll_offset.x, point.y + scroll_offset.y);
        self.link_hit_regions
            .iter()
            .rev()
            .find(|region| region.rect.contains(document_point))
    }

    #[must_use]
    pub fn hit_test_link(&self, point: Point, scroll_offset: Point) -> Option<&str> {
        self.hit_test_link_region(point, scroll_offset)
            .map(|region| region.target.as_ref())
    }

    #[must_use]
    pub fn canvas_background(&self) -> Color {
        match self.commands.first() {
            Some(DisplayCommand::ClearCanvas { color }) => *color,
            _ => Color::WHITE,
        }
    }

    #[must_use]
    pub fn text_resource_stats(&self) -> acro_text::TextResourceStats {
        self.text_sources.stats()
    }

    #[must_use]
    pub fn image_resource_stats(&self) -> ImageResourceStats {
        self.image_resources.stats()
    }

    #[must_use]
    pub fn resource_stats(&self) -> SceneResourceStats {
        let text = self.text_sources.stats();
        let images = self.image_resources.stats();
        SceneResourceStats {
            command_count: self.commands.len(),
            command_capacity: self.commands.capacity(),
            link_hit_region_count: self.link_hit_regions.len(),
            link_hit_region_capacity: self.link_hit_regions.capacity(),
            text_resource_count: text.resource_count,
            text_source_bytes: text.source_bytes,
            text_source_capacity_bytes: text.source_capacity_bytes,
            shaped_text_count: text.shaped_text_count,
            shaped_glyph_count: text.shaped_glyph_count,
            image_resource_count: images.resource_count,
            image_decoded_bytes: images.decoded_bytes,
        }
    }

    /// Reports only scene-owned command/link buffers. Text and image tables are shared with the
    /// display list and must be counted by the owner of the underlying resource collection.
    #[must_use]
    pub fn memory_stats(&self) -> SceneMemoryStats {
        SceneMemoryStats {
            command_capacity_bytes: self
                .commands
                .capacity()
                .saturating_mul(std::mem::size_of::<DisplayCommand>()),
            link_region_capacity_bytes: self
                .link_hit_regions
                .capacity()
                .saturating_mul(std::mem::size_of::<LinkHitRegion>()),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Reuses the scene command allocation while replacing document paint.
    ///
    /// This is intentionally the simplest retained boundary. Later damage and
    /// diffing can replace the copy policy without changing GPU-facing ownership.
    pub fn replace(&mut self, display_list: &DisplayList) -> SceneGeneration {
        self.commands.clear();
        self.commands.extend_from_slice(&display_list.commands);
        self.text_sources = display_list.text_sources.clone();
        self.image_resources = display_list.image_resources.clone();
        self.link_hit_regions.clear();
        self.link_hit_regions
            .extend_from_slice(&display_list.link_hit_regions);
        self.generation.0 = self.generation.0.wrapping_add(1);
        self.generation
    }

    /// Trims retained command capacity after a document/tab has become inactive.
    pub fn shrink_to_fit(&mut self) {
        self.commands.shrink_to_fit();
        self.link_hit_regions.shrink_to_fit();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneMemoryStats {
    pub command_capacity_bytes: usize,
    pub link_region_capacity_bytes: usize,
}

impl SceneMemoryStats {
    #[must_use]
    pub fn accounted_bytes(self) -> usize {
        self.command_capacity_bytes
            .saturating_add(self.link_region_capacity_bytes)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use acro_foundation::NodeId;
    use acro_geometry::{Point, Rect};
    use acro_paint::{DisplayList, LinkHitRegion};

    use super::Scene;

    #[test]
    fn replacing_scene_advances_generation_and_reuses_boundary() {
        let mut scene = Scene::default();
        let first = scene.replace(&DisplayList::default());
        let second = scene.replace(&DisplayList::default());
        assert!(second > first);
    }

    #[test]
    fn repeated_equal_scene_replacements_keep_retained_capacities_stable() {
        let display_list = DisplayList {
            commands: vec![
                acro_paint::DisplayCommand::ClearCanvas {
                    color: acro_style::Color::WHITE,
                },
                acro_paint::DisplayCommand::FillRect {
                    rect: Rect::new(0.0, 0.0, 10.0, 10.0),
                    color: acro_style::Color::BLACK,
                },
            ],
            link_hit_regions: vec![LinkHitRegion {
                target_node: NodeId::from_index(0).unwrap(),
                rect: Rect::new(1.0, 1.0, 4.0, 4.0),
                target: Arc::from("/same"),
            }],
            ..DisplayList::default()
        };
        let mut scene = Scene::default();
        let mut expected = None;

        for _ in 0..32 {
            scene.replace(&display_list);
            let stats = scene.resource_stats();
            if let Some(expected) = expected {
                assert_eq!(stats, expected);
            } else {
                expected = Some(stats);
            }
        }
    }

    #[test]
    fn link_hit_testing_uses_logical_document_coordinates_and_replaces_regions() {
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            link_hit_regions: vec![LinkHitRegion {
                target_node: NodeId::from_index(0).unwrap(),
                rect: Rect::new(10.0, 20.0, 40.0, 16.0),
                target: Arc::from("/local"),
            }],
            ..DisplayList::default()
        });

        assert_eq!(
            scene.hit_test_link(Point::new(15.0, 10.0), Point::new(0.0, 10.0)),
            Some("/local")
        );
        assert_eq!(
            scene.hit_test_link(Point::new(50.0, 10.0), Point::new(0.0, 10.0)),
            None
        );

        scene.replace(&DisplayList::default());
        assert!(scene.link_hit_regions().is_empty());
    }
}
