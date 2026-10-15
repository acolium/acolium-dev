#![forbid(unsafe_code)]
//! Backend-neutral paint command generation.

use acro_geometry::{Point, Rect};
use acro_layout::{LayoutOutput, TextRange};
use acro_style::Color;
use acro_text::{TextResourceId, TextResources};

#[derive(Clone, Debug, PartialEq)]
pub enum DisplayCommand {
    ClearCanvas {
        color: Color,
    },
    FillRect {
        rect: Rect,
        color: Color,
    },
    DrawText {
        source: TextResourceId,
        range: TextRange,
        origin: Point,
        color: Color,
        font_size: f32,
        font_weight: u16,
        italic: bool,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayList {
    pub commands: Vec<DisplayCommand>,
    pub text_sources: TextResources,
}

impl DisplayList {
    #[must_use]
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

#[must_use]
pub fn build_display_list(layout: &LayoutOutput) -> DisplayList {
    let mut commands = Vec::with_capacity(1 + layout.boxes.len() + layout.text.len());
    commands.push(DisplayCommand::ClearCanvas {
        color: Color::WHITE,
    });

    for fragment in &layout.boxes {
        if fragment.background.a != 0 && fragment.rect.size.height > 0.0 {
            commands.push(DisplayCommand::FillRect {
                rect: fragment.rect,
                color: fragment.background,
            });
        }
    }

    for fragment in &layout.text {
        commands.push(DisplayCommand::DrawText {
            source: fragment.source,
            range: fragment.range,
            origin: fragment.rect.origin,
            color: fragment.color,
            font_size: fragment.font_size,
            font_weight: fragment.font_weight,
            italic: fragment.italic,
        });
    }

    DisplayList {
        commands,
        text_sources: layout.text_sources.clone(),
    }
}
