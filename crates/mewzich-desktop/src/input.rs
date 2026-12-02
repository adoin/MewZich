// Native IME approach adapted from GPUI 0.2.2 examples/input.rs (Apache-2.0,
// Zed Industries). See THIRD_PARTY_NOTICES.md. Styling and editing are local.
use crate::theme::{self, Palette};
use gpui::{prelude::*, *};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

actions!(
    entry,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Paste,
        Copy,
        Cut
    ]
);
pub struct Submitted;

pub fn bind_keys(cx: &mut App) {
    let mut bindings = vec![
        KeyBinding::new("backspace", Backspace, Some("MusicInput")),
        KeyBinding::new("delete", Delete, Some("MusicInput")),
        KeyBinding::new("left", Left, Some("MusicInput")),
        KeyBinding::new("right", Right, Some("MusicInput")),
        KeyBinding::new("shift-left", SelectLeft, Some("MusicInput")),
        KeyBinding::new("shift-right", SelectRight, Some("MusicInput")),
        KeyBinding::new("home", Home, Some("MusicInput")),
        KeyBinding::new("end", End, Some("MusicInput")),
    ];
    for key in ["ctrl", "cmd"] {
        bindings.extend([
            KeyBinding::new(&format!("{key}-a"), SelectAll, Some("MusicInput")),
            KeyBinding::new(&format!("{key}-v"), Paste, Some("MusicInput")),
            KeyBinding::new(&format!("{key}-c"), Copy, Some("MusicInput")),
            KeyBinding::new(&format!("{key}-x"), Cut, Some("MusicInput")),
        ]);
    }
    cx.bind_keys(bindings);
}

pub struct TextInput {
    pub palette: Palette,
    focus: FocusHandle,
    text: String,
    placeholder: SharedString,
    selection: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    layout: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
    scroll: Pixels,
    selecting: bool,
}
impl EventEmitter<Submitted> for TextInput {}
impl TextInput {
    pub fn new(placeholder: &str, palette: Palette, cx: &mut Context<Self>) -> Self {
        Self {
            palette,
            focus: cx.focus_handle(),
            text: String::new(),
            placeholder: placeholder.to_owned().into(),
            selection: 0..0,
            reversed: false,
            marked: None,
            layout: None,
            bounds: None,
            scroll: px(0.),
            selecting: false,
        }
    }
    pub fn value(&self) -> &str {
        &self.text
    }
    fn cursor(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }
    fn move_to(&mut self, position: usize, extend: bool, cx: &mut Context<Self>) {
        if extend {
            let anchor = if self.reversed {
                self.selection.end
            } else {
                self.selection.start
            };
            self.selection = anchor.min(position)..anchor.max(position);
            self.reversed = position < anchor;
        } else {
            self.selection = position..position;
            self.reversed = false;
        }
        cx.notify();
    }
    fn previous(&self) -> usize {
        self.text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .take_while(|i| *i < self.cursor())
            .last()
            .unwrap_or(0)
    }
    fn next(&self) -> usize {
        self.text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .find(|i| *i > self.cursor())
            .unwrap_or(self.text.len())
    }
    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        let p = if self.selection.is_empty() {
            self.previous()
        } else {
            self.selection.start
        };
        self.move_to(p, false, cx);
    }
    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        let p = if self.selection.is_empty() {
            self.next()
        } else {
            self.selection.end
        };
        self.move_to(p, false, cx);
    }
    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.previous(), true, cx);
    }
    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.next(), true, cx);
    }
    fn all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.selection = 0..self.text.len();
        self.reversed = false;
        cx.notify();
    }
    fn home(&mut self, _: &Home, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, false, cx);
    }
    fn end(&mut self, _: &End, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.text.len(), false, cx);
    }
    fn backspace(&mut self, _: &Backspace, w: &mut Window, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            self.selection = self.previous()..self.cursor();
        }
        self.replace_text_in_range(None, "", w, cx);
    }
    fn delete(&mut self, _: &Delete, w: &mut Window, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            self.selection.end = self.next();
        }
        self.replace_text_in_range(None, "", w, cx);
    }
    fn paste(&mut self, _: &Paste, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = cx.read_from_clipboard().and_then(|c| c.text()) {
            self.replace_text_in_range(None, &s.replace(['\r', '\n', '\t'], " "), w, cx);
        }
    }
    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.text[self.selection.clone()].to_string(),
            ));
        }
    }
    fn cut(&mut self, _: &Cut, w: &mut Window, cx: &mut Context<Self>) {
        self.copy(&Copy, w, cx);
        self.replace_text_in_range(None, "", w, cx);
    }
    fn utf8(&self, index: usize) -> usize {
        Self::utf8_in(&self.text, index)
    }
    fn utf8_in(text: &str, index: usize) -> usize {
        let mut count = 0;
        for (i, ch) in text.char_indices() {
            if count >= index {
                return i;
            }
            count += ch.len_utf16();
        }
        text.len()
    }
    fn utf16(&self, index: usize) -> usize {
        self.text[..index].encode_utf16().count()
    }
    fn to_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.utf16(r.start)..self.utf16(r.end)
    }
    fn from_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.utf8(r.start)..self.utf8(r.end)
    }
    fn hit(&self, position: Point<Pixels>) -> usize {
        match (&self.layout, self.bounds) {
            (Some(line), Some(bounds)) if !self.text.is_empty() => line
                .closest_index_for_x(position.x - bounds.left() + self.scroll)
                .min(self.text.len()),
            _ => 0,
        }
    }
}
impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.from_utf16(&range);
        *actual = Some(self.to_utf16(&range));
        Some(self.text[range].to_string())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.to_utf16(&self.selection),
            reversed: self.reversed,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| self.to_utf16(r))
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .as_ref()
            .map(|r| self.from_utf16(r))
            .or(self.marked.clone())
            .unwrap_or(self.selection.clone());
        if self.text.len() - range.len() + text.len() > 2048 {
            return;
        }
        self.text.replace_range(range.clone(), text);
        self.selection = range.start + text.len()..range.start + text.len();
        self.reversed = false;
        self.marked = None;
        cx.notify();
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .as_ref()
            .map(|r| self.from_utf16(r))
            .or(self.marked.clone())
            .unwrap_or(self.selection.clone());
        if self.text.len() - range.len() + text.len() > 2048 {
            return;
        }
        self.text.replace_range(range.clone(), text);
        self.marked = (!text.is_empty()).then_some(range.start..range.start + text.len());
        self.selection = selected
            .map(|r| {
                range.start + Self::utf8_in(text, r.start)..range.start + Self::utf8_in(text, r.end)
            })
            .unwrap_or(range.start + text.len()..range.start + text.len());
        self.reversed = false;
        cx.notify();
    }
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.from_utf16(&range);
        let line = self.layout.as_ref()?;
        Some(Bounds::from_corners(
            point(
                bounds.left() + line.x_for_index(range.start) - self.scroll,
                bounds.top(),
            ),
            point(
                bounds.left() + line.x_for_index(range.end) - self.scroll,
                bounds.bottom(),
            ),
        ))
    }
    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.utf16(self.hit(point)))
    }
}

struct PaintedInput {
    line: ShapedLine,
    selection: Range<usize>,
    cursor: usize,
    scroll: Pixels,
    color: Hsla,
    focused: bool,
}
impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let input = cx.entity();
        let paint_input = input.clone();
        let p = self.palette;
        theme::recessed(p)
            .id("native-input")
            .flex()
            .items_center()
            .w_full()
            .px_4()
            .py_3()
            .min_w_0()
            .key_context("MusicInput")
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "enter" && this.marked.is_none() {
                    cx.emit(Submitted);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                    this.focus.focus(w, cx);
                    let pos = this.hit(e.position);
                    this.move_to(pos, e.modifiers.shift, cx);
                    this.selecting = true;
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if this.selecting {
                    this.move_to(this.hit(e.position), true, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let text_input = input.read(cx);
                        let style = window.text_style();
                        let text: SharedString = if text_input.text.is_empty() {
                            text_input.placeholder.clone()
                        } else {
                            text_input.text.clone().into()
                        };
                        let run = TextRun {
                            len: text.len(),
                            font: style.font(),
                            color: if text_input.text.is_empty() {
                                p.muted()
                            } else {
                                p.text()
                            },
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let line = window.text_system().shape_line(text, px(14.), &[run], None);
                        let cursor = text_input.cursor();
                        let x = line.x_for_index(cursor);
                        let scroll = text_input
                            .scroll
                            .max(x - bounds.size.width + px(3.))
                            .min(x)
                            .max(px(0.));
                        PaintedInput {
                            line,
                            selection: text_input.selection.clone(),
                            cursor,
                            scroll,
                            color: p.accent(),
                            focused: text_input.focus.is_focused(window),
                        }
                    },
                    move |bounds, state, window, cx| {
                        window.handle_input(
                            &paint_input.read(cx).focus,
                            ElementInputHandler::new(bounds, paint_input.clone()),
                            cx,
                        );
                        window.with_content_mask(Some(ContentMask { bounds }), |window| {
                            let origin = point(bounds.left() - state.scroll, bounds.top());
                            if state.focused && !state.selection.is_empty() {
                                window.paint_quad(fill(
                                    Bounds::from_corners(
                                        point(
                                            origin.x
                                                + state.line.x_for_index(state.selection.start),
                                            bounds.top(),
                                        ),
                                        point(
                                            origin.x + state.line.x_for_index(state.selection.end),
                                            bounds.bottom(),
                                        ),
                                    ),
                                    hsla(state.color.h, state.color.s, state.color.l, 0.20),
                                ));
                            }
                            let _ = state.line.paint(
                                origin,
                                px(24.),
                                TextAlign::Left,
                                None,
                                window,
                                cx,
                            );
                            if state.focused && state.selection.is_empty() {
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(
                                            origin.x + state.line.x_for_index(state.cursor),
                                            bounds.top(),
                                        ),
                                        size(px(1.5), bounds.size.height),
                                    ),
                                    state.color,
                                ));
                            }
                        });
                        paint_input.update(cx, |this, _| {
                            this.layout = Some(state.line);
                            this.bounds = Some(bounds);
                            this.scroll = state.scroll;
                        });
                    },
                )
                .h(px(24.))
                .w_full(),
            )
    }
}
