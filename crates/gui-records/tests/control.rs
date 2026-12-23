//! `gui-ctl` が記録の画面を操作できることを確かめる。

use cardsim_app::MatchKind;
use cardsim_gui_records::ids;
use gpui_kit::AppContext as _;

mod common;

use common::{opened, screen};

/// 詳細の「種類」メニューは `gui-ctl click` と同じ経路で、値の名前を指定して選べる。
#[gpui_kit::test]
fn the_kind_menu_item_is_chosen_by_the_name_gui_ctl_takes(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, _records, _db) = opened(cx, "kind-address");
    opened.click(cx, ids::row(0));
    assert_eq!(
        screen(&opened, cx).detail.expect("a detail").kind,
        MatchKind::Unknown
    );

    opened.click(cx, ids::RECORDS_KIND);
    assert!(opened.exists(cx, cardsim_gui_parts::id("popup-menu")));

    cx.update_window(opened.handle, |_, window, cx| {
        let name = "records-kind-item-ranked";
        let addresses = cardsim_gui_frame::control::observed_addresses(window);
        assert!(
            addresses.iter().any(|address| address == name),
            "the tree shows the item by its name: {addresses:?}"
        );
        cardsim_gui_frame::control::click(window, name, cx).expect("the item is found by its name");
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

    // 開き直すと、選んだ項目の行にだけチェックの印が出る。
    opened.click(cx, ids::RECORDS_KIND);
    cx.update_window(opened.handle, |_, window, _| {
        let checked: Vec<_> = cardsim_gui_frame::control::tree_elements(window)
            .into_iter()
            .filter(|element| element["checked"] == true)
            .map(|element| element["label"].clone())
            .collect();
        assert_eq!(checked, ["ランクマッチ"]);
        let text = cardsim_gui_frame::control::tree_text(window);
        let lines: Vec<&str> = text
            .lines()
            .filter(|line| line.ends_with(" checked"))
            .collect();
        assert!(
            matches!(lines[..], [line] if line.contains("ランクマッチ")),
            "{text}"
        );
    })
    .expect("the window is open");
    let _ = std::fs::remove_dir_all(root);
}
