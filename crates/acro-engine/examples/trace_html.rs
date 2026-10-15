use std::{env, fs, process::ExitCode};

use acro_engine::render_html;
use acro_geometry::Size;
use acro_layout::TextMeasurer;

struct DevelopmentMeasurer;

impl TextMeasurer for DevelopmentMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Size {
        Size::new(
            text.chars().count() as f32 * font_size * 0.5,
            font_size * 1.2,
        )
    }
}

fn main() -> ExitCode {
    let Some(path) = env::args().nth(1) else {
        eprintln!("usage: trace_html <html-file>");
        return ExitCode::from(2);
    };
    let source = match fs::read_to_string(&path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("failed to read {path}: {error}");
            return ExitCode::from(1);
        }
    };

    match render_html(&source, Size::new(800.0, 600.0), &DevelopmentMeasurer) {
        Ok(output) => {
            println!("nodes={}", output.document.len());
            println!("style_records={}", output.styles.len());
            println!("box_fragments={}", output.layout.boxes.len());
            println!("text_fragments={}", output.layout.text.len());
            println!("content_height={:.1}", output.layout.content_size.height);
            println!("paint_commands={}", output.display_list.len());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("render failed: {error:?}");
            ExitCode::from(1)
        }
    }
}
