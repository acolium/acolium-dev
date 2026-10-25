use std::hint::black_box;
use std::mem::size_of;
use std::time::{Duration, Instant};

use acro_geometry::Size;
use acro_html::parse;
use acro_layout::{TextMeasurer, layout_document};
use acro_style::{ComputedStyle, compute_styles};

struct FixedMeasurer;

impl TextMeasurer for FixedMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Size {
        Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
    }
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn run_case(
    case: &str,
    display: &str,
    definite_height: bool,
    gap: bool,
    grow: bool,
    wrapped: bool,
    item_count: usize,
) {
    let height = if definite_height { "height:40px;" } else { "" };
    let gap = if gap { "gap:8px;" } else { "" };
    let width = if wrapped {
        120
    } else if grow {
        item_count * 16 + 200
    } else {
        400
    };
    let wrap = if wrapped { "flex-wrap:wrap;" } else { "" };
    let mut source = format!(
        "<div style='display:{display};width:{width}px;{height}{wrap}{gap}justify-content:space-between'>"
    );
    for _ in 0..item_count {
        source.push_str(if grow {
            "<div style='width:12px;height:8px;flex-grow:1'></div>"
        } else {
            "<div style='width:12px;height:8px'></div>"
        });
    }
    source.push_str("</div>");
    let source_bytes = source.len();
    let document = parse(&source).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    let iterations = match item_count {
        0..=16 => 20,
        17..=64 => 8,
        _ => 2,
    };

    for _ in 0..2 {
        black_box(
            layout_document(&document, &styles, Size::new(800.0, 20_000.0), &measurer).unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut box_count = 0;
    let mut flex_item_capacity_bytes = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout = layout_document(
                &document,
                &styles,
                Size::new(width.max(800) as f32, 20_000.0),
                &measurer,
            )
            .unwrap();
            box_count = layout.boxes.len();
            flex_item_capacity_bytes = layout.peak_flex_item_capacity_bytes;
            let checksum = layout.boxes.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((layout.content_size, box_count, checksum));
        }
        samples.push(started.elapsed() / iterations);
    }
    println!(
        "{case},{item_count},{source_bytes},{box_count},{flex_item_capacity_bytes},{:.3}",
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn main() {
    println!("# computed_style_bytes={}", size_of::<ComputedStyle>());
    println!(
        "case,item_count,source_bytes,box_count,flex_item_capacity_bytes,median_microseconds_per_layout"
    );
    for item_count in [8, 32, 128] {
        run_case("block", "block", true, false, false, false, item_count);
        run_case(
            "flex-definite",
            "flex",
            true,
            false,
            false,
            false,
            item_count,
        );
        run_case("flex-auto", "flex", false, false, false, false, item_count);
        run_case("flex-gap", "flex", true, true, false, false, item_count);
        run_case("flex-wrap", "flex", false, false, false, true, item_count);
        run_case(
            "flex-wrap-gap",
            "flex",
            false,
            true,
            false,
            true,
            item_count,
        );
        run_case("flex-grow", "flex", true, false, true, false, item_count);
    }
}
