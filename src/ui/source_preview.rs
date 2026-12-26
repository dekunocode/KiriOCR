//! Side-by-side source image preview with interactive OCR line bounding-box overlays.
//!
//! - Renders the captured image aspect-fitted via `window.paint_image`
//! - Overlays translucent bounding boxes for every OCR line via `window.paint_quad`
//! - Syncs hover/selection highlights bidirectionally with `TextArea`
//! - Clicking any box on the image copies that single line to the clipboard

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, BorderStyle, Bounds, Context, Corners, CursorStyle, Edges, Element, ElementId, Entity,
    EventEmitter, GlobalElementId, Hsla, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    Pixels, RenderImage, Style, Window, div, point, prelude::*, px, quad, relative, rgba, size,
};

use crate::ui::theme::Theme;
use crate::ux_logic::{LineOverlayBox, fit_image_rect, hit_test_line_box};

#[derive(Debug, Clone)]
pub enum SourcePreviewEvent {
    HoveredLine(Option<usize>),
    ClickedLine { line_index: usize, text: String },
}

pub struct SourcePreviewView {
    image: Option<Arc<RenderImage>>,
    image_dims: (u32, u32),
    boxes: Vec<LineOverlayBox>,
    external_highlight_line: Option<usize>,
    hovered_box_line: Option<usize>,
    copied_box_line: Option<usize>,
    copied_flash_seq: u64,
    last_fit_bounds: Option<Bounds<Pixels>>,
    theme: Theme,
}

impl EventEmitter<SourcePreviewEvent> for SourcePreviewView {}

impl SourcePreviewView {
    pub fn new(theme: Theme) -> Self {
        Self {
            image: None,
            image_dims: (0, 0),
            boxes: Vec::new(),
            external_highlight_line: None,
            hovered_box_line: None,
            copied_box_line: None,
            copied_flash_seq: 0,
            last_fit_bounds: None,
            theme,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn has_image(&self) -> bool {
        self.image.is_some()
    }

    pub fn box_count(&self) -> usize {
        self.boxes.len()
    }

    pub fn set_content(
        &mut self,
        image: Option<Arc<RenderImage>>,
        image_dims: (u32, u32),
        boxes: Vec<LineOverlayBox>,
        cx: &mut Context<Self>,
    ) {
        if let Some(old) = self.image.take() {
            cx.drop_image(old, None);
        }
        self.image = image;
        self.image_dims = image_dims;
        self.boxes = boxes;
        self.external_highlight_line = None;
        self.hovered_box_line = None;
        self.copied_box_line = None;
        self.last_fit_bounds = None;
        cx.notify();
    }

    pub fn set_external_highlight_line(&mut self, line: Option<usize>, cx: &mut Context<Self>) {
        if self.external_highlight_line != line {
            self.external_highlight_line = line;
            cx.notify();
        }
    }

    fn hit_test_window_point(&self, pos: gpui::Point<Pixels>) -> Option<usize> {
        let fit = self.last_fit_bounds?;
        let fw = f32::from(fit.size.width);
        let fh = f32::from(fit.size.height);
        if fw <= 0.0 || fh <= 0.0 {
            return None;
        }
        let nx = f32::from(pos.x - fit.left()) / fw;
        let ny = f32::from(pos.y - fit.top()) / fh;
        hit_test_line_box(&self.boxes, nx, ny)
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let hit = self.hit_test_window_point(event.position);
        if hit != self.hovered_box_line {
            self.hovered_box_line = hit;
            cx.emit(SourcePreviewEvent::HoveredLine(hit));
            cx.notify();
        }
    }

    fn on_hover(&mut self, &hovered: &bool, _: &mut Window, cx: &mut Context<Self>) {
        if !hovered && self.hovered_box_line.is_some() {
            self.hovered_box_line = None;
            cx.emit(SourcePreviewEvent::HoveredLine(None));
            cx.notify();
        }
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let Some(hit_line) = self.hit_test_window_point(event.position) else {
            return;
        };
        let Some(b) = self.boxes.iter().find(|b| b.line_index == hit_line) else {
            return;
        };
        let text = b.text.clone();
        self.copied_box_line = Some(hit_line);
        self.copied_flash_seq = self.copied_flash_seq.wrapping_add(1);
        let seq = self.copied_flash_seq;
        cx.emit(SourcePreviewEvent::ClickedLine {
            line_index: hit_line,
            text,
        });
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1_100))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.copied_flash_seq == seq {
                    view.copied_box_line = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

struct SourcePreviewCanvas {
    view: Entity<SourcePreviewView>,
}

impl Element for SourcePreviewCanvas {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (image_opt, dims, boxes, active_line, copied_line, theme) = {
            let v = self.view.read(cx);
            (
                v.image.clone(),
                v.image_dims,
                v.boxes.clone(),
                v.hovered_box_line.or(v.external_highlight_line),
                v.copied_box_line,
                v.theme,
            )
        };

        let Some(render_img) = image_opt else {
            self.view.update(cx, |v, _| v.last_fit_bounds = None);
            return;
        };

        let (fx, fy, fw, fh) = fit_image_rect(
            f32::from(bounds.size.width),
            f32::from(bounds.size.height),
            dims.0,
            dims.1,
        );
        if fw <= 0.0 || fh <= 0.0 {
            self.view.update(cx, |v, _| v.last_fit_bounds = None);
            return;
        }

        let fit_bounds = Bounds::new(
            point(bounds.left() + px(fx), bounds.top() + px(fy)),
            size(px(fw), px(fh)),
        );

        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            let _ = window.paint_image(
                fit_bounds,
                fit_bounds,
                Corners::all(px(4.0)),
                render_img,
                0,
                false,
            );

            let base_border: Hsla = if theme.is_dark {
                rgba(0x38bdf868).into()
            } else {
                rgba(0x0284c778).into()
            };
            let base_fill: Hsla = if theme.is_dark {
                rgba(0x38bdf812).into()
            } else {
                rgba(0x0284c714).into()
            };
            let active_fill: Hsla = if theme.is_dark {
                rgba(0x38bdf83c).into()
            } else {
                rgba(0x0284c736).into()
            };
            let copied_fill: Hsla = if theme.is_dark {
                rgba(0x4ade8042).into()
            } else {
                rgba(0x15803d34).into()
            };

            for b in &boxes {
                let bx = fit_bounds.left() + px(b.norm_x * fw);
                let by = fit_bounds.top() + px(b.norm_y * fh);
                let bw = px((b.norm_w * fw).max(6.0));
                let bh = px((b.norm_h * fh).max(6.0));
                let box_bounds = Bounds::new(point(bx, by), size(bw, bh));

                let is_copied = copied_line == Some(b.line_index);
                let is_active = active_line == Some(b.line_index);

                let (fill_color, border_color, border_w) = if is_copied {
                    (copied_fill, theme.success, 2.0)
                } else if is_active {
                    (active_fill, theme.accent, 2.0)
                } else {
                    (base_fill, base_border, 1.0)
                };

                window.paint_quad(quad(
                    box_bounds,
                    Corners::all(px(2.0)),
                    fill_color,
                    Edges::all(px(border_w)),
                    border_color,
                    BorderStyle::Solid,
                ));
            }
        });

        self.view.update(cx, |v, _| {
            v.last_fit_bounds = Some(fit_bounds);
        });
    }
}

impl Render for SourcePreviewView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cursor = if self.hovered_box_line.is_some() {
            CursorStyle::PointingHand
        } else {
            CursorStyle::Arrow
        };

        div()
            .id("source-preview-canvas")
            .size_full()
            .p(px(6.0))
            .bg(self.theme.bar_bg)
            .border_1()
            .border_color(self.theme.border)
            .rounded(px(8.0))
            .overflow_hidden()
            .cursor(cursor)
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_hover(cx.listener(Self::on_hover))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .child(SourcePreviewCanvas { view: cx.entity() })
    }
}
