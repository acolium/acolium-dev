#![forbid(unsafe_code)]
//! Retained-scene boundary between document paint and GPU backends.

use acro_paint::{DisplayCommand, DisplayList};
use acro_style::Color;
use acro_text::{TextResourceId, TextResources};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct SceneGeneration(u64);

impl SceneGeneration {
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    generation: SceneGeneration,
    commands: Vec<DisplayCommand>,
    text_sources: TextResources,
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
        self.generation.0 = self.generation.0.wrapping_add(1);
        self.generation
    }

    /// Trims retained command capacity after a document/tab has become inactive.
    pub fn shrink_to_fit(&mut self) {
        self.commands.shrink_to_fit();
    }
}

#[cfg(test)]
mod tests {
    use acro_paint::DisplayList;

    use super::Scene;

    #[test]
    fn replacing_scene_advances_generation_and_reuses_boundary() {
        let mut scene = Scene::default();
        let first = scene.replace(&DisplayList::default());
        let second = scene.replace(&DisplayList::default());
        assert!(second > first);
    }
}
