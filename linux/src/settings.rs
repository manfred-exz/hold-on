use crate::config::{AppLanguage, PHONE_SOURCE, PickerStyle};
use crate::controller::{Controller, EvdevStatus, TrayState};
use crate::mpris::{Rgba, format_app_name, same_source, source_id};
use crate::render::canvas::{Canvas, FontSpec, HAlign, RectF, TextEngine};
use crate::strings::Strings;
use softbuffer::{Context, Surface};
use std::num::NonZeroU32;
use std::sync::Arc;
use tiny_skia::Pixmap;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window};

const WIDTH: f32 = 552.;
const HEIGHT: f32 = 548.;
const GOLD: Rgba = Rgba::rgb(242, 192, 113);
const WHITE: Rgba = Rgba::rgb(243, 243, 245);
const MUTED: Rgba = Rgba::rgb(173, 175, 186);
const PANEL: Rgba = Rgba::rgb(37, 38, 45);
const BG: Rgba = Rgba::rgb(23, 24, 29);
const VISIBLE: usize = 6;

#[derive(Clone)]
enum Action {
    Tab(bool),
    Theme(PickerStyle),
    Language(AppLanguage),
    Single,
    Double,
    First,
    Login,
    Listener,
    Grab,
    Setup,
    Exclude(String, bool),
    Page(isize),
}

pub struct Settings {
    pub window: Arc<Window>,
    surface: Surface<Arc<Window>, Arc<Window>>,
    sources: bool,
    offset: usize,
    cursor: Option<PhysicalPosition<f32>>,
    focus: Option<usize>,
    hits: Vec<(RectF, Action)>,
}

impl Settings {
    pub fn new(events: &ActiveEventLoop) -> Option<Self> {
        let attrs = Window::default_attributes()
            .with_title("HoldOn")
            .with_inner_size(LogicalSize::new(WIDTH, HEIGHT))
            .with_resizable(false);
        let window = Arc::new(events.create_window(attrs).ok()?);
        let context = Context::new(window.clone()).ok()?;
        let surface = Surface::new(&context, window.clone()).ok()?;
        window.request_redraw();
        Some(Self {
            window,
            surface,
            sources: false,
            offset: 0,
            cursor: None,
            focus: None,
            hits: vec![],
        })
    }

    fn hovered(&self) -> Option<usize> {
        let p = self.cursor?;
        self.hits.iter().position(|(r, _)| r.contains(p.x, p.y))
    }

    fn activate(&mut self, index: usize, ctrl: &Controller, rt: &tokio::runtime::Handle) {
        let Some((_, action)) = self.hits.get(index).cloned() else {
            return;
        };
        match action {
            Action::Tab(tab) => {
                self.sources = tab;
                self.offset = 0;
            }
            Action::Page(delta) => {
                self.offset = self.offset.saturating_add_signed(delta);
            }
            _ => {
                let c = ctrl.clone();
                rt.spawn(async move {
                    match action {
                        Action::Theme(t) => c.set_picker_style(t).await,
                        Action::Language(l) => c.set_language(l).await,
                        Action::Single => c.toggle_single_playback().await,
                        Action::Double => c.toggle_double_tap_source().await,
                        Action::First => c.toggle_playing_first().await,
                        Action::Login => c.toggle_autostart().await,
                        Action::Listener => c.toggle_evdev().await,
                        Action::Grab => c.toggle_evdev_grab().await,
                        Action::Setup => c.setup_evdev_from_tray().await,
                        Action::Exclude(id, skip) => c.set_excluded(id, skip).await,
                        _ => unreachable!(),
                    }
                });
            }
        }
        self.window.request_redraw();
    }

    /// Returns true when only the settings window should close.
    pub fn handle(
        &mut self,
        event: WindowEvent,
        ctrl: &Controller,
        rt: &tokio::runtime::Handle,
        text: &mut TextEngine,
    ) -> bool {
        match event {
            WindowEvent::CloseRequested => return true,
            WindowEvent::RedrawRequested => self.paint(ctrl.settings_state(), text),
            WindowEvent::ScaleFactorChanged { .. } => {
                self.cursor = None;
                self.hits.clear();
                self.window.set_cursor(CursorIcon::Default);
                self.window.request_redraw();
            }
            WindowEvent::Resized(_) => self.window.request_redraw(),
            WindowEvent::CursorMoved { position, .. } => {
                // Hit regions are already scaled to physical pixels by Ui::rect.
                let old = self.hovered();
                self.cursor = Some(position.cast());
                if old != self.hovered() {
                    self.window.set_cursor(if self.hovered().is_some() {
                        CursorIcon::Pointer
                    } else {
                        CursorIcon::Default
                    });
                    self.window.request_redraw();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor = None;
                self.window.request_redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                if self.focus.take().is_some() {
                    self.window.request_redraw();
                }
                if let Some(i) = self.hovered() {
                    self.activate(i, ctrl, rt);
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.sources => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                self.offset = self.offset.saturating_add_signed(-y.signum() as isize);
                self.window.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                let n = self.hits.len().max(1);
                match event.logical_key {
                    Key::Named(NamedKey::Escape) => return true,
                    Key::Named(NamedKey::Tab | NamedKey::ArrowDown | NamedKey::ArrowRight) => {
                        self.focus = Some(self.focus.map_or(0, |i| (i + 1) % n))
                    }
                    Key::Named(NamedKey::ArrowUp | NamedKey::ArrowLeft) => {
                        self.focus = Some((self.focus.unwrap_or(0) + n - 1) % n)
                    }
                    Key::Named(NamedKey::Enter | NamedKey::Space) => {
                        if let Some(i) = self.focus {
                            self.activate(i, ctrl, rt)
                        }
                    }
                    _ => {}
                }
                self.window.request_redraw();
            }
            _ => {}
        }
        false
    }

    fn paint(&mut self, state: TrayState, text: &mut TextEngine) {
        let size = self.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        let scale = self.window.scale_factor() as f32;
        let Some(mut pix) = Pixmap::new(w.get(), h.get()) else {
            return;
        };
        let s = Strings::for_lang(state.config.language);
        self.window.set_title(&format!("HoldOn · {}", s.settings()));
        self.hits.clear();
        let mut ui = Ui {
            canvas: Canvas::new(&mut pix, text),
            scale,
            hits: &mut self.hits,
            cursor: self.cursor,
            focus: self.focus,
        };
        ui.canvas.fill_rect(ui.rect(0., 0., WIDTH, HEIGHT), BG);
        ui.canvas
            .draw_mini_vinyl_emblem(ui.rect(24., 20., 36., 36.));
        ui.label(
            "HoldOn",
            ui.rect(70., 15., 125., 46.),
            16.,
            true,
            WHITE,
            HAlign::Left,
        );
        for (i, name) in [
            s.t("常规", "General"),
            s.t("播放器黑名单", "Ignored players"),
        ]
        .iter()
        .enumerate()
        {
            let r = ui.rect(230. + i as f32 * 150., 19., 148., 38.);
            let active = self.sources == (i == 1);
            ui.button(r, Action::Tab(i == 1), active);
            ui.label(
                name,
                r,
                11.,
                true,
                if active { GOLD } else { MUTED },
                HAlign::Center,
            );
        }
        if self.sources {
            ui.players(&state, s, &mut self.offset)
        } else {
            ui.general(&state, s)
        }
        if self.surface.resize(w, h).is_err() {
            return;
        }
        let Ok(mut buffer) = self.surface.buffer_mut() else {
            return;
        };
        for (dst, px) in buffer.iter_mut().zip(pix.data().chunks_exact(4)) {
            *dst = u32::from_be_bytes([0, px[0], px[1], px[2]]);
        }
        let _ = buffer.present();
    }
}

struct Ui<'a, 'b> {
    canvas: Canvas<'a>,
    scale: f32,
    hits: &'b mut Vec<(RectF, Action)>,
    cursor: Option<PhysicalPosition<f32>>,
    focus: Option<usize>,
}

impl Ui<'_, '_> {
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> RectF {
        let k = self.scale;
        RectF::new(x * k, y * k, w * k, h * k)
    }
    fn label(&mut self, t: &str, r: RectF, size: f32, bold: bool, c: Rgba, align: HAlign) {
        self.canvas
            .draw_text_single(t, FontSpec::ui(size, bold, self.scale), r, c, align, true)
    }
    fn button(&mut self, r: RectF, action: Action, active: bool) {
        let hovered = self.cursor.is_some_and(|p| r.contains(p.x, p.y));
        let bg = if hovered {
            Rgba::rgb(57, 57, 64)
        } else if active {
            Rgba::rgb(64, 52, 40)
        } else {
            PANEL
        };
        self.canvas.fill_rounded_rect(r, 8. * self.scale, bg);
        if self.focus == Some(self.hits.len()) {
            self.canvas
                .stroke_rounded_rect(r, 8. * self.scale, 2. * self.scale, GOLD);
        }
        self.hits.push((r, action));
    }
    fn switch(&mut self, y: f32, on: bool) {
        self.canvas.fill_rounded_rect(
            self.rect(472., y - 10., 38., 20.),
            10. * self.scale,
            if on { GOLD } else { Rgba::rgb(90, 92, 102) },
        );
        self.canvas.fill_ellipse(
            self.rect(if on { 493. } else { 475. }, y - 7., 14., 14.),
            if on { BG } else { WHITE },
        );
    }
    fn general(&mut self, state: &TrayState, s: Strings) {
        let cfg = &state.config;
        let lang = AppLanguage::ALL
            .iter()
            .position(|l| *l == cfg.language)
            .unwrap_or(0);
        let language = [
            s.language_auto(),
            s.language_english(),
            s.language_chinese(),
        ][lang];
        let rows = [
            (
                s.theme_menu(),
                Action::Theme(cfg.picker_style.next()),
                Some(s.style_name(cfg.picker_style)),
                false,
            ),
            (
                s.language_menu(),
                Action::Language(AppLanguage::ALL[(lang + 1) % 3]),
                Some(language),
                false,
            ),
            (s.start_on_login(), Action::Login, None, state.autostart),
            (
                s.single_playback(),
                Action::Single,
                None,
                cfg.single_playback,
            ),
            (
                s.double_tap_source(),
                Action::Double,
                None,
                cfg.double_tap_next_source,
            ),
            (s.playing_first(), Action::First, None, cfg.playing_first),
            (
                s.evdev_listener(),
                Action::Listener,
                None,
                cfg.evdev_enabled,
            ),
            (s.evdev_grab_mode(), Action::Grab, None, cfg.evdev_grab),
        ];
        for (i, (label, action, value, on)) in rows.into_iter().enumerate() {
            let y = 78. + i as f32 * 48. + (i / 3) as f32 * 10.;
            self.button(self.rect(24., y, 504., 44.), action, false);
            self.label(
                label,
                self.rect(40., y, 420., 44.),
                11.,
                false,
                WHITE,
                HAlign::Left,
            );
            if let Some(value) = value {
                self.label(
                    &format!("{value}   ›"),
                    self.rect(262., y, 248., 44.),
                    11.,
                    true,
                    GOLD,
                    HAlign::Right,
                )
            } else {
                self.switch(y + 22., on)
            }
        }
        let status = match state.evdev_status {
            EvdevStatus::Active(n) => s.evdev_status_active(n),
            EvdevStatus::NoPermission => s.evdev_status_no_permission().into(),
            EvdevStatus::NoDevices => s.evdev_status_no_devices().into(),
            EvdevStatus::Disabled => s.evdev_status_disabled().into(),
        };
        self.label(
            &status,
            self.rect(26., 490., 290., 36.),
            10.,
            false,
            MUTED,
            HAlign::Left,
        );
        let r = self.rect(319., 490., 209., 36.);
        self.button(r, Action::Setup, true);
        self.label(s.setup_evdev_action(), r, 10., true, GOLD, HAlign::Center);
    }
    fn players(&mut self, state: &TrayState, s: Strings, offset: &mut usize) {
        self.label(
            s.t(
                "打开开关即可忽略该来源。",
                "Turn on a switch to ignore that player.",
            ),
            self.rect(26., 74., 504., 26.),
            12.,
            true,
            WHITE,
            HAlign::Left,
        );
        self.label(
            s.t(
                "忽略的播放器不参与播控、切源或自动暂停。",
                "Ignored players stay out of the picker and never trigger auto-pause.",
            ),
            self.rect(26., 101., 504., 26.),
            10.,
            false,
            MUTED,
            HAlign::Left,
        );
        let mut ids = state.sources.clone();
        ids.extend(state.config.blacklist.iter().map(|r| source_id(r)));
        ids.push(PHONE_SOURCE.into());
        ids.sort_by_key(|id| (id != PHONE_SOURCE, id.clone()));
        ids.dedup();
        *offset = (*offset).min(ids.len().saturating_sub(VISIBLE));
        for (i, id) in ids.iter().skip(*offset).take(VISIBLE).enumerate() {
            let y = 140. + i as f32 * 57.;
            let ignored = state.config.blacklist.iter().any(|r| same_source(r, id));
            let online = state.sources.contains(id);
            let name = if id == PHONE_SOURCE {
                s.t("NectarLink · 手机媒体", "NectarLink · Phone media")
                    .to_string()
            } else {
                format_app_name(id, None, state.config.language.is_english())
            };
            self.button(
                self.rect(24., y, 504., 53.),
                Action::Exclude(id.clone(), !ignored),
                false,
            );
            self.label(
                &name,
                self.rect(40., y + 3., 328., 24.),
                11.,
                true,
                WHITE,
                HAlign::Left,
            );
            self.label(
                id,
                self.rect(40., y + 26., 328., 22.),
                9.5,
                false,
                MUTED,
                HAlign::Left,
            );
            self.label(
                if online {
                    s.t("在线", "Online")
                } else {
                    s.t("离线", "Offline")
                },
                self.rect(372., y, 82., 53.),
                10.,
                false,
                MUTED,
                HAlign::Right,
            );
            self.switch(y + 26., ignored);
        }
        let count = format!(
            "{}–{} / {}",
            *offset + 1,
            (*offset + VISIBLE).min(ids.len()),
            ids.len()
        );
        self.label(
            &count,
            self.rect(26., 490., 195., 36.),
            10.,
            false,
            MUTED,
            HAlign::Left,
        );
        for (next, label) in [
            (false, s.t("上一页", "Previous")),
            (true, s.t("下一页", "Next")),
        ] {
            let available = if next {
                *offset + VISIBLE < ids.len()
            } else {
                *offset > 0
            };
            if available {
                let r = self.rect(if next { 422. } else { 312. }, 490., 106., 36.);
                self.button(
                    r,
                    Action::Page(if next {
                        VISIBLE as isize
                    } else {
                        -(VISIBLE as isize)
                    }),
                    false,
                );
                self.label(label, r, 10., true, WHITE, HAlign::Center);
            }
        }
    }
}
