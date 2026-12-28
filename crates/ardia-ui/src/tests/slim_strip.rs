use std::time::Duration;

use ardia_state::TabId;
use ardia_state::settings::SettingsPatch;
use ardia_state::shortcuts::Platform;
use ardia_state::slim_items::SlimItem;
use gpui::{ScrollDelta, ScrollEvent, TestAppContext, point, px};

use super::support::{Browser, DrawnPlatform, SteppedClock, hover};
use crate::host_data::ExtensionItem;
use crate::mock::HostCall;
use crate::sidebar::motion_clock;
use crate::window::layout::ChromeLayout;
use crate::window::slim_strip::{BAR, CLOSE_AFTER, CUSTOMISE, OPEN_AFTER, PANEL, UNDER};

const SLID: Duration = Duration::from_millis(400);

fn slim(browser: &Browser, cx: &mut TestAppContext, side: &str) -> ChromeLayout {
    browser.patch(cx, SettingsPatch::new().set("slimStrip", side));
    settle(browser, cx);
    browser
        .view(cx, |view| view.chrome_layout())
        .expect("a laid out window")
}

fn settle(browser: &Browser, cx: &mut TestAppContext) {
    browser.redraw(cx);
    motion_clock::advance(SLID);
    browser.redraw(cx);
}

fn wheel(browser: &Browser, cx: &mut TestAppContext, over: &'static str, up: f32) {
    let at = browser.drawn(cx, over).center();
    let mut visual = browser.visual(cx);
    visual.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(up))),
        ..ScrollEvent::default()
    });
    visual.run_until_parked();
}

fn card(browser: &Browser, cx: &mut TestAppContext) -> crate::window::layout::Rect {
    browser
        .view(cx, |view| view.chrome_layout())
        .expect("a laid out window")
        .card
}

fn width(browser: &Browser, cx: &mut TestAppContext) -> f32 {
    f32::from(browser.drawn(cx, "slim-strip").size.width)
}

#[gpui::test]
fn the_strip_takes_one_side_and_the_page_gets_the_full_height(cx: &mut TestAppContext) {
    let _drawn = DrawnPlatform::on(cx, Platform::Windows);
    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);

    let right = slim(&browser, cx, "right");
    assert_eq!(right.toolbar, 0.0);
    assert_eq!(right.card.x, right.frame.inset);
    assert_eq!(right.card.right(), right.width - 52.0);
    let close = browser.drawn(cx, "caption-close");
    let maximize = browser.drawn(cx, "caption-maximize");
    let minimize = browser.drawn(cx, "caption-minimize");
    assert!(close.bottom() <= maximize.top(), "{close:?} {maximize:?}");
    assert!(maximize.bottom() <= minimize.top(), "{minimize:?}");
    assert_eq!(close.center().x, minimize.center().x);
    assert!(browser.bounds(cx, "sidebar").is_none());

    let left = slim(&browser, cx, "left");
    assert_eq!(left.card.x, 52.0);
    assert_eq!(left.card.right(), left.width - left.frame.inset);

    browser.patch(cx, SettingsPatch::new().set("slimStripOpen", true));
    settle(&browser, cx);
    let kept = browser
        .view(cx, |view| view.chrome_layout())
        .expect("a laid out window");
    assert_eq!(kept.card.x, 52.0 + PANEL);

    slim(&browser, cx, "off");
    assert!(browser.bounds(cx, "slim-strip").is_none());
}

#[gpui::test]
fn pointing_opens_the_strip_over_the_page_and_leaving_closes_it(cx: &mut TestAppContext) {
    let _drawn = DrawnPlatform::on(cx, Platform::Windows);
    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    let before = slim(&browser, cx, "right");
    let strip = browser.drawn(cx, "slim-tools").center();

    hover(&mut browser.visual(cx), strip);
    settle(&browser, cx);
    assert_eq!(width(&browser, cx), 52.0, "it waits before it opens");
    cx.executor().advance_clock(OPEN_AFTER);
    cx.run_until_parked();
    settle(&browser, cx);
    assert_eq!(width(&browser, cx), 52.0 + PANEL);
    let after = browser
        .view(cx, |view| view.chrome_layout())
        .expect("a laid out window");
    assert_eq!(after.card, before.card, "the page never moves");

    hover(&mut browser.visual(cx), point(px(200.0), px(300.0)));
    cx.executor().advance_clock(CLOSE_AFTER);
    cx.run_until_parked();
    settle(&browser, cx);
    assert_eq!(width(&browser, cx), 52.0);
}

#[gpui::test]
fn the_wheel_switches_tabs_and_passes_sleeping_ones(cx: &mut TestAppContext) {
    let _drawn = DrawnPlatform::on(cx, Platform::Windows);
    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    let tabs: Vec<TabId> = ["https://one.example/", "https://two.example/"]
        .into_iter()
        .map(|url| browser.new_tab(cx, url))
        .collect();
    let first = browser
        .state()
        .window(browser.window.as_str())
        .expect("a window")
        .tab_ids
        .iter()
        .find(|id| !tabs.contains(id))
        .expect("the first tab")
        .clone();
    browser.activate_tab(cx, &first);
    slim(&browser, cx, "right");
    let list = browser
        .state()
        .window(browser.window.as_str())
        .expect("a window")
        .tab_ids
        .clone();
    let at = list.iter().position(|id| *id == first).expect("listed");
    let next = list[(at + 1) % list.len()].clone();
    let after = list[(at + 2) % list.len()].clone();

    wheel(&browser, cx, "slim-list", -60.0);
    assert_eq!(browser.active(), next);
    wheel(&browser, cx, "slim-list", 60.0);
    assert_eq!(browser.active(), first);

    browser.sleep_tabs(cx, vec![next.clone()]);
    settle(&browser, cx);
    wheel(&browser, cx, "slim-list", -60.0);
    assert_eq!(browser.active(), after, "a sleeping tab is skipped");
}

#[gpui::test]
fn the_top_and_bottom_strips_open_one_line_and_show_the_tab_pointed_at(cx: &mut TestAppContext) {
    let _drawn = DrawnPlatform::on(cx, Platform::Windows);
    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    let top = slim(&browser, cx, "top");
    assert_eq!(top.card.y, 52.0);
    let bottom = slim(&browser, cx, "bottom");
    assert_eq!(bottom.card.bottom(), bottom.height - 52.0);
    browser.patch(cx, SettingsPatch::new().set("slimStripOpen", true));
    settle(&browser, cx);
    assert_eq!(card(&browser, cx).bottom(), bottom.height - 52.0 - UNDER);
    assert!(browser.bounds(cx, "slim-field").is_some());

    let tab = browser.drawn(cx, "slim-list").origin + point(px(20.0), px(26.0));
    hover(&mut browser.visual(cx), tab);
    settle(&browser, cx);
    assert!(browser.bounds(cx, "slim-tab-info").is_some());
}

#[gpui::test]
fn the_top_bar_holds_the_address_and_the_window_buttons(cx: &mut TestAppContext) {
    let _drawn = DrawnPlatform::on(cx, Platform::Windows);
    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    browser.patch(cx, SettingsPatch::new().set("slimTopBar", true));
    let right = slim(&browser, cx, "right");
    assert_eq!(right.card.y, BAR);
    let bar = browser.drawn(cx, "slim-bar");
    let close = browser.drawn(cx, "caption-close");
    assert!(bar.contains(&close.center()), "{bar:?} {close:?}");
    assert!(browser.drawn(cx, "slim-address").size.width > px(200.0));
    assert!(browser.bounds(cx, "slim-search").is_none());
}

#[gpui::test]
fn customize_adds_a_button_and_done_leaves(cx: &mut TestAppContext) {
    let _drawn = DrawnPlatform::on(cx, Platform::Windows);
    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    slim(&browser, cx, "right");
    browser.run(cx, CUSTOMISE);
    settle(&browser, cx);
    assert!(browser.bounds(cx, "slim-tray").is_some());
    browser.click(cx, "slim-chip:history");
    settle(&browser, cx);
    let shown = |browser: &Browser| browser.state().settings.shows_slim_item(SlimItem::History);
    assert!(shown(&browser));
    browser.click(cx, "slim-reset");
    settle(&browser, cx);
    assert!(!shown(&browser));
    browser.click(cx, "slim-done");
    settle(&browser, cx);
    assert!(browser.bounds(cx, "slim-tray").is_none());
}

#[gpui::test]
fn pinned_extensions_get_their_own_button_and_leave_when_unpinned(cx: &mut TestAppContext) {
    let _drawn = DrawnPlatform::on(cx, Platform::Windows);
    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    let extension = |id: &str, pinned: Option<u32>| ExtensionItem {
        id: id.to_owned(),
        name: id.to_owned(),
        enabled: true,
        pinned: pinned.is_some(),
        pinned_index: pinned,
        has_action: true,
        action_enabled: true,
        ..ExtensionItem::default()
    };
    browser.host.set_extensions(vec![
        extension("blocker", Some(1)),
        extension("speed", Some(0)),
        extension("quiet", None),
    ]);
    slim(&browser, cx, "right");
    let speed = browser.drawn(cx, "slim-pin:speed");
    let blocker = browser.drawn(cx, "slim-pin:blocker");
    let tools = browser.drawn(cx, "slim-tools");
    assert!(speed.bottom() <= blocker.top(), "{speed:?} {blocker:?}");
    assert!(blocker.bottom() <= tools.top(), "{blocker:?} {tools:?}");
    assert!(browser.bounds(cx, "slim-pin:quiet").is_none());

    browser.click(cx, "slim-pin:blocker");
    let opened = browser.host.calls().into_iter().any(|call| match call {
        HostCall::Extension { extension, .. } => extension == "blocker",
        _ => false,
    });
    assert!(opened);

    browser.patch(cx, SettingsPatch::new().set("slimTopBar", true));
    settle(&browser, cx);
    let bar = browser.drawn(cx, "slim-bar");
    let moved = browser.drawn(cx, "slim-pin:blocker");
    assert!(bar.contains(&moved.center()), "{bar:?} {moved:?}");

    browser
        .host
        .set_extensions(vec![extension("blocker", None)]);
    settle(&browser, cx);
    assert!(browser.bounds(cx, "slim-pin:blocker").is_none());
}
