use std::sync::Arc;
use std::time::{Duration, Instant};

use ardia_state::Action;
use ardia_state::TabId;
use ardia_state::groups::TabGroup;
use ardia_state::settings::{SettingsPatch, SlimStrip};
use ardia_state::tabs::Tab;
use ardia_theme::FieldSurface;
use gpui::{
    AnyElement, Context, Entity, IntoElement, ParentElement, ScrollEvent, ScrollHandle, Styled,
    Task, Window, div, prelude::*,
};

use crate::i18n;
use crate::msg::Msg;
use crate::primitives::text_input::{InputEvent, InputStyle, TextInput, focus_input};
use crate::primitives::tokens::type_size;
use crate::scale::px;
use crate::sidebar::model::{Entry, Sections, shared_sections};
use crate::sidebar::motion_clock;
use crate::sidebar::peek_backdrop::{FloatingCard, floating_card};
use crate::window::browser_window::{BrowserWindowView, Destination};
use crate::window::caption_buttons::{self, Metrics, WindowFrame};
use crate::window::chrome::{Chrome, tab_title};
use crate::window::layout::Rect;
use crate::window::motion::{Curve, Motion};
use crate::window::place_at::PlaceAt;

mod bar;
mod customise;
mod face;

use face::Strip;

pub(crate) const CUSTOMISE: &str = "customizeSlimStrip";
pub(crate) const PANEL: f32 = 220.0;
pub(crate) const UNDER: f32 = 44.0;
pub(crate) const BAR: f32 = 44.0;
const TOP_EDGE: f32 = 6.0;
const RESULTS: [f32; 2] = [12.0, 440.0];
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
const TEXT_EDGE: f32 = 16.0;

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
    point: Option<TabId>,
    seen: Option<TabId>,
    tucked: Motion,
    desk: Option<customise::Desk>,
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
            point: None,
            seen: None,
            tucked: Motion::rest(0.0),
            desk: None,
        }
    }

    pub(crate) fn moving(&self, now: Instant) -> bool {
        self.shown.running(now) || self.tucked.running(now)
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

    fn slim_across(&self) -> f32 {
        match self.slim_side() {
            SlimStrip::Top | SlimStrip::Bottom => UNDER,
            SlimStrip::Right | SlimStrip::Left | SlimStrip::Off => PANEL,
        }
    }

    pub(crate) fn slim_room(&self) -> f32 {
        self.slim_width()
            + if self.slim_kept() {
                self.slim_across()
            } else {
                0.0
            }
    }

    pub(crate) fn slim_bar_height(&self, now: Instant) -> f32 {
        if self.slim_side() == SlimStrip::Off || !self.state.settings.slim_top_bar {
            return 0.0;
        }
        (BAR * (1.0 - self.slim.tucked.value(now))).round()
    }

    fn slim_tuck(&mut self, cx: &Context<Self>) {
        let active = self.state.active_tab(self.window_id.as_str());
        let id = active.map(|tab| tab.id.clone());
        if self.slim.seen != id {
            if let Some(tab) = &id {
                self.host.reveal_toolbar(tab);
            }
            self.slim.seen = id;
        }
        let busy = self
            .state
            .window(self.window_id.as_str())
            .is_some_and(|window| window.chrome.popover.is_some())
            || active.is_some_and(|tab| tab.live.find.open);
        let hides = self.state.settings.slim_top_bar
            && self.slim.desk.is_none()
            && !busy
            && active.is_some_and(|tab| self.host.scrolled_down(&tab.id));
        let to = if hides { 1.0 } else { 0.0 };
        if (self.slim.tucked.target() - to).abs() > f32::EPSILON {
            let took = if cx.reduce_motion() {
                Duration::ZERO
            } else {
                SLIDE
            };
            self.slim
                .tucked
                .go(to, took, Curve::EaseOut, motion_clock::now());
        }
    }

    fn slim_untuck(&mut self) {
        if let Some(tab) = self.state.active_tab(self.window_id.as_str()) {
            self.host.reveal_toolbar(&tab.id);
        }
    }

    fn slim_point(&mut self, tab: Option<TabId>, cx: &mut Context<Self>) {
        if self.slim.point != tab {
            self.slim.point = tab;
            cx.notify();
        }
    }

    fn slim_open(&mut self, cx: &mut Context<Self>) {
        self.slim.wait = None;
        self.slim.point = None;
        self.slim_slide(true, cx);
    }

    pub(crate) fn sync_slim(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.slim_side() == SlimStrip::Off {
            if self.slim.input.is_some() {
                self.slim = Slim::new();
            }
            return;
        }
        self.slim_tuck(cx);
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
            self.slim.point = None;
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
        if self.slim_kept() || self.slim.width.is_some() || self.slim.desk.is_some() {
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
            || self.slim.desk.is_some()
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
        if self.slim.desk.is_some() {
            self.customise_slim(false, window, cx);
            return true;
        }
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
        self.slim_open(cx);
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
        let slim = self.slim.shown.target() < 0.5 && !self.slim_kept();
        if slim {
            self.slim_hold();
        }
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
            if !slim {
                self.slim_point(Some(tabs[next].0.clone()), cx);
            }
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

    fn slim_resize(&mut self, (x, y): (f32, f32), window: &mut Window, cx: &mut Context<Self>) {
        use ardia_state::settings::{SLIM_STRIP_LEAST, SLIM_STRIP_MOST};
        let across = crate::scale::points(window.viewport_size().width);
        let down = crate::scale::points(window.viewport_size().height);
        let width = match self.slim_side() {
            SlimStrip::Right => across - x,
            SlimStrip::Left | SlimStrip::Off => x,
            SlimStrip::Top => y - self.slim_bar_height(motion_clock::now()),
            SlimStrip::Bottom => down - y,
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

pub(crate) fn slim_chrome(
    view: &BrowserWindowView,
    c: &Chrome,
    maximized: bool,
    frame: WindowFrame,
    window: &Window,
    cx: &mut Context<BrowserWindowView>,
) -> Vec<AnyElement> {
    let side = view.slim_side();
    if side == SlimStrip::Off || c.layout.page_full_screen {
        return Vec::new();
    }
    let c = &c.ink();
    let now = motion_clock::now();
    let kept = view.slim_kept();
    let strip = view.slim_width();
    let has_bar = c.state.settings.slim_top_bar;
    let bar = view.slim_bar_height(now);
    let s = Strip {
        c,
        strip,
        side,
        open: if kept {
            1.0
        } else {
            view.slim.shown.value(now)
        },
        kept,
        editing: view.slim.desk.is_some(),
        picked: view.slim.desk.as_ref().and_then(|desk| desk.picked),
        heaviest: c.host.heaviest_tab(),
    };
    let across = strip + view.slim_across() * s.open;
    let (width, height) = (c.layout.width, c.layout.height);
    let rect = match side {
        SlimStrip::Right => Rect::new(width - across, bar, across, height - bar),
        SlimStrip::Left | SlimStrip::Off => Rect::new(0.0, bar, across, height - bar),
        SlimStrip::Top => Rect::new(0.0, bar, width, across),
        SlimStrip::Bottom => Rect::new(0.0, height - across, width, across),
    };
    let card = |id: &'static str, rect: Rect, radius: f32| FloatingCard {
        backdrop_id: id,
        window: [width, height],
        rect,
        radius,
        keep_active: view.holds_key_appearance(cx),
        painted: view.backdrop.panel_fallback(window),
        elevation: 1.0,
    };
    let strip_card = card("slim-strip-backdrop", rect, 0.0);
    let results_card = {
        let shown = Rect::new(
            RESULTS[0],
            match side {
                SlimStrip::Bottom => (height - strip - UNDER - height / 2.0).max(0.0),
                _ => bar + strip + UNDER + 4.0,
            },
            RESULTS[1].min(width - 2.0 * RESULTS[0]).max(0.0),
            height / 2.0 - 4.0,
        );
        card("slim-results-backdrop", shown, 12.0)
    };
    let drag = || crate::sidebar::header::window_drag(div());
    let items = s.items(view, cx);
    let body = div().absolute().inset_0().overflow_hidden().flex();
    let body = if s.wide() {
        let captions = (!has_bar).then(|| s.caption_row(maximized, frame, strip).0);
        let row = drag()
            .debug_selector(|| "slim-row".into())
            .on_mouse_move(
                cx.listener(|view, event: &gpui::MouseMoveEvent, _, cx| {
                    if !view.slim.list.bounds().contains(&event.position) {
                        view.slim_point(None, cx);
                    }
                }),
            )
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(px(strip))
            .px(px(4.0))
            .children(items)
            .children(captions);
        let under = s.opened().then(|| s.under(view, cx));
        if side == SlimStrip::Top {
            body.flex_col().child(row).children(under)
        } else {
            body.flex_col_reverse().child(row).children(under)
        }
    } else {
        let header = if has_bar {
            div().flex_none().h(px(4.0)).into_any_element()
        } else {
            s.header(maximized, frame, drag())
        };
        body.flex_col().pb(px(8.0)).child(header).children(items)
    };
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
        floating_card(shell, c.look, strip_card, body)
    };
    let mut out = vec![shell.child(s.grip(cx)).into_any_element()];
    let query = view.slim_query(cx);
    if s.wide() && !has_bar && s.opened() && !query.is_empty() {
        let named = Strip {
            side: SlimStrip::Left,
            strip: BAR,
            open: 1.0,
            ..s.clone()
        };
        let results = div()
            .id("slim-results-list")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .py(px(8.0))
            .children(named.results(view, &query, cx));
        out.push(
            floating_card(
                div()
                    .id("slim-results")
                    .debug_selector(|| "slim-results".into()),
                c.look,
                results_card,
                results,
            )
            .into_any_element(),
        );
    }
    if bar > 0.0 {
        out.push(s.bar(bar, maximized, frame, cx));
    } else if has_bar {
        out.push(
            div()
                .id("slim-bar-edge")
                .place_at(Rect::new(0.0, 0.0, width, TOP_EDGE))
                .on_hover(cx.listener(|view, inside: &bool, _, cx| {
                    if *inside {
                        view.slim_untuck();
                        cx.notify();
                    }
                }))
                .into_any_element(),
        );
    }
    out.extend(s.tray(view, window, cx));
    out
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
