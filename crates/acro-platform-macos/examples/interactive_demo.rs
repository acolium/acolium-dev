#[cfg(target_os = "macos")]
mod demo {
    use std::collections::{HashMap, VecDeque};
    use std::error::Error;
    use std::fmt;
    use std::sync::{Arc, OnceLock};
    use std::time::{Duration, Instant};

    use acro_browser::{
        BrowserKey, BrowserTask, BrowserTaskEvent, BrowserTaskPopOutcome, BrowserTaskPushOutcome,
        BrowserTaskQueue, DocumentSnapshot, DocumentSnapshotLimits, DocumentSnapshotTakeOutcome,
        KeyboardActivationKey, NavigationController, NavigationGeneration,
        PAGE_WORKER_DISPATCH_RESULT_CAPACITY, PageDispatchDiagnostics, PageTaskDispatchOutcome,
        PageWorker, PageWorkerDispatchResult, PageWorkerSubmitOutcome, TextareaVisualCaretTarget,
    };
    use acro_dom::{Document, ElementData, NodeKind};
    use acro_engine::{
        PipelineMetrics, RenderOutput,
        render_document_with_linked_stylesheets_and_images_with_interaction_state,
        render_document_with_linked_stylesheets_and_images_with_interaction_state_if_styles_changed,
    };
    use acro_geometry::{Point, Rect, Size};
    use acro_gpu::{FrameDescriptor, GpuRenderer};
    use acro_gpu_wgpu::{SystemFont, TextMeasurer, WgpuRenderer};
    use acro_image::ImageResourcesBuilder;
    use acro_interaction::{
        AltSelectionPolicy, ContentViewport, ElementClickController, ElementKeyboardController,
        ImageSelectionController, LinkInteractionController, NavigationRequest,
        PageZoomAnchorPolicy, PageZoomPolicy, ScrollbarAxis, ScrollbarGeometry, ScrollbarPlacement,
        ScrollbarPolicy, ScrollbarTrackClickBehavior, ScrollbarVisibility, TextNavigationKey,
        TextSelectionController, clipped_outline_rects, compute_scrollbar_layout_with_visibility,
        hit_text_input_caret, pointer_drag_threshold_exceeded, text_input_visual_vertical_target,
    };
    use acro_paint::{DisplayCommand, HitTestItem};
    use acro_platform::{
        ApplicationHandler, CursorStyle, KeyboardKey, PlatformEvent, PointerButton, SurfaceMetrics,
    };
    use acro_platform_macos::{MacApplication, MacPointerSample, MacWindow, MacWindowHandler};
    use acro_scene::{
        OverlayRect, Scene, SceneBlockScrollPort, SceneGeneration, SceneHit, ScrollbarOverlayRect,
    };
    use acro_script::{ScriptLimits, ScriptRuntime, ScriptValue};
    use acro_style::{
        Color, Display, Overflow, ScrollbarColor, ScrollbarStyle, ViewportOverflow, Visibility,
    };
    use unicode_segmentation::UnicodeSegmentation;

    const INDEX_HTML: &str = "<!doctype html><html><head><style>.script-ran { color: green; } .button-hidden { display: none; } a:hover { color: #cc0000; } #fixture-button:hover, #fixture-action-input:hover { background-color: #eef2ff; } a:focus, #fixture-button:focus, #fixture-action-input:focus { background-color: #ffff00; } #fixture-button { cursor: pointer; } #fixture-button:active, #fixture-action-input:active { background-color: #dbeafe; } #fixture-checkbox { display: block; width: 18px; height: 18px; background-color: #e5e7eb; cursor: pointer; } #fixture-checkbox:checked { background-color: #16a34a; } #fixture-checkbox:focus { background-color: #facc15; } #fixture-checkbox:checked:focus { background-color: #16a34a; } #fixture-checkbox:active { background-color: #2563eb; } #fixture-radio-one, #fixture-radio-two { display: block; width: 18px; height: 18px; background-color: #e5e7eb; cursor: pointer; } #fixture-radio-one:checked, #fixture-radio-two:checked { background-color: #16a34a; } #fixture-radio-one:focus, #fixture-radio-two:focus { background-color: #facc15; } #fixture-radio-one:checked:focus, #fixture-radio-two:checked:focus { background-color: #16a34a; } #fixture-radio-one:active, #fixture-radio-two:active { background-color: #2563eb; } #fixture-text-input:focus { background-color: #ffedd5; } #fixture-textarea { width: 200px; height: 72px; } #fixture-listbox { display: block; border: 1px solid #6b7280; width: 200px; cursor: pointer; } #fixture-listbox:focus { background-color: #fef3c7; } #fixture-listbox option { display: block; } #fixture-listbox option:checked { background-color: #bfdbfe; } #fixture-listbox option:disabled { color: #6b7280; } #fixture-single-select { display: block; width: 200px; height: 30px; border: 1px solid #6b7280; background-color: #f9fafb; cursor: pointer; } #fixture-single-select:focus { background-color: #fef3c7; } #fixture-single-select option { display: none; } #script-status:active { background-color: #ffe0e0; } #script-status:hover { color: blue; } #hide-before-selection:hover { display: none; } #script-action:target, #picture:target { background-color: #e8f0ff; } label[for] { cursor: pointer; }</style></head><body id=\"fixture-page\">\
        <h1 id=\"top\">Acrolium interactive demo</h1>\
        <p>Move over a link, select text, drag across an image, or drag within the text input to select its value.</p>\
        <p><a href=\"details.html#destination\">Open the local details page</a>.</p>\
        <p><a href=\"#picture\">Jump to the image on this page</a>.</p>\
        <p><a id=\"run-script\" href=\"#script-action\">Run the trusted JavaScript fixture</a>.</p>\
        <p><button id=\"fixture-button\">Run the fixture from the keyboard</button></p>\
        <p><input id=\"fixture-checkbox\" type=\"checkbox\"><label id=\"fixture-checkbox-label\" for=\"fixture-checkbox\">Toggle the fixture checkbox with a click or Space.</label></p>\
        <p><input id=\"fixture-radio-one\" type=\"radio\" name=\"fixture-choice\" value=\"one\" checked><label id=\"fixture-radio-one-label\" for=\"fixture-radio-one\">Choose the first fixture option with a click, Space, or an arrow key.</label></p>\
        <p><input id=\"fixture-radio-two\" type=\"radio\" name=\"fixture-choice\" value=\"two\"><label id=\"fixture-radio-two-label\" for=\"fixture-radio-two\">Choose the second fixture option with a click, Space, or an arrow key.</label></p>\
        <form id=\"fixture-reset-form\"><p><label id=\"fixture-text-input-label\" for=\"fixture-text-input\">Text input:</label> <input id=\"fixture-text-input\" type=\"text\" value=\"Acrolium input\" size=\"20\"></p><p><input id=\"fixture-reset-input\" type=\"reset\" value=\"Reset text input\"></p></form>\
        <p id=\"script-status\">The trusted JavaScript fixture has not run.</p>\
        <h2 id=\"script-action\">Trusted JavaScript fixture</h2>\
        <p><a id=\"stable-hover\" href=\"#top\" style=\"color: #cc0000\">Scroll with the pointer over this link</a></p>\
        <p><a id=\"hide-before-selection\" href=\"#top\">Hide this earlier text on hover</a></p>\
        <p id=\"selection\">Drag across this sentence to select and copy its text.</p>\
        <p>This offline fixture stays in the demo and never loads a network resource.</p>\
        <p>Scroll keeps the retained page scene and only changes the document transform.</p>\
        <p>The local image selection copies its alt text when bitmap clipboard export is absent.</p>\
        <h2 id=\"picture\">Image selection</h2>\
        <p><img src=\"explicit.png\" width=\"80\" height=\"36\" alt=\"specimen\"> <a href=\"details.html#destination\"><img src=\"explicit.png\" width=\"80\" height=\"36\" alt=\"linked specimen\"></a></p>\
        <p><label id=\"fixture-textarea-label\" for=\"fixture-textarea\">Multiline text area:</label><br><textarea id=\"fixture-textarea\" cols=\"24\" rows=\"3\">First row wraps across the small textarea width.&#10;Short row&#10;Last row.</textarea></p>\
        <p><a href=\"#top\">Return to the top</a></p><p><label id=\"fixture-action-input-label\" for=\"fixture-action-input\">Run the input button:</label> <input id=\"fixture-action-input\" type=\"button\" value=\"Run action\"></p><p><label id=\"fixture-listbox-label\" for=\"fixture-listbox\">Delivery window:</label><br><select id=\"fixture-listbox\" size=\"2\"><option id=\"fixture-listbox-option-morning\" value=\"morning\" selected>Morning</option><optgroup label=\"Unavailable\" disabled><option value=\"closed\">Closed</option></optgroup><optgroup label=\"Available\"><option id=\"fixture-listbox-option-evening\" value=\"evening\">Evening</option></optgroup></select></p><p><label id=\"fixture-single-select-label\" for=\"fixture-single-select\">Primary language:</label> <select id=\"fixture-single-select\"><option id=\"fixture-single-select-option-en\" value=\"en\" selected>English</option><option id=\"fixture-single-select-option-ja\" value=\"ja\">日本語</option><option disabled>Unavailable</option><option id=\"fixture-single-select-option-fr\" value=\"fr\">Français</option></select></p></body></html>";

    const DETAILS_HTML: &str = "<!doctype html><html><body>\
        <h1 id=\"top\">Local details</h1>\
        <p>This second page is compiled into the opt-in demo.</p>\
        <p>Navigation is limited to the two fixture routes in this example.</p>\
        <p>No scripts, external links, file URLs, or network requests are executed.</p>\
        <p>History is held in memory and has a fixed entry limit.</p>\
        <h2 id=\"destination\">Destination</h2>\
        <p>The fragment target is resolved against this trusted fixture page.</p>\
        <p><a id=\"return-demo\" href=\"index.html#top\">Return to the demo page</a></p>\
        </body></html>";

    const MAX_HREF_BYTES: usize = 512;
    const MAX_FRAGMENT_BYTES: usize = 128;
    const MAX_ADDRESS_INPUT_BYTES: usize = 256;
    const CHROME_HEIGHT: f32 = 48.0;
    const PRIMARY_DOUBLE_CLICK_THRESHOLDS: PrimaryDoubleClickThresholds =
        PrimaryDoubleClickThresholds {
            max_interval: Duration::from_millis(500),
            max_distance: 4.0,
        };
    const ADDRESS_LEFT: f32 = 196.0;
    const ADDRESS_RIGHT_INSET: f32 = 8.0;
    const ZOOM_GROUP_WIDTH: f32 = 120.0;
    const ZOOM_GROUP_RIGHT_INSET: f32 = 8.0;
    const ZOOM_GROUP_MINIMUM_X: f32 = 194.0;
    const ZOOM_CONTROLS_MINIMUM_VIEWPORT_WIDTH: f32 = 640.0;
    const ADDRESS_TEXT_LEFT_INSET: f32 = 8.0;
    const ADDRESS_TEXT_RIGHT_INSET: f32 = 8.0;
    const ADDRESS_TEXT_FONT_SIZE: f32 = 13.0;
    const ADDRESS_CARET_WIDTH: f32 = 1.5;
    const ADDRESS_TEXT_OVERLAY_INDEX: usize = 14;
    const ADDRESS_STATUS_OVERLAY_INDEX: usize = 15;
    const SINGLE_SELECT_LABEL_OVERLAY_INDEX: usize = 16;
    const SINGLE_SELECT_ARROW_OVERLAY_INDEX: usize = 17;
    const SINGLE_SELECT_FACE_FONT_SIZE: f32 = 13.0;
    const SINGLE_SELECT_LABEL_MAX_BYTES: usize = 128;
    const SCROLLBAR_THICKNESS: f32 = 12.0;
    const SCROLLBAR_THIN_THICKNESS: f32 = 6.0;
    const SCROLLBAR_MINIMUM_THUMB: f32 = 20.0;
    const PENDING_DEFAULT_CAPACITY: usize = PAGE_WORKER_DISPATCH_RESULT_CAPACITY;
    const PENDING_TAB_EVENT_CAPACITY: usize = PAGE_WORKER_DISPATCH_RESULT_CAPACITY;
    const PENDING_RADIO_EVENT_CAPACITY: usize = PAGE_WORKER_DISPATCH_RESULT_CAPACITY;
    const PENDING_TEXTAREA_EVENT_CAPACITY: usize = PAGE_WORKER_DISPATCH_RESULT_CAPACITY;
    const PENDING_LABEL_EVENT_CAPACITY: usize = PAGE_WORKER_DISPATCH_RESULT_CAPACITY;

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct PrimaryDoubleClickThresholds {
        max_interval: Duration,
        max_distance: f32,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct RecentPrimaryClick {
        generation: NavigationGeneration,
        target: acro_foundation::NodeId,
        release_position: Point,
        pressed_at: Instant,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct PrimaryClickCandidate {
        generation: NavigationGeneration,
        target: acro_foundation::NodeId,
        pressed_at: Instant,
        completes_double_click: bool,
    }

    #[derive(Clone, Debug, PartialEq)]
    struct SingleSelectFace {
        select: acro_foundation::NodeId,
        document_rect: Rect,
        label: Arc<str>,
        arrow: Arc<str>,
        empty_text: Arc<str>,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct ViewportTextLayout {
        origin: Point,
        clip_rect: Option<Rect>,
        baseline_y: f32,
        font_size: f32,
        visible: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct ScrollbarDrag {
        geometry: ScrollbarGeometry,
        pointer_start: Point,
        scroll_offset_start: f32,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct TextareaScrollbarDrag {
        generation: NavigationGeneration,
        target: acro_foundation::NodeId,
        content_rect: Rect,
        content_width: f32,
        visible_line_count: usize,
        geometry: ScrollbarGeometry,
        pointer_start: Point,
        scroll_offset_start: f32,
        maximum_top_visual_line: u32,
        line_height: f32,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct TextareaScrollbarMetrics {
        generation: NavigationGeneration,
        rendered_revision: u64,
        target: acro_foundation::NodeId,
        geometry: ScrollbarGeometry,
        current_top_visual_line: f32,
        maximum_top_visual_line: u32,
        line_height: f32,
        color: ScrollbarColor,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct BlockScrollbarMetrics {
        generation: NavigationGeneration,
        document_revision: u64,
        scene_generation: SceneGeneration,
        port: SceneBlockScrollPort,
        geometry: ScrollbarGeometry,
        thumb_color: Color,
        track_color: Color,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct BlockScrollbarDrag {
        metrics: BlockScrollbarMetrics,
        pointer_start: Point,
        scroll_offset_start: f32,
    }

    fn primary_double_click_matches(
        previous: RecentPrimaryClick,
        target: acro_foundation::NodeId,
        generation: NavigationGeneration,
        position: Point,
        now: Instant,
        thresholds: PrimaryDoubleClickThresholds,
    ) -> bool {
        previous.target == target
            && previous.generation == generation
            && now
                .checked_duration_since(previous.pressed_at)
                .is_some_and(|elapsed| elapsed <= thresholds.max_interval)
            && point_within_distance(previous.release_position, position, thresholds.max_distance)
    }

    fn point_within_distance(start: Point, current: Point, max_distance: f32) -> bool {
        if !start.x.is_finite()
            || !start.y.is_finite()
            || !current.x.is_finite()
            || !current.y.is_finite()
            || !max_distance.is_finite()
            || max_distance < 0.0
        {
            return false;
        }
        let delta_x = f64::from(current.x) - f64::from(start.x);
        let delta_y = f64::from(current.y) - f64::from(start.y);
        let max_distance = f64::from(max_distance);
        delta_x * delta_x + delta_y * delta_y <= max_distance * max_distance
    }

    fn unicode_word_range_at(text: &str, offset: usize) -> Option<(usize, usize)> {
        if text.is_empty() || offset > text.len() || !text.is_char_boundary(offset) {
            return None;
        }

        let mut previous: Option<(usize, usize, &str)> = None;
        for (start, segment) in text.split_word_bound_indices() {
            let end = start + segment.len();
            if start < offset && offset < end {
                return Some((start, end));
            }
            if offset == start {
                if let Some((previous_start, previous_end, previous_segment)) = previous {
                    let current_is_whitespace = segment.chars().all(char::is_whitespace);
                    if unicode_word_segment(previous_segment)
                        && (current_is_whitespace || unicode_word_segment(segment))
                    {
                        return Some((previous_start, previous_end));
                    }
                }
                return Some((start, end));
            }
            previous = Some((start, end, segment));
        }

        previous.map(|(start, end, _)| (start, end))
    }

    fn unicode_word_segment(segment: &str) -> bool {
        segment
            .chars()
            .any(|character| character.is_alphanumeric() || character == '_')
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    enum ChromeControl {
        Back,
        Forward,
        Reload,
        Address,
        ZoomOut,
        ZoomReset,
        ZoomIn,
    }

    const CHROME_CONTROLS: [ChromeControl; 7] = [
        ChromeControl::Back,
        ChromeControl::Forward,
        ChromeControl::Reload,
        ChromeControl::Address,
        ChromeControl::ZoomOut,
        ChromeControl::ZoomReset,
        ChromeControl::ZoomIn,
    ];

    const CHROME_BUTTONS: [ChromeControl; 6] = [
        ChromeControl::Back,
        ChromeControl::Forward,
        ChromeControl::Reload,
        ChromeControl::ZoomOut,
        ChromeControl::ZoomReset,
        ChromeControl::ZoomIn,
    ];

    impl ChromeControl {
        const fn bounds(self, viewport_width: f32) -> Rect {
            let zoom_start = (viewport_width - ZOOM_GROUP_WIDTH - ZOOM_GROUP_RIGHT_INSET)
                .max(ZOOM_GROUP_MINIMUM_X);
            match self {
                Self::Back => Rect::new(8.0, 8.0, 48.0, 32.0),
                Self::Forward => Rect::new(60.0, 8.0, 58.0, 32.0),
                Self::Reload => Rect::new(124.0, 8.0, 62.0, 32.0),
                Self::ZoomOut if viewport_width >= ZOOM_CONTROLS_MINIMUM_VIEWPORT_WIDTH => {
                    Rect::new(zoom_start, 8.0, 28.0, 32.0)
                }
                Self::ZoomOut => Rect::new(0.0, 0.0, 0.0, 0.0),
                Self::ZoomReset if viewport_width >= ZOOM_CONTROLS_MINIMUM_VIEWPORT_WIDTH => {
                    Rect::new(zoom_start + 32.0, 8.0, 56.0, 32.0)
                }
                Self::ZoomReset => Rect::new(0.0, 0.0, 0.0, 0.0),
                Self::ZoomIn if viewport_width >= ZOOM_CONTROLS_MINIMUM_VIEWPORT_WIDTH => {
                    Rect::new(zoom_start + 92.0, 8.0, 28.0, 32.0)
                }
                Self::ZoomIn => Rect::new(0.0, 0.0, 0.0, 0.0),
                Self::Address => Rect::new(
                    ADDRESS_LEFT,
                    8.0,
                    ((if viewport_width >= ZOOM_CONTROLS_MINIMUM_VIEWPORT_WIDTH {
                        zoom_start - 8.0
                    } else {
                        viewport_width - ADDRESS_RIGHT_INSET
                    }) - ADDRESS_LEFT)
                        .max(0.0),
                    32.0,
                ),
            }
        }

        const fn label(self) -> &'static str {
            match self {
                Self::Back => "Back",
                Self::Forward => "Forward",
                Self::Reload => "Reload",
                Self::ZoomOut => "−",
                Self::ZoomReset => "100%",
                Self::ZoomIn => "+",
                Self::Address => "Address",
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FixturePage {
        Index,
        Details,
    }

    impl FixturePage {
        const fn route(self) -> &'static str {
            match self {
                Self::Index => "index.html",
                Self::Details => "details.html",
            }
        }

        const fn title(self) -> &'static str {
            match self {
                Self::Index => "Acrolium interactive demo",
                Self::Details => "Local details",
            }
        }

        const fn source(self) -> &'static str {
            match self {
                Self::Index => INDEX_HTML,
                Self::Details => DETAILS_HTML,
            }
        }
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct FixtureLocation {
        page: FixturePage,
        fragment: Option<Box<str>>,
    }

    impl FixtureLocation {
        const fn index() -> Self {
            Self {
                page: FixturePage::Index,
                fragment: None,
            }
        }

        fn address(&self) -> Arc<str> {
            let mut address = String::with_capacity(
                "fixture://local/".len()
                    + self.page.route().len()
                    + self
                        .fragment
                        .as_ref()
                        .map_or(0, |fragment| fragment.len() + 1),
            );
            address.push_str("fixture://local/");
            address.push_str(self.page.route());
            if let Some(fragment) = &self.fragment {
                address.push('#');
                address.push_str(fragment);
            }
            Arc::from(address)
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FixtureNavigationError {
        InvalidHref,
        UnsupportedRoute,
        InvalidFragment,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum AddressEntryError {
        Invalid,
        Unsupported,
        TooLong,
    }

    impl AddressEntryError {
        const fn message(self) -> &'static str {
            match self {
                Self::Invalid => "Invalid local address",
                Self::Unsupported => "Unsupported local address",
                Self::TooLong => "Address exceeds 256 UTF-8 bytes",
            }
        }

        const fn from_navigation(error: FixtureNavigationError) -> Self {
            match error {
                FixtureNavigationError::InvalidHref | FixtureNavigationError::InvalidFragment => {
                    Self::Invalid
                }
                FixtureNavigationError::UnsupportedRoute => Self::Unsupported,
            }
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    struct FixtureAddressEditor {
        value: Arc<str>,
        anchor: usize,
        focus: usize,
        text_scroll_x: f32,
        selection_start_advance: f32,
        selection_end_advance: f32,
        focus_advance: f32,
        error: Option<AddressEntryError>,
    }

    impl Default for FixtureAddressEditor {
        fn default() -> Self {
            let value = FixtureLocation::index().address();
            let end = value.len();
            Self {
                value,
                anchor: end,
                focus: end,
                text_scroll_x: 0.0,
                selection_start_advance: 0.0,
                selection_end_advance: 0.0,
                focus_advance: 0.0,
                error: None,
            }
        }
    }

    impl FixtureAddressEditor {
        fn sync_location(&mut self, location: &FixtureLocation) {
            self.value = location.address();
            self.collapse_to_end();
            self.text_scroll_x = 0.0;
            self.selection_start_advance = 0.0;
            self.selection_end_advance = 0.0;
            self.focus_advance = 0.0;
            self.error = None;
        }

        fn update_text_metrics(
            &mut self,
            font: &dyn TextMeasurer,
            available_width: f32,
            focused: bool,
        ) {
            let (start, end) = self.selection_range();
            self.selection_start_advance = address_text_caret_advance(font, &self.value, start);
            self.selection_end_advance = address_text_caret_advance(font, &self.value, end);
            self.focus_advance = address_text_caret_advance(font, &self.value, self.focus);
            if !focused {
                self.text_scroll_x = 0.0;
                return;
            }

            let total_advance = address_text_advance(font, &self.value);
            let caret_area = (available_width - ADDRESS_CARET_WIDTH).max(0.0);
            let mut scroll_x = self.text_scroll_x;
            if self.focus_advance < scroll_x {
                scroll_x = self.focus_advance;
            } else if self.focus_advance > scroll_x + caret_area {
                scroll_x = self.focus_advance - caret_area;
            }
            self.text_scroll_x = scroll_x.clamp(0.0, (total_advance - caret_area).max(0.0));
        }

        fn select_all(&mut self) {
            self.anchor = 0;
            self.focus = self.value.len();
        }

        fn collapse_to_end(&mut self) {
            self.anchor = self.value.len();
            self.focus = self.value.len();
        }

        fn selection_range(&self) -> (usize, usize) {
            if self.anchor <= self.focus {
                (self.anchor, self.focus)
            } else {
                (self.focus, self.anchor)
            }
        }

        fn selected_text(&self) -> Option<&str> {
            let (start, end) = self.selection_range();
            (start < end).then(|| self.value.get(start..end)).flatten()
        }

        fn insert_committed_text(&mut self, text: &str) -> bool {
            if text.is_empty() {
                return false;
            }
            let previous_error = self.error;
            let (start, end) = self.selection_range();
            let retained_bytes = self.value.len().saturating_sub(end.saturating_sub(start));
            let available_bytes = MAX_ADDRESS_INPUT_BYTES.saturating_sub(retained_bytes);
            let inserted_bytes = text
                .char_indices()
                .take_while(|(index, character)| {
                    index.saturating_add(character.len_utf8()) <= available_bytes
                })
                .map(|(index, character)| index + character.len_utf8())
                .last()
                .unwrap_or(0);
            let mut value = String::with_capacity(retained_bytes + inserted_bytes);
            value.push_str(&self.value[..start]);
            value.push_str(&text[..inserted_bytes]);
            value.push_str(&self.value[end..]);
            self.value = Arc::from(value);
            self.anchor = start + inserted_bytes;
            self.focus = self.anchor;
            self.error = (inserted_bytes < text.len()).then_some(AddressEntryError::TooLong);
            self.error != previous_error || inserted_bytes > 0 || start != end
        }

        fn delete(&mut self, backwards: bool) -> bool {
            let (mut start, mut end) = self.selection_range();
            if start == end {
                if backwards {
                    start = self
                        .value
                        .grapheme_indices(true)
                        .map(|(index, _)| index)
                        .take_while(|index| *index < self.focus)
                        .last()
                        .unwrap_or(0);
                } else {
                    end = self
                        .value
                        .grapheme_indices(true)
                        .map(|(index, grapheme)| index + grapheme.len())
                        .find(|index| *index > self.focus)
                        .unwrap_or(self.value.len());
                }
            }
            if start == end {
                return false;
            }
            let mut value = String::with_capacity(self.value.len() - (end - start));
            value.push_str(&self.value[..start]);
            value.push_str(&self.value[end..]);
            self.value = Arc::from(value);
            self.anchor = start;
            self.focus = start;
            self.error = None;
            true
        }

        fn move_horizontal(&mut self, backwards: bool, extend: bool) -> bool {
            let (start, end) = self.selection_range();
            let next = if !extend && start != end {
                if backwards { start } else { end }
            } else if backwards {
                self.value
                    .grapheme_indices(true)
                    .map(|(index, _)| index)
                    .take_while(|index| *index < self.focus)
                    .last()
                    .unwrap_or(0)
            } else {
                self.value
                    .grapheme_indices(true)
                    .map(|(index, grapheme)| index + grapheme.len())
                    .find(|index| *index > self.focus)
                    .unwrap_or(self.value.len())
            };
            let anchor = if extend { self.anchor } else { next };
            if self.focus == next && self.anchor == anchor {
                return false;
            }
            self.anchor = anchor;
            self.focus = next;
            true
        }

        fn move_to_edge(&mut self, end: bool, extend: bool) -> bool {
            let next = if end { self.value.len() } else { 0 };
            let anchor = if extend { self.anchor } else { next };
            if self.focus == next && self.anchor == anchor {
                return false;
            }
            self.anchor = anchor;
            self.focus = next;
            true
        }
    }

    #[derive(Debug)]
    struct FixtureNavigator {
        history: NavigationController<FixtureLocation>,
    }

    impl FixtureNavigator {
        fn new() -> Self {
            Self {
                history: NavigationController::new(FixtureLocation::index()),
            }
        }

        fn location(&self) -> &FixtureLocation {
            self.history.current_location()
        }

        fn generation(&self) -> NavigationGeneration {
            self.history.current_generation()
        }

        fn can_go_back(&self) -> bool {
            self.history.can_go_back()
        }

        fn can_go_forward(&self) -> bool {
            self.history.can_go_forward()
        }

        fn resolve(&self, href: &str) -> Result<FixtureLocation, FixtureNavigationError> {
            resolve_fixture_href(self.location(), href)
        }

        fn navigate(&mut self, location: FixtureLocation) -> bool {
            if self.location() == &location {
                return false;
            }
            let generation = self.history.navigate(location.clone());
            self.history.complete(generation, location)
        }

        fn back(&mut self) -> bool {
            let Some(generation) = self.history.go_back() else {
                return false;
            };
            let location = self.location().clone();
            self.history.complete(generation, location)
        }

        fn forward(&mut self) -> bool {
            let Some(generation) = self.history.go_forward() else {
                return false;
            };
            let location = self.location().clone();
            self.history.complete(generation, location)
        }

        fn reload(&mut self) {
            let generation = self.history.reload();
            let location = self.location().clone();
            self.history.complete(generation, location);
        }

        #[cfg(test)]
        fn history_len(&self) -> usize {
            self.history.history_len()
        }
    }

    fn fixture_chrome_commands(
        width: f32,
        address: &FixtureAddressEditor,
        page_zoom: f32,
    ) -> Vec<DisplayCommand> {
        let mut commands = Vec::with_capacity(16);
        let zoom_label = format!("{:.0}%", page_zoom * 100.0);
        commands.push(DisplayCommand::FillRect {
            rect: Rect::new(0.0, 0.0, width.max(0.0), CHROME_HEIGHT),
            color: Color::rgb(32, 36, 44),
        });
        for control in CHROME_BUTTONS {
            let bounds = control.bounds(width);
            commands.push(DisplayCommand::FillRect {
                rect: bounds,
                color: Color::rgb(57, 64, 76),
            });
            let label = match control {
                ChromeControl::ZoomOut | ChromeControl::ZoomReset | ChromeControl::ZoomIn
                    if width < ZOOM_CONTROLS_MINIMUM_VIEWPORT_WIDTH =>
                {
                    ""
                }
                ChromeControl::ZoomReset => zoom_label.as_str(),
                _ => control.label(),
            };
            commands.push(DisplayCommand::DrawViewportText {
                text: Arc::from(label),
                origin: Point::new(bounds.origin.x + 8.0, 0.0),
                clip_rect: None,
                baseline_y: 28.0,
                color: Color::rgb(244, 246, 250),
                font_size: 13.0,
                font_weight: 400,
                italic: false,
            });
        }
        let address_bounds = ChromeControl::Address.bounds(width);
        let address_text_clip = address_text_clip(address_bounds);
        commands.push(DisplayCommand::FillRect {
            rect: address_bounds,
            color: Color::rgb(20, 23, 29),
        });
        commands.push(DisplayCommand::DrawViewportText {
            text: Arc::clone(&address.value),
            origin: Point::new(address_text_clip.origin.x - address.text_scroll_x, 0.0),
            clip_rect: Some(address_text_clip),
            baseline_y: 28.0,
            color: Color::rgb(220, 224, 232),
            font_size: ADDRESS_TEXT_FONT_SIZE,
            font_weight: 400,
            italic: false,
        });
        commands.push(DisplayCommand::DrawViewportText {
            text: Arc::from(address.error.map_or("", AddressEntryError::message)),
            origin: Point::new(address_bounds.origin.x + 8.0, 0.0),
            clip_rect: None,
            baseline_y: 45.0,
            color: Color::rgb(255, 132, 132),
            font_size: 8.0,
            font_weight: 400,
            italic: false,
        });
        commands
    }

    fn address_text_clip(bounds: Rect) -> Rect {
        Rect::new(
            bounds.origin.x + ADDRESS_TEXT_LEFT_INSET,
            bounds.origin.y,
            (bounds.size.width - ADDRESS_TEXT_LEFT_INSET - ADDRESS_TEXT_RIGHT_INSET).max(0.0),
            bounds.size.height,
        )
    }

    fn single_select_face_text_layouts(
        rect: Rect,
        zoom: f32,
        viewport: Size,
    ) -> (ViewportTextLayout, ViewportTextLayout) {
        let font_size = SINGLE_SELECT_FACE_FONT_SIZE * zoom;
        let baseline_y = rect.origin.y + (rect.size.height - font_size) * 0.5 + font_size * 0.8;
        let label_clip_width = (rect.size.width - 36.0 * zoom).max(1.0);
        let arrow_clip_width = (16.0 * zoom).max(1.0);
        let mut layouts = (
            ViewportTextLayout {
                origin: Point::new(rect.origin.x + 8.0 * zoom, 0.0),
                clip_rect: Some(Rect::new(
                    rect.origin.x + 8.0 * zoom,
                    rect.origin.y,
                    label_clip_width,
                    rect.size.height,
                )),
                baseline_y,
                font_size,
                visible: true,
            },
            ViewportTextLayout {
                origin: Point::new(rect.origin.x + rect.size.width - 20.0 * zoom, 0.0),
                clip_rect: Some(Rect::new(
                    rect.origin.x + rect.size.width - 22.0 * zoom,
                    rect.origin.y,
                    arrow_clip_width,
                    rect.size.height,
                )),
                baseline_y,
                font_size,
                visible: true,
            },
        );
        let content_viewport = Rect::new(
            0.0,
            CHROME_HEIGHT,
            viewport.width,
            content_viewport_height(viewport.height),
        );
        for layout in [&mut layouts.0, &mut layouts.1] {
            let clip_rect = layout.clip_rect.expect("select face text is clipped");
            if let Some(visible_clip) = clip_rect.intersection(content_viewport) {
                layout.clip_rect = Some(visible_clip);
            } else {
                layout.clip_rect = Some(Rect::new(0.0, CHROME_HEIGHT, 0.0, 0.0));
                layout.visible = false;
            }
        }
        layouts
    }

    fn single_select_face_text_commands(
        label: &Arc<str>,
        arrow: &Arc<str>,
        empty_text: &Arc<str>,
        rect: Rect,
        zoom: f32,
        viewport: Size,
    ) -> [DisplayCommand; 2] {
        let (label_layout, arrow_layout) = single_select_face_text_layouts(rect, zoom, viewport);
        [
            DisplayCommand::DrawViewportText {
                text: Arc::clone(if label_layout.visible {
                    label
                } else {
                    empty_text
                }),
                origin: label_layout.origin,
                clip_rect: label_layout.clip_rect,
                baseline_y: label_layout.baseline_y,
                color: Color::rgb(31, 41, 55),
                font_size: label_layout.font_size,
                font_weight: 400,
                italic: false,
            },
            DisplayCommand::DrawViewportText {
                text: Arc::clone(if arrow_layout.visible {
                    arrow
                } else {
                    empty_text
                }),
                origin: arrow_layout.origin,
                clip_rect: arrow_layout.clip_rect,
                baseline_y: arrow_layout.baseline_y,
                color: Color::rgb(31, 41, 55),
                font_size: arrow_layout.font_size,
                font_weight: 400,
                italic: false,
            },
        ]
    }

    fn address_text_advance(font: &dyn TextMeasurer, text: &str) -> f32 {
        let advance = font
            .measure_unshaped_styled(text, ADDRESS_TEXT_FONT_SIZE, 400, false)
            .width;
        if advance.is_finite() {
            advance.max(0.0)
        } else {
            0.0
        }
    }

    fn address_text_caret_advance(font: &dyn TextMeasurer, text: &str, byte_offset: usize) -> f32 {
        let advance = font.measure_unshaped_caret_advance(
            text,
            byte_offset,
            ADDRESS_TEXT_FONT_SIZE,
            400,
            false,
        );
        if advance.is_finite() {
            advance.max(0.0)
        } else {
            0.0
        }
    }

    fn content_viewport_height(viewport_height: f32) -> f32 {
        (viewport_height - CHROME_HEIGHT).max(0.0)
    }

    fn is_chrome_position(position: Point) -> bool {
        position.y.is_finite() && (0.0..CHROME_HEIGHT).contains(&position.y)
    }

    #[cfg(test)]
    fn page_coordinates_to_window_event(event: PlatformEvent) -> PlatformEvent {
        let to_window_position = |mut position: Point| {
            position.y += CHROME_HEIGHT;
            position
        };
        match event {
            PlatformEvent::PointerMoved { window, position } => PlatformEvent::PointerMoved {
                window,
                position: to_window_position(position),
            },
            PlatformEvent::PointerDown {
                window,
                button,
                position,
                shift,
                alt,
            } => PlatformEvent::PointerDown {
                window,
                button,
                position: to_window_position(position),
                shift,
                alt,
            },
            PlatformEvent::PointerUp {
                window,
                button,
                position,
            } => PlatformEvent::PointerUp {
                window,
                button,
                position: to_window_position(position),
            },
            event => event,
        }
    }

    fn resolve_fixture_href(
        base: &FixtureLocation,
        href: &str,
    ) -> Result<FixtureLocation, FixtureNavigationError> {
        if href.is_empty()
            || href.len() > MAX_HREF_BYTES
            || href
                .bytes()
                .any(|byte| byte.is_ascii_control() || byte.is_ascii_whitespace())
            || href.contains(['\\', '?'])
        {
            return Err(FixtureNavigationError::InvalidHref);
        }

        let (path, fragment) = match href.split_once('#') {
            Some((path, fragment)) if !fragment.contains('#') => (path, Some(fragment)),
            Some(_) => return Err(FixtureNavigationError::InvalidHref),
            None => (href, None),
        };
        let page = if path.is_empty() {
            base.page
        } else {
            let route = if let Some(route) = path.strip_prefix("fixture://local/") {
                route
            } else if path.starts_with('/')
                || path.starts_with("//")
                || path.contains(':')
                || path.contains("%")
            {
                return Err(FixtureNavigationError::UnsupportedRoute);
            } else {
                path.strip_prefix("./").unwrap_or(path)
            };
            match route {
                "" | "index.html" => FixturePage::Index,
                "details.html" => FixturePage::Details,
                _ => return Err(FixtureNavigationError::UnsupportedRoute),
            }
        };
        let fragment = fragment
            .filter(|fragment| !fragment.is_empty())
            .map(|fragment| {
                if fragment.len() > MAX_FRAGMENT_BYTES
                    || !fragment.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
                    })
                {
                    Err(FixtureNavigationError::InvalidFragment)
                } else {
                    Ok(Box::<str>::from(fragment))
                }
            })
            .transpose()?;
        Ok(FixtureLocation { page, fragment })
    }

    #[derive(Debug)]
    struct DemoError(String);

    impl fmt::Display for DemoError {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str(&self.0)
        }
    }

    impl Error for DemoError {}

    #[derive(Debug, Default, PartialEq)]
    struct DemoEffects {
        redraw: bool,
        clipboard_text: Option<String>,
        input_outcome: Option<DemoInputOutcome>,
        page_keydown_task: Option<BrowserTaskEvent>,
        page_keyup_task: Option<BrowserTaskEvent>,
        page_pointer_task: Option<BrowserTaskEvent>,
        page_task: Option<BrowserTaskEvent>,
        pending_link_default: Option<NavigationRequest>,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct PendingLinkDefault {
        dispatch_result_id: u64,
        generation: NavigationGeneration,
        request: NavigationRequest,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct PendingTabDefault {
        dispatch_result_id: u64,
        generation: NavigationGeneration,
        target: acro_foundation::NodeId,
        backwards: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct CompletedTabDefault {
        pending: PendingTabDefault,
        event_matches: bool,
        allowed: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct PendingRadioDefault {
        dispatch_result_id: u64,
        generation: NavigationGeneration,
        target: acro_foundation::NodeId,
        key: BrowserKey,
        shift: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct CompletedRadioDefault {
        pending: PendingRadioDefault,
        event_matches: bool,
        allowed: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct PendingTextareaNavigation {
        dispatch_result_id: u64,
        generation: NavigationGeneration,
        target: acro_foundation::NodeId,
        key: BrowserKey,
        shift: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct CompletedTextareaNavigation {
        pending: PendingTextareaNavigation,
        event_matches: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct PendingLabelDefault {
        dispatch_result_id: u64,
        generation: NavigationGeneration,
        label: acro_foundation::NodeId,
        focused_before: Option<acro_foundation::NodeId>,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct DeferredLabelActivation {
        generation: NavigationGeneration,
        label: acro_foundation::NodeId,
        double_click: bool,
        client_position: Option<Point>,
        focused_before: Option<acro_foundation::NodeId>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct CompletedLabelDefault {
        pending: PendingLabelDefault,
        event_matches: bool,
        allowed: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct PageTaskSubmission {
        outcome: PageWorkerSubmitOutcome,
        accepted: bool,
    }

    fn take_ready_link_default(
        model: &DemoModel,
        pending_defaults: &mut VecDeque<PendingLinkDefault>,
        generation: NavigationGeneration,
        result: PageWorkerDispatchResult,
    ) -> Option<PendingLinkDefault> {
        let dispatch_result_id = result.task.dispatch_result_id()?;
        let index = pending_defaults
            .iter()
            .position(|pending| pending.dispatch_result_id == dispatch_result_id)?;
        let pending = pending_defaults.remove(index)?;
        let matches_keydown = matches!(
            result.task.event(),
            BrowserTaskEvent::KeyDown {
                target,
                key: BrowserKey::Enter,
                ..
            } if target == pending.request.source_node
        );
        if pending.generation != generation
            || result.task.generation() != pending.generation
            || !matches_keydown
            || result.outcome.script_error.is_some()
            || result
                .outcome
                .keydown
                .is_none_or(|keydown| keydown.default_prevented)
            || model
                .current_link_default_request(generation, &pending.request)
                .is_none()
        {
            return None;
        }
        Some(pending)
    }

    fn take_completed_tab_default(
        pending_defaults: &mut VecDeque<PendingTabDefault>,
        generation: NavigationGeneration,
        result: PageWorkerDispatchResult,
    ) -> Option<CompletedTabDefault> {
        let dispatch_result_id = result.task.dispatch_result_id()?;
        let index = pending_defaults
            .iter()
            .position(|pending| pending.dispatch_result_id == dispatch_result_id)?;
        let pending = pending_defaults.remove(index)?;
        let event_matches = pending.generation == generation
            && result.task.generation() == pending.generation
            && matches!(
                result.task.event(),
                BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Tab,
                    shift,
                } if target == pending.target && shift == pending.backwards
            );
        let allowed = event_matches
            && result.outcome.script_error.is_none()
            && result
                .outcome
                .keydown
                .is_some_and(|keydown| !keydown.default_prevented);
        Some(CompletedTabDefault {
            pending,
            event_matches,
            allowed,
        })
    }

    fn take_completed_radio_default(
        pending_defaults: &mut VecDeque<PendingRadioDefault>,
        generation: NavigationGeneration,
        result: PageWorkerDispatchResult,
    ) -> Option<CompletedRadioDefault> {
        let dispatch_result_id = result.task.dispatch_result_id()?;
        let index = pending_defaults
            .iter()
            .position(|pending| pending.dispatch_result_id == dispatch_result_id)?;
        let pending = pending_defaults.remove(index)?;
        let event_matches = pending.generation == generation
            && result.task.generation() == pending.generation
            && matches!(
                result.task.event(),
                BrowserTaskEvent::KeyDown {
                    target,
                    key,
                    shift,
                } if target == pending.target && key == pending.key && shift == pending.shift
            );
        let allowed = event_matches
            && result.outcome.script_error.is_none()
            && result
                .outcome
                .keydown
                .is_some_and(|keydown| !keydown.default_prevented);
        Some(CompletedRadioDefault {
            pending,
            event_matches,
            allowed,
        })
    }

    fn take_completed_textarea_navigation(
        pending_defaults: &mut VecDeque<PendingTextareaNavigation>,
        generation: NavigationGeneration,
        result: PageWorkerDispatchResult,
    ) -> Option<CompletedTextareaNavigation> {
        let dispatch_result_id = result.task.dispatch_result_id()?;
        let index = pending_defaults
            .iter()
            .position(|pending| pending.dispatch_result_id == dispatch_result_id)?;
        let pending = pending_defaults.remove(index)?;
        let event_matches = pending.generation == generation
            && result.task.generation() == pending.generation
            && matches!(
                result.task.event(),
                BrowserTaskEvent::KeyDown {
                    target,
                    key,
                    shift,
                } if target == pending.target && key == pending.key && shift == pending.shift
            );
        Some(CompletedTextareaNavigation {
            pending,
            event_matches,
        })
    }

    fn take_completed_label_default(
        pending_defaults: &mut VecDeque<PendingLabelDefault>,
        generation: NavigationGeneration,
        result: PageWorkerDispatchResult,
    ) -> Option<CompletedLabelDefault> {
        let dispatch_result_id = result.task.dispatch_result_id()?;
        let index = pending_defaults
            .iter()
            .position(|pending| pending.dispatch_result_id == dispatch_result_id)?;
        let pending = pending_defaults.remove(index)?;
        let event_matches = pending.generation == generation
            && result.task.generation() == pending.generation
            && matches!(
                result.task.event(),
                BrowserTaskEvent::Click { target }
                    | BrowserTaskEvent::ClickWithPosition { target, .. }
                    | BrowserTaskEvent::ClickAndDoubleClick { target, .. }
                    | BrowserTaskEvent::ClickAndDoubleClickWithPosition { target, .. }
                    if target == pending.label
            );
        let allowed = event_matches
            && result.outcome.script_error.is_none()
            && result
                .outcome
                .click
                .is_some_and(|click| !click.default_prevented);
        Some(CompletedLabelDefault {
            pending,
            event_matches,
            allowed,
        })
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct DemoInputOutcome {
        link_hover_changed: bool,
        link_drag_started: bool,
        link_activated: bool,
        element_click_drag_started: bool,
        image_targeted: bool,
        image_drag_started: bool,
        image_changed: bool,
        text_drag_started: bool,
        text_changed: bool,
        text_input_selection_drag_started: bool,
        text_input_selection_changed: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct TextInputPointerGesture {
        generation: NavigationGeneration,
        target: acro_foundation::NodeId,
        down_position: Point,
        pressed_at: Instant,
        anchor: u32,
        focus: u32,
        dragging: bool,
        word_selected: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum PageFocusKind {
        Link,
        Button,
        Checkbox,
        Radio,
        Select,
        TextInput,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct PageFocusCandidate {
        target: acro_foundation::NodeId,
        radio_group_scope: u32,
        kind: PageFocusKind,
        radio_tab_stop: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum ParsedTabIndex<'a> {
        Invalid,
        Negative,
        Zero,
        Positive(&'a str),
    }

    const UNGROUPED_RADIO_SCOPE: u32 = u32::MAX;
    const PAGE_FOCUS_LINK_BIT: u32 = 1 << 31;
    const PAGE_FOCUS_FORM_SCOPE_MASK: u32 = PAGE_FOCUS_LINK_BIT - 1;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum SnapshotApplyOutcome {
        Applied,
        StaleGeneration,
        StaleRevision,
    }

    #[derive(Clone, Copy, Default)]
    struct RenderInstallOptions {
        seek_fragment: bool,
        preserve_interactions: bool,
        preserve_pressed_gesture: bool,
    }

    struct DemoModel {
        scene: Scene,
        links: LinkInteractionController,
        element_clicks: ElementClickController,
        keyboard: ElementKeyboardController,
        text: TextSelectionController,
        images: ImageSelectionController,
        text_input_pointer_gesture: Option<TextInputPointerGesture>,
        recent_primary_click: Option<RecentPrimaryClick>,
        primary_click_candidate: Option<PrimaryClickCandidate>,
        primary_pointer_pressed: bool,
        hover_target: Option<acro_foundation::NodeId>,
        rendered_hover_target: Option<acro_foundation::NodeId>,
        rendered_focus_target: Option<acro_foundation::NodeId>,
        active_target: Option<acro_foundation::NodeId>,
        rendered_active_target: Option<acro_foundation::NodeId>,
        rendered_target_target: Option<acro_foundation::NodeId>,
        hover_position: Option<Point>,
        styles: Option<acro_style::StyleTree>,
        navigation: FixtureNavigator,
        address: FixtureAddressEditor,
        single_select_face: Option<SingleSelectFace>,
        metrics: Option<SurfaceMetrics>,
        document_generation: Option<NavigationGeneration>,
        block_scroll_projection_generation: Option<NavigationGeneration>,
        block_scroll_projection: Vec<(acro_foundation::NodeId, f32)>,
        content_width: f32,
        content_height: f32,
        scroll_offset: Point,
        scrollbar_drag: Option<ScrollbarDrag>,
        textarea_scrollbar_drag: Option<TextareaScrollbarDrag>,
        block_scrollbar_drag: Option<BlockScrollbarDrag>,
        block_scrollbar_capture_active: bool,
        textarea_scrollbar_capture_active: bool,
        scrollbar_pointer_captured: bool,
        page_zoom: f32,
        page_zoom_policy: PageZoomPolicy,
        chrome_hover: Option<ChromeControl>,
        chrome_focus: Option<ChromeControl>,
        chrome_pressed_pointer: Option<ChromeControl>,
        chrome_pressed_space: Option<ChromeControl>,
        chrome_pointer_over: bool,
        anchor_offsets: HashMap<String, f32>,
        page_focus_candidates: Vec<PageFocusCandidate>,
        page_focus_order_indices: Vec<u32>,
        page_focus_node_flags: Vec<u32>,
        page_focus_radio_indices: Vec<u32>,
        rendered_page: Option<FixturePage>,
        rendered_document_revision: Option<(NavigationGeneration, u64)>,
        retained_document: Option<(NavigationGeneration, Document)>,
        textarea_scroll_projection: HashMap<acro_foundation::NodeId, (NavigationGeneration, f32)>,
        textarea_scroll_range_cache: Option<(NavigationGeneration, acro_foundation::NodeId, usize)>,
        pipeline_metrics: PipelineMetrics,
        pipeline_rebuild_count: usize,
        #[cfg(test)]
        test_page_coordinates: bool,
    }

    impl Default for DemoModel {
        fn default() -> Self {
            let mut text = TextSelectionController::default();
            text.set_alt_selection_policy(AltSelectionPolicy::ForceSelection);
            Self {
                scene: Scene::default(),
                links: LinkInteractionController::default(),
                element_clicks: ElementClickController::default(),
                keyboard: ElementKeyboardController::default(),
                text,
                images: ImageSelectionController::default(),
                text_input_pointer_gesture: None,
                recent_primary_click: None,
                primary_click_candidate: None,
                primary_pointer_pressed: false,
                hover_target: None,
                rendered_hover_target: None,
                rendered_focus_target: None,
                active_target: None,
                rendered_active_target: None,
                rendered_target_target: None,
                hover_position: None,
                styles: None,
                navigation: FixtureNavigator::new(),
                address: FixtureAddressEditor::default(),
                single_select_face: None,
                metrics: None,
                document_generation: None,
                block_scroll_projection_generation: None,
                block_scroll_projection: Vec::new(),
                content_width: 0.0,
                content_height: 0.0,
                scroll_offset: Point::default(),
                scrollbar_drag: None,
                textarea_scrollbar_drag: None,
                block_scrollbar_drag: None,
                block_scrollbar_capture_active: false,
                textarea_scrollbar_capture_active: false,
                scrollbar_pointer_captured: false,
                page_zoom: 1.0,
                page_zoom_policy: PageZoomPolicy::default(),
                chrome_hover: None,
                chrome_focus: None,
                chrome_pressed_pointer: None,
                chrome_pressed_space: None,
                chrome_pointer_over: false,
                anchor_offsets: HashMap::new(),
                page_focus_candidates: Vec::new(),
                page_focus_order_indices: Vec::new(),
                page_focus_node_flags: Vec::new(),
                page_focus_radio_indices: Vec::new(),
                rendered_page: None,
                rendered_document_revision: None,
                retained_document: None,
                textarea_scroll_projection: HashMap::new(),
                textarea_scroll_range_cache: None,
                pipeline_metrics: PipelineMetrics::default(),
                pipeline_rebuild_count: 0,
                #[cfg(test)]
                test_page_coordinates: true,
            }
        }
    }

    impl DemoModel {
        fn event(
            &mut self,
            event: PlatformEvent,
            font: &dyn TextMeasurer,
        ) -> Result<DemoEffects, DemoError> {
            #[cfg(test)]
            let event = if self.test_page_coordinates {
                page_coordinates_to_window_event(event)
            } else {
                event
            };
            let mut effects = DemoEffects::default();
            if let PlatformEvent::KeyDown { key, shift, .. } = event {
                if let Some(target) = self.focus_target() {
                    effects.page_keydown_task = self.fixture_keydown_task(target, key, shift);
                }
            }
            if let PlatformEvent::KeyUp { key, shift, .. } = event {
                if let Some(target) = self.focus_target() {
                    effects.page_keyup_task = self.fixture_keyup_task(target, key, shift);
                }
            }
            let focused_text_input = matches!(event, PlatformEvent::KeyDown { .. })
                && self.chrome_focus.is_none()
                && self.focused_text_input_target().is_some();
            let focused_radio = self.focus_target().is_some_and(|target| {
                self.focusable_control_kind(target) == Some(PageFocusKind::Radio)
            });
            let focused_listbox = self.focus_target().is_some_and(|target| {
                self.focusable_control_kind(target) == Some(PageFocusKind::Select)
            });
            let focused_address = matches!(event, PlatformEvent::KeyDown { .. })
                && self.chrome_focus == Some(ChromeControl::Address);
            match event {
                PlatformEvent::Resized { metrics, .. } => {
                    if self.metrics == Some(metrics) {
                        return Ok(effects);
                    }
                    self.cancel_scrollbar_pointer_capture();
                    self.metrics = Some(metrics);
                    let seek_fragment = self.rendered_page != Some(self.navigation.location().page);
                    self.rebuild_scene(metrics.logical_viewport(), font, seek_fragment)?;
                    effects.redraw = true;
                }
                PlatformEvent::TextInput {
                    text,
                    commit_id,
                    chunk_index,
                    chunk_count,
                    ..
                } => {
                    if self.chrome_focus == Some(ChromeControl::Address) {
                        if self.address.insert_committed_text(text.as_str()) {
                            effects.redraw = self.refresh_address_chrome(font)?;
                        }
                    } else if self.chrome_focus.is_none() {
                        effects.page_task = if let Some(target) = self.focused_text_input_target() {
                            Some(BrowserTaskEvent::TextInput {
                                target,
                                text,
                                commit_id,
                                chunk_index,
                                chunk_count,
                            })
                        } else if !text.is_empty() {
                            self.focused_select_typeahead_target().map(|target| {
                                BrowserTaskEvent::SelectTypeahead {
                                    target,
                                    text,
                                    commit_id,
                                    chunk_index,
                                    chunk_count,
                                }
                            })
                        } else {
                            None
                        };
                    }
                }
                PlatformEvent::RedrawRequested { .. } | PlatformEvent::CloseRequested { .. } => {}
                PlatformEvent::PointerMoved { position, .. } => {
                    if self.scrollbar_pointer_captured {
                        effects.redraw = self
                            .scrollbar_pointer_moved(position, font)?
                            .unwrap_or(false);
                        if self.textarea_scrollbar_capture_active {
                            self.hover_position = Some(position);
                            effects.redraw |= self.update_scrollbar_overlays(font);
                            if let Some(task) =
                                self.textarea_scrollbar_pointer_moved(position, font)
                            {
                                effects.page_task = Some(task);
                            }
                        } else if self.block_scrollbar_drag.is_some() {
                            self.hover_position = Some(position);
                            effects.redraw |= self.update_scrollbar_overlays(font);
                            effects.redraw |= self
                                .block_scrollbar_pointer_moved(position, font)?
                                .unwrap_or(false);
                        }
                        return Ok(effects);
                    }
                    if self.pointer_over_viewport_scrollbar(position) {
                        self.chrome_pointer_over = false;
                        self.chrome_hover = None;
                        effects.redraw = self.clear_page_pointer_state(font)?;
                        return Ok(effects);
                    }
                    if is_chrome_position(position) {
                        self.chrome_pointer_over = true;
                        self.chrome_hover = self
                            .chrome_control_at(position)
                            .filter(|control| self.chrome_control_enabled(*control));
                        let page_changed = self.clear_page_pointer_state(font)?;
                        let feedback_changed = self.update_chrome_feedback();
                        effects.redraw = page_changed || feedback_changed;
                        return Ok(effects);
                    }
                    self.chrome_pointer_over = false;
                    self.chrome_hover = None;
                    let chrome_changed = self.update_chrome_feedback();
                    effects.page_pointer_task =
                        self.fixture_pointer_move_task(position, self.primary_pointer_pressed);
                    if let Some(metrics) = self.metrics {
                        let style_changed = self.update_hover_at(position, font)?;
                        let viewport = self.content_viewport(metrics);
                        let hover = self.links.pointer_moved(&self.scene, viewport, position);
                        let element_click_drag_started =
                            self.element_clicks.pointer_moved(&self.scene, position);
                        let (text_input_selection_drag_started, text_input_selection_task) =
                            self.update_text_input_pointer_gesture(position);
                        let text_input_selection_active = self.text_input_pointer_gesture.is_some();
                        let mut input_outcome = DemoInputOutcome {
                            link_hover_changed: hover.hover_changed,
                            link_drag_started: hover.drag_started,
                            element_click_drag_started,
                            text_input_selection_drag_started,
                            text_input_selection_changed: text_input_selection_task.is_some(),
                            ..DemoInputOutcome::default()
                        };
                        let selection_changed = if text_input_selection_active {
                            effects.page_task = text_input_selection_task;
                            text_input_selection_task.is_some()
                        } else if self.images.has_pending_gesture() {
                            let image = self.images.pointer_moved(&self.scene, position);
                            input_outcome.image_targeted = true;
                            input_outcome.image_drag_started = image.drag_started;
                            input_outcome.image_changed = image.changed;
                            if image.changed {
                                input_outcome.text_changed = self.text.cancel();
                            }
                            image.changed
                        } else {
                            let text = self.text.pointer_moved(&self.scene, viewport, position);
                            input_outcome.text_drag_started = text.drag_started;
                            input_outcome.text_changed = text.changed;
                            text.changed
                        };
                        effects.input_outcome = Some(input_outcome);
                        let overlay_changed =
                            (style_changed || hover.hover_changed || selection_changed)
                                && self.update_selection_overlay();
                        effects.redraw = chrome_changed || style_changed || overlay_changed;
                    } else {
                        effects.redraw = chrome_changed;
                    }
                }
                PlatformEvent::PointerDown {
                    button,
                    position,
                    shift,
                    alt,
                    ..
                } => {
                    let click_time = Instant::now();
                    if button == PointerButton::Primary {
                        self.primary_pointer_pressed = true;
                    }
                    if let Some((redraw, task)) =
                        self.scrollbar_pointer_down(button, position, font)?
                    {
                        effects.redraw = redraw;
                        effects.page_task = task;
                        return Ok(effects);
                    }
                    if is_chrome_position(position) {
                        self.recent_primary_click = None;
                        self.primary_click_candidate = None;
                        effects.redraw = self.chrome_pointer_down(button, position, font)?;
                        return Ok(effects);
                    }
                    self.chrome_pointer_over = false;
                    self.chrome_hover = None;
                    let address_was_focused = self.chrome_focus == Some(ChromeControl::Address);
                    if button == PointerButton::Primary {
                        self.chrome_pressed_pointer = None;
                        self.chrome_pressed_space = None;
                        self.chrome_focus = None;
                    }
                    let chrome_changed = if address_was_focused
                        && self.chrome_focus != Some(ChromeControl::Address)
                    {
                        self.refresh_address_chrome(font)?
                    } else {
                        self.update_chrome_feedback()
                    };
                    if let Some(metrics) = self.metrics {
                        let mut style_changed = self.update_hover_at(position, font)?;
                        let focused_before = self.focus_target();
                        let viewport = self.content_viewport(metrics);
                        let click_target = self.element_click_target(position);
                        let text_input_target = if button == PointerButton::Primary {
                            click_target.filter(|target| {
                                self.focusable_control_kind(*target)
                                    == Some(PageFocusKind::TextInput)
                            })
                        } else {
                            None
                        };
                        let primary_click_target = if button == PointerButton::Primary {
                            click_target.or_else(|| {
                                self.content_pointer_position(metrics, position)
                                    .and_then(|page_position| {
                                        self.scene
                                            .hit_test_link_region(page_position, self.scroll_offset)
                                    })
                                    .map(|region| region.target_node)
                            })
                        } else {
                            None
                        };
                        let double_click_target = (button == PointerButton::Primary)
                            .then_some(primary_click_target)
                            .flatten()
                            .and_then(|target| {
                                let generation = self.document_generation()?;
                                let previous = self.recent_primary_click?;
                                primary_double_click_matches(
                                    previous,
                                    target,
                                    generation,
                                    position,
                                    click_time,
                                    PRIMARY_DOUBLE_CLICK_THRESHOLDS,
                                )
                                .then_some((target, generation))
                            });
                        let click_candidate = if button == PointerButton::Primary {
                            primary_click_target.zip(self.document_generation()).map(
                                |(target, generation)| PrimaryClickCandidate {
                                    generation,
                                    target,
                                    pressed_at: click_time,
                                    completes_double_click: double_click_target.is_some_and(
                                        |(double_target, double_generation)| {
                                            double_target == target
                                                && double_generation == generation
                                        },
                                    ),
                                },
                            )
                        } else {
                            None
                        };
                        if button == PointerButton::Primary {
                            self.recent_primary_click = None;
                            self.primary_click_candidate = click_candidate;
                            self.text_input_pointer_gesture = None;
                            self.keyboard.set_focused_target(&self.scene, None);
                            if let Some(target) = text_input_target {
                                self.keyboard.set_focused_target(&self.scene, Some(target));
                                self.links.set_focused_link(&self.scene, None);
                            }
                        } else {
                            self.recent_primary_click = None;
                            self.primary_click_candidate = None;
                        }
                        if button == PointerButton::Primary && text_input_target.is_some() {
                            self.active_target = self.fixture_active_target();
                            style_changed |=
                                self.apply_pending_interaction_restyle_preserving_press(font)?;
                        }
                        let text_input_pointer_down = if button == PointerButton::Primary {
                            text_input_target
                                .and_then(|target| {
                                    hit_text_input_caret(&self.scene, viewport, position)
                                        .filter(|(hit_target, _)| *hit_target == target)
                                })
                                .and_then(|(target, offset)| {
                                    Some((target, u32::try_from(offset).ok()?))
                                })
                                .and_then(|(target, offset)| {
                                    let generation = self.document_generation()?;
                                    let word_range = double_click_target
                                        .filter(|(double_target, double_generation)| {
                                            *double_target == target
                                                && *double_generation == generation
                                        })
                                        .and_then(|_| {
                                            self.text_input_word_range(target, offset as usize)
                                        })
                                        .filter(|(anchor, focus)| anchor < focus);
                                    let (anchor, focus, word_selected) = word_range
                                        .map_or((offset, offset, false), |(anchor, focus)| {
                                            (anchor, focus, true)
                                        });
                                    let gesture = TextInputPointerGesture {
                                        generation,
                                        target,
                                        down_position: position,
                                        pressed_at: click_time,
                                        anchor,
                                        focus,
                                        dragging: false,
                                        word_selected,
                                    };
                                    self.text_input_pointer_gesture = Some(gesture);
                                    Some(BrowserTaskEvent::SetTextInputSelection {
                                        target,
                                        anchor,
                                        focus,
                                    })
                                })
                        } else {
                            None
                        };
                        effects.page_pointer_task = if button == PointerButton::Primary {
                            self.fixture_pointer_task(position, true)
                        } else {
                            None
                        };
                        effects.page_task = text_input_pointer_down;
                        let hover =
                            self.links
                                .pointer_down(&self.scene, viewport, button, position);
                        self.element_clicks.pointer_down(
                            &self.scene,
                            button,
                            position,
                            click_target,
                        );
                        let focus_changed = self.focus_target() != focused_before;
                        let image =
                            self.images
                                .pointer_down(&self.scene, viewport, button, position);
                        let mut input_outcome = DemoInputOutcome {
                            link_hover_changed: hover.hover_changed,
                            link_drag_started: hover.drag_started,
                            image_targeted: image.targeted_image,
                            image_drag_started: image.drag_started,
                            image_changed: image.changed,
                            text_input_selection_changed: text_input_pointer_down.is_some(),
                            ..DemoInputOutcome::default()
                        };
                        let text_changed = if image.targeted_image || text_input_target.is_some() {
                            self.text.cancel()
                        } else {
                            let text = self.text.pointer_down_with_alt(
                                &self.scene,
                                viewport,
                                button,
                                position,
                                shift,
                                alt,
                            );
                            input_outcome.text_drag_started = text.drag_started;
                            text.changed
                        };
                        input_outcome.text_changed = text_changed;
                        effects.input_outcome = Some(input_outcome);
                        if button == PointerButton::Primary {
                            self.active_target = self.fixture_active_target();
                            style_changed |=
                                self.apply_pending_interaction_restyle_preserving_press(font)?;
                        }
                        let overlay_changed = (style_changed
                            || focus_changed
                            || hover.hover_changed
                            || image.changed
                            || text_changed)
                            && self.update_selection_overlay();
                        effects.redraw = chrome_changed || style_changed || overlay_changed;
                    } else {
                        effects.redraw = chrome_changed;
                    }
                }
                PlatformEvent::PointerUp {
                    button, position, ..
                } => {
                    if button == PointerButton::Primary {
                        self.primary_pointer_pressed = false;
                    }
                    if button == PointerButton::Primary && self.scrollbar_pointer_captured {
                        let textarea_capture = self.textarea_scrollbar_capture_active;
                        let block_capture = self.block_scrollbar_capture_active;
                        self.scrollbar_pointer_captured = false;
                        self.scrollbar_drag = None;
                        self.textarea_scrollbar_drag = None;
                        self.block_scrollbar_drag = None;
                        self.block_scrollbar_capture_active = false;
                        self.textarea_scrollbar_capture_active = false;
                        effects.redraw = self.update_chrome_feedback();
                        if textarea_capture || block_capture {
                            self.hover_position = Some(position);
                            effects.redraw |= self.update_scrollbar_overlays(font);
                        }
                        return Ok(effects);
                    }
                    if is_chrome_position(position) {
                        effects.redraw = self.chrome_pointer_up(button, position, font)?;
                        return Ok(effects);
                    }
                    self.chrome_pointer_over = false;
                    self.chrome_hover = None;
                    if button == PointerButton::Primary {
                        self.chrome_pressed_pointer = None;
                    }
                    let chrome_changed = self.update_chrome_feedback();
                    if let Some(metrics) = self.metrics {
                        let click_client_position =
                            self.content_pointer_position(metrics, position);
                        effects.page_pointer_task = if button == PointerButton::Primary {
                            self.fixture_pointer_task(position, false)
                        } else {
                            None
                        };
                        let mut style_changed = self.update_hover_at(position, font)?;
                        let focused_before = self.focus_target();
                        let viewport = self.content_viewport(metrics);
                        let image_gesture = self.images.has_pending_gesture();
                        let input_gesture_was_active = button == PointerButton::Primary
                            && self.text_input_pointer_gesture.is_some();
                        if input_gesture_was_active {
                            let _ = self.element_clicks.pointer_moved(&self.scene, position);
                        }
                        let (text_input_selection_drag_started, text_input_selection_task) =
                            if input_gesture_was_active {
                                self.update_text_input_pointer_gesture(position)
                            } else {
                                (false, None)
                            };
                        let text_input_selection_dragged = self
                            .text_input_pointer_gesture
                            .is_some_and(|gesture| gesture.dragging);
                        let text_input_word_selected = self
                            .text_input_pointer_gesture
                            .is_some_and(|gesture| gesture.word_selected);
                        let outcome =
                            self.links
                                .pointer_up(&self.scene, viewport, button, position);
                        let clicked_element = self.element_clicks.pointer_up(
                            &self.scene,
                            button,
                            position,
                            self.element_click_target(position),
                        );
                        let released_click_target = clicked_element.or_else(|| {
                            outcome
                                .activated_link
                                .as_ref()
                                .map(|request| request.source_node)
                        });
                        let focused_control = clicked_element
                            .and_then(|target| self.pointer_focus_target(target))
                            .filter(|target| self.focusable_control_kind(*target).is_some());
                        if button == PointerButton::Primary && focused_control.is_some() {
                            self.keyboard
                                .set_focused_target(&self.scene, focused_control);
                            self.links.set_focused_link(&self.scene, None);
                        }
                        let completed_primary_click = if button == PointerButton::Primary {
                            self.primary_click_candidate.take().filter(|candidate| {
                                released_click_target == Some(candidate.target)
                                    && self.document_generation() == Some(candidate.generation)
                            })
                        } else {
                            None
                        };
                        let double_click_target = completed_primary_click
                            .filter(|candidate| candidate.completes_double_click)
                            .map(|candidate| candidate.target);
                        self.recent_primary_click = completed_primary_click
                            .filter(|candidate| !candidate.completes_double_click)
                            .map(|candidate| RecentPrimaryClick {
                                generation: candidate.generation,
                                target: candidate.target,
                                release_position: position,
                                pressed_at: candidate.pressed_at,
                            });
                        let text_input_caret_offset = if button == PointerButton::Primary
                            && !text_input_selection_dragged
                            && !text_input_word_selected
                            && clicked_element.is_some_and(|target| {
                                self.focusable_control_kind(target)
                                    == Some(PageFocusKind::TextInput)
                            }) {
                            hit_text_input_caret(&self.scene, viewport, position)
                                .filter(|(target, _)| Some(*target) == clicked_element)
                                .and_then(|(_, offset)| u32::try_from(offset).ok())
                        } else {
                            None
                        };
                        let focus_changed = self.focus_target() != focused_before;
                        let link_activated = outcome.activated_link.is_some();
                        let mut input_outcome = DemoInputOutcome {
                            link_hover_changed: outcome.hover_changed,
                            link_drag_started: outcome.drag_started,
                            link_activated,
                            image_targeted: image_gesture,
                            text_input_selection_drag_started,
                            text_input_selection_changed: text_input_selection_task.is_some(),
                            ..DemoInputOutcome::default()
                        };
                        let changed = if image_gesture {
                            let image = self.images.pointer_up(
                                &self.scene,
                                viewport,
                                button,
                                position,
                                link_activated,
                            );
                            input_outcome.image_drag_started = image.drag_started;
                            input_outcome.image_changed = image.changed;
                            image.changed
                        } else if input_gesture_was_active {
                            self.text.cancel()
                        } else {
                            let text = self.text.pointer_up(
                                &self.scene,
                                viewport,
                                button,
                                position,
                                link_activated,
                            );
                            input_outcome.text_drag_started = text.drag_started;
                            input_outcome.text_changed = text.changed;
                            text.changed
                        };
                        effects.input_outcome = Some(input_outcome);
                        if button == PointerButton::Primary {
                            self.active_target = None;
                            self.text_input_pointer_gesture = None;
                        }
                        if let Some(request) = outcome.activated_link {
                            let click_task = self.fixture_script_task(&request);
                            effects.page_task = click_client_position.and_then(|position| {
                                click_task.map(|event| {
                                    let event = event.with_pointer_position(position);
                                    if double_click_target == Some(request.source_node) {
                                        event.with_double_click()
                                    } else {
                                        event
                                    }
                                })
                            });
                            if self.navigate_request(request, font)? {
                                effects.redraw = true;
                                return Ok(effects);
                            }
                        } else if text_input_selection_dragged {
                            effects.page_task = text_input_selection_task;
                        } else if let Some(target) = clicked_element {
                            effects.page_task = click_client_position.and_then(|position| {
                                self.fixture_element_click_task(target).map(|event| {
                                    let event = if let Some(offset) = text_input_caret_offset {
                                        BrowserTaskEvent::ClickWithTextInputCaret { target, offset }
                                    } else {
                                        event
                                    }
                                    .with_pointer_position(position);
                                    if double_click_target == Some(target) {
                                        event.with_double_click()
                                    } else {
                                        event
                                    }
                                })
                            });
                        }
                        style_changed |= self.apply_pending_interaction_restyle(font)?;
                        let overlay_changed = (style_changed
                            || focus_changed
                            || changed
                            || text_input_selection_task.is_some()
                            || outcome.hover_changed)
                            && self.update_selection_overlay();
                        effects.redraw = chrome_changed || style_changed || overlay_changed;
                    } else {
                        effects.redraw = chrome_changed;
                    }
                }
                PlatformEvent::PointerLeft { .. } => {
                    self.scrollbar_drag = None;
                    // Keep this press consumed until its matching primary release arrives.
                    self.chrome_pointer_over = false;
                    self.chrome_hover = None;
                    self.chrome_pressed_pointer = None;
                    self.recent_primary_click = None;
                    self.primary_click_candidate = None;
                    let changed = self.links.pointer_left().hover_changed;
                    self.element_clicks.pointer_left();
                    self.images.pointer_left();
                    self.text.pointer_left();
                    self.text_input_pointer_gesture = None;
                    if !self.textarea_scrollbar_capture_active
                        && self.block_scrollbar_drag.is_none()
                    {
                        self.hover_position = None;
                    }
                    self.hover_target = None;
                    self.active_target = None;
                    let style_changed = self.apply_pending_interaction_restyle(font)?;
                    let scrollbar_changed = self.update_scrollbar_overlays(font);
                    let overlay_changed =
                        (style_changed || changed) && self.update_selection_overlay();
                    let feedback_changed = self.update_chrome_feedback();
                    effects.redraw =
                        style_changed || scrollbar_changed || overlay_changed || feedback_changed;
                }
                PlatformEvent::FocusChanged { focused, .. } => {
                    self.links.set_active(focused);
                    self.element_clicks.set_active(focused);
                    self.keyboard.set_active(focused);
                    self.images.set_active(focused);
                    self.text.set_active(focused);
                    if focused {
                        if let (Some(position), Some(metrics)) = (self.hover_position, self.metrics)
                        {
                            let viewport = self.content_viewport(metrics);
                            self.links.pointer_moved(&self.scene, viewport, position);
                        }
                    }
                    if !focused {
                        self.scrollbar_drag = None;
                        self.textarea_scrollbar_drag = None;
                        self.block_scrollbar_drag = None;
                        self.block_scrollbar_capture_active = false;
                        self.textarea_scrollbar_capture_active = false;
                        self.scrollbar_pointer_captured = false;
                        self.primary_pointer_pressed = false;
                        self.text_input_pointer_gesture = None;
                        self.recent_primary_click = None;
                        self.primary_click_candidate = None;
                        self.chrome_pointer_over = false;
                        self.chrome_hover = None;
                        self.chrome_focus = None;
                        self.chrome_pressed_pointer = None;
                        self.chrome_pressed_space = None;
                        self.active_target = None;
                    }
                    let style_changed = self.apply_pending_interaction_restyle(font)?;
                    let overlay_changed = self.update_selection_overlay();
                    let feedback_changed = if !focused {
                        self.refresh_address_chrome(font)?
                    } else {
                        self.update_chrome_feedback()
                    };
                    effects.redraw = style_changed || overlay_changed || feedback_changed;
                }
                PlatformEvent::Scroll { delta, .. } => {
                    if !self.chrome_pointer_over {
                        effects.page_task = self.hover_position.and_then(|position| {
                            self.textarea_scroll_task(position, delta.y, font)
                        });
                        if effects.page_task.is_some() {
                            effects.redraw = self.scroll_by(Point::new(delta.x, 0.0), font)?;
                        } else {
                            let block_scroll = self
                                .hover_position
                                .map(|position| self.scroll_block_by(position, delta.y, font))
                                .transpose()?
                                .flatten();
                            if let Some(changed) = block_scroll {
                                let page_changed =
                                    self.scroll_by(Point::new(delta.x, 0.0), font)?;
                                effects.redraw = changed || page_changed;
                            } else {
                                effects.redraw = self.scroll_by(delta, font)?;
                            }
                        }
                    }
                }
                PlatformEvent::PageZoom { factor, anchor, .. } => {
                    self.cancel_scrollbar_pointer_capture();
                    effects.redraw = self.apply_page_zoom(Some(factor), Some(anchor), font)?;
                }
                PlatformEvent::PageZoomDelta { delta, anchor, .. } => {
                    self.cancel_scrollbar_pointer_capture();
                    effects.redraw = self.apply_page_zoom_delta(delta, anchor, font)?;
                }
                PlatformEvent::KeyDown { key, shift, .. } => match key {
                    KeyboardKey::Tab => {
                        let page_default_pending = self.focus_target().is_some_and(|target| {
                            matches!(
                                effects.page_keydown_task,
                                Some(BrowserTaskEvent::KeyDown {
                                    target: event_target,
                                    key: BrowserKey::Tab,
                                    shift: event_shift,
                                }) if event_target == target && event_shift == shift
                            )
                        });
                        if !page_default_pending {
                            effects.redraw = self.advance_tab_focus(shift, font)?;
                        }
                    }
                    KeyboardKey::Enter => {
                        if let Some(control) = self.chrome_focus {
                            effects.redraw = self.activate_chrome_control(control, font)?;
                        } else if let Some(request) = self
                            .links
                            .activate_focused_link(&self.scene)
                            .filter(|request| self.focus_target() == Some(request.source_node))
                        {
                            if effects.page_keydown_task.is_some() {
                                effects.pending_link_default = Some(request);
                            } else {
                                effects.page_task = self.fixture_script_task(&request);
                                effects.redraw = self.navigate_request(request, font)?;
                            }
                        } else if let Some(target) = self.keyboard.activate_enter(&self.scene) {
                            if self.focusable_control_kind(target) == Some(PageFocusKind::Button) {
                                effects.page_task = self.fixture_keyboard_activation_task(
                                    target,
                                    KeyboardActivationKey::Enter,
                                );
                            }
                        }
                    }
                    KeyboardKey::Space => {
                        if let Some(control) = self.chrome_focus {
                            if control != ChromeControl::Address
                                && self.chrome_control_enabled(control)
                            {
                                self.chrome_pressed_space = Some(control);
                                effects.redraw = self.update_chrome_feedback();
                            }
                        } else if self
                            .keyboard
                            .focused_target()
                            .is_some_and(|target| self.fixture_keyboard_space_target(target))
                        {
                            let active_before = self.active_style_target();
                            self.keyboard.space_key_down(&self.scene);
                            if self.active_style_target() != active_before {
                                effects.redraw = self.apply_pending_interaction_restyle(font)?;
                            }
                        }
                    }
                    KeyboardKey::Backspace | KeyboardKey::Delete if focused_address => {
                        effects.redraw = self.address.delete(key == KeyboardKey::Backspace)
                            && self.refresh_address_chrome(font)?;
                    }
                    KeyboardKey::Backspace | KeyboardKey::Delete => {}
                    KeyboardKey::Back => effects.redraw = self.go_back(font)?,
                    KeyboardKey::Forward => effects.redraw = self.go_forward(font)?,
                    KeyboardKey::Reload => effects.redraw = self.reload(font)?,
                    KeyboardKey::Escape => {
                        if self.chrome_focus == Some(ChromeControl::Address) {
                            self.address.sync_location(self.navigation.location());
                            self.chrome_focus = None;
                            self.chrome_pressed_space = None;
                            effects.redraw = self.refresh_address_chrome(font)?;
                        } else {
                            let changed = self.images.cancel() | self.text.cancel();
                            effects.redraw = changed && self.update_selection_overlay();
                        }
                    }
                    KeyboardKey::Copy => {
                        effects.clipboard_text =
                            if self.chrome_focus == Some(ChromeControl::Address) {
                                self.address.selected_text().map(str::to_owned)
                            } else {
                                self.focused_text_input_selection_text()
                                    .or_else(|| self.text.copy_selection(&self.scene))
                                    .or_else(|| self.images.copy_alt_text(&self.scene))
                            };
                    }
                    KeyboardKey::SelectAll if focused_address => {
                        self.address.select_all();
                        effects.redraw = self.refresh_address_chrome(font)?;
                    }
                    KeyboardKey::SelectAll
                        if self.chrome_focus.is_none() && self.focus_target().is_none() =>
                    {
                        let changed = self.text.select_all(&self.scene);
                        let image_selection_changed =
                            self.text.selection().is_some() && self.images.cancel();
                        effects.redraw =
                            (changed || image_selection_changed) && self.update_selection_overlay();
                    }
                    KeyboardKey::SelectAll => {}
                    KeyboardKey::ArrowLeft if focused_address => {
                        effects.redraw = self.address.move_horizontal(true, shift)
                            && self.refresh_address_chrome(font)?;
                    }
                    KeyboardKey::ArrowLeft
                        if focused_text_input || focused_radio || focused_listbox => {}
                    KeyboardKey::ArrowLeft => {
                        effects.redraw =
                            self.text
                                .move_caret(&self.scene, TextNavigationKey::ArrowLeft, shift)
                                && self.update_selection_overlay();
                    }
                    KeyboardKey::ArrowRight if focused_address => {
                        effects.redraw = self.address.move_horizontal(false, shift)
                            && self.refresh_address_chrome(font)?;
                    }
                    KeyboardKey::ArrowRight
                        if focused_text_input || focused_radio || focused_listbox => {}
                    KeyboardKey::ArrowRight => {
                        effects.redraw =
                            self.text
                                .move_caret(&self.scene, TextNavigationKey::ArrowRight, shift)
                                && self.update_selection_overlay();
                    }
                    KeyboardKey::ArrowUp | KeyboardKey::ArrowDown if focused_address => {}
                    KeyboardKey::ArrowUp
                        if focused_text_input || focused_radio || focused_listbox => {}
                    KeyboardKey::ArrowUp => {
                        effects.redraw =
                            self.text
                                .move_caret(&self.scene, TextNavigationKey::ArrowUp, shift)
                                && self.update_selection_overlay();
                    }
                    KeyboardKey::ArrowDown
                        if focused_text_input || focused_radio || focused_listbox => {}
                    KeyboardKey::ArrowDown => {
                        effects.redraw =
                            self.text
                                .move_caret(&self.scene, TextNavigationKey::ArrowDown, shift)
                                && self.update_selection_overlay();
                    }
                    KeyboardKey::Home if focused_address => {
                        effects.redraw = self.address.move_to_edge(false, shift)
                            && self.refresh_address_chrome(font)?;
                    }
                    KeyboardKey::Home if focused_text_input => {}
                    KeyboardKey::Home if focused_listbox => {}
                    KeyboardKey::Home => {
                        effects.redraw =
                            self.text
                                .move_caret(&self.scene, TextNavigationKey::Home, shift)
                                && self.update_selection_overlay();
                    }
                    KeyboardKey::End if focused_address => {
                        effects.redraw = self.address.move_to_edge(true, shift)
                            && self.refresh_address_chrome(font)?;
                    }
                    KeyboardKey::End if focused_text_input => {}
                    KeyboardKey::End if focused_listbox => {}
                    KeyboardKey::End => {
                        effects.redraw =
                            self.text
                                .move_caret(&self.scene, TextNavigationKey::End, shift)
                                && self.update_selection_overlay();
                    }
                    KeyboardKey::PageUp if focused_address => {}
                    KeyboardKey::PageUp => effects.redraw = self.scroll_page(-1.0, font)?,
                    KeyboardKey::PageDown if focused_address => {}
                    KeyboardKey::PageDown => effects.redraw = self.scroll_page(1.0, font)?,
                    KeyboardKey::ZoomIn => {
                        self.cancel_scrollbar_pointer_capture();
                        effects.redraw = self.apply_page_zoom(
                            Some(self.page_zoom_policy.keyboard_step()),
                            None,
                            font,
                        )?;
                    }
                    KeyboardKey::ZoomOut => {
                        self.cancel_scrollbar_pointer_capture();
                        effects.redraw = self.apply_page_zoom(
                            Some(1.0 / self.page_zoom_policy.keyboard_step()),
                            None,
                            font,
                        )?;
                    }
                    KeyboardKey::ZoomReset => {
                        self.cancel_scrollbar_pointer_capture();
                        effects.redraw = self.reset_page_zoom(font)?;
                    }
                    KeyboardKey::Other => {}
                },
                PlatformEvent::KeyUp { key, .. } => {
                    if key == KeyboardKey::Space {
                        if let Some(control) = self.chrome_pressed_space.take() {
                            let activated = self.chrome_focus == Some(control)
                                && self.chrome_control_enabled(control)
                                && self.activate_chrome_control(control, font)?;
                            self.normalize_chrome_interaction_state();
                            let feedback_changed = self.update_chrome_feedback();
                            effects.redraw = activated || feedback_changed;
                        } else {
                            let active_before = self.active_style_target();
                            if let Some(target) = self.keyboard.space_key_up(&self.scene) {
                                if self.fixture_keyboard_space_target(target) {
                                    effects.page_task = self.fixture_keyboard_activation_task(
                                        target,
                                        KeyboardActivationKey::Space,
                                    );
                                }
                            }
                            if self.active_style_target() != active_before {
                                effects.redraw = self.apply_pending_interaction_restyle(font)?;
                            }
                        }
                    }
                }
            }
            Ok(effects)
        }

        fn scroll_page(
            &mut self,
            direction: f32,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            let Some(metrics) = self.metrics else {
                return Ok(false);
            };
            self.scroll_by(
                Point::new(
                    0.0,
                    direction * content_viewport_height(metrics.logical_viewport().height),
                ),
                font,
            )
        }

        fn viewport_scrollbar_layout(
            &self,
            metrics: SurfaceMetrics,
        ) -> Option<acro_interaction::ScrollbarLayout> {
            let viewport = metrics.logical_viewport();
            let zoom = self.page_zoom_policy.clamp(self.page_zoom);
            let page_viewport = Size::new(
                viewport.width / zoom,
                content_viewport_height(viewport.height) / zoom,
            );
            let style = self.viewport_scrollbar_style();
            let policy = ScrollbarPolicy::new(
                ScrollbarPlacement::Overlay,
                ScrollbarTrackClickBehavior::Page,
                SCROLLBAR_THICKNESS,
                SCROLLBAR_THIN_THICKNESS,
                SCROLLBAR_MINIMUM_THUMB,
            )
            .expect("demo scrollbar policy uses valid dimensions");
            let overflow = self.viewport_overflow();
            compute_scrollbar_layout_with_visibility(
                Rect::new(0.0, 0.0, page_viewport.width, page_viewport.height),
                Size::new(self.content_width, self.content_height),
                self.scroll_offset,
                style.width,
                policy,
                scrollbar_visibility(overflow.x),
                scrollbar_visibility(overflow.y),
            )
        }

        fn viewport_overflow(&self) -> ViewportOverflow {
            let Some(styles) = self.styles.as_ref() else {
                return ViewportOverflow::default();
            };
            let Some((generation, document)) = self.retained_document.as_ref() else {
                return ViewportOverflow::default();
            };
            if self.document_generation != Some(*generation) {
                return ViewportOverflow::default();
            }
            styles.viewport_overflow(document)
        }

        fn viewport_scrollbar_style(&self) -> ScrollbarStyle {
            let Some(styles) = self.styles.as_ref() else {
                return ScrollbarStyle::default();
            };
            let Some((generation, document)) = self.retained_document.as_ref() else {
                return ScrollbarStyle::default();
            };
            if self.document_generation != Some(*generation) {
                return ScrollbarStyle::default();
            }
            let mut node = document
                .node(document.root())
                .and_then(|document_node| document_node.first_child());
            while let Some(node_id) = node {
                let Some(document_node) = document.node(node_id) else {
                    break;
                };
                if matches!(document_node.kind(), NodeKind::Element(_)) {
                    return styles.scrollbar_style(document, node_id);
                }
                node = document_node.next_sibling();
            }
            ScrollbarStyle::default()
        }

        fn scrollbar_content_position(
            &self,
            metrics: SurfaceMetrics,
            window_position: Point,
        ) -> Option<Point> {
            if !window_position.x.is_finite() || !window_position.y.is_finite() {
                return None;
            }
            let content = self.content_viewport(metrics).content_rect;
            let zoom = self.page_zoom_policy.clamp(self.page_zoom);
            Some(Point::new(
                (window_position.x - content.origin.x) / zoom,
                (window_position.y - content.origin.y) / zoom,
            ))
        }

        fn pointer_over_viewport_scrollbar(&self, window_position: Point) -> bool {
            let Some(metrics) = self.metrics else {
                return false;
            };
            if !self
                .content_viewport(metrics)
                .content_rect
                .contains(window_position)
            {
                return false;
            }
            let Some(position) = self.scrollbar_content_position(metrics, window_position) else {
                return false;
            };
            self.viewport_scrollbar_layout(metrics)
                .is_some_and(|layout| {
                    [layout.horizontal, layout.vertical]
                        .into_iter()
                        .flatten()
                        .any(|geometry| geometry.track().contains(position))
                })
        }

        fn viewport_feedback_rect(&self, rect: Rect, zoom: f32) -> Rect {
            Rect::new(
                rect.origin.x * zoom,
                CHROME_HEIGHT + rect.origin.y * zoom,
                rect.size.width * zoom,
                rect.size.height * zoom,
            )
        }

        fn viewport_document_rect(&self, rect: Rect, viewport: Size) -> Option<Rect> {
            let zoom = self.page_zoom_policy.clamp(self.page_zoom);
            let rect = Rect::new(
                (rect.origin.x - self.scroll_offset.x) * zoom,
                CHROME_HEIGHT + (rect.origin.y - self.scroll_offset.y) * zoom,
                rect.size.width * zoom,
                rect.size.height * zoom,
            );
            let right = rect.origin.x + rect.size.width;
            let bottom = rect.origin.y + rect.size.height;
            (viewport.width.is_finite()
                && viewport.height.is_finite()
                && rect.origin.x.is_finite()
                && rect.origin.y.is_finite()
                && rect.size.width.is_finite()
                && rect.size.height.is_finite()
                && rect.size.width > 0.0
                && rect.size.height > 0.0
                && right.is_finite()
                && bottom.is_finite())
            .then_some(rect)
        }

        fn refresh_single_select_face_overlay(&mut self, viewport: Size) -> bool {
            let Some(face) = self.single_select_face.as_ref() else {
                return false;
            };
            let Some(rect) = self.viewport_document_rect(face.document_rect, viewport) else {
                return false;
            };
            let (label_layout, arrow_layout) = single_select_face_text_layouts(
                rect,
                self.page_zoom_policy.clamp(self.page_zoom),
                viewport,
            );
            let label_changed = self
                .scene
                .update_viewport_overlay_text_layout(
                    SINGLE_SELECT_LABEL_OVERLAY_INDEX,
                    Arc::clone(if label_layout.visible {
                        &face.label
                    } else {
                        &face.empty_text
                    }),
                    label_layout.origin,
                    label_layout.clip_rect,
                    label_layout.baseline_y,
                    label_layout.font_size,
                )
                .expect("select face label uses valid viewport text geometry");
            let arrow_changed = self
                .scene
                .update_viewport_overlay_text_layout(
                    SINGLE_SELECT_ARROW_OVERLAY_INDEX,
                    Arc::clone(if arrow_layout.visible {
                        &face.arrow
                    } else {
                        &face.empty_text
                    }),
                    arrow_layout.origin,
                    arrow_layout.clip_rect,
                    arrow_layout.baseline_y,
                    arrow_layout.font_size,
                )
                .expect("select face arrow uses valid viewport text geometry");
            label_changed || arrow_changed
        }

        fn scrollbar_pointer_down(
            &mut self,
            button: PointerButton,
            window_position: Point,
            font: &dyn TextMeasurer,
        ) -> Result<Option<(bool, Option<BrowserTaskEvent>)>, DemoError> {
            if button != PointerButton::Primary {
                return Ok(None);
            }
            let Some(metrics) = self.metrics else {
                return Ok(None);
            };
            let content_rect = self.content_viewport(metrics).content_rect;
            if !content_rect.contains(window_position) {
                return Ok(None);
            }
            let Some(position) = self.scrollbar_content_position(metrics, window_position) else {
                return Ok(None);
            };
            let Some(layout) = self.viewport_scrollbar_layout(metrics) else {
                return Ok(None);
            };
            for geometry in [layout.vertical, layout.horizontal].into_iter().flatten() {
                if !geometry.track().contains(position) {
                    continue;
                }
                self.recent_primary_click = None;
                self.primary_click_candidate = None;
                let cleared_page_state = self.clear_page_pointer_state(font)?;
                self.textarea_scrollbar_drag = None;
                self.block_scrollbar_drag = None;
                self.block_scrollbar_capture_active = false;
                self.textarea_scrollbar_capture_active = false;
                let axis = geometry.axis();
                let scroll_offset = match axis {
                    ScrollbarAxis::Horizontal => self.scroll_offset.x,
                    ScrollbarAxis::Vertical => self.scroll_offset.y,
                };
                if geometry.thumb().contains(position) {
                    self.scrollbar_drag = Some(ScrollbarDrag {
                        geometry,
                        pointer_start: position,
                        scroll_offset_start: scroll_offset,
                    });
                    self.scrollbar_pointer_captured = true;
                    return Ok(Some((cleared_page_state, None)));
                }
                self.scrollbar_pointer_captured = true;
                let Some(next_offset) =
                    geometry.scroll_offset_for_track_click(position, scroll_offset)
                else {
                    return Ok(Some((cleared_page_state, None)));
                };
                return self
                    .set_scrollbar_offset(axis, next_offset, font)
                    .map(|redraw| Some((redraw || cleared_page_state, None)));
            }
            let viewport = self.content_viewport(metrics);
            let Some(page_position) = viewport.page_position(window_position) else {
                return Ok(None);
            };
            if let Some(region) = self
                .scene
                .hit_test_textarea_scroll_region(page_position, Point::default())
                .copied()
            {
                if let Some(textarea_scrollbar) = self.textarea_scrollbar_metrics(region, font) {
                    if textarea_scrollbar.geometry.track().contains(page_position) {
                        self.recent_primary_click = None;
                        self.primary_click_candidate = None;
                        self.scrollbar_pointer_captured = true;
                        self.textarea_scrollbar_capture_active = true;
                        self.block_scrollbar_capture_active = false;
                        self.scrollbar_drag = None;
                        self.block_scrollbar_drag = None;
                        self.textarea_scrollbar_drag = None;
                        self.hover_position = Some(window_position);
                        let overlay_changed = self.update_scrollbar_overlays(font);
                        if textarea_scrollbar.geometry.thumb().contains(page_position) {
                            self.textarea_scrollbar_drag = Some(TextareaScrollbarDrag {
                                generation: textarea_scrollbar.generation,
                                target: textarea_scrollbar.target,
                                content_rect: region.content_rect,
                                content_width: region.content_width,
                                visible_line_count: region.visible_line_count,
                                geometry: textarea_scrollbar.geometry,
                                pointer_start: page_position,
                                scroll_offset_start: textarea_scrollbar.current_top_visual_line
                                    * textarea_scrollbar.line_height,
                                maximum_top_visual_line: textarea_scrollbar.maximum_top_visual_line,
                                line_height: textarea_scrollbar.line_height,
                            });
                            return Ok(Some((overlay_changed, None)));
                        }
                        let current_scroll_offset = textarea_scrollbar.current_top_visual_line
                            * textarea_scrollbar.line_height;
                        let task = textarea_scrollbar
                            .geometry
                            .scroll_offset_for_track_click(page_position, current_scroll_offset)
                            .map(|scroll_offset| scroll_offset / textarea_scrollbar.line_height)
                            .and_then(|next_top_visual_line| {
                                self.textarea_scroll_event_to_top(
                                    textarea_scrollbar.generation,
                                    textarea_scrollbar.target,
                                    textarea_scrollbar.maximum_top_visual_line,
                                    next_top_visual_line,
                                )
                            });
                        return Ok(Some((overlay_changed, task)));
                    }
                }
            }
            let Some(block_metrics) = self.block_scrollbar_metrics_at(page_position) else {
                return Ok(None);
            };
            if !block_metrics.geometry.track().contains(page_position) {
                return Ok(None);
            }
            let redraw = self.block_scrollbar_pointer_down(
                window_position,
                page_position,
                block_metrics,
                font,
            )?;
            Ok(Some((redraw, None)))
        }

        fn cancel_scrollbar_pointer_capture(&mut self) {
            let captured = self.scrollbar_pointer_captured;
            self.scrollbar_pointer_captured = false;
            self.scrollbar_drag = None;
            self.textarea_scrollbar_drag = None;
            self.block_scrollbar_drag = None;
            self.block_scrollbar_capture_active = false;
            self.textarea_scrollbar_capture_active = false;
            if captured {
                self.primary_pointer_pressed = false;
            }
        }

        fn block_scrollbar_pointer_down(
            &mut self,
            window_position: Point,
            page_position: Point,
            metrics: BlockScrollbarMetrics,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            self.recent_primary_click = None;
            self.primary_click_candidate = None;
            self.scrollbar_pointer_captured = true;
            self.block_scrollbar_capture_active = true;
            self.scrollbar_drag = None;
            self.textarea_scrollbar_drag = None;
            self.textarea_scrollbar_capture_active = false;
            self.block_scrollbar_drag = None;
            if metrics.geometry.thumb().contains(page_position) {
                self.block_scrollbar_drag = Some(BlockScrollbarDrag {
                    metrics,
                    pointer_start: page_position,
                    scroll_offset_start: metrics.port.scroll_offset_y,
                });
                return Ok(false);
            }
            let Some(next_offset) = metrics
                .geometry
                .scroll_offset_for_track_click(page_position, metrics.port.scroll_offset_y)
            else {
                return Ok(false);
            };
            let changed = self.scene.set_block_scroll_offset(
                metrics.scene_generation,
                metrics.port.port_index,
                next_offset,
            );
            if changed {
                self.remember_block_scroll_offset(metrics.port.node, next_offset);
            }
            self.hover_position = Some(window_position);
            let hover_changed = self.update_hover_at(window_position, font)?;
            Ok(changed || hover_changed)
        }

        fn block_scrollbar_pointer_moved(
            &mut self,
            window_position: Point,
            font: &dyn TextMeasurer,
        ) -> Result<Option<bool>, DemoError> {
            let Some(drag) = self.block_scrollbar_drag else {
                return Ok(None);
            };
            let Some(metrics) = self.block_scrollbar_metrics_for_port(drag.metrics.port.port_index)
            else {
                return Ok(Some(false));
            };
            if metrics.generation != drag.metrics.generation
                || metrics.document_revision != drag.metrics.document_revision
                || metrics.port.node != drag.metrics.port.node
                || metrics.port.clip_context_id != drag.metrics.port.clip_context_id
                || metrics.port.viewport_rect != drag.metrics.port.viewport_rect
                || metrics.port.max_scroll_y != drag.metrics.port.max_scroll_y
                || metrics.geometry.track() != drag.metrics.geometry.track()
                || metrics.geometry.thumb().size != drag.metrics.geometry.thumb().size
                || metrics.geometry.max_scroll_offset() != drag.metrics.geometry.max_scroll_offset()
            {
                return Ok(Some(false));
            }
            let Some(surface_metrics) = self.metrics else {
                return Ok(Some(false));
            };
            let Some(page_position) = self
                .content_viewport(surface_metrics)
                .page_position(window_position)
            else {
                return Ok(Some(false));
            };
            let Some(next_offset) = metrics.geometry.scroll_offset_for_thumb_drag(
                drag.pointer_start,
                page_position,
                drag.scroll_offset_start,
            ) else {
                return Ok(Some(false));
            };
            if !self.scene.set_block_scroll_offset(
                metrics.scene_generation,
                metrics.port.port_index,
                next_offset,
            ) {
                return Ok(Some(false));
            }
            self.remember_block_scroll_offset(metrics.port.node, next_offset);
            self.update_hover_at(window_position, font)?;
            self.links
                .refresh_hover(&self.scene, self.content_viewport(surface_metrics));
            self.update_selection_overlay();
            self.update_chrome_feedback();
            Ok(Some(true))
        }

        fn scrollbar_pointer_moved(
            &mut self,
            window_position: Point,
            font: &dyn TextMeasurer,
        ) -> Result<Option<bool>, DemoError> {
            let Some(drag) = self.scrollbar_drag else {
                return Ok(None);
            };
            let Some(metrics) = self.metrics else {
                return Ok(Some(false));
            };
            let Some(position) = self.scrollbar_content_position(metrics, window_position) else {
                return Ok(Some(false));
            };
            let scroll_offset = match drag.geometry.axis() {
                ScrollbarAxis::Horizontal => self.scroll_offset.x,
                ScrollbarAxis::Vertical => self.scroll_offset.y,
            };
            let Some(next_offset) = drag.geometry.scroll_offset_for_thumb_drag(
                drag.pointer_start,
                position,
                drag.scroll_offset_start,
            ) else {
                return Ok(Some(false));
            };
            if next_offset == scroll_offset {
                return Ok(Some(false));
            }
            self.set_scrollbar_offset(drag.geometry.axis(), next_offset, font)
                .map(Some)
        }

        fn textarea_scrollbar_pointer_moved(
            &mut self,
            window_position: Point,
            font: &dyn TextMeasurer,
        ) -> Option<BrowserTaskEvent> {
            let drag = self.textarea_scrollbar_drag?;
            if self.document_generation != Some(drag.generation) {
                return None;
            }
            let metrics = self.metrics?;
            let region = self
                .scene
                .hit_test_textarea_scroll_region(
                    Point::new(
                        drag.content_rect.origin.x + drag.content_rect.size.width * 0.5,
                        drag.content_rect.origin.y + drag.content_rect.size.height * 0.5,
                    ),
                    Point::default(),
                )
                .copied()?;
            if region.node != drag.target
                || region.content_rect != drag.content_rect
                || region.content_width != drag.content_width
                || region.visible_line_count != drag.visible_line_count
                || region.line_height != drag.line_height
            {
                return None;
            }
            let current = self.textarea_scrollbar_metrics(region, font)?;
            if current.generation != drag.generation
                || current.maximum_top_visual_line != drag.maximum_top_visual_line
                || current.geometry.track() != drag.geometry.track()
                || current.geometry.thumb().size != drag.geometry.thumb().size
            {
                return None;
            }
            let page_position = self
                .content_viewport(metrics)
                .page_position(window_position)?;
            let scroll_offset = drag.geometry.scroll_offset_for_thumb_drag(
                drag.pointer_start,
                page_position,
                drag.scroll_offset_start,
            )?;
            self.textarea_scroll_event_to_top(
                drag.generation,
                drag.target,
                drag.maximum_top_visual_line,
                scroll_offset / drag.line_height,
            )
        }

        fn set_scrollbar_offset(
            &mut self,
            axis: ScrollbarAxis,
            next_offset: f32,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            let current = match axis {
                ScrollbarAxis::Horizontal => &mut self.scroll_offset.x,
                ScrollbarAxis::Vertical => &mut self.scroll_offset.y,
            };
            if *current == next_offset {
                return Ok(false);
            }
            *current = next_offset;
            if let Some(position) = self.hover_position {
                self.update_hover_at(position, font)?;
            }
            if let Some(metrics) = self.metrics {
                self.links
                    .refresh_hover(&self.scene, self.content_viewport(metrics));
            }
            self.update_selection_overlay();
            self.update_chrome_feedback();
            Ok(true)
        }

        fn reset_page_zoom(&mut self, font: &dyn TextMeasurer) -> Result<bool, DemoError> {
            self.apply_page_zoom(None, None, font)
        }

        fn apply_page_zoom(
            &mut self,
            factor: Option<f32>,
            input_anchor: Option<Point>,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            let next_zoom = match factor {
                Some(factor) => self.page_zoom_policy.apply_factor(self.page_zoom, factor),
                None => Some(self.page_zoom_policy.clamp(1.0)),
            };
            self.apply_page_zoom_to(next_zoom, input_anchor, font)
        }

        fn apply_page_zoom_delta(
            &mut self,
            delta: f32,
            anchor: Point,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            let next_zoom = self.page_zoom_policy.apply_delta(self.page_zoom, delta);
            self.apply_page_zoom_to(next_zoom, Some(anchor), font)
        }

        fn apply_page_zoom_to(
            &mut self,
            next_zoom: Option<f32>,
            input_anchor: Option<Point>,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            let Some(next_zoom) = next_zoom else {
                return Ok(false);
            };
            if next_zoom == self.page_zoom {
                return Ok(false);
            }
            let Some(metrics) = self.metrics else {
                return Ok(false);
            };
            let viewport = metrics.logical_viewport();
            let content_rect = Rect::new(
                0.0,
                CHROME_HEIGHT,
                viewport.width,
                content_viewport_height(viewport.height),
            );
            let center = Point::new(
                content_rect.origin.x + content_rect.size.width * 0.5,
                content_rect.origin.y + content_rect.size.height * 0.5,
            );
            let anchor = match self.page_zoom_policy.anchor_policy() {
                PageZoomAnchorPolicy::InputPoint => input_anchor
                    .filter(|position| content_rect.contains(*position))
                    .unwrap_or(center),
                PageZoomAnchorPolicy::ViewportCenter => center,
            };
            let previous_zoom = self.page_zoom;
            self.scroll_offset.x = PageZoomPolicy::scroll_for_anchor(
                self.scroll_offset.x,
                anchor.x - content_rect.origin.x,
                previous_zoom,
                next_zoom,
            );
            self.scroll_offset.y = PageZoomPolicy::scroll_for_anchor(
                self.scroll_offset.y,
                anchor.y - content_rect.origin.y,
                previous_zoom,
                next_zoom,
            );
            self.page_zoom = next_zoom;
            self.rebuild_scene_with_options(viewport, font, false, true)?;
            Ok(true)
        }

        fn layout_viewport(&self, viewport: Size) -> Size {
            let zoom = self.page_zoom_policy.clamp(self.page_zoom);
            Size::new(viewport.width / zoom, viewport.height / zoom)
        }

        fn content_page_viewport_height(&self, viewport_height: f32) -> f32 {
            content_viewport_height(viewport_height) / self.page_zoom_policy.clamp(self.page_zoom)
        }

        fn content_page_viewport_width(&self, viewport_width: f32) -> f32 {
            viewport_width / self.page_zoom_policy.clamp(self.page_zoom)
        }

        fn textarea_scroll_task(
            &mut self,
            window_position: Point,
            delta_y: f32,
            font: &dyn TextMeasurer,
        ) -> Option<BrowserTaskEvent> {
            if !delta_y.is_finite() || delta_y == 0.0 {
                return None;
            }
            let metrics = self.metrics?;
            let viewport = self.content_viewport(metrics);
            let page_position = viewport.page_position(window_position)?;
            let region = *self
                .scene
                .hit_test_textarea_scroll_region(page_position, Point::default())?;
            let (generation, document) = self.retained_document.as_ref()?;
            if Some(*generation) != self.document_generation {
                return None;
            }
            if !matches!(
                document.node(region.node).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("textarea")
            ) {
                return None;
            }
            let visible_line_count = region.visible_line_count;
            let current_top = self
                .textarea_scroll_projection
                .get(&region.node)
                .filter(|(projected_generation, _)| projected_generation == generation)
                .map(|(_, offset)| *offset)
                .or_else(|| document.textarea_scroll_top_visual_line_offset(region.node))?;
            if delta_y < 0.0 && current_top <= 0.0 {
                return None;
            }
            let styles = self.styles.as_ref()?;
            let total_visual_line_count = Self::textarea_scroll_range_count(
                &mut self.textarea_scroll_range_cache,
                *generation,
                document,
                styles,
                region,
                font,
            )?;
            let maximum_top_visual_line =
                total_visual_line_count.saturating_sub(visible_line_count);
            if maximum_top_visual_line == 0 {
                return None;
            }
            if delta_y > 0.0 && current_top >= maximum_top_visual_line as f32 {
                return None;
            }
            let line_height = region.line_height;
            if !line_height.is_finite() || line_height <= 0.0 {
                return None;
            }
            let page_scale = self.page_zoom_policy.clamp(self.page_zoom);
            let delta_visual_lines = ((delta_y / page_scale) / line_height).clamp(
                -(maximum_top_visual_line as f32),
                maximum_top_visual_line as f32,
            );
            if !delta_visual_lines.is_finite() || delta_visual_lines == 0.0 {
                return None;
            }
            Some(BrowserTaskEvent::TextareaScroll {
                target: region.node,
                delta_visual_lines,
                maximum_top_visual_line: u32::try_from(maximum_top_visual_line).ok()?,
            })
        }

        fn textarea_scroll_range_count(
            cache: &mut Option<(NavigationGeneration, acro_foundation::NodeId, usize)>,
            generation: NavigationGeneration,
            document: &Document,
            styles: &acro_style::StyleTree,
            region: acro_layout::TextareaScrollHitRegion,
            font: &dyn TextMeasurer,
        ) -> Option<usize> {
            if region.total_visual_line_count_is_exact {
                return Some(region.total_visual_line_count);
            }
            if let Some((_, _, count)) = (*cache).filter(|(cached_generation, cached_node, _)| {
                *cached_generation == generation && *cached_node == region.node
            }) {
                return Some(count);
            }
            let value = document.textarea_render_value_cow(region.node, 4_096)?;
            let count = acro_layout::textarea_visual_line_count(
                &value,
                region.content_width,
                styles.get(region.node),
                font,
            )
            .ok()?;
            *cache = Some((generation, region.node, count));
            Some(count)
        }

        fn apply_accepted_textarea_scroll(&mut self, event: BrowserTaskEvent) {
            let BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines,
                maximum_top_visual_line,
            } = event
            else {
                return;
            };
            let Some((generation, document)) = self.retained_document.as_ref() else {
                return;
            };
            if Some(*generation) != self.document_generation {
                return;
            }
            let current = self
                .textarea_scroll_projection
                .get(&target)
                .filter(|(projected_generation, _)| projected_generation == generation)
                .map(|(_, offset)| *offset)
                .or_else(|| document.textarea_scroll_top_visual_line_offset(target));
            let Some(current) = current else { return };
            let next = (current + delta_visual_lines).clamp(0.0, maximum_top_visual_line as f32);
            self.textarea_scroll_projection
                .insert(target, (*generation, next));
        }

        fn scroll_block_by(
            &mut self,
            window_position: Point,
            delta_y: f32,
            font: &dyn TextMeasurer,
        ) -> Result<Option<bool>, DemoError> {
            if !delta_y.is_finite() || delta_y == 0.0 {
                return Ok(None);
            }
            let Some(metrics) = self.metrics else {
                return Ok(None);
            };
            let Some(position) = self.content_pointer_position(metrics, window_position) else {
                return Ok(None);
            };
            let Some(hit) = self.scene.hit_test_topmost(position, self.scroll_offset) else {
                return Ok(None);
            };
            let hit_node = match hit {
                SceneHit::Box(node) | SceneHit::Text(node) | SceneHit::Image(node) => node,
            };
            let Some((generation, document)) = self.retained_document.as_ref() else {
                return Ok(None);
            };
            if Some(*generation) != self.document_generation
                || self.rendered_document_revision
                    != Some((*generation, document.mutation_revision()))
                || self.block_scroll_projection_generation != Some(*generation)
            {
                return Ok(None);
            }

            let mut node = Some(hit_node);
            while let Some(node_id) = node {
                if matches!(
                    document.node(node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element))
                        if element.tag_name.eq_ignore_ascii_case("textarea")
                ) {
                    return Ok(None);
                }
                let port = self
                    .scene
                    .block_scroll_ports()
                    .iter()
                    .find(|port| port.node == node_id)
                    .copied();
                if let Some(port) = port {
                    if self
                        .scene
                        .block_scroll_port_for_clip_context(port.clip_context_id)
                        != Some(port.port_index)
                    {
                        return Ok(Some(false));
                    }
                    let page_scale = self.page_zoom_policy.clamp(self.page_zoom);
                    let delta = delta_y / page_scale;
                    if !delta.is_finite() || !port.max_scroll_y.is_finite() {
                        return Ok(Some(false));
                    }
                    let next_offset =
                        bounded_scroll_offset(port.scroll_offset_y, delta, port.max_scroll_y, 0.0);
                    let scene_generation = self.scene.generation();
                    let changed = self.scene.set_block_scroll_offset(
                        scene_generation,
                        port.port_index,
                        next_offset,
                    );
                    if !changed {
                        return Ok(Some(false));
                    }
                    self.remember_block_scroll_offset(port.node, next_offset);
                    self.update_hover_at(window_position, font)?;
                    self.links
                        .refresh_hover(&self.scene, self.content_viewport(metrics));
                    self.update_selection_overlay();
                    self.update_chrome_feedback();
                    return Ok(Some(true));
                }
                node = document.node(node_id).and_then(|node| node.parent());
            }
            Ok(None)
        }

        fn remember_block_scroll_offset(&mut self, node: acro_foundation::NodeId, offset_y: f32) {
            match self
                .block_scroll_projection
                .binary_search_by_key(&node, |(projected_node, _)| *projected_node)
            {
                Ok(index) => self.block_scroll_projection[index].1 = offset_y,
                Err(index) => self.block_scroll_projection.insert(index, (node, offset_y)),
            }
        }

        fn restore_block_scroll_projection(&mut self) {
            let generation = self.scene.generation();
            let mut port_index = 0;
            while let Some(port) = self.scene.block_scroll_ports().get(port_index).copied() {
                if let Ok(projected_index) = self
                    .block_scroll_projection
                    .binary_search_by_key(&port.node, |(node, _)| *node)
                {
                    let offset_y = self.block_scroll_projection[projected_index].1;
                    if offset_y != 0.0 {
                        self.scene
                            .set_block_scroll_offset(generation, port.port_index, offset_y);
                    }
                }
                port_index += 1;
            }
            self.block_scroll_projection.clear();
            self.block_scroll_projection.extend(
                self.scene
                    .block_scroll_ports()
                    .iter()
                    .map(|port| (port.node, port.scroll_offset_y)),
            );
            self.block_scroll_projection
                .sort_unstable_by_key(|(node, _)| *node);
            self.block_scroll_projection
                .shrink_to(self.block_scroll_projection.len());
        }

        fn scroll_by(&mut self, delta: Point, font: &dyn TextMeasurer) -> Result<bool, DemoError> {
            let Some(metrics) = self.metrics else {
                return Ok(false);
            };
            let viewport = metrics.logical_viewport();
            let previous = self.scroll_offset;
            let page_scale = self.page_zoom_policy.clamp(self.page_zoom);
            let overflow = self.viewport_overflow();
            if matches!(overflow.x, Overflow::Auto | Overflow::Scroll)
                && delta.x.is_finite()
                && delta.x != 0.0
            {
                self.scroll_offset.x = bounded_scroll_offset(
                    previous.x,
                    delta.x / page_scale,
                    self.content_width,
                    self.content_page_viewport_width(viewport.width),
                );
            }
            if matches!(overflow.y, Overflow::Auto | Overflow::Scroll) {
                self.scroll_offset.y = bounded_scroll_offset(
                    previous.y,
                    delta.y / page_scale,
                    self.content_height,
                    self.content_page_viewport_height(viewport.height),
                );
            }
            if self.scroll_offset == previous {
                return Ok(false);
            }
            if let Some(position) = self.hover_position {
                self.update_hover_at(position, font)?;
            }
            self.links
                .refresh_hover(&self.scene, self.content_viewport(metrics));
            self.update_selection_overlay();
            self.update_chrome_feedback();
            self.refresh_single_select_face_overlay(viewport);
            Ok(true)
        }

        fn update_hover_at(
            &mut self,
            position: Point,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            self.hover_position = Some(position);
            let target = self.element_hover_target(position);
            if self.hover_target == target {
                return Ok(self.update_scrollbar_overlays(font));
            }
            self.hover_target = target;
            let restyled = self.apply_pending_interaction_restyle(font)?;
            Ok(self.update_scrollbar_overlays(font) || restyled)
        }

        fn update_scrollbar_overlays(&mut self, font: &dyn TextMeasurer) -> bool {
            let mut overlays = [None, None];
            let Some(window_position) = self.hover_position else {
                return self.scene.set_scrollbar_overlays(std::iter::empty());
            };
            let Some(metrics) = self.metrics else {
                return self.scene.set_scrollbar_overlays(std::iter::empty());
            };
            let viewport = self.content_viewport(metrics);
            let Some(page_position) = viewport.page_position(window_position) else {
                return self.scene.set_scrollbar_overlays(std::iter::empty());
            };
            if let Some(region) = self
                .scene
                .hit_test_textarea_scroll_region(page_position, Point::default())
                .copied()
            {
                let Some(metrics) = self.textarea_scrollbar_metrics(region, font) else {
                    return self.scene.set_scrollbar_overlays(std::iter::empty());
                };
                let (thumb_color, track_color) = match metrics.color {
                    ScrollbarColor::Auto => {
                        (Color::rgba(72, 82, 96, 176), Color::rgba(72, 82, 96, 32))
                    }
                    ScrollbarColor::Explicit { thumb, track } => (thumb, track),
                };
                let clip_context_id = self
                    .scene
                    .clip_context_id_for_node(metrics.target)
                    .unwrap_or(acro_paint::NO_CLIP_CONTEXT_ID);
                let scroll_port_index = self
                    .scene
                    .block_scroll_port_for_clip_context(clip_context_id);
                overlays[0] = Some(ScrollbarOverlayRect {
                    rect: metrics.geometry.track(),
                    color: track_color,
                    clip_context_id,
                    scroll_port_index,
                });
                overlays[1] = Some(ScrollbarOverlayRect {
                    rect: metrics.geometry.thumb(),
                    color: thumb_color,
                    clip_context_id,
                    scroll_port_index,
                });
                return self
                    .scene
                    .set_scrollbar_overlays(overlays.iter().flatten().copied());
            }

            let Some(metrics) = self.block_scrollbar_metrics_at(page_position) else {
                return self.scene.set_scrollbar_overlays(std::iter::empty());
            };
            overlays[0] = Some(ScrollbarOverlayRect {
                rect: metrics.geometry.track(),
                color: metrics.track_color,
                clip_context_id: metrics.port.clip_context_id,
                scroll_port_index: None,
            });
            overlays[1] = Some(ScrollbarOverlayRect {
                rect: metrics.geometry.thumb(),
                color: metrics.thumb_color,
                clip_context_id: metrics.port.clip_context_id,
                scroll_port_index: None,
            });
            self.scene
                .set_scrollbar_overlays(overlays.iter().flatten().copied())
        }

        fn block_scrollbar_metrics_at(
            &self,
            page_position: Point,
        ) -> Option<BlockScrollbarMetrics> {
            let hit = self
                .scene
                .hit_test_topmost(page_position, Point::default())?;
            let hit_node = match hit {
                SceneHit::Box(node) | SceneHit::Text(node) | SceneHit::Image(node) => node,
            };
            let (_, document) = self.retained_document.as_ref()?;
            let mut node = Some(hit_node);
            while let Some(node_id) = node {
                if matches!(
                    document.node(node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element))
                        if element.tag_name.eq_ignore_ascii_case("textarea")
                ) {
                    return None;
                }
                if let Some(port) = self
                    .scene
                    .block_scroll_ports()
                    .iter()
                    .find(|port| port.node == node_id)
                {
                    return self.block_scrollbar_metrics_for_port(port.port_index);
                }
                node = document.node(node_id).and_then(|node| node.parent());
            }
            None
        }

        fn block_scrollbar_metrics_for_port(
            &self,
            port_index: u32,
        ) -> Option<BlockScrollbarMetrics> {
            let (generation, document) = self.retained_document.as_ref()?;
            let (rendered_generation, rendered_revision) = self.rendered_document_revision?;
            if *generation != rendered_generation
                || Some(*generation) != self.document_generation
                || document.mutation_revision() != rendered_revision
                || self.block_scroll_projection_generation != Some(*generation)
            {
                return None;
            }
            let port = self
                .scene
                .block_scroll_ports()
                .get(usize::try_from(port_index).ok()?)
                .copied()?;
            if port.port_index != port_index
                || self
                    .scene
                    .block_scroll_port_for_clip_context(port.clip_context_id)
                    != Some(port_index)
            {
                return None;
            }
            let styles = self.styles.as_ref()?;
            let style = styles.scrollbar_style(document, port.node);
            let visibility = scrollbar_visibility(styles.get(port.node).overflow_y);
            if style.width == acro_style::ScrollbarWidth::None
                || visibility == ScrollbarVisibility::Never
            {
                return None;
            }
            let content_extent = Size::new(
                port.viewport_rect.size.width,
                port.viewport_rect.size.height + port.max_scroll_y,
            );
            let policy = ScrollbarPolicy::new(
                ScrollbarPlacement::Overlay,
                ScrollbarTrackClickBehavior::JumpToPosition,
                SCROLLBAR_THICKNESS,
                SCROLLBAR_THIN_THICKNESS,
                SCROLLBAR_MINIMUM_THUMB,
            )
            .expect("demo scrollbar policy uses valid dimensions");
            let geometry = compute_scrollbar_layout_with_visibility(
                port.viewport_rect,
                content_extent,
                Point::new(0.0, port.scroll_offset_y),
                style.width,
                policy,
                ScrollbarVisibility::Never,
                visibility,
            )?
            .vertical?;
            let (thumb_color, track_color) = match style.color {
                ScrollbarColor::Auto => (Color::rgba(72, 82, 96, 176), Color::rgba(72, 82, 96, 32)),
                ScrollbarColor::Explicit { thumb, track } => (thumb, track),
            };
            Some(BlockScrollbarMetrics {
                generation: *generation,
                document_revision: rendered_revision,
                scene_generation: self.scene.generation(),
                port,
                geometry,
                thumb_color,
                track_color,
            })
        }

        fn textarea_scrollbar_metrics(
            &mut self,
            region: acro_layout::TextareaScrollHitRegion,
            font: &dyn TextMeasurer,
        ) -> Option<TextareaScrollbarMetrics> {
            let (generation, document) = self.retained_document.as_ref()?;
            let (rendered_generation, rendered_revision) = self.rendered_document_revision?;
            if *generation != rendered_generation
                || Some(*generation) != self.document_generation
                || document.mutation_revision() != rendered_revision
                || !matches!(
                    document.node(region.node).map(|node| node.kind()),
                    Some(NodeKind::Element(element))
                        if element.tag_name.eq_ignore_ascii_case("textarea")
                )
            {
                return None;
            }
            let styles = self.styles.as_ref()?;
            let style = styles.scrollbar_style(document, region.node);
            let visibility = scrollbar_visibility(styles.get(region.node).overflow_y);
            if style.width == acro_style::ScrollbarWidth::None
                || visibility == ScrollbarVisibility::Never
                || region.visible_line_count == 0
                || !region.line_height.is_finite()
                || region.line_height <= 0.0
            {
                return None;
            }
            let total_visual_line_count = Self::textarea_scroll_range_count(
                &mut self.textarea_scroll_range_cache,
                *generation,
                document,
                styles,
                region,
                font,
            )?;
            let maximum_top_visual_line =
                u32::try_from(total_visual_line_count.saturating_sub(region.visible_line_count))
                    .ok()?;
            let current_top_visual_line = self
                .textarea_scroll_projection
                .get(&region.node)
                .filter(|(projected_generation, _)| projected_generation == generation)
                .map(|(_, offset)| *offset)
                .or_else(|| document.textarea_scroll_top_visual_line_offset(region.node))?
                .clamp(0.0, maximum_top_visual_line as f32);
            let content_extent = Size::new(
                region.content_rect.size.width,
                region.content_rect.size.height
                    + maximum_top_visual_line as f32 * region.line_height,
            );
            let policy = ScrollbarPolicy::new(
                ScrollbarPlacement::Overlay,
                ScrollbarTrackClickBehavior::JumpToPosition,
                SCROLLBAR_THICKNESS,
                SCROLLBAR_THIN_THICKNESS,
                SCROLLBAR_MINIMUM_THUMB,
            )
            .expect("demo scrollbar policy uses valid dimensions");
            let layout = compute_scrollbar_layout_with_visibility(
                region.content_rect,
                content_extent,
                Point::new(0.0, current_top_visual_line * region.line_height),
                style.width,
                policy,
                ScrollbarVisibility::Never,
                visibility,
            )?;
            Some(TextareaScrollbarMetrics {
                generation: *generation,
                rendered_revision,
                target: region.node,
                geometry: layout.vertical?,
                current_top_visual_line,
                maximum_top_visual_line,
                line_height: region.line_height,
                color: style.color,
            })
        }

        fn textarea_scroll_event_to_top(
            &self,
            generation: NavigationGeneration,
            target: acro_foundation::NodeId,
            maximum_top_visual_line: u32,
            next_top_visual_line: f32,
        ) -> Option<BrowserTaskEvent> {
            let (document_generation, document) = self.retained_document.as_ref()?;
            let (rendered_generation, rendered_revision) = self.rendered_document_revision?;
            if *document_generation != generation
                || self.document_generation != Some(generation)
                || rendered_generation != generation
                || document.mutation_revision() != rendered_revision
            {
                return None;
            }
            let current_top_visual_line = self
                .textarea_scroll_projection
                .get(&target)
                .filter(|(projected_generation, _)| projected_generation == &generation)
                .map(|(_, offset)| *offset)
                .or_else(|| document.textarea_scroll_top_visual_line_offset(target))?;
            let next_top_visual_line =
                next_top_visual_line.clamp(0.0, maximum_top_visual_line as f32);
            let delta_visual_lines = next_top_visual_line - current_top_visual_line;
            if !delta_visual_lines.is_finite() || delta_visual_lines == 0.0 {
                return None;
            }
            Some(BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines,
                maximum_top_visual_line,
            })
        }

        fn element_hover_target(&self, position: Point) -> Option<acro_foundation::NodeId> {
            let metrics = self.metrics?;
            let page_position = self.content_pointer_position(metrics, position)?;
            if let Some(label) = self.label_at_page_position(page_position) {
                return Some(label);
            }
            let hit = self
                .scene
                .hit_test_topmost(page_position, self.scroll_offset)?;
            self.element_ancestor(match hit {
                SceneHit::Box(node) | SceneHit::Text(node) | SceneHit::Image(node) => node,
            })
        }

        fn element_ancestor(
            &self,
            node_id: acro_foundation::NodeId,
        ) -> Option<acro_foundation::NodeId> {
            let (_, document) = self.retained_document.as_ref()?;
            self.element_ancestor_from_document(document, node_id)
        }

        fn focus_target(&self) -> Option<acro_foundation::NodeId> {
            self.keyboard
                .focused_target()
                .or_else(|| self.links.focused_link())
        }

        fn refresh_page_focus_candidates(&mut self) {
            self.page_focus_candidates.clear();
            self.page_focus_order_indices.clear();
            self.page_focus_node_flags.clear();
            self.page_focus_radio_indices.clear();

            let Some((generation, document)) = self.retained_document.as_ref() else {
                return;
            };
            let page = self.navigation.location().page;
            if self.document_generation != Some(*generation) || self.rendered_page != Some(page) {
                return;
            }
            let Some(styles) = self.styles.as_ref() else {
                return;
            };

            if let Some(max_node_index) = document.node_ids().map(|node| node.index()).max() {
                self.page_focus_node_flags.resize(max_node_index + 1, 0);
            }
            for region in self.scene.link_hit_regions() {
                self.page_focus_node_flags[region.target_node.index()] |= PAGE_FOCUS_LINK_BIT;
            }

            for (target, hidden_by_display_ancestor) in tree_ordered_focus_nodes(document, styles) {
                let node = document
                    .node(target)
                    .expect("tree traversal yields existing document nodes");
                let inherited_form_scope = node
                    .parent()
                    .map(|parent| {
                        self.page_focus_node_flags[parent.index()] & PAGE_FOCUS_FORM_SCOPE_MASK
                    })
                    .unwrap_or(0);
                let current_form_scope = if matches!(
                    node.kind(),
                    NodeKind::Element(element) if element.tag_name.eq_ignore_ascii_case("form")
                ) {
                    u32::try_from(target.index() + 1)
                        .expect("focus form scopes are bounded by document nodes")
                } else {
                    inherited_form_scope
                };
                let link_marker = self.page_focus_node_flags[target.index()] & PAGE_FOCUS_LINK_BIT;
                self.page_focus_node_flags[target.index()] = link_marker | current_form_scope;

                let Some(kind) = page_focus_kind_for_node(document, target) else {
                    continue;
                };
                if kind == PageFocusKind::Link && link_marker == 0 {
                    continue;
                }
                let style = styles.get(target);
                if document.is_within_disabled_supported_form_control(target)
                    || hidden_by_display_ancestor
                    || style.display == Display::None
                    || style.visibility != Visibility::Visible
                {
                    continue;
                }
                let index = self.page_focus_candidates.len();
                self.page_focus_candidates.push(PageFocusCandidate {
                    target,
                    kind,
                    radio_group_scope: if kind == PageFocusKind::Radio {
                        radio_group_scope(document, target, current_form_scope)
                            .unwrap_or(UNGROUPED_RADIO_SCOPE)
                    } else {
                        UNGROUPED_RADIO_SCOPE
                    },
                    radio_tab_stop: true,
                });
                if kind == PageFocusKind::Radio {
                    self.page_focus_radio_indices.push(
                        u32::try_from(index).expect("focus candidates are bounded by DOM nodes"),
                    );
                }
            }

            let candidates = &mut self.page_focus_candidates;
            self.page_focus_radio_indices
                .sort_unstable_by(|left, right| {
                    let left_candidate = candidates[*left as usize];
                    let right_candidate = candidates[*right as usize];
                    let left_group = radio_candidate_group_key(document, left_candidate);
                    let right_group = radio_candidate_group_key(document, right_candidate);
                    match (left_group, right_group) {
                        (Some(left_group), Some(right_group)) => left_group
                            .0
                            .cmp(&right_group.0)
                            .then_with(|| left_group.1.cmp(right_group.1))
                            .then_with(|| left.cmp(right)),
                        (Some(_), None) => std::cmp::Ordering::Less,
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (None, None) => left.cmp(right),
                    }
                });

            let mut group_start = 0;
            while group_start < self.page_focus_radio_indices.len() {
                let first_index = self.page_focus_radio_indices[group_start] as usize;
                let first = candidates[first_index];
                let Some(group) = radio_candidate_group_key(document, first) else {
                    group_start += 1;
                    continue;
                };
                let mut group_end = group_start + 1;
                while group_end < self.page_focus_radio_indices.len() {
                    let next_index = self.page_focus_radio_indices[group_end] as usize;
                    let next = candidates[next_index];
                    if radio_candidate_group_key(document, next) != Some(group) {
                        break;
                    }
                    group_end += 1;
                }
                let selected = (group_start..group_end)
                    .find(|position| {
                        let index = self.page_focus_radio_indices[*position] as usize;
                        document.input_checkedness(candidates[index].target) == Some(true)
                    })
                    .unwrap_or(group_start);
                for position in group_start..group_end {
                    let index = self.page_focus_radio_indices[position] as usize;
                    candidates[index].radio_tab_stop = position == selected;
                }
                group_start = group_end;
            }

            self.page_focus_order_indices
                .extend((0..candidates.len()).map(|index| {
                    u32::try_from(index).expect("focus candidates are bounded by DOM nodes")
                }));
            let candidates = &self.page_focus_candidates;
            self.page_focus_order_indices
                .sort_unstable_by(|left, right| {
                    let left_index = *left as usize;
                    let right_index = *right as usize;
                    let left_tabindex = parsed_tabindex(document, candidates[left_index].target);
                    let right_tabindex = parsed_tabindex(document, candidates[right_index].target);
                    match (left_tabindex, right_tabindex) {
                        (ParsedTabIndex::Positive(left), ParsedTabIndex::Positive(right)) => left
                            .len()
                            .cmp(&right.len())
                            .then_with(|| left.cmp(right))
                            .then_with(|| left_index.cmp(&right_index)),
                        (ParsedTabIndex::Positive(_), _) => std::cmp::Ordering::Less,
                        (_, ParsedTabIndex::Positive(_)) => std::cmp::Ordering::Greater,
                        _ => left_index.cmp(&right_index),
                    }
                });
        }

        fn page_focus_candidate_index_for(&self, target: acro_foundation::NodeId) -> Option<usize> {
            if !self
                .page_focus_candidates
                .iter()
                .any(|candidate| candidate.target == target)
            {
                return None;
            }
            if let Some(index) = self
                .page_focus_candidates
                .iter()
                .position(|candidate| candidate.target == target && candidate.radio_tab_stop)
            {
                return Some(index);
            }
            let (_, document) = self.retained_document.as_ref()?;
            let current = self
                .page_focus_candidates
                .iter()
                .find(|candidate| candidate.target == target)?;
            let group = radio_candidate_group_key(document, *current)?;
            self.page_focus_candidates.iter().position(|candidate| {
                candidate.kind == PageFocusKind::Radio
                    && candidate.radio_tab_stop
                    && radio_candidate_group_key(document, *candidate) == Some(group)
            })
        }

        fn page_focus_kind_for_target(
            &self,
            target: acro_foundation::NodeId,
        ) -> Option<PageFocusKind> {
            let (generation, document) = self.retained_document.as_ref()?;
            let page = self.navigation.location().page;
            if self.document_generation != Some(*generation) || self.rendered_page != Some(page) {
                return None;
            }
            let kind = page_focus_kind_for_node(document, target)?;
            if document.is_within_disabled_supported_form_control(target)
                || !page_focus_candidate_is_rendered(document, self.styles.as_ref()?, target)
            {
                return None;
            }
            if kind == PageFocusKind::Link
                && !self
                    .scene
                    .link_hit_regions()
                    .iter()
                    .any(|region| region.target_node == target)
            {
                return None;
            }
            Some(kind)
        }

        fn focused_text_input_target(&self) -> Option<acro_foundation::NodeId> {
            self.keyboard.focused_target().filter(|target| {
                self.page_focus_kind_for_target(*target) == Some(PageFocusKind::TextInput)
            })
        }

        fn focused_select_typeahead_target(&self) -> Option<acro_foundation::NodeId> {
            let target = self.keyboard.focused_target()?;
            let (_, document) = self.retained_document.as_ref()?;
            (self.page_focus_kind_for_target(target) == Some(PageFocusKind::Select)
                && (document.select_is_listbox(target) == Some(true)
                    || document.select_is_display_size_one(target) == Some(true)))
            .then_some(target)
        }

        fn focusable_control_kind(&self, target: acro_foundation::NodeId) -> Option<PageFocusKind> {
            self.page_focus_kind_for_target(target)
                .filter(|kind| *kind != PageFocusKind::Link)
        }

        fn pointer_focus_target(
            &self,
            target: acro_foundation::NodeId,
        ) -> Option<acro_foundation::NodeId> {
            let (_, document) = self.retained_document.as_ref()?;
            let node = document.node(target)?;
            let NodeKind::Element(element) = node.kind() else {
                return Some(target);
            };
            if !element.tag_name.eq_ignore_ascii_case("option") {
                return Some(target);
            }
            let parent_id = node.parent()?;
            let parent = document.node(parent_id)?;
            let NodeKind::Element(parent_element) = parent.kind() else {
                return None;
            };
            let select = if parent_element.tag_name.eq_ignore_ascii_case("select") {
                parent_id
            } else if parent_element.tag_name.eq_ignore_ascii_case("optgroup") {
                parent.parent()?
            } else {
                return None;
            };
            (document.select_is_listbox(select) == Some(true)
                && document
                    .single_select_options(select)?
                    .any(|option_id| option_id == target))
            .then_some(select)
        }

        fn active_style_target(&self) -> Option<acro_foundation::NodeId> {
            self.active_target
                .or_else(|| self.keyboard.space_pressed_target())
        }

        #[cfg(test)]
        fn fixture_keyboard_button(&self) -> Option<acro_foundation::NodeId> {
            if self.navigation.location().page != FixturePage::Index
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
            {
                return None;
            }
            let (_, document) = self.retained_document.as_ref()?;
            let target = element_with_id(document, "fixture-button")?;
            let is_button = matches!(
                document.node(target)?.kind(),
                NodeKind::Element(element) if element.tag_name.as_ref() == "button"
            );
            (is_button
                && document.supported_form_control_is_disabled(target) != Some(true)
                && self.scene_has_element_hit_in_document(target, document))
            .then_some(target)
        }

        #[cfg(test)]
        fn fixture_keyboard_checkbox(&self) -> Option<acro_foundation::NodeId> {
            if self.navigation.location().page != FixturePage::Index
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
            {
                return None;
            }
            let (_, document) = self.retained_document.as_ref()?;
            let target = element_with_id(document, "fixture-checkbox")?;
            let is_checkbox = matches!(
                document.node(target)?.kind(),
                NodeKind::Element(element) if is_checkbox_element(element)
            );
            (is_checkbox
                && document.supported_form_control_is_disabled(target) != Some(true)
                && self.scene_has_element_hit_in_document(target, document))
            .then_some(target)
        }

        #[cfg(test)]
        fn fixture_keyboard_radio(&self, id: &str) -> Option<acro_foundation::NodeId> {
            let target = self.fixture_radio_element(id)?;
            let (_, document) = self.retained_document.as_ref()?;
            (document.supported_form_control_is_disabled(target) != Some(true)
                && self.scene_has_element_hit_in_document(target, document))
            .then_some(target)
        }

        #[cfg(test)]
        fn fixture_radio_element(&self, id: &str) -> Option<acro_foundation::NodeId> {
            if self.navigation.location().page != FixturePage::Index
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
            {
                return None;
            }
            let (_, document) = self.retained_document.as_ref()?;
            let target = element_with_id(document, id)?;
            let is_radio = matches!(
                document.node(target)?.kind(),
                NodeKind::Element(element) if is_radio_element(element)
            );
            is_radio.then_some(target)
        }

        #[cfg(test)]
        fn fixture_radio_nodes(&self) -> [Option<acro_foundation::NodeId>; 2] {
            [
                self.fixture_radio_element("fixture-radio-one"),
                self.fixture_radio_element("fixture-radio-two"),
            ]
        }

        #[cfg(test)]
        fn fixture_radio_tab_targets(&self) -> [Option<acro_foundation::NodeId>; 2] {
            let [first, second] = self.fixture_radio_nodes();
            let first_focusable = first
                .filter(|node| self.fixture_keyboard_radio("fixture-radio-one") == Some(*node));
            let second_focusable = second
                .filter(|node| self.fixture_keyboard_radio("fixture-radio-two") == Some(*node));
            let same_group = first
                .zip(second)
                .is_some_and(|(first, second)| self.fixture_radios_share_group(first, second));
            if same_group {
                let checked = [first_focusable, second_focusable]
                    .into_iter()
                    .flatten()
                    .find(|node| {
                        self.retained_document
                            .as_ref()
                            .and_then(|(_, document)| document.input_checkedness(*node))
                            == Some(true)
                    });
                [checked.or(first_focusable).or(second_focusable), None]
            } else {
                [first_focusable, second_focusable]
            }
        }

        #[cfg(test)]
        fn fixture_radios_share_group(
            &self,
            first: acro_foundation::NodeId,
            second: acro_foundation::NodeId,
        ) -> bool {
            self.retained_document
                .as_ref()
                .is_some_and(|(_, document)| radio_nodes_share_group(document, first, second))
        }

        fn radio_group_neighbor(
            &mut self,
            target: acro_foundation::NodeId,
            key: BrowserKey,
        ) -> Option<acro_foundation::NodeId> {
            self.refresh_page_focus_candidates();
            let (_, document) = self.retained_document.as_ref()?;
            let current = self
                .page_focus_candidates
                .iter()
                .find(|candidate| candidate.target == target)?;
            let group = radio_candidate_group_key(document, *current)?;
            let same_group = |candidate: &&PageFocusCandidate| {
                candidate.kind == PageFocusKind::Radio
                    && radio_candidate_group_key(document, **candidate) == Some(group)
            };
            let group_count = self.page_focus_candidates.iter().filter(same_group).count();
            if group_count < 2 {
                return None;
            }
            let current_position = self
                .page_focus_candidates
                .iter()
                .filter(same_group)
                .position(|candidate| candidate.target == target)?;
            let next_position = match key {
                BrowserKey::ArrowLeft | BrowserKey::ArrowUp => {
                    (current_position + group_count - 1) % group_count
                }
                BrowserKey::ArrowRight | BrowserKey::ArrowDown => {
                    (current_position + 1) % group_count
                }
                _ => return None,
            };
            self.page_focus_candidates
                .iter()
                .filter(same_group)
                .nth(next_position)
                .map(|candidate| candidate.target)
        }

        #[cfg(test)]
        fn fixture_keyboard_text_input(&self) -> Option<acro_foundation::NodeId> {
            if self.navigation.location().page != FixturePage::Index
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
            {
                return None;
            }
            let (_, document) = self.retained_document.as_ref()?;
            let target = element_with_id(document, "fixture-text-input")?;
            let is_text_input = matches!(
                document.node(target)?.kind(),
                NodeKind::Element(element) if is_text_input_element(element)
            );
            (is_text_input
                && document.supported_form_control_is_disabled(target) != Some(true)
                && self.scene_has_element_hit_in_document(target, document))
            .then_some(target)
        }

        #[cfg(test)]
        fn fixture_keyboard_textarea(&self) -> Option<acro_foundation::NodeId> {
            if self.navigation.location().page != FixturePage::Index
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
            {
                return None;
            }
            let (_, document) = self.retained_document.as_ref()?;
            let target = element_with_id(document, "fixture-textarea")?;
            let is_textarea = matches!(
                document.node(target)?.kind(),
                NodeKind::Element(element) if element.tag_name.eq_ignore_ascii_case("textarea")
            );
            (is_textarea
                && document.supported_form_control_is_disabled(target) != Some(true)
                && self.scene_has_element_hit_in_document(target, document))
            .then_some(target)
        }

        fn focused_text_input_selection_text(&self) -> Option<String> {
            if self.chrome_focus.is_some() {
                return None;
            }
            let target = self.focused_text_input_target()?;
            let (generation, document) = self.retained_document.as_ref()?;
            if self.document_generation != Some(*generation) {
                return None;
            }
            let (start, end) = document.text_input_selection_range(target)?;
            document
                .text_input_value(target)?
                .get(start..end)
                .map(str::to_owned)
        }

        fn text_input_pointer_gesture_is_valid(&self, gesture: TextInputPointerGesture) -> bool {
            self.document_generation() == Some(gesture.generation)
                && self.keyboard.focused_target() == Some(gesture.target)
                && self.page_focus_kind_for_target(gesture.target) == Some(PageFocusKind::TextInput)
        }

        fn text_input_word_range(
            &self,
            target: acro_foundation::NodeId,
            offset: usize,
        ) -> Option<(u32, u32)> {
            let (generation, document) = self.retained_document.as_ref()?;
            if self.document_generation() != Some(*generation) {
                return None;
            }
            let value = document.text_input_value_cow(target)?;
            let (start, end) = unicode_word_range_at(&value, offset)?;
            Some((u32::try_from(start).ok()?, u32::try_from(end).ok()?))
        }

        fn update_text_input_pointer_gesture(
            &mut self,
            position: Point,
        ) -> (bool, Option<BrowserTaskEvent>) {
            let Some(mut gesture) = self.text_input_pointer_gesture else {
                return (false, None);
            };
            if !self.text_input_pointer_gesture_is_valid(gesture) {
                self.text_input_pointer_gesture = None;
                return (false, None);
            }

            let crossed_drag_threshold =
                pointer_drag_threshold_exceeded(gesture.down_position, position);
            let drag_started = crossed_drag_threshold && !gesture.dragging;
            gesture.dragging |= crossed_drag_threshold;
            let selection_task = if gesture.dragging {
                self.metrics
                    .and_then(|metrics| {
                        hit_text_input_caret(&self.scene, self.content_viewport(metrics), position)
                    })
                    .filter(|(target, _)| *target == gesture.target)
                    .and_then(|(_, offset)| u32::try_from(offset).ok())
                    .filter(|focus| *focus != gesture.focus)
                    .map(|focus| {
                        gesture.focus = focus;
                        BrowserTaskEvent::SetTextInputSelection {
                            target: gesture.target,
                            anchor: gesture.anchor,
                            focus,
                        }
                    })
            } else {
                None
            };
            self.text_input_pointer_gesture = Some(gesture);
            (drag_started, selection_task)
        }

        fn fixture_keyboard_space_target(&self, target: acro_foundation::NodeId) -> bool {
            matches!(
                self.focusable_control_kind(target),
                Some(PageFocusKind::Button | PageFocusKind::Checkbox | PageFocusKind::Radio)
            )
        }

        fn focus_next_keyboard_target(&mut self, backwards: bool) -> bool {
            self.refresh_page_focus_candidates();
            let candidate_is_tab_stop = |index: usize| {
                self.page_focus_candidates
                    .get(index)
                    .is_some_and(|candidate| {
                        candidate.radio_tab_stop
                            && self
                                .retained_document
                                .as_ref()
                                .is_some_and(|(_, document)| {
                                    !matches!(
                                        parsed_tabindex(document, candidate.target),
                                        ParsedTabIndex::Negative
                                    )
                                })
                    })
            };
            let first_page_candidate = self
                .page_focus_order_indices
                .iter()
                .map(|index| *index as usize)
                .find(|index| candidate_is_tab_stop(*index));
            let last_page_candidate = self
                .page_focus_order_indices
                .iter()
                .rev()
                .map(|index| *index as usize)
                .find(|index| candidate_is_tab_stop(*index));
            let current_page_target = self.focus_target();
            let current_page_candidate =
                current_page_target.and_then(|target| self.page_focus_candidate_index_for(target));
            let current_focus_uses_dom_order = current_page_target.is_some_and(|target| {
                self.page_focus_candidates
                    .iter()
                    .any(|candidate| candidate.target == target)
                    && self
                        .retained_document
                        .as_ref()
                        .is_some_and(|(_, document)| {
                            matches!(parsed_tabindex(document, target), ParsedTabIndex::Negative)
                        })
            });
            let enabled_controls = || {
                CHROME_CONTROLS
                    .into_iter()
                    .filter(|control| self.chrome_control_enabled(*control))
            };
            let (chrome_target, page_candidate_index) = if let Some(current) = self.chrome_focus {
                if backwards {
                    (
                        enabled_controls()
                            .filter(|control| *control < current)
                            .max(),
                        None,
                    )
                } else {
                    let next_control = enabled_controls()
                        .filter(|control| *control > current)
                        .min();
                    (
                        next_control,
                        next_control
                            .is_none()
                            .then_some(first_page_candidate)
                            .flatten(),
                    )
                }
            } else if let Some(current) = current_page_candidate {
                let next_page_candidate = if current_focus_uses_dom_order {
                    let current = current_page_target
                        .and_then(|target| {
                            self.page_focus_candidates
                                .iter()
                                .position(|candidate| candidate.target == target)
                        })
                        .unwrap_or(current);
                    if backwards {
                        (0..current)
                            .rev()
                            .find(|index| candidate_is_tab_stop(*index))
                    } else {
                        (current + 1..self.page_focus_candidates.len())
                            .find(|index| candidate_is_tab_stop(*index))
                    }
                } else {
                    let current_position = self
                        .page_focus_order_indices
                        .iter()
                        .position(|index| *index as usize == current);
                    current_position.and_then(|position| {
                        if backwards {
                            self.page_focus_order_indices[..position]
                                .iter()
                                .rev()
                                .map(|index| *index as usize)
                                .find(|index| candidate_is_tab_stop(*index))
                        } else {
                            self.page_focus_order_indices[position + 1..]
                                .iter()
                                .map(|index| *index as usize)
                                .find(|index| candidate_is_tab_stop(*index))
                        }
                    })
                };
                (
                    (backwards && next_page_candidate.is_none())
                        .then(|| enabled_controls().max())
                        .flatten(),
                    next_page_candidate,
                )
            } else if backwards {
                (
                    last_page_candidate
                        .is_none()
                        .then(|| enabled_controls().max())
                        .flatten(),
                    last_page_candidate,
                )
            } else {
                let first_control = enabled_controls().min();
                (
                    first_control,
                    first_control
                        .is_none()
                        .then_some(first_page_candidate)
                        .flatten(),
                )
            };
            let candidate = page_candidate_index
                .and_then(|index| self.page_focus_candidates.get(index))
                .copied();
            let link_target = candidate
                .filter(|candidate| candidate.kind == PageFocusKind::Link)
                .map(|candidate| candidate.target);
            let keyboard_target = candidate
                .filter(|candidate| candidate.kind != PageFocusKind::Link)
                .map(|candidate| candidate.target);
            let previous_chrome = self.chrome_focus;
            let previous_page = self.focus_target();
            self.chrome_focus = chrome_target;
            if chrome_target != previous_chrome {
                self.chrome_pressed_space = None;
            }
            if chrome_target == Some(ChromeControl::Address)
                && previous_chrome != Some(ChromeControl::Address)
            {
                self.address.select_all();
            }
            let button_changed = self
                .keyboard
                .set_focused_target(&self.scene, keyboard_target);
            let link_changed = self.links.set_focused_link(&self.scene, link_target);
            let page_changed = previous_page != self.focus_target();
            if page_changed || chrome_target != previous_chrome {
                self.recent_primary_click = None;
                self.primary_click_candidate = None;
            }
            if self
                .text_input_pointer_gesture
                .is_some_and(|gesture| self.focus_target() != Some(gesture.target))
            {
                self.text_input_pointer_gesture = None;
            }
            let chrome_changed = previous_chrome != self.chrome_focus;
            let feedback_changed = self.update_chrome_feedback();
            button_changed || link_changed || page_changed || chrome_changed || feedback_changed
        }

        fn advance_tab_focus(
            &mut self,
            backwards: bool,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            let focused_before = self.focus_target();
            let focus_changed = self.focus_next_keyboard_target(backwards);
            if !focus_changed {
                return Ok(false);
            }
            let style_changed = if self.focus_target() != focused_before {
                self.apply_pending_interaction_restyle(font)?
            } else {
                false
            };
            let address_changed = self.refresh_address_chrome(font)?;
            let overlay_changed = self.update_selection_overlay();
            Ok(style_changed || overlay_changed || focus_changed || address_changed)
        }

        fn tab_default_is_current(
            &self,
            generation: NavigationGeneration,
            target: acro_foundation::NodeId,
            backwards: bool,
        ) -> bool {
            self.document_generation() == Some(generation)
                && self.focus_target() == Some(target)
                && self
                    .fixture_keydown_task(target, KeyboardKey::Tab, backwards)
                    .is_some()
        }

        fn apply_tab_default(
            &mut self,
            generation: NavigationGeneration,
            target: acro_foundation::NodeId,
            backwards: bool,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            if !self.tab_default_is_current(generation, target, backwards) {
                return Ok(false);
            }
            self.advance_tab_focus(backwards, font)
        }

        fn radio_arrow_default_is_current(
            &self,
            generation: NavigationGeneration,
            target: acro_foundation::NodeId,
        ) -> bool {
            self.document_generation() == Some(generation)
                && self.focus_target() == Some(target)
                && self.page_focus_kind_for_target(target) == Some(PageFocusKind::Radio)
        }

        fn apply_radio_arrow_default(
            &mut self,
            generation: NavigationGeneration,
            target: acro_foundation::NodeId,
            key: BrowserKey,
            font: &dyn TextMeasurer,
        ) -> Result<(bool, Option<BrowserTaskEvent>), DemoError> {
            if !self.radio_arrow_default_is_current(generation, target) {
                return Ok((false, None));
            }
            let Some(neighbor) = self.radio_group_neighbor(target, key) else {
                return Ok((false, None));
            };
            let focus_changed = self
                .keyboard
                .set_focused_target(&self.scene, Some(neighbor));
            self.links.set_focused_link(&self.scene, None);
            let style_changed = focus_changed && self.apply_pending_interaction_restyle(font)?;
            let overlay_changed = self.update_selection_overlay();
            Ok((
                focus_changed || style_changed || overlay_changed,
                Some(BrowserTaskEvent::Click { target: neighbor }),
            ))
        }

        fn chrome_control_enabled(&self, control: ChromeControl) -> bool {
            match control {
                ChromeControl::Back => self.navigation.can_go_back(),
                ChromeControl::Forward => self.navigation.can_go_forward(),
                ChromeControl::Reload => true,
                ChromeControl::ZoomOut => {
                    self.chrome_width() >= ZOOM_CONTROLS_MINIMUM_VIEWPORT_WIDTH
                        && self
                            .page_zoom_policy
                            .apply_factor(
                                self.page_zoom,
                                1.0 / self.page_zoom_policy.keyboard_step(),
                            )
                            .is_some()
                }
                ChromeControl::ZoomReset => {
                    self.chrome_width() >= ZOOM_CONTROLS_MINIMUM_VIEWPORT_WIDTH
                        && self.page_zoom != self.page_zoom_policy.clamp(1.0)
                }
                ChromeControl::ZoomIn => {
                    self.chrome_width() >= ZOOM_CONTROLS_MINIMUM_VIEWPORT_WIDTH
                        && self
                            .page_zoom_policy
                            .apply_factor(self.page_zoom, self.page_zoom_policy.keyboard_step())
                            .is_some()
                }
                ChromeControl::Address => true,
            }
        }

        fn chrome_width(&self) -> f32 {
            self.metrics
                .map(|metrics| metrics.logical_viewport().width)
                .unwrap_or(800.0)
        }

        fn chrome_control_at(&self, position: Point) -> Option<ChromeControl> {
            let width = self.chrome_width();
            CHROME_CONTROLS
                .into_iter()
                .find(|control| control.bounds(width).contains(position))
        }

        fn normalize_chrome_interaction_state(&mut self) {
            if self
                .chrome_focus
                .is_some_and(|control| !self.chrome_control_enabled(control))
            {
                self.chrome_focus = None;
            }
            if self
                .chrome_hover
                .is_some_and(|control| !self.chrome_control_enabled(control))
            {
                self.chrome_hover = None;
            }
            if self
                .chrome_pressed_pointer
                .is_some_and(|control| !self.chrome_control_enabled(control))
            {
                self.chrome_pressed_pointer = None;
            }
            if self.chrome_pressed_space != self.chrome_focus {
                self.chrome_pressed_space = None;
            }
        }

        fn update_chrome_feedback(&mut self) -> bool {
            let mut rects = [(Rect::default(), Color::WHITE); CHROME_CONTROLS.len() + 5];
            let mut len = 0;
            let width = self.chrome_width();
            for control in CHROME_CONTROLS {
                let enabled = self.chrome_control_enabled(control);
                let color = if !enabled {
                    Color::rgba(0, 0, 0, 104)
                } else if self.chrome_pressed_pointer == Some(control)
                    || self.chrome_pressed_space == Some(control)
                {
                    Color::rgba(16, 20, 28, 88)
                } else if self.chrome_focus == Some(control) {
                    Color::rgba(80, 142, 236, 88)
                } else if self.chrome_hover == Some(control) {
                    Color::rgba(255, 255, 255, 44)
                } else {
                    continue;
                };
                rects[len] = (control.bounds(width), color);
                len += 1;
            }
            if self.chrome_focus == Some(ChromeControl::Address) {
                let address_bounds = ChromeControl::Address.bounds(width);
                let text_clip = address_text_clip(address_bounds);
                let clip_left = text_clip.origin.x;
                let clip_right = clip_left + text_clip.size.width;
                let (start, end) = self.address.selection_range();
                if start < end {
                    let left = (clip_left + self.address.selection_start_advance
                        - self.address.text_scroll_x)
                        .clamp(clip_left, clip_right);
                    let right = (clip_left + self.address.selection_end_advance
                        - self.address.text_scroll_x)
                        .clamp(clip_left, clip_right);
                    if right > left {
                        rects[len] = (
                            Rect::new(left, 15.0, right - left, 15.0),
                            Color::rgba(65, 114, 190, 190),
                        );
                        len += 1;
                    }
                } else if address_bounds.size.width > 0.0 {
                    let caret_width = ADDRESS_CARET_WIDTH.min(text_clip.size.width);
                    let max_caret_x = (clip_right - caret_width).max(clip_left);
                    let caret_x = (clip_left + self.address.focus_advance
                        - self.address.text_scroll_x)
                        .clamp(clip_left, max_caret_x);
                    rects[len] = (
                        Rect::new(caret_x, 14.0, caret_width, 17.0),
                        Color::rgb(248, 250, 252),
                    );
                    len += 1;
                }
            }
            let scrollbar_style = self.viewport_scrollbar_style();
            let (thumb_color, track_color) = match scrollbar_style.color {
                ScrollbarColor::Auto => (Color::rgba(72, 82, 96, 176), Color::rgba(72, 82, 96, 32)),
                ScrollbarColor::Explicit { thumb, track } => (thumb, track),
            };
            if let Some(metrics) = self.metrics {
                let zoom = self.page_zoom_policy.clamp(self.page_zoom);
                if let Some(layout) = self.viewport_scrollbar_layout(metrics) {
                    for geometry in [layout.horizontal, layout.vertical].into_iter().flatten() {
                        rects[len] = (
                            self.viewport_feedback_rect(geometry.track(), zoom),
                            track_color,
                        );
                        len += 1;
                        rects[len] = (
                            self.viewport_feedback_rect(geometry.thumb(), zoom),
                            thumb_color,
                        );
                        len += 1;
                    }
                }
            }
            self.scene.set_viewport_feedback_rects(&rects[..len])
        }

        fn refresh_address_chrome(&mut self, font: &dyn TextMeasurer) -> Result<bool, DemoError> {
            let address_bounds = ChromeControl::Address.bounds(self.chrome_width());
            let text_clip = address_text_clip(address_bounds);
            self.address.update_text_metrics(
                font,
                text_clip.size.width,
                self.chrome_focus == Some(ChromeControl::Address),
            );
            let text_origin = Point::new(text_clip.origin.x - self.address.text_scroll_x, 0.0);
            let value_changed = self
                .scene
                .update_viewport_overlay_text(
                    ADDRESS_TEXT_OVERLAY_INDEX,
                    Arc::clone(&self.address.value),
                    text_origin,
                )
                .map_err(|error| DemoError(format!("address text update failed: {error}")))?;
            let status = Arc::from(self.address.error.map_or("", AddressEntryError::message));
            let status_changed = self
                .scene
                .update_viewport_overlay_text(
                    ADDRESS_STATUS_OVERLAY_INDEX,
                    status,
                    Point::new(address_bounds.origin.x + ADDRESS_TEXT_LEFT_INSET, 0.0),
                )
                .map_err(|error| DemoError(format!("address status update failed: {error}")))?;
            let feedback_changed = self.update_chrome_feedback();
            Ok(value_changed || status_changed || feedback_changed)
        }

        fn clear_page_pointer_state(&mut self, font: &dyn TextMeasurer) -> Result<bool, DemoError> {
            self.links.pointer_left();
            self.element_clicks.pointer_left();
            self.images.pointer_left();
            self.text.pointer_left();
            self.text_input_pointer_gesture = None;
            self.recent_primary_click = None;
            self.primary_click_candidate = None;
            self.hover_position = None;
            self.hover_target = None;
            self.active_target = None;
            let style_changed = self.apply_pending_interaction_restyle(font)?;
            let overlay_changed = self.update_selection_overlay();
            Ok(style_changed || overlay_changed)
        }

        fn chrome_pointer_down(
            &mut self,
            button: PointerButton,
            position: Point,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            self.chrome_pointer_over = true;
            let control = self
                .chrome_control_at(position)
                .filter(|control| self.chrome_control_enabled(*control));
            self.chrome_hover = control;
            if button == PointerButton::Primary {
                self.chrome_pressed_pointer =
                    control.filter(|control| *control != ChromeControl::Address);
            }
            let address_was_focused = self.chrome_focus == Some(ChromeControl::Address);
            let page_focus_before = self.focus_target();
            let mut redraw = self.clear_page_pointer_state(font)?;
            if button == PointerButton::Primary {
                self.keyboard.set_focused_target(&self.scene, None);
                self.links.set_focused_link(&self.scene, None);
                self.chrome_focus = control;
                self.chrome_pressed_space = None;
                if control == Some(ChromeControl::Address) {
                    self.address.select_all();
                }
                if address_was_focused || control == Some(ChromeControl::Address) {
                    redraw |= self.refresh_address_chrome(font)?;
                }
            }
            if self.focus_target() != page_focus_before {
                redraw |= self.apply_pending_interaction_restyle(font)?;
                redraw |= self.update_selection_overlay();
            }
            self.normalize_chrome_interaction_state();
            redraw |= self.update_chrome_feedback();
            Ok(redraw)
        }

        fn chrome_pointer_up(
            &mut self,
            button: PointerButton,
            position: Point,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            self.chrome_pointer_over = true;
            let control = self
                .chrome_control_at(position)
                .filter(|control| self.chrome_control_enabled(*control));
            let pressed = if button == PointerButton::Primary {
                self.chrome_pressed_pointer.take()
            } else {
                self.chrome_pressed_pointer
            };
            let mut redraw = self.clear_page_pointer_state(font)?;
            if button == PointerButton::Primary && pressed == control {
                if let Some(control) = pressed.filter(|control| *control != ChromeControl::Address)
                {
                    redraw |= self.activate_chrome_control(control, font)?;
                }
            }
            self.chrome_hover = control;
            self.normalize_chrome_interaction_state();
            redraw |= self.update_chrome_feedback();
            Ok(redraw)
        }

        fn activate_chrome_control(
            &mut self,
            control: ChromeControl,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            let changed = match control {
                ChromeControl::Back => self.go_back(font)?,
                ChromeControl::Forward => self.go_forward(font)?,
                ChromeControl::Reload => self.reload(font)?,
                ChromeControl::ZoomOut => self.apply_page_zoom(
                    Some(1.0 / self.page_zoom_policy.keyboard_step()),
                    None,
                    font,
                )?,
                ChromeControl::ZoomReset => self.reset_page_zoom(font)?,
                ChromeControl::ZoomIn => {
                    self.apply_page_zoom(Some(self.page_zoom_policy.keyboard_step()), None, font)?
                }
                ChromeControl::Address => self.submit_address(font)?,
            };
            self.normalize_chrome_interaction_state();
            let feedback_changed = self.update_chrome_feedback();
            Ok(changed || feedback_changed)
        }

        fn submit_address(&mut self, font: &dyn TextMeasurer) -> Result<bool, DemoError> {
            let location = match self.navigation.resolve(&self.address.value) {
                Ok(location) => location,
                Err(error) => {
                    self.address.error = Some(AddressEntryError::from_navigation(error));
                    return self.refresh_address_chrome(font);
                }
            };
            let previous_page = self.navigation.location().page;
            let navigated = self.navigation.navigate(location);
            self.address.sync_location(self.navigation.location());
            self.chrome_focus = None;
            self.chrome_pressed_space = None;
            let mut changed = if navigated {
                self.apply_location(previous_page, font)?
            } else {
                false
            };
            changed |= self.refresh_address_chrome(font)?;
            Ok(changed)
        }

        fn scene_has_element_hit_in_document(
            &self,
            target: acro_foundation::NodeId,
            document: &Document,
        ) -> bool {
            self.scene.hit_test_items().iter().any(|item| {
                let node = match *item {
                    HitTestItem::Box { node, .. } => Some(node),
                    HitTestItem::Text { region_index, .. } => self
                        .scene
                        .text_hit_regions()
                        .get(region_index)
                        .map(|region| region.node),
                    HitTestItem::Image { region_index, .. } => self
                        .scene
                        .image_hit_regions()
                        .get(region_index)
                        .map(|region| region.node),
                };
                node.and_then(|node| self.element_ancestor_from_document(document, node))
                    == Some(target)
            })
        }

        fn scene_has_element_hit(&self, target: acro_foundation::NodeId) -> bool {
            let Some((_, document)) = self.retained_document.as_ref() else {
                return false;
            };
            self.scene_has_element_hit_in_document(target, document)
        }

        fn fixture_element_click_task(
            &self,
            target: acro_foundation::NodeId,
        ) -> Option<BrowserTaskEvent> {
            if self.navigation.location().page != FixturePage::Index
                || self.rendered_page != Some(FixturePage::Index)
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
            {
                return None;
            }
            let (_, document) = self.retained_document.as_ref()?;
            matches!(document.node(target)?.kind(), NodeKind::Element(_))
                .then_some(target)
                .filter(|target| !document.is_within_disabled_supported_form_control(*target))
                .map(|target| BrowserTaskEvent::Click { target })
        }

        fn fixture_pointer_target_and_position(
            &self,
            position: Point,
        ) -> Option<(acro_foundation::NodeId, Point)> {
            if self.navigation.location().page != FixturePage::Index
                || self.rendered_page != Some(FixturePage::Index)
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
            {
                return None;
            }
            let client_position = self.content_pointer_position(self.metrics?, position)?;
            let target = self.element_hover_target(position)?;
            let (_, document) = self.retained_document.as_ref()?;
            matches!(document.node(target)?.kind(), NodeKind::Element(_))
                .then_some(target)
                .filter(|target| !document.is_within_disabled_supported_form_control(*target))
                .map(|target| (target, client_position))
        }

        fn fixture_pointer_task(&self, position: Point, is_down: bool) -> Option<BrowserTaskEvent> {
            let (target, client_position) = self.fixture_pointer_target_and_position(position)?;
            Some(if is_down {
                BrowserTaskEvent::PointerDown {
                    target,
                    client_position,
                }
            } else {
                BrowserTaskEvent::PointerUp {
                    target,
                    client_position,
                }
            })
        }

        fn fixture_pointer_move_task(
            &self,
            position: Point,
            primary_button_pressed: bool,
        ) -> Option<BrowserTaskEvent> {
            let (target, client_position) = self.fixture_pointer_target_and_position(position)?;
            Some(BrowserTaskEvent::PointerMove {
                target,
                client_position,
                primary_button_pressed,
            })
        }

        fn fixture_label_element(&self, label: acro_foundation::NodeId) -> bool {
            if self.navigation.location().page != FixturePage::Index
                || self.rendered_page != Some(FixturePage::Index)
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
            {
                return false;
            }
            self.retained_document
                .as_ref()
                .and_then(|(_, document)| document.node(label))
                .is_some_and(|node| {
                    matches!(
                        node.kind(),
                        NodeKind::Element(element)
                            if element.tag_name.eq_ignore_ascii_case("label")
                    )
                })
        }

        fn fixture_label_control(
            &self,
            label: acro_foundation::NodeId,
        ) -> Option<acro_foundation::NodeId> {
            if !self.fixture_label_element(label) {
                return None;
            }
            let (_, document) = self.retained_document.as_ref()?;
            let control = document.explicit_supported_label_control(label)?;
            if document.is_within_disabled_supported_form_control(control)
                || !self.scene_has_element_hit_in_document(control, document)
            {
                return None;
            }
            self.focusable_control_kind(control)?;
            Some(control)
        }

        fn label_click_default_is_current(
            &self,
            generation: NavigationGeneration,
            label: acro_foundation::NodeId,
            focused_before: Option<acro_foundation::NodeId>,
        ) -> bool {
            self.document_generation() == Some(generation)
                && self.chrome_focus.is_none()
                && self.focus_target() == focused_before
                && self.fixture_label_element(label)
        }

        fn apply_label_click_default(
            &mut self,
            generation: NavigationGeneration,
            label: acro_foundation::NodeId,
            focused_before: Option<acro_foundation::NodeId>,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            if !self.label_click_default_is_current(generation, label, focused_before) {
                return Ok(false);
            }
            let Some(control) = self.fixture_label_control(label) else {
                return Ok(false);
            };
            let focus_changed = self.keyboard.set_focused_target(&self.scene, Some(control));
            self.links.set_focused_link(&self.scene, None);
            if self
                .text_input_pointer_gesture
                .is_some_and(|gesture| self.focus_target() != Some(gesture.target))
            {
                self.text_input_pointer_gesture = None;
            }
            let style_changed = if focus_changed {
                self.apply_pending_interaction_restyle(font)?
            } else {
                false
            };
            let overlay_changed = self.update_selection_overlay();
            Ok(focus_changed || style_changed || overlay_changed)
        }

        fn fixture_keyboard_activation_task(
            &self,
            target: acro_foundation::NodeId,
            key: KeyboardActivationKey,
        ) -> Option<BrowserTaskEvent> {
            if self.navigation.location().page != FixturePage::Index
                || self.rendered_page != Some(FixturePage::Index)
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
                || !matches!(
                    (self.focusable_control_kind(target), key),
                    (Some(PageFocusKind::Button), KeyboardActivationKey::Enter)
                        | (
                            Some(
                                PageFocusKind::Button
                                    | PageFocusKind::Checkbox
                                    | PageFocusKind::Radio
                            ),
                            KeyboardActivationKey::Space
                        )
                )
            {
                return None;
            }
            let (_, document) = self.retained_document.as_ref()?;
            matches!(document.node(target)?.kind(), NodeKind::Element(_))
                .then_some(BrowserTaskEvent::KeyboardActivate { target, key })
        }

        fn fixture_keydown_task(
            &self,
            target: acro_foundation::NodeId,
            key: KeyboardKey,
            shift: bool,
        ) -> Option<BrowserTaskEvent> {
            let current_page = self.navigation.location().page;
            if self.chrome_focus.is_some()
                || self.rendered_page != Some(current_page)
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
            {
                return None;
            }
            self.page_focus_kind_for_target(target)?;
            Some(BrowserTaskEvent::KeyDown {
                target,
                key: browser_key(key)?,
                shift,
            })
        }

        fn fixture_keyup_task(
            &self,
            target: acro_foundation::NodeId,
            key: KeyboardKey,
            shift: bool,
        ) -> Option<BrowserTaskEvent> {
            if self.chrome_focus.is_some()
                || self.navigation.location().page != FixturePage::Index
                || self.rendered_page != Some(FixturePage::Index)
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
            {
                return None;
            }
            self.page_focus_kind_for_target(target)?;
            Some(BrowserTaskEvent::KeyUp {
                target,
                key: browser_key(key)?,
                shift,
            })
        }

        fn element_click_target(&self, position: Point) -> Option<acro_foundation::NodeId> {
            let page_position = self.content_pointer_position(self.metrics?, position)?;
            if self.navigation.location().page != FixturePage::Index
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
                || self
                    .scene
                    .hit_test_link_region(page_position, self.scroll_offset)
                    .is_some()
            {
                return None;
            }
            self.element_hover_target(position)
                .filter(|target| !self.fixture_form_control_is_disabled(*target))
        }

        fn label_at_page_position(&self, page_position: Point) -> Option<acro_foundation::NodeId> {
            let (_, document) = self.retained_document.as_ref()?;
            let hit = self
                .scene
                .hit_test_topmost(page_position, self.scroll_offset)?;
            let node = match hit {
                SceneHit::Box(node) | SceneHit::Text(node) | SceneHit::Image(node) => node,
            };
            let element = self.element_ancestor_from_document(document, node)?;
            self.fixture_label_element(element).then_some(element)
        }

        fn fixture_form_control_is_disabled(&self, target: acro_foundation::NodeId) -> bool {
            if self.navigation.location().page != FixturePage::Index
                || self.document_generation != self.retained_document.as_ref().map(|(g, _)| *g)
            {
                return false;
            }
            self.retained_document
                .as_ref()
                .is_some_and(|(_, document)| {
                    document.is_within_disabled_supported_form_control(target)
                })
        }

        fn fixture_active_target(&self) -> Option<acro_foundation::NodeId> {
            self.hover_target
                .filter(|target| !self.fixture_form_control_is_disabled(*target))
        }

        fn element_ancestor_from_document(
            &self,
            document: &Document,
            mut node_id: acro_foundation::NodeId,
        ) -> Option<acro_foundation::NodeId> {
            loop {
                let node = document.node(node_id)?;
                if matches!(node.kind(), NodeKind::Element(_)) {
                    return Some(node_id);
                }
                node_id = node.parent()?;
            }
        }

        fn has_pending_interaction_gesture(&self) -> bool {
            self.links.has_pending_gesture()
                || self.element_clicks.has_pending_gesture()
                || self.text.has_pending_gesture()
                || self.images.has_pending_gesture()
                || self.text_input_pointer_gesture.is_some()
        }

        fn apply_pending_interaction_restyle(
            &mut self,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            self.apply_pending_interaction_restyle_with_press(font, false)
        }

        fn apply_pending_interaction_restyle_preserving_press(
            &mut self,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            self.apply_pending_interaction_restyle_with_press(font, true)
        }

        fn apply_pending_interaction_restyle_with_press(
            &mut self,
            font: &dyn TextMeasurer,
            preserve_pressed_gesture: bool,
        ) -> Result<bool, DemoError> {
            let focus_target = self.focus_target();
            let active_style_target = self.active_style_target();
            let target_target = self.current_target_target();
            if (self.hover_target == self.rendered_hover_target
                && focus_target == self.rendered_focus_target
                && active_style_target == self.rendered_active_target
                && target_target == self.rendered_target_target)
                || (!preserve_pressed_gesture && self.has_pending_interaction_gesture())
            {
                return Ok(false);
            }
            let Some(metrics) = self.metrics else {
                return Ok(false);
            };
            let Some((generation, document)) = self.retained_document.as_ref() else {
                return Ok(false);
            };
            let Some(current_styles) = self.styles.as_ref() else {
                return Ok(false);
            };
            let generation = *generation;
            if self.document_generation != Some(generation)
                || self.rendered_page != Some(self.navigation.location().page)
            {
                return Ok(false);
            }
            let viewport = metrics.logical_viewport();
            let layout_viewport = self.layout_viewport(viewport);
            let images = fixture_image_resources()?;
            let output = render_document_with_linked_stylesheets_and_images_with_interaction_state_if_styles_changed(
                document,
                &[],
                layout_viewport,
                font,
                &images,
                acro_style::StyleInteractionState {
                    hover_target: self.hover_target,
                    focus_target,
                    active_target: active_style_target,
                    target_target,
                },
                current_styles,
            )
            .map_err(|error| DemoError(format!("interaction restyle failed: {error:?}")))?;
            let Some(output) = output else {
                self.rendered_hover_target = self.hover_target;
                self.rendered_focus_target = focus_target;
                self.rendered_active_target = active_style_target;
                self.rendered_target_target = target_target;
                return Ok(false);
            };
            self.install_render_output(
                output,
                viewport,
                generation,
                RenderInstallOptions {
                    preserve_interactions: true,
                    preserve_pressed_gesture,
                    ..RenderInstallOptions::default()
                },
            );
            self.update_scrollbar_overlays(font);
            let current_focus_target = self.focus_target();
            self.rendered_focus_target = focus_target;
            self.rendered_target_target = target_target;
            if current_focus_target != focus_target {
                self.apply_pending_interaction_restyle(font)?;
            }
            Ok(true)
        }

        fn navigate_request(
            &mut self,
            request: NavigationRequest,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            if request.scene_generation != self.scene.generation() {
                return Ok(false);
            }
            let Ok(location) = self.navigation.resolve(&request.href) else {
                return Ok(false);
            };
            let old_page = self.navigation.location().page;
            if !self.navigation.navigate(location) {
                return Ok(false);
            }
            self.apply_location(old_page, font)
        }

        fn current_link_default_request(
            &self,
            generation: NavigationGeneration,
            request: &NavigationRequest,
        ) -> Option<NavigationRequest> {
            let current_page = self.navigation.location().page;
            if self.document_generation() != Some(generation)
                || self.rendered_page != Some(current_page)
                || self.focus_target() != Some(request.source_node)
                || self.links.focused_link() != Some(request.source_node)
                || !self.scene.link_hit_regions().iter().any(|region| {
                    region.target_node == request.source_node
                        && region.target.as_ref() == request.href.as_ref()
                })
            {
                return None;
            }
            Some(NavigationRequest {
                href: Arc::clone(&request.href),
                source_node: request.source_node,
                scene_generation: self.scene.generation(),
            })
        }

        fn fixture_script_task(&self, request: &NavigationRequest) -> Option<BrowserTaskEvent> {
            if request.scene_generation != self.scene.generation()
                || self.navigation.location().page != FixturePage::Index
            {
                return None;
            }
            let location = self.navigation.resolve(&request.href).ok()?;
            (location.page == self.navigation.location().page).then_some(BrowserTaskEvent::Click {
                target: request.source_node,
            })
        }

        fn go_back(&mut self, font: &dyn TextMeasurer) -> Result<bool, DemoError> {
            let previous_page = self.navigation.location().page;
            if !self.navigation.back() {
                return Ok(false);
            }
            self.apply_location(previous_page, font)
        }

        fn go_forward(&mut self, font: &dyn TextMeasurer) -> Result<bool, DemoError> {
            let previous_page = self.navigation.location().page;
            if !self.navigation.forward() {
                return Ok(false);
            }
            self.apply_location(previous_page, font)
        }

        fn reload(&mut self, font: &dyn TextMeasurer) -> Result<bool, DemoError> {
            self.navigation.reload();
            self.recent_primary_click = None;
            self.primary_click_candidate = None;
            self.address.sync_location(self.navigation.location());
            self.document_generation = Some(self.navigation.generation());
            let viewport = self
                .metrics
                .ok_or_else(|| DemoError("window metrics are not available".into()))?
                .logical_viewport();
            self.rebuild_scene(viewport, font, true)?;
            Ok(true)
        }

        fn apply_location(
            &mut self,
            previous_page: FixturePage,
            font: &dyn TextMeasurer,
        ) -> Result<bool, DemoError> {
            self.cancel_scrollbar_pointer_capture();
            self.recent_primary_click = None;
            self.primary_click_candidate = None;
            self.address.sync_location(self.navigation.location());
            let current = self.navigation.location();
            if self.rendered_page != Some(current.page) || previous_page != current.page {
                let viewport = self
                    .metrics
                    .ok_or_else(|| DemoError("window metrics are not available".into()))?
                    .logical_viewport();
                self.rebuild_scene(viewport, font, true)?;
                Ok(true)
            } else {
                self.apply_fragment_location(font)
            }
        }

        fn apply_fragment_location(&mut self, font: &dyn TextMeasurer) -> Result<bool, DemoError> {
            let Some(metrics) = self.metrics else {
                return Ok(false);
            };
            self.address.sync_location(self.navigation.location());
            let previous = self.scroll_offset.y;
            self.set_fragment_scroll_offset(
                self.content_page_viewport_height(metrics.logical_viewport().height),
            );
            let mut style_changed = if let Some(position) = self.hover_position {
                self.update_hover_at(position, font)?
            } else {
                false
            };
            style_changed |= self.apply_pending_interaction_restyle(font)?;
            self.set_fragment_scroll_offset(
                self.content_page_viewport_height(metrics.logical_viewport().height),
            );
            self.links
                .refresh_hover(&self.scene, self.content_viewport(metrics));
            let overlay_changed = self.update_selection_overlay();
            let address_changed = self.refresh_address_chrome(font)?;
            self.normalize_chrome_interaction_state();
            let feedback_changed = self.update_chrome_feedback();
            Ok(self.scroll_offset.y != previous
                || style_changed
                || overlay_changed
                || address_changed
                || feedback_changed)
        }

        fn current_target_target(&self) -> Option<acro_foundation::NodeId> {
            let (generation, document) = self.retained_document.as_ref()?;
            if Some(*generation) != self.document_generation
                || self.rendered_page != Some(self.navigation.location().page)
            {
                return None;
            }
            target_for_location(document, self.navigation.location())
        }

        fn set_fragment_scroll_offset(&mut self, viewport_height: f32) {
            self.scroll_offset.y = self
                .navigation
                .location()
                .fragment
                .as_deref()
                .and_then(|fragment| self.anchor_offsets.get(fragment).copied())
                .map_or(0.0, |top| {
                    bounded_scroll_offset(0.0, top, self.content_height, viewport_height)
                });
        }

        fn apply_snapshot(
            &mut self,
            snapshot: DocumentSnapshot,
            font: &dyn TextMeasurer,
        ) -> Result<SnapshotApplyOutcome, DemoError> {
            let Some(generation) = self.document_generation else {
                return Ok(SnapshotApplyOutcome::StaleGeneration);
            };
            if snapshot.generation() != generation {
                return Ok(SnapshotApplyOutcome::StaleGeneration);
            }
            if self
                .rendered_document_revision
                .is_some_and(|(rendered_generation, revision)| {
                    rendered_generation == generation && snapshot.revision() <= revision
                })
            {
                return Ok(SnapshotApplyOutcome::StaleRevision);
            }
            let Some(metrics) = self.metrics else {
                return Err(DemoError("window metrics are not available".into()));
            };
            let viewport = metrics.logical_viewport();
            let layout_viewport = self.layout_viewport(viewport);
            let revision = snapshot.revision();
            let document = snapshot.into_document();
            if document.mutation_revision() != revision {
                return Err(DemoError(
                    "snapshot revision does not match its document".into(),
                ));
            }
            let text_state_unchanged = self
                .retained_document
                .as_ref()
                .filter(|(previous_generation, _)| *previous_generation == generation)
                .is_some_and(|(_, previous_document)| {
                    self.text.selection().is_none_or(|selection| {
                        text_node_data_unchanged(
                            previous_document,
                            &document,
                            selection.anchor.node,
                        ) && text_node_data_unchanged(
                            previous_document,
                            &document,
                            selection.focus.node,
                        )
                    }) && self.text.focused_position().is_none_or(|position| {
                        text_node_data_unchanged(previous_document, &document, position.node)
                    })
                });
            if !text_state_unchanged {
                self.text.cancel();
            }
            let images = fixture_image_resources()?;
            let target_target = target_for_location(&document, self.navigation.location());
            let focus_target = self.focus_target();
            self.active_target = None;
            let output = render_document_with_linked_stylesheets_and_images_with_interaction_state(
                document,
                &[],
                layout_viewport,
                font,
                &images,
                acro_style::StyleInteractionState {
                    hover_target: self.hover_target,
                    focus_target,
                    target_target,
                    ..acro_style::StyleInteractionState::default()
                },
            )
            .map_err(|error| DemoError(format!("render snapshot failed: {error:?}")))?;
            let preserve_pressed_gesture = self.text_input_pointer_gesture.is_some();
            self.install_render_output(
                output,
                viewport,
                generation,
                RenderInstallOptions {
                    preserve_interactions: true,
                    preserve_pressed_gesture,
                    ..RenderInstallOptions::default()
                },
            );
            self.update_scrollbar_overlays(font);
            let current_focus_target = self.focus_target();
            self.rendered_focus_target = focus_target;
            self.rendered_target_target = target_target;
            if self.navigation.location().fragment.is_some() {
                self.set_fragment_scroll_offset(self.content_page_viewport_height(viewport.height));
            }
            self.update_selection_overlay();
            if current_focus_target != focus_target {
                self.apply_pending_interaction_restyle(font)?;
            }
            Ok(SnapshotApplyOutcome::Applied)
        }

        fn rebuild_scene(
            &mut self,
            viewport: Size,
            font: &dyn TextMeasurer,
            seek_fragment: bool,
        ) -> Result<(), DemoError> {
            self.rebuild_scene_with_options(viewport, font, seek_fragment, false)
        }

        fn rebuild_scene_with_options(
            &mut self,
            viewport: Size,
            font: &dyn TextMeasurer,
            seek_fragment: bool,
            preserve_interactions: bool,
        ) -> Result<(), DemoError> {
            self.cancel_scrollbar_pointer_capture();
            let layout_viewport = self.layout_viewport(viewport);
            let page = self.navigation.location().page;
            // Fragment navigation changes history generation without replacing this document.
            let generation = match self.document_generation {
                Some(generation)
                    if self
                        .rendered_page
                        .is_none_or(|rendered_page| rendered_page == page) =>
                {
                    generation
                }
                _ => {
                    let generation = self.navigation.generation();
                    self.document_generation = Some(generation);
                    generation
                }
            };
            let cached_document =
                self.retained_document
                    .take()
                    .and_then(|(document_generation, document)| {
                        (document_generation == generation).then_some(document)
                    });
            let images = fixture_image_resources()?;
            let (output, target_target) = if let Some(document) = cached_document {
                let target_target = target_for_location(&document, self.navigation.location());
                let output =
                    render_document_with_linked_stylesheets_and_images_with_interaction_state(
                        document,
                        &[],
                        layout_viewport,
                        font,
                        &images,
                        acro_style::StyleInteractionState {
                            target_target,
                            ..acro_style::StyleInteractionState::default()
                        },
                    )
                    .map_err(|error| DemoError(format!("render snapshot failed: {error:?}")))?;
                (output, target_target)
            } else {
                render_fixture_html_with_target(
                    self.navigation.location().page.source(),
                    layout_viewport,
                    font,
                    &images,
                    self.navigation.location().fragment.as_deref(),
                )
                .map_err(|error| DemoError(format!("render fixture failed: {error:?}")))?
            };
            self.install_render_output(
                output,
                viewport,
                generation,
                RenderInstallOptions {
                    seek_fragment,
                    preserve_interactions,
                    ..RenderInstallOptions::default()
                },
            );
            self.update_scrollbar_overlays(font);
            self.rendered_target_target = target_target;
            self.refresh_address_chrome(font)?;
            Ok(())
        }

        fn install_render_output(
            &mut self,
            mut output: RenderOutput,
            viewport: Size,
            generation: NavigationGeneration,
            options: RenderInstallOptions,
        ) {
            let RenderInstallOptions {
                seek_fragment,
                preserve_interactions,
                preserve_pressed_gesture,
            } = options;
            self.textarea_scroll_range_cache = None;
            if self.block_scroll_projection_generation != Some(generation) {
                self.block_scroll_projection.clear();
                self.block_scroll_projection_generation = Some(generation);
            }
            self.textarea_scroll_projection
                .retain(|target, (projection_generation, _)| {
                    *projection_generation == generation
                        && matches!(
                            output.document.node(*target).map(|node| node.kind()),
                            Some(NodeKind::Element(element))
                                if element.tag_name.eq_ignore_ascii_case("textarea")
                        )
                });
            if self.recent_primary_click.is_some_and(|click| {
                click.generation != generation
                    || !matches!(
                        output.document.node(click.target).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    )
            }) {
                self.recent_primary_click = None;
            }
            let revision = output.document.mutation_revision();
            let keyboard_focus_target = self.keyboard.focused_target();
            self.content_width = output.layout.content_size.width;
            self.content_height = output.layout.content_size.height;
            self.anchor_offsets = collect_anchor_offsets(&output);
            self.pipeline_metrics = output.metrics;
            let select_face = (self.navigation.location().page == FixturePage::Index)
                .then(|| single_select_face_for_output(&output))
                .flatten()
                .and_then(|face| {
                    self.viewport_document_rect(face.document_rect, viewport)
                        .map(|rect| (face, rect))
                });
            self.single_select_face = select_face.as_ref().map(|(face, _)| face.clone());
            let mut chrome = fixture_chrome_commands(viewport.width, &self.address, self.page_zoom);
            if let Some((face, rect)) = select_face.as_ref() {
                chrome.extend(single_select_face_text_commands(
                    &face.label,
                    &face.arrow,
                    &face.empty_text,
                    *rect,
                    self.page_zoom_policy.clamp(self.page_zoom),
                    viewport,
                ));
            }
            output
                .display_list
                .append_viewport_overlay(&chrome)
                .expect("fixture chrome uses bounded supported viewport commands");
            self.scene.replace(&output.display_list);
            self.restore_block_scroll_projection();
            if preserve_interactions {
                self.keyboard.scene_restyled_preserving_focus(
                    &self.scene,
                    keyboard_focus_target.is_none_or(|target| {
                        is_fixture_keyboard_control(&output.document, target)
                            && self.scene_has_element_hit_in_document(target, &output.document)
                    }),
                );
                if preserve_pressed_gesture {
                    self.links.scene_restyled_preserving_press(&self.scene);
                    let click_target = self.element_clicks.pressed_target();
                    self.element_clicks.scene_restyled_preserving_press(
                        &self.scene,
                        click_target.is_some_and(|target| self.scene_has_element_hit(target)),
                    );
                    self.images.scene_restyled_preserving_press(&self.scene);
                    self.text.scene_restyled_preserving_press(&self.scene);
                } else {
                    self.links.scene_restyled(&self.scene);
                    self.element_clicks.scene_restyled(&self.scene);
                    self.images.scene_restyled(&self.scene);
                    self.text.scene_restyled(&self.scene);
                }
                if self.text_input_pointer_gesture.is_some_and(|gesture| {
                    generation != gesture.generation
                        || self.keyboard.focused_target() != Some(gesture.target)
                        || output
                            .document
                            .text_input_caret_offset(gesture.target)
                            .is_none()
                        || !self.scene_has_element_hit_in_document(gesture.target, &output.document)
                }) {
                    self.text_input_pointer_gesture = None;
                }
                if self.recent_primary_click.is_some_and(|click| {
                    click.generation != generation
                        || !self.scene_has_element_hit_in_document(click.target, &output.document)
                }) {
                    self.recent_primary_click = None;
                }
                self.rendered_hover_target = self.hover_target;
                self.rendered_active_target = self.active_style_target();
            } else {
                self.links.pointer_left();
                self.keyboard.scene_changed(&self.scene);
                self.hover_target = None;
                self.rendered_hover_target = None;
                self.rendered_focus_target = None;
                self.active_target = None;
                self.rendered_active_target = None;
                self.rendered_target_target = None;
                self.hover_position = None;
                self.images.scene_changed(&self.scene);
                self.element_clicks.scene_changed(&self.scene);
                self.text.scene_changed(&self.scene);
                self.text_input_pointer_gesture = None;
                self.recent_primary_click = None;
                self.primary_click_candidate = None;
            }
            self.rendered_page = Some(self.navigation.location().page);
            self.rendered_document_revision = Some((generation, revision));
            self.retained_document = Some((generation, output.document));
            self.styles = Some(output.styles);
            self.pipeline_rebuild_count += 1;
            eprintln!(
                "interactive demo: route={} rebuild={} parse_ns={} style_ns={} layout_ns={} paint_ns={} nodes={} text_fragments={} image_fragments={}",
                self.navigation.location().page.route(),
                self.pipeline_rebuild_count,
                self.pipeline_metrics.parse_ns,
                self.pipeline_metrics.style_ns,
                self.pipeline_metrics.layout_ns,
                self.pipeline_metrics.paint_ns,
                self.pipeline_metrics.dom_nodes,
                self.pipeline_metrics.text_fragments,
                self.pipeline_metrics.image_fragments,
            );
            self.scroll_offset.x = bounded_scroll_offset(
                self.scroll_offset.x,
                0.0,
                self.content_width,
                self.content_page_viewport_width(viewport.width),
            );
            if seek_fragment {
                self.set_fragment_scroll_offset(self.content_page_viewport_height(viewport.height));
            } else {
                self.scroll_offset.y = bounded_scroll_offset(
                    self.scroll_offset.y,
                    0.0,
                    self.content_height,
                    self.content_page_viewport_height(viewport.height),
                );
            }
            self.normalize_chrome_interaction_state();
            self.links
                .refresh_hover(&self.scene, self.content_viewport_for_size(viewport));
            self.update_selection_overlay();
            self.update_chrome_feedback();
            self.refresh_single_select_face_overlay(viewport);
        }

        fn worker_document(&self) -> Option<Document> {
            let generation = self.document_generation?;
            if self.rendered_page != Some(self.navigation.location().page) {
                return None;
            }
            self.retained_document
                .as_ref()
                .filter(|(document_generation, _)| *document_generation == generation)
                .map(|(_, document)| document.clone())
        }

        fn document_generation(&self) -> Option<NavigationGeneration> {
            self.document_generation
        }

        fn content_viewport(&self, metrics: SurfaceMetrics) -> ContentViewport {
            self.content_viewport_for_size(metrics.logical_viewport())
        }

        fn content_viewport_for_size(&self, viewport: Size) -> ContentViewport {
            ContentViewport::new_with_page_scale(
                Rect::new(
                    0.0,
                    CHROME_HEIGHT,
                    viewport.width,
                    content_viewport_height(viewport.height),
                ),
                self.scroll_offset,
                self.page_zoom_policy.clamp(self.page_zoom),
            )
        }

        fn content_pointer_position(
            &self,
            metrics: SurfaceMetrics,
            position: Point,
        ) -> Option<Point> {
            let content = self.content_viewport(metrics).content_rect;
            let page_scale = self.page_zoom_policy.clamp(self.page_zoom);
            content.contains(position).then_some(Point::new(
                (position.x - content.origin.x) / page_scale,
                (position.y - content.origin.y) / page_scale,
            ))
        }

        fn update_selection_overlay(&mut self) -> bool {
            let image_selection_active = self.images.selection().is_some();
            let selection_rects = if image_selection_active {
                self.images.selection_rects()
            } else {
                self.text.selection_rects()
            };
            let selection_active = image_selection_active || !selection_rects.is_empty();
            let focus_outline = self.focused_control_outline();
            if selection_active || focus_outline.is_some() {
                let focus_target = self
                    .keyboard
                    .focused_target()
                    .and_then(|target| self.scene.clip_context_id_for_node(target))
                    .unwrap_or(acro_paint::NO_CLIP_CONTEXT_ID);
                let focus_overlays =
                    focus_outline
                        .into_iter()
                        .flatten()
                        .map(move |rect| OverlayRect {
                            rect,
                            clip_context_id: focus_target,
                        });
                if image_selection_active {
                    let image_clip = self
                        .images
                        .selected_image(&self.scene)
                        .map_or(acro_paint::NO_CLIP_CONTEXT_ID, |selection| {
                            selection.clip_context_id
                        });
                    return self.scene.set_selection_overlays(
                        self.images
                            .selection_rects()
                            .iter()
                            .copied()
                            .map(move |rect| OverlayRect {
                                rect,
                                clip_context_id: image_clip,
                            })
                            .chain(focus_overlays),
                    );
                }
                return self
                    .scene
                    .set_selection_overlays(self.text.selection_overlays().chain(focus_overlays));
            }
            let link_outline = self
                .links
                .focused_link_outline(&self.scene)
                .map(|outline| (self.links.focused_link(), outline))
                .or_else(|| {
                    self.links
                        .hovered_link_outline(&self.scene)
                        .map(|outline| (self.links.hovered_link(), outline))
                });
            let clip_context_id = link_outline
                .and_then(|(target, _)| target)
                .and_then(|target| self.scene.clip_context_id_for_node(target))
                .unwrap_or(acro_paint::NO_CLIP_CONTEXT_ID);
            self.scene.set_selection_overlays(
                link_outline
                    .into_iter()
                    .flat_map(|(_, outline)| outline)
                    .map(move |rect| OverlayRect {
                        rect,
                        clip_context_id,
                    }),
            )
        }

        fn focused_control_outline(&self) -> Option<[Rect; 4]> {
            let target = self.keyboard.focused_target()?;
            if self.rendered_focus_target != Some(target) {
                return None;
            }
            if let Some(outline) = self.keyboard.focused_target_outline(&self.scene) {
                return Some(outline);
            }

            let (generation, document) = self.retained_document.as_ref()?;
            if self.document_generation != Some(*generation) {
                return None;
            }
            let mut bounds = None;
            for item in self.scene.hit_test_items() {
                let geometry = match *item {
                    HitTestItem::Box {
                        node,
                        rect,
                        clip_rect,
                        ..
                    } => Some((node, rect, clip_rect)),
                    HitTestItem::Text { region_index, .. } => self
                        .scene
                        .text_hit_regions()
                        .get(region_index)
                        .map(|region| (region.node, region.rect, region.clip_rect)),
                    HitTestItem::Image { region_index, .. } => self
                        .scene
                        .image_hit_regions()
                        .get(region_index)
                        .map(|region| (region.node, region.rect, region.clip_rect)),
                };
                if let Some((_, rect, clip_rect)) =
                    geometry.filter(|(node, _, _)| node_is_within(document, *node, target))
                {
                    extend_visible_bounds(&mut bounds, rect, clip_rect);
                }
            }
            clipped_outline_rects(bounds?, None)
        }
    }

    fn fixture_image_resources() -> Result<Arc<acro_image::ImageResources>, DemoError> {
        static IMAGES: OnceLock<Result<Arc<acro_image::ImageResources>, String>> = OnceLock::new();
        match IMAGES.get_or_init(|| {
            let mut images = ImageResourcesBuilder::default();
            images
                .push_encoded(
                    "explicit.png",
                    include_bytes!("../../../tests/fixtures/explicit.png"),
                )
                .map_err(|error| error.to_string())?;
            Ok(Arc::new(images.finish()))
        }) {
            Ok(images) => Ok(Arc::clone(images)),
            Err(error) => Err(DemoError(error.clone())),
        }
    }

    fn text_node_data_unchanged(
        previous: &Document,
        next: &Document,
        node_id: acro_foundation::NodeId,
    ) -> bool {
        match (previous.node(node_id), next.node(node_id)) {
            (Some(previous), Some(next)) => match (previous.kind(), next.kind()) {
                (NodeKind::Text(previous), NodeKind::Text(next)) => previous == next,
                _ => false,
            },
            _ => false,
        }
    }

    fn is_fixture_keyboard_control(document: &Document, node_id: acro_foundation::NodeId) -> bool {
        matches!(document.node(node_id).map(|node| node.kind()),
        Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("button")
                || is_button_input_element(element)
                || is_checkbox_element(element)
                || is_radio_element(element)
                || document.select_is_listbox(node_id) == Some(true)
                || document.select_is_display_size_one(node_id) == Some(true)
                || is_text_control_element(element))
            && document.supported_form_control_is_disabled(node_id) != Some(true)
    }

    fn node_is_within(
        document: &Document,
        mut node_id: acro_foundation::NodeId,
        ancestor: acro_foundation::NodeId,
    ) -> bool {
        loop {
            if node_id == ancestor {
                return true;
            }
            let Some(parent) = document.node(node_id).and_then(|node| node.parent()) else {
                return false;
            };
            node_id = parent;
        }
    }

    fn extend_visible_bounds(
        bounds: &mut Option<Rect>,
        rect: Rect,
        clip_rect: Option<acro_geometry::AxisClip>,
    ) {
        let Some(rect) = clip_rect.map_or(Some(rect), |clip| clip.intersect_rect(rect)) else {
            return;
        };
        let right = rect.origin.x + rect.size.width;
        let bottom = rect.origin.y + rect.size.height;
        if !rect.origin.x.is_finite()
            || !rect.origin.y.is_finite()
            || !rect.size.width.is_finite()
            || !rect.size.height.is_finite()
            || rect.size.width <= 0.0
            || rect.size.height <= 0.0
            || !right.is_finite()
            || !bottom.is_finite()
        {
            return;
        }
        *bounds = Some(bounds.map_or(rect, |current| {
            let left = current.origin.x.min(rect.origin.x);
            let top = current.origin.y.min(rect.origin.y);
            let right = (current.origin.x + current.size.width).max(right);
            let bottom = (current.origin.y + current.size.height).max(bottom);
            Rect::new(left, top, right - left, bottom - top)
        }));
    }

    fn is_checkbox_element(element: &ElementData) -> bool {
        element.tag_name.eq_ignore_ascii_case("input")
            && element
                .attributes
                .iter()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
                .is_some_and(|attribute| attribute.value.eq_ignore_ascii_case("checkbox"))
    }

    fn is_button_input_element(element: &ElementData) -> bool {
        element.tag_name.eq_ignore_ascii_case("input")
            && element
                .attributes
                .iter()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
                .is_some_and(|attribute| {
                    attribute.value.eq_ignore_ascii_case("button")
                        || attribute.value.eq_ignore_ascii_case("reset")
                })
    }

    fn is_radio_element(element: &ElementData) -> bool {
        element.tag_name.eq_ignore_ascii_case("input")
            && element
                .attributes
                .iter()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
                .is_some_and(|attribute| attribute.value.eq_ignore_ascii_case("radio"))
    }

    fn page_focus_kind_for_node(
        document: &Document,
        target: acro_foundation::NodeId,
    ) -> Option<PageFocusKind> {
        let NodeKind::Element(element) = document.node(target)?.kind() else {
            return None;
        };
        if element.tag_name.eq_ignore_ascii_case("a")
            && element
                .attributes
                .iter()
                .any(|attribute| attribute.name.eq_ignore_ascii_case("href"))
        {
            return Some(PageFocusKind::Link);
        }
        if element.tag_name.eq_ignore_ascii_case("button") || is_button_input_element(element) {
            return Some(PageFocusKind::Button);
        }
        if is_checkbox_element(element) {
            return Some(PageFocusKind::Checkbox);
        }
        if is_radio_element(element) {
            return Some(PageFocusKind::Radio);
        }
        if document.select_is_listbox(target) == Some(true)
            || document.select_is_display_size_one(target) == Some(true)
        {
            return Some(PageFocusKind::Select);
        }
        is_text_control_element(element).then_some(PageFocusKind::TextInput)
    }

    fn parsed_tabindex(document: &Document, target: acro_foundation::NodeId) -> ParsedTabIndex<'_> {
        let Some(NodeKind::Element(element)) = document.node(target).map(|node| node.kind()) else {
            return ParsedTabIndex::Invalid;
        };
        let Some(value) = element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("tabindex"))
            .map(|attribute| attribute.value.as_ref())
        else {
            return ParsedTabIndex::Invalid;
        };

        let bytes = value.as_bytes();
        let mut position = 0;
        while bytes.get(position).is_some_and(u8::is_ascii_whitespace) {
            position += 1;
        }

        let negative = match bytes.get(position) {
            Some(b'-') => {
                position += 1;
                true
            }
            Some(b'+') => {
                position += 1;
                false
            }
            _ => false,
        };
        let digits_start = position;
        while bytes.get(position).is_some_and(u8::is_ascii_digit) {
            position += 1;
        }
        if position == digits_start {
            return ParsedTabIndex::Invalid;
        }

        let significant_start = (digits_start..position)
            .find(|index| bytes[*index] != b'0')
            .unwrap_or(position);
        if significant_start == position {
            ParsedTabIndex::Zero
        } else if negative {
            ParsedTabIndex::Negative
        } else {
            ParsedTabIndex::Positive(&value[significant_start..position])
        }
    }

    fn page_focus_candidate_is_rendered(
        document: &Document,
        styles: &acro_style::StyleTree,
        target: acro_foundation::NodeId,
    ) -> bool {
        if styles.get(target).visibility != Visibility::Visible {
            return false;
        }
        let mut current = Some(target);
        while let Some(node_id) = current {
            if styles.get(node_id).display == Display::None {
                return false;
            }
            current = document.node(node_id).and_then(|node| node.parent());
        }
        true
    }

    fn tree_ordered_focus_nodes<'a>(
        document: &'a Document,
        styles: &'a acro_style::StyleTree,
    ) -> impl Iterator<Item = (acro_foundation::NodeId, bool)> + 'a {
        let root = document.root();
        std::iter::successors(Some((root, 0usize)), move |(current, hidden_ancestors)| {
            let mut current = *current;
            let mut hidden_ancestors = *hidden_ancestors;
            if let Some(child) = document.node(current)?.first_child() {
                let hidden_ancestors =
                    hidden_ancestors + usize::from(styles.get(current).display == Display::None);
                return Some((child, hidden_ancestors));
            }
            loop {
                let node = document.node(current)?;
                if let Some(next_sibling) = node.next_sibling() {
                    return Some((next_sibling, hidden_ancestors));
                }
                if current == root {
                    return None;
                }
                let parent = node.parent()?;
                hidden_ancestors = hidden_ancestors
                    .saturating_sub(usize::from(styles.get(parent).display == Display::None));
                current = parent;
            }
        })
        .map(|(node, hidden_ancestor_count)| (node, hidden_ancestor_count > 0))
    }

    fn radio_group_name(document: &Document, target: acro_foundation::NodeId) -> Option<&str> {
        let NodeKind::Element(element) = document.node(target)?.kind() else {
            return None;
        };
        if !is_radio_element(element) {
            return None;
        }
        let name = element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("name"))?
            .value
            .as_ref();
        (!name.is_empty()).then_some(name)
    }

    fn radio_group_scope(
        document: &Document,
        target: acro_foundation::NodeId,
        implicit_scope: u32,
    ) -> Option<u32> {
        radio_group_name(document, target)?;
        let NodeKind::Element(element) = document.node(target)?.kind() else {
            return None;
        };
        if element
            .attributes
            .iter()
            .any(|attribute| attribute.name.eq_ignore_ascii_case("form"))
        {
            let (_, form_owner, _) = document.radio_group_key(target)?;
            form_owner.map_or(Some(0), |owner| u32::try_from(owner.index() + 1).ok())
        } else {
            Some(implicit_scope)
        }
    }

    fn radio_candidate_group_key(
        document: &Document,
        candidate: PageFocusCandidate,
    ) -> Option<(u32, &str)> {
        if candidate.kind != PageFocusKind::Radio
            || candidate.radio_group_scope == UNGROUPED_RADIO_SCOPE
        {
            return None;
        }
        Some((
            candidate.radio_group_scope,
            radio_group_name(document, candidate.target)?,
        ))
    }

    #[cfg(test)]
    fn radio_group_key(
        document: &Document,
        target: acro_foundation::NodeId,
    ) -> Option<(
        acro_foundation::NodeId,
        Option<acro_foundation::NodeId>,
        &str,
    )> {
        document.radio_group_key(target)
    }

    #[cfg(test)]
    fn radio_nodes_share_group(
        document: &Document,
        first: acro_foundation::NodeId,
        second: acro_foundation::NodeId,
    ) -> bool {
        radio_group_key(document, first)
            .zip(radio_group_key(document, second))
            .is_some_and(|(first, second)| first == second)
    }

    fn is_text_input_element(element: &ElementData) -> bool {
        element.tag_name.eq_ignore_ascii_case("input")
            && element
                .attributes
                .iter()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
                .is_some_and(|attribute| attribute.value.eq_ignore_ascii_case("text"))
    }

    fn is_text_control_element(element: &ElementData) -> bool {
        is_text_input_element(element) || element.tag_name.eq_ignore_ascii_case("textarea")
    }

    fn element_with_id(document: &Document, expected_id: &str) -> Option<acro_foundation::NodeId> {
        document.node_ids().find(|node_id| {
            matches!(document.node(*node_id).map(|node| node.kind()),
            Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| {
                attribute.name.as_ref() == "id" && attribute.value.as_ref() == expected_id
            }))
        })
    }

    fn single_select_face_for_output(output: &RenderOutput) -> Option<SingleSelectFace> {
        let select = element_with_id(&output.document, "fixture-single-select")?;
        if output.document.select_is_display_size_one(select) != Some(true) {
            return None;
        }
        let document_rect = output
            .layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == select)
            .map(|fragment| fragment.rect)?;
        let label = output
            .document
            .select_selected_option(select)
            .and_then(|option| {
                output
                    .document
                    .option_label_with_max_bytes(option, SINGLE_SELECT_LABEL_MAX_BYTES)
            })
            .unwrap_or_default();
        Some(SingleSelectFace {
            select,
            document_rect,
            label: Arc::from(label),
            arrow: Arc::from("▾"),
            empty_text: Arc::from(""),
        })
    }

    fn target_for_location(
        document: &Document,
        location: &FixtureLocation,
    ) -> Option<acro_foundation::NodeId> {
        location
            .fragment
            .as_deref()
            .and_then(|fragment| element_with_id(document, fragment))
    }

    fn render_fixture_html_with_target(
        source: &str,
        viewport: Size,
        font: &dyn TextMeasurer,
        images: &acro_image::ImageResources,
        fragment: Option<&str>,
    ) -> Result<(RenderOutput, Option<acro_foundation::NodeId>), DemoError> {
        let started = Instant::now();
        let document = acro_html::parse(source)
            .map_err(|error| DemoError(format!("parse fixture failed: {error:?}")))?;
        let parse_ns = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let target_target = fragment.and_then(|fragment| element_with_id(&document, fragment));
        let mut output = render_document_with_linked_stylesheets_and_images_with_interaction_state(
            document,
            &[],
            viewport,
            font,
            images,
            acro_style::StyleInteractionState {
                target_target,
                ..acro_style::StyleInteractionState::default()
            },
        )
        .map_err(|error| DemoError(format!("render fixture failed: {error:?}")))?;
        output.metrics.parse_ns = parse_ns;
        Ok((output, target_target))
    }

    fn spawn_fixture_worker(
        generation: NavigationGeneration,
        document: Document,
        event_loop_waker: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<PageWorker, DemoError> {
        let mut listener_registration_attempted = false;
        PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, runtime: &mut ScriptRuntime| {
                if !listener_registration_attempted {
                    match runtime.evaluate("document.getElementById('fixture-page') !== null") {
                        Ok(ScriptValue::Boolean(false)) => listener_registration_attempted = true,
                        Ok(ScriptValue::Boolean(true)) => {
                            let registration_result = runtime.evaluate(
                                "var fixturePage = document.getElementById('fixture-page'); var status = document.getElementById('script-status'); fixturePage.addEventListener('click', function(event) { if (event.currentTarget !== fixturePage) return; if (event.target === document.getElementById('run-script')) { globalThis.__acroliumActionCount = (globalThis.__acroliumActionCount || 0) + 1; status.className = 'script-ran'; status.firstChild.data = 'Trusted fixture JavaScript ran ' + __acroliumActionCount + ' time(s).'; } else if (event.target === document.getElementById('fixture-button')) { event.target.className = 'button-hidden'; status.firstChild.data = 'Fixture button activated.'; } else if (event.target === document.getElementById('fixture-action-input')) { status.firstChild.data = 'Input button activated.'; } else { globalThis.__acroliumClickCount = (globalThis.__acroliumClickCount || 0) + 1; status.firstChild.data = 'Trusted fixture received click ' + __acroliumClickCount + '.'; } }); fixturePage.addEventListener('dblclick', function(event) { if (event.currentTarget !== fixturePage) return; status.firstChild.data = 'Trusted fixture received dblclick.'; }); fixturePage.addEventListener('keydown', function(event) { if (event.currentTarget !== fixturePage) return; if (event.target === document.getElementById('fixture-textarea') && (event.key === 'ArrowUp' || event.key === 'ArrowDown')) return; var keyName = event.key === ' ' ? 'Space' : event.key; var targetName = event.target === document.getElementById('fixture-button') ? 'fixture-button' : 'another element'; status.firstChild.data = 'Trusted fixture received keydown ' + keyName + (event.shiftKey ? ' with Shift' : '') + ' on ' + targetName + '.'; }); fixturePage.addEventListener('keyup', function(event) { if (event.currentTarget !== fixturePage) return; var keyName = event.key === ' ' ? 'Space' : event.key; var targetName = event.target === document.getElementById('fixture-button') ? 'fixture-button' : 'another element'; status.firstChild.data = 'Trusted fixture received keyup ' + keyName + (event.shiftKey ? ' with Shift' : '') + ' on ' + targetName + '.'; }); fixturePage.addEventListener('pointerdown', function(event) { if (event.currentTarget !== fixturePage) return; var targetName = event.target === document.getElementById('fixture-button') ? 'fixture-button' : 'another element'; status.firstChild.data = 'Trusted fixture received pointerdown on ' + targetName + '.'; }); fixturePage.addEventListener('pointerup', function(event) { if (event.currentTarget !== fixturePage) return; var targetName = event.target === document.getElementById('fixture-button') ? 'fixture-button' : 'another element'; status.firstChild.data = 'Trusted fixture received pointerup on ' + targetName + '.'; }); fixturePage.addEventListener('pointermove', function(event) { if (event.currentTarget !== fixturePage) return; var targetName = event.target === document.getElementById('fixture-button') ? 'fixture-button' : 'another element'; status.firstChild.data = 'Trusted fixture received pointermove on ' + targetName + '.'; }); fixturePage.addEventListener('input', function(event) { if (event.currentTarget !== fixturePage) return; if (event.target === document.getElementById('fixture-text-input')) status.firstChild.data = 'Fixture text: ' + event.target.value; }); fixturePage.addEventListener('input', function(event) { if (event.currentTarget !== fixturePage) return; if (event.target === document.getElementById('fixture-listbox')) status.firstChild.data = 'Listbox input: ' + event.target.value + ' (' + event.target.selectedIndex + ')'; }); fixturePage.addEventListener('change', function(event) { if (event.currentTarget !== fixturePage) return; if (event.target === document.getElementById('fixture-listbox')) status.firstChild.data = 'Listbox change: ' + event.target.value + ' (' + event.target.selectedIndex + ')'; });",
                            );
                            listener_registration_attempted = registration_result.is_ok();
                        }
                        _ => {}
                    }
                }
                match task.event() {
                    BrowserTaskEvent::Click { target }
                    | BrowserTaskEvent::ClickWithTextInputCaret { target, .. }
                    | BrowserTaskEvent::ClickWithPosition { target, .. }
                    | BrowserTaskEvent::ClickAndDoubleClick { target, .. }
                    | BrowserTaskEvent::ClickAndDoubleClickWithPosition { target, .. }
                    | BrowserTaskEvent::KeyboardActivate { target, .. } => {
                        let detail = task
                            .event()
                            .click_detail()
                            .expect("click dispatch tasks carry click detail");
                        let outcome = match task.event().client_position() {
                            Some(position) => runtime
                                .dispatch_click_with_detail_and_coordinates_outcome(
                                    target,
                                    detail,
                                    position.x,
                                    position.y,
                                ),
                            None => runtime.dispatch_click_with_detail_outcome(target, detail),
                        };
                        PageTaskDispatchOutcome::from(outcome)
                    }
                    BrowserTaskEvent::KeyDown { target, key, shift } => {
                        PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                            target,
                            key.script_key(),
                            shift,
                        ))
                    }
                    BrowserTaskEvent::KeyUp { target, key, shift } => {
                        PageTaskDispatchOutcome::from(runtime.dispatch_key_up(
                            target,
                            key.script_key(),
                            shift,
                        ))
                    }
                    BrowserTaskEvent::PointerDown {
                        target,
                        client_position,
                    } => PageTaskDispatchOutcome::from(runtime.dispatch_pointer_down(
                        target,
                        client_position.x,
                        client_position.y,
                    )),
                    BrowserTaskEvent::PointerUp {
                        target,
                        client_position,
                    } => PageTaskDispatchOutcome::from(runtime.dispatch_pointer_up(
                        target,
                        client_position.x,
                        client_position.y,
                    )),
                    BrowserTaskEvent::TextInput { .. }
                    | BrowserTaskEvent::SelectTypeahead { .. }
                    | BrowserTaskEvent::TextareaScroll { .. } => {
                        PageTaskDispatchOutcome::default()
                    }
                    BrowserTaskEvent::PointerMove {
                        target,
                        client_position,
                        primary_button_pressed,
                    } => PageTaskDispatchOutcome::from(runtime.dispatch_pointer_move(
                        target,
                        client_position.x,
                        client_position.y,
                        primary_button_pressed,
                    )),
                    BrowserTaskEvent::SetTextInputCaret { .. }
                    | BrowserTaskEvent::SetTextInputSelection { .. } => {
                        PageTaskDispatchOutcome::default()
                    }
                    BrowserTaskEvent::Select { .. } => PageTaskDispatchOutcome::default(),
                    BrowserTaskEvent::Timer { .. } => {
                        unreachable!("timer tasks bypass the fixture host dispatcher")
                    }
                }
            },
            move || event_loop_waker(),
        )
        .map_err(|error| DemoError(format!("start page worker failed: {error:?}")))
    }

    fn collect_anchor_offsets(output: &RenderOutput) -> HashMap<String, f32> {
        let mut node_tops = HashMap::<_, f32>::new();
        for (node, top) in output
            .layout
            .boxes
            .iter()
            .map(|fragment| (fragment.node, fragment.rect.origin.y))
            .chain(
                output
                    .layout
                    .text
                    .iter()
                    .map(|fragment| (fragment.node, fragment.rect.origin.y)),
            )
            .chain(
                output
                    .layout
                    .images
                    .iter()
                    .map(|fragment| (fragment.node, fragment.rect.origin.y)),
            )
        {
            node_tops
                .entry(node)
                .and_modify(|current| *current = current.min(top))
                .or_insert(top);
        }

        let mut anchors = HashMap::new();
        for node_id in output.document.node_ids() {
            let Some(node) = output.document.node(node_id) else {
                continue;
            };
            let NodeKind::Element(element) = node.kind() else {
                continue;
            };
            let Some(id) = element
                .attributes
                .iter()
                .find(|attribute| attribute.name.as_ref() == "id")
                .map(|attribute| attribute.value.as_ref())
            else {
                continue;
            };
            if let Some(top) = node_tops.get(&node_id) {
                anchors.entry(id.to_owned()).or_insert(*top);
            }
        }
        anchors
    }

    fn bounded_scroll_offset(
        current: f32,
        delta: f32,
        content_extent: f32,
        viewport_extent: f32,
    ) -> f32 {
        let maximum = (content_extent - viewport_extent).max(0.0);
        let current = if current.is_finite() { current } else { 0.0 };
        let delta = if delta.is_finite() { delta } else { 0.0 };
        (current + delta).clamp(0.0, maximum)
    }

    fn scrollbar_visibility(overflow: Overflow) -> ScrollbarVisibility {
        match overflow {
            Overflow::Visible | Overflow::Auto => ScrollbarVisibility::Auto,
            Overflow::Scroll => ScrollbarVisibility::Always,
            Overflow::Hidden | Overflow::Clip => ScrollbarVisibility::Never,
        }
    }

    fn browser_key(key: KeyboardKey) -> Option<BrowserKey> {
        match key {
            KeyboardKey::Tab => Some(BrowserKey::Tab),
            KeyboardKey::Enter => Some(BrowserKey::Enter),
            KeyboardKey::Backspace => Some(BrowserKey::Backspace),
            KeyboardKey::Delete => Some(BrowserKey::Delete),
            KeyboardKey::Space => Some(BrowserKey::Space),
            KeyboardKey::Escape => Some(BrowserKey::Escape),
            KeyboardKey::SelectAll => Some(BrowserKey::SelectAll),
            KeyboardKey::ArrowLeft => Some(BrowserKey::ArrowLeft),
            KeyboardKey::ArrowRight => Some(BrowserKey::ArrowRight),
            KeyboardKey::ArrowUp => Some(BrowserKey::ArrowUp),
            KeyboardKey::ArrowDown => Some(BrowserKey::ArrowDown),
            KeyboardKey::Home => Some(BrowserKey::Home),
            KeyboardKey::End => Some(BrowserKey::End),
            KeyboardKey::PageUp => Some(BrowserKey::PageUp),
            KeyboardKey::PageDown => Some(BrowserKey::PageDown),
            KeyboardKey::Other => Some(BrowserKey::Other),
            KeyboardKey::Back
            | KeyboardKey::Forward
            | KeyboardKey::Reload
            | KeyboardKey::Copy
            | KeyboardKey::ZoomIn
            | KeyboardKey::ZoomOut
            | KeyboardKey::ZoomReset => None,
        }
    }

    #[derive(Default)]
    struct VerificationCounters {
        total: usize,
        pointer_moved: usize,
        pointer_down: usize,
        pointer_up: usize,
        pointer_left: usize,
        scroll: usize,
        page_zoom: usize,
        key_down: usize,
        key_up: usize,
        text_input: usize,
        focus_changed: usize,
        resized: usize,
    }

    impl VerificationCounters {
        fn observe(&mut self, event: PlatformEvent) {
            self.total = self.total.saturating_add(1);
            let counter = match event {
                PlatformEvent::PointerMoved { .. } => &mut self.pointer_moved,
                PlatformEvent::PointerDown { .. } => &mut self.pointer_down,
                PlatformEvent::PointerUp { .. } => &mut self.pointer_up,
                PlatformEvent::PointerLeft { .. } => &mut self.pointer_left,
                PlatformEvent::Scroll { .. } => &mut self.scroll,
                PlatformEvent::PageZoom { .. } | PlatformEvent::PageZoomDelta { .. } => {
                    &mut self.page_zoom
                }
                PlatformEvent::KeyDown { .. } => &mut self.key_down,
                PlatformEvent::KeyUp { .. } => &mut self.key_up,
                PlatformEvent::TextInput { .. } => &mut self.text_input,
                PlatformEvent::FocusChanged { .. } => &mut self.focus_changed,
                PlatformEvent::Resized { .. } => &mut self.resized,
                PlatformEvent::RedrawRequested { .. } | PlatformEvent::CloseRequested { .. } => {
                    return;
                }
            };
            *counter = counter.saturating_add(1);
        }
    }

    // A new document or scroll position changes the printed logical click coordinates.
    // Do not wait for a window resize before refreshing the manual target map.
    fn verification_targets_changed(
        event: PlatformEvent,
        scene_changed: bool,
        scroll_changed: bool,
    ) -> bool {
        matches!(event, PlatformEvent::Resized { .. }) || scene_changed || scroll_changed
    }

    fn event_kind(event: PlatformEvent) -> &'static str {
        match event {
            PlatformEvent::Resized { .. } => "resize",
            PlatformEvent::RedrawRequested { .. } => "redraw-requested",
            PlatformEvent::CloseRequested { .. } => "close-requested",
            PlatformEvent::PointerMoved { .. } => "pointer-moved",
            PlatformEvent::PointerDown { .. } => "pointer-down",
            PlatformEvent::PointerUp { .. } => "pointer-up",
            PlatformEvent::PointerLeft { .. } => "pointer-left",
            PlatformEvent::FocusChanged { .. } => "focus-changed",
            PlatformEvent::Scroll { .. } => "scroll",
            PlatformEvent::PageZoom { .. } | PlatformEvent::PageZoomDelta { .. } => "page-zoom",
            PlatformEvent::KeyDown { .. } => "key-down",
            PlatformEvent::KeyUp { .. } => "key-up",
            PlatformEvent::TextInput { .. } => "text-input",
        }
    }

    fn verification_pointer_details(
        event: PlatformEvent,
    ) -> (Option<PointerButton>, Option<Point>) {
        match event {
            PlatformEvent::PointerMoved { position, .. } => (None, Some(position)),
            PlatformEvent::PointerDown {
                button, position, ..
            }
            | PlatformEvent::PointerUp {
                button, position, ..
            } => (Some(button), Some(position)),
            _ => (None, None),
        }
    }

    fn interactive_demo_window_title(
        verify_interactions: bool,
        diagnostics: PageDispatchDiagnostics,
        page: FixturePage,
    ) -> String {
        let base_title = if verify_interactions {
            "Acrolium Interaction Verification"
        } else {
            "Acrolium Interactive Demo"
        };
        let error_count = diagnostics.dispatch_error_count();
        if error_count == 0 {
            format!("{base_title} — {}", page.title())
        } else {
            format!(
                "{base_title} — {} — Script dispatch errors: {error_count}",
                page.title()
            )
        }
    }

    struct LivePageWorker {
        generation: NavigationGeneration,
        worker: PageWorker,
    }

    #[derive(Default)]
    struct InteractiveDemo {
        model: DemoModel,
        font: Option<SystemFont>,
        renderer: Option<WgpuRenderer>,
        window: Option<Arc<MacWindow>>,
        error: Option<String>,
        verify_interactions: bool,
        verification_counters: VerificationCounters,
        dispatch_diagnostics: PageDispatchDiagnostics,
        native_pointer_sample: Option<MacPointerSample>,
        event_loop_waker: Option<Arc<dyn Fn() + Send + Sync>>,
        page_worker: Option<LivePageWorker>,
        pending_page_tasks: Option<BrowserTaskQueue>,
        next_dispatch_result_id: Option<u64>,
        pending_link_defaults: VecDeque<PendingLinkDefault>,
        pending_tab_defaults: VecDeque<PendingTabDefault>,
        deferred_tab_events: VecDeque<PlatformEvent>,
        pending_radio_defaults: VecDeque<PendingRadioDefault>,
        deferred_radio_events: VecDeque<PlatformEvent>,
        pending_textarea_navigations: VecDeque<PendingTextareaNavigation>,
        deferred_textarea_events: VecDeque<PlatformEvent>,
        pending_label_defaults: VecDeque<PendingLabelDefault>,
        deferred_label_activation: Option<DeferredLabelActivation>,
        deferred_label_events: VecDeque<PlatformEvent>,
    }

    impl ApplicationHandler for InteractiveDemo {
        fn event(&mut self, event: PlatformEvent) {
            if !self.pending_tab_defaults.is_empty() {
                if matches!(
                    event,
                    PlatformEvent::KeyDown {
                        key: KeyboardKey::Tab,
                        ..
                    } | PlatformEvent::KeyUp {
                        key: KeyboardKey::Tab,
                        ..
                    }
                ) {
                    if self.deferred_tab_events.len() < PENDING_TAB_EVENT_CAPACITY {
                        self.deferred_tab_events.push_back(event);
                    } else {
                        eprintln!("interactive demo: dropping excess pending Tab input");
                    }
                    return;
                }
                self.deferred_tab_events.clear();
            }
            if !self.pending_radio_defaults.is_empty() {
                let is_radio_navigation_event = matches!(
                    event,
                    PlatformEvent::KeyDown {
                        key: KeyboardKey::ArrowLeft
                            | KeyboardKey::ArrowRight
                            | KeyboardKey::ArrowUp
                            | KeyboardKey::ArrowDown,
                        ..
                    } | PlatformEvent::KeyUp {
                        key: KeyboardKey::ArrowLeft
                            | KeyboardKey::ArrowRight
                            | KeyboardKey::ArrowUp
                            | KeyboardKey::ArrowDown,
                        ..
                    }
                );
                if is_radio_navigation_event {
                    if self.deferred_radio_events.len() < PENDING_RADIO_EVENT_CAPACITY {
                        self.deferred_radio_events.push_back(event);
                    } else {
                        eprintln!(
                            "interactive demo: dropping excess pending radio navigation input"
                        );
                    }
                    return;
                }
                self.deferred_radio_events.clear();
            }
            if !self.pending_textarea_navigations.is_empty()
                && !matches!(
                    event,
                    PlatformEvent::CloseRequested { .. } | PlatformEvent::RedrawRequested { .. }
                )
            {
                if self.deferred_textarea_events.len() < PENDING_TEXTAREA_EVENT_CAPACITY {
                    self.deferred_textarea_events.push_back(event);
                } else {
                    eprintln!("interactive demo: dropping excess input during textarea navigation");
                }
                return;
            }
            if !self.pending_label_defaults.is_empty() || self.deferred_label_activation.is_some() {
                if self.deferred_label_events.len() < PENDING_LABEL_EVENT_CAPACITY {
                    self.deferred_label_events.push_back(event);
                } else {
                    eprintln!("interactive demo: dropping excess input during label activation");
                }
                return;
            }
            let Some(font) = self.font.as_ref() else {
                return;
            };
            let (pointer_button, pointer_position) = verification_pointer_details(event);
            let (content_viewport, topmost_hit, native_pointer_sample) = if self.verify_interactions
            {
                let content_viewport = self
                    .model
                    .metrics
                    .map(|metrics| self.model.content_viewport(metrics));
                let topmost_hit = pointer_position.and_then(|position| {
                    let metrics = self.model.metrics?;
                    let page_position = self.model.content_pointer_position(metrics, position)?;
                    self.model
                        .scene
                        .hit_test_topmost(page_position, self.model.scroll_offset)
                });
                let native_pointer_sample = pointer_position.and(self.native_pointer_sample);
                (content_viewport, topmost_hit, native_pointer_sample)
            } else {
                (None, None, None)
            };
            let previous_scene = self.model.scene.generation();
            let previous_scroll = self.model.scroll_offset;
            let previous_page = self.model.navigation.location().page;
            let input_generation = self.model.document_generation();
            let effects = match self.model.event(event, font as &dyn TextMeasurer) {
                Ok(effects) => effects,
                Err(error) => {
                    self.error = Some(error.to_string());
                    return;
                }
            };
            if self.model.navigation.location().page != previous_page {
                self.refresh_window_title();
            }
            if let Err(error) = self.sync_page_worker() {
                self.error = Some(error.to_string());
                return;
            }
            self.submit_page_pointer_effect(input_generation, effects.page_pointer_task);
            self.submit_page_effects(
                input_generation,
                effects.page_keydown_task,
                effects.page_keyup_task,
                effects.page_task,
                effects.pending_link_default,
            );
            if self.verify_interactions {
                self.verification_counters.observe(event);
                let text_selection = self.model.text.selection().map(|selection| {
                    (
                        selection.anchor.node,
                        selection.anchor.offset,
                        selection.focus.node,
                        selection.focus.offset,
                    )
                });
                eprintln!(
                    "verify #{:04} {} pointer_button={:?} pointer_position={:?} native_pointer={:?} content_viewport={:?} topmost_hit={:?} controller={:?} counts={{move:{},down:{},up:{},left:{},scroll:{},key:{},text:{},focus:{},resize:{}}} route={} redraw={} clipboard_bytes={} hover={:?} focus_link={:?} pointer_active={:?} active_style={:?} rendered_active_style={:?} text={:?} image={:?} overlay_rects={} overlay_revision={} scene={:?} rebuilds={} scroll_y={:.1}",
                    self.verification_counters.total,
                    event_kind(event),
                    pointer_button,
                    pointer_position,
                    native_pointer_sample,
                    content_viewport,
                    topmost_hit,
                    effects.input_outcome,
                    self.verification_counters.pointer_moved,
                    self.verification_counters.pointer_down,
                    self.verification_counters.pointer_up,
                    self.verification_counters.pointer_left,
                    self.verification_counters.scroll,
                    self.verification_counters.key_down,
                    self.verification_counters.text_input,
                    self.verification_counters.focus_changed,
                    self.verification_counters.resized,
                    self.model.navigation.location().page.route(),
                    effects.redraw,
                    effects.clipboard_text.as_ref().map_or(0, String::len),
                    self.model.links.hovered_link(),
                    self.model.links.focused_link(),
                    self.model.active_target,
                    self.model.active_style_target(),
                    self.model.rendered_active_target,
                    text_selection,
                    self.model
                        .images
                        .selection()
                        .map(|selection| selection.node),
                    self.model.scene.selection_rects().len(),
                    self.model.scene.selection_overlay_revision(),
                    self.model.scene.generation(),
                    self.model.pipeline_rebuild_count,
                    self.model.scroll_offset.y,
                );
                if verification_targets_changed(
                    event,
                    self.model.scene.generation() != previous_scene,
                    self.model.scroll_offset != previous_scroll,
                ) {
                    self.print_verification_targets();
                }
            }
            if let PlatformEvent::Resized { metrics, .. } = event {
                if let Some(renderer) = self.renderer.as_mut() {
                    if let Err(error) = renderer.resize(metrics) {
                        self.error = Some(error.to_string());
                        return;
                    }
                }
            }
            if let Some(text) = effects.clipboard_text {
                if let Err(error) = MacApplication::copy_text_to_clipboard(&text) {
                    eprintln!("copy selection to clipboard failed: {error}");
                }
            }
            if let PlatformEvent::RedrawRequested { .. } = event {
                let (Some(renderer), Some(metrics)) = (self.renderer.as_mut(), self.model.metrics)
                else {
                    return;
                };
                let mut frame = FrameDescriptor::for_scene(metrics, &self.model.scene);
                frame.page_zoom = self.model.page_zoom;
                frame.scroll_offset = self.model.scroll_offset;
                frame.document_origin = Point::new(0.0, CHROME_HEIGHT);
                if let Err(error) = renderer.render(&self.model.scene, frame) {
                    self.error = Some(error.to_string());
                    return;
                }
            }
            if effects.redraw {
                if let Some(renderer) = self.renderer.as_ref() {
                    renderer.request_redraw();
                }
            }
        }

        fn cursor_style(&self) -> CursorStyle {
            match self.model.chrome_hover {
                Some(ChromeControl::Address) => CursorStyle::Text,
                Some(_) => CursorStyle::Link,
                None => self.model.links.cursor_style(),
            }
        }
    }

    impl MacWindowHandler for InteractiveDemo {
        fn set_event_loop_waker(&mut self, waker: Arc<dyn Fn() + Send + Sync>) {
            self.event_loop_waker = Some(waker);
        }

        fn user_wakeup(&mut self) {
            self.consume_page_snapshot();
        }

        fn pointer_diagnostics_enabled(&self) -> bool {
            self.verify_interactions
        }

        fn pointer_sample(&mut self, sample: MacPointerSample) {
            self.native_pointer_sample = Some(sample);
        }

        fn text_input_allowed(&self) -> bool {
            self.model.chrome_focus == Some(ChromeControl::Address)
                || (self.model.chrome_focus.is_none()
                    && (self.model.focused_text_input_target().is_some()
                        || self.model.focused_select_typeahead_target().is_some()))
        }

        fn window_created(&mut self, window: Arc<MacWindow>) {
            self.window = Some(Arc::clone(&window));
            self.refresh_window_title();
            let setup = (|| -> Result<(SystemFont, WgpuRenderer), Box<dyn Error>> {
                let font = SystemFont::load_default()?;
                let renderer = WgpuRenderer::new(window, font.clone())?;
                Ok((font, renderer))
            })();
            match setup {
                Ok((font, renderer)) => {
                    self.font = Some(font);
                    self.renderer = Some(renderer);
                }
                Err(error) => self.error = Some(error.to_string()),
            }
        }

        fn should_exit(&self) -> bool {
            self.error.is_some()
        }
    }

    impl InteractiveDemo {
        fn sync_page_worker(&mut self) -> Result<(), DemoError> {
            let Some(generation) = self.model.document_generation() else {
                self.pending_page_tasks = None;
                self.pending_link_defaults.clear();
                self.pending_tab_defaults.clear();
                self.deferred_tab_events.clear();
                self.pending_radio_defaults.clear();
                self.deferred_radio_events.clear();
                self.pending_textarea_navigations.clear();
                self.deferred_textarea_events.clear();
                self.pending_label_defaults.clear();
                self.deferred_label_activation = None;
                self.deferred_label_events.clear();
                self.next_dispatch_result_id = None;
                self.page_worker.take();
                self.set_dispatch_diagnostics(PageDispatchDiagnostics::default());
                return Ok(());
            };
            if let Some(worker) = self
                .page_worker
                .as_ref()
                .filter(|worker| worker.generation == generation)
            {
                if worker.worker.exit_reason().is_some() {
                    self.pending_page_tasks = None;
                    self.pending_link_defaults.clear();
                    self.pending_tab_defaults.clear();
                    self.deferred_tab_events.clear();
                    self.pending_radio_defaults.clear();
                    self.deferred_radio_events.clear();
                    self.pending_textarea_navigations.clear();
                    self.deferred_textarea_events.clear();
                    self.pending_label_defaults.clear();
                    self.deferred_label_activation = None;
                    self.deferred_label_events.clear();
                }
                return Ok(());
            }
            self.pending_page_tasks = None;
            self.pending_link_defaults.clear();
            self.pending_tab_defaults.clear();
            self.deferred_tab_events.clear();
            self.pending_radio_defaults.clear();
            self.deferred_radio_events.clear();
            self.pending_textarea_navigations.clear();
            self.deferred_textarea_events.clear();
            self.pending_label_defaults.clear();
            self.deferred_label_activation = None;
            self.deferred_label_events.clear();
            self.next_dispatch_result_id = None;
            self.page_worker.take();
            self.set_dispatch_diagnostics(PageDispatchDiagnostics::default());
            let Some(document) = self.model.worker_document() else {
                return Ok(());
            };
            let Some(event_loop_waker) = self.event_loop_waker.clone() else {
                return Err(DemoError("event-loop wake route is unavailable".into()));
            };
            let worker = spawn_fixture_worker(generation, document, event_loop_waker)?;
            self.page_worker = Some(LivePageWorker { generation, worker });
            self.next_dispatch_result_id = Some(0);
            Ok(())
        }

        fn submit_page_task(&mut self, event: BrowserTaskEvent) {
            let Some(generation) = self.model.document_generation() else {
                return;
            };
            let _ = self.submit_page_task_for_generation(generation, event);
        }

        fn submit_page_pointer_effect(
            &mut self,
            input_generation: Option<NavigationGeneration>,
            event: Option<BrowserTaskEvent>,
        ) {
            if let (Some(generation), Some(event)) = (input_generation, event) {
                let _ = self.submit_page_task_for_generation(generation, event);
            }
        }

        fn focused_textarea_navigation(
            &self,
            generation: NavigationGeneration,
            event: BrowserTaskEvent,
        ) -> Option<(acro_foundation::NodeId, BrowserKey, bool)> {
            let BrowserTaskEvent::KeyDown {
                target,
                key: key @ (BrowserKey::ArrowUp | BrowserKey::ArrowDown),
                shift,
            } = event
            else {
                return None;
            };
            let (document_generation, document) = self.model.retained_document.as_ref()?;
            if *document_generation != generation
                || self.model.document_generation() != Some(generation)
                || self.model.focus_target() != Some(target)
                || !matches!(
                    document.node(target).map(|node| node.kind()),
                    Some(NodeKind::Element(element))
                        if element.tag_name.eq_ignore_ascii_case("textarea")
                )
            {
                return None;
            }
            Some((target, key, shift))
        }

        fn textarea_visual_caret_target(
            &self,
            generation: NavigationGeneration,
            target: acro_foundation::NodeId,
            key: BrowserKey,
        ) -> Option<TextareaVisualCaretTarget> {
            let (document_generation, document) = self.model.retained_document.as_ref()?;
            let revision = document.mutation_revision();
            if *document_generation != generation
                || self.model.document_generation() != Some(generation)
                || self.model.rendered_document_revision != Some((generation, revision))
            {
                return None;
            }
            let navigation_key = match key {
                BrowserKey::ArrowUp => TextNavigationKey::ArrowUp,
                BrowserKey::ArrowDown => TextNavigationKey::ArrowDown,
                _ => return None,
            };
            let current_offset = document.text_input_caret_offset(target)?;
            let preferred_x = document.text_input_preferred_vertical_x(target);
            let (focus_offset, preferred_x, scroll_top_visual_line) =
                text_input_visual_vertical_target(
                    &self.model.scene,
                    target,
                    current_offset,
                    navigation_key,
                    preferred_x,
                )?;
            Some(TextareaVisualCaretTarget::new_with_scroll_top(
                revision,
                u32::try_from(focus_offset).ok()?,
                preferred_x,
                u32::try_from(scroll_top_visual_line).ok()?,
            ))
        }

        fn submit_page_effects(
            &mut self,
            input_generation: Option<NavigationGeneration>,
            keydown: Option<BrowserTaskEvent>,
            keyup: Option<BrowserTaskEvent>,
            page_task: Option<BrowserTaskEvent>,
            pending_link_default: Option<NavigationRequest>,
        ) {
            if let (Some(generation), Some(event)) = (input_generation, keydown) {
                let is_matching_enter = pending_link_default.as_ref().is_some_and(|request| {
                    matches!(
                        event,
                        BrowserTaskEvent::KeyDown {
                            target,
                            key: BrowserKey::Enter,
                            ..
                        } if target == request.source_node
                    )
                });
                let matching_tab = match event {
                    BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::Tab,
                        shift,
                    } => Some((target, shift)),
                    _ => None,
                };
                let matching_radio = match event {
                    BrowserTaskEvent::KeyDown {
                        target,
                        key:
                            key @ (BrowserKey::ArrowLeft
                            | BrowserKey::ArrowRight
                            | BrowserKey::ArrowUp
                            | BrowserKey::ArrowDown),
                        shift,
                    } if self.model.focus_target() == Some(target)
                        && self.model.focusable_control_kind(target)
                            == Some(PageFocusKind::Radio) =>
                    {
                        Some((target, key, shift))
                    }
                    _ => None,
                };
                let matching_textarea = self.focused_textarea_navigation(generation, event);
                let tracks_tab_default = matching_tab.is_some()
                    && self.pending_tab_defaults.len() < PENDING_TAB_EVENT_CAPACITY;
                let tracks_radio_default = matching_radio.is_some()
                    && self.pending_radio_defaults.len() < PENDING_DEFAULT_CAPACITY;
                let tracks_textarea_navigation = matching_textarea.is_some()
                    && self.pending_textarea_navigations.len() < PENDING_DEFAULT_CAPACITY;
                let has_pending_capacity = self.pending_link_defaults.len()
                    + self.pending_tab_defaults.len()
                    + self.pending_radio_defaults.len()
                    + self.pending_textarea_navigations.len()
                    + self.pending_label_defaults.len()
                    < PENDING_DEFAULT_CAPACITY;
                let result_id = if (is_matching_enter
                    || tracks_tab_default
                    || tracks_radio_default
                    || tracks_textarea_navigation)
                    && has_pending_capacity
                {
                    self.reserve_dispatch_result_id()
                } else {
                    None
                };
                let mut task = result_id.map_or_else(
                    || BrowserTask::new(generation, event),
                    |id| BrowserTask::new(generation, event).with_dispatch_result_id(id),
                );
                if tracks_textarea_navigation {
                    if let (Some(_), Some((target, key, _))) = (result_id, matching_textarea) {
                        if let Some(caret_target) =
                            self.textarea_visual_caret_target(generation, target, key)
                        {
                            task = task.with_textarea_visual_caret_target(caret_target);
                        }
                    }
                }
                if let Some(submission) = self.submit_browser_task(task) {
                    if submission.accepted {
                        if let (Some(dispatch_result_id), Some(request)) = (
                            result_id,
                            pending_link_default.filter(|_| is_matching_enter),
                        ) {
                            self.pending_link_defaults.push_back(PendingLinkDefault {
                                dispatch_result_id,
                                generation,
                                request,
                            });
                        }
                        if let (Some(dispatch_result_id), Some((target, backwards))) =
                            (result_id.filter(|_| tracks_tab_default), matching_tab)
                        {
                            self.pending_tab_defaults.push_back(PendingTabDefault {
                                dispatch_result_id,
                                generation,
                                target,
                                backwards,
                            });
                        }
                        if let (Some(dispatch_result_id), Some((target, key, shift))) =
                            (result_id.filter(|_| tracks_radio_default), matching_radio)
                        {
                            self.pending_radio_defaults.push_back(PendingRadioDefault {
                                dispatch_result_id,
                                generation,
                                target,
                                key,
                                shift,
                            });
                        }
                        if let (Some(dispatch_result_id), Some((target, key, shift))) = (
                            result_id.filter(|_| tracks_textarea_navigation),
                            matching_textarea,
                        ) {
                            self.pending_textarea_navigations.push_back(
                                PendingTextareaNavigation {
                                    dispatch_result_id,
                                    generation,
                                    target,
                                    key,
                                    shift,
                                },
                            );
                        }
                    }
                }
            }
            if let (Some(generation), Some(event)) = (input_generation, keyup) {
                let _ = self.submit_page_task_for_generation(generation, event);
            }
            if let Some(event) = page_task {
                let label = match event {
                    BrowserTaskEvent::Click { target }
                    | BrowserTaskEvent::ClickWithPosition { target, .. } => {
                        Some((target, false, event.client_position()))
                    }
                    BrowserTaskEvent::ClickAndDoubleClick { target, .. }
                    | BrowserTaskEvent::ClickAndDoubleClickWithPosition { target, .. } => {
                        Some((target, true, event.client_position()))
                    }
                    _ => None,
                }
                .filter(|(target, _, _)| self.model.fixture_label_element(*target));
                if let Some((label, double_click, client_position)) = label {
                    let Some(generation) =
                        input_generation.or_else(|| self.model.document_generation())
                    else {
                        return;
                    };
                    let deferred = DeferredLabelActivation {
                        generation,
                        label,
                        double_click,
                        client_position,
                        focused_before: self.model.focus_target(),
                    };
                    self.submit_label_activation(deferred);
                } else {
                    self.submit_page_task(event);
                }
            }
        }

        fn submit_page_task_for_generation(
            &mut self,
            generation: NavigationGeneration,
            event: BrowserTaskEvent,
        ) -> Option<PageWorkerSubmitOutcome> {
            let submission = self.submit_browser_task(BrowserTask::new(generation, event))?;
            if submission.accepted {
                self.model.apply_accepted_textarea_scroll(event);
                if matches!(event, BrowserTaskEvent::TextareaScroll { .. }) {
                    let overlay_changed = self.font.as_ref().is_some_and(|font| {
                        self.model
                            .update_scrollbar_overlays(font as &dyn TextMeasurer)
                    });
                    if let (true, Some(renderer)) = (overlay_changed, self.renderer.as_ref()) {
                        renderer.request_redraw();
                    }
                }
            }
            Some(submission.outcome)
        }

        fn reserve_dispatch_result_id(&mut self) -> Option<u64> {
            let dispatch_result_id = self.next_dispatch_result_id?;
            self.next_dispatch_result_id = dispatch_result_id.checked_add(1);
            Some(dispatch_result_id)
        }

        fn submit_label_activation(&mut self, activation: DeferredLabelActivation) {
            if !self.pending_label_defaults.is_empty()
                || self.pending_link_defaults.len()
                    + self.pending_tab_defaults.len()
                    + self.pending_radio_defaults.len()
                    + self.pending_textarea_navigations.len()
                    + self.pending_label_defaults.len()
                    >= PENDING_DEFAULT_CAPACITY
            {
                self.deferred_label_activation = Some(activation);
                return;
            }
            let Some(dispatch_result_id) = self.reserve_dispatch_result_id() else {
                self.deferred_label_activation = Some(activation);
                return;
            };
            let event = if activation.double_click {
                BrowserTaskEvent::ClickAndDoubleClick {
                    target: activation.label,
                    caret_offset: None,
                }
            } else {
                BrowserTaskEvent::Click {
                    target: activation.label,
                }
            };
            let event = activation
                .client_position
                .map_or(event, |position| event.with_pointer_position(position));
            let task = BrowserTask::new(activation.generation, event)
                .with_dispatch_result_id(dispatch_result_id);
            let Some(submission) = self.submit_browser_task(task) else {
                self.deferred_label_activation = Some(activation);
                return;
            };
            if !submission.accepted {
                self.deferred_label_activation = Some(activation);
                return;
            }
            self.pending_label_defaults.push_back(PendingLabelDefault {
                dispatch_result_id,
                generation: activation.generation,
                label: activation.label,
                focused_before: activation.focused_before,
            });
            self.deferred_label_activation = None;
        }

        fn submit_deferred_label_activation_if_ready(&mut self) {
            let Some(activation) = self.deferred_label_activation else {
                return;
            };
            if self.model.document_generation() != Some(activation.generation) {
                self.deferred_label_activation = None;
                self.deferred_label_events.clear();
                return;
            }
            if self.pending_label_defaults.is_empty()
                && self.pending_link_defaults.len()
                    + self.pending_tab_defaults.len()
                    + self.pending_radio_defaults.len()
                    + self.pending_textarea_navigations.len()
                    + self.pending_label_defaults.len()
                    < PENDING_DEFAULT_CAPACITY
            {
                self.submit_label_activation(activation);
            }
        }

        fn submit_browser_task(&mut self, task: BrowserTask) -> Option<PageTaskSubmission> {
            let generation = task.generation();
            if !self
                .page_worker
                .as_ref()
                .is_some_and(|worker| worker.generation == generation)
            {
                return None;
            }
            self.flush_pending_page_tasks();
            if let Some(pending) = self.pending_page_tasks.as_mut() {
                let outcome = pending.push(task);
                match outcome {
                    BrowserTaskPushOutcome::Queued
                    | BrowserTaskPushOutcome::CoalescedPointerMove
                    | BrowserTaskPushOutcome::CoalescedTextInputSelection
                    | BrowserTaskPushOutcome::CoalescedTextareaScroll => {
                        return Some(PageTaskSubmission {
                            outcome: PageWorkerSubmitOutcome::QueueFull,
                            accepted: true,
                        });
                    }
                    BrowserTaskPushOutcome::QueueFull => {
                        eprintln!(
                            "interactive demo: deferred page input queue full; dropping {task:?}"
                        );
                        return Some(PageTaskSubmission {
                            outcome: PageWorkerSubmitOutcome::QueueFull,
                            accepted: false,
                        });
                    }
                    other => {
                        eprintln!("interactive demo: could not defer page input: {other:?}");
                        return Some(PageTaskSubmission {
                            outcome: PageWorkerSubmitOutcome::StaleGeneration,
                            accepted: false,
                        });
                    }
                }
            }

            let outcome = self
                .page_worker
                .as_ref()
                .filter(|worker| worker.generation == generation)?
                .worker
                .submit(task);
            if matches!(
                outcome,
                PageWorkerSubmitOutcome::QueueFull | PageWorkerSubmitOutcome::Contended
            ) {
                let mut pending = BrowserTaskQueue::new(generation);
                match pending.push(task) {
                    BrowserTaskPushOutcome::Queued
                    | BrowserTaskPushOutcome::CoalescedPointerMove
                    | BrowserTaskPushOutcome::CoalescedTextInputSelection
                    | BrowserTaskPushOutcome::CoalescedTextareaScroll => {
                        self.pending_page_tasks = Some(pending);
                        return Some(PageTaskSubmission {
                            outcome,
                            accepted: true,
                        });
                    }
                    other => eprintln!("interactive demo: could not retain page input: {other:?}"),
                }
            }
            if !matches!(
                outcome,
                PageWorkerSubmitOutcome::Queued
                    | PageWorkerSubmitOutcome::CoalescedPointerMove
                    | PageWorkerSubmitOutcome::CoalescedTextInputSelection
                    | PageWorkerSubmitOutcome::CoalescedTextareaScroll
            ) {
                eprintln!("interactive demo: page input was not queued: {outcome:?}");
            }
            Some(PageTaskSubmission {
                outcome,
                accepted: matches!(
                    outcome,
                    PageWorkerSubmitOutcome::Queued
                        | PageWorkerSubmitOutcome::CoalescedPointerMove
                        | PageWorkerSubmitOutcome::CoalescedTextInputSelection
                        | PageWorkerSubmitOutcome::CoalescedTextareaScroll
                ),
            })
        }

        fn flush_pending_page_tasks(&mut self) {
            loop {
                let Some(task) = self
                    .pending_page_tasks
                    .as_ref()
                    .and_then(BrowserTaskQueue::front)
                else {
                    self.pending_page_tasks = None;
                    return;
                };
                let generation = task.generation();
                let Some(worker) = self
                    .page_worker
                    .as_ref()
                    .filter(|worker| worker.generation == generation)
                else {
                    eprintln!("interactive demo: dropping deferred input for an inactive page");
                    self.pending_page_tasks = None;
                    return;
                };
                let outcome = worker.worker.submit(task);
                match outcome {
                    PageWorkerSubmitOutcome::Queued
                    | PageWorkerSubmitOutcome::CoalescedPointerMove
                    | PageWorkerSubmitOutcome::CoalescedTextInputSelection
                    | PageWorkerSubmitOutcome::CoalescedTextareaScroll => {
                        let pop = self
                            .pending_page_tasks
                            .as_mut()
                            .expect("the pending task queue remains present")
                            .pop(generation);
                        if pop != BrowserTaskPopOutcome::Task(task) {
                            eprintln!("interactive demo: deferred page input order changed");
                            self.pending_page_tasks = None;
                            return;
                        }
                    }
                    PageWorkerSubmitOutcome::QueueFull | PageWorkerSubmitOutcome::Contended => {
                        return;
                    }
                    other => {
                        eprintln!("interactive demo: dropping deferred page input: {other:?}");
                        let _ = self
                            .pending_page_tasks
                            .as_mut()
                            .expect("the pending task queue remains present")
                            .pop(generation);
                    }
                }
            }
        }

        fn consume_page_snapshot(&mut self) {
            let owned_font = self.font.clone();
            let font = owned_font.as_ref().map(|font| font as &dyn TextMeasurer);
            self.consume_page_updates(font);
        }

        fn consume_page_updates(&mut self, font: Option<&dyn TextMeasurer>) {
            let Some(generation) = self.model.document_generation() else {
                self.pending_link_defaults.clear();
                self.pending_tab_defaults.clear();
                self.deferred_tab_events.clear();
                self.pending_radio_defaults.clear();
                self.deferred_radio_events.clear();
                self.pending_textarea_navigations.clear();
                self.deferred_textarea_events.clear();
                self.pending_label_defaults.clear();
                self.deferred_label_activation = None;
                self.deferred_label_events.clear();
                return;
            };
            let Some(worker) = self
                .page_worker
                .as_ref()
                .filter(|worker| worker.generation == generation)
            else {
                self.pending_link_defaults.clear();
                self.pending_tab_defaults.clear();
                self.deferred_tab_events.clear();
                self.pending_radio_defaults.clear();
                self.deferred_radio_events.clear();
                self.pending_textarea_navigations.clear();
                self.deferred_textarea_events.clear();
                self.pending_label_defaults.clear();
                self.deferred_label_activation = None;
                self.deferred_label_events.clear();
                return;
            };

            let mut ready_default = None;
            let mut completed_tab_default = None;
            let mut completed_radio_default = None;
            let mut completed_textarea_navigation = None;
            let mut completed_label_default = None;
            let model = &self.model;
            let pending_link_defaults = &mut self.pending_link_defaults;
            let pending_tab_defaults = &mut self.pending_tab_defaults;
            let pending_radio_defaults = &mut self.pending_radio_defaults;
            let pending_textarea_navigations = &mut self.pending_textarea_navigations;
            let pending_label_defaults = &mut self.pending_label_defaults;
            let update = worker.worker.take_updates(generation, |result| {
                if let Some(pending) =
                    take_ready_link_default(model, pending_link_defaults, generation, result)
                {
                    if ready_default.is_none() {
                        ready_default = Some(pending);
                    }
                }
                if let Some(completed) =
                    take_completed_tab_default(pending_tab_defaults, generation, result)
                {
                    if completed_tab_default.is_none() {
                        completed_tab_default = Some(completed);
                    }
                }
                if let Some(completed) =
                    take_completed_radio_default(pending_radio_defaults, generation, result)
                {
                    if completed_radio_default.is_none() {
                        completed_radio_default = Some(completed);
                    }
                }
                if let Some(completed) = take_completed_textarea_navigation(
                    pending_textarea_navigations,
                    generation,
                    result,
                ) {
                    if completed_textarea_navigation.is_none() {
                        completed_textarea_navigation = Some(completed);
                    }
                }
                if let Some(completed) =
                    take_completed_label_default(pending_label_defaults, generation, result)
                {
                    if completed_label_default.is_none() {
                        completed_label_default = Some(completed);
                    }
                }
            });
            let worker_exited = worker.worker.exit_reason().is_some();
            if worker_exited {
                self.pending_link_defaults.clear();
                self.pending_tab_defaults.clear();
                self.deferred_tab_events.clear();
                self.pending_radio_defaults.clear();
                self.deferred_radio_events.clear();
                self.pending_textarea_navigations.clear();
                self.deferred_textarea_events.clear();
                self.pending_label_defaults.clear();
                self.deferred_label_activation = None;
                self.deferred_label_events.clear();
                ready_default = None;
                completed_tab_default = None;
                completed_radio_default = None;
                completed_textarea_navigation = None;
                completed_label_default = None;
            }

            let snapshot = match update {
                DocumentSnapshotTakeOutcome::Snapshot(snapshot) => Some(snapshot),
                DocumentSnapshotTakeOutcome::Empty
                | DocumentSnapshotTakeOutcome::StaleGeneration { .. }
                | DocumentSnapshotTakeOutcome::Retired => None,
            };
            let Some(font) = font else {
                if snapshot.is_some()
                    || ready_default.is_some()
                    || completed_tab_default.is_some()
                    || completed_radio_default.is_some()
                    || completed_textarea_navigation.is_some()
                    || completed_label_default.is_some()
                {
                    self.error = Some("page update arrived before the demo font was ready".into());
                }
                self.refresh_page_dispatch_diagnostics();
                return;
            };
            let mut redraw = snapshot.is_some();
            if let Some(snapshot) = snapshot {
                self.apply_page_snapshot(snapshot, font);
            }
            let mut replay_tab_events = false;
            if let Some(completed) = completed_tab_default {
                let current = self.model.tab_default_is_current(
                    generation,
                    completed.pending.target,
                    completed.pending.backwards,
                );
                if completed.event_matches && current {
                    if completed.allowed {
                        match self.model.apply_tab_default(
                            generation,
                            completed.pending.target,
                            completed.pending.backwards,
                            font,
                        ) {
                            Ok(applied) => {
                                replay_tab_events = applied;
                                redraw |= applied;
                                if !applied {
                                    self.deferred_tab_events.clear();
                                }
                            }
                            Err(error) => {
                                self.error = Some(error.to_string());
                                self.deferred_tab_events.clear();
                            }
                        }
                    } else {
                        replay_tab_events = true;
                    }
                } else {
                    self.deferred_tab_events.clear();
                }
            }
            let mut replay_radio_events = false;
            if let Some(completed) = completed_radio_default {
                let current = self
                    .model
                    .radio_arrow_default_is_current(generation, completed.pending.target);
                if completed.event_matches && current {
                    if completed.allowed {
                        match self.model.apply_radio_arrow_default(
                            generation,
                            completed.pending.target,
                            completed.pending.key,
                            font,
                        ) {
                            Ok((changed, click)) => {
                                redraw |= changed;
                                replay_radio_events = true;
                                if let Some(click) = click {
                                    let _ = self.submit_page_task_for_generation(generation, click);
                                }
                            }
                            Err(error) => {
                                self.error = Some(error.to_string());
                                self.deferred_radio_events.clear();
                            }
                        }
                    } else {
                        replay_radio_events = true;
                    }
                } else {
                    self.deferred_radio_events.clear();
                }
            }
            let mut replay_textarea_events = false;
            if let Some(completed) = completed_textarea_navigation {
                if completed.event_matches {
                    replay_textarea_events = true;
                } else {
                    self.deferred_textarea_events.clear();
                }
            }
            let mut replay_label_events = false;
            if let Some(completed) = completed_label_default {
                let current = self.model.label_click_default_is_current(
                    generation,
                    completed.pending.label,
                    completed.pending.focused_before,
                );
                if completed.event_matches && current {
                    if completed.allowed {
                        match self.model.apply_label_click_default(
                            generation,
                            completed.pending.label,
                            completed.pending.focused_before,
                            font,
                        ) {
                            Ok(applied) => {
                                redraw |= applied;
                                replay_label_events = true;
                            }
                            Err(error) => {
                                self.error = Some(error.to_string());
                                self.deferred_label_events.clear();
                            }
                        }
                    } else {
                        replay_label_events = true;
                    }
                } else {
                    self.deferred_label_events.clear();
                }
            }
            if let Some(pending) = ready_default {
                if let Some(request) = self
                    .model
                    .current_link_default_request(generation, &pending.request)
                {
                    if let Some(click) = self.model.fixture_script_task(&request) {
                        let _ = self.submit_page_task_for_generation(generation, click);
                    }
                    match self.model.navigate_request(request, font) {
                        Ok(navigated) => {
                            redraw |= navigated;
                            if let Err(error) = self.sync_page_worker() {
                                self.error = Some(error.to_string());
                            }
                        }
                        Err(error) => self.error = Some(error.to_string()),
                    }
                }
            }
            if replay_tab_events {
                self.replay_deferred_tab_events(font);
            }
            if replay_radio_events {
                self.replay_deferred_radio_events(font);
            }
            if replay_textarea_events {
                self.replay_deferred_textarea_events(font);
            }
            self.submit_deferred_label_activation_if_ready();
            if replay_label_events {
                self.replay_deferred_label_events(font);
            }
            self.refresh_page_dispatch_diagnostics();
            self.flush_pending_page_tasks();
            if redraw {
                if let Some(renderer) = self.renderer.as_ref() {
                    renderer.request_redraw();
                }
            }
        }

        fn replay_deferred_tab_events(&mut self, font: &dyn TextMeasurer) {
            while self.pending_tab_defaults.is_empty() {
                let Some(event) = self.deferred_tab_events.pop_front() else {
                    return;
                };
                let was_keyup = matches!(event, PlatformEvent::KeyUp { .. });
                let focused_before = (self.model.chrome_focus, self.model.focus_target());
                let input_generation = self.model.document_generation();
                let effects = match self.model.event(event, font) {
                    Ok(effects) => effects,
                    Err(error) => {
                        self.error = Some(error.to_string());
                        self.deferred_tab_events.clear();
                        return;
                    }
                };
                if let Err(error) = self.sync_page_worker() {
                    self.error = Some(error.to_string());
                    self.deferred_tab_events.clear();
                    return;
                }
                self.submit_page_pointer_effect(input_generation, effects.page_pointer_task);
                self.submit_page_effects(
                    input_generation,
                    effects.page_keydown_task,
                    effects.page_keyup_task,
                    effects.page_task,
                    effects.pending_link_default,
                );
                if self.verify_interactions {
                    self.verification_counters.observe(event);
                }
                if effects.redraw {
                    if let Some(renderer) = self.renderer.as_ref() {
                        renderer.request_redraw();
                    }
                }
                if !self.pending_tab_defaults.is_empty() {
                    return;
                }
                if was_keyup {
                    continue;
                }
                let focused_after = (self.model.chrome_focus, self.model.focus_target());
                if focused_after == focused_before {
                    self.deferred_tab_events.clear();
                    return;
                }
            }
        }

        fn replay_deferred_radio_events(&mut self, font: &dyn TextMeasurer) {
            while self.pending_radio_defaults.is_empty() {
                let Some(event) = self.deferred_radio_events.pop_front() else {
                    return;
                };
                let input_generation = self.model.document_generation();
                let effects = match self.model.event(event, font) {
                    Ok(effects) => effects,
                    Err(error) => {
                        self.error = Some(error.to_string());
                        self.deferred_radio_events.clear();
                        return;
                    }
                };
                if let Err(error) = self.sync_page_worker() {
                    self.error = Some(error.to_string());
                    self.deferred_radio_events.clear();
                    return;
                }
                self.submit_page_pointer_effect(input_generation, effects.page_pointer_task);
                self.submit_page_effects(
                    input_generation,
                    effects.page_keydown_task,
                    effects.page_keyup_task,
                    effects.page_task,
                    effects.pending_link_default,
                );
                if self.verify_interactions {
                    self.verification_counters.observe(event);
                }
                if effects.redraw {
                    if let Some(renderer) = self.renderer.as_ref() {
                        renderer.request_redraw();
                    }
                }
                if !self.pending_radio_defaults.is_empty() {
                    return;
                }
            }
        }

        fn replay_deferred_textarea_events(&mut self, font: &dyn TextMeasurer) {
            while self.pending_textarea_navigations.is_empty() {
                let Some(event) = self.deferred_textarea_events.pop_front() else {
                    return;
                };
                let input_generation = self.model.document_generation();
                let effects = match self.model.event(event, font) {
                    Ok(effects) => effects,
                    Err(error) => {
                        self.error = Some(error.to_string());
                        self.deferred_textarea_events.clear();
                        return;
                    }
                };
                if let Err(error) = self.sync_page_worker() {
                    self.error = Some(error.to_string());
                    self.deferred_textarea_events.clear();
                    return;
                }
                self.submit_page_pointer_effect(input_generation, effects.page_pointer_task);
                self.submit_page_effects(
                    input_generation,
                    effects.page_keydown_task,
                    effects.page_keyup_task,
                    effects.page_task,
                    effects.pending_link_default,
                );
                if self.verify_interactions {
                    self.verification_counters.observe(event);
                }
                if effects.redraw {
                    if let Some(renderer) = self.renderer.as_ref() {
                        renderer.request_redraw();
                    }
                }
                if !self.pending_textarea_navigations.is_empty() {
                    return;
                }
            }
        }

        fn replay_deferred_label_events(&mut self, font: &dyn TextMeasurer) {
            while self.pending_label_defaults.is_empty() && self.deferred_label_activation.is_none()
            {
                let Some(event) = self.deferred_label_events.pop_front() else {
                    return;
                };
                let input_generation = self.model.document_generation();
                let effects = match self.model.event(event, font) {
                    Ok(effects) => effects,
                    Err(error) => {
                        self.error = Some(error.to_string());
                        self.deferred_label_events.clear();
                        return;
                    }
                };
                if let Err(error) = self.sync_page_worker() {
                    self.error = Some(error.to_string());
                    self.deferred_label_events.clear();
                    return;
                }
                self.submit_page_pointer_effect(input_generation, effects.page_pointer_task);
                self.submit_page_effects(
                    input_generation,
                    effects.page_keydown_task,
                    effects.page_keyup_task,
                    effects.page_task,
                    effects.pending_link_default,
                );
                if self.verify_interactions {
                    self.verification_counters.observe(event);
                }
                if effects.redraw {
                    if let Some(renderer) = self.renderer.as_ref() {
                        renderer.request_redraw();
                    }
                }
                if !self.pending_label_defaults.is_empty()
                    || self.deferred_label_activation.is_some()
                {
                    return;
                }
            }
        }

        fn refresh_page_dispatch_diagnostics(&mut self) {
            let Some(generation) = self.model.document_generation() else {
                return;
            };
            let Some(diagnostics) = self
                .page_worker
                .as_ref()
                .filter(|worker| worker.generation == generation)
                .map(|worker| worker.worker.dispatch_diagnostics())
            else {
                return;
            };
            self.set_dispatch_diagnostics(diagnostics);
        }

        fn set_dispatch_diagnostics(&mut self, diagnostics: PageDispatchDiagnostics) {
            if self.dispatch_diagnostics == diagnostics {
                return;
            }
            self.dispatch_diagnostics = diagnostics;
            self.refresh_window_title();
        }

        fn refresh_window_title(&self) {
            if let Some(window) = self.window.as_ref() {
                window.set_title(&interactive_demo_window_title(
                    self.verify_interactions,
                    self.dispatch_diagnostics,
                    self.model.navigation.location().page,
                ));
            }
        }

        #[cfg(test)]
        fn take_page_snapshot(&self) -> Option<DocumentSnapshot> {
            let generation = self.model.document_generation()?;
            let worker = self
                .page_worker
                .as_ref()
                .filter(|worker| worker.generation == generation)?;
            let DocumentSnapshotTakeOutcome::Snapshot(snapshot) =
                worker.worker.take_snapshot(generation)
            else {
                return None;
            };
            Some(snapshot)
        }

        fn apply_page_snapshot(&mut self, snapshot: DocumentSnapshot, font: &dyn TextMeasurer) {
            match self.model.apply_snapshot(snapshot, font) {
                Ok(SnapshotApplyOutcome::Applied) => {}
                Ok(SnapshotApplyOutcome::StaleGeneration | SnapshotApplyOutcome::StaleRevision) => {
                }
                Err(error) => self.error = Some(error.to_string()),
            }
        }

        fn print_verification_targets(&self) {
            let scroll_offset = self.model.scroll_offset;
            eprintln!(
                "verify targets are logical window points; current scroll offset is ({:.1}, {:.1})",
                scroll_offset.x, scroll_offset.y
            );
            for (index, region) in self.model.scene.link_hit_regions().iter().enumerate() {
                eprintln!(
                    "verify target link[{index}] href={:?} x={:.1} y={:.1}",
                    region.target,
                    region.rect.origin.x + region.rect.size.width * 0.5 - scroll_offset.x,
                    region.rect.origin.y + region.rect.size.height * 0.5 - scroll_offset.y
                        + CHROME_HEIGHT,
                );
            }
            if let Some(region) = self.model.scene.image_hit_regions().first() {
                eprintln!(
                    "verify target image x={:.1} y={:.1}",
                    region.rect.origin.x + region.rect.size.width * 0.5 - scroll_offset.x,
                    region.rect.origin.y + region.rect.size.height * 0.5 - scroll_offset.y
                        + CHROME_HEIGHT,
                );
            }
            if let Some(region) = self.model.scene.text_hit_regions().first() {
                eprintln!(
                    "verify target text x={:.1} y={:.1}",
                    region.rect.origin.x + region.rect.size.width * 0.5 - scroll_offset.x,
                    region.rect.origin.y + region.rect.size.height * 0.5 - scroll_offset.y
                        + CHROME_HEIGHT,
                );
            }
        }
    }

    pub fn run() -> Result<(), Box<dyn Error>> {
        let verify_interactions = std::env::args().any(|arg| arg == "--verify-interactions");
        let mut application = InteractiveDemo {
            verify_interactions,
            ..InteractiveDemo::default()
        };
        if verify_interactions {
            eprintln!(
                "interaction verification is enabled; move, click and drag at the printed logical targets. Use PageUp/PageDown to scroll by one viewport and Tab/Enter to focus and activate links. Each pointer event reports native/logical coordinates, topmost hit, controller outcomes and redraw/rebuild counters."
            );
        }
        let result = MacApplication.run_native(&mut application);
        if let Some(error) = application.error {
            return Err(std::io::Error::other(error).into());
        }
        result?;
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::{
            RenderInstallOptions, SINGLE_SELECT_ARROW_OVERLAY_INDEX, SINGLE_SELECT_FACE_FONT_SIZE,
            SINGLE_SELECT_LABEL_MAX_BYTES, SINGLE_SELECT_LABEL_OVERLAY_INDEX,
        };
        use acro_browser::{
            BrowserKey, BrowserTask, BrowserTaskEvent, DocumentSnapshot, DocumentSnapshotLimits,
            KeyboardActivationKey, PageDispatchDiagnostics, PageTaskDispatchOutcome, PageWorker,
            PageWorkerDispatchResult, PageWorkerExit, PageWorkerSnapshotWaitOutcome,
            PageWorkerSubmitOutcome,
        };
        use acro_engine::{
            render_document_with_linked_stylesheets_and_images, render_html_with_images,
        };
        use acro_foundation::{INLINE_TEXT_INPUT_CAPACITY_BYTES, InlineUtf8, NodeId};
        use acro_geometry::{CornerMask, Point, Rect, Size};
        use acro_interaction::{NavigationRequest, PageZoomAnchorPolicy, PageZoomPolicy};
        use acro_layout::TextMeasurer;
        use acro_paint::{DisplayCommand, HitTestItem};
        use acro_platform::{
            ApplicationHandler, KeyboardKey, PlatformEvent, PointerButton, SurfaceMetrics, WindowId,
        };
        use acro_scene::Scene;
        use acro_script::{ClickEventDetail, ScriptError, ScriptLimits, ScriptValue};
        use acro_style::Color;
        use std::collections::VecDeque;
        use std::sync::Arc;
        use std::time::Duration;
        use unicode_segmentation::UnicodeSegmentation;

        const BLOCK_SCROLLBAR_CAPTURE_HTML: &str = "<div id='port' style='width:180px;height:48px;overflow-y:auto'><div style='height:48px'>one</div><div style='height:48px'>two</div><div style='height:48px'>three</div><div style='height:48px'>four</div><div style='height:48px'>five</div></div><div style='height:600px'>page overflow</div>";

        use super::{
            ADDRESS_CARET_WIDTH, CHROME_CONTROLS, CHROME_HEIGHT, ChromeControl, DemoInputOutcome,
            DemoModel, Document, FixtureAddressEditor, FixtureLocation, FixtureNavigationError,
            FixtureNavigator, FixturePage, INDEX_HTML, InteractiveDemo, LivePageWorker,
            MAX_ADDRESS_INPUT_BYTES, MacWindowHandler, PRIMARY_DOUBLE_CLICK_THRESHOLDS,
            PageFocusCandidate, PageFocusKind, PendingLabelDefault, PendingLinkDefault,
            PendingRadioDefault, PendingTabDefault, PendingTextareaNavigation,
            PrimaryDoubleClickThresholds, RecentPrimaryClick, SCROLLBAR_THIN_THICKNESS,
            SnapshotApplyOutcome, VerificationCounters, ZOOM_GROUP_RIGHT_INSET, browser_key,
            element_with_id, event_kind, fixture_image_resources, hit_text_input_caret,
            interactive_demo_window_title, primary_double_click_matches, resolve_fixture_href,
            take_completed_label_default, take_completed_radio_default, take_completed_tab_default,
            take_completed_textarea_navigation, take_ready_link_default, unicode_word_range_at,
            verification_pointer_details, verification_targets_changed,
        };

        struct TestMeasurer;

        impl TextMeasurer for TestMeasurer {
            fn measure(&self, text: &str, font_size: f32) -> Size {
                Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
            }

            fn measure_unshaped_styled(
                &self,
                text: &str,
                font_size: f32,
                _font_weight: u16,
                _italic: bool,
            ) -> Size {
                Size::new(text.chars().count() as f32 * 8.0, font_size)
            }

            fn measure_unshaped_caret_advance(
                &self,
                text: &str,
                byte_offset: usize,
                _font_size: f32,
                _font_weight: u16,
                _italic: bool,
            ) -> f32 {
                let Some(prefix) = text.get(..byte_offset) else {
                    return 0.0;
                };
                let advance = prefix.chars().count() as f32 * 8.0;
                if prefix.ends_with('T') && text[byte_offset..].starts_with('o') {
                    advance - 2.0
                } else {
                    advance
                }
            }
        }

        fn metrics(height: f32) -> SurfaceMetrics {
            metrics_with_width(420.0, height)
        }

        fn metrics_with_width(width: f32, height: f32) -> SurfaceMetrics {
            SurfaceMetrics {
                logical_size: Size::new(width, height),
                scale_factor: 1.0,
            }
        }

        fn rendered_model(height: f32) -> DemoModel {
            let mut model = DemoModel::default();
            model
                .event(
                    PlatformEvent::Resized {
                        window: WindowId::new(1),
                        metrics: metrics(height),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
        }

        fn rendered_model_at(location: FixtureLocation, height: f32) -> DemoModel {
            let mut model = DemoModel::default();
            assert!(model.navigation.navigate(location));
            model
                .event(
                    PlatformEvent::Resized {
                        window: WindowId::new(1),
                        metrics: metrics(height),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
        }

        fn rendered_model_with_bidirectional_history(height: f32) -> DemoModel {
            let mut model = DemoModel::default();
            assert!(model.navigation.navigate(FixtureLocation {
                page: FixturePage::Index,
                fragment: Some("picture".into()),
            }));
            assert!(model.navigation.navigate(FixtureLocation {
                page: FixturePage::Details,
                fragment: None,
            }));
            assert!(model.navigation.back());
            model
                .event(
                    PlatformEvent::Resized {
                        window: WindowId::new(1),
                        metrics: metrics(height),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.navigation.can_go_back());
            assert!(model.navigation.can_go_forward());
            model
        }

        fn rendered_model_with_html(html: &str, height: f32) -> DemoModel {
            let mut model = DemoModel::default();
            let surface_metrics = metrics(height);
            let viewport = surface_metrics.logical_viewport();
            let generation = model.navigation.generation();
            model.metrics = Some(surface_metrics);
            model.document_generation = Some(generation);
            let output = render_html_with_images(
                html,
                viewport,
                &TestMeasurer,
                &fixture_image_resources().unwrap(),
            )
            .unwrap();
            model.install_render_output(
                output,
                viewport,
                generation,
                RenderInstallOptions::default(),
            );
            model
        }

        fn rendered_model_with_html_and_bidirectional_history(
            html: &str,
            height: f32,
        ) -> DemoModel {
            let mut model = DemoModel::default();
            assert!(model.navigation.navigate(FixtureLocation {
                page: FixturePage::Index,
                fragment: Some("picture".into()),
            }));
            assert!(model.navigation.navigate(FixtureLocation {
                page: FixturePage::Details,
                fragment: None,
            }));
            assert!(model.navigation.back());
            let surface_metrics = metrics(height);
            let viewport = surface_metrics.logical_viewport();
            let generation = model.navigation.generation();
            model.metrics = Some(surface_metrics);
            model.document_generation = Some(generation);
            let output = render_html_with_images(
                html,
                viewport,
                &TestMeasurer,
                &fixture_image_resources().unwrap(),
            )
            .unwrap();
            model.install_render_output(
                output,
                viewport,
                generation,
                RenderInstallOptions::default(),
            );
            assert!(model.navigation.can_go_back());
            assert!(model.navigation.can_go_forward());
            model
        }

        fn textarea_scroll_region(
            model: &DemoModel,
            target: acro_foundation::NodeId,
        ) -> acro_layout::TextareaScrollHitRegion {
            let rect = model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match *item {
                    HitTestItem::Box { node, rect, .. } if node == target => Some(rect),
                    _ => None,
                })
                .expect("the textarea has a scene box");
            model
                .scene
                .hit_test_textarea_scroll_region(
                    Point::new(
                        rect.origin.x + rect.size.width * 0.5,
                        rect.origin.y + rect.size.height * 0.5,
                    ),
                    Point::default(),
                )
                .copied()
                .filter(|region| region.node == target)
                .expect("textarea scroll metadata is present")
        }

        fn test_window_position_for_page_point(model: &DemoModel, page_position: Point) -> Point {
            let viewport = model.content_viewport(model.metrics.expect("surface metrics exist"));
            Point::new(
                viewport.content_rect.origin.x
                    + (page_position.x - viewport.scroll_offset.x) * viewport.page_scale,
                viewport.content_rect.origin.y
                    + (page_position.y - viewport.scroll_offset.y) * viewport.page_scale,
            )
        }

        fn start_block_scrollbar_thumb_drag(model: &mut DemoModel) -> Point {
            model.test_page_coordinates = false;
            let port = model
                .scene
                .block_scroll_ports()
                .first()
                .copied()
                .expect("the fixture has a block scrollport");
            let hover_page_position = Point::new(
                port.viewport_rect.origin.x + port.viewport_rect.size.width - 2.0,
                port.viewport_rect.origin.y + 4.0,
            );
            let hover_position = test_window_position_for_page_point(model, hover_page_position);
            model
                .update_hover_at(hover_position, &TestMeasurer)
                .unwrap();
            let thumb = model
                .scene
                .scrollbar_overlays()
                .nth(1)
                .expect("the hovered block scrollbar thumb is visible")
                .rect;
            let pointer_position = test_window_position_for_page_point(
                model,
                Point::new(
                    thumb.origin.x + thumb.size.width * 0.5,
                    thumb.origin.y + thumb.size.height * 0.5,
                ),
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: pointer_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.scrollbar_pointer_captured);
            assert!(model.block_scrollbar_drag.is_some());
            pointer_position
        }

        fn install_test_document_snapshot(model: &mut DemoModel) {
            let (generation, document) = model
                .retained_document
                .as_ref()
                .expect("the rendered document is present");
            let generation = *generation;
            let document = document.clone();
            let viewport = model
                .metrics
                .expect("surface metrics exist")
                .logical_viewport();
            let images = fixture_image_resources().unwrap();
            let output =
                super::render_document_with_linked_stylesheets_and_images_with_interaction_state(
                    document,
                    &[],
                    model.layout_viewport(viewport),
                    &TestMeasurer,
                    &images,
                    acro_style::StyleInteractionState {
                        hover_target: model.hover_target,
                        focus_target: model.focus_target(),
                        active_target: model.active_style_target(),
                        target_target: model.rendered_target_target,
                    },
                )
                .unwrap();
            model.install_render_output(
                output,
                viewport,
                generation,
                super::RenderInstallOptions {
                    preserve_interactions: true,
                    ..super::RenderInstallOptions::default()
                },
            );
            model.update_scrollbar_overlays(&TestMeasurer);
        }

        #[test]
        fn textarea_scrollbar_overlay_appears_on_hover_and_uses_css_appearance() {
            let mut model = rendered_model_with_html(
                "<style>textarea:hover{color:green}</style><textarea id='scroll-target' style='width:200px;height:36px;scrollbar-width:thin;scrollbar-color:#112233 #445566'>one\ntwo\nthree\nfour\nfive\nsix</textarea>",
                400.0,
            );
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the textarea fixture is present");
            assert_eq!(model.scene.resource_stats().scrollbar_overlay_count, 0);

            let target_rect = model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match *item {
                    HitTestItem::Box { node, rect, .. } if node == target => Some(rect),
                    _ => None,
                })
                .expect("the textarea has a scene box");
            let sample = Point::new(
                target_rect.origin.x + target_rect.size.width * 0.5,
                target_rect.origin.y + target_rect.size.height * 0.5,
            );
            let region = *model
                .scene
                .hit_test_textarea_scroll_region(sample, Point::default())
                .expect("textarea scroll metadata is hit-testable");
            assert!(region.total_visual_line_count > region.visible_line_count);
            let page_position = Point::new(
                region.content_rect.origin.x + region.content_rect.size.width - 2.0,
                region.content_rect.origin.y + region.content_rect.size.height * 0.5,
            );
            let viewport = model.content_viewport(model.metrics.unwrap());
            let window_position = Point::new(
                viewport.content_rect.origin.x
                    + (page_position.x - viewport.scroll_offset.x) * viewport.page_scale,
                viewport.content_rect.origin.y
                    + (page_position.y - viewport.scroll_offset.y) * viewport.page_scale,
            );
            assert_eq!(
                model
                    .scene
                    .hit_test_textarea_scroll_region(page_position, Point::default())
                    .map(|region| region.node),
                Some(target)
            );
            assert_eq!(model.element_hover_target(window_position), Some(target));
            let generation_before_hover = model.scene.generation();
            let effects = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: page_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            let overlays = model.scene.scrollbar_overlays().collect::<Vec<_>>();
            assert_eq!(overlays.len(), 2);
            assert!(model.scene.generation() > generation_before_hover);
            assert!(effects.redraw);
            assert_eq!(overlays[0].color, Color::rgb(0x44, 0x55, 0x66));
            assert_eq!(overlays[1].color, Color::rgb(0x11, 0x22, 0x33));
            assert_eq!(overlays[0].clip_context_id, overlays[1].clip_context_id);
            assert_eq!(
                overlays[0].clip_context_id,
                model.scene.clip_context_id_for_node(target).unwrap()
            );
            assert_eq!(overlays[0].rect.size.width, SCROLLBAR_THIN_THICKNESS);
            assert!(overlays[1].rect.size.height < overlays[0].rect.size.height);
            let thumb_before_scroll = overlays[1].rect;
            let scroll = model
                .textarea_scroll_task(window_position, 16.0, &TestMeasurer)
                .expect("the overflowing textarea accepts a visual-row scroll");
            model.apply_accepted_textarea_scroll(scroll);
            assert!(model.update_scrollbar_overlays(&TestMeasurer));
            let thumb_after_scroll = model
                .scene
                .scrollbar_overlays()
                .nth(1)
                .expect("the scrollbar thumb remains present")
                .rect;
            assert!(thumb_after_scroll.origin.y > thumb_before_scroll.origin.y);

            model
                .event(
                    PlatformEvent::PointerLeft {
                        window: WindowId::new(1),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.scene.resource_stats().scrollbar_overlay_count, 0);
        }

        #[test]
        fn textarea_scrollbar_thumb_reaches_track_end_at_maximum_visual_row() {
            let mut model = rendered_model_with_html(
                "<textarea id='scroll-target' style='width:200px;height:31px;line-height:20px'>one\ntwo\nthree\nfour\nfive\nsix</textarea>",
                400.0,
            );
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the textarea fixture is present");
            let box_rect = model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match *item {
                    HitTestItem::Box { node, rect, .. } if node == target => Some(rect),
                    _ => None,
                })
                .expect("the textarea has a scene box");
            let region = model
                .scene
                .hit_test_textarea_scroll_region(
                    Point::new(
                        box_rect.origin.x + box_rect.size.width * 0.5,
                        box_rect.origin.y + box_rect.size.height * 0.5,
                    ),
                    Point::default(),
                )
                .copied()
                .filter(|region| region.node == target)
                .expect("textarea scroll metadata is present");
            assert_eq!(region.line_height, 20.0);
            assert_ne!(region.content_rect.size.height % region.line_height, 0.0);

            let sample = Point::new(
                region.content_rect.origin.x + region.content_rect.size.width * 0.5,
                region.content_rect.origin.y + region.content_rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: sample,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(region.total_visual_line_count > region.visible_line_count);
            let maximum_top_visual_line =
                region.total_visual_line_count - region.visible_line_count;
            model.apply_accepted_textarea_scroll(BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines: maximum_top_visual_line as f32,
                maximum_top_visual_line: maximum_top_visual_line as u32,
            });
            assert!(model.update_scrollbar_overlays(&TestMeasurer));

            let mut overlays = model.scene.scrollbar_overlays();
            let track = overlays
                .next()
                .expect("the scrollbar track is present")
                .rect;
            let thumb = overlays
                .next()
                .expect("the scrollbar thumb is present")
                .rect;
            assert!(
                ((thumb.origin.y + thumb.size.height) - (track.origin.y + track.size.height)).abs()
                    <= 0.01
            );
        }

        #[test]
        fn textarea_scrollbar_track_click_keeps_focus_caret_and_page_scroll() {
            let mut model = rendered_model_with_html(
                "<style>textarea:focus{color:blue}</style><textarea id='scroll-target' style='width:220px;height:40px'>one\ntwo\nthree\nfour\nfive\nsix\nseven\neight</textarea>",
                800.0,
            );
            model.test_page_coordinates = false;
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the textarea fixture is present");
            model
                .keyboard
                .set_focused_target(&model.scene, Some(target));
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_text_input_selection_offsets(target, 1, 4)
                .unwrap();
            model
                .apply_pending_interaction_restyle(&TestMeasurer)
                .unwrap();
            let region = textarea_scroll_region(&model, target);
            let scrollbar = model
                .textarea_scrollbar_metrics(region, &TestMeasurer)
                .expect("the overflowing textarea exposes scrollbar geometry");
            let track = scrollbar.geometry.track();
            let thumb = scrollbar.geometry.thumb();
            let click_page_position = Point::new(
                track.origin.x + track.size.width * 0.5,
                track.origin.y + track.size.height - 1.0,
            );
            assert!(!thumb.contains(click_page_position));
            let click_position = test_window_position_for_page_point(&model, click_page_position);
            let selection_before = model
                .retained_document
                .as_ref()
                .unwrap()
                .1
                .text_input_selection_range(target);
            let caret_before = model
                .retained_document
                .as_ref()
                .unwrap()
                .1
                .text_input_caret_offset(target);
            let page_scroll_before = model.scroll_offset;

            let down = model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: click_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(model.scrollbar_pointer_captured);
            assert!(down.page_pointer_task.is_none());
            let Some(BrowserTaskEvent::TextareaScroll {
                target: scroll_target,
                delta_visual_lines,
                maximum_top_visual_line,
            }) = down.page_task
            else {
                panic!("a track click should queue an internal textarea scroll");
            };
            assert_eq!(scroll_target, target);
            assert!(delta_visual_lines > 0.0);
            assert!(maximum_top_visual_line > 0);
            assert_eq!(model.focus_target(), Some(target));
            assert_eq!(
                model
                    .retained_document
                    .as_ref()
                    .unwrap()
                    .1
                    .text_input_selection_range(target),
                selection_before
            );
            assert_eq!(
                model
                    .retained_document
                    .as_ref()
                    .unwrap()
                    .1
                    .text_input_caret_offset(target),
                caret_before
            );

            model.apply_accepted_textarea_scroll(down.page_task.unwrap());
            assert!(
                model
                    .textarea_scroll_projection
                    .get(&target)
                    .is_some_and(|(_, scroll_top)| *scroll_top > 0.0)
            );
            assert_eq!(model.scroll_offset, page_scroll_before);
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: click_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(release.page_task.is_none());
            assert!(!model.scrollbar_pointer_captured);
            assert_eq!(model.focus_target(), Some(target));
        }

        #[test]
        fn textarea_scrollbar_thumb_drag_captures_through_exit_and_release() {
            let mut model = rendered_model_with_html(
                "<style>textarea:focus{color:blue}</style><textarea id='scroll-target' style='width:220px;height:40px'>one\ntwo\nthree\nfour\nfive\nsix\nseven\neight</textarea>",
                800.0,
            );
            model.test_page_coordinates = false;
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the textarea fixture is present");
            model
                .keyboard
                .set_focused_target(&model.scene, Some(target));
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_text_input_selection_offsets(target, 1, 4)
                .unwrap();
            model
                .apply_pending_interaction_restyle(&TestMeasurer)
                .unwrap();
            let region = textarea_scroll_region(&model, target);
            let scrollbar = model
                .textarea_scrollbar_metrics(region, &TestMeasurer)
                .expect("the overflowing textarea exposes scrollbar geometry");
            let track = scrollbar.geometry.track();
            let thumb = scrollbar.geometry.thumb();
            let thumb_page_position = Point::new(
                thumb.origin.x + thumb.size.width * 0.5,
                thumb.origin.y + thumb.size.height * 0.5,
            );
            let thumb_position = test_window_position_for_page_point(&model, thumb_page_position);
            let page_scroll_before = model.scroll_offset;
            let selection_before = model
                .retained_document
                .as_ref()
                .unwrap()
                .1
                .text_input_selection_range(target);
            let caret_before = model
                .retained_document
                .as_ref()
                .unwrap()
                .1
                .text_input_caret_offset(target);
            let down = model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: thumb_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.textarea_scrollbar_drag.is_some());
            assert!(down.page_task.is_none());
            assert!(down.page_pointer_task.is_none());

            let travel = track.size.height - thumb.size.height;
            let midpoint = Point::new(thumb_page_position.x, thumb_page_position.y + travel * 0.5);
            let midpoint_position = test_window_position_for_page_point(&model, midpoint);
            let moved = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: midpoint_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.scrollbar_pointer_captured);
            assert!(moved.page_pointer_task.is_none());
            let Some(BrowserTaskEvent::TextareaScroll {
                target: scroll_target,
                delta_visual_lines,
                ..
            }) = moved.page_task
            else {
                panic!("thumb movement should queue an internal textarea scroll");
            };
            assert_eq!(scroll_target, target);
            assert!(delta_visual_lines > 0.0);
            let accepted_scroll = moved.page_task.unwrap();
            model.apply_accepted_textarea_scroll(accepted_scroll);
            let BrowserTaskEvent::TextareaScroll {
                delta_visual_lines,
                maximum_top_visual_line,
                ..
            } = accepted_scroll
            else {
                unreachable!("the accepted event was matched as an internal scroll");
            };
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .scroll_textarea_visual_lines_by(
                    target,
                    delta_visual_lines,
                    maximum_top_visual_line as usize,
                )
                .unwrap();
            install_test_document_snapshot(&mut model);
            model.update_scrollbar_overlays(&TestMeasurer);
            let thumb_after_move = model
                .scene
                .scrollbar_overlays()
                .nth(1)
                .expect("the dragged thumb remains rendered")
                .rect;
            assert!(thumb_after_move.origin.y > thumb.origin.y);

            model
                .event(
                    PlatformEvent::PointerLeft {
                        window: WindowId::new(1),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.scrollbar_pointer_captured);
            assert!(model.textarea_scrollbar_drag.is_some());
            let end_position = Point::new(thumb_page_position.x, thumb_page_position.y + travel);
            let end_window_position = test_window_position_for_page_point(&model, end_position);
            let reentered = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: end_window_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(reentered.page_pointer_task.is_none());
            let Some(BrowserTaskEvent::TextareaScroll {
                target: scroll_target,
                delta_visual_lines,
                maximum_top_visual_line,
            }) = reentered.page_task
            else {
                panic!("a captured thumb should continue moving after pointer re-entry");
            };
            assert_eq!(scroll_target, target);
            assert!(delta_visual_lines > 0.0);
            model.apply_accepted_textarea_scroll(reentered.page_task.unwrap());
            assert!(model.update_scrollbar_overlays(&TestMeasurer));
            let thumb_at_end = model
                .scene
                .scrollbar_overlays()
                .nth(1)
                .expect("the captured thumb remains rendered")
                .rect;
            let track_at_end = model
                .scene
                .scrollbar_overlays()
                .next()
                .expect("the captured track remains rendered")
                .rect;
            assert_eq!(maximum_top_visual_line, scrollbar.maximum_top_visual_line);
            assert!(
                ((thumb_at_end.origin.y + thumb_at_end.size.height)
                    - (track_at_end.origin.y + track_at_end.size.height))
                    .abs()
                    <= 0.01
            );

            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: end_window_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(release.page_task.is_none());
            assert!(!model.scrollbar_pointer_captured);
            assert!(model.textarea_scrollbar_drag.is_none());
            assert_eq!(model.focus_target(), Some(target));
            assert_eq!(model.scroll_offset, page_scroll_before);
            assert_eq!(
                model
                    .retained_document
                    .as_ref()
                    .unwrap()
                    .1
                    .text_input_selection_range(target),
                selection_before
            );
            assert_eq!(
                model
                    .retained_document
                    .as_ref()
                    .unwrap()
                    .1
                    .text_input_caret_offset(target),
                caret_before
            );
        }

        #[test]
        fn textarea_scrollbar_overlay_clears_when_capture_releases_outside() {
            let mut model = rendered_model_with_html(
                "<textarea id='scroll-target' style='width:220px;height:40px'>one\ntwo\nthree\nfour\nfive\nsix\nseven\neight</textarea>",
                800.0,
            );
            model.test_page_coordinates = false;
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the textarea fixture is present");
            let region = textarea_scroll_region(&model, target);
            let scrollbar = model
                .textarea_scrollbar_metrics(region, &TestMeasurer)
                .expect("the overflowing textarea exposes scrollbar geometry");
            let thumb = scrollbar.geometry.thumb();
            let thumb_position = test_window_position_for_page_point(
                &model,
                Point::new(
                    thumb.origin.x + thumb.size.width * 0.5,
                    thumb.origin.y + thumb.size.height * 0.5,
                ),
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: thumb_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.textarea_scrollbar_capture_active);

            model
                .event(
                    PlatformEvent::PointerLeft {
                        window: WindowId::new(1),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.scene.scrollbar_overlays().count(), 2);

            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: Point::new(-1.0, -1.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(release.redraw);
            assert!(!model.scrollbar_pointer_captured);
            assert!(!model.textarea_scrollbar_capture_active);
            assert!(model.scene.scrollbar_overlays().next().is_none());
        }

        #[test]
        fn textarea_scrollbar_drag_drops_tasks_after_document_revision_changes() {
            let mut model = rendered_model_with_html(
                "<textarea id='scroll-target' style='width:220px;height:40px'>one\ntwo\nthree\nfour\nfive\nsix\nseven\neight</textarea>",
                800.0,
            );
            model.test_page_coordinates = false;
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the textarea fixture is present");
            let region = textarea_scroll_region(&model, target);
            let scrollbar = model
                .textarea_scrollbar_metrics(region, &TestMeasurer)
                .expect("the overflowing textarea exposes scrollbar geometry");
            let thumb = scrollbar.geometry.thumb();
            let start_page_position = Point::new(
                thumb.origin.x + thumb.size.width * 0.5,
                thumb.origin.y + thumb.size.height * 0.5,
            );
            let start_position = test_window_position_for_page_point(&model, start_page_position);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: start_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.textarea_scrollbar_drag.is_some());

            let maximum_top = scrollbar.maximum_top_visual_line as usize;
            assert!(maximum_top > 0);
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .scroll_textarea_visual_lines_by(target, 1.0, maximum_top)
                .unwrap();
            let page_scroll_before = model.scroll_offset;
            let moved_position = test_window_position_for_page_point(
                &model,
                Point::new(
                    start_page_position.x,
                    start_page_position.y + thumb.size.height,
                ),
            );
            let moved = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: moved_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.scrollbar_pointer_captured);
            assert!(moved.page_task.is_none());
            assert!(moved.page_pointer_task.is_none());
            assert_eq!(model.scroll_offset, page_scroll_before);

            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: moved_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(release.page_task.is_none());
            assert!(!model.scrollbar_pointer_captured);
            assert!(model.textarea_scrollbar_drag.is_none());
        }

        #[test]
        fn textarea_scrollbar_overlay_respects_scrollbar_width_none() {
            let mut model = rendered_model_with_html(
                "<textarea id='scroll-target' rows='1' cols='8' style='scrollbar-width:none'>one\ntwo\nthree</textarea>",
                400.0,
            );
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the textarea fixture is present");
            let rect = model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match *item {
                    HitTestItem::Box { node, rect, .. } if node == target => Some(rect),
                    _ => None,
                })
                .expect("the textarea has a scene box");
            let page_position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );

            model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: page_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(model.scene.resource_stats().scrollbar_overlay_count, 0);
        }

        #[test]
        fn textarea_auto_scrollbar_stays_hidden_without_vertical_overflow() {
            let mut model = rendered_model_with_html(
                "<textarea id='scroll-target' rows='3' cols='8'>one\ntwo</textarea>",
                400.0,
            );
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the textarea fixture is present");
            let rect = model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match *item {
                    HitTestItem::Box { node, rect, .. } if node == target => Some(rect),
                    _ => None,
                })
                .expect("the textarea has a scene box");
            let page_position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );

            model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: page_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(model.scene.resource_stats().scrollbar_overlay_count, 0);
        }

        #[test]
        fn viewport_scrollbar_feedback_uses_root_css_width_and_colors() {
            let mut model = rendered_model_with_html(
                "<!doctype html><html><head><style>html { scrollbar-width: thin; scrollbar-color: #112233 #445566; }</style></head><body><div style='height: 1000px'></div></body></html>",
                400.0,
            );
            model.update_chrome_feedback();

            let feedback = model.scene.viewport_feedback_rects();
            let track = feedback
                .iter()
                .find(|(rect, color)| {
                    rect.origin == Point::new(414.0, CHROME_HEIGHT)
                        && rect.size.width == SCROLLBAR_THIN_THICKNESS
                        && *color == Color::rgb(68, 85, 102)
                })
                .expect("root CSS styles the viewport scrollbar track");
            assert!(track.0.size.height > 0.0);
            assert!(feedback.iter().any(|(rect, color)| {
                rect.size.width == SCROLLBAR_THIN_THICKNESS && *color == Color::rgb(17, 34, 51)
            }));

            let mut hidden = rendered_model_with_html(
                "<!doctype html><html style='scrollbar-width: none'><body><div style='height: 1000px'></div></body></html>",
                400.0,
            );
            assert!(
                hidden
                    .scene
                    .viewport_feedback_rects()
                    .iter()
                    .all(|(rect, _)| rect.origin.y < CHROME_HEIGHT)
            );
            hidden
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(0.0, 40.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(hidden.scroll_offset.y > 0.0);
        }

        #[test]
        fn body_overflow_propagates_to_independent_viewport_axes() {
            let mut model = rendered_model_with_html(
                "<!doctype html><html><body style='overflow-x:hidden;overflow-y:scroll'><div style='width:1200px;height:1200px'></div></body></html>",
                800.0,
            );
            let metrics = model.metrics.unwrap();
            let layout = model.viewport_scrollbar_layout(metrics).unwrap();
            assert!(layout.max_scroll_offset.x > 0.0);
            assert!(layout.horizontal.is_none());
            assert!(layout.vertical.is_some());

            model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(120.0, 80.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.scroll_offset.x, 0.0);
            assert_eq!(model.scroll_offset.y, 80.0);
        }

        #[test]
        fn root_hidden_overflow_suppresses_direct_page_scroll_and_bars() {
            let mut model = rendered_model_with_html(
                "<!doctype html><html style='overflow:hidden'><body><div style='width:1200px;height:1200px'></div></body></html>",
                800.0,
            );
            let metrics = model.metrics.unwrap();
            let layout = model.viewport_scrollbar_layout(metrics).unwrap();
            assert!(layout.horizontal.is_none());
            assert!(layout.vertical.is_none());

            model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(120.0, 80.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::PageDown,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.scroll_offset, Point::default());
        }

        #[test]
        fn root_scroll_overflow_keeps_empty_axis_track_visible() {
            let model = rendered_model_with_html(
                "<!doctype html><html style='overflow-y:scroll'><body><div style='height:20px'></div></body></html>",
                800.0,
            );
            let layout = model
                .viewport_scrollbar_layout(model.metrics.unwrap())
                .unwrap();
            let vertical = layout
                .vertical
                .expect("scroll keeps its vertical track visible");
            assert_eq!(vertical.max_scroll_offset(), 0.0);
            assert_eq!(vertical.thumb(), vertical.track());
            assert!(layout.horizontal.is_none());
        }

        #[test]
        fn viewport_scrollbar_track_click_and_thumb_drag_scroll_without_page_rebuild() {
            let mut model = DemoModel {
                metrics: Some(metrics(480.0)),
                content_height: 1200.0,
                test_page_coordinates: false,
                ..DemoModel::default()
            };
            let viewport = model.metrics.unwrap();
            let geometry = model
                .viewport_scrollbar_layout(viewport)
                .unwrap()
                .vertical
                .unwrap();
            let track_click = Point::new(
                geometry.track().origin.x + geometry.track().size.width * 0.5,
                CHROME_HEIGHT + geometry.thumb().origin.y + geometry.thumb().size.height + 10.0,
            );
            let rebuilds = model.pipeline_rebuild_count;
            model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: track_click,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.scroll_offset.y, geometry.page_extent());
            assert_eq!(model.pipeline_rebuild_count, rebuilds);
            assert!(model.scrollbar_pointer_captured);
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: track_click,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(release.page_pointer_task.is_none());
            assert!(!model.scrollbar_pointer_captured);

            model.scroll_offset.y = 0.0;
            let geometry = model
                .viewport_scrollbar_layout(viewport)
                .unwrap()
                .vertical
                .unwrap();
            let thumb_center = Point::new(
                geometry.thumb().origin.x + geometry.thumb().size.width * 0.5,
                CHROME_HEIGHT + geometry.thumb().origin.y + geometry.thumb().size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: thumb_center,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.scrollbar_drag.is_some());
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: Point::new(thumb_center.x, thumb_center.y + 50.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.scroll_offset.y > 0.0);
            assert_eq!(model.pipeline_rebuild_count, rebuilds);
            model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: Point::new(thumb_center.x, thumb_center.y + 50.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.scrollbar_drag.is_none());
        }

        #[test]
        fn horizontal_page_scroll_clamps_after_resize_and_preserves_zoom_anchor() {
            let mut model = rendered_model_with_html(
                "<!doctype html><html><body><div style='width:1200px;height:80px'></div></body></html>",
                800.0,
            );
            let initial_viewport = model.metrics.unwrap();
            assert!(model.content_width > initial_viewport.logical_viewport().width);
            let initial_layout = model.viewport_scrollbar_layout(initial_viewport).unwrap();
            let horizontal = initial_layout.horizontal.unwrap();
            let rebuilds = model.pipeline_rebuild_count;

            let scrolled = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(10_000.0, 0.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(scrolled.redraw);
            assert_eq!(model.scroll_offset.x, horizontal.max_scroll_offset());
            assert_eq!(model.scroll_offset.y, 0.0);
            assert_eq!(model.pipeline_rebuild_count, rebuilds);

            let resized = metrics_with_width(700.0, 800.0);
            model
                .event(
                    PlatformEvent::Resized {
                        window: WindowId::new(1),
                        metrics: resized,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let resized_viewport = resized.logical_viewport();
            let resized_maximum = (model.content_width - resized_viewport.width).max(0.0);
            assert_eq!(model.scroll_offset.x, resized_maximum);

            let zoom_anchor = Point::new(350.0, CHROME_HEIGHT + 100.0);
            let before_zoom = model
                .content_viewport(resized)
                .page_position(zoom_anchor)
                .unwrap();
            model
                .event(
                    PlatformEvent::PageZoom {
                        window: WindowId::new(1),
                        factor: 2.0,
                        anchor: zoom_anchor,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let after_zoom = model
                .content_viewport(resized)
                .page_position(zoom_anchor)
                .unwrap();
            let zoomed_page_width =
                resized_viewport.width / model.page_zoom_policy.clamp(model.page_zoom);
            let zoomed_maximum = (model.content_width - zoomed_page_width).max(0.0);
            assert!(model.scroll_offset.x.is_finite());
            assert!(model.scroll_offset.x <= zoomed_maximum);
            assert!((after_zoom.x - before_zoom.x).abs() < 0.000_1);
        }

        #[test]
        fn horizontal_page_scroll_clamps_after_zoom_out_at_right_edge() {
            let mut model = rendered_model_with_html(
                "<!doctype html><html><body><div style='width:1200px;height:80px'></div></body></html>",
                800.0,
            );
            let metrics = model.metrics.unwrap();
            model.scroll_offset.x =
                (model.content_width - metrics.logical_viewport().width).max(0.0);
            assert!(model.scroll_offset.x > 0.0);

            model
                .event(
                    PlatformEvent::PageZoom {
                        window: WindowId::new(1),
                        factor: 0.5,
                        anchor: Point::new(210.0, CHROME_HEIGHT + 100.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();

            let viewport_width = metrics.logical_viewport().width;
            let maximum =
                (model.content_width - model.content_page_viewport_width(viewport_width)).max(0.0);
            assert_eq!(model.scroll_offset.x, maximum);
            assert!(model.scroll_offset.x.is_finite());
        }

        #[test]
        fn fragment_navigation_clamps_horizontal_offset_to_the_new_page() {
            let mut model = rendered_model_with_html(
                "<!doctype html><html><body><div style='width:1200px;height:80px'></div></body></html>",
                800.0,
            );
            let metrics = model.metrics.unwrap();
            let viewport = metrics.logical_viewport();
            model.scroll_offset.x = 500.0;

            let output = render_html_with_images(
                "<!doctype html><html><body><div style='height:80px'></div></body></html>",
                viewport,
                &TestMeasurer,
                &fixture_image_resources().unwrap(),
            )
            .unwrap();
            model.install_render_output(
                output,
                viewport,
                model.navigation.generation(),
                RenderInstallOptions {
                    seek_fragment: true,
                    ..RenderInstallOptions::default()
                },
            );

            assert_eq!(model.scroll_offset.x, 0.0);
        }

        #[test]
        fn horizontal_viewport_scrollbar_supports_track_click_and_thumb_drag() {
            let text = "x".repeat(120);
            let html = format!(
                "<!doctype html><html><body><a href='/wide' style='white-space:nowrap'>{text}</a></body></html>"
            );
            let mut model = rendered_model_with_html(&html, 800.0);
            model.test_page_coordinates = false;
            let metrics = model.metrics.unwrap();
            let geometry = model
                .viewport_scrollbar_layout(metrics)
                .unwrap()
                .horizontal
                .unwrap();
            let track_click = Point::new(
                geometry.thumb().origin.x + geometry.thumb().size.width + 10.0,
                CHROME_HEIGHT + geometry.track().origin.y + geometry.track().size.height * 0.5,
            );
            let content_position = model
                .scrollbar_content_position(metrics, track_click)
                .unwrap();
            assert!(
                model
                    .content_viewport(metrics)
                    .content_rect
                    .contains(track_click)
            );
            assert!(geometry.track().contains(content_position));
            let rebuilds = model.pipeline_rebuild_count;
            let down = model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: track_click,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(down.page_pointer_task.is_none());
            assert!(model.scrollbar_pointer_captured);
            assert_eq!(model.scroll_offset.x, geometry.page_extent());
            model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: track_click,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            model.scroll_offset.x = 0.0;
            let geometry = model
                .viewport_scrollbar_layout(metrics)
                .unwrap()
                .horizontal
                .unwrap();
            let thumb_center = Point::new(
                geometry.thumb().origin.x + geometry.thumb().size.width * 0.5,
                CHROME_HEIGHT + geometry.thumb().origin.y + geometry.thumb().size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: thumb_center,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: Point::new(thumb_center.x + 40.0, thumb_center.y),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.scroll_offset.x > 0.0);
            assert_eq!(model.pipeline_rebuild_count, rebuilds);

            let link = model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target.as_ref() == "/wide")
                .unwrap();
            let document_center = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            let viewport_position = Point::new(
                document_center.x - model.scroll_offset.x,
                document_center.y - model.scroll_offset.y,
            );
            assert!(
                model
                    .scene
                    .hit_test_link_region(viewport_position, model.scroll_offset)
                    .is_some_and(|region| region.target.as_ref() == "/wide")
            );
            model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: Point::new(thumb_center.x + 40.0, thumb_center.y),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!model.scrollbar_pointer_captured);
        }

        #[test]
        fn horizontal_page_remains_scrollable_when_root_scrollbars_are_hidden() {
            let mut model = rendered_model_with_html(
                "<!doctype html><html style='scrollbar-width:none'><body><div style='width:1200px;height:80px'></div></body></html>",
                800.0,
            );
            let metrics = model.metrics.unwrap();
            assert!(
                model
                    .viewport_scrollbar_layout(metrics)
                    .unwrap()
                    .horizontal
                    .is_none()
            );

            let effects = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(120.0, 0.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(effects.redraw);
            assert_eq!(model.scroll_offset.x, 120.0);
        }

        #[test]
        fn viewport_scrollbar_exit_suppresses_page_input_until_primary_release() {
            let mut model = rendered_model(800.0);
            model.test_page_coordinates = false;
            model.content_height = 1200.0;
            let metrics = model.metrics.unwrap();
            let geometry = model
                .viewport_scrollbar_layout(metrics)
                .unwrap()
                .vertical
                .unwrap();
            let scrollbar_position = Point::new(
                geometry.thumb().origin.x + geometry.thumb().size.width * 0.5,
                CHROME_HEIGHT + geometry.thumb().origin.y + geometry.thumb().size.height * 0.5,
            );
            let checkbox = fixture_checkbox_rect(&model);
            let page_position = Point::new(
                checkbox.origin.x + checkbox.size.width * 0.5,
                CHROME_HEIGHT + checkbox.origin.y + checkbox.size.height * 0.5,
            );
            let window = WindowId::new(1);

            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: scrollbar_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.scrollbar_pointer_captured);
            model
                .event(PlatformEvent::PointerLeft { window }, &TestMeasurer)
                .unwrap();
            assert!(model.scrollbar_pointer_captured);

            let reentered = model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: page_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(reentered.page_pointer_task.is_none());
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: page_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(release.page_pointer_task.is_none());
            assert!(!model.scrollbar_pointer_captured);
            assert!(!model.primary_pointer_pressed);
        }

        fn seed_recent_primary_click(model: &mut DemoModel, target: NodeId, position: Point) {
            model.recent_primary_click = Some(RecentPrimaryClick {
                generation: model.document_generation().unwrap(),
                target,
                release_position: position,
                pressed_at: std::time::Instant::now(),
            });
        }

        #[test]
        fn unicode_word_ranges_cover_latin_punctuation_whitespace_cjk_and_emoji() {
            let contraction = "can't";
            assert_eq!(
                unicode_word_range_at(contraction, 2)
                    .and_then(|(start, end)| contraction.get(start..end)),
                Some(contraction)
            );

            let accented = "café";
            assert_eq!(
                unicode_word_range_at(accented, 2)
                    .and_then(|(start, end)| accented.get(start..end)),
                Some(accented)
            );

            let punctuation = "alpha!beta";
            let punctuation_offset = punctuation.find('!').unwrap();
            assert_eq!(
                unicode_word_range_at(punctuation, punctuation_offset)
                    .and_then(|(start, end)| punctuation.get(start..end)),
                Some("!")
            );

            let whitespace = "alpha   beta";
            let whitespace_offset = whitespace.find("   ").unwrap() + 1;
            let (start, end) = unicode_word_range_at(whitespace, whitespace_offset).unwrap();
            assert!(whitespace[start..end].chars().all(char::is_whitespace));

            let cjk = "日本語";
            let hit_after_second = "日".len() + "本".len();
            let (start, end) = unicode_word_range_at(cjk, hit_after_second).unwrap();
            assert!(cjk[start..end].contains('本'));
            assert!(
                cjk.grapheme_indices(true)
                    .any(|(boundary, _)| boundary == start)
            );
            assert!(
                cjk.grapheme_indices(true)
                    .any(|(boundary, _)| boundary == end)
            );

            let family = "👩‍👩‍👧‍👦";
            let emoji_text = format!("left {family} right");
            let emoji_offset = emoji_text.find(family).unwrap();
            let (start, end) = unicode_word_range_at(&emoji_text, emoji_offset).unwrap();
            assert!(emoji_text[start..end].contains(family));
            let mut boundaries = emoji_text
                .grapheme_indices(true)
                .map(|(boundary, _)| boundary)
                .chain(std::iter::once(emoji_text.len()));
            assert!(boundaries.clone().any(|boundary| boundary == start));
            assert!(boundaries.any(|boundary| boundary == end));
        }

        #[test]
        fn primary_double_click_thresholds_are_injected_and_target_scoped() {
            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_text_input().unwrap();
            let other_target = model.fixture_keyboard_button().unwrap();
            let generation = model.document_generation().unwrap();
            assert_eq!(
                PRIMARY_DOUBLE_CLICK_THRESHOLDS,
                PrimaryDoubleClickThresholds {
                    max_interval: Duration::from_millis(500),
                    max_distance: 4.0,
                }
            );
            let thresholds = PrimaryDoubleClickThresholds {
                max_interval: Duration::from_millis(250),
                max_distance: 3.0,
            };
            let pressed_at = std::time::Instant::now();
            let previous = RecentPrimaryClick {
                generation,
                target,
                release_position: Point::new(10.0, 20.0),
                pressed_at,
            };
            let time_boundary = pressed_at.checked_add(thresholds.max_interval).unwrap();
            assert!(primary_double_click_matches(
                previous,
                target,
                generation,
                Point::new(13.0, 20.0),
                time_boundary,
                thresholds,
            ));
            assert!(!primary_double_click_matches(
                previous,
                target,
                generation,
                Point::new(13.01, 20.0),
                time_boundary,
                thresholds,
            ));
            assert!(!primary_double_click_matches(
                previous,
                target,
                generation,
                Point::new(10.0, 20.0),
                time_boundary + Duration::from_nanos(1),
                thresholds,
            ));
            assert!(!primary_double_click_matches(
                previous,
                other_target,
                generation,
                Point::new(10.0, 20.0),
                time_boundary,
                thresholds,
            ));
            assert!(!primary_double_click_matches(
                previous,
                target,
                generation,
                Point::new(f32::NAN, 20.0),
                time_boundary,
                thresholds,
            ));
            model.navigation.reload();
            assert!(!primary_double_click_matches(
                previous,
                target,
                model.navigation.generation(),
                Point::new(10.0, 20.0),
                time_boundary,
                thresholds,
            ));
        }

        fn focus_fixture_keyboard_button(model: &mut DemoModel) -> NodeId {
            let target = model
                .fixture_keyboard_button()
                .expect("the keyboard fixture button is visible");
            for _ in 0..=model.scene.link_hit_regions().len() + CHROME_CONTROLS.len() + 6 {
                if model.keyboard.focused_target() == Some(target) {
                    break;
                }
                assert!(model.focus_next_keyboard_target(false));
            }
            assert_eq!(model.keyboard.focused_target(), Some(target));
            target
        }

        fn focus_fixture_keyboard_checkbox(model: &mut DemoModel) -> NodeId {
            let target = model
                .fixture_keyboard_checkbox()
                .expect("the checkbox fixture control is visible");
            for _ in 0..=model.scene.link_hit_regions().len() + CHROME_CONTROLS.len() + 6 {
                if model.keyboard.focused_target() == Some(target) {
                    break;
                }
                assert!(model.focus_next_keyboard_target(false));
            }
            assert_eq!(model.keyboard.focused_target(), Some(target));
            target
        }

        fn focus_fixture_keyboard_radio(model: &mut DemoModel, id: &str) -> NodeId {
            let target = model
                .fixture_keyboard_radio(id)
                .expect("the radio fixture control is visible");
            model
                .keyboard
                .set_focused_target(&model.scene, Some(target));
            assert_eq!(model.keyboard.focused_target(), Some(target));
            target
        }

        fn focus_fixture_keyboard_text_input(model: &mut DemoModel) -> NodeId {
            let target = model
                .fixture_keyboard_text_input()
                .expect("the text input fixture control is visible");
            for _ in 0..=model.scene.link_hit_regions().len() + CHROME_CONTROLS.len() + 6 {
                if model.keyboard.focused_target() == Some(target) {
                    break;
                }
                assert!(model.focus_next_keyboard_target(false));
            }
            assert_eq!(model.keyboard.focused_target(), Some(target));
            target
        }

        fn focus_fixture_keyboard_listbox(model: &mut DemoModel) -> NodeId {
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "fixture-listbox",
            )
            .expect("the listbox fixture control is visible");
            model
                .keyboard
                .set_focused_target(&model.scene, Some(target));
            assert_eq!(model.keyboard.focused_target(), Some(target));
            target
        }

        fn focus_fixture_keyboard_textarea(model: &mut DemoModel) -> NodeId {
            let target = model
                .fixture_keyboard_textarea()
                .expect("the textarea fixture control is visible");
            for _ in 0..=model.scene.link_hit_regions().len() + CHROME_CONTROLS.len() + 6 {
                if model.keyboard.focused_target() == Some(target) {
                    break;
                }
                assert!(model.focus_next_keyboard_target(false));
            }
            assert_eq!(model.keyboard.focused_target(), Some(target));
            model
                .apply_pending_interaction_restyle(&TestMeasurer)
                .unwrap();
            target
        }

        fn tab_to_keyboard_control(model: &mut DemoModel, target: NodeId) {
            model.refresh_page_focus_candidates();
            let limit = model.scene.link_hit_regions().len()
                + CHROME_CONTROLS.len()
                + model.page_focus_candidates.len()
                + 2;
            for _ in 0..=limit {
                if model.keyboard.focused_target() == Some(target) {
                    return;
                }
                assert!(model.advance_tab_focus(false, &TestMeasurer).unwrap());
            }
            panic!("Tab traversal did not reach the requested fixture control");
        }

        fn press_tab(model: &mut DemoModel, backwards: bool) -> bool {
            let generation = model.document_generation().unwrap();
            let effects = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Tab,
                        shift: backwards,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let mut redraw = effects.redraw;
            if let Some(BrowserTaskEvent::KeyDown {
                target,
                key: BrowserKey::Tab,
                shift,
            }) = effects.page_keydown_task
            {
                redraw |= model
                    .apply_tab_default(generation, target, shift, &TestMeasurer)
                    .unwrap();
            }
            redraw
        }

        fn click_chrome_control(model: &mut DemoModel, control: ChromeControl) {
            assert!(model.chrome_control_enabled(control));
            let bounds = control.bounds(model.chrome_width());
            let position = Point::new(
                bounds.origin.x + bounds.size.width * 0.5,
                bounds.origin.y + bounds.size.height * 0.5,
            );
            let window = WindowId::new(1);
            for event in [
                PlatformEvent::PointerDown {
                    window,
                    button: PointerButton::Primary,
                    position,
                    shift: false,
                    alt: false,
                },
                PlatformEvent::PointerUp {
                    window,
                    button: PointerButton::Primary,
                    position,
                },
            ] {
                model.event(event, &TestMeasurer).unwrap();
            }
        }

        fn fixture_checkbox_rect(model: &DemoModel) -> Rect {
            let target = model
                .fixture_keyboard_checkbox()
                .expect("the checkbox fixture control is visible");
            model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match item {
                    HitTestItem::Box { node, rect, .. } if *node == target => Some(*rect),
                    _ => None,
                })
                .expect("the styled checkbox has a hit-test box")
        }

        fn fixture_radio_rect(model: &DemoModel, target: NodeId) -> Rect {
            model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match item {
                    HitTestItem::Box { node, rect, .. } if *node == target => Some(*rect),
                    _ => None,
                })
                .expect("the styled radio has a hit-test box")
        }

        fn fixture_text_input_rect(model: &DemoModel) -> Rect {
            let target = model
                .fixture_keyboard_text_input()
                .expect("the text input fixture control is visible");
            model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match item {
                    HitTestItem::Box { node, rect, .. } if *node == target => Some(*rect),
                    _ => None,
                })
                .expect("the styled text input has a hit-test box")
        }

        fn fixture_listbox_option_rect(model: &DemoModel, id: &str) -> Rect {
            let (_, document) = model.retained_document.as_ref().unwrap();
            let option = element_with_id(document, id).expect("the fixture option exists");
            model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| model.element_ancestor(region.node) == Some(option))
                .map(|region| region.rect)
                .expect("the fixture option text has a hit region")
        }

        fn select_fixture_page_text(model: &mut DemoModel) -> String {
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    model
                        .scene
                        .text_source(region.source)
                        .is_some_and(|source| source.contains("Drag across this sentence"))
                })
                .copied()
                .expect("selection fixture text has a hit region");
            let viewport = model.content_viewport(model.metrics.expect("model has metrics"));
            let y = region.rect.origin.y + region.rect.size.height * 0.5;
            let start = Point::new(region.rect.origin.x + 1.0, y + CHROME_HEIGHT);
            let end = Point::new(
                region.rect.origin.x + region.rect.size.width - 1.0,
                y + CHROME_HEIGHT,
            );
            model
                .text
                .pointer_down(&model.scene, viewport, PointerButton::Primary, start, false);
            model.text.pointer_moved(&model.scene, viewport, end);
            model
                .text
                .pointer_up(&model.scene, viewport, PointerButton::Primary, end, false);
            model
                .text
                .copy_selection(&model.scene)
                .expect("dragged fixture text has a copyable selection")
        }

        fn fixture_status_text(model: &DemoModel) -> &str {
            let document = &model.retained_document.as_ref().unwrap().1;
            let status = element_with_id(document, "script-status").unwrap();
            document
                .children(status)
                .next()
                .and_then(|node| document.node(node))
                .and_then(|node| match node.kind() {
                    acro_dom::NodeKind::Text(text) => Some(text.as_ref()),
                    _ => None,
                })
                .expect("the fixture status has a text node")
        }

        fn submit_page_task_until_admitted(
            application: &mut InteractiveDemo,
            generation: acro_browser::NavigationGeneration,
            event: BrowserTaskEvent,
        ) {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let outcome = application
                    .submit_page_task_for_generation(generation, event)
                    .expect("the matching page worker is active");
                if application.pending_page_tasks.is_some() {
                    return;
                }
                match outcome {
                    PageWorkerSubmitOutcome::Queued
                    | PageWorkerSubmitOutcome::CoalescedPointerMove
                    | PageWorkerSubmitOutcome::CoalescedTextInputSelection
                    | PageWorkerSubmitOutcome::CoalescedTextareaScroll => return,
                    PageWorkerSubmitOutcome::Contended if std::time::Instant::now() < deadline => {
                        std::thread::yield_now();
                    }
                    outcome => panic!("page task was not admitted: {outcome:?}"),
                }
            }
        }

        #[test]
        fn deferred_input_retries_in_order_and_preserves_final_text_selection() {
            let model = rendered_model(800.0);
            let generation = model.document_generation().unwrap();
            let text_input = model.fixture_keyboard_text_input().unwrap();
            let document = model.worker_document().unwrap();
            let blocking_event = BrowserTaskEvent::Click {
                target: NodeId::from_index(90).unwrap(),
            };
            let pointer_down = BrowserTaskEvent::PointerDown {
                target: text_input,
                client_position: Point::new(12.5, 4.25),
            };
            let pointer_up = BrowserTaskEvent::PointerUp {
                target: text_input,
                client_position: Point::new(15.0, 9.0),
            };
            let later_click = BrowserTaskEvent::Click { target: text_input };
            let (dispatch_started_sender, dispatch_started_receiver) =
                std::sync::mpsc::sync_channel(1);
            let (release_sender, release_receiver) = std::sync::mpsc::sync_channel(1);
            let (click_sender, click_receiver) = std::sync::mpsc::sync_channel(1);
            let (order_sender, order_receiver) = std::sync::mpsc::sync_channel(3);
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let worker = PageWorker::spawn_with_update_wakeup(
                generation,
                document,
                ScriptLimits::default(),
                DocumentSnapshotLimits::default(),
                move |task, runtime| {
                    if task.event() == blocking_event {
                        let _ = dispatch_started_sender.send(());
                        let _ = release_receiver.recv();
                    }
                    if task.event() == later_click {
                        let selection = runtime
                            .with_document(|document| {
                                document.text_input_selection_range(text_input)
                            })
                            .expect("the worker remains bound to the fixture document");
                        let _ = click_sender.send(selection);
                    }
                    if matches!(task.event(), BrowserTaskEvent::PointerDown { .. })
                        || matches!(task.event(), BrowserTaskEvent::PointerUp { .. })
                        || task.event() == later_click
                    {
                        let _ = order_sender.send(task.event());
                    }
                    PageTaskDispatchOutcome::default()
                },
                move || {
                    let _ = wake_sender.try_send(());
                },
            )
            .expect("worker runtime starts");
            let mut application = InteractiveDemo {
                model,
                page_worker: Some(LivePageWorker { generation, worker }),
                ..InteractiveDemo::default()
            };

            assert_eq!(
                application
                    .submit_page_task_for_generation(generation, blocking_event)
                    .expect("matching worker is active"),
                PageWorkerSubmitOutcome::Queued
            );
            dispatch_started_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("first task blocks in its worker callback");
            for index in 0..acro_browser::PAGE_WORKER_QUEUE_CAPACITY {
                assert_eq!(
                    application
                        .page_worker
                        .as_ref()
                        .unwrap()
                        .worker
                        .submit(BrowserTask::new(
                            generation,
                            BrowserTaskEvent::Click {
                                target: NodeId::from_index(index + 1000).unwrap(),
                            },
                        )),
                    PageWorkerSubmitOutcome::Queued
                );
            }

            application.submit_page_pointer_effect(Some(generation), Some(pointer_down));
            application.submit_page_pointer_effect(Some(generation), Some(pointer_up));
            assert_eq!(
                application.submit_page_task_for_generation(
                    generation,
                    BrowserTaskEvent::SetTextInputSelection {
                        target: text_input,
                        anchor: 0,
                        focus: 7,
                    },
                ),
                Some(PageWorkerSubmitOutcome::QueueFull)
            );
            assert_eq!(
                application.submit_page_task_for_generation(generation, later_click),
                Some(PageWorkerSubmitOutcome::QueueFull)
            );
            assert_eq!(
                application
                    .pending_page_tasks
                    .as_ref()
                    .map(|queue| queue.len()),
                Some(4)
            );

            release_sender.send(()).expect("worker remains active");
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while application.pending_page_tasks.is_some() {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("worker capacity wakes the owner to retry deferred input");
                let _ = application.take_page_snapshot();
                application.flush_pending_page_tasks();
            }
            let observed_selection = click_receiver
                .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
                .expect("the later click observes the earlier deferred selection");
            assert_eq!(observed_selection, Some((0, 7)));
            assert_eq!(
                [
                    order_receiver.recv_timeout(Duration::from_secs(5)).unwrap(),
                    order_receiver.recv_timeout(Duration::from_secs(5)).unwrap(),
                    order_receiver.recv_timeout(Duration::from_secs(5)).unwrap(),
                ],
                [pointer_down, pointer_up, later_click]
            );
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown { .. })
            ));
        }

        #[test]
        fn accepted_textarea_scrolls_project_coalesced_offsets_and_rejected_scrolls_do_not() {
            let mut model = rendered_model_with_html(
                "<button id='blocker'>Block</button><textarea id='scroll-target' style='width:220px;height:40px'>one\ntwo\nthree\nfour\nfive\nsix\nseven\neight</textarea><button id='sentinel'>Check</button><button id='filler'>Fill</button>",
                800.0,
            );
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the textarea fixture is present");
            let blocker = element_with_id(&model.retained_document.as_ref().unwrap().1, "blocker")
                .expect("the blocking button fixture is present");
            let sentinel =
                element_with_id(&model.retained_document.as_ref().unwrap().1, "sentinel")
                    .expect("the sentinel button fixture is present");
            let filler = element_with_id(&model.retained_document.as_ref().unwrap().1, "filler")
                .expect("the queue filler button fixture is present");
            model
                .keyboard
                .set_focused_target(&model.scene, Some(target));
            model
                .apply_pending_interaction_restyle(&TestMeasurer)
                .unwrap();
            let maximum_top_visual_line = {
                let region = model
                    .scene
                    .text_input_hit_fragment()
                    .filter(|fragment| fragment.node == target)
                    .expect("focused textarea exposes its scroll geometry");
                region
                    .total_visual_line_count
                    .saturating_sub(region.visible_line_count)
            };
            assert!(maximum_top_visual_line > 0);
            let generation = model.document_generation().unwrap();
            let document = model.worker_document().unwrap();
            let blocking_event = BrowserTaskEvent::Click { target: blocker };
            let sentinel_event = BrowserTaskEvent::Click { target: sentinel };
            let filler_event = BrowserTaskEvent::Click { target: filler };
            let (dispatch_started_sender, dispatch_started_receiver) =
                std::sync::mpsc::sync_channel(1);
            let (release_sender, release_receiver) = std::sync::mpsc::sync_channel(1);
            let (scroll_observed_sender, scroll_observed_receiver) =
                std::sync::mpsc::sync_channel(1);
            let worker = PageWorker::spawn(
                generation,
                document,
                ScriptLimits::default(),
                DocumentSnapshotLimits::default(),
                move |task, runtime| {
                    if task.event() == blocking_event {
                        let _ = dispatch_started_sender.send(());
                        let _ = release_receiver.recv();
                    } else if task.event() == sentinel_event {
                        let offset = runtime
                            .with_document(|document| {
                                document.textarea_scroll_top_visual_line_offset(target)
                            })
                            .expect("the worker keeps the textarea document bound")
                            .expect("the worker retains the textarea scroll state");
                        let _ = scroll_observed_sender.send(offset);
                    }
                    PageTaskDispatchOutcome::default()
                },
            )
            .expect("page worker starts");
            let mut application = InteractiveDemo {
                model,
                page_worker: Some(LivePageWorker { generation, worker }),
                ..InteractiveDemo::default()
            };

            assert_eq!(
                application.submit_page_task_for_generation(generation, blocking_event),
                Some(PageWorkerSubmitOutcome::Queued)
            );
            dispatch_started_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("blocking click reaches the worker");
            let first_scroll = BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines: 0.4,
                maximum_top_visual_line: maximum_top_visual_line as u32,
            };
            let reverse_scroll = BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines: -0.2,
                maximum_top_visual_line: maximum_top_visual_line as u32,
            };
            assert_eq!(
                application.submit_page_task_for_generation(generation, first_scroll),
                Some(PageWorkerSubmitOutcome::Queued)
            );
            assert_eq!(
                application.submit_page_task_for_generation(generation, reverse_scroll),
                Some(PageWorkerSubmitOutcome::CoalescedTextareaScroll)
            );
            assert_eq!(
                application
                    .model
                    .textarea_scroll_projection
                    .get(&target)
                    .copied(),
                Some((generation, 0.2))
            );
            assert_eq!(
                application.submit_page_task_for_generation(generation, sentinel_event),
                Some(PageWorkerSubmitOutcome::Queued)
            );

            for _ in 0..acro_browser::PAGE_WORKER_QUEUE_CAPACITY - 2 {
                assert_eq!(
                    application
                        .page_worker
                        .as_ref()
                        .unwrap()
                        .worker
                        .submit(BrowserTask::new(generation, filler_event)),
                    PageWorkerSubmitOutcome::Queued
                );
            }
            assert_eq!(
                application.submit_page_task_for_generation(generation, filler_event),
                Some(PageWorkerSubmitOutcome::QueueFull)
            );
            for _ in 1..acro_browser::BROWSER_TASK_QUEUE_CAPACITY {
                assert_eq!(
                    application.submit_page_task_for_generation(generation, filler_event),
                    Some(PageWorkerSubmitOutcome::QueueFull)
                );
            }
            assert_eq!(
                application
                    .pending_page_tasks
                    .as_ref()
                    .map(|queue| queue.len()),
                Some(acro_browser::BROWSER_TASK_QUEUE_CAPACITY)
            );

            let rejected_scroll = BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines: 0.1,
                maximum_top_visual_line: maximum_top_visual_line as u32,
            };
            assert_eq!(
                application.submit_page_task_for_generation(generation, rejected_scroll),
                Some(PageWorkerSubmitOutcome::QueueFull)
            );
            assert_eq!(
                application
                    .model
                    .textarea_scroll_projection
                    .get(&target)
                    .copied(),
                Some((generation, 0.2)),
                "a rejected wheel task must not advance the routing projection"
            );

            release_sender.send(()).expect("worker remains active");
            let observed_offset = scroll_observed_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("the worker reaches the sentinel after applying the coalesced scroll");
            assert!((observed_offset - 0.2).abs() < f32::EPSILON);
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown { .. })
            ));
        }

        #[test]
        fn committed_text_routes_to_the_focused_supported_control() {
            let mut model = rendered_model(800.0);
            let window = WindowId::new(1);
            let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("東京")
                .expect("text fits the platform payload");
            let event = PlatformEvent::TextInput {
                window,
                text,
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            };

            assert_eq!(
                model.event(event, &TestMeasurer).unwrap().page_task,
                None,
                "unfocused committed text is ignored",
            );
            focus_fixture_keyboard_button(&mut model);
            assert_eq!(
                model.event(event, &TestMeasurer).unwrap().page_task,
                None,
                "text is not sent to another focused control",
            );
            let target = focus_fixture_keyboard_text_input(&mut model);
            model.chrome_focus = Some(ChromeControl::Back);
            assert_eq!(
                model.event(event, &TestMeasurer).unwrap().page_task,
                None,
                "browser chrome focus blocks page text input",
            );

            model.chrome_focus = None;
            assert_eq!(
                model.event(event, &TestMeasurer).unwrap().page_task,
                Some(BrowserTaskEvent::TextInput {
                    target,
                    text,
                    commit_id: 1,
                    chunk_index: 0,
                    chunk_count: 1,
                }),
            );

            let listbox = focus_fixture_keyboard_listbox(&mut model);
            assert_eq!(
                model.event(event, &TestMeasurer).unwrap().page_task,
                Some(BrowserTaskEvent::SelectTypeahead {
                    target: listbox,
                    text,
                    commit_id: 1,
                    chunk_index: 0,
                    chunk_count: 1,
                }),
                "a complete single-chunk commit is routed to a focused listbox",
            );
            let first_chunk_of_multichunk_commit = PlatformEvent::TextInput {
                window,
                text,
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 2,
            };
            assert_eq!(
                model
                    .event(first_chunk_of_multichunk_commit, &TestMeasurer)
                    .unwrap()
                    .page_task,
                Some(BrowserTaskEvent::SelectTypeahead {
                    target: listbox,
                    text,
                    commit_id: 1,
                    chunk_index: 0,
                    chunk_count: 2,
                }),
                "the first chunk is retained for worker-side assembly",
            );
            let later_chunk = PlatformEvent::TextInput {
                window,
                text,
                commit_id: 1,
                chunk_index: 1,
                chunk_count: 2,
            };
            assert_eq!(
                model.event(later_chunk, &TestMeasurer).unwrap().page_task,
                Some(BrowserTaskEvent::SelectTypeahead {
                    target: listbox,
                    text,
                    commit_id: 1,
                    chunk_index: 1,
                    chunk_count: 2,
                }),
                "later chunks retain the same commit identity and ordering",
            );

            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_element_attribute_value(listbox, "size", "1")
                .unwrap();
            assert_eq!(
                model.event(event, &TestMeasurer).unwrap().page_task,
                Some(BrowserTaskEvent::SelectTypeahead {
                    target: listbox,
                    text,
                    commit_id: 1,
                    chunk_index: 0,
                    chunk_count: 1,
                }),
                "a complete single-chunk commit is routed to a focused size-one select",
            );
            model.chrome_focus = Some(ChromeControl::Back);
            assert_eq!(
                model.event(event, &TestMeasurer).unwrap().page_task,
                None,
                "browser chrome focus blocks page type-ahead",
            );
        }

        #[test]
        fn native_text_input_is_enabled_for_a_focused_listbox() {
            let mut model = rendered_model(800.0);
            let select = focus_fixture_keyboard_listbox(&mut model);
            let mut application = InteractiveDemo {
                model,
                ..InteractiveDemo::default()
            };

            assert!(MacWindowHandler::text_input_allowed(&application));
            application
                .model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_element_attribute_value(select, "size", "1")
                .unwrap();
            assert!(
                MacWindowHandler::text_input_allowed(&application),
                "committed text remains enabled for a focused size-one select",
            );
            application.model.chrome_focus = Some(ChromeControl::Back);
            assert!(!MacWindowHandler::text_input_allowed(&application));
        }

        #[test]
        fn address_focus_enables_native_text_input_and_text_cursor() {
            let mut model = rendered_model(800.0);
            model.chrome_focus = Some(ChromeControl::Address);
            model.chrome_hover = Some(ChromeControl::Address);
            let application = InteractiveDemo {
                model,
                ..InteractiveDemo::default()
            };

            assert!(MacWindowHandler::text_input_allowed(&application));
            assert_eq!(
                ApplicationHandler::cursor_style(&application),
                acro_platform::CursorStyle::Text
            );
        }

        #[test]
        fn focused_caret_insertion_updates_the_worker_snapshot_and_input_listener() {
            let mut model = rendered_model(800.0);
            let target = focus_fixture_keyboard_text_input(&mut model);
            let value_length = model
                .retained_document
                .as_ref()
                .unwrap()
                .1
                .text_input_value(target)
                .unwrap()
                .len();
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_text_input_caret_offset(target, value_length)
                .unwrap();
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let mut application = InteractiveDemo {
                model,
                event_loop_waker: Some(Arc::new(move || {
                    let _ = wake_sender.try_send(());
                })),
                ..InteractiveDemo::default()
            };
            application.sync_page_worker().unwrap();
            let keydown = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::ArrowLeft,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap()
                .page_keydown_task
                .expect("focused input sends navigation keys to its worker");
            assert_eq!(
                keydown,
                BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::ArrowLeft,
                    shift: false,
                }
            );
            application.submit_page_task(keydown);
            wake_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("caret movement publishes a worker snapshot");
            let snapshot = application
                .take_page_snapshot()
                .expect("the owner takes the caret snapshot");
            application.apply_page_snapshot(snapshot, &TestMeasurer);
            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(
                document.text_input_caret_offset(target),
                Some("Acrolium inpu".len())
            );
            assert_eq!(
                document.text_input_value(target).as_deref(),
                Some("Acrolium input")
            );

            let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("東京")
                .expect("text fits the task payload");
            let effects = application
                .model
                .event(
                    PlatformEvent::TextInput {
                        window: WindowId::new(1),
                        text,
                        commit_id: 2,
                        chunk_index: 0,
                        chunk_count: 1,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let task = effects
                .page_task
                .expect("focused input creates a worker task");
            assert_eq!(
                task,
                BrowserTaskEvent::TextInput {
                    target,
                    text,
                    commit_id: 2,
                    chunk_index: 0,
                    chunk_count: 1,
                }
            );
            application.submit_page_task(task);

            wake_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("worker snapshot wakes the UI owner");
            let snapshot = application
                .take_page_snapshot()
                .expect("the owner takes the changed document snapshot");
            application.apply_page_snapshot(snapshot, &TestMeasurer);

            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(
                document.text_input_value(target).as_deref(),
                Some("Acrolium inpu東京t"),
                "the worker snapshot contains the caret-relative live value",
            );
            let scene = &application.model.scene;
            assert!(
                scene.commands().iter().any(|command| matches!(
                    command,
                    DisplayCommand::DrawText { source, .. }
                        if scene.text_source(*source) == Some("Acrolium inpu東京t")
                )),
                "the accepted worker snapshot renders the updated input value",
            );
            assert_eq!(
                fixture_status_text(&application.model),
                "Fixture text: Acrolium inpu東京t",
                "the bubbling input listener observes the updated value",
            );
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn focused_backspace_updates_the_worker_snapshot_and_input_listener() {
            let mut model = rendered_model(800.0);
            let keydown = PlatformEvent::KeyDown {
                window: WindowId::new(1),
                key: KeyboardKey::Backspace,
                shift: false,
            };
            assert_eq!(
                model
                    .event(keydown, &TestMeasurer)
                    .unwrap()
                    .page_keydown_task,
                None,
                "unfocused Backspace does not reach the page worker"
            );
            let target = focus_fixture_keyboard_text_input(&mut model);
            let value = "A👨‍👩‍👧‍👦e\u{301}";
            assert_eq!(
                model
                    .retained_document
                    .as_mut()
                    .unwrap()
                    .1
                    .set_text_input_value(target, value),
                Ok(true)
            );
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let mut application = InteractiveDemo {
                model,
                event_loop_waker: Some(Arc::new(move || {
                    let _ = wake_sender.try_send(());
                })),
                ..InteractiveDemo::default()
            };
            application.sync_page_worker().unwrap();

            let task = application
                .model
                .event(keydown, &TestMeasurer)
                .unwrap()
                .page_keydown_task
                .expect("focused input creates a Backspace keydown task");
            assert_eq!(
                task,
                BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Backspace,
                    shift: false,
                }
            );
            application.submit_page_task(task);

            wake_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("worker snapshot wakes the UI owner after editing");
            let snapshot = application
                .take_page_snapshot()
                .expect("the owner takes the changed document snapshot");
            application.apply_page_snapshot(snapshot, &TestMeasurer);

            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(
                document.text_input_value(target).as_deref(),
                Some("A👨‍👩‍👧‍👦"),
                "the worker snapshot contains the grapheme-safe edit"
            );
            let scene = &application.model.scene;
            assert!(scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawText { source, .. }
                    if scene.text_source(*source) == Some("A👨‍👩‍👧‍👦")
            )));
            assert_eq!(
                fixture_status_text(&application.model),
                "Fixture text: A👨‍👩‍👧‍👦",
                "the bubbling input listener sees the updated live value"
            );
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn focused_delete_updates_the_worker_snapshot_and_input_listener() {
            let mut model = rendered_model(800.0);
            let keydown = PlatformEvent::KeyDown {
                window: WindowId::new(1),
                key: KeyboardKey::Delete,
                shift: false,
            };
            assert_eq!(
                model
                    .event(keydown, &TestMeasurer)
                    .unwrap()
                    .page_keydown_task,
                None,
                "unfocused Delete does not reach the page worker"
            );
            let target = focus_fixture_keyboard_text_input(&mut model);
            let value = "A👨‍👩‍👧‍👦e\u{301}Z";
            let document = &mut model.retained_document.as_mut().unwrap().1;
            assert_eq!(document.set_text_input_value(target, value), Ok(true));
            assert_eq!(
                document.set_text_input_caret_offset(target, "A".len()),
                Ok(true)
            );
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let mut application = InteractiveDemo {
                model,
                event_loop_waker: Some(Arc::new(move || {
                    let _ = wake_sender.try_send(());
                })),
                ..InteractiveDemo::default()
            };
            application.sync_page_worker().unwrap();

            let task = application
                .model
                .event(keydown, &TestMeasurer)
                .unwrap()
                .page_keydown_task
                .expect("focused input creates a Delete keydown task");
            assert_eq!(
                task,
                BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Delete,
                    shift: false,
                }
            );
            application.submit_page_task(task);

            wake_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("worker snapshot wakes the UI owner after editing");
            let snapshot = application
                .take_page_snapshot()
                .expect("the owner takes the changed document snapshot");
            application.apply_page_snapshot(snapshot, &TestMeasurer);

            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(
                document.text_input_value(target).as_deref(),
                Some("Ae\u{301}Z"),
                "the worker snapshot contains the grapheme-safe edit"
            );
            assert_eq!(document.text_input_caret_offset(target), Some("A".len()));
            let scene = &application.model.scene;
            assert!(scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawText { source, .. }
                    if scene.text_source(*source) == Some("Ae\u{301}Z")
            )));
            assert_eq!(
                fixture_status_text(&application.model),
                "Fixture text: Ae\u{301}Z",
                "the bubbling input listener sees the updated live value"
            );
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn retained_fixture_document_starts_a_worker_that_wakes_and_runs_delegated_action() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let generation = application
                .model
                .document_generation()
                .expect("fixture generation exists");
            let link = application
                .model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target.as_ref() == "#script-action")
                .expect("trusted script action link renders");
            let position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            application
                .model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let activation = application
                .model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let task = activation
                .page_task
                .expect("script action activation becomes a worker task");
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();
            let document = application.model.worker_document().unwrap();
            let target = element_with_id(&document, "run-script")
                .expect("action node remains in the retained document");
            assert!(
                matches!(task, BrowserTaskEvent::ClickWithPosition { target: click_target, .. } if click_target == target),
                "link activation must target the trusted fixture action",
            );
            application.submit_page_task(task);
            wake_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("snapshot callback wakes the owner");
            let snapshot = application
                .take_page_snapshot()
                .expect("the owner can take the published snapshot");
            application.apply_page_snapshot(snapshot, &TestMeasurer);
            let document = &application.model.retained_document.as_ref().unwrap().1;
            let status = element_with_id(document, "script-status").unwrap();
            let status_text = document
                .children(status)
                .next()
                .and_then(|node| document.node(node))
                .and_then(|node| match node.kind() {
                    acro_dom::NodeKind::Text(text) => Some(text.as_ref()),
                    _ => None,
                })
                .expect("script action leaves its visible status text");
            assert_eq!(status_text, "Trusted fixture JavaScript ran 1 time(s).");
            let status_class = document
                .node(status)
                .and_then(|node| match node.kind() {
                    acro_dom::NodeKind::Element(element) => Some(
                        element
                            .attributes
                            .iter()
                            .find(|attribute| attribute.name.as_ref() == "class")
                            .map(|attribute| attribute.value.as_ref()),
                    ),
                    _ => None,
                })
                .flatten()
                .expect("className mutation is present in the snapshot");
            assert_eq!(status_class, "script-ran");
            let rendered = render_document_with_linked_stylesheets_and_images(
                document.clone(),
                &[],
                metrics(800.0).logical_viewport(),
                &TestMeasurer,
                &fixture_image_resources().expect("fixture resources are available"),
            )
            .expect("mutated fixture renders");
            let color = rendered.styles.get(status).color;
            assert_eq!((color.r, color.g, color.b), (0, 128, 0));
            assert!(application.model.navigation.navigate(FixtureLocation {
                page: FixturePage::Index,
                fragment: Some("picture".into()),
            }));
            application
                .model
                .apply_fragment_location(&TestMeasurer)
                .unwrap();
            assert_eq!(application.model.document_generation(), Some(generation));
            application
                .model
                .scroll_by(
                    Point::new(0.0, -application.model.scroll_offset.y),
                    &TestMeasurer,
                )
                .unwrap();
            let link = application
                .model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target.as_ref() == "#picture")
                .expect("same-document image link remains in the scene")
                .clone();
            let position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            let activation = application
                .model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(activation.page_task.is_none());
            let activation = application
                .model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let task = activation
                .page_task
                .expect("a same-document link activation becomes a worker task");
            assert!(
                matches!(task, BrowserTaskEvent::ClickWithPosition { target, .. } if target == link.target_node)
            );
            application.sync_page_worker().unwrap();
            assert_eq!(
                application.page_worker.as_ref().unwrap().generation,
                generation
            );
            application.submit_page_task(task);
            wake_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("the same worker wakes after fragment navigation");
            let snapshot = application
                .take_page_snapshot()
                .expect("the owner can take the second published snapshot");
            application.apply_page_snapshot(snapshot, &TestMeasurer);
            let document = &application.model.retained_document.as_ref().unwrap().1;
            let picture = element_with_id(document, "picture").unwrap();
            assert_eq!(application.model.rendered_target_target, Some(picture));
            assert_eq!(
                application
                    .model
                    .styles
                    .as_ref()
                    .unwrap()
                    .get(picture)
                    .background,
                acro_style::Color::rgb(232, 240, 255)
            );
            let status = element_with_id(document, "script-status").unwrap();
            let status_text = document
                .children(status)
                .next()
                .and_then(|node| document.node(node))
                .and_then(|node| match node.kind() {
                    acro_dom::NodeKind::Text(text) => Some(text.as_ref()),
                    _ => None,
                })
                .expect("the delegated click updates the visible status after navigation");
            assert_eq!(status_text, "Trusted fixture received click 1.");
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn trusted_fixture_worker_reports_double_click_to_status() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();
            let document = &application.model.retained_document.as_ref().unwrap().1;
            let target = element_with_id(document, "selection").unwrap();
            let region = application
                .model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| application.model.element_ancestor(region.node) == Some(target))
                .copied()
                .expect("selection paragraph has a text hit region");
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            let generation = application.model.document_generation().unwrap();

            for click_index in 0..2 {
                application
                    .model
                    .event(
                        PlatformEvent::PointerDown {
                            window,
                            button: PointerButton::Primary,
                            position,
                            shift: false,
                            alt: false,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
                let release = application
                    .model
                    .event(
                        PlatformEvent::PointerUp {
                            window,
                            button: PointerButton::Primary,
                            position,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
                assert!(if click_index == 0 {
                    matches!(release.page_task, Some(BrowserTaskEvent::ClickWithPosition { target: click_target, .. }) if click_target == target)
                } else {
                    matches!(release.page_task, Some(BrowserTaskEvent::ClickAndDoubleClickWithPosition { target: click_target, .. }) if click_target == target)
                });
                let task = release.page_task.unwrap();
                let pointer_release_position = match release.page_pointer_task {
                    Some(BrowserTaskEvent::PointerUp {
                        target: pointer_target,
                        client_position,
                    }) if pointer_target == target => client_position,
                    pointer_task => {
                        panic!("expected a matching pointer-up task, got {pointer_task:?}")
                    }
                };
                assert_eq!(task.client_position(), Some(pointer_release_position));
                assert_eq!(
                    task.click_detail(),
                    Some(if click_index == 0 {
                        ClickEventDetail::PrimaryPointerClick
                    } else {
                        ClickEventDetail::PrimaryPointerDoubleClick
                    })
                );
                application.submit_page_task(task);
                apply_next_worker_snapshot(&mut application, &wake_receiver);
                assert_eq!(application.model.document_generation(), Some(generation));
            }

            assert_eq!(
                fixture_status_text(&application.model),
                "Trusted fixture received dblclick."
            );
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn trusted_fixture_worker_dispatches_keydown_to_its_captured_target() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();
            let document = application.model.worker_document().unwrap();
            let target = element_with_id(&document, "fixture-button")
                .expect("the visible fixture button has a stable node ID");

            application.submit_page_task(BrowserTaskEvent::KeyDown {
                target,
                key: BrowserKey::ArrowDown,
                shift: true,
            });
            wake_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("the keydown snapshot wakes the owner");
            let snapshot = application
                .take_page_snapshot()
                .expect("the owner can take the keydown snapshot");
            application.apply_page_snapshot(snapshot, &TestMeasurer);

            let document = &application.model.retained_document.as_ref().unwrap().1;
            let status = element_with_id(document, "script-status").unwrap();
            let status_text = document
                .children(status)
                .next()
                .and_then(|node| document.node(node))
                .and_then(|node| match node.kind() {
                    acro_dom::NodeKind::Text(text) => Some(text.as_ref()),
                    _ => None,
                })
                .expect("keydown listener leaves its visible status text");
            assert_eq!(
                status_text,
                "Trusted fixture received keydown ArrowDown with Shift on fixture-button."
            );
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn trusted_fixture_worker_dispatches_keyup_to_its_captured_target() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();
            let document = application.model.worker_document().unwrap();
            let target = element_with_id(&document, "fixture-button")
                .expect("the visible fixture button has a stable node ID");

            application.submit_page_task(BrowserTaskEvent::KeyUp {
                target,
                key: BrowserKey::ArrowUp,
                shift: true,
            });
            wake_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("the keyup snapshot wakes the owner");
            let snapshot = application
                .take_page_snapshot()
                .expect("the owner can take the keyup snapshot");
            application.apply_page_snapshot(snapshot, &TestMeasurer);

            let document = &application.model.retained_document.as_ref().unwrap().1;
            let status = element_with_id(document, "script-status").unwrap();
            let status_text = document
                .children(status)
                .next()
                .and_then(|node| document.node(node))
                .and_then(|node| match node.kind() {
                    acro_dom::NodeKind::Text(text) => Some(text.as_ref()),
                    _ => None,
                })
                .expect("keyup listener leaves its visible status text");
            assert_eq!(
                status_text,
                "Trusted fixture received keyup ArrowUp with Shift on fixture-button."
            );
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn textarea_visual_keydown_uses_current_rows_before_replaying_keyup() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let target = focus_fixture_keyboard_textarea(&mut application.model);
            let generation = application.model.document_generation().unwrap();
            let lines = application
                .model
                .scene
                .text_input_hit_fragment()
                .filter(|fragment| fragment.node == target)
                .and_then(|fragment| fragment.lines.as_deref())
                .expect("focused textarea layout retains its bounded visual rows");
            assert!(lines.len() >= 3, "the fixture wraps into visual rows");
            let candidate = application
                .textarea_visual_caret_target(generation, target, BrowserKey::ArrowDown)
                .expect("the first visual row has a following row");
            assert!(candidate.focus_offset() > 0);

            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();
            let down = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::ArrowDown,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            application.submit_page_effects(
                Some(generation),
                down.page_keydown_task,
                down.page_keyup_task,
                down.page_task,
                down.pending_link_default,
            );
            assert_eq!(application.pending_textarea_navigations.len(), 1);

            ApplicationHandler::event(
                &mut application,
                PlatformEvent::KeyUp {
                    window: WindowId::new(1),
                    key: KeyboardKey::ArrowDown,
                    shift: false,
                },
            );
            assert_eq!(application.deferred_textarea_events.len(), 1);

            let expected_status = "Trusted fixture received keyup ArrowDown on another element.";
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while fixture_status_text(&application.model) != expected_status {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("the visual caret default and replayed keyup wake the owner");
                application.consume_page_updates(Some(&TestMeasurer));
                assert_eq!(application.error, None);
            }

            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(
                document.text_input_caret_offset(target),
                Some(candidate.focus_offset() as usize)
            );
            assert_eq!(
                document.text_input_preferred_vertical_x(target),
                Some(candidate.preferred_x())
            );
            assert!(application.pending_textarea_navigations.is_empty());
            assert!(application.deferred_textarea_events.is_empty());
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn trusted_fixture_worker_reports_pointer_phases_before_button_click_feedback() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();
            let document = application.model.worker_document().unwrap();
            let target = element_with_id(&document, "fixture-button")
                .expect("the visible fixture button has a stable node ID");
            let action_input = element_with_id(&document, "fixture-action-input")
                .expect("the visible input button has a stable node ID");

            let tasks = [
                (
                    BrowserTaskEvent::PointerMove {
                        target,
                        client_position: Point::new(29.5, 11.25),
                        primary_button_pressed: true,
                    },
                    "Trusted fixture received pointermove on fixture-button.",
                ),
                (
                    BrowserTaskEvent::PointerDown {
                        target,
                        client_position: Point::new(24.5, 18.25),
                    },
                    "Trusted fixture received pointerdown on fixture-button.",
                ),
                (
                    BrowserTaskEvent::PointerUp {
                        target,
                        client_position: Point::new(24.5, 18.25),
                    },
                    "Trusted fixture received pointerup on fixture-button.",
                ),
                (
                    BrowserTaskEvent::Click { target },
                    "Fixture button activated.",
                ),
                (
                    BrowserTaskEvent::Click {
                        target: action_input,
                    },
                    "Input button activated.",
                ),
            ];

            for (task, expected_status) in tasks {
                application.submit_page_task(task);
                wake_receiver
                    .recv_timeout(Duration::from_secs(5))
                    .expect("the event snapshot wakes the owner");
                let snapshot = application
                    .take_page_snapshot()
                    .expect("the owner can take the event snapshot");
                application.apply_page_snapshot(snapshot, &TestMeasurer);
                assert_eq!(fixture_status_text(&application.model), expected_status);
            }

            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn radio_arrow_waits_for_keydown_then_activates_and_replays_keyup_on_new_focus() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();
            let first = application
                .model
                .fixture_keyboard_radio("fixture-radio-one")
                .unwrap();
            let second = application
                .model
                .fixture_keyboard_radio("fixture-radio-two")
                .unwrap();
            focus_fixture_keyboard_radio(&mut application.model, "fixture-radio-one");
            let generation = application.model.document_generation().unwrap();
            let down = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::ArrowRight,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            application.submit_page_effects(
                Some(generation),
                down.page_keydown_task,
                down.page_keyup_task,
                down.page_task,
                down.pending_link_default,
            );
            ApplicationHandler::event(
                &mut application,
                PlatformEvent::KeyUp {
                    window: WindowId::new(1),
                    key: KeyboardKey::ArrowRight,
                    shift: false,
                },
            );
            assert_eq!(application.deferred_radio_events.len(), 1);
            assert_eq!(application.model.focus_target(), Some(first));

            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let checked_second = application
                    .model
                    .retained_document
                    .as_ref()
                    .and_then(|(_, document)| document.input_checkedness(second))
                    == Some(true);
                let keyup_observed = fixture_status_text(&application.model)
                    == "Trusted fixture received keyup ArrowRight on another element.";
                if application.model.focus_target() == Some(second)
                    && checked_second
                    && keyup_observed
                {
                    break;
                }
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver.recv_timeout(remaining).expect(
                    "the keydown result, radio activation and replayed keyup wake the owner",
                );
                application.consume_page_updates(Some(&TestMeasurer));
                assert_eq!(application.error, None);
            }
            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(document.input_checkedness(first), Some(false));
            assert_eq!(document.input_checkedness(second), Some(true));
            assert!(application.pending_radio_defaults.is_empty());
            assert!(application.deferred_radio_events.is_empty());
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn label_activation_waits_for_default_result_capacity_before_dispatch() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            application.model.test_page_coordinates = false;
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();

            let (generation, label, checkbox, radio) = {
                let (generation, document) = application.model.retained_document.as_ref().unwrap();
                (
                    *generation,
                    element_with_id(document, "fixture-checkbox-label").unwrap(),
                    element_with_id(document, "fixture-checkbox").unwrap(),
                    element_with_id(document, "fixture-radio-one").unwrap(),
                )
            };
            for dispatch_result_id in 0..super::PENDING_DEFAULT_CAPACITY {
                application
                    .pending_radio_defaults
                    .push_back(PendingRadioDefault {
                        dispatch_result_id: dispatch_result_id as u64,
                        generation,
                        target: radio,
                        key: BrowserKey::ArrowRight,
                        shift: false,
                    });
            }

            application.submit_page_effects(
                Some(generation),
                None,
                None,
                Some(BrowserTaskEvent::Click { target: label }),
                None,
            );
            assert!(application.pending_label_defaults.is_empty());
            assert!(application.deferred_label_activation.is_some());
            assert_eq!(application.next_dispatch_result_id, Some(0));

            ApplicationHandler::event(
                &mut application,
                PlatformEvent::KeyDown {
                    window: WindowId::new(1),
                    key: KeyboardKey::Tab,
                    shift: false,
                },
            );
            assert_eq!(application.deferred_label_events.len(), 1);

            application.pending_radio_defaults.clear();
            application.submit_deferred_label_activation_if_ready();
            let pending = application
                .pending_label_defaults
                .front()
                .copied()
                .expect("available result capacity submits the queued label click");
            assert_eq!(pending.dispatch_result_id, 0);
            assert_eq!(application.next_dispatch_result_id, Some(1));
            assert!(application.deferred_label_activation.is_none());

            let first_radio = application
                .model
                .fixture_keyboard_radio("fixture-radio-one")
                .unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while application.model.focus_target() != Some(first_radio) {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("the correlated label click and deferred Tab wake the owner");
                application.consume_page_updates(Some(&TestMeasurer));
                assert_eq!(application.error, None);
            }

            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(document.input_checkedness(checkbox), Some(true));
            assert!(application.pending_label_defaults.is_empty());
            assert!(application.deferred_label_activation.is_none());
            assert!(application.deferred_label_events.is_empty());
            assert!(application.pending_tab_defaults.is_empty());
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn text_input_label_focuses_control_and_routes_committed_text() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            application.model.test_page_coordinates = false;
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();

            let (generation, label, input) = {
                let (generation, document) = application.model.retained_document.as_ref().unwrap();
                (
                    *generation,
                    element_with_id(document, "fixture-text-input-label").unwrap(),
                    element_with_id(document, "fixture-text-input").unwrap(),
                )
            };
            assert_eq!(
                application.model.fixture_label_control(label),
                Some(input),
                "the visible explicit label resolves to the supported text input"
            );
            let text_region = application
                .model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    application.model.element_ancestor_from_document(
                        &application.model.retained_document.as_ref().unwrap().1,
                        region.node,
                    ) == Some(label)
                })
                .copied()
                .expect("the text-input label has a scene hit region");
            let label_text_position = Point::new(
                text_region.rect.origin.x + text_region.rect.size.width * 0.5,
                CHROME_HEIGHT + text_region.rect.origin.y + text_region.rect.size.height * 0.5
                    - application.model.scroll_offset.y,
            );
            assert_eq!(
                application.model.element_click_target(label_text_position),
                Some(label)
            );
            let window = WindowId::new(1);
            application
                .model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: label_text_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                application.model.element_clicks.pressed_target(),
                Some(label)
            );
            let click = application
                .model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: label_text_position,
                    },
                    &TestMeasurer,
                )
                .unwrap()
                .page_task
                .expect("clicking label text routes its page click");
            assert!(
                matches!(click, BrowserTaskEvent::ClickWithPosition { target, .. } if target == label)
            );
            application.submit_page_effects(Some(generation), None, None, Some(click), None);

            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while application.model.focus_target() != Some(input) {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("the correlated label click focuses its text input");
                application.consume_page_updates(Some(&TestMeasurer));
                assert_eq!(application.error, None);
            }

            let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("東京")
                .expect("text fits the platform payload");
            let effects = application
                .model
                .event(
                    PlatformEvent::TextInput {
                        window: WindowId::new(1),
                        text,
                        commit_id: 1,
                        chunk_index: 0,
                        chunk_count: 1,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let task = effects
                .page_task
                .expect("the label-focused input receives committed text");
            assert!(matches!(
                task,
                BrowserTaskEvent::TextInput { target, .. } if target == input
            ));
            application.submit_page_task(task);
            let edit_deadline = std::time::Instant::now() + Duration::from_secs(5);
            while application
                .model
                .retained_document
                .as_ref()
                .and_then(|(_, document)| document.text_input_value(input))
                .as_deref()
                == Some("Acrolium input")
            {
                let remaining = edit_deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("committed text to the focused input publishes a worker snapshot");
                application.consume_page_updates(Some(&TestMeasurer));
                assert_eq!(application.error, None);
            }

            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(
                document.text_input_value(input).as_deref(),
                Some("東京Acrolium input")
            );
            assert_eq!(
                fixture_status_text(&application.model),
                "Fixture text: 東京Acrolium input",
                "the input listener observes the label-focused text commit"
            );
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn label_text_click_activates_then_focuses_its_control_before_replaying_input() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            application.model.test_page_coordinates = false;
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();

            let (generation, document) = application.model.retained_document.as_ref().unwrap();
            let generation = *generation;
            let label = element_with_id(document, "fixture-checkbox-label").unwrap();
            let checkbox = element_with_id(document, "fixture-checkbox").unwrap();
            assert_eq!(
                application.model.styles.as_ref().unwrap().get(label).cursor,
                acro_foundation::Cursor::Pointer
            );
            let region = application
                .model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    application
                        .model
                        .element_ancestor_from_document(document, region.node)
                        == Some(label)
                })
                .copied()
                .expect("label text has a hit region");
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                CHROME_HEIGHT + region.rect.origin.y + region.rect.size.height * 0.5
                    - application.model.scroll_offset.y,
            );
            assert_eq!(
                application.model.element_click_target(position),
                Some(label)
            );
            let window = WindowId::new(1);
            application
                .model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                application.model.element_clicks.pressed_target(),
                Some(label)
            );
            assert_eq!(
                application.model.element_click_target(position),
                Some(label)
            );
            let click = application
                .model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap()
                .page_task
                .expect("label text click becomes a page click task");
            assert!(
                matches!(click, BrowserTaskEvent::ClickWithPosition { target: click_target, .. } if click_target == label),
                "clicked checkbox={checkbox:?}, label={label:?}"
            );
            application.submit_page_effects(Some(generation), None, None, Some(click), None);
            assert_eq!(application.pending_label_defaults.len(), 1);

            ApplicationHandler::event(
                &mut application,
                PlatformEvent::KeyDown {
                    window,
                    key: KeyboardKey::Tab,
                    shift: false,
                },
            );
            assert_eq!(application.deferred_label_events.len(), 1);

            let first_radio = application
                .model
                .fixture_keyboard_radio("fixture-radio-one")
                .unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while application.model.focus_target() != Some(first_radio) {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("label activation and deferred Tab input wake the owner");
                application.consume_page_updates(Some(&TestMeasurer));
                assert_eq!(application.error, None);
            }

            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(document.input_checkedness(checkbox), Some(true));
            assert!(application.pending_label_defaults.is_empty());
            assert!(application.deferred_label_events.is_empty());
            assert!(application.pending_tab_defaults.is_empty());
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn focused_tab_keydown_keeps_its_target_until_default_is_allowed() {
            let mut model = rendered_model(800.0);
            let target = focus_fixture_keyboard_button(&mut model);

            let effects = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Tab,
                        shift: true,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(
                effects.page_keydown_task,
                Some(BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Tab,
                    shift: true,
                })
            );
            assert_eq!(model.focus_target(), Some(target));
        }

        #[test]
        fn chrome_and_internal_command_keys_do_not_dispatch_to_the_page() {
            let mut model = rendered_model(800.0);
            model.chrome_focus = Some(ChromeControl::Reload);
            let effects = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(effects.page_keydown_task, None);
            let effects = model
                .event(
                    PlatformEvent::KeyUp {
                        window: WindowId::new(1),
                        key: KeyboardKey::Space,
                        shift: true,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(effects.page_keyup_task, None);

            for key in [
                KeyboardKey::Back,
                KeyboardKey::Forward,
                KeyboardKey::Reload,
                KeyboardKey::Copy,
            ] {
                assert_eq!(browser_key(key), None);
            }
            assert_eq!(
                browser_key(KeyboardKey::Backspace),
                Some(BrowserKey::Backspace)
            );
            assert_eq!(browser_key(KeyboardKey::Delete), Some(BrowserKey::Delete));
            assert_eq!(browser_key(KeyboardKey::Other), Some(BrowserKey::Other));
        }

        #[test]
        fn space_keeps_keydown_keyup_and_click_on_their_existing_phases() {
            let mut model = rendered_model(800.0);
            let target = focus_fixture_keyboard_button(&mut model);
            let keydown = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                keydown.page_keydown_task,
                Some(BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Space,
                    shift: false,
                })
            );
            assert_eq!(keydown.page_task, None);

            let keyup = model
                .event(
                    PlatformEvent::KeyUp {
                        window: WindowId::new(1),
                        key: KeyboardKey::Space,
                        shift: true,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(keyup.page_keydown_task, None);
            assert_eq!(
                keyup.page_keyup_task,
                Some(BrowserTaskEvent::KeyUp {
                    target,
                    key: BrowserKey::Space,
                    shift: true,
                })
            );
            assert_eq!(
                keyup.page_task,
                Some(BrowserTaskEvent::KeyboardActivate {
                    target,
                    key: KeyboardActivationKey::Space,
                })
            );
        }

        #[test]
        fn focused_checkbox_activates_with_space_and_not_enter() {
            let mut model = rendered_model(800.0);
            let target = focus_fixture_keyboard_checkbox(&mut model);
            let window = WindowId::new(1);

            let enter = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                enter.page_keydown_task,
                Some(BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Enter,
                    shift: false,
                })
            );
            assert_eq!(enter.page_task, None);

            let down = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                down.page_keydown_task,
                Some(BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Space,
                    shift: false,
                })
            );
            let up = model
                .event(
                    PlatformEvent::KeyUp {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                up.page_keyup_task,
                Some(BrowserTaskEvent::KeyUp {
                    target,
                    key: BrowserKey::Space,
                    shift: false,
                })
            );
            assert_eq!(
                up.page_task,
                Some(BrowserTaskEvent::KeyboardActivate {
                    target,
                    key: KeyboardActivationKey::Space,
                })
            );
        }

        #[test]
        fn each_focused_fixture_radio_activates_with_space_and_not_enter() {
            for id in ["fixture-radio-one", "fixture-radio-two"] {
                let mut model = rendered_model(800.0);
                let target = focus_fixture_keyboard_radio(&mut model, id);
                let window = WindowId::new(1);

                let enter = model
                    .event(
                        PlatformEvent::KeyDown {
                            window,
                            key: KeyboardKey::Enter,
                            shift: false,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
                assert_eq!(enter.page_task, None);

                let down = model
                    .event(
                        PlatformEvent::KeyDown {
                            window,
                            key: KeyboardKey::Space,
                            shift: false,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
                assert_eq!(
                    down.page_keydown_task,
                    Some(BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::Space,
                        shift: false,
                    })
                );
                let up = model
                    .event(
                        PlatformEvent::KeyUp {
                            window,
                            key: KeyboardKey::Space,
                            shift: false,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
                assert_eq!(
                    up.page_task,
                    Some(BrowserTaskEvent::KeyboardActivate {
                        target,
                        key: KeyboardActivationKey::Space,
                    })
                );
            }
        }

        #[test]
        fn radio_arrows_wrap_focus_and_stage_click_after_cancelable_keydown() {
            let mut model = rendered_model(800.0);
            let first = model.fixture_keyboard_radio("fixture-radio-one").unwrap();
            let second = model.fixture_keyboard_radio("fixture-radio-two").unwrap();
            let generation = model.document_generation().unwrap();
            focus_fixture_keyboard_radio(&mut model, "fixture-radio-one");

            let down = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::ArrowLeft,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.focus_target(), Some(first));
            assert_eq!(
                down.page_keydown_task,
                Some(BrowserTaskEvent::KeyDown {
                    target: first,
                    key: BrowserKey::ArrowLeft,
                    shift: false,
                })
            );
            assert_eq!(down.page_task, None);

            let (changed, click) = model
                .apply_radio_arrow_default(generation, first, BrowserKey::ArrowLeft, &TestMeasurer)
                .unwrap();
            assert!(changed);
            assert_eq!(model.focus_target(), Some(second));
            assert_eq!(click, Some(BrowserTaskEvent::Click { target: second }));

            let (changed, click) = model
                .apply_radio_arrow_default(
                    generation,
                    second,
                    BrowserKey::ArrowRight,
                    &TestMeasurer,
                )
                .unwrap();
            assert!(changed);
            assert_eq!(model.focus_target(), Some(first));
            assert_eq!(click, Some(BrowserTaskEvent::Click { target: first }));
        }

        #[test]
        fn radio_arrow_default_result_respects_cancellation_and_target_correlation() {
            let mut model = rendered_model(800.0);
            let target = focus_fixture_keyboard_radio(&mut model, "fixture-radio-one");
            let generation = model.document_generation().unwrap();
            let pending = PendingRadioDefault {
                dispatch_result_id: 31,
                generation,
                target,
                key: BrowserKey::ArrowRight,
                shift: true,
            };
            let result = |key, shift, outcome| PageWorkerDispatchResult {
                task: BrowserTask::new(
                    generation,
                    BrowserTaskEvent::KeyDown { target, key, shift },
                )
                .with_dispatch_result_id(pending.dispatch_result_id),
                outcome,
            };
            let allowed = result(
                BrowserKey::ArrowRight,
                true,
                PageTaskDispatchOutcome {
                    keydown: Some(acro_script::ScriptKeyDownDispatchOutcome::default()),
                    ..PageTaskDispatchOutcome::default()
                },
            );
            let mut pending_defaults = VecDeque::from([pending]);
            let completed =
                take_completed_radio_default(&mut pending_defaults, generation, allowed).unwrap();
            assert!(completed.event_matches);
            assert!(completed.allowed);
            assert!(pending_defaults.is_empty());

            let prevented = result(
                BrowserKey::ArrowRight,
                true,
                PageTaskDispatchOutcome {
                    keydown: Some(acro_script::ScriptKeyDownDispatchOutcome {
                        default_prevented: true,
                        ..acro_script::ScriptKeyDownDispatchOutcome::default()
                    }),
                    ..PageTaskDispatchOutcome::default()
                },
            );
            let mut pending_defaults = VecDeque::from([pending]);
            let completed =
                take_completed_radio_default(&mut pending_defaults, generation, prevented).unwrap();
            assert!(completed.event_matches);
            assert!(!completed.allowed);

            let wrong_key = result(
                BrowserKey::ArrowLeft,
                true,
                PageTaskDispatchOutcome {
                    keydown: Some(acro_script::ScriptKeyDownDispatchOutcome::default()),
                    ..PageTaskDispatchOutcome::default()
                },
            );
            let mut pending_defaults = VecDeque::from([pending]);
            let completed =
                take_completed_radio_default(&mut pending_defaults, generation, wrong_key).unwrap();
            assert!(!completed.event_matches);
            assert!(!completed.allowed);
        }

        #[test]
        fn textarea_navigation_completion_correlates_generation_target_and_key() {
            let generation = FixtureNavigator::new().history.current_generation();
            let target = NodeId::from_index(1).unwrap();
            let pending = PendingTextareaNavigation {
                dispatch_result_id: 51,
                generation,
                target,
                key: BrowserKey::ArrowDown,
                shift: true,
            };
            let matching = PageWorkerDispatchResult {
                task: BrowserTask::new(
                    generation,
                    BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::ArrowDown,
                        shift: true,
                    },
                )
                .with_dispatch_result_id(pending.dispatch_result_id),
                outcome: PageTaskDispatchOutcome::default(),
            };
            let mut pending_defaults = VecDeque::from([pending]);
            let completed =
                take_completed_textarea_navigation(&mut pending_defaults, generation, matching)
                    .unwrap();
            assert!(completed.event_matches);
            assert!(pending_defaults.is_empty());

            let wrong_key = PageWorkerDispatchResult {
                task: BrowserTask::new(
                    generation,
                    BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::ArrowUp,
                        shift: true,
                    },
                )
                .with_dispatch_result_id(pending.dispatch_result_id),
                outcome: PageTaskDispatchOutcome::default(),
            };
            let mut pending_defaults = VecDeque::from([pending]);
            let completed =
                take_completed_textarea_navigation(&mut pending_defaults, generation, wrong_key)
                    .unwrap();
            assert!(!completed.event_matches);
        }

        #[test]
        fn label_default_result_respects_cancellation_and_target_correlation() {
            let model = rendered_model(800.0);
            let document = &model.retained_document.as_ref().unwrap().1;
            let label = element_with_id(document, "fixture-checkbox-label").unwrap();
            let other_label = element_with_id(document, "fixture-radio-one-label").unwrap();
            let generation = model.document_generation().unwrap();
            let pending = PendingLabelDefault {
                dispatch_result_id: 41,
                generation,
                label,
                focused_before: None,
            };
            let result = |target, outcome| PageWorkerDispatchResult {
                task: BrowserTask::new(generation, BrowserTaskEvent::Click { target })
                    .with_dispatch_result_id(pending.dispatch_result_id),
                outcome,
            };
            let allowed = result(
                label,
                PageTaskDispatchOutcome {
                    click: Some(acro_script::ScriptClickDispatchOutcome::default()),
                    ..PageTaskDispatchOutcome::default()
                },
            );
            let mut pending_defaults = VecDeque::from([pending]);
            let completed =
                take_completed_label_default(&mut pending_defaults, generation, allowed).unwrap();
            assert!(completed.event_matches);
            assert!(completed.allowed);
            assert!(pending_defaults.is_empty());

            let prevented = result(
                label,
                PageTaskDispatchOutcome {
                    click: Some(acro_script::ScriptClickDispatchOutcome {
                        default_prevented: true,
                        ..acro_script::ScriptClickDispatchOutcome::default()
                    }),
                    ..PageTaskDispatchOutcome::default()
                },
            );
            let mut pending_defaults = VecDeque::from([pending]);
            let completed =
                take_completed_label_default(&mut pending_defaults, generation, prevented).unwrap();
            assert!(completed.event_matches);
            assert!(!completed.allowed);

            let wrong_target = result(
                other_label,
                PageTaskDispatchOutcome {
                    click: Some(acro_script::ScriptClickDispatchOutcome::default()),
                    ..PageTaskDispatchOutcome::default()
                },
            );
            let mut pending_defaults = VecDeque::from([pending]);
            let completed =
                take_completed_label_default(&mut pending_defaults, generation, wrong_target)
                    .unwrap();
            assert!(!completed.event_matches);
            assert!(!completed.allowed);
        }

        #[test]
        fn primary_pointer_activates_the_fixture_checkbox_through_its_hit_box() {
            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_checkbox().unwrap();
            let rect = fixture_checkbox_rect(&model);
            let position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(
                matches!(release.page_task, Some(BrowserTaskEvent::ClickWithPosition { target: click_target, .. }) if click_target == target)
            );
            assert_eq!(model.keyboard.focused_target(), Some(target));
        }

        #[test]
        fn enter_submits_keydown_before_its_default_click() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();
            let target = focus_fixture_keyboard_button(&mut application.model);
            let generation = application.model.document_generation().unwrap();
            let effects = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                effects.page_keydown_task,
                Some(BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Enter,
                    shift: false,
                })
            );
            assert_eq!(
                effects.page_task,
                Some(BrowserTaskEvent::KeyboardActivate {
                    target,
                    key: KeyboardActivationKey::Enter,
                })
            );
            application.submit_page_effects(
                Some(generation),
                effects.page_keydown_task,
                effects.page_keyup_task,
                effects.page_task,
                effects.pending_link_default,
            );

            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while fixture_status_text(&application.model) != "Fixture button activated." {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("the ordered keydown and click tasks publish their final snapshot");
                if let Some(snapshot) = application.take_page_snapshot() {
                    application.apply_page_snapshot(snapshot, &TestMeasurer);
                }
            }

            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn space_submits_keyup_before_its_default_click() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();
            let target = focus_fixture_keyboard_button(&mut application.model);
            let generation = application.model.document_generation().unwrap();
            let initial_revision = application
                .model
                .worker_document()
                .unwrap()
                .mutation_revision();

            let down = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            application.submit_page_effects(
                Some(generation),
                down.page_keydown_task,
                down.page_keyup_task,
                down.page_task,
                down.pending_link_default,
            );

            let up = application
                .model
                .event(
                    PlatformEvent::KeyUp {
                        window: WindowId::new(1),
                        key: KeyboardKey::Space,
                        shift: true,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                up.page_keyup_task,
                Some(BrowserTaskEvent::KeyUp {
                    target,
                    key: BrowserKey::Space,
                    shift: true,
                })
            );
            assert_eq!(
                up.page_task,
                Some(BrowserTaskEvent::KeyboardActivate {
                    target,
                    key: KeyboardActivationKey::Space,
                })
            );
            application.submit_page_effects(
                Some(generation),
                up.page_keydown_task,
                up.page_keyup_task,
                up.page_task,
                up.pending_link_default,
            );

            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while fixture_status_text(&application.model) != "Fixture button activated." {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("keyup and its default click publish their ordered final snapshot");
                if let Some(snapshot) = application.take_page_snapshot() {
                    application.apply_page_snapshot(snapshot, &TestMeasurer);
                }
            }

            let final_revision = application
                .model
                .retained_document
                .as_ref()
                .unwrap()
                .1
                .mutation_revision();
            assert!(final_revision >= initial_revision + 4);
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn cross_page_navigation_drops_keyboard_tasks_captured_for_the_old_generation() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();
            let old_generation = application.model.document_generation().unwrap();
            let keyup_target = focus_fixture_keyboard_button(&mut application.model);
            let stale_keyup = application
                .model
                .event(
                    PlatformEvent::KeyUp {
                        window: WindowId::new(1),
                        key: KeyboardKey::ArrowUp,
                        shift: true,
                    },
                    &TestMeasurer,
                )
                .unwrap()
                .page_keyup_task
                .expect("visible focused fixture target produces a keyup task");
            assert!(matches!(
                stale_keyup,
                BrowserTaskEvent::KeyUp {
                    target,
                    key: BrowserKey::ArrowUp,
                    shift: true,
                } if target == keyup_target
            ));
            let details_link = application
                .model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target.starts_with("details.html"))
                .expect("the cross-page fixture link is visible")
                .target_node;
            for _ in 0..application.model.scene.link_hit_regions().len() + 3 {
                if application.model.focus_target() == Some(details_link) {
                    break;
                }
                assert!(application.model.focus_next_keyboard_target(true));
            }
            assert_eq!(application.model.links.focused_link(), Some(details_link));
            assert_eq!(application.model.focus_target(), Some(details_link));

            let effects = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let stale_keydown = effects.page_keydown_task.unwrap();
            assert_eq!(effects.page_task, None);
            assert!(effects.pending_link_default.is_some());
            assert!(matches!(
                stale_keydown,
                BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Enter,
                    ..
                } if effects.pending_link_default.as_ref().is_some_and(|request| request.source_node == target)
            ));
            assert_eq!(application.next_dispatch_result_id, Some(0));
            assert_eq!(
                application.page_worker.as_ref().unwrap().generation,
                old_generation
            );
            assert_eq!(
                application.model.navigation.location().page,
                FixturePage::Index
            );
            application.submit_page_effects(
                Some(old_generation),
                Some(stale_keydown),
                effects.page_keyup_task,
                effects.page_task,
                effects.pending_link_default,
            );
            assert_eq!(application.pending_link_defaults.len(), 1);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while application.model.navigation.location().page != FixturePage::Details {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if let Err(error) = wake_receiver.recv_timeout(remaining) {
                    panic!(
                        "the matching allowed keydown result releases link navigation: {error:?}; pending_defaults={} diagnostics={:?} exit={:?}",
                        application.pending_link_defaults.len(),
                        application
                            .page_worker
                            .as_ref()
                            .unwrap()
                            .worker
                            .dispatch_diagnostics(),
                        application
                            .page_worker
                            .as_ref()
                            .unwrap()
                            .worker
                            .exit_reason(),
                    );
                }
                application.consume_page_updates(Some(&TestMeasurer));
            }
            assert_eq!(
                application.model.navigation.location().page,
                FixturePage::Details
            );
            assert_ne!(
                application.page_worker.as_ref().unwrap().generation,
                old_generation
            );
            assert_eq!(
                application.submit_page_task_for_generation(old_generation, stale_keydown),
                None
            );
            assert_eq!(
                application.submit_page_task_for_generation(old_generation, stale_keyup),
                None
            );
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn prevented_enter_keydown_keeps_the_focused_link_on_the_current_page() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            let generation = application.model.document_generation().unwrap();
            let document = application.model.worker_document().unwrap();
            let worker_waker = application.event_loop_waker.clone().unwrap();
            let mut listener_registration_attempted = false;
            let worker = PageWorker::spawn_with_update_wakeup(
                generation,
                document,
                ScriptLimits::default(),
                DocumentSnapshotLimits::default(),
                move |task, runtime| {
                    if !listener_registration_attempted {
                        listener_registration_attempted = runtime
                            .evaluate("document.getElementById('fixture-page').addEventListener('keydown', function(event) { event.preventDefault(); });")
                            .is_ok();
                    }
                    match task.event() {
                        BrowserTaskEvent::KeyDown { target, key, shift } => {
                            PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                                target,
                                key.script_key(),
                                shift,
                            ))
                        }
                        _ => PageTaskDispatchOutcome::default(),
                    }
                },
                move || worker_waker(),
            )
            .unwrap();
            application.page_worker = Some(LivePageWorker { generation, worker });
            application.next_dispatch_result_id = Some(0);

            let target = application.model.scene.link_hit_regions()[0].target_node;
            for _ in 0..application.model.scene.link_hit_regions().len() {
                if application.model.links.focused_link() == Some(target) {
                    break;
                }
                assert!(
                    application
                        .model
                        .links
                        .focus_next_link(&application.model.scene, false)
                );
            }
            let effects = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(effects.pending_link_default.is_some());
            application.submit_page_effects(
                Some(generation),
                effects.page_keydown_task,
                effects.page_keyup_task,
                effects.page_task,
                effects.pending_link_default,
            );

            wake_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("preventDefault publishes a correlated keydown result");
            application.consume_page_updates(Some(&TestMeasurer));
            assert_eq!(
                application.model.navigation.location().page,
                FixturePage::Index
            );
            assert!(application.pending_link_defaults.is_empty());
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn allowed_tab_default_moves_focus_and_replays_queued_tab_input() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            application.sync_page_worker().unwrap();
            let generation = application.model.document_generation().unwrap();
            let button = focus_fixture_keyboard_button(&mut application.model);
            let checkbox = application.model.fixture_keyboard_checkbox().unwrap();
            let radio_one = application
                .model
                .fixture_keyboard_radio("fixture-radio-one")
                .unwrap();
            let text_input = application.model.fixture_keyboard_text_input().unwrap();
            let effects = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Tab,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(application.model.focus_target(), Some(button));
            application.submit_page_effects(
                Some(generation),
                effects.page_keydown_task,
                effects.page_keyup_task,
                effects.page_task,
                effects.pending_link_default,
            );
            assert_eq!(application.pending_tab_defaults.len(), 1);
            application
                .deferred_tab_events
                .push_back(PlatformEvent::KeyUp {
                    window: WindowId::new(1),
                    key: KeyboardKey::Tab,
                    shift: false,
                });
            application
                .deferred_tab_events
                .push_back(PlatformEvent::KeyDown {
                    window: WindowId::new(1),
                    key: KeyboardKey::Tab,
                    shift: false,
                });

            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while !application.pending_tab_defaults.is_empty()
                || !application.deferred_tab_events.is_empty()
            {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("each allowed Tab default wakes the UI owner");
                application.consume_page_updates(Some(&TestMeasurer));
            }
            assert_eq!(application.model.focus_target(), Some(radio_one));
            assert_ne!(application.model.focus_target(), Some(checkbox));
            assert_ne!(application.model.focus_target(), Some(text_input));
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn prevented_tab_keydown_keeps_the_focused_control() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            let generation = application.model.document_generation().unwrap();
            let document = application.model.worker_document().unwrap();
            let worker_waker = application.event_loop_waker.clone().unwrap();
            let mut listener_registration_attempted = false;
            let worker = PageWorker::spawn_with_update_wakeup(
                generation,
                document,
                ScriptLimits::default(),
                DocumentSnapshotLimits::default(),
                move |task, runtime| {
                    if !listener_registration_attempted {
                        listener_registration_attempted = runtime
                            .evaluate("document.getElementById('fixture-page').addEventListener('keydown', function(event) { if (event.key === 'Tab') event.preventDefault(); });")
                            .is_ok();
                    }
                    match task.event() {
                        BrowserTaskEvent::KeyDown { target, key, shift } => {
                            PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                                target,
                                key.script_key(),
                                shift,
                            ))
                        }
                        _ => PageTaskDispatchOutcome::default(),
                    }
                },
                move || worker_waker(),
            )
            .unwrap();
            application.page_worker = Some(LivePageWorker { generation, worker });
            application.next_dispatch_result_id = Some(0);

            let button = focus_fixture_keyboard_button(&mut application.model);
            let effects = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Tab,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(application.model.focus_target(), Some(button));
            application.submit_page_effects(
                Some(generation),
                effects.page_keydown_task,
                effects.page_keyup_task,
                effects.page_task,
                effects.pending_link_default,
            );
            assert_eq!(application.pending_tab_defaults.len(), 1);

            wake_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("preventDefault publishes a correlated Tab keydown result");
            application.consume_page_updates(Some(&TestMeasurer));
            assert_eq!(application.model.focus_target(), Some(button));
            assert!(application.pending_tab_defaults.is_empty());
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn details_fixture_enter_navigates_after_an_uncancelled_keydown_result() {
            let mut application = InteractiveDemo {
                model: rendered_model_at(
                    FixtureLocation {
                        page: FixturePage::Details,
                        fragment: None,
                    },
                    800.0,
                ),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            let generation = application.model.document_generation().unwrap();
            let document = application.model.worker_document().unwrap();
            let worker_waker = application.event_loop_waker.clone().unwrap();
            let worker = super::spawn_fixture_worker(generation, document, worker_waker).unwrap();
            application.page_worker = Some(LivePageWorker { generation, worker });
            application.next_dispatch_result_id = Some(0);

            let target = application.model.scene.link_hit_regions()[0].target_node;
            assert!(
                application
                    .model
                    .links
                    .focus_next_link(&application.model.scene, false)
            );
            assert_eq!(application.model.links.focused_link(), Some(target));
            let effects = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                application.model.navigation.location().page,
                FixturePage::Details
            );
            assert_eq!(effects.page_task, None);
            assert!(effects.pending_link_default.is_some());
            application.submit_page_effects(
                Some(generation),
                effects.page_keydown_task,
                effects.page_keyup_task,
                effects.page_task,
                effects.pending_link_default,
            );

            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while application.model.navigation.location().page != FixturePage::Index {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("allowed Details keydown publishes its result");
                application.consume_page_updates(Some(&TestMeasurer));
            }
            assert_eq!(
                application.model.navigation.location().page,
                FixturePage::Index
            );
            assert_ne!(application.model.document_generation(), Some(generation));
            assert!(application.pending_link_defaults.is_empty());
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn details_fixture_enter_respects_prevent_default() {
            let mut application = InteractiveDemo {
                model: rendered_model_at(
                    FixtureLocation {
                        page: FixturePage::Details,
                        fragment: None,
                    },
                    800.0,
                ),
                ..InteractiveDemo::default()
            };
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            application.event_loop_waker = Some(Arc::new(move || {
                let _ = wake_sender.try_send(());
            }));
            let generation = application.model.document_generation().unwrap();
            let document = application.model.worker_document().unwrap();
            let worker_waker = application.event_loop_waker.clone().unwrap();
            let mut listener_registration_attempted = false;
            let worker = PageWorker::spawn_with_update_wakeup(
                generation,
                document,
                ScriptLimits::default(),
                DocumentSnapshotLimits::default(),
                move |task, runtime| {
                    if !listener_registration_attempted {
                        listener_registration_attempted = runtime
                            .evaluate("document.getElementById('return-demo').addEventListener('keydown', function(event) { event.preventDefault(); });")
                            .is_ok();
                    }
                    match task.event() {
                        BrowserTaskEvent::KeyDown { target, key, shift } => {
                            PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                                target,
                                key.script_key(),
                                shift,
                            ))
                        }
                        _ => PageTaskDispatchOutcome::default(),
                    }
                },
                move || worker_waker(),
            )
            .unwrap();
            application.page_worker = Some(LivePageWorker { generation, worker });
            application.next_dispatch_result_id = Some(0);

            let target = application.model.scene.link_hit_regions()[0].target_node;
            assert!(
                application
                    .model
                    .links
                    .focus_next_link(&application.model.scene, false)
            );
            assert_eq!(application.model.links.focused_link(), Some(target));
            let effects = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                application.model.navigation.location().page,
                FixturePage::Details
            );
            assert!(effects.pending_link_default.is_some());
            application.submit_page_effects(
                Some(generation),
                effects.page_keydown_task,
                effects.page_keyup_task,
                effects.page_task,
                effects.pending_link_default,
            );

            wake_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("preventDefault publishes the Details keydown result");
            application.consume_page_updates(Some(&TestMeasurer));
            assert_eq!(
                application.model.navigation.location().page,
                FixturePage::Details
            );
            assert!(application.pending_link_defaults.is_empty());
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn keyboard_activated_fixture_link_defers_navigation_until_worker_result() {
            let mut model = rendered_model(800.0);
            let action_target = model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target.as_ref() == "#script-action")
                .expect("trusted script action link renders")
                .target_node;
            for _ in 0..model.scene.link_hit_regions().len() {
                if model.links.focused_link() == Some(action_target) {
                    break;
                }
                assert!(model.links.focus_next_link(&model.scene, false));
            }
            assert_eq!(model.links.focused_link(), Some(action_target));
            let document = model
                .worker_document()
                .expect("fixture document is retained");
            let target = element_with_id(&document, "run-script")
                .expect("action link has a stable DOM node");
            let effects = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(effects.page_task, None);
            let request = effects
                .pending_link_default
                .expect("focused link navigation waits for its keydown result");
            assert_eq!(request.source_node, action_target);
            assert_eq!(request.href.as_ref(), "#script-action");
            assert!(matches!(
                effects.page_keydown_task,
                Some(BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Enter,
                    shift: false,
                }) if target == action_target
            ));
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert_eq!(
                model
                    .worker_document()
                    .and_then(|document| element_with_id(&document, "run-script")),
                Some(target)
            );
        }

        #[test]
        fn link_default_requires_a_matching_uncancelled_current_keydown_result() {
            let mut model = rendered_model(800.0);
            let target = model.scene.link_hit_regions()[0].target_node;
            for _ in 0..model.scene.link_hit_regions().len() {
                if model.links.focused_link() == Some(target) {
                    break;
                }
                assert!(model.links.focus_next_link(&model.scene, false));
            }
            assert_eq!(model.links.focused_link(), Some(target));
            let generation = model.document_generation().unwrap();
            let request = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap()
                .pending_link_default
                .expect("focused link Enter creates a pending default");
            let pending = PendingLinkDefault {
                dispatch_result_id: 17,
                generation,
                request,
            };
            let result = |outcome| PageWorkerDispatchResult {
                task: BrowserTask::new(
                    generation,
                    BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::Enter,
                        shift: false,
                    },
                )
                .with_dispatch_result_id(17),
                outcome,
            };
            let allowed = result(PageTaskDispatchOutcome {
                keydown: Some(acro_script::ScriptKeyDownDispatchOutcome::default()),
                ..PageTaskDispatchOutcome::default()
            });
            let mut pending_defaults = VecDeque::from([pending.clone()]);
            assert_eq!(
                take_ready_link_default(&model, &mut pending_defaults, generation, allowed,),
                Some(pending.clone())
            );
            assert!(pending_defaults.is_empty());

            let prevented = result(PageTaskDispatchOutcome {
                keydown: Some(acro_script::ScriptKeyDownDispatchOutcome {
                    default_prevented: true,
                    ..acro_script::ScriptKeyDownDispatchOutcome::default()
                }),
                ..PageTaskDispatchOutcome::default()
            });
            let mut pending_defaults = VecDeque::from([pending.clone()]);
            assert_eq!(
                take_ready_link_default(&model, &mut pending_defaults, generation, prevented,),
                None
            );
            assert!(pending_defaults.is_empty());

            let interrupted = result(PageTaskDispatchOutcome {
                keydown: Some(acro_script::ScriptKeyDownDispatchOutcome::default()),
                script_error: Some(acro_script::ScriptError::Interrupted),
                ..PageTaskDispatchOutcome::default()
            });
            let mut pending_defaults = VecDeque::from([pending.clone()]);
            assert_eq!(
                take_ready_link_default(&model, &mut pending_defaults, generation, interrupted,),
                None
            );

            assert!(model.links.focus_next_link(&model.scene, false));
            let mut pending_defaults = VecDeque::from([pending]);
            assert_eq!(
                take_ready_link_default(&model, &mut pending_defaults, generation, allowed,),
                None
            );
        }

        #[test]
        fn tab_default_requires_a_matching_uncancelled_current_keydown_result() {
            let mut model = rendered_model(800.0);
            let target = focus_fixture_keyboard_button(&mut model);
            let generation = model.document_generation().unwrap();
            let pending = PendingTabDefault {
                dispatch_result_id: 23,
                generation,
                target,
                backwards: true,
            };
            let result = |outcome, shift| PageWorkerDispatchResult {
                task: BrowserTask::new(
                    generation,
                    BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::Tab,
                        shift,
                    },
                )
                .with_dispatch_result_id(pending.dispatch_result_id),
                outcome,
            };

            let allowed = result(
                PageTaskDispatchOutcome {
                    keydown: Some(acro_script::ScriptKeyDownDispatchOutcome::default()),
                    ..PageTaskDispatchOutcome::default()
                },
                true,
            );
            let mut pending_defaults = VecDeque::from([pending]);
            let completed =
                take_completed_tab_default(&mut pending_defaults, generation, allowed).unwrap();
            assert!(completed.event_matches);
            assert!(completed.allowed);
            assert!(pending_defaults.is_empty());

            let prevented = result(
                PageTaskDispatchOutcome {
                    keydown: Some(acro_script::ScriptKeyDownDispatchOutcome {
                        default_prevented: true,
                        ..acro_script::ScriptKeyDownDispatchOutcome::default()
                    }),
                    ..PageTaskDispatchOutcome::default()
                },
                true,
            );
            let mut pending_defaults = VecDeque::from([pending]);
            let completed =
                take_completed_tab_default(&mut pending_defaults, generation, prevented).unwrap();
            assert!(completed.event_matches);
            assert!(!completed.allowed);

            let interrupted = result(
                PageTaskDispatchOutcome {
                    keydown: Some(acro_script::ScriptKeyDownDispatchOutcome::default()),
                    script_error: Some(ScriptError::Interrupted),
                    ..PageTaskDispatchOutcome::default()
                },
                true,
            );
            let mut pending_defaults = VecDeque::from([pending]);
            let completed =
                take_completed_tab_default(&mut pending_defaults, generation, interrupted).unwrap();
            assert!(completed.event_matches);
            assert!(!completed.allowed);

            let wrong_direction = result(
                PageTaskDispatchOutcome {
                    keydown: Some(acro_script::ScriptKeyDownDispatchOutcome::default()),
                    ..PageTaskDispatchOutcome::default()
                },
                false,
            );
            let mut pending_defaults = VecDeque::from([pending]);
            let completed =
                take_completed_tab_default(&mut pending_defaults, generation, wrong_direction)
                    .unwrap();
            assert!(!completed.event_matches);
            assert!(!completed.allowed);

            assert!(model.focus_next_keyboard_target(false));
            assert!(!model.apply_tab_default(
                generation,
                pending.target,
                pending.backwards,
                &TestMeasurer,
            ).unwrap());
        }

        #[test]
        fn tab_and_shift_tab_include_fixture_controls_in_document_order() {
            let mut model = rendered_model(800.0);
            let button = model.fixture_keyboard_button().unwrap();
            let checkbox = model.fixture_keyboard_checkbox().unwrap();
            let radio_one = model.fixture_keyboard_radio("fixture-radio-one").unwrap();
            let radio_two = model.fixture_keyboard_radio("fixture-radio-two").unwrap();
            let radio_tab_targets = model.fixture_radio_tab_targets();
            let text_input = model.fixture_keyboard_text_input().unwrap();
            let reset_input = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "fixture-reset-input",
            )
            .unwrap();
            let action_input = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "fixture-action-input",
            )
            .unwrap();
            let textarea = model.fixture_keyboard_textarea().unwrap();
            let listbox = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "fixture-listbox",
            )
            .unwrap();
            let single_select = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "fixture-single-select",
            )
            .unwrap();
            assert_eq!(
                model.page_focus_kind_for_target(listbox),
                Some(PageFocusKind::Select)
            );
            let mut expected = model
                .scene
                .link_hit_regions()
                .iter()
                .map(|region| region.target_node)
                .chain(Some(button))
                .chain(Some(checkbox))
                .chain(radio_tab_targets.iter().flatten().copied())
                .chain(Some(text_input))
                .chain(Some(reset_input))
                .chain(Some(action_input))
                .chain(Some(listbox))
                .chain(Some(textarea))
                .chain(Some(single_select))
                .collect::<Vec<_>>();
            expected.sort_unstable();
            assert!(expected.contains(&text_input));
            assert!(expected.contains(&radio_one));
            assert!(!expected.contains(&radio_two));

            for control in [ChromeControl::Reload, ChromeControl::Address] {
                press_tab(&mut model, false);
                assert_eq!(model.chrome_focus, Some(control));
                assert_eq!(model.focus_target(), None);
                assert_eq!(model.rendered_focus_target, None);
            }

            for target in expected.iter().copied() {
                press_tab(&mut model, false);
                assert_eq!(model.chrome_focus, None);
                assert_eq!(model.focus_target(), Some(target));
                assert_eq!(model.rendered_focus_target, Some(target));
            }

            for (shift, expected_focus, expected_chrome_focus) in [
                (false, None, None),
                (false, None, Some(ChromeControl::Reload)),
                (true, None, None),
                (true, expected.last().copied(), None),
            ] {
                press_tab(&mut model, shift);
                assert_eq!(model.focus_target(), expected_focus);
                assert_eq!(model.chrome_focus, expected_chrome_focus);
                assert_eq!(model.rendered_focus_target, expected_focus);
            }
        }

        #[test]
        fn size_one_select_is_a_tab_stop_and_arrow_keys_change_its_selection() {
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let mut model = rendered_model(800.0);
            let select = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "fixture-listbox",
            )
            .unwrap();
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_element_attribute_value(select, "size", "1")
                .unwrap();
            model.refresh_page_focus_candidates();
            assert_eq!(
                model.page_focus_kind_for_target(select),
                Some(PageFocusKind::Select)
            );
            assert!(
                model
                    .page_focus_candidates
                    .iter()
                    .any(|candidate| candidate.target == select)
            );
            tab_to_keyboard_control(&mut model, select);
            assert_eq!(model.focus_target(), Some(select));

            let mut application = InteractiveDemo {
                model,
                event_loop_waker: Some(Arc::new(move || {
                    let _ = wake_sender.try_send(());
                })),
                ..InteractiveDemo::default()
            };
            application.sync_page_worker().unwrap();
            assert_eq!(application.model.focus_target(), Some(select));

            for (key, expected_index, expected_status) in [
                (KeyboardKey::ArrowDown, 2, "Listbox change: evening (2)"),
                (KeyboardKey::ArrowUp, 0, "Listbox change: morning (0)"),
            ] {
                let effects = application
                    .model
                    .event(
                        PlatformEvent::KeyDown {
                            window: WindowId::new(1),
                            key,
                            shift: false,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
                application.submit_page_task(effects.page_keydown_task.unwrap());
                apply_next_worker_snapshot(&mut application, &wake_receiver);
                let document = &application.model.retained_document.as_ref().unwrap().1;
                assert_eq!(document.select_selected_index(select), Some(expected_index));
                assert_eq!(fixture_status_text(&application.model), expected_status);
                assert_eq!(application.model.focus_target(), Some(select));
            }
        }

        #[test]
        fn supported_focus_candidates_follow_dom_order_and_filter_hidden_disabled_nodes() {
            let mut model = rendered_model_with_html(
                r##"<main>
                    <div style="display:flex">
                        <button id="dom-first" style="order:3">First</button>
                        <button id="dom-second" style="order:-3">Second</button>
                    </div>
                    <input type="checkbox">
                    <form>
                        <input type="radio" name="choice">
                        <input type="radio" name="choice" checked>
                        <input type="radio" name="choice">
                    </form>
                    <form><input type="radio" name="choice"></form>
                    <form id="external-owner"></form>
                    <input id="explicit-radio-one" type="radio" name="explicit" form="external-owner">
                    <input id="explicit-radio-two" type="radio" name="explicit" form="external-owner">
                    <input type="text">
                    <textarea id="readonly-textarea" readonly></textarea>
                    <input id="reset-input" type="reset">
                    <input id="action-input" type="button" value="Run">
                    <button id="hidden-display" style="display:none">Hidden display</button>
                    <div style="display:none"><div><button id="hidden-ancestor">Hidden ancestor</button></div></div>
                    <button id="hidden-visibility" style="visibility:hidden">Hidden visibility</button>
                    <fieldset disabled>
                        <legend><button id="legend-exempt">Legend exempt</button></legend>
                        <button id="disabled-control">Disabled</button>
                        <input id="disabled-reset-input" type="reset">
                        <input id="disabled-action-input" type="button" disabled>
                        <textarea id="disabled-textarea"></textarea>
                    </fieldset>
                    <a href="#destination" style="pointer-events:none">Link</a><span id="destination"></span>
                </main>"##,
                800.0,
            );
            model.refresh_page_focus_candidates();

            let kinds = model
                .page_focus_candidates
                .iter()
                .map(|candidate| candidate.kind)
                .collect::<Vec<_>>();
            assert_eq!(
                kinds,
                [
                    PageFocusKind::Button,
                    PageFocusKind::Button,
                    PageFocusKind::Checkbox,
                    PageFocusKind::Radio,
                    PageFocusKind::Radio,
                    PageFocusKind::Radio,
                    PageFocusKind::Radio,
                    PageFocusKind::Radio,
                    PageFocusKind::Radio,
                    PageFocusKind::TextInput,
                    PageFocusKind::TextInput,
                    PageFocusKind::Button,
                    PageFocusKind::Button,
                    PageFocusKind::Button,
                    PageFocusKind::Link,
                ]
            );
            let first_button =
                element_with_id(&model.retained_document.as_ref().unwrap().1, "dom-first").unwrap();
            let second_button =
                element_with_id(&model.retained_document.as_ref().unwrap().1, "dom-second")
                    .unwrap();
            assert_eq!(model.page_focus_candidates[0].target, first_button);
            assert_eq!(model.page_focus_candidates[1].target, second_button);

            let radios = model
                .page_focus_candidates
                .iter()
                .filter(|candidate| candidate.kind == PageFocusKind::Radio)
                .copied()
                .collect::<Vec<_>>();
            assert_eq!(radios.len(), 6);
            assert_eq!(
                radios
                    .iter()
                    .map(|candidate| candidate.radio_tab_stop)
                    .collect::<Vec<_>>(),
                [false, true, false, true, true, false]
            );
            let document = &model.retained_document.as_ref().unwrap().1;
            assert_eq!(document.input_checkedness(radios[1].target), Some(true));
            assert!(
                model
                    .page_focus_candidates
                    .iter()
                    .any(|candidate| candidate.target
                        == element_with_id(document, "readonly-textarea").unwrap())
            );
            for id in [
                "hidden-display",
                "hidden-ancestor",
                "hidden-visibility",
                "disabled-control",
                "disabled-action-input",
                "disabled-textarea",
            ] {
                let target = element_with_id(document, id).unwrap();
                assert!(
                    !model
                        .page_focus_candidates
                        .iter()
                        .any(|candidate| candidate.target == target)
                );
            }
            let explicit_radio_one = element_with_id(document, "explicit-radio-one").unwrap();
            let explicit_radio_two = element_with_id(document, "explicit-radio-two").unwrap();
            assert_eq!(
                model.radio_group_neighbor(explicit_radio_one, BrowserKey::ArrowRight),
                Some(explicit_radio_two),
                "explicit form ownership shares focus and arrow navigation"
            );

            let expected_tab_targets = model
                .page_focus_candidates
                .iter()
                .filter(|candidate| candidate.radio_tab_stop)
                .map(|candidate| candidate.target)
                .collect::<Vec<_>>();
            model.chrome_focus = Some(ChromeControl::Address);
            for target in &expected_tab_targets {
                assert!(model.focus_next_keyboard_target(false));
                assert_eq!(model.focus_target(), Some(*target));
            }
            assert!(model.focus_next_keyboard_target(false));
            assert_eq!(model.focus_target(), None);

            model
                .links
                .set_focused_link(&model.scene, expected_tab_targets.last().copied());
            for target in expected_tab_targets.iter().rev().skip(1) {
                assert!(model.focus_next_keyboard_target(true));
                assert_eq!(model.focus_target(), Some(*target));
            }
            assert!(model.focus_next_keyboard_target(true));
            assert_eq!(model.focus_target(), None);
            assert_eq!(model.chrome_focus, Some(ChromeControl::Address));
        }

        #[test]
        fn tabindex_orders_supported_candidates_and_keeps_dom_order_for_ties_and_defaults() {
            let mut model = rendered_model_with_html(
                r#"<main>
                    <button id="default-before">Default before</button>
                    <button id="positive-large" tabindex="2147483648">Large</button>
                    <button id="positive-one-first" tabindex="1">One first</button>
                    <button id="positive-one-tie" tabindex="01">One tie</button>
                    <button id="positive-one-prefix" tabindex="1trailing">Digit prefix</button>
                    <button id="positive-two" tabindex="  +0002">Two</button>
                    <button id="positive-huge" tabindex="999999999999999999999999999999">Huge</button>
                    <button id="zero" tabindex="0">Zero</button>
                    <button id="invalid" tabindex="not-an-integer">Invalid</button>
                    <button id="negative" tabindex="-1">Negative</button>
                    <button id="default-after">Default after</button>
                </main>"#,
                800.0,
            );
            model.refresh_page_focus_candidates();

            let document = &model.retained_document.as_ref().unwrap().1;
            let target = |id| element_with_id(document, id).unwrap();
            let dom_order = [
                "default-before",
                "positive-large",
                "positive-one-first",
                "positive-one-tie",
                "positive-one-prefix",
                "positive-two",
                "positive-huge",
                "zero",
                "invalid",
                "negative",
                "default-after",
            ]
            .map(target);
            assert_eq!(
                model
                    .page_focus_candidates
                    .iter()
                    .map(|candidate| candidate.target)
                    .collect::<Vec<_>>(),
                dom_order
            );

            let expected = [
                "positive-one-first",
                "positive-one-tie",
                "positive-one-prefix",
                "positive-two",
                "positive-large",
                "positive-huge",
                "default-before",
                "zero",
                "invalid",
                "default-after",
            ]
            .map(target);
            model.chrome_focus = Some(ChromeControl::Address);
            for expected_target in expected {
                assert!(model.focus_next_keyboard_target(false));
                assert_eq!(model.focus_target(), Some(expected_target));
            }
            assert!(model.focus_next_keyboard_target(false));
            assert_eq!(model.focus_target(), None);

            assert!(model.focus_next_keyboard_target(true));
            assert_eq!(model.focus_target(), Some(*expected.last().unwrap()));
            for expected_target in expected.iter().rev().skip(1) {
                assert!(model.focus_next_keyboard_target(true));
                assert_eq!(model.focus_target(), Some(*expected_target));
            }
        }

        #[test]
        fn negative_tabindex_remains_pointer_focusable_and_uses_dom_order_as_tab_anchor() {
            let mut model = rendered_model_with_html(
                r#"<main>
                    <button id="positive-before" tabindex="2">Before</button>
                    <button id="negative" tabindex="-1">Negative</button>
                    <button id="positive-after" tabindex="1">After</button>
                    <button id="default-after">Default</button>
                </main>"#,
                800.0,
            );
            model.refresh_page_focus_candidates();

            let document = &model.retained_document.as_ref().unwrap().1;
            let negative = element_with_id(document, "negative").unwrap();
            let positive_before = element_with_id(document, "positive-before").unwrap();
            let positive_after = element_with_id(document, "positive-after").unwrap();
            assert_eq!(model.pointer_focus_target(negative), Some(negative));
            assert_eq!(
                model.page_focus_kind_for_target(negative),
                Some(PageFocusKind::Button)
            );

            model
                .keyboard
                .set_focused_target(&model.scene, Some(negative));
            assert!(model.focus_next_keyboard_target(false));
            assert_eq!(model.focus_target(), Some(positive_after));

            model
                .keyboard
                .set_focused_target(&model.scene, Some(negative));
            assert!(model.focus_next_keyboard_target(true));
            assert_eq!(model.focus_target(), Some(positive_before));
        }

        #[test]
        fn tabindex_uses_one_checked_or_fallback_radio_representative() {
            let mut model = rendered_model_with_html(
                r#"<main>
                    <form>
                        <input id="unchecked-first" type="radio" name="unchecked" tabindex="7">
                        <input id="unchecked-second" type="radio" name="unchecked" tabindex="3">
                    </form>
                    <form>
                        <input id="checked-first" type="radio" name="checked" tabindex="8">
                        <input id="checked-representative" type="radio" name="checked" tabindex="2" checked>
                        <input id="checked-last" type="radio" name="checked" tabindex="1">
                    </form>
                    <button id="default">Default</button>
                </main>"#,
                800.0,
            );
            model.refresh_page_focus_candidates();

            let (unchecked_first, checked_representative, checked_last, default_target) = {
                let document = &model.retained_document.as_ref().unwrap().1;
                let target = |id| element_with_id(document, id).unwrap();
                (
                    target("unchecked-first"),
                    target("checked-representative"),
                    target("checked-last"),
                    target("default"),
                )
            };
            assert!(
                model
                    .page_focus_candidates
                    .iter()
                    .find(|candidate| candidate.target == unchecked_first)
                    .unwrap()
                    .radio_tab_stop
            );
            assert!(
                model
                    .page_focus_candidates
                    .iter()
                    .find(|candidate| candidate.target == checked_representative)
                    .unwrap()
                    .radio_tab_stop
            );
            assert_eq!(
                model.radio_group_neighbor(checked_representative, BrowserKey::ArrowRight),
                Some(checked_last)
            );

            model.chrome_focus = Some(ChromeControl::Address);
            for expected in [checked_representative, unchecked_first, default_target] {
                assert!(model.focus_next_keyboard_target(false));
                assert_eq!(model.focus_target(), Some(expected));
            }
        }

        #[test]
        fn focus_candidate_scratch_has_a_bounded_logical_payload() {
            let max_nodes = acro_dom::DEFAULT_MAX_DOCUMENT_NODES;
            let candidate_bytes = std::mem::size_of::<PageFocusCandidate>() * max_nodes;
            let focus_order_bytes = std::mem::size_of::<u32>() * max_nodes;
            let radio_index_bytes = std::mem::size_of::<u32>() * max_nodes;
            let node_flag_bytes = std::mem::size_of::<u32>() * max_nodes;

            assert_eq!(std::mem::size_of::<PageFocusCandidate>(), 12);
            assert_eq!(
                candidate_bytes + focus_order_bytes + radio_index_bytes + node_flag_bytes,
                1_572_864
            );
        }

        #[test]
        fn semantic_control_kinds_route_activation_and_radio_arrow_defaults() {
            let mut model = rendered_model_with_html(
                r#"<button>Action</button>
                    <input id="reset-control" type="reset">
                    <input id="action-control" type="button" value="Run">
                    <input type="checkbox">
                    <form>
                        <input type="radio" name="choices">
                        <input type="radio" name="choices" checked>
                        <input type="radio" name="choices">
                    </form>
                    <input type="text">"#,
                800.0,
            );
            model.refresh_page_focus_candidates();
            let button = model
                .page_focus_candidates
                .iter()
                .find(|candidate| candidate.kind == PageFocusKind::Button)
                .unwrap()
                .target;
            let checkbox = model
                .page_focus_candidates
                .iter()
                .find(|candidate| candidate.kind == PageFocusKind::Checkbox)
                .unwrap()
                .target;
            let input = model
                .page_focus_candidates
                .iter()
                .find(|candidate| candidate.kind == PageFocusKind::TextInput)
                .unwrap()
                .target;
            assert_eq!(
                model.fixture_keyboard_activation_task(button, KeyboardActivationKey::Enter),
                Some(BrowserTaskEvent::KeyboardActivate {
                    target: button,
                    key: KeyboardActivationKey::Enter,
                })
            );
            let reset_control = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "reset-control",
            )
            .unwrap();
            let action_control = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "action-control",
            )
            .unwrap();
            for key in [KeyboardActivationKey::Enter, KeyboardActivationKey::Space] {
                assert_eq!(
                    model.fixture_keyboard_activation_task(action_control, key),
                    Some(BrowserTaskEvent::KeyboardActivate {
                        target: action_control,
                        key,
                    })
                );
            }
            assert_eq!(
                model.fixture_keyboard_activation_task(reset_control, KeyboardActivationKey::Enter),
                Some(BrowserTaskEvent::KeyboardActivate {
                    target: reset_control,
                    key: KeyboardActivationKey::Enter,
                })
            );
            assert_eq!(
                model.fixture_keyboard_activation_task(reset_control, KeyboardActivationKey::Space),
                Some(BrowserTaskEvent::KeyboardActivate {
                    target: reset_control,
                    key: KeyboardActivationKey::Space,
                })
            );
            assert_eq!(
                model.fixture_keyboard_activation_task(checkbox, KeyboardActivationKey::Enter),
                None
            );
            assert_eq!(
                model.fixture_keyboard_activation_task(checkbox, KeyboardActivationKey::Space),
                Some(BrowserTaskEvent::KeyboardActivate {
                    target: checkbox,
                    key: KeyboardActivationKey::Space,
                })
            );
            assert_eq!(
                model.fixture_keyboard_activation_task(input, KeyboardActivationKey::Space),
                None
            );

            model
                .keyboard
                .set_focused_target(&model.scene, Some(button));
            let enter = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                enter.page_task,
                Some(BrowserTaskEvent::KeyboardActivate {
                    target: button,
                    key: KeyboardActivationKey::Enter,
                })
            );

            model
                .keyboard
                .set_focused_target(&model.scene, Some(checkbox));
            model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let space_release = model
                .event(
                    PlatformEvent::KeyUp {
                        window: WindowId::new(1),
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                space_release.page_task,
                Some(BrowserTaskEvent::KeyboardActivate {
                    target: checkbox,
                    key: KeyboardActivationKey::Space,
                })
            );

            let radios = model
                .page_focus_candidates
                .iter()
                .filter(|candidate| candidate.kind == PageFocusKind::Radio)
                .map(|candidate| candidate.target)
                .collect::<Vec<_>>();
            assert_eq!(radios.len(), 3);
            let generation = model.document_generation().unwrap();
            model
                .keyboard
                .set_focused_target(&model.scene, Some(radios[0]));
            for (target, key, expected) in [
                (radios[0], KeyboardKey::ArrowRight, radios[1]),
                (radios[1], KeyboardKey::ArrowRight, radios[2]),
                (radios[2], KeyboardKey::ArrowRight, radios[0]),
                (radios[0], KeyboardKey::ArrowLeft, radios[2]),
            ] {
                if model.focus_target() != Some(target) {
                    model
                        .keyboard
                        .set_focused_target(&model.scene, Some(target));
                }
                let effects = model
                    .event(
                        PlatformEvent::KeyDown {
                            window: WindowId::new(1),
                            key,
                            shift: false,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
                assert_eq!(
                    effects.page_keydown_task,
                    Some(BrowserTaskEvent::KeyDown {
                        target,
                        key: browser_key(key).unwrap(),
                        shift: false,
                    })
                );
                let (changed, click) = model
                    .apply_radio_arrow_default(
                        generation,
                        target,
                        browser_key(key).unwrap(),
                        &TestMeasurer,
                    )
                    .unwrap();
                assert!(changed);
                assert_eq!(model.focus_target(), Some(expected));
                assert_eq!(click, Some(BrowserTaskEvent::Click { target: expected }));
            }
        }

        #[test]
        fn pointer_click_focuses_id_independent_text_input() {
            let mut model = rendered_model_with_html(r#"<main><input type="text"></main>"#, 800.0);
            model.refresh_page_focus_candidates();
            let target = model
                .page_focus_candidates
                .iter()
                .find(|candidate| candidate.kind == PageFocusKind::TextInput)
                .unwrap()
                .target;
            let rect = model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match item {
                    HitTestItem::Box { node, rect, .. } if *node == target => Some(*rect),
                    _ => None,
                })
                .unwrap();
            let position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.focus_target(), Some(target));
            assert_eq!(model.focused_text_input_target(), Some(target));

            let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("typed")
                .expect("committed text fits the platform payload");
            let input = model
                .event(
                    PlatformEvent::TextInput {
                        window,
                        text,
                        commit_id: 1,
                        chunk_index: 0,
                        chunk_count: 1,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                input.page_task,
                Some(BrowserTaskEvent::TextInput {
                    target,
                    text,
                    commit_id: 1,
                    chunk_index: 0,
                    chunk_count: 1,
                })
            );
            let application = InteractiveDemo {
                model,
                ..InteractiveDemo::default()
            };
            assert!(MacWindowHandler::text_input_allowed(&application));
        }

        #[test]
        fn disabled_fixture_controls_leave_tab_order_and_drop_user_routes() {
            let mut model = rendered_model(800.0);
            let button = model.fixture_keyboard_button().unwrap();
            let checkbox = model.fixture_keyboard_checkbox().unwrap();
            let radio_one = model.fixture_keyboard_radio("fixture-radio-one").unwrap();
            let radio_two = model.fixture_keyboard_radio("fixture-radio-two").unwrap();
            let text_input = model.fixture_keyboard_text_input().unwrap();
            let (_, document) = model.retained_document.as_mut().unwrap();
            for target in [button, checkbox, radio_one, radio_two, text_input] {
                document
                    .set_element_attribute(target, "disabled", "")
                    .unwrap();
            }
            assert_eq!(model.fixture_keyboard_button(), None);
            assert_eq!(model.fixture_keyboard_checkbox(), None);
            assert_eq!(model.fixture_keyboard_radio("fixture-radio-one"), None);
            assert_eq!(model.fixture_keyboard_radio("fixture-radio-two"), None);
            assert_eq!(model.fixture_keyboard_text_input(), None);
            assert_eq!(model.focus_target(), None);
            for target in [button, checkbox, radio_one, radio_two, text_input] {
                assert_eq!(model.fixture_element_click_task(target), None);
            }

            let first_link = model.scene.link_hit_regions()[0].target_node;
            for (expected, expected_chrome) in [
                (None, Some(ChromeControl::Reload)),
                (None, Some(ChromeControl::Address)),
                (Some(first_link), None),
            ] {
                press_tab(&mut model, false);
                assert_eq!(model.focus_target(), expected);
                assert_eq!(model.chrome_focus, expected_chrome);
                assert_ne!(model.focus_target(), Some(button));
                assert_ne!(model.focus_target(), Some(checkbox));
                assert_ne!(model.focus_target(), Some(radio_one));
                assert_ne!(model.focus_target(), Some(radio_two));
                assert_ne!(model.focus_target(), Some(text_input));
            }

            model.links.set_focused_link(&model.scene, None);
            model
                .keyboard
                .set_focused_target(&model.scene, Some(button));
            assert_eq!(model.focus_target(), Some(button));
            let effects = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(effects.page_keydown_task, None);
            assert_eq!(effects.page_task, None);

            model.keyboard.set_focused_target(&model.scene, None);
            let button_text = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    model
                        .scene
                        .text_source(region.source)
                        .is_some_and(|source| source.contains("Run the fixture from the keyboard"))
                })
                .copied()
                .expect("fixture button has a text hit region");
            let position = Point::new(
                button_text.rect.origin.x + button_text.rect.size.width * 0.5,
                CHROME_HEIGHT + button_text.rect.origin.y + button_text.rect.size.height * 0.5
                    - model.scroll_offset.y,
            );
            assert_eq!(model.element_hover_target(position), Some(button));
            assert_eq!(model.element_click_target(position), None);
            model.hover_target = Some(button);
            assert_eq!(model.fixture_active_target(), None);
        }

        #[test]
        fn pointer_activating_fixture_text_input_transfers_focus_and_window_blur_clears_it() {
            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_text_input().unwrap();
            let rect = fixture_text_input_rect(&model);
            let position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );
            let base_background = model.styles.as_ref().unwrap().get(target).background;
            let focus_background = acro_style::Color::rgb(255, 237, 213);
            let window = WindowId::new(1);

            let press = model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.keyboard.focused_target(), Some(target));
            let metrics = model.metrics.expect("fixture model has surface metrics");
            let pointer_window_position = Point::new(position.x, position.y + CHROME_HEIGHT);
            let expected_caret = hit_text_input_caret(
                &model.scene,
                model.content_viewport(metrics),
                pointer_window_position,
            )
            .expect("focused text input exposes a caret hit region");
            assert_eq!(expected_caret.0, target);
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(model.keyboard.focused_target(), Some(target));
            assert_eq!(model.rendered_focus_target, Some(target));
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                focus_background
            );
            assert!(matches!(
                release.page_task,
                Some(BrowserTaskEvent::ClickWithPosition {
                    target: click_target,
                    caret_offset: Some(offset),
                    ..
                }) if click_target == target && offset == u32::try_from(expected_caret.1).unwrap()
            ));
            assert_eq!(
                press.page_task,
                Some(BrowserTaskEvent::SetTextInputSelection {
                    target,
                    anchor: u32::try_from(expected_caret.1).unwrap(),
                    focus: u32::try_from(expected_caret.1).unwrap(),
                })
            );
            assert!(model.text_input_pointer_gesture.is_none());

            let blur = model
                .event(
                    PlatformEvent::FocusChanged {
                        window,
                        focused: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(blur.redraw);
            assert_eq!(model.keyboard.focused_target(), None);
            assert_eq!(model.rendered_focus_target, None);
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                base_background
            );
        }

        #[test]
        fn pointer_drag_selects_input_graphemes_without_starting_page_selection() {
            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_text_input().unwrap();
            let rect = fixture_text_input_rect(&model);
            let down_position =
                Point::new(rect.origin.x + 2.0, rect.origin.y + rect.size.height * 0.5);
            let move_position = Point::new(rect.origin.x + rect.size.width * 0.5, down_position.y);
            let release_position =
                Point::new(rect.origin.x + rect.size.width - 2.0, down_position.y);
            let window = WindowId::new(1);
            let metrics = model.metrics.unwrap();

            let press = model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: down_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let anchor = hit_text_input_caret(
                &model.scene,
                model.content_viewport(metrics),
                Point::new(down_position.x, down_position.y + CHROME_HEIGHT),
            )
            .expect("focused input exposes a grapheme caret hit position")
            .1 as u32;
            assert_eq!(model.keyboard.focused_target(), Some(target));
            assert_eq!(
                press.page_task,
                Some(BrowserTaskEvent::SetTextInputSelection {
                    target,
                    anchor,
                    focus: anchor,
                })
            );
            assert!(model.text.selection().is_none());
            assert!(!model.text.has_pending_gesture());
            assert!(!model.images.has_pending_gesture());

            let moved = model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: move_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let expected_focus = hit_text_input_caret(
                &model.scene,
                model.content_viewport(metrics),
                Point::new(move_position.x, move_position.y + CHROME_HEIGHT),
            )
            .expect("pointer remains inside the focused text input")
            .1 as u32;
            assert_ne!(expected_focus, anchor);
            assert!(
                moved
                    .input_outcome
                    .is_some_and(|outcome| outcome.text_input_selection_drag_started)
            );
            assert_eq!(
                moved.page_task,
                Some(BrowserTaskEvent::SetTextInputSelection {
                    target,
                    anchor,
                    focus: expected_focus,
                })
            );
            assert!(model.text.selection().is_none());

            let released = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: release_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let release_focus = hit_text_input_caret(
                &model.scene,
                model.content_viewport(metrics),
                Point::new(release_position.x, release_position.y + CHROME_HEIGHT),
            )
            .expect("release remains inside the focused text input")
            .1 as u32;
            assert!(release_focus != anchor);
            assert_eq!(
                released.page_task,
                Some(BrowserTaskEvent::SetTextInputSelection {
                    target,
                    anchor,
                    focus: release_focus,
                })
            );
            assert!(model.text_input_pointer_gesture.is_none());
            assert!(model.text.selection().is_none());
            assert!(model.recent_primary_click.is_none());
        }

        #[test]
        fn text_input_double_click_selects_word_and_release_preserves_the_range() {
            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_text_input().unwrap();
            let rect = fixture_text_input_rect(&model);
            let position = Point::new(rect.origin.x + 2.0, rect.origin.y + rect.size.height * 0.5);
            let value = model
                .retained_document
                .as_ref()
                .unwrap()
                .1
                .text_input_value(target)
                .unwrap()
                .to_owned();
            let window = WindowId::new(1);
            let pointer_down = |model: &mut DemoModel| {
                model
                    .event(
                        PlatformEvent::PointerDown {
                            window,
                            button: PointerButton::Primary,
                            position,
                            shift: false,
                            alt: false,
                        },
                        &TestMeasurer,
                    )
                    .unwrap()
            };
            let pointer_up = |model: &mut DemoModel| {
                model
                    .event(
                        PlatformEvent::PointerUp {
                            window,
                            button: PointerButton::Primary,
                            position,
                        },
                        &TestMeasurer,
                    )
                    .unwrap()
            };

            let first_press = pointer_down(&mut model);
            let hit_offset = match first_press.page_task {
                Some(BrowserTaskEvent::SetTextInputSelection {
                    target: selection_target,
                    anchor,
                    focus,
                }) if selection_target == target && anchor == focus => anchor as usize,
                task => panic!("expected collapsed input selection task, got {task:?}"),
            };
            let (expected_anchor, expected_focus) = unicode_word_range_at(&value, hit_offset)
                .map(|(start, end)| (u32::try_from(start).unwrap(), u32::try_from(end).unwrap()))
                .unwrap();
            let first_release = pointer_up(&mut model);
            assert!(matches!(
                first_release.page_task,
                Some(BrowserTaskEvent::ClickWithPosition {
                    target: click_target,
                    caret_offset: Some(_),
                    ..
                }) if click_target == target
            ));
            assert!(model.recent_primary_click.is_some());

            let second_press = pointer_down(&mut model);
            assert_eq!(
                second_press.page_task,
                Some(BrowserTaskEvent::SetTextInputSelection {
                    target,
                    anchor: expected_anchor,
                    focus: expected_focus,
                })
            );
            assert!(
                model
                    .text_input_pointer_gesture
                    .is_some_and(|gesture| gesture.word_selected)
            );

            let second_release = pointer_up(&mut model);
            assert!(matches!(
                second_release.page_task,
                Some(BrowserTaskEvent::ClickAndDoubleClickWithPosition {
                    target: click_target,
                    caret_offset: None,
                    ..
                }) if click_target == target
            ));
            assert!(model.text_input_pointer_gesture.is_none());
            assert!(model.recent_primary_click.is_none());
        }

        #[test]
        fn primary_double_click_dispatches_for_a_non_input_fixture_element() {
            let mut model = rendered_model(800.0);
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    model
                        .scene
                        .text_source(region.source)
                        .is_some_and(|source| source.contains("Drag across this sentence"))
                })
                .copied()
                .expect("selection fixture text has a visible hit region");
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5 + CHROME_HEIGHT,
            );
            let hit_target_before_press = model
                .element_click_target(position)
                .expect("fixture text resolves to its paragraph");
            assert_ne!(
                Some(hit_target_before_press),
                model.fixture_keyboard_text_input()
            );
            let window = WindowId::new(1);
            let mut target = None;

            for click_index in 0..2 {
                let press = model
                    .event(
                        PlatformEvent::PointerDown {
                            window,
                            button: PointerButton::Primary,
                            position,
                            shift: false,
                            alt: false,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
                let candidate = model
                    .primary_click_candidate
                    .expect("primary press retains a click candidate");
                if click_index == 0 {
                    target = Some(candidate.target);
                } else {
                    assert_eq!(Some(candidate.target), target);
                    assert!(candidate.completes_double_click);
                }
                assert!(press.page_task.is_none());
                let target = target.unwrap();
                let release = model
                    .event(
                        PlatformEvent::PointerUp {
                            window,
                            button: PointerButton::Primary,
                            position,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
                if click_index == 0 {
                    assert!(
                        matches!(release.page_task, Some(BrowserTaskEvent::ClickWithPosition { target: click_target, .. }) if click_target == target)
                    );
                } else {
                    assert!(matches!(
                        release.page_task,
                        Some(BrowserTaskEvent::ClickAndDoubleClickWithPosition {
                            target: click_target,
                            caret_offset: None,
                            ..
                        }) if click_target == target
                    ));
                }
            }
        }

        #[test]
        fn text_input_selection_snapshot_keeps_pointer_drag_active() {
            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_text_input().unwrap();
            let value_length = model
                .retained_document
                .as_ref()
                .unwrap()
                .1
                .text_input_value(target)
                .unwrap()
                .len();
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_text_input_caret_offset(target, value_length)
                .unwrap();
            let rect = fixture_text_input_rect(&model);
            let down_position =
                Point::new(rect.origin.x + 2.0, rect.origin.y + rect.size.height * 0.5);
            let move_position = Point::new(rect.origin.x + rect.size.width * 0.5, down_position.y);
            let release_position =
                Point::new(rect.origin.x + rect.size.width - 2.0, down_position.y);
            let generation = model.document_generation().unwrap();
            let document = model.worker_document().unwrap();
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let worker = PageWorker::spawn_with_update_wakeup(
                generation,
                document,
                ScriptLimits::default(),
                DocumentSnapshotLimits::default(),
                |_, _| PageTaskDispatchOutcome::default(),
                move || {
                    let _ = wake_sender.try_send(());
                },
            )
            .expect("worker runtime starts");
            let mut application = InteractiveDemo {
                model,
                page_worker: Some(LivePageWorker { generation, worker }),
                ..InteractiveDemo::default()
            };
            let window = WindowId::new(1);
            let press = application
                .model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: down_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            submit_page_task_until_admitted(&mut application, generation, press.page_task.unwrap());

            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                if let Some(snapshot) = application.take_page_snapshot() {
                    application.apply_page_snapshot(snapshot, &TestMeasurer);
                    break;
                }
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("the pointer-down selection publishes a snapshot");
            }
            assert!(application.model.text_input_pointer_gesture.is_some());
            assert!(application.model.element_clicks.has_pending_gesture());

            let moved = application
                .model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: move_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(matches!(
                moved.page_task,
                Some(BrowserTaskEvent::SetTextInputSelection { target: moved_target, .. })
                    if moved_target == target
            ));
            let released = application
                .model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: release_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(matches!(
                released.page_task,
                Some(BrowserTaskEvent::SetTextInputSelection { target: released_target, .. })
                    if released_target == target
            ));
            assert!(application.model.text_input_pointer_gesture.is_none());
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown { .. })
            ));
        }

        #[test]
        fn text_input_pointer_gesture_clears_on_focus_loss_pointer_exit_and_reload() {
            let window = WindowId::new(1);
            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_text_input().unwrap();
            let rect = fixture_text_input_rect(&model);
            let position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.text_input_pointer_gesture.is_some());
            seed_recent_primary_click(&mut model, target, position);
            model
                .event(
                    PlatformEvent::FocusChanged {
                        window,
                        focused: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.text_input_pointer_gesture.is_none());
            assert!(model.recent_primary_click.is_none());

            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_text_input().unwrap();
            let rect = fixture_text_input_rect(&model);
            let position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            seed_recent_primary_click(&mut model, target, position);
            press_tab(&mut model, false);
            assert_ne!(model.focus_target(), Some(target));
            assert!(model.text_input_pointer_gesture.is_none());
            assert!(model.recent_primary_click.is_none());

            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_text_input().unwrap();
            let rect = fixture_text_input_rect(&model);
            let position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.text_input_pointer_gesture.is_some());
            seed_recent_primary_click(&mut model, target, position);
            model
                .event(PlatformEvent::PointerLeft { window }, &TestMeasurer)
                .unwrap();
            assert!(model.text_input_pointer_gesture.is_none());
            assert!(model.recent_primary_click.is_none());

            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_text_input().unwrap();
            let rect = fixture_text_input_rect(&model);
            let position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.text_input_pointer_gesture.is_some());
            seed_recent_primary_click(&mut model, target, position);
            let generation = model.document_generation().unwrap();
            model.reload(&TestMeasurer).unwrap();
            assert!(model.text_input_pointer_gesture.is_none());
            assert!(model.recent_primary_click.is_none());
            assert_ne!(model.document_generation(), Some(generation));
            assert_eq!(model.keyboard.focused_target(), None);
        }

        #[test]
        fn pointer_caret_task_runs_before_click_listener_value_changes() {
            let model = rendered_model(800.0);
            let target = model.fixture_keyboard_text_input().unwrap();
            let rect = fixture_text_input_rect(&model);
            let position = Point::new(rect.origin.x + 1.0, rect.origin.y + rect.size.height * 0.5);
            let generation = model.document_generation().unwrap();
            let document = model.worker_document().unwrap();
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let worker = PageWorker::spawn_with_update_wakeup(
                generation,
                document,
                ScriptLimits::default(),
                DocumentSnapshotLimits::default(),
                |task, runtime| {
                    if matches!(
                        task.event(),
                        BrowserTaskEvent::Click { .. }
                            | BrowserTaskEvent::ClickWithPosition { .. }
                            | BrowserTaskEvent::ClickAndDoubleClick { .. }
                            | BrowserTaskEvent::ClickAndDoubleClickWithPosition { .. }
                    ) {
                        let _ = runtime.evaluate(
                            "document.getElementById('fixture-text-input').value = 'after-click';",
                        );
                    }
                    PageTaskDispatchOutcome::default()
                },
                move || {
                    let _ = wake_sender.try_send(());
                },
            )
            .expect("worker runtime starts");
            let mut application = InteractiveDemo {
                model,
                page_worker: Some(LivePageWorker { generation, worker }),
                ..InteractiveDemo::default()
            };
            let window = WindowId::new(1);
            let press = application
                .model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(application.model.keyboard.focused_target(), Some(target));
            let pointer_window_position = Point::new(position.x, position.y + CHROME_HEIGHT);
            let expected_caret = hit_text_input_caret(
                &application.model.scene,
                application
                    .model
                    .content_viewport(application.model.metrics.unwrap()),
                pointer_window_position,
            )
            .expect("focused text input exposes a caret hit region");
            assert_eq!(expected_caret, (target, 0));
            assert_eq!(
                press.page_task,
                Some(BrowserTaskEvent::SetTextInputSelection {
                    target,
                    anchor: 0,
                    focus: 0,
                })
            );

            let release = application
                .model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(matches!(
                release.page_task,
                Some(BrowserTaskEvent::ClickWithPosition { target: click_target, caret_offset: Some(0), .. }) if click_target == target
            ));
            submit_page_task_until_admitted(&mut application, generation, press.page_task.unwrap());
            submit_page_task_until_admitted(
                &mut application,
                generation,
                release.page_task.unwrap(),
            );

            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while application
                .model
                .retained_document
                .as_ref()
                .and_then(|(_, document)| document.text_input_value(target))
                .as_deref()
                != Some("after-click")
            {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("caret and click tasks publish their ordered final snapshot");
                if let Some(snapshot) = application.take_page_snapshot() {
                    application.apply_page_snapshot(snapshot, &TestMeasurer);
                }
            }
            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(
                document.text_input_caret_offset(target),
                Some("after-click".len())
            );
            assert_eq!(
                document.text_input_value(target).as_deref(),
                Some("after-click")
            );
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn pointer_focusing_text_input_clears_tab_focused_link_before_enter() {
            let mut model = rendered_model(800.0);
            let window = WindowId::new(1);
            for _ in 0..3 {
                press_tab(&mut model, false);
            }
            let previously_focused_link = model
                .links
                .focused_link()
                .expect("Tab moves past the chrome to the first page link");
            assert_eq!(model.keyboard.focused_target(), None);

            let target = model.fixture_keyboard_text_input().unwrap();
            let rect = fixture_text_input_rect(&model);
            let position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(model.keyboard.focused_target(), Some(target));
            assert_eq!(model.links.focused_link(), None);
            assert_ne!(previously_focused_link, target);
            let generation = model.navigation.generation();
            let enter = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(enter.page_task, None);
            assert!(matches!(
                enter.page_keydown_task,
                Some(BrowserTaskEvent::KeyDown { target: event_target, key: BrowserKey::Enter, .. })
                    if event_target == target
            ));
            assert_eq!(model.navigation.generation(), generation);
            assert_eq!(model.navigation.location().page, FixturePage::Index);
        }

        #[test]
        fn focused_fixture_text_input_does_not_activate_as_a_button_on_space() {
            let mut model = rendered_model(800.0);
            let target = focus_fixture_keyboard_text_input(&mut model);
            let window = WindowId::new(1);

            let down = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.keyboard.focused_target(), Some(target));
            assert_eq!(model.keyboard.space_pressed_target(), None);
            assert_eq!(down.page_task, None);
            assert!(
                matches!(down.page_keydown_task, Some(BrowserTaskEvent::KeyDown { target: event_target, .. }) if event_target == target)
            );

            let up = model
                .event(
                    PlatformEvent::KeyUp {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(up.page_task, None);
            assert!(
                matches!(up.page_keyup_task, Some(BrowserTaskEvent::KeyUp { target: event_target, .. }) if event_target == target)
            );
        }

        #[test]
        fn focused_fixture_text_input_keeps_navigation_keys_out_of_page_selection() {
            let mut model = rendered_model(800.0);
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    model
                        .scene
                        .text_source(region.source)
                        .is_some_and(|source| source.contains("Drag across this sentence"))
                })
                .copied()
                .expect("selection fixture text has a hit region");
            let viewport = model.content_viewport(model.metrics.expect("model has metrics"));
            let y = region.rect.origin.y + region.rect.size.height * 0.5;
            let start = Point::new(region.rect.origin.x + 1.0, y + CHROME_HEIGHT);
            let end = Point::new(
                region.rect.origin.x + region.rect.size.width - 1.0,
                y + CHROME_HEIGHT,
            );
            model
                .text
                .pointer_down(&model.scene, viewport, PointerButton::Primary, start, false);
            model.text.pointer_moved(&model.scene, viewport, end);
            model
                .text
                .pointer_up(&model.scene, viewport, PointerButton::Primary, end, false);
            let target = focus_fixture_keyboard_text_input(&mut model);
            let selection = model
                .text
                .selection()
                .expect("page text selection survives focusing the input");
            for key in [
                KeyboardKey::SelectAll,
                KeyboardKey::ArrowLeft,
                KeyboardKey::ArrowRight,
                KeyboardKey::ArrowUp,
                KeyboardKey::ArrowDown,
                KeyboardKey::Home,
                KeyboardKey::End,
            ] {
                let effects = model
                    .event(
                        PlatformEvent::KeyDown {
                            window: WindowId::new(1),
                            key,
                            shift: false,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
                assert_eq!(model.text.selection(), Some(selection));
                assert!(!effects.redraw);
                assert_eq!(
                    effects.page_keydown_task,
                    Some(BrowserTaskEvent::KeyDown {
                        target,
                        key: browser_key(key).unwrap(),
                        shift: false,
                    })
                );
            }
            let effects = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::ArrowLeft,
                        shift: true,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.text.selection(), Some(selection));
            assert_eq!(
                effects.page_keydown_task,
                Some(BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::ArrowLeft,
                    shift: true,
                })
            );
        }

        #[test]
        fn navigation_chrome_stays_in_viewport_and_uses_a_reduced_scroll_range() {
            let mut model = rendered_model(180.0);
            let generation = model.scene.generation();
            let rebuilds = model.pipeline_rebuild_count;
            let content_height_before = model.content_height;
            let viewport = model.content_viewport(metrics(180.0));

            assert_eq!(viewport.content_rect.origin.y, CHROME_HEIGHT);
            assert_eq!(viewport.content_rect.size.height, 180.0 - CHROME_HEIGHT);
            assert!(
                viewport
                    .page_position(Point::new(200.0, CHROME_HEIGHT - 0.1))
                    .is_none()
            );
            assert!(
                viewport
                    .page_position(Point::new(200.0, CHROME_HEIGHT + 0.1))
                    .is_some()
            );
            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::FillRect { rect, color }
                    if *rect == Rect::new(0.0, 0.0, 420.0, CHROME_HEIGHT)
                        && *color == acro_style::Color::rgb(32, 36, 44)
            )));
            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawViewportText { text, .. }
                    if text.as_ref() == "fixture://local/index.html"
            )));
            assert_eq!(
                model
                    .scene
                    .commands()
                    .iter()
                    .filter(|command| matches!(command, DisplayCommand::BeginViewportOverlay))
                    .count(),
                1
            );

            let maximum_scroll =
                (content_height_before - viewport.content_rect.size.height).max(0.0);
            assert!(
                model
                    .scroll_by(Point::new(0.0, 100_000.0), &TestMeasurer)
                    .unwrap()
            );
            assert_eq!(model.scroll_offset.y, maximum_scroll);
            assert_eq!(model.content_height, content_height_before);
            assert_eq!(model.scene.generation(), generation);
            assert_eq!(model.pipeline_rebuild_count, rebuilds);
        }

        #[test]
        fn pinch_zoom_delta_is_additive_after_a_multiplicative_zoom_step() {
            let mut model = rendered_model(800.0);
            model.test_page_coordinates = false;
            let window = WindowId::new(1);
            let anchor = Point::new(180.0, CHROME_HEIGHT + 120.0);
            model
                .event(
                    PlatformEvent::PageZoom {
                        window,
                        factor: 2.0,
                        anchor,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let before = model
                .content_viewport(metrics(800.0))
                .page_position(anchor)
                .unwrap();

            let effects = model
                .event(
                    PlatformEvent::PageZoomDelta {
                        window,
                        delta: 0.1,
                        anchor,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(effects.redraw);
            assert_eq!(model.page_zoom, 2.1);
            let after = model
                .content_viewport(metrics(800.0))
                .page_position(anchor)
                .unwrap();
            assert!((after.x - before.x).abs() < 0.000_1);
            assert!((after.y - before.y).abs() < 0.000_1);
        }

        #[test]
        fn page_zoom_reflows_and_clamps_offsets_when_horizontal_range_is_exhausted() {
            let mut model = rendered_model(800.0);
            model.test_page_coordinates = false;
            let window = WindowId::new(1);
            let anchor = Point::new(180.0, CHROME_HEIGHT + 120.0);
            let before = model
                .content_viewport(metrics(800.0))
                .page_position(anchor)
                .unwrap();
            let generation = model.scene.generation();

            let effects = model
                .event(
                    PlatformEvent::PageZoom {
                        window,
                        factor: 2.0,
                        anchor,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(effects.redraw);
            assert_eq!(model.page_zoom, 2.0);
            assert_eq!(
                model.layout_viewport(Size::new(420.0, 800.0)),
                Size::new(210.0, 400.0)
            );
            assert_ne!(model.scene.generation(), generation);
            let after = model
                .content_viewport(metrics(800.0))
                .page_position(anchor)
                .unwrap();
            let viewport_width = metrics(800.0).logical_viewport().width;
            let maximum_scroll_x =
                (model.content_width - model.content_page_viewport_width(viewport_width)).max(0.0);
            assert!(model.scroll_offset.x <= maximum_scroll_x);
            assert!((after.y - before.y).abs() < 0.000_1);

            model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::ZoomReset,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.page_zoom, 1.0);
        }

        #[test]
        fn toolbar_zoom_controls_apply_bounded_zoom_without_changing_history() {
            let mut model = rendered_model_with_bidirectional_history(600.0);
            model
                .event(
                    PlatformEvent::Resized {
                        window: WindowId::new(1),
                        metrics: metrics_with_width(800.0, 600.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model.test_page_coordinates = false;
            let location = model.navigation.location().clone();
            let navigation_generation = model.navigation.generation();
            let history_len = model.navigation.history_len();

            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawViewportText { text, .. } if text.as_ref() == "100%"
            )));
            let reset_bounds = ChromeControl::ZoomReset.bounds(model.chrome_width());
            let address_bounds = ChromeControl::Address.bounds(model.chrome_width());
            let zoom_out_bounds = ChromeControl::ZoomOut.bounds(model.chrome_width());
            let zoom_in_bounds = ChromeControl::ZoomIn.bounds(model.chrome_width());
            assert!(address_bounds.origin.x + address_bounds.size.width < zoom_out_bounds.origin.x);
            assert!(
                zoom_in_bounds.origin.x + zoom_in_bounds.size.width
                    <= model.chrome_width() - ZOOM_GROUP_RIGHT_INSET
            );
            click_chrome_control(&mut model, ChromeControl::ZoomIn);
            assert!((model.page_zoom - 1.1).abs() < f32::EPSILON);
            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawViewportText { text, origin, .. }
                    if text.as_ref() == "110%"
                        && *origin == Point::new(reset_bounds.origin.x + 8.0, 0.0)
            )));

            click_chrome_control(&mut model, ChromeControl::ZoomReset);
            assert_eq!(model.page_zoom, 1.0);
            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawViewportText { text, .. } if text.as_ref() == "100%"
            )));

            click_chrome_control(&mut model, ChromeControl::ZoomOut);
            assert!((model.page_zoom - 1.0 / 1.1).abs() < f32::EPSILON);
            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawViewportText { text, .. } if text.as_ref() == "91%"
            )));
            assert_eq!(model.navigation.location(), &location);
            assert_eq!(model.navigation.generation(), navigation_generation);
            assert_eq!(model.navigation.history_len(), history_len);
            assert!(model.navigation.can_go_back());
            assert!(model.navigation.can_go_forward());
        }

        #[test]
        fn toolbar_zoom_reset_uses_keyboard_order_and_policy_bounds() {
            let mut model = rendered_model(600.0);
            model
                .event(
                    PlatformEvent::Resized {
                        window: WindowId::new(1),
                        metrics: metrics_with_width(800.0, 600.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(
                model
                    .apply_page_zoom(
                        Some(model.page_zoom_policy.keyboard_step()),
                        None,
                        &TestMeasurer
                    )
                    .unwrap()
            );
            assert!(model.chrome_control_enabled(ChromeControl::ZoomReset));

            for expected in [
                ChromeControl::Reload,
                ChromeControl::Address,
                ChromeControl::ZoomOut,
                ChromeControl::ZoomReset,
            ] {
                assert!(press_tab(&mut model, false));
                assert_eq!(model.chrome_focus, Some(expected));
            }
            model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.page_zoom, 1.0);
            assert!(!model.chrome_control_enabled(ChromeControl::ZoomReset));

            for expected in [
                ChromeControl::Reload,
                ChromeControl::Address,
                ChromeControl::ZoomOut,
                ChromeControl::ZoomIn,
            ] {
                assert!(press_tab(&mut model, false));
                assert_eq!(model.chrome_focus, Some(expected));
            }
            model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.page_zoom, 1.0);
            model
                .event(
                    PlatformEvent::KeyUp {
                        window: WindowId::new(1),
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!((model.page_zoom - 1.1).abs() < f32::EPSILON);

            assert!(
                model
                    .apply_page_zoom(Some(f32::MAX), None, &TestMeasurer)
                    .unwrap()
            );
            assert_eq!(model.page_zoom, model.page_zoom_policy.clamp(f32::MAX));
            assert!(!model.chrome_control_enabled(ChromeControl::ZoomIn));
            let maximum_generation = model.scene.generation();
            let zoom_in_bounds = ChromeControl::ZoomIn.bounds(model.chrome_width());
            let zoom_in_position = Point::new(
                zoom_in_bounds.origin.x + zoom_in_bounds.size.width * 0.5,
                zoom_in_bounds.origin.y + zoom_in_bounds.size.height * 0.5,
            );
            for event in [
                PlatformEvent::PointerDown {
                    window: WindowId::new(1),
                    button: PointerButton::Primary,
                    position: zoom_in_position,
                    shift: false,
                    alt: false,
                },
                PlatformEvent::PointerUp {
                    window: WindowId::new(1),
                    button: PointerButton::Primary,
                    position: zoom_in_position,
                },
            ] {
                model.event(event, &TestMeasurer).unwrap();
            }
            assert_eq!(model.page_zoom, model.page_zoom_policy.clamp(f32::MAX));
            assert_eq!(model.scene.generation(), maximum_generation);
            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawViewportText { text, .. } if text.as_ref() == "500%"
            )));

            assert!(
                model
                    .apply_page_zoom(Some(f32::MIN_POSITIVE), None, &TestMeasurer)
                    .unwrap()
            );
            assert_eq!(model.page_zoom, model.page_zoom_policy.clamp(0.0));
            assert!(!model.chrome_control_enabled(ChromeControl::ZoomOut));
            let minimum_generation = model.scene.generation();
            let zoom_out_bounds = ChromeControl::ZoomOut.bounds(model.chrome_width());
            let zoom_out_position = Point::new(
                zoom_out_bounds.origin.x + zoom_out_bounds.size.width * 0.5,
                zoom_out_bounds.origin.y + zoom_out_bounds.size.height * 0.5,
            );
            for event in [
                PlatformEvent::PointerDown {
                    window: WindowId::new(1),
                    button: PointerButton::Primary,
                    position: zoom_out_position,
                    shift: false,
                    alt: false,
                },
                PlatformEvent::PointerUp {
                    window: WindowId::new(1),
                    button: PointerButton::Primary,
                    position: zoom_out_position,
                },
            ] {
                model.event(event, &TestMeasurer).unwrap();
            }
            assert_eq!(model.page_zoom, model.page_zoom_policy.clamp(0.0));
            assert_eq!(model.scene.generation(), minimum_generation);
            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawViewportText { text, .. } if text.as_ref() == "25%"
            )));
        }

        #[test]
        fn toolbar_zoom_controls_hide_when_the_viewport_cannot_fit_them() {
            let mut model = rendered_model(600.0);
            model
                .event(
                    PlatformEvent::Resized {
                        window: WindowId::new(1),
                        metrics: metrics_with_width(300.0, 600.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();

            for control in [
                ChromeControl::ZoomOut,
                ChromeControl::ZoomReset,
                ChromeControl::ZoomIn,
            ] {
                assert!(!model.chrome_control_enabled(control));
                assert_eq!(control.bounds(300.0).size, Size::new(0.0, 0.0));
            }
            assert!(ChromeControl::Address.bounds(300.0).size.width > 0.0);
            assert!(!model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawViewportText { text, .. }
                    if matches!(text.as_ref(), "−" | "100%" | "+")
            )));
            assert!(
                model
                    .apply_page_zoom(
                        Some(model.page_zoom_policy.keyboard_step()),
                        None,
                        &TestMeasurer
                    )
                    .unwrap()
            );
            assert!(!model.chrome_control_enabled(ChromeControl::ZoomReset));
        }

        #[test]
        fn toolbar_blocks_the_full_strip_and_uses_fixture_history_actions() {
            let mut model = rendered_model(800.0);
            model.test_page_coordinates = false;
            let window = WindowId::new(1);
            let initial_location = model.navigation.location().clone();
            let initial_generation = model.navigation.generation();
            assert!(
                model
                    .scene
                    .hit_test_topmost(Point::new(20.0, 20.0), model.scroll_offset)
                    .is_some()
            );

            for position in [
                Point::new(32.0, 24.0),
                Point::new(88.0, 24.0),
                Point::new(230.0, 24.0),
                Point::new(350.0, 24.0),
            ] {
                for event in [
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                ] {
                    let effects = model.event(event, &TestMeasurer).unwrap();
                    assert_eq!(effects.input_outcome, None);
                    assert_eq!(effects.page_task, None);
                }
            }
            assert_eq!(model.navigation.location(), &initial_location);
            assert_eq!(model.navigation.generation(), initial_generation);
            assert!(!model.navigation.can_go_back());
            assert!(!model.navigation.can_go_forward());

            let reload_position = Point::new(155.0, 24.0);
            let down = model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: reload_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(down.redraw);
            assert_eq!(model.chrome_pressed_pointer, Some(ChromeControl::Reload));
            let reload_generation = model.navigation.generation();
            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: reload_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_ne!(model.navigation.generation(), reload_generation);
            assert_eq!(model.navigation.location().page, FixturePage::Index);

            click_link(&mut model, "details.html#destination", 800.0);
            assert_eq!(model.navigation.location().page, FixturePage::Details);
            assert!(model.navigation.can_go_back());
            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawViewportText { text, .. }
                    if text.as_ref() == "fixture://local/details.html#destination"
            )));

            let back_position = Point::new(32.0, 24.0);
            for event in [
                PlatformEvent::PointerDown {
                    window,
                    button: PointerButton::Primary,
                    position: back_position,
                    shift: false,
                    alt: false,
                },
                PlatformEvent::PointerUp {
                    window,
                    button: PointerButton::Primary,
                    position: back_position,
                },
            ] {
                model.event(event, &TestMeasurer).unwrap();
            }
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert!(model.navigation.can_go_forward());
            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawViewportText { text, .. }
                    if text.as_ref() == "fixture://local/index.html"
            )));
        }

        #[test]
        fn secondary_toolbar_release_preserves_primary_press_until_activation() {
            let mut model = rendered_model_with_bidirectional_history(800.0);
            model.test_page_coordinates = false;
            let window = WindowId::new(1);
            let back_position = Point::new(32.0, 24.0);

            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: back_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.chrome_pressed_pointer, Some(ChromeControl::Back));

            for event in [
                PlatformEvent::PointerDown {
                    window,
                    button: PointerButton::Secondary,
                    position: back_position,
                    shift: false,
                    alt: false,
                },
                PlatformEvent::PointerUp {
                    window,
                    button: PointerButton::Secondary,
                    position: back_position,
                },
            ] {
                model.event(event, &TestMeasurer).unwrap();
                assert_eq!(model.chrome_pressed_pointer, Some(ChromeControl::Back));
                assert_eq!(model.navigation.location().page, FixturePage::Index);
                assert_eq!(
                    model.navigation.location().fragment.as_deref(),
                    Some("picture")
                );
            }

            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: back_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(model.chrome_pressed_pointer, None);
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert_eq!(model.navigation.location().fragment, None);
            assert!(model.navigation.can_go_forward());
        }

        #[test]
        fn toolbar_keyboard_order_skips_disabled_controls_and_activates_on_keyup_for_space() {
            let mut model = rendered_model(800.0);
            let window = WindowId::new(1);
            assert!(!model.navigation.can_go_back());
            assert!(!model.navigation.can_go_forward());

            press_tab(&mut model, false);
            assert_eq!(model.chrome_focus, Some(ChromeControl::Reload));
            let before_space = model.navigation.generation();
            model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.chrome_pressed_space, Some(ChromeControl::Reload));
            assert_eq!(model.navigation.generation(), before_space);

            model
                .event(
                    PlatformEvent::FocusChanged {
                        window,
                        focused: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::KeyUp {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.navigation.generation(), before_space);

            model
                .event(
                    PlatformEvent::FocusChanged {
                        window,
                        focused: true,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            press_tab(&mut model, false);
            model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.navigation.generation(), before_space);
            model
                .event(
                    PlatformEvent::KeyUp {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_ne!(model.navigation.generation(), before_space);

            let mut history_model = rendered_model_with_bidirectional_history(800.0);
            for control in [
                ChromeControl::Back,
                ChromeControl::Forward,
                ChromeControl::Reload,
                ChromeControl::Address,
            ] {
                press_tab(&mut history_model, false);
                assert_eq!(history_model.chrome_focus, Some(control));
            }
            press_tab(&mut history_model, false);
            assert_eq!(history_model.chrome_focus, None);
            assert!(history_model.focus_target().is_some());
            for control in [
                ChromeControl::Address,
                ChromeControl::Reload,
                ChromeControl::Forward,
                ChromeControl::Back,
            ] {
                press_tab(&mut history_model, true);
                assert_eq!(history_model.chrome_focus, Some(control));
            }
        }

        #[test]
        fn address_field_accepts_committed_text_and_tracks_local_history() {
            let mut model = rendered_model(800.0);
            model.test_page_coordinates = false;
            let window = WindowId::new(1);
            let address_position = Point::new(240.0, 24.0);
            for event in [
                PlatformEvent::PointerDown {
                    window,
                    button: PointerButton::Primary,
                    position: address_position,
                    shift: false,
                    alt: false,
                },
                PlatformEvent::PointerUp {
                    window,
                    button: PointerButton::Primary,
                    position: address_position,
                },
            ] {
                model.event(event, &TestMeasurer).unwrap();
            }
            assert_eq!(model.chrome_focus, Some(ChromeControl::Address));
            assert_eq!(
                model.address.selected_text(),
                Some("fixture://local/index.html")
            );

            let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str(
                "fixture://local/details.html#destination",
            )
            .expect("local route fits the platform text payload");
            let effects = model
                .event(
                    PlatformEvent::TextInput {
                        window,
                        text,
                        commit_id: 1,
                        chunk_index: 0,
                        chunk_count: 1,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(effects.page_task, None);
            assert_eq!(
                model.address.value.as_ref(),
                "fixture://local/details.html#destination"
            );

            let submitted = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(submitted.redraw);
            assert_eq!(model.navigation.location().page, FixturePage::Details);
            assert_eq!(
                model.navigation.location().fragment.as_deref(),
                Some("destination")
            );
            assert_eq!(model.chrome_focus, None);
            assert!(model.navigation.can_go_back());
            assert_eq!(
                model.address.value.as_ref(),
                "fixture://local/details.html#destination"
            );

            assert!(model.go_back(&TestMeasurer).unwrap());
            assert_eq!(model.address.value.as_ref(), "fixture://local/index.html");
            assert!(model.navigation.can_go_forward());
            assert!(model.go_forward(&TestMeasurer).unwrap());
            assert_eq!(
                model.address.value.as_ref(),
                "fixture://local/details.html#destination"
            );
        }

        #[test]
        fn address_caret_uses_contextual_kerning_at_interior_boundaries() {
            let mut address = FixtureAddressEditor {
                value: Arc::from("To"),
                anchor: 1,
                focus: 1,
                text_scroll_x: 0.0,
                selection_start_advance: 0.0,
                selection_end_advance: 0.0,
                focus_advance: 0.0,
                error: None,
            };

            address.update_text_metrics(&TestMeasurer, 100.0, false);

            assert_eq!(address.focus_advance, 6.0);
        }

        #[test]
        fn address_text_is_clipped_and_caret_scrolls_into_view() {
            fn caret_rect(model: &DemoModel) -> Rect {
                model
                    .scene
                    .viewport_feedback_rects()
                    .iter()
                    .find(|(rect, color)| {
                        rect.size.width == ADDRESS_CARET_WIDTH
                            && *color == Color::rgb(248, 250, 252)
                    })
                    .map(|(rect, _)| *rect)
                    .expect("focused address has a caret")
            }

            let mut model = DemoModel::default();
            model.test_page_coordinates = false;
            let window = WindowId::new(1);
            model
                .event(
                    PlatformEvent::Resized {
                        window,
                        metrics: metrics_with_width(320.0, 600.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: Point::new(240.0, 24.0),
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            let text =
                InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str(&"x".repeat(60))
                    .unwrap();
            model
                .event(
                    PlatformEvent::TextInput {
                        window,
                        text,
                        commit_id: 1,
                        chunk_index: 0,
                        chunk_count: 1,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let address_text = model
                .scene
                .commands()
                .iter()
                .find_map(|command| match command {
                    DisplayCommand::DrawViewportText {
                        text,
                        origin,
                        clip_rect: Some(clip),
                        ..
                    } if text == &model.address.value => Some((*origin, *clip)),
                    _ => None,
                });
            let (origin, clip) = address_text.expect("address text has a clipping rectangle");
            assert_eq!(clip, Rect::new(204.0, 8.0, 100.0, 32.0));
            assert_eq!(model.address.focus_advance, 480.0);
            assert!(origin.x < clip.origin.x);
            let caret = caret_rect(&model);
            assert!(caret.origin.x >= clip.origin.x);
            assert!(caret.origin.x + caret.size.width <= clip.origin.x + clip.size.width);

            model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Home,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.address.text_scroll_x, 0.0);
            let caret = caret_rect(&model);
            assert_eq!(caret.origin.x, clip.origin.x);

            model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::End,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let caret = caret_rect(&model);
            assert!(caret.origin.x + caret.size.width <= clip.origin.x + clip.size.width);
            let (_, clip_after_end) = model
                .scene
                .commands()
                .iter()
                .find_map(|command| match command {
                    DisplayCommand::DrawViewportText {
                        text,
                        origin,
                        clip_rect: Some(clip),
                        ..
                    } if text == &model.address.value => Some((*origin, *clip)),
                    _ => None,
                })
                .unwrap();
            assert_eq!(clip_after_end, clip);
        }

        #[test]
        fn address_field_rejects_external_routes_without_changing_history() {
            let mut model = rendered_model(800.0);
            model.test_page_coordinates = false;
            let window = WindowId::new(1);
            let location = model.navigation.location().clone();
            let history_len = model.navigation.history_len();
            let address_position = Point::new(240.0, 24.0);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: address_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str(
                "https://example.test/",
            )
            .expect("test address fits the platform text payload");
            model
                .event(
                    PlatformEvent::TextInput {
                        window,
                        text,
                        commit_id: 1,
                        chunk_index: 0,
                        chunk_count: 1,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(model.navigation.location(), &location);
            assert_eq!(model.navigation.history_len(), history_len);
            assert_eq!(model.address.value.as_ref(), "https://example.test/");
            assert_eq!(
                model.address.error,
                Some(super::AddressEntryError::Unsupported)
            );
            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::DrawViewportText { text, .. }
                    if text.as_ref() == "Unsupported local address"
            )));
        }

        #[test]
        fn address_tab_focus_selects_text_and_space_does_not_submit() {
            let mut model = rendered_model(800.0);
            let window = WindowId::new(1);
            press_tab(&mut model, false);
            assert_eq!(model.chrome_focus, Some(ChromeControl::Reload));
            press_tab(&mut model, false);
            assert_eq!(model.chrome_focus, Some(ChromeControl::Address));
            assert_eq!(
                model.address.selected_text(),
                Some("fixture://local/index.html")
            );

            let generation = model.navigation.generation();
            model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::KeyUp {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.navigation.generation(), generation);
            assert_eq!(model.chrome_focus, Some(ChromeControl::Address));
        }

        #[test]
        fn select_all_key_selects_the_focused_address_text() {
            let mut model = rendered_model(800.0);
            model.chrome_focus = Some(ChromeControl::Address);
            model.address.move_horizontal(true, false);
            let effects = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::SelectAll,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(
                model.address.selected_text(),
                Some("fixture://local/index.html")
            );
            assert!(effects.redraw);
            assert_eq!(effects.page_keydown_task, None);
        }

        #[test]
        fn select_all_key_selects_rendered_page_text_without_keyboard_focus() {
            let mut model = rendered_model_with_html(
                "<!doctype html><html><body><div>first</div><div>second</div></body></html>",
                800.0,
            );
            let scene_generation = model.scene.generation();
            let rebuild_count = model.pipeline_rebuild_count;
            assert_eq!(model.chrome_focus, None);
            assert_eq!(model.focus_target(), None);

            let effects = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::SelectAll,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(effects.redraw);
            assert_eq!(effects.page_keydown_task, None);
            assert_eq!(
                model.text.copy_selection(&model.scene).as_deref(),
                Some("first\nsecond")
            );
            assert!(!model.scene.selection_rects().is_empty());
            assert_eq!(model.scene.generation(), scene_generation);
            assert_eq!(model.pipeline_rebuild_count, rebuild_count);
        }

        #[test]
        fn select_all_key_does_not_select_page_text_while_a_page_control_is_focused() {
            let mut model = rendered_model(800.0);
            let target = focus_fixture_keyboard_button(&mut model);
            assert_eq!(model.focus_target(), Some(target));

            let effects = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::SelectAll,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(model.text.selection(), None);
            assert_eq!(model.text.copy_selection(&model.scene), None);
            assert!(effects.page_keydown_task.is_some());
        }

        #[test]
        fn select_all_replaces_image_selection_with_the_page_text_overlay() {
            let mut model = rendered_model(800.0);
            let image = model.scene.image_hit_regions()[0];
            let position = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image.rect.origin.y + image.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.images.selection().unwrap().node, image.node);
            assert!(model.text.selection().is_none());

            let effects = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::SelectAll,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            let copied = model
                .text
                .copy_selection(&model.scene)
                .expect("page text is selected");
            assert!(copied.contains("Drag across this sentence"));
            assert!(model.images.selection().is_none());
            assert_eq!(model.scene.selection_rects(), model.text.selection_rects());
            assert!(effects.redraw);
        }

        #[test]
        fn address_editor_edits_graphemes_and_bounds_utf8_bytes() {
            let mut editor = FixtureAddressEditor::default();
            editor.select_all();
            assert!(editor.insert_committed_text("ab👩‍💻"));
            assert_eq!(editor.value.as_ref(), "ab👩‍💻");
            assert!(editor.delete(true));
            assert_eq!(editor.value.as_ref(), "ab");
            assert!(editor.move_horizontal(true, false));
            assert!(editor.delete(false));
            assert_eq!(editor.value.as_ref(), "a");

            editor.select_all();
            let overlong = format!("{}é", "x".repeat(MAX_ADDRESS_INPUT_BYTES - 1));
            assert!(editor.insert_committed_text(&overlong));
            assert_eq!(editor.value.len(), MAX_ADDRESS_INPUT_BYTES - 1);
            assert_eq!(editor.error, Some(super::AddressEntryError::TooLong));
        }

        #[test]
        fn keyboard_button_shows_pressed_feedback_until_space_release() {
            let mut model = rendered_model(800.0);
            let target = focus_fixture_keyboard_button(&mut model);
            let window = WindowId::new(1);
            let focused_color = acro_style::Color::rgb(255, 255, 0);
            let pressed_color = acro_style::Color::rgb(219, 234, 254);
            let has_fill = |model: &DemoModel, color| {
                model.scene.commands().iter().any(|command| {
                    matches!(
                        command,
                        DisplayCommand::FillRect { color: painted, .. } if *painted == color
                    )
                })
            };

            let enter = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                enter.page_task,
                Some(BrowserTaskEvent::KeyboardActivate {
                    target,
                    key: KeyboardActivationKey::Enter,
                })
            );

            let down = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(down.page_task, None);
            assert!(down.redraw);
            assert_eq!(model.keyboard.space_pressed_target(), Some(target));
            assert_eq!(model.rendered_active_target, Some(target));
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                pressed_color
            );
            assert!(has_fill(&model, pressed_color));

            let up = model
                .event(
                    PlatformEvent::KeyUp {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                up.page_task,
                Some(BrowserTaskEvent::KeyboardActivate {
                    target,
                    key: KeyboardActivationKey::Space,
                })
            );
            assert!(up.redraw);
            assert_eq!(model.keyboard.space_pressed_target(), None);
            assert_eq!(model.rendered_active_target, None);
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                focused_color
            );
            assert!(has_fill(&model, focused_color));
            let repeated_up = model
                .event(
                    PlatformEvent::KeyUp {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(repeated_up.page_task, None);
            assert!(!repeated_up.redraw);

            model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let focus_lost = model
                .event(
                    PlatformEvent::FocusChanged {
                        window,
                        focused: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(focus_lost.redraw);
            assert_eq!(model.keyboard.space_pressed_target(), None);
            assert_eq!(model.rendered_active_target, None);
            let cancelled = model
                .event(
                    PlatformEvent::KeyUp {
                        window,
                        key: KeyboardKey::Space,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(cancelled.page_task, None);
        }

        #[test]
        fn page_replacement_clears_keyboard_button_focus() {
            let mut model = rendered_model(800.0);
            focus_fixture_keyboard_button(&mut model);
            let previous_page = model.navigation.location().page;
            assert!(model.navigation.navigate(FixtureLocation {
                page: FixturePage::Details,
                fragment: None,
            }));

            model.apply_location(previous_page, &TestMeasurer).unwrap();

            assert_eq!(model.keyboard.focused_target(), None);
            assert_eq!(model.rendered_focus_target, None);
        }

        #[test]
        fn keyboard_button_click_snapshot_hides_button_and_clears_focus() {
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                event_loop_waker: Some(Arc::new(move || {
                    let _ = wake_sender.try_send(());
                })),
                ..InteractiveDemo::default()
            };
            application.sync_page_worker().unwrap();
            let target = focus_fixture_keyboard_button(&mut application.model);
            let click = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap()
                .page_task
                .expect("Enter activates the focused button");
            application.submit_page_task(click);
            apply_next_worker_snapshot(&mut application, &wake_receiver);

            assert_eq!(application.model.keyboard.focused_target(), None);
            assert_eq!(application.model.rendered_focus_target, None);
            assert!(!application.model.scene_has_element_hit(target));
            assert_eq!(
                application
                    .model
                    .styles
                    .as_ref()
                    .unwrap()
                    .get(target)
                    .display,
                acro_style::Display::None
            );
        }

        #[test]
        fn checkbox_pointer_click_snapshot_reaches_checked_paint() {
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                event_loop_waker: Some(Arc::new(move || {
                    let _ = wake_sender.try_send(());
                })),
                ..InteractiveDemo::default()
            };
            application.sync_page_worker().unwrap();
            let target = application.model.fixture_keyboard_checkbox().unwrap();
            let rect = fixture_checkbox_rect(&application.model);
            let position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            application
                .model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let click = application
                .model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap()
                .page_task
                .expect("primary release activates the fixture checkbox");
            assert!(
                matches!(click, BrowserTaskEvent::ClickWithPosition { target: click_target, .. } if click_target == target)
            );
            application.submit_page_task(click);
            apply_next_worker_snapshot(&mut application, &wake_receiver);

            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(document.input_checkedness(target), Some(true));
            assert_eq!(
                application
                    .model
                    .styles
                    .as_ref()
                    .unwrap()
                    .get(target)
                    .background,
                acro_style::Color::rgb(22, 163, 74)
            );
            assert!(application.model.scene_has_element_hit(target));
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn radio_pointer_click_updates_group_and_checked_paint() {
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                event_loop_waker: Some(Arc::new(move || {
                    let _ = wake_sender.try_send(());
                })),
                ..InteractiveDemo::default()
            };
            application.sync_page_worker().unwrap();
            let first = application
                .model
                .fixture_keyboard_radio("fixture-radio-one")
                .unwrap();
            let target = application
                .model
                .fixture_keyboard_radio("fixture-radio-two")
                .unwrap();
            let position = {
                let rect = fixture_radio_rect(&application.model, target);
                Point::new(
                    rect.origin.x + rect.size.width * 0.5,
                    rect.origin.y + rect.size.height * 0.5,
                )
            };
            let window = WindowId::new(1);
            application
                .model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let click = application
                .model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap()
                .page_task
                .expect("primary release activates the fixture radio");
            assert!(
                matches!(click, BrowserTaskEvent::ClickWithPosition { target: click_target, .. } if click_target == target)
            );
            assert_eq!(application.model.keyboard.focused_target(), Some(target));
            application.submit_page_task(click);
            apply_next_worker_snapshot(&mut application, &wake_receiver);

            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(document.input_checkedness(first), Some(false));
            assert_eq!(document.input_checkedness(target), Some(true));
            let styles = application.model.styles.as_ref().unwrap();
            assert_eq!(
                styles.get(first).background,
                acro_style::Color::rgb(229, 231, 235)
            );
            assert_eq!(
                styles.get(target).background,
                acro_style::Color::rgb(22, 163, 74)
            );
            assert!(application.model.scene_has_element_hit(target));
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn collapsed_select_face_uses_selected_label_and_tracks_page_view() {
            let mut model = rendered_model(180.0);
            let document = &model.retained_document.as_ref().unwrap().1;
            let select = element_with_id(document, "fixture-single-select")
                .expect("the collapsed select fixture exists");
            let hidden_option = element_with_id(document, "fixture-single-select-option-ja")
                .expect("the collapsed select option exists");
            let face = model
                .single_select_face
                .as_ref()
                .expect("the rendered fixture has a closed select face");
            assert_eq!(face.select, select);
            assert_eq!(face.label.as_ref(), "English");
            assert_eq!(
                model.styles.as_ref().unwrap().get(hidden_option).display,
                acro_style::Display::None
            );
            assert!(face.document_rect.size.width >= 200.0);
            assert!(face.document_rect.size.height >= 30.0);
            let face_rect = face.document_rect;

            let overlay_start = model
                .scene
                .commands()
                .iter()
                .position(|command| matches!(command, DisplayCommand::BeginViewportOverlay))
                .expect("the scene has a viewport overlay");
            assert!(matches!(
                &model.scene.commands()[overlay_start + 1 + SINGLE_SELECT_LABEL_OVERLAY_INDEX],
                DisplayCommand::DrawViewportText { text, font_size, .. }
                    if text.is_empty() && *font_size == SINGLE_SELECT_FACE_FONT_SIZE
            ));
            assert!(matches!(
                &model.scene.commands()[overlay_start + 1 + SINGLE_SELECT_ARROW_OVERLAY_INDEX],
                DisplayCommand::DrawViewportText { text, .. } if text.is_empty()
            ));
            let generation = model.scene.generation();
            let rebuild_count = model.pipeline_rebuild_count;
            let scroll_offset_before = model.scroll_offset;
            assert!(
                model
                    .scroll_by(Point::new(0.0, 10_000.0), &TestMeasurer)
                    .unwrap()
            );
            assert!(model.scroll_offset.y > scroll_offset_before.y);
            assert_eq!(model.scene.generation(), generation);
            assert_eq!(model.pipeline_rebuild_count, rebuild_count);
            assert!(matches!(
                &model.scene.commands()[overlay_start + 1 + SINGLE_SELECT_LABEL_OVERLAY_INDEX],
                DisplayCommand::DrawViewportText {
                    text,
                    clip_rect: Some(clip),
                    ..
                } if text.as_ref() == "English" && clip.origin.y >= CHROME_HEIGHT
            ));
            let expected_baseline = CHROME_HEIGHT
                + (face_rect.origin.y - model.scroll_offset.y) * model.page_zoom
                + (face_rect.size.height * model.page_zoom
                    - SINGLE_SELECT_FACE_FONT_SIZE * model.page_zoom)
                    * 0.5
                + SINGLE_SELECT_FACE_FONT_SIZE * model.page_zoom * 0.8;
            assert!(matches!(
                &model.scene.commands()[overlay_start + 1 + SINGLE_SELECT_LABEL_OVERLAY_INDEX],
                DisplayCommand::DrawViewportText { origin, baseline_y, .. }
                    if origin.y == 0.0 && *baseline_y == expected_baseline
            ));

            assert!(
                model
                    .apply_page_zoom(Some(2.0), None, &TestMeasurer)
                    .unwrap()
            );
            assert_eq!(model.page_zoom, 2.0);
            let face = model
                .single_select_face
                .as_ref()
                .expect("the closed face remains installed after zoom reflow");
            let overlay_start = model
                .scene
                .commands()
                .iter()
                .position(|command| matches!(command, DisplayCommand::BeginViewportOverlay))
                .unwrap();
            let font_size = SINGLE_SELECT_FACE_FONT_SIZE * model.page_zoom;
            let expected_baseline = CHROME_HEIGHT
                + (face.document_rect.origin.y - model.scroll_offset.y) * model.page_zoom
                + (face.document_rect.size.height * model.page_zoom - font_size) * 0.5
                + font_size * 0.8;
            assert!(matches!(
                &model.scene.commands()[overlay_start + 1 + SINGLE_SELECT_LABEL_OVERLAY_INDEX],
                DisplayCommand::DrawViewportText {
                    text,
                    font_size: actual_font_size,
                    origin,
                    baseline_y,
                    clip_rect: Some(clip),
                    ..
                }
                    if (text.as_ref() == "English" && clip.origin.y >= CHROME_HEIGHT
                        || text.is_empty()
                            && clip.size.width == 0.0
                            && clip.size.height == 0.0)
                        && *actual_font_size == font_size
                        && origin.y == 0.0
                        && *baseline_y == expected_baseline
            ));
        }

        #[test]
        fn collapsed_select_face_bounds_long_selected_labels() {
            let label = "界".repeat(50);
            let mut model = rendered_model(180.0);
            let option = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "fixture-single-select-option-en",
            )
            .expect("the selected fixture option exists");
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_element_attribute(option, "label", &label)
                .unwrap();
            model
                .rebuild_scene(
                    model.metrics.unwrap().logical_viewport(),
                    &TestMeasurer,
                    false,
                )
                .unwrap();
            let face = model
                .single_select_face
                .as_ref()
                .expect("the collapsed select face is rendered");

            assert_eq!(face.label.as_ref(), "界".repeat(42));
            assert!(face.label.len() <= SINGLE_SELECT_LABEL_MAX_BYTES);
        }

        #[test]
        fn collapsed_select_face_is_clipped_to_the_content_viewport() {
            let mut model = rendered_model(180.0);
            model
                .single_select_face
                .as_mut()
                .expect("the rendered fixture has a closed select face")
                .document_rect = Rect::new(100.0, 0.0, 200.0, 30.0);
            model.scroll_offset = Point::new(0.0, 8.0);
            let viewport = Size::new(420.0, 180.0);
            assert!(model.refresh_single_select_face_overlay(viewport));

            let overlay_start = model
                .scene
                .commands()
                .iter()
                .position(|command| matches!(command, DisplayCommand::BeginViewportOverlay))
                .unwrap();
            assert!(matches!(
                &model.scene.commands()[overlay_start + 1 + SINGLE_SELECT_LABEL_OVERLAY_INDEX],
                DisplayCommand::DrawViewportText {
                    text,
                    clip_rect: Some(clip),
                    ..
                } if text.as_ref() == "English" && *clip == Rect::new(108.0, CHROME_HEIGHT, 164.0, 22.0)
            ));
            assert!(matches!(
                &model.scene.commands()[overlay_start + 1 + SINGLE_SELECT_ARROW_OVERLAY_INDEX],
                DisplayCommand::DrawViewportText {
                    text,
                    clip_rect: Some(clip),
                    ..
                } if text.as_ref() == "▾" && *clip == Rect::new(278.0, CHROME_HEIGHT, 16.0, 22.0)
            ));

            model.single_select_face.as_mut().unwrap().document_rect =
                Rect::new(100.0, -80.0, 200.0, 30.0);
            model.scroll_offset = Point::new(0.0, 0.0);
            assert!(model.refresh_single_select_face_overlay(viewport));
            assert!(matches!(
                &model.scene.commands()[overlay_start + 1 + SINGLE_SELECT_LABEL_OVERLAY_INDEX],
                DisplayCommand::DrawViewportText {
                    text,
                    clip_rect: Some(clip),
                    ..
                } if text.is_empty() && *clip == Rect::new(0.0, CHROME_HEIGHT, 0.0, 0.0)
            ));
        }

        #[test]
        fn listbox_tab_keyboard_and_pointer_updates_reach_checked_paint() {
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                event_loop_waker: Some(Arc::new(move || {
                    let _ = wake_sender.try_send(());
                })),
                ..InteractiveDemo::default()
            };
            application.sync_page_worker().unwrap();
            let select = element_with_id(
                &application.model.retained_document.as_ref().unwrap().1,
                "fixture-listbox",
            )
            .unwrap();
            let morning = element_with_id(
                &application.model.retained_document.as_ref().unwrap().1,
                "fixture-listbox-option-morning",
            )
            .unwrap();
            let evening = element_with_id(
                &application.model.retained_document.as_ref().unwrap().1,
                "fixture-listbox-option-evening",
            )
            .unwrap();
            let selected_page_text = select_fixture_page_text(&mut application.model);
            application.model.refresh_page_focus_candidates();
            assert_eq!(
                application.model.page_focus_kind_for_target(select),
                Some(PageFocusKind::Select)
            );
            assert!(
                application
                    .model
                    .page_focus_candidates
                    .iter()
                    .any(|candidate| candidate.target == select)
            );
            tab_to_keyboard_control(&mut application.model, select);
            assert_eq!(application.model.focus_target(), Some(select));
            assert_eq!(
                application
                    .model
                    .fixture_keydown_task(select, KeyboardKey::ArrowDown, false),
                Some(BrowserTaskEvent::KeyDown {
                    target: select,
                    key: BrowserKey::ArrowDown,
                    shift: false,
                })
            );

            let down = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::ArrowDown,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(matches!(
                down.page_keydown_task,
                Some(BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::ArrowDown,
                    ..
                }) if target == select
            ));
            application.submit_page_task(down.page_keydown_task.unwrap());
            apply_next_worker_snapshot(&mut application, &wake_receiver);
            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(document.select_selected_index(select), Some(2));
            assert_eq!(application.model.focus_target(), Some(select));
            assert_eq!(
                application
                    .model
                    .styles
                    .as_ref()
                    .unwrap()
                    .get(evening)
                    .background,
                acro_style::Color::rgb(191, 219, 254)
            );
            assert_eq!(
                application
                    .model
                    .text
                    .copy_selection(&application.model.scene)
                    .as_deref(),
                Some(selected_page_text.as_str())
            );

            let home = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Home,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(matches!(
                home.page_keydown_task,
                Some(BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Home,
                    ..
                }) if target == select
            ));
            application.submit_page_task(home.page_keydown_task.unwrap());
            apply_next_worker_snapshot(&mut application, &wake_receiver);
            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(document.select_selected_index(select), Some(0));
            assert_eq!(document.select_value(select).as_deref(), Some("morning"));
            assert_eq!(
                application
                    .model
                    .styles
                    .as_ref()
                    .unwrap()
                    .get(morning)
                    .background,
                acro_style::Color::rgb(191, 219, 254)
            );
            assert_eq!(
                fixture_status_text(&application.model),
                "Listbox change: morning (0)"
            );
            assert_eq!(
                application
                    .model
                    .text
                    .copy_selection(&application.model.scene)
                    .as_deref(),
                Some(selected_page_text.as_str())
            );

            let end = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::End,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(matches!(
                end.page_keydown_task,
                Some(BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::End,
                    ..
                }) if target == select
            ));
            application.submit_page_task(end.page_keydown_task.unwrap());
            apply_next_worker_snapshot(&mut application, &wake_receiver);
            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(document.select_selected_index(select), Some(2));
            assert_eq!(document.select_value(select).as_deref(), Some("evening"));
            assert_eq!(
                fixture_status_text(&application.model),
                "Listbox change: evening (2)"
            );
            assert_eq!(
                application
                    .model
                    .text
                    .copy_selection(&application.model.scene)
                    .as_deref(),
                Some(selected_page_text.as_str())
            );

            let letter_keydown = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Other,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap()
                .page_keydown_task
                .expect("a focused listbox receives the keydown before committed text");
            assert!(matches!(
                letter_keydown,
                BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Other,
                    ..
                } if target == select
            ));
            application.submit_page_task(letter_keydown);
            apply_next_worker_snapshot(&mut application, &wake_receiver);

            for (chunk_index, value) in [(0, "M"), (1, "o"), (2, "r")] {
                let typeahead = application
                    .model
                    .event(
                        PlatformEvent::TextInput {
                            window: WindowId::new(1),
                            text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str(
                                value,
                            )
                            .expect("each committed-text chunk fits the platform payload"),
                            commit_id: 1,
                            chunk_index,
                            chunk_count: 3,
                        },
                        &TestMeasurer,
                    )
                    .unwrap()
                    .page_task
                    .expect("every focused-listbox chunk reaches the page worker");
                assert_eq!(
                    typeahead,
                    BrowserTaskEvent::SelectTypeahead {
                        target: select,
                        text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str(value)
                            .unwrap(),
                        commit_id: 1,
                        chunk_index,
                        chunk_count: 3,
                    }
                );
                application.submit_page_task(typeahead);
            }
            apply_next_worker_snapshot(&mut application, &wake_receiver);
            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(document.select_selected_index(select), Some(0));
            assert_eq!(document.select_value(select).as_deref(), Some("morning"));
            assert_eq!(
                application
                    .model
                    .styles
                    .as_ref()
                    .unwrap()
                    .get(morning)
                    .background,
                acro_style::Color::rgb(191, 219, 254)
            );
            assert_eq!(
                fixture_status_text(&application.model),
                "Listbox change: morning (0)"
            );
            assert_eq!(
                application
                    .model
                    .text
                    .copy_selection(&application.model.scene)
                    .as_deref(),
                Some(selected_page_text.as_str())
            );

            let next_letter_keydown = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Other,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap()
                .page_keydown_task
                .expect("the next character also receives a focused-listbox keydown");
            application.submit_page_task(next_letter_keydown);
            apply_next_worker_snapshot(&mut application, &wake_receiver);
            let next_typeahead = application
                .model
                .event(
                    PlatformEvent::TextInput {
                        window: WindowId::new(1),
                        text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("E")
                            .expect("one committed character fits the platform payload"),
                        commit_id: 2,
                        chunk_index: 0,
                        chunk_count: 1,
                    },
                    &TestMeasurer,
                )
                .unwrap()
                .page_task
                .expect("the next committed character reaches the focused listbox");
            application.submit_page_task(next_typeahead);
            apply_next_worker_snapshot(&mut application, &wake_receiver);
            assert_eq!(
                application
                    .model
                    .retained_document
                    .as_ref()
                    .unwrap()
                    .1
                    .select_selected_index(select),
                Some(2)
            );
            assert_eq!(
                fixture_status_text(&application.model),
                "Listbox change: evening (2)"
            );

            let home = application
                .model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Home,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            application.submit_page_task(home.page_keydown_task.unwrap());
            apply_next_worker_snapshot(&mut application, &wake_receiver);
            assert_eq!(
                application
                    .model
                    .retained_document
                    .as_ref()
                    .unwrap()
                    .1
                    .select_selected_index(select),
                Some(0)
            );

            application
                .model
                .scroll_by(Point::new(0.0, 10_000.0), &TestMeasurer)
                .unwrap();
            let rect =
                fixture_listbox_option_rect(&application.model, "fixture-listbox-option-evening");
            let position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5 - application.model.scroll_offset.y,
            );
            let window = WindowId::new(1);
            application
                .model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let click = application
                .model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap()
                .page_task
                .expect("primary release dispatches a click for the option");
            assert!(matches!(
                click,
                BrowserTaskEvent::ClickWithPosition { target, .. } if target == evening
            ));
            assert_eq!(application.model.focus_target(), Some(select));
            application.submit_page_task(click);
            apply_next_worker_snapshot(&mut application, &wake_receiver);

            let document = &application.model.retained_document.as_ref().unwrap().1;
            assert_eq!(document.select_selected_index(select), Some(2));
            assert_eq!(document.select_value(select).as_deref(), Some("evening"));
            assert_eq!(
                application
                    .model
                    .styles
                    .as_ref()
                    .unwrap()
                    .get(evening)
                    .background,
                acro_style::Color::rgb(191, 219, 254)
            );
            assert_eq!(
                fixture_status_text(&application.model),
                "Listbox change: evening (2)"
            );
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn fixture_pointer_events_use_scene_targets_and_viewport_coordinates() {
            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_button().unwrap();
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| model.element_ancestor(region.node) == Some(target))
                .copied()
                .expect("the button label has a text hit region");
            let client_position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5 - model.scroll_offset.y,
            );
            let position = client_position;
            let window = WindowId::new(1);

            let moved_before_press = model
                .event(
                    PlatformEvent::PointerMoved { window, position },
                    &TestMeasurer,
                )
                .unwrap();
            let down = model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let moved_while_pressed = model
                .event(
                    PlatformEvent::PointerMoved { window, position },
                    &TestMeasurer,
                )
                .unwrap();
            let up = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(
                moved_before_press.page_pointer_task,
                Some(BrowserTaskEvent::PointerMove {
                    target,
                    client_position,
                    primary_button_pressed: false,
                })
            );
            assert_eq!(
                down.page_pointer_task,
                Some(BrowserTaskEvent::PointerDown {
                    target,
                    client_position,
                })
            );
            assert_eq!(
                moved_while_pressed.page_pointer_task,
                Some(BrowserTaskEvent::PointerMove {
                    target,
                    client_position,
                    primary_button_pressed: true,
                })
            );
            assert_eq!(
                up.page_pointer_task,
                Some(BrowserTaskEvent::PointerUp {
                    target,
                    client_position,
                })
            );
            assert!(matches!(
                up.page_task,
                Some(BrowserTaskEvent::ClickWithPosition {
                    target: click_target,
                    client_position: click_position,
                    ..
                }) if click_target == target && click_position == client_position
            ));
        }

        #[test]
        fn pointer_events_none_label_falls_through_and_auto_child_keeps_its_target() {
            let model = rendered_model_with_html(
                "<!doctype html><html><body><a id='under' href='/under' style='display:block;width:120px;height:48px'>under link</a><label id='cover' for='field' style='position:relative;top:-48px;display:block;width:120px;height:48px;pointer-events:none;cursor:wait'>cover label<button id='child' type='button' style='display:block;width:24px;height:16px;pointer-events:auto;cursor:crosshair'>auto child</button></label><input id='field' value='field'></body></html>",
                240.0,
            );
            let document = &model.retained_document.as_ref().unwrap().1;
            let under = element_with_id(document, "under").unwrap();
            let child = element_with_id(document, "child").unwrap();
            let overlay_text = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| model.scene.text_source(region.source) == Some("cover label"))
                .unwrap();
            let overlay_position = Point::new(
                overlay_text.rect.origin.x + 4.0,
                overlay_text.rect.origin.y + overlay_text.rect.size.height * 0.5 + CHROME_HEIGHT,
            );
            let child_rect = model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match item {
                    HitTestItem::Box { node, rect, .. } if *node == child => Some(*rect),
                    _ => None,
                })
                .unwrap();
            let child_position = Point::new(
                child_rect.origin.x + child_rect.size.width * 0.5,
                child_rect.origin.y + child_rect.size.height * 0.5 + CHROME_HEIGHT,
            );

            assert!(matches!(
                model.fixture_pointer_task(overlay_position, true),
                Some(BrowserTaskEvent::PointerDown { target, .. }) if target == under
            ));
            assert!(matches!(
                model.fixture_pointer_task(child_position, true),
                Some(BrowserTaskEvent::PointerDown { target, .. }) if target == child
            ));
        }

        #[test]
        fn fixture_pointer_events_are_not_forwarded_for_other_pages() {
            let mut model = rendered_model_at(
                FixtureLocation {
                    page: FixturePage::Details,
                    fragment: None,
                },
                800.0,
            );
            let region = model
                .scene
                .text_hit_regions()
                .first()
                .copied()
                .expect("the details fixture has rendered text");
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let effects = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(effects.page_pointer_task, None);
        }

        #[test]
        fn pointer_activating_the_keyboard_button_transfers_focus_to_it() {
            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_button().unwrap();
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| model.element_ancestor(region.node) == Some(target))
                .copied()
                .expect("the keyboard button label has a text hit region");
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(
                matches!(release.page_task, Some(BrowserTaskEvent::ClickWithPosition { target: click_target, .. }) if click_target == target)
            );
            assert!(release.redraw);
            assert_eq!(model.keyboard.focused_target(), Some(target));
            assert_eq!(model.rendered_focus_target, Some(target));
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                acro_style::Color::rgb(255, 255, 0)
            );
            assert_eq!(
                model
                    .event(
                        PlatformEvent::KeyDown {
                            window,
                            key: KeyboardKey::Enter,
                            shift: false,
                        },
                        &TestMeasurer,
                    )
                    .unwrap()
                    .page_task,
                Some(BrowserTaskEvent::KeyboardActivate {
                    target,
                    key: KeyboardActivationKey::Enter,
                })
            );
        }

        #[test]
        fn fixture_button_has_pointer_cursor_and_painted_pressed_feedback() {
            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_button().unwrap();
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| model.element_ancestor(region.node) == Some(target))
                .copied()
                .expect("the fixture button label has a text hit region");
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            let pressed_color = acro_style::Color::rgb(219, 234, 254);
            let focused_color = acro_style::Color::rgb(255, 255, 0);

            model
                .event(
                    PlatformEvent::PointerMoved { window, position },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).cursor,
                acro_foundation::Cursor::Pointer
            );
            assert_eq!(model.links.cursor_style(), acro_platform::CursorStyle::Link);

            let press = model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(press.redraw);
            assert_eq!(model.active_target, Some(target));
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                pressed_color
            );
            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::FillRect { color, .. } if *color == pressed_color
            )));

            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(
                matches!(release.page_task, Some(BrowserTaskEvent::ClickWithPosition { target: click_target, .. }) if click_target == target)
            );
            assert!(release.redraw);
            assert_eq!(model.active_target, None);
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                focused_color
            );
            assert!(!model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::FillRect { color, .. } if *color == pressed_color
            )));
            assert_eq!(model.keyboard.focused_target(), Some(target));
        }

        #[test]
        fn fixture_button_hover_paints_and_clears_with_redraws() {
            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_button().unwrap();
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| model.element_ancestor(region.node) == Some(target))
                .copied()
                .expect("the fixture button label has a text hit region");
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            let hover_color = acro_style::Color::rgb(238, 242, 255);

            let entered = model
                .event(
                    PlatformEvent::PointerMoved { window, position },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(entered.redraw);
            assert_eq!(model.hover_target, Some(target));
            assert_eq!(model.rendered_hover_target, Some(target));
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                hover_color
            );
            assert!(model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::FillRect { color, .. } if *color == hover_color
            )));

            let left = model
                .event(PlatformEvent::PointerLeft { window }, &TestMeasurer)
                .unwrap();
            assert!(left.redraw);
            assert_eq!(model.hover_target, None);
            assert_eq!(model.rendered_hover_target, None);
            assert!(!model.scene.commands().iter().any(|command| matches!(
                command,
                DisplayCommand::FillRect { color, .. } if *color == hover_color
            )));
        }

        #[test]
        fn fixture_button_focus_background_survives_pointer_hover_and_leave() {
            let mut model = rendered_model(800.0);
            let target = model.fixture_keyboard_button().unwrap();
            let window = WindowId::new(1);
            let mut focus_redraw_requested = false;
            for _ in 0..=model.scene.link_hit_regions().len() {
                let focus_redraw = press_tab(&mut model, false);
                if model.keyboard.focused_target() == Some(target) {
                    focus_redraw_requested = focus_redraw;
                    break;
                }
            }
            assert!(focus_redraw_requested);
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| model.element_ancestor(region.node) == Some(target))
                .copied()
                .expect("the focused fixture button label has a text hit region");
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let focused_color = acro_style::Color::rgb(255, 255, 0);
            let hover_color = acro_style::Color::rgb(238, 242, 255);
            let has_fill = |model: &DemoModel, color| {
                model.scene.commands().iter().any(|command| {
                    matches!(
                        command,
                        DisplayCommand::FillRect { color: painted, .. } if *painted == color
                    )
                })
            };
            assert!(has_fill(&model, focused_color));

            let entered = model
                .event(
                    PlatformEvent::PointerMoved { window, position },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!entered.redraw);
            assert_eq!(model.hover_target, Some(target));
            assert_eq!(model.keyboard.focused_target(), Some(target));
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                focused_color
            );
            assert!(has_fill(&model, focused_color));
            assert!(!has_fill(&model, hover_color));

            let left = model
                .event(PlatformEvent::PointerLeft { window }, &TestMeasurer)
                .unwrap();
            assert!(!left.redraw);
            assert_eq!(model.hover_target, None);
            assert_eq!(model.keyboard.focused_target(), Some(target));
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                focused_color
            );
            assert!(has_fill(&model, focused_color));
            assert!(!has_fill(&model, hover_color));
        }

        #[test]
        fn fixture_button_input_has_a_visible_tab_focus_state() {
            let mut model = rendered_model(800.0);
            model.refresh_page_focus_candidates();
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "fixture-action-input",
            )
            .unwrap();
            let maximum_steps = model.page_focus_candidates.len() + 4;
            for _ in 0..maximum_steps {
                if model.focus_target() == Some(target) {
                    break;
                }
                press_tab(&mut model, false);
            }
            assert_eq!(model.focus_target(), Some(target));
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                acro_style::Color::rgb(255, 255, 0)
            );
        }

        #[test]
        fn fixture_button_input_has_hover_and_pressed_feedback() {
            let model = rendered_model(800.0);
            let document = &model.retained_document.as_ref().unwrap().1;
            let target = element_with_id(document, "fixture-action-input").unwrap();
            let hover_styles = acro_style::compute_styles_with_interaction_state(
                document,
                acro_style::StyleInteractionState {
                    hover_target: Some(target),
                    ..acro_style::StyleInteractionState::default()
                },
            );
            let active_styles = acro_style::compute_styles_with_interaction_state(
                document,
                acro_style::StyleInteractionState {
                    active_target: Some(target),
                    ..acro_style::StyleInteractionState::default()
                },
            );

            assert_eq!(
                hover_styles.get(target).background,
                acro_style::Color::rgb(238, 242, 255)
            );
            assert_eq!(
                active_styles.get(target).background,
                acro_style::Color::rgb(219, 234, 254)
            );
        }

        #[test]
        fn non_link_text_and_image_clicks_reach_the_worker_and_keep_valid_interactions() {
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                event_loop_waker: Some(Arc::new(move || {
                    let _ = wake_sender.try_send(());
                })),
                ..InteractiveDemo::default()
            };
            application.sync_page_worker().unwrap();
            let generation = application.model.document_generation().unwrap();
            let window = WindowId::new(1);

            let document = &application.model.retained_document.as_ref().unwrap().1;
            let target = element_with_id(document, "selection").unwrap();
            let region = application
                .model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| application.model.element_ancestor(region.node) == Some(target))
                .copied()
                .expect("selection paragraph has a text hit region");
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            application
                .model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let release = application
                .model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(
                matches!(release.page_task, Some(BrowserTaskEvent::ClickWithPosition { target: click_target, .. }) if click_target == target)
            );
            let caret = application.model.text.focused_position().unwrap();
            application.submit_page_task(release.page_task.unwrap());
            apply_next_worker_snapshot(&mut application, &wake_receiver);
            let retagged_caret = application.model.text.focused_position().unwrap();
            assert_eq!(retagged_caret.node, caret.node);
            assert_eq!(retagged_caret.offset, caret.offset);
            assert_eq!(
                retagged_caret.scene_generation,
                application.model.scene.generation()
            );
            assert_eq!(application.model.document_generation(), Some(generation));

            let image = *application
                .model
                .scene
                .image_hit_regions()
                .first()
                .expect("fixture image has a hit region");
            let image_y = image.rect.origin.y + image.rect.size.height * 0.5;
            let viewport_height = application.model.metrics.unwrap().logical_viewport().height;
            if image_y - application.model.scroll_offset.y > viewport_height {
                application
                    .model
                    .scroll_by(
                        Point::new(
                            0.0,
                            image_y - application.model.scroll_offset.y - viewport_height * 0.5,
                        ),
                        &TestMeasurer,
                    )
                    .unwrap();
            }
            let image_position = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image_y - application.model.scroll_offset.y,
            );
            application
                .model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: image_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let release = application
                .model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: image_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(matches!(
                release.page_task,
                Some(BrowserTaskEvent::ClickWithPosition { target: click_target, .. }) if click_target == image.node
            ));
            application.submit_page_task(release.page_task.unwrap());
            apply_next_worker_snapshot(&mut application, &wake_receiver);
            let selected_image = application
                .model
                .images
                .selected_image(&application.model.scene)
                .expect("still-visible image selection survives the worker snapshot");
            assert_eq!(selected_image.node, image.node);
            assert_eq!(
                selected_image.scene_generation,
                application.model.scene.generation()
            );
            assert!(matches!(
                application.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn fixture_click_tasks_require_a_current_same_page_allowlisted_link() {
            let mut model = rendered_model(800.0);
            let link = model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target.as_ref() == "#picture")
                .expect("same-page link renders")
                .clone();
            let request = NavigationRequest {
                href: Arc::clone(&link.target),
                source_node: link.target_node,
                scene_generation: model.scene.generation(),
            };
            assert_eq!(
                model.fixture_script_task(&request),
                Some(BrowserTaskEvent::Click {
                    target: link.target_node
                })
            );

            let cross_page_request = NavigationRequest {
                href: Arc::from("details.html#destination"),
                ..request.clone()
            };
            assert_eq!(model.fixture_script_task(&cross_page_request), None);
            let unsupported_request = NavigationRequest {
                href: Arc::from("https://example.invalid/"),
                ..request.clone()
            };
            assert_eq!(model.fixture_script_task(&unsupported_request), None);

            assert!(model.navigation.navigate(FixtureLocation {
                page: FixturePage::Index,
                fragment: Some("picture".into()),
            }));
            model.apply_fragment_location(&TestMeasurer).unwrap();
            assert_eq!(model.fixture_script_task(&request), None);
        }

        #[test]
        fn non_link_click_targets_follow_overlap_order_and_resolve_text_and_image_elements() {
            let mut model = rendered_model(800.0);
            let document = &model.retained_document.as_ref().unwrap().1;
            let behind = element_with_id(document, "top").unwrap();
            let front = element_with_id(document, "selection").unwrap();
            let overlap = Rect::new(20.0, 20.0, 80.0, 24.0);
            let mut scene = Scene::default();
            scene.replace(&acro_paint::DisplayList {
                hit_test_items: vec![
                    HitTestItem::Box {
                        node: behind,
                        rect: overlap,
                        clip_rect: None,
                        clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                        border_radii: [acro_geometry::CornerRadius::default(); 4],
                        border_radius_corners: CornerMask::ALL,
                        cursor: acro_foundation::Cursor::Auto,
                        pointer_enabled: true,
                    },
                    HitTestItem::Box {
                        node: front,
                        rect: overlap,
                        clip_rect: None,
                        clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                        border_radii: [acro_geometry::CornerRadius::default(); 4],
                        border_radius_corners: CornerMask::ALL,
                        cursor: acro_foundation::Cursor::Auto,
                        pointer_enabled: true,
                    },
                ],
                ..acro_paint::DisplayList::default()
            });
            model.scene = scene;
            let window = WindowId::new(1);
            let overlap_position = Point::new(32.0, 30.0);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: overlap_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: overlap_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(matches!(
                release.page_task,
                Some(BrowserTaskEvent::ClickWithPosition { target: click_target, .. }) if click_target == front
            ));

            let mut model = rendered_model(800.0);
            let document = &model.retained_document.as_ref().unwrap().1;
            let paragraph = element_with_id(document, "selection").unwrap();
            let text_hit = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| model.element_ancestor(region.node) == Some(paragraph))
                .copied()
                .expect("selection paragraph has a text hit region");
            let text_position = Point::new(
                text_hit.rect.origin.x + text_hit.rect.size.width * 0.5,
                text_hit.rect.origin.y + text_hit.rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: text_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: text_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(matches!(
                release.page_task,
                Some(BrowserTaskEvent::ClickWithPosition { target: click_target, .. }) if click_target == paragraph
            ));
            assert!(model.text.focused_position().is_some());

            let mut model = rendered_model(800.0);
            let image = *model
                .scene
                .image_hit_regions()
                .first()
                .expect("fixture image has a hit region");
            let image_y = image.rect.origin.y + image.rect.size.height * 0.5;
            let viewport_height = model.metrics.unwrap().logical_viewport().height;
            if image_y > viewport_height {
                model
                    .scroll_by(
                        Point::new(0.0, image_y - viewport_height * 0.5),
                        &TestMeasurer,
                    )
                    .unwrap();
            }
            let image_position = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image_y - model.scroll_offset.y,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: image_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: image_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(matches!(
                release.page_task,
                Some(BrowserTaskEvent::ClickWithPosition { target: click_target, .. }) if click_target == image.node
            ));
            assert_eq!(
                model.images.selection().map(|selection| selection.node),
                Some(image.node)
            );
        }

        #[test]
        fn non_link_click_cancels_when_release_changes_target_or_drag_starts() {
            let mut model = rendered_model(800.0);
            let document = &model.retained_document.as_ref().unwrap().1;
            let top = element_with_id(document, "top").unwrap();
            let selection = element_with_id(document, "selection").unwrap();
            let top_hit = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| model.element_ancestor(region.node) == Some(top))
                .copied()
                .unwrap();
            let selection_hit = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| model.element_ancestor(region.node) == Some(selection))
                .copied()
                .unwrap();
            let center = |rect: Rect| {
                Point::new(
                    rect.origin.x + rect.size.width * 0.5,
                    rect.origin.y + rect.size.height * 0.5,
                )
            };
            let window = WindowId::new(1);
            let start = center(top_hit.rect);
            let other_target = center(selection_hit.rect);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: start,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: other_target,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(release.page_task, None);

            let mut model = rendered_model(800.0);
            let hit = model.scene.text_hit_regions()[0];
            let start = center(hit.rect);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: start,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let dragged = Point::new(start.x + 8.0, start.y);
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: dragged,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: dragged,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(release.page_task, None);
        }

        #[test]
        fn cancelled_and_dragged_same_page_link_gestures_do_not_enqueue_clicks() {
            let mut model = rendered_model(800.0);
            let window = WindowId::new(1);
            let link = model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target.as_ref() == "#picture")
                .unwrap()
                .clone();
            let start = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: start,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let dragged = Point::new(start.x + 10.0, start.y);
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: dragged,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: dragged,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(release.page_task, None);

            let mut model = rendered_model(800.0);
            let link = model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target.as_ref() == "#picture")
                .unwrap();
            let position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(PlatformEvent::PointerLeft { window }, &TestMeasurer)
                .unwrap();
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(release.page_task, None);
        }

        #[test]
        fn dragging_link_text_selects_text_without_activating_navigation() {
            let mut model = rendered_model(800.0);
            let window = WindowId::new(1);
            let link = model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target.as_ref() == "#top")
                .unwrap()
                .clone();
            let text_region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| model.scene.text_source(region.source) == Some("Return to the top"))
                .copied()
                .unwrap();
            let last_text_region = model
                .scene
                .text_hit_regions()
                .iter()
                .filter(|region| region.source == text_region.source)
                .max_by_key(|region| region.range.start + region.range.len)
                .copied()
                .unwrap();
            assert!(text_region.selection_enabled);
            model
                .scroll_by(Point::new(0.0, 10_000.0), &TestMeasurer)
                .unwrap();
            let start = Point::new(
                text_region.rect.origin.x + 0.5,
                text_region.rect.origin.y + text_region.rect.size.height * 0.5
                    - model.scroll_offset.y,
            );
            let end = Point::new(
                last_text_region.rect.origin.x + last_text_region.rect.size.width - 0.5,
                last_text_region.rect.origin.y + last_text_region.rect.size.height * 0.5
                    - model.scroll_offset.y,
            );
            assert_eq!(
                model
                    .scene
                    .hit_test_link_region(start, model.scroll_offset)
                    .map(|region| region.target.as_ref()),
                Some(link.target.as_ref())
            );
            let page_start = Point::new(start.x, start.y + model.scroll_offset.y);
            assert!(
                model
                    .scene
                    .hit_test_text_region(page_start, Point::default())
                    .is_some()
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: start,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.text.has_pending_gesture());
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.text.selection().is_some());
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(release.page_task, None);
            assert_eq!(
                model.text.copy_selection(&model.scene).as_deref(),
                Some("Return to the top")
            );
            assert_eq!(
                model.navigation.location().fragment.as_deref(),
                None,
                "dragging linked text must not navigate to its fragment"
            );
        }

        #[test]
        fn live_page_worker_keeps_fragment_runtime_and_restarts_for_page_changes() {
            let mut application = InteractiveDemo {
                model: rendered_model(800.0),
                event_loop_waker: Some(Arc::new(|| {})),
                ..InteractiveDemo::default()
            };
            application.sync_page_worker().unwrap();
            let first_generation = application.page_worker.as_ref().unwrap().generation;
            assert_eq!(
                Some(first_generation),
                application.model.document_generation()
            );

            assert!(application.model.navigation.navigate(FixtureLocation {
                page: FixturePage::Index,
                fragment: Some("picture".into()),
            }));
            application
                .model
                .apply_fragment_location(&TestMeasurer)
                .unwrap();
            application.sync_page_worker().unwrap();
            let fragment_generation = application.page_worker.as_ref().unwrap().generation;
            assert_eq!(first_generation, fragment_generation);
            assert_ne!(
                Some(fragment_generation),
                Some(application.model.navigation.generation())
            );
            assert_eq!(
                Some(fragment_generation),
                application.model.document_generation()
            );

            assert!(application.model.navigation.navigate(FixtureLocation {
                page: FixturePage::Details,
                fragment: None,
            }));
            application
                .model
                .rebuild_scene(Size::new(420.0, 800.0), &TestMeasurer, true)
                .unwrap();
            application.sync_page_worker().unwrap();
            let details_generation = application.page_worker.as_ref().unwrap().generation;
            assert_ne!(fragment_generation, details_generation);
            assert_eq!(
                Some(details_generation),
                application.model.document_generation()
            );
        }

        fn worker_snapshot(
            generation: acro_browser::NavigationGeneration,
            text: &str,
        ) -> DocumentSnapshot {
            let document = acro_html::parse(INDEX_HTML).expect("fixture parses");
            let script =
                format!("document.getElementById('selection').firstChild.data = '{text}'; void 0;");
            let worker = PageWorker::spawn(
                generation,
                document,
                ScriptLimits::default(),
                DocumentSnapshotLimits::default(),
                move |_, runtime| {
                    assert_eq!(runtime.evaluate(&script), Ok(ScriptValue::Undefined));
                },
            )
            .expect("worker runtime starts");
            assert_eq!(
                worker.submit(BrowserTask::new(
                    generation,
                    BrowserTaskEvent::Click {
                        target: NodeId::from_index(1).expect("test node ID fits"),
                    },
                )),
                PageWorkerSubmitOutcome::Queued
            );
            let snapshot = match worker.wait_for_snapshot(generation, Duration::from_secs(5)) {
                PageWorkerSnapshotWaitOutcome::Snapshot(snapshot) => snapshot,
                outcome => panic!("expected a worker snapshot, got {outcome:?}"),
            };
            assert!(matches!(
                worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
            snapshot
        }

        fn apply_next_worker_snapshot(
            application: &mut InteractiveDemo,
            wake_receiver: &std::sync::mpsc::Receiver<()>,
        ) {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let snapshot = loop {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                assert!(!remaining.is_zero(), "worker publishes a document snapshot");
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("worker snapshot wakes the owner");
                assert!(
                    std::time::Instant::now() < deadline,
                    "worker publishes a document snapshot before the deadline"
                );
                if let Some(snapshot) = application.take_page_snapshot() {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "worker publishes a document snapshot before the deadline"
                    );
                    break snapshot;
                }
            };
            assert_eq!(
                application
                    .model
                    .apply_snapshot(snapshot, &TestMeasurer)
                    .unwrap(),
                SnapshotApplyOutcome::Applied
            );
        }

        #[test]
        fn worker_snapshot_preserves_only_interaction_state_whose_content_remains_valid() {
            let mut model = rendered_model(800.0);
            let generation = model.navigation.generation();
            assert!(model.links.focus_next_link(&model.scene, false));
            assert!(model.links.focused_link().is_some());
            let target_region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    model
                        .scene
                        .text_source(region.source)
                        .is_some_and(|source| source.contains("Drag across this sentence"))
                })
                .copied()
                .expect("selection fixture text has a hit region");
            let viewport = model.content_viewport(model.metrics.expect("model has metrics"));
            let y = target_region.rect.origin.y + target_region.rect.size.height * 0.5;
            let start = Point::new(target_region.rect.origin.x + 1.0, y + CHROME_HEIGHT);
            let end = Point::new(
                target_region.rect.origin.x + target_region.rect.size.width - 1.0,
                y + CHROME_HEIGHT,
            );
            model
                .text
                .pointer_down(&model.scene, viewport, PointerButton::Primary, start, false);
            model.text.pointer_moved(&model.scene, viewport, end);
            model
                .text
                .pointer_up(&model.scene, viewport, PointerButton::Primary, end, false);
            assert!(model.text.selection().is_some());

            let original_scene_generation = model.scene.generation();
            let original_hit_region_count = model.scene.text_hit_regions().len();
            let updated_text = "The worker changed this paragraph into a longer visible line sequence that creates new text hit targets in the rebuilt document scene.";
            let snapshot = worker_snapshot(generation, updated_text);
            assert_eq!(
                model.apply_snapshot(snapshot, &TestMeasurer).unwrap(),
                SnapshotApplyOutcome::Applied
            );

            assert_ne!(model.scene.generation(), original_scene_generation);
            assert!(model.scene.text_hit_regions().len() > original_hit_region_count);
            assert!(model.scene.text_hit_regions().iter().any(|region| {
                model
                    .scene
                    .text_source(region.source)
                    .is_some_and(|source| source == updated_text)
            }));
            assert!(model.text.selection().is_none());
            assert!(model.text.selection_rects().is_empty());
            assert!(model.links.focused_link().is_some());
            assert!(!model.scene.selection_rects().is_empty());

            let mut image_model = rendered_model(800.0);
            let image = image_model.scene.image_hit_regions()[0];
            let image_start = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image.rect.origin.y + image.rect.size.height * 0.5,
            );
            let image_end = Point::new(image_start.x + 8.0, image_start.y);
            let window = WindowId::new(1);
            image_model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: image_start,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            image_model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: image_end,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(image_model.images.selection().is_some());
            assert_eq!(image_model.scene.selection_rects().len(), 4);

            let image_generation = image_model.navigation.generation();
            let snapshot = worker_snapshot(
                image_generation,
                "A worker snapshot replaced the image scene.",
            );
            assert_eq!(
                image_model.apply_snapshot(snapshot, &TestMeasurer).unwrap(),
                SnapshotApplyOutcome::Applied
            );
            let selected_image = image_model
                .images
                .selected_image(&image_model.scene)
                .expect("still-visible image selection survives the snapshot");
            assert_eq!(selected_image.node, image.node);
            assert_eq!(
                selected_image.scene_generation,
                image_model.scene.generation()
            );
            assert_eq!(image_model.scene.selection_rects().len(), 4);

            model
                .rebuild_scene(Size::new(260.0, 800.0), &TestMeasurer, false)
                .unwrap();
            assert!(model.scene.text_hit_regions().iter().any(|region| {
                model
                    .scene
                    .text_source(region.source)
                    .is_some_and(|source| source == updated_text)
            }));
        }

        #[test]
        fn snapshot_consumer_rejects_stale_revisions_and_generations_before_rendering() {
            let mut model = rendered_model(800.0);
            let generation = model.navigation.generation();
            let first = worker_snapshot(
                generation,
                "First worker revision for the selection paragraph.",
            );
            let duplicate_revision = worker_snapshot(
                generation,
                "Different content with the same single-mutation revision number.",
            );
            assert_eq!(first.revision(), duplicate_revision.revision());
            let late_generation =
                worker_snapshot(generation, "Late content from the old page generation.");

            assert_eq!(
                model.apply_snapshot(first, &TestMeasurer).unwrap(),
                SnapshotApplyOutcome::Applied
            );
            let rebuild_count = model.pipeline_rebuild_count;
            let scene_generation = model.scene.generation();
            assert_eq!(
                model
                    .apply_snapshot(duplicate_revision, &TestMeasurer)
                    .unwrap(),
                SnapshotApplyOutcome::StaleRevision
            );
            assert_eq!(model.pipeline_rebuild_count, rebuild_count);
            assert_eq!(model.scene.generation(), scene_generation);

            let previous_page = model.navigation.location().page;
            assert!(model.navigation.navigate(FixtureLocation {
                page: FixturePage::Details,
                fragment: None,
            }));
            model.apply_location(previous_page, &TestMeasurer).unwrap();
            let rebuild_count = model.pipeline_rebuild_count;
            let scene_generation = model.scene.generation();
            assert_eq!(
                model
                    .apply_snapshot(late_generation, &TestMeasurer)
                    .unwrap(),
                SnapshotApplyOutcome::StaleGeneration
            );
            assert_eq!(model.pipeline_rebuild_count, rebuild_count);
            assert_eq!(model.scene.generation(), scene_generation);
        }

        #[test]
        fn diagnostic_only_wakeup_updates_the_demo_without_rebuilding_the_scene() {
            let model = rendered_model(800.0);
            let generation = model
                .document_generation()
                .expect("fixture has a generation");
            let (wake_sender, wake_receiver) = std::sync::mpsc::sync_channel(1);
            let worker = PageWorker::spawn_with_update_wakeup(
                generation,
                Document::new(),
                ScriptLimits::default(),
                DocumentSnapshotLimits::default(),
                |_, _| PageTaskDispatchOutcome {
                    script_error: Some(ScriptError::EvaluationFailed),
                    ..PageTaskDispatchOutcome::default()
                },
                move || {
                    let _ = wake_sender.send(());
                },
            )
            .expect("worker runtime starts");
            let before_rebuilds = model.pipeline_rebuild_count;
            let mut demo = InteractiveDemo {
                model,
                page_worker: Some(LivePageWorker { generation, worker }),
                ..InteractiveDemo::default()
            };
            let worker = &demo.page_worker.as_ref().unwrap().worker;
            let target = NodeId::from_index(1).expect("test node ID fits");
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let submit_outcome = loop {
                let outcome = worker.submit(BrowserTask::new(
                    generation,
                    BrowserTaskEvent::Click { target },
                ));
                if outcome != PageWorkerSubmitOutcome::Contended
                    || std::time::Instant::now() >= deadline
                {
                    break outcome;
                }
                std::thread::sleep(Duration::from_millis(1));
            };
            assert_eq!(submit_outcome, PageWorkerSubmitOutcome::Queued);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while demo.dispatch_diagnostics.click_dispatch_errors == 0 {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                wake_receiver
                    .recv_timeout(remaining)
                    .expect("diagnostic-only update wakes the demo owner");
                demo.consume_page_snapshot();
            }

            assert_eq!(
                demo.dispatch_diagnostics.click_dispatch_errors, 1,
                "the demo refreshes counters even when no snapshot is ready"
            );
            assert_eq!(demo.model.pipeline_rebuild_count, before_rebuilds);
            assert!(matches!(
                demo.page_worker.take().unwrap().worker.shutdown(),
                Ok(PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                })
            ));
        }

        #[test]
        fn demo_window_title_includes_only_nonzero_dispatch_error_counts() {
            assert_eq!(
                interactive_demo_window_title(
                    false,
                    PageDispatchDiagnostics::default(),
                    FixturePage::Index,
                ),
                "Acrolium Interactive Demo — Acrolium interactive demo"
            );
            assert_eq!(
                interactive_demo_window_title(
                    true,
                    PageDispatchDiagnostics {
                        click_dispatch_errors: 1,
                        other_dispatch_errors: 2,
                        ..PageDispatchDiagnostics::default()
                    },
                    FixturePage::Details,
                ),
                "Acrolium Interaction Verification — Local details — Script dispatch errors: 3"
            );
        }

        #[test]
        fn verification_counters_classify_input_events_and_ignore_redraws() {
            let window = WindowId::new(1);
            let mut counters = VerificationCounters::default();
            let move_event = PlatformEvent::PointerMoved {
                window,
                position: Point::new(1.0, 2.0),
            };
            counters.observe(move_event);
            counters.observe(PlatformEvent::KeyDown {
                window,
                key: KeyboardKey::Copy,
                shift: false,
            });
            counters.observe(PlatformEvent::KeyUp {
                window,
                key: KeyboardKey::Space,
                shift: false,
            });
            counters.observe(PlatformEvent::TextInput {
                window,
                text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("x")
                    .expect("one byte fits the platform payload"),
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            });
            counters.observe(PlatformEvent::RedrawRequested { window });

            assert_eq!(counters.total, 5);
            assert_eq!(counters.pointer_moved, 1);
            assert_eq!(counters.key_down, 1);
            assert_eq!(counters.key_up, 1);
            assert_eq!(counters.text_input, 1);
            assert_eq!(counters.pointer_down, 0);
            assert_eq!(event_kind(move_event), "pointer-moved");
            assert_eq!(
                event_kind(PlatformEvent::TextInput {
                    window,
                    text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("x")
                        .expect("one byte fits the platform payload"),
                    commit_id: 1,
                    chunk_index: 0,
                    chunk_count: 1,
                }),
                "text-input"
            );
            assert_eq!(
                event_kind(PlatformEvent::KeyUp {
                    window,
                    key: KeyboardKey::Space,
                    shift: false,
                }),
                "key-up"
            );
        }

        #[test]
        fn verification_pointer_details_report_logical_position_and_button() {
            let window = WindowId::new(1);
            let position = Point::new(12.5, 34.0);

            assert_eq!(
                verification_pointer_details(PlatformEvent::PointerMoved { window, position }),
                (None, Some(position))
            );
            assert_eq!(
                verification_pointer_details(PlatformEvent::PointerDown {
                    window,
                    button: PointerButton::Secondary,
                    position,
                    shift: false,
                    alt: false,
                }),
                (Some(PointerButton::Secondary), Some(position))
            );
            assert_eq!(
                verification_pointer_details(PlatformEvent::PointerUp {
                    window,
                    button: PointerButton::Primary,
                    position,
                }),
                (Some(PointerButton::Primary), Some(position))
            );
            assert_eq!(
                verification_pointer_details(PlatformEvent::PointerLeft { window }),
                (None, None)
            );
        }

        #[test]
        fn pointer_effects_report_link_activation_and_image_targeting() {
            let mut model = rendered_model(800.0);
            let window = WindowId::new(1);
            let link = model.scene.link_hit_regions()[0].clone();
            let link_position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            let down = model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: link_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(
                down.input_outcome
                    .is_some_and(|outcome| outcome.link_hover_changed)
            );

            let up = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: link_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(
                up.input_outcome
                    .is_some_and(|outcome| outcome.link_activated)
            );

            let mut image_model = rendered_model(800.0);
            let image = image_model.scene.image_hit_regions()[0];
            let image_position = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image.rect.origin.y + image.rect.size.height * 0.5,
            );
            let image_down = image_model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: image_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                image_down.input_outcome,
                Some(DemoInputOutcome {
                    image_targeted: true,
                    ..DemoInputOutcome::default()
                })
            );
        }

        #[test]
        fn verification_targets_refresh_after_navigation_and_scroll_not_pointer_motion() {
            let window = WindowId::new(1);
            let moved = PlatformEvent::PointerMoved {
                window,
                position: Point::new(10.0, 20.0),
            };
            assert!(!verification_targets_changed(moved, false, false));
            assert!(verification_targets_changed(moved, true, false));
            let scrolled = PlatformEvent::Scroll {
                window,
                delta: Point::new(0.0, 20.0),
            };
            assert!(verification_targets_changed(scrolled, false, true));
            let back = PlatformEvent::KeyDown {
                window,
                key: KeyboardKey::Back,
                shift: false,
            };
            assert!(verification_targets_changed(back, true, false));
            assert!(!verification_targets_changed(back, false, false));
            assert!(verification_targets_changed(
                PlatformEvent::Resized {
                    window,
                    metrics: metrics(800.0),
                },
                false,
                false,
            ));
        }

        #[test]
        fn page_navigation_scrolls_by_viewport_and_clamps_without_rebuilding() {
            let window = WindowId::new(1);
            let viewport_height = 200.0;
            let mut model = rendered_model(viewport_height);
            let initial_generation = model.scene.generation();
            let initial_rebuilds = model.pipeline_rebuild_count;
            let content_height = viewport_height - CHROME_HEIGHT;
            let maximum_scroll = (model.content_height - content_height).max(0.0);
            assert!(maximum_scroll > 0.0);

            let page_down = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::PageDown,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(page_down.redraw);
            assert_eq!(model.scroll_offset.y, content_height.min(maximum_scroll));
            assert_eq!(model.scene.generation(), initial_generation);
            assert_eq!(model.pipeline_rebuild_count, initial_rebuilds);

            let page_up = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::PageUp,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(page_up.redraw);
            assert_eq!(model.scroll_offset.y, 0.0);

            let at_top = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::PageUp,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!at_top.redraw);
            assert_eq!(model.scene.generation(), initial_generation);
            assert_eq!(model.pipeline_rebuild_count, initial_rebuilds);

            while model.scroll_offset.y < maximum_scroll {
                let previous = model.scroll_offset.y;
                let page_down = model
                    .event(
                        PlatformEvent::KeyDown {
                            window,
                            key: KeyboardKey::PageDown,
                            shift: false,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
                assert!(page_down.redraw);
                assert!(model.scroll_offset.y > previous);
            }
            assert_eq!(model.scroll_offset.y, maximum_scroll);

            let at_bottom = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::PageDown,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!at_bottom.redraw);
            assert_eq!(model.scene.generation(), initial_generation);
            assert_eq!(model.pipeline_rebuild_count, initial_rebuilds);
        }

        #[test]
        fn block_scrollbar_overlay_appears_on_hover_and_uses_css_appearance() {
            let html = "<div id='port' style='width:180px;height:48px;overflow-y:auto;scrollbar-width:thin;scrollbar-color:#112233 #445566'><div style='height:48px'>first</div><div style='height:48px'>second</div><div style='height:48px'>third</div></div>";
            let mut model = rendered_model_with_html(html, 300.0);
            let target = element_with_id(&model.retained_document.as_ref().unwrap().1, "port")
                .expect("the block scrollport exists");
            let port = model
                .scene
                .block_scroll_ports()
                .iter()
                .find(|port| port.node == target)
                .copied()
                .expect("the block scrollport is retained");
            assert!(port.max_scroll_y > 0.0);
            assert_eq!(model.scene.scrollbar_overlays().count(), 0);

            let page_position = Point::new(
                port.viewport_rect.origin.x + port.viewport_rect.size.width - 2.0,
                port.viewport_rect.origin.y + 4.0,
            );
            let window_position = test_window_position_for_page_point(&model, page_position);
            assert!(
                model
                    .update_hover_at(window_position, &TestMeasurer)
                    .unwrap()
            );

            let overlays = model.scene.scrollbar_overlays().collect::<Vec<_>>();
            assert_eq!(overlays.len(), 2);
            assert_eq!(overlays[0].color, Color::rgb(0x44, 0x55, 0x66));
            assert_eq!(overlays[1].color, Color::rgb(0x11, 0x22, 0x33));
            assert_eq!(overlays[0].clip_context_id, port.clip_context_id);
            assert_eq!(overlays[1].clip_context_id, port.clip_context_id);
            assert_eq!(overlays[0].scroll_port_index, None);
            assert_eq!(overlays[1].scroll_port_index, None);
            assert_eq!(
                overlays[0].rect.origin.x,
                port.viewport_rect.origin.x + 174.0
            );
            assert_eq!(overlays[0].rect.origin.y, port.viewport_rect.origin.y);
            assert_eq!(overlays[0].rect.size.width, SCROLLBAR_THIN_THICKNESS);
            assert_eq!(overlays[0].rect.size.height, port.viewport_rect.size.height);
            assert!(overlays[1].rect.size.height < overlays[0].rect.size.height);
            let track = overlays[0].rect;
            let thumb_before_scroll = overlays[1].rect;

            assert!(model.scene.set_block_scroll_offset(
                model.scene.generation(),
                port.port_index,
                port.max_scroll_y * 0.5,
            ));
            assert!(model.update_scrollbar_overlays(&TestMeasurer));
            let overlays = model.scene.scrollbar_overlays().collect::<Vec<_>>();
            assert_eq!(overlays[0].rect, track);
            assert!(overlays[1].rect.origin.y > thumb_before_scroll.origin.y);
            model.hover_position = None;
            assert!(model.update_scrollbar_overlays(&TestMeasurer));
            assert_eq!(model.scene.scrollbar_overlays().count(), 0);
        }

        #[test]
        fn block_scrollbar_visibility_respects_overflow_and_width() {
            let mut auto = rendered_model_with_html(
                "<div id='port' style='width:180px;height:48px;overflow-y:auto'><div style='height:48px'>fits</div></div>",
                300.0,
            );
            let target = element_with_id(&auto.retained_document.as_ref().unwrap().1, "port")
                .expect("the auto port exists");
            let port = auto
                .scene
                .block_scroll_ports()
                .iter()
                .find(|port| port.node == target)
                .copied()
                .expect("the auto port is retained");
            assert_eq!(port.max_scroll_y, 0.0);
            let page_position = Point::new(
                port.viewport_rect.origin.x + port.viewport_rect.size.width - 2.0,
                port.viewport_rect.origin.y + 4.0,
            );
            let window_position = test_window_position_for_page_point(&auto, page_position);
            auto.update_hover_at(window_position, &TestMeasurer)
                .unwrap();
            assert_eq!(auto.scene.scrollbar_overlays().count(), 0);

            let mut forced = rendered_model_with_html(
                "<div id='port' style='width:180px;height:48px;overflow-y:scroll'><div style='height:48px'>fits</div></div>",
                300.0,
            );
            let target = element_with_id(&forced.retained_document.as_ref().unwrap().1, "port")
                .expect("the forced port exists");
            let port = forced
                .scene
                .block_scroll_ports()
                .iter()
                .find(|port| port.node == target)
                .copied()
                .expect("the forced port is retained");
            assert_eq!(port.max_scroll_y, 0.0);
            let page_position = Point::new(
                port.viewport_rect.origin.x + port.viewport_rect.size.width - 2.0,
                port.viewport_rect.origin.y + 4.0,
            );
            let window_position = test_window_position_for_page_point(&forced, page_position);
            forced
                .update_hover_at(window_position, &TestMeasurer)
                .unwrap();
            let overlays = forced.scene.scrollbar_overlays().collect::<Vec<_>>();
            assert_eq!(overlays.len(), 2);
            assert_eq!(overlays[0].rect, overlays[1].rect);

            let mut hidden = rendered_model_with_html(
                "<div id='port' style='width:180px;height:48px;overflow-y:auto;scrollbar-width:none'><div style='height:96px'>overflows</div></div>",
                300.0,
            );
            let target = element_with_id(&hidden.retained_document.as_ref().unwrap().1, "port")
                .expect("the hidden-width port exists");
            let port = hidden
                .scene
                .block_scroll_ports()
                .iter()
                .find(|port| port.node == target)
                .copied()
                .expect("the hidden-width port is retained");
            let page_position = Point::new(
                port.viewport_rect.origin.x + port.viewport_rect.size.width - 2.0,
                port.viewport_rect.origin.y + 4.0,
            );
            let window_position = test_window_position_for_page_point(&hidden, page_position);
            hidden
                .update_hover_at(window_position, &TestMeasurer)
                .unwrap();
            assert_eq!(hidden.scene.scrollbar_overlays().count(), 0);
        }

        #[test]
        fn block_scrollbar_track_click_scrolls_without_page_or_focus_changes() {
            let html = "<button id='focused'>preserve focus</button><div id='port' style='width:180px;height:48px;overflow-y:auto'><div style='height:48px'>one</div><div style='height:48px'>two</div><div style='height:48px'>three</div><div style='height:48px'>four</div></div>";
            let mut model = rendered_model_with_html(html, 300.0);
            model.test_page_coordinates = false;
            let document = &model.retained_document.as_ref().unwrap().1;
            let focused = element_with_id(document, "focused").expect("the input exists");
            let port_node = element_with_id(document, "port").expect("the scrollport exists");
            let port = model
                .scene
                .block_scroll_ports()
                .iter()
                .find(|port| port.node == port_node)
                .copied()
                .expect("the block scrollport is retained");
            let page_position = Point::new(
                port.viewport_rect.origin.x + port.viewport_rect.size.width - 2.0,
                port.viewport_rect.origin.y + 4.0,
            );
            let hover_position = test_window_position_for_page_point(&model, page_position);
            model
                .update_hover_at(hover_position, &TestMeasurer)
                .unwrap();
            model
                .keyboard
                .set_focused_target(&model.scene, Some(focused));
            model
                .apply_pending_interaction_restyle(&TestMeasurer)
                .unwrap();
            assert_eq!(model.focus_target(), Some(focused));
            let track = model
                .scene
                .scrollbar_overlays()
                .next()
                .expect("the hovered block scrollbar track is visible")
                .rect;
            let click_page_position = Point::new(
                track.origin.x + track.size.width * 0.5,
                track.origin.y + track.size.height - 1.0,
            );
            let click_position = test_window_position_for_page_point(&model, click_page_position);
            let event_page_position = model
                .content_viewport(model.metrics.unwrap())
                .page_position(click_position)
                .unwrap();
            assert_eq!(event_page_position, click_page_position);
            assert!(
                model
                    .block_scrollbar_metrics_at(event_page_position)
                    .is_some_and(|metrics| metrics.geometry.track().contains(event_page_position))
            );
            let page_scroll_before = model.scroll_offset;
            let before = port.scroll_offset_y;

            let down = model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: click_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(model.scrollbar_pointer_captured);
            assert!(model.block_scrollbar_drag.is_none());
            assert!(down.page_task.is_none());
            assert!(down.page_pointer_task.is_none());
            assert!(
                model.scene.block_scroll_ports()[port.port_index as usize].scroll_offset_y > before
            );
            assert_eq!(model.scroll_offset, page_scroll_before);
            assert_eq!(model.focus_target(), Some(focused));

            model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: click_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!model.scrollbar_pointer_captured);
        }

        #[test]
        fn block_scrollbar_capture_cancels_on_keyboard_zoom() {
            let mut model = rendered_model_with_html(BLOCK_SCROLLBAR_CAPTURE_HTML, 300.0);
            let pointer_position = start_block_scrollbar_thumb_drag(&mut model);
            let scene_generation = model.scene.generation();

            let zoom = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::ZoomIn,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(zoom.redraw);
            assert_ne!(model.scene.generation(), scene_generation);
            assert!(!model.scrollbar_pointer_captured);
            assert!(model.block_scrollbar_drag.is_none());
            assert!(!model.primary_pointer_pressed);
            let moved = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: pointer_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(moved.input_outcome.is_some());
        }

        #[test]
        fn block_scrollbar_capture_cancels_on_keyboard_zoom_at_limit() {
            let mut model = rendered_model_with_html(BLOCK_SCROLLBAR_CAPTURE_HTML, 300.0);
            model.page_zoom_policy =
                PageZoomPolicy::new(1.0, 1.0, 1.1, PageZoomAnchorPolicy::InputPoint).unwrap();
            let pointer_position = start_block_scrollbar_thumb_drag(&mut model);

            let zoom = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::ZoomIn,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(!zoom.redraw);
            assert!(!model.scrollbar_pointer_captured);
            assert!(model.block_scrollbar_drag.is_none());
            assert!(!model.primary_pointer_pressed);
            let moved = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: pointer_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(moved.input_outcome.is_some());
        }

        #[test]
        fn block_scrollbar_capture_cancels_on_keyboard_navigation() {
            let mut model = rendered_model_with_html_and_bidirectional_history(
                BLOCK_SCROLLBAR_CAPTURE_HTML,
                300.0,
            );
            start_block_scrollbar_thumb_drag(&mut model);

            let forward = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Forward,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(forward.redraw);
            assert_eq!(model.navigation.location().page, FixturePage::Details);
            assert!(!model.scrollbar_pointer_captured);
            assert!(model.block_scrollbar_drag.is_none());
            assert!(!model.primary_pointer_pressed);
        }

        #[test]
        fn block_scrollbar_capture_cancels_on_reload() {
            let mut model = rendered_model_with_html(BLOCK_SCROLLBAR_CAPTURE_HTML, 300.0);
            start_block_scrollbar_thumb_drag(&mut model);
            let generation = model.navigation.generation();

            assert!(model.reload(&TestMeasurer).unwrap());

            assert_ne!(model.navigation.generation(), generation);
            assert!(!model.scrollbar_pointer_captured);
            assert!(model.block_scrollbar_drag.is_none());
            assert!(!model.primary_pointer_pressed);
        }

        #[test]
        fn block_scrollbar_thumb_drag_captures_through_exit_and_release() {
            let html = "<div id='port' style='width:180px;height:48px;overflow-y:auto'><div style='height:48px'>one</div><div style='height:48px'>two</div><div style='height:48px'>three</div><div style='height:48px'>four</div><div style='height:48px'>five</div><div style='height:48px'>six</div><div style='height:48px'>seven</div><div style='height:48px'>eight</div></div><div style='height:600px'>page overflow</div>";
            let mut model = rendered_model_with_html(html, 300.0);
            model.test_page_coordinates = false;
            let port_node = element_with_id(&model.retained_document.as_ref().unwrap().1, "port")
                .expect("the scrollport exists");
            let port = model
                .scene
                .block_scroll_ports()
                .iter()
                .find(|port| port.node == port_node)
                .copied()
                .expect("the block scrollport is retained");
            let track_point = Point::new(
                port.viewport_rect.origin.x + port.viewport_rect.size.width - 2.0,
                port.viewport_rect.origin.y + 4.0,
            );
            let hover_position = test_window_position_for_page_point(&model, track_point);
            model
                .update_hover_at(hover_position, &TestMeasurer)
                .unwrap();
            let overlays = model.scene.scrollbar_overlays().collect::<Vec<_>>();
            let track = overlays[0].rect;
            let thumb = overlays[1].rect;
            let pointer_start = Point::new(
                thumb.origin.x + thumb.size.width * 0.5,
                thumb.origin.y + thumb.size.height * 0.5,
            );
            let start_window_position = test_window_position_for_page_point(&model, pointer_start);
            let page_scroll_before = model.scroll_offset;
            model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: start_window_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.scrollbar_pointer_captured);
            assert!(model.block_scrollbar_drag.is_some());

            let travel = track.size.height - thumb.size.height;
            let middle_window_position = test_window_position_for_page_point(
                &model,
                Point::new(pointer_start.x, pointer_start.y + travel * 0.5),
            );
            let middle = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: middle_window_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(middle.page_task.is_none());
            assert!(middle.page_pointer_task.is_none());
            let middle_offset =
                model.scene.block_scroll_ports()[port.port_index as usize].scroll_offset_y;
            assert!(middle_offset > 0.0);
            assert_eq!(model.scroll_offset, page_scroll_before);

            model
                .event(
                    PlatformEvent::PointerLeft {
                        window: WindowId::new(1),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.scrollbar_pointer_captured);
            assert!(model.block_scrollbar_drag.is_some());
            let end_window_position = test_window_position_for_page_point(
                &model,
                Point::new(pointer_start.x, pointer_start.y + travel),
            );
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: end_window_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let end_offset =
                model.scene.block_scroll_ports()[port.port_index as usize].scroll_offset_y;
            assert!((end_offset - port.max_scroll_y).abs() <= 0.1);
            assert_eq!(model.scroll_offset, page_scroll_before);

            model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: Point::new(10.0, 10.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!model.scrollbar_pointer_captured);
            assert!(model.block_scrollbar_drag.is_none());
            assert_eq!(model.scene.scrollbar_overlays().count(), 0);
        }

        #[test]
        fn block_scrollbar_drag_rejects_a_stale_document_revision() {
            let html = "<input id='edited' value='before'><div id='port' style='width:180px;height:48px;overflow-y:auto'><div style='height:48px'>one</div><div style='height:48px'>two</div><div style='height:48px'>three</div><div style='height:48px'>four</div></div>";
            let mut model = rendered_model_with_html(html, 300.0);
            model.test_page_coordinates = false;
            let document = &model.retained_document.as_ref().unwrap().1;
            let port_node = element_with_id(document, "port").expect("the scrollport exists");
            let edited = element_with_id(document, "edited").expect("the input exists");
            let port = model
                .scene
                .block_scroll_ports()
                .iter()
                .find(|port| port.node == port_node)
                .copied()
                .expect("the block scrollport is retained");
            let page_position = Point::new(
                port.viewport_rect.origin.x + port.viewport_rect.size.width - 2.0,
                port.viewport_rect.origin.y + 4.0,
            );
            let hover_position = test_window_position_for_page_point(&model, page_position);
            model
                .update_hover_at(hover_position, &TestMeasurer)
                .unwrap();
            let thumb = model
                .scene
                .scrollbar_overlays()
                .nth(1)
                .expect("the hovered scrollbar thumb is visible")
                .rect;
            let thumb_position = test_window_position_for_page_point(
                &model,
                Point::new(
                    thumb.origin.x + thumb.size.width * 0.5,
                    thumb.origin.y + thumb.size.height * 0.5,
                ),
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: thumb_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let before = model.scene.block_scroll_ports()[port.port_index as usize].scroll_offset_y;
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .append_text_input_value(edited, "after")
                .unwrap();
            install_test_document_snapshot(&mut model);
            let moved = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: Point::new(thumb_position.x, thumb_position.y + 20.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.scrollbar_pointer_captured);
            assert!(moved.page_task.is_none());
            assert_eq!(
                model.scene.block_scroll_ports()[port.port_index as usize].scroll_offset_y,
                before
            );
            model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: Point::new(10.0, 10.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!model.scrollbar_pointer_captured);
            assert!(model.block_scrollbar_drag.is_none());
        }

        #[test]
        fn textarea_scrollbar_keeps_priority_over_parent_block_overlay() {
            let html = "<div id='port' style='width:220px;height:96px;overflow-y:auto'><textarea id='target' style='width:180px;height:48px;scrollbar-width:none'>one\ntwo\nthree\nfour\nfive\nsix</textarea><div style='height:192px'>overflow</div></div>";
            let mut model = rendered_model_with_html(html, 300.0);
            let target = element_with_id(&model.retained_document.as_ref().unwrap().1, "target")
                .expect("the textarea exists");
            let rect = model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match *item {
                    HitTestItem::Box { node, rect, .. } if node == target => Some(rect),
                    _ => None,
                })
                .expect("the textarea has a scene box");
            let page_position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );
            let window_position = test_window_position_for_page_point(&model, page_position);
            model
                .update_hover_at(window_position, &TestMeasurer)
                .unwrap();
            assert_eq!(model.scene.scrollbar_overlays().count(), 0);
        }

        #[test]
        fn textarea_scrollbar_overlay_keeps_its_parent_scroll_transform() {
            let html = "<div id='port' style='width:220px;height:120px;overflow-y:auto'><textarea id='target' style='width:180px;height:48px'>one\ntwo\nthree\nfour\nfive\nsix</textarea><div style='height:192px'>overflow</div></div>";
            let mut model = rendered_model_with_html(html, 300.0);
            let document = &model.retained_document.as_ref().unwrap().1;
            let port_node = element_with_id(document, "port").expect("the parent port exists");
            let target = element_with_id(document, "target").expect("the textarea exists");
            let port = model
                .scene
                .block_scroll_ports()
                .iter()
                .find(|port| port.node == port_node)
                .copied()
                .expect("the parent port is retained");
            let rect = model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match *item {
                    HitTestItem::Box { node, rect, .. } if node == target => Some(rect),
                    _ => None,
                })
                .expect("the textarea has a scene box");
            let page_position = Point::new(
                rect.origin.x + rect.size.width * 0.5,
                rect.origin.y + rect.size.height * 0.5,
            );
            let window_position = test_window_position_for_page_point(&model, page_position);
            model
                .update_hover_at(window_position, &TestMeasurer)
                .unwrap();
            let overlays = model.scene.scrollbar_overlays().collect::<Vec<_>>();
            assert_eq!(overlays.len(), 2);
            assert_eq!(overlays[0].clip_context_id, port.clip_context_id);
            assert_eq!(overlays[0].scroll_port_index, Some(port.port_index));
            assert_eq!(overlays[1].scroll_port_index, Some(port.port_index));
        }

        #[test]
        fn block_scroll_wheel_targets_content_clamps_and_keeps_page_fallback() {
            let html = "<style>#first:hover{color:#ff0000}#second:hover{color:#0000ff}</style><div id='port' style='width:180px;height:48px;overflow-y:auto'><div id='first' style='height:48px'>first</div><div id='second' style='height:48px'>second</div><div id='third' style='height:48px'>third</div></div><div id='footer' style='height:600px'>footer</div>";
            let mut model = rendered_model_with_html(html, 300.0);
            let document = &model.retained_document.as_ref().unwrap().1;
            let port_node = element_with_id(document, "port").expect("the port exists");
            let first = element_with_id(document, "first").expect("the first child exists");
            let second = element_with_id(document, "second").expect("the second child exists");
            let port = model
                .scene
                .block_scroll_ports()
                .iter()
                .find(|port| port.node == port_node)
                .copied()
                .expect("the vertical block scrollport is retained");
            let maximum_scroll = port.max_scroll_y;
            assert!(maximum_scroll > 90.0);
            let page_point = Point::new(
                port.viewport_rect.origin.x + 8.0,
                port.viewport_rect.origin.y + 10.0,
            );
            let window_position = test_window_position_for_page_point(&model, page_point);
            assert_eq!(model.element_hover_target(window_position), Some(first));
            model
                .update_hover_at(window_position, &TestMeasurer)
                .unwrap();
            let page_scroll = model.scroll_offset;
            let generation_before_scroll = model.scene.generation();

            let moved = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(0.0, 50.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(moved.redraw);
            assert_eq!(moved.page_task, None);
            assert_eq!(model.scroll_offset, page_scroll);
            assert_eq!(model.hover_target, Some(second));
            assert_ne!(model.scene.generation(), generation_before_scroll);
            let port = model
                .scene
                .block_scroll_ports()
                .iter()
                .find(|port| port.node == port_node)
                .expect("the port survives hover restyling");
            assert_eq!(port.scroll_offset_y, 50.0);

            let at_bottom = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(0.0, f32::MAX),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(at_bottom.redraw);
            assert_eq!(model.scroll_offset, page_scroll);
            assert_eq!(
                model
                    .scene
                    .block_scroll_ports()
                    .iter()
                    .find(|port| port.node == port_node)
                    .unwrap()
                    .scroll_offset_y,
                maximum_scroll
            );

            let at_bottom_again = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(0.0, 12.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!at_bottom_again.redraw);
            assert_eq!(model.scroll_offset, page_scroll);

            model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(0.0, -f32::MAX),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let at_top = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(0.0, -12.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!at_top.redraw);
            assert_eq!(model.scroll_offset, page_scroll);
            assert_eq!(
                model
                    .scene
                    .block_scroll_ports()
                    .iter()
                    .find(|port| port.node == port_node)
                    .unwrap()
                    .scroll_offset_y,
                0.0
            );

            let footer = element_with_id(&model.retained_document.as_ref().unwrap().1, "footer")
                .expect("the page fallback target exists");
            let footer_rect = model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match *item {
                    HitTestItem::Box { node, rect, .. } if node == footer => Some(rect),
                    _ => None,
                })
                .expect("the footer has a hit box");
            let footer_position = test_window_position_for_page_point(
                &model,
                Point::new(footer_rect.origin.x + 8.0, footer_rect.origin.y + 10.0),
            );
            model.hover_position = Some(footer_position);
            let page_fallback = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(0.0, 20.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(page_fallback.redraw);
            assert_eq!(model.scroll_offset.y, 20.0);
            assert_eq!(
                model
                    .scene
                    .block_scroll_ports()
                    .iter()
                    .find(|port| port.node == port_node)
                    .unwrap()
                    .scroll_offset_y,
                0.0
            );
        }

        #[test]
        fn diagonal_wheel_over_block_scrollport_routes_each_axis_independently() {
            let html = "<!doctype html><html><body><div id='port' style='width:180px;height:48px;overflow-y:auto'><div style='height:144px'>content</div></div><div style='width:1200px;height:20px'></div></body></html>";
            let mut model = rendered_model_with_html(html, 300.0);
            let document = &model.retained_document.as_ref().unwrap().1;
            let port_node = element_with_id(document, "port").expect("the port exists");
            let port = model
                .scene
                .block_scroll_ports()
                .iter()
                .find(|port| port.node == port_node)
                .copied()
                .expect("the vertical block scrollport is retained");
            let viewport_width = model.metrics.unwrap().logical_viewport().width;
            assert!(model.content_width > model.content_page_viewport_width(viewport_width));
            let window_position = test_window_position_for_page_point(
                &model,
                Point::new(
                    port.viewport_rect.origin.x + 8.0,
                    port.viewport_rect.origin.y + 10.0,
                ),
            );
            model.hover_position = Some(window_position);

            let effects = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(35.0, 50.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(effects.redraw);
            assert_eq!(model.scroll_offset, Point::new(35.0, 0.0));
            assert_eq!(
                model
                    .scene
                    .block_scroll_ports()
                    .iter()
                    .find(|port| port.node == port_node)
                    .unwrap()
                    .scroll_offset_y,
                50.0
            );
        }

        #[test]
        fn block_scroll_wheel_applies_zoom_and_resets_only_for_new_generation() {
            let html = "<div id='port' style='width:180px;height:48px;overflow-y:scroll'><div style='height:144px'>content</div></div>";
            let mut model = rendered_model_with_html(html, 300.0);
            let port_node = element_with_id(&model.retained_document.as_ref().unwrap().1, "port")
                .expect("the port exists");
            model.page_zoom = 2.0;
            let port = model
                .scene
                .block_scroll_ports()
                .iter()
                .find(|port| port.node == port_node)
                .copied()
                .expect("the vertical block scrollport is retained");
            let window_position = test_window_position_for_page_point(
                &model,
                Point::new(
                    port.viewport_rect.origin.x + 8.0,
                    port.viewport_rect.origin.y + 10.0,
                ),
            );
            model.hover_position = Some(window_position);
            let scene_generation_before_scroll = model.scene.generation();
            let rebuilds_before_scroll = model.pipeline_rebuild_count;
            model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(0.0, 12.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.scene.generation(), scene_generation_before_scroll);
            assert_eq!(model.pipeline_rebuild_count, rebuilds_before_scroll);
            assert_eq!(
                model
                    .scene
                    .block_scroll_ports()
                    .iter()
                    .find(|port| port.node == port_node)
                    .unwrap()
                    .scroll_offset_y,
                6.0
            );

            install_test_document_snapshot(&mut model);
            assert_eq!(
                model
                    .scene
                    .block_scroll_ports()
                    .iter()
                    .find(|port| port.node == port_node)
                    .unwrap()
                    .scroll_offset_y,
                6.0
            );

            assert!(model.navigation.navigate(FixtureLocation {
                page: FixturePage::Details,
                fragment: None,
            }));
            let next_generation = model.navigation.generation();
            model.document_generation = Some(next_generation);
            let viewport = model.metrics.unwrap().logical_viewport();
            let output = render_html_with_images(
                html,
                viewport,
                &TestMeasurer,
                &fixture_image_resources().unwrap(),
            )
            .unwrap();
            model.install_render_output(
                output,
                viewport,
                next_generation,
                RenderInstallOptions::default(),
            );
            let next_port_node =
                element_with_id(&model.retained_document.as_ref().unwrap().1, "port")
                    .expect("the same markup has a new document node");
            assert_eq!(next_port_node, port_node);
            assert_eq!(
                model
                    .scene
                    .block_scroll_ports()
                    .iter()
                    .find(|port| port.node == next_port_node)
                    .unwrap()
                    .scroll_offset_y,
                0.0
            );
        }

        #[test]
        fn textarea_wheel_keeps_priority_inside_a_block_scrollport() {
            let html = "<div id='port' style='width:240px;height:100px;overflow-y:auto'><textarea id='scroll-target' style='width:220px;height:40px'>one\ntwo\nthree\nfour\nfive\nsix\nseven\neight</textarea><div style='height:300px'>tail</div></div>";
            let mut model = rendered_model_with_html(html, 300.0);
            let document = &model.retained_document.as_ref().unwrap().1;
            let port_node = element_with_id(document, "port").expect("the outer port exists");
            let target = element_with_id(document, "scroll-target")
                .expect("the textarea is inside the port");
            assert!(
                model
                    .scene
                    .block_scroll_ports()
                    .iter()
                    .any(|port| port.node == port_node)
            );
            let region = textarea_scroll_region(&model, target);
            let window_position = test_window_position_for_page_point(
                &model,
                Point::new(
                    region.content_rect.origin.x + region.content_rect.size.width * 0.5,
                    region.content_rect.origin.y + region.content_rect.size.height * 0.5,
                ),
            );
            model.hover_position = Some(window_position);

            let effects = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(0.0, 12.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();

            let Some(BrowserTaskEvent::TextareaScroll {
                target: actual_target,
                delta_visual_lines,
                maximum_top_visual_line,
            }) = effects.page_task
            else {
                panic!("textarea scrolling has priority over its block ancestor");
            };
            assert_eq!(actual_target, target);
            assert!(delta_visual_lines > 0.0);
            assert!(maximum_top_visual_line > 0);
            assert_eq!(model.scroll_offset, Point::default());
            assert_eq!(
                model
                    .scene
                    .block_scroll_ports()
                    .iter()
                    .find(|port| port.node == port_node)
                    .unwrap()
                    .scroll_offset_y,
                0.0
            );

            model.apply_accepted_textarea_scroll(BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines: maximum_top_visual_line as f32,
                maximum_top_visual_line,
            });
            let at_textarea_bottom = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(0.0, 12.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!at_textarea_bottom.redraw);
            assert_eq!(model.scroll_offset, Point::default());
            assert_eq!(
                model
                    .scene
                    .block_scroll_ports()
                    .iter()
                    .find(|port| port.node == port_node)
                    .unwrap()
                    .scroll_offset_y,
                0.0
            );
        }

        #[test]
        fn diagonal_wheel_over_textarea_preserves_horizontal_page_scroll() {
            let html = "<!doctype html><html><body><textarea id='scroll-target' style='width:220px;height:40px'>one\ntwo\nthree\nfour\nfive\nsix\nseven\neight</textarea><div style='width:1200px;height:20px'></div></body></html>";
            let mut model = rendered_model_with_html(html, 300.0);
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the textarea fixture is present");
            let region = textarea_scroll_region(&model, target);
            assert!(region.total_visual_line_count > region.visible_line_count);
            let viewport_width = model.metrics.unwrap().logical_viewport().width;
            assert!(model.content_width > model.content_page_viewport_width(viewport_width));
            let window_position = test_window_position_for_page_point(
                &model,
                Point::new(
                    region.content_rect.origin.x + region.content_rect.size.width * 0.5,
                    region.content_rect.origin.y + region.content_rect.size.height * 0.5,
                ),
            );
            model.hover_position = Some(window_position);

            let effects = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(35.0, 12.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(matches!(
                effects.page_task,
                Some(BrowserTaskEvent::TextareaScroll {
                    target: actual_target,
                    delta_visual_lines,
                    ..
                }) if actual_target == target && delta_visual_lines > 0.0
            ));
            assert_eq!(model.scroll_offset, Point::new(35.0, 0.0));
        }

        #[test]
        fn trackpad_scroll_over_focused_textarea_queues_internal_scroll() {
            let mut model = rendered_model_with_html(
                "<textarea id='scroll-target' style='width:220px;height:40px'>one\ntwo\nthree\nfour\nfive\nsix\nseven\neight</textarea>",
                800.0,
            );
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the textarea fixture is present");
            model
                .keyboard
                .set_focused_target(&model.scene, Some(target));
            model
                .apply_pending_interaction_restyle(&TestMeasurer)
                .unwrap();
            let page_position = {
                let region = model
                    .scene
                    .text_input_hit_fragment()
                    .filter(|fragment| fragment.node == target)
                    .expect("focused textarea exposes its scroll geometry");
                assert!(region.total_visual_line_count > region.visible_line_count);
                Point::new(
                    region.rect.origin.x + region.rect.size.width * 0.5,
                    region.rect.origin.y + region.rect.size.height * 0.5,
                )
            };
            let content_viewport = model.content_viewport(model.metrics.unwrap());
            let page_scale = content_viewport.page_scale;
            let window_position = Point::new(
                content_viewport.content_rect.origin.x
                    + (page_position.x - content_viewport.scroll_offset.x) * page_scale,
                content_viewport.content_rect.origin.y
                    + (page_position.y - content_viewport.scroll_offset.y) * page_scale,
            );
            model.hover_position = Some(window_position);
            let initial_page_scroll = model.scroll_offset;

            let effects = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(0.0, 12.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(matches!(
                effects.page_task,
                Some(BrowserTaskEvent::TextareaScroll {
                    target: actual_target,
                    delta_visual_lines,
                    maximum_top_visual_line,
                }) if actual_target == target
                    && delta_visual_lines > 0.0
                    && maximum_top_visual_line > 0
            ));
            assert_eq!(model.scroll_offset, initial_page_scroll);
        }

        #[test]
        fn trackpad_scroll_over_unfocused_textarea_preserves_focus_and_caret() {
            let scroll_value = "a".repeat(4_096);
            let html = format!(
                "<p><textarea id='focused' rows='2' cols='10'>focused\ntext</textarea></p><p><textarea id='scroll-target' style='width:200px;height:80px'>{scroll_value}</textarea></p>"
            );
            let mut model = rendered_model_with_html(&html, 800.0);
            let focused = element_with_id(&model.retained_document.as_ref().unwrap().1, "focused")
                .expect("the focused textarea fixture is present");
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the unfocused scroll target is present");
            model
                .keyboard
                .set_focused_target(&model.scene, Some(focused));
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_text_input_caret_offset(focused, 2)
                .unwrap();
            model
                .apply_pending_interaction_restyle(&TestMeasurer)
                .unwrap();

            let focused_region = model
                .scene
                .text_input_hit_fragment()
                .filter(|region| region.node == focused)
                .expect("focus metadata remains attached to the focused textarea");
            let caret_before = focused_region.caret_rect;
            let caret_offset_before = model
                .retained_document
                .as_ref()
                .unwrap()
                .1
                .text_input_caret_offset(focused);
            let target_rect = model
                .scene
                .hit_test_items()
                .iter()
                .find_map(|item| match *item {
                    HitTestItem::Box { node, rect, .. } if node == target => Some(rect),
                    _ => None,
                })
                .expect("the unfocused textarea has a scene box");
            let page_position = Point::new(
                target_rect.origin.x + 8.0,
                target_rect.origin.y + target_rect.size.height * 0.25,
            );
            let content_viewport = model.content_viewport(model.metrics.unwrap());
            let window_position = Point::new(
                content_viewport.content_rect.origin.x
                    + (page_position.x - content_viewport.scroll_offset.x)
                        * content_viewport.page_scale,
                content_viewport.content_rect.origin.y
                    + (page_position.y - content_viewport.scroll_offset.y)
                        * content_viewport.page_scale,
            );
            model.hover_position = Some(window_position);
            let initial_page_scroll = model.scroll_offset;

            let effects = model
                .event(
                    PlatformEvent::Scroll {
                        window: WindowId::new(1),
                        delta: Point::new(0.0, 12.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(matches!(
                effects.page_task,
                Some(BrowserTaskEvent::TextareaScroll {
                    target: actual_target,
                    delta_visual_lines,
                    maximum_top_visual_line,
                }) if actual_target == target
                    && delta_visual_lines > 0.0
                    && maximum_top_visual_line > 0
            ));
            let Some(BrowserTaskEvent::TextareaScroll {
                target: actual_target,
                maximum_top_visual_line,
                ..
            }) = effects.page_task
            else {
                panic!("the long unfocused textarea should accept its first wheel delta");
            };
            assert_eq!(actual_target, target);
            assert!(model.textarea_scroll_range_cache.is_some_and(
                |(cached_generation, cached_target, visual_line_count)| {
                    Some(cached_generation) == model.document_generation
                        && cached_target == target
                        && visual_line_count > maximum_top_visual_line as usize
                }
            ));
            assert!(matches!(
                model.textarea_scroll_task(window_position, 12.0, &TestMeasurer),
                Some(BrowserTaskEvent::TextareaScroll {
                    target: cached_target,
                    maximum_top_visual_line: cached_maximum,
                    ..
                }) if cached_target == target
                    && cached_maximum == maximum_top_visual_line
            ));
            assert_eq!(model.scroll_offset, initial_page_scroll);
            assert_eq!(model.focus_target(), Some(focused));
            assert_eq!(
                model
                    .retained_document
                    .as_ref()
                    .unwrap()
                    .1
                    .text_input_caret_offset(focused),
                caret_offset_before
            );
            assert_eq!(
                model
                    .scene
                    .text_input_hit_fragment()
                    .filter(|region| region.node == focused)
                    .and_then(|region| region.caret_rect),
                caret_before
            );
        }

        #[test]
        fn textarea_scroll_routing_tracks_fractional_offsets_and_boundaries() {
            let mut model = rendered_model_with_html(
                "<textarea id='scroll-target' style='width:220px;height:40px'>one\ntwo\nthree\nfour\nfive\nsix\nseven\neight</textarea>",
                800.0,
            );
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "scroll-target",
            )
            .expect("the textarea fixture is present");
            model
                .keyboard
                .set_focused_target(&model.scene, Some(target));
            model
                .apply_pending_interaction_restyle(&TestMeasurer)
                .unwrap();
            let mut worker_document = model.retained_document.as_ref().unwrap().1.clone();
            let (page_position, line_height, maximum_top_visual_line) = {
                let region = model
                    .scene
                    .text_input_hit_fragment()
                    .filter(|fragment| fragment.node == target)
                    .expect("focused textarea exposes its scroll geometry");
                let line_height = region
                    .lines
                    .as_deref()
                    .and_then(|lines| lines.first())
                    .map(|line| line.rect.size.height)
                    .expect("the textarea has a visible line");
                (
                    Point::new(
                        region.rect.origin.x + region.rect.size.width * 0.5,
                        region.rect.origin.y + region.rect.size.height * 0.5,
                    ),
                    line_height,
                    region
                        .total_visual_line_count
                        .saturating_sub(region.visible_line_count),
                )
            };
            assert!(maximum_top_visual_line > 0);
            let content_viewport = model.content_viewport(model.metrics.unwrap());
            let window_position = Point::new(
                content_viewport.content_rect.origin.x
                    + (page_position.x - content_viewport.scroll_offset.x)
                        * content_viewport.page_scale,
                content_viewport.content_rect.origin.y
                    + (page_position.y - content_viewport.scroll_offset.y)
                        * content_viewport.page_scale,
            );
            let delta_y = content_viewport.page_scale * line_height * 0.4;
            let BrowserTaskEvent::TextareaScroll {
                target: first_target,
                delta_visual_lines: first_delta,
                maximum_top_visual_line: first_maximum,
            } = model
                .textarea_scroll_task(window_position, delta_y, &TestMeasurer)
                .expect("the first fractional delta should target the textarea")
            else {
                panic!("the first fractional delta should create a textarea task");
            };
            assert_eq!(first_target, target);
            assert_eq!(first_maximum as usize, maximum_top_visual_line);
            worker_document
                .scroll_textarea_visual_lines_by(target, first_delta, first_maximum as usize)
                .expect("the worker document accepts the first delta");
            model.apply_accepted_textarea_scroll(BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines: first_delta,
                maximum_top_visual_line: first_maximum,
            });
            assert!(
                (worker_document
                    .textarea_scroll_top_visual_line_offset(target)
                    .unwrap()
                    - first_delta)
                    .abs()
                    < f32::EPSILON
            );
            assert_eq!(
                model.textarea_scroll_projection.get(&target).copied(),
                Some((model.document_generation.unwrap(), first_delta)),
                "accepted fractional tasks update the routing projection before a snapshot"
            );
            assert_eq!(
                model
                    .retained_document
                    .as_ref()
                    .unwrap()
                    .1
                    .textarea_scroll_top_visual_line_offset(target),
                Some(0.0),
                "the retained document remains the last published snapshot"
            );

            let BrowserTaskEvent::TextareaScroll {
                target: reverse_target,
                delta_visual_lines: reverse_delta,
                maximum_top_visual_line: reverse_maximum,
            } = model
                .textarea_scroll_task(window_position, -delta_y * 0.5, &TestMeasurer)
                .expect("the reverse fractional delta must still target the textarea")
            else {
                panic!("the reverse fractional delta should create a textarea task");
            };
            assert_eq!(reverse_target, target);
            assert_eq!(reverse_maximum as usize, maximum_top_visual_line);
            worker_document
                .scroll_textarea_visual_lines_by(target, reverse_delta, reverse_maximum as usize)
                .expect("the worker document accepts the reverse delta");
            model.apply_accepted_textarea_scroll(BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines: reverse_delta,
                maximum_top_visual_line: reverse_maximum,
            });
            let expected_offset = first_delta + reverse_delta;
            assert!(expected_offset > 0.0);
            assert!(
                (worker_document
                    .textarea_scroll_top_visual_line_offset(target)
                    .unwrap()
                    - expected_offset)
                    .abs()
                    < f32::EPSILON
            );

            let return_to_top = -expected_offset;
            worker_document
                .scroll_textarea_visual_lines_by(target, return_to_top, maximum_top_visual_line)
                .expect("the worker document accepts a return to the top");
            model.apply_accepted_textarea_scroll(BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines: return_to_top,
                maximum_top_visual_line: maximum_top_visual_line as u32,
            });
            assert!(
                model
                    .textarea_scroll_task(window_position, -delta_y, &TestMeasurer)
                    .is_none()
            );

            let to_bottom = maximum_top_visual_line as f32;
            worker_document
                .scroll_textarea_visual_lines_by(target, to_bottom, maximum_top_visual_line)
                .expect("the worker document accepts a scroll to the bottom");
            model.apply_accepted_textarea_scroll(BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines: to_bottom,
                maximum_top_visual_line: maximum_top_visual_line as u32,
            });
            assert!(
                model
                    .textarea_scroll_task(window_position, delta_y, &TestMeasurer)
                    .is_none()
            );
        }

        fn click_link(model: &mut DemoModel, href: &str, height: f32) {
            let link = model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target.as_ref() == href)
                .unwrap();
            let position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5 - model.scroll_offset.y,
            );
            let window_position = Point::new(position.x, position.y + CHROME_HEIGHT);
            let viewport = model.content_viewport(metrics(height));
            assert!(viewport.page_position(window_position).is_some());
            let window = WindowId::new(1);
            let previous_test_page_coordinates = model.test_page_coordinates;
            model.test_page_coordinates = true;
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model.test_page_coordinates = previous_test_page_coordinates;
        }

        fn linked_image_index(model: &DemoModel, href: &str) -> usize {
            model
                .scene
                .image_hit_regions()
                .iter()
                .position(|image| {
                    model
                        .scene
                        .link_hit_regions()
                        .iter()
                        .any(|region| region.target.as_ref() == href && region.rect == image.rect)
                })
                .unwrap()
        }

        #[test]
        fn fixture_resolver_allows_only_bounded_local_routes_and_fragments() {
            let base = FixtureLocation::index();
            assert_eq!(
                resolve_fixture_href(&base, "./details.html#destination"),
                Ok(FixtureLocation {
                    page: FixturePage::Details,
                    fragment: Some("destination".into()),
                })
            );
            assert_eq!(
                resolve_fixture_href(&base, "fixture://local/details.html"),
                Ok(FixtureLocation {
                    page: FixturePage::Details,
                    fragment: None,
                })
            );
            for href in [
                "javascript:alert(1)",
                "data:text/html,unsafe",
                "file:///etc/passwd",
                "https://example.test/",
                "//evil.test/page",
                "../secret.html",
                "fixture://elsewhere/index.html",
                "fixture://local/%2e%2e/secret",
                "details.html?query=1",
                "#bad%20fragment",
                "#two#parts",
            ] {
                assert!(resolve_fixture_href(&base, href).is_err(), "{href}");
            }
            assert_eq!(
                resolve_fixture_href(&base, "unknown.html"),
                Err(FixtureNavigationError::UnsupportedRoute)
            );
        }

        #[test]
        fn fixture_history_is_bounded_and_back_restores_the_previous_location() {
            let mut navigator = FixtureNavigator::new();
            for index in 0..32 {
                let page = if index % 2 == 0 {
                    FixturePage::Details
                } else {
                    FixturePage::Index
                };
                navigator.navigate(FixtureLocation {
                    page,
                    fragment: Some(format!("n{index}").into_boxed_str()),
                });
            }
            assert_eq!(navigator.history_len(), acro_browser::MAX_HISTORY_ENTRIES);
            let current = navigator.location().clone();
            assert!(navigator.back());
            assert_ne!(navigator.location(), &current);
            assert!(navigator.history_len() <= acro_browser::MAX_HISTORY_ENTRIES);
            assert!(navigator.forward());
            assert_eq!(navigator.location(), &current);
        }

        #[test]
        fn hover_styles_change_on_matching_elements_and_reset_on_pointer_leave() {
            let mut model = rendered_model(800.0);
            let paragraph = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    model
                        .scene
                        .text_source(region.source)
                        .is_some_and(|source| source.contains("Move over a link"))
                })
                .copied()
                .expect("hover instructions have a text region");
            let paragraph_position = Point::new(
                paragraph.rect.origin.x + paragraph.rect.size.width * 0.5,
                paragraph.rect.origin.y + paragraph.rect.size.height * 0.5,
            );
            let initial_scene = model.scene.generation();
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: paragraph_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.hover_target.is_some());
            assert_eq!(model.rendered_hover_target, model.hover_target);
            assert_eq!(model.pipeline_rebuild_count, 1);
            assert_eq!(model.scene.generation(), initial_scene);

            let link = model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target.as_ref() == "details.html#destination")
                .cloned()
                .expect("details link renders");
            let link_position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            let base_color = model.styles.as_ref().unwrap().get(link.target_node).color;
            let hovered = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: link_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(hovered.redraw);
            assert_eq!(model.hover_target, Some(link.target_node));
            assert_eq!(model.rendered_hover_target, Some(link.target_node));
            assert_eq!(
                model.styles.as_ref().unwrap().get(link.target_node).color,
                acro_style::Color::rgb(204, 0, 0)
            );
            assert_ne!(model.scene.generation(), initial_scene);
            assert_eq!(model.pipeline_rebuild_count, 2);

            let hovered_scene = model.scene.generation();
            let stationary = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position: link_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!stationary.redraw);
            assert_eq!(model.scene.generation(), hovered_scene);
            assert_eq!(model.pipeline_rebuild_count, 2);

            model
                .event(
                    PlatformEvent::PointerLeft {
                        window: WindowId::new(1),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.hover_target, None);
            assert_eq!(model.rendered_hover_target, None);
            assert_eq!(
                model.styles.as_ref().unwrap().get(link.target_node).color,
                base_color
            );
            assert_eq!(model.pipeline_rebuild_count, 3);
        }

        #[test]
        fn primary_press_applies_active_style_until_release() {
            let mut model = rendered_model(800.0);
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "script-status",
            )
            .unwrap();
            let base_background = model.styles.as_ref().unwrap().get(target).background;
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    model
                        .scene
                        .text_source(region.source)
                        .is_some_and(|source| source.contains("fixture has not run"))
                })
                .copied()
                .expect("active target has a text region");
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);

            let pressed = model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(pressed.redraw);
            assert_eq!(model.active_target, Some(target));
            assert_eq!(model.rendered_active_target, Some(target));
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                acro_style::Color::rgb(255, 224, 224)
            );

            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.active_target, None);
            assert_eq!(model.rendered_active_target, None);
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).background,
                base_background
            );
        }

        #[test]
        fn active_target_survives_pointer_motion_and_clears_on_exit_or_focus_loss() {
            let mut model = rendered_model(800.0);
            let target = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "script-status",
            )
            .unwrap();
            let region_position = |needle: &str, model: &DemoModel| {
                let region = model
                    .scene
                    .text_hit_regions()
                    .iter()
                    .find(|region| {
                        model
                            .scene
                            .text_source(region.source)
                            .is_some_and(|source| source.contains(needle))
                    })
                    .copied()
                    .unwrap();
                Point::new(
                    region.rect.origin.x + region.rect.size.width * 0.5,
                    region.rect.origin.y + region.rect.size.height * 0.5,
                )
            };
            let target_position = region_position("fixture has not run", &model);
            let other_position = region_position("Move over a link", &model);
            let window = WindowId::new(1);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: target_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.active_target, Some(target));

            model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: other_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.active_target, Some(target));
            assert_eq!(model.rendered_active_target, Some(target));

            model
                .event(PlatformEvent::PointerLeft { window }, &TestMeasurer)
                .unwrap();
            assert_eq!(model.active_target, None);
            assert_eq!(model.rendered_active_target, None);

            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: target_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.active_target, Some(target));
            model
                .event(
                    PlatformEvent::FocusChanged {
                        window,
                        focused: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.active_target, None);
            assert_eq!(model.rendered_active_target, None);

            model
                .event(
                    PlatformEvent::FocusChanged {
                        window,
                        focused: true,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: target_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.active_target, Some(target));
            model
                .event(
                    PlatformEvent::Resized {
                        window,
                        metrics: metrics(760.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.active_target, None);
            assert_eq!(model.rendered_active_target, None);
        }

        #[test]
        fn secondary_pointer_press_does_not_set_active_target() {
            let mut model = rendered_model(800.0);
            let region = model.scene.text_hit_regions()[0];
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);

            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Secondary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.active_target, None);
            assert_eq!(model.rendered_active_target, None);
            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Secondary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.active_target, None);
        }

        #[test]
        fn active_restyle_does_not_retarget_a_press_to_reflowed_text() {
            let html =
                INDEX_HTML.replace("</style>", "#run-script:active { display: none; }</style>");
            let mut model = rendered_model_with_html(&html, 800.0);
            let target =
                element_with_id(&model.retained_document.as_ref().unwrap().1, "run-script")
                    .unwrap();
            let link = model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target_node == target)
                .unwrap();
            let position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);

            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.active_target, Some(target));
            assert!(model.links.has_pending_gesture());
            assert!(
                model
                    .scene
                    .link_hit_regions()
                    .iter()
                    .all(|region| { region.target_node != target })
            );

            let released = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!released.input_outcome.unwrap().link_activated);
            assert_eq!(model.text.selection(), None);
        }

        #[test]
        fn active_restyle_preserves_text_caret_and_image_gesture() {
            let text_html = "<!doctype html><html><head><style>p:active { width: 80px; }</style></head><body><p id='target'>A long line of text whose hit regions change when the paragraph becomes narrow.</p></body></html>";
            let baseline_html =
                text_html.replace("p:active { width: 80px; }", "p:active { width: auto; }");
            let mut baseline_model = rendered_model_with_html(&baseline_html, 800.0);
            let mut text_model = rendered_model_with_html(text_html, 800.0);
            let text_region = text_model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| region.range.start == 54)
                .copied()
                .expect("second-line text is present in the wide layout");
            let text_position = Point::new(
                text_region.rect.origin.x + text_region.rect.size.width * 0.5,
                text_region.rect.origin.y + text_region.rect.size.height * 0.5,
            );
            baseline_model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: text_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            baseline_model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: text_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let baseline_caret = baseline_model.text.focused_position().unwrap();

            text_model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: text_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(text_model.text.has_pending_gesture());
            assert_ne!(
                text_model.scene.text_hit_regions().len(),
                1,
                "narrow active width reflows the paragraph",
            );
            let release = text_model
                .event(
                    PlatformEvent::PointerUp {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: text_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let click_target =
                element_with_id(&text_model.retained_document.as_ref().unwrap().1, "target")
                    .unwrap();
            let expected_client_position = match release.page_pointer_task {
                Some(BrowserTaskEvent::PointerUp {
                    target: pointer_target,
                    client_position,
                }) if pointer_target == click_target => client_position,
                task => panic!("expected a matching pointer-up task, got {task:?}"),
            };
            assert!(matches!(
                release.page_task,
                Some(BrowserTaskEvent::ClickWithPosition { target: actual_target, client_position, .. })
                    if actual_target == click_target && client_position == expected_client_position
            ));
            let active_caret = text_model.text.focused_position().unwrap();
            assert_eq!(
                (active_caret.node, active_caret.source, active_caret.offset),
                (
                    baseline_caret.node,
                    baseline_caret.source,
                    baseline_caret.offset,
                ),
                "active layout changes preserve the caret hit from pointer-down",
            );

            let image_html = "<!doctype html><html><head><style>img:active { width: 20px; }</style></head><body><img id='target' src='explicit.png' width='80' height='36' alt='specimen'></body></html>";
            let mut image_model = rendered_model_with_html(image_html, 800.0);
            let image_region = image_model.scene.image_hit_regions()[0];
            let image_position = Point::new(
                image_region.rect.origin.x + 1.0,
                image_region.rect.origin.y + 1.0,
            );
            image_model
                .event(
                    PlatformEvent::PointerDown {
                        window: WindowId::new(1),
                        button: PointerButton::Primary,
                        position: image_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(image_model.images.has_pending_gesture());
            assert_eq!(
                image_model.scene.image_hit_regions()[0].rect.size.width,
                20.0
            );
        }

        #[test]
        fn active_restyle_cancels_a_non_link_click_when_it_removes_the_target() {
            let html =
                INDEX_HTML.replace("</style>", "#selection:active { display: none; }</style>");
            let mut model = rendered_model_with_html(&html, 800.0);
            let target =
                element_with_id(&model.retained_document.as_ref().unwrap().1, "selection").unwrap();
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| model.element_ancestor(region.node) == Some(target))
                .copied()
                .expect("selection paragraph is initially hit-testable");
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(
                !model
                    .scene
                    .text_hit_regions()
                    .iter()
                    .any(|region| { model.element_ancestor(region.node) == Some(target) })
            );
            let release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(release.page_task, None);
        }

        #[test]
        fn focus_styles_follow_tab_shift_tab_and_window_focus_loss() {
            let mut model = rendered_model(800.0);
            let links = model.scene.link_hit_regions().to_vec();
            let first = links[0].target_node;
            let second = links[1].target_node;
            let base_background = model.styles.as_ref().unwrap().get(first).background;
            let focus_background = acro_style::Color::rgb(255, 255, 0);
            let window = WindowId::new(1);

            for (shift, expected_focus, expected_chrome_focus, unfocused) in [
                (false, None, Some(ChromeControl::Reload), None),
                (false, None, Some(ChromeControl::Address), None),
                (false, Some(first), None, None),
                (false, Some(second), None, Some(first)),
                (true, Some(first), None, Some(second)),
            ] {
                assert!(press_tab(&mut model, shift));
                assert_eq!(model.chrome_focus, expected_chrome_focus);
                assert_eq!(model.links.focused_link(), expected_focus);
                assert_eq!(model.rendered_focus_target, expected_focus);
                if let Some(focused) = expected_focus {
                    assert!(!model.scene.selection_rects().is_empty());
                    assert_eq!(
                        model.styles.as_ref().unwrap().get(focused).background,
                        focus_background
                    );
                } else {
                    assert!(model.scene.selection_rects().is_empty());
                    let expected_feedback = if expected_chrome_focus == Some(ChromeControl::Address)
                    {
                        4
                    } else {
                        3
                    };
                    assert_eq!(
                        model
                            .scene
                            .viewport_feedback_rects()
                            .iter()
                            .filter(|(rect, _)| rect.origin.y < CHROME_HEIGHT)
                            .count(),
                        expected_feedback
                    );
                }
                if let Some(unfocused) = unfocused {
                    assert_eq!(
                        model.styles.as_ref().unwrap().get(unfocused).background,
                        base_background
                    );
                }
            }

            let lost_focus = model
                .event(
                    PlatformEvent::FocusChanged {
                        window,
                        focused: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(lost_focus.redraw);
            assert_eq!(model.links.focused_link(), None);
            assert_eq!(model.rendered_focus_target, None);
            assert!(model.scene.selection_rects().is_empty());
            assert_eq!(
                model.styles.as_ref().unwrap().get(first).background,
                base_background
            );
        }

        #[test]
        fn refocus_restores_the_cursor_at_the_last_page_pointer_position() {
            let mut model = rendered_model(800.0);
            let window = WindowId::new(1);
            let link = &model.scene.link_hit_regions()[0];
            let position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );

            model
                .event(
                    PlatformEvent::PointerMoved { window, position },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.links.cursor_style(), acro_platform::CursorStyle::Link);

            model
                .event(
                    PlatformEvent::FocusChanged {
                        window,
                        focused: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(
                model.links.cursor_style(),
                acro_platform::CursorStyle::Default
            );

            model
                .event(
                    PlatformEvent::FocusChanged {
                        window,
                        focused: true,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.links.cursor_style(), acro_platform::CursorStyle::Link);
        }

        #[test]
        fn focused_fixture_controls_show_clipped_outlines_on_the_selection_overlay() {
            let mut button_model = rendered_model(800.0);
            let button = button_model.fixture_keyboard_button().unwrap();
            tab_to_keyboard_control(&mut button_model, button);
            let button_outline = button_model
                .focused_control_outline()
                .expect("the focused button has visible scene geometry");
            assert_eq!(button_model.scene.selection_rects(), button_outline);

            let mut checkbox_model = rendered_model(800.0);
            let checkbox = checkbox_model.fixture_keyboard_checkbox().unwrap();
            tab_to_keyboard_control(&mut checkbox_model, checkbox);
            let checkbox_outline = checkbox_model
                .focused_control_outline()
                .expect("the focused checkbox has visible scene geometry");
            assert_eq!(checkbox_model.scene.selection_rects(), checkbox_outline);

            let mut radio_model = rendered_model(800.0);
            let radio = radio_model
                .fixture_keyboard_radio("fixture-radio-one")
                .unwrap();
            tab_to_keyboard_control(&mut radio_model, radio);
            let radio_outline = radio_model
                .focused_control_outline()
                .expect("the focused radio has visible scene geometry");
            assert_eq!(radio_model.scene.selection_rects(), radio_outline);

            let mut input_model = rendered_model(800.0);
            let input = input_model.fixture_keyboard_text_input().unwrap();
            tab_to_keyboard_control(&mut input_model, input);
            let input_outline = input_model
                .focused_control_outline()
                .expect("the focused text input has visible scene geometry");
            assert_eq!(input_model.scene.selection_rects(), input_outline);

            input_model
                .event(
                    PlatformEvent::FocusChanged {
                        window: WindowId::new(1),
                        focused: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(input_model.scene.selection_rects().is_empty());
        }

        #[test]
        fn pointer_activated_same_page_link_receives_focus_styles() {
            let mut model = rendered_model(800.0);
            click_link(&mut model, "#picture", 800.0);

            let focused = model.links.focused_link().expect("clicked link is focused");
            assert_eq!(model.rendered_focus_target, Some(focused));
            assert_eq!(
                model.styles.as_ref().unwrap().get(focused).background,
                acro_style::Color::rgb(255, 255, 0)
            );
            assert_eq!(model.navigation.location().page, FixturePage::Index);
        }

        #[test]
        fn hover_style_rebuild_preserves_focused_link_outline() {
            let mut model = rendered_model(800.0);
            let window = WindowId::new(1);
            press_tab(&mut model, false);
            press_tab(&mut model, false);
            press_tab(&mut model, false);
            let focused = model.links.focused_link().expect("Tab focuses a link");
            assert!(!model.scene.selection_rects().is_empty());

            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    model
                        .scene
                        .text_source(region.source)
                        .is_some_and(|source| source.contains("fixture has not run"))
                })
                .copied()
                .expect("script status has a text hit region");
            let position = Point::new(
                region.rect.origin.x + region.rect.size.width * 0.5,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let outcome = model
                .event(
                    PlatformEvent::PointerMoved { window, position },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(outcome.redraw);
            assert_eq!(model.links.focused_link(), Some(focused));
            assert!(!model.scene.selection_rects().is_empty());
            assert_eq!(
                model.styles.as_ref().unwrap().get(region.node).color,
                acro_style::Color::rgb(0, 0, 255)
            );
        }

        #[test]
        fn focus_style_that_hides_its_link_is_recomputed_after_focus_clears() {
            let mut model = rendered_model(800.0);
            let generation = model
                .document_generation
                .expect("rendered model has a page");
            let viewport = model
                .metrics
                .expect("rendered model has window metrics")
                .logical_viewport();
            let document = acro_html::parse(
                "<style>#target:focus { display: none; }</style><a id='target' href='#target'>Hide focused link</a>",
            )
            .unwrap();
            let images = fixture_image_resources().unwrap();
            let output = render_document_with_linked_stylesheets_and_images(
                document,
                &[],
                viewport,
                &TestMeasurer,
                &images,
            )
            .unwrap();
            model.install_render_output(
                output,
                viewport,
                generation,
                RenderInstallOptions::default(),
            );
            let target = model.scene.link_hit_regions()[0].target_node;
            assert!(model.links.focus_next_link(&model.scene, false));

            assert!(
                model
                    .apply_pending_interaction_restyle(&TestMeasurer)
                    .unwrap()
            );

            assert_eq!(model.links.focused_link(), None);
            assert_eq!(model.rendered_focus_target, None);
            assert_eq!(
                model.styles.as_ref().unwrap().get(target).display,
                acro_style::Display::Inline
            );
            assert!(
                model
                    .scene
                    .link_hit_regions()
                    .iter()
                    .any(|region| region.target_node == target)
            );
        }

        #[test]
        fn hover_restyle_preserves_text_selection_and_link_focus() {
            let mut model = rendered_model(800.0);
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    model
                        .scene
                        .text_source(region.source)
                        .is_some_and(|source| source.contains("Drag across this sentence"))
                })
                .copied()
                .expect("selection sentence has a text region");
            let y = region.rect.origin.y + region.rect.size.height * 0.5;
            let start = Point::new(region.rect.origin.x + 1.0, y);
            let end = Point::new(region.rect.origin.x + region.rect.size.width - 1.0, y);
            let window = WindowId::new(1);
            for event in [
                PlatformEvent::PointerDown {
                    window,
                    button: PointerButton::Primary,
                    position: start,
                    shift: false,
                    alt: false,
                },
                PlatformEvent::PointerMoved {
                    window,
                    position: end,
                },
                PlatformEvent::PointerUp {
                    window,
                    button: PointerButton::Primary,
                    position: end,
                },
            ] {
                model.event(event, &TestMeasurer).unwrap();
            }
            let selected_text = model
                .text
                .copy_selection(&model.scene)
                .expect("drag selected text");
            let focused = model.scene.link_hit_regions()[0].target_node;
            assert!(model.links.focus_next_link(&model.scene, false));
            assert_eq!(model.links.focused_link(), Some(focused));

            let link = model.scene.link_hit_regions()[0].clone();
            let position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerMoved { window, position },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(model.links.focused_link(), Some(focused));
            assert_eq!(
                model.text.copy_selection(&model.scene).as_deref(),
                Some(selected_text.as_str())
            );
            assert!(!model.text.selection_rects().is_empty());
            assert!(!model.scene.selection_rects().is_empty());
        }

        #[test]
        fn hover_display_none_preserves_selection_when_text_sources_are_renumbered() {
            let mut model = rendered_model(800.0);
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    model
                        .scene
                        .text_source(region.source)
                        .is_some_and(|source| source.contains("Drag across this sentence"))
                })
                .copied()
                .expect("selection sentence has a text region");
            let y = region.rect.origin.y + region.rect.size.height * 0.5;
            let start = Point::new(region.rect.origin.x + 1.0, y);
            let end = Point::new(region.rect.origin.x + region.rect.size.width - 1.0, y);
            let window = WindowId::new(1);
            for event in [
                PlatformEvent::PointerDown {
                    window,
                    button: PointerButton::Primary,
                    position: start,
                    shift: false,
                    alt: false,
                },
                PlatformEvent::PointerMoved {
                    window,
                    position: end,
                },
                PlatformEvent::PointerUp {
                    window,
                    button: PointerButton::Primary,
                    position: end,
                },
            ] {
                model.event(event, &TestMeasurer).unwrap();
            }
            let selected_text = model
                .text
                .copy_selection(&model.scene)
                .expect("drag selected text");
            let old_source = model.text.selection().unwrap().anchor.source;

            let hidden_link = model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| {
                    model
                        .retained_document
                        .as_ref()
                        .is_some_and(|(_, document)| {
                            element_with_id(document, "hide-before-selection")
                                == Some(region.target_node)
                        })
                })
                .expect("hover target before the selection renders as a link")
                .clone();
            let position = Point::new(
                hidden_link.rect.origin.x + hidden_link.rect.size.width * 0.5,
                hidden_link.rect.origin.y + hidden_link.rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerMoved { window, position },
                    &TestMeasurer,
                )
                .unwrap();

            let selection = model.text.selection().expect("selection is retained");
            assert_ne!(selection.anchor.source, old_source);
            assert_eq!(
                model.text.copy_selection(&model.scene).as_deref(),
                Some(selected_text.as_str())
            );
            assert!(!model.text.selection_rects().is_empty());
            assert!(!model.scene.selection_rects().is_empty());
        }

        #[test]
        fn scroll_and_fragment_changes_refresh_link_hover_under_stationary_pointer() {
            let viewport_height = 600.0;
            let mut model = rendered_model(viewport_height);
            let stable_link_node =
                element_with_id(&model.retained_document.as_ref().unwrap().1, "stable-hover")
                    .unwrap();
            let link = model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target_node == stable_link_node)
                .unwrap()
                .clone();
            let position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            let assert_hover_matches_scene = |model: &DemoModel| {
                let (expected_link, cursor) = model
                    .scene
                    .hit_test_link_and_cursor(position, model.scroll_offset);
                assert_eq!(
                    model.links.hovered_link(),
                    expected_link.map(|region| region.target_node)
                );
                assert_eq!(
                    model.links.hovered_link_outline(&model.scene).is_some(),
                    expected_link.is_some()
                );
                let expected_cursor = match cursor {
                    acro_foundation::Cursor::Pointer => super::CursorStyle::Link,
                    acro_foundation::Cursor::None => super::CursorStyle::None,
                    acro_foundation::Cursor::Auto | acro_foundation::Cursor::Default => {
                        super::CursorStyle::Default
                    }
                    acro_foundation::Cursor::ContextMenu => super::CursorStyle::ContextMenu,
                    acro_foundation::Cursor::Help => super::CursorStyle::Help,
                    acro_foundation::Cursor::Progress => super::CursorStyle::Progress,
                    acro_foundation::Cursor::Wait => super::CursorStyle::Wait,
                    acro_foundation::Cursor::Cell => super::CursorStyle::Cell,
                    acro_foundation::Cursor::Crosshair => super::CursorStyle::Crosshair,
                    acro_foundation::Cursor::Text => super::CursorStyle::Text,
                    acro_foundation::Cursor::VerticalText => super::CursorStyle::VerticalText,
                    acro_foundation::Cursor::Alias => super::CursorStyle::Alias,
                    acro_foundation::Cursor::Copy => super::CursorStyle::Copy,
                    acro_foundation::Cursor::Move => super::CursorStyle::Move,
                    acro_foundation::Cursor::NoDrop => super::CursorStyle::NoDrop,
                    acro_foundation::Cursor::NotAllowed => super::CursorStyle::NotAllowed,
                    acro_foundation::Cursor::Grab => super::CursorStyle::Grab,
                    acro_foundation::Cursor::Grabbing => super::CursorStyle::Grabbing,
                    acro_foundation::Cursor::EResize => super::CursorStyle::EResize,
                    acro_foundation::Cursor::NResize => super::CursorStyle::NResize,
                    acro_foundation::Cursor::NeResize => super::CursorStyle::NeResize,
                    acro_foundation::Cursor::NwResize => super::CursorStyle::NwResize,
                    acro_foundation::Cursor::SResize => super::CursorStyle::SResize,
                    acro_foundation::Cursor::SeResize => super::CursorStyle::SeResize,
                    acro_foundation::Cursor::SwResize => super::CursorStyle::SwResize,
                    acro_foundation::Cursor::WResize => super::CursorStyle::WResize,
                    acro_foundation::Cursor::EwResize => super::CursorStyle::EwResize,
                    acro_foundation::Cursor::NsResize => super::CursorStyle::NsResize,
                    acro_foundation::Cursor::NeswResize => super::CursorStyle::NeswResize,
                    acro_foundation::Cursor::NwseResize => super::CursorStyle::NwseResize,
                    acro_foundation::Cursor::ColResize => super::CursorStyle::ColResize,
                    acro_foundation::Cursor::RowResize => super::CursorStyle::RowResize,
                    acro_foundation::Cursor::AllScroll => super::CursorStyle::AllScroll,
                    acro_foundation::Cursor::ZoomIn => super::CursorStyle::ZoomIn,
                    acro_foundation::Cursor::ZoomOut => super::CursorStyle::ZoomOut,
                };
                assert_eq!(model.links.cursor_style(), expected_cursor);
            };
            let window = WindowId::new(1);
            model
                .event(
                    PlatformEvent::PointerMoved { window, position },
                    &TestMeasurer,
                )
                .unwrap();
            assert_hover_matches_scene(&model);
            assert_eq!(model.pipeline_rebuild_count, 1);

            let scroll_distance = (1..=(model.content_height - (viewport_height - CHROME_HEIGHT))
                .ceil() as usize)
                .find(|distance| {
                    model
                        .scene
                        .hit_test_link_region(position, Point::new(0.0, *distance as f32))
                        .is_none()
                })
                .expect("scrolling can move a non-link under the pointer");
            model
                .event(
                    PlatformEvent::Scroll {
                        window,
                        delta: Point::new(0.0, scroll_distance as f32),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_hover_matches_scene(&model);
            assert_eq!(model.links.hovered_link(), None);
            assert_eq!(model.pipeline_rebuild_count, 1);

            model
                .scroll_by(Point::new(0.0, -model.scroll_offset.y), &TestMeasurer)
                .unwrap();
            assert_hover_matches_scene(&model);
            assert_eq!(model.pipeline_rebuild_count, 1);
            assert!(model.navigation.navigate(FixtureLocation {
                page: FixturePage::Index,
                fragment: Some("script-action".into()),
            }));
            model.apply_fragment_location(&TestMeasurer).unwrap();
            assert_hover_matches_scene(&model);
            assert_eq!(model.pipeline_rebuild_count, 2);
        }

        #[test]
        fn fragment_targets_style_initial_navigation_and_missing_fragments() {
            let mut model = rendered_model_at(
                FixtureLocation {
                    page: FixturePage::Index,
                    fragment: Some("script-action".into()),
                },
                800.0,
            );
            let target_background = acro_style::Color::rgb(232, 240, 255);
            let target_id = element_with_id(
                &model.retained_document.as_ref().unwrap().1,
                "script-action",
            )
            .unwrap();
            assert_eq!(model.rendered_target_target, Some(target_id));
            assert_eq!(
                model.styles.as_ref().unwrap().get(target_id).background,
                target_background
            );
            let generation = model.document_generation;
            let initial_rebuilds = model.pipeline_rebuild_count;

            assert!(model.navigation.navigate(FixtureLocation {
                page: FixturePage::Index,
                fragment: Some("picture".into()),
            }));
            model.apply_fragment_location(&TestMeasurer).unwrap();
            let document = &model.retained_document.as_ref().unwrap().1;
            let picture = element_with_id(document, "picture").unwrap();
            let script_action = element_with_id(document, "script-action").unwrap();
            assert_eq!(model.rendered_target_target, Some(picture));
            assert_eq!(
                model.styles.as_ref().unwrap().get(picture).background,
                target_background
            );
            assert_ne!(
                model.styles.as_ref().unwrap().get(script_action).background,
                target_background
            );
            assert_eq!(model.document_generation, generation);
            assert_eq!(model.pipeline_rebuild_count, initial_rebuilds + 1);

            for fragment in [Some("SCRIPT-ACTION"), Some("missing-fragment")] {
                assert!(model.navigation.navigate(FixtureLocation {
                    page: FixturePage::Index,
                    fragment: fragment.map(Into::into),
                }));
                model.apply_fragment_location(&TestMeasurer).unwrap();
                let document = &model.retained_document.as_ref().unwrap().1;
                let script_action = element_with_id(document, "script-action").unwrap();
                let picture = element_with_id(document, "picture").unwrap();
                assert_eq!(model.rendered_target_target, None);
                assert_ne!(
                    model.styles.as_ref().unwrap().get(script_action).background,
                    target_background
                );
                assert_ne!(
                    model.styles.as_ref().unwrap().get(picture).background,
                    target_background
                );
                assert_eq!(model.document_generation, generation);
            }

            assert!(model.navigation.navigate(FixtureLocation {
                page: FixturePage::Index,
                fragment: None,
            }));
            model.apply_fragment_location(&TestMeasurer).unwrap();
            assert_eq!(model.rendered_target_target, None);
            assert_eq!(model.document_generation, generation);
        }

        #[test]
        fn hover_restyle_waits_until_pointer_gesture_finishes() {
            let mut model = rendered_model(800.0);
            let text = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    model
                        .scene
                        .text_source(region.source)
                        .is_some_and(|source| source.contains("Drag across this sentence"))
                })
                .copied()
                .expect("selection sentence has a text region");
            let link = model.scene.link_hit_regions()[0].clone();
            let start = Point::new(
                text.rect.origin.x + 1.0,
                text.rect.origin.y + text.rect.size.height * 0.5,
            );
            let end = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: start,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let scene_generation = model.scene.generation();
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.has_pending_interaction_gesture());
            assert_eq!(model.hover_target, Some(link.target_node));
            assert_ne!(model.rendered_hover_target, model.hover_target);
            assert_eq!(model.scene.generation(), scene_generation);
            assert_eq!(model.pipeline_rebuild_count, 1);

            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!model.has_pending_interaction_gesture());
            assert_eq!(model.rendered_hover_target, model.hover_target);
            assert_eq!(model.pipeline_rebuild_count, 2);
            assert_eq!(model.navigation.location().page, FixturePage::Index);
        }

        #[test]
        fn event_replay_keeps_the_scene_and_exercises_fixture_history_controls() {
            let mut model = rendered_model(260.0);
            let window = WindowId::new(1);
            let initial_generation = model.scene.generation();
            assert_eq!(model.pipeline_rebuild_count, 1);
            let first_link = model.scene.link_hit_regions()[0].clone();
            let position = Point::new(
                first_link.rect.origin.x + 1.0,
                first_link.rect.origin.y + 1.0,
            );
            let hover = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(hover.redraw);
            assert_eq!(model.links.hovered_link(), Some(first_link.target_node));
            assert_eq!(model.pipeline_rebuild_count, 2);
            assert_ne!(model.scene.generation(), initial_generation);
            let hovered_generation = model.scene.generation();
            let overlay_capacity = model.scene.resource_stats().selection_rect_capacity;
            let stationary_hover = model
                .event(
                    PlatformEvent::PointerMoved {
                        window: WindowId::new(1),
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!stationary_hover.redraw);
            assert_eq!(model.pipeline_rebuild_count, 2);
            assert_eq!(model.scene.generation(), hovered_generation);
            assert_eq!(
                model.scene.resource_stats().selection_rect_capacity,
                overlay_capacity
            );

            click_link(&mut model, "details.html#destination", 260.0);
            assert_eq!(model.navigation.location().page, FixturePage::Details);
            assert_eq!(
                model.navigation.location().fragment.as_deref(),
                Some("destination")
            );
            assert_eq!(model.pipeline_rebuild_count, 3);
            assert!(model.scroll_offset.y > 0.0);

            let back = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Back,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(back.redraw);
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert_eq!(model.pipeline_rebuild_count, 4);

            let forward = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Forward,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(forward.redraw);
            assert_eq!(model.navigation.location().page, FixturePage::Details);
            assert_eq!(model.pipeline_rebuild_count, 5);

            let reload = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Reload,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(reload.redraw);
            assert_eq!(model.pipeline_rebuild_count, 6);

            let back = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Back,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(back.redraw);
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert_eq!(model.pipeline_rebuild_count, 7);

            let before_fragment = model.pipeline_rebuild_count;
            click_link(&mut model, "#picture", 260.0);
            assert!(model.pipeline_rebuild_count > before_fragment);
            assert!(model.scroll_offset.y > 0.0);
        }

        #[test]
        fn keyboard_focus_enter_and_back_use_the_same_fixture_navigation_boundary() {
            let mut model = rendered_model(260.0);
            let window = WindowId::new(1);
            press_tab(&mut model, false);
            press_tab(&mut model, false);
            press_tab(&mut model, false);
            assert!(model.links.focused_link_outline(&model.scene).is_some());
            assert_eq!(model.pipeline_rebuild_count, 2);
            let enter = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Enter,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!enter.redraw);
            assert_eq!(enter.page_task, None);
            let request = enter
                .pending_link_default
                .expect("Enter retains its link default until worker approval");
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert_eq!(model.pipeline_rebuild_count, 2);
            assert!(model.navigate_request(request, &TestMeasurer).unwrap());
            assert_eq!(model.navigation.location().page, FixturePage::Details);
            assert_eq!(model.pipeline_rebuild_count, 3);

            let back = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Back,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(back.redraw);
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert_eq!(model.pipeline_rebuild_count, 4);
        }

        #[test]
        fn scene_generation_cancels_stale_navigation_requests() {
            let mut model = rendered_model(260.0);
            let link = &model.scene.link_hit_regions()[0];
            let stale = NavigationRequest {
                href: Arc::from("details.html#destination"),
                source_node: link.target_node,
                scene_generation: model.scene.generation(),
            };
            model
                .event(
                    PlatformEvent::Resized {
                        window: WindowId::new(1),
                        metrics: SurfaceMetrics {
                            logical_size: Size::new(421.0, 260.0),
                            scale_factor: 1.0,
                        },
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!model.navigate_request(stale, &TestMeasurer).unwrap());
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert_eq!(model.pipeline_rebuild_count, 2);
        }

        #[test]
        fn dragging_an_image_requests_a_redraw_even_without_text_selection() {
            let mut model = rendered_model(800.0);
            let image = model.scene.image_hit_regions()[0];
            let start = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image.rect.origin.y + image.rect.size.height * 0.5,
            );
            let end = Point::new(start.x + 8.0, start.y);
            let window = WindowId::new(1);
            assert!(model.text.selection().is_none());
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: start,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            let effects = model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(
                effects.redraw,
                "new image selection must schedule its outline"
            );
            assert_eq!(model.images.selection().unwrap().node, image.node);
            assert_eq!(model.scene.selection_rects().len(), 4);
            assert_eq!(model.pipeline_rebuild_count, 1);
        }

        #[test]
        fn image_selection_copy_returns_alt_text_without_rebuilding_the_page() {
            let mut model = rendered_model(800.0);
            let image = model.scene.image_hit_regions()[0];
            let position = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image.rect.origin.y + image.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let link = model.scene.link_hit_regions()[0].clone();
            let hover_position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: hover_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.images.selection().unwrap().node, image.node);
            assert_eq!(model.scene.selection_rects().len(), 4);
            let copied = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Copy,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(copied.clipboard_text.as_deref(), Some("specimen"));
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert_eq!(model.pipeline_rebuild_count, 2);
        }

        #[test]
        fn focused_text_input_copy_prefers_its_selection_over_page_text() {
            let mut model = rendered_model(800.0);
            select_fixture_page_text(&mut model);
            let target = focus_fixture_keyboard_text_input(&mut model);
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_text_input_selection_offsets(target, 0, "Acrolium".len())
                .unwrap();
            let rebuild_count = model.pipeline_rebuild_count;

            let copied = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Copy,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(copied.clipboard_text.as_deref(), Some("Acrolium"));
            assert!(model.text.selection().is_some());
            assert_eq!(model.pipeline_rebuild_count, rebuild_count);
        }

        #[test]
        fn focused_text_input_copy_prefers_its_selection_over_image_alt_text() {
            let mut model = rendered_model(800.0);
            let image = model.scene.image_hit_regions()[0];
            let position = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image.rect.origin.y + image.rect.size.height * 0.5,
            );
            let window = WindowId::new(1);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let target = focus_fixture_keyboard_text_input(&mut model);
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_text_input_selection_offsets(target, 0, "Acrolium".len())
                .unwrap();
            let rebuild_count = model.pipeline_rebuild_count;

            let copied = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Copy,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(copied.clipboard_text.as_deref(), Some("Acrolium"));
            assert!(model.images.selection().is_some());
            assert_eq!(model.pipeline_rebuild_count, rebuild_count);
        }

        #[test]
        fn focused_text_input_copy_orders_reverse_selection_endpoints() {
            let mut model = rendered_model(800.0);
            let target = focus_fixture_keyboard_text_input(&mut model);
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_text_input_selection_offsets(target, "Acrolium".len(), 0)
                .unwrap();
            let rebuild_count = model.pipeline_rebuild_count;

            let copied = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Copy,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(copied.clipboard_text.as_deref(), Some("Acrolium"));
            assert_eq!(model.pipeline_rebuild_count, rebuild_count);
        }

        #[test]
        fn focused_text_input_without_selection_preserves_page_text_copy() {
            let mut model = rendered_model(800.0);
            let page_selection = select_fixture_page_text(&mut model);
            let target = focus_fixture_keyboard_text_input(&mut model);
            assert_eq!(
                model
                    .retained_document
                    .as_ref()
                    .unwrap()
                    .1
                    .text_input_selection_range(target),
                None
            );
            let rebuild_count = model.pipeline_rebuild_count;

            let copied = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Copy,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(
                copied.clipboard_text.as_deref(),
                Some(page_selection.as_str())
            );
            assert_eq!(model.pipeline_rebuild_count, rebuild_count);
        }

        #[test]
        fn stale_focused_input_selection_falls_back_to_page_text_copy() {
            let mut model = rendered_model(800.0);
            let page_selection = select_fixture_page_text(&mut model);
            let target = focus_fixture_keyboard_text_input(&mut model);
            model
                .retained_document
                .as_mut()
                .unwrap()
                .1
                .set_text_input_selection_offsets(target, 0, "Acrolium".len())
                .unwrap();
            model.document_generation = None;
            let rebuild_count = model.pipeline_rebuild_count;

            let copied = model
                .event(
                    PlatformEvent::KeyDown {
                        window: WindowId::new(1),
                        key: KeyboardKey::Copy,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(
                copied.clipboard_text.as_deref(),
                Some(page_selection.as_str())
            );
            assert_eq!(model.pipeline_rebuild_count, rebuild_count);
        }

        #[test]
        fn linked_image_click_uses_fixture_route_and_drag_remains_selection() {
            let mut model = rendered_model(260.0);
            let window = WindowId::new(1);
            click_link(&mut model, "#picture", 260.0);
            assert!(model.scroll_offset.y > 0.0);
            assert_eq!(model.pipeline_rebuild_count, 3);

            let image = model.scene.image_hit_regions()
                [linked_image_index(&model, "details.html#destination")];
            let click = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image.rect.origin.y + image.rect.size.height * 0.5 - model.scroll_offset.y,
            );
            for event in [
                PlatformEvent::PointerDown {
                    window,
                    button: PointerButton::Primary,
                    position: click,
                    shift: false,
                    alt: false,
                },
                PlatformEvent::PointerUp {
                    window,
                    button: PointerButton::Primary,
                    position: click,
                },
            ] {
                model.event(event, &TestMeasurer).unwrap();
            }
            assert_eq!(model.navigation.location().page, FixturePage::Details);
            assert_eq!(
                model.navigation.location().fragment.as_deref(),
                Some("destination")
            );
            assert_eq!(model.images.selection(), None);
            assert_eq!(model.pipeline_rebuild_count, 5);

            let back = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Back,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(back.redraw);
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert_eq!(
                model.navigation.location().fragment.as_deref(),
                Some("picture")
            );
            assert!(model.scroll_offset.y > 0.0);
            assert_eq!(model.pipeline_rebuild_count, 6);

            let image = model.scene.image_hit_regions()
                [linked_image_index(&model, "details.html#destination")];
            let start = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image.rect.origin.y + image.rect.size.height * 0.5 - model.scroll_offset.y,
            );
            let end = Point::new(start.x + 8.0, start.y + 6.0);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: start,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let moved = model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(
                !moved.redraw,
                "the identical link outline is already visible"
            );
            let overlay_revision = model.scene.selection_overlay_revision();
            assert_eq!(model.images.selection().unwrap().node, image.node);
            assert_eq!(model.scene.selection_rects().len(), 4);
            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let copied = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Copy,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(copied.clipboard_text.as_deref(), Some("linked specimen"));
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert_eq!(model.scene.selection_overlay_revision(), overlay_revision);
            assert_eq!(model.pipeline_rebuild_count, 7);
        }

        #[test]
        fn text_drag_selection_copies_normalized_source_text_without_rebuilding() {
            let mut model = rendered_model(800.0);
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    region.rect.size.width > 40.0
                        && model
                            .scene
                            .link_hit_regions()
                            .iter()
                            .all(|link| !link.rect.contains(region.rect.origin))
                })
                .unwrap();
            let start = Point::new(
                region.rect.origin.x + 2.0,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let end = Point::new(region.rect.origin.x + region.rect.size.width - 2.0, start.y);
            let window = WindowId::new(1);
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: start,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let copied = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Copy,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(copied.clipboard_text.is_some());
            assert_eq!(model.pipeline_rebuild_count, 1);
        }

        #[test]
        fn image_drag_keeps_hover_state_and_updates_the_overlay_once() {
            let mut model = rendered_model(800.0);
            let image = model.scene.image_hit_regions()[0];
            let link = model.scene.link_hit_regions()[0].clone();
            let start = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image.rect.origin.y + image.rect.size.height * 0.5,
            );
            let end = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            let generation = model.scene.generation();
            let overlay_revision = model.scene.selection_overlay_revision();
            let window = WindowId::new(1);

            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: start,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let moved = model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(moved.redraw);
            assert_eq!(model.links.hovered_link(), Some(link.target_node));
            assert_eq!(model.images.selection().unwrap().node, image.node);
            assert_eq!(model.scene.selection_rects().len(), 4);
            assert_eq!(
                model.scene.selection_overlay_revision(),
                overlay_revision + 1
            );
            assert_eq!(model.scene.generation(), generation);
            assert_eq!(model.pipeline_rebuild_count, 1);

            let stationary = model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!stationary.redraw);
            assert_eq!(
                model.scene.selection_overlay_revision(),
                overlay_revision + 1
            );
            assert_eq!(model.pipeline_rebuild_count, 1);
        }

        #[test]
        fn scroll_and_back_clear_stale_hover_overlays_without_extra_layout_work() {
            let mut model = rendered_model(260.0);
            let window = WindowId::new(1);
            let link = model.scene.link_hit_regions()[0].clone();
            let position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerMoved { window, position },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.links.hovered_link(), Some(link.target_node));
            assert_eq!(model.scene.selection_rects().len(), 4);
            let hover_revision = model.scene.selection_overlay_revision();
            let generation = model.scene.generation();

            let scrolled = model
                .event(
                    PlatformEvent::Scroll {
                        window,
                        delta: Point::new(0.0, 10_000.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(scrolled.redraw);
            assert_eq!(model.links.hovered_link(), None);
            assert!(model.scene.selection_rects().is_empty());
            assert_eq!(model.scene.selection_overlay_revision(), hover_revision + 1);
            assert_ne!(model.scene.generation(), generation);
            assert_eq!(model.pipeline_rebuild_count, 3);

            model
                .event(
                    PlatformEvent::Scroll {
                        window,
                        delta: Point::new(0.0, -10_000.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            click_link(&mut model, "details.html#destination", 260.0);
            model
                .event(
                    PlatformEvent::Resized {
                        window,
                        metrics: metrics(800.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::Scroll {
                        window,
                        delta: Point::new(0.0, -10_000.0),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let back_link = model
                .scene
                .link_hit_regions()
                .iter()
                .find(|region| region.target.as_ref() == "index.html#top")
                .unwrap()
                .clone();
            let back_position = Point::new(
                back_link.rect.origin.x + back_link.rect.size.width * 0.5,
                back_link.rect.origin.y + back_link.rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: back_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert_eq!(model.links.hovered_link(), Some(back_link.target_node));
            assert_eq!(model.scene.selection_rects().len(), 4);
            let back_overlay_revision = model.scene.selection_overlay_revision();
            let details_generation = model.scene.generation();

            let back = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Back,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert!(back.redraw);
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert_ne!(model.scene.generation(), details_generation);
            assert!(model.scene.selection_rects().is_empty());
            assert_eq!(
                model.scene.selection_overlay_revision(),
                back_overlay_revision + 1
            );
            assert_eq!(model.links.hovered_link(), None);
            assert!(model.pipeline_rebuild_count > 4);
        }

        #[test]
        fn pointer_gestures_are_cancelled_when_resize_replaces_the_scene() {
            let mut model = rendered_model(800.0);
            let window = WindowId::new(1);
            let link = model.scene.link_hit_regions()[0].clone();
            let link_position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: link_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::Resized {
                        window,
                        metrics: SurfaceMetrics {
                            logical_size: Size::new(421.0, 800.0),
                            scale_factor: 1.0,
                        },
                    },
                    &TestMeasurer,
                )
                .unwrap();
            let stale_release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: link_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(stale_release.redraw);
            assert_eq!(stale_release.page_task, None);
            assert_eq!(model.navigation.location().page, FixturePage::Index);
            assert_eq!(model.pipeline_rebuild_count, 4);

            let image = model.scene.image_hit_regions()[0];
            let image_position = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image.rect.origin.y + image.rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: image_position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.images.has_pending_gesture());
            model
                .event(
                    PlatformEvent::Resized {
                        window,
                        metrics: SurfaceMetrics {
                            logical_size: Size::new(421.0, 800.0),
                            scale_factor: 2.0,
                        },
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!model.images.has_pending_gesture());
            let stale_image_release = model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: image_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!stale_image_release.redraw);
            assert_eq!(model.images.selection(), None);
            assert!(model.scene.selection_rects().is_empty());
            assert_eq!(model.pipeline_rebuild_count, 6);
        }

        #[test]
        fn pointer_leave_and_focus_loss_cancel_input_without_stale_selection() {
            let mut model = rendered_model(800.0);
            let window = WindowId::new(1);
            let image = model.scene.image_hit_regions()[0];
            let start = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image.rect.origin.y + image.rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: start,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(PlatformEvent::PointerLeft { window }, &TestMeasurer)
                .unwrap();
            let moved_after_leave = model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: Point::new(start.x + 8.0, start.y),
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!model.images.has_pending_gesture());
            assert_eq!(model.images.selection(), None);
            assert!(!moved_after_leave.redraw);

            let image = model.scene.image_hit_regions()[0];
            let position = Point::new(
                image.rect.origin.x + image.rect.size.width * 0.5,
                image.rect.origin.y + image.rect.size.height * 0.5,
            );
            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position,
                        shift: false,
                        alt: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(model.images.selection().is_some());
            let selected_revision = model.scene.selection_overlay_revision();
            let lost_focus = model
                .event(
                    PlatformEvent::FocusChanged {
                        window,
                        focused: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(lost_focus.redraw);
            assert_eq!(model.images.selection(), None);
            assert_eq!(model.text.selection(), None);
            assert_eq!(model.links.hovered_link(), None);
            assert!(model.scene.selection_rects().is_empty());
            assert_eq!(
                model.scene.selection_overlay_revision(),
                selected_revision + 1
            );
            assert_eq!(model.pipeline_rebuild_count, 1);

            model
                .event(
                    PlatformEvent::FocusChanged {
                        window,
                        focused: true,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            click_link(&mut model, "details.html#destination", 800.0);
            assert_eq!(model.navigation.location().page, FixturePage::Details);
            assert_eq!(model.pipeline_rebuild_count, 3);
        }

        #[test]
        fn scale_change_rebuilds_once_and_preserves_logical_pointer_coordinates() {
            let mut model = rendered_model(260.0);
            let window = WindowId::new(1);
            let original_generation = model.scene.generation();
            let scaled_metrics = SurfaceMetrics {
                logical_size: Size::new(420.0, 260.0),
                scale_factor: 2.0,
            };
            let resized = model
                .event(
                    PlatformEvent::Resized {
                        window,
                        metrics: scaled_metrics,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(resized.redraw);
            assert_ne!(model.scene.generation(), original_generation);
            assert_eq!(model.pipeline_rebuild_count, 2);

            let link = model.scene.link_hit_regions()[0].clone();
            let logical_position = Point::new(
                link.rect.origin.x + link.rect.size.width * 0.5,
                link.rect.origin.y + link.rect.size.height * 0.5,
            );
            let hover = model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: logical_position,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(hover.redraw);
            assert_eq!(model.links.hovered_link(), Some(link.target_node));
            assert_eq!(model.pipeline_rebuild_count, 3);

            let unchanged_resize = model
                .event(
                    PlatformEvent::Resized {
                        window,
                        metrics: scaled_metrics,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(!unchanged_resize.redraw);
            assert_eq!(model.pipeline_rebuild_count, 3);

            click_link(&mut model, "details.html#destination", 260.0);
            assert_eq!(model.navigation.location().page, FixturePage::Details);
            assert_eq!(model.pipeline_rebuild_count, 4);
        }

        #[test]
        fn shift_click_extends_text_and_copy_keeps_the_page_scene() {
            let mut model = rendered_model(800.0);
            let region = model
                .scene
                .text_hit_regions()
                .iter()
                .find(|region| {
                    region.rect.size.width > 40.0
                        && model
                            .scene
                            .link_hit_regions()
                            .iter()
                            .all(|link| !link.rect.contains(region.rect.origin))
                })
                .unwrap();
            let start = Point::new(
                region.rect.origin.x + 2.0,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let end = Point::new(region.rect.origin.x + region.rect.size.width - 2.0, start.y);
            let window = WindowId::new(1);
            for (position, shift) in [(start, false), (end, true)] {
                model
                    .event(
                        PlatformEvent::PointerDown {
                            window,
                            button: PointerButton::Primary,
                            position,
                            shift,
                            alt: false,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
                model
                    .event(
                        PlatformEvent::PointerUp {
                            window,
                            button: PointerButton::Primary,
                            position,
                        },
                        &TestMeasurer,
                    )
                    .unwrap();
            }

            let selection = model.text.selection().unwrap();
            assert_ne!(selection.anchor, selection.focus);
            assert!(!model.scene.selection_rects().is_empty());
            let copied = model
                .event(
                    PlatformEvent::KeyDown {
                        window,
                        key: KeyboardKey::Copy,
                        shift: false,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            assert!(copied.clipboard_text.is_some());
            assert_eq!(model.pipeline_rebuild_count, 1);
        }

        #[test]
        fn alt_drag_selects_text_with_user_select_none() {
            let mut model = rendered_model_with_html(
                "<!doctype html><html><body><p style=\"user-select:none\">blocked</p></body></html>",
                120.0,
            );
            let region = model.scene.text_hit_regions()[0];
            assert!(!region.selection_enabled);
            let start = Point::new(
                region.rect.origin.x + 2.0,
                region.rect.origin.y + region.rect.size.height * 0.5,
            );
            let end = Point::new(region.rect.origin.x + region.rect.size.width - 2.0, start.y);
            let window = WindowId::new(1);

            model
                .event(
                    PlatformEvent::PointerDown {
                        window,
                        button: PointerButton::Primary,
                        position: start,
                        shift: false,
                        alt: true,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerMoved {
                        window,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();
            model
                .event(
                    PlatformEvent::PointerUp {
                        window,
                        button: PointerButton::Primary,
                        position: end,
                    },
                    &TestMeasurer,
                )
                .unwrap();

            assert_eq!(
                model.text.copy_selection(&model.scene).as_deref(),
                Some("blocked")
            );
        }
    }
}

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    demo::run()
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("interactive_demo is available only on macOS");
}
