use ardia_state::settings::{Settings, SettingsPatch, SlimStrip};
use ardia_state::slim_items::{SlimItem, SlimZone};
use gpui::{
    AnyElement, ClickEvent, Context, CursorStyle, FocusHandle, Hsla, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Render, SharedString, Styled, Window, div, prelude::*,
};

use super::face::{Strip, icon_of};
use super::slim_settings;
use crate::i18n;
use crate::primitives::a11y::Accessible;
use crate::primitives::controls::{ButtonKind, PushButton, Toggle};
use crate::primitives::icons::{Icon, icon};
use crate::primitives::tokens::type_size;
use crate::scale::px;
use crate::sidebar::peek_backdrop::{FloatingCard, floating_card};
use crate::window::browser_window::BrowserWindowView;
use crate::window::layout::Rect;

const TRAY_WIDTH: f32 = 560.0;
const TRAY_HEIGHT: f32 = 440.0;
const TRAY_MARGIN: f32 = 16.0;
const CHIP: f32 = 36.0;

type Place = (SlimZone, usize);

#[derive(Clone, Copy)]
struct Moving {
    item: SlimItem,
    from: Option<Place>,
}

struct Carry {
    glyph: Icon,
    title: SharedString,
    fill: Hsla,
    ink: Hsla,
}

impl Render for Carry {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(CHIP))
            .px(px(12.0))
            .rounded(px(10.0))
            .bg(self.fill)
            .text_size(px(type_size::body()))
            .text_color(self.ink)
            .child(icon(self.glyph, 16.0, self.ink))
            .child(self.title.clone())
    }
}

pub(super) struct Desk {
    focus: FocusHandle,
    pub(super) picked: Option<Place>,
}

impl BrowserWindowView {
    pub(crate) fn customise_slim(
        &mut self,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let on = on && self.slim_side() != SlimStrip::Off;
        if on == self.slim.desk.is_some() {
            return;
        }
        if on {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            self.slim.desk = Some(Desk {
                focus,
                picked: None,
            });
            self.slim.wait = None;
            self.slim_slide(false, cx);
        } else {
            self.slim.desk = None;
            self.refocus_page(window, cx);
        }
        cx.notify();
    }

    fn slim_place(
        &mut self,
        item: SlimItem,
        from: Option<Place>,
        to: Option<Place>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let patch = self.state.settings.move_slim_item(item, from, to);
        let moved = patch.is_some();
        if let Some(patch) = patch {
            if let Some(desk) = &mut self.slim.desk {
                desk.picked = None;
            }
            self.handle(slim_settings(patch), window, cx);
        }
        cx.notify();
        moved
    }

    fn slim_add(&mut self, item: SlimItem, window: &mut Window, cx: &mut Context<Self>) {
        let settings = &self.state.settings;
        let with_bar = settings.slim_top_bar;
        let zone = if with_bar && item.fits(SlimZone::Bar, with_bar) {
            SlimZone::Bar
        } else {
            SlimZone::Strip
        };
        let end = settings.slim_items(zone).len();
        self.slim_place(item, None, Some((zone, end)), window, cx);
    }

    fn slim_pick(&mut self, back: bool, cx: &mut Context<Self>) {
        let settings = &self.state.settings;
        let zones: &[SlimZone] = if settings.slim_top_bar {
            &[SlimZone::Bar, SlimZone::Strip]
        } else {
            &[SlimZone::Strip]
        };
        let places: Vec<Place> = zones
            .iter()
            .flat_map(|zone| (0..settings.slim_items(*zone).len()).map(|at| (*zone, at)))
            .collect();
        let Some(desk) = &mut self.slim.desk else {
            return;
        };
        let now = desk
            .picked
            .and_then(|picked| places.iter().position(|place| *place == picked));
        let next = match (now, back) {
            (None, false) => 0,
            (None, true) => places.len().saturating_sub(1),
            (Some(at), false) => (at + 1) % places.len(),
            (Some(at), true) => (at + places.len() - 1) % places.len(),
        };
        desk.picked = places.get(next).copied();
        cx.notify();
    }

    fn slim_edit_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let picked = self.slim.desk.as_ref().and_then(|desk| desk.picked);
        let forward = matches!(key, "right" | "down");
        match key {
            "tab" => self.slim_pick(event.keystroke.modifiers.shift, cx),
            "left" | "up" | "right" | "down" | "delete" | "backspace" => {
                let Some((zone, at)) = picked else {
                    self.slim_pick(false, cx);
                    cx.stop_propagation();
                    return;
                };
                let items = self.state.settings.slim_items(zone);
                let Some(item) = items.get(at).copied() else {
                    return;
                };
                if matches!(key, "delete" | "backspace") {
                    self.slim_place(item, Some((zone, at)), None, window, cx);
                } else {
                    let (to, lands) = if forward { (at + 2, at + 1) } else { (at.wrapping_sub(1), at.wrapping_sub(1)) };
                    if lands < items.len()
                        && self.slim_place(item, Some((zone, at)), Some((zone, to)), window, cx)
                        && let Some(desk) = &mut self.slim.desk
                    {
                        desk.picked = Some((zone, lands));
                    }
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Strip<'_, '_> {
    fn carry(&self, item: SlimItem) -> impl Fn() -> Carry + 'static + use<> {
        let p = self.c.p;
        let (fill, ink) = (p.panel.alpha(1.0), p.text);
        move || Carry {
            glyph: icon_of(item),
            title: i18n::t(item.title()).into(),
            fill,
            ink,
        }
    }

    fn takes(
        &self,
        target: gpui::Stateful<gpui::Div>,
        place: Place,
        cx: &mut Context<BrowserWindowView>,
    ) -> gpui::Stateful<gpui::Div> {
        let line = self.c.p.brand;
        let flat = place.0 == SlimZone::Bar || self.wide();
        let with_bar = self.c.state.settings.slim_top_bar;
        target
            .can_drop(move |carried, _, _| {
                carried
                    .downcast_ref::<Moving>()
                    .is_some_and(|moving| moving.item.fits(place.0, with_bar))
            })
            .drag_over::<Moving>(move |style, _, _, _| {
                if flat {
                    style.border_l_2().border_color(line)
                } else {
                    style.border_t_2().border_color(line)
                }
            })
            .on_drop(cx.listener(move |view, moving: &Moving, window, cx| {
                view.slim_place(moving.item, moving.from, Some(place), window, cx);
            }))
    }

    pub(super) fn placed(
        &self,
        zone: SlimZone,
        at: usize,
        item: SlimItem,
        shown: AnyElement,
        cx: &mut Context<BrowserWindowView>,
    ) -> AnyElement {
        if !self.editing {
            return shown;
        }
        let flat = zone == SlimZone::Bar || self.wide();
        let grows = matches!(item, SlimItem::Tabs | SlimItem::Address);
        let picked = self.picked == Some((zone, at));
        let carry = self.carry(item);
        let selector = format!("slim-place:{zone:?}:{at}");
        let handle = div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .a11y_button(item.title())
            .absolute()
            .inset_0()
            .rounded(px(6.0))
            .occlude()
            .cursor(CursorStyle::OpenHand)
            .when(picked, |this| {
                this.border_1().border_color(self.c.p.brand)
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |view, _: &ClickEvent, _, cx| {
                if let Some(desk) = &mut view.slim.desk {
                    desk.picked = Some((zone, at));
                }
                cx.notify();
            }))
            .on_drag(
                Moving {
                    item,
                    from: Some((zone, at)),
                },
                move |_, _, _, cx| cx.new(|_| carry()),
            );
        let handle = self.takes(handle, (zone, at), cx);
        div()
            .relative()
            .flex()
            .when(!flat, |this| this.flex_col())
            .when(flat, |this| this.h_full().items_center())
            .map(|this| {
                if grows {
                    this.flex_1().min_w_0().min_h_0()
                } else {
                    this.flex_none()
                }
            })
            .child(shown)
            .child(handle)
            .into_any_element()
    }

    pub(super) fn last_place(
        &self,
        zone: SlimZone,
        at: usize,
        cx: &mut Context<BrowserWindowView>,
    ) -> AnyElement {
        let end = div()
            .id(SharedString::from(format!("slim-end:{zone:?}")))
            .flex_none()
            .size(px(20.0));
        self.takes(end, (zone, at), cx).into_any_element()
    }

    pub(super) fn tray(
        &self,
        view: &BrowserWindowView,
        window: &Window,
        cx: &mut Context<BrowserWindowView>,
    ) -> Option<AnyElement> {
        let desk = view.slim.desk.as_ref()?;
        let c = self.c;
        let p = c.p;
        let settings: &Settings = &c.state.settings;
        let with_bar = settings.slim_top_bar;
        let card = c.layout.card;
        let width = TRAY_WIDTH.min(card.w - 2.0 * TRAY_MARGIN).max(0.0);
        let height = TRAY_HEIGHT.min(card.h - 2.0 * TRAY_MARGIN).max(0.0);
        let rect = Rect::new(
            card.x + (card.w - width) / 2.0,
            card.y + (card.h - height) / 2.0,
            width,
            height,
        );
        let chips = settings.hidden_slim_items().into_iter().map(|item| {
            let carry = self.carry(item);
            let selector = format!("slim-chip:{}", item.key());
            div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector)
                .a11y_button(item.title())
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .h(px(CHIP))
                .px(px(12.0))
                .rounded(px(10.0))
                .border_1()
                .border_color(p.divider)
                .cursor(CursorStyle::OpenHand)
                .hover(|style| style.bg(p.toolbar_hover))
                .text_size(px(c.look.points(type_size::body())))
                .text_color(p.text)
                .child(icon(icon_of(item), 16.0, p.icon))
                .child(i18n::t(item.title()))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| {
                    view.slim_add(item, window, cx)
                }))
                .on_drag(Moving { item, from: None }, move |_, _, _, cx| {
                    cx.new(|_| carry())
                })
                .into_any_element()
        });
        let chips: Vec<AnyElement> = chips.collect();
        let line = |text: &'static str, ink: Hsla, size: f32| {
            div()
                .text_size(px(c.look.points(size)))
                .text_color(ink)
                .child(i18n::t(text))
        };
        let hint = if with_bar {
            "Drag a button to the top bar or the strip, or click it to add it at the end. Drag it back here to hide it."
        } else {
            "Drag a button to the strip, or click it to add it at the end. Drag it back here to hide it."
        };
        let emit = c.emit.clone();
        let hidden = p.toolbar_hover;
        let body = div()
            .id("slim-tray-body")
            .size_full()
            .track_focus(&desk.focus)
            .on_key_down(cx.listener(|view, event, window, cx| {
                view.slim_edit_key(event, window, cx);
            }))
            .can_drop(|carried, _, _| {
                carried
                    .downcast_ref::<Moving>()
                    .is_some_and(|moving| moving.from.is_some() && !moving.item.stays())
            })
            .drag_over::<Moving>(move |style, _, _, _| style.bg(hidden))
            .on_drop(cx.listener(|view, moving: &Moving, window, cx| {
                view.slim_place(moving.item, moving.from, None, window, cx);
            }))
            .flex()
            .flex_col()
            .p(px(24.0))
            .gap(px(8.0))
            .child(line("Customize buttons", p.text, type_size::title()))
            .child(line(hint, p.text_secondary, type_size::body()))
            .child(
                div()
                    .id("slim-tray-chips")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .py(px(16.0))
                            .children(chips),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(px(24.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(p.divider)
                    .child(
                        div()
                            .min_w_0()
                            .child(line("Top bar", p.text, type_size::body()))
                            .child(line(
                                "Address box and buttons above the page. It hides while you scroll down.",
                                p.text_secondary,
                                type_size::small(),
                            )),
                    )
                    .child(
                        Toggle::new("slim-tray-bar", with_bar, p)
                            .label("Top bar")
                            .on_toggle(move |on, window, cx| {
                                emit.send(
                                    slim_settings(SettingsPatch::new().set("slimTopBar", on)),
                                    window,
                                    cx,
                                );
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .gap(px(8.0))
                    .pt(px(8.0))
                    .child(
                        PushButton::new("slim-reset", "Reset", p)
                            .selector("slim-reset")
                            .on_click(c.emit.click(slim_settings(Settings::reset_slim_items()))),
                    )
                    .child(
                        PushButton::new("slim-done", "Done", p)
                            .selector("slim-done")
                            .kind(ButtonKind::Primary)
                            .on_click(cx.listener(|view, _: &ClickEvent, window, cx| {
                                view.customise_slim(false, window, cx);
                            })),
                    ),
            );
        Some(
            floating_card(
                div()
                    .id("slim-tray")
                    .debug_selector(|| "slim-tray".into()),
                c.look,
                FloatingCard {
                    backdrop_id: "slim-tray-backdrop",
                    window: [c.layout.width, c.layout.height],
                    rect,
                    radius: 12.0,
                    keep_active: view.holds_key_appearance(cx),
                    painted: view.backdrop.panel_fallback(window),
                    elevation: 1.0,
                },
                body,
            )
            .into_any_element(),
        )
    }
}
