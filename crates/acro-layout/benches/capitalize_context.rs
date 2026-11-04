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

fn measure(markup: &str) -> (usize, usize, usize, Duration) {
    let document = parse(markup).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    for _ in 0..3 {
        black_box(
            layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut text_fragments = 0;
    let mut context_capacity_bytes = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..24 {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap();
            text_fragments = layout.text.len();
            context_capacity_bytes = layout.peak_text_transform_context_capacity_bytes;
            let checksum = layout.text.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.range.start))
                    .wrapping_add(u64::from(fragment.range.len))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((layout.content_size, checksum));
        }
        samples.push(started.elapsed() / 24);
    }
    (
        document.len(),
        text_fragments,
        context_capacity_bytes,
        median(samples),
    )
}

fn main() {
    let mut body = String::new();
    for _ in 0..128 {
        body.push_str("word<span>boundary</span> 123<span>abc</span> ");
    }
    let plain = format!("<style>div{{width:320px}}</style><div>{body}</div>");
    let capitalize =
        format!("<style>div{{width:320px;text-transform:capitalize}}</style><div>{body}</div>");
    let (plain_nodes, plain_fragments, plain_context_bytes, plain_median) = measure(&plain);
    let (capitalize_nodes, capitalize_fragments, capitalize_context_bytes, capitalize_median) =
        measure(&capitalize);

    println!(
        "mode,source_bytes,dom_nodes,text_fragments,context_capacity_bytes,median_microseconds_per_layout"
    );
    println!(
        "none,{},{},{},{},{:.3}",
        plain.len(),
        plain_nodes,
        plain_fragments,
        plain_context_bytes,
        plain_median.as_secs_f64() * 1_000_000.0,
    );
    println!(
        "capitalize,{},{},{},{},{:.3}",
        capitalize.len(),
        capitalize_nodes,
        capitalize_fragments,
        capitalize_context_bytes,
        capitalize_median.as_secs_f64() * 1_000_000.0,
    );
}
