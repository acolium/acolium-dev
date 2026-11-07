use std::hint::black_box;
use std::mem::size_of;
use std::sync::Arc;
use std::time::{Duration, Instant};

use acro_foundation::{Cursor, NodeId};
use acro_geometry::{Point, Rect};
use acro_interaction::{
    ContentViewport, ImageSelectionController, LinkInteractionController, TextNavigationKey,
    TextSelectionController,
};
use acro_layout::CopyTextNode;
use acro_paint::{DisplayList, HitTestItem, LinkHitRegion, NO_CLIP_CONTEXT_ID, TextHitRegion};
use acro_platform::PointerButton;
use acro_scene::Scene;
use acro_text::{
    FontFaceId, ShapedGlyph, ShapedRun, ShapedText, TextDirection, TextRange, TextResourcesBuilder,
};

const SAMPLE_COUNT: usize = 101;
const CARET_STEPS_PER_SAMPLE: usize = 16;
const SCROLL_LINE_HEIGHT: f32 = 12.0;

#[derive(Clone, Copy)]
struct LatencySummary {
    p50: Duration,
    p95: Duration,
    p99: Duration,
}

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
            clip_rect: None,
            target: Arc::clone(&target),
        });
        text.push(TextHitRegion {
            node,
            source,
            range: TextRange { start: 0, len: 1 },
            rendered_range: TextRange { start: 0, len: 1 },
            shaped_text: None,
            letter_spacing: 0.0,
            trailing_spacing: 0.0,
            collapsed_spacing: 0.0,
            leading_collapsed_spacing: 0.0,
            direction: acro_text::TextDirection::LeftToRight,
            rect,
            clip_rect: None,
            clip_context_id: NO_CLIP_CONTEXT_ID,
            cursor: Cursor::Auto,
            selection_enabled: true,
        });
        copy_nodes.push(CopyTextNode {
            node,
            source,
            hard_breaks_before: u32::from(index != 0),
            selection_enabled: true,
        });
        hit_items.push(HitTestItem::Text {
            region_index: text_index,
            link_region_index: Some(link_index),
            clip_context_id: NO_CLIP_CONTEXT_ID,
            pointer_enabled: true,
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

fn build_mixed_bidi_shaped_line(graphemes: usize) -> Scene {
    let ltr_graphemes = graphemes / 2;
    let rtl_graphemes = graphemes - ltr_graphemes;
    let ltr_bytes = ltr_graphemes;
    let rtl_bytes = rtl_graphemes * 'א'.len_utf8();
    let source = format!("{}{}", "a".repeat(ltr_graphemes), "א".repeat(rtl_graphemes));
    let ltr_glyphs = (0..ltr_graphemes)
        .map(|index| ShapedGlyph {
            glyph_id: 1,
            cluster: TextRange {
                start: index as u32,
                len: 1,
            },
            x_advance: 1.0,
            x_offset: 0.0,
            y_offset: 0.0,
        })
        .collect();
    let rtl_glyphs = (0..rtl_graphemes)
        .map(|index| ShapedGlyph {
            glyph_id: 2,
            cluster: TextRange {
                start: (ltr_bytes + index * 'א'.len_utf8()) as u32,
                len: 'א'.len_utf8() as u32,
            },
            x_advance: 1.0,
            x_offset: 0.0,
            y_offset: 0.0,
        })
        .collect();
    let mut text_resources = TextResourcesBuilder::default();
    let source_id = text_resources.push(&source).unwrap();
    let shaped_id = text_resources
        .push_shaped(Arc::new(ShapedText {
            runs: vec![
                ShapedRun {
                    font_face: FontFaceId::new(1).unwrap(),
                    direction: TextDirection::LeftToRight,
                    source_range: TextRange {
                        start: 0,
                        len: ltr_bytes as u32,
                    },
                    glyphs: ltr_glyphs,
                },
                ShapedRun {
                    font_face: FontFaceId::new(1).unwrap(),
                    direction: TextDirection::RightToLeft,
                    source_range: TextRange {
                        start: ltr_bytes as u32,
                        len: rtl_bytes as u32,
                    },
                    glyphs: rtl_glyphs,
                },
            ],
            advance: graphemes as f32,
            line_height: SCROLL_LINE_HEIGHT,
            ascent: 9.0,
            descent: 3.0,
            primary_ascent: 9.0,
            primary_descent: 3.0,
        }))
        .unwrap();
    let mut scene = Scene::default();
    scene.replace(&DisplayList {
        text_sources: text_resources.finish(),
        text_hit_regions: vec![TextHitRegion {
            node: NodeId::from_index(0).unwrap(),
            source: source_id,
            range: TextRange {
                start: 0,
                len: source.len() as u32,
            },
            rendered_range: TextRange {
                start: 0,
                len: source.len() as u32,
            },
            shaped_text: Some(shaped_id),
            letter_spacing: 0.0,
            trailing_spacing: 0.0,
            collapsed_spacing: 0.0,
            leading_collapsed_spacing: 0.0,
            direction: acro_text::TextDirection::LeftToRight,
            rect: Rect::new(0.0, 0.0, graphemes as f32, SCROLL_LINE_HEIGHT),
            clip_rect: None,
            clip_context_id: NO_CLIP_CONTEXT_ID,
            cursor: Cursor::Auto,
            selection_enabled: true,
        }],
        copy_text_nodes: vec![CopyTextNode {
            node: NodeId::from_index(0).unwrap(),
            source: source_id,
            hard_breaks_before: 0,
            selection_enabled: true,
        }],
        hit_test_items: vec![HitTestItem::Text {
            region_index: 0,
            link_region_index: None,
            clip_context_id: NO_CLIP_CONTEXT_ID,
            pointer_enabled: true,
        }],
        ..DisplayList::default()
    });
    scene
}

fn summarize_latency(mut samples: Vec<Duration>) -> LatencySummary {
    samples.sort_unstable();
    let last_index = samples.len() - 1;
    LatencySummary {
        p50: samples[samples.len() / 2],
        p95: samples[last_index * 95 / 100],
        p99: samples[last_index * 99 / 100],
    }
}

fn sample_latency(mut operation: impl FnMut(), samples: usize) -> LatencySummary {
    for _ in 0..10 {
        operation();
    }
    let mut latencies = Vec::with_capacity(samples);
    for _ in 0..samples {
        let started = Instant::now();
        operation();
        latencies.push(started.elapsed());
    }
    summarize_latency(latencies)
}

fn sample_first_caret_key_latency(
    scene: &Scene,
    viewport: ContentViewport,
    start: Point,
    key: TextNavigationKey,
    samples: usize,
) -> LatencySummary {
    for _ in 0..10 {
        let mut controller = TextSelectionController::default();
        controller.pointer_down(scene, viewport, PointerButton::Primary, start, false);
        controller.pointer_up(scene, viewport, PointerButton::Primary, start, false);
        black_box(controller.move_caret(scene, key, false));
        black_box(controller.focused_position());
    }

    let mut latencies = Vec::with_capacity(samples);
    for _ in 0..samples {
        let mut controller = TextSelectionController::default();
        controller.pointer_down(scene, viewport, PointerButton::Primary, start, false);
        controller.pointer_up(scene, viewport, PointerButton::Primary, start, false);
        let started = Instant::now();
        black_box(controller.move_caret(scene, key, false));
        black_box(controller.focused_position());
        latencies.push(started.elapsed());
    }
    summarize_latency(latencies)
}

fn sample_caret_key_batch_latency(
    scene: &Scene,
    viewport: ContentViewport,
    start: Point,
    key: TextNavigationKey,
    steps: usize,
    samples: usize,
) -> LatencySummary {
    let mut latencies = Vec::with_capacity(samples);
    for _ in 0..samples {
        let mut controller = TextSelectionController::default();
        controller.pointer_down(scene, viewport, PointerButton::Primary, start, false);
        controller.pointer_up(scene, viewport, PointerButton::Primary, start, false);
        let started = Instant::now();
        for _ in 0..steps {
            black_box(controller.move_caret(scene, key, false));
            black_box(controller.focused_position());
        }
        latencies.push(started.elapsed());
    }
    summarize_latency(latencies)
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
    let mut scroll_step = 0usize;
    let scroll_probe_viewport = ContentViewport::new(
        Rect::new(0.0, 0.0, 100.0, SCROLL_LINE_HEIGHT * 5.0),
        Point::new(0.0, (fragments / 2) as f32 * SCROLL_LINE_HEIGHT),
    );
    let mut scroll_probe = LinkInteractionController::default();
    scroll_probe.pointer_moved(scene, scroll_probe_viewport, Point::new(5.0, 5.0));
    assert!(scroll_probe.hovered_link().is_some());
    let scroll_samples = sample_latency(
        || {
            let scroll_positions = SAMPLE_COUNT + 10;
            let region = (scroll_step % scroll_positions) * fragments / scroll_positions;
            scroll_step += 1;
            let scrolled_viewport = ContentViewport::new(
                Rect::new(0.0, 0.0, 100.0, SCROLL_LINE_HEIGHT * 5.0),
                Point::new(0.0, region as f32 * SCROLL_LINE_HEIGHT),
            );
            let mut controller = LinkInteractionController::default();
            black_box(controller.pointer_moved(scene, scrolled_viewport, Point::new(5.0, 5.0)));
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
    let first_key_samples = sample_first_caret_key_latency(
        scene,
        viewport,
        first,
        TextNavigationKey::ArrowDown,
        SAMPLE_COUNT,
    );
    let caret_index_bytes = caret.caret_index_capacity_bytes();
    let middle = Point::new(1.0, (fragments / 2) as f32 * SCROLL_LINE_HEIGHT + 6.0);
    let middle_first_key_samples = sample_first_caret_key_latency(
        scene,
        viewport,
        middle,
        TextNavigationKey::ArrowDown,
        SAMPLE_COUNT,
    );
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

    print!("{fragments}");
    for summary in [
        pointer_samples,
        scroll_samples,
        overlap_samples,
        focus_samples,
        drag_samples,
        first_key_samples,
        middle_first_key_samples,
        caret_samples,
        deep_caret_samples,
        copy_samples,
    ] {
        print!(
            ",{:.3},{:.3},{:.3}",
            summary.p50.as_secs_f64() * 1_000_000.0,
            summary.p95.as_secs_f64() * 1_000_000.0,
            summary.p99.as_secs_f64() * 1_000_000.0,
        );
    }
    println!(
        ",{},{},{},{},{},{}",
        scene_stats.hit_test_item_capacity,
        scene_stats.link_hit_region_capacity,
        scene_stats.text_hit_region_capacity,
        text_selection_bytes,
        caret_index_bytes,
        image_selection_bytes,
    );
}

fn run_mixed_bidi_shaped_line_case() {
    let graphemes = 10_000;
    let scene = build_mixed_bidi_shaped_line(graphemes);
    let scene = black_box(&scene);
    let viewport = ContentViewport::new(
        Rect::new(0.0, 0.0, graphemes as f32 + 1.0, SCROLL_LINE_HEIGHT + 1.0),
        Point::default(),
    );
    let start = Point::new(graphemes as f32 * 0.75, 6.0);
    let mut movement_probe = TextSelectionController::default();
    movement_probe.pointer_down(scene, viewport, PointerButton::Primary, start, false);
    movement_probe.pointer_up(scene, viewport, PointerButton::Primary, start, false);
    let initial_position = movement_probe.focused_position();
    assert!(movement_probe.move_caret(scene, TextNavigationKey::ArrowRight, false));
    assert_ne!(movement_probe.focused_position(), initial_position);
    for _ in 1..CARET_STEPS_PER_SAMPLE {
        assert!(movement_probe.move_caret(scene, TextNavigationKey::ArrowRight, false));
    }
    let first_arrow_right = sample_first_caret_key_latency(
        scene,
        viewport,
        start,
        TextNavigationKey::ArrowRight,
        SAMPLE_COUNT,
    );
    let arrow_right_batch = sample_caret_key_batch_latency(
        scene,
        viewport,
        start,
        TextNavigationKey::ArrowRight,
        CARET_STEPS_PER_SAMPLE,
        SAMPLE_COUNT,
    );
    let mut caret = TextSelectionController::default();
    caret.pointer_down(scene, viewport, PointerButton::Primary, start, false);
    caret.pointer_up(scene, viewport, PointerButton::Primary, start, false);
    black_box(caret.move_caret(scene, TextNavigationKey::ArrowRight, false));
    let source_bytes = scene
        .text_source(scene.text_hit_regions()[0].source)
        .unwrap()
        .len();
    let shaped_glyphs = scene
        .shaped_text(scene.text_hit_regions()[0].shaped_text.unwrap())
        .unwrap()
        .runs
        .iter()
        .map(|run| run.glyphs.len())
        .sum::<usize>();

    println!(
        "{graphemes},{source_bytes},{shaped_glyphs},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{}",
        first_arrow_right.p50.as_secs_f64() * 1_000_000.0,
        first_arrow_right.p95.as_secs_f64() * 1_000_000.0,
        first_arrow_right.p99.as_secs_f64() * 1_000_000.0,
        arrow_right_batch.p50.as_secs_f64() * 1_000_000.0,
        arrow_right_batch.p95.as_secs_f64() * 1_000_000.0,
        arrow_right_batch.p99.as_secs_f64() * 1_000_000.0,
        caret.caret_index_capacity_bytes(),
    );
}

fn main() {
    println!("# hit_test_item_bytes={}", size_of::<HitTestItem>());
    print!("fragments");
    for metric in [
        "pointer_miss",
        "pointer_after_scroll",
        "pointer_overlap",
        "link_focus",
        "drag",
        "first_arrow_down",
        "middle_first_arrow_down",
        "arrow_down_batch",
        "middle_arrow_down_batch",
        "copy",
    ] {
        print!(",{metric}_p50_us,{metric}_p95_us,{metric}_p99_us");
    }
    println!(
        ",hit_item_capacity,link_capacity,text_capacity,text_selection_rect_capacity_bytes,caret_index_capacity_bytes,image_selection_rect_capacity_bytes"
    );
    for fragments in [1_000, 10_000, 100_000] {
        run_case(fragments);
    }
    println!(
        "shaped_line_graphemes,source_bytes,shaped_glyphs,first_arrow_right_p50_us,first_arrow_right_p95_us,first_arrow_right_p99_us,16x_arrow_right_p50_us,16x_arrow_right_p95_us,16x_arrow_right_p99_us,caret_index_capacity_bytes"
    );
    run_mixed_bidi_shaped_line_case();
}
