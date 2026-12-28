use ardia_state::settings::{Settings, SettingsPatch};
use ardia_state::shortcuts::Platform;
use gpui::TestAppContext;

use super::support::{Browser, DrawnPlatform, SteppedClock};
use crate::omnibox::Variant;
use crate::omnibox::hero::panel_variant;
use crate::window::layout::ChromeLayout;
use ardia_state::windows::CommandBarPlacementState;

fn single_bar(browser: &Browser, cx: &mut TestAppContext, on: bool) -> ChromeLayout {
    browser.patch(
        cx,
        SettingsPatch::new()
            .set("tabLayout", "top")
            .set("singleBar", on),
    );
    browser.redraw(cx);
    browser.settle_strip(cx);
    browser.redraw(cx);
    browser
        .view(cx, |view| view.chrome_layout())
        .expect("a laid out window")
}

#[gpui::test]
fn one_bar_holds_the_buttons_address_tabs_and_window_controls(cx: &mut TestAppContext) {
    for platform in [Platform::Windows, Platform::Linux, Platform::Mac] {
        let _drawn = DrawnPlatform::on(cx, platform);
        let _clock = SteppedClock::start();
        let browser = Browser::open(cx);
        let first = browser.active();
        let tab: &'static str = Box::leak(format!("strip-tab:{first}").into_boxed_str());

        let two_rows = single_bar(&browser, cx, false);
        assert!(two_rows.toolbar > 0.0 && !two_rows.toolbar_in_strip());
        assert!(browser.bounds(cx, "strip-toolbar").is_none());

        let one_row = single_bar(&browser, cx, true);
        assert!(one_row.toolbar_in_strip(), "{platform:?}");
        assert_eq!(one_row.toolbar, 0.0, "{platform:?}: no second row");
        assert_eq!(one_row.page(), one_row.card, "{platform:?}");
        let bar = browser.drawn(cx, "strip-toolbar");
        let card = browser.drawn(cx, "content-card");
        let field = browser.drawn(cx, "url-field");
        let tab = browser.drawn(cx, tab);
        assert!(bar.bottom() <= card.top(), "{platform:?}: {bar:?} {card:?}");
        for control in ["toolbar-back", "toolbar-forward", "toolbar-reload"] {
            let button = browser.drawn(cx, control);
            assert!(button.right() <= field.left(), "{platform:?}: {control}");
            assert!(button.left() >= bar.left(), "{platform:?}: {control}");
        }
        assert!(field.right() <= tab.left(), "{platform:?}: tabs follow");
        if platform == Platform::Mac {
            continue;
        }
        let close = browser.drawn(cx, "caption-close");
        let menu = browser.drawn(cx, "app-menu");
        assert!(close.left() > tab.right(), "{platform:?}: {close:?}");
        assert!(close.bottom() <= card.top(), "{platform:?}: {close:?}");
        if platform == Platform::Windows {
            assert!(menu.right() <= bar.left() + gpui::px(16.0), "{menu:?} {bar:?}");
        }
        assert!(browser.bounds(cx, "caption-corner-plate").is_none());
    }
}

#[gpui::test]
fn the_single_bar_offers_an_address_field_on_a_new_tab(cx: &mut TestAppContext) {
    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    single_bar(&browser, cx, true);
    browser.new_tab(cx, "");
    browser.redraw(cx);
    browser.settle_strip(cx);
    browser.redraw(cx);
    assert!(browser.bounds(cx, "url-field").is_none());
    assert!(browser.bounds(cx, "strip-new-tab-field").is_some());
    assert_eq!(
        panel_variant(
            &browser.state(),
            browser.window.as_str(),
            false,
            &CommandBarPlacementState::Field
        ),
        Variant::Floating
    );
}

#[gpui::test]
fn frameless_hides_the_bar_and_leaves_no_window_buttons_on_the_page(cx: &mut TestAppContext) {
    let _drawn = DrawnPlatform::on(cx, Platform::Windows);
    let _clock = SteppedClock::start();
    let browser = Browser::open(cx);
    single_bar(&browser, cx, true);
    browser.patch(cx, Settings::frameless_patch(true));
    browser.update(cx, |view, _, _| view.snap_dock(0.0));
    browser.redraw(cx);
    let layout = browser
        .view(cx, |view| view.chrome_layout())
        .expect("a laid out window");
    assert!(browser.state().settings.frameless());
    assert_eq!(layout.card.y, 0.0);
    assert_eq!(layout.card.w, layout.width);
    assert!(browser.bounds(cx, "strip-toolbar").is_none());
    assert!(browser.bounds(cx, "caption-close").is_none());

    browser.patch(cx, Settings::frameless_patch(false));
    browser.update(cx, |view, _, _| view.snap_dock(1.0));
    browser.redraw(cx);
    assert!(!browser.state().settings.frameless());
    assert!(browser.bounds(cx, "strip-toolbar").is_some());
    assert!(browser.bounds(cx, "caption-close").is_some());
}
