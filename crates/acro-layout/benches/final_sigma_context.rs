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

fn main() {
    let mut source =
        String::from("<style>div { width:320px; text-transform:lowercase; }</style><div>");
    for _ in 0..128 {
        source.push_str("Ο<span>Σ</span>Α ");
    }
    source.push_str("Ο<span>Σ</span></div>");

    let document = parse(&source).unwrap();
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
            black_box((
                layout.content_size,
                text_fragments,
                context_capacity_bytes,
                checksum,
            ));
        }
        samples.push(started.elapsed() / 24);
    }

    println!(
        "workload,source_bytes,dom_nodes,text_fragments,context_capacity_bytes,median_microseconds_per_layout"
    );
    println!(
        "split-inline-final-sigma,{},{},{},{},{:.3}",
        source.len(),
        document.len(),
        text_fragments,
        context_capacity_bytes,
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}
