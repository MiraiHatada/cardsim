//! 記録の画面のごみ箱：入れる・元に戻す・ダイアログで戻すか完全に削除する。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cardsim_app::{
    CardEntry, Class, DeckId, DeckVersionId, Environment, Format, MenuName, NewDeck, RecordEdit,
    RecordId, ScreenName, Seat, UserStore, edit_record,
};
use cardsim_gui_frame::ids as frame_ids;
use cardsim_gui_frame::{MenuItem, Screen as _};
use cardsim_gui_parts::widgets::confirm::{CONFIRM, CONFIRM_CANCEL, CONFIRM_LOSE};
use cardsim_gui_records::{OpenRecord, OpenTrash, UndoTrash, ids};
use cardsim_kamo::write_record;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Modifiers, ScrollDelta, TestAppContext, point, px};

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

/// 選んでいる記録。表の並びの順。
fn selected(opened: &common::OpenedRecords, cx: &TestAppContext) -> Vec<RecordId> {
    let view = screen(opened, cx);
    view.selected_rows
        .iter()
        .filter_map(|index| view.rows.get(*index))
        .map(|row| row.id)
        .collect()
}

/// 一覧に並ぶ記録。表の並びの順。
fn listed(opened: &common::OpenedRecords, cx: &TestAppContext) -> Vec<RecordId> {
    screen(opened, cx)
        .rows
        .into_iter()
        .map(|row| row.id)
        .collect()
}

/// DBのごみ箱の記録。
fn trashed(root: &Path) -> Vec<RecordId> {
    let store = UserStore::open(&root.join("user").join("cardsim.db")).expect("the store opens");
    store
        .trashed_records()
        .expect("the trash reads")
        .into_iter()
        .map(|entry| entry.id)
        .collect()
}

/// `ids` の記録をごみ箱へ入れる。
fn trash_all(root: &Path, ids: &[RecordId]) {
    let mut store =
        UserStore::open(&root.join("user").join("cardsim.db")).expect("the store opens");
    for id in ids {
        store.trash_record(*id).expect("the record is trashed");
    }
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Default::default()
    }
}

/// 「記録(R)」メニューの「ごみ箱…」からダイアログを開く。
fn open_from_menu(opened: &common::OpenedRecords, cx: &mut TestAppContext) {
    opened.click(cx, cardsim_gui_frame::ids::menu(MenuName::Records));
    cx.update_window(opened.handle, |_, window, cx| {
        window.within("popup-menu").click(3, cx);
    })
    .expect("the window is open");
    opened.render(cx);
}

/// 「編集」の「元に戻す」を選べるか。
fn undo_enabled(opened: &common::OpenedRecords, cx: &TestAppContext) -> bool {
    cx.update(|cx| {
        let menus = opened.view.read(cx).menus(cx);
        matches!(
            menus.edit.first(),
            Some(MenuItem::Action { enabled: true, .. })
        )
    })
}

/// デッキを1つ入れ、そのIDを返す。
fn add_deck(store: &mut UserStore, name: &str, class: Class) -> DeckId {
    let cards: [CardEntry; 0] = [];
    let format = Format::rotation(Environment::new(10, 0));
    let mut write = store.write().expect("the write starts");
    let id = write
        .insert_deck(&NewDeck {
            name,
            class,
            format,
            cards: &cards,
        })
        .expect("the deck is inserted");
    write.commit().expect("the write commits");
    id
}

/// デッキの最新の版。
fn latest_version(store: &UserStore, deck: DeckId) -> DeckVersionId {
    store
        .deck(deck)
        .expect("the deck reads")
        .expect("the deck is stored")
        .version_id
}

/// Delete で選んだ記録がごみ箱へ入り、一覧から消え、次の行が選ばれる。件数はステータスバーに出る。
#[gpui_kit::test]
fn delete_moves_the_chosen_records_to_the_trash_and_selects_the_next_row(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "delete", 4);
    // 表は新しい順。下から2番目と3番目（`ids[1]` と `ids[2]`）を選ぶ。
    opened.click(cx, ids::row(1));
    opened.modifier_click(cx, ids::row(2), shift());
    assert_eq!(selected(&opened, cx), [ids[2], ids[1]]);
    opened.press(cx, "delete");

    assert_eq!(
        listed(&opened, cx),
        [ids[3], ids[0]],
        "the chosen records leave the list"
    );
    assert_eq!(
        cx.update(|cx| opened.view.read(cx).selected()),
        Some(ids[0]),
        "the row after the lowest chosen row is selected"
    );
    assert_eq!(
        opened.label(cx, ids::RECORDS_TRASHED).as_deref(),
        Some("2件をごみ箱へ入れました（Ctrl＋Z で元に戻す）")
    );
    assert_eq!(
        opened.label(cx, ids::RECORDS_COUNT).as_deref(),
        Some("記録 2件")
    );
    let trashed = trashed(&root);
    assert_eq!(trashed.len(), 2, "the records are in the trash");
    assert!(trashed.contains(&ids[1]) && trashed.contains(&ids[2]));

    // いちばん下の行を入れると、その上の行が選ばれる。全部を入れると選ばない。
    opened.click(cx, ids::row(1));
    opened.press(cx, "delete");
    assert_eq!(
        cx.update(|cx| opened.view.read(cx).selected()),
        Some(ids[3]),
        "the row above the lowest row is selected when there is no row below"
    );
    opened.click(cx, ids::row(0));
    opened.press(cx, "delete");
    assert_eq!(
        cx.update(|cx| opened.view.read(cx).selected()),
        None,
        "nothing is selected when the list becomes empty"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// ごみ箱へ入れた直後は Ctrl＋Zで戻せる。戻した記録を選び、2回目は戻せない。
#[gpui_kit::test]
fn undo_brings_the_last_batch_back_and_only_once(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "undo", 4);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
    opened.press(cx, "delete");
    assert_eq!(listed(&opened, cx).len(), 2);
    assert!(undo_enabled(&opened, cx), "the undo item is enabled");

    opened.press(cx, "ctrl-z");
    assert_eq!(listed(&opened, cx).len(), 4, "the records come back");
    assert_eq!(
        selected(&opened, cx),
        [ids[3], ids[2]],
        "the restored records are selected"
    );
    assert!(
        !undo_enabled(&opened, cx),
        "the undo item is thin after the one undo"
    );
    assert!(trashed(&root).is_empty(), "the trash is empty again");

    opened.press(cx, "ctrl-z");
    assert_eq!(listed(&opened, cx).len(), 4, "a second undo does nothing");
    assert_eq!(selected(&opened, cx), [ids[3], ids[2]]);
    let _ = std::fs::remove_dir_all(root);
}

/// ツールバーとまとめて直す欄からも入る。選んでいなければ薄く、押しても入らない。
#[gpui_kit::test]
fn the_toolbar_and_the_bulk_pane_put_the_selection_in_the_trash(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "entry-points", 4);
    opened.click(cx, ids::RECORDS_TRASH);
    assert_eq!(
        listed(&opened, cx).len(),
        4,
        "nothing is trashed when empty"
    );

    opened.click(cx, ids::row(0));
    opened.click(cx, ids::RECORDS_TRASH);
    assert_eq!(listed(&opened, cx), [ids[2], ids[1], ids[0]]);
    assert_eq!(trashed(&root), [ids[3]]);

    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
    opened.click(cx, ids::RECORDS_BULK_TRASH);
    assert_eq!(
        listed(&opened, cx),
        [ids[0]],
        "the chosen records are trashed"
    );
    assert_eq!(trashed(&root).len(), 3);
    assert_eq!(
        opened.label(cx, ids::RECORDS_TRASHED).as_deref(),
        Some("2件をごみ箱へ入れました（Ctrl＋Z で元に戻す）")
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 入力欄で Delete を押しても記録はごみ箱に入らず、Ctrl＋Zを押してもごみ箱から戻らない。
#[gpui_kit::test]
fn the_keys_of_a_text_field_do_not_trash_or_restore(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "input-keys", 3);
    opened.click(cx, ids::row(0));
    opened.click(cx, ids::RECORDS_NAME_INPUT);
    // 打った文字が入力欄に入ることで、入力欄にフォーカスがあることを確かめる。
    cx.update_window(opened.handle, |_, window, cx| window.input("x", cx))
        .expect("the window is open");
    opened.render(cx);
    let value = cx
        .update(|cx| {
            opened
                .view
                .read(cx)
                .name_input()
                .map(|input| input.read(cx).value().to_string())
        })
        .expect("the name input exists");
    assert!(value.ends_with('x'), "the input has the focus: {value:?}");

    opened.press(cx, "delete");
    assert_eq!(
        listed(&opened, cx).len(),
        3,
        "Delete in the name field does not trash"
    );

    opened.click(cx, ids::RECORDS_TRASH);
    assert_eq!(trashed(&root), [ids[2]]);
    opened.click(cx, ids::row(0));
    opened.click(cx, ids::RECORDS_NAME_INPUT);
    cx.update_window(opened.handle, |_, window, cx| window.input("y", cx))
        .expect("the window is open");
    opened.press(cx, "ctrl-z");
    assert_eq!(
        trashed(&root),
        [ids[2]],
        "Ctrl+Z in the name field does not undo the trash"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// ダイアログには最後にごみ箱へ入れた記録が先頭に並ぶ。選んだ1件を戻すか、確認してから完全に削除する。
#[gpui_kit::test]
fn the_trash_dialog_restores_or_deletes_one_record(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "dialog", 3);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
    opened.press(cx, "delete");
    let main_selection = selected(&opened, cx);

    // メニューから開き、✕で閉じる。開いたダイアログがキーの宛先になる。
    open_from_menu(&opened, cx);
    assert!(opened.exists(cx, ids::RECORDS_TRASH_DIALOG));
    assert!(
        !undo_enabled(&opened, cx),
        "the undo is thin while the dialog is open"
    );
    opened.click(cx, ids::RECORDS_TRASH_CLOSE);
    assert!(!opened.exists(cx, ids::RECORDS_TRASH_DIALOG));

    cx.dispatch_action(opened.handle, OpenTrash);
    assert!(opened.exists(cx, ids::RECORDS_TRASH_DIALOG));
    let view = screen(&opened, cx);
    let trash = view.trash.as_ref().expect("the dialog data");
    assert_eq!(trash.title, "ごみ箱（記録 2件）");
    assert_eq!(
        trash.rows.iter().map(|row| row.id).collect::<Vec<_>>(),
        [ids[2], ids[1]],
        "the newest trashed is first"
    );

    // 選んでいなければ戻すことも消すこともできない。
    opened.click(cx, ids::RECORDS_TRASH_RESTORE);
    assert_eq!(trashed(&root).len(), 2);

    opened.click(cx, ids::trash_row(0));
    opened.click(cx, ids::RECORDS_TRASH_RESTORE);
    assert_eq!(trashed(&root), [ids[1]]);
    assert_eq!(listed(&opened, cx).len(), 2, "the record comes back");
    assert_eq!(
        selected(&opened, cx),
        main_selection,
        "the list selection does not change"
    );
    // 開いている間は元から押せないので、閉じてから確かめる。
    opened.click(cx, ids::RECORDS_TRASH_CLOSE);
    assert!(
        !undo_enabled(&opened, cx),
        "restoring in the dialog drops the one undo"
    );
    cx.dispatch_action(opened.handle, OpenTrash);

    // 完全に削除する前に確認する。キャンセルなら何も変わらない。
    opened.click(cx, ids::trash_row(0));
    opened.click(cx, ids::RECORDS_TRASH_DELETE);
    assert!(opened.exists(cx, CONFIRM));
    opened.click(cx, CONFIRM_CANCEL);
    cx.run_until_parked();
    assert_eq!(trashed(&root), [ids[1]]);

    opened.click(cx, ids::RECORDS_TRASH_DELETE);
    assert!(opened.exists(cx, CONFIRM));
    opened.click(cx, CONFIRM_LOSE);
    cx.run_until_parked();
    assert!(trashed(&root).is_empty(), "the record is gone");
    assert!(
        screen(&opened, cx).trash.is_some(),
        "the dialog stays open after the delete"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// ダイアログは後ろの一覧を押せなくし、Esc で閉じる。空にするとごみ箱だけが空になる。
#[gpui_kit::test]
fn the_trash_dialog_blocks_the_list_and_can_be_emptied(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "empty", 4);
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
    opened.click(cx, ids::RECORDS_TRASH);
    assert_eq!(listed(&opened, cx).len(), 2);
    let main_selection = selected(&opened, cx);

    cx.dispatch_action(opened.handle, OpenTrash);
    // 後ろの一覧の行を押しても、一覧の選択は変わらない。
    let behind = opened.bounds(cx, ids::row(1)).center();
    opened.click_at(cx, behind);
    assert_eq!(selected(&opened, cx), main_selection);
    // ダイアログが開いている間は、後ろの一覧を操作しない。
    cx.dispatch_action(opened.handle, cardsim_gui_records::TrashRecords);
    assert_eq!(listed(&opened, cx).len(), 2, "the list behind is untouched");

    opened.press(cx, "escape");
    assert!(
        !opened.exists(cx, ids::RECORDS_TRASH_DIALOG),
        "escape closes"
    );
    assert!(
        undo_enabled(&opened, cx),
        "closing alone does not drop the undo"
    );
    opened.press(cx, "ctrl-z");
    assert_eq!(
        listed(&opened, cx).len(),
        4,
        "the undo still works after close"
    );

    // もう一度2件を入れて、ごみ箱を空にする。
    opened.click(cx, ids::row(0));
    opened.modifier_click(cx, ids::row(1), shift());
    opened.press(cx, "delete");
    cx.dispatch_action(opened.handle, OpenTrash);
    opened.click(cx, ids::RECORDS_TRASH_EMPTY);
    assert!(opened.exists(cx, CONFIRM));
    opened.click(cx, CONFIRM_CANCEL);
    cx.run_until_parked();
    assert_eq!(trashed(&root).len(), 2, "cancel keeps the trash");
    opened.click(cx, ids::RECORDS_TRASH_EMPTY);
    opened.click(cx, CONFIRM_LOSE);
    cx.run_until_parked();
    assert!(trashed(&root).is_empty(), "the trash is emptied");
    assert_eq!(listed(&opened, cx).len(), 2, "the list is unchanged");
    // 開いている間は元から押せないので、閉じてから確かめる。
    opened.press(cx, "escape");
    assert!(!undo_enabled(&opened, cx), "emptying drops the undo");
    let _ = std::fs::remove_dir_all(root);
}

/// ダイアログを開いている間は画面の項目を選べない。別の画面へ移るとダイアログは閉じる。
#[gpui_kit::test]
fn the_trash_dialog_thins_the_screen_menus_and_closes_on_a_screen_move(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "dialog-menus", 3);
    opened.click(cx, ids::row(0));
    opened.press(cx, "delete");
    let screen_menu_enabled = |cx: &TestAppContext| -> Vec<bool> {
        cx.update(|cx| {
            let menus = opened.view.read(cx).menus(cx);
            let flags = |items: &[MenuItem]| -> Vec<bool> {
                items
                    .iter()
                    .filter_map(|item| match item {
                        MenuItem::Action { enabled, .. } => Some(*enabled),
                        MenuItem::Check { .. } | MenuItem::Separator => None,
                    })
                    .collect()
            };
            let mut enabled = flags(&menus.file);
            enabled.extend(flags(&menus.edit));
            if let Some((_, items)) = &menus.own {
                enabled.extend(flags(items));
            }
            enabled
        })
    };
    assert!(
        screen_menu_enabled(cx).iter().all(|enabled| *enabled),
        "the items are enabled before the dialog opens"
    );
    // 「表示」の「絞り込みの欄」は印を付ける項目で、ダイアログの間だけ薄い項目になる。
    let filter_checked = |cx: &TestAppContext| {
        cx.update(|cx| {
            matches!(
                opened.view.read(cx).menus(cx).view.as_slice(),
                [MenuItem::Check { .. }]
            )
        })
    };
    let filter_thin = |cx: &TestAppContext| {
        cx.update(|cx| {
            matches!(
                opened.view.read(cx).menus(cx).view.as_slice(),
                [MenuItem::Action { enabled: false, .. }]
            )
        })
    };
    assert!(filter_checked(cx), "the filter item is a check before");

    cx.dispatch_action(opened.handle, OpenTrash);
    assert!(opened.exists(cx, ids::RECORDS_TRASH_DIALOG));
    assert!(
        screen_menu_enabled(cx).iter().all(|enabled| !enabled),
        "the items are thin while the dialog is open"
    );
    assert!(
        filter_thin(cx),
        "the filter item is thin while the dialog is open"
    );
    assert!(
        !undo_enabled(&opened, cx),
        "the undo is thin while the dialog is open"
    );

    // 左の一覧で画面を移ると閉じ、戻っても開いたままにしない。
    opened.click(cx, frame_ids::nav(ScreenName::Play));
    assert_eq!(opened.front(cx), ScreenName::Play);
    opened.click(cx, frame_ids::nav(ScreenName::Records));
    assert!(
        !opened.exists(cx, ids::RECORDS_TRASH_DIALOG),
        "moving to another screen closes the dialog"
    );
    assert!(
        screen_menu_enabled(cx).iter().all(|enabled| *enabled),
        "the items are enabled after the dialog closes"
    );
    assert!(
        filter_checked(cx),
        "the filter item is a check after the dialog closes"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// ダイアログを開いている間は、「元に戻す」「記録を開く」「絞り込みの欄」のどれも効かない。
#[gpui_kit::test]
fn the_trash_dialog_keeps_the_list_and_the_selection_still(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "dialog-actions", 3);
    opened.click(cx, ids::row(0));
    opened.press(cx, "delete");
    let listed_before = listed(&opened, cx);
    let selection_before = selected(&opened, cx);
    cx.dispatch_action(opened.handle, OpenTrash);

    cx.dispatch_action(opened.handle, UndoTrash);
    assert_eq!(
        listed(&opened, cx),
        listed_before,
        "the undo behind the dialog does nothing"
    );
    assert_eq!(
        selected(&opened, cx),
        selection_before,
        "the undo behind the dialog changes no selection"
    );
    cx.dispatch_action(opened.handle, OpenRecord);
    assert_eq!(
        opened.front(cx),
        ScreenName::Records,
        "the record behind the dialog does not open"
    );
    assert!(
        common::opened_record(&opened, cx).is_none(),
        "no record is opened"
    );
    let filter_open = screen(&opened, cx).filter.open;
    cx.dispatch_action(opened.handle, cardsim_gui_records::ToggleFilter);
    assert_eq!(
        screen(&opened, cx).filter.open,
        filter_open,
        "the filter field behind the dialog does not toggle"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 元に戻せなかったら、戻す対象を残し、メニューも有効のままにする。
#[gpui_kit::test]
fn a_failed_undo_keeps_the_one_undo(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "undo-failure", 2);
    opened.click(cx, ids::row(0));
    opened.press(cx, "delete");
    assert!(undo_enabled(&opened, cx), "the undo is enabled");
    let db = root.join("user").join("cardsim.db");
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
    }
    opened.press(cx, "ctrl-z");
    assert!(
        screen(&opened, cx).band.is_some(),
        "the failure is reported"
    );
    assert!(
        undo_enabled(&opened, cx),
        "the undo item is still enabled after a failed restore"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 結んだデッキがごみ箱にある間は、デッキの名前に印を付け、版の欄を押せなくする。
#[gpui_kit::test]
fn a_deck_in_the_trash_is_marked_and_its_version_cannot_be_chosen(cx: &mut TestAppContext) {
    let cards = common::test_cards();
    let root = common::temp_root("trashed-deck");
    let mut store = common::store(&root);
    let text = write_record(&common::record(&cards, 7, 5));
    let id = common::insert(&mut store, &text);
    let deck = add_deck(&mut store, "古いロイヤル", Class::Sword);
    let version = latest_version(&store, deck);
    edit_record(
        &root.join("user").join("cardsim.db"),
        &cardsim_app::builtin_archetypes(),
        id,
        &RecordEdit::DeckVersion {
            seat: Seat::First,
            version: Some(version),
        },
    )
    .expect("the deck version is bound");
    store.trash_deck(deck).expect("the deck is trashed");
    drop(store);

    let db = root.join("user").join("cardsim.db");
    let opened = common::open_records(cx, Arc::new(cards), db);
    opened.click(cx, ids::row(0));
    let view = screen(&opened, cx);
    let detail = view.detail.expect("the detail is shown");
    assert_eq!(
        detail.seats[0].deck.text, "古いロイヤル（ごみ箱）",
        "the deck says it is in the trash"
    );
    assert!(detail.seats[0].deck_trashed);
    opened.click(cx, ids::seat_version(0));
    assert!(
        !opened.exists(cx, cardsim_gui_parts::id("popup-menu")),
        "the version field opens no choices"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// メニューの「ごみ箱へ」は、何も選んでいなければ押せず、選ぶと押せる。
#[gpui_kit::test]
fn the_records_menu_offers_the_trash_only_with_a_selection(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "menu", 2);
    let enabled = |cx: &TestAppContext| {
        cx.update(|cx| {
            let menus = opened.view.read(cx).menus(cx);
            let Some((_, items)) = &menus.own else {
                return false;
            };
            matches!(items.get(1), Some(MenuItem::Action { enabled: true, .. }))
        })
    };
    assert!(!enabled(cx));
    opened.click(cx, ids::row(0));
    assert!(enabled(cx));
    let _ = std::fs::remove_dir_all(root);
}

/// ごみ箱の記録が多いときは、見出しを残したまま行だけが縦に流れ、最後の行まで選べる。
/// 下のボタンはウィンドウの中に残る。
#[gpui_kit::test]
fn a_long_trash_scrolls_to_its_last_row_and_keeps_the_buttons_in_the_window(
    cx: &mut TestAppContext,
) {
    let (opened, root, ids) = opened(cx, "long-trash", 60);
    trash_all(&root, &ids);
    opened.resize(cx, 1400., 800.);
    cx.dispatch_action(opened.handle, OpenTrash);
    assert!(opened.exists(cx, ids::RECORDS_TRASH_DIALOG));

    let head_before = opened.bounds(cx, ids::RECORDS_TRASH_HEAD);
    let last_before = opened.bounds(cx, ids::trash_row(59));
    assert!(
        last_before.origin.y > px(800.),
        "the last row starts below the window: {}",
        last_before.origin.y.as_f32()
    );
    let box_bounds = opened.bounds(cx, ids::RECORDS_TRASH_BOX);
    assert!(
        box_bounds.origin.y >= px(0.) && box_bounds.origin.y + box_bounds.size.height <= px(800.),
        "the box stays in the window: {box_bounds:?}"
    );
    for id in [
        ids::RECORDS_TRASH_RESTORE,
        ids::RECORDS_TRASH_DELETE,
        ids::RECORDS_TRASH_EMPTY,
        ids::RECORDS_TRASH_DONE,
        ids::RECORDS_TRASH_CLOSE,
    ] {
        let bounds = opened.bounds(cx, id);
        assert!(
            bounds.origin.y >= px(0.) && bounds.origin.y + bounds.size.height <= px(800.),
            "the control stays in the window: {bounds:?}"
        );
    }

    opened.scroll(
        cx,
        ids::RECORDS_TRASH_ROWS,
        ScrollDelta::Pixels(point(px(0.), px(-2000.))),
    );
    cx.run_until_parked();
    opened.render(cx);
    let head_after = opened.bounds(cx, ids::RECORDS_TRASH_HEAD);
    assert_eq!(
        head_after.origin, head_before.origin,
        "the header does not flow with the rows"
    );
    let last = opened.bounds(cx, ids::trash_row(59));
    let done = opened.bounds(cx, ids::RECORDS_TRASH_DONE);
    assert!(
        last.origin.y >= head_after.origin.y + head_after.size.height,
        "the scrolled rows stay under the header: {last:?} / {head_after:?}"
    );
    assert!(
        last.origin.y + last.size.height <= done.origin.y,
        "the last row is above the buttons: {last:?} / {done:?}"
    );

    opened.click(cx, ids::trash_row(59));
    assert_eq!(
        screen(&opened, cx)
            .trash
            .expect("the dialog is open")
            .selected,
        Some(59),
        "the last row can be chosen"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 狭いウィンドウでは、箱を画面の領域の幅に収め、表は横に流す。✕と「閉じる」は残る。
#[gpui_kit::test]
fn a_narrow_window_fits_the_trash_dialog_and_scrolls_the_table_sideways(cx: &mut TestAppContext) {
    let (opened, root, ids) = opened(cx, "narrow-trash", 3);
    trash_all(&root, &ids);
    opened.resize(cx, 1000., 800.);
    cx.dispatch_action(opened.handle, OpenTrash);

    let nav = opened.bounds(cx, frame_ids::nav(ScreenName::Records));
    let area_left = nav.origin.x + nav.size.width;
    let area_right = px(1000.);
    let dialog = opened.bounds(cx, ids::RECORDS_TRASH_BOX);
    assert!(
        dialog.origin.x >= area_left && dialog.origin.x + dialog.size.width <= area_right + px(0.5),
        "the box fits the screen: {dialog:?} in {area_left:?}..{area_right:?}"
    );
    for id in [ids::RECORDS_TRASH_CLOSE, ids::RECORDS_TRASH_DONE] {
        let bounds = opened.bounds(cx, id);
        assert!(
            bounds.origin.x >= area_left
                && bounds.origin.x + bounds.size.width <= area_right + px(0.5),
            "the control stays in the screen: {bounds:?}"
        );
        assert!(
            bounds.origin.x >= dialog.origin.x
                && bounds.origin.x + bounds.size.width <= dialog.origin.x + dialog.size.width,
            "the control stays in the box: {bounds:?} in {dialog:?}"
        );
    }

    let head_before = opened.bounds(cx, ids::RECORDS_TRASH_HEAD);
    assert!(
        head_before.size.width > dialog.size.width,
        "the table is wider than the box: {head_before:?} / {dialog:?}"
    );
    // 縦のホイールは行だけを流し、表を横へ流さない。
    opened.scroll(
        cx,
        ids::RECORDS_TRASH_ROWS,
        ScrollDelta::Pixels(point(px(0.), px(-100.))),
    );
    assert_eq!(
        opened.bounds(cx, ids::RECORDS_TRASH_HEAD).origin.x,
        head_before.origin.x,
        "a vertical wheel does not move the table sideways"
    );
    opened.scroll(
        cx,
        ids::RECORDS_TRASH_TABLE,
        ScrollDelta::Pixels(point(px(-300.), px(0.))),
    );
    let head_after = opened.bounds(cx, ids::RECORDS_TRASH_HEAD);
    assert!(
        head_after.origin.x < head_before.origin.x,
        "the table scrolls sideways: {} -> {}",
        head_before.origin.x.as_f32(),
        head_after.origin.x.as_f32()
    );
    let _ = std::fs::remove_dir_all(root);
}

/// ごみ箱のダイアログを開いている間のTabは、ダイアログの中のボタンだけを回る。
/// 上に確認のダイアログを重ねて取り消すと、フォーカスはごみ箱のダイアログへ戻る。
#[gpui_kit::test]
fn tab_stays_in_the_trash_dialog_and_comes_back_after_a_question(cx: &mut TestAppContext) {
    let (opened, root, _ids) = opened(cx, "dialog-tab", 3);
    opened.click(cx, ids::row(0));
    opened.press(cx, "delete");
    cx.dispatch_action(opened.handle, OpenTrash);
    opened.click(cx, ids::trash_row(0));

    let focused = |cx: &mut TestAppContext| -> Vec<&'static str> {
        opened.render(cx);
        cx.update_window(opened.handle, |_, window, _| {
            [
                ids::RECORDS_TRASH_RESTORE,
                ids::RECORDS_TRASH_DELETE,
                ids::RECORDS_TRASH_EMPTY,
                ids::RECORDS_TRASH_DONE,
            ]
            .into_iter()
            .filter(|id| window.find(*id).focused() == Some(true))
            .collect()
        })
        .expect("the window is open")
    };
    let mut visited = Vec::new();
    for _ in 0..8 {
        opened.press(cx, "tab");
        visited.extend(focused(cx));
    }
    let round = [
        ids::RECORDS_TRASH_RESTORE,
        ids::RECORDS_TRASH_DELETE,
        ids::RECORDS_TRASH_EMPTY,
        ids::RECORDS_TRASH_DONE,
    ];
    assert_eq!(
        visited,
        [round, round].concat(),
        "tab goes round the dialog"
    );

    opened.press(cx, "shift-tab");
    opened.press(cx, "shift-tab");
    assert_eq!(focused(cx), [ids::RECORDS_TRASH_DELETE]);
    opened.press(cx, "enter");
    assert!(opened.exists(cx, CONFIRM));
    opened.press(cx, "escape");
    cx.run_until_parked();
    assert!(!opened.exists(cx, CONFIRM));
    assert!(
        opened.exists(cx, ids::RECORDS_TRASH_DIALOG),
        "escape closes only the question"
    );
    assert_eq!(focused(cx), [ids::RECORDS_TRASH_DELETE]);
    assert_eq!(trashed(&root).len(), 1, "nothing is deleted");
    let _ = std::fs::remove_dir_all(root);
}
