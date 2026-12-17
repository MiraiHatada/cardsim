//! `gui-ctl` が記録の画面を操作できることを確かめる。

use cardsim_app::MatchKind;
use cardsim_gui_records::ids;
use gpui_kit::AppContext as _;

mod common;

use common::{opened, screen};

/// 詳細の「種類」メニューでは `gui-ctl tree` に出る呼び名で項目を選べる。
///
/// 項目のIDは文字列ではなく整数。
#[gpui_kit::test]
fn the_kind_menu_item_is_chosen_by_the_address_the_tree_shows(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, _records, _db) = opened(cx, "kind-address");
    opened.click(cx, ids::row(0));
    assert_eq!(
        screen(&opened, cx).detail.expect("a detail").kind,
        MatchKind::Unknown
    );

    opened.click(cx, ids::RECORDS_KIND);
    assert!(opened.exists(cx, cardsim_gui_parts::id("popup-menu")));

    // 観測した項目を探し、`gui-ctl tree` が出す呼び名を取得する。
    let address = cx
        .update_window(opened.handle, |_, window, _| {
            let snapshots = gpui_kit::base::test_support::snapshots(window);
            let addresses = cardsim_gui_frame::control::observed_addresses(window);
            let index = snapshots
                .iter()
                .position(|snapshot| {
                    snapshot.role() == Some(gpui_kit::Role::MenuItem)
                        && snapshot.label() == Some("ランクマッチ")
                })
                .expect("the kind item is observed");
            addresses[index].clone()
        })
        .expect("the window is open");

    cx.update_window(opened.handle, |_, window, cx| {
        cardsim_gui_frame::control::click(window, &address, cx)
            .expect("the item is found by its address");
    })
    .expect("the window is open");
    opened.render(cx);
    assert_eq!(
        screen(&opened, cx).detail.expect("a detail").kind,
        MatchKind::Ranked,
        "the chosen item is written"
    );
    assert!(
        !opened.exists(cx, cardsim_gui_parts::id("popup-menu")),
        "choosing closes the menu"
    );
    let _ = std::fs::remove_dir_all(root);
}
