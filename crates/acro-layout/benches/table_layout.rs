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

fn run_case(rows: usize, columns: usize, column_span: usize) {
    let mut source = String::from("<style>table{width:320px}td{padding:1px}</style><table><tbody>");
    for row in 0..rows {
        source.push_str("<tr>");
        for column in 0..columns {
            if column_span == 1 {
                source.push_str(&format!(
                    "<td>row-{row} column-{column} content wraps when needed</td>"
                ));
            } else {
                source.push_str(&format!(
                    "<td colspan=\"{column_span}\">row-{row} column-{column} content wraps when needed</td>"
                ));
            }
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
    let mut peak_grid_capacity_bytes = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap();
            text_fragments = layout.text.len();
            block_boxes = layout.boxes.len();
            peak_grid_capacity_bytes = layout.peak_table_grid_capacity_bytes;
            let checksum = layout.boxes.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.size.height.to_bits()))
            });
            black_box((layout.content_size, text_fragments, block_boxes, checksum));
        }
        samples.push(started.elapsed() / iterations);
    }
    println!(
        "{rows}x{columns},{column_span},{source_bytes},{text_fragments},{block_boxes},{peak_grid_capacity_bytes},{:.3}",
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn main() {
    println!(
        "rows_x_cells,cell_column_span,source_bytes,text_fragments,block_boxes,peak_table_grid_capacity_bytes,median_microseconds_per_layout"
    );
    for rows in [4, 16, 64, 256] {
        run_case(rows, 4, 1);
    }
    run_case(64, 4, 250);
    run_case(2, 2, 1000);
}
