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
    let item = concat!(
        "<span style='font-size:18px;margin-left:2px;padding:1px 3px;",
        "border-style:solid;border-width:1px;background-color:#e8f0ff'>",
        "Mixed Latin אבג 日本語 Cafe&#x301; 👩&#x200d;💻 </span>",
        "<img width='8' height='8' style='vertical-align:top;padding:1px;",
        "border-style:solid;border-width:1px;color:#123456'>",
        "<span style='vertical-align:bottom;font-size:12px'>wrapped text</span> "
    );
    let source = format!(
        "<style>div {{ width:320px; }}</style><div>{}</div>",
        item.repeat(96)
    );
    let document = parse(&source).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    let iterations = 24;

    for _ in 0..2 {
        black_box(
            layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut text_fragments = 0;
    let mut box_fragments = 0;
    let mut image_fragments = 0;
    let mut copy_text_node_count = 0;
    let mut copy_text_node_capacity_bytes = 0;
    let mut inline_box_capacity_bytes = 0;
    let mut inline_image_alignment_capacity_bytes = 0;
    let mut paint_order_count = 0;
    let mut paint_order_capacity_bytes = 0;
    let mut node_order_scratch_capacity_bytes = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap();
            text_fragments = layout.text.len();
            box_fragments = layout.boxes.len();
            image_fragments = layout.images.len();
            copy_text_node_count = layout.copy_text_nodes.len();
            inline_box_capacity_bytes = layout.peak_inline_box_context_capacity_bytes;
            inline_image_alignment_capacity_bytes =
                layout.peak_inline_image_alignment_capacity_bytes;
            let memory = layout.memory_stats();
            copy_text_node_capacity_bytes = memory.copy_text_node_capacity_bytes;
            paint_order_count = memory.paint_order_count;
            paint_order_capacity_bytes = memory.paint_order_capacity_bytes;
            node_order_scratch_capacity_bytes = layout.peak_node_order_capacity_bytes;
            let checksum = layout.boxes.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.size.width.to_bits()))
            });
            black_box((
                layout.content_size,
                text_fragments,
                box_fragments,
                image_fragments,
                copy_text_node_count,
                copy_text_node_capacity_bytes,
                inline_box_capacity_bytes,
                inline_image_alignment_capacity_bytes,
                paint_order_count,
                paint_order_capacity_bytes,
                node_order_scratch_capacity_bytes,
                checksum,
            ));
        }
        samples.push(started.elapsed() / iterations);
    }

    println!(
        "workload,source_bytes,text_fragments,box_fragments,image_fragments,copy_text_nodes,copy_text_node_capacity_bytes,inline_box_context_capacity_bytes,inline_image_alignment_capacity_bytes,paint_order_items,paint_order_capacity_bytes,node_order_scratch_capacity_bytes,median_microseconds_per_layout"
    );
    println!(
        "mixed-inline,{},{},{},{},{},{},{},{},{},{},{},{:.3}",
        source.len(),
        text_fragments,
        box_fragments,
        image_fragments,
        copy_text_node_count,
        copy_text_node_capacity_bytes,
        inline_box_capacity_bytes,
        inline_image_alignment_capacity_bytes,
        paint_order_count,
        paint_order_capacity_bytes,
        node_order_scratch_capacity_bytes,
        median(samples).as_secs_f64() * 1_000_000.0,
    );

    let normal_item = "<span>ab</span><span>cd</span><span>ef</span> ";
    let normal_source = format!(
        "<div style='width:320px;word-break:normal'>{}</div>",
        normal_item.repeat(96)
    );
    let normal_document = parse(&normal_source).unwrap();
    let normal_styles = compute_styles(&normal_document);
    for _ in 0..2 {
        black_box(
            layout_document(
                &normal_document,
                &normal_styles,
                Size::new(320.0, 20_000.0),
                &measurer,
            )
            .unwrap(),
        );
    }

    let mut normal_samples = Vec::with_capacity(7);
    let mut normal_text_fragments = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout = layout_document(
                &normal_document,
                &normal_styles,
                Size::new(320.0, 20_000.0),
                &measurer,
            )
            .unwrap();
            normal_text_fragments = layout.text.len();
            let checksum = layout.text.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((normal_text_fragments, checksum));
        }
        normal_samples.push(started.elapsed() / iterations);
    }
    println!("workload,source_bytes,text_fragments,median_microseconds_per_layout");
    println!(
        "cross-node-word-break-normal,{},{},{:.3}",
        normal_source.len(),
        normal_text_fragments,
        median(normal_samples).as_secs_f64() * 1_000_000.0,
    );

    let long_token = "c".repeat(520);
    let bounded_token_item = format!("a <span>c</span><span>{}</span> ", &long_token[1..]);
    let bounded_token_source = format!(
        "<div style='width:320px;word-break:normal'>{}</div>",
        bounded_token_item.repeat(12)
    );
    let bounded_token_document = parse(&bounded_token_source).unwrap();
    let bounded_token_styles = compute_styles(&bounded_token_document);
    for _ in 0..2 {
        black_box(
            layout_document(
                &bounded_token_document,
                &bounded_token_styles,
                Size::new(320.0, 20_000.0),
                &measurer,
            )
            .unwrap(),
        );
    }

    let mut bounded_token_samples = Vec::with_capacity(7);
    let mut bounded_token_text_fragments = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout = layout_document(
                &bounded_token_document,
                &bounded_token_styles,
                Size::new(320.0, 20_000.0),
                &measurer,
            )
            .unwrap();
            bounded_token_text_fragments = layout.text.len();
            let checksum = layout.text.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((bounded_token_text_fragments, checksum));
        }
        bounded_token_samples.push(started.elapsed() / iterations);
    }
    println!("workload,source_bytes,text_fragments,median_microseconds_per_layout");
    println!(
        "cross-node-word-break-normal-520-byte-token,{},{},{:.3}",
        bounded_token_source.len(),
        bounded_token_text_fragments,
        median(bounded_token_samples).as_secs_f64() * 1_000_000.0,
    );

    let extended_token = "c".repeat(1948);
    let extended_token_item = format!("a <span>c</span><span>{}</span> ", &extended_token[1..]);
    let extended_token_source = format!(
        "<div style='width:320px;word-break:normal'>{}</div>",
        extended_token_item.repeat(12)
    );
    let extended_token_document = parse(&extended_token_source).unwrap();
    let extended_token_styles = compute_styles(&extended_token_document);
    for _ in 0..2 {
        black_box(
            layout_document(
                &extended_token_document,
                &extended_token_styles,
                Size::new(320.0, 20_000.0),
                &measurer,
            )
            .unwrap(),
        );
    }

    let mut extended_token_samples = Vec::with_capacity(7);
    let mut extended_token_text_fragments = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout = layout_document(
                &extended_token_document,
                &extended_token_styles,
                Size::new(320.0, 20_000.0),
                &measurer,
            )
            .unwrap();
            extended_token_text_fragments = layout.text.len();
            let checksum = layout.text.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((extended_token_text_fragments, checksum));
        }
        extended_token_samples.push(started.elapsed() / iterations);
    }
    println!("workload,source_bytes,text_fragments,median_microseconds_per_layout");
    println!(
        "cross-node-word-break-normal-1948-byte-token,{},{},{:.3}",
        extended_token_source.len(),
        extended_token_text_fragments,
        median(extended_token_samples).as_secs_f64() * 1_000_000.0,
    );

    let over_cap_token = "c".repeat(2049);
    let over_cap_token_item = format!("a <span>c</span><span>{}</span> ", &over_cap_token[1..]);
    let over_cap_token_source = format!(
        "<div style='width:320px;word-break:normal'>{}</div>",
        over_cap_token_item.repeat(12)
    );
    let over_cap_token_document = parse(&over_cap_token_source).unwrap();
    let over_cap_token_styles = compute_styles(&over_cap_token_document);
    for _ in 0..2 {
        black_box(
            layout_document(
                &over_cap_token_document,
                &over_cap_token_styles,
                Size::new(320.0, 20_000.0),
                &measurer,
            )
            .unwrap(),
        );
    }

    let mut over_cap_token_samples = Vec::with_capacity(7);
    let mut over_cap_token_text_fragments = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout = layout_document(
                &over_cap_token_document,
                &over_cap_token_styles,
                Size::new(320.0, 20_000.0),
                &measurer,
            )
            .unwrap();
            over_cap_token_text_fragments = layout.text.len();
            let checksum = layout.text.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((over_cap_token_text_fragments, checksum));
        }
        over_cap_token_samples.push(started.elapsed() / iterations);
    }
    println!("workload,source_bytes,text_fragments,median_microseconds_per_layout");
    println!(
        "cross-node-word-break-normal-2049-byte-token,{},{},{:.3}",
        over_cap_token_source.len(),
        over_cap_token_text_fragments,
        median(over_cap_token_samples).as_secs_f64() * 1_000_000.0,
    );

    let keep_all_item = "<span>ABC 日</span><span>本</span><span>語</span> ";
    let keep_all_source = format!(
        "<div style='width:320px;word-break:keep-all'>{}</div>",
        keep_all_item.repeat(96)
    );
    let keep_all_document = parse(&keep_all_source).unwrap();
    let keep_all_styles = compute_styles(&keep_all_document);
    for _ in 0..2 {
        black_box(
            layout_document(
                &keep_all_document,
                &keep_all_styles,
                Size::new(320.0, 20_000.0),
                &measurer,
            )
            .unwrap(),
        );
    }

    let mut keep_all_samples = Vec::with_capacity(7);
    let mut keep_all_text_fragments = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout = layout_document(
                &keep_all_document,
                &keep_all_styles,
                Size::new(320.0, 20_000.0),
                &measurer,
            )
            .unwrap();
            keep_all_text_fragments = layout.text.len();
            let checksum = layout.text.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((keep_all_text_fragments, checksum));
        }
        keep_all_samples.push(started.elapsed() / iterations);
    }
    println!("workload,source_bytes,text_fragments,median_microseconds_per_layout");
    println!(
        "cross-node-keep-all,{},{},{:.3}",
        keep_all_source.len(),
        keep_all_text_fragments,
        median(keep_all_samples).as_secs_f64() * 1_000_000.0,
    );

    let break_all_item = "<span>a</span><span>\u{301}</span><span>\u{302}</span><span>b</span>";
    let break_all_source = format!(
        "<div style='width:320px;word-break:break-all'>{}</div>",
        break_all_item.repeat(64)
    );
    let break_all_document = parse(&break_all_source).unwrap();
    let break_all_styles = compute_styles(&break_all_document);
    for _ in 0..2 {
        black_box(
            layout_document(
                &break_all_document,
                &break_all_styles,
                Size::new(320.0, 20_000.0),
                &measurer,
            )
            .unwrap(),
        );
    }

    let mut break_all_samples = Vec::with_capacity(7);
    let mut break_all_text_fragments = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout = layout_document(
                &break_all_document,
                &break_all_styles,
                Size::new(320.0, 20_000.0),
                &measurer,
            )
            .unwrap();
            break_all_text_fragments = layout.text.len();
            let checksum = layout.text.iter().fold(0_u64, |sum, fragment| {
                sum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((break_all_text_fragments, checksum));
        }
        break_all_samples.push(started.elapsed() / iterations);
    }
    println!("workload,source_bytes,text_fragments,median_microseconds_per_layout");
    println!(
        "cross-node-break-all-graphemes,{},{},{:.3}",
        break_all_source.len(),
        break_all_text_fragments,
        median(break_all_samples).as_secs_f64() * 1_000_000.0,
    );
}
