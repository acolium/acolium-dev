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

fn measure(
    language: &str,
    transform: &str,
    body: &str,
) -> (usize, usize, usize, usize, usize, Duration) {
    let markup = format!(
        "<style>div{{width:320px;text-transform:{transform}}}</style><div lang='{language}'>{body}</div>"
    );
    let source_bytes = markup.len();
    let document = parse(&markup).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    for _ in 0..3 {
        black_box(
            layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut text_fragments = 0;
    let mut rendered_source_bytes = 0;
    let mut transform_context_capacity_bytes = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..24 {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap();
            text_fragments = layout.text.len();
            rendered_source_bytes = layout.copy_text_nodes.iter().fold(0usize, |sum, copy| {
                sum.saturating_add(
                    layout
                        .text_sources
                        .rendered_source(copy.source)
                        .unwrap()
                        .len(),
                )
            });
            transform_context_capacity_bytes = layout.peak_text_transform_context_capacity_bytes;
            let checksum = layout.text.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.range.start))
                    .wrapping_add(u64::from(fragment.range.len))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((layout.content_size, rendered_source_bytes, checksum));
        }
        samples.push(started.elapsed() / 24);
    }
    (
        source_bytes,
        document.len(),
        text_fragments,
        rendered_source_bytes,
        transform_context_capacity_bytes,
        median(samples),
    )
}

fn main() {
    println!(
        "language,transform,source_bytes,dom_nodes,text_fragments,rendered_source_bytes,transform_context_capacity_bytes,median_microseconds_per_layout"
    );
    let mut uppercase_body = String::new();
    for _ in 0..512 {
        uppercase_body.push_str("istanbul ");
    }
    let mut lowercase_body = String::new();
    for _ in 0..64 {
        lowercase_body
            .push_str("<span>I</span><span>\u{0323}</span><span>\u{0307}</span><span> </span>");
        lowercase_body
            .push_str("<span>I</span><span>\u{0301}</span><span>\u{0307}</span><span> </span>");
        lowercase_body.push_str("<span>İ</span><span>İstanbul</span>");
    }
    for (language, transform, body) in [
        ("tr", "uppercase", uppercase_body.as_str()),
        ("en", "uppercase", uppercase_body.as_str()),
        ("tr", "lowercase", lowercase_body.as_str()),
        ("en", "lowercase", lowercase_body.as_str()),
    ] {
        let (source_bytes, nodes, fragments, rendered_bytes, context_bytes, elapsed) =
            measure(language, transform, body);
        println!(
            "{language},{transform},{source_bytes},{nodes},{fragments},{rendered_bytes},{context_bytes},{:.3}",
            elapsed.as_secs_f64() * 1_000_000.0,
        );
    }
}
