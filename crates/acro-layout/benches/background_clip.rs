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

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn run_case(item_count: usize, content_box: bool) {
    let clip = if content_box {
        "background-clip:content-box;"
    } else {
        ""
    };
    let item = format!(
        "<div style='width:80px;height:12px;padding:2px;background-color:#123456;{clip}'></div>"
    );
    let mut source = String::with_capacity(item.len() * item_count);
    source.push_str("<main>");
    for _ in 0..item_count {
        source.push_str(&item);
    }
    source.push_str("</main>");
    let source_bytes = source.len();
    let document = parse(&source).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    let iterations = if item_count <= 256 { 128 } else { 64 };

    for _ in 0..2 {
        black_box(
            layout_document(&document, &styles, Size::new(800.0, 100_000.0), &measurer).unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut box_count = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(800.0, 100_000.0), &measurer)
                    .unwrap();
            box_count = layout.boxes.len();
            black_box((layout.content_size, box_count));
        }
        samples.push(started.elapsed() / iterations);
    }

    let case = if content_box {
        "content-box"
    } else {
        "border-box"
    };
    println!(
        "{case},{item_count},{source_bytes},{box_count},{:.3}",
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn main() {
    println!("case,item_count,source_bytes,box_count,median_microseconds_per_layout");
    for item_count in [256, 2048] {
        run_case(item_count, false);
        run_case(item_count, true);
    }
}
