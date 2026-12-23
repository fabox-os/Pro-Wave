//! Where a menu goes: inside the window, flipped to the other side of its button or the pointer
//! when there is no room, and cut to the window's height (it then scrolls) when it is taller.
//! Heights are known from the entries, so no frame is needed to find them; widths are GPUI's.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{point, px, Bounds, Pixels, Point, Size};

use super::MenuEntry;
use crate::Metrics;

/// The bounds of the control a menu belongs to, filled in as the control is laid out.
#[derive(Clone, Debug, Default)]
pub struct Target(Rc<Cell<Bounds<Pixels>>>);

impl Target {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self) -> Bounds<Pixels> {
        self.0.get()
    }

    pub fn set(&self, bounds: Bounds<Pixels>) {
        self.0.set(bounds);
    }
}

/// What a menu opens against.
#[derive(Clone, Debug)]
pub enum Anchoring {
    /// A context menu, its top left at the pointer.
    At(Point<Pixels>),
    /// A pull-down under its button or menu title.
    Below(Target),
    /// A pop-up button's menu: the entry of this index lies over the button.
    Over(Target, usize),
}

/// The edge of a menu, in points; part of its height.
pub(crate) const BORDER: f32 = 1.0;

pub(crate) fn row_height(entry: &MenuEntry, m: &Metrics) -> f32 {
    match entry {
        MenuEntry::Separator => m.menu_separator_h,
        _ => m.menu_row_h,
    }
}

/// The top of the entry `index` from the top of its menu, in points.
pub(crate) fn row_top(entries: &[MenuEntry], index: usize, m: &Metrics) -> f32 {
    let above: f32 = entries.iter().take(index).map(|e| row_height(e, m)).sum();
    BORDER + m.menu_pad + above
}

/// The height of a whole menu, in points.
pub(crate) fn content_height(entries: &[MenuEntry], m: &Metrics) -> f32 {
    row_top(entries, entries.len(), m) + m.menu_pad + BORDER
}

/// Where a menu is put, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    pub origin: Point<Pixels>,
    /// How much of it shows.
    pub height: Pixels,
    /// How far down it starts scrolled.
    pub scroll: Pixels,
}

/// The sizes a placement needs, in pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sizes {
    pub content: Pixels,
    /// The top of the entry that lies over a pop-up button, and the height of a row.
    pub chosen_top: Pixels,
    pub row: Pixels,
    pub margin: Pixels,
}

impl Sizes {
    /// The frame of a menu of this size at `y`, moved and cut to stay in a window `tall`.
    fn within(&self, x: Pixels, y: Pixels, tall: Pixels) -> Frame {
        let height = self.content.min(tall - self.margin - self.margin);
        let y = y.min(tall - self.margin - height).max(self.margin);
        Frame {
            origin: point(x, y),
            height,
            scroll: px(0.0),
        }
    }
}

/// The frame of the first menu. `indent` is how far left of its button a pop-up menu starts, so
/// that its titles line up with the button's.
pub(crate) fn frame(
    anchoring: &Anchoring,
    sizes: Sizes,
    indent: Pixels,
    viewport: Size<Pixels>,
) -> Frame {
    let tall = viewport.height;
    let (content, margin) = (sizes.content, sizes.margin);
    match anchoring {
        Anchoring::At(at) => {
            // Above the pointer if only that side holds all of it.
            let fits_below = at.y + content <= tall - margin;
            let y = if !fits_below && at.y - content >= margin {
                at.y - content
            } else {
                at.y
            };
            sizes.within(at.x, y, tall)
        }
        Anchoring::Below(target) => {
            let button = target.get();
            let below = tall - margin - button.bottom();
            let above = button.top() - margin;
            let (y, height) = if content <= below {
                (button.bottom(), content)
            } else if content <= above {
                (button.top() - content, content)
            } else if below >= above {
                (button.bottom(), below)
            } else {
                (margin, above)
            };
            Frame {
                origin: point(button.left(), y),
                height,
                scroll: px(0.0),
            }
        }
        Anchoring::Over(target, _) => {
            let button = target.get();
            let middle = button.center().y;
            let chosen_middle = sizes.chosen_top + sizes.row * 0.5;
            let mut frame = sizes.within(button.left() - indent, middle - chosen_middle, tall);
            if content > frame.height {
                let wanted = chosen_middle - (middle - frame.origin.y);
                frame.scroll = wanted.max(px(0.0)).min(content - frame.height);
            }
            frame
        }
    }
}

/// The frame of a submenu whose first entry should line up with the row at `row_y`. Its side
/// of the parent menu is GPUI's choice.
pub(crate) fn sub_frame(
    x: Pixels,
    row_y: Pixels,
    sizes: Sizes,
    pad: Pixels,
    tall: Pixels,
) -> Frame {
    sizes.within(x, row_y - pad, tall)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    fn sizes(content: f32) -> Sizes {
        Sizes {
            content: px(content),
            chosen_top: px(30.0),
            row: px(20.0),
            margin: px(5.0),
        }
    }

    fn button(x: f32, y: f32) -> Target {
        let target = Target::new();
        target.set(Bounds {
            origin: point(px(x), px(y)),
            size: size(px(80.0), px(20.0)),
        });
        target
    }

    fn at(anchoring: Anchoring, content: f32) -> (f32, f32, f32) {
        let view = size(px(800.0), px(600.0));
        let f = frame(&anchoring, sizes(content), px(10.0), view);
        (f.origin.y.into(), f.height.into(), f.scroll.into())
    }

    #[test]
    fn a_context_menu_flips_above_the_pointer_then_slides_then_scrolls() {
        let pointer = |y| Anchoring::At(point(px(100.0), px(y)));
        assert_eq!(at(pointer(100.0), 200.0), (100.0, 200.0, 0.0));
        assert_eq!(at(pointer(500.0), 200.0), (300.0, 200.0, 0.0), "flipped");
        assert_eq!(at(pointer(300.0), 400.0), (195.0, 400.0, 0.0), "slid up");
        assert_eq!(at(pointer(300.0), 900.0), (5.0, 590.0, 0.0), "cut");
    }

    #[test]
    fn a_pull_down_takes_the_side_with_room_and_scrolls_when_neither_has() {
        let below = |y| Anchoring::Below(button(10.0, y));
        assert_eq!(at(below(0.0), 200.0), (20.0, 200.0, 0.0));
        assert_eq!(at(below(0.0), 900.0), (20.0, 575.0, 0.0), "a menu bar menu");
        assert_eq!(at(below(500.0), 200.0), (300.0, 200.0, 0.0), "above");
        assert_eq!(at(below(400.0), 900.0), (5.0, 395.0, 0.0), "cut above");
    }

    #[test]
    fn a_pop_up_lays_the_chosen_entry_over_its_button() {
        let over = |y| Anchoring::Over(button(50.0, y), 1);
        // The button's middle is at y + 10, the chosen entry's 40 below the menu's top.
        assert_eq!(at(over(200.0), 100.0), (170.0, 100.0, 0.0));
        assert_eq!(at(over(0.0), 100.0), (5.0, 100.0, 0.0));
        assert_eq!(at(over(570.0), 100.0), (495.0, 100.0, 0.0));
        assert_eq!(at(over(10.0), 900.0), (5.0, 590.0, 25.0), "scrolled to it");
    }
}
