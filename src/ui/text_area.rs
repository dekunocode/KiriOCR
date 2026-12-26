//! Multi-line IME-compatible text editor widget for GPUI 0.3.0 (used for OCR result editing).

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, Hsla, KeyBinding,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    ScrollEvent, ShapedLine, SharedString, Style, TextRun, UTF16Selection, UnderlineStyle, Window,
    actions, div, fill, point, prelude::*, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::ui::text_input::{utf8_to_utf16_offset, utf16_to_utf8_offset};
use crate::ui::theme::Theme;

actions!(
    snap_text_area,
    [
        Backspace,
        Delete,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
        Newline,
        Escape,
    ]
);

pub fn register_key_bindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some("SnapTextArea")),
        KeyBinding::new("delete", Delete, Some("SnapTextArea")),
        KeyBinding::new("left", Left, Some("SnapTextArea")),
        KeyBinding::new("right", Right, Some("SnapTextArea")),
        KeyBinding::new("up", Up, Some("SnapTextArea")),
        KeyBinding::new("down", Down, Some("SnapTextArea")),
        KeyBinding::new("shift-left", SelectLeft, Some("SnapTextArea")),
        KeyBinding::new("shift-right", SelectRight, Some("SnapTextArea")),
        KeyBinding::new("home", Home, Some("SnapTextArea")),
        KeyBinding::new("end", End, Some("SnapTextArea")),
        KeyBinding::new("ctrl-a", SelectAll, Some("SnapTextArea")),
        KeyBinding::new("ctrl-c", Copy, Some("SnapTextArea")),
        KeyBinding::new("ctrl-v", Paste, Some("SnapTextArea")),
        KeyBinding::new("ctrl-x", Cut, Some("SnapTextArea")),
        KeyBinding::new("enter", Newline, Some("SnapTextArea")),
        KeyBinding::new("escape", Escape, Some("SnapTextArea")),
    ]);
}

#[derive(Debug, Clone)]
pub enum TextAreaEvent {
    Changed,
    Escape,
    PasteImageRequested,
    /// Emitted when the user hovers or moves the cursor onto a different logical line (0-based).
    ActiveLineChanged(Option<usize>),
}

pub struct TextArea {
    id: SharedString,
    focus_handle: FocusHandle,
    content: String,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    /// `(logical_line_idx, byte_range_in_content, shaped_line)`
    last_lines: Vec<(usize, Range<usize>, ShapedLine)>,
    last_bounds: Option<Bounds<Pixels>>,
    last_line_height: Pixels,
    scroll_offset_y: Pixels,
    scroll_to_cursor: bool,
    is_selecting: bool,
    hovered_logical_line: Option<usize>,
    last_emitted_active_line: Option<usize>,
    external_highlight_line: Option<usize>,
    theme: Theme,
}

impl EventEmitter<TextAreaEvent> for TextArea {}

impl Focusable for TextArea {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextArea {
    pub fn new(
        id: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id: id.into(),
            focus_handle: cx.focus_handle(),
            content: String::new(),
            placeholder: placeholder.into(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_lines: Vec::new(),
            last_bounds: None,
            last_line_height: px(22.0),
            scroll_offset_y: px(0.0),
            scroll_to_cursor: false,
            is_selecting: false,
            hovered_logical_line: None,
            last_emitted_active_line: None,
            external_highlight_line: None,
            theme,
        }
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn set_text_silent(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.content = text.into().replace("\r\n", "\n").replace('\r', "\n");
        let len = self.content.len();
        self.selected_range = len..len;
        self.selection_reversed = false;
        self.marked_range = None;
        self.scroll_offset_y = px(0.0);
        self.scroll_to_cursor = false;
        self.hovered_logical_line = None;
        self.last_emitted_active_line = None;
        cx.notify();
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.placeholder = placeholder.into();
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn set_external_highlight_line(&mut self, line: Option<usize>, cx: &mut Context<Self>) {
        if self.external_highlight_line != line {
            self.external_highlight_line = line;
            cx.notify();
        }
    }

    fn emit_active_line_if_changed(&mut self, line: Option<usize>, cx: &mut Context<Self>) {
        if self.last_emitted_active_line != line {
            self.last_emitted_active_line = line;
            cx.emit(TextAreaEvent::ActiveLineChanged(line));
        }
    }

    fn logical_line_for_mouse_position(&self, pos: Point<Pixels>) -> Option<usize> {
        if self.content.is_empty() || self.last_lines.is_empty() {
            return None;
        }
        let bounds = self.last_bounds.as_ref()?;
        if pos.x < bounds.left()
            || pos.x > bounds.right()
            || pos.y < bounds.top()
            || pos.y > bounds.bottom()
        {
            return None;
        }
        let lh = f32::from(self.last_line_height).max(1.0);
        let rel_y = f32::from(pos.y - bounds.top() + self.scroll_offset_y);
        if rel_y < 0.0 {
            return None;
        }
        let visual_idx = (rel_y / lh) as usize;
        self.last_lines.get(visual_idx).map(|(logical, _, _)| *logical)
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn prev_grapheme_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_grapheme_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    fn clamp_char_boundary(&self, offset: usize) -> usize {
        let mut idx = offset.min(self.content.len());
        while idx > 0 && !self.content.is_char_boundary(idx) {
            idx -= 1;
        }
        idx
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let clamped = self.clamp_char_boundary(offset);
        self.selected_range = clamped..clamped;
        self.selection_reversed = false;
        self.scroll_to_cursor = true;
        let active_line = if self.content.is_empty() {
            None
        } else {
            Some(self.line_and_col_for_offset(clamped).0)
        };
        self.emit_active_line_if_changed(active_line, cx);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let clamped = self.clamp_char_boundary(offset);
        if self.selection_reversed {
            self.selected_range.start = clamped;
        } else {
            self.selected_range.end = clamped;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.scroll_to_cursor = true;
        let active_line = if self.content.is_empty() {
            None
        } else {
            Some(self.line_and_col_for_offset(clamped).0)
        };
        self.emit_active_line_if_changed(active_line, cx);
        cx.notify();
    }

    fn line_ranges(&self) -> Vec<Range<usize>> {
        let mut ranges = Vec::new();
        let mut start = 0;
        for (idx, ch) in self.content.char_indices() {
            if ch == '\n' {
                ranges.push(start..idx);
                start = idx + 1;
            }
        }
        ranges.push(start..self.content.len());
        ranges
    }

    fn line_and_col_for_offset(&self, offset: usize) -> (usize, usize, Range<usize>) {
        let ranges = self.line_ranges();
        for (li, r) in ranges.iter().enumerate() {
            if offset >= r.start && offset <= r.end {
                return (li, offset - r.start, r.clone());
            }
        }
        let last_idx = ranges.len().saturating_sub(1);
        let last = ranges[last_idx].clone();
        (last_idx, last.len(), last)
    }

    fn offset_from_utf16(&self, utf16_offset: usize) -> usize {
        utf16_to_utf8_offset(&self.content, utf16_offset)
    }

    fn offset_to_utf16(&self, utf8_offset: usize) -> usize {
        utf8_to_utf16_offset(&self.content, utf8_offset)
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let a = self.offset_from_utf16(range.start);
        let b = self.offset_from_utf16(range.end);
        a.min(b)..a.max(b)
    }

    fn clamp_range(&self, range: &Range<usize>) -> Range<usize> {
        let a = self.clamp_char_boundary(range.start);
        let b = self.clamp_char_boundary(range.end);
        a.min(b)..a.max(b)
    }

    fn index_for_mouse_position(&self, pos: Point<Pixels>) -> usize {
        if self.content.is_empty() || self.last_lines.is_empty() {
            return 0;
        }
        let Some(bounds) = self.last_bounds.as_ref() else {
            return self.content.len();
        };
        let lh = f32::from(self.last_line_height).max(1.0);
        let rel_y = f32::from(pos.y - bounds.top() + self.scroll_offset_y);
        let line_idx = if rel_y < 0.0 {
            0
        } else {
            ((rel_y / lh) as usize).min(self.last_lines.len() - 1)
        };
        let (_, range, shaped) = &self.last_lines[line_idx];
        let rel_x = (pos.x - bounds.left()).max(px(0.0));
        let col = shaped.closest_index_for_x(rel_x).min(range.len());
        (range.start + col).min(self.content.len())
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.prev_grapheme_boundary(self.cursor_offset());
            self.select_to(prev, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_grapheme_boundary(self.cursor_offset());
            self.select_to(next, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.prev_grapheme_boundary(self.cursor_offset());
            self.move_to(prev, cx);
        } else {
            self.move_to(self.selected_range.start, cx);
        }
    }

    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_grapheme_boundary(self.cursor_offset());
            self.move_to(next, cx);
        } else {
            self.move_to(self.selected_range.end, cx);
        }
    }

    fn up(&mut self, _: &Up, _: &mut Window, cx: &mut Context<Self>) {
        let ranges = self.line_ranges();
        let (li, col_bytes, cur_range) = self.line_and_col_for_offset(self.cursor_offset());
        if li == 0 {
            self.move_to(0, cx);
            return;
        }
        let col_chars = self.content[cur_range.start..cur_range.start + col_bytes]
            .chars()
            .count();
        let target_r = &ranges[li - 1];
        let target_col: usize = self.content[target_r.clone()]
            .chars()
            .take(col_chars)
            .map(char::len_utf8)
            .sum();
        self.move_to(target_r.start + target_col, cx);
    }

    fn down(&mut self, _: &Down, _: &mut Window, cx: &mut Context<Self>) {
        let ranges = self.line_ranges();
        let (li, col_bytes, cur_range) = self.line_and_col_for_offset(self.cursor_offset());
        if li + 1 >= ranges.len() {
            self.move_to(self.content.len(), cx);
            return;
        }
        let col_chars = self.content[cur_range.start..cur_range.start + col_bytes]
            .chars()
            .count();
        let target_r = &ranges[li + 1];
        let target_col: usize = self.content[target_r.clone()]
            .chars()
            .take(col_chars)
            .map(char::len_utf8)
            .sum();
        self.move_to(target_r.start + target_col, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        let prev = self.prev_grapheme_boundary(self.cursor_offset());
        self.select_to(prev, cx);
    }

    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        let next = self.next_grapheme_boundary(self.cursor_offset());
        self.select_to(next, cx);
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.selected_range = 0..self.content.len();
        self.selection_reversed = false;
        cx.notify();
    }

    fn home(&mut self, _: &Home, _: &mut Window, cx: &mut Context<Self>) {
        let (_, _, r) = self.line_and_col_for_offset(self.cursor_offset());
        self.move_to(r.start, cx);
    }

    fn end(&mut self, _: &End, _: &mut Window, cx: &mut Context<Self>) {
        let (_, _, r) = self.line_and_col_for_offset(self.cursor_offset());
        self.move_to(r.end, cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            return;
        }
        let slice = &self.content[self.selected_range.clone()];
        cx.write_to_clipboard(ClipboardItem::new_string(slice.to_string()));
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            return;
        }
        let slice = self.content[self.selected_range.clone()].to_string();
        cx.write_to_clipboard(ClipboardItem::new_string(slice));
        self.replace_text_in_range(None, "", window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        // Prefer clipboard image OCR when the clipboard holds an image and no text.
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text, window, cx);
        } else if crate::capture::clipboard_has_image() {
            cx.emit(TextAreaEvent::PasteImageRequested);
        }
    }

    fn newline(&mut self, _: &Newline, window: &mut Window, cx: &mut Context<Self>) {
        if self.marked_range.is_some() {
            return;
        }
        self.replace_text_in_range(None, "\n", window, cx);
    }

    fn escape(&mut self, _: &Escape, _: &mut Window, cx: &mut Context<Self>) {
        if self.marked_range.take().is_some() {
            cx.notify();
            return;
        }
        cx.emit(TextAreaEvent::Escape);
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.focus(&self.focus_handle, cx);
        self.is_selecting = true;
        let idx = self.index_for_mouse_position(event.position);
        if event.modifiers.shift {
            self.select_to(idx, cx);
        } else {
            self.move_to(idx, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            let idx = self.index_for_mouse_position(event.position);
            self.select_to(idx, cx);
        } else {
            let hovered = self.logical_line_for_mouse_position(event.position);
            if hovered != self.hovered_logical_line {
                self.hovered_logical_line = hovered;
                let active = hovered.or_else(|| {
                    (!self.content.is_empty())
                        .then(|| self.line_and_col_for_offset(self.cursor_offset()).0)
                });
                self.emit_active_line_if_changed(active, cx);
            }
        }
    }

    fn on_hover(&mut self, &hovered: &bool, _: &mut Window, cx: &mut Context<Self>) {
        if !hovered && self.hovered_logical_line.is_some() {
            self.hovered_logical_line = None;
            let fallback = (!self.content.is_empty() && !self.selected_range.is_empty())
                .then(|| self.line_and_col_for_offset(self.cursor_offset()).0);
            self.emit_active_line_if_changed(fallback, cx);
        }
    }

    fn on_scroll_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(self.last_line_height);
        let content_h = self.last_line_height * (self.last_lines.len().max(1) as f32);
        let view_h = self
            .last_bounds
            .map(|b| b.size.height)
            .unwrap_or(px(300.0));
        let max_scroll = (content_h - view_h).max(px(0.0));
        self.scroll_offset_y = (self.scroll_offset_y - delta.y).clamp(px(0.0), max_scroll);
        self.scroll_to_cursor = false;
        cx.notify();
    }
}

impl EntityInputHandler for TextArea {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|r| self.range_to_utf16(r))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked_range = None;
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw_range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let range = self.clamp_range(&raw_range);

        let clean = new_text.replace("\r\n", "\n").replace('\r', "\n");
        let mut updated = String::with_capacity(self.content.len() + clean.len());
        updated.push_str(&self.content[..range.start]);
        updated.push_str(&clean);
        updated.push_str(&self.content[range.end..]);

        let cursor = range.start + clean.len();
        self.content = updated;
        self.selected_range = cursor..cursor;
        self.selection_reversed = false;
        self.marked_range = None;
        self.scroll_to_cursor = true;

        cx.emit(TextAreaEvent::Changed);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw_range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let range = self.clamp_range(&raw_range);

        let clean = new_text.replace("\r\n", "\n").replace('\r', "\n");
        let mut updated = String::with_capacity(self.content.len() + clean.len());
        updated.push_str(&self.content[..range.start]);
        updated.push_str(&clean);
        updated.push_str(&self.content[range.end..]);

        self.content = updated;
        self.marked_range = if clean.is_empty() {
            None
        } else {
            Some(range.start..range.start + clean.len())
        };
        self.selected_range = new_selected_range_utf16
            .as_ref()
            .map(|r| {
                let a = range.start + utf16_to_utf8_offset(&clean, r.start);
                let b = range.start + utf16_to_utf8_offset(&clean, r.end);
                a.min(b)..a.max(b)
            })
            .unwrap_or_else(|| {
                let c = range.start + clean.len();
                c..c
            });
        self.selection_reversed = false;
        self.scroll_to_cursor = true;
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let lh = self.last_line_height;
        for (li, (_, lr, shaped)) in self.last_lines.iter().enumerate() {
            if range.start >= lr.start && range.start <= lr.end {
                let start_x = shaped.x_for_index(range.start - lr.start);
                let end_col = range.end.min(lr.end) - lr.start;
                let end_x = shaped.x_for_index(end_col);
                let top = bounds.top() + lh * (li as f32) - self.scroll_offset_y;
                return Some(Bounds::from_corners(
                    point(bounds.left() + start_x, top),
                    point(bounds.left() + end_x, top + lh),
                ));
            }
        }
        None
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.offset_to_utf16(self.index_for_mouse_position(point)))
    }
}

struct TextAreaElement {
    area: Entity<TextArea>,
    accent: Hsla,
    selection_bg: Hsla,
    highlight_bg: Hsla,
    placeholder_color: Hsla,
}

struct TextAreaPrepaint {
    lines: Vec<(usize, Range<usize>, ShapedLine)>,
    placeholder_line: Option<ShapedLine>,
    line_highlights: Vec<PaintQuad>,
    selections: Vec<PaintQuad>,
    cursor: Option<PaintQuad>,
    line_height: Pixels,
    scroll_offset_y: Pixels,
}

impl Element for TextAreaElement {
    type RequestLayoutState = ();
    type PrepaintState = TextAreaPrepaint;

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
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let area = self.area.read(cx);
        let is_empty = area.content.is_empty();
        let selected_range = area.selected_range.clone();
        let cursor_idx = area.cursor_offset();
        let marked_range = area.marked_range.clone();
        let mut scroll_y = area.scroll_offset_y;
        let should_scroll_to_cursor = area.scroll_to_cursor;

        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = window.line_height();
        let wrap_width = (bounds.size.width - px(4.0)).max(px(40.0));

        let ranges = area.line_ranges();
        let ext_highlight = area.external_highlight_line;
        let mut shaped_lines: Vec<(usize, Range<usize>, ShapedLine)> =
            Vec::with_capacity(ranges.len());

        let build_runs = |slice_range: &Range<usize>| -> Vec<TextRun> {
            let slice_len = slice_range.len();
            let base_run = TextRun {
                len: slice_len,
                font: style.font(),
                color: style.color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            if let Some(mk) = &marked_range
                && mk.start < slice_range.end
                && mk.end > slice_range.start
            {
                let a = mk.start.saturating_sub(slice_range.start);
                let b = (mk.end.min(slice_range.end)).saturating_sub(slice_range.start);
                vec![
                    TextRun {
                        len: a,
                        ..base_run.clone()
                    },
                    TextRun {
                        len: b.saturating_sub(a),
                        underline: Some(UnderlineStyle {
                            color: Some(self.accent),
                            thickness: px(1.5),
                            wavy: false,
                        }),
                        ..base_run.clone()
                    },
                    TextRun {
                        len: slice_len.saturating_sub(b),
                        ..base_run
                    },
                ]
                .into_iter()
                .filter(|run| run.len > 0)
                .collect()
            } else {
                vec![base_run]
            }
        };

        // Soft-wrap each logical line to `wrap_width` while keeping exact UTF-8 byte ranges
        // into `area.content` so selection, cursor, and IME bounds stay 100% accurate.
        for (logical_idx, r) in ranges.iter().enumerate() {
            if r.is_empty() {
                let runs = build_runs(r);
                let shaped = window
                    .text_system()
                    .shape_line(SharedString::default(), font_size, &runs, None);
                shaped_lines.push((logical_idx, r.clone(), shaped));
                continue;
            }

            let mut seg_start = r.start;
            while seg_start < r.end {
                let rem_range = seg_start..r.end;
                let rem_str = &area.content[rem_range.clone()];
                let rem_runs = build_runs(&rem_range);
                let rem_shaped = window.text_system().shape_line(
                    rem_str.to_string().into(),
                    font_size,
                    &rem_runs,
                    None,
                );

                if rem_shaped.width <= wrap_width {
                    shaped_lines.push((logical_idx, rem_range, rem_shaped));
                    break;
                }

                // Find the widest prefix that fits within `wrap_width`.
                let mut split_rel = rem_shaped.closest_index_for_x(wrap_width).min(rem_str.len());
                while split_rel > 0 && !rem_str.is_char_boundary(split_rel) {
                    split_rel -= 1;
                }
                // Step back if the chosen character itself slightly crosses `wrap_width`.
                while split_rel > 0 && rem_shaped.x_for_index(split_rel) > wrap_width {
                    let prev = rem_str[..split_rel]
                        .char_indices()
                        .next_back()
                        .map(|(i, _)| i)
                        .unwrap_or(0);
                    if prev == 0 {
                        break;
                    }
                    split_rel = prev;
                }
                // Ensure forward progress of at least one character.
                if split_rel == 0 {
                    split_rel = rem_str
                        .chars()
                        .next()
                        .map(char::len_utf8)
                        .unwrap_or(rem_str.len());
                }

                // Prefer breaking at an ASCII space if we'd otherwise split an ASCII word.
                if split_rel < rem_str.len()
                    && rem_str[split_rel..].starts_with(|c: char| c.is_ascii_alphanumeric())
                    && rem_str[..split_rel].ends_with(|c: char| c.is_ascii_alphanumeric())
                    && let Some(ws) = rem_str[..split_rel].rfind(' ')
                    && ws > 0
                {
                    split_rel = ws + 1;
                }

                let seg_end = seg_start + split_rel;
                let seg_range = seg_start..seg_end;
                let seg_runs = build_runs(&seg_range);
                let seg_shaped = window.text_system().shape_line(
                    area.content[seg_range.clone()].to_string().into(),
                    font_size,
                    &seg_runs,
                    None,
                );
                shaped_lines.push((logical_idx, seg_range, seg_shaped));
                seg_start = seg_end;
            }
        }

        let placeholder_line = if is_empty {
            let ph = area.placeholder.clone();
            let run = TextRun {
                len: ph.len(),
                font: style.font(),
                color: self.placeholder_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            Some(
                window
                    .text_system()
                    .shape_line(ph, font_size, &[run], None),
            )
        } else {
            None
        };

        let mut cursor_line_idx = 0;
        let mut cursor_x = px(0.0);
        for (li, (_, r, shaped)) in shaped_lines.iter().enumerate() {
            if cursor_idx >= r.start && cursor_idx <= r.end {
                cursor_line_idx = li;
                cursor_x = shaped.x_for_index(cursor_idx - r.start);
                break;
            }
        }
        let cursor_top = line_height * (cursor_line_idx as f32);
        let cursor_bottom = cursor_top + line_height;
        if should_scroll_to_cursor {
            if cursor_bottom - scroll_y > bounds.size.height {
                scroll_y = (cursor_bottom - bounds.size.height).max(px(0.0));
            }
            if cursor_top < scroll_y {
                scroll_y = cursor_top;
            }
        }
        let max_scroll =
            (line_height * (shaped_lines.len() as f32) - bounds.size.height).max(px(0.0));
        scroll_y = scroll_y.clamp(px(0.0), max_scroll);

        let mut line_highlights = Vec::new();
        if let Some(hl_logical) = ext_highlight {
            for (li, (logical_idx, _, _)) in shaped_lines.iter().enumerate() {
                if *logical_idx == hl_logical {
                    let y = bounds.top() + line_height * (li as f32) - scroll_y;
                    line_highlights.push(fill(
                        Bounds::from_corners(
                            point(bounds.left(), y),
                            point(bounds.right(), y + line_height),
                        ),
                        self.highlight_bg,
                    ));
                }
            }
        }

        let mut selections = Vec::new();
        let cursor = if selected_range.is_empty() {
            let y = bounds.top() + cursor_top - scroll_y;
            Some(fill(
                Bounds::new(
                    point(bounds.left() + cursor_x, y + px(2.0)),
                    size(px(2.0), (line_height - px(4.0)).max(px(12.0))),
                ),
                self.accent,
            ))
        } else {
            for (li, (_, r, shaped)) in shaped_lines.iter().enumerate() {
                if selected_range.end < r.start || selected_range.start > r.end {
                    continue;
                }
                let s0 = selected_range.start.max(r.start) - r.start;
                let s1 = selected_range.end.min(r.end) - r.start;
                let x0 = bounds.left() + shaped.x_for_index(s0);
                let mut x1 = bounds.left() + shaped.x_for_index(s1);
                if selected_range.end > r.end {
                    x1 = (x1 + px(6.0)).min(bounds.right());
                }
                let y = bounds.top() + line_height * (li as f32) - scroll_y;
                if x1 > x0 {
                    selections.push(fill(
                        Bounds::from_corners(
                            point(x0, y + px(1.0)),
                            point(x1, y + line_height - px(1.0)),
                        ),
                        self.selection_bg,
                    ));
                }
            }
            None
        };

        TextAreaPrepaint {
            lines: shaped_lines,
            placeholder_line,
            line_highlights,
            selections,
            cursor,
            line_height,
            scroll_offset_y: scroll_y,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.area.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.area.clone()),
            cx,
        );

        let lh = prepaint.line_height;
        let scroll_y = prepaint.scroll_offset_y;

        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            for hl in prepaint.line_highlights.drain(..) {
                window.paint_quad(hl);
            }
            for sel in prepaint.selections.drain(..) {
                window.paint_quad(sel);
            }
            if let Some(ph) = prepaint.placeholder_line.take() {
                let _ = ph.paint(bounds.origin, lh, gpui::TextAlign::Left, None, window, cx);
            } else {
                for (li, (_, _, shaped)) in prepaint.lines.iter().enumerate() {
                    let y = bounds.top() + lh * (li as f32) - scroll_y;
                    if y + lh < bounds.top() || y > bounds.bottom() {
                        continue;
                    }
                    let _ = shaped.paint(
                        point(bounds.left(), y),
                        lh,
                        gpui::TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                }
            }
            if focus_handle.is_focused(window)
                && let Some(cursor) = prepaint.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });

        let saved_lines = std::mem::take(&mut prepaint.lines);
        self.area.update(cx, |area, _| {
            area.last_lines = saved_lines;
            area.last_bounds = Some(bounds);
            area.last_line_height = lh;
            area.scroll_offset_y = scroll_y;
            area.scroll_to_cursor = false;
        });
    }
}

impl Render for TextArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        let border_color = if focused {
            self.theme.accent
        } else {
            self.theme.border
        };

        div()
            .id(self.id.clone())
            .key_context("SnapTextArea")
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .size_full()
            .p(px(12.0))
            .bg(self.theme.panel_bg)
            .border_1()
            .border_color(border_color)
            .rounded(px(8.0))
            .overflow_hidden()
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::escape))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_hover(cx.listener(Self::on_hover))
            .on_scroll(cx.listener(Self::on_scroll_wheel))
            .text_size(px(13.5))
            .line_height(px(22.0))
            .text_color(self.theme.text_primary)
            .child(TextAreaElement {
                area: cx.entity(),
                accent: self.theme.accent,
                selection_bg: self.theme.selection_bg,
                highlight_bg: self.theme.accent_soft,
                placeholder_color: self.theme.text_muted,
            })
    }
}
