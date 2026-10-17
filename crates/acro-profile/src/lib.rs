#![forbid(unsafe_code)]
//! Deterministic profile-level accounting for per-tab and shared browser resources.

use std::collections::HashMap;

use acro_engine::RenderOutput;
use acro_scene::Scene;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabId(u64);

impl TabId {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabLifecycleState {
    Active,
    Background,
    Suspended,
    Discarded,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TabMemoryUsage {
    pub dom_bytes: usize,
    pub style_bytes: usize,
    pub layout_bytes: usize,
    pub text_bytes: usize,
    pub display_list_bytes: usize,
    pub scene_bytes: usize,
    pub image_resource_bytes: usize,
    pub pending_encoded_bytes: usize,
    /// Caller-measured page-owner tables/snapshots not represented by `RenderOutput`.
    pub resource_owner_bytes: usize,
    pub session_bytes: usize,
}

impl TabMemoryUsage {
    /// Builds one page snapshot. Shared text and image resource tables are counted from the
    /// `RenderOutput`; the scene contributes only its separately owned command/link buffers.
    #[must_use]
    pub fn from_render_output(
        output: &RenderOutput,
        scene: &Scene,
        pending_encoded_bytes: usize,
        resource_owner_bytes: usize,
        session_bytes: usize,
    ) -> Self {
        let render = output.memory_stats();
        Self {
            dom_bytes: render.dom_bytes,
            style_bytes: render.style_bytes,
            layout_bytes: render.layout_fragment_bytes,
            text_bytes: render.text_resource_bytes,
            display_list_bytes: render.display_list_buffer_bytes,
            scene_bytes: scene.memory_stats().accounted_bytes(),
            image_resource_bytes: render.image_resource_bytes,
            pending_encoded_bytes,
            resource_owner_bytes,
            session_bytes,
        }
    }

    #[must_use]
    pub fn retained_bytes(self, state: TabLifecycleState) -> usize {
        let session = self.session_bytes;
        match state {
            TabLifecycleState::Active | TabLifecycleState::Background => [
                self.dom_bytes,
                self.style_bytes,
                self.layout_bytes,
                self.text_bytes,
                self.display_list_bytes,
                self.scene_bytes,
                self.image_resource_bytes,
                self.pending_encoded_bytes,
                self.resource_owner_bytes,
                session,
            ]
            .into_iter()
            .fold(0usize, usize::saturating_add),
            TabLifecycleState::Suspended => self.dom_bytes.saturating_add(session),
            TabLifecycleState::Discarded => session,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProfileMemoryReport {
    pub active_tabs: usize,
    pub background_tabs: usize,
    pub suspended_tabs: usize,
    pub discarded_tabs: usize,
    pub active_tab_cpu_bytes: usize,
    pub background_tab_cpu_bytes: usize,
    pub suspended_tab_cpu_bytes: usize,
    pub discarded_tab_cpu_bytes: usize,
    pub shared_font_cpu_bytes: usize,
    /// Caller-accounted renderer-owned CPU capacity excluding `shared_font_cpu_bytes`.
    ///
    /// This is an explicit accounting input, not allocator/RSS memory. Callers should include only
    /// renderer CPU storage they can measure without double-counting page or font ownership.
    pub renderer_cpu_accounted_bytes: usize,
    /// Renderer-accounted capacity only; not driver or operating-system GPU memory.
    pub renderer_gpu_accounted_bytes: usize,
}

impl ProfileMemoryReport {
    #[must_use]
    pub fn tab_cpu_bytes(self) -> usize {
        self.active_tab_cpu_bytes
            .saturating_add(self.background_tab_cpu_bytes)
            .saturating_add(self.suspended_tab_cpu_bytes)
            .saturating_add(self.discarded_tab_cpu_bytes)
    }

    #[must_use]
    pub fn owned_cpu_bytes(self) -> usize {
        self.tab_cpu_bytes()
            .saturating_add(self.shared_font_cpu_bytes)
            .saturating_add(self.renderer_cpu_accounted_bytes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TabMemoryEntry {
    state: TabLifecycleState,
    usage: TabMemoryUsage,
}

#[derive(Clone, Debug, Default)]
pub struct ProfileMemoryLedger {
    tabs: HashMap<TabId, TabMemoryEntry>,
    shared_font_cpu_bytes: usize,
    renderer_cpu_accounted_bytes: usize,
    renderer_gpu_accounted_bytes: usize,
}

impl ProfileMemoryLedger {
    /// Replaces the accounting snapshot for a tab, returning its previous record if present.
    pub fn set_tab(
        &mut self,
        id: TabId,
        state: TabLifecycleState,
        usage: TabMemoryUsage,
    ) -> Option<(TabLifecycleState, TabMemoryUsage)> {
        self.tabs
            .insert(id, TabMemoryEntry { state, usage })
            .map(|previous| (previous.state, previous.usage))
    }

    pub fn set_lifecycle(&mut self, id: TabId, state: TabLifecycleState) -> bool {
        let Some(entry) = self.tabs.get_mut(&id) else {
            return false;
        };
        entry.state = state;
        true
    }

    pub fn remove_tab(&mut self, id: TabId) -> bool {
        self.tabs.remove(&id).is_some()
    }

    /// Shared font and renderer capacity is stored once per profile, never once per tab.
    /// `renderer_cpu_accounted_bytes` must exclude the separately supplied font bytes.
    pub fn set_shared_resources(
        &mut self,
        font_cpu_bytes: usize,
        renderer_cpu_accounted_bytes: usize,
        renderer_gpu_accounted_bytes: usize,
    ) {
        self.shared_font_cpu_bytes = font_cpu_bytes;
        self.renderer_cpu_accounted_bytes = renderer_cpu_accounted_bytes;
        self.renderer_gpu_accounted_bytes = renderer_gpu_accounted_bytes;
    }

    #[must_use]
    pub fn report(&self) -> ProfileMemoryReport {
        let mut report = ProfileMemoryReport {
            shared_font_cpu_bytes: self.shared_font_cpu_bytes,
            renderer_cpu_accounted_bytes: self.renderer_cpu_accounted_bytes,
            renderer_gpu_accounted_bytes: self.renderer_gpu_accounted_bytes,
            ..ProfileMemoryReport::default()
        };
        for entry in self.tabs.values() {
            let bytes = entry.usage.retained_bytes(entry.state);
            match entry.state {
                TabLifecycleState::Active => {
                    report.active_tabs += 1;
                    report.active_tab_cpu_bytes = report.active_tab_cpu_bytes.saturating_add(bytes);
                }
                TabLifecycleState::Background => {
                    report.background_tabs += 1;
                    report.background_tab_cpu_bytes =
                        report.background_tab_cpu_bytes.saturating_add(bytes);
                }
                TabLifecycleState::Suspended => {
                    report.suspended_tabs += 1;
                    report.suspended_tab_cpu_bytes =
                        report.suspended_tab_cpu_bytes.saturating_add(bytes);
                }
                TabLifecycleState::Discarded => {
                    report.discarded_tabs += 1;
                    report.discarded_tab_cpu_bytes =
                        report.discarded_tab_cpu_bytes.saturating_add(bytes);
                }
            }
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use acro_geometry::Size;
    use acro_layout::TextMeasurer;
    use acro_scene::Scene;

    use super::{ProfileMemoryLedger, TabId, TabLifecycleState, TabMemoryUsage};

    struct FixedMeasurer;

    impl TextMeasurer for FixedMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            Size::new(
                text.chars().count() as f32 * font_size * 0.5,
                font_size * 1.2,
            )
        }
    }

    fn fixture_usage() -> TabMemoryUsage {
        let html = include_str!("../../../tests/fixtures/basic.html");
        let output = acro_engine::render_html(html, Size::new(800.0, 600.0), &FixedMeasurer)
            .expect("fixture should render");
        let mut scene = Scene::default();
        scene.replace(&output.display_list);
        TabMemoryUsage::from_render_output(&output, &scene, 1_024, 512, 2_048)
    }

    #[test]
    fn lifecycle_accounting_releases_categories_in_order() {
        let usage = fixture_usage();
        assert_eq!(
            usage.retained_bytes(TabLifecycleState::Active),
            usage.dom_bytes
                + usage.style_bytes
                + usage.layout_bytes
                + usage.text_bytes
                + usage.display_list_bytes
                + usage.scene_bytes
                + usage.image_resource_bytes
                + usage.pending_encoded_bytes
                + usage.resource_owner_bytes
                + usage.session_bytes
        );
        assert_eq!(
            usage.retained_bytes(TabLifecycleState::Suspended),
            usage.dom_bytes + usage.session_bytes
        );
        assert_eq!(
            usage.retained_bytes(TabLifecycleState::Discarded),
            usage.session_bytes
        );
        assert!(
            usage.retained_bytes(TabLifecycleState::Active)
                > usage.retained_bytes(TabLifecycleState::Suspended)
        );
        assert!(
            usage.retained_bytes(TabLifecycleState::Suspended)
                > usage.retained_bytes(TabLifecycleState::Discarded)
        );
    }

    #[test]
    fn one_ten_and_fifty_tab_scenarios_scale_tab_cpu_but_share_global_bytes_once() {
        let usage = fixture_usage();
        let active_bytes = usage.retained_bytes(TabLifecycleState::Active);
        for tab_count in [1u64, 10, 50] {
            let mut ledger = ProfileMemoryLedger::default();
            ledger.set_shared_resources(11_000, 22_000, 33_000);
            for id in 0..tab_count {
                ledger.set_tab(TabId::new(id), TabLifecycleState::Active, usage);
            }
            let report = ledger.report();
            assert_eq!(report.active_tabs, tab_count as usize);
            assert_eq!(
                report.active_tab_cpu_bytes,
                active_bytes * tab_count as usize
            );
            assert_eq!(report.shared_font_cpu_bytes, 11_000);
            assert_eq!(report.renderer_cpu_accounted_bytes, 22_000);
            assert_eq!(report.renderer_gpu_accounted_bytes, 33_000);
            assert_eq!(
                report.owned_cpu_bytes(),
                active_bytes * tab_count as usize + 33_000
            );
        }
    }

    #[test]
    fn lifecycle_changes_and_removal_update_the_profile_totals() {
        let usage = fixture_usage();
        let mut ledger = ProfileMemoryLedger::default();
        ledger.set_tab(TabId::new(1), TabLifecycleState::Active, usage);
        assert!(ledger.set_lifecycle(TabId::new(1), TabLifecycleState::Suspended));
        assert_eq!(ledger.report().suspended_tabs, 1);
        assert_eq!(
            ledger.report().suspended_tab_cpu_bytes,
            usage.retained_bytes(TabLifecycleState::Suspended)
        );
        assert!(ledger.remove_tab(TabId::new(1)));
        assert_eq!(ledger.report().tab_cpu_bytes(), 0);
    }
}
