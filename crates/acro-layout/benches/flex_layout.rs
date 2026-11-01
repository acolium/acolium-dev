use std::hint::black_box;
use std::mem::size_of;
use std::time::{Duration, Instant};

use acro_geometry::Size;
use acro_html::parse;
use acro_layout::{BoxFragment, ImageFragment, TextFragment, TextMeasurer, layout_document};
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

#[derive(Clone, Copy)]
struct CaseOptions {
    display: &'static str,
    definite_height: bool,
    gap: bool,
    grow: bool,
    basis: bool,
    shrink: bool,
    overflow: bool,
    wrapped: bool,
    wrap_reverse: bool,
    row_reverse: bool,
}

fn run_case(case: &str, item_count: usize, options: CaseOptions, order_items: bool) {
    let height = if options.definite_height && options.wrapped {
        "height:160px;"
    } else if options.definite_height {
        "height:40px;"
    } else {
        ""
    };
    let gap = match case {
        "flex-gap-percent" => "gap:2%;",
        "flex-gap-percent-pixel" => "gap:8px;",
        "flex-wrap-gap-percent" => "row-gap:0;column-gap:6.6666667%;",
        "flex-wrap-gap-percent-pixel" => "row-gap:0;column-gap:8px;",
        _ if options.gap => "gap:8px;",
        _ => "",
    };
    let width = if options.wrapped {
        120
    } else if options.grow {
        item_count * 16 + 200
    } else if options.shrink || options.overflow {
        item_count * 12 - 20
    } else {
        400
    };
    let wrap = if options.wrapped {
        if options.wrap_reverse {
            "flex-wrap:wrap-reverse;"
        } else {
            "flex-wrap:wrap;"
        }
    } else {
        ""
    };
    let direction = if options.row_reverse {
        "flex-direction:row-reverse;"
    } else {
        ""
    };
    let justify_content = match case {
        "flex-justify-left" | "flex-reverse-justify-left" => "left",
        "flex-justify-right" | "flex-reverse-justify-right" => "right",
        _ => "space-between",
    };
    let align_content = match case {
        "flex-wrap-definite-start" => "align-content:flex-start;",
        "flex-wrap-definite-stretch" => "align-content:stretch;",
        _ => "",
    };
    let mut source = format!(
        "<div style='display:{};width:{width}px;{height}{direction}{wrap}{gap}{align_content}justify-content:{justify_content}'>",
        options.display,
    );
    for index in 0..item_count {
        let item_style = if case == "flex-basis-percent" {
            "<div style='width:12px;height:8px;flex-basis:50%'></div>"
        } else if case == "flex-basis-percent-pixel" {
            "<div style='width:12px;height:8px;flex-basis:200px'></div>"
        } else if options.basis {
            "<div style='width:12px;height:8px;flex-basis:16px;flex-grow:1;flex-shrink:0'></div>"
        } else if options.grow {
            "<div style='width:12px;height:8px;flex-grow:1;flex-shrink:0'></div>"
        } else if options.shrink {
            "<div style='width:12px;height:8px;flex-shrink:1'></div>"
        } else if options.display == "flex" {
            "<div style='width:12px;height:8px;flex-shrink:0'></div>"
        } else {
            "<div style='width:12px;height:8px'></div>"
        };
        if order_items {
            source.push_str(&format!(
                "<div style='width:12px;height:8px;flex-shrink:0;order:{}'></div>",
                item_count - index
            ));
        } else {
            source.push_str(item_style);
        }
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
    let mut flex_order_capacity_bytes = 0;
    let mut node_order_capacity_bytes = 0;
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
            flex_order_capacity_bytes = layout.peak_flex_order_capacity_bytes;
            node_order_capacity_bytes = layout.peak_node_order_capacity_bytes;
            let checksum = layout.boxes.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((layout.content_size, box_count, checksum));
        }
        samples.push(started.elapsed() / iterations);
    }
    println!(
        "{case},{item_count},{source_bytes},{box_count},{flex_item_capacity_bytes},{flex_order_capacity_bytes},{node_order_capacity_bytes},{:.3}",
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn main() {
    println!("# computed_style_bytes={}", size_of::<ComputedStyle>());
    println!("# box_fragment_bytes={}", size_of::<BoxFragment>());
    println!("# text_fragment_bytes={}", size_of::<TextFragment>());
    println!("# image_fragment_bytes={}", size_of::<ImageFragment>());
    println!(
        "case,item_count,source_bytes,box_count,flex_item_capacity_bytes,flex_order_capacity_bytes,node_order_capacity_bytes,median_microseconds_per_layout"
    );
    let cases = [
        (
            "block",
            CaseOptions {
                display: "block",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-definite",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-auto",
            CaseOptions {
                display: "flex",
                definite_height: false,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-row-reverse",
            CaseOptions {
                display: "flex",
                definite_height: false,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: true,
            },
        ),
        (
            "flex-justify-left",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-justify-right",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-reverse-justify-left",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: true,
            },
        ),
        (
            "flex-reverse-justify-right",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: true,
            },
        ),
        (
            "flex-gap",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: true,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-gap-percent",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-gap-percent-pixel",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-wrap",
            CaseOptions {
                display: "flex",
                definite_height: false,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: true,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-wrap-reverse",
            CaseOptions {
                display: "flex",
                definite_height: false,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: true,
                wrap_reverse: true,
                row_reverse: false,
            },
        ),
        (
            "flex-wrap-definite-start",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: true,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-wrap-definite-stretch",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: true,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-wrap-gap",
            CaseOptions {
                display: "flex",
                definite_height: false,
                gap: true,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: true,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-wrap-gap-percent",
            CaseOptions {
                display: "flex",
                definite_height: false,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: true,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-wrap-gap-percent-pixel",
            CaseOptions {
                display: "flex",
                definite_height: false,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: true,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-grow",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: true,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-basis",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: true,
                basis: true,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-basis-percent",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-basis-percent-pixel",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-overflow",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: true,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
        (
            "flex-shrink",
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: true,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
        ),
    ];
    for item_count in [8, 32, 128] {
        for (case, options) in cases {
            run_case(case, item_count, options, false);
        }
        run_case(
            "flex-order",
            item_count,
            CaseOptions {
                display: "flex",
                definite_height: true,
                gap: false,
                grow: false,
                basis: false,
                shrink: false,
                overflow: false,
                wrapped: false,
                wrap_reverse: false,
                row_reverse: false,
            },
            true,
        );
    }
}
