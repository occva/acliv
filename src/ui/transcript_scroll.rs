use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::component::scroll::ScrollbarHandle;
use gpui_kit::component::text::{TextView, TextViewState};
use gpui_kit::*;

const HEIGHT_HINT: Pixels = px(96.);
const OVERDRAW: Pixels = px(1000.);

// Keep the parser alive between measuring a long row above the viewport and
// painting it. A new TextView would otherwise start out empty again.
struct Document {
    row: usize,
    text: SharedString,
    state: Entity<TextViewState>,
}

#[derive(Clone)]
pub(crate) struct TranscriptScroll {
    pub list: ListState,
    upward: Rc<Cell<Pixels>>,
    documents: Rc<RefCell<HashMap<usize, Document>>>,
}

impl TranscriptScroll {
    pub fn new() -> Self {
        let list = ListState::new(0, ListAlignment::Top, OVERDRAW);
        let documents = Rc::new(RefCell::new(HashMap::<usize, Document>::new()));
        let parsers = documents.clone();
        list.set_item_measurement_readiness(move |row, cx| {
            parsers
                .borrow()
                .values()
                .all(|doc| doc.row != row || !doc.state.read(cx).is_parsing())
        });
        Self {
            list,
            upward: Rc::new(Cell::new(px(0.))),
            documents,
        }
    }

    pub fn reset(&self, count: usize) {
        self.documents.borrow_mut().clear();
        self.list.reset_with_uniform_height(count, HEIGHT_HINT);
        self.list.set_follow_mode(FollowMode::Tail);
        self.jump_to(0);
    }

    pub fn resize(&self, count: usize) {
        let old = self.list.item_count();
        if count > old {
            self.list.splice(old..old, count - old);
            self.list.clone().with_uniform_item_height(HEIGHT_HINT);
        } else if count < old {
            self.list.splice(count..old, 0);
        }
    }

    pub fn jump_to(&self, row: usize) {
        self.upward.set(px(0.));
        self.list.scroll_to(ListOffset {
            item_ix: row,
            offset_in_item: px(0.),
        });
    }

    pub fn follow_tail(&self) {
        self.upward.set(px(0.));
        self.list.set_follow_mode(FollowMode::Tail);
    }

    pub fn markdown(
        &self,
        row: usize,
        index: usize,
        text: &SharedString,
        window: &mut Window,
        cx: &mut App,
    ) -> TextView {
        // GPUI Base 1.1 parses full replacements over 4 KiB asynchronously.
        if text.len() <= 4096 {
            return TextView::markdown(("transcript-text", index), text.clone());
        }
        let mut docs = self.documents.borrow_mut();
        let doc = docs.entry(index).or_insert_with(|| Document {
            row,
            text: text.clone(),
            state: cx.new(|cx| TextViewState::markdown(text, cx)),
        });
        doc.row = row;
        if doc.text != *text {
            doc.text = text.clone();
            doc.state.update(cx, |state, cx| state.set_text(text, cx));
        }
        if doc.state.read(cx).is_parsing() {
            window.request_animation_frame();
        }
        TextView::new(&doc.state)
    }

    pub fn prepare(&self, width: Pixels, window: &mut Window, cx: &mut App) {
        // GPUI clears all size hints during the first layout and on resize.
        if width != self.list.viewport_bounds().size.width {
            let list = self.list.clone();
            window.defer(cx, move |window, _| {
                list.with_uniform_item_height(HEIGHT_HINT);
                window.refresh();
            });
        }
        let top = self.list.logical_scroll_top();
        self.documents.borrow_mut().retain(|_, doc| {
            if doc.row.abs_diff(top.item_ix) <= 128 {
                return true;
            }
            // A discarded parser must be ready again before scrolling back
            // into a previously measured row.
            if doc.row < self.list.item_count() {
                self.list.remeasure_items(doc.row..doc.row + 1);
            }
            false
        });
        let distance = self.upward.replace(px(0.));
        if distance <= px(0.) || self.list.is_scrollbar_dragging() {
            return;
        }
        // Walk backwards from the last painted anchor. A height estimate can
        // size the thumb, but cannot tell where the bottom of a tall row is.
        let (target, remainder) = walk_up(top, distance, |index| {
            // bounds_for_item only exposes rows at or below the logical top.
            self.list.scroll_to(ListOffset {
                item_ix: index,
                offset_in_item: px(0.),
            });
            self.list.bounds_for_item(index).map(|b| b.size.height)
        });
        self.list.scroll_to(target);
        if remainder > px(0.) {
            // The list measures preceding rows in its overdraw this frame.
            self.upward.set(remainder);
            window.request_animation_frame();
        }
    }
}

fn walk_up(
    mut top: ListOffset,
    mut distance: Pixels,
    mut measured_height: impl FnMut(usize) -> Option<Pixels>,
) -> (ListOffset, Pixels) {
    while distance > top.offset_in_item {
        distance -= top.offset_in_item;
        top.offset_in_item = px(0.);
        let Some(previous) = top.item_ix.checked_sub(1) else {
            return (top, px(0.));
        };
        let Some(height) = measured_height(previous) else {
            return (top, distance);
        };
        top.item_ix = previous;
        top.offset_in_item = height;
    }
    top.offset_in_item -= distance;
    (top, px(0.))
}

// Only wheel/trackpad input uses this handle. The scrollbar still seeks the
// underlying list directly, including when dragged across unmeasured rows.
impl ScrollbarHandle for TranscriptScroll {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.list.viewport_bounds()
    }

    fn content_size(&self) -> Size<Pixels> {
        self.list.content_size()
    }

    fn offset(&self) -> Point<Pixels> {
        let mut offset = self.list.scroll_px_offset_for_scrollbar();
        offset.y = (offset.y + self.upward.get()).min(px(0.));
        offset
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let delta = offset.y - self.list.scroll_px_offset_for_scrollbar().y;
        self.upward.set(delta.max(px(0.)));
        if delta < px(0.) {
            self.list.set_offset_from_scrollbar(offset);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{px, walk_up, ListOffset};

    #[test]
    fn fast_upward_scroll_enters_a_newly_measured_long_message_from_the_bottom() {
        let top = ListOffset {
            item_ix: 8,
            offset_in_item: px(70.),
        };
        let (boundary, remaining) = walk_up(top, px(1560.), |row| match row {
            7 => Some(px(700.)),
            6 => Some(px(420.)),
            _ => None,
        });
        assert_eq!(
            (boundary.item_ix, boundary.offset_in_item, remaining),
            (6, px(0.), px(370.))
        );
        let (target, remaining) = walk_up(boundary, remaining, |_| Some(px(3200.)));
        assert_eq!(
            (target.item_ix, target.offset_in_item, remaining),
            (5, px(2830.), px(0.))
        );
    }

    #[test]
    fn excess_motion_stops_at_the_first_message() {
        let top = ListOffset {
            item_ix: 2,
            offset_in_item: px(0.),
        };
        let (target, remaining) = walk_up(top, px(800.), |_| Some(px(42.)));
        assert_eq!(
            (target.item_ix, target.offset_in_item, remaining),
            (0, px(0.), px(0.))
        );
    }
}
