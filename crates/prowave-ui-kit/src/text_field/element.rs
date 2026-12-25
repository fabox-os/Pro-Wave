//! Shapes and paints a field's text, selection, composition underline and caret, registers the
//! platform's text input and follows a drag.

use gpui::{
    fill, point, px, relative, size, App, AvailableSpace, Bounds, DispatchPhase, Element,
    ElementId, ElementInputHandler, Entity, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, SharedString, Size, Style, TextAlign, TextRun,
    TextStyle, UnderlineStyle, Window, WrappedLine,
};

use super::layout::Shaped;
use super::TextField;
use crate::control::point_of;
use crate::words::word;
use crate::Theme;

/// The width of the caret, in points.
const CARET: f32 = 1.5;

/// The text of a field, which fills its width.
pub(super) struct TextElement {
    pub field: Entity<TextField>,
}

pub(super) struct Painted {
    shaped: Shaped,
    selection: Vec<PaintQuad>,
    caret: Option<PaintQuad>,
    /// Shown while the field is empty.
    placeholder: Option<WrappedLine>,
}

fn shape(
    text: SharedString,
    marked: Option<std::ops::Range<usize>>,
    color: Hsla,
    wrap: Option<Pixels>,
    style: &TextStyle,
    window: &mut Window,
) -> Vec<WrappedLine> {
    let run = TextRun {
        len: text.len(),
        font: style.font(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let underline = Some(UnderlineStyle {
        color: Some(color),
        thickness: px(1.0),
        wavy: false,
    });
    let runs = match marked {
        Some(marked) => vec![
            TextRun {
                len: marked.start,
                ..run.clone()
            },
            TextRun {
                len: marked.len(),
                underline,
                ..run.clone()
            },
            TextRun {
                len: text.len() - marked.end,
                ..run
            },
        ],
        None => vec![run],
    };
    let font_size = style.font_size.to_pixels(window.rem_size());
    // Shaping only fails if the platform's text system does.
    window
        .text_system()
        .shape_text(text, font_size, &runs, wrap, None)
        .map(|lines| lines.into_vec())
        .unwrap_or_default()
}

/// The width text wraps at: what there is, less the caret.
fn wrap_at(width: Pixels, window: &Window) -> Pixels {
    (width - px((CARET + 1.0) * point_of(window))).max(px(1.0))
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = Painted;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let field = self.field.read(cx);
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        if !field.model.multiline() {
            style.size.height = window.line_height().into();
            return (window.request_layout(style, [], cx), ());
        }
        let text: SharedString = field.model.text().to_string().into();
        let line_height = window.line_height();
        // The measuring runs later, outside what the field's own box says about the text.
        let written = window.text_style();
        let id = window.request_measured_layout(style, move |known, available, window, _| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let wrap = width.map(|width| wrap_at(width, window));
            let lines = shape(text.clone(), None, written.color, wrap, &written, window);
            let shaped = Shaped::new(text.clone(), lines, line_height);
            Size {
                width: width.unwrap_or_else(|| shaped.text_width()),
                height: shaped.height(),
            }
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let theme = *cx.global::<Theme>();
        let field = self.field.read(cx);
        let text: SharedString = field.model.text().to_string().into();
        let marked = field.model.marked();
        let multiline = field.model.multiline();
        let focused = field.focus.is_focused(window) && !field.disabled;
        let selection = field.model.selection();
        let head = field.model.head();
        let caret_on = field.caret_on;
        let placeholder = word(&field.placeholder);
        let (reveal, mut scroll_x, scroll) = (field.reveal, field.scroll_x, field.scroll.clone());

        let line_height = window.line_height();
        let color = window.text_style().color;
        let wrap = multiline.then(|| wrap_at(bounds.size.width, window));
        let lines = shape(
            text.clone(),
            marked,
            color,
            wrap,
            &window.text_style(),
            window,
        );
        let mut shaped = Shaped::new(text.clone(), lines, line_height);
        let caret = shaped.position(head);
        let caret_w = px(CARET * point_of(window));
        let view = if multiline {
            scroll.bounds().size.height.max(line_height)
        } else {
            bounds.size.height
        };

        if multiline {
            if reveal {
                // The scroll container has placed this element already: move it for the next
                // frame.
                let offset = scroll.offset();
                let mut y = offset.y;
                if caret.y + y < Pixels::ZERO {
                    y = -caret.y;
                } else if caret.y + line_height + y > view {
                    y = view - caret.y - line_height;
                }
                if y != offset.y {
                    scroll.set_offset(point(offset.x, y));
                    let field = self.field.clone();
                    window.defer(cx, move |_, cx| field.update(cx, |_, cx| cx.notify()));
                }
            }
            scroll_x = Pixels::ZERO;
        } else {
            let room = bounds.size.width - caret_w;
            if !focused {
                scroll_x = Pixels::ZERO;
            } else if reveal {
                scroll_x = scroll_x.min(caret.x).max(caret.x - room);
            }
            let most = (shaped.text_width() - room).max(Pixels::ZERO);
            scroll_x = scroll_x.max(Pixels::ZERO).min(most);
        }
        shaped.origin = bounds.origin - point(scroll_x, Pixels::ZERO);
        shaped.width = bounds.size.width;
        shaped.view_height = view;

        let selected = if selection.is_empty() || !focused {
            Vec::new()
        } else {
            shaped
                .selected(selection)
                .into_iter()
                .map(|(x, y, width)| {
                    let at = shaped.origin + point(x, y);
                    fill(
                        Bounds::new(at, size(width, line_height)),
                        theme.text_selection,
                    )
                })
                .collect()
        };
        let caret = (focused && caret_on).then(|| {
            let at = shaped.origin + caret;
            fill(Bounds::new(at, size(caret_w, line_height)), theme.caret)
        });
        let placeholder = (text.is_empty() && !placeholder.is_empty())
            .then(|| {
                let style = window.text_style();
                shape(
                    placeholder,
                    None,
                    theme.text_dim.into(),
                    None,
                    &style,
                    window,
                )
            })
            .and_then(|lines| lines.into_iter().next());

        self.field.update(cx, |field, _| {
            field.scroll_x = scroll_x;
            field.reveal = false;
        });
        Painted {
            shaped,
            selection: selected,
            caret,
            placeholder,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        painted: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let field = self.field.read(cx);
        let focus = field.focus.clone();
        let (disabled, dragging) = (field.disabled, field.drag.is_some());
        if !disabled {
            let handler = ElementInputHandler::new(bounds, self.field.clone());
            window.handle_input(&focus, handler, cx);
        }
        for quad in painted.selection.drain(..) {
            window.paint_quad(quad);
        }
        let shaped = &painted.shaped;
        let line_height = shaped.line_height;
        let placeholder = painted.placeholder.iter().map(|l| (l, bounds.origin));
        for (line, at) in shaped.lines().chain(placeholder) {
            // Painting only fails if a glyph cannot be rasterized.
            let _ = line.paint(at, line_height, TextAlign::Left, None, window, cx);
        }
        if let Some(caret) = painted.caret.take() {
            window.paint_quad(caret);
        }

        if dragging {
            let field = self.field.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    field.update(cx, |field, cx| field.drag_to(event, window, cx));
                }
            });
            let field = self.field.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    field.update(cx, |field, cx| field.drag_end(cx));
                }
            });
        }
        let shaped = std::mem::replace(
            &mut painted.shaped,
            Shaped::new(SharedString::default(), [], line_height),
        );
        self.field
            .update(cx, |field, _| field.layout = Some(shaped));
    }
}
