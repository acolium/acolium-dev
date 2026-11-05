use std::hint::black_box;
use std::time::{Duration, Instant};

use acro_geometry::Size;
use acro_html::parse;
use acro_layout::{TextMeasurer, layout_document};
use acro_style::compute_styles;

struct FixedMeasurer;

impl TextMeasurer for FixedMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Size {
        Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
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

fn run_case(alignment: &str, target_bytes: usize) {
    let text = source_bytes(
        "Acrolium distributes word spaces across eligible lines. ",
        target_bytes,
    );
    let alignment_declarations = match alignment {
        "last-justify" => "text-align:left;text-align-last:justify".to_owned(),
        "none-justify" => "text-align:justify;text-justify:none".to_owned(),
        _ => format!("text-align:{alignment}"),
    };
    let source = format!("<div style='width:320px;{alignment_declarations}'>{text}</div>");
    let document = parse(&source).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    let iterations = if target_bytes <= 4_096 { 16 } else { 4 };

    for _ in 0..2 {
        black_box(
            layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut fragment_count = 0;
    let mut justify_scratch_bytes = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap();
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
        "{alignment},{target_bytes},{fragment_count},{justify_scratch_bytes},{:.3}",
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
    }
}
