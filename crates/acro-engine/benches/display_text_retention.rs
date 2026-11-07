use std::hint::black_box;
use std::time::Instant;

use acro_engine::render_html;
use acro_geometry::Size;
use acro_layout::TextMeasurer;

const SAMPLE_COUNT: usize = 7;
const TEXT_BYTES: usize = 65_536;
const MANY_TEXT_NODES: usize = 1_024;
const MANY_NODE_TEXT_BYTES: usize = TEXT_BYTES / MANY_TEXT_NODES;
const TEXT_PATTERN: &str = "long text with spaces and words ";

struct FixedMeasurer;

impl TextMeasurer for FixedMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Size {
        Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
    }
}

struct Workload {
    name: &'static str,
    html: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Counts {
    text_source_bytes: usize,
    text_source_capacity_bytes: usize,
    shaped_glyphs: usize,
    layout_boxes: usize,
    text_fragments: usize,
    image_fragments: usize,
    paint_commands: usize,
    text_hit_regions: usize,
    text_hit_region_capacity_bytes: usize,
    hit_test_items: usize,
    hit_test_item_capacity_bytes: usize,
    copy_nodes: usize,
    layout_capacity_bytes: usize,
    layout_text_fragment_capacity_bytes: usize,
    display_command_capacity_bytes: usize,
    display_other_capacity_bytes: usize,
    peak_layout_scratch_bytes: usize,
    content_height: f32,
}

fn workloads() -> Vec<Workload> {
    let text = TEXT_PATTERN.repeat(TEXT_BYTES / TEXT_PATTERN.len());
    let paragraph = format!("<main><p>{text}</p></main>");
    let many_nodes = format!(
        "<main>{}</main>",
        (0..MANY_TEXT_NODES)
            .map(|_| {
                format!(
                    "<p>{}</p>",
                    TEXT_PATTERN.repeat(MANY_NODE_TEXT_BYTES / TEXT_PATTERN.len())
                )
            })
            .collect::<String>()
    );
    let alternative_text = format!("<img src='memory:missing' alt='{text}'>");

    vec![
        Workload {
            name: "one-long-text-node",
            html: paragraph,
        },
        Workload {
            name: "many-text-nodes",
            html: many_nodes,
        },
        Workload {
            name: "long-broken-image-alt",
            html: alternative_text,
        },
    ]
}

fn median(mut values: Vec<u64>) -> u64 {
    values.sort_unstable();
    values[values.len() / 2]
}

fn run_case(workload: &Workload, viewport_height: f32, measurer: &FixedMeasurer) -> Counts {
    let viewport = Size::new(320.0, viewport_height);
    let mut total_ns = Vec::with_capacity(SAMPLE_COUNT);
    let mut layout_ns = Vec::with_capacity(SAMPLE_COUNT);
    let mut paint_ns = Vec::with_capacity(SAMPLE_COUNT);
    let mut counts = None;

    for _ in 0..SAMPLE_COUNT {
        let started = Instant::now();
        let output = render_html(&workload.html, viewport, measurer).unwrap();
        total_ns.push(started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
        layout_ns.push(output.metrics.layout_ns);
        paint_ns.push(output.metrics.paint_ns);

        let layout_memory = output.layout.memory_stats();
        let text_resources = output.layout.text_sources.stats();
        let display_memory = output.display_list.memory_stats();
        let counts_now = Counts {
            text_source_bytes: output.metrics.text_source_bytes,
            text_source_capacity_bytes: output.metrics.text_source_capacity_bytes,
            shaped_glyphs: text_resources.shaped_glyph_count,
            layout_boxes: layout_memory.box_fragment_count,
            text_fragments: layout_memory.text_fragment_count,
            image_fragments: layout_memory.image_fragment_count,
            paint_commands: output.display_list.commands.len(),
            text_hit_regions: output.display_list.text_hit_regions.len(),
            text_hit_region_capacity_bytes: display_memory.text_hit_region_capacity_bytes,
            hit_test_items: output.display_list.hit_test_items.len(),
            hit_test_item_capacity_bytes: display_memory.hit_test_item_capacity_bytes,
            copy_nodes: output.display_list.copy_text_nodes.len(),
            layout_capacity_bytes: layout_memory.retained_bytes(),
            layout_text_fragment_capacity_bytes: layout_memory.text_fragment_capacity_bytes,
            display_command_capacity_bytes: display_memory.command_capacity_bytes,
            display_other_capacity_bytes: display_memory
                .accounted_bytes()
                .saturating_sub(display_memory.command_capacity_bytes)
                .saturating_sub(display_memory.text_hit_region_capacity_bytes)
                .saturating_sub(display_memory.hit_test_item_capacity_bytes),
            peak_layout_scratch_bytes: output.memory_stats().peak_layout_scratch_bytes,
            content_height: output.layout.content_size.height,
        };
        assert!(
            counts
                .replace(counts_now)
                .is_none_or(|previous| previous == counts_now)
        );
        black_box((output.document.len(), counts_now));
    }

    let Some(counts) = counts else {
        unreachable!("the benchmark always runs at least one sample");
    };

    println!(
        "{},{:.0},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.3},{:.3},{:.3},{},{:.1}",
        workload.name,
        viewport_height,
        counts.text_source_bytes,
        counts.text_source_capacity_bytes,
        counts.shaped_glyphs,
        counts.layout_boxes,
        counts.text_fragments,
        counts.image_fragments,
        counts.paint_commands,
        counts.text_hit_regions,
        counts.text_hit_region_capacity_bytes,
        counts.hit_test_items,
        counts.hit_test_item_capacity_bytes,
        counts.copy_nodes,
        counts.layout_capacity_bytes,
        counts.layout_text_fragment_capacity_bytes,
        counts.display_command_capacity_bytes,
        counts.display_other_capacity_bytes,
        counts.layout_capacity_bytes
            + counts.display_command_capacity_bytes
            + counts.display_other_capacity_bytes
            + counts.text_hit_region_capacity_bytes
            + counts.hit_test_item_capacity_bytes,
        median(total_ns) as f64 / 1_000.0,
        median(layout_ns) as f64 / 1_000.0,
        median(paint_ns) as f64 / 1_000.0,
        counts.peak_layout_scratch_bytes,
        counts.content_height,
    );
    counts
}

fn main() {
    println!(
        "workload,viewport_height,text_source_bytes,text_source_capacity_bytes,shaped_glyphs,layout_boxes,text_fragments,image_fragments,paint_commands,text_hit_regions,text_hit_region_capacity_bytes,hit_test_items,hit_test_item_capacity_bytes,copy_nodes,layout_capacity_bytes,layout_text_fragment_capacity_bytes,display_command_capacity_bytes,display_other_capacity_bytes,retained_layout_and_display_bytes,total_microseconds,layout_microseconds,paint_microseconds,peak_instrumented_scratch_bytes,content_height"
    );
    let measurer = FixedMeasurer;
    for workload in workloads() {
        let small_viewport = run_case(&workload, 120.0, &measurer);
        let large_viewport = run_case(&workload, 20_000.0, &measurer);
        assert_eq!(
            small_viewport, large_viewport,
            "viewport height changed retained work for {}",
            workload.name
        );
    }
}
