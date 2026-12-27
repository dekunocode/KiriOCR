//! 3-second topmost bottom-right mini floating toast for Quick Mode.
//!
//! - Displays a 2-line preview of the copied text + `[1-Line]`, `[Table TSV]`, `[Open & Edit]`
//! - Auto-dismisses after 3.0 seconds; pauses auto-dismiss while mouse is hovering over the card
//! - Positioned via Win32 `SetWindowPos(..., HWND_TOPMOST, SWP_NOACTIVATE)` per `gpui-windows-dev`

use std::time::Duration;

use async_channel::Sender;
use gpui::{Context, CursorStyle, SharedString, Window, div, prelude::*, px};

use crate::formatter::FormatMode;
use crate::settings::UiLanguage;
use crate::ui::i18n;
use crate::ui::theme::{Theme, ThemeMode};
use crate::ux_logic::first_n_lines_preview;

pub const TOAST_LOGICAL_WIDTH: f32 = 356.0;
pub const TOAST_LOGICAL_HEIGHT: f32 = 128.0;
const AUTO_DISMISS_MS: u64 = 3_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatingToastAction {
    SwitchMode(FormatMode),
    OpenMain,
    Closed,
}

#[derive(Debug, Clone)]
pub struct FloatingToastPayload {
    pub theme_mode: ThemeMode,
    pub ui_language: UiLanguage,
    pub active_mode: FormatMode,
    pub engine_tag: String,
    pub text: String,
    pub is_appended: bool,
}

pub struct FloatingToastView {
    payload: FloatingToastPayload,
    action_tx: Sender<FloatingToastAction>,
    is_hovered: bool,
    dismiss_seq: u64,
    closed_sent: bool,
}

impl FloatingToastView {
    pub fn new(
        payload: FloatingToastPayload,
        action_tx: Sender<FloatingToastAction>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self {
            payload,
            action_tx,
            is_hovered: false,
            dismiss_seq: 0,
            closed_sent: false,
        };
        view.arm_auto_dismiss(AUTO_DISMISS_MS, window, cx);
        view
    }

    pub fn update_payload(
        &mut self,
        payload: FloatingToastPayload,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.payload = payload;
        self.arm_auto_dismiss(AUTO_DISMISS_MS, window, cx);
        cx.notify();
    }

    fn arm_auto_dismiss(&mut self, delay_ms: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_seq = self.dismiss_seq.wrapping_add(1);
        let seq = self.dismiss_seq;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(delay_ms))
                .await;
            let _ = this.update_in(cx, |view, window, _| {
                if view.dismiss_seq == seq && !view.is_hovered {
                    view.close_window(window);
                }
            });
        })
        .detach();
    }

    fn close_window(&mut self, window: &mut Window) {
        if !self.closed_sent {
            self.closed_sent = true;
            let _ = self.action_tx.try_send(FloatingToastAction::Closed);
        }
        window.remove_window();
    }

    fn on_hover(&mut self, &hovered: &bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_hovered == hovered {
            return;
        }
        self.is_hovered = hovered;
        if hovered {
            // Invalidate pending auto-dismiss timer while user hovers the floating card.
            self.dismiss_seq = self.dismiss_seq.wrapping_add(1);
        } else {
            // Resume auto-dismiss cleanly once the mouse leaves.
            self.arm_auto_dismiss(AUTO_DISMISS_MS, window, cx);
        }
        cx.notify();
    }

    fn render_mode_btn(
        &self,
        id: &'static str,
        label: &'static str,
        mode: FormatMode,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.payload.active_mode == mode;
        div()
            .id(id)
            .h(px(24.0))
            .px(px(8.0))
            .rounded(px(5.0))
            .bg(if active { t.accent_soft } else { t.card_bg })
            .border_1()
            .border_color(if active { t.accent } else { t.border })
            .hover(|st| st.bg(t.card_hover).border_color(t.accent))
            .cursor(CursorStyle::PointingHand)
            .flex()
            .items_center()
            .flex_shrink_0()
            .text_size(px(11.0))
            .font_weight(if active {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::MEDIUM
            })
            .text_color(if active { t.accent } else { t.text_primary })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.payload.active_mode = mode;
                let _ = this.action_tx.try_send(FloatingToastAction::SwitchMode(mode));
                this.arm_auto_dismiss(AUTO_DISMISS_MS, window, cx);
                cx.notify();
            }))
            .child(label)
    }
}

impl Render for FloatingToastView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.payload.theme_mode.to_theme();
        let s = i18n::strings(self.payload.ui_language);
        let header_title = if self.payload.is_appended {
            s.toast_appended_header
        } else {
            s.toast_copied_header
        };
        let preview_lines = first_n_lines_preview(&self.payload.text, 2, 42);
        let line1: SharedString = preview_lines.first().cloned().unwrap_or_default().into();
        let line2: Option<SharedString> = preview_lines.get(1).cloned().map(Into::into);

        div()
            .id("floating-toast-root")
            .size_full()
            .p(px(10.0))
            .rounded(px(10.0))
            .bg(t.panel_bg)
            .border_1()
            .border_color(if self.is_hovered { t.accent } else { t.border_subtle })
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(6.0))
            .on_hover(cx.listener(Self::on_hover))
            .child(
                // Top row: ✓ Copied · engine + close X
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .min_w_0()
                            .child(
                                div()
                                    .size(px(7.0))
                                    .rounded(px(999.0))
                                    .bg(t.success)
                                    .flex_shrink_0(),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.success)
                                    .flex_shrink_0()
                                    .child(header_title),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .overflow_hidden()
                                    .child(self.payload.engine_tag.clone()),
                            ),
                    )
                    .child(
                        div()
                            .id("toast-btn-close")
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .hover(|st| st.bg(t.card_hover))
                            .cursor(CursorStyle::PointingHand)
                            .flex_shrink_0()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .on_click(cx.listener(|this, _, window, _| {
                                this.close_window(window);
                            }))
                            .child("✕"),
                    ),
            )
            .child(
                // Middle: 2-line preview
                div()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .px(px(7.0))
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .bg(t.bar_bg)
                    .border_1()
                    .border_color(t.border)
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(2.0))
                    .overflow_hidden()
                    .child(
                        div()
                            .w_full()
                            .text_size(px(11.5))
                            .line_height(px(16.0))
                            .text_color(t.text_primary)
                            .child(line1),
                    )
                    .when_some(line2, |el, l2| {
                        el.child(
                            div()
                                .w_full()
                                .text_size(px(11.0))
                                .line_height(px(15.0))
                                .text_color(t.text_secondary)
                                .child(l2),
                        )
                    }),
            )
            .child(
                // Bottom action buttons: [1行] [表TSV]   [開いて編集]
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(self.render_mode_btn(
                                "toast-btn-single",
                                s.toast_btn_single_line,
                                FormatMode::SingleLine,
                                t,
                                cx,
                            ))
                            .child(self.render_mode_btn(
                                "toast-btn-tsv",
                                s.toast_btn_table_tsv,
                                FormatMode::TableTsv,
                                t,
                                cx,
                            ))
                            .child(self.render_mode_btn(
                                "toast-btn-md",
                                s.toast_btn_markdown,
                                FormatMode::Markdown,
                                t,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .id("toast-btn-open")
                            .h(px(24.0))
                            .px(px(9.0))
                            .rounded(px(5.0))
                            .bg(t.accent)
                            .hover(|st| st.bg(t.accent_hover))
                            .cursor(CursorStyle::PointingHand)
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.accent_text)
                            .on_click(cx.listener(|this, _, window, _| {
                                this.closed_sent = true;
                                let _ = this.action_tx.try_send(FloatingToastAction::OpenMain);
                                window.remove_window();
                            }))
                            .child(s.toast_btn_open_edit),
                    ),
            )
    }
}
