//! 記録の画面の複数の選択：Shiftの範囲・Ctrlの足し引き・Ctrl＋A・Shift＋↑↓。

use std::path::PathBuf;
use std::sync::Arc;

use cardsim_app::{MatchKind, RecordId, ScreenName, UserStore};
use cardsim_gui_frame::{MenuItem, Screen as _};
use cardsim_gui_records::ids;
use cardsim_kamo::write_record;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Modifiers, TestAppContext};

mod common;

/// `count` 件の記録を入れたDBで、記録の画面を前に出して開く。
fn opened(
    cx: &mut TestAppContext,
    name: &str,
    count: usize,
) -> (common::OpenedRecords, PathBuf, Vec<RecordId>) {
    let cards = common::test_cards();
    let root = common::temp_root(name);
    let mut store = common::store(&root);
    let text = write_record(&common::record(&cards, 7, 5));
    let ids: Vec<RecordId> = (0..count)
        .map(|_| common::insert(&mut store, &text))
        .collect();
    drop(store);
    let db = root.join("user").join("cardsim.db");
    let opened = common::open_records(cx, Arc::new(cards), db);
    (opened, root, ids)
}

/// 画面の表示データ。
fn screen(
    opened: &common::OpenedRecords,
    cx: &TestAppContext,
) -> cardsim_gui_records::RecordsScreen {
    cx.update(|cx| opened.view.read(cx).screen(cx))
}

/// 一覧の行のID。
fn row_ids(opened: &common::OpenedRecords, cx: &TestAppContext) -> Vec<RecordId> {
    screen(opened, cx).rows.iter().map(|row| row.id).collect()
}

/// 選んでいる行の番号。
fn selected_rows(opened: &common::OpenedRecords, cx: &TestAppContext) -> Vec<usize> {
    screen(opened, cx).selected_rows
}

/// 選んでいる記録。
fn selected_ids(opened: &common::OpenedRecords, cx: &TestAppContext) -> Vec<RecordId> {
    let screen = screen(opened, cx);
    screen
        .selected_rows
        .iter()
        .map(|index| screen.rows[*index].id)
        .collect()
}

/// 範囲の起点の行。
fn anchor_row(opened: &common::OpenedRecords, cx: &TestAppContext) -> Option<usize> {
    screen(opened, cx).anchor
}

/// 動く端の行。
fn cursor_row(opened: &common::OpenedRecords, cx: &TestAppContext) -> Option<usize> {
    screen(opened, cx).cursor
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Default::default()
    }
}

fn ctrl() -> Modifiers {
    Modifiers {
        control: true,
        ..Default::default()
    }
}

/// Shiftは起点からの範囲、Ctrlは1件ずつ足し引きする。Ctrlのクリックは起点もそこへ移す。
#[gpui_kit::test]
fn shift_and_ctrl_clicks_select_the_rows_from_the_anchor(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "clicks", 5);
    let rows = row_ids(&opened, cx);
    assert_eq!(rows.len(), 5);
    opened.click(cx, ids::row(0));
    assert_eq!(selected_rows(&opened, cx), [0], "a click selects one row");

    opened.modifier_click(cx, ids::row(2), shift());
    assert_eq!(
        selected_rows(&opened, cx),
        [0, 1, 2],
        "Shift extends the range from the anchor"
    );
    opened.modifier_click(cx, ids::row(4), shift());
    assert_eq!(
        selected_rows(&opened, cx),
        [0, 1, 2, 3, 4],
        "Shift extends to the clicked row"
    );
    opened.modifier_click(cx, ids::row(1), shift());
    assert_eq!(
        selected_rows(&opened, cx),
        [0, 1],
        "Shift shrinks the range toward the anchor"
    );
    assert_eq!(anchor_row(&opened, cx), Some(0), "the anchor stays");

    opened.modifier_click(cx, ids::row(3), ctrl());
    assert_eq!(
        selected_rows(&opened, cx),
        [0, 1, 3],
        "Ctrl adds the clicked row"
    );
    assert_eq!(
        anchor_row(&opened, cx),
        Some(3),
        "Ctrl moves the anchor to the clicked row"
    );
    opened.modifier_click(cx, ids::row(0), ctrl());
    assert_eq!(
        selected_rows(&opened, cx),
        [1, 3],
        "Ctrl removes the clicked row"
    );
    assert_eq!(anchor_row(&opened, cx), Some(0), "the anchor still moves");

    assert_eq!(
        opened.label(cx, ids::RECORDS_SELECTION).as_deref(),
        Some("2件を選択中"),
        "the status bar says how many records are selected"
    );
    assert!(
        screen(&opened, cx).detail.is_none(),
        "the detail belongs to one record"
    );
    assert!(
        cx.update(|cx| opened.view.read(cx).selected().is_none()),
        "two records are not one selected record"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 表が1行だけ持つ選択は、選んでいる行のうちの1行。Ctrlで外した行は表の選択のまま残らない。
#[gpui_kit::test]
fn the_table_selects_a_row_of_the_screen_selection(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "table-selection", 4);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(2), shift());
    assert_eq!(selected_rows(&opened, cx), [0, 1, 2]);
    assert!(
        opened.is_selected(cx, ids::row(0)),
        "the table selects the anchor"
    );

    // Ctrlで行を外すと、起点は外した行を指す。表の選択は選んでいる行へ移す。
    opened.modifier_click(cx, ids::row(1), ctrl());
    assert_eq!(selected_rows(&opened, cx), [0, 2]);
    assert_eq!(anchor_row(&opened, cx), Some(1));
    assert!(
        !opened.is_selected(cx, ids::row(1)),
        "the row that Ctrl removed is not selected"
    );
    assert!(
        opened.is_selected(cx, ids::row(0)),
        "the table selects the first row of the selection"
    );

    // 選んでいる行が無くなったら、表の選択も外す。範囲の起点はCtrlを押した行のまま。
    opened.modifier_click(cx, ids::row(0), ctrl());
    opened.modifier_click(cx, ids::row(2), ctrl());
    assert!(selected_rows(&opened, cx).is_empty());
    assert_eq!(
        anchor_row(&opened, cx),
        Some(2),
        "the anchor stays at the row that Ctrl toggled"
    );
    for row in 0..4 {
        assert!(
            !opened.is_selected(cx, ids::row(row)),
            "no row is selected in the table"
        );
    }
    let _ = std::fs::remove_dir_all(root);
}

/// 範囲の起点をCtrlで選択から外しても、その行を修飾なしでクリックすれば、その1件だけを選ぶ。
#[gpui_kit::test]
fn a_plain_click_selects_the_anchor_that_a_ctrl_click_removed(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "click-anchor", 4);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), ctrl());
    opened.modifier_click(cx, ids::row(1), ctrl());
    assert_eq!(
        selected_rows(&opened, cx),
        [0],
        "only the first row stays selected"
    );
    assert_eq!(
        anchor_row(&opened, cx),
        Some(1),
        "the anchor points at the removed row"
    );

    opened.click(cx, ids::row(1));
    assert_eq!(
        selected_rows(&opened, cx),
        [1],
        "the row of the anchor is selected by a click"
    );
    assert_eq!(
        anchor_row(&opened, cx),
        Some(1),
        "the clicked row is the anchor"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 起点がCtrlで外した行を指したままでも、選択に残った1件をクリックすると、その行が起点と動く端になる。
#[gpui_kit::test]
fn a_plain_click_on_the_one_selected_row_moves_the_anchor_to_it(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "click-selected", 4);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), ctrl());
    opened.modifier_click(cx, ids::row(1), ctrl());
    assert_eq!(selected_rows(&opened, cx), [0]);
    assert_eq!(anchor_row(&opened, cx), Some(1));

    opened.click(cx, ids::row(0));
    assert_eq!(selected_rows(&opened, cx), [0]);
    assert_eq!(
        anchor_row(&opened, cx),
        Some(0),
        "the clicked row is the anchor"
    );
    assert_eq!(
        cursor_row(&opened, cx),
        Some(0),
        "the clicked row is the cursor"
    );

    opened.press(cx, "shift-down");
    assert_eq!(
        selected_rows(&opened, cx),
        [0, 1],
        "the range starts at the clicked row"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 詳細に書きかけのメモがあるときに別の行をダブルクリックすると、メモは元の記録に残り、その行が開く。
#[gpui_kit::test]
fn a_double_click_saves_the_typed_memo_before_it_opens_another_record(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "double-click-memo", 4);
    let db = root.join("user").join("cardsim.db");
    opened.click(cx, ids::row(0));
    // 起点がCtrlで外した行を指し、先頭の1件だけを選んでいる状態にする。
    opened.modifier_click(cx, ids::row(1), ctrl());
    opened.modifier_click(cx, ids::row(1), ctrl());
    assert_eq!(selected_rows(&opened, cx), [0]);

    opened.click(cx, ids::RECORDS_MEMO_INPUT);
    cx.update_window(opened.handle, |_, window, cx| window.input("書きかけ", cx))
        .expect("the window is open");
    opened.render(cx);
    opened.double_click(cx, ids::row(1));
    assert_eq!(
        opened.front(cx),
        ScreenName::Play,
        "the double-clicked record opens"
    );
    let stored = UserStore::open(&db)
        .expect("the store opens")
        .record(ids[3])
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(
        stored.entry.memo, "書きかけ",
        "the memo goes to the record that was open"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 範囲の起点が選択に無い状態でも、別の記録をクリックすれば前の書き出しの結果は消える。
#[gpui_kit::test]
fn a_click_on_the_anchor_clears_the_export_result(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "click-anchor-result", 4);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), ctrl());
    opened.modifier_click(cx, ids::row(1), ctrl());
    let path = root.join("record.kamo");
    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.export_one_to(ids[3], &path, cx));
    });
    assert!(
        screen(&opened, cx).export_result.is_some(),
        "the export is reported"
    );

    opened.click(cx, ids::row(1));
    assert_eq!(selected_rows(&opened, cx), [1]);
    assert_eq!(
        screen(&opened, cx).export_result,
        None,
        "the result of the export before the click is gone"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Ctrl＋Aは、絞り込みに適合する行だけを選ぶ。
#[gpui_kit::test]
fn ctrl_a_selects_only_the_rows_the_filter_shows(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "select-all", 4);
    {
        let mut store = common::store(&root);
        let mut write = store.write().expect("the write starts");
        for id in [ids[3], ids[2]] {
            write
                .set_record_match_kind(id, MatchKind::Cpu)
                .expect("the kind is written");
        }
        write.commit().expect("the write commits");
    }
    cx.update(|cx| {
        opened
            .view
            .update(cx, cardsim_gui_records::RecordsView::refresh);
    });
    let cpu = cardsim_app::RecordFilter::KINDS
        .iter()
        .position(|kind| *kind == MatchKind::Cpu)
        .expect("the list has the CPU kind");
    opened.click(cx, ids::filter_kind(cpu));
    assert_eq!(row_ids(&opened, cx), [ids[3], ids[2]]);

    opened.press(cx, "ctrl-a");
    assert_eq!(
        selected_ids(&opened, cx),
        [ids[3], ids[2]],
        "only the rows that the filter shows are selected"
    );
    assert_eq!(selected_rows(&opened, cx), [0, 1]);
    assert_eq!(anchor_row(&opened, cx), Some(0));

    // 絞り込みの条件を外しても、選んだ記録はそのまま。見えるようになった行は選択に足されない。
    opened.click(cx, ids::RECORDS_FILTER_CLEAR);
    assert_eq!(
        selected_ids(&opened, cx),
        [ids[3], ids[2]],
        "the selected records stay"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 絞り込みで見えなくなった記録は選択から落ちる。
#[gpui_kit::test]
fn a_filter_drops_the_records_that_no_longer_match_from_the_selection(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "filter-drop", 4);
    {
        let mut store = common::store(&root);
        let mut write = store.write().expect("the write starts");
        write
            .set_record_match_kind(ids[3], MatchKind::Cpu)
            .expect("the kind is written");
        write
            .set_record_match_kind(ids[2], MatchKind::Ranked)
            .expect("the kind is written");
        write.commit().expect("the write commits");
    }
    cx.update(|cx| {
        opened
            .view
            .update(cx, cardsim_gui_records::RecordsView::refresh);
    });
    // 先頭（CPU）と2番目（ランクマッチ）を選ぶ。
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
    assert_eq!(selected_ids(&opened, cx), [ids[3], ids[2]]);

    let cpu = cardsim_app::RecordFilter::KINDS
        .iter()
        .position(|kind| *kind == MatchKind::Cpu)
        .expect("the list has the CPU kind");
    opened.click(cx, ids::filter_kind(cpu));
    assert_eq!(
        selected_ids(&opened, cx),
        [ids[3]],
        "the record that the filter hides is dropped"
    );
    assert_eq!(selected_rows(&opened, cx), [0]);
    assert_eq!(anchor_row(&opened, cx), Some(0), "the anchor stays visible");
    assert_eq!(
        screen(&opened, cx).selection_count.as_deref(),
        Some("1件を選択中"),
        "the hidden record is not counted as selected"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 絞り込みで起点が消えたら、次の起点と動く端は、選んでいる記録のうち表の並びの先頭の行にする。
#[gpui_kit::test]
fn a_filter_moves_the_anchor_to_the_first_selected_row_of_the_table(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "filter-anchor", 4);
    {
        let mut store = common::store(&root);
        let mut write = store.write().expect("the write starts");
        write
            .set_record_match_kind(ids[2], MatchKind::Cpu)
            .expect("the kind is written");
        write
            .set_record_match_kind(ids[1], MatchKind::Ranked)
            .expect("the kind is written");
        write
            .set_record_match_kind(ids[0], MatchKind::Ranked)
            .expect("the kind is written");
        write.commit().expect("the write commits");
    }
    cx.update(|cx| {
        opened
            .view
            .update(cx, cardsim_gui_records::RecordsView::refresh);
    });
    // 表は対戦日時の新しい順なので、IDの大きい順に並ぶ。
    assert_eq!(row_ids(&opened, cx), [ids[3], ids[2], ids[1], ids[0]]);
    // 起点をCPUの記録（ids[2]）にして、その下の2件までを選ぶ。
    opened.click(cx, ids::row(1));
    opened.modifier_click(cx, ids::row(3), shift());
    assert_eq!(selected_ids(&opened, cx), [ids[2], ids[1], ids[0]]);

    let ranked = cardsim_app::RecordFilter::KINDS
        .iter()
        .position(|kind| *kind == MatchKind::Ranked)
        .expect("the list has the ranked kind");
    opened.click(cx, ids::filter_kind(ranked));
    assert_eq!(row_ids(&opened, cx), [ids[1], ids[0]]);
    assert_eq!(
        selected_ids(&opened, cx),
        [ids[1], ids[0]],
        "the records of the other kind are dropped"
    );
    assert_eq!(
        anchor_row(&opened, cx),
        Some(0),
        "the next anchor is the first selected row in the table, not the smallest id"
    );
    assert_eq!(
        cursor_row(&opened, cx),
        Some(0),
        "the moving end is that row"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Shift＋↑↓は、起点からの範囲を1行広げるか縮める。向きを変えると、まず起点へ縮む。
#[gpui_kit::test]
fn shift_up_and_down_extend_and_shrink_the_range_from_the_anchor(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "shift-keys", 4);
    opened.click(cx, ids::row(1));
    assert_eq!(selected_rows(&opened, cx), [1]);

    opened.press(cx, "shift-down");
    assert_eq!(selected_rows(&opened, cx), [1, 2]);
    opened.press(cx, "shift-down");
    assert_eq!(selected_rows(&opened, cx), [1, 2, 3]);
    opened.press(cx, "shift-down");
    assert_eq!(
        selected_rows(&opened, cx),
        [1, 2, 3],
        "the range stops at the last row"
    );
    opened.press(cx, "shift-up");
    assert_eq!(selected_rows(&opened, cx), [1, 2]);
    opened.press(cx, "shift-up");
    assert_eq!(
        selected_rows(&opened, cx),
        [1],
        "the range shrinks to the anchor"
    );
    opened.press(cx, "shift-up");
    assert_eq!(selected_rows(&opened, cx), [0, 1], "the range grows upward");
    opened.press(cx, "shift-down");
    assert_eq!(
        selected_rows(&opened, cx),
        [1],
        "it shrinks back to the anchor"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 修飾なしの↑↓は、動く端から1行動いた行だけを選び、起点もそこへ移す。
#[gpui_kit::test]
fn the_plain_arrow_keys_move_from_the_moving_end(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "arrow-move", 6);
    opened.click(cx, ids::row(0));
    opened.press(cx, "shift-down");
    opened.press(cx, "shift-down");
    assert_eq!(selected_rows(&opened, cx), [0, 1, 2]);
    assert_eq!(
        cursor_row(&opened, cx),
        Some(2),
        "the moving end is the row below"
    );

    opened.press(cx, "down");
    assert_eq!(
        selected_rows(&opened, cx),
        [3],
        "Down moves from the moving end, not from the anchor"
    );
    assert_eq!(anchor_row(&opened, cx), Some(3), "the anchor follows");
    assert_eq!(cursor_row(&opened, cx), Some(3));

    opened.press(cx, "down");
    assert_eq!(selected_rows(&opened, cx), [4]);
    opened.press(cx, "up");
    assert_eq!(selected_rows(&opened, cx), [3]);

    // 先頭より上へは動かない。
    opened.press(cx, "up");
    opened.press(cx, "up");
    opened.press(cx, "up");
    assert_eq!(selected_rows(&opened, cx), [0]);
    let _ = std::fs::remove_dir_all(root);
}

/// Shift＋↓で動く端が一覧の外へ出ても、動く端の行が見える所まで一覧が動く。
#[gpui_kit::test]
fn shift_down_scrolls_the_moving_end_into_view(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "shift-scroll", 80);
    opened.resize(cx, 900., 600.);
    opened.click(cx, ids::row(0));
    for _ in 0..40 {
        opened.press(cx, "shift-down");
    }
    assert_eq!(cursor_row(&opened, cx), Some(40));
    // 表のスクロールは次のフレームで効く。描き直して行の要素を探す。
    opened.render(cx);
    opened.render(cx);
    assert!(
        opened.exists(cx, ids::row(40)),
        "the moving end is drawn after the list scrolls"
    );
    assert!(
        !opened.exists(cx, ids::row(79)),
        "the rows far below the moving end are not drawn"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 2件以上を選んでいると、「記録を開く」は押しても開かない。1件に戻すと開く。
#[gpui_kit::test]
fn the_open_button_is_thin_while_two_or_more_records_are_selected(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "open-thin", 3);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
    assert_eq!(selected_rows(&opened, cx), [0, 1]);

    opened.click(cx, ids::RECORDS_OPEN);
    assert_eq!(
        opened.front(cx),
        ScreenName::Records,
        "two records are not opened"
    );
    opened.modifier_click(cx, ids::row(1), ctrl());
    assert_eq!(selected_rows(&opened, cx), [0]);
    opened.click(cx, ids::RECORDS_OPEN);
    assert_eq!(
        opened.front(cx),
        ScreenName::Play,
        "one selected record opens"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// メニューの「記録を開く」は1件のときだけ、「.kamo に書き出す…」は1件以上のときだけ押せる。
#[gpui_kit::test]
fn the_menu_items_follow_the_number_of_selected_records(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "menu-items", 3);
    let enabled = |cx: &mut TestAppContext, wanted: &str| -> bool {
        let menus = cx.update(|cx| opened.view.read(cx).menus(cx));
        let (_, own) = menus.own.expect("the records menu");
        menus
            .file
            .iter()
            .chain(own.iter())
            .find_map(|item| match item {
                MenuItem::Action { label, enabled, .. } if label == wanted => Some(*enabled),
                _ => None,
            })
            .unwrap_or_else(|| panic!("the menu has {wanted}"))
    };

    opened.click(cx, ids::row(0));
    assert!(enabled(cx, "記録を開く"), "one record opens");
    assert!(enabled(cx, ".kamo に書き出す…"), "one record exports");

    opened.modifier_click(cx, ids::row(1), shift());
    assert_eq!(selected_rows(&opened, cx), [0, 1]);
    assert!(!enabled(cx, "記録を開く"), "two records do not open");
    assert!(enabled(cx, ".kamo に書き出す…"), "two records export");

    opened.modifier_click(cx, ids::row(0), ctrl());
    opened.modifier_click(cx, ids::row(1), ctrl());
    assert_eq!(selected_rows(&opened, cx), Vec::<usize>::new());
    assert!(!enabled(cx, "記録を開く"), "nothing to open");
    assert!(!enabled(cx, ".kamo に書き出す…"), "nothing to export");
    let _ = std::fs::remove_dir_all(root);
}

/// 動く端がCtrlで外した末尾の行を指しているとき、↓はその行を選ぶ。
#[gpui_kit::test]
fn the_down_key_moves_from_the_cursor_that_a_ctrl_click_removed(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "down-removed", 4);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(3), ctrl());
    opened.modifier_click(cx, ids::row(3), ctrl());
    assert_eq!(selected_rows(&opened, cx), [0]);
    assert_eq!(cursor_row(&opened, cx), Some(3));

    opened.press(cx, "up");
    assert_eq!(
        selected_rows(&opened, cx),
        [2],
        "the key moves from the cursor, not from the one selected row"
    );
    opened.modifier_click(cx, ids::row(3), ctrl());
    opened.modifier_click(cx, ids::row(3), ctrl());
    opened.press(cx, "down");
    assert_eq!(
        selected_rows(&opened, cx),
        [3],
        "the last row is selected even though the cursor is already there"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 修飾キーを押したままの2回目のクリックは、選択を足し引きするだけで記録を開かない。
#[gpui_kit::test]
fn a_double_click_with_a_modifier_does_not_open_the_record(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "modifier-double", 4);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), ctrl());
    opened.modifier_double_click(cx, ids::row(1), ctrl());
    assert_eq!(opened.front(cx), ScreenName::Records, "Ctrl does not open");
    assert_eq!(
        selected_rows(&opened, cx),
        [0],
        "the second Ctrl click removes the row"
    );

    opened.modifier_click(cx, ids::row(2), shift());
    opened.modifier_double_click(cx, ids::row(2), shift());
    assert_eq!(opened.front(cx), ScreenName::Records, "Shift does not open");
    assert_eq!(selected_rows(&opened, cx), [0, 1, 2]);
    let _ = std::fs::remove_dir_all(root);
}
