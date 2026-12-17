//! `gui-ctl` が取得する対局検証の状態を確かめる。

use std::path::PathBuf;
use std::sync::Arc;

use cardsim_gui_play::{Humans, ids};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, TestAppContext};

mod common;

use common::{armed_tail, click, config, open_session, open_setup, press, reopened, start};

/// `gui-ctl state` は各タブの名前と、未保存の変更の有無、前面かどうか、名前を編集中かどうかを返す。
#[gpui_kit::test]
fn the_control_state_lists_the_tabs(cx: &mut TestAppContext) {
    use cardsim_gui_frame::control::Controlled as _;
    let cards = Arc::new(common::test_cards());
    let opened = open_setup(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");
    let state = cx.update(|cx| opened.tabs.read(cx).state(cx));
    let tabs = state["tabs"].as_array().expect("the tabs are listed");
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs[0]["unsaved"], true, "the first move is not saved");
    assert_eq!(tabs[0]["front"], true);
    assert_eq!(tabs[0]["editing"], false);
    assert!(tabs[0]["name"].is_string());

    click(&opened, cx, ids::play_doc_tab(0));
    press(&opened, cx, "f2");
    let state = cx.update(|cx| opened.tabs.read(cx).state(cx));
    assert_eq!(state["tabs"][0]["editing"], true);
    assert!(
        cx.update(|cx| opened.tabs.read(cx).input(ids::TAB_EDIT, cx).is_some()),
        "the editing input is the one gui-ctl types into"
    );
}

/// `gui-ctl state` の `steps` は履歴に表示される行の数。履歴の末尾に非公開の手を足しても、計測値以外の欄は変わらない。
#[gpui_kit::test]
fn the_control_state_counts_only_visible_steps(cx: &mut TestAppContext) {
    use cardsim_gui_frame::control::Controlled as _;
    let cards = Arc::new(common::test_cards());
    let (without, with) = armed_tail(&cards);
    let mut without = reopened(&cards, &without);
    let mut with = reopened(&cards, &with);
    without.goto_latest();
    with.goto_latest();
    let (handle_without, view_without) = open_session(cx, cards.clone(), without, false);
    let (handle_with, view_with) = open_session(cx, cards, with, false);
    let mut without = cx.update(|cx| view_without.read(cx).state(cx));
    let mut with = cx.update(|cx| view_with.read(cx).state(cx));
    // ウィンドウごとに異なる計測値は比較から除く。
    without
        .as_object_mut()
        .expect("an object")
        .remove("metrics");
    with.as_object_mut().expect("an object").remove("metrics");
    assert_eq!(
        with, without,
        "the hidden arm changes no field of the state"
    );
    assert_eq!(
        with["steps"].as_u64(),
        with["last"].as_u64().map(|last| last + 1),
        "the step count is the number of visible rows"
    );
    let _ = (handle_without, handle_with);
}
