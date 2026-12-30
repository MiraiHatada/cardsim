//! 記録の「詳細」で欄を直す。画面の操作からDBまでを確かめる。

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use cardsim_app::{MatchKind, PlayerId, Seat, UserStore};
use cardsim_gui_records::{PlayerPick, ids};
use cardsim_kamo::write_record;
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::test::{TestInput, TestWindowExt as _};
use gpui_kit::{AppContext as _, ClipboardItem, ElementInputHandler, Entity};

mod common;

use common::{opened, screen};

/// 名前を付けた記録の、一覧の中の行。
fn row_of(opened: &common::OpenedRecords, cx: &gpui_kit::TestAppContext, name: &str) -> usize {
    screen(opened, cx)
        .rows
        .iter()
        .position(|row| row.name.text == name)
        .unwrap_or_else(|| panic!("the record {name} is listed"))
}

/// 選んでいる記録。
fn selected(
    opened: &common::OpenedRecords,
    cx: &gpui_kit::TestAppContext,
) -> Option<cardsim_app::RecordId> {
    cx.update(|cx| opened.view.read(cx).selected())
}

/// 入力欄をクリックしてフォーカスする。
fn focus_input(
    opened: &common::OpenedRecords,
    cx: &mut gpui_kit::TestAppContext,
    id: &'static str,
) {
    opened.click(cx, id);
}

/// フォーカスしている入力欄へ文字を送る。
fn type_text(opened: &common::OpenedRecords, cx: &mut gpui_kit::TestAppContext, text: &str) {
    cx.update_window(opened.handle, |_, window, cx| window.input(text, cx))
        .expect("the window is open");
    opened.render(cx);
}

/// 名前の入力欄の中身。
fn name_value(opened: &common::OpenedRecords, cx: &gpui_kit::TestAppContext) -> Entity<InputState> {
    cx.update(|cx| opened.view.read(cx).name_input().cloned())
        .expect("the name input exists")
}

/// メモの入力欄の中身。
fn memo_value(
    opened: &common::OpenedRecords,
    cx: &gpui_kit::TestAppContext,
) -> Entity<TextareaState> {
    cx.update(|cx| opened.view.read(cx).memo_input().cloned())
        .expect("the memo input exists")
}

/// DBの記録のメモ。
fn memo_in_store(db: &Path, id: cardsim_app::RecordId) -> String {
    UserStore::open(db)
        .expect("the store opens")
        .record(id)
        .expect("the record reads")
        .expect("the record is stored")
        .entry
        .memo
}

/// DBの記録の名前。
fn name_in_store(db: &Path, id: cardsim_app::RecordId) -> String {
    UserStore::open(db)
        .expect("the store opens")
        .record(id)
        .expect("the record reads")
        .expect("the record is stored")
        .entry
        .name
}

/// DBの記録で、席 `seat` に当てたプレイヤーの名前。
fn player_in_store(db: &Path, id: cardsim_app::RecordId, seat: Seat) -> Option<String> {
    let store = UserStore::open(db).expect("the store opens");
    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    let player = stored.entry.player_ids[seat.index()]?;
    store
        .players()
        .expect("the players read")
        .into_iter()
        .find(|candidate| candidate.id == player)
        .and_then(|candidate| candidate.name)
}

/// 先攻の欄で「自分」を選ぶと、一覧のその行の「自分」の列が「先」になり、選択は同じ記録のまま。
#[gpui_kit::test]
fn picking_the_user_for_the_first_seat_marks_the_row(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, db) = opened(cx, "pick-self");
    let index = row_of(&opened, cx, "B");
    opened.click(cx, ids::row(index));
    let record = records
        .iter()
        .find(|record| record.name == "B")
        .expect("the record is listed")
        .id;
    assert_eq!(selected(&opened, cx), Some(record));

    cx.update_window(opened.handle, |_, window, cx| {
        opened.view.update(cx, |view, cx| {
            view.select_player(Seat::First, PlayerPick::SelfSeat, window, cx);
        });
    })
    .expect("the window is open");
    opened.render(cx);
    assert_eq!(
        selected(&opened, cx),
        Some(record),
        "the selection stays on the same record"
    );
    let view = screen(&opened, cx);
    let row = view
        .rows
        .iter()
        .find(|row| row.id == record)
        .expect("the record is listed");
    assert_eq!(row.own.text, "先", "the first seat is the user");
    assert!(!row.own.muted, "the user seat is known");
    let stored = UserStore::open(&db)
        .expect("the store opens")
        .record(record)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(stored.entry.player_ids, [Some(PlayerId::SELF), None]);
    let _ = std::fs::remove_dir_all(root);
}

/// 名前とメモは、フォーカスが外れたときにも保存する。
#[gpui_kit::test]
fn the_name_and_the_memo_are_saved_when_the_focus_leaves(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, db) = opened(cx, "blur");
    // フォーカスが外れた知らせは、前にあるウィンドウにだけ届く。
    cx.update_window(opened.handle, |_, window, _| window.activate_window())
        .expect("the window is open");
    cx.run_until_parked();
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;
    let name = name_value(&opened, cx);
    focus_input(&opened, cx, ids::RECORDS_NAME_INPUT);
    let _ = cx.update_window(opened.handle, |_, window, cx| {
        name.update(cx, |state, cx| state.select_all(window, cx));
    });
    type_text(&opened, cx, "外して保存");
    focus_input(&opened, cx, ids::RECORDS_MEMO_INPUT);
    assert_eq!(name_in_store(&db, a_id), "外して保存", "the name is saved");

    type_text(&opened, cx, "外して残すメモ");
    focus_input(&opened, cx, ids::RECORDS_NAME_INPUT);
    assert_eq!(
        memo_in_store(&db, a_id),
        "外して残すメモ",
        "the memo is saved"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// デッキを結んだ席は、デッキの欄に名前だけを出し、版の番号は版の欄に出す。
#[gpui_kit::test]
fn the_bound_deck_shows_its_name_and_the_version_apart(cx: &mut gpui_kit::TestAppContext) {
    let cards = common::test_cards();
    let root = common::temp_root("bound-deck");
    let mut store = common::store(&root);
    let record = common::insert(&mut store, &write_record(&common::record(&cards, 7, 5)));
    {
        let entries: [cardsim_app::CardEntry; 0] = [];
        let mut write = store.write().expect("the write starts");
        let deck = write
            .insert_deck(&cardsim_app::NewDeck {
                name: "ランプ",
                class: cardsim_app::Class::Sword,
                format: cardsim_app::Format::rotation(cardsim_app::Environment::new(10, 0)),
                cards: &entries,
            })
            .expect("the deck is inserted");
        write.commit().expect("the write commits");
        let version = store
            .deck(deck)
            .expect("the deck reads")
            .expect("the deck is stored")
            .version_id;
        let mut write = store.write().expect("the write starts");
        write
            .set_record_deck_version(record, Seat::First, Some(version))
            .expect("the deck is bound");
        write.commit().expect("the write commits");
    }
    drop(store);
    let opened = common::open_records(cx, Arc::new(cards), root.join("user").join("cardsim.db"));
    opened.click(cx, ids::row(0));
    let detail = screen(&opened, cx).detail.expect("the record is selected");
    assert_eq!(detail.seats[0].deck.text, "ランプ");
    assert_eq!(detail.seats[0].version_number, Some(1));
    let _ = std::fs::remove_dir_all(root);
}

/// 詳細の「操作」は、`agent` の語ではなく日本語の呼び名を出す。
#[gpui_kit::test]
fn the_agent_row_shows_the_japanese_names(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, _records, _db) = opened(cx, "agent-names");
    opened.click(cx, ids::row(0));
    let detail = screen(&opened, cx).detail.expect("the record is selected");
    assert_eq!(detail.seats[0].agent, "CPU（貪欲）");
    assert_eq!(detail.seats[1].agent, "人間");
    let _ = std::fs::remove_dir_all(root);
}

/// メモを書いている途中で別の行をクリックすると、元の記録にメモが入り、クリックした記録のメモは変わらない。
#[gpui_kit::test]
fn the_memo_goes_to_the_record_where_the_typing_started(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, db) = opened(cx, "memo-switch");
    let a = row_of(&opened, cx, "A");
    let b = row_of(&opened, cx, "B");
    opened.click(cx, ids::row(a));
    focus_input(&opened, cx, ids::RECORDS_MEMO_INPUT);
    type_text(&opened, cx, "A のメモ");
    opened.click(cx, ids::row(b));
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;
    let b_id = records
        .iter()
        .find(|record| record.name == "B")
        .expect("the record is listed")
        .id;
    assert_eq!(
        selected(&opened, cx),
        Some(b_id),
        "the clicked record is selected"
    );
    assert_eq!(
        memo_in_store(&db, a_id),
        "A のメモ",
        "the memo is saved to the record where the typing started"
    );
    assert_eq!(
        memo_in_store(&db, b_id),
        "",
        "the clicked record's memo is unchanged"
    );
    assert_eq!(screen(&opened, cx).detail.expect("a detail").memo, "");
    let _ = std::fs::remove_dir_all(root);
}

/// メモを書いている途中で一覧が読み直されても、書いた文字が残る。
#[gpui_kit::test]
fn a_reload_keeps_the_text_being_written(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, _db) = opened(cx, "memo-reload");
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    focus_input(&opened, cx, ids::RECORDS_MEMO_INPUT);
    type_text(&opened, cx, "書きかけ");
    cx.update(|cx| {
        opened
            .view
            .update(cx, cardsim_gui_records::RecordsView::refresh);
    });
    opened.render(cx);
    let memo = memo_value(&opened, cx);
    let value = cx.update(|cx| memo.read(cx).value().to_string());
    assert_eq!(value, "書きかけ", "the text survives the reload");
    assert_eq!(
        screen(&opened, cx).detail.expect("a detail").memo,
        "",
        "the reload reads the stored memo, not the typed text"
    );
    let _ = records;
    let _ = std::fs::remove_dir_all(root);
}

/// タグの入力欄でEnterを押すと、タグが付き、記録は開かない。書いている間は矢印キーで行が動かない。
#[gpui_kit::test]
fn enter_in_the_tag_input_adds_a_tag_without_opening_the_record(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, db) = opened(cx, "tag-enter");
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    focus_input(&opened, cx, ids::RECORDS_TAG_INPUT);
    type_text(&opened, cx, "大会前");
    let selected_before = selected(&opened, cx);
    opened.press(cx, "down");
    assert_eq!(
        selected(&opened, cx),
        selected_before,
        "the arrows do not move the list while the tag input has the focus"
    );
    opened.press(cx, "enter");
    assert_eq!(
        opened.front(cx),
        cardsim_app::ScreenName::Records,
        "the record does not open"
    );
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;
    let view = screen(&opened, cx);
    let row = view
        .rows
        .iter()
        .find(|row| row.id == a_id)
        .expect("the record is listed");
    assert_eq!(row.tags, "#大会前");
    let stored = UserStore::open(&db)
        .expect("the store opens")
        .record(a_id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(stored.entry.tags, ["大会前"]);
    let _ = std::fs::remove_dir_all(root);
}

/// 空のメモで変換を始めると、変換の途中の文字は保存されない。確定した後に保存される。
#[gpui_kit::test]
fn the_memo_is_not_saved_while_the_ime_is_composing(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, db) = opened(cx, "memo-ime");
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;
    let memo = memo_value(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        let bounds = window.find(ids::RECORDS_MEMO_INPUT).bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, memo), window);
        input.compose_text(None, "にほんご", Some(4..4), cx);
    })
    .expect("the window is open");
    cx.executor().advance_clock(Duration::from_millis(800));
    cx.run_until_parked();
    assert_eq!(
        memo_in_store(&db, a_id),
        "",
        "nothing is saved while composing"
    );
    let memo = memo_value(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        let bounds = window.find(ids::RECORDS_MEMO_INPUT).bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, memo), window);
        input.commit_text("日本語", cx);
    })
    .expect("the window is open");
    cx.executor().advance_clock(Duration::from_millis(800));
    cx.run_until_parked();
    assert_eq!(
        memo_in_store(&db, a_id),
        "日本語",
        "the committed text is saved"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 空のメモに入力して変換中にフォーカスを移すと、画面に見えている文字が保存される。
#[gpui_kit::test]
fn the_memo_is_saved_when_the_focus_leaves_while_composing(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, db) = opened(cx, "memo-ime-blur");
    // フォーカスが外れた知らせは、前にあるウィンドウにだけ届く。
    cx.update_window(opened.handle, |_, window, _| window.activate_window())
        .expect("the window is open");
    cx.run_until_parked();
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;
    let memo = memo_value(&opened, cx);
    focus_input(&opened, cx, ids::RECORDS_MEMO_INPUT);
    cx.update_window(opened.handle, |_, window, cx| {
        let bounds = window.find(ids::RECORDS_MEMO_INPUT).bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, memo), window);
        input.compose_text(None, "にほんご", Some(4..4), cx);
    })
    .expect("the window is open");
    focus_input(&opened, cx, ids::RECORDS_NAME_INPUT);
    assert_eq!(
        memo_in_store(&db, a_id),
        "にほんご",
        "the visible text is saved when the focus leaves"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 変換中に別の記録を選ぶと、フォーカスが外れた通知が届く前でも画面に見えている文字が元の記録に保存される。
#[gpui_kit::test]
fn the_visible_text_of_the_memo_is_saved_to_its_record_when_another_record_is_picked(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (opened, root, records, db) = opened(cx, "memo-ime-switch");
    let a = row_of(&opened, cx, "A");
    let b = row_of(&opened, cx, "B");
    opened.click(cx, ids::row(a));
    let (a_id, b_id) = (
        records
            .iter()
            .find(|record| record.name == "A")
            .expect("the record is listed")
            .id,
        records
            .iter()
            .find(|record| record.name == "B")
            .expect("the record is listed")
            .id,
    );
    focus_input(&opened, cx, ids::RECORDS_MEMO_INPUT);
    // 変換を始める前の文字。0.5秒の保存は走らせない。
    type_text(&opened, cx, "前置き");
    let memo = memo_value(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        let bounds = window.find(ids::RECORDS_MEMO_INPUT).bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, memo), window);
        input.compose_text(None, "にほんご", Some(4..4), cx);
    })
    .expect("the window is open");
    // 0.5秒待たずに、別の記録を選ぶ。
    opened.click(cx, ids::row(b));
    assert_eq!(
        memo_in_store(&db, a_id),
        "前置きにほんご",
        "the visible text is saved to the record where the typing started"
    );
    assert_eq!(
        memo_in_store(&db, b_id),
        "",
        "the clicked record's memo is unchanged"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 変換中に別の画面へ移ると、フォーカスが外れた通知が届く前でも画面に見えている文字が元の記録に保存される。
#[gpui_kit::test]
fn the_visible_text_of_the_memo_is_saved_when_another_screen_comes_to_the_front(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (opened, root, records, db) = opened(cx, "memo-ime-screen");
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;
    focus_input(&opened, cx, ids::RECORDS_MEMO_INPUT);
    type_text(&opened, cx, "前置き");
    let memo = memo_value(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        let bounds = window.find(ids::RECORDS_MEMO_INPUT).bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, memo), window);
        input.compose_text(None, "にほんご", Some(4..4), cx);
    })
    .expect("the window is open");
    // 0.5秒待たずに、画面を移る。
    cx.dispatch_action(
        opened.handle,
        cardsim_gui_frame::ShowScreen(cardsim_app::ScreenName::Play),
    );
    cx.run_until_parked();
    assert_eq!(opened.front(cx), cardsim_app::ScreenName::Play);
    assert_eq!(
        memo_in_store(&db, a_id),
        "前置きにほんご",
        "the visible text is saved to the record where the typing started"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 変換が終わっていなくても、確定していた文字はアプリを終えるときに保存する。
#[gpui_kit::test]
fn the_committed_text_of_the_memo_is_saved_when_the_app_quits(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, db) = opened(cx, "memo-ime-quit");
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;
    focus_input(&opened, cx, ids::RECORDS_MEMO_INPUT);
    // 変換を始める前の文字。0.5秒の保存は走らせない。
    type_text(&opened, cx, "前置き");
    let memo = memo_value(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        let bounds = window.find(ids::RECORDS_MEMO_INPUT).bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, memo), window);
        input.compose_text(None, "にほんご", Some(4..4), cx);
    })
    .expect("the window is open");
    cx.quit();
    assert_eq!(
        memo_in_store(&db, a_id),
        "前置き",
        "the committed text is saved when the app quits"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 変換中にフォーカスを移すと、確定済みの文字と変換中の文字がともに保存される。
#[gpui_kit::test]
fn the_memo_is_saved_when_the_focus_leaves(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, db) = opened(cx, "memo-ime-prefix-blur");
    // フォーカスが外れた知らせは、前にあるウィンドウにだけ届く。
    cx.update_window(opened.handle, |_, window, _| window.activate_window())
        .expect("the window is open");
    cx.run_until_parked();
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;
    focus_input(&opened, cx, ids::RECORDS_MEMO_INPUT);
    // 変換を始める前の文字。0.5秒の保存は走らせない。
    type_text(&opened, cx, "前置き");
    let memo = memo_value(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        let bounds = window.find(ids::RECORDS_MEMO_INPUT).bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, memo), window);
        input.compose_text(None, "にほんご", Some(4..4), cx);
    })
    .expect("the window is open");
    focus_input(&opened, cx, ids::RECORDS_NAME_INPUT);
    assert_eq!(
        memo_in_store(&db, a_id),
        "前置きにほんご",
        "the visible text is saved when the focus leaves"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 名前を書いてEnterを押すと、一覧の行に出て、記録は開かない。Escでは元の名前に戻り、DBも変わらない。
#[gpui_kit::test]
fn the_name_is_saved_on_enter_and_cancelled_on_escape(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, db) = opened(cx, "name-enter");
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;
    let name = name_value(&opened, cx);
    focus_input(&opened, cx, ids::RECORDS_NAME_INPUT);
    let _ = cx.update_window(opened.handle, |_, window, cx| {
        name.update(cx, |state, cx| state.select_all(window, cx));
    });
    type_text(&opened, cx, "決勝 第3ゲーム");
    opened.press(cx, "enter");
    assert_eq!(
        opened.front(cx),
        cardsim_app::ScreenName::Records,
        "Enter in the name input does not open the record"
    );
    assert_eq!(
        name_in_store(&db, a_id),
        "決勝 第3ゲーム",
        "the name is saved"
    );
    let view = screen(&opened, cx);
    assert!(
        view.rows
            .iter()
            .any(|row| row.name.text == "決勝 第3ゲーム"),
        "the row shows the new name"
    );

    // Enterで一覧へフォーカスが戻ったので、もう一度入力欄を押してから打ち直す。
    // Escを押すと、元の名前へ戻り、DBは変わらない。
    focus_input(&opened, cx, ids::RECORDS_NAME_INPUT);
    let _ = cx.update_window(opened.handle, |_, window, cx| {
        name.update(cx, |state, cx| state.select_all(window, cx));
    });
    type_text(&opened, cx, "取り消す名前");
    opened.press(cx, "escape");
    opened.render(cx);
    assert_eq!(
        name_in_store(&db, a_id),
        "決勝 第3ゲーム",
        "the cancelled name is not written"
    );
    let value = cx.update(|cx| name.read(cx).value().to_string());
    assert_eq!(
        value, "決勝 第3ゲーム",
        "the input goes back to the saved name"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 名前・新しいプレイヤーの名前・タグは、変換の途中でないEnterで確定して、一覧へフォーカスを戻す。
#[gpui_kit::test]
fn the_enter_of_a_single_line_field_commits_it_and_returns_the_focus_to_the_list(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (opened, root, records, db) = opened(cx, "enter-focus");
    let records_screen = cardsim_app::ScreenName::Records;
    let play_screen = cardsim_app::ScreenName::Play;
    let a = row_of(&opened, cx, "A");
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;

    // 名前。確定したら一覧にフォーカスが戻るので、次のEnterで記録が開く。
    opened.click(cx, ids::row(a));
    let name = name_value(&opened, cx);
    focus_input(&opened, cx, ids::RECORDS_NAME_INPUT);
    let _ = cx.update_window(opened.handle, |_, window, cx| {
        name.update(cx, |state, cx| state.select_all(window, cx));
    });
    type_text(&opened, cx, "改名");
    opened.press(cx, "enter");
    assert_eq!(name_in_store(&db, a_id), "改名", "the name is saved");
    assert_eq!(
        opened.front(cx),
        records_screen,
        "the first Enter does not open the record"
    );
    opened.press(cx, "enter");
    assert_eq!(
        opened.front(cx),
        play_screen,
        "the focus went back to the list, so the next Enter opens the record"
    );
    opened.press(cx, "ctrl-3");
    assert_eq!(opened.front(cx), records_screen);

    // 新しいプレイヤーの名前。
    opened.click(cx, ids::row(row_of(&opened, cx, "改名")));
    cx.update_window(opened.handle, |_, window, cx| {
        opened.view.update(cx, |view, cx| {
            view.select_player(Seat::First, PlayerPick::NewName, window, cx);
        });
    })
    .expect("the window is open");
    opened.render(cx);
    type_text(&opened, cx, "キュレネ");
    opened.press(cx, "enter");
    assert_eq!(
        player_in_store(&db, a_id, Seat::First).as_deref(),
        Some("キュレネ"),
        "the new player is written to the DB and bound to the first seat"
    );
    opened.press(cx, "enter");
    assert_eq!(
        opened.front(cx),
        play_screen,
        "the focus went back to the list after the new player's name"
    );
    opened.press(cx, "ctrl-3");
    assert_eq!(opened.front(cx), records_screen);

    // タグ。
    opened.click(cx, ids::row(row_of(&opened, cx, "改名")));
    focus_input(&opened, cx, ids::RECORDS_TAG_INPUT);
    type_text(&opened, cx, "大会前");
    opened.press(cx, "enter");
    assert_eq!(
        UserStore::open(&db)
            .expect("the store opens")
            .record(a_id)
            .expect("the record reads")
            .expect("the record is stored")
            .entry
            .tags,
        ["大会前"],
        "the tag is saved"
    );
    opened.press(cx, "enter");
    assert_eq!(
        opened.front(cx),
        play_screen,
        "the focus went back to the list after the tag"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 変換の途中のEnterでは、名前を確定せず、フォーカスも一覧へ動かさない。
#[gpui_kit::test]
fn the_enter_while_composing_a_name_does_not_commit_or_move_the_focus(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (opened, root, records, db) = opened(cx, "name-ime-enter");
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;
    let name = name_value(&opened, cx);
    let _ = cx.update_window(opened.handle, |_, window, cx| {
        name.update(cx, |state, cx| state.set_value(String::new(), window, cx));
    });
    focus_input(&opened, cx, ids::RECORDS_NAME_INPUT);
    cx.update_window(opened.handle, |_, window, cx| {
        let bounds = window.find(ids::RECORDS_NAME_INPUT).bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, name.clone()), window);
        input.compose_text(None, "にほんご", Some(4..4), cx);
    })
    .expect("the window is open");
    opened.press(cx, "enter");
    assert_eq!(
        name_in_store(&db, a_id),
        "A",
        "nothing is saved while composing"
    );
    // フォーカスが一覧へ戻っていれば、次のEnterで記録が開いてしまう。
    opened.press(cx, "enter");
    assert_eq!(
        opened.front(cx),
        cardsim_app::ScreenName::Records,
        "the focus stays in the name input"
    );
    // 変換を確定した後のEnterで保存する。
    cx.update_window(opened.handle, |_, window, cx| {
        let bounds = window.find(ids::RECORDS_NAME_INPUT).bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, name.clone()), window);
        input.commit_text("日本語", cx);
    })
    .expect("the window is open");
    opened.press(cx, "enter");
    assert_eq!(
        name_in_store(&db, a_id),
        "日本語",
        "the committed name is saved"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 名前を保存できなかったら、フォーカスも書いた文字も欄に残る。
#[gpui_kit::test]
fn a_failed_name_save_keeps_the_focus_and_the_text(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, _records, db) = opened(cx, "name-save-failure");
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    let name = name_value(&opened, cx);
    focus_input(&opened, cx, ids::RECORDS_NAME_INPUT);
    let _ = cx.update_window(opened.handle, |_, window, cx| {
        name.update(cx, |state, cx| state.select_all(window, cx));
    });
    type_text(&opened, cx, "保存できない名前");
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
    }
    opened.press(cx, "enter");
    let view = screen(&opened, cx);
    assert!(
        view.band.expect("the failure is reported").lines[0]
            .what
            .contains("を保存できませんでした")
    );
    // フォーカスが欄に残っていれば、書き足した文字が欄に入る。
    type_text(&opened, cx, "!");
    let value = cx.update(|cx| name.read(cx).value().to_string());
    assert_eq!(
        value, "保存できない名前!",
        "the focus and the typed text stay in the field"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 保存に失敗すると、帯に理由が出て、種類は元の値に戻り、メモの文字は残る。
#[gpui_kit::test]
fn a_failed_save_reports_the_reason_and_keeps_the_text(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, db) = opened(cx, "save-failure");
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;
    focus_input(&opened, cx, ids::RECORDS_MEMO_INPUT);
    type_text(&opened, cx, "残すメモ");
    // DBを消して、保存を失敗させる。
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
    }
    cx.update_window(opened.handle, |_, window, cx| {
        opened.view.update(cx, |view, cx| {
            view.save_memo_now(window, cx);
            view.select_kind(MatchKind::Tournament, cx);
        });
    })
    .expect("the window is open");
    opened.render(cx);
    let view = screen(&opened, cx);
    let band = view.band.expect("the failure is reported");
    assert!(
        band.lines[0].what.contains("を保存できませんでした"),
        "{:?}",
        band.lines
    );
    assert!(
        !band.lines[0].why.is_empty(),
        "the reason is shown: {:?}",
        band.lines
    );
    assert_eq!(
        view.detail.expect("a detail").kind,
        MatchKind::Unknown,
        "the kind goes back to the stored value"
    );
    let memo = memo_value(&opened, cx);
    let value = cx.update(|cx| memo.read(cx).value().to_string());
    assert_eq!(value, "残すメモ", "the memo text is kept");
    let _ = a_id;
    let _ = std::fs::remove_dir_all(root);
}

/// 保存に失敗した後、次の機会にもう一度書ける。
#[gpui_kit::test]
fn a_later_save_writes_the_text_that_could_not_be_saved(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, db) = opened(cx, "retry-save");
    let a = row_of(&opened, cx, "A");
    opened.click(cx, ids::row(a));
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;
    let text = UserStore::open(&db)
        .expect("the store opens")
        .record(a_id)
        .expect("the record reads")
        .expect("the record is stored")
        .text;
    focus_input(&opened, cx, ids::RECORDS_MEMO_INPUT);
    type_text(&opened, cx, "あとで書く");
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
    }
    cx.update_window(opened.handle, |_, window, cx| {
        opened
            .view
            .update(cx, |view, cx| view.save_memo_now(window, cx));
    })
    .expect("the window is open");
    // DBをもう一度作り、同じ記録を入れ直してから、同じ文字をもう一度保存する。
    let mut store = UserStore::open(&db).expect("the store opens again");
    let restored = {
        let mut write = store.write().expect("the write starts");
        let id = write.insert_record(&text).expect("the record is restored");
        write.commit().expect("the write commits");
        id
    };
    assert_eq!(
        restored, a_id,
        "the restored record gets the same id in an empty store"
    );
    drop(store);
    cx.update_window(opened.handle, |_, window, cx| {
        opened
            .view
            .update(cx, |view, cx| view.save_memo_now(window, cx));
    })
    .expect("the window is open");
    assert_eq!(
        memo_in_store(&db, a_id),
        "あとで書く",
        "the kept text is written on the next chance"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 「詳細」で直した名前は、その記録を開いている対局検証のタブにすぐ出る。
#[gpui_kit::test]
fn the_name_edited_in_the_detail_reaches_the_open_tab(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, records, db) = opened(cx, "detail-to-tab");
    let b = row_of(&opened, cx, "B");
    opened.click(cx, ids::row(b));
    let b_id = records
        .iter()
        .find(|record| record.name == "B")
        .expect("the record is listed")
        .id;
    opened.press(cx, "enter");
    assert_eq!(opened.front(cx), cardsim_app::ScreenName::Play);
    opened.press(cx, "ctrl-3");
    assert_eq!(opened.front(cx), cardsim_app::ScreenName::Records);
    opened.click(cx, ids::row(b));
    let name = name_value(&opened, cx);
    focus_input(&opened, cx, ids::RECORDS_NAME_INPUT);
    let _ = cx.update_window(opened.handle, |_, window, cx| {
        name.update(cx, |state, cx| state.select_all(window, cx));
    });
    type_text(&opened, cx, "詳細で付けた名前");
    opened.press(cx, "enter");
    assert_eq!(name_in_store(&db, b_id), "詳細で付けた名前");
    let play = cx
        .update(|cx| common::play(&opened.shell, cx))
        .expect("the tab is open");
    let view_name = cx.update(|cx| play.read(cx).name().map(str::to_string));
    assert_eq!(view_name.as_deref(), Some("詳細で付けた名前"));
    opened.press(cx, "ctrl-1");
    let label = cx
        .update_window(opened.handle, |_, window, _| {
            window
                .find(cardsim_gui_play::ids::play_doc_tab(0))
                .label()
                .map(str::to_string)
        })
        .expect("the window is open");
    assert_eq!(
        label.as_deref(),
        Some("詳細で付けた名前"),
        "the open tab takes the name right away"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 記録名とタグの入力欄に複数行を貼り付けると、改行が空白に置き換わって保存される。
#[gpui_kit::test]
fn pasting_multiple_lines_into_single_line_fields_turns_line_breaks_into_spaces(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (opened, root, records, db) = opened(cx, "paste-lines");
    let a = row_of(&opened, cx, "A");
    let a_id = records
        .iter()
        .find(|record| record.name == "A")
        .expect("the record is listed")
        .id;

    opened.click(cx, ids::row(a));
    let name = name_value(&opened, cx);
    focus_input(&opened, cx, ids::RECORDS_NAME_INPUT);
    let _ = cx.update_window(opened.handle, |_, window, cx| {
        name.update(cx, |state, cx| state.select_all(window, cx));
    });
    cx.write_to_clipboard(ClipboardItem::new_string(
        "final\nsecond\r\ngame".to_string(),
    ));
    opened.press(cx, "ctrl-v");
    opened.press(cx, "enter");
    assert_eq!(
        name_in_store(&db, a_id),
        "final second game",
        "each line break in the pasted name is a space"
    );

    focus_input(&opened, cx, ids::RECORDS_TAG_INPUT);
    cx.write_to_clipboard(ClipboardItem::new_string("cup\nafternoon".to_string()));
    opened.press(cx, "ctrl-v");
    opened.press(cx, "enter");
    let stored = UserStore::open(&db)
        .expect("the store opens")
        .record(a_id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(
        stored.entry.tags,
        ["cup afternoon"],
        "the line break in the pasted tag is a space"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 先攻に「ランプ」の古い版を割り当てた記録を一覧で選ぶ。先攻で選べるデッキは「ランプ」と「進化」。
fn opened_with_an_old_version(
    cx: &mut gpui_kit::TestAppContext,
    name: &str,
) -> (
    common::OpenedRecords,
    std::path::PathBuf,
    cardsim_app::RecordId,
    [(cardsim_app::DeckId, [cardsim_app::DeckVersionId; 2]); 2],
) {
    let cards = common::test_cards();
    let root = common::temp_root(name);
    let mut store = common::store(&root);
    let record = common::insert(&mut store, &write_record(&common::record(&cards, 7, 5)));
    let decks = ["ランプ", "進化"].map(|name| common::add_deck_with_two_versions(&mut store, name));
    let mut write = store.write().expect("the write starts");
    write
        .set_record_deck_version(record, Seat::First, Some(decks[0].1[0]))
        .expect("the old version is bound");
    write.commit().expect("the write commits");
    drop(store);
    let opened = common::open_records(cx, Arc::new(cards), root.join("user").join("cardsim.db"));
    opened.click(cx, ids::row(0));
    (opened, root, record, decks)
}

/// 先攻のデッキの選択肢を開く。
fn open_deck_field(cx: &mut gpui_kit::TestAppContext, opened: &common::OpenedRecords) {
    opened.click(cx, cardsim_gui_parts::id(ids::seat_deck(0)));
    assert!(
        opened.exists(cx, cardsim_gui_parts::id("popup-menu")),
        "the deck field opens its choices"
    );
}

/// 先攻のデッキの選択肢を開き、`deck` をクリックする。
fn click_deck(
    cx: &mut gpui_kit::TestAppContext,
    opened: &common::OpenedRecords,
    deck: cardsim_app::DeckId,
) {
    open_deck_field(cx, opened);
    opened.click(
        cx,
        ids::select_item(&ids::seat_deck(0), &deck.raw().to_string()),
    );
    assert!(!opened.exists(cx, cardsim_gui_parts::id("popup-menu")));
}

#[gpui_kit::test]
fn enter_on_a_just_opened_deck_field_keeps_the_old_version(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, record, decks) = opened_with_an_old_version(cx, "deck-enter");
    let db = root.join("user").join("cardsim.db");

    open_deck_field(cx, &opened);
    opened.press(cx, "enter");
    assert!(
        !opened.exists(cx, cardsim_gui_parts::id("popup-menu")),
        "the enter reaches the checked item"
    );
    assert_eq!(
        common::deck_versions(&db, record),
        [Some(decks[0].1[0]), None]
    );
    let _ = std::fs::remove_dir_all(root);
}

#[gpui_kit::test]
fn clicking_the_bound_deck_again_keeps_the_old_version(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, record, decks) = opened_with_an_old_version(cx, "deck-same");
    let db = root.join("user").join("cardsim.db");

    click_deck(cx, &opened, decks[0].0);
    assert_eq!(
        common::deck_versions(&db, record),
        [Some(decks[0].1[0]), None]
    );
    let _ = std::fs::remove_dir_all(root);
}

#[gpui_kit::test]
fn choosing_another_deck_binds_its_latest_version(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, record, decks) = opened_with_an_old_version(cx, "deck-other");
    let db = root.join("user").join("cardsim.db");

    click_deck(cx, &opened, decks[1].0);
    assert_eq!(
        common::deck_versions(&db, record),
        [Some(decks[1].1[1]), None]
    );
    let _ = std::fs::remove_dir_all(root);
}
