use std::hint::black_box;
use std::time::{Duration, Instant};

use acro_dom::{Attribute, Document, NodeKind};
use acro_geometry::Size;
use acro_html::parse;
use acro_layout::{TextMeasurer, layout_document, textarea_visual_line_count};
use acro_style::{StyleInteractionState, compute_styles, compute_styles_with_interaction_state};

struct FixedMeasurer;

impl TextMeasurer for FixedMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Size {
        Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
    }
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

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort_unstable();
    values[values.len() / 2]
}

fn run_case(name: &str, pattern: &str, target_bytes: usize) {
    let text = source_bytes(pattern, target_bytes);
    let source = format!("<div>{text}</div>");
    let document = parse(&source).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    let iterations = if target_bytes <= 4_096 { 24 } else { 8 };

    for _ in 0..2 {
        black_box(
            layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut text_fragment_count = 0;
    let mut box_count = 0;
    let mut image_count = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap();
            text_fragment_count = layout.text.len();
            box_count = layout.boxes.len();
            image_count = layout.images.len();
            let checksum = layout.text.iter().fold(0_u64, |checksum, fragment| {
                checksum
                    .wrapping_add(u64::from(fragment.range.start))
                    .wrapping_add(u64::from(fragment.range.len))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
                    .wrapping_add(u64::from(fragment.baseline_y.to_bits()))
            });
            black_box((
                layout.content_size,
                text_fragment_count,
                box_count,
                image_count,
                checksum,
            ));
        }
        samples.push(started.elapsed() / iterations);
    }
    println!(
        "{name},{},{text_fragment_count},{box_count},{image_count},{:.3},layout,0,0",
        text.len(),
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn run_textarea_case(target_bytes: usize, focused: bool) {
    let text = source_bytes("x", target_bytes);
    let source = format!("<textarea id='field' rows='2' cols='40'>{text}</textarea>");
    let mut document = parse(&source).unwrap();
    let textarea = document
        .node_ids()
        .find(|id| {
            document.node(*id).is_some_and(|node| {
                matches!(node.kind(), NodeKind::Element(element) if element.tag_name.eq_ignore_ascii_case("textarea"))
            })
        })
        .unwrap();
    let caret_offset = document.textarea_value_cow(textarea).unwrap().len();
    document
        .set_text_input_caret_offset(textarea, caret_offset)
        .unwrap();
    let styles = compute_styles_with_interaction_state(
        &document,
        StyleInteractionState {
            focus_target: focused.then_some(textarea),
            ..StyleInteractionState::default()
        },
    );
    let measurer = FixedMeasurer;
    let iterations = 24;

    for _ in 0..2 {
        black_box(layout_document(&document, &styles, Size::new(320.0, 120.0), &measurer).unwrap());
    }

    let mut samples = Vec::with_capacity(7);
    let mut text_fragment_count = 0;
    let mut box_count = 0;
    let mut image_count = 0;
    let mut visual_row_count = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 120.0), &measurer).unwrap();
            text_fragment_count = layout.text.len();
            box_count = layout.boxes.len();
            image_count = layout.images.len();
            visual_row_count = layout
                .text_input_hit_fragment
                .as_ref()
                .and_then(|fragment| fragment.lines.as_deref())
                .map_or(0, <[_]>::len);
            let checksum = layout.text.iter().fold(0_u64, |checksum, fragment| {
                checksum
                    .wrapping_add(u64::from(fragment.range.start))
                    .wrapping_add(u64::from(fragment.range.len))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((layout.content_size, checksum, visual_row_count));
        }
        samples.push(started.elapsed() / iterations);
    }
    println!(
        "textarea-{}-{target_bytes},{},{text_fragment_count},{box_count},{image_count},{:.3},layout,{visual_row_count},0",
        if focused { "focused" } else { "unfocused" },
        text.len(),
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn run_textarea_scroll_range_case(target_bytes: usize) {
    let text = source_bytes("x", target_bytes);
    let source = format!("<textarea id='field' rows='2' cols='40'>{text}</textarea>");
    let document = parse(&source).unwrap();
    let textarea = document
        .node_ids()
        .find(|id| {
            document.node(*id).is_some_and(|node| {
                matches!(node.kind(), NodeKind::Element(element) if element.tag_name.eq_ignore_ascii_case("textarea"))
            })
        })
        .unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    let layout = layout_document(&document, &styles, Size::new(320.0, 120.0), &measurer).unwrap();
    let region = layout
        .textarea_scroll_hit_regions
        .iter()
        .find(|region| region.node == textarea)
        .unwrap();
    let value = document.textarea_render_value_cow(textarea, 4_096).unwrap();
    let style = styles.get(textarea);

    for _ in 0..2 {
        black_box(
            textarea_visual_line_count(&value, region.content_width, style, &measurer).unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut visual_line_count = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..24 {
            visual_line_count =
                textarea_visual_line_count(&value, region.content_width, style, &measurer).unwrap();
            black_box(visual_line_count);
        }
        samples.push(started.elapsed() / 24);
    }
    println!(
        "textarea-scroll-range-{target_bytes},{target_bytes},,,,{:.3},scroll_range,0,{visual_line_count}",
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn run_normalized_textarea_case(target_bytes: usize, focused: bool) {
    let mut document = Document::new();
    let textarea = document.create_element("textarea", vec![]).unwrap();
    let first = document.create_text("short\r").unwrap();
    let second = document
        .create_text(format!("\n{}", "x".repeat(target_bytes.saturating_sub(7))))
        .unwrap();
    document.append_child(document.root(), textarea).unwrap();
    document.append_child(textarea, first).unwrap();
    document.append_child(textarea, second).unwrap();
    if focused {
        let caret_offset = document.textarea_value_cow(textarea).unwrap().len();
        document
            .set_text_input_caret_offset(textarea, caret_offset)
            .unwrap();
    }
    let styles = compute_styles_with_interaction_state(
        &document,
        StyleInteractionState {
            focus_target: focused.then_some(textarea),
            ..StyleInteractionState::default()
        },
    );
    let measurer = FixedMeasurer;
    let iterations = 24;

    for _ in 0..2 {
        black_box(layout_document(&document, &styles, Size::new(320.0, 120.0), &measurer).unwrap());
    }

    let mut samples = Vec::with_capacity(7);
    let mut text_fragment_count = 0;
    let mut box_count = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 120.0), &measurer).unwrap();
            text_fragment_count = layout.text.len();
            box_count = layout.boxes.len();
            let source_bytes: usize = layout
                .text
                .iter()
                .filter(|fragment| fragment.node == textarea)
                .filter_map(|fragment| layout.text_sources.source(fragment.source))
                .map(str::len)
                .sum::<usize>();
            black_box((layout.content_size, source_bytes));
        }
        samples.push(started.elapsed() / iterations);
    }
    println!(
        "textarea-normalized-{}-{target_bytes},{target_bytes},{text_fragment_count},{box_count},0,{:.3},layout,0,0",
        if focused { "focused" } else { "unfocused" },
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn run_normalized_text_input_case(target_bytes: usize) {
    let value = source_bytes("x\r\n", target_bytes);
    let mut document = Document::new();
    let input = document
        .create_element("input", vec![Attribute::new("value", value)])
        .unwrap();
    document.append_child(document.root(), input).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    let iterations = 24;

    for _ in 0..2 {
        black_box(layout_document(&document, &styles, Size::new(320.0, 120.0), &measurer).unwrap());
    }

    let mut samples = Vec::with_capacity(7);
    let mut text_fragment_count = 0;
    let mut box_count = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 120.0), &measurer).unwrap();
            text_fragment_count = layout.text.len();
            box_count = layout.boxes.len();
            let source_bytes = layout
                .text
                .iter()
                .filter(|fragment| fragment.node == input)
                .filter_map(|fragment| layout.text_sources.source(fragment.source))
                .map(str::len)
                .sum::<usize>();
            black_box((layout.content_size, source_bytes));
        }
        samples.push(started.elapsed() / iterations);
    }
    println!(
        "input-normalized-{target_bytes},{target_bytes},{text_fragment_count},{box_count},0,{:.3},layout,0,0",
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn run_alignment_case(alignment: &str, target_bytes: usize) {
    let text = source_bytes(
        "A line-alignment benchmark measures existing words across each available line. ",
        target_bytes,
    );
    let source =
        format!("<style>div {{ text-align: {alignment}; width: 320px; }}</style><div>{text}</div>");
    let document = parse(&source).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    let iterations = if target_bytes <= 4_096 { 24 } else { 8 };

    for _ in 0..2 {
        black_box(
            layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut text_fragment_count = 0;
    let mut box_count = 0;
    let mut image_count = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap();
            text_fragment_count = layout.text.len();
            box_count = layout.boxes.len();
            image_count = layout.images.len();
            let checksum = layout.text.iter().fold(0_u64, |checksum, fragment| {
                checksum
                    .wrapping_add(u64::from(fragment.range.len))
                    .wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((
                layout.content_size,
                text_fragment_count,
                box_count,
                image_count,
                checksum,
            ));
        }
        samples.push(started.elapsed() / iterations);
    }
    println!(
        "text-align-{alignment}-{target_bytes},{},{text_fragment_count},{box_count},{image_count},{:.3},layout,0,0",
        text.len(),
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn run_relative_position_case(relative: bool, depth: usize) {
    let position = if relative { "relative" } else { "static" };
    let mut source = format!("<style>div {{ position: {position}; left: 1px; }}</style>");
    for _ in 0..depth {
        source.push_str("<div>");
    }
    source.push('x');
    for _ in 0..depth {
        source.push_str("</div>");
    }
    let document = parse(&source).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    let iterations = match depth {
        0..=32 => 20,
        33..=128 => 8,
        _ => 2,
    };

    for _ in 0..2 {
        black_box(
            layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut text_fragment_count = 0;
    let mut box_count = 0;
    let mut image_count = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap();
            text_fragment_count = layout.text.len();
            box_count = layout.boxes.len();
            image_count = layout.images.len();
            let checksum = layout.boxes.iter().fold(0_u64, |checksum, fragment| {
                checksum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
            });
            black_box((
                layout.content_size,
                text_fragment_count,
                box_count,
                image_count,
                checksum,
            ));
        }
        samples.push(started.elapsed() / iterations);
    }
    println!(
        "relative-position-{position}-{depth},{},{text_fragment_count},{box_count},{image_count},{:.3},layout,0,0",
        source.len(),
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn run_absolute_position_case(depth: usize, use_right_bottom: bool) {
    let mut source =
        String::from("<style>div { position: relative; left: 1px; height: 16px; }</style>");
    for _ in 0..depth {
        source.push_str("<div>");
    }
    if use_right_bottom {
        source.push_str(
            "<div style='position:absolute;right:1px;bottom:1px;width:8px;height:8px'>x</div>",
        );
    } else {
        source.push_str(
            "<div style='position:absolute;left:1px;top:1px;width:8px;height:8px'>x</div>",
        );
    }
    for _ in 0..depth {
        source.push_str("</div>");
    }
    let document = parse(&source).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    let iterations = match depth {
        0..=32 => 20,
        33..=128 => 8,
        _ => 2,
    };

    for _ in 0..2 {
        black_box(
            layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap(),
        );
    }

    let mut samples = Vec::with_capacity(7);
    let mut text_fragment_count = 0;
    let mut box_count = 0;
    let mut image_count = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 20_000.0), &measurer).unwrap();
            text_fragment_count = layout.text.len();
            box_count = layout.boxes.len();
            image_count = layout.images.len();
            let checksum = layout.boxes.iter().fold(0_u64, |checksum, fragment| {
                checksum.wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
            });
            black_box((
                layout.content_size,
                text_fragment_count,
                box_count,
                image_count,
                checksum,
            ));
        }
        samples.push(started.elapsed() / iterations);
    }
    println!(
        "absolute-position-{}-{depth},{},{text_fragment_count},{box_count},{image_count},{:.3},layout,0,0",
        if use_right_bottom {
            "right-bottom"
        } else {
            "left-top"
        },
        source.len(),
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn run_fixed_position_case(block_count: usize, use_percentages: bool, use_right_bottom: bool) {
    let mut source = String::from("<style>body { margin: 0; }</style><body>");
    for _ in 0..block_count {
        let insets = match (use_percentages, use_right_bottom) {
            (false, false) => "left:10px;top:15px",
            (true, false) => "left:10%;top:25%",
            (true, true) => "right:10%;bottom:25%",
            (false, true) => "right:10px;bottom:15px",
        };
        source.push_str("<div style='position:fixed;");
        source.push_str(insets);
        source.push_str(";width:8px;height:8px'></div>");
    }
    source.push_str("</body>");
    let document = parse(&source).unwrap();
    let styles = compute_styles(&document);
    let measurer = FixedMeasurer;
    let iterations = match block_count {
        0..=32 => 20,
        33..=128 => 8,
        _ => 2,
    };

    for _ in 0..2 {
        black_box(layout_document(&document, &styles, Size::new(320.0, 600.0), &measurer).unwrap());
    }

    let mut samples = Vec::with_capacity(7);
    let mut text_fragment_count = 0;
    let mut box_count = 0;
    let mut image_count = 0;
    for _ in 0..7 {
        let started = Instant::now();
        for _ in 0..iterations {
            let layout =
                layout_document(&document, &styles, Size::new(320.0, 600.0), &measurer).unwrap();
            text_fragment_count = layout.text.len();
            box_count = layout.boxes.len();
            image_count = layout.images.len();
            let checksum = layout.boxes.iter().fold(0_u64, |checksum, fragment| {
                checksum
                    .wrapping_add(u64::from(fragment.rect.origin.x.to_bits()))
                    .wrapping_add(u64::from(fragment.rect.origin.y.to_bits()))
            });
            black_box((
                layout.content_size,
                text_fragment_count,
                box_count,
                image_count,
                checksum,
            ));
        }
        samples.push(started.elapsed() / iterations);
    }
    println!(
        "fixed-position-{}-{}-{block_count},{},{text_fragment_count},{box_count},{image_count},{:.3},layout,0,0",
        if use_percentages {
            "percentage"
        } else {
            "length"
        },
        if use_right_bottom {
            "right-bottom"
        } else {
            "left-top"
        },
        source.len(),
        median(samples).as_secs_f64() * 1_000_000.0,
    );
}

fn main() {
    println!(
        "workload,source_bytes,text_fragments,block_boxes,image_fragments,median_microseconds,operation,textarea_hit_map_rows,textarea_scroll_range_visual_rows"
    );
    if std::env::args().any(|argument| argument == "--positioning-only") {
        for depth in [4, 16, 64, 256, 1_024] {
            run_relative_position_case(false, depth);
            run_relative_position_case(true, depth);
            run_absolute_position_case(depth, false);
            run_absolute_position_case(depth, true);
            run_fixed_position_case(depth, false, false);
            run_fixed_position_case(depth, true, false);
            run_fixed_position_case(depth, true, true);
        }
        return;
    }
    for (name, pattern) in [
        (
            "latin",
            "A long paragraph contains ordinary Latin words, punctuation, and spaces. ",
        ),
        ("cjk", "日本語の文章です。複数の文字を含みます。"),
        (
            "mixed-bidi",
            "Browser אבג mixed text 日本語 and RTL content. ",
        ),
        (
            "combining-emoji",
            "Cafe\u{301}👩\u{200d}💻 and text clusters. ",
        ),
        (
            "url",
            "https://example.com/a-very-long-token?item=42#section ",
        ),
    ] {
        for target_bytes in [4_096, 65_536] {
            run_case(name, pattern, target_bytes);
        }
    }
    for target_bytes in [4_096, 65_536] {
        run_textarea_case(target_bytes, false);
        run_textarea_case(target_bytes, true);
        run_textarea_scroll_range_case(target_bytes);
    }
    for target_bytes in [12, 65_536] {
        run_normalized_textarea_case(target_bytes, false);
        run_normalized_textarea_case(target_bytes, true);
        run_normalized_text_input_case(target_bytes);
    }
    for alignment in ["left", "center", "right"] {
        for target_bytes in [4_096, 65_536] {
            run_alignment_case(alignment, target_bytes);
        }
    }
    for depth in [4, 16, 64, 256, 1_024] {
        run_relative_position_case(false, depth);
        run_relative_position_case(true, depth);
        run_absolute_position_case(depth, false);
        run_absolute_position_case(depth, true);
    }
}
