#![deny(unsafe_code)]
//! Native macOS window and event-loop adapter.

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod url_session;

#[cfg(target_os = "macos")]
mod main_document_loader;

#[cfg(target_os = "macos")]
mod image_loader;

#[cfg(target_os = "macos")]
mod stylesheet_loader;

#[cfg(target_os = "macos")]
pub mod owner_focus;

#[cfg(target_os = "macos")]
mod deferred_input;

#[cfg(target_os = "macos")]
mod native_accessibility;

#[cfg(target_os = "macos")]
pub use owner_focus::OwnerFocusQueue;

#[cfg(target_os = "macos")]
pub use deferred_input::{DEFERRED_INPUT_EVENT_CAPACITY, DeferredInputEventQueue};

#[cfg(target_os = "macos")]
pub use url_session::{
    MainDocumentFetchError, MainDocumentRequestCancellation, fetch_image, fetch_main_document,
};

#[cfg(target_os = "macos")]
pub use main_document_loader::{MainDocumentLoadCompletion, MainDocumentLoader};

#[cfg(target_os = "macos")]
pub use image_loader::{ImageLoadCompletion, ImageLoadRequest, ImageLoadRequestError, ImageLoader};

#[cfg(target_os = "macos")]
pub use stylesheet_loader::{
    StylesheetLoadCompletion, StylesheetLoadRequest, StylesheetLoadRequestError, StylesheetLoader,
};

#[cfg(not(target_os = "macos"))]
use acro_platform::{ApplicationHandler, PlatformApplication};

#[derive(Clone, Copy, Debug, Default)]
pub struct MacApplication;

#[cfg(target_os = "macos")]
mod macos {
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{Receiver, SyncSender, TryRecvError};
    use std::sync::{Arc, mpsc};
    use std::thread;
    use std::time::{Duration, Instant};

    use accesskit::{Action, ActionData, ActionRequest, TreeId};
    use accesskit_winit::{Adapter as AccessibilityAdapter, Event as AccessibilityEvent};
    use acro_foundation::{
        INLINE_TEXT_INPUT_CAPACITY_BYTES, InlineUtf8, MAX_TEXT_INPUT_COMMIT_CHUNKS,
    };
    use acro_geometry::{Point, Size};
    use acro_interaction::AccessibilitySnapshot;
    use acro_platform::{
        ApplicationHandler as AcroApplicationHandler, CursorStyle, KeyboardKey,
        MAX_PLATFORM_TEXT_COMMIT_BYTES, PlatformApplication, PlatformEvent, PointerButton,
        SurfaceMetrics, WindowId,
    };
    use winit::application::ApplicationHandler;
    use winit::dpi::{LogicalSize, PhysicalPosition};
    use winit::error::{EventLoopError, OsError};
    use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
    use winit::keyboard::{KeyCode, PhysicalKey};
    use winit::window::{CursorIcon, Window, WindowAttributes, WindowId as WinitWindowId};

    use super::MacApplication;
    use super::native_accessibility::NativeAccessibilityTree;

    const CLIPBOARD_PASTE_QUEUE_CAPACITY: usize = 4;

    #[derive(Debug)]
    enum NativeUserEvent {
        Wake,
        Accessibility(AccessibilityEvent),
    }

    impl From<AccessibilityEvent> for NativeUserEvent {
        fn from(event: AccessibilityEvent) -> Self {
            Self::Accessibility(event)
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct PasteTargetToken {
        document_generation: u64,
        node_index: u32,
    }

    impl PasteTargetToken {
        #[must_use]
        pub const fn new(document_generation: u64, node_index: u32) -> Self {
            Self {
                document_generation,
                node_index,
            }
        }
    }

    pub trait MacWindowHandler: AcroApplicationHandler {
        fn window_created(&mut self, window: Arc<Window>);

        fn accessibility_revision(&self) -> Option<[u64; 10]> {
            None
        }

        fn accessibility_snapshot(&self) -> Option<(u64, AccessibilitySnapshot)> {
            None
        }

        fn accessibility_bounds(
            &self,
            _snapshot: &AccessibilitySnapshot,
        ) -> HashMap<acro_foundation::NodeId, acro_geometry::Rect> {
            HashMap::new()
        }

        fn accessibility_action(
            &mut self,
            _target: acro_foundation::NodeId,
            _action: Action,
        ) -> bool {
            false
        }

        fn accessibility_action_supported(
            &self,
            _target: acro_foundation::NodeId,
            _action: Action,
        ) -> bool {
            false
        }

        fn accessibility_set_value(
            &mut self,
            _target: acro_foundation::NodeId,
            _value: &str,
            _commit_id: u64,
        ) -> bool {
            false
        }

        fn set_event_loop_waker(&mut self, _waker: Arc<dyn Fn() + Send + Sync>) {}

        fn user_wakeup(&mut self) {}

        fn pointer_diagnostics_enabled(&self) -> bool {
            false
        }

        fn pointer_sample(&mut self, _sample: MacPointerSample) {}

        fn text_input_allowed(&self) -> bool {
            false
        }

        fn text_input_is_editable(&self) -> bool {
            false
        }

        /// Identifies the focused writable page text control for a pending paste.
        fn paste_target_token(&self) -> Option<PasteTargetToken> {
            None
        }

        fn should_exit(&self) -> bool {
            false
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct MacPointerSample {
        pub physical_position: Option<(f64, f64)>,
        pub logical_position: Point,
        pub conversion_scale_factor: Option<f64>,
        pub window_scale_factor: f64,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct NativePointerPosition {
        physical_position: Option<PhysicalPosition<f64>>,
        logical_position: Point,
        conversion_scale_factor: Option<f64>,
    }

    impl NativePointerPosition {
        fn update(
            &mut self,
            physical_position: PhysicalPosition<f64>,
            scale_factor: f64,
            collect_diagnostics: bool,
        ) {
            self.physical_position = collect_diagnostics.then_some(physical_position);
            self.logical_position = logical_pointer_position(physical_position, scale_factor);
            self.conversion_scale_factor = collect_diagnostics.then_some(scale_factor);
        }

        fn diagnostic_sample(self, window_scale_factor: f64) -> MacPointerSample {
            MacPointerSample {
                physical_position: self
                    .physical_position
                    .map(|position| (position.x, position.y)),
                logical_position: self.logical_position,
                conversion_scale_factor: self.conversion_scale_factor,
                window_scale_factor,
            }
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct PressedModifiers {
        shift: bool,
        command_or_control: bool,
        alt: bool,
    }

    impl PressedModifiers {
        fn update(&mut self, shift: bool, command_or_control: bool, alt: bool) {
            self.shift = shift;
            self.command_or_control = command_or_control;
            self.alt = alt;
        }

        fn pointer_down_event(
            self,
            window: WindowId,
            button: PointerButton,
            position: Point,
        ) -> PlatformEvent {
            PlatformEvent::PointerDown {
                window,
                button,
                position,
                shift: self.shift,
                alt: self.alt,
            }
        }

        fn focus_changed(&mut self, focused: bool) {
            if !focused {
                *self = Self::default();
            }
        }
    }

    #[derive(Debug)]
    pub enum MacApplicationError {
        EventLoop(EventLoopError),
        Window(OsError),
        ClipboardWorker(std::io::Error),
    }

    impl std::fmt::Display for MacApplicationError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::EventLoop(error) => write!(f, "macOS event loop failed: {error}"),
                Self::Window(error) => write!(f, "macOS window creation failed: {error}"),
                Self::ClipboardWorker(error) => {
                    write!(f, "macOS clipboard worker failed: {error}")
                }
            }
        }
    }

    impl std::error::Error for MacApplicationError {}

    struct NativeApplication<'a> {
        handler: &'a mut dyn MacWindowHandler,
        window: Option<Arc<Window>>,
        accessibility: NativeAccessibilityState,
        pending_resize: Option<SurfaceMetrics>,
        pointer_position: NativePointerPosition,
        pressed_modifiers: PressedModifiers,
        cursor_style: CursorStyle,
        ime_allowed: bool,
        window_error: Option<OsError>,
        pointer_diagnostics: bool,
        next_text_input_commit_id: u64,
        input_revision: u64,
        primary_pointer_down: bool,
        clipboard_paste_worker: Option<ClipboardPasteWorker>,
    }

    #[derive(Default)]
    struct NativeAccessibilityState {
        adapter: Option<AccessibilityAdapter>,
        tree: NativeAccessibilityTree,
        revision: Option<Option<[u64; 10]>>,
        event_loop_proxy: Option<EventLoopProxy<NativeUserEvent>>,
    }

    impl NativeApplication<'_> {
        fn allocate_text_input_commit_id(&mut self) -> Option<u64> {
            let commit_id = self.next_text_input_commit_id;
            self.next_text_input_commit_id = commit_id.checked_add(1)?;
            Some(commit_id)
        }

        fn submit_ime_commit(&mut self, window: WindowId, text: &str) {
            if !self.handler.text_input_allowed() {
                return;
            }
            if !text.is_empty() {
                self.advance_input_revision();
            }
            self.submit_text_commit(window, text, false);
        }

        fn submit_keyboard_text(&mut self, window: WindowId, text: &str) {
            if self.pressed_modifiers.command_or_control
                || text.is_empty()
                || text.chars().any(char::is_control)
                || (text == " " && !self.handler.text_input_is_editable())
            {
                return;
            }
            self.submit_ime_commit(window, text);
        }

        fn submit_clipboard_paste(&mut self, window: WindowId) -> bool {
            let Some(target) = self.handler.paste_target_token() else {
                return false;
            };
            if self.input_revision == u64::MAX {
                self.handler.event(PlatformEvent::Paste { window });
                return false;
            }
            let Some(worker) = self.clipboard_paste_worker.as_ref() else {
                self.handler.event(PlatformEvent::Paste { window });
                return false;
            };
            let submitted = worker.try_submit(ClipboardPasteRequest {
                window,
                target,
                input_revision: self.input_revision,
            });
            if !submitted {
                self.handler.event(PlatformEvent::Paste { window });
            }
            submitted
        }

        fn advance_input_revision(&mut self) {
            self.input_revision = self.input_revision.saturating_add(1);
        }

        fn dispatch_clipboard_paste_completions(&mut self) {
            while let Some(Ok(completion)) = self
                .clipboard_paste_worker
                .as_ref()
                .map(ClipboardPasteWorker::try_take_completion)
            {
                self.dispatch_clipboard_paste_completion(completion);
            }
        }

        fn dispatch_clipboard_paste_completion(&mut self, completion: ClipboardPasteCompletion) {
            if self.input_revision == completion.request.input_revision
                && self.input_revision != u64::MAX
                && self.handler.paste_target_token() == Some(completion.request.target)
            {
                let accepted_text = completion.text.filter(|text| {
                    !text.is_empty() && text.len() <= MAX_PLATFORM_TEXT_COMMIT_BYTES
                });
                if accepted_text.as_deref().is_none_or(|text| {
                    !self.submit_text_commit(completion.request.window, text, true)
                }) {
                    self.handler.event(PlatformEvent::Paste {
                        window: completion.request.window,
                    });
                }
            }
        }

        fn submit_text_commit(&mut self, window: WindowId, text: &str, paste: bool) -> bool {
            let Some(chunks) = committed_text_chunks(text) else {
                return false;
            };
            let Some(commit_id) = self.allocate_text_input_commit_id() else {
                return false;
            };
            for chunk in chunks {
                let event = if paste {
                    PlatformEvent::PasteText {
                        window,
                        text: chunk.text,
                        commit_id,
                        chunk_index: chunk.index,
                        chunk_count: chunk.count,
                    }
                } else {
                    PlatformEvent::TextInput {
                        window,
                        text: chunk.text,
                        commit_id,
                        chunk_index: chunk.index,
                        chunk_count: chunk.count,
                    }
                };
                self.handler.event(event);
            }
            true
        }

        fn report_pointer_sample(&mut self, window_scale_factor: f64) {
            if self.pointer_diagnostics {
                self.handler
                    .pointer_sample(self.pointer_position.diagnostic_sample(window_scale_factor));
            }
        }

        fn send_resize(&mut self) {
            let Some(window) = self.window.as_ref() else {
                return;
            };
            let scale_factor = window.scale_factor();
            let physical_size = window.inner_size();
            let logical_size = Size::new(
                physical_size.width as f32 / scale_factor as f32,
                physical_size.height as f32 / scale_factor as f32,
            );
            self.queue_resize(SurfaceMetrics {
                logical_size,
                scale_factor: scale_factor as f32,
            });
        }

        fn queue_resize(&mut self, metrics: SurfaceMetrics) {
            self.pending_resize = Some(metrics);
        }

        fn dispatch_pending_resize(&mut self) -> bool {
            if let Some(metrics) = self.pending_resize.take() {
                self.handler.event(PlatformEvent::Resized {
                    window: WindowId::new(1),
                    metrics,
                });
                true
            } else {
                false
            }
        }

        fn dispatch_pending_resize_before_window_event(&mut self, event: &WindowEvent) -> bool {
            if matches!(
                event,
                WindowEvent::Resized(_)
                    | WindowEvent::ScaleFactorChanged { .. }
                    | WindowEvent::RedrawRequested
            ) {
                return false;
            }
            self.dispatch_pending_resize()
        }

        fn request_redraw(&self) {
            if let Some(window) = self.window.as_ref() {
                window.request_redraw();
            }
        }
    }

    impl ApplicationHandler<NativeUserEvent> for NativeApplication<'_> {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            let attributes = WindowAttributes::default()
                .with_title("Acrolium")
                .with_inner_size(LogicalSize::new(800.0, 600.0))
                .with_min_inner_size(LogicalSize::new(320.0, 240.0))
                .with_visible(false);
            match event_loop.create_window(attributes) {
                Ok(window) => {
                    let window = Arc::new(window);
                    self.accessibility.adapter = Some(AccessibilityAdapter::with_event_loop_proxy(
                        event_loop,
                        &window,
                        self.accessibility
                            .event_loop_proxy
                            .as_ref()
                            .expect("the native event loop proxy is installed")
                            .clone(),
                    ));
                    self.handler.window_created(Arc::clone(&window));
                    self.window = Some(window);
                    if let Some(window) = self.window.as_ref() {
                        window.set_visible(true);
                    }
                    self.sync_ime_allowed();
                    self.send_resize();
                    if let Some(window) = self.window.as_ref() {
                        window.request_redraw();
                    }
                }
                Err(error) => {
                    self.window_error = Some(error);
                    event_loop.exit();
                }
            }
        }

        fn window_event(
            &mut self,
            event_loop: &ActiveEventLoop,
            window_id: WinitWindowId,
            event: WindowEvent,
        ) {
            if self
                .window
                .as_ref()
                .is_none_or(|window| window.id() != window_id)
            {
                return;
            }

            if let (Some(window), Some(adapter)) =
                (self.window.as_ref(), self.accessibility.adapter.as_mut())
            {
                adapter.process_event(window, &event);
            }

            if self.dispatch_pending_resize_before_window_event(&event) {
                self.request_redraw();
            }

            let acro_window = WindowId::new(1);
            match event {
                WindowEvent::CloseRequested => {
                    self.handler.event(PlatformEvent::CloseRequested {
                        window: acro_window,
                    });
                    self.window.take();
                    event_loop.exit();
                }
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    self.send_resize();
                }
                WindowEvent::RedrawRequested if self.pending_resize.is_none() => {
                    self.handler.event(PlatformEvent::RedrawRequested {
                        window: acro_window,
                    });
                }
                WindowEvent::Focused(focused) => {
                    self.advance_input_revision();
                    self.pressed_modifiers.focus_changed(focused);
                    if !focused {
                        self.primary_pointer_down = false;
                    }
                    self.handler.event(PlatformEvent::FocusChanged {
                        window: acro_window,
                        focused,
                    });
                }
                WindowEvent::ModifiersChanged(modifiers) => {
                    self.pressed_modifiers.update(
                        modifiers.state().shift_key(),
                        modifiers.state().super_key() || modifiers.state().control_key(),
                        modifiers.state().alt_key(),
                    );
                }
                WindowEvent::CursorMoved { position, .. } => {
                    if self.primary_pointer_down {
                        self.advance_input_revision();
                    }
                    let scale = self
                        .window
                        .as_ref()
                        .expect("window event belongs to an active window")
                        .scale_factor();
                    self.pointer_position
                        .update(position, scale, self.pointer_diagnostics);
                    self.report_pointer_sample(scale);
                    self.handler.event(PlatformEvent::PointerMoved {
                        window: acro_window,
                        position: self.pointer_position.logical_position,
                    });
                }
                WindowEvent::CursorLeft { .. } => {
                    self.handler.event(PlatformEvent::PointerLeft {
                        window: acro_window,
                    });
                }
                WindowEvent::MouseInput { state, button, .. } => {
                    if button == MouseButton::Left {
                        self.advance_input_revision();
                        self.primary_pointer_down = state == ElementState::Pressed;
                    }
                    let button = map_button(button);
                    let scale = self
                        .window
                        .as_ref()
                        .expect("window event belongs to an active window")
                        .scale_factor();
                    self.report_pointer_sample(scale);
                    let event = match state {
                        ElementState::Pressed => self.pressed_modifiers.pointer_down_event(
                            acro_window,
                            button,
                            self.pointer_position.logical_position,
                        ),
                        ElementState::Released => PlatformEvent::PointerUp {
                            window: acro_window,
                            button,
                            position: self.pointer_position.logical_position,
                        },
                    };
                    self.handler.event(event);
                }
                WindowEvent::KeyboardInput { event, .. }
                    if event.state == ElementState::Pressed =>
                {
                    let text = event.text.as_deref();
                    let key = map_key(
                        event.physical_key,
                        self.pressed_modifiers.command_or_control,
                        self.pressed_modifiers.alt,
                    );
                    if let Some(key) = key.filter(|key| !event.repeat || repeats_when_held(*key)) {
                        self.advance_input_revision();
                        self.handler.event(PlatformEvent::KeyDown {
                            window: acro_window,
                            key,
                            shift: self.pressed_modifiers.shift,
                        });
                        if key == KeyboardKey::Paste {
                            let _ = self.submit_clipboard_paste(acro_window);
                        }
                    }
                    if let Some(text) = text {
                        self.submit_keyboard_text(acro_window, text);
                    }
                }
                WindowEvent::KeyboardInput { event, .. }
                    if event.state == ElementState::Released =>
                {
                    if let Some(key) = map_key(
                        event.physical_key,
                        self.pressed_modifiers.command_or_control,
                        self.pressed_modifiers.alt,
                    ) {
                        self.handler
                            .event(key_up_event(acro_window, key, self.pressed_modifiers));
                    }
                }
                WindowEvent::Ime(Ime::Commit(text)) => {
                    self.submit_ime_commit(acro_window, &text);
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let scale_factor = self
                        .window
                        .as_ref()
                        .expect("window event belongs to an active window")
                        .scale_factor() as f32;
                    self.handler.event(PlatformEvent::Scroll {
                        window: acro_window,
                        delta: map_scroll_delta(delta, scale_factor),
                    });
                }
                WindowEvent::PinchGesture { delta, .. } => {
                    if let Some(delta) = map_pinch_delta(delta) {
                        self.handler.event(PlatformEvent::PageZoomDelta {
                            window: acro_window,
                            delta,
                            anchor: self.pointer_position.logical_position,
                        });
                    }
                }
                _ => {}
            }
            self.sync_cursor();
            self.sync_ime_allowed();
            self.sync_accessibility_tree(false);
            if self.handler.should_exit() {
                self.window.take();
                event_loop.exit();
            }
        }

        fn user_event(&mut self, event_loop: &ActiveEventLoop, event: NativeUserEvent) {
            match event {
                NativeUserEvent::Wake => {
                    self.dispatch_pending_resize();
                    self.dispatch_user_wakeup();
                    self.sync_accessibility_tree(false);
                }
                NativeUserEvent::Accessibility(event) => {
                    if self
                        .window
                        .as_ref()
                        .is_none_or(|window| window.id() != event.window_id)
                    {
                        return;
                    }
                    match event.window_event {
                        accesskit_winit::WindowEvent::InitialTreeRequested => {
                            self.sync_accessibility_tree(true);
                        }
                        accesskit_winit::WindowEvent::ActionRequested(request) => {
                            if self.dispatch_accessibility_action(&request) {
                                self.request_redraw();
                            }
                            self.sync_accessibility_tree(false);
                        }
                        accesskit_winit::WindowEvent::AccessibilityDeactivated => {
                            self.accessibility.revision = None;
                        }
                    }
                }
            }
            if self.handler.should_exit() {
                self.window.take();
                event_loop.exit();
            }
        }

        fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
            if self.dispatch_pending_resize() {
                self.request_redraw();
            }
        }
    }

    impl NativeApplication<'_> {
        fn sync_accessibility_tree(&mut self, force: bool) {
            let revision = Some(self.handler.accessibility_revision());
            if !force && self.accessibility.revision == revision {
                return;
            }
            let snapshot = self.handler.accessibility_snapshot();
            let bounds = snapshot
                .as_ref()
                .map(|(_, snapshot)| self.handler.accessibility_bounds(snapshot))
                .unwrap_or_default();
            let update = self.accessibility.tree.update(
                snapshot,
                |node| bounds.get(&node).copied(),
                |node, action| self.handler.accessibility_action_supported(node, action),
            );
            if let Some(adapter) = self.accessibility.adapter.as_mut() {
                adapter.update_if_active(|| update);
                self.accessibility.revision = revision;
            }
        }

        fn dispatch_accessibility_action(&mut self, request: &ActionRequest) -> bool {
            self.sync_accessibility_tree(false);
            if request.target_tree != TreeId::ROOT {
                return false;
            }
            let Some((target, action)) = self.accessibility.tree.action_target(request) else {
                return false;
            };
            if action == Action::SetValue {
                let Some(value) = Self::accessibility_set_value_data(request) else {
                    return false;
                };
                let Some(commit_id) = self.allocate_text_input_commit_id() else {
                    return false;
                };
                return self
                    .handler
                    .accessibility_set_value(target, value, commit_id);
            }
            self.handler.accessibility_action(target, action)
        }

        fn accessibility_set_value_data(request: &ActionRequest) -> Option<&str> {
            if request.action != Action::SetValue {
                return None;
            }
            match request.data.as_ref() {
                Some(ActionData::Value(value)) if value.len() <= MAX_PLATFORM_TEXT_COMMIT_BYTES => {
                    Some(value)
                }
                _ => None,
            }
        }

        fn dispatch_user_wakeup(&mut self) {
            self.dispatch_clipboard_paste_completions();
            self.handler.user_wakeup();
            self.sync_cursor();
            self.sync_ime_allowed();
            if let Some(window) = self.window.as_ref() {
                window.request_redraw();
            }
        }

        fn sync_cursor(&mut self) {
            let Some(window) = self.window.as_ref() else {
                return;
            };
            let next = self.handler.cursor_style();
            if next == self.cursor_style {
                return;
            }
            let visible = cursor_is_visible(next);
            if visible {
                window.set_cursor(cursor_icon(next));
            }
            window.set_cursor_visible(visible);
            self.cursor_style = next;
        }

        fn sync_ime_allowed(&mut self) {
            let Some(window) = self.window.as_ref() else {
                return;
            };
            let next = self.handler.text_input_allowed();
            if next == self.ime_allowed {
                return;
            }
            window.set_ime_allowed(next);
            self.ime_allowed = next;
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    enum ClipboardRead {
        Text(String),
        Empty,
        InvalidUtf8,
        TooLarge,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct ClipboardPasteRequest {
        window: WindowId,
        target: PasteTargetToken,
        input_revision: u64,
    }

    #[derive(Debug, PartialEq, Eq)]
    struct ClipboardPasteCompletion {
        request: ClipboardPasteRequest,
        text: Option<String>,
    }

    struct ClipboardPasteWorker {
        request_sender: SyncSender<ClipboardPasteRequest>,
        completion_receiver: Receiver<ClipboardPasteCompletion>,
    }

    impl ClipboardPasteWorker {
        fn spawn(
            wake_event_loop: Arc<dyn Fn() + Send + Sync>,
            read_clipboard: impl Fn() -> std::io::Result<Option<String>> + Send + 'static,
        ) -> std::io::Result<Self> {
            let (request_sender, request_receiver) =
                mpsc::sync_channel(CLIPBOARD_PASTE_QUEUE_CAPACITY);
            let (completion_sender, completion_receiver) =
                mpsc::sync_channel(CLIPBOARD_PASTE_QUEUE_CAPACITY);
            drop(
                thread::Builder::new()
                    .name("acro-clipboard-paste".to_owned())
                    .spawn(move || {
                        while let Ok(request) = request_receiver.recv() {
                            let text = read_clipboard().ok().flatten();
                            if completion_sender
                                .send(ClipboardPasteCompletion { request, text })
                                .is_err()
                            {
                                break;
                            }
                            wake_event_loop();
                        }
                    })?,
            );
            Ok(Self {
                request_sender,
                completion_receiver,
            })
        }

        fn try_submit(&self, request: ClipboardPasteRequest) -> bool {
            self.request_sender.try_send(request).is_ok()
        }

        fn try_take_completion(&self) -> Result<ClipboardPasteCompletion, TryRecvError> {
            self.completion_receiver.try_recv()
        }
    }

    fn read_bounded_clipboard_text(mut reader: impl Read) -> std::io::Result<ClipboardRead> {
        let read_limit = MAX_PLATFORM_TEXT_COMMIT_BYTES.saturating_add(1);
        let mut bytes = Vec::with_capacity(read_limit);
        reader
            .by_ref()
            .take(read_limit as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_PLATFORM_TEXT_COMMIT_BYTES {
            return Ok(ClipboardRead::TooLarge);
        }
        if bytes.is_empty() {
            return Ok(ClipboardRead::Empty);
        }
        match String::from_utf8(bytes) {
            Ok(text) => Ok(ClipboardRead::Text(text)),
            Err(_) => Ok(ClipboardRead::InvalidUtf8),
        }
    }

    fn stop_clipboard_process(child: &mut Child) {
        let _ = child.kill();
        let _ = child.wait();
    }

    const CLIPBOARD_READ_TIMEOUT: Duration = Duration::from_millis(250);

    fn read_bounded_clipboard_child(
        mut child: Child,
        timeout: Duration,
    ) -> std::io::Result<ClipboardRead> {
        let Some(stdout) = child.stdout.take() else {
            stop_clipboard_process(&mut child);
            return Err(std::io::Error::other("clipboard stdout is unavailable"));
        };
        let (sender, receiver) = mpsc::sync_channel(1);
        let reader = match thread::Builder::new()
            .name("acro-clipboard-read".to_owned())
            .spawn(move || {
                let _ = sender.send(read_bounded_clipboard_text(stdout));
            }) {
            Ok(reader) => reader,
            Err(error) => {
                stop_clipboard_process(&mut child);
                return Err(error);
            }
        };
        let deadline = Instant::now() + timeout;
        let mut status = None;
        let mut payload = None;
        loop {
            if status.is_none() {
                match child.try_wait() {
                    Ok(exit_status) => status = exit_status,
                    Err(error) => {
                        stop_clipboard_process(&mut child);
                        let _ = reader.join();
                        return Err(error);
                    }
                }
            }
            if payload.is_none() {
                match receiver.try_recv() {
                    Ok(result) => payload = Some(result),
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => {
                        stop_clipboard_process(&mut child);
                        let _ = reader.join();
                        return Err(std::io::Error::other("clipboard reader stopped early"));
                    }
                }
            }
            if matches!(payload.as_ref(), Some(Ok(ClipboardRead::TooLarge))) {
                stop_clipboard_process(&mut child);
                let _ = reader.join();
                return Ok(ClipboardRead::TooLarge);
            }
            if let Some(status) = status {
                if !status.success() {
                    stop_clipboard_process(&mut child);
                    let _ = reader.join();
                    return Err(std::io::Error::other("pbpaste exited unsuccessfully"));
                }
                if let Some(payload) = payload {
                    let _ = reader.join();
                    return payload;
                }
            }
            if Instant::now() >= deadline {
                stop_clipboard_process(&mut child);
                let _ = reader.join();
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "clipboard read timed out",
                ));
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn read_text_from_clipboard() -> std::io::Result<Option<String>> {
        let child = Command::new("/usr/bin/pbpaste")
            .stdout(Stdio::piped())
            .spawn()?;
        let payload = read_bounded_clipboard_child(child, CLIPBOARD_READ_TIMEOUT)?;
        Ok(match payload {
            ClipboardRead::Text(text) => Some(text),
            ClipboardRead::Empty | ClipboardRead::InvalidUtf8 | ClipboardRead::TooLarge => None,
        })
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct TextInputChunk {
        text: InlineUtf8<INLINE_TEXT_INPUT_CAPACITY_BYTES>,
        index: u8,
        count: u8,
    }

    fn committed_text_chunks(mut text: &str) -> Option<impl Iterator<Item = TextInputChunk> + '_> {
        if text.len() > MAX_PLATFORM_TEXT_COMMIT_BYTES {
            return None;
        }
        let mut remaining = text;
        let mut count = 0usize;
        while !remaining.is_empty() {
            let end = text_input_chunk_end(remaining);
            if end == 0 {
                return None;
            }
            remaining = &remaining[end..];
            count += 1;
            if count > MAX_TEXT_INPUT_COMMIT_CHUNKS {
                return None;
            }
        }
        let count = u8::try_from(count).ok()?;
        let mut index = 0u8;
        Some(std::iter::from_fn(move || {
            if text.is_empty() {
                return None;
            }
            let end = text_input_chunk_end(text);
            let chunk = &text[..end];
            text = &text[end..];
            let chunk = TextInputChunk {
                text: InlineUtf8::try_from_str(chunk)
                    .expect("UTF-8 chunk is within the fixed payload capacity"),
                index,
                count,
            };
            index += 1;
            Some(chunk)
        }))
    }

    fn text_input_chunk_end(text: &str) -> usize {
        let mut end = text.len().min(INLINE_TEXT_INPUT_CAPACITY_BYTES);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        end
    }

    fn map_button(button: MouseButton) -> PointerButton {
        match button {
            MouseButton::Left => PointerButton::Primary,
            MouseButton::Right => PointerButton::Secondary,
            MouseButton::Middle => PointerButton::Middle,
            MouseButton::Back => PointerButton::Other(4),
            MouseButton::Forward => PointerButton::Other(5),
            MouseButton::Other(value) => PointerButton::Other(value.min(u8::MAX as u16) as u8),
        }
    }

    fn map_scroll_delta(delta: MouseScrollDelta, scale_factor: f32) -> Point {
        let scale_factor = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        match delta {
            MouseScrollDelta::LineDelta(x, y) => Point::new(-x * 40.0, -y * 40.0),
            MouseScrollDelta::PixelDelta(position) => Point::new(
                -(position.x as f32) / scale_factor,
                -(position.y as f32) / scale_factor,
            ),
        }
    }

    fn map_pinch_delta(delta: f64) -> Option<f32> {
        if !delta.is_finite() {
            return None;
        }
        let delta = delta as f32;
        delta.is_finite().then_some(delta)
    }

    fn logical_pointer_position(position: PhysicalPosition<f64>, scale_factor: f64) -> Point {
        let scale_factor = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        Point::new(
            (position.x / scale_factor) as f32,
            (position.y / scale_factor) as f32,
        )
    }

    fn map_key(key: PhysicalKey, command_or_control: bool, alt: bool) -> Option<KeyboardKey> {
        match key {
            PhysicalKey::Code(KeyCode::Tab) => Some(KeyboardKey::Tab),
            PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter) => Some(KeyboardKey::Enter),
            PhysicalKey::Code(KeyCode::Backspace) if !command_or_control && !alt => {
                Some(KeyboardKey::Backspace)
            }
            PhysicalKey::Code(KeyCode::Delete) if !command_or_control && !alt => {
                Some(KeyboardKey::Delete)
            }
            PhysicalKey::Code(KeyCode::Space) => Some(KeyboardKey::Space),
            PhysicalKey::Code(KeyCode::Escape) => Some(KeyboardKey::Escape),
            PhysicalKey::Code(KeyCode::KeyC) if command_or_control => Some(KeyboardKey::Copy),
            PhysicalKey::Code(KeyCode::KeyV) if command_or_control => Some(KeyboardKey::Paste),
            PhysicalKey::Code(KeyCode::KeyA) if command_or_control => Some(KeyboardKey::SelectAll),
            PhysicalKey::Code(KeyCode::KeyL) if command_or_control => {
                Some(KeyboardKey::FocusAddress)
            }
            PhysicalKey::Code(KeyCode::KeyR) if command_or_control => Some(KeyboardKey::Reload),
            PhysicalKey::Code(KeyCode::Equal | KeyCode::NumpadAdd) if command_or_control => {
                Some(KeyboardKey::ZoomIn)
            }
            PhysicalKey::Code(KeyCode::Minus | KeyCode::NumpadSubtract) if command_or_control => {
                Some(KeyboardKey::ZoomOut)
            }
            PhysicalKey::Code(KeyCode::Digit0 | KeyCode::Numpad0) if command_or_control => {
                Some(KeyboardKey::ZoomReset)
            }
            PhysicalKey::Code(KeyCode::BracketLeft) if command_or_control => {
                Some(KeyboardKey::Back)
            }
            PhysicalKey::Code(KeyCode::BracketRight) if command_or_control => {
                Some(KeyboardKey::Forward)
            }
            PhysicalKey::Code(KeyCode::ArrowLeft) => Some(KeyboardKey::ArrowLeft),
            PhysicalKey::Code(KeyCode::ArrowRight) => Some(KeyboardKey::ArrowRight),
            PhysicalKey::Code(KeyCode::ArrowUp) => Some(KeyboardKey::ArrowUp),
            PhysicalKey::Code(KeyCode::ArrowDown) => Some(KeyboardKey::ArrowDown),
            PhysicalKey::Code(KeyCode::Home) => Some(KeyboardKey::Home),
            PhysicalKey::Code(KeyCode::End) => Some(KeyboardKey::End),
            PhysicalKey::Code(KeyCode::PageUp) => Some(KeyboardKey::PageUp),
            PhysicalKey::Code(KeyCode::PageDown) => Some(KeyboardKey::PageDown),
            _ => None,
        }
    }

    fn key_up_event(
        window: WindowId,
        key: KeyboardKey,
        pressed_modifiers: PressedModifiers,
    ) -> PlatformEvent {
        PlatformEvent::KeyUp {
            window,
            key,
            shift: pressed_modifiers.shift,
        }
    }

    fn repeats_when_held(key: KeyboardKey) -> bool {
        matches!(
            key,
            KeyboardKey::ArrowLeft
                | KeyboardKey::ArrowRight
                | KeyboardKey::ArrowUp
                | KeyboardKey::ArrowDown
                | KeyboardKey::Home
                | KeyboardKey::End
                | KeyboardKey::Backspace
                | KeyboardKey::Delete
                | KeyboardKey::PageUp
                | KeyboardKey::PageDown
        )
    }

    fn cursor_icon(style: CursorStyle) -> CursorIcon {
        match style {
            CursorStyle::Default | CursorStyle::None => CursorIcon::Default,
            CursorStyle::ContextMenu => CursorIcon::ContextMenu,
            CursorStyle::Help => CursorIcon::Help,
            CursorStyle::Link => CursorIcon::Pointer,
            CursorStyle::Progress => CursorIcon::Progress,
            CursorStyle::Wait => CursorIcon::Wait,
            CursorStyle::Cell => CursorIcon::Cell,
            CursorStyle::Crosshair => CursorIcon::Crosshair,
            CursorStyle::Text => CursorIcon::Text,
            CursorStyle::VerticalText => CursorIcon::VerticalText,
            CursorStyle::Alias => CursorIcon::Alias,
            CursorStyle::Copy => CursorIcon::Copy,
            CursorStyle::Move => CursorIcon::Move,
            CursorStyle::NoDrop => CursorIcon::NoDrop,
            CursorStyle::NotAllowed => CursorIcon::NotAllowed,
            CursorStyle::Grab => CursorIcon::Grab,
            CursorStyle::Grabbing => CursorIcon::Grabbing,
            CursorStyle::EResize => CursorIcon::EResize,
            CursorStyle::NResize => CursorIcon::NResize,
            CursorStyle::NeResize => CursorIcon::NeResize,
            CursorStyle::NwResize => CursorIcon::NwResize,
            CursorStyle::SResize => CursorIcon::SResize,
            CursorStyle::SeResize => CursorIcon::SeResize,
            CursorStyle::SwResize => CursorIcon::SwResize,
            CursorStyle::WResize => CursorIcon::WResize,
            CursorStyle::EwResize => CursorIcon::EwResize,
            CursorStyle::NsResize => CursorIcon::NsResize,
            CursorStyle::NeswResize => CursorIcon::NeswResize,
            CursorStyle::NwseResize => CursorIcon::NwseResize,
            CursorStyle::ColResize => CursorIcon::ColResize,
            CursorStyle::RowResize => CursorIcon::RowResize,
            CursorStyle::AllScroll => CursorIcon::AllScroll,
            CursorStyle::ZoomIn => CursorIcon::ZoomIn,
            CursorStyle::ZoomOut => CursorIcon::ZoomOut,
        }
    }

    const fn cursor_is_visible(style: CursorStyle) -> bool {
        !matches!(style, CursorStyle::None)
    }

    impl PlatformApplication for MacApplication {
        type Error = MacApplicationError;

        fn run(self, handler: &mut dyn AcroApplicationHandler) -> Result<(), Self::Error> {
            struct EventOnlyHandler<'a>(&'a mut dyn AcroApplicationHandler);

            impl AcroApplicationHandler for EventOnlyHandler<'_> {
                fn event(&mut self, event: PlatformEvent) {
                    self.0.event(event);
                }

                fn cursor_style(&self) -> CursorStyle {
                    self.0.cursor_style()
                }
            }

            impl MacWindowHandler for EventOnlyHandler<'_> {
                fn window_created(&mut self, _window: Arc<Window>) {}
            }

            self.run_native(&mut EventOnlyHandler(handler))
        }
    }

    impl MacApplication {
        pub fn run_native(
            self,
            handler: &mut dyn MacWindowHandler,
        ) -> Result<(), MacApplicationError> {
            let event_loop = EventLoop::<NativeUserEvent>::with_user_event()
                .build()
                .map_err(MacApplicationError::EventLoop)?;
            event_loop.set_control_flow(ControlFlow::Wait);
            let proxy = event_loop.create_proxy();
            let wake_event_loop: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                let _ = proxy.send_event(NativeUserEvent::Wake);
            });
            handler.set_event_loop_waker(Arc::clone(&wake_event_loop));
            let clipboard_paste_worker =
                ClipboardPasteWorker::spawn(wake_event_loop, read_text_from_clipboard)
                    .map_err(MacApplicationError::ClipboardWorker)?;
            let pointer_diagnostics = handler.pointer_diagnostics_enabled();
            let mut application = NativeApplication {
                handler,
                window: None,
                accessibility: NativeAccessibilityState {
                    event_loop_proxy: Some(event_loop.create_proxy()),
                    ..NativeAccessibilityState::default()
                },
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: false,
                window_error: None,
                pointer_diagnostics,
                next_text_input_commit_id: 1,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: Some(clipboard_paste_worker),
            };
            event_loop
                .run_app(&mut application)
                .map_err(MacApplicationError::EventLoop)?;
            if let Some(error) = application.window_error {
                return Err(MacApplicationError::Window(error));
            }
            Ok(())
        }

        pub fn copy_text_to_clipboard(text: &str) -> std::io::Result<()> {
            let mut child = Command::new("/usr/bin/pbcopy")
                .stdin(Stdio::piped())
                .spawn()?;
            let write_result = child
                .stdin
                .take()
                .ok_or_else(|| std::io::Error::other("pbcopy stdin is unavailable"))?
                .write_all(text.as_bytes());
            let status = child.wait()?;
            write_result?;
            if status.success() {
                Ok(())
            } else {
                Err(std::io::Error::other("pbcopy exited unsuccessfully"))
            }
        }
    }

    pub use MacApplicationError as Error;

    #[cfg(test)]
    mod tests {
        use accesskit::{Action, ActionData, ActionRequest, NodeId as AccessNodeId, TreeId};
        use acro_browser::{
            BrowserTaskEvent, BrowserTaskPopOutcome, BrowserTaskPushOutcome, BrowserTaskQueue,
            NavigationController,
        };
        use acro_foundation::{Cursor as PointerCursor, INLINE_TEXT_INPUT_CAPACITY_BYTES, NodeId};
        use acro_geometry::{CornerMask, CornerRadius, Point, Rect, Size};
        use acro_interaction::{AccessibilitySnapshot, accessibility_snapshot};
        use acro_paint::{DisplayList, HitTestItem, NO_CLIP_CONTEXT_ID};
        use acro_platform::{
            ApplicationHandler as AcroApplicationHandler, CursorStyle, KeyboardKey, PlatformEvent,
            PointerButton, SurfaceMetrics, WindowId,
        };
        use acro_scene::Scene;
        use std::io::Cursor;
        use std::process::{Command, Stdio};
        use std::sync::mpsc::TryRecvError;
        use std::sync::{Arc, mpsc};
        use std::thread;
        use std::time::{Duration, Instant};
        use winit::event::MouseScrollDelta;
        use winit::event::{MouseButton, WindowEvent};
        use winit::keyboard::{KeyCode, PhysicalKey};
        use winit::window::CursorIcon;

        use super::{
            ClipboardPasteCompletion, ClipboardPasteRequest, ClipboardPasteWorker, ClipboardRead,
            MAX_PLATFORM_TEXT_COMMIT_BYTES, MacWindowHandler, NativeAccessibilityState,
            NativeApplication, NativePointerPosition, PasteTargetToken, PressedModifiers,
            committed_text_chunks, cursor_icon, cursor_is_visible, key_up_event,
            logical_pointer_position, map_button, map_key, map_pinch_delta, map_scroll_delta,
            read_bounded_clipboard_child, read_bounded_clipboard_text, repeats_when_held,
        };

        #[derive(Default)]
        struct WakeRecorder {
            wake_count: usize,
        }

        struct SetValueQueueHandler {
            snapshot: AccessibilitySnapshot,
            target: NodeId,
            queue: BrowserTaskQueue,
        }

        impl AcroApplicationHandler for SetValueQueueHandler {
            fn event(&mut self, _event: PlatformEvent) {}
        }

        impl MacWindowHandler for SetValueQueueHandler {
            fn window_created(&mut self, _window: Arc<super::Window>) {}

            fn accessibility_snapshot(&self) -> Option<(u64, AccessibilitySnapshot)> {
                Some((1, self.snapshot.clone()))
            }

            fn accessibility_action_supported(&self, target: NodeId, action: Action) -> bool {
                target == self.target && action == Action::SetValue
            }

            fn accessibility_set_value(
                &mut self,
                target: NodeId,
                value: &str,
                commit_id: u64,
            ) -> bool {
                target == self.target
                    && self.queue.push_text_input_value(target, value, commit_id)
                        == BrowserTaskPushOutcome::Queued
            }
        }

        #[derive(Default)]
        struct InputRecorder {
            ime_allowed: bool,
            editable_text: bool,
            paste_target: Option<PasteTargetToken>,
            events: Vec<PlatformEvent>,
        }

        impl AcroApplicationHandler for InputRecorder {
            fn event(&mut self, event: PlatformEvent) {
                self.events.push(event);
            }
        }

        impl MacWindowHandler for InputRecorder {
            fn window_created(&mut self, _window: Arc<super::Window>) {}

            fn text_input_allowed(&self) -> bool {
                self.ime_allowed
            }

            fn text_input_is_editable(&self) -> bool {
                self.editable_text
            }

            fn paste_target_token(&self) -> Option<PasteTargetToken> {
                self.paste_target
            }
        }

        impl AcroApplicationHandler for WakeRecorder {
            fn event(&mut self, _event: PlatformEvent) {}
        }

        impl MacWindowHandler for WakeRecorder {
            fn window_created(&mut self, _window: Arc<super::Window>) {}

            fn user_wakeup(&mut self) {
                self.wake_count += 1;
            }
        }

        #[test]
        fn resize_notifications_coalesce_to_the_latest_metrics() {
            let mut handler = InputRecorder::default();
            let mut application = NativeApplication {
                handler: &mut handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: false,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 1,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };
            let first = SurfaceMetrics {
                logical_size: Size::new(400.0, 300.0),
                scale_factor: 2.0,
            };
            let latest = SurfaceMetrics {
                logical_size: Size::new(401.0, 300.0),
                scale_factor: 2.0,
            };

            application.queue_resize(first);
            application.queue_resize(latest);

            assert!(application.dispatch_pending_resize());
            assert!(!application.dispatch_pending_resize());
            drop(application);

            assert_eq!(
                handler.events,
                [PlatformEvent::Resized {
                    window: WindowId::new(1),
                    metrics: latest,
                }]
            );
        }

        #[test]
        fn native_user_wakeup_reaches_the_application_handler() {
            let mut handler = WakeRecorder::default();
            let mut application = NativeApplication {
                handler: &mut handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: false,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 1,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };

            application.dispatch_user_wakeup();

            drop(application);
            assert_eq!(handler.wake_count, 1);
        }

        #[test]
        fn interleaved_window_events_flush_before_dispatch_and_preserve_later_resize() {
            let mut handler = InputRecorder::default();
            let mut application = NativeApplication {
                handler: &mut handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: false,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 1,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };
            let first = SurfaceMetrics {
                logical_size: Size::new(400.0, 300.0),
                scale_factor: 2.0,
            };
            let latest = SurfaceMetrics {
                logical_size: Size::new(401.0, 300.0),
                scale_factor: 2.0,
            };

            application.queue_resize(first);
            assert!(
                !application
                    .dispatch_pending_resize_before_window_event(&WindowEvent::RedrawRequested),
                "redraws wait for the final metrics",
            );
            assert!(application.pending_resize.is_some());
            assert!(
                application
                    .dispatch_pending_resize_before_window_event(&WindowEvent::Focused(true)),
                "non-redraw events observe layout measured for the current viewport",
            );
            application.handler.event(PlatformEvent::FocusChanged {
                window: WindowId::new(1),
                focused: true,
            });
            application.queue_resize(latest);
            assert!(application.dispatch_pending_resize());

            drop(application);
            assert_eq!(
                handler.events,
                [
                    PlatformEvent::Resized {
                        window: WindowId::new(1),
                        metrics: first,
                    },
                    PlatformEvent::FocusChanged {
                        window: WindowId::new(1),
                        focused: true,
                    },
                    PlatformEvent::Resized {
                        window: WindowId::new(1),
                        metrics: latest,
                    },
                ]
            );
        }

        #[test]
        fn committed_text_ids_are_unique_and_stop_before_wrapping() {
            let mut handler = WakeRecorder::default();
            let mut application = NativeApplication {
                handler: &mut handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: false,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 41,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };

            assert_eq!(application.allocate_text_input_commit_id(), Some(41));
            assert_eq!(application.allocate_text_input_commit_id(), Some(42));
            application.next_text_input_commit_id = u64::MAX;
            assert_eq!(application.allocate_text_input_commit_id(), None);
            assert_eq!(application.allocate_text_input_commit_id(), None);
        }

        #[test]
        fn committed_text_is_split_into_complete_bounded_utf8_chunks() {
            let text = "a界🦀".repeat(100);
            let chunks = committed_text_chunks(&text)
                .expect("text is within the native commit bound")
                .collect::<Vec<_>>();

            assert!(chunks.len() > 1);
            assert!(chunks.iter().all(|chunk| {
                !chunk.text.is_empty()
                    && chunk.text.as_str().len() <= INLINE_TEXT_INPUT_CAPACITY_BYTES
            }));
            assert!(chunks.iter().enumerate().all(|(index, chunk)| {
                chunk.index == index as u8 && usize::from(chunk.count) == chunks.len()
            }));
            assert_eq!(
                chunks
                    .iter()
                    .map(|chunk| chunk.text.as_str())
                    .collect::<String>(),
                text
            );
        }

        #[test]
        fn accessibility_set_value_requires_a_bounded_string_action_payload() {
            let request = |action, data| ActionRequest {
                action,
                target_tree: TreeId::ROOT,
                target_node: accesskit::NodeId(2),
                data,
            };

            assert_eq!(
                NativeApplication::accessibility_set_value_data(&request(
                    Action::SetValue,
                    Some(ActionData::Value("replacement".into())),
                )),
                Some("replacement")
            );
            assert_eq!(
                NativeApplication::accessibility_set_value_data(&request(
                    Action::SetValue,
                    Some(ActionData::Value(String::new().into())),
                )),
                Some("")
            );
            assert_eq!(
                NativeApplication::accessibility_set_value_data(&request(
                    Action::SetValue,
                    Some(ActionData::NumericValue(1.0)),
                )),
                None
            );
            assert_eq!(
                NativeApplication::accessibility_set_value_data(&request(Action::Focus, None)),
                None
            );
            assert_eq!(
                NativeApplication::accessibility_set_value_data(&request(
                    Action::SetValue,
                    Some(ActionData::Value(
                        "x".repeat(MAX_PLATFORM_TEXT_COMMIT_BYTES + 1).into(),
                    )),
                )),
                None
            );
        }

        #[test]
        fn native_set_value_action_submits_ordered_value_chunks_to_the_page_queue() {
            let document = acro_html::parse(
                "<html><body><input id='value-target' type='text' value='Current value'></body></html>",
            )
            .expect("fixture parses");
            let target = document
                .node_ids()
                .find(|node| {
                    matches!(
                        document.node(*node).map(|node| node.kind()),
                        Some(acro_dom::NodeKind::Element(element))
                            if element.tag_name.eq_ignore_ascii_case("input")
                                && element.attributes.iter().any(|attribute| {
                                    attribute.name.eq_ignore_ascii_case("id")
                                        && attribute.value.as_ref() == "value-target"
                                })
                    )
                })
                .expect("fixture text input exists");
            let mut scene = Scene::default();
            scene.replace(&DisplayList {
                hit_test_items: vec![HitTestItem::Box {
                    node: target,
                    rect: Rect::new(0.0, 0.0, 160.0, 24.0),
                    clip_rect: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    border_radii: [CornerRadius::default(); 4],
                    border_radius_corners: CornerMask::ALL,
                    cursor: PointerCursor::Default,
                    pointer_enabled: true,
                }],
                ..DisplayList::default()
            });
            let snapshot = accessibility_snapshot(&scene, &document, None);
            assert_eq!(snapshot.items().len(), 1);
            assert_eq!(snapshot.items()[0].node, target);

            let generation = NavigationController::new("fixture://local").current_generation();
            let mut handler = SetValueQueueHandler {
                snapshot,
                target,
                queue: BrowserTaskQueue::new(generation),
            };
            let mut application = NativeApplication {
                handler: &mut handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: false,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 41,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };
            let value = "replacement".repeat(30);
            let request = ActionRequest {
                action: Action::SetValue,
                target_tree: TreeId::ROOT,
                target_node: AccessNodeId(2),
                data: Some(ActionData::Value(value.clone().into())),
            };

            assert!(application.dispatch_accessibility_action(&request));
            drop(application);

            let expected_chunks = value.len().div_ceil(INLINE_TEXT_INPUT_CAPACITY_BYTES);
            assert!(expected_chunks > 1);
            let mut reconstructed = String::new();
            for expected_index in 0..expected_chunks {
                let BrowserTaskPopOutcome::Task(task) = handler.queue.pop(generation) else {
                    panic!("all replacement chunks reach the page queue");
                };
                assert_eq!(task.generation(), generation);
                let BrowserTaskEvent::SetTextInputValue {
                    target: actual_target,
                    text,
                    commit_id,
                    chunk_index,
                    chunk_count,
                } = task.event()
                else {
                    panic!("the native value action submits only replacement tasks");
                };
                assert_eq!(actual_target, target);
                assert_eq!(commit_id, 41);
                assert_eq!(usize::from(chunk_index), expected_index);
                assert_eq!(usize::from(chunk_count), expected_chunks);
                reconstructed.push_str(text.as_str());
            }
            assert_eq!(reconstructed, value);
            assert_eq!(handler.queue.pop(generation), BrowserTaskPopOutcome::Empty);
        }

        #[test]
        fn maximum_committed_text_fits_the_task_queue_with_adversarial_utf8_boundaries() {
            let text = format!("{}{}", ("x".repeat(126) + "😀").repeat(61), "x".repeat(70));
            assert_eq!(text.len(), MAX_PLATFORM_TEXT_COMMIT_BYTES);

            let chunks = committed_text_chunks(&text)
                .expect("text is at the native commit bound")
                .collect::<Vec<_>>();

            assert!(chunks.len() <= 64);
            assert!(chunks.iter().enumerate().all(|(index, chunk)| {
                chunk.index == index as u8 && usize::from(chunk.count) == chunks.len()
            }));
            assert_eq!(
                chunks
                    .iter()
                    .map(|chunk| chunk.text.as_str())
                    .collect::<String>(),
                text
            );
        }

        #[test]
        fn oversized_committed_text_is_rejected_without_partial_chunks() {
            let text = "x".repeat(MAX_PLATFORM_TEXT_COMMIT_BYTES + 1);

            assert!(committed_text_chunks(&text).is_none());

            let chunk_pressure_witness = format!("{}xx", ("x".repeat(126) + "😀").repeat(63));
            assert_eq!(chunk_pressure_witness.len(), 8_192);
            assert!(committed_text_chunks(&chunk_pressure_witness).is_none());
        }

        #[test]
        fn clipboard_read_is_bounded_and_rejects_invalid_utf8_atomically() {
            let oversized = vec![b'x'; MAX_PLATFORM_TEXT_COMMIT_BYTES + 100];
            let mut reader = Cursor::new(oversized);
            assert!(matches!(
                read_bounded_clipboard_text(&mut reader),
                Ok(ClipboardRead::TooLarge)
            ));
            assert_eq!(
                reader.position(),
                (MAX_PLATFORM_TEXT_COMMIT_BYTES + 1) as u64
            );
            assert!(matches!(
                read_bounded_clipboard_text(Cursor::new(vec![b'x'; MAX_PLATFORM_TEXT_COMMIT_BYTES])),
                Ok(ClipboardRead::Text(text)) if text.len() == MAX_PLATFORM_TEXT_COMMIT_BYTES
            ));
            assert!(matches!(
                read_bounded_clipboard_text(Cursor::new(vec![0xff])),
                Ok(ClipboardRead::InvalidUtf8)
            ));
            assert!(matches!(
                read_bounded_clipboard_text(Cursor::new(b"Ready")),
                Ok(ClipboardRead::Text(text)) if text == "Ready"
            ));
        }

        #[test]
        fn clipboard_child_timeout_kills_and_reaps_a_stalled_reader() {
            let child = Command::new("/bin/sleep")
                .arg("5")
                .stdout(Stdio::piped())
                .spawn()
                .expect("sleep test child starts");
            let started = Instant::now();
            assert_eq!(
                read_bounded_clipboard_child(child, Duration::from_millis(50))
                    .expect_err("stalled clipboard child times out")
                    .kind(),
                std::io::ErrorKind::TimedOut
            );
            assert!(started.elapsed() < Duration::from_secs(1));
        }

        #[test]
        fn paste_submission_requires_page_permission_and_preserves_chunks() {
            let window = WindowId::new(7);
            let mut denied_handler = InputRecorder::default();
            let mut denied_application = NativeApplication {
                handler: &mut denied_handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: false,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 41,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };
            assert!(!denied_application.submit_clipboard_paste(window));
            assert_eq!(denied_application.next_text_input_commit_id, 41);
            drop(denied_application);
            assert!(denied_handler.events.is_empty());

            let mut allowed_handler = InputRecorder {
                paste_target: Some(PasteTargetToken::new(5, 2)),
                ..InputRecorder::default()
            };
            let text = "東京".repeat(80);
            let worker_text = text.clone();
            let worker =
                ClipboardPasteWorker::spawn(Arc::new(|| {}), move || Ok(Some(worker_text.clone())))
                    .expect("clipboard worker starts");
            let mut allowed_application = NativeApplication {
                handler: &mut allowed_handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: false,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 41,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: Some(worker),
            };
            assert!(allowed_application.submit_clipboard_paste(window));
            let deadline = Instant::now() + Duration::from_secs(1);
            while allowed_application.next_text_input_commit_id == 41 {
                allowed_application.dispatch_clipboard_paste_completions();
                assert!(Instant::now() < deadline, "clipboard result arrives");
                thread::yield_now();
            }
            assert_eq!(allowed_application.next_text_input_commit_id, 42);
            drop(allowed_application);
            let mut joined = String::new();
            for (index, event) in allowed_handler.events.iter().enumerate() {
                let PlatformEvent::PasteText {
                    window: event_window,
                    text,
                    commit_id,
                    chunk_index,
                    chunk_count,
                } = event
                else {
                    panic!("paste emits only bounded paste-text events");
                };
                assert_eq!(*event_window, window);
                assert_eq!(*commit_id, 41);
                assert_eq!(usize::from(*chunk_index), index);
                assert_eq!(usize::from(*chunk_count), allowed_handler.events.len());
                joined.push_str(text.as_str());
            }
            assert_eq!(joined, text);
        }

        #[test]
        fn clipboard_worker_does_not_block_submission_on_the_reader() {
            let (started_sender, started_receiver) = mpsc::sync_channel(1);
            let (release_sender, release_receiver) = mpsc::sync_channel(1);
            let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
            let wake_event_loop = Arc::new(move || {
                let _ = wake_sender.try_send(());
            });
            let worker = ClipboardPasteWorker::spawn(wake_event_loop, move || {
                started_sender
                    .send(())
                    .map_err(|_| std::io::Error::other("test reader start receiver closed"))?;
                let text = release_receiver
                    .recv()
                    .map_err(|_| std::io::Error::other("test reader release sender closed"))?;
                Ok(Some(text))
            })
            .expect("clipboard worker starts");
            let request = ClipboardPasteRequest {
                window: WindowId::new(7),
                target: PasteTargetToken::new(5, 2),
                input_revision: 0,
            };
            let (submitted_sender, submitted_receiver) = mpsc::sync_channel(1);
            let (completion_sender, completion_receiver) = mpsc::sync_channel(1);
            let submitter = thread::spawn(move || {
                let submitted = worker.try_submit(request);
                let _ = submitted_sender.send(submitted);
                let deadline = Instant::now() + Duration::from_secs(1);
                loop {
                    match worker.try_take_completion() {
                        Ok(completion) => {
                            let _ = completion_sender.send(completion);
                            break;
                        }
                        Err(TryRecvError::Empty) if Instant::now() < deadline => {
                            thread::yield_now();
                        }
                        Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
                    }
                }
            });

            started_receiver
                .recv_timeout(Duration::from_secs(1))
                .expect("reader runs on the clipboard worker");
            let submitted_before_release = submitted_receiver
                .recv_timeout(Duration::from_secs(1))
                .expect("submission returns while the reader is blocked");
            release_sender
                .send("clipboard text".to_owned())
                .expect("reader release is accepted");
            assert!(submitted_before_release);
            let completion = completion_receiver
                .recv_timeout(Duration::from_secs(1))
                .expect("reader completion is returned");
            assert_eq!(completion.request, request);
            assert_eq!(completion.text.as_deref(), Some("clipboard text"));
            wake_receiver
                .recv_timeout(Duration::from_secs(1))
                .expect("completion wakes the event loop");
            submitter.join().expect("clipboard submitter exits");
        }

        #[test]
        fn clipboard_completion_is_dropped_after_the_focused_target_changes() {
            let mut handler = InputRecorder {
                paste_target: Some(PasteTargetToken::new(6, 9)),
                ..InputRecorder::default()
            };
            let mut application = NativeApplication {
                handler: &mut handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: false,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 41,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };
            let completion = ClipboardPasteCompletion {
                request: ClipboardPasteRequest {
                    window: WindowId::new(7),
                    target: PasteTargetToken::new(5, 2),
                    input_revision: 0,
                },
                text: Some("stale paste".to_owned()),
            };

            application.dispatch_clipboard_paste_completion(completion);

            drop(application);
            assert!(handler.events.is_empty());
        }

        #[test]
        fn clipboard_completion_is_dropped_after_later_input() {
            let target = PasteTargetToken::new(5, 2);
            let mut handler = InputRecorder {
                paste_target: Some(target),
                ..InputRecorder::default()
            };
            let mut application = NativeApplication {
                handler: &mut handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: false,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 41,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };
            let completion = ClipboardPasteCompletion {
                request: ClipboardPasteRequest {
                    window: WindowId::new(7),
                    target,
                    input_revision: 0,
                },
                text: Some("stale paste".to_owned()),
            };

            application.advance_input_revision();
            application.dispatch_clipboard_paste_completion(completion);

            drop(application);
            assert!(handler.events.is_empty());
        }

        #[test]
        fn clipboard_completion_without_text_emits_only_a_paste_event() {
            let window = WindowId::new(7);
            let target = PasteTargetToken::new(5, 2);
            let mut handler = InputRecorder {
                paste_target: Some(target),
                ..InputRecorder::default()
            };
            let mut application = NativeApplication {
                handler: &mut handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: false,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 41,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };
            let completion = ClipboardPasteCompletion {
                request: ClipboardPasteRequest {
                    window,
                    target,
                    input_revision: 0,
                },
                text: None,
            };

            application.dispatch_clipboard_paste_completion(completion);

            drop(application);
            assert_eq!(handler.events, [PlatformEvent::Paste { window }]);
        }

        #[test]
        fn ime_commits_are_focus_gated_and_emit_one_bounded_ordered_transaction() {
            let window = WindowId::new(7);
            let text = format!("{}{}", ("x".repeat(126) + "😀").repeat(61), "x".repeat(70));
            assert_eq!(text.len(), MAX_PLATFORM_TEXT_COMMIT_BYTES);
            let mut unfocused_handler = InputRecorder::default();
            let mut unfocused_application = NativeApplication {
                handler: &mut unfocused_handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: false,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 41,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };

            unfocused_application.submit_ime_commit(window, &text);
            assert_eq!(unfocused_application.next_text_input_commit_id, 41);
            drop(unfocused_application);
            assert!(unfocused_handler.events.is_empty());

            let mut focused_handler = InputRecorder {
                ime_allowed: true,
                ..InputRecorder::default()
            };
            let oversized = "x".repeat(MAX_PLATFORM_TEXT_COMMIT_BYTES + 1);
            let mut focused_application = NativeApplication {
                handler: &mut focused_handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: true,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 41,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };

            focused_application.submit_ime_commit(window, &oversized);
            assert!(focused_application.handler.text_input_allowed());
            assert_eq!(focused_application.next_text_input_commit_id, 41);
            focused_application.submit_ime_commit(window, &text);
            assert_eq!(focused_application.next_text_input_commit_id, 42);
            drop(focused_application);

            assert!(!focused_handler.events.is_empty());
            assert!(focused_handler.events.len() <= 64);
            let mut joined = String::new();
            for (index, event) in focused_handler.events.iter().enumerate() {
                let PlatformEvent::TextInput {
                    window: event_window,
                    text: chunk,
                    commit_id,
                    chunk_index,
                    chunk_count,
                } = event
                else {
                    panic!("IME commit emits only committed-text events");
                };
                assert_eq!(*event_window, window);
                assert_eq!(*commit_id, 41);
                assert_eq!(usize::from(*chunk_index), index);
                assert_eq!(usize::from(*chunk_count), focused_handler.events.len());
                joined.push_str(chunk.as_str());
            }
            assert_eq!(joined, text);
        }

        #[test]
        fn ordinary_keyboard_text_reaches_editable_controls_without_treating_shortcuts_as_text() {
            let window = WindowId::new(7);
            let mut handler = InputRecorder {
                ime_allowed: true,
                editable_text: true,
                ..InputRecorder::default()
            };
            let mut application = NativeApplication {
                handler: &mut handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: true,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 41,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };

            application.submit_keyboard_text(window, "hello ");
            assert_eq!(application.input_revision, 1);
            drop(application);
            assert!(matches!(
                handler.events.as_slice(),
                [PlatformEvent::TextInput { text, commit_id: 41, .. }]
                    if text.as_str() == "hello "
            ));

            let mut application = NativeApplication {
                handler: &mut handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: true,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 42,
                input_revision: 1,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };
            application.pressed_modifiers.update(false, true, false);
            application.submit_keyboard_text(window, "c");
            application.submit_keyboard_text(window, "\r");
            assert_eq!(application.input_revision, 1);
            drop(application);
            assert_eq!(handler.events.len(), 1);
        }

        #[test]
        fn keyboard_space_does_not_typeahead_a_collapsed_select() {
            let window = WindowId::new(7);
            let mut handler = InputRecorder {
                ime_allowed: true,
                ..InputRecorder::default()
            };
            let mut application = NativeApplication {
                handler: &mut handler,
                window: None,
                accessibility: NativeAccessibilityState::default(),
                pending_resize: None,
                pointer_position: NativePointerPosition::default(),
                pressed_modifiers: PressedModifiers::default(),
                cursor_style: CursorStyle::Default,
                ime_allowed: true,
                window_error: None,
                pointer_diagnostics: false,
                next_text_input_commit_id: 41,
                input_revision: 0,
                primary_pointer_down: false,
                clipboard_paste_worker: None,
            };

            application.submit_keyboard_text(window, " ");

            assert_eq!(application.input_revision, 0);
            drop(application);
            assert!(handler.events.is_empty());
        }

        #[test]
        fn focus_loss_clears_modifier_state_before_the_next_key_event() {
            let mut modifiers = PressedModifiers::default();
            modifiers.update(true, true, true);
            assert_eq!(
                modifiers,
                PressedModifiers {
                    shift: true,
                    command_or_control: true,
                    alt: true,
                }
            );

            modifiers.focus_changed(false);

            assert_eq!(modifiers, PressedModifiers::default());
            modifiers.focus_changed(true);
            assert_eq!(modifiers, PressedModifiers::default());
            // A stale Command press must not turn an ordinary C key into Copy.
            assert_eq!(
                map_key(
                    PhysicalKey::Code(KeyCode::KeyC),
                    modifiers.command_or_control,
                    modifiers.alt,
                ),
                None
            );
            modifiers.update(false, true, false);
            assert_eq!(
                map_key(
                    PhysicalKey::Code(KeyCode::KeyC),
                    modifiers.command_or_control,
                    modifiers.alt,
                ),
                Some(KeyboardKey::Copy)
            );
        }

        #[test]
        fn pointer_down_event_preserves_shift_and_alt_modifiers() {
            let mut modifiers = PressedModifiers::default();
            modifiers.update(true, false, true);

            assert_eq!(
                modifiers.pointer_down_event(
                    WindowId::new(1),
                    PointerButton::Primary,
                    Point::new(12.0, 8.0),
                ),
                PlatformEvent::PointerDown {
                    window: WindowId::new(1),
                    button: PointerButton::Primary,
                    position: Point::new(12.0, 8.0),
                    shift: true,
                    alt: true,
                }
            );
        }

        #[test]
        fn pinch_delta_preserves_its_additive_magnification_value() {
            assert!(map_pinch_delta(f64::NAN).is_none());
            assert_eq!(map_pinch_delta(0.0), Some(0.0));
            assert_eq!(map_pinch_delta(0.1), Some(0.1));
            assert_eq!(map_pinch_delta(-0.1), Some(-0.1));
            assert!(map_pinch_delta(f64::MAX).is_none());
        }

        #[test]
        fn command_shortcuts_map_plus_minus_and_zero_to_zoom_keys() {
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::Equal), true, false),
                Some(KeyboardKey::ZoomIn)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::NumpadSubtract), true, false),
                Some(KeyboardKey::ZoomOut)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::Digit0), true, false),
                Some(KeyboardKey::ZoomReset)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::KeyL), true, false),
                Some(KeyboardKey::FocusAddress)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::KeyL), false, false),
                None
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::Equal), false, false),
                None
            );
        }

        #[test]
        fn key_up_event_snapshots_current_shift_state() {
            let window = WindowId::new(1);
            let key = KeyboardKey::ArrowUp;
            let mut modifiers = PressedModifiers::default();

            for shift in [false, true] {
                modifiers.update(shift, false, false);
                assert_eq!(
                    key_up_event(window, key, modifiers),
                    PlatformEvent::KeyUp { window, key, shift }
                );
            }
        }

        #[test]
        fn native_mouse_buttons_map_to_platform_buttons() {
            assert_eq!(map_button(MouseButton::Left), PointerButton::Primary);
            assert_eq!(map_button(MouseButton::Right), PointerButton::Secondary);
            assert_eq!(map_button(MouseButton::Middle), PointerButton::Middle);
            assert_eq!(map_button(MouseButton::Back), PointerButton::Other(4));
            assert_eq!(
                map_button(MouseButton::Other(300)),
                PointerButton::Other(255)
            );
        }

        #[test]
        fn native_scroll_deltas_are_normalized_to_document_offsets() {
            assert_eq!(
                map_scroll_delta(MouseScrollDelta::LineDelta(1.0, -2.0), 2.0),
                Point::new(-40.0, 80.0)
            );
            assert_eq!(
                map_scroll_delta(
                    MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(20.0, 40.0)),
                    2.0,
                ),
                Point::new(-10.0, -20.0)
            );
            assert_eq!(
                map_scroll_delta(
                    MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(20.0, 40.0)),
                    0.0,
                ),
                Point::new(-20.0, -40.0)
            );
        }

        #[test]
        fn physical_pointer_coordinates_convert_to_logical_points_once() {
            assert_eq!(
                logical_pointer_position(winit::dpi::PhysicalPosition::new(80.0, 40.0), 2.0,),
                Point::new(40.0, 20.0)
            );
            assert_eq!(
                logical_pointer_position(winit::dpi::PhysicalPosition::new(80.0, 40.0), 0.0,),
                Point::new(80.0, 40.0)
            );
        }

        #[test]
        fn pointer_diagnostics_keep_the_raw_sample_and_conversion_scale() {
            let mut pointer = NativePointerPosition::default();
            let missing = pointer.diagnostic_sample(2.0);
            assert_eq!(missing.physical_position, None);
            assert_eq!(missing.logical_position, Point::default());
            assert_eq!(missing.conversion_scale_factor, None);
            assert_eq!(missing.window_scale_factor, 2.0);

            let physical_position = winit::dpi::PhysicalPosition::new(80.0, 40.0);
            pointer.update(physical_position, 2.0, true);
            let same_scale = pointer.diagnostic_sample(2.0);
            assert_eq!(same_scale.physical_position, Some((80.0, 40.0)));
            assert_eq!(same_scale.logical_position, Point::new(40.0, 20.0));
            assert_eq!(same_scale.conversion_scale_factor, Some(2.0));

            let after_scale_change = pointer.diagnostic_sample(3.0);
            assert_eq!(after_scale_change.physical_position, Some((80.0, 40.0)));
            assert_eq!(after_scale_change.logical_position, Point::new(40.0, 20.0));
            assert_eq!(after_scale_change.conversion_scale_factor, Some(2.0));
            assert_eq!(after_scale_change.window_scale_factor, 3.0);

            pointer.update(physical_position, 2.0, false);
            let diagnostics_disabled = pointer.diagnostic_sample(2.0);
            assert_eq!(diagnostics_disabled.physical_position, None);
            assert_eq!(
                diagnostics_disabled.logical_position,
                Point::new(40.0, 20.0)
            );
            assert_eq!(diagnostics_disabled.conversion_scale_factor, None);
        }

        #[test]
        fn predefined_cursors_and_keyboard_inputs_have_platform_contract_values() {
            let cursor_cases = [
                (CursorStyle::Default, CursorIcon::Default),
                (CursorStyle::None, CursorIcon::Default),
                (CursorStyle::ContextMenu, CursorIcon::ContextMenu),
                (CursorStyle::Help, CursorIcon::Help),
                (CursorStyle::Link, CursorIcon::Pointer),
                (CursorStyle::Progress, CursorIcon::Progress),
                (CursorStyle::Wait, CursorIcon::Wait),
                (CursorStyle::Cell, CursorIcon::Cell),
                (CursorStyle::Crosshair, CursorIcon::Crosshair),
                (CursorStyle::Text, CursorIcon::Text),
                (CursorStyle::VerticalText, CursorIcon::VerticalText),
                (CursorStyle::Alias, CursorIcon::Alias),
                (CursorStyle::Copy, CursorIcon::Copy),
                (CursorStyle::Move, CursorIcon::Move),
                (CursorStyle::NoDrop, CursorIcon::NoDrop),
                (CursorStyle::NotAllowed, CursorIcon::NotAllowed),
                (CursorStyle::Grab, CursorIcon::Grab),
                (CursorStyle::Grabbing, CursorIcon::Grabbing),
                (CursorStyle::EResize, CursorIcon::EResize),
                (CursorStyle::NResize, CursorIcon::NResize),
                (CursorStyle::NeResize, CursorIcon::NeResize),
                (CursorStyle::NwResize, CursorIcon::NwResize),
                (CursorStyle::SResize, CursorIcon::SResize),
                (CursorStyle::SeResize, CursorIcon::SeResize),
                (CursorStyle::SwResize, CursorIcon::SwResize),
                (CursorStyle::WResize, CursorIcon::WResize),
                (CursorStyle::EwResize, CursorIcon::EwResize),
                (CursorStyle::NsResize, CursorIcon::NsResize),
                (CursorStyle::NeswResize, CursorIcon::NeswResize),
                (CursorStyle::NwseResize, CursorIcon::NwseResize),
                (CursorStyle::ColResize, CursorIcon::ColResize),
                (CursorStyle::RowResize, CursorIcon::RowResize),
                (CursorStyle::AllScroll, CursorIcon::AllScroll),
                (CursorStyle::ZoomIn, CursorIcon::ZoomIn),
                (CursorStyle::ZoomOut, CursorIcon::ZoomOut),
            ];
            for (style, expected_icon) in cursor_cases {
                assert_eq!(cursor_icon(style), expected_icon, "{style:?}");
            }
            assert!(!cursor_is_visible(CursorStyle::None));
            assert!(cursor_is_visible(CursorStyle::Default));
            assert!(cursor_is_visible(CursorStyle::Link));
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::Tab), false, false),
                Some(KeyboardKey::Tab)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::NumpadEnter), false, false),
                Some(KeyboardKey::Enter)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::Space), false, false),
                Some(KeyboardKey::Space)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::Escape), false, false),
                Some(KeyboardKey::Escape)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::Backspace), false, false),
                Some(KeyboardKey::Backspace)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::Delete), false, false),
                Some(KeyboardKey::Delete)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::Backspace), true, false),
                None,
                "Command/Control+Backspace has a different platform editing meaning"
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::Backspace), false, true),
                None,
                "Option/Alt+Backspace has a different platform editing meaning"
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::KeyC), true, false),
                Some(KeyboardKey::Copy)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::KeyV), true, false),
                Some(KeyboardKey::Paste)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::KeyA), true, false),
                Some(KeyboardKey::SelectAll)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::KeyR), true, false),
                Some(KeyboardKey::Reload)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::ArrowLeft), false, false),
                Some(KeyboardKey::ArrowLeft)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::BracketLeft), true, false),
                Some(KeyboardKey::Back)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::BracketRight), true, false),
                Some(KeyboardKey::Forward)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::ArrowDown), false, false),
                Some(KeyboardKey::ArrowDown)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::Home), false, false),
                Some(KeyboardKey::Home)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::End), false, false),
                Some(KeyboardKey::End)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::PageUp), false, false),
                Some(KeyboardKey::PageUp)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::PageDown), false, false),
                Some(KeyboardKey::PageDown)
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::KeyC), false, false),
                None
            );
            assert_eq!(
                map_key(PhysicalKey::Code(KeyCode::KeyA), false, false),
                None
            );
            assert!(repeats_when_held(KeyboardKey::ArrowRight));
            assert!(repeats_when_held(KeyboardKey::PageUp));
            assert!(repeats_when_held(KeyboardKey::PageDown));
            assert!(repeats_when_held(KeyboardKey::Backspace));
            assert!(repeats_when_held(KeyboardKey::Delete));
            assert!(!repeats_when_held(KeyboardKey::Tab));
            assert!(!repeats_when_held(KeyboardKey::Enter));
            assert!(!repeats_when_held(KeyboardKey::Space));
            assert!(!repeats_when_held(KeyboardKey::Back));
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos::Error as MacApplicationError;

#[cfg(target_os = "macos")]
pub use macos::{MacPointerSample, MacWindowHandler, PasteTargetToken};

#[cfg(target_os = "macos")]
pub use winit::window::Window as MacWindow;

#[cfg(not(target_os = "macos"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MacApplicationError;

#[cfg(not(target_os = "macos"))]
impl std::fmt::Display for MacApplicationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the native window backend is only available on macOS")
    }
}

#[cfg(not(target_os = "macos"))]
impl std::error::Error for MacApplicationError {}

#[cfg(not(target_os = "macos"))]
impl PlatformApplication for MacApplication {
    type Error = MacApplicationError;

    fn run(self, _handler: &mut dyn ApplicationHandler) -> Result<(), Self::Error> {
        Err(MacApplicationError)
    }
}
