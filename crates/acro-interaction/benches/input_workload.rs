use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use acro_foundation::NodeId;
use acro_geometry::{Point, Rect};
use acro_interaction::{
    ContentViewport, ImageSelectionController, LinkInteractionController, TextNavigationKey,
    TextSelectionController,
};
use acro_layout::CopyTextNode;
use acro_paint::{DisplayList, HitTestItem, LinkHitRegion, TextHitRegion};
use acro_platform::PointerButton;
use acro_scene::Scene;
use acro_text::{TextRange, TextResourcesBuilder};

const SAMPLE_COUNT: usize = 101;
const CARET_STEPS_PER_SAMPLE: usize = 16;
const SCROLL_LINE_HEIGHT: f32 = 12.0;

fn build_scene(fragments: usize, overlap_links: bool) -> Scene {
    let mut text_sources = TextResourcesBuilder::default();
    let source = text_sources.push("x").unwrap();
    let target: Arc<str> = Arc::from("fixture://local/details.html");
    let mut links = Vec::with_capacity(fragments);
    let mut text = Vec::with_capacity(fragments);
    let mut copy_nodes = Vec::with_capacity(fragments);
    let mut hit_items = Vec::with_capacity(fragments);

    for index in 0..fragments {
        let node = NodeId::from_index(index).unwrap();
        let rect = Rect::new(
            0.0,
            index as f32 * SCROLL_LINE_HEIGHT,
            10.0,
            SCROLL_LINE_HEIGHT,
        );
        let link_rect = if overlap_links {
            Rect::new(0.0, 0.0, 10.0, SCROLL_LINE_HEIGHT)
        } else {
            rect
        };
        let link_index = links.len();
        let text_index = text.len();
        links.push(LinkHitRegion {
            target_node: node,
            rect: link_rect,
            target: Arc::clone(&target),
        });
        text.push(TextHitRegion {
            node,
            source,
            range: TextRange { start: 0, len: 1 },
            shaped_text: None,
            rect,
        });
        copy_nodes.push(CopyTextNode {
            node,
            source,
            hard_breaks_before: u32::from(index != 0),
        });
        hit_items.push(HitTestItem::Text {
            region_index: text_index,
            link_region_index: Some(link_index),
        });
    }

    let mut scene = Scene::default();
    scene.replace(&DisplayList {
        text_sources: text_sources.finish(),
        link_hit_regions: links,
        text_hit_regions: text,
        copy_text_nodes: copy_nodes,
        hit_test_items: hit_items,
        ..DisplayList::default()
    });
    scene
}

fn median_and_p95(mut samples: Vec<Duration>) -> (Duration, Duration) {
    samples.sort_unstable();
    let p95 = samples[(samples.len() - 1) * 95 / 100];
    (samples[samples.len() / 2], p95)
}

fn sample_latency(mut operation: impl FnMut(), samples: usize) -> (Duration, Duration) {
    for _ in 0..10 {
        operation();
    }
    let mut latencies = Vec::with_capacity(samples);
    for _ in 0..samples {
        let started = Instant::now();
        operation();
        latencies.push(started.elapsed());
    }
    median_and_p95(latencies)
}

fn sample_first_caret_key_latency(
    scene: &Scene,
    viewport: ContentViewport,
    start: Point,
    samples: usize,
) -> (Duration, Duration) {
    for _ in 0..10 {
        let mut controller = TextSelectionController::default();
        controller.pointer_down(scene, viewport, PointerButton::Primary, start, false);
        controller.pointer_up(scene, viewport, PointerButton::Primary, start, false);
        black_box(controller.move_caret(scene, TextNavigationKey::ArrowDown, false));
        black_box(controller.focused_position());
    }

    let mut latencies = Vec::with_capacity(samples);
    for _ in 0..samples {
        let mut controller = TextSelectionController::default();
        controller.pointer_down(scene, viewport, PointerButton::Primary, start, false);
        controller.pointer_up(scene, viewport, PointerButton::Primary, start, false);
        let started = Instant::now();
        black_box(controller.move_caret(scene, TextNavigationKey::ArrowDown, false));
        black_box(controller.focused_position());
        latencies.push(started.elapsed());
    }
    median_and_p95(latencies)
}

fn run_case(fragments: usize) {
    let scene = build_scene(fragments, false);
    let overlap_scene = build_scene(fragments, true);
    let scene = black_box(&scene);
    let overlap_scene = black_box(&overlap_scene);
    let viewport = ContentViewport::new(
        Rect::new(0.0, 0.0, 100.0, fragments as f32 * SCROLL_LINE_HEIGHT + 1.0),
        Point::default(),
    );
    let point_miss = Point::new(50.0, 1.0);
    let point_overlap = Point::new(5.0, 5.0);
    let pointer_samples = sample_latency(
        || {
            let mut controller = LinkInteractionController::default();
            black_box(controller.pointer_moved(scene, viewport, point_miss));
            black_box(controller.hovered_link());
        },
        SAMPLE_COUNT,
    );
    let overlap_samples = sample_latency(
        || {
            let mut controller = LinkInteractionController::default();
            black_box(controller.pointer_moved(overlap_scene, viewport, point_overlap));
            black_box(controller.hovered_link());
        },
        SAMPLE_COUNT,
    );
    let focus_samples = sample_latency(
        || {
            let mut controller = LinkInteractionController::default();
            black_box(controller.focus_next_link(scene, false));
            black_box(controller.focused_link());
        },
        SAMPLE_COUNT,
    );
    let mut text = TextSelectionController::default();
    let first = Point::new(1.0, 6.0);
    let last = Point::new(9.0, (fragments - 1) as f32 * SCROLL_LINE_HEIGHT + 6.0);
    let drag_samples = sample_latency(
        || {
            text.pointer_down(scene, viewport, PointerButton::Primary, first, false);
            text.pointer_moved(scene, viewport, last);
            text.pointer_up(scene, viewport, PointerButton::Primary, last, false);
            black_box(text.selection());
        },
        SAMPLE_COUNT,
    );
    let mut caret = TextSelectionController::default();
    caret.pointer_down(scene, viewport, PointerButton::Primary, first, false);
    caret.pointer_up(scene, viewport, PointerButton::Primary, first, false);
    let caret_samples = sample_latency(
        || {
            for _ in 0..CARET_STEPS_PER_SAMPLE {
                if !caret.move_caret(scene, TextNavigationKey::ArrowDown, false) {
                    caret.cancel();
                    caret.pointer_down(scene, viewport, PointerButton::Primary, first, false);
                    caret.pointer_up(scene, viewport, PointerButton::Primary, first, false);
                }
                black_box(caret.focused_position());
            }
        },
        SAMPLE_COUNT,
    );
    let first_key_samples = sample_first_caret_key_latency(scene, viewport, first, SAMPLE_COUNT);
    let caret_index_bytes = caret.caret_index_capacity_bytes();
    let middle = Point::new(1.0, (fragments / 2) as f32 * SCROLL_LINE_HEIGHT + 6.0);
    let middle_first_key_samples =
        sample_first_caret_key_latency(scene, viewport, middle, SAMPLE_COUNT);
    let mut deep_caret = TextSelectionController::default();
    deep_caret.pointer_down(scene, viewport, PointerButton::Primary, middle, false);
    deep_caret.pointer_up(scene, viewport, PointerButton::Primary, middle, false);
    let deep_caret_samples = sample_latency(
        || {
            for _ in 0..CARET_STEPS_PER_SAMPLE {
                if !deep_caret.move_caret(scene, TextNavigationKey::ArrowDown, false) {
                    deep_caret.cancel();
                    deep_caret.pointer_down(scene, viewport, PointerButton::Primary, middle, false);
                    deep_caret.pointer_up(scene, viewport, PointerButton::Primary, middle, false);
                }
                black_box(deep_caret.focused_position());
            }
        },
        SAMPLE_COUNT,
    );
    let copy_samples = sample_latency(
        || {
            black_box(text.copy_selection(scene));
        },
        SAMPLE_COUNT,
    );
    let scene_stats = scene.resource_stats();
    let text_selection_bytes = text.retained_capacity_bytes();
    let image_selection_bytes = ImageSelectionController::default().retained_capacity_bytes();

    println!(
        "{fragments},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{},{},{},{},{},{}",
        pointer_samples.0.as_secs_f64() * 1_000_000.0,
        pointer_samples.1.as_secs_f64() * 1_000_000.0,
        overlap_samples.0.as_secs_f64() * 1_000_000.0,
        overlap_samples.1.as_secs_f64() * 1_000_000.0,
        focus_samples.0.as_secs_f64() * 1_000_000.0,
        focus_samples.1.as_secs_f64() * 1_000_000.0,
        drag_samples.0.as_secs_f64() * 1_000_000.0,
        drag_samples.1.as_secs_f64() * 1_000_000.0,
        first_key_samples.0.as_secs_f64() * 1_000_000.0,
        first_key_samples.1.as_secs_f64() * 1_000_000.0,
        middle_first_key_samples.0.as_secs_f64() * 1_000_000.0,
        middle_first_key_samples.1.as_secs_f64() * 1_000_000.0,
        caret_samples.0.as_secs_f64() * 1_000_000.0,
        caret_samples.1.as_secs_f64() * 1_000_000.0,
        deep_caret_samples.0.as_secs_f64() * 1_000_000.0,
        deep_caret_samples.1.as_secs_f64() * 1_000_000.0,
        copy_samples.0.as_secs_f64() * 1_000_000.0,
        copy_samples.1.as_secs_f64() * 1_000_000.0,
        scene_stats.hit_test_item_capacity,
        scene_stats.link_hit_region_capacity,
        scene_stats.text_hit_region_capacity,
        text_selection_bytes,
        caret_index_bytes,
        image_selection_bytes,
    );
}

fn main() {
    println!(
        "fragments,pointer_miss_p50_us,pointer_miss_p95_us,pointer_overlap_p50_us,pointer_overlap_p95_us,link_focus_p50_us,link_focus_p95_us,drag_p50_us,drag_p95_us,first_arrow_down_p50_us,first_arrow_down_p95_us,middle_first_arrow_down_p50_us,middle_first_arrow_down_p95_us,arrow_down_batch_p50_us,arrow_down_batch_p95_us,middle_arrow_down_batch_p50_us,middle_arrow_down_batch_p95_us,copy_p50_us,copy_p95_us,hit_item_capacity,link_capacity,text_capacity,text_selection_rect_capacity_bytes,caret_index_capacity_bytes,image_selection_rect_capacity_bytes"
    );
    for fragments in [1_000, 10_000] {
        run_case(fragments);
    }
}
