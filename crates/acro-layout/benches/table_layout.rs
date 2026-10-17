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

fn run_case(rows: usize, columns: usize) {
    let mut source = String::from("<style>table{width:320px}td{padding:1px}</style><table><tbody>");
    for row in 0..rows {
        source.push_str("<tr>");
        for column in 0..columns {
            source.push_str(&format!(
                "<td>row-{row} column-{column} content wraps when needed</td>"
            ));
        }
        source.push_str("</tr>");
    }
    source.push_str("</tbody></table>");
    let source_bytes = source.len();
    let document = parse(&source).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    let iterations = match rows * columns {
        0..=64 => 16,
        65..=256 => 6,
        _ => 1,
    };

    for _ in 0..2 {
        black_box(
            layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut text_fragments = 0;
    let mut block_boxes = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap();
            text_fragments = layout.text.len();
            block_boxes = layout.boxes.len();
            let checksum = layout.boxes.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.size.height.to_bits()))
            });
            black_box((layout.content_size, text_fragments, block_boxes, checksum));
        }
        samples.push(started.elapsed() / iterations);
    }
    println!(
        "{rows}x{columns},{source_bytes},{text_fragments},{block_boxes},{:.3}",
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn main() {
    println!(
        "rows_x_columns,source_bytes,text_fragments,block_boxes,median_microseconds_per_layout"
    );
    for rows in [4, 16, 64, 256] {
        run_case(rows, 4);
    }
}
