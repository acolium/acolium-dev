use acro_geometry::Size;
use acro_layout::TextMeasurer;
use acro_profile::{ProfileMemoryLedger, TabId, TabLifecycleState, TabMemoryUsage};
use acro_scene::Scene;

struct FixedMeasurer;

impl TextMeasurer for FixedMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Size {
        Size::new(
            text.chars().count() as f32 * font_size * 0.5,
            font_size * 1.2,
        )
    }
}

fn main() {
    let html = include_str!("../../../tests/fixtures/basic.html");
    let output = acro_engine::render_html(html, Size::new(800.0, 600.0), &FixedMeasurer)
        .expect("fixture should render");
    let mut scene = Scene::default();
    scene.replace(&output.display_list);
    let usage = TabMemoryUsage::from_render_output(&output, &scene, 0, 0, 0);
    println!(
        "fixture_categories_bytes dom={} style={} layout={} text={} display_list={} scene={} image_resources={}",
        usage.dom_bytes,
        usage.style_bytes,
        usage.layout_bytes,
        usage.text_bytes,
        usage.display_list_bytes,
        usage.scene_bytes,
        usage.image_resource_bytes
    );
    println!(
        "fixture_lifecycle_cpu_bytes active={} suspended={} discarded={} peak_layout_scratch_bytes={}",
        usage.retained_bytes(TabLifecycleState::Active),
        usage.retained_bytes(TabLifecycleState::Suspended),
        usage.retained_bytes(TabLifecycleState::Discarded),
        output.memory_stats().peak_layout_scratch_bytes
    );

    for count in [1u64, 10, 50] {
        let mut ledger = ProfileMemoryLedger::default();
        // Illustrative shared-resource inputs; this fixture does not instantiate a native renderer,
        // so renderer-owned CPU capacity is intentionally left unmeasured at zero.
        ledger.set_shared_resources(64 * 1024, 0, 8 * 1024 * 1024);
        for id in 0..count {
            ledger.set_tab(TabId::new(id), TabLifecycleState::Active, usage);
        }
        let report = ledger.report();
        println!(
            "tabs={} active_cpu_bytes={} shared_font_cpu_bytes={} renderer_cpu_accounted_bytes={} renderer_gpu_accounted_bytes={}",
            count,
            report.active_tab_cpu_bytes,
            report.shared_font_cpu_bytes,
            report.renderer_cpu_accounted_bytes,
            report.renderer_gpu_accounted_bytes
        );
    }
}
