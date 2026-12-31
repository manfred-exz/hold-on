use crate::config::{AppLanguage, PickerStyle};
use crate::controller::{Controller, UiCommand};
use crate::mpris::{MediaChoice, SessionId};
use crate::render::canvas::{Canvas, RectF, TextEngine};
use crate::render::themes::PickerRenderState;
use crate::strings::Strings;
use softbuffer::{Context as SbContext, Surface as SbSurface};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window, WindowAttributes, WindowId, WindowLevel};

const ANIM_INTERVAL: Duration = Duration::from_millis(70);
const FOCUS_DISMISS_GRACE: Duration = Duration::from_millis(250);

struct OpenPickerWindow {
    window: Arc<Window>,
    _sb_ctx: SbContext<Arc<Window>>,
    surface: SbSurface<Arc<Window>, Arc<Window>>,
    pixmap: Option<Pixmap>,

    style: PickerStyle,
    language: AppLanguage,
    locked_session: Option<SessionId>,
    choices: Vec<MediaChoice>,
    status_message: Option<String>,
    is_loading: bool,
    selected_index: Option<usize>,
    hovered_index: Option<usize>,
    style_button_hovered: bool,
    scroll_offset: usize,
    animation_tick: u32,
    next_anim_at: Instant,
    opened_at: Instant,
    request_id: u64,
    cursor_pos: Option<(f32, f32)>,
    resize_retries: u8,
}

impl OpenPickerWindow {
    fn desired_logical_size(&self) -> (u32, u32) {
        self.style
            .measure_logical_size(self.choices.len(), self.status_message.is_some())
    }
    fn should_animate(&self) -> bool {
        self.is_loading || self.choices.iter().any(|c| c.playing)
    }

    fn ensure_selection_visible(&mut self) {
        let cap = self.style.max_visible_items();
        if self.choices.len() <= cap {
            self.scroll_offset = 0;
            return;
        }
        if let Some(sel) = self.selected_index {
            if sel < self.scroll_offset {
                self.scroll_offset = sel;
            } else if sel >= self.scroll_offset + cap {
                self.scroll_offset = sel + 1 - cap;
            }
        }
        let max_off = self.choices.len().saturating_sub(cap);
        self.scroll_offset = self.scroll_offset.min(max_off);
    }

    fn move_selection(&mut self, delta: isize) {
        if self.choices.is_empty() {
            return;
        }
        let cur = self.selected_index.unwrap_or(0) as isize;
        let next = (cur + delta).clamp(0, (self.choices.len() - 1) as isize) as usize;
        if self.selected_index != Some(next) {
            self.selected_index = Some(next);
            self.ensure_selection_visible();
            self.window.request_redraw();
        }
    }

    fn resize_to_fit(&mut self) {
        let (w, h) = self.desired_logical_size();
        let target = LogicalSize::new(w, h);
        self.resize_retries = 0;
        // Unlock min/max constraints first so Wayland compositors (e.g. Mutter) do not
        // clamp request_inner_size() to previous fixed dimensions.
        self.window.set_min_inner_size(None::<LogicalSize<u32>>);
        self.window.set_max_inner_size(None::<LogicalSize<u32>>);
        let _ = self.window.request_inner_size(target);
        self.window.set_min_inner_size(Some(target));
        self.window.set_max_inner_size(Some(target));
        center_window_if_supported(&self.window, w, h);
    }

    fn apply_choices(
        &mut self,
        choices: Vec<MediaChoice>,
        playing_first: bool,
        preferred: Option<SessionId>,
        locked: Option<SessionId>,
    ) {
        self.locked_session = locked;
        let mut ordered = Vec::with_capacity(choices.len());
        if playing_first {
            for c in &choices {
                if c.playing {
                    ordered.push(c.clone());
                }
            }
        }
        for c in choices {
            if !playing_first || !c.playing {
                ordered.push(c);
            }
        }
        self.choices = ordered;
        self.hovered_index = None;
        self.scroll_offset = 0;

        if self.choices.is_empty() {
            let strings = Strings::for_lang(self.language);
            self.status_message = Some(strings.no_media_sessions().to_string());
            self.is_loading = false;
            self.selected_index = None;
        } else {
            self.status_message = None;
            self.is_loading = false;
            let sel = preferred
                .as_ref()
                .and_then(|pref| self.choices.iter().position(|c| &c.session == pref))
                .unwrap_or(0);
            self.selected_index = Some(sel);
            self.ensure_selection_visible();
        }
        self.next_anim_at = Instant::now() + ANIM_INTERVAL;
    }

    fn render_state(&self) -> PickerRenderState<'_> {
        PickerRenderState {
            choices: &self.choices,
            selected_index: self.selected_index,
            hovered_index: self.hovered_index,
            style_button_hovered: self.style_button_hovered,
            scroll_offset: self.scroll_offset,
            locked_session: self.locked_session.as_ref(),
            status_message: self.status_message.as_deref(),
            is_loading: self.is_loading,
            animation_tick: self.animation_tick,
            strings: Strings::for_lang(self.language),
        }
    }

    fn paint(&mut self, text: &mut TextEngine) {
        let size = self.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        let scale = self.window.scale_factor() as f32;

        let need_new = self
            .pixmap
            .as_ref()
            .is_none_or(|p| p.width() != w.get() || p.height() != h.get());
        if need_new {
            self.pixmap = Pixmap::new(w.get(), h.get());
        }
        let Some(ref mut pixmap) = self.pixmap else {
            return;
        };

        let bounds = RectF::new(0.0, 0.0, w.get() as f32, h.get() as f32);
        let state = PickerRenderState {
            choices: &self.choices,
            selected_index: self.selected_index,
            hovered_index: self.hovered_index,
            style_button_hovered: self.style_button_hovered,
            scroll_offset: self.scroll_offset,
            locked_session: self.locked_session.as_ref(),
            status_message: self.status_message.as_deref(),
            is_loading: self.is_loading,
            animation_tick: self.animation_tick,
            strings: Strings::for_lang(self.language),
        };

        {
            let mut canvas = Canvas::new(pixmap, text);
            self.style.paint(&mut canvas, bounds, &state, scale);
        }

        if self.surface.resize(w, h).is_err() {
            return;
        }
        let Ok(mut buffer) = self.surface.buffer_mut() else {
            return;
        };

        let src = pixmap.data();
        for (dst, px) in buffer.iter_mut().zip(src.chunks_exact(4)) {
            *dst = ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32);
        }
        let _ = buffer.present();
    }
}

pub struct PickerApp {
    controller: Controller,
    runtime: tokio::runtime::Handle,
    text_engine: Option<TextEngine>,
    picker: Option<OpenPickerWindow>,
    settings: Option<crate::settings::Settings>,
}

impl PickerApp {
    pub fn run(
        event_loop: EventLoop<UiCommand>,
        controller: Controller,
        runtime: tokio::runtime::Handle,
    ) -> Result<(), String> {
        let mut app = Self {
            controller,
            runtime,
            text_engine: None,
            picker: None,
            settings: None,
        };
        event_loop
            .run_app(&mut app)
            .map_err(|e| format!("GUI event loop failed: {e}"))
    }

    #[allow(clippy::too_many_arguments)]
    fn open_picker(
        &mut self,
        event_loop: &ActiveEventLoop,
        request_id: u64,
        style: PickerStyle,
        language: AppLanguage,
        locked: Option<SessionId>,
        initial_choices: Option<Vec<MediaChoice>>,
        playing_first: bool,
        preferred: Option<SessionId>,
    ) {
        if self.picker.is_some() {
            return;
        }
        let strings = Strings::for_lang(language);
        let (w, h) = match &initial_choices {
            Some(list) if !list.is_empty() => style.measure_logical_size(list.len(), false),
            _ => style.measure_logical_size(0, true),
        };
        let initial = LogicalSize::new(w, h);
        let attrs = WindowAttributes::default()
            .with_title(strings.picker_window_title())
            .with_decorations(false)
            .with_min_inner_size(initial)
            .with_max_inner_size(initial)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_inner_size(initial);

        let Ok(raw_window) = event_loop.create_window(attrs) else {
            return;
        };
        let window = Arc::new(raw_window);
        center_window_if_supported(&window, w, h);

        let Ok(sb_ctx) = SbContext::new(window.clone()) else {
            return;
        };
        let Ok(surface) = SbSurface::new(&sb_ctx, window.clone()) else {
            return;
        };

        let mut win = OpenPickerWindow {
            window,
            _sb_ctx: sb_ctx,
            surface,
            pixmap: None,
            style,
            language,
            locked_session: locked.clone(),
            choices: Vec::new(),
            status_message: Some(strings.loading_sessions().to_string()),
            is_loading: true,
            selected_index: None,
            hovered_index: None,
            style_button_hovered: false,
            scroll_offset: 0,
            animation_tick: 0,
            next_anim_at: Instant::now() + ANIM_INTERVAL,
            opened_at: Instant::now(),
            request_id,
            cursor_pos: None,
            resize_retries: 0,
        };

        if let Some(choices) = initial_choices {
            win.apply_choices(choices, playing_first, preferred, locked);
        }

        win.window.request_redraw();
        self.picker = Some(win);
    }

    fn confirm_current(&mut self) {
        let Some(p) = &self.picker else { return };
        let Some(idx) = p.selected_index else { return };
        let Some(choice) = p.choices.get(idx).cloned() else {
            return;
        };
        let ctrl = self.controller.clone();
        self.runtime.spawn(async move {
            ctrl.confirm_choice(choice).await;
        });
    }

    fn cycle_theme(&self) {
        let ctrl = self.controller.clone();
        self.runtime.spawn(async move {
            ctrl.cycle_picker_style().await;
        });
    }
}

impl ApplicationHandler<UiCommand> for PickerApp {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        // Stay idle until user opens picker.
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UiCommand) {
        match event {
            UiCommand::OpenSettings => {
                if let Some(panel) = &self.settings {
                    panel.window.set_minimized(false);
                    panel.window.focus_window();
                } else {
                    self.settings = crate::settings::Settings::new(event_loop);
                }
            }
            UiCommand::RefreshSettings => {
                if let Some(panel) = &self.settings {
                    panel.window.request_redraw();
                }
            }
            UiCommand::OpenPicker {
                request_id,
                style,
                language,
                locked,
                initial_choices,
                playing_first,
                preferred,
            } => {
                self.open_picker(
                    event_loop,
                    request_id,
                    style,
                    language,
                    locked,
                    initial_choices,
                    playing_first,
                    preferred,
                );
            }
            UiCommand::PopulatePicker {
                request_id,
                choices,
                playing_first,
                preferred,
                locked,
            } => {
                let Some(p) = &mut self.picker else { return };
                if p.request_id != request_id {
                    return;
                }
                p.apply_choices(choices, playing_first, preferred, locked);
                p.resize_to_fit();
                p.window.request_redraw();
            }
            UiCommand::PickerMessage {
                request_id,
                message,
                loading,
            } => {
                let Some(p) = &mut self.picker else { return };
                if p.request_id != request_id {
                    return;
                }
                p.choices.clear();
                p.selected_index = None;
                p.hovered_index = None;
                p.scroll_offset = 0;
                p.status_message = Some(message);
                p.is_loading = loading;
                p.resize_to_fit();
                p.window.request_redraw();
            }
            UiCommand::ApplyStyle(style) => {
                let Some(p) = &mut self.picker else { return };
                p.style = style;
                p.hovered_index = None;
                p.style_button_hovered = false;
                p.ensure_selection_visible();
                p.resize_to_fit();
                p.window.request_redraw();
            }
            UiCommand::ApplyLanguage(lang) => {
                let Some(p) = &mut self.picker else { return };
                p.language = lang;
                let strings = Strings::for_lang(lang);
                p.window.set_title(strings.picker_window_title());
                p.window.request_redraw();
            }
            UiCommand::ClosePicker => {
                self.picker = None;
            }
            UiCommand::Quit => {
                self.picker = None;
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if let Some(panel) = &mut self.settings {
            if panel.window.id() == window_id {
                let text = self.text_engine.get_or_insert_with(TextEngine::new);
                if panel.handle(event, &self.controller, &self.runtime, text) {
                    self.settings = None;
                }
                return;
            }
        }
        let is_our_window = self
            .picker
            .as_ref()
            .is_some_and(|p| p.window.id() == window_id);
        if !is_our_window {
            return;
        }

        match event {
            WindowEvent::CloseRequested => {
                self.picker = None;
            }
            WindowEvent::Focused(false) => {
                if let Some(p) = &self.picker {
                    if p.opened_at.elapsed() >= FOCUS_DISMISS_GRACE {
                        self.picker = None;
                    }
                }
            }
            WindowEvent::Resized(new_size) => {
                if let Some(p) = &mut self.picker {
                    let (tw, th) = p.desired_logical_size();
                    let scale = p.window.scale_factor();
                    let actual: LogicalSize<u32> = new_size.to_logical(scale);
                    // Re-assert desired size if Mutter delivered a stale configure from a prior size.
                    if (actual.width != tw || actual.height != th) && p.resize_retries < 4 {
                        p.resize_retries += 1;
                        let target = LogicalSize::new(tw, th);
                        p.window.set_min_inner_size(None::<LogicalSize<u32>>);
                        p.window.set_max_inner_size(None::<LogicalSize<u32>>);
                        let _ = p.window.request_inner_size(target);
                        p.window.set_min_inner_size(Some(target));
                        p.window.set_max_inner_size(Some(target));
                    }
                    p.window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(p) = &self.picker {
                    p.window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                let text = self.text_engine.get_or_insert_with(TextEngine::new);
                if let Some(p) = &mut self.picker {
                    p.paint(text);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed {
                    return;
                }
                match event.logical_key {
                    Key::Named(NamedKey::ArrowUp) | Key::Named(NamedKey::ArrowLeft) => {
                        if let Some(p) = &mut self.picker {
                            p.move_selection(-1);
                        }
                    }
                    Key::Named(NamedKey::ArrowDown) | Key::Named(NamedKey::ArrowRight) => {
                        if let Some(p) = &mut self.picker {
                            p.move_selection(1);
                        }
                    }
                    Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Space) => {
                        self.confirm_current();
                    }
                    Key::Named(NamedKey::Escape) => {
                        self.picker = None;
                    }
                    Key::Named(NamedKey::Tab) => {
                        self.cycle_theme();
                    }
                    Key::Character(ref s) if s.eq_ignore_ascii_case("k") || s.eq_ignore_ascii_case("h") => {
                        if let Some(p) = &mut self.picker {
                            p.move_selection(-1);
                        }
                    }
                    Key::Character(ref s) if s.eq_ignore_ascii_case("j") || s.eq_ignore_ascii_case("l") => {
                        if let Some(p) = &mut self.picker {
                            p.move_selection(1);
                        }
                    }
                    _ => {}
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let text = self.text_engine.get_or_insert_with(TextEngine::new);
                if let Some(p) = &mut self.picker {
                    let px = position.x as f32;
                    let py = position.y as f32;
                    p.cursor_pos = Some((px, py));
                    let size = p.window.inner_size();
                    let bounds = RectF::new(0.0, 0.0, size.width as f32, size.height as f32);
                    let scale = p.window.scale_factor() as f32;
                    let strings = Strings::for_lang(p.language);
                    let on_style = p
                        .style
                        .style_button_rect(bounds, strings, text, scale)
                        .contains(px, py);
                    let hit = if on_style {
                        None
                    } else {
                        let rs = p.render_state();
                        p.style.hit_test(px, py, bounds, &rs, scale)
                    };
                    if hit != p.hovered_index || on_style != p.style_button_hovered {
                        p.hovered_index = hit;
                        p.style_button_hovered = on_style;
                        p.window.set_cursor(if on_style || hit.is_some() {
                            CursorIcon::Pointer
                        } else {
                            CursorIcon::Default
                        });
                        p.window.request_redraw();
                    }
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if let Some(p) = &mut self.picker {
                    p.cursor_pos = None;
                    if p.hovered_index.is_some() || p.style_button_hovered {
                        p.hovered_index = None;
                        p.style_button_hovered = false;
                        p.window.set_cursor(CursorIcon::Default);
                        p.window.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let Some((px, py)) = self.picker.as_ref().and_then(|p| p.cursor_pos) else {
                    return;
                };
                let (clicked_style, hit, already_selected) = {
                    let text = self.text_engine.get_or_insert_with(TextEngine::new);
                    let Some(p) = &self.picker else { return };
                    let size = p.window.inner_size();
                    let bounds = RectF::new(0.0, 0.0, size.width as f32, size.height as f32);
                    let scale = p.window.scale_factor() as f32;
                    let strings = Strings::for_lang(p.language);
                    let on_style = p
                        .style
                        .style_button_rect(bounds, strings, text, scale)
                        .contains(px, py);
                    let rs = p.render_state();
                    let hit = p.style.hit_test(px, py, bounds, &rs, scale);
                    (on_style, hit, hit.is_some() && hit == p.selected_index)
                };

                if clicked_style {
                    self.cycle_theme();
                } else if already_selected {
                    self.confirm_current();
                } else if let Some(idx) = hit {
                    if let Some(p) = &mut self.picker {
                        p.selected_index = Some(idx);
                        p.ensure_selection_visible();
                        p.window.request_redraw();
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, dy) => dy as f64,
                    MouseScrollDelta::PixelDelta(pos) => pos.y,
                };
                if y.abs() > 0.01 {
                    if let Some(p) = &mut self.picker {
                        p.move_selection(if y > 0.0 { -1 } else { 1 });
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(p) = &mut self.picker {
            if p.should_animate() {
                let now = Instant::now();
                if now >= p.next_anim_at {
                    p.animation_tick = p.animation_tick.wrapping_add(1);
                    p.next_anim_at = now + ANIM_INTERVAL;
                    p.window.request_redraw();
                }
                event_loop.set_control_flow(ControlFlow::WaitUntil(p.next_anim_at));
                return;
            }
        }
        event_loop.set_control_flow(ControlFlow::Wait);
    }
}

pub fn spawn_ui_bridge(
    mut ui_rx: tokio::sync::mpsc::UnboundedReceiver<UiCommand>,
    proxy: EventLoopProxy<UiCommand>,
) {
    tokio::spawn(async move {
        while let Some(cmd) = ui_rx.recv().await {
            if proxy.send_event(cmd).is_err() {
                break;
            }
        }
    });
}

fn center_window_if_supported(window: &Window, logical_w: u32, logical_h: u32) {
    let Some(monitor) = window.current_monitor().or_else(|| window.primary_monitor()) else {
        return;
    };
    let scale = monitor.scale_factor();
    let mon_pos = monitor.position();
    let mon_size = monitor.size();
    let win_w = (logical_w as f64 * scale).round() as i32;
    let win_h = (logical_h as f64 * scale).round() as i32;
    let x = mon_pos.x + ((mon_size.width as i32 - win_w) / 2).max(0);
    let y = mon_pos.y + ((mon_size.height as i32 - win_h) / 2).max(0);
    window.set_outer_position(PhysicalPosition::new(x, y));
}
