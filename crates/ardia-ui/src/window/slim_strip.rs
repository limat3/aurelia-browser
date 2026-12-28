use std::sync::Arc;
use std::time::{Duration, Instant};

use ardia_state::groups::TabGroup;
use ardia_state::omnibox::url::{InputKind, classify};
use ardia_state::settings::{SettingsPatch, SlimStrip};
use ardia_state::tabs::Tab;
use ardia_state::{Action, GroupPatch, TabId};
use ardia_theme::FieldSurface;
use gpui::{
    AnyElement, ClickEvent, Context, CursorStyle, ElementId, Entity, IntoElement, MouseButton,
    ParentElement, ScrollEvent, ScrollHandle, SharedString, Styled, Task, Window, div, prelude::*,
};

use crate::host::HostCommand;
use crate::i18n;
use crate::media::session::MediaAction;
use crate::msg::Msg;
use crate::primitives::controls::{EmptyDrag, IconButton, TabControl, tooltip, tooltip_raw};
use crate::primitives::fade_label::fade_label;
use crate::primitives::favicon::render_favicon;
use crate::primitives::icons::{Icon, icon};
use crate::primitives::text_input::{InputEvent, InputStyle, TextInput, focus_input};
use crate::primitives::tokens::type_size;
use crate::scale::px;
use crate::sidebar::model::{Entry, Sections, shared_sections};
use crate::sidebar::motion_clock;
use crate::sidebar::peek_backdrop::{FloatingCard, floating_card};
use crate::sidebar::tab_row::{
    menu as tab_menu, middle_cancel, middle_press, middle_release, row_id,
};
use crate::window::browser_window::{BrowserWindowView, Destination};
use crate::window::caption_buttons::{self, CaptionInk, Control, Metrics, WindowFrame};
use crate::window::chrome::{Chrome, tab_title};
use crate::window::layout::Rect;
use crate::window::motion::{Curve, Motion};
use crate::window::place_at::PlaceAt;

pub(crate) const PANEL: f32 = 220.0;
pub(crate) const OPEN_AFTER: Duration = Duration::from_millis(330);
pub(crate) const CLOSE_AFTER: Duration = Duration::from_millis(250);
const REST_AFTER_WHEEL: Duration = Duration::from_millis(600);
const VOLUME_SHOWN: Duration = Duration::from_millis(1000);
const SLIDE: Duration = Duration::from_millis(180);
const WEIGH_EVERY: Duration = Duration::from_secs(30);
const WEIGH_TAKES: Duration = Duration::from_secs(3);
const NOTCH: f32 = 50.0;
const WHEEL_LINE: f32 = 20.0;
const GROUP: &str = "slim-row";
const ACTION: f32 = 24.0;
const TEXT_EDGE: f32 = 16.0;

static TOOLS: [(&str, Icon, &str, &str); 5] = [
    ("bookmarks", Icon::Bookmark, "Bookmarks", "manageBookmarks"),
    ("history", Icon::Clock, "History", "showHistory"),
    ("downloads", Icon::Download, "Downloads", "downloads"),
    (
        "extensions",
        Icon::PuzzleExtension,
        "Extensions",
        "manageExtensions",
    ),
    ("settings", Icon::Gear, "Settings", "openSettings"),
];

const CAPTIONS: Metrics = Metrics {
    button: 32.0,
    height: 28.0,
    pitch: 28.0,
    lead: 0.0,
    glyph: caption_buttons::GLYPH,
    radius: 8.0,
};

struct Resize;

struct Carried(TabId);

pub(crate) struct Slim {
    input: Option<Entity<TextInput>>,
    shown: Motion,
    wait: Option<Task<()>>,
    hovered: bool,
    held_until: Option<Instant>,
    spun: f32,
    picked: usize,
    volume: Option<u8>,
    volume_wait: Option<Task<()>>,
    pinning: bool,
    width: Option<f32>,
    weigher: Option<Task<()>>,
    list: ScrollHandle,
}

impl Slim {
    pub(crate) fn new() -> Self {
        Slim {
            input: None,
            shown: Motion::rest(0.0),
            wait: None,
            hovered: false,
            held_until: None,
            spun: 0.0,
            picked: 0,
            volume: None,
            volume_wait: None,
            pinning: false,
            width: None,
            weigher: None,
            list: ScrollHandle::new(),
        }
    }

    pub(crate) fn moving(&self, now: Instant) -> bool {
        self.shown.running(now)
    }

    fn notches(&mut self, delta: f32) -> i32 {
        if delta == 0.0 {
            return 0;
        }
        if self.spun.signum() != delta.signum() {
            self.spun = 0.0;
        }
        self.spun += delta;
        if self.spun.abs() < NOTCH {
            return 0;
        }
        let turned = if self.spun > 0.0 { 1 } else { -1 };
        self.spun = 0.0;
        turned
    }
}

enum Row {
    Tab(Arc<Tab>),
    Group(Arc<TabGroup>),
    Rule,
}

fn add_rows(entries: &[Entry], out: &mut Vec<Row>) {
    for entry in entries {
        match entry {
            Entry::Tab { tab, .. } => out.push(Row::Tab(Arc::clone(tab))),
            Entry::Split { tabs, .. } => out.extend(tabs.iter().cloned().map(Row::Tab)),
            Entry::Group {
                group, children, ..
            } => {
                out.push(Row::Group(Arc::clone(group)));
                if !group.collapsed {
                    add_rows(children, out);
                }
            }
        }
    }
}

fn rows_of(sections: &Sections) -> Vec<Row> {
    let mut out: Vec<Row> = sections.tiles.iter().cloned().map(Row::Tab).collect();
    add_rows(&sections.pinned, &mut out);
    if !out.is_empty() && !sections.unpinned.is_empty() {
        out.push(Row::Rule);
    }
    add_rows(&sections.unpinned, &mut out);
    out
}

fn found(rows: Vec<Row>, query: &str) -> Vec<Arc<Tab>> {
    let query = query.to_lowercase();
    rows.into_iter()
        .filter_map(|row| match row {
            Row::Tab(tab) => Some(tab),
            Row::Group(_) | Row::Rule => None,
        })
        .filter(|tab| {
            tab_title(tab).to_lowercase().contains(&query)
                || tab.url.to_lowercase().contains(&query)
        })
        .collect()
}

fn next_tab(tabs: &[(TabId, bool)], active: Option<&TabId>, step: i32, wake: bool) -> Option<usize> {
    let count = i32::try_from(tabs.len()).ok()?;
    let at = active
        .and_then(|active| tabs.iter().position(|(id, _)| id == active))
        .and_then(|at| i32::try_from(at).ok())
        .unwrap_or(if step > 0 { -1 } else { count });
    (1..=count)
        .filter_map(|far| usize::try_from((at + step * far).rem_euclid(count)).ok())
        .find(|ix| (wake || !tabs[*ix].1) && active != Some(&tabs[*ix].0))
}

pub(crate) fn weight(bytes: u64) -> String {
    let mib = bytes as f64 / (1024.0 * 1024.0);
    if mib >= 1000.0 {
        format!("{:.1} GB", mib / 1024.0)
    } else {
        format!("{mib:.0} MB")
    }
}

fn slim_settings(patch: SettingsPatch) -> Msg {
    Msg::Store(Action::UpdateSettings {
        patch,
        from_sync: false,
    })
}

impl BrowserWindowView {
    pub(crate) fn slim_side(&self) -> SlimStrip {
        self.state.slim_strip(self.window_id.as_str())
    }

    fn slim_width(&self) -> f32 {
        self.slim
            .width
            .unwrap_or(self.state.settings.slim_strip_width as f32)
    }

    fn slim_kept(&self) -> bool {
        self.state.settings.slim_strip_open
    }

    fn slim_query(&self, cx: &gpui::App) -> String {
        self.slim
            .input
            .as_ref()
            .map(|input| input.read(cx).text().trim().to_owned())
            .unwrap_or_default()
    }

    fn slim_typing(&self, window: &Window, cx: &gpui::App) -> bool {
        self.slim
            .input
            .as_ref()
            .is_some_and(|input| input.read(cx).is_focused(window))
    }

    pub(crate) fn slim_room(&self) -> f32 {
        self.slim_width() + if self.slim_kept() { PANEL } else { 0.0 }
    }

    pub(crate) fn sync_slim(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.slim_side() == SlimStrip::Off {
            if self.slim.input.is_some() {
                self.slim = Slim::new();
            }
            return;
        }
        let look = self.look.ink();
        let mut style = InputStyle::command(
            look,
            FieldSurface::Field,
            look.points(type_size::body()),
        );
        style.text = look.p.text;
        style.placeholder = look.p.text_secondary;
        if let Some(input) = &self.slim.input {
            input.update(cx, |input, cx| input.set_style(style, cx));
            return;
        }
        let input = cx.new(|cx| {
            let mut input = TextInput::new(i18n::t("Search tabs or the web"), cx);
            input.set_style(style, cx);
            input
        });
        cx.subscribe_in(
            &input,
            window,
            |view, _, event: &InputEvent, window, cx| match event {
                InputEvent::Changed { .. } => {
                    view.slim.picked = 0;
                    cx.notify();
                }
                InputEvent::Up => {
                    view.slim.picked = view.slim.picked.saturating_sub(1);
                    cx.notify();
                }
                InputEvent::Down => {
                    let last = view.slim_found(cx).len();
                    view.slim.picked = (view.slim.picked + 1).min(last);
                    cx.notify();
                }
                InputEvent::Submit(_) => view.slim_submit(window, cx),
                InputEvent::Cancel => view.slim_shut(window, cx),
                InputEvent::Tab => {}
            },
        )
        .detach();
        let focus = gpui::Focusable::focus_handle(input.read(cx), cx);
        cx.on_blur(&focus, window, |view, window, cx| {
            if !view.slim.hovered {
                view.slim_aim(false, Duration::ZERO, window, cx);
            }
        })
        .detach();
        self.slim.input = Some(input);
        self.slim_weigh(window, cx);
    }

    fn slim_weigh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.slim.weigher = Some(cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor().timer(WEIGH_TAKES).await;
                let asked = view.update_in(cx, |view, window, _| {
                    if window.is_window_active() {
                        view.host.weigh_tabs();
                    }
                    view.host.heaviest_tab()
                });
                let Ok(before) = asked else {
                    break;
                };
                cx.background_executor().timer(WEIGH_TAKES).await;
                let shown = view.update(cx, |view, cx| {
                    if view.host.heaviest_tab() != before {
                        cx.notify();
                    }
                });
                if shown.is_err() {
                    break;
                }
                cx.background_executor().timer(WEIGH_EVERY).await;
            }
        }));
    }

    fn slim_slide(&mut self, open: bool, cx: &mut Context<Self>) {
        let took = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            SLIDE
        };
        self.slim.shown.go(
            if open { 1.0 } else { 0.0 },
            took,
            Curve::EaseOut,
            motion_clock::now(),
        );
        if !open {
            self.slim.pinning = false;
        }
        cx.notify();
    }

    fn slim_aim(
        &mut self,
        open: bool,
        after: Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.slim.wait = Some(cx.spawn_in(window, async move |view, cx| {
            cx.background_executor().timer(after).await;
            let _ = view.update(cx, |view, cx| {
                view.slim_slide(open, cx);
                view.slim.wait = None;
            });
        }));
    }

    pub(crate) fn slim_hover(
        &mut self,
        inside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.slim.hovered = inside;
        if self.slim_kept() || self.slim.width.is_some() {
            return;
        }
        if inside {
            self.slim_aim(true, OPEN_AFTER, window, cx);
        } else if !self.slim_typing(window, cx) {
            self.slim_aim(false, CLOSE_AFTER, window, cx);
        }
    }

    fn slim_moved_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let resting = self
            .slim
            .held_until
            .is_some_and(|until| motion_clock::now() < until);
        if resting
            || self.slim_kept()
            || self.slim.wait.is_some()
            || self.slim.width.is_some()
            || self.slim.shown.target() > 0.5
        {
            return;
        }
        self.slim_aim(true, OPEN_AFTER, window, cx);
    }

    fn slim_hold(&mut self) {
        self.slim.wait = None;
        self.slim.held_until = Some(motion_clock::now() + REST_AFTER_WHEEL);
    }

    pub(crate) fn slim_dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let open = self.slim_side() != SlimStrip::Off
            && !self.slim_kept()
            && self.slim.shown.target() > 0.5;
        if open {
            self.slim_shut(window, cx);
        }
        open
    }

    fn slim_shut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typing = self.slim_typing(window, cx);
        if let Some(input) = &self.slim.input {
            input.update(cx, |input, cx| input.set_text("", false, cx));
        }
        self.slim.picked = 0;
        self.slim_hold();
        self.slim_slide(false, cx);
        if typing {
            self.refocus_page(window, cx);
        }
    }

    pub(crate) fn slim_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.slim.wait = None;
        self.slim_slide(true, cx);
        if let Some(input) = self.slim.input.clone() {
            focus_input(&input, window, cx);
        }
    }

    fn slim_found(&self, cx: &gpui::App) -> Vec<Arc<Tab>> {
        let query = self.slim_query(cx);
        if query.is_empty() {
            return Vec::new();
        }
        let sections = shared_sections(&self.state, self.window_id.as_str());
        found(rows_of(&sections), &query)
    }

    fn slim_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.slim_query(cx);
        if query.is_empty() {
            return;
        }
        let picked = self
            .slim
            .picked
            .checked_sub(1)
            .and_then(|at| self.slim_found(cx).get(at).map(|tab| tab.id.clone()));
        self.slim_shut(window, cx);
        if let Some(tab) = picked {
            self.handle(Msg::SwitchToTab(tab), window, cx);
            return;
        }
        let blank = self
            .state
            .active_tab(self.window_id.as_str())
            .is_none_or(|tab| crate::content::toolbar::is_new_tab_page(Some(tab)));
        let place = if blank {
            Destination::Active
        } else {
            Destination::NewTab
        };
        self.open_into(query, place, window, cx);
    }

    fn slim_wheel_tabs(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.slim_hold();
        let turned = self.slim.notches(wheel(event));
        if turned == 0 {
            return;
        }
        let rows = rows_of(&shared_sections(&self.state, self.window_id.as_str()));
        let (places, tabs): (Vec<usize>, Vec<(TabId, bool)>) = rows
            .iter()
            .enumerate()
            .filter_map(|(place, row)| match row {
                Row::Tab(tab) => Some((place, (tab.id.clone(), tab.page.is_asleep()))),
                Row::Group(_) | Row::Rule => None,
            })
            .unzip();
        let active = self
            .state
            .active_tab(self.window_id.as_str())
            .map(|tab| tab.id.clone());
        let wake = self.state.settings.wake_tabs_when_scrolling;
        if let Some(next) = next_tab(&tabs, active.as_ref(), -turned, wake) {
            self.slim.list.scroll_to_item(places[next]);
            self.handle(Msg::SwitchToTab(tabs[next].0.clone()), window, cx);
        }
    }

    fn slim_wheel_volume(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.slim.shown.target() < 0.5 {
            self.slim_hold();
        }
        let turned = self.slim.notches(wheel(event));
        if turned == 0 {
            return;
        }
        let Some(level) = self.host.turn_system_volume(turned) else {
            return;
        };
        self.slim.volume = Some(level);
        self.slim.volume_wait = Some(cx.spawn_in(window, async move |view, cx| {
            cx.background_executor().timer(VOLUME_SHOWN).await;
            let _ = view.update(cx, |view, cx| {
                view.slim.volume = None;
                cx.notify();
                view.slim.volume_wait = None;
            });
        }));
        cx.notify();
    }

    fn slim_drop(
        &mut self,
        moved: &TabId,
        onto: &TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(browser) = self.state.window(self.window_id.as_str()) else {
            return;
        };
        let place = |tab: &TabId| browser.tab_ids.iter().position(|id| id == tab);
        let (Some(from), Some(to)) = (place(moved), place(onto)) else {
            return;
        };
        if from == to {
            return;
        }
        let before = if from < to {
            browser.tab_ids.get(to + 1).cloned()
        } else {
            Some(onto.clone())
        };
        self.handle(
            Msg::Store(Action::MoveTabs {
                tabs: vec![moved.clone()],
                window: self.window_id.clone(),
                before,
            }),
            window,
            cx,
        );
    }

    fn slim_resize(&mut self, x: f32, window: &mut Window, cx: &mut Context<Self>) {
        use ardia_state::settings::{SLIM_STRIP_LEAST, SLIM_STRIP_MOST};
        let across = crate::scale::points(window.viewport_size().width);
        let width = if self.slim_side() == SlimStrip::Left {
            x
        } else {
            across - x
        };
        self.slim.wait = None;
        self.slim.width = Some(
            width
                .clamp(SLIM_STRIP_LEAST as f32, SLIM_STRIP_MOST as f32)
                .round(),
        );
        cx.notify();
    }

    fn slim_resized(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(width) = self.slim.width.take() {
            self.handle(
                slim_settings(SettingsPatch::new().set("slimStripWidth", f64::from(width))),
                window,
                cx,
            );
            cx.notify();
        }
    }
}

fn wheel(event: &ScrollEvent) -> f32 {
    f32::from(event.delta.pixel_delta(gpui::px(WHEEL_LINE)).y)
}

struct Strip<'a, 'c> {
    c: &'a Chrome<'c>,
    strip: f32,
    right: bool,
    open: f32,
    heaviest: Option<(TabId, u64)>,
}

impl Strip<'_, '_> {
    fn glyph(&self) -> f32 {
        (self.strip * 0.35).round()
    }

    fn row_height(&self) -> f32 {
        (self.strip * 0.5 + 10.0).round()
    }

    fn opened(&self) -> bool {
        self.open > 0.0
    }

    fn spot(&self, glyph: impl IntoElement) -> gpui::Div {
        div()
            .relative()
            .flex_none()
            .w(px(self.strip))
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
            .when(self.right, |this| this.pl(px(TEXT_EDGE)))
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
        let edge = (self.strip - height) / 2.0;
        let fill = if on { p.tab_selected } else { p.tab_hover };
        TabControl::action(id, label, height, 0.0)
            .group(GROUP)
            .relative()
            .flex_none()
            .w_full()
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
        if !self.opened() {
            return row.child(spot);
        }
        let name = name.opacity(self.open);
        let actions = (!actions.is_empty()).then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .opacity(self.open)
                .when(!self.right, |this| this.pr(px(TEXT_EDGE)))
                .children(actions)
        });
        if self.right {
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
        .when(!self.opened(), |this| {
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

    fn rule(&self) -> AnyElement {
        let edge = (self.strip - self.row_height()) / 2.0;
        div()
            .flex_none()
            .h(px(1.0))
            .my(px(8.0))
            .mx(px(edge))
            .bg(self.c.p.divider)
            .into_any_element()
    }

    fn mark(&self, shown: Icon, ink: gpui::Hsla, top: bool) -> gpui::Div {
        let p = self.c.p;
        let off = (self.strip / 2.0 - self.glyph() / 2.0 - 6.0).max(0.0);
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
        let muted = ardia_state::mute::mute_state(c.state, tab);
        let mute_title = ardia_state::mute::mute_title(muted);
        let sound = if muted.is_some() {
            Icon::SpeakerSlash
        } else {
            Icon::Speaker
        };
        let audible = tab.live.audible || muted.is_some();
        let face = render_favicon(&c.favicon(tab), self.glyph(), c.p);
        let spot = self
            .spot(div().when(asleep, |this| this.opacity(0.45)).child(face))
            .when(audible && !self.opened(), |this| {
                this.child(self.mark(sound, c.p.text, false))
            })
            .when(heavy.is_some(), |this| {
                this.child(
                    self.mark(Icon::Bang, c.p.warning, true)
                        .debug_selector(|| "slim-heaviest".into()),
                )
            });
        let id = tab.id.as_str();
        let mut actions = Vec::new();
        if self.opened() {
            actions.extend(heavy.map(|heavy| self.hint(heavy)));
            if audible {
                actions.push(
                    self.action(
                        row_id("slim-mute", id),
                        sound,
                        mute_title,
                        Msg::Stores(ardia_state::mute::toggle_mute(c.state, tab)),
                    )
                    .into_any_element(),
                );
            }
            let mut quiet = Vec::new();
            if tab.page.has_page() && !asleep {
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
                        .invisible()
                        .group_hover(GROUP, |style| style.visible())
                        .children(quiet)
                        .into_any_element(),
                );
            }
        }
        let chosen = tab.id.clone();
        let moved = tab.id.clone();
        let onto = tab.id.clone();
        let selector = row_id("slim-tab", id);
        let loose = tab.pin.is_none();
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
                    .drag_over::<Carried>(move |style, _, _, _| style.border_t_2().border_color(line))
                    .on_drop(cx.listener(move |view, carried: &Carried, window, cx| {
                        view.slim_drop(&carried.0, &onto, window, cx)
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
        let dash = div()
            .w(px(self.glyph()))
            .h(px(3.0))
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
            .when(!self.opened(), |this| {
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

    fn header(
        &self,
        maximized: bool,
        frame: WindowFrame,
        kept: bool,
        window_drag: gpui::Div,
    ) -> AnyElement {
        let c = self.c;
        let mut controls =
            caption_buttons::captions(caption_buttons::platform(), maximized, frame);
        controls.sort_by_key(|control| match control {
            Control::Close | Control::CloseLight => 0,
            Control::Maximize | Control::Restore | Control::ZoomLight => 1,
            _ => 2,
        });
        let height = (controls.len() as f32 * CAPTIONS.pitch).max(36.0) + 12.0;
        let close = caption_buttons::closes_the_browser_window(c);
        let buttons: Vec<AnyElement> = controls
            .into_iter()
            .enumerate()
            .map(|(at, control)| {
                let center = [
                    self.strip / 2.0,
                    4.0 + CAPTIONS.pitch * (at as f32 + 0.5),
                ];
                if control.is_light() {
                    caption_buttons::caption_button(control, center, c.p, close.clone())
                } else {
                    caption_buttons::inked_caption_button(
                        control,
                        center,
                        CaptionInk::of_palette(c.p),
                        CAPTIONS,
                        close.clone(),
                    )
                }
            })
            .collect();
        let ways = self.opened().then(|| self.ways(kept));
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
                    .when(self.right, |this| this.right_0())
                    .when(!self.right, |this| this.left_0())
                    .w(px(self.strip))
                    .h_full()
                    .children(buttons),
            )
            .into_any_element()
    }

    fn ways(&self, kept: bool) -> AnyElement {
        let c = self.c;
        let corner = gpui::point(
            px(if self.right {
                c.layout.width - self.strip - PANEL + TEXT_EDGE
            } else {
                self.strip
            }),
            px(40.0),
        );
        let button = |id: &'static str, shown: Icon, title: &'static str| {
            IconButton::new(id, shown, c.p)
                .square(32.0, 8.0)
                .glyph(16.0)
                .tooltip(title, c.p)
        };
        let ahead = c.active.filter(|tab| tab.live.can_go_forward);
        let keep = if self.right {
            Icon::SidebarRight
        } else {
            Icon::SidebarLeft
        };
        div()
            .absolute()
            .top(px(4.0))
            .when(self.right, |this| this.left(px(8.0)))
            .when(!self.right, |this| this.right(px(8.0)))
            .opacity(self.open)
            .flex()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(crate::sidebar::app_menu::button(
                c.emit,
                c.p,
                Icon::Ellipsis,
                32.0,
                8.0,
                16.0,
                move || corner,
            ))
            .child(
                button("slim-forward", Icon::ChevronRight, "Forward")
                    .disabled(ahead.is_none())
                    .when_some(ahead, |this, tab| {
                        this.on_click(c.emit.click(Msg::Forward(tab.id.clone())))
                    }),
            )
            .child(
                button("slim-keep-open", keep, "Keep the strip open")
                    .toggled(kept.then_some(c.p.tab_selected))
                    .on_click(c.emit.click(slim_settings(
                        SettingsPatch::new().set("slimStripOpen", !kept),
                    ))),
            )
            .into_any_element()
    }

    fn back_and_reload(&self) -> [AnyElement; 2] {
        let c = self.c;
        let back = c.active.filter(|tab| tab.live.can_go_back);
        let backward = self
            .plain("slim-back", Icon::ChevronLeft, "Back", Vec::new())
            .when(back.is_none(), |this| this.opacity(0.45))
            .when_some(back, |this, tab| {
                this.on_click(c.emit.click(Msg::Back(tab.id.clone())))
            });
        let reload = self
            .plain("slim-reload", Icon::Reload, "Reload", Vec::new())
            .when_some(c.active, |this, tab| {
                this.on_click(c.emit.click(Msg::Reload {
                    tab: tab.id.clone(),
                    hard: false,
                }))
            });
        [backward.into_any_element(), reload.into_any_element()]
    }

    fn search(
        &self,
        input: Option<&Entity<TextInput>>,
        cx: &mut Context<BrowserWindowView>,
    ) -> AnyElement {
        let find = cx.listener(|view, _: &ClickEvent, window, cx| view.slim_search(window, cx));
        if !self.opened() {
            return self
                .plain("slim-search", Icon::Search, "Search tabs or the web", Vec::new())
                .on_click(find)
                .into_any_element();
        }
        let edge = (self.strip - self.row_height()) / 2.0;
        let field = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .when(self.right, |this| this.pl(px(TEXT_EDGE)))
            .when(!self.right, |this| this.pr(px(TEXT_EDGE)))
            .children(input.cloned());
        let spot = self.icon(Icon::Search);
        let row = div()
            .id("slim-search")
            .debug_selector(|| "slim-search".into())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(self.row_height()))
            .w_full()
            .on_click(find)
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
        if self.right {
            row.child(field).child(spot).into_any_element()
        } else {
            row.child(spot).child(field).into_any_element()
        }
    }

    fn results(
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
        if self.opened() && !query.is_empty() {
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
            .when(!self.opened(), |this| {
                this.tooltip(tooltip_raw(title.clone(), c.p))
            });
        Some(
            self.fill(row, spot, self.name(title, false), vec![hint])
                .into_any_element(),
        )
    }

    fn tools(
        &self,
        pinning: bool,
        cx: &mut Context<BrowserWindowView>,
    ) -> Vec<AnyElement> {
        let c = self.c;
        let pins = &c.state.settings.slim_strip_pins;
        let pinned = |key: &str| pins.iter().any(|pin| pin == key);
        let toggled = |key: &str| {
            let next: Vec<String> = if pinned(key) {
                pins.iter().filter(|pin| *pin != key).cloned().collect()
            } else {
                pins.iter().cloned().chain([key.to_owned()]).collect()
            };
            slim_settings(SettingsPatch::new().set("slimStripPins", next))
        };
        let mut out: Vec<AnyElement> = pins
            .iter()
            .filter_map(|pin| TOOLS.iter().find(|(key, ..)| key == pin))
            .map(|(key, shown, title, command)| {
                let unpin = div()
                    .invisible()
                    .group_hover(GROUP, |style| style.visible())
                    .child(self.action(
                        row_id("slim-unpin", key),
                        Icon::PinSlash,
                        "Unpin",
                        toggled(key),
                    ))
                    .into_any_element();
                self.plain(key, *shown, title, vec![unpin])
                    .on_click(c.emit.click(Msg::command(command)))
                    .into_any_element()
            })
            .collect();
        let row = self.row("slim-tools", i18n::t("Tools"), false);
        let actions = TOOLS
            .iter()
            .filter(|(key, ..)| pinning || !pinned(key))
            .map(|(key, shown, title, command)| {
                let msg = if pinning {
                    toggled(key)
                } else {
                    Msg::command(command)
                };
                self.action(row_id("slim-tool", key), *shown, *title, msg)
                    .when(pinning && pinned(key), |this| this.color(c.p.brand))
                    .into_any_element()
            })
            .collect();
        let spot = if self.opened() {
            self.spot(
                IconButton::new("slim-pin-tools", Icon::Pin, c.p)
                    .square(self.row_height(), 8.0)
                    .glyph(self.glyph())
                    .when(pinning, |this| this.color(c.p.brand))
                    .tooltip("Choose which icons stay in the strip", c.p)
                    .on_click(cx.listener(|view, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        view.slim.pinning = !view.slim.pinning;
                        cx.notify();
                    })),
            )
        } else {
            self.icon(Icon::Wrench)
        };
        let name = self.name(
            i18n::t(if pinning { "Pick to pin" } else { "Tools" }),
            false,
        );
        out.push(
            self.fill(
                row.debug_selector(|| "slim-tools".into()),
                spot,
                name,
                actions,
            )
            .when(!self.opened(), |this| {
                this.tooltip(tooltip("Tools".into(), c.p))
                    .on_click(cx.listener(|view, _: &ClickEvent, _, cx| {
                        view.slim.wait = None;
                        view.slim_slide(true, cx);
                    }))
            })
            .into_any_element(),
        );
        out
    }

    fn grip(&self, cx: &mut Context<BrowserWindowView>) -> AnyElement {
        let at = px(self.strip - 4.0);
        div()
            .id("slim-resize")
            .debug_selector(|| "slim-resize".into())
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(8.0))
            .when(self.right, |this| this.right(at))
            .when(!self.right, |this| this.left(at))
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event, window, cx| {
                    cx.stop_propagation();
                    if crate::click_chain::down("slim-resize", event, window) >= 2 {
                        view.slim.width =
                            Some(ardia_state::settings::SLIM_STRIP_WIDTH as f32);
                        view.slim_resized(window, cx);
                    }
                }),
            )
            .on_drag(Resize, |_, _, _, cx| cx.new(|_| EmptyDrag))
            .on_drag_move(
                cx.listener(|view, event: &gpui::DragMoveEvent<Resize>, window, cx| {
                    let x = crate::scale::points(event.event.position.x);
                    view.slim_resize(x, window, cx);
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

pub(crate) fn slim_strip(
    view: &BrowserWindowView,
    c: &Chrome,
    maximized: bool,
    frame: WindowFrame,
    window: &Window,
    cx: &mut Context<BrowserWindowView>,
) -> Option<AnyElement> {
    let side = view.slim_side();
    if side == SlimStrip::Off || c.layout.page_full_screen {
        return None;
    }
    let c = &c.ink();
    let kept = view.slim_kept();
    let strip = view.slim_width();
    let open = if kept {
        1.0
    } else {
        view.slim.shown.value(motion_clock::now())
    };
    let right = side != SlimStrip::Left;
    let width = strip + PANEL * open;
    let rect = Rect::new(
        if right { c.layout.width - width } else { 0.0 },
        0.0,
        width,
        c.layout.height,
    );
    let s = Strip {
        c,
        strip,
        right,
        open,
        heaviest: c.host.heaviest_tab(),
    };
    let drag = || crate::sidebar::header::window_drag(div());
    let list = s.list(view, cx);
    let slim_wheel = (!s.opened()).then(|| {
        div().absolute().inset_0().on_scroll(cx.listener(
            |view, event: &ScrollEvent, window, cx| {
                cx.stop_propagation();
                view.slim_wheel_tabs(event, window, cx);
            },
        ))
    });
    let body = div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .pb(px(8.0))
        .child(s.header(maximized, frame, kept, drag()))
        .children(s.back_and_reload())
        .child(s.search(view.slim.input.as_ref(), cx))
        .child(s.rule())
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(drag().absolute().inset_0())
                .child(
                    div()
                        .id("slim-list")
                        .debug_selector(|| "slim-list".into())
                        .size_full()
                        .flex()
                        .flex_col()
                        .overflow_y_scroll()
                        .track_scroll(&view.slim.list)
                        .children(list),
                )
                .children(slim_wheel),
        )
        .child(s.rule())
        .children(s.now_playing(view.slim.volume, cx))
        .children(s.tools(view.slim.pinning, cx));
    let shell = div()
        .id("slim-strip")
        .debug_selector(|| "slim-strip".into())
        .on_hover(cx.listener(|view, inside: &bool, window, cx| {
            view.slim_hover(*inside, window, cx)
        }))
        .on_mouse_move(cx.listener(|view, _, window, cx| view.slim_moved_over(window, cx)));
    let shell = if kept || !s.opened() {
        shell.place_at(rect).occlude().child(body)
    } else {
        floating_card(
            shell,
            c.look,
            FloatingCard {
                backdrop_id: "slim-strip-backdrop",
                window: [c.layout.width, c.layout.height],
                rect,
                radius: 0.0,
                keep_active: view.holds_key_appearance(cx),
                painted: view.backdrop.panel_fallback(window),
                elevation: 1.0,
            },
            body,
        )
    };
    Some(shell.child(s.grip(cx)).into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs(asleep: &[bool]) -> Vec<(TabId, bool)> {
        asleep
            .iter()
            .enumerate()
            .map(|(at, asleep)| (TabId::new(format!("t{at}")), *asleep))
            .collect()
    }

    #[test]
    fn the_wheel_wraps_around_and_skips_sleeping_tabs_unless_told_to_wake_them() {
        let all = tabs(&[false, true, false]);
        let at = |ix: usize| Some(&all[ix].0);
        assert_eq!(next_tab(&all, at(0), 1, false), Some(2));
        assert_eq!(next_tab(&all, at(0), 1, true), Some(1));
        assert_eq!(next_tab(&all, at(2), 1, false), Some(0));
        assert_eq!(next_tab(&all, at(0), -1, false), Some(2));
        assert_eq!(next_tab(&all, None, 1, false), Some(0));
        assert_eq!(next_tab(&all[..1], at(0), 1, false), None);
        assert_eq!(next_tab(&[], None, 1, false), None);
    }

    #[test]
    fn a_notch_needs_enough_wheel_and_a_change_of_direction_starts_over() {
        let mut slim = Slim::new();
        assert_eq!(slim.notches(30.0), 0);
        assert_eq!(slim.notches(-30.0), 0);
        assert_eq!(slim.notches(-30.0), -1);
        assert_eq!(slim.notches(60.0), 1);
    }

    #[test]
    fn memory_reads_in_megabytes_then_gigabytes() {
        assert_eq!(weight(690 * 1024 * 1024), "690 MB");
        assert_eq!(weight(1229 * 1024 * 1024), "1.2 GB");
    }
}
