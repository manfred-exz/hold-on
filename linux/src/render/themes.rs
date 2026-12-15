use crate::config::PickerStyle;
use crate::mpris::{MediaChoice, Rgba, SessionId};
use crate::render::canvas::{Canvas, FontSpec, HAlign, RectF, TextEngine, VAlign};
use crate::strings::Strings;

pub struct PickerRenderState<'a> {
    pub choices: &'a [MediaChoice],
    pub selected_index: Option<usize>,
    pub hovered_index: Option<usize>,
    pub style_button_hovered: bool,
    pub scroll_offset: usize,
    pub locked_session: Option<&'a SessionId>,
    pub status_message: Option<&'a str>,
    pub is_loading: bool,
    pub animation_tick: u32,
    pub strings: Strings,
}

impl PickerStyle {
    pub fn max_visible_items(self) -> usize {
        match self {
            PickerStyle::MidnightVinyl => 5,
            PickerStyle::SwissMono => 6,
            PickerStyle::CoverFlow => 4,
            PickerStyle::HiFiVfd => 5,
            PickerStyle::SplitStage => 5,
        }
    }

    pub fn measure_logical_size(self, item_count: usize, has_message: bool) -> (u32, u32) {
        match self {
            PickerStyle::MidnightVinyl => {
                let count = item_count.clamp(1, 5) as u32;
                let body_h = if has_message {
                    156
                } else {
                    8 * 2 + count * 62 + count.saturating_sub(1) * 4
                };
                (476, 48 + body_h + 38)
            }
            PickerStyle::SwissMono => {
                let count = item_count.clamp(1, 6) as u32;
                let body_h = if has_message {
                    148
                } else {
                    6 * 2 + count * 54 + count.saturating_sub(1) * 2
                };
                (452, 42 + body_h + 35)
            }
            PickerStyle::CoverFlow => {
                if has_message {
                    return (460, 210);
                }
                let cols = item_count.clamp(1, 4) as u32;
                let calc_w = 24 * 2 + cols * 132 + cols.saturating_sub(1) * 14;
                (calc_w.max(520), 24 + 152 + 66 + 18)
            }
            PickerStyle::HiFiVfd => {
                let count = item_count.clamp(1, 5) as u32;
                let body_h = if has_message {
                    148
                } else {
                    8 * 2 + count * 54 + count.saturating_sub(1) * 4
                };
                (508, 7 * 2 + 38 + body_h + 34)
            }
            PickerStyle::SplitStage => {
                if has_message {
                    return (460, 204);
                }
                let count = item_count.clamp(1, 5) as u32;
                let rail_h = 42 + 6 * 2 + count * 48 + count.saturating_sub(1) * 4 + 34;
                (616, rail_h.max(292))
            }
        }
    }

    pub fn paint(
        self,
        c: &mut Canvas<'_>,
        bounds: RectF,
        state: &PickerRenderState<'_>,
        scale: f32,
    ) {
        match self {
            PickerStyle::MidnightVinyl => paint_midnight_vinyl(c, bounds, state, scale),
            PickerStyle::SwissMono => paint_swiss_mono(c, bounds, state, scale),
            PickerStyle::CoverFlow => paint_cover_flow(c, bounds, state, scale),
            PickerStyle::HiFiVfd => paint_hifi_vfd(c, bounds, state, scale),
            PickerStyle::SplitStage => paint_split_stage(c, bounds, state, scale),
        }
    }

    pub fn hit_test(
        self,
        px: f32,
        py: f32,
        bounds: RectF,
        state: &PickerRenderState<'_>,
        scale: f32,
    ) -> Option<usize> {
        if state.status_message.is_some() || state.choices.is_empty() {
            return None;
        }
        let max_vis = self.max_visible_items();
        let visible = state.choices.len().saturating_sub(state.scroll_offset).min(max_vis);
        match self {
            PickerStyle::MidnightVinyl => {
                for i in 0..visible {
                    if midnight_row_rect(bounds, i, scale).contains(px, py) {
                        return Some(state.scroll_offset + i);
                    }
                }
            }
            PickerStyle::SwissMono => {
                for i in 0..visible {
                    if swiss_row_rect(bounds, i, scale).contains(px, py) {
                        return Some(state.scroll_offset + i);
                    }
                }
            }
            PickerStyle::CoverFlow => {
                let start_x = cover_strip_start_x(bounds, visible, scale);
                for i in 0..visible {
                    if cover_slot_rect(start_x, i, scale).contains(px, py) {
                        return Some(state.scroll_offset + i);
                    }
                }
            }
            PickerStyle::HiFiVfd => {
                let pad = 7.0 * scale;
                let glass = RectF::new(
                    bounds.x + pad,
                    bounds.y + pad,
                    bounds.w - pad * 2.0,
                    bounds.h - pad * 2.0,
                );
                for i in 0..visible {
                    if vfd_row_rect(glass, i, scale).contains(px, py) {
                        return Some(state.scroll_offset + i);
                    }
                }
            }
            PickerStyle::SplitStage => {
                let left_w = 236.0 * scale;
                let right_rect = RectF::new(bounds.x + left_w, bounds.y, bounds.w - left_w, bounds.h);
                for i in 0..visible {
                    if split_row_rect(right_rect, i, scale).contains(px, py) {
                        return Some(state.scroll_offset + i);
                    }
                }
            }
        }
        None
    }

    pub fn style_button_rect(
        self,
        bounds: RectF,
        strings: Strings,
        text: &mut TextEngine,
        scale: f32,
    ) -> RectF {
        match self {
            PickerStyle::MidnightVinyl => midnight_style_btn_rect(bounds, strings, text, scale),
            PickerStyle::SwissMono => swiss_style_btn_rect(bounds, strings, text, scale),
            PickerStyle::CoverFlow => cover_style_btn_rect(bounds, strings, text, scale),
            PickerStyle::HiFiVfd => vfd_style_btn_rect(bounds, text, scale),
            PickerStyle::SplitStage => split_style_btn_rect(bounds, strings, text, scale),
        }
    }
}

/* ═══════════════════════════════════════════════════════════════════════
   STYLE C · MIDNIGHT VINYL (黑胶暗夜工作室)
   ═══════════════════════════════════════════════════════════════════════ */
fn midnight_row_rect(bounds: RectF, vis_idx: usize, s: f32) -> RectF {
    let pad_x = 10.0 * s;
    let y = 48.0 * s + 8.0 * s + vis_idx as f32 * (62.0 * s + 4.0 * s);
    RectF::new(bounds.x + pad_x, y, bounds.w - pad_x * 2.0, 62.0 * s)
}

fn midnight_style_btn_rect(
    bounds: RectF,
    strings: Strings,
    text: &mut TextEngine,
    s: f32,
) -> RectF {
    let foot_font = FontSpec::ui(8.0, false, s);
    let pad_x = 18.0 * s;
    let h = 18.0 * s;
    let arrow_w = text.measure_key_badge_width("↑↓", foot_font, h, s);
    let sel_w = text.measure_width(strings.hint_select(), foot_font) + 12.0 * s;
    let enter_w = text.measure_key_badge_width("Enter", foot_font, h, s);
    let tog_w = text.measure_width(strings.hint_toggle_and_lock(), foot_font) + 8.0 * s;
    let x = bounds.x + pad_x + arrow_w + 6.0 * s + sel_w + enter_w + 6.0 * s + tog_w + 6.0 * s;
    let w = text.measure_key_badge_width(strings.switch_style_button(), foot_font, h, s);
    let foot_y = bounds.bottom() - 38.0 * s;
    RectF::new(x, foot_y + (38.0 * s - h) * 0.5, w, h)
}

fn paint_midnight_vinyl(c: &mut Canvas<'_>, bounds: RectF, state: &PickerRenderState<'_>, s: f32) {
    let bg = Rgba::rgb(16, 17, 22);
    let outer_border = Rgba::rgb(48, 43, 35);
    let text_primary = Rgba::rgb(246, 243, 235);
    let text_muted = Rgba::rgb(150, 145, 136);
    let gold = Rgba::rgb(242, 184, 75);
    let gold_soft_fill = Rgba::rgba(242, 184, 75, 40);
    let gold_soft_border = Rgba::rgba(242, 184, 75, 92);
    let selected_bg = Rgba::rgb(29, 30, 37);
    let hover_bg = Rgba::rgb(23, 24, 30);
    let divider = Rgba::rgb(34, 33, 38);

    c.fill_rect(bounds, bg);

    let glow_color = state
        .selected_index
        .and_then(|i| state.choices.get(i))
        .map(|ch| ch.accent_color)
        .unwrap_or(gold);
    c.draw_ambient_glow(
        RectF::new(-60.0 * s, -75.0 * s, 340.0 * s, 230.0 * s),
        glow_color,
        68,
    );

    let title_font = FontSpec::ui(10.0, true, s);
    let sub_font = FontSpec::ui(8.5, false, s);
    let brand_font = FontSpec::ui(9.5, true, s);
    let badge_font = FontSpec::ui(8.0, true, s);
    let foot_font = FontSpec::ui(8.0, false, s);
    let monogram_font = FontSpec::ui(12.0, true, s);

    // Header
    let header_h = 48.0 * s;
    let footer_h = 38.0 * s;
    let pad_x = 18.0 * s;
    let emblem_sz = 20.0 * s;
    c.draw_mini_vinyl_emblem(RectF::new(
        pad_x,
        (header_h - emblem_sz) * 0.5 + 1.0 * s,
        emblem_sz,
        emblem_sz,
    ));
    c.draw_text_single(
        "HoldOn",
        brand_font,
        RectF::new(pad_x + emblem_sz + 9.0 * s, bounds.y, 140.0 * s, header_h),
        text_primary,
        HAlign::Left,
        false,
    );

    let right_caption = if state.choices.len() > 5 {
        state
            .strings
            .select_media_progress(state.selected_index.unwrap_or(0) + 1, state.choices.len())
    } else {
        state.strings.select_media_header().to_string()
    };
    c.draw_text_single(
        &right_caption,
        foot_font,
        RectF::new(bounds.right() - pad_x - 190.0 * s, bounds.y, 190.0 * s, header_h),
        text_muted,
        HAlign::Right,
        false,
    );

    // Body
    let body_top = header_h;
    let body_bottom = bounds.bottom() - footer_h;
    if let Some(msg) = state.status_message {
        let area = RectF::new(bounds.x, body_top, bounds.w, body_bottom - body_top);
        if state.is_loading {
            c.draw_spinner(
                area.x + area.w * 0.5,
                area.y + area.h * 0.5 - 16.0 * s,
                11.0 * s,
                Rgba::rgba(242, 184, 75, 45),
                gold,
                state.animation_tick,
            );
            c.draw_text_single(
                msg,
                title_font,
                RectF::new(
                    area.x + 20.0 * s,
                    area.y + area.h * 0.5 + 6.0 * s,
                    area.w - 40.0 * s,
                    28.0 * s,
                ),
                text_muted,
                HAlign::Center,
                false,
            );
        } else {
            c.draw_text_wrapped(
                msg,
                title_font,
                area.inflate(-20.0 * s, 0.0),
                text_muted,
                HAlign::Center,
                VAlign::Center,
            );
        }
    } else {
        c.set_clip(Some(RectF::new(bounds.x, body_top, bounds.w, (body_bottom - body_top).max(0.0))));
        let visible = state.choices.len().saturating_sub(state.scroll_offset).min(5);
        for i in 0..visible {
            let idx = state.scroll_offset + i;
            let choice = &state.choices[idx];
            let row = midnight_row_rect(bounds, i, s);
            let is_sel = state.selected_index == Some(idx);
            let is_hov = state.hovered_index == Some(idx);
            let is_locked = state.locked_session == Some(&choice.session);

            if is_sel {
                c.fill_rounded_rect(row, 11.0 * s, selected_bg);
                c.stroke_rounded_rect(row, 11.0 * s, 1.0, gold_soft_border);
            } else if is_hov {
                c.fill_rounded_rect(row, 11.0 * s, hover_bg);
            }

            let art_sz = 42.0 * s;
            let art_x = row.x + 11.0 * s;
            let art_y = row.y + (row.h - art_sz) * 0.5;
            if is_sel || choice.playing {
                draw_peeking_vinyl(c, art_x + art_sz * 0.24, art_y + 2.0 * s, art_sz - 4.0 * s);
            }
            let art_rect = RectF::new(art_x, art_y, art_sz, art_sz);
            c.draw_cover_art(choice, art_rect, 7.0 * s, monogram_font);
            c.stroke_rounded_rect(art_rect, 7.0 * s, 1.0, Rgba::rgba(255, 255, 255, 42));

            let mut right_cursor = row.right() - 12.0 * s;
            if choice.playing {
                let eq_w = 14.0 * s;
                let eq_h = 12.0 * s;
                c.draw_equalizer(
                    right_cursor - eq_w,
                    row.y + (row.h - eq_h) * 0.5,
                    eq_w,
                    eq_h,
                    gold,
                    state.animation_tick,
                );
                right_cursor -= eq_w + 10.0 * s;
            } else {
                let pw = 10.0 * s;
                let ph = 10.0 * s;
                let px = right_cursor - pw;
                let py = row.y + (row.h - ph) * 0.5;
                let pcol = Rgba::rgba(246, 243, 235, 95);
                c.fill_rect(RectF::new(px, py, 3.0 * s, ph), pcol);
                c.fill_rect(RectF::new(px + 6.0 * s, py, 3.0 * s, ph), pcol);
                right_cursor -= pw + 10.0 * s;
            }

            if is_locked {
                let lock_text = state.strings.locked();
                let bw = c.measure_width(lock_text, badge_font) + 14.0 * s;
                let bh = 20.0 * s;
                let badge = RectF::new(right_cursor - bw, row.y + (row.h - bh) * 0.5, bw, bh);
                c.fill_rounded_rect(badge, bh * 0.5, gold_soft_fill);
                c.stroke_rounded_rect(badge, bh * 0.5, 1.0, gold_soft_border);
                c.draw_text_single(lock_text, badge_font, badge, gold, HAlign::Center, false);
                right_cursor -= bw + 10.0 * s;
            }

            let text_left = art_x + art_sz + 18.0 * s;
            let text_w = (right_cursor - text_left).max(60.0 * s);
            c.draw_text_single(
                &choice.title,
                title_font,
                RectF::new(text_left, row.y + 9.0 * s, text_w, 23.0 * s),
                text_primary,
                HAlign::Left,
                true,
            );
            let sub = choice.subtitle();
            c.draw_text_single(
                &sub,
                sub_font,
                RectF::new(text_left, row.y + 32.0 * s, text_w, 20.0 * s),
                if is_sel { Rgba::rgb(186, 180, 168) } else { text_muted },
                HAlign::Left,
                true,
            );
        }
        c.set_clip(None);
    }

    // Footer
    let foot = RectF::new(bounds.x, body_bottom, bounds.w, footer_h);
    c.draw_line(bounds.x, foot.y, bounds.right(), foot.y, 1.0, divider);

    let key_h = 18.0 * s;
    let key_y = foot.y + (footer_h - key_h) * 0.5;
    let key_bg = Rgba::rgb(30, 31, 38);
    let key_border = Rgba::rgb(54, 52, 58);

    let mut cx = pad_x;
    cx = c.draw_key_badge("↑↓", foot_font, cx, key_y, key_h, key_bg, key_border, text_primary, s);
    cx += 6.0 * s;
    let sel_w = c.measure_width(state.strings.hint_select(), foot_font) + 12.0 * s;
    c.draw_text_single(
        state.strings.hint_select(),
        foot_font,
        RectF::new(cx, foot.y, sel_w, footer_h),
        text_muted,
        HAlign::Left,
        false,
    );
    cx += sel_w;
    cx = c.draw_key_badge("Enter", foot_font, cx, key_y, key_h, key_bg, key_border, text_primary, s);
    cx += 6.0 * s;
    let tog_w = c.measure_width(state.strings.hint_toggle_and_lock(), foot_font) + 8.0 * s;
    c.draw_text_single(
        state.strings.hint_toggle_and_lock(),
        foot_font,
        RectF::new(cx, foot.y, tog_w, footer_h),
        text_muted,
        HAlign::Left,
        false,
    );
    cx += tog_w + 6.0 * s;

    let style_bg = if state.style_button_hovered {
        Rgba::rgb(44, 46, 56)
    } else {
        key_bg
    };
    let style_bd = if state.style_button_hovered {
        Rgba::rgb(96, 98, 112)
    } else {
        key_border
    };
    c.draw_key_badge(
        state.strings.switch_style_button(),
        foot_font,
        cx,
        key_y,
        key_h,
        style_bg,
        style_bd,
        text_primary,
        s,
    );

    let close_w = c.measure_width(state.strings.hint_close(), foot_font) + 4.0 * s;
    let esc_w = c.measure_key_badge_width("Esc", foot_font, key_h, s);
    let esc_x = bounds.right() - pad_x - close_w - esc_w - 5.0 * s;
    let after_esc = c.draw_key_badge(
        "Esc",
        foot_font,
        esc_x,
        key_y,
        key_h,
        key_bg,
        key_border,
        text_primary,
        s,
    );
    c.draw_text_single(
        state.strings.hint_close(),
        foot_font,
        RectF::new(after_esc + 5.0 * s, foot.y, close_w, footer_h),
        text_muted,
        HAlign::Left,
        false,
    );

    c.stroke_rect(bounds, 1.0, outer_border);
}


fn draw_peeking_vinyl(c: &mut Canvas<'_>, x: f32, y: f32, d: f32) {
    let rect = RectF::new(x, y, d, d);
    c.fill_ellipse(rect, Rgba::rgb(19, 20, 26));
    c.stroke_ellipse(
        RectF::new(x + d * 0.16, y + d * 0.16, d * 0.68, d * 0.68),
        1.0,
        Rgba::rgba(255, 255, 255, 36),
    );
    c.stroke_ellipse(rect, 1.0, Rgba::rgba(242, 184, 75, 75));
    let cd = d * 0.34;
    c.fill_ellipse(
        RectF::new(x + (d - cd) * 0.5, y + (d - cd) * 0.5, cd, cd),
        Rgba::rgba(242, 184, 75, 225),
    );
}

/* ═══════════════════════════════════════════════════════════════════════
   STYLE E · COVER FLOW DOCK (横向唱片墙)
   ═══════════════════════════════════════════════════════════════════════ */
fn cover_strip_start_x(bounds: RectF, visible: usize, s: f32) -> f32 {
    let total_w = visible as f32 * 132.0 * s + visible.saturating_sub(1) as f32 * 14.0 * s;
    bounds.x + (bounds.w - total_w) * 0.5
}

fn cover_slot_rect(strip_start_x: f32, vis_idx: usize, s: f32) -> RectF {
    RectF::new(
        strip_start_x + vis_idx as f32 * (132.0 * s + 14.0 * s),
        24.0 * s,
        132.0 * s,
        (152.0 - 6.0) * s,
    )
}

fn cover_style_btn_rect(
    bounds: RectF,
    strings: Strings,
    text: &mut TextEngine,
    s: f32,
) -> RectF {
    let key_font = FontSpec::ui(7.8, true, s);
    let h = 19.0 * s;
    let esc_w = text.measure_key_badge_width("Esc", key_font, h, s);
    let w = text.measure_key_badge_width(strings.switch_style_button(), key_font, h, s);
    let spot_right = bounds.right() - 18.0 * s;
    let spot_y = bounds.bottom() - 18.0 * s - 66.0 * s;
    let x = spot_right - 12.0 * s - esc_w - 8.0 * s - w;
    RectF::new(x, spot_y + (66.0 * s - h) * 0.5, w, h)
}

fn paint_cover_flow(c: &mut Canvas<'_>, bounds: RectF, state: &PickerRenderState<'_>, s: f32) {
    let bg = Rgba::rgb(17, 19, 26);
    let outer_border = Rgba::rgb(48, 52, 66);
    let text_primary = Rgba::rgb(244, 245, 248);
    let text_muted = Rgba::rgb(152, 158, 174);
    let gold = Rgba::rgb(251, 191, 36);
    let spot_bg = Rgba::rgb(26, 29, 39);
    let spot_border = Rgba::rgb(44, 48, 62);

    c.fill_rect(bounds, bg);

    let selected_choice = state.selected_index.and_then(|i| state.choices.get(i));
    c.draw_ambient_glow(
        RectF::new(bounds.w * 0.12, -60.0 * s, bounds.w * 0.76, 190.0 * s),
        selected_choice.map(|ch| ch.accent_color).unwrap_or(gold),
        66,
    );

    let title_font = FontSpec::ui(10.5, true, s);
    let sub_font = FontSpec::ui(8.5, false, s);
    let cap_font = FontSpec::ui(8.5, false, s);
    let pill_font = FontSpec::ui(7.5, true, s);
    let key_font = FontSpec::ui(7.8, true, s);
    let monogram_font = FontSpec::ui(24.0, true, s);

    let key_h = 19.0 * s;
    let esc_w = c.measure_key_badge_width("Esc", key_font, key_h, s);
    let style_w = c.measure_key_badge_width(state.strings.switch_style_button(), key_font, key_h, s);
    let spot_right = bounds.right() - 18.0 * s;
    let spot_y = bounds.bottom() - 18.0 * s - 66.0 * s;
    let style_btn = RectF::new(
        spot_right - 12.0 * s - esc_w - 8.0 * s - style_w,
        spot_y + (66.0 * s - key_h) * 0.5,
        style_w,
        key_h,
    );

    if state.status_message.is_some() || selected_choice.is_none() {
        let msg = state
            .status_message
            .unwrap_or_else(|| state.strings.no_media_sessions());
        if state.is_loading {
            c.draw_spinner(
                bounds.w * 0.5,
                bounds.h * 0.5 - 16.0 * s,
                12.0 * s,
                Rgba::rgba(255, 255, 255, 45),
                gold,
                state.animation_tick,
            );
            c.draw_text_single(
                msg,
                sub_font,
                RectF::new(20.0 * s, bounds.h * 0.5 + 6.0 * s, bounds.w - 40.0 * s, 28.0 * s),
                text_muted,
                HAlign::Center,
                false,
            );
        } else {
            c.draw_text_wrapped(
                msg,
                sub_font,
                bounds.inflate(-20.0 * s, 0.0),
                text_muted,
                HAlign::Center,
                VAlign::Center,
            );
        }

        c.draw_key_badge(
            state.strings.switch_style_button(),
            key_font,
            style_btn.x,
            style_btn.y,
            style_btn.h,
            if state.style_button_hovered {
                Rgba::rgb(56, 61, 80)
            } else {
                Rgba::rgb(42, 46, 60)
            },
            if state.style_button_hovered {
                Rgba::rgb(106, 114, 140)
            } else {
                Rgba::rgb(62, 68, 86)
            },
            text_primary,
            s,
        );
        c.stroke_rect(bounds, 1.0, outer_border);
        return;
    }

    let selected_choice = selected_choice.unwrap();
    let visible = state.choices.len().saturating_sub(state.scroll_offset).min(4);
    let strip_start_x = cover_strip_start_x(bounds, visible, s);

    if state.scroll_offset > 0 {
        c.draw_text_single(
            "‹",
            title_font,
            RectF::new(4.0 * s, (24.0 + 42.0) * s, 18.0 * s, 36.0 * s),
            text_muted,
            HAlign::Center,
            false,
        );
    }
    if state.scroll_offset + visible < state.choices.len() {
        c.draw_text_single(
            "›",
            title_font,
            RectF::new(bounds.right() - 22.0 * s, (24.0 + 42.0) * s, 18.0 * s, 36.0 * s),
            text_muted,
            HAlign::Center,
            false,
        );
    }

    for i in 0..visible {
        let idx = state.scroll_offset + i;
        let choice = &state.choices[idx];
        let is_sel = state.selected_index == Some(idx);
        let is_hov = state.hovered_index == Some(idx);
        let is_locked = state.locked_session == Some(&choice.session);

        let slot = cover_slot_rect(strip_start_x, i, s);
        let art_sz = if is_sel {
            116.0 * s
        } else if is_hov {
            110.0 * s
        } else {
            104.0 * s
        };
        let art_x = slot.x + (slot.w - art_sz) * 0.5;
        let art_y = slot.y + if is_sel { 2.0 * s } else { 10.0 * s };
        let art_rect = RectF::new(art_x, art_y, art_sz, art_sz);

        if is_sel {
            c.fill_rounded_rect(
                art_rect.inflate(4.0 * s, 4.0 * s),
                15.0 * s,
                Rgba::rgba(
                    choice.accent_color.r,
                    choice.accent_color.g,
                    choice.accent_color.b,
                    32,
                ),
            );
        }

        c.draw_cover_art(choice, art_rect, 12.0 * s, monogram_font);

        if !is_sel {
            c.fill_rounded_rect(
                art_rect,
                12.0 * s,
                Rgba::rgba(12, 14, 20, if is_hov { 40 } else { 88 }),
            );
        }

        c.stroke_rounded_rect(
            art_rect,
            12.0 * s,
            if is_sel { 2.0 } else { 1.0 },
            if is_sel {
                Rgba::rgba(255, 255, 255, 235)
            } else {
                Rgba::rgba(255, 255, 255, 50)
            },
        );

        if choice.playing {
            let p_rect = RectF::new(art_rect.x + 7.0 * s, art_rect.y + 7.0 * s, 26.0 * s, 18.0 * s);
            c.fill_rounded_rect(p_rect, 9.0 * s, Rgba::rgba(12, 14, 20, 195));
            c.draw_equalizer(
                p_rect.x + 6.0 * s,
                p_rect.y + 4.0 * s,
                14.0 * s,
                10.0 * s,
                Rgba::rgb(255, 255, 255),
                state.animation_tick,
            );
        }

        if is_locked {
            let pin_label = state.strings.target_short();
            let pin_w = (c.measure_width(pin_label, pill_font) + 12.0 * s).max(30.0 * s);
            let l_rect = RectF::new(
                art_rect.right() - pin_w - 7.0 * s,
                art_rect.y + 7.0 * s,
                pin_w,
                18.0 * s,
            );
            c.fill_rounded_rect(l_rect, 9.0 * s, gold);
            c.draw_text_single(
                pin_label,
                pill_font,
                l_rect,
                Rgba::rgb(22, 22, 26),
                HAlign::Center,
                false,
            );
        }

        c.draw_text_single(
            &choice.app_name,
            cap_font,
            RectF::new(slot.x, slot.y + 124.0 * s, slot.w, 22.0 * s),
            if is_sel { text_primary } else { text_muted },
            HAlign::Center,
            true,
        );
    }

    // Spotlight bottom bar
    let spot = RectF::new(18.0 * s, (24.0 + 152.0) * s, bounds.w - 36.0 * s, 66.0 * s);
    c.fill_rounded_rect(spot, 12.0 * s, spot_bg);
    c.stroke_rounded_rect(spot, 12.0 * s, 1.0, spot_border);

    let key_bg = Rgba::rgb(42, 46, 60);
    let key_border = Rgba::rgb(62, 68, 86);
    let nav_lbl_w = c.measure_width(state.strings.hint_cover_nav(), key_font) + 8.0 * s;
    let tog_lbl_w = c.measure_width(state.strings.hint_cover_toggle(), key_font) + 8.0 * s;
    let nav_key_w = c.measure_key_badge_width("←→", key_font, key_h, s);
    let enter_key_w = c.measure_key_badge_width("↵", key_font, key_h, s);
    let ky = spot.y + (spot.h - key_h) * 0.5;

    let kx = style_btn.x - 8.0 * s - tog_lbl_w - 4.0 * s - enter_key_w - nav_lbl_w - 4.0 * s - nav_key_w;
    let k1 = c.draw_key_badge("←→", key_font, kx, ky, key_h, key_bg, key_border, text_primary, s);
    c.draw_text_single(
        state.strings.hint_cover_nav(),
        key_font,
        RectF::new(k1 + 4.0 * s, spot.y, nav_lbl_w, spot.h),
        text_muted,
        HAlign::Left,
        false,
    );
    let k2 = c.draw_key_badge(
        "↵",
        key_font,
        k1 + 4.0 * s + nav_lbl_w,
        ky,
        key_h,
        key_bg,
        key_border,
        text_primary,
        s,
    );
    c.draw_text_single(
        state.strings.hint_cover_toggle(),
        key_font,
        RectF::new(k2 + 4.0 * s, spot.y, tog_lbl_w, spot.h),
        text_muted,
        HAlign::Left,
        false,
    );

    c.draw_key_badge(
        state.strings.switch_style_button(),
        key_font,
        style_btn.x,
        style_btn.y,
        style_btn.h,
        if state.style_button_hovered {
            Rgba::rgb(56, 61, 80)
        } else {
            key_bg
        },
        if state.style_button_hovered {
            Rgba::rgb(106, 114, 140)
        } else {
            key_border
        },
        text_primary,
        s,
    );
    c.draw_key_badge(
        "Esc",
        key_font,
        style_btn.right() + 8.0 * s,
        ky,
        key_h,
        key_bg,
        key_border,
        text_primary,
        s,
    );

    let meta_left = spot.x + 14.0 * s;
    let meta_w = (kx - meta_left - 12.0 * s).max(80.0 * s);
    c.draw_text_single(
        &selected_choice.title,
        title_font,
        RectF::new(meta_left, spot.y + 10.0 * s, meta_w, 24.0 * s),
        text_primary,
        HAlign::Left,
        true,
    );

    let status_lbl = if selected_choice.playing {
        state.strings.playing()
    } else {
        state.strings.paused()
    };
    let locked_suffix = if state.locked_session == Some(&selected_choice.session) {
        state.strings.locked_suffix()
    } else {
        ""
    };
    let detail = format!("{} · {}{}", selected_choice.subtitle(), status_lbl, locked_suffix);
    c.draw_text_single(
        &detail,
        sub_font,
        RectF::new(meta_left, spot.y + 35.0 * s, meta_w, 20.0 * s),
        text_muted,
        HAlign::Left,
        true,
    );

    c.stroke_rect(bounds, 1.0, outer_border);
}


/* ═══════════════════════════════════════════════════════════════════════
   STYLE F · HI-FI VFD DECK (80s 日系复古功放荧光屏)
   ═══════════════════════════════════════════════════════════════════════ */
fn vfd_row_rect(glass: RectF, vis_idx: usize, s: f32) -> RectF {
    let pad_x = 10.0 * s;
    let y = glass.y + 38.0 * s + 8.0 * s + vis_idx as f32 * (54.0 * s + 4.0 * s);
    RectF::new(glass.x + pad_x, y, glass.w - pad_x * 2.0, 54.0 * s)
}

fn vfd_style_btn_rect(bounds: RectF, text: &mut TextEngine, s: f32) -> RectF {
    let mono_small = FontSpec::mono(7.8, false, s);
    let pad = 7.0 * s;
    let inner_pad = 14.0 * s;
    let hints_w = text.measure_width("[↑/↓] SELECT   [ENTER] TOGGLE/LOCK", mono_small);
    let w = text.measure_width("[THEME]", mono_small) + 8.0 * s;
    let h = 19.0 * s;
    let foot_y = bounds.bottom() - pad - 34.0 * s;
    RectF::new(
        bounds.x + pad + inner_pad + hints_w + 10.0 * s,
        foot_y + (34.0 * s - h) * 0.5,
        w,
        h,
    )
}

fn paint_hifi_vfd(c: &mut Canvas<'_>, bounds: RectF, state: &PickerRenderState<'_>, s: f32) {
    let chassis_top = Rgba::rgb(32, 36, 44);
    let chassis_bot = Rgba::rgb(18, 20, 25);
    let chassis_border = Rgba::rgb(66, 72, 84);
    let glass_bg = Rgba::rgb(5, 10, 12);
    let glass_border = Rgba::rgb(18, 42, 48);
    let cyan_bright = Rgba::rgb(120, 252, 234);
    let cyan = Rgba::rgb(61, 245, 220);
    let cyan_dim = Rgba::rgb(34, 140, 130);
    let cyan_very_dim = Rgba::rgb(18, 56, 56);
    let amber = Rgba::rgb(255, 174, 51);
    let divider = Rgba::rgb(16, 48, 50);

    c.fill_linear_gradient_rect(bounds, chassis_top, chassis_bot, false);

    let pad = 7.0 * s;
    let glass = RectF::new(
        bounds.x + pad,
        bounds.y + pad,
        bounds.w - pad * 2.0,
        bounds.h - pad * 2.0,
    );
    c.fill_rounded_rect(glass, 5.0 * s, glass_bg);

    c.set_clip(Some(glass));
    c.draw_ambient_glow(
        RectF::new(glass.x - 40.0 * s, glass.y - 40.0 * s, glass.w + 80.0 * s, 160.0 * s),
        cyan,
        22,
    );

    let mono_bold = FontSpec::mono(8.5, true, s);
    let mono_small = FontSpec::mono(7.8, false, s);
    let title_font = FontSpec::ui(9.8, true, s);

    let header_h = 38.0 * s;
    let footer_h = 34.0 * s;
    let top_rect = RectF::new(glass.x, glass.y, glass.w, header_h);
    let inner_pad = 14.0 * s;

    c.draw_text_single(
        "HOLDON · MPRIS-VFD",
        mono_bold,
        RectF::new(top_rect.x + inner_pad, top_rect.y, 200.0 * s, header_h),
        cyan,
        HAlign::Left,
        false,
    );

    let sel_playing = state
        .selected_index
        .and_then(|i| state.choices.get(i))
        .is_some_and(|ch| ch.playing);
    let has_locked = state.locked_session.is_some();

    let mut rx = top_rect.right() - inner_pad;
    rx = draw_vfd_flag(c, "MPRIS", mono_small, rx, top_rect, cyan_dim, s);
    rx = draw_vfd_flag(
        c,
        "PLAY",
        mono_bold,
        rx - 10.0 * s,
        top_rect,
        if sel_playing { amber } else { cyan_very_dim },
        s,
    );
    let _ = draw_vfd_flag(
        c,
        "LOCK",
        mono_bold,
        rx - 10.0 * s,
        top_rect,
        if has_locked { amber } else { cyan_very_dim },
        s,
    );

    c.draw_line(glass.x + 1.0, top_rect.bottom(), glass.right() - 1.0, top_rect.bottom(), 1.0, divider);

    let body_top = top_rect.bottom();
    let body_bottom = glass.bottom() - footer_h;

    if let Some(msg) = state.status_message {
        let area = RectF::new(glass.x, body_top, glass.w, body_bottom - body_top);
        if state.is_loading {
            c.draw_spinner(
                area.x + area.w * 0.5,
                area.y + area.h * 0.5 - 14.0 * s,
                10.0 * s,
                cyan_very_dim,
                cyan,
                state.animation_tick,
            );
            c.draw_text_single(
                msg,
                mono_small,
                RectF::new(
                    area.x + 16.0 * s,
                    area.y + area.h * 0.5 + 6.0 * s,
                    area.w - 32.0 * s,
                    26.0 * s,
                ),
                cyan,
                HAlign::Center,
                false,
            );
        } else {
            c.draw_text_wrapped(
                msg,
                mono_small,
                area.inflate(-16.0 * s, 0.0),
                cyan_dim,
                HAlign::Center,
                VAlign::Center,
            );
        }
    } else {
        c.set_clip(Some(RectF::new(glass.x, body_top, glass.w, (body_bottom - body_top).max(0.0))));
        let visible = state.choices.len().saturating_sub(state.scroll_offset).min(5);
        for i in 0..visible {
            let idx = state.scroll_offset + i;
            let choice = &state.choices[idx];
            let row = vfd_row_rect(glass, i, s);
            let is_sel = state.selected_index == Some(idx);
            let is_hov = state.hovered_index == Some(idx);
            let is_locked = state.locked_session == Some(&choice.session);

            if is_sel {
                c.fill_rounded_rect(row, 4.0 * s, Rgba::rgba(61, 245, 220, 26));
                c.stroke_rounded_rect(row, 4.0 * s, 1.0, Rgba::rgba(61, 245, 220, 120));
            } else if is_hov {
                c.fill_rounded_rect(row, 4.0 * s, Rgba::rgba(61, 245, 220, 12));
            }

            if is_sel {
                c.draw_text_single(
                    "▶",
                    mono_bold,
                    RectF::new(row.x + 8.0 * s, row.y, 18.0 * s, row.h),
                    amber,
                    HAlign::Left,
                    false,
                );
            }

            let mut right_cursor = row.right() - 12.0 * s;
            let vu_w = 40.0 * s;
            let vu_h = 12.0 * s;
            draw_vu_meter(
                c,
                right_cursor - vu_w,
                row.y + (row.h - vu_h) * 0.5,
                vu_w,
                vu_h,
                choice.playing,
                state.animation_tick + idx as u32 * 3,
                cyan,
                cyan_very_dim,
                amber,
                s,
            );
            right_cursor -= vu_w + 12.0 * s;

            if is_locked {
                let bw = 44.0 * s;
                let bh = 18.0 * s;
                let lock_rect = RectF::new(right_cursor - bw, row.y + (row.h - bh) * 0.5, bw, bh);
                c.fill_rounded_rect(lock_rect, 2.0 * s, Rgba::rgba(255, 174, 51, 28));
                c.stroke_rounded_rect(lock_rect, 2.0 * s, 1.0, amber);
                c.draw_text_single("LOCK", mono_bold, lock_rect, amber, HAlign::Center, false);
                right_cursor -= bw + 10.0 * s;
            }

            let text_left = row.x + 28.0 * s;
            let text_w = (right_cursor - text_left).max(60.0 * s);
            c.draw_text_single(
                &choice.title,
                title_font,
                RectF::new(text_left, row.y + 6.0 * s, text_w, 23.0 * s),
                if is_sel { cyan_bright } else { Rgba::rgb(58, 196, 180) },
                HAlign::Left,
                true,
            );

            let ch_line = if choice.artist.trim().is_empty() {
                format!("CH{:02} · {}", idx + 1, choice.app_name.to_uppercase())
            } else {
                format!(
                    "CH{:02} · {} · {}",
                    idx + 1,
                    choice.app_name.to_uppercase(),
                    choice.artist
                )
            };
            c.draw_text_single(
                &ch_line,
                mono_small,
                RectF::new(text_left, row.y + 29.0 * s, text_w, 18.0 * s),
                if is_sel { cyan } else { cyan_dim },
                HAlign::Left,
                true,
            );
        }
        c.set_clip(Some(glass));
    }

    // Footer
    let foot = RectF::new(glass.x, body_bottom, glass.w, footer_h);
    c.draw_line(glass.x + 1.0, foot.y, glass.right() - 1.0, foot.y, 1.0, divider);

    let vfd_hints = "[↑/↓] SELECT   [ENTER] TOGGLE/LOCK";
    let hints_w = c.measure_width(vfd_hints, mono_small);
    c.draw_text_single(
        vfd_hints,
        mono_small,
        RectF::new(foot.x + inner_pad, foot.y, hints_w + 8.0 * s, footer_h),
        cyan_dim,
        HAlign::Left,
        false,
    );

    let theme_w = c.measure_width("[THEME]", mono_small) + 8.0 * s;
    let theme_h = 19.0 * s;
    let style_btn = RectF::new(
        foot.x + inner_pad + hints_w + 10.0 * s,
        foot.y + (footer_h - theme_h) * 0.5,
        theme_w,
        theme_h,
    );
    if state.style_button_hovered {
        c.fill_rounded_rect(style_btn, 4.0 * s, Rgba::rgba(61, 245, 220, 22));
    }
    c.draw_text_single(
        "[THEME]",
        mono_small,
        style_btn,
        if state.style_button_hovered {
            cyan_bright
        } else {
            cyan_dim
        },
        HAlign::Center,
        false,
    );

    c.draw_text_single(
        "[ESC] STANDBY",
        mono_small,
        RectF::new(foot.right() - inner_pad - 110.0 * s, foot.y, 110.0 * s, footer_h),
        cyan_dim,
        HAlign::Right,
        false,
    );

    // Fine scanlines across glass
    let step = (3.0 * s).max(2.0);
    let mut sy = glass.y + 2.0;
    while sy < glass.bottom() - 2.0 {
        c.draw_line(
            glass.x + 2.0,
            sy,
            glass.right() - 2.0,
            sy,
            1.0,
            Rgba::rgba(255, 255, 255, 14),
        );
        sy += step;
    }

    c.set_clip(None);
    c.stroke_rounded_rect(glass, 5.0 * s, 1.0, glass_border);
    c.stroke_rect(bounds, 1.0, chassis_border);
}

fn draw_vfd_flag(
    c: &mut Canvas<'_>,
    text: &str,
    font: FontSpec,
    right_x: f32,
    top_rect: RectF,
    color: Rgba,
    s: f32,
) -> f32 {
    let w = c.measure_width(text, font) + 4.0 * s;
    c.draw_text_single(
        text,
        font,
        RectF::new(right_x - w, top_rect.y, w, top_rect.h),
        color,
        HAlign::Right,
        false,
    );
    right_x - w
}

#[allow(clippy::too_many_arguments)]
fn draw_vu_meter(
    c: &mut Canvas<'_>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    playing: bool,
    tick: u32,
    cyan: Rgba,
    cyan_very_dim: Rgba,
    amber: Rgba,
    s: f32,
) {
    let segments = 6usize;
    let gap = (2.0 * s).max(2.0);
    let seg_w = (width - gap * (segments - 1) as f32) / segments as f32;
    let lit = if playing {
        let t = tick as f64;
        let level = 0.45 + 0.55 * (0.5 + 0.5 * (t * 0.55).sin() * (t * 0.23).cos());
        (level * segments as f64).round().clamp(2.0, segments as f64) as usize
    } else {
        0
    };
    for i in 0..segments {
        let color = if i >= lit {
            cyan_very_dim
        } else if i >= 4 {
            amber
        } else {
            cyan
        };
        c.fill_rect(RectF::new(x + i as f32 * (seg_w + gap), y, seg_w, height), color);
    }
}

/* ═══════════════════════════════════════════════════════════════════════
   STYLE D · SWISS MONO (瑞士极简高对比)
   ═══════════════════════════════════════════════════════════════════════ */
fn swiss_row_rect(bounds: RectF, vis_idx: usize, s: f32) -> RectF {
    let pad_x = 7.0 * s;
    let y = 42.0 * s + 6.0 * s + vis_idx as f32 * (54.0 * s + 2.0 * s);
    RectF::new(bounds.x + pad_x, y, bounds.w - pad_x * 2.0, 54.0 * s)
}

fn swiss_style_btn_rect(
    bounds: RectF,
    strings: Strings,
    text: &mut TextEngine,
    s: f32,
) -> RectF {
    let foot_font = FontSpec::ui(7.9, false, s);
    let pad_x = 16.0 * s;
    let h = 17.0 * s;
    let arrow_w = text.measure_key_badge_width("↑↓", foot_font, h, s);
    let sel_w = text.measure_width(strings.hint_select(), foot_font) + 12.0 * s;
    let enter_w = text.measure_key_badge_width("↵", foot_font, h, s);
    let tog_w = text.measure_width(strings.hint_toggle_short(), foot_font) + 8.0 * s;
    let x = bounds.x + pad_x + arrow_w + 5.0 * s + sel_w + enter_w + 5.0 * s + tog_w + 6.0 * s;
    let w = text.measure_key_badge_width(strings.switch_style_button(), foot_font, h, s);
    let foot_y = bounds.bottom() - 35.0 * s;
    RectF::new(x, foot_y + (35.0 * s - h) * 0.5, w, h)
}

fn paint_swiss_mono(c: &mut Canvas<'_>, bounds: RectF, state: &PickerRenderState<'_>, s: f32) {
    let bg = Rgba::rgb(11, 11, 13);
    let outer_border = Rgba::rgb(42, 42, 48);
    let divider = Rgba::rgb(29, 29, 34);
    let text_primary = Rgba::rgb(250, 250, 250);
    let text_muted = Rgba::rgb(138, 138, 148);
    let selected_bg = Rgba::rgb(24, 24, 29);
    let selected_border = Rgba::rgb(56, 56, 64);
    let hover_bg = Rgba::rgb(18, 18, 22);
    let emerald = Rgba::rgb(16, 185, 129);
    let paused_dot = Rgba::rgb(76, 76, 86);

    c.fill_rect(bounds, bg);

    let brand_font = FontSpec::ui(9.2, true, s);
    let title_font = FontSpec::ui(9.8, true, s);
    let title_normal = FontSpec::ui(9.8, false, s);
    let sub_font = FontSpec::ui(8.3, false, s);
    let badge_font = FontSpec::ui(7.6, true, s);
    let foot_font = FontSpec::ui(7.9, false, s);
    let monogram_font = FontSpec::ui(10.5, true, s);

    let header_h = 42.0 * s;
    let footer_h = 35.0 * s;
    let pad_x = 16.0 * s;

    let glyph_sz = 16.0 * s;
    draw_swiss_monogram(
        c,
        RectF::new(pad_x, (header_h - glyph_sz) * 0.5, glyph_sz, glyph_sz),
        text_primary,
    );
    c.draw_text_single(
        "HoldOn",
        brand_font,
        RectF::new(pad_x + glyph_sz + 8.0 * s, bounds.y, 120.0 * s, header_h),
        text_primary,
        HAlign::Left,
        false,
    );

    let count_text = if state.choices.is_empty() {
        "—".to_string()
    } else if state.choices.len() > 6 {
        format!(
            "{} / {}",
            state.selected_index.unwrap_or(0) + 1,
            state.choices.len()
        )
    } else {
        state.strings.session_count(state.choices.len())
    };
    c.draw_text_single(
        &count_text,
        foot_font,
        RectF::new(bounds.right() - pad_x - 110.0 * s, bounds.y, 110.0 * s, header_h),
        text_muted,
        HAlign::Right,
        false,
    );

    c.draw_line(bounds.x, header_h, bounds.right(), header_h, 1.0, divider);

    let body_top = header_h;
    let body_bottom = bounds.bottom() - footer_h;

    if let Some(msg) = state.status_message {
        let area = RectF::new(bounds.x, body_top, bounds.w, body_bottom - body_top);
        if state.is_loading {
            c.draw_spinner(
                area.x + area.w * 0.5,
                area.y + area.h * 0.5 - 14.0 * s,
                10.0 * s,
                Rgba::rgba(255, 255, 255, 40),
                text_primary,
                state.animation_tick,
            );
            c.draw_text_single(
                msg,
                sub_font,
                RectF::new(
                    area.x + 16.0 * s,
                    area.y + area.h * 0.5 + 6.0 * s,
                    area.w - 32.0 * s,
                    26.0 * s,
                ),
                text_muted,
                HAlign::Center,
                false,
            );
        } else {
            c.draw_text_wrapped(
                msg,
                sub_font,
                area.inflate(-16.0 * s, 0.0),
                text_muted,
                HAlign::Center,
                VAlign::Center,
            );
        }
    } else {
        c.set_clip(Some(RectF::new(bounds.x, body_top, bounds.w, (body_bottom - body_top).max(0.0))));
        let visible = state.choices.len().saturating_sub(state.scroll_offset).min(6);
        for i in 0..visible {
            let idx = state.scroll_offset + i;
            let choice = &state.choices[idx];
            let row = swiss_row_rect(bounds, i, s);
            let is_sel = state.selected_index == Some(idx);
            let is_hov = state.hovered_index == Some(idx);
            let is_locked = state.locked_session == Some(&choice.session);

            if is_sel {
                c.fill_rounded_rect(row, 7.0 * s, selected_bg);
                c.stroke_rounded_rect(row, 7.0 * s, 1.0, selected_border);
                let bar_h = 22.0 * s;
                let bar_w = (3.0 * s).max(2.5);
                c.fill_rounded_rect(
                    RectF::new(row.x + 3.0 * s, row.y + (row.h - bar_h) * 0.5, bar_w, bar_h),
                    bar_w * 0.5,
                    text_primary,
                );
            } else if is_hov {
                c.fill_rounded_rect(row, 7.0 * s, hover_bg);
            }

            let art_sz = 34.0 * s;
            let art_x = row.x + 13.0 * s;
            let art_y = row.y + (row.h - art_sz) * 0.5;
            let art_rect = RectF::new(art_x, art_y, art_sz, art_sz);
            c.draw_cover_art(choice, art_rect, 6.0 * s, monogram_font);
            c.stroke_rounded_rect(art_rect, 6.0 * s, 1.0, Rgba::rgba(255, 255, 255, 38));

            let mut right_cursor = row.right() - 14.0 * s;
            let dot_sz = 7.0 * s;
            let dot_cx = right_cursor - dot_sz * 0.5;
            let dot_cy = row.y + row.h * 0.5;
            if choice.playing {
                let pulse = 0.5 + 0.5 * ((state.animation_tick as f32) * 0.35).sin();
                let halo_r = dot_sz * (0.95 + 0.35 * pulse);
                let alpha = (55.0 - 25.0 * pulse) as u8;
                c.fill_ellipse(
                    RectF::new(dot_cx - halo_r, dot_cy - halo_r, halo_r * 2.0, halo_r * 2.0),
                    Rgba::rgba(emerald.r, emerald.g, emerald.b, alpha),
                );
                c.fill_ellipse(
                    RectF::new(dot_cx - dot_sz * 0.5, dot_cy - dot_sz * 0.5, dot_sz, dot_sz),
                    emerald,
                );
            } else {
                c.fill_ellipse(
                    RectF::new(dot_cx - dot_sz * 0.5, dot_cy - dot_sz * 0.5, dot_sz, dot_sz),
                    paused_dot,
                );
            }
            right_cursor -= dot_sz + 12.0 * s;

            if is_locked {
                let tag = state.strings.target_short();
                let bw = c.measure_width(tag, badge_font) + 12.0 * s;
                let bh = 18.0 * s;
                let badge = RectF::new(right_cursor - bw, row.y + (row.h - bh) * 0.5, bw, bh);
                c.fill_rounded_rect(badge, 4.0 * s, text_primary);
                c.draw_text_single(tag, badge_font, badge, bg, HAlign::Center, false);
                right_cursor -= bw + 10.0 * s;
            }

            let text_left = art_x + art_sz + 12.0 * s;
            let text_w = (right_cursor - text_left).max(60.0 * s);
            c.draw_text_single(
                &choice.title,
                if is_sel { title_font } else { title_normal },
                RectF::new(text_left, row.y + 7.0 * s, text_w, 21.0 * s),
                if is_sel { text_primary } else { Rgba::rgb(224, 224, 230) },
                HAlign::Left,
                true,
            );
            let sub = choice.subtitle();
            c.draw_text_single(
                &sub,
                sub_font,
                RectF::new(text_left, row.y + 28.0 * s, text_w, 18.0 * s),
                text_muted,
                HAlign::Left,
                true,
            );
        }
        c.set_clip(None);
    }

    // Footer
    let foot = RectF::new(bounds.x, body_bottom, bounds.w, footer_h);
    c.draw_line(bounds.x, foot.y, bounds.right(), foot.y, 1.0, divider);

    let key_h = 17.0 * s;
    let key_y = foot.y + (footer_h - key_h) * 0.5;
    let key_bg = Rgba::rgb(20, 20, 24);
    let key_border = Rgba::rgb(48, 48, 56);

    let mut cx = pad_x;
    cx = c.draw_key_badge("↑↓", foot_font, cx, key_y, key_h, key_bg, key_border, text_primary, s);
    cx += 5.0 * s;
    let sel_w = c.measure_width(state.strings.hint_select(), foot_font) + 12.0 * s;
    c.draw_text_single(
        state.strings.hint_select(),
        foot_font,
        RectF::new(cx, foot.y, sel_w, footer_h),
        text_muted,
        HAlign::Left,
        false,
    );
    cx += sel_w;
    cx = c.draw_key_badge("↵", foot_font, cx, key_y, key_h, key_bg, key_border, text_primary, s);
    cx += 5.0 * s;
    let tog_w = c.measure_width(state.strings.hint_toggle_short(), foot_font) + 8.0 * s;
    c.draw_text_single(
        state.strings.hint_toggle_short(),
        foot_font,
        RectF::new(cx, foot.y, tog_w, footer_h),
        text_muted,
        HAlign::Left,
        false,
    );
    cx += tog_w + 6.0 * s;

    c.draw_key_badge(
        state.strings.switch_style_button(),
        foot_font,
        cx,
        key_y,
        key_h,
        if state.style_button_hovered {
            Rgba::rgb(36, 36, 42)
        } else {
            key_bg
        },
        if state.style_button_hovered {
            Rgba::rgb(102, 102, 114)
        } else {
            key_border
        },
        text_primary,
        s,
    );

    let esc_text_w = c.measure_width(state.strings.hint_cancel(), foot_font) + 4.0 * s;
    let esc_badge_w = c.measure_key_badge_width("Esc", foot_font, key_h, s);
    let esc_x = bounds.right() - pad_x - esc_text_w - esc_badge_w - 4.0 * s;
    let after_esc = c.draw_key_badge(
        "Esc",
        foot_font,
        esc_x,
        key_y,
        key_h,
        key_bg,
        key_border,
        text_primary,
        s,
    );
    c.draw_text_single(
        state.strings.hint_cancel(),
        foot_font,
        RectF::new(after_esc + 4.0 * s, foot.y, esc_text_w, footer_h),
        text_muted,
        HAlign::Left,
        false,
    );

    c.stroke_rect(bounds, 1.0, outer_border);
}


fn draw_swiss_monogram(c: &mut Canvas<'_>, rect: RectF, text_primary: Rgba) {
    c.fill_rounded_rect(rect, rect.w * 0.24, Rgba::rgb(24, 24, 28));
    c.stroke_rounded_rect(rect, rect.w * 0.24, 1.0, Rgba::rgb(68, 68, 76));

    let bar_w = (rect.w * 0.18).max(2.0);
    let bar_h = rect.h * 0.56;
    let by = rect.y + (rect.h - bar_h) * 0.5;
    let x1 = rect.x + rect.w * 0.24;
    let x2 = rect.right() - rect.w * 0.24 - bar_w;
    c.fill_rect(RectF::new(x1, by, bar_w, bar_h), text_primary);
    c.fill_rect(RectF::new(x2, by, bar_w, bar_h), text_primary);
    c.fill_rect(
        RectF::new(
            x1 + bar_w,
            rect.y + rect.h * 0.44,
            x2 - (x1 + bar_w),
            (rect.h * 0.12).max(1.5),
        ),
        Rgba::rgba(250, 250, 250, 95),
    );
}

/* ═══════════════════════════════════════════════════════════════════════
   STYLE H · SPLIT STAGE (双栏大封面舞台)
   ═══════════════════════════════════════════════════════════════════════ */
fn split_row_rect(right_rect: RectF, vis_idx: usize, s: f32) -> RectF {
    let pad_x = 10.0 * s;
    let y = right_rect.y + 42.0 * s + 6.0 * s + vis_idx as f32 * (48.0 * s + 4.0 * s);
    RectF::new(right_rect.x + pad_x, y, right_rect.w - pad_x * 2.0, 48.0 * s)
}

fn split_style_btn_rect(
    bounds: RectF,
    strings: Strings,
    text: &mut TextEngine,
    s: f32,
) -> RectF {
    let foot_font = FontSpec::ui(7.8, false, s);
    let h = 17.0 * s;
    let close_w = text.measure_width(strings.hint_close(), foot_font) + 4.0 * s;
    let esc_badge_w = text.measure_key_badge_width("Esc", foot_font, h, s);
    let w = text.measure_key_badge_width(strings.switch_style_button(), foot_font, h, s);
    let foot_y = bounds.bottom() - 34.0 * s;
    let esc_x = bounds.right() - 14.0 * s - close_w - esc_badge_w - 4.0 * s;
    let x = esc_x - 10.0 * s - w;
    RectF::new(x, foot_y + (34.0 * s - h) * 0.5, w, h)
}

fn paint_split_stage(c: &mut Canvas<'_>, bounds: RectF, state: &PickerRenderState<'_>, s: f32) {
    let bg = Rgba::rgb(18, 19, 24);
    let left_bg = Rgba::rgb(14, 15, 20);
    let outer_border = Rgba::rgb(48, 50, 62);
    let divider = Rgba::rgb(34, 36, 46);
    let text_primary = Rgba::rgb(245, 245, 248);
    let text_muted = Rgba::rgb(148, 152, 166);
    let selected_bg = Rgba::rgb(32, 34, 44);
    let selected_border = Rgba::rgb(64, 68, 86);
    let hover_bg = Rgba::rgb(24, 26, 33);
    let lock_fill = Rgba::rgba(168, 85, 247, 48);
    let lock_text = Rgba::rgb(216, 180, 254);
    let playing_green = Rgba::rgb(34, 197, 94);
    let paused_dot = Rgba::rgb(86, 88, 102);

    c.fill_rect(bounds, bg);

    let hero_title_font = FontSpec::ui(10.2, true, s);
    let hero_sub_font = FontSpec::ui(8.4, false, s);
    let header_font = FontSpec::ui(9.0, true, s);
    let row_title_font = FontSpec::ui(9.4, true, s);
    let row_sub_font = FontSpec::ui(8.1, false, s);
    let pill_font = FontSpec::ui(7.8, true, s);
    let foot_font = FontSpec::ui(7.8, false, s);
    let monogram_font = FontSpec::ui(28.0, true, s);

    let selected_choice = state.selected_index.and_then(|i| state.choices.get(i));

    let key_h = 17.0 * s;
    let close_w = c.measure_width(state.strings.hint_close(), foot_font) + 4.0 * s;
    let esc_badge_w = c.measure_key_badge_width("Esc", foot_font, key_h, s);
    let style_w = c.measure_key_badge_width(state.strings.switch_style_button(), foot_font, key_h, s);
    let foot_y = bounds.bottom() - 34.0 * s;
    let esc_x = bounds.right() - 14.0 * s - close_w - esc_badge_w - 4.0 * s;
    let style_btn = RectF::new(
        esc_x - 10.0 * s - style_w,
        foot_y + (34.0 * s - key_h) * 0.5,
        style_w,
        key_h,
    );

    if state.status_message.is_some() || selected_choice.is_none() {
        let msg = state
            .status_message
            .unwrap_or_else(|| state.strings.no_media_sessions());
        c.draw_key_badge(
            state.strings.switch_style_button(),
            foot_font,
            style_btn.x,
            style_btn.y,
            style_btn.h,
            if state.style_button_hovered {
                Rgba::rgb(48, 51, 66)
            } else {
                Rgba::rgb(32, 34, 44)
            },
            if state.style_button_hovered {
                Rgba::rgb(98, 104, 128)
            } else {
                Rgba::rgb(56, 60, 76)
            },
            text_primary,
            s,
        );
        if state.is_loading {
            c.draw_spinner(
                bounds.w * 0.5,
                bounds.h * 0.5 - 15.0 * s,
                11.0 * s,
                Rgba::rgba(192, 132, 252, 45),
                lock_text,
                state.animation_tick,
            );
            c.draw_text_single(
                msg,
                hero_sub_font,
                RectF::new(20.0 * s, bounds.h * 0.5 + 6.0 * s, bounds.w - 40.0 * s, 26.0 * s),
                text_muted,
                HAlign::Center,
                false,
            );
        } else {
            c.draw_text_wrapped(
                msg,
                hero_sub_font,
                bounds.inflate(-20.0 * s, 0.0),
                text_muted,
                HAlign::Center,
                VAlign::Center,
            );
        }
        c.stroke_rect(bounds, 1.0, outer_border);
        return;
    }

    let selected_choice = selected_choice.unwrap();
    let left_w = 236.0 * s;
    let left_rect = RectF::new(bounds.x, bounds.y, left_w, bounds.h);
    let right_rect = RectF::new(bounds.x + left_w, bounds.y, bounds.w - left_w, bounds.h);

    // Left Hero Stage
    c.set_clip(Some(left_rect));
    c.fill_rect(left_rect, left_bg);
    c.draw_ambient_glow(
        RectF::new(left_rect.x - 30.0 * s, left_rect.y - 24.0 * s, left_rect.w + 60.0 * s, 210.0 * s),
        selected_choice.accent_color,
        76,
    );

    let cover_sz = 134.0 * s;
    let cover_x = left_rect.x + (left_rect.w - cover_sz) * 0.5;
    let cover_y = left_rect.y + 24.0 * s;
    let cover_rect = RectF::new(cover_x, cover_y, cover_sz, cover_sz);
    c.fill_rounded_rect(
        RectF::new(cover_x + 2.0 * s, cover_y + 6.0 * s, cover_sz, cover_sz),
        16.0 * s,
        Rgba::rgba(0, 0, 0, 95),
    );
    c.draw_cover_art(selected_choice, cover_rect, 14.0 * s, monogram_font);
    c.stroke_rounded_rect(cover_rect, 14.0 * s, 1.0, Rgba::rgba(255, 255, 255, 55));

    let text_pad = 16.0 * s;
    let hero_title_rect = RectF::new(
        left_rect.x + text_pad,
        cover_rect.bottom() + 14.0 * s,
        left_rect.w - text_pad * 2.0,
        40.0 * s,
    );
    c.draw_text_wrapped(
        &selected_choice.title,
        hero_title_font,
        hero_title_rect,
        text_primary,
        HAlign::Center,
        VAlign::Top,
    );

    let hero_sub_rect = RectF::new(
        left_rect.x + text_pad,
        hero_title_rect.bottom() + 2.0 * s,
        left_rect.w - text_pad * 2.0,
        20.0 * s,
    );
    let sub = selected_choice.subtitle();
    c.draw_text_single(&sub, hero_sub_font, hero_sub_rect, text_muted, HAlign::Center, true);

    let is_sel_locked = state.locked_session == Some(&selected_choice.session);
    let status_text = if selected_choice.playing {
        if is_sel_locked {
            state.strings.playing_with_target()
        } else {
            state.strings.playing()
        }
    } else if is_sel_locked {
        state.strings.paused_with_target()
    } else {
        state.strings.paused()
    };
    let status_w = c.measure_width(status_text, pill_font);
    let extra_eq = if selected_choice.playing { 18.0 * s } else { 0.0 };
    let pill_w = (status_w + 22.0 * s + extra_eq).min(left_rect.w - 28.0 * s);
    let pill_h = 24.0 * s;
    let pill_rect = RectF::new(
        left_rect.x + (left_rect.w - pill_w) * 0.5,
        hero_sub_rect.bottom() + 12.0 * s,
        pill_w,
        pill_h,
    );
    c.fill_rounded_rect(pill_rect, pill_h * 0.5, Rgba::rgba(255, 255, 255, 30));
    c.stroke_rounded_rect(pill_rect, pill_h * 0.5, 1.0, Rgba::rgba(255, 255, 255, 40));

    if selected_choice.playing {
        c.draw_equalizer(
            pill_rect.x + 10.0 * s,
            pill_rect.y + (pill_h - 10.0 * s) * 0.5,
            12.0 * s,
            10.0 * s,
            playing_green,
            state.animation_tick,
        );
        c.draw_text_single(
            status_text,
            pill_font,
            RectF::new(
                pill_rect.x + 26.0 * s,
                pill_rect.y,
                pill_rect.w - 32.0 * s,
                pill_rect.h,
            ),
            text_primary,
            HAlign::Left,
            false,
        );
    } else {
        c.draw_text_single(status_text, pill_font, pill_rect, text_muted, HAlign::Center, false);
    }
    c.set_clip(None);

    // Vertical divider
    c.draw_line(right_rect.x, bounds.y, right_rect.x, bounds.bottom(), 1.0, divider);

    // Right Session Rail
    let r_pad_x = 14.0 * s;
    let r_top_h = 42.0 * s;
    c.draw_text_single(
        state.strings.split_rail_header(),
        header_font,
        RectF::new(right_rect.x + r_pad_x, right_rect.y, 200.0 * s, r_top_h),
        Rgba::rgb(206, 210, 222),
        HAlign::Left,
        false,
    );
    let progress = format!(
        "{} / {}",
        state.selected_index.unwrap_or(0) + 1,
        state.choices.len()
    );
    c.draw_text_single(
        &progress,
        foot_font,
        RectF::new(right_rect.right() - r_pad_x - 64.0 * s, right_rect.y, 64.0 * s, r_top_h),
        text_muted,
        HAlign::Right,
        false,
    );

    c.set_clip(Some(RectF::new(
        right_rect.x,
        right_rect.y + r_top_h,
        right_rect.w,
        (foot_y - (right_rect.y + r_top_h)).max(0.0),
    )));
    let visible = state.choices.len().saturating_sub(state.scroll_offset).min(5);
    for i in 0..visible {
        let idx = state.scroll_offset + i;
        let choice = &state.choices[idx];
        let row = split_row_rect(right_rect, i, s);
        let is_sel = state.selected_index == Some(idx);
        let is_hov = state.hovered_index == Some(idx);
        let is_locked = state.locked_session == Some(&choice.session);

        if is_sel {
            c.fill_rounded_rect(row, 10.0 * s, selected_bg);
            c.stroke_rounded_rect(row, 10.0 * s, 1.0, selected_border);
        } else if is_hov {
            c.fill_rounded_rect(row, 10.0 * s, hover_bg);
        }

        let dot_sz = 8.0 * s;
        let dot_x = row.x + 12.0 * s;
        let dot_y = row.y + (row.h - dot_sz) * 0.5;
        c.fill_ellipse(
            RectF::new(dot_x, dot_y, dot_sz, dot_sz),
            if choice.playing { playing_green } else { paused_dot },
        );

        let mut right_cursor = row.right() - 10.0 * s;
        if is_locked {
            let chip_lbl = state.strings.target_short();
            let bw = (c.measure_width(chip_lbl, pill_font) + 14.0 * s).max(34.0 * s);
            let bh = 19.0 * s;
            let chip = RectF::new(right_cursor - bw, row.y + (row.h - bh) * 0.5, bw, bh);
            c.fill_rounded_rect(chip, bh * 0.5, lock_fill);
            c.draw_text_single(chip_lbl, pill_font, chip, lock_text, HAlign::Center, false);
            right_cursor -= bw + 8.0 * s;
        }

        let text_left = dot_x + dot_sz + 11.0 * s;
        let text_w = (right_cursor - text_left).max(60.0 * s);
        c.draw_text_single(
            &choice.title,
            row_title_font,
            RectF::new(text_left, row.y + 6.0 * s, text_w, 20.0 * s),
            if is_sel { text_primary } else { Rgba::rgb(214, 216, 226) },
            HAlign::Left,
            true,
        );
        let rsub = choice.subtitle();
        c.draw_text_single(
            &rsub,
            row_sub_font,
            RectF::new(text_left, row.y + 25.0 * s, text_w, 17.0 * s),
            text_muted,
            HAlign::Left,
            true,
        );
    }
    c.set_clip(None);

    // Right footer
    let foot = RectF::new(right_rect.x, foot_y, right_rect.w, 34.0 * s);
    c.draw_line(foot.x, foot.y, foot.right(), foot.y, 1.0, divider);

    let key_y = foot.y + (foot.h - key_h) * 0.5;
    let key_bg = Rgba::rgb(32, 34, 44);
    let key_border = Rgba::rgb(56, 60, 76);

    let mut cx = foot.x + r_pad_x;
    cx = c.draw_key_badge("↑↓", foot_font, cx, key_y, key_h, key_bg, key_border, text_primary, s);
    cx += 4.0 * s;
    let sel_w = c.measure_width(state.strings.hint_select(), foot_font) + 10.0 * s;
    c.draw_text_single(
        state.strings.hint_select(),
        foot_font,
        RectF::new(cx, foot.y, sel_w, foot.h),
        text_muted,
        HAlign::Left,
        false,
    );
    cx += sel_w;
    cx = c.draw_key_badge("↵", foot_font, cx, key_y, key_h, key_bg, key_border, text_primary, s);
    cx += 4.0 * s;
    let tog_w = c.measure_width(state.strings.hint_cover_toggle(), foot_font) + 10.0 * s;
    c.draw_text_single(
        state.strings.hint_cover_toggle(),
        foot_font,
        RectF::new(cx, foot.y, tog_w, foot.h),
        text_muted,
        HAlign::Left,
        false,
    );

    c.draw_key_badge(
        state.strings.switch_style_button(),
        foot_font,
        style_btn.x,
        style_btn.y,
        style_btn.h,
        if state.style_button_hovered {
            Rgba::rgb(48, 51, 66)
        } else {
            key_bg
        },
        if state.style_button_hovered {
            Rgba::rgb(98, 104, 128)
        } else {
            key_border
        },
        text_primary,
        s,
    );

    let after_esc = c.draw_key_badge(
        "Esc",
        foot_font,
        esc_x,
        key_y,
        key_h,
        key_bg,
        key_border,
        text_primary,
        s,
    );
    c.draw_text_single(
        state.strings.hint_close(),
        foot_font,
        RectF::new(after_esc + 4.0 * s, foot.y, close_w, foot.h),
        text_muted,
        HAlign::Left,
        false,
    );

    c.stroke_rect(bounds, 1.0, outer_border);
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppLanguage;
    use tiny_skia::Pixmap;

    fn sample_choices() -> Vec<MediaChoice> {
        vec![
            MediaChoice {
                session: SessionId {
                    bus_name: "org.mpris.MediaPlayer2.spotify".into(),
                    owner: ":1.10".into(),
                },
                title: "Midnight City (Remastered)".into(),
                artist: "M83".into(),
                app_name: "Spotify".into(),
                playing: true,
                thumbnail: None,
                accent_color: Rgba::rgb(242, 184, 75),
            },
            MediaChoice {
                session: SessionId {
                    bus_name: "org.mpris.MediaPlayer2.firefox.instance_1".into(),
                    owner: ":1.20".into(),
                },
                title: "晴天 - 周杰伦 Live 现场版".into(),
                artist: "YouTube".into(),
                app_name: "Firefox".into(),
                playing: false,
                thumbnail: None,
                accent_color: Rgba::rgb(244, 63, 94),
            },
            MediaChoice {
                session: SessionId {
                    bus_name: "org.mpris.MediaPlayer2.vlc".into(),
                    owner: ":1.30".into(),
                },
                title: "Blade Runner 2049".into(),
                artist: "Hans Zimmer".into(),
                app_name: "VLC".into(),
                playing: false,
                thumbnail: None,
                accent_color: Rgba::rgb(56, 189, 248),
            },
        ]
    }

    #[test]
    fn render_all_five_themes_and_hit_test() {
        let choices = sample_choices();
        let locked = choices[0].session.clone();
        let mut text = TextEngine::new();
        let dump_dir = std::env::var("HOLDON_DUMP_PREVIEWS").ok();

        for &style in &PickerStyle::ALL {
            for &lang in &[AppLanguage::English, AppLanguage::Chinese] {
                let (w, h) = style.measure_logical_size(choices.len(), false);
                let scale = 2.0_f32;
                let pw = (w as f32 * scale) as u32;
                let ph = (h as f32 * scale) as u32;
                let mut pixmap = Pixmap::new(pw, ph).expect("pixmap");
                let bounds = RectF::new(0.0, 0.0, pw as f32, ph as f32);
                let state = PickerRenderState {
                    choices: &choices,
                    selected_index: Some(0),
                    hovered_index: Some(1),
                    style_button_hovered: false,
                    scroll_offset: 0,
                    locked_session: Some(&locked),
                    status_message: None,
                    is_loading: false,
                    animation_tick: 7,
                    strings: Strings::for_lang(lang),
                };

                {
                    let mut canvas = Canvas::new(&mut pixmap, &mut text);
                    style.paint(&mut canvas, bounds, &state, scale);
                }

                // Style button must be inside window bounds
                let btn = style.style_button_rect(bounds, state.strings, &mut text, scale);
                assert!(
                    btn.x >= 0.0 && btn.right() <= bounds.w,
                    "{style:?} {lang:?} btn={btn:?} bounds={bounds:?}"
                );
                assert!(
                    btn.y >= 0.0 && btn.bottom() <= bounds.h,
                    "{style:?} {lang:?} btn={btn:?} bounds={bounds:?}"
                );

                if let Some(dir) = &dump_dir {
                    if lang == AppLanguage::Chinese {
                        let path = format!("{dir}/{}.png", style.id());
                        pixmap.save_png(&path).expect("save png");
                    }
                }
            }
        }
    }
}
