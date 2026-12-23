//! 記録の一覧の列：並び・幅・左に固定する列・横に流れる形・幅の保存。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cardsim_app::{MenuName, RecordId, ScreenName, Settings};
use cardsim_gui_frame::{MenuItem, Screen, ShowScreen};
use cardsim_gui_records::ResetColumnWidths;
use cardsim_kamo::write_record;
use gpui_kit::{AppContext as _, ElementId, ScrollDelta, TestAppContext, point, px};

mod common;

/// 左から並ぶ列の安定した名前。見本の並び。
const KEYS: [&str; 12] = [
    "time",
    "name",
    "kind",
    "self",
    "first_player",
    "first_class",
    "first_deck",
    "second_player",
    "second_class",
    "second_deck",
    "result",
    "tags",
];

/// 既定の幅（`Column::width`）。並びは [`KEYS`] と同じ。
const DEFAULT_WIDTHS: [f32; 12] = [
    124., 160., 90., 36., 80., 78., 90., 80., 78., 90., 76., 100.,
];

/// 設定のファイルの `[records.columns]` に `columns` を書いて、そのファイルで記録の画面を開く。
///
/// 返すのは枠、一時のルート、設定のファイル、入れた記録のID。
fn opened_with_columns(
    cx: &mut TestAppContext,
    name: &str,
    columns: &str,
) -> (common::OpenedRecords, PathBuf, PathBuf, Vec<RecordId>) {
    let cards = common::test_cards();
    let root = common::temp_root(name);
    let mut store = common::store(&root);
    let text = write_record(&common::record(&cards, 7, 5));
    let ids: Vec<RecordId> = (0..3).map(|_| common::insert(&mut store, &text)).collect();
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_name(ids[2], "決勝 第3ゲーム")
            .expect("the name is written");
        write.commit().expect("the write commits");
    }
    drop(store);
    let settings_path = root.join("settings.toml");
    let text = format!("theme = \"github-light\"\n\n[records.columns]\n{columns}");
    std::fs::write(&settings_path, text).expect("the settings are written");
    let db = root.join("user").join("cardsim.db");
    let opened = common::open_records_with_settings(cx, Arc::new(cards), db, &settings_path);
    (opened, root, settings_path, ids)
}

/// 名前を付けた記録と付けていない記録を入れたDBで、記録の画面を開く。
///
/// 一覧は新しいIDから並ぶので、名前を付けた記録（最後に入れたもの）が先頭の行になる。
fn opened(cx: &mut TestAppContext, name: &str) -> (common::OpenedRecords, PathBuf, Vec<RecordId>) {
    let (opened, root, _settings, ids) = opened_with_columns(cx, name, "");
    (opened, root, ids)
}

/// 設定のファイルの列の幅。保存した形（名前から幅へ）。
fn saved_widths(path: &Path) -> BTreeMap<String, f32> {
    let (settings, warnings) = Settings::load(path);
    assert!(warnings.is_empty(), "{warnings:?}");
    settings.record_columns
}

/// 列の見出しの要素のID。`DataTable` が付ける。
fn header(index: usize) -> ElementId {
    ElementId::from(("col-header", index))
}

/// 列の幅。名前で引く。
fn width(opened: &common::OpenedRecords, cx: &TestAppContext, key: &str) -> f32 {
    opened
        .columns(cx)
        .into_iter()
        .find(|(name, _)| *name == key)
        .map(|(_, width)| width)
        .expect("the column is in the table")
}

/// 「名前」の見出しの右端から、「名前」と「種類」の境目を `distance` だけ右へ引く。
fn drag_name_boundary(opened: &common::OpenedRecords, cx: &mut TestAppContext, distance: f32) {
    let name = opened.bounds(cx, header(1));
    let from = point(name.right() - px(1.), name.center().y);
    opened.drag(cx, from, point(from.x + px(distance), from.y));
}

#[gpui_kit::test]
fn the_columns_follow_the_mocked_order_and_widths(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "columns");
    let columns = opened.columns(cx);
    let keys: Vec<&str> = columns.iter().map(|(key, _)| *key).collect();
    assert_eq!(keys, KEYS, "the columns are in the mocked order");
    let widths: Vec<f32> = columns.iter().map(|(_, width)| *width).collect();
    assert_eq!(
        widths, DEFAULT_WIDTHS,
        "the columns start at the mocked widths"
    );
    assert_eq!(
        opened
            .bounds(cx, cardsim_gui_records::ids::row(0))
            .size
            .height,
        px(26.),
        "the rows stay 26 high"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 「名前」と「種類」の境目を右へ50引くと、名前は210になり、種類は90のまま右へずれる。
#[gpui_kit::test]
fn dragging_the_name_boundary_widens_only_the_name(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "drag");
    let kind_before = opened.bounds(cx, header(2));
    drag_name_boundary(&opened, cx, 50.);
    assert_eq!(width(&opened, cx, "name"), 210., "the name grows by 50");
    assert_eq!(width(&opened, cx, "kind"), 90., "the kind keeps its width");
    let kind_after = opened.bounds(cx, header(2));
    assert_eq!(
        kind_after.origin.x.as_f32(),
        kind_before.origin.x.as_f32() + 50.,
        "the kind header moves right by 50"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 左へ大きく引くと最低の幅で止まり、右へ大きく引くと400で止まる。
#[gpui_kit::test]
fn a_column_stops_at_its_minimum_and_maximum_width(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "clamp");
    drag_name_boundary(&opened, cx, -400.);
    assert_eq!(width(&opened, cx, "name"), 48., "the name stops at 48");
    drag_name_boundary(&opened, cx, 800.);
    assert_eq!(width(&opened, cx, "name"), 400., "the name stops at 400");
    let _ = std::fs::remove_dir_all(root);
}

/// 引いた幅は、一覧の読み直し・記録の取り込み・テーマの切り替え・画面の行き来で戻らない。
#[gpui_kit::test]
fn the_widths_survive_a_reload_an_import_a_theme_switch_and_a_visit_to_another_screen(
    cx: &mut TestAppContext,
) {
    let (opened, root, _ids) = opened(cx, "keep");
    drag_name_boundary(&opened, cx, 50.);
    assert_eq!(width(&opened, cx, "name"), 210.);

    // 一覧を読み直す。
    cx.update(|cx| {
        opened
            .view
            .update(cx, cardsim_gui_records::RecordsView::refresh);
    });
    assert_eq!(width(&opened, cx, "name"), 210., "a reload keeps it");

    // 記録を1件取り込む。
    let cards = common::test_cards();
    let path = root.join("new.kamo");
    cardsim_app::write_file(&path, &common::record(&cards, 13, 5)).expect("the record writes");
    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.import_paths(&[path], cx));
    });
    assert_eq!(width(&opened, cx, "name"), 210., "an import keeps it");

    // テーマを替える。
    cx.dispatch_action(
        opened.handle,
        cardsim_gui_frame::ChooseTheme(cardsim_app::Theme::GitHubLight),
    );
    opened.render(cx);
    assert_eq!(width(&opened, cx, "name"), 210., "a theme switch keeps it");

    // 対局検証へ移って戻る。
    cx.dispatch_action(opened.handle, ShowScreen(ScreenName::Play));
    opened.render(cx);
    assert_eq!(opened.front(cx), ScreenName::Play);
    cx.dispatch_action(opened.handle, ShowScreen(ScreenName::Records));
    opened.render(cx);
    assert_eq!(opened.front(cx), ScreenName::Records);
    assert_eq!(width(&opened, cx, "name"), 210., "another screen keeps it");
    let _ = std::fs::remove_dir_all(root);
}

/// 境目のダブルクリックで、一番長い名前が切れずに収まる幅になり、その幅が設定に保存される。
#[gpui_kit::test]
fn fitting_the_name_column_fits_the_longest_name(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let root = common::temp_root("fit");
    let mut store = common::store(&root);
    let text = write_record(&common::record(&cards, 7, 5));
    let id = common::insert(&mut store, &text);
    let name = "世界大戦の決勝 7ターン目の分岐をすべて確かめた記録";
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_name(id, name)
            .expect("the name is written");
        write.commit().expect("the write commits");
    }
    drop(store);
    let settings = root.join("settings.toml");
    std::fs::write(&settings, "theme = \"github-light\"\n").expect("the settings are written");
    let db = root.join("user").join("cardsim.db");
    let opened = common::open_records_with_settings(cx, Arc::new(cards), db, &settings);
    opened.render(cx);

    let name_header = opened.bounds(cx, header(1));
    let at = point(name_header.right() - px(1.), name_header.center().y);
    opened.double_click_at(cx, at);

    let name_width = width(&opened, cx, "name");
    let text_width = measured_width(cx, &opened, name);
    assert!(
        name_width >= text_width + 12. - 0.5,
        "the name fits: width {name_width}, text {text_width}"
    );
    assert!(
        name_width <= text_width + 12. + 1.,
        "the name is not padded: width {name_width}, text {text_width}"
    );
    assert_eq!(width(&opened, cx, "kind"), 90., "the kind keeps its width");
    assert_eq!(
        saved_widths(&settings)["name"],
        name_width.round(),
        "the fitted width is saved in whole pixels"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 升と同じ字の形と大きさで組んだ、`text` の幅。
fn measured_width(cx: &mut TestAppContext, opened: &common::OpenedRecords, text: &str) -> f32 {
    cx.update_window(opened.handle, |_, window, _| {
        let mut style = window.text_style();
        style.font_size = gpui_kit::rems(0.75).into();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let run = style.to_run(text.len());
        window
            .text_system()
            .layout_line(text, font_size, &[run], None)
            .width
            .as_f32()
    })
    .expect("the window is open")
}

/// 横に流しても、日時と名前の見出しの位置は変わらない。
#[gpui_kit::test]
fn scrolling_sideways_keeps_the_time_and_name_headers(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "scroll");
    // 列が収まらない幅にする。
    opened.resize(cx, 900., 600.);
    let time_before = opened.bounds(cx, header(0));
    let name_before = opened.bounds(cx, header(1));
    let player_before = opened.bounds(cx, header(4));

    opened.scroll(cx, "table", ScrollDelta::Pixels(point(px(-200.), px(0.))));

    let time_after = opened.bounds(cx, header(0));
    let name_after = opened.bounds(cx, header(1));
    let player_after = opened.bounds(cx, header(4));
    assert_eq!(
        time_after.origin.x, time_before.origin.x,
        "the time header stays"
    );
    assert_eq!(
        name_after.origin.x, name_before.origin.x,
        "the name header stays"
    );
    assert!(
        player_after.origin.x < player_before.origin.x,
        "the flowing header moves left: {} -> {}",
        player_before.origin.x.as_f32(),
        player_after.origin.x.as_f32()
    );
    assert_eq!(width(&opened, cx, "name"), 160., "scrolling keeps widths");
    let _ = std::fs::remove_dir_all(root);
}

/// 設定に保存した幅を、起動のときに列へ当てる。
#[gpui_kit::test]
fn the_saved_widths_are_applied_at_start(cx: &mut TestAppContext) {
    let (opened, root, _settings, _ids) =
        opened_with_columns(cx, "saved-widths", "name = 300.0\ntime = 60.0\n");
    assert_eq!(width(&opened, cx, "name"), 300.);
    assert_eq!(width(&opened, cx, "time"), 60.);
    assert_eq!(
        width(&opened, cx, "kind"),
        DEFAULT_WIDTHS[2],
        "a column without a saved width keeps the default"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 知らない名前と、列に当てられない幅は捨て、その列は既定の幅で出す。
#[gpui_kit::test]
fn an_unknown_name_and_a_width_out_of_range_use_the_defaults(cx: &mut TestAppContext) {
    let (opened, root, _settings, _ids) = opened_with_columns(
        cx,
        "dropped-widths",
        "name = 30.0\nkind = 500.0\ntime = nan\nresult = inf\nfavourite = 100.0\n",
    );
    for (column, default) in KEYS.iter().zip(DEFAULT_WIDTHS) {
        assert_eq!(
            width(&opened, cx, column),
            default,
            "the {column} column is at its default"
        );
    }
    assert_eq!(
        opened.columns(cx).len(),
        KEYS.len(),
        "no unknown column is added"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 境目を引き終えると、引いた列の幅だけを設定に保存する。
#[gpui_kit::test]
fn finishing_a_drag_saves_only_the_changed_column(cx: &mut TestAppContext) {
    let (opened, root, settings, _ids) = opened_with_columns(cx, "save-drag", "");
    assert_eq!(saved_widths(&settings), BTreeMap::new());

    drag_name_boundary(&opened, cx, 50.);
    let saved = saved_widths(&settings);
    assert_eq!(
        saved.len(),
        1,
        "only the dragged column is saved: {saved:?}"
    );
    assert_eq!(saved["name"], 210., "the dragged column is saved");
    let text = std::fs::read_to_string(&settings).expect("the settings are written");
    assert!(
        text.contains("[records.columns]"),
        "the changed column has its table: {text}"
    );
    assert!(
        !text.contains("time"),
        "the untouched columns are not written: {text}"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 既定の幅に戻すと、その列は書かず、全部が既定なら `[records.columns]` の表ごと消える。
#[gpui_kit::test]
fn a_width_back_at_the_default_leaves_no_column_table(cx: &mut TestAppContext) {
    let (opened, root, settings, _ids) = opened_with_columns(cx, "save-default", "");
    drag_name_boundary(&opened, cx, 50.);
    assert_eq!(saved_widths(&settings)["name"], 210.);

    drag_name_boundary(&opened, cx, -50.);
    assert_eq!(width(&opened, cx, "name"), DEFAULT_WIDTHS[1]);
    assert_eq!(
        saved_widths(&settings),
        BTreeMap::new(),
        "the column back at its default is not written"
    );
    let text = std::fs::read_to_string(&settings).expect("the settings are written");
    assert!(
        !text.contains("[records.columns]"),
        "the table is gone when every column is at its default: {text}"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 引いている途中は保存せず、離したときに1回だけ保存する。
#[gpui_kit::test]
fn a_width_is_not_saved_while_the_boundary_is_still_being_dragged(cx: &mut TestAppContext) {
    let (opened, root, settings, _ids) = opened_with_columns(cx, "no-mid-drag-save", "");
    let name = opened.bounds(cx, header(1));
    let from = point(name.right() - px(1.), name.center().y);
    let to = point(from.x + px(50.), from.y);
    opened.start_drag(cx, from, to);
    assert_eq!(
        opened.settings_changes(),
        0,
        "the width is not saved while the boundary is held"
    );
    assert_eq!(
        saved_widths(&settings),
        BTreeMap::new(),
        "the settings file is untouched while the boundary is held"
    );

    opened.end_drag(cx, to);
    assert_eq!(
        opened.settings_changes(),
        1,
        "the width is saved once when the boundary is let go"
    );
    assert_eq!(saved_widths(&settings)["name"], 210.);
    let _ = std::fs::remove_dir_all(root);
}

/// メニュー「記録」に「列の幅を元に戻す」がある。
#[gpui_kit::test]
fn the_records_menu_has_the_reset_item(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "reset-menu");
    let menus = cx.update(|cx| opened.view.read(cx).menus(cx));
    let (name, items) = menus.own.expect("the records menu");
    assert_eq!(name, MenuName::Records);
    assert!(
        items.iter().any(|item| matches!(
            item,
            MenuItem::Action { label, .. } if label == "列の幅を元に戻す"
        )),
        "the reset item is in the menu"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 「列の幅を元に戻す」で、全部の列が既定に戻り、設定から列の行が消える。
#[gpui_kit::test]
fn resetting_the_widths_restores_the_defaults_and_clears_the_settings(cx: &mut TestAppContext) {
    let (opened, root, settings, _ids) =
        opened_with_columns(cx, "reset-widths", "name = 300.0\ntime = 60.0\n");
    assert_eq!(width(&opened, cx, "name"), 300.);

    cx.dispatch_action(opened.handle, ResetColumnWidths);
    opened.render(cx);
    for (column, default) in KEYS.iter().zip(DEFAULT_WIDTHS) {
        assert_eq!(
            width(&opened, cx, column),
            default,
            "the {column} column is back at its default"
        );
    }
    assert_eq!(
        saved_widths(&settings),
        BTreeMap::new(),
        "the column rows are gone from the settings"
    );
    assert_eq!(opened.settings_changes(), 1, "the reset is saved once");
    let _ = std::fs::remove_dir_all(root);
}
