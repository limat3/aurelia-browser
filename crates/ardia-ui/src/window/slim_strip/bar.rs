use ardia_state::slim_items::{SlimItem, SlimZone};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*};

use super::BAR;
use super::face::Strip;
use crate::scale::px;
use crate::window::browser_window::BrowserWindowView;
use crate::window::caption_buttons::WindowFrame;
use crate::window::layout::Rect;
use crate::window::place_at::PlaceAt;

pub(super) const BUTTON: f32 = 32.0;
pub(super) const GLYPH: f32 = 16.0;
const GAP: f32 = 2.0;
const SPACE: f32 = 20.0;
const DIVIDER: f32 = 13.0;
const LEAD: f32 = 8.0;
const TAIL: f32 = 4.0;
const ADDRESS_LEAST: f32 = 120.0;

fn width_of(item: SlimItem) -> f32 {
    match item {
        SlimItem::Address => 0.0,
        SlimItem::Space => SPACE,
        SlimItem::Divider => DIVIDER,
        _ => BUTTON,
    }
}

fn address_width(room: f32, items: &[SlimItem]) -> f32 {
    let taken: f32 = items.iter().map(|item| width_of(*item) + GAP).sum();
    (room - taken).max(ADDRESS_LEAST)
}

impl Strip<'_, '_> {
    pub(super) fn bar(
        &self,
        height: f32,
        maximized: bool,
        frame: WindowFrame,
        cx: &mut Context<BrowserWindowView>,
    ) -> AnyElement {
        let c = self.c;
        let items = c.state.settings.slim_items(SlimZone::Bar);
        let (captions, taken) = self.caption_row(maximized, frame, BAR);
        let end = if self.editing { SPACE + GAP } else { 0.0 };
        let fixed = LEAD + TAIL + 2.0 * (BUTTON + GAP) + LEAD + taken + end;
        let mut pins = self.pins_at(SlimZone::Bar);
        let pinned = pins.as_ref().map_or(0, |(_, pins)| pins.len()) as f32 * (BUTTON + GAP);
        let address = address_width(c.layout.width - fixed - pinned, &items);
        let mut shown = Vec::with_capacity(items.len() + 1);
        for (at, item) in items.iter().enumerate() {
            if let Some((_, pins)) = pins.take_if(|(before, _)| before == item) {
                shown.extend(pins);
            }
            let element = match item {
                SlimItem::Address => crate::content::toolbar::slim_address(c, address, BAR),
                SlimItem::Space => div().flex_none().size(px(SPACE)).into_any_element(),
                SlimItem::Divider => div()
                    .flex_none()
                    .w(px(1.0))
                    .h(px(20.0))
                    .mx(px(6.0))
                    .bg(c.p.divider)
                    .into_any_element(),
                _ => self.button(*item, BUTTON, GLYPH),
            };
            shown.push(self.placed(SlimZone::Bar, at, *item, element, cx));
        }
        if self.editing {
            shown.push(self.last_place(SlimZone::Bar, items.len(), cx));
        }
        crate::sidebar::header::window_drag(div())
            .debug_selector(|| "slim-bar".into())
            .place_at(Rect::new(0.0, height - BAR, c.layout.width, BAR))
            .flex()
            .items_center()
            .pl(px(LEAD))
            .pr(px(TAIL))
            .gap(px(GAP))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .gap(px(GAP))
                    .children(shown),
            )
            .child(self.keep())
            .child(self.app_menu())
            .child(div().flex_none().ml(px(LEAD - GAP)).child(captions))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_takes_what_the_buttons_leave() {
        let items = [SlimItem::Back, SlimItem::Address, SlimItem::Space];
        assert_eq!(address_width(600.0, &items), 600.0 - 34.0 - 2.0 - 22.0);
        assert_eq!(address_width(100.0, &items), ADDRESS_LEAST);
    }
}
