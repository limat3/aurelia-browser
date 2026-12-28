use std::sync::Arc;

use ardia_state::slim_items::{SlimItem, SlimZone};
use gpui::{
    AnyElement, IntoElement, MouseButton, ObjectFit, ParentElement, Styled, div, img, prelude::*,
};

use super::Strip;
use crate::content::toolbar::ToolbarAction;
use crate::content::toolbar_extensions::toolbar_actions;
use crate::msg::{MenuTarget, Msg};
use crate::popovers::extensions::anchor_probe;
use crate::primitives::controls::{Badge, IconButton, tooltip_raw};
use crate::primitives::icons::{Icon, icon};
use crate::scale::px;
use crate::sidebar::tab_row::row_id;

impl Strip<'_, '_> {
    fn pins_before(&self) -> Option<(SlimZone, SlimItem)> {
        let settings = &self.c.state.settings;
        let strip = settings.slim_items(SlimZone::Strip);
        let on_strip = |item| strip.contains(&item).then_some((SlimZone::Strip, item));
        on_strip(SlimItem::Extensions)
            .or_else(|| {
                settings
                    .shows_slim_item(SlimItem::Extensions)
                    .then_some((SlimZone::Bar, SlimItem::Extensions))
            })
            .or_else(|| on_strip(SlimItem::Tools))
            .or_else(|| on_strip(SlimItem::Tabs))
    }

    pub(in super::super) fn pins_at(&self, zone: SlimZone) -> Option<(SlimItem, Vec<AnyElement>)> {
        if self.editing {
            return None;
        }
        let (_, before) = self.pins_before().filter(|(home, _)| *home == zone)?;
        let c = self.c;
        let list = c.host.extensions(&c.window.id);
        let popup = c.host.extension_popup(&c.window.id);
        let own_button = self
            .shows(SlimItem::SpeedCraft)
            .then(|| self.speedcraft())
            .flatten();
        let pins = toolbar_actions(&list, popup.as_ref().map(|open| open.extension_id.as_str()))
            .into_iter()
            .filter(|action| own_button.as_ref() != Some(&action.id))
            .map(|action| self.pin(zone, &action))
            .collect();
        Some((before, pins))
    }

    fn pin(&self, zone: SlimZone, action: &ToolbarAction) -> AnyElement {
        let c = self.c;
        let selector = format!("slim-pin:{}", action.id);
        let on_bar = zone == SlimZone::Bar;
        let glyph = if on_bar {
            super::super::bar::GLYPH
        } else {
            self.glyph()
        };
        let face = self.pin_face(action, glyph);
        let button = if on_bar {
            IconButton::toolbar_surface_on(
                div(),
                row_id("slim-pin", &action.id),
                action.title.clone(),
                super::super::bar::BUTTON,
                8.0,
                action.open,
                (c.p.tab_hover, c.p.tab_selected),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(face)
        } else {
            let unpin = self.named().then(|| {
                div()
                    .invisible()
                    .group_hover(super::GROUP, |style| style.visible())
                    .child(self.action(
                        row_id("slim-pin-off", &action.id),
                        Icon::PinSlash,
                        "Unpin",
                        Msg::PinExtension {
                            extension: action.id.clone(),
                            pinned: false,
                        },
                    ))
                    .into_any_element()
            });
            self.fill(
                self.row(
                    row_id("slim-pin", &action.id),
                    action.title.clone(),
                    action.open,
                ),
                self.spot(face),
                self.name(action.title.clone(), false),
                unpin.into_iter().collect(),
            )
        };
        let click = if action.open {
            Some(Msg::CloseExtensionPopup)
        } else {
            c.active.map(|tab| Msg::Extension {
                tab: tab.id.clone(),
                extension: action.id.clone(),
            })
        };
        let emit = c.emit.clone();
        let menu = (c.emit.clone(), action.id.clone());
        let button = button
            .debug_selector(move || selector)
            .when(on_bar || !self.named(), |this| {
                this.tooltip(tooltip_raw(action.title.clone(), c.p))
            })
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                cx.stop_propagation();
                let (emit, id) = &menu;
                emit.send(
                    Msg::Menu(Some((MenuTarget::Extension(id.clone()), event.position))),
                    window,
                    cx,
                );
            })
            .when_some(click, |this, click| {
                this.on_click(move |_, window, cx| emit.send(click.clone(), window, cx))
            });
        div()
            .relative()
            .flex_none()
            .child(button)
            .child(anchor_probe(&c.window.id, &action.id))
            .into_any_element()
    }

    fn pin_face(&self, action: &ToolbarAction, size: f32) -> gpui::Div {
        let p = self.c.p;
        let dim = if action.enabled {
            1.0
        } else {
            ardia_theme::tokens::DISABLED_OPACITY
        };
        let glyph = match &action.icon {
            Some(image) => img(Arc::clone(image))
                .size(px(size))
                .object_fit(ObjectFit::Contain)
                .opacity(dim)
                .into_any_element(),
            None => icon(Icon::PuzzleExtension, size, p.icon.opacity(dim)).into_any_element(),
        };
        div()
            .relative()
            .flex_none()
            .child(glyph)
            .when_some(action.badge.clone(), |this, badge| {
                this.child(
                    Badge::toolbar(
                        badge,
                        action.badge_fill.unwrap_or(p.badge_fill),
                        action.badge_ink.unwrap_or(p.text_tab),
                    )
                    .absolute()
                    .right(px(-6.0))
                    .bottom(px(-6.0)),
                )
            })
    }
}
