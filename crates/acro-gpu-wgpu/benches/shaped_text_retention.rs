#[cfg(target_os = "macos")]
mod macos {
    use std::hint::black_box;
    use std::time::Instant;

    use acro_dom::DEFAULT_MAX_DOCUMENT_STRING_BYTES;
    use acro_engine::render_html;
    use acro_geometry::Size;
    use acro_gpu_wgpu::{SystemFont, TextMeasurer};
    use acro_scene::Scene;

    const SAMPLE_COUNT: usize = 7;
    const NEAR_LIMIT_SAMPLE_COUNT: usize = 3;
    const NEAR_LIMIT_HEADROOM_BYTES: usize = 2_048;
    const NEAR_LIMIT_ALT_BYTES: usize =
        DEFAULT_MAX_DOCUMENT_STRING_BYTES - NEAR_LIMIT_HEADROOM_BYTES;
    const TEXT_BYTES: usize = 65_536;
    const MANY_TEXT_NODES: usize = 1_024;
    const MANY_NODE_TEXT_BYTES: usize = TEXT_BYTES / MANY_TEXT_NODES;
    const TEXT_PATTERN: &str = "long text with spaces and words ";
    const ALT_TEXT_SIZES: [(&str, usize); 3] = [
        ("broken-image-alt-64k", TEXT_BYTES),
        ("broken-image-alt-256k", TEXT_BYTES * 4),
        ("broken-image-alt-1m", TEXT_BYTES * 16),
    ];

    struct Workload {
        name: &'static str,
        html: String,
        expected_source_bytes: usize,
        near_document_limit: bool,
        sample_count: usize,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct RetainedCounts {
        source_bytes: usize,
        dom_string_payload_bytes: usize,
        shaped_text_count: usize,
        shaped_glyph_count: usize,
        shaped_text_table_bytes: usize,
        shaped_allocation_bytes: usize,
        shaped_run_capacity_bytes: usize,
        shaped_glyph_capacity_bytes: usize,
        text_fragment_count: usize,
        paint_command_count: usize,
        text_hit_region_count: usize,
        hit_test_item_count: usize,
        render_retained_bytes: usize,
        scene_retained_bytes: usize,
        render_and_scene_retained_bytes: usize,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct CacheCounts {
        hits: usize,
        misses: usize,
        cached_runs: usize,
        retained_bytes: usize,
        fallback_faces: usize,
        fallback_retained_bytes: usize,
    }

    #[derive(Clone, Copy)]
    struct TimingCounts {
        total_ns: u64,
        layout_ns: u64,
        paint_ns: u64,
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
        let mut workloads = vec![
            Workload {
                name: "one-long-text-node",
                html: paragraph,
                expected_source_bytes: TEXT_BYTES,
                near_document_limit: false,
                sample_count: SAMPLE_COUNT,
            },
            Workload {
                name: "many-text-nodes",
                html: many_nodes,
                expected_source_bytes: TEXT_BYTES,
                near_document_limit: false,
                sample_count: SAMPLE_COUNT,
            },
        ];
        workloads.extend(ALT_TEXT_SIZES.into_iter().map(|(name, source_bytes)| {
            let alternative_text = TEXT_PATTERN.repeat(source_bytes / TEXT_PATTERN.len());
            Workload {
                name,
                html: format!("<img src='memory:missing' alt='{alternative_text}'>"),
                expected_source_bytes: source_bytes,
                near_document_limit: false,
                sample_count: SAMPLE_COUNT,
            }
        }));
        if std::env::var("ACRO_SHAPED_TEXT_INCLUDE_NEAR_LIMIT_ALT").is_ok_and(|value| value == "1")
        {
            let alternative_text = text_with_bytes(NEAR_LIMIT_ALT_BYTES);
            workloads.push(Workload {
                name: "broken-image-alt-near-dom-limit",
                html: format!("<img src='memory:missing' alt='{alternative_text}'>"),
                expected_source_bytes: NEAR_LIMIT_ALT_BYTES,
                near_document_limit: true,
                sample_count: NEAR_LIMIT_SAMPLE_COUNT,
            });
        }
        workloads
    }

    fn text_with_bytes(bytes: usize) -> String {
        let mut text = TEXT_PATTERN.repeat(bytes / TEXT_PATTERN.len());
        text.push_str(&TEXT_PATTERN[..bytes % TEXT_PATTERN.len()]);
        text
    }

    fn median(mut values: Vec<u64>) -> u64 {
        values.sort_unstable();
        values[values.len() / 2]
    }

    fn cache_counts(font: &SystemFont) -> CacheCounts {
        let stats = font.shaping_cache_stats();
        CacheCounts {
            hits: stats.hit_count,
            misses: stats.miss_count,
            cached_runs: stats.cached_run_count,
            retained_bytes: stats.retained_bytes,
            fallback_faces: stats.fallback_face_count,
            fallback_retained_bytes: stats.fallback_retained_bytes,
        }
    }

    fn render_once(
        workload: &Workload,
        viewport_height: f32,
        font: &SystemFont,
    ) -> (RetainedCounts, u64, u64, u64) {
        let started = Instant::now();
        let output = render_html(
            &workload.html,
            Size::new(320.0, viewport_height),
            font as &dyn TextMeasurer,
        )
        .expect("synthetic retention workload should render");
        let total_ns = started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        let layout_ns = output.metrics.layout_ns;
        let paint_ns = output.metrics.paint_ns;
        assert_eq!(
            output.metrics.text_source_bytes,
            workload.expected_source_bytes
        );
        let dom_string_payload_bytes = output.document.memory_stats().string_payload_bytes;
        if workload.near_document_limit {
            assert!(dom_string_payload_bytes <= DEFAULT_MAX_DOCUMENT_STRING_BYTES);
            assert!(
                DEFAULT_MAX_DOCUMENT_STRING_BYTES - dom_string_payload_bytes
                    <= NEAR_LIMIT_HEADROOM_BYTES
            );
        }

        let text_memory = output.layout.text_sources.memory_stats();
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        let scene_memory = scene.memory_stats();
        let render_retained_bytes = output.memory_stats().retained_bytes();
        let scene_retained_bytes = scene_memory.accounted_bytes();
        let counts = RetainedCounts {
            source_bytes: output.metrics.text_source_bytes,
            dom_string_payload_bytes,
            shaped_text_count: output.layout.text_sources.stats().shaped_text_count,
            shaped_glyph_count: output.layout.text_sources.stats().shaped_glyph_count,
            shaped_text_table_bytes: text_memory.shaped_text_table_capacity_bytes,
            shaped_allocation_bytes: text_memory.shaped_text_allocation_bytes,
            shaped_run_capacity_bytes: text_memory.shaped_run_capacity_bytes,
            shaped_glyph_capacity_bytes: text_memory.shaped_glyph_capacity_bytes,
            text_fragment_count: output.layout.text.len(),
            paint_command_count: output.display_list.commands.len(),
            text_hit_region_count: output.display_list.text_hit_regions.len(),
            hit_test_item_count: output.display_list.hit_test_items.len(),
            render_retained_bytes,
            scene_retained_bytes,
            render_and_scene_retained_bytes: render_retained_bytes
                .saturating_add(scene_retained_bytes),
        };
        black_box((&output.document, &scene, counts));
        (counts, total_ns, layout_ns, paint_ns)
    }

    fn run_cold_case(workload: &Workload, viewport_height: f32, font: &SystemFont) {
        let mut total_ns = Vec::with_capacity(workload.sample_count);
        let mut layout_ns = Vec::with_capacity(workload.sample_count);
        let mut paint_ns = Vec::with_capacity(workload.sample_count);
        let mut counts = None;
        let mut cache = None;

        for _ in 0..workload.sample_count {
            font.trim_memory();
            let (counts_now, total, layout, paint) = render_once(workload, viewport_height, font);
            let cache_now = cache_counts(font);
            assert!(
                counts
                    .replace(counts_now)
                    .is_none_or(|previous| previous == counts_now)
            );
            assert!(
                cache
                    .replace(cache_now)
                    .is_none_or(|previous| previous == cache_now)
            );
            total_ns.push(total);
            layout_ns.push(layout);
            paint_ns.push(paint);
        }

        print_row(
            "cold",
            workload,
            viewport_height,
            counts.expect("at least one sample"),
            cache.expect("at least one sample"),
            TimingCounts {
                total_ns: median(total_ns),
                layout_ns: median(layout_ns),
                paint_ns: median(paint_ns),
            },
        );
    }

    fn run_warm_case(workload: &Workload, viewport_height: f32, font: &SystemFont) {
        font.trim_memory();
        let _ = render_once(workload, viewport_height, font);
        let cache_before = cache_counts(font);
        let mut total_ns = Vec::with_capacity(workload.sample_count);
        let mut layout_ns = Vec::with_capacity(workload.sample_count);
        let mut paint_ns = Vec::with_capacity(workload.sample_count);
        let mut counts = None;

        for _ in 0..workload.sample_count {
            let (counts_now, total, layout, paint) = render_once(workload, viewport_height, font);
            assert!(
                counts
                    .replace(counts_now)
                    .is_none_or(|previous| previous == counts_now)
            );
            total_ns.push(total);
            layout_ns.push(layout);
            paint_ns.push(paint);
        }

        let cache_after = cache_counts(font);
        let cache_delta = CacheCounts {
            hits: cache_after.hits.saturating_sub(cache_before.hits),
            misses: cache_after.misses.saturating_sub(cache_before.misses),
            cached_runs: cache_after.cached_runs,
            retained_bytes: cache_after.retained_bytes,
            fallback_faces: cache_after.fallback_faces,
            fallback_retained_bytes: cache_after.fallback_retained_bytes,
        };
        print_row(
            "warm",
            workload,
            viewport_height,
            counts.expect("at least one sample"),
            cache_delta,
            TimingCounts {
                total_ns: median(total_ns),
                layout_ns: median(layout_ns),
                paint_ns: median(paint_ns),
            },
        );
    }

    fn print_row(
        temperature: &str,
        workload: &Workload,
        viewport_height: f32,
        retained: RetainedCounts,
        cache: CacheCounts,
        timing: TimingCounts,
    ) {
        println!(
            "{temperature},{workload},{viewport_height:.0},{sample_count},{source_bytes},{dom_string_payload_bytes},{shaped_text_count},{shaped_glyph_count},{shaped_text_table_bytes},{shaped_allocation_bytes},{shaped_run_capacity_bytes},{shaped_glyph_capacity_bytes},{text_fragments},{paint_commands},{text_hit_regions},{hit_test_items},{render_retained_bytes},{scene_retained_bytes},{render_and_scene_retained_bytes},{cache_hits},{cache_misses},{cache_run_count},{cache_payload_bytes},{fallback_face_count},{fallback_font_bytes},{total_microseconds:.3},{layout_microseconds:.3},{paint_microseconds:.3}",
            workload = workload.name,
            sample_count = workload.sample_count,
            source_bytes = retained.source_bytes,
            dom_string_payload_bytes = retained.dom_string_payload_bytes,
            shaped_text_count = retained.shaped_text_count,
            shaped_glyph_count = retained.shaped_glyph_count,
            shaped_text_table_bytes = retained.shaped_text_table_bytes,
            shaped_allocation_bytes = retained.shaped_allocation_bytes,
            shaped_run_capacity_bytes = retained.shaped_run_capacity_bytes,
            shaped_glyph_capacity_bytes = retained.shaped_glyph_capacity_bytes,
            text_fragments = retained.text_fragment_count,
            paint_commands = retained.paint_command_count,
            text_hit_regions = retained.text_hit_region_count,
            hit_test_items = retained.hit_test_item_count,
            render_retained_bytes = retained.render_retained_bytes,
            scene_retained_bytes = retained.scene_retained_bytes,
            render_and_scene_retained_bytes = retained.render_and_scene_retained_bytes,
            cache_hits = cache.hits,
            cache_misses = cache.misses,
            cache_run_count = cache.cached_runs,
            cache_payload_bytes = cache.retained_bytes,
            fallback_face_count = cache.fallback_faces,
            fallback_font_bytes = cache.fallback_retained_bytes,
            total_microseconds = timing.total_ns as f64 / 1_000.0,
            layout_microseconds = timing.layout_ns as f64 / 1_000.0,
            paint_microseconds = timing.paint_ns as f64 / 1_000.0,
        );
    }

    pub fn run() {
        println!(
            "temperature,workload,viewport_height,sample_count,source_bytes,dom_string_payload_bytes,shaped_text_count,shaped_glyph_count,shaped_text_table_bytes,shaped_allocation_bytes,shaped_run_capacity_bytes,shaped_glyph_capacity_bytes,text_fragments,paint_commands,text_hit_regions,hit_test_items,render_retained_bytes,scene_retained_bytes,render_and_scene_retained_bytes,cache_hits,cache_misses,cache_run_count,cache_payload_bytes,fallback_face_count,fallback_font_bytes,total_microseconds,layout_microseconds,paint_microseconds"
        );
        let font = SystemFont::load_default().expect("macOS system sans-serif font should load");
        for workload in workloads() {
            for viewport_height in [120.0, 20_000.0] {
                run_cold_case(&workload, viewport_height, &font);
                run_warm_case(&workload, viewport_height, &font);
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn main() {
    macos::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("shaped_text_retention requires macOS SystemFont");
}
