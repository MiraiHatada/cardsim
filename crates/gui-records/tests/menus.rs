//! 枠のメニューと記録画面の選択欄で項目の名前を確かめる。

use std::collections::BTreeSet;

use cardsim_app::{MatchKind, MenuName, PlayerId, ScreenName};
use cardsim_gui_frame::ids as frame_ids;
use cardsim_gui_records::ids;
use gpui_kit::{AppContext as _, ElementId, Role, TestAppContext};

mod common;

use common::{OpenedRecords, opened, screen};

/// 開いているメニューの項目数と名前の並び。重複する名前も残す。
fn items(opened: &OpenedRecords, cx: &mut TestAppContext) -> (usize, Vec<String>) {
    opened.render(cx);
    cx.update_window(opened.handle, |_, window, _| {
        let popup = cardsim_gui_parts::id("popup-menu");
        let in_menu: Vec<_> = gpui_kit::base::test_support::snapshots(window)
            .into_iter()
            .filter(|snapshot| snapshot.path().contains(&popup))
            .collect();
        let rows = in_menu
            .iter()
            .filter(|snapshot| snapshot.role() == Some(Role::MenuItem))
            .count();
        let names = in_menu
            .iter()
            .filter_map(|snapshot| snapshot.path().last().map(ElementId::to_string))
            .filter(|name| name.starts_with("menu-"))
            .collect();
        (rows, names)
    })
    .expect("the window is open")
}

#[gpui_kit::test]
fn every_item_of_every_menu_has_a_name_of_its_own(cx: &mut TestAppContext) {
    let (opened, root, _records, _db) = opened(cx, "menu-names");
    let menus = [
        MenuName::File,
        MenuName::Edit,
        MenuName::Screen,
        MenuName::Game,
        MenuName::Records,
        MenuName::View,
        MenuName::Help,
    ];
    let mut seen = BTreeSet::new();
    // 登録した画面と、画面固有の項目を持たないホームで確かめる。
    for screen in [ScreenName::Records, ScreenName::Play, ScreenName::Home] {
        opened.click(cx, frame_ids::nav(screen));
        for menu in menus {
            if !opened.exists(cx, frame_ids::menu(menu)) {
                continue;
            }
            opened.click(cx, frame_ids::menu(menu));
            // 項目がないメニューは開かない。
            if !opened.exists(cx, cardsim_gui_parts::id("popup-menu")) {
                continue;
            }
            let (rows, names) = items(&opened, cx);
            let unique: BTreeSet<&String> = names.iter().collect();
            assert_eq!(unique.len(), names.len(), "{screen:?} {menu:?}: {names:?}");
            assert_eq!(rows, names.len(), "{screen:?} {menu:?}: {names:?}");
            seen.extend(names);
            opened.press(cx, "escape");
        }
    }
    for name in [
        "menu-new-game",
        "menu-quit",
        "menu-import-kamo",
        "menu-toggle-filter",
        "menu-show-screen-records",
        "menu-show-screen-settings",
        "menu-choose-theme-github-dark",
    ] {
        assert!(seen.contains(name), "{name}: {seen:?}");
    }
    let _ = std::fs::remove_dir_all(root);
}

#[gpui_kit::test]
fn a_field_item_is_chosen_by_the_name_of_its_value(cx: &mut TestAppContext) {
    let (opened, root, _records, _db) = opened(cx, "field-names");
    opened.click(cx, ids::row(0));

    opened.click(cx, ids::RECORDS_KIND);
    opened.click(cx, ids::select_item(ids::RECORDS_KIND, "ranked"));
    assert_eq!(
        screen(&opened, cx).detail.expect("a detail").kind,
        MatchKind::Ranked
    );

    let player = ids::seat_player(0);
    opened.click(cx, cardsim_gui_parts::id(player.clone()));
    opened.click(cx, ids::select_item(&player, "unknown"));
    assert_eq!(
        screen(&opened, cx).detail.expect("a detail").seats[0].player_id,
        Some(PlayerId::UNKNOWN)
    );

    assert_eq!(screen(&opened, cx).filtered_count, None);
    opened.click(cx, ids::RECORDS_FILTER_PERIOD);
    opened.click(cx, ids::select_item(ids::RECORDS_FILTER_PERIOD, "week"));
    assert!(screen(&opened, cx).filtered_count.is_some());
    let _ = std::fs::remove_dir_all(root);
}
