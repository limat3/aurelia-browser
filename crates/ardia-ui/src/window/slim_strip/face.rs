use std::sync::Arc;

use ardia_state::groups::TabGroup;
use ardia_state::omnibox::url::{InputKind, classify};
use ardia_state::settings::{SettingsPatch, SlimStrip};
use ardia_state::slim_items::{SlimItem, SlimZone};
use ardia_state::tabs::Tab;
use ardia_state::{Action, GroupPatch, TabId};
use gpui::{
    AnyElement, ClickEvent, Context, CursorStyle, ElementId, IntoElement, MouseButton,
    ParentElement, ScrollEvent, SharedString, Styled, div, prelude::*,
};

use super::{BAR, CAPTIONS, Carried, GROUP, Resize, Row, TEXT_EDGE, UNDER, rows_of, weight};
use crate::host::HostCommand;
use crate::i18n;
use crate::media::session::MediaAction;
use crate::msg::{MenuTarget, Msg};
use crate::primitives::controls::{EmptyDrag, IconButton, TabControl, tooltip, tooltip_raw};
use crate::primitives::edge_fade::edge_fade;
use crate::primitives::fade_label::fade_label;
use crate::primitives::favicon::render_favicon;
use crate::primitives::icons::{Icon, icon};
use crate::primitives::tokens::type_size;
use crate::scale::px;
use crate::sidebar::tab_row::{
    menu as tab_menu, middle_cancel, middle_press, middle_release, row_id,
};
use crate::window::browser_window::BrowserWindowView;
use crate::window::caption_buttons::{self, CaptionInk, Control, WindowFrame};
use crate::window::chrome::{Chrome, tab_title};

mod pins;

const ACTION: f32 = 24.0;
const SPEEDCRAFT: &str = "SpeedCraft";
const ZOOM_MOST: f64 = 1.5;

pub(super) fn icon_of(item: SlimItem) -> Icon {
    match item {
        SlimItem::Back => Icon::ChevronLeft,
        SlimItem::Forward => Icon::ChevronRight,
        SlimItem::Reload => Icon::Reload,
        SlimItem::Search | SlimItem::Address => Icon::Search,
        SlimItem::Tabs => Icon::Tabs,
        SlimItem::Playing => Icon::Play,
        SlimItem::Tools => Icon::Wrench,
        SlimItem::Bookmarks => Icon::Bookmark,
        SlimItem::History => Icon::Clock,
        SlimItem::Downloads => Icon::Download,
        SlimItem::Extensions => Icon::PuzzleExtension,
        SlimItem::OpenSettings => Icon::Gear,
        SlimItem::SpeedCraft => Icon::Bolt,
        SlimItem::ReopenTab => Icon::Undo,
        SlimItem::SleepOthers => Icon::MoonZzz,
        SlimItem::SplitView => Icon::Split,
        SlimItem::BookmarkPage => Icon::Star,
        SlimItem::CopyLink => Icon::Link,
        SlimItem::Screenshot => Icon::CameraViewfinder,
        SlimItem::Zoom => Icon::ZoomIn,
        SlimItem::Space => Icon::SwapHorizontal,
        SlimItem::Divider => Icon::Minus,
    }
}

#[derive(Clone)]
enum Deed {
    Nothing,
    Send(Msg),
    ExtensionsMenu(TabId),
}

#[derive(Clone)]
pub(super) struct Strip<'a, 'c> {
    pub c: &'a Chrome<'c>,
    pub strip: f32,
    pub side: SlimStrip,
    pub open: f32,
    pub kept: bool,
    pub editing: bool,
    pub picked: Option<(SlimZone, usize)>,
    pub heaviest: Option<(TabId, u64)>,
}

impl Strip<'_, '_> {
    pub(super) fn right(&self) -> bool {
        self.side == SlimStrip::Right
    }

    pub(super) fn wide(&self) -> bool {
        matches!(self.side, SlimStrip::Top | SlimStrip::Bottom)
    }

    fn named(&self) -> bool {
        !self.wide() && self.opened()
    }

    fn cell(&self) -> f32 {
        if self.wide() {
            self.row_height()
        } else {
            self.strip
        }
    }

    fn edge(&self) -> f32 {
        if self.wide() {
            1.0
        } else {
            (self.strip - self.row_height()) / 2.0
        }
    }

    fn shows(&self, item: SlimItem) -> bool {
        self.c.state.settings.shows_slim_item(item)
    }

    fn deed(&self, item: SlimItem) -> Deed {
        let c = self.c;
        let active = c.active;
        let send = |msg: Option<Msg>| msg.map_or(Deed::Nothing, Deed::Send);
        let command = |id: &'static str| Deed::Send(Msg::command(id));
        match item {
            SlimItem::Back => send(
                active
                    .filter(|tab| tab.live.can_go_back)
                    .map(|tab| Msg::Back(tab.id.clone())),
            ),
            SlimItem::Forward => send(
                active
                    .filter(|tab| tab.live.can_go_forward)
                    .map(|tab| Msg::Forward(tab.id.clone())),
            ),
            SlimItem::Reload => send(active.map(|tab| Msg::Reload {
                tab: tab.id.clone(),
                hard: false,
            })),
            SlimItem::Bookmarks => command("manageBookmarks"),
            SlimItem::History => command("showHistory"),
            SlimItem::Downloads => command("downloads"),
            SlimItem::Extensions => match active {
                Some(tab) => Deed::ExtensionsMenu(tab.id.clone()),
                None => command("manageExtensions"),
            },
            SlimItem::OpenSettings => command("openSettings"),
            SlimItem::SpeedCraft => send(active.zip(self.speedcraft()).map(|(tab, extension)| {
                Msg::Extension {
                    tab: tab.id.clone(),
                    extension,
                }
            })),
            SlimItem::ReopenTab => command("reopenClosedTab"),
            SlimItem::SleepOthers => {
                let awake: Vec<TabId> = rows_of(c.sections)
                    .into_iter()
                    .filter_map(|row| match row {
                        Row::Tab(tab) => Some(tab),
                        Row::Group(_) | Row::Rule => None,
                    })
                    .filter(|tab| {
                        !c.is_active(&tab.id) && tab.page.has_page() && !tab.page.is_asleep()
                    })
                    .map(|tab| tab.id.clone())
                    .collect();
                send((!awake.is_empty()).then_some(Msg::SleepFromMenu(awake)))
            }
            SlimItem::SplitView => command("openSplitPane"),
            SlimItem::BookmarkPage => command("bookmarkPage"),
            SlimItem::CopyLink => command("copyUrl"),
            SlimItem::Screenshot => command("capture"),
            SlimItem::Zoom => command(match active {
                Some(tab) if tab.zoom >= ZOOM_MOST => "zoomReset",
                _ => "zoomIn",
            }),
            SlimItem::Search
            | SlimItem::Address
            | SlimItem::Tabs
            | SlimItem::Playing
            | SlimItem::Tools
            | SlimItem::Space
            | SlimItem::Divider => Deed::Nothing,
        }
    }

    fn speedcraft(&self) -> Option<String> {
        self.c
            .host
            .extensions(&self.c.window.id)
            .items
            .iter()
            .find(|extension| extension.enabled && extension.name.starts_with(SPEEDCRAFT))
            .map(|extension| extension.id.clone())
    }

    fn lit(&self, item: SlimItem) -> bool {
        item == SlimItem::BookmarkPage
            && self
                .c
                .active
                .is_some_and(|tab| crate::bookmarks_bar::tab_is_bookmarked(self.c.state, tab))
    }

    fn glyph_of(&self, item: SlimItem) -> Icon {
        if self.lit(item) {
            Icon::StarFill
        } else {
            icon_of(item)
        }
    }

    fn run(
        &self,
        deed: Deed,
    ) -> impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static + use<> {
        let emit = self.c.emit.clone();
        move |event, window, cx| {
            let msg = match &deed {
                Deed::Nothing => return,
                Deed::Send(msg) => msg.clone(),
                Deed::ExtensionsMenu(tab) => Msg::Menu(Some((
                    MenuTarget::ToolbarExtensions(tab.clone(), event.position()),
                    event.position(),
                ))),
            };
            emit.send(msg, window, cx);
        }
    }

    pub(super) fn button(&self, item: SlimItem, size: f32, glyph: f32) -> AnyElement {
        let c = self.c;
        let deed = self.deed(item);
        let button = IconButton::new(row_id("slim-button", item.key()), self.glyph_of(item), c.p)
            .square(size, 8.0)
            .glyph(glyph)
            .tooltip(item.title(), c.p)
            .disabled(matches!(deed, Deed::Nothing))
            .when(self.lit(item), |this| this.color(c.p.brand))
            .on_click(self.run(deed));
        self.probed(item, div().relative().flex_none().child(button))
            .into_any_element()
    }

    fn probed(&self, item: SlimItem, button: gpui::Div) -> gpui::Div {
        let extension = (item == SlimItem::SpeedCraft)
            .then(|| self.speedcraft())
            .flatten();
        button.children(
            extension.map(|id| crate::popovers::extensions::anchor_probe(&self.c.window.id, &id)),
        )
    }

    pub(super) fn glyph(&self) -> f32 {
        (self.strip * 0.35).round()
    }

    pub(super) fn row_height(&self) -> f32 {
        (self.strip * 0.5 + 10.0).round()
    }

    pub(super) fn opened(&self) -> bool {
        self.open > 0.0
    }

    fn spot(&self, glyph: impl IntoElement) -> gpui::Div {
        div()
            .relative()
            .flex_none()
            .w(px(self.cell()))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .child(glyph)
    }

    fn icon(&self, shown: Icon) -> gpui::Div {
        self.spot(icon(shown, self.glyph(), self.c.p.icon))
    }

    fn name(&self, text: impl Into<SharedString>, quiet: bool) -> gpui::Div {
        let p = self.c.p;
        let ink = if quiet { p.text_secondary } else { p.text };
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .when(self.right(), |this| this.pl(px(TEXT_EDGE)))
            .child(fade_label(text, ink, self.c.look.points(type_size::body())))
    }

    fn row(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let p = self.c.p;
        let height = self.row_height();
        let edge = self.edge();
        let fill = if on { p.tab_selected } else { p.tab_hover };
        TabControl::action(id, label, height, 0.0)
            .group(GROUP)
            .relative()
            .flex_none()
            .map(|this| {
                if self.wide() {
                    this.w(px(height))
                } else {
                    this.w_full()
                }
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(edge))
                    .right(px(edge))
                    .rounded(px(8.0))
                    .when(on, |this| this.bg(fill))
                    .group_hover(GROUP, move |style| style.bg(fill)),
            )
    }

    fn fill(
        &self,
        row: gpui::Stateful<gpui::Div>,
        spot: gpui::Div,
        name: gpui::Div,
        actions: Vec<AnyElement>,
    ) -> gpui::Stateful<gpui::Div> {
        if !self.named() {
            return row.child(spot);
        }
        let name = name.opacity(self.open);
        let actions = (!actions.is_empty()).then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .opacity(self.open)
                .when(!self.right(), |this| this.pr(px(TEXT_EDGE)))
                .children(actions)
        });
        if self.right() {
            row.child(name).children(actions).child(spot)
        } else {
            row.child(spot).child(name).children(actions)
        }
    }

    fn plain(
        &self,
        key: &'static str,
        shown: Icon,
        title: &'static str,
        actions: Vec<AnyElement>,
    ) -> gpui::Stateful<gpui::Div> {
        let row = self.row(key, i18n::t(title), false);
        self.fill(
            row.debug_selector(move || key.into()),
            self.icon(shown),
            self.name(i18n::t(title), false),
            actions,
        )
        .when(!self.named(), |this| {
            this.tooltip(tooltip(title.into(), self.c.p))
        })
    }

    fn action(
        &self,
        id: impl Into<ElementId>,
        shown: Icon,
        title: impl Into<SharedString>,
        msg: Msg,
    ) -> IconButton {
        let emit = self.c.emit.clone();
        IconButton::new(id, shown, self.c.p)
            .square(ACTION, 6.0)
            .glyph(14.0)
            .tooltip(title, self.c.p)
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                emit.send(msg.clone(), window, cx);
            })
    }

    fn hint(&self, text: impl Into<SharedString>) -> AnyElement {
        div()
            .flex_none()
            .px(px(4.0))
            .text_size(px(type_size::caption()))
            .text_color(self.c.p.text_secondary)
            .child(text.into())
            .into_any_element()
    }

    pub(super) fn rule(&self) -> AnyElement {
        let line = div().flex_none().bg(self.c.p.divider);
        if self.wide() {
            line.w(px(1.0)).h(px(20.0)).mx(px(8.0))
        } else {
            line.h(px(1.0)).my(px(8.0)).mx(px(self.edge()))
        }
        .into_any_element()
    }

    fn mark(&self, shown: Icon, ink: gpui::Hsla, top: bool) -> gpui::Div {
        let p = self.c.p;
        let off = (self.cell() / 2.0 - self.glyph() / 2.0 - 6.0).max(0.0);
        let level = (self.row_height() / 2.0 - self.glyph() / 2.0 - 6.0).max(0.0);
        div()
            .absolute()
            .right(px(off))
            .when(top, |this| this.top(px(level)))
            .when(!top, |this| this.bottom(px(level)))
            .size(px(13.0))
            .rounded_full()
            .bg(p.panel.alpha(1.0))
            .flex()
            .items_center()
            .justify_center()
            .child(icon(shown, 10.0, ink))
    }

    fn weighs(&self, tab: &Tab) -> Option<String> {
        self.heaviest
            .as_ref()
            .filter(|(id, _)| *id == tab.id && !tab.page.is_asleep())
            .map(|(_, bytes)| weight(*bytes))
    }

    fn sound(&self, tab: &Tab) -> Option<Icon> {
        if ardia_state::mute::mute_state(self.c.state, tab).is_some() {
            Some(Icon::SpeakerSlash)
        } else {
            tab.live.audible.then_some(Icon::Speaker)
        }
    }

    fn actions(
        &self,
        tab: &Arc<Tab>,
        shown: bool,
        cx: &mut Context<BrowserWindowView>,
    ) -> Vec<AnyElement> {
        let c = self.c;
        let id = tab.id.as_str();
        let mut actions = Vec::new();
        actions.extend(self.weighs(tab).map(|heavy| self.hint(heavy)));
        if let Some(sound) = self.sound(tab) {
            let title = ardia_state::mute::mute_title(ardia_state::mute::mute_state(c.state, tab));
            actions.push(
                self.action(
                    row_id("slim-mute", id),
                    sound,
                    title,
                    Msg::Stores(ardia_state::mute::toggle_mute(c.state, tab)),
                )
                .into_any_element(),
            );
        }
        let mut quiet = Vec::new();
        if tab.page.has_page() && !tab.page.is_asleep() {
            let slept = tab.id.clone();
            quiet.push(
                IconButton::new(row_id("slim-sleep", id), Icon::Moon, c.p)
                    .square(ACTION, 6.0)
                    .glyph(14.0)
                    .tooltip("Put to sleep", c.p)
                    .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        view.handle(Msg::SleepFromMenu(vec![slept.clone()]), window, cx);
                        view.slim_weigh(window, cx);
                    })),
            );
        }
        if tab.pin.is_none() {
            quiet.push(self.action(
                row_id("slim-close", id),
                Icon::XMark,
                "Close Tab",
                Msg::PressTabClose(tab.id.clone()),
            ));
        }
        if !quiet.is_empty() {
            actions.push(
                div()
                    .flex()
                    .flex_none()
                    .when(!shown, |this| {
                        this.invisible()
                            .group_hover(GROUP, |style| style.visible())
                    })
                    .children(quiet)
                    .into_any_element(),
            );
        }
        actions
    }

    fn tab(
        &self,
        tab: &Arc<Tab>,
        picked: bool,
        cx: &mut Context<BrowserWindowView>,
    ) -> AnyElement {
        let c = self.c;
        let title = tab_title(tab);
        let asleep = tab.page.is_asleep();
        let heavy = self.weighs(tab);
        let mut label = title.to_string();
        if asleep {
            label = format!("{label}, {}", i18n::t("asleep"));
        }
        if let Some(heavy) = &heavy {
            label = format!("{label}, {} {heavy}", i18n::t("uses the most memory:"));
        }
        let sound = self.sound(tab);
        let face = render_favicon(&c.favicon(tab), self.glyph(), c.p);
        let spot = self
            .spot(div().when(asleep, |this| this.opacity(0.45)).child(face))
            .when_some(sound.filter(|_| !self.named()), |this, sound| {
                this.child(self.mark(sound, c.p.text, false))
            })
            .when(heavy.is_some(), |this| {
                this.child(
                    self.mark(Icon::Bang, c.p.panel_text.warning_glyph, true)
                        .debug_selector(|| "slim-heaviest".into()),
                )
            });
        let id = tab.id.as_str();
        let actions = if self.named() {
            self.actions(tab, false, cx)
        } else {
            Vec::new()
        };
        let chosen = tab.id.clone();
        let moved = tab.id.clone();
        let onto = tab.id.clone();
        let selector = row_id("slim-tab", id);
        let loose = tab.pin.is_none();
        let wide = self.wide();
        let aimed = tab.id.clone();
        let row = self
            .row(
                selector.clone(),
                label,
                picked || c.is_active(&tab.id) || c.is_selected(&tab.id),
            )
            .debug_selector(move || selector.to_string())
            .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                let keys = event.modifiers();
                let typed = !view.slim_query(cx).is_empty();
                view.handle(
                    Msg::PickTab {
                        tab: chosen.clone(),
                        toggle: keys.control || keys.platform,
                        range: keys.shift,
                    },
                    window,
                    cx,
                );
                if typed {
                    view.slim_shut(window, cx);
                }
            }))
            .on_mouse_down(MouseButton::Right, tab_menu(c, tab))
            .on_mouse_down(MouseButton::Middle, middle_press(c, tab))
            .on_mouse_up(MouseButton::Middle, middle_release(c, tab))
            .on_mouse_up_out(MouseButton::Middle, middle_cancel(c, tab))
            .when(loose, |this| {
                let line = c.p.brand;
                this.on_drag(Carried(moved), |_, _, _, cx| cx.new(|_| EmptyDrag))
                    .drag_over::<Carried>(move |style, _, _, _| {
                        if wide {
                            style.border_l_2().border_color(line)
                        } else {
                            style.border_t_2().border_color(line)
                        }
                    })
                    .on_drop(cx.listener(move |view, carried: &Carried, window, cx| {
                        view.slim_drop(&carried.0, &onto, window, cx)
                    }))
            })
            .when(wide, |this| {
                this.on_hover(cx.listener(move |view, inside: &bool, _, cx| {
                    if *inside {
                        view.slim_point(Some(aimed.clone()), cx);
                    }
                }))
            })
            .when(!self.opened(), |this| {
                this.tooltip(tooltip_raw(title.clone(), c.p))
            });
        self.fill(row, spot, self.name(title, asleep), actions)
            .into_any_element()
    }

    fn group(&self, group: &TabGroup) -> AnyElement {
        let c = self.c;
        let name = SharedString::from(if group.name.is_empty() {
            i18n::t("Group").to_owned()
        } else {
            group.name.clone()
        });
        let long = self.glyph();
        let (across, down) = if self.wide() { (3.0, long) } else { (long, 3.0) };
        let dash = div()
            .w(px(across))
            .h(px(down))
            .rounded_full()
            .bg(c.p.brand);
        let row = self
            .row(row_id("slim-group", group.id.as_str()), name.clone(), false)
            .aria_expanded(!group.collapsed)
            .on_click(c.emit.click(Msg::Store(Action::UpdateGroup {
                group: group.id.clone(),
                patch: GroupPatch {
                    collapsed: Some(!group.collapsed),
                    ..GroupPatch::default()
                },
            })))
            .when(!self.named(), |this| {
                this.tooltip(tooltip_raw(name.clone(), c.p))
            });
        let count = group
            .collapsed
            .then(|| self.hint(group.tab_ids.len().to_string()));
        self.fill(
            row,
            self.spot(dash),
            self.name(name, true),
            count.into_iter().collect(),
        )
        .into_any_element()
    }

    fn new_tab(&self) -> AnyElement {
        self.plain("slim-new-tab", Icon::Plus, "New tab", Vec::new())
            .on_click(self.c.emit.click(Msg::command("newTab")))
            .into_any_element()
    }

    fn captions(
        &self,
        maximized: bool,
        frame: WindowFrame,
        center: impl Fn(usize) -> [f32; 2],
        stacked: bool,
    ) -> Vec<AnyElement> {
        let c = self.c;
        let mut controls =
            caption_buttons::captions(caption_buttons::platform(), maximized, frame);
        if stacked {
            controls.sort_by_key(|control| match control {
                Control::Close | Control::CloseLight => 0,
                Control::Maximize | Control::Restore | Control::ZoomLight => 1,
                _ => 2,
            });
        }
        let close = caption_buttons::closes_the_browser_window(c);
        controls
            .into_iter()
            .enumerate()
            .map(|(at, control)| {
                if control.is_light() {
                    caption_buttons::caption_button(control, center(at), c.p, close.clone())
                } else {
                    caption_buttons::inked_caption_button(
                        control,
                        center(at),
                        CaptionInk::of_palette(c.p),
                        CAPTIONS,
                        close.clone(),
                    )
                }
            })
            .collect()
    }

    pub(super) fn header(
        &self,
        maximized: bool,
        frame: WindowFrame,
        window_drag: gpui::Div,
    ) -> AnyElement {
        let buttons = self.captions(
            maximized,
            frame,
            |at| [self.strip / 2.0, 4.0 + CAPTIONS.height * (at as f32 + 0.5)],
            true,
        );
        let height = (buttons.len() as f32 * CAPTIONS.height).max(36.0) + 12.0;
        let ways = self.named().then(|| {
            div()
                .absolute()
                .top(px(4.0))
                .when(self.right(), |this| this.left(px(8.0)))
                .when(!self.right(), |this| this.right(px(8.0)))
                .opacity(self.open)
                .flex()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(self.ways())
        });
        window_drag
            .relative()
            .flex_none()
            .w_full()
            .h(px(height))
            .children(ways)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .when(self.right(), |this| this.right_0())
                    .when(!self.right(), |this| this.left_0())
                    .w(px(self.strip))
                    .h_full()
                    .children(buttons),
            )
            .into_any_element()
    }

    pub(super) fn caption_row(
        &self,
        maximized: bool,
        frame: WindowFrame,
        height: f32,
    ) -> (AnyElement, f32) {
        let buttons = self.captions(
            maximized,
            frame,
            |at| [CAPTIONS.button * (at as f32 + 0.5), height / 2.0],
            false,
        );
        let width = buttons.len() as f32 * CAPTIONS.button;
        let row = div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .children(buttons)
            .into_any_element();
        (row, width)
    }

    pub(super) fn ways(&self) -> Vec<AnyElement> {
        let mut ways = vec![self.app_menu()];
        if !self.shows(SlimItem::Forward) {
            ways.push(self.button(SlimItem::Forward, 32.0, 16.0));
        }
        ways.push(self.keep());
        ways
    }

    pub(super) fn app_menu(&self) -> AnyElement {
        let c = self.c;
        let room = self.strip + super::PANEL;
        let corner = match self.side {
            SlimStrip::Right if !c.state.settings.slim_top_bar => (c.layout.width - room, BAR),
            SlimStrip::Bottom if !c.state.settings.slim_top_bar => {
                (c.layout.width - room, c.layout.height - self.strip - UNDER)
            }
            SlimStrip::Left if !c.state.settings.slim_top_bar => (self.strip, BAR),
            _ => (c.layout.width - room, BAR),
        };
        let corner = gpui::point(px(corner.0), px(corner.1));
        crate::sidebar::app_menu::button(
            c.emit,
            c.p,
            Icon::Ellipsis,
            32.0,
            8.0,
            16.0,
            move || corner,
        )
        .into_any_element()
    }

    pub(super) fn keep(&self) -> AnyElement {
        let c = self.c;
        let shown = match self.side {
            SlimStrip::Right => Icon::SidebarRight,
            SlimStrip::Left | SlimStrip::Off => Icon::SidebarLeft,
            SlimStrip::Top | SlimStrip::Bottom => Icon::TopStrip,
        };
        let patch = SettingsPatch::new().set("slimStripOpen", !self.kept);
        IconButton::new("slim-keep-open", shown, c.p)
            .square(32.0, 8.0)
            .glyph(16.0)
            .tooltip("Keep the strip open", c.p)
            .toggled(self.kept.then_some(c.p.tab_selected))
            .on_click(c.emit.click(super::slim_settings(patch)))
            .into_any_element()
    }

    fn item(
        &self,
        view: &BrowserWindowView,
        item: SlimItem,
        cx: &mut Context<BrowserWindowView>,
    ) -> AnyElement {
        let c = self.c;
        match item {
            SlimItem::Tabs => self.tabs(view, cx),
            SlimItem::Search => self.search(view, cx),
            SlimItem::Playing => match self.now_playing(view.slim.volume, cx) {
                Some(row) => row,
                None if self.editing => self
                    .plain("slim-playing", Icon::Play, item.title(), Vec::new())
                    .into_any_element(),
                None => div().into_any_element(),
            },
            SlimItem::Tools => self.tools(view.slim.pinning, cx),
            SlimItem::Space => div().flex_none().size(px(16.0)).into_any_element(),
            SlimItem::Divider => self.rule(),
            SlimItem::Address => div().into_any_element(),
            _ => {
                let unpin = (SlimItem::TOOLS.contains(&item) && self.named())
                    .then(|| c.state.settings.pin_slim_tool(item))
                    .flatten()
                    .map(|patch| {
                        div()
                            .invisible()
                            .group_hover(GROUP, |style| style.visible())
                            .child(self.action(
                                row_id("slim-unpin", item.key()),
                                Icon::PinSlash,
                                "Unpin",
                                super::slim_settings(patch),
                            ))
                            .into_any_element()
                    });
                let deed = self.deed(item);
                let idle = matches!(deed, Deed::Nothing);
                let row = self
                    .plain(
                        item.key(),
                        self.glyph_of(item),
                        item.title(),
                        unpin.into_iter().collect(),
                    )
                    .when(idle, |this| this.opacity(0.45).aria_disabled(true))
                    .on_click(self.run(deed));
                self.probed(item, div().relative().flex_none().child(row))
                    .into_any_element()
            }
        }
    }

    pub(super) fn items(
        &self,
        view: &BrowserWindowView,
        cx: &mut Context<BrowserWindowView>,
    ) -> Vec<AnyElement> {
        let items = self.c.state.settings.slim_items(SlimZone::Strip);
        let mut out = Vec::with_capacity(items.len() + 1);
        let mut pins = self.pins_at(SlimZone::Strip);
        for (at, item) in items.iter().enumerate() {
            if let Some((_, pins)) = pins.take_if(|(before, _)| before == item) {
                out.extend(pins);
            }
            let shown = self.item(view, *item, cx);
            out.push(self.placed(SlimZone::Strip, at, *item, shown, cx));
        }
        if self.editing {
            out.push(self.last_place(SlimZone::Strip, items.len(), cx));
        }
        out
    }

    fn tabs(&self, view: &BrowserWindowView, cx: &mut Context<BrowserWindowView>) -> AnyElement {
        let list = self.list(view, cx);
        let wide = self.wide();
        let switches = (wide || !self.opened()).then(|| {
            div()
                .absolute()
                .inset_0()
                .on_scroll(cx.listener(|view, event: &ScrollEvent, window, cx| {
                    cx.stop_propagation();
                    view.slim_wheel_tabs(event, window, cx);
                }))
        });
        let scroll = &view.slim.list;
        let rows = div()
            .id("slim-list")
            .debug_selector(|| "slim-list".into())
            .size_full()
            .flex()
            .track_scroll(scroll)
            .map(|this| {
                if wide {
                    this.items_center().overflow_x_scroll()
                } else {
                    this.flex_col().overflow_y_scroll()
                }
            })
            .children(list);
        let hidden = f32::from(scroll.max_offset().x + scroll.offset().x);
        let rows = if wide && hidden > 1.0 {
            edge_fade(rows, 0.0, 1.0, 0.0).into_any_element()
        } else {
            rows.into_any_element()
        };
        let room = div()
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .when(wide, |this| this.h_full())
            .child(crate::sidebar::header::window_drag(div()).absolute().inset_0())
            .child(rows)
            .children(switches);
        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .map(|this| {
                if wide {
                    this.h_full().items_center().child(self.rule()).child(room)
                } else {
                    this.flex_col().child(room).child(self.rule())
                }
            })
            .into_any_element()
    }

    pub(super) fn under(
        &self,
        view: &BrowserWindowView,
        cx: &mut Context<BrowserWindowView>,
    ) -> AnyElement {
        let c = self.c;
        let bar = c.state.settings.slim_top_bar;
        let line = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(px(UNDER))
            .px(px(4.0));
        let aimed = view.slim.point.as_ref().and_then(|id| {
            let at = rows_of(c.sections)
                .iter()
                .position(|row| matches!(row, Row::Tab(tab) if tab.id == *id))?;
            let tab = c.state.tab(id.as_str())?;
            Some((Arc::clone(tab), view.slim.list.bounds_for_item(at)))
        });
        if let Some((tab, bounds)) = aimed {
            let most = (c.layout.width - 360.0).max(8.0);
            let left = bounds.map_or(8.0, |bounds| {
                (crate::scale::points(bounds.origin.x)
                    + crate::scale::points(view.slim.list.offset().x))
                .clamp(8.0, most)
            });
            return line
                .child(
                    div()
                        .debug_selector(|| "slim-tab-info".into())
                        .absolute()
                        .left(px(left))
                        .max_w(px(344.0))
                        .h(px(36.0))
                        .px(px(12.0))
                        .rounded(px(8.0))
                        .bg(c.p.tab_selected)
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .truncate()
                                .text_size(px(c.look.points(type_size::body())))
                                .text_color(c.p.text)
                                .child(tab_title(&tab)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .children(self.actions(&tab, true, cx)),
                        ),
                )
                .into_any_element();
        }
        line.when(bar, |this| this.justify_end())
            .when(!bar, |this| {
                this.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(self.field(view.slim.input.as_ref(), cx)),
                )
            })
            .child(self.tool_line(view.slim.pinning, cx))
            .when(!bar, |this| this.children(self.ways()))
            .into_any_element()
    }

    fn search(&self, view: &BrowserWindowView, cx: &mut Context<BrowserWindowView>) -> AnyElement {
        if self.named() {
            return self.field(view.slim.input.as_ref(), cx);
        }
        self.plain(
            "slim-search",
            Icon::Search,
            "Search tabs or the web",
            Vec::new(),
        )
        .on_click(cx.listener(|view, _: &ClickEvent, window, cx| view.slim_search(window, cx)))
        .into_any_element()
    }

    fn field(
        &self,
        input: Option<&gpui::Entity<crate::primitives::text_input::TextInput>>,
        cx: &mut Context<BrowserWindowView>,
    ) -> AnyElement {
        let edge = if self.wide() { 4.0 } else { self.edge() };
        let field = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .when(self.right(), |this| this.pl(px(TEXT_EDGE)))
            .when(!self.right(), |this| this.pr(px(TEXT_EDGE)))
            .children(input.cloned());
        let spot = self.icon(Icon::Search);
        let row = div()
            .id("slim-field")
            .debug_selector(|| "slim-field".into())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(self.row_height().min(36.0)))
            .w_full()
            .on_click(cx.listener(|view, _: &ClickEvent, window, cx| view.slim_search(window, cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(edge))
                    .right(px(edge))
                    .rounded(px(8.0))
                    .bg(self.c.p.toolbar_hover),
            );
        if self.right() {
            row.child(field).child(spot)
        } else {
            row.child(spot).child(field)
        }
        .into_any_element()
    }

    pub(super) fn results(
        &self,
        view: &BrowserWindowView,
        query: &str,
        cx: &mut Context<BrowserWindowView>,
    ) -> Vec<AnyElement> {
        let tabs = view.slim_found(cx);
        let (shown, lead) = match classify(query) {
            InputKind::Url(_) => (Icon::Globe, i18n::t("Go to")),
            InputKind::Search(_) => (Icon::Search, i18n::t("Search the web for")),
        };
        let title = SharedString::from(format!("{lead} {query}"));
        let web = self
            .row("slim-web", title.clone(), view.slim.picked == 0)
            .debug_selector(|| "slim-web".into())
            .on_click(cx.listener(|view, _: &ClickEvent, window, cx| {
                view.slim.picked = 0;
                view.slim_submit(window, cx);
            }));
        let mut out = vec![
            self.fill(web, self.icon(shown), self.name(title, false), Vec::new())
                .into_any_element(),
            self.rule(),
        ];
        if tabs.is_empty() {
            out.push(
                div()
                    .px(px(TEXT_EDGE))
                    .py(px(8.0))
                    .text_size(px(type_size::body()))
                    .text_color(self.c.p.text_secondary)
                    .child(i18n::t("No open tab matches"))
                    .into_any_element(),
            );
        }
        for (at, tab) in tabs.iter().enumerate() {
            out.push(self.tab(tab, view.slim.picked == at + 1, cx));
        }
        out
    }

    fn list(
        &self,
        view: &BrowserWindowView,
        cx: &mut Context<BrowserWindowView>,
    ) -> Vec<AnyElement> {
        let query = view.slim_query(cx);
        if self.named() && !query.is_empty() {
            return self.results(view, &query, cx);
        }
        let mut out: Vec<AnyElement> = rows_of(self.c.sections)
            .iter()
            .map(|row| match row {
                Row::Tab(tab) => self.tab(tab, false, cx),
                Row::Group(group) => self.group(group),
                Row::Rule => self.rule(),
            })
            .collect();
        out.push(self.new_tab());
        out
    }

    fn now_playing(
        &self,
        volume: Option<u8>,
        cx: &mut Context<BrowserWindowView>,
    ) -> Option<AnyElement> {
        let c = self.c;
        let playing = c
            .host
            .sidebar_player_tab(&c.window.id, &c.window.profile_id)?;
        let tab = c.state.tab(playing.as_str())?;
        let on = c.host.media_session(&playing)?.now.is_playing();
        let (shown, verb, now) = if on {
            (Icon::Pause, "Pause", "Playing")
        } else {
            (Icon::Play, "Play", "Paused")
        };
        let title = tab_title(tab);
        let spot = match volume {
            Some(level) => self.spot(
                div()
                    .text_size(px(type_size::body()))
                    .text_color(c.p.brand)
                    .child(level.to_string()),
            ),
            None => self.spot(icon(shown, self.glyph(), c.p.brand)),
        };
        let host = Arc::clone(c.host);
        let hint = self.hint(i18n::t(if volume.is_some() { "PC volume" } else { now }));
        let row = self
            .row(
                "slim-playing",
                format!("{} {title}", i18n::t(verb)),
                false,
            )
            .debug_selector(|| "slim-playing".into())
            .on_click(move |_, _, _| {
                host.send(HostCommand::Media(playing.clone(), MediaAction::Toggle))
            })
            .on_scroll(cx.listener(|view, event: &ScrollEvent, window, cx| {
                cx.stop_propagation();
                view.slim_wheel_volume(event, window, cx);
            }))
            .when(!self.named(), |this| {
                this.tooltip(tooltip_raw(title.clone(), c.p))
            });
        Some(
            self.fill(row, spot, self.name(title, false), vec![hint])
                .into_any_element(),
        )
    }

    fn tools(&self, pinning: bool, cx: &mut Context<BrowserWindowView>) -> AnyElement {
        if !self.named() {
            return self
                .plain("slim-tools", Icon::Wrench, "Tools", Vec::new())
                .on_click(cx.listener(|view, _: &ClickEvent, _, cx| view.slim_open(cx)))
                .into_any_element();
        }
        let row = self
            .row("slim-tools", i18n::t("Tools"), false)
            .debug_selector(|| "slim-tools".into());
        let spot = self.spot(self.pin_button(pinning, cx));
        let name = self.name(i18n::t(tools_name(pinning)), false);
        self.fill(row, spot, name, self.tool_buttons(pinning))
            .into_any_element()
    }

    fn pin_button(&self, pinning: bool, cx: &mut Context<BrowserWindowView>) -> IconButton {
        IconButton::new("slim-pin-tools", Icon::Pin, self.c.p)
            .square(self.row_height().min(36.0), 8.0)
            .glyph(self.glyph())
            .when(pinning, |this| this.color(self.c.p.brand))
            .tooltip("Choose which icons stay in the strip", self.c.p)
            .on_click(cx.listener(|view, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                view.slim.pinning = !view.slim.pinning;
                cx.notify();
            }))
    }

    fn tool_buttons(&self, pinning: bool) -> Vec<AnyElement> {
        let settings = &self.c.state.settings;
        let strip = settings.slim_items(SlimZone::Strip);
        SlimItem::TOOLS
            .into_iter()
            .filter(|item| pinning || !self.shows(*item))
            .filter_map(|item| {
                let deed = if pinning {
                    Deed::Send(super::slim_settings(settings.pin_slim_tool(item)?))
                } else {
                    self.deed(item)
                };
                let run = self.run(deed);
                Some(
                    IconButton::new(row_id("slim-tool", item.key()), icon_of(item), self.c.p)
                        .square(ACTION, 6.0)
                        .glyph(14.0)
                        .tooltip(item.title(), self.c.p)
                        .when(pinning && strip.contains(&item), |this| {
                            this.color(self.c.p.brand)
                        })
                        .on_click(move |event, window, cx| {
                            cx.stop_propagation();
                            run(event, window, cx);
                        })
                        .into_any_element(),
                )
            })
            .collect()
    }

    fn tool_line(&self, pinning: bool, cx: &mut Context<BrowserWindowView>) -> AnyElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .child(
                div()
                    .px(px(12.0))
                    .text_size(px(self.c.look.points(type_size::body())))
                    .text_color(self.c.p.text)
                    .child(i18n::t(tools_name(pinning))),
            )
            .children(self.tool_buttons(pinning))
            .child(self.pin_button(pinning, cx))
            .into_any_element()
    }

    pub(super) fn grip(&self, cx: &mut Context<BrowserWindowView>) -> AnyElement {
        let at = px(self.strip - 4.0);
        let line = div()
            .id("slim-resize")
            .debug_selector(|| "slim-resize".into())
            .absolute();
        let line = if self.wide() {
            line.left_0()
                .right_0()
                .h(px(8.0))
                .cursor(CursorStyle::ResizeUpDown)
        } else {
            line.top_0()
                .bottom_0()
                .w(px(8.0))
                .cursor(CursorStyle::ResizeLeftRight)
        };
        match self.side {
            SlimStrip::Right => line.right(at),
            SlimStrip::Left | SlimStrip::Off => line.left(at),
            SlimStrip::Top => line.top(at),
            SlimStrip::Bottom => line.bottom(at),
        }
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|view, event, window, cx| {
                cx.stop_propagation();
                if crate::click_chain::down("slim-resize", event, window) >= 2 {
                    view.slim.width = Some(ardia_state::settings::SLIM_STRIP_WIDTH as f32);
                    view.slim_resized(window, cx);
                }
            }),
        )
        .on_drag(Resize, |_, _, _, cx| cx.new(|_| EmptyDrag))
        .on_drag_move(
            cx.listener(|view, event: &gpui::DragMoveEvent<Resize>, window, cx| {
                view.slim_resize(crate::scale::logical_point(event.event.position), window, cx);
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|view, _, window, cx| view.slim_resized(window, cx)),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|view, _, window, cx| view.slim_resized(window, cx)),
        )
        .into_any_element()
    }
}

fn tools_name(pinning: bool) -> &'static str {
    if pinning { "Pick to pin" } else { "Tools" }
}
