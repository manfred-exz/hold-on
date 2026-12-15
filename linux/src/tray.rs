use crate::config::{AppLanguage, PickerStyle};
use crate::controller::{Controller, EvdevStatus, TrayState};
use crate::strings::{Strings, truncate_chars};
use ksni::TrayMethods;
use ksni::menu::{CheckmarkItem, MenuItem, RadioGroup, RadioItem, StandardItem, SubMenu};
use std::path::PathBuf;
use std::time::Instant;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};
use tokio::sync::watch;

const ICON_NAME_UNLOCKED: &str = "holdon-vinyl";
const ICON_NAME_LOCKED: &str = "holdon-vinyl-locked";

struct HoldOnTray {
    controller: Controller,
    state: TrayState,
    runtime: tokio::runtime::Handle,
    icon_theme_dir: Option<String>,
    icon_unlocked: Vec<ksni::Icon>,
    icon_locked: Vec<ksni::Icon>,
}

impl ksni::Tray for HoldOnTray {
    /// Open the tray menu immediately on left-click (avoids GNOME AppIndicator's
    /// 400ms double-click wait when Activate is exported).
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "holdon".to_string()
    }

    fn title(&self) -> String {
        "HoldOn".to_string()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }

    fn icon_theme_path(&self) -> String {
        self.icon_theme_dir.clone().unwrap_or_default()
    }

    fn icon_name(&self) -> String {
        if self.icon_theme_dir.is_some() {
            if self.state.locked {
                ICON_NAME_LOCKED.to_string()
            } else {
                ICON_NAME_UNLOCKED.to_string()
            }
        } else {
            String::new()
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        if self.state.locked {
            self.icon_locked.clone()
        } else {
            self.icon_unlocked.clone()
        }
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let strings = Strings::for_lang(self.state.config.language);
        let desc = if self.state.locked {
            let label = self
                .state
                .selected_label
                .as_deref()
                .unwrap_or_else(|| strings.fallback_media_session());
            strings.tray_tooltip_locked(label)
        } else {
            strings.tray_tooltip_default().to_string()
        };
        ksni::ToolTip {
            title: "HoldOn".to_string(),
            description: desc,
            ..Default::default()
        }
    }

    /// Middle-click opens the floating Media Picker directly.
    fn secondary_activate(&mut self, _x: i32, _y: i32) {
        let ctrl = self.controller.clone();
        self.runtime.spawn(async move {
            ctrl.open_picker().await;
        });
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let strings = Strings::for_lang(self.state.config.language);

        let target_label = if self.state.locked {
            let lbl = self
                .state
                .selected_label
                .as_deref()
                .unwrap_or_else(|| strings.fallback_locked_media());
            strings.target_pinned(&truncate_chars(lbl, 26))
        } else if self.state.config.single_playback {
            if let Some(last) = self
                .state
                .last_played_label
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                strings.target_auto(&truncate_chars(last, 24))
            } else {
                strings.target_default().to_string()
            }
        } else {
            strings.target_default().to_string()
        };

        let evdev_status_label = match self.state.evdev_status {
            EvdevStatus::Active(n) => strings.evdev_status_active(n),
            EvdevStatus::NoPermission => strings.evdev_status_no_permission().to_string(),
            EvdevStatus::NoDevices => strings.evdev_status_no_devices().to_string(),
            EvdevStatus::Disabled => strings.evdev_status_disabled().to_string(),
        };

        let selected_style_idx = PickerStyle::ALL
            .iter()
            .position(|&s| s == self.state.config.picker_style)
            .unwrap_or(0);
        let style_options: Vec<RadioItem> = PickerStyle::ALL
            .iter()
            .map(|&style| RadioItem {
                label: strings.style_name(style).to_string(),
                ..Default::default()
            })
            .collect();

        let selected_lang_idx = AppLanguage::ALL
            .iter()
            .position(|&l| l == self.state.config.language)
            .unwrap_or(0);
        let lang_options = vec![
            RadioItem {
                label: strings.language_auto().to_string(),
                ..Default::default()
            },
            RadioItem {
                label: strings.language_english().to_string(),
                ..Default::default()
            },
            RadioItem {
                label: strings.language_chinese().to_string(),
                ..Default::default()
            },
        ];

        let mut items: Vec<MenuItem<Self>> = Vec::new();

        items.push(
            StandardItem {
                label: target_label,
                enabled: false,
                ..Default::default()
            }
            .into(),
        );

        if self.state.locked {
            items.push(
                StandardItem {
                    label: strings.clear_locked_target().to_string(),
                    activate: Box::new(|this: &mut Self| {
                        let ctrl = this.controller.clone();
                        this.runtime.spawn(async move {
                            ctrl.clear_selected_target().await;
                        });
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }

        items.push(MenuItem::Separator);

        items.push(
            StandardItem {
                label: strings.play_pause_now().to_string(),
                activate: Box::new(|this: &mut Self| {
                    let ctrl = this.controller.clone();
                    this.runtime.spawn(async move {
                        ctrl.handle_short_tap(Instant::now()).await;
                    });
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(
            StandardItem {
                label: strings.next_media_source().to_string(),
                activate: Box::new(|this: &mut Self| {
                    let ctrl = this.controller.clone();
                    this.runtime.spawn(async move {
                        let _ = ctrl.handle_next_source().await;
                    });
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(
            StandardItem {
                label: strings.open_media_picker().to_string(),
                activate: Box::new(|this: &mut Self| {
                    let ctrl = this.controller.clone();
                    this.runtime.spawn(async move {
                        ctrl.open_picker().await;
                    });
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(MenuItem::Separator);

        items.push(
            SubMenu {
                label: strings.theme_menu().to_string(),
                submenu: vec![
                    RadioGroup {
                        selected: selected_style_idx,
                        select: Box::new(|this: &mut Self, idx| {
                            if let Some(&style) = PickerStyle::ALL.get(idx) {
                                let ctrl = this.controller.clone();
                                this.runtime.spawn(async move {
                                    ctrl.set_picker_style(style).await;
                                });
                            }
                        }),
                        options: style_options,
                    }
                    .into(),
                ],
                ..Default::default()
            }
            .into(),
        );

        items.push(
            SubMenu {
                label: strings.language_menu().to_string(),
                submenu: vec![
                    RadioGroup {
                        selected: selected_lang_idx,
                        select: Box::new(|this: &mut Self, idx| {
                            if let Some(&lang) = AppLanguage::ALL.get(idx) {
                                let ctrl = this.controller.clone();
                                this.runtime.spawn(async move {
                                    ctrl.set_language(lang).await;
                                });
                            }
                        }),
                        options: lang_options,
                    }
                    .into(),
                ],
                ..Default::default()
            }
            .into(),
        );

        items.push(
            CheckmarkItem {
                label: strings.single_playback().to_string(),
                checked: self.state.config.single_playback,
                activate: Box::new(|this: &mut Self| {
                    let ctrl = this.controller.clone();
                    this.runtime.spawn(async move {
                        ctrl.toggle_single_playback().await;
                    });
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(
            CheckmarkItem {
                label: strings.double_tap_source().to_string(),
                checked: self.state.config.double_tap_next_source,
                activate: Box::new(|this: &mut Self| {
                    let ctrl = this.controller.clone();
                    this.runtime.spawn(async move {
                        ctrl.toggle_double_tap_source().await;
                    });
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(
            CheckmarkItem {
                label: strings.playing_first().to_string(),
                checked: self.state.config.playing_first,
                activate: Box::new(|this: &mut Self| {
                    let ctrl = this.controller.clone();
                    this.runtime.spawn(async move {
                        ctrl.toggle_playing_first().await;
                    });
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(
            CheckmarkItem {
                label: strings.evdev_listener().to_string(),
                checked: self.state.config.evdev_enabled,
                activate: Box::new(|this: &mut Self| {
                    let ctrl = this.controller.clone();
                    this.runtime.spawn(async move {
                        ctrl.toggle_evdev().await;
                    });
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(
            CheckmarkItem {
                label: strings.evdev_grab_mode().to_string(),
                checked: self.state.config.evdev_grab,
                enabled: self.state.config.evdev_enabled,
                activate: Box::new(|this: &mut Self| {
                    let ctrl = this.controller.clone();
                    this.runtime.spawn(async move {
                        ctrl.toggle_evdev_grab().await;
                    });
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(
            StandardItem {
                label: evdev_status_label,
                enabled: false,
                ..Default::default()
            }
            .into(),
        );

        if matches!(self.state.evdev_status, EvdevStatus::NoPermission) {
            items.push(
                StandardItem {
                    label: strings.setup_evdev_action().to_string(),
                    activate: Box::new(|this: &mut Self| {
                        let ctrl = this.controller.clone();
                        this.runtime.spawn(async move {
                            ctrl.setup_evdev_from_tray().await;
                        });
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }

        items.push(
            CheckmarkItem {
                label: strings.start_on_login().to_string(),
                checked: self.state.autostart,
                activate: Box::new(|this: &mut Self| {
                    let ctrl = this.controller.clone();
                    this.runtime.spawn(async move {
                        ctrl.toggle_autostart().await;
                    });
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(MenuItem::Separator);

        items.push(
            StandardItem {
                label: strings.exit_app().to_string(),
                activate: Box::new(|this: &mut Self| {
                    this.controller.request_quit();
                }),
                ..Default::default()
            }
            .into(),
        );

        items
    }
}

pub fn spawn_tray(controller: Controller, mut tray_rx: watch::Receiver<TrayState>) {
    tokio::spawn(async move {
        let initial = tray_rx.borrow_and_update().clone();
        let icon_theme_dir = write_runtime_icon_files();
        let sizes = [16, 20, 24, 32, 48, 64];
        let tray = HoldOnTray {
            controller,
            state: initial,
            runtime: tokio::runtime::Handle::current(),
            icon_theme_dir,
            icon_unlocked: sizes.iter().map(|&sz| render_vinyl_icon(sz, false)).collect(),
            icon_locked: sizes.iter().map(|&sz| render_vinyl_icon(sz, true)).collect(),
        };

        let handle = match tray.spawn().await {
            Ok(h) => h,
            Err(e) => {
                eprintln!(
                    "HoldOn: system tray unavailable ({e}); continuing in headless/CLI mode."
                );
                return;
            }
        };

        while tray_rx.changed().await.is_ok() {
            let next_state = tray_rx.borrow_and_update().clone();
            handle
                .update(move |tray| {
                    tray.state = next_state;
                })
                .await;
        }
    });
}

fn write_runtime_icon_files() -> Option<String> {
    let base_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("holdon-icons");
    std::fs::create_dir_all(&base_dir).ok()?;

    let unlocked_pix = build_vinyl_pixmap(64, false);
    let locked_pix = build_vinyl_pixmap(64, true);
    unlocked_pix
        .save_png(base_dir.join(format!("{ICON_NAME_UNLOCKED}.png")))
        .ok()?;
    locked_pix
        .save_png(base_dir.join(format!("{ICON_NAME_LOCKED}.png")))
        .ok()?;

    Some(base_dir.to_string_lossy().into_owned())
}

fn build_vinyl_pixmap(size: u32, locked: bool) -> Pixmap {
    let mut pixmap = Pixmap::new(size, size).expect("valid icon size");
    let sz = size as f32;
    let pad = (sz * 0.06).max(1.0);
    let d = sz - pad * 2.0;
    let cx = sz * 0.5;
    let cy = sz * 0.5;

    // Outer dark vinyl disc
    fill_circle(
        &mut pixmap,
        cx,
        cy,
        d * 0.5,
        Color::from_rgba8(24, 26, 33, 250),
    );

    // Subtle groove ring
    stroke_circle(
        &mut pixmap,
        cx,
        cy,
        d * 0.34,
        (sz * 0.035).max(0.8),
        Color::from_rgba8(255, 255, 255, 45),
    );

    // Rim ring (high contrast on both dark and light panels)
    let rim_color = if locked {
        Color::from_rgba8(244, 190, 84, 255)
    } else {
        Color::from_rgba8(240, 237, 230, 245)
    };
    let rim_w = (sz * 0.095).max(1.5);
    stroke_circle(&mut pixmap, cx, cy, (d - rim_w) * 0.5, rim_w, rim_color);

    // Center label
    let center_ratio = if locked { 0.50 } else { 0.38 };
    let cd = d * center_ratio;
    let center_color = if locked {
        Color::from_rgba8(244, 190, 84, 255)
    } else {
        Color::from_rgba8(242, 239, 232, 245)
    };
    fill_circle(&mut pixmap, cx, cy, cd * 0.5, center_color);

    if locked {
        let bar_w = (cd * 0.20).max(1.4);
        let bar_h = (cd * 0.52).max(3.0);
        let gap = (cd * 0.16).max(1.2);
        let x1 = cx - gap * 0.5 - bar_w;
        let x2 = cx + gap * 0.5;
        let y = cy - bar_h * 0.5;
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(18, 19, 24, 255));
        paint.anti_alias = true;
        if let Some(r1) = Rect::from_xywh(x1, y, bar_w, bar_h) {
            pixmap.fill_rect(r1, &paint, Transform::identity(), None);
        }
        if let Some(r2) = Rect::from_xywh(x2, y, bar_w, bar_h) {
            pixmap.fill_rect(r2, &paint, Transform::identity(), None);
        }
    } else {
        let hole = (d * 0.14).max(1.8);
        fill_circle(
            &mut pixmap,
            cx,
            cy,
            hole * 0.5,
            Color::from_rgba8(20, 22, 28, 255),
        );
    }

    pixmap
}

fn render_vinyl_icon(size: u32, locked: bool) -> ksni::Icon {
    let pixmap = build_vinyl_pixmap(size, locked);

    // Convert tiny-skia premultiplied RGBA -> unpremultiplied ARGB32 network byte order
    let raw = pixmap.data();
    let mut argb = Vec::with_capacity(raw.len());
    for px in raw.chunks_exact(4) {
        let a = px[3];
        if a == 0 {
            argb.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            argb.extend_from_slice(&[255, px[0], px[1], px[2]]);
        } else {
            let af = a as f32 / 255.0;
            let r = ((px[0] as f32 / af).round().clamp(0.0, 255.0)) as u8;
            let g = ((px[1] as f32 / af).round().clamp(0.0, 255.0)) as u8;
            let b = ((px[2] as f32 / af).round().clamp(0.0, 255.0)) as u8;
            argb.extend_from_slice(&[a, r, g, b]);
        }
    }

    ksni::Icon {
        width: size as i32,
        height: size as i32,
        data: argb,
    }
}

fn fill_circle(pixmap: &mut Pixmap, cx: f32, cy: f32, r: f32, color: Color) {
    let Some(path) = PathBuilder::from_circle(cx, cy, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn stroke_circle(pixmap: &mut Pixmap, cx: f32, cy: f32, r: f32, width: f32, color: Color) {
    let Some(path) = PathBuilder::from_circle(cx, cy, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = Stroke {
        width,
        ..Default::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}
