use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use acro_geometry::Size;
use acro_html::parse;
use acro_layout::{TextMeasurer, layout_document};
use acro_style::compute_styles;
use acro_text::{FontFaceId, ShapedGlyph, ShapedRun, ShapedText, TextDirection, TextRange};

struct FixedMeasurer;

impl TextMeasurer for FixedMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Size {
        Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
    }
}

struct ClusterShapedMeasurer;

impl TextMeasurer for ClusterShapedMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Size {
        Size::new(text.chars().count() as f32 * 8.0, font_size)
    }

    fn shape_styled(
        &self,
        text: &str,
        font_size: f32,
        _font_weight: u16,
        _italic: bool,
        direction: TextDirection,
    ) -> Option<Arc<ShapedText>> {
        let glyphs = text
            .char_indices()
            .enumerate()
            .map(|(index, (start, character))| ShapedGlyph {
                glyph_id: index as u32 + 1,
                cluster: TextRange {
                    start: u32::try_from(start).unwrap_or(u32::MAX),
                    len: character.len_utf8() as u32,
                },
                x_advance: 8.0,
                x_offset: 0.0,
                y_offset: 0.0,
            })
            .collect::<Vec<_>>();
        Some(Arc::new(ShapedText {
            advance: glyphs.len() as f32 * 8.0,
            line_height: font_size,
            ascent: font_size * 0.75,
            descent: font_size * 0.25,
            primary_ascent: font_size * 0.75,
            primary_descent: font_size * 0.25,
            runs: vec![ShapedRun {
                font_face: FontFaceId::new(1)?,
                direction,
                source_range: TextRange {
                    start: 0,
                    len: u32::try_from(text.len()).ok()?,
                },
                glyphs,
            }],
        }))
    }
}

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort_unstable();
    values[values.len() / 2]
}

fn source_bytes(pattern: &str, target_bytes: usize) -> String {
    let mut text = String::with_capacity(target_bytes);
    while text.len() + pattern.len() <= target_bytes {
        text.push_str(pattern);
    }
    for character in pattern.chars() {
        if text.len() + character.len_utf8() > target_bytes {
            break;
        }
        text.push(character);
    }
    text
}

fn fragmented_japanese(target_bytes: usize) -> (String, usize) {
    let repetitions = target_bytes / "日本".len();
    let mut markup = String::with_capacity(repetitions * "<span>日本</span>".len());
    for _ in 0..repetitions {
        markup.push_str("<span>日本</span>");
    }
    (markup, repetitions * "日本".len())
}

fn run_case(alignment: &str, target_bytes: usize) {
    let fragmented_workload = alignment.starts_with("fragmented-");
    let shaped_workload = alignment.contains("shaped") || alignment.contains("inter-character");
    let (content, source_text_bytes) = if fragmented_workload {
        fragmented_japanese(target_bytes)
    } else {
        let text = source_bytes(
            if shaped_workload {
                "日本語の文字間隔を行ごとに調整します。"
            } else {
                "Acrolium distributes word spaces across eligible lines. "
            },
            target_bytes,
        );
        let source_text_bytes = text.len();
        (text, source_text_bytes)
    };
    let alignment_declarations = match alignment {
        "last-justify" => "text-align:left;text-align-last:justify".to_owned(),
        "none-justify" => "text-align:justify;text-justify:none".to_owned(),
        "inter-character" => "text-align:justify;text-justify:inter-character".to_owned(),
        "shaped-left" => "text-align:left".to_owned(),
        "fragmented-inter-character" => {
            "text-align:left;text-align-last:justify;text-justify:inter-character".to_owned()
        }
        "fragmented-shaped-left" => "text-align:left".to_owned(),
        _ => format!("text-align:{alignment}"),
    };
    let layout_width = if fragmented_workload {
        source_text_bytes as f32 * 3.0
    } else {
        320.0
    };
    let source =
        format!("<div style='width:{layout_width}px;{alignment_declarations}'>{content}</div>");
    let document = parse(&source).unwrap();
    let styles = compute_styles(&document);
    let fixed_measurer = FixedMeasurer;
    let shaped_measurer = ClusterShapedMeasurer;
    let measurer: &dyn TextMeasurer = if shaped_workload {
        &shaped_measurer
    } else {
        &fixed_measurer
    };
    let iterations = if fragmented_workload {
        if target_bytes <= 4_096 { 4 } else { 1 }
    } else if target_bytes <= 4_096 {
        16
    } else {
        4
    };

    for _ in 0..2 {
        black_box(
            layout_document(
                &document,
                &styles,
                Size::new(layout_width, 20_000.0),
                measurer,
            )
            .unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut fragment_count = 0;
    let mut justify_scratch_bytes = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout = layout_document(
                &document,
                &styles,
                Size::new(layout_width, 20_000.0),
                measurer,
            )
            .unwrap();
            fragment_count = layout.text.len();
            justify_scratch_bytes = layout.peak_justify_opportunity_capacity_bytes;
            let checksum = layout.text.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((
                layout.content_size,
                fragment_count,
                justify_scratch_bytes,
                checksum,
            ));
        }
        samples.push(started.elapsed() / iterations);
    }

    println!(
        "{alignment},{},{fragment_count},{justify_scratch_bytes},{:.3}",
        source_text_bytes,
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn main() {
    println!(
        "alignment,source_bytes,text_fragments,justify_scratch_bytes,median_microseconds_per_layout"
    );
    for target_bytes in [4_096, 32_768] {
        run_case("left", target_bytes);
        run_case("justify", target_bytes);
        run_case("last-justify", target_bytes);
        run_case("none-justify", target_bytes);
        run_case("shaped-left", target_bytes);
        run_case("inter-character", target_bytes);
        run_case("fragmented-shaped-left", target_bytes);
        run_case("fragmented-inter-character", target_bytes);
    }
}
