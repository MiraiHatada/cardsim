#![allow(
    clippy::disallowed_methods,
    reason = "the tests compare the screen with the game and the card data"
)]

//! 記録の画面：一覧・選択・開く・取り込み・帯。

use std::path::PathBuf;
use std::sync::Arc;

use cardsim_app::{RecordId, ScreenName};
use cardsim_gui_frame::{Request, ShowScreen};
use cardsim_gui_records::ids;
use cardsim_kamo::{parse_record, write_record};
use gpui_kit::{point, px};

mod common;

/// 記録を3つ入れたDBで、記録の画面を前に出して開く。
fn opened(
    cx: &mut gpui_kit::TestAppContext,
    name: &str,
) -> (common::OpenedRecords, PathBuf, Vec<RecordId>) {
    let cards = common::test_cards();
    let root = common::temp_root(name);
    let mut store = common::store(&root);
    let text = write_record(&common::record(&cards, 7, 5));
    let ids: Vec<RecordId> = (0..3).map(|_| common::insert(&mut store, &text)).collect();
    drop(store);
    let db = root.join("user").join("cardsim.db");
    let opened = common::open_records(cx, Arc::new(cards), db);
    (opened, root, ids)
}

/// `opened` が入れるのと同じ対局の原文で、結果だけを `result` に替えたもの。
fn record_with_result(cards: &cardsim_app::Cards, result: &str) -> String {
    let text = write_record(&common::record(cards, 7, 5));
    text.replace("result unfinished", &format!("result {result}"))
}

/// 画面の表示データ。
fn screen(
    opened: &common::OpenedRecords,
    cx: &gpui_kit::TestAppContext,
) -> cardsim_gui_records::RecordsScreen {
    cx.update(|cx| opened.view.read(cx).screen(cx))
}

/// 選んでいる記録。
fn selected(opened: &common::OpenedRecords, cx: &gpui_kit::TestAppContext) -> Option<RecordId> {
    cx.update(|cx| opened.view.read(cx).selected())
}

/// 記録の画面が前にあり、件数が合う。1回のクリックは選ぶだけで、何も預けない。
#[gpui_kit::test]
fn a_click_selects_only_and_the_count_is_shown(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, ids) = opened(cx, "select");
    assert_eq!(opened.front(cx), ScreenName::Records);
    let view = screen(&opened, cx);
    assert_eq!(view.rows.len(), 3);
    assert_eq!(view.count, "記録 3件");
    let count = opened
        .label(cx, ids::RECORDS_COUNT)
        .expect("the count is labelled");
    assert_eq!(count, "記録 3件");

    // 1回のクリックは選ぶだけ。頼みを預けると対局検証が前に出るので、前にある画面が変わらないことを見る。
    opened.click(cx, ids::row(0));
    assert_eq!(opened.front(cx), ScreenName::Records);
    let selected = cx.update(|cx| opened.view.read(cx).selected());
    assert_eq!(selected, Some(ids[2]), "the largest id is first");
    let view = screen(&opened, cx);
    assert_eq!(view.selected_rows, [0]);
    let _ = std::fs::remove_dir_all(root);
}

/// Enter は選んだ記録を対局検証で開く。
#[gpui_kit::test]
fn enter_opens_the_selected_record_in_the_play_screen(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, ids) = opened(cx, "enter");
    opened.click(cx, ids::row(1));
    let selected = cx.update(|cx| opened.view.read(cx).selected());
    assert_eq!(selected, Some(ids[1]));
    opened.press(cx, "enter");
    assert_eq!(opened.front(cx), ScreenName::Play, "the record opens");
    let play = cx.update(|cx| common::play(&opened.shell, cx));
    let has_game = play.is_some_and(|play| cx.update(|cx| play.read(cx).screen().is_some()));
    assert!(has_game, "the play screen shows the opened record");
    assert_eq!(
        common::opened_record(&opened, cx),
        Some(ids[1]),
        "the selected record is the one that opens"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// ダブルクリックは、その行を選んで対局検証で開く。
#[gpui_kit::test]
fn a_double_click_opens_the_record_under_the_pointer(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, ids) = opened(cx, "double-click");
    // 選んでいない行でも、ダブルクリックだけで選んで開く。
    opened.double_click(cx, ids::row(1));
    let selected = cx.update(|cx| opened.view.read(cx).selected());
    assert_eq!(selected, Some(ids[1]), "the double-clicked row is selected");
    assert_eq!(opened.front(cx), ScreenName::Play, "the record opens");
    let play = cx.update(|cx| common::play(&opened.shell, cx));
    let has_game = play.is_some_and(|play| cx.update(|cx| play.read(cx).screen().is_some()));
    assert!(has_game, "the play screen shows the opened record");
    assert_eq!(common::opened_record(&opened, cx), Some(ids[1]));
    let _ = std::fs::remove_dir_all(root);
}

/// ツールバーの「記録を開く」も、選んだ記録を開く。
#[gpui_kit::test]
fn the_toolbar_opens_the_selected_record(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, ids) = opened(cx, "button");
    // 選んでいなければ押せない。
    opened.click(cx, ids::RECORDS_OPEN);
    assert_eq!(opened.front(cx), ScreenName::Records);
    opened.click(cx, ids::row(2));
    let selected = cx.update(|cx| opened.view.read(cx).selected());
    assert_eq!(selected, Some(ids[0]));
    opened.click(cx, ids::RECORDS_OPEN);
    assert_eq!(opened.front(cx), ScreenName::Play);
    assert_eq!(common::opened_record(&opened, cx), Some(ids[0]));
    let _ = std::fs::remove_dir_all(root);
}

/// ツールバーの無効なボタンには `disabled` が付く。
#[gpui_kit::test]
fn a_disabled_tool_button_is_marked_in_the_observation(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, _ids) = opened(cx, "tool-disabled");
    // 記録を選んでいないときは「記録を開く」「ごみ箱へ」「書き出す」が無効。取り込みは有効。
    assert_eq!(opened.disabled(cx, ids::RECORDS_OPEN), Some(true));
    assert_eq!(opened.disabled(cx, ids::RECORDS_TRASH), Some(true));
    assert_eq!(opened.disabled(cx, ids::RECORDS_EXPORT), Some(true));
    assert_ne!(opened.disabled(cx, ids::RECORDS_IMPORT), Some(true));

    // 記録を選ぶと `disabled` の印が消える。
    opened.click(cx, ids::row(0));
    assert_ne!(opened.disabled(cx, ids::RECORDS_OPEN), Some(true));
    assert_ne!(opened.disabled(cx, ids::RECORDS_TRASH), Some(true));
    assert_ne!(opened.disabled(cx, ids::RECORDS_EXPORT), Some(true));
    let _ = std::fs::remove_dir_all(root);
}

/// 読み直しで行の位置がずれても、選んでいる記録はIDで覚えたまま。
#[gpui_kit::test]
fn a_reload_keeps_the_selected_record_even_when_its_row_moves(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, ids) = opened(cx, "reload");
    opened.click(cx, ids::row(0));
    let selected = cx.update(|cx| opened.view.read(cx).selected());
    assert_eq!(selected, Some(ids[2]));

    // 新しい記録を2つ取り込むと、先頭に並び、選んだ記録の行は後ろへずれる。
    // 1つだけのときは新しい行を選ぶので、ここでは2つにして選びを変えない。
    let cards = common::test_cards();
    let first = root.join("new.kamo");
    cardsim_app::write_file(&first, &common::record(&cards, 13, 5)).expect("the record writes");
    let second = root.join("newer.kamo");
    cardsim_app::write_file(&second, &common::record(&cards, 17, 5)).expect("the record writes");
    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.import_paths(&[first, second], cx));
    });
    let view = screen(&opened, cx);
    assert_eq!(view.rows.len(), 5);
    assert_eq!(
        cx.update(|cx| opened.view.read(cx).selected()),
        Some(ids[2]),
        "the selected record is kept by id"
    );
    assert!(
        opened.is_selected(cx, ids::row(2)),
        "the same row stays selected"
    );
    assert!(
        !opened.is_selected(cx, ids::row(0)),
        "the new row is not selected"
    );
    assert_eq!(
        view.selected_rows,
        [2],
        "the selected record's row stays selected"
    );
    assert_eq!(
        view.rows.iter().position(|row| row.id == ids[2]),
        Some(2),
        "the selected record moved down two rows"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 開けない記録では画面が移らず、帯に理由が出る。
#[gpui_kit::test]
fn a_record_that_does_not_open_stays_on_the_records_screen_with_the_reason(
    cx: &mut gpui_kit::TestAppContext,
) {
    let cards = common::test_cards();
    let root = common::temp_root("open-failure");
    let mut store = common::store(&root);
    let record = common::record(&cards, 7, 5);
    let text = write_record(&record);
    common::insert(&mut store, &text);
    // カードデータより新しい環境の記録は開けない。
    let played = record.format.value.environment;
    let newer = text.replace(
        &format!(
            "format rotation environment:{}.{}",
            played.card_set.number(),
            played.revision
        ),
        "format rotation environment:99.0",
    );
    let newer = write_record(&parse_record(&newer).expect("the record reads"));
    let bad = common::insert(&mut store, &newer);
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_name(bad, "決勝 第3ゲーム")
            .expect("the name is written");
        write.commit().expect("the write commits");
    }
    drop(store);
    let opened = common::open_records(cx, Arc::new(cards), root.join("user").join("cardsim.db"));
    // 新しいIDの記録が先頭に来る。
    let row = {
        let view = screen(&opened, cx);
        view.rows
            .iter()
            .position(|row| row.id == bad)
            .expect("the bad record is listed")
    };
    opened.click(cx, ids::row(row));
    let selected = cx.update(|cx| opened.view.read(cx).selected());
    assert_eq!(selected, Some(bad));
    opened.press(cx, "enter");
    assert_eq!(
        opened.front(cx),
        ScreenName::Records,
        "the screen does not move"
    );
    let view = screen(&opened, cx);
    assert!(view.band.is_some(), "the band is kept in the screen data");
    assert!(opened.exists(cx, ids::RECORDS_BAND), "the band is shown");
    let band = opened
        .label(cx, ids::RECORDS_BAND)
        .expect("the band is labelled");
    assert!(
        band.contains("決勝 第3ゲーム を開けませんでした"),
        "the band names the record by its name: {band}"
    );
    assert!(
        band.contains("newer than the card data"),
        "the band has the reason: {band}"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 対局検証が新しい記録を開くと、前に開けなかった記録の帯は残らない。
#[gpui_kit::test]
fn an_opened_record_clears_the_band_of_an_earlier_failure(cx: &mut gpui_kit::TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let root = common::temp_root("refused");
    let mut store = common::store(&root);
    let record = common::record(&cards, 7, 5);
    let text = write_record(&record);
    let opened_id = common::insert(&mut store, &text);
    let played = record.format.value.environment;
    let newer = text.replace(
        &format!(
            "format rotation environment:{}.{}",
            played.card_set.number(),
            played.revision
        ),
        "format rotation environment:99.0",
    );
    common::insert(&mut store, &newer);
    drop(store);
    let opened = common::open_records(cx, cards.clone(), root.join("user").join("cardsim.db"));

    // 対局検証に、保存していない対局を置いてから戻る。
    let mut game = common::started(&cards, 11);
    let action = *game
        .session()
        .game()
        .legal_actions(cards.db())
        .first()
        .expect("a legal action");
    assert!(game.apply(action), "the move is applied");
    cx.update(|cx| {
        opened.requests.update(cx, |requests, cx| {
            requests.put(Request::OpenMatch { game, name: None }, cx);
        });
    });
    assert_eq!(opened.front(cx), ScreenName::Play);
    cx.dispatch_action(opened.handle, ShowScreen(ScreenName::Records));

    // 先頭の行は新しい環境の記録で、開けない。
    opened.click(cx, ids::row(0));
    opened.press(cx, "enter");
    assert!(opened.exists(cx, ids::RECORDS_BAND), "the band is shown");

    // 次は開ける。対局検証へ移り、帯は残らない。
    opened.click(cx, ids::row(1));
    opened.press(cx, "enter");
    assert_eq!(
        opened.front(cx),
        ScreenName::Play,
        "the record opens in the board screen"
    );
    assert_eq!(
        common::opened_record(&opened, cx),
        Some(opened_id),
        "the opened record is in front"
    );
    let (count, unsaved) = cx.update(|cx| {
        let tabs = common::tabs(&opened.shell, cx).expect("the play screen is built");
        let tabs = tabs.read(cx);
        (
            tabs.tab_count(),
            tabs.tab_view(0)
                .expect("the game keeps its tab")
                .read(cx)
                .has_unsaved_changes(),
        )
    });
    assert_eq!(count, 2, "the game and the record have their own tabs");
    assert!(unsaved, "the unsaved game stays");
    cx.dispatch_action(opened.handle, ShowScreen(ScreenName::Records));
    assert!(
        !opened.exists(cx, ids::RECORDS_BAND),
        "the band of the other record is gone"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 原文に書かれたプレイヤーの名前を、席ごとに出す。
/// どの席が自分か決まらない行は「自分」の列が「×」で、勝敗に色を付けない。
#[gpui_kit::test]
fn a_row_shows_the_players_of_both_seats_without_a_known_self_seat(
    cx: &mut gpui_kit::TestAppContext,
) {
    let cards = common::test_cards();
    let root = common::temp_root("no-self-seat");
    let mut store = common::store(&root);
    let text = record_with_result(&cards, "first-wins")
        .replace("seat first player:\"\"", "seat first player:\"mokou\"")
        .replace("seat second player:\"\"", "seat second player:\"apollo\"");
    common::insert(&mut store, &text);
    drop(store);
    let opened = common::open_records(cx, Arc::new(cards), root.join("user").join("cardsim.db"));
    let view = screen(&opened, cx);
    let row = &view.rows[0];
    assert_eq!(row.own.text, "×");
    let seats = row
        .seats
        .each_ref()
        .map(|seat| [&seat.player, &seat.class, &seat.deck].map(|cell| cell.text.as_str()));
    assert_eq!(
        seats,
        [
            ["mokou", "ロイヤル", "test sword"],
            ["apollo", "ドラゴン", "test dragon"]
        ]
    );
    assert_eq!(row.outcome, "先攻の勝ち");
    assert_eq!(row.self_won, None);
    assert!(
        row.text
            .contains("× mokou ロイヤル test sword apollo ドラゴン test dragon 先攻の勝ち"),
        "{}",
        row.text
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 記録の名前は日時の次の欄に出す。
/// 名前が無ければ薄い色の「無題」を表示する。「無題」と名付けた記録には通常の色を使う。
#[gpui_kit::test]
fn a_row_shows_the_name_of_a_record_after_the_time(cx: &mut gpui_kit::TestAppContext) {
    let cards = common::test_cards();
    let root = common::temp_root("row-name");
    let mut store = common::store(&root);
    let text = write_record(&common::record(&cards, 7, 5));
    let named = common::insert(&mut store, &text);
    let unnamed = common::insert(&mut store, &text);
    let named_untitled = common::insert(&mut store, &text);
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_name(named, "決勝 第3ゲーム")
            .expect("the name is written");
        write
            .set_record_name(named_untitled, "無題")
            .expect("the name is written");
        write.commit().expect("the write commits");
    }
    drop(store);
    let opened = common::open_records(cx, Arc::new(cards), root.join("user").join("cardsim.db"));
    let view = screen(&opened, cx);
    assert!(
        view.texts().iter().any(|text| text == "名前"),
        "the list has the name heading"
    );

    let named_row = view
        .rows
        .iter()
        .find(|row| row.id == named)
        .expect("the named record is listed");
    assert_eq!(named_row.name.text, "決勝 第3ゲーム");
    assert!(!named_row.name.muted, "a given name is in the normal color");
    assert!(
        named_row.text.starts_with(&format!(
            "{} {} {}",
            named_row.time.text, named_row.name.text, named_row.kind
        )),
        "the name comes after the time: {}",
        named_row.text
    );
    let index = view
        .rows
        .iter()
        .position(|row| row.id == named)
        .expect("the named record is listed");
    assert!(
        opened
            .label(cx, ids::row(index))
            .is_some_and(|label| label.contains("決勝 第3ゲーム")),
        "the row is read with the name"
    );

    let unnamed_row = view
        .rows
        .iter()
        .find(|row| row.id == unnamed)
        .expect("the unnamed record is listed");
    assert_eq!(unnamed_row.name.text, "無題");
    assert!(unnamed_row.name.muted, "an unnamed record is muted");
    assert!(
        unnamed_row.text.starts_with(&format!(
            "{} {} {}",
            unnamed_row.time.text, unnamed_row.name.text, unnamed_row.kind
        )),
        "the placeholder name comes after the time: {}",
        unnamed_row.text
    );
    let unnamed_index = view
        .rows
        .iter()
        .position(|row| row.id == unnamed)
        .expect("the unnamed record is listed");
    assert!(
        opened
            .label(cx, ids::row(unnamed_index))
            .is_some_and(|label| label.contains("無題")),
        "the row is read with the placeholder name"
    );

    let named_untitled_row = view
        .rows
        .iter()
        .find(|row| row.id == named_untitled)
        .expect("the explicitly untitled record is listed");
    assert_eq!(named_untitled_row.name.text, "無題");
    assert!(
        !named_untitled_row.name.muted,
        "a record named untitled is in the normal color"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 記録が1件も無いときは、一覧の所にその旨を出す。
#[gpui_kit::test]
fn an_empty_store_shows_the_empty_message(cx: &mut gpui_kit::TestAppContext) {
    let cards = common::test_cards();
    let root = common::temp_root("empty");
    drop(common::store(&root));
    let db = root.join("user").join("cardsim.db");
    let opened = common::open_records(cx, Arc::new(cards), db);
    let view = screen(&opened, cx);
    assert!(view.empty, "the list is empty");
    let message = opened
        .label(cx, ids::RECORDS_EMPTY)
        .expect("the empty message is shown");
    assert!(!message.is_empty());
    let _ = std::fs::remove_dir_all(root);
}

/// 一覧を読めないときは、閉じられない帯に「もう一度読む」を出す。
#[gpui_kit::test]
fn an_unreadable_store_shows_a_band_with_a_retry(cx: &mut gpui_kit::TestAppContext) {
    let cards = common::test_cards();
    let root = common::temp_root("unreadable");
    let db = root.join("user").join("cardsim.db");
    std::fs::create_dir_all(db.parent().expect("the user directory")).expect("the user directory");
    // ファイルはあるが、SQLiteのDBとして読めない。
    std::fs::write(&db, b"not a database").expect("the file writes");
    let opened = common::open_records(cx, Arc::new(cards), db);
    let view = screen(&opened, cx);
    let error = view.read_error.expect("the read error is kept");
    assert!(!error.is_empty(), "the reason is shown");
    assert!(
        opened.exists(cx, ids::RECORDS_READ_BAND),
        "the band is shown"
    );
    assert_eq!(
        opened.label(cx, ids::RECORDS_READ_BAND).as_deref(),
        Some(format!("一覧を読めませんでした：{error}").as_str()),
        "the band names the reason"
    );
    assert!(
        !opened.exists(cx, ids::RECORDS_EMPTY),
        "an unreadable list is not called empty"
    );
    assert!(
        opened.exists(cx, ids::RECORDS_RETRY),
        "the retry button is shown"
    );
    assert!(
        !opened.exists(cx, ids::RECORDS_BAND_CLOSE),
        "an unreadable list cannot be closed away"
    );
    // 「もう一度読む」を押しても、まだ読めないので帯は残る。
    opened.click(cx, ids::RECORDS_RETRY);
    assert!(opened.exists(cx, ids::RECORDS_READ_BAND));
    let _ = std::fs::remove_dir_all(root);
}

/// `.kamo` を取り込むと一覧を読み直し、結果をステータスバーと帯に出す（テストは画面の関数を直に呼ぶ）。
#[gpui_kit::test]
fn importing_a_file_reloads_the_list_and_shows_the_result(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, _record_ids) = opened(cx, "import");
    let cards = common::test_cards();
    let path = root.join("new.kamo");
    cardsim_app::write_file(&path, &common::record(&cards, 13, 5)).expect("the record writes");
    let broken = root.join("broken.kamo");
    std::fs::write(&broken, "not a record\n").expect("the file writes");
    // 一時のDBには記録が3つ入っているので、取り込む記録のIDは4。
    let imported = RecordId::new(4);
    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.import_paths(&[path, broken], cx));
    });
    let view = screen(&opened, cx);
    assert_eq!(view.rows.len(), 4, "the good file is imported");
    assert_eq!(view.rows[0].id, imported, "the imported record is first");
    assert_eq!(view.import_result.as_deref(), Some("1件を取り込みました"));
    assert_eq!(
        cx.update(|cx| opened.view.read(cx).selected()),
        Some(imported),
        "the one imported record is selected"
    );
    assert_eq!(view.selected_rows, [0], "the imported row is selected");
    let band = view.band.expect("the broken file is reported");
    assert!(
        band.lines
            .iter()
            .any(|line| line.what.contains("broken.kamo")),
        "{:?}",
        band.lines
    );
    assert!(opened.exists(cx, ids::RECORDS_IMPORTED));

    // 帯を閉じられる。
    opened.click(cx, ids::RECORDS_BAND_CLOSE);
    assert!(!opened.exists(cx, ids::RECORDS_BAND));
    // 次に何か操作すると、取り込みの結果は消える。
    let first = ids::row(3);
    opened.click(cx, first);
    assert_eq!(screen(&opened, cx).import_result, None);
    let _ = std::fs::remove_dir_all(root);
}

/// 取り込めなかったファイルの帯は、ファイル名を1回だけ出し、フォルダのパスを出さない。
/// ×を押すと消える。
#[gpui_kit::test]
fn a_file_with_the_wrong_extension_is_reported_by_name_and_closes(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (opened, root, _record_ids) = opened(cx, "wrong-extension");
    let cards = common::test_cards();
    let path = root.join("qwen.kcpps");
    std::fs::write(&path, write_record(&common::record(&cards, 9, 5))).expect("the record writes");
    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.import_paths(&[path], cx));
    });
    let view = screen(&opened, cx);
    let band = view.band.expect("the refused file is reported");
    assert_eq!(band.lines.len(), 1);
    assert_eq!(band.lines[0].what, "qwen.kcpps を取り込めませんでした");
    assert_eq!(band.lines[0].why, ".kamo のファイルではありません");
    opened.render(cx);
    let label = opened
        .label(cx, ids::RECORDS_BAND)
        .expect("the band is labelled");
    assert_eq!(
        label.matches("qwen.kcpps").count(),
        1,
        "the name is shown once: {label}"
    );
    assert!(
        !label.contains(&root.display().to_string()),
        "the directory is not shown: {label}"
    );
    assert!(opened.exists(cx, ids::RECORDS_BAND_CLOSE));
    opened.click(cx, ids::RECORDS_BAND_CLOSE);
    assert!(!opened.exists(cx, ids::RECORDS_BAND));
    let _ = std::fs::remove_dir_all(root);
}

/// 取り込めなかったファイルが4つ以上なら、3つと「ほかN件」を並べる。
#[gpui_kit::test]
fn more_than_three_import_failures_are_summarized(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, _record_ids) = opened(cx, "many-failures");
    let paths: Vec<PathBuf> = (0..5)
        .map(|index| {
            let path = root.join(format!("broken-{index}.txt"));
            std::fs::write(&path, "not a .kamo file").expect("the file writes");
            path
        })
        .collect();
    cx.update(|cx| {
        opened
            .view
            .update(cx, |view, cx| view.import_paths(&paths, cx));
    });
    let view = screen(&opened, cx);
    let band = view.band.expect("the refused files are reported");
    assert_eq!(band.lines.len(), 4);
    assert_eq!(
        band.lines
            .iter()
            .map(|line| line.what.as_str())
            .collect::<Vec<_>>(),
        [
            "broken-0.txt を取り込めませんでした",
            "broken-1.txt を取り込めませんでした",
            "broken-2.txt を取り込めませんでした",
            "ほか 2件",
        ]
    );
    for line in &band.lines[..3] {
        assert_eq!(line.why, ".kamo のファイルではありません");
    }
    assert!(band.lines[3].why.is_empty());
    opened.render(cx);
    let label = opened
        .label(cx, ids::RECORDS_BAND)
        .expect("the band is labelled");
    assert!(label.contains("ほか 2件"), "{label}");
    let _ = std::fs::remove_dir_all(root);
}

/// 一覧のキーは表が受ける。選択は `RecordId` のまま動き、左右では変わらない。
/// Escで外れ、Enterで開く。画面を移って戻っても、ツールバーを押した後もキーは効く。
#[gpui_kit::test]
fn the_table_keys_move_the_selection_and_enter_opens(cx: &mut gpui_kit::TestAppContext) {
    let (opened, root, ids) = opened(cx, "keys");
    opened.click(cx, ids::row(0));
    assert_eq!(
        selected(&opened, cx),
        Some(ids[2]),
        "a click selects the row"
    );

    opened.press(cx, "down");
    assert_eq!(
        selected(&opened, cx),
        Some(ids[1]),
        "down moves to the next row"
    );
    opened.press(cx, "right");
    assert_eq!(
        selected(&opened, cx),
        Some(ids[1]),
        "right keeps the selection"
    );
    opened.press(cx, "up");
    assert_eq!(
        selected(&opened, cx),
        Some(ids[2]),
        "up moves to the previous row"
    );
    opened.press(cx, "end");
    assert_eq!(
        selected(&opened, cx),
        Some(ids[0]),
        "end moves to the last row"
    );
    opened.press(cx, "home");
    assert_eq!(
        selected(&opened, cx),
        Some(ids[2]),
        "home moves to the first row"
    );
    opened.press(cx, "pagedown");
    assert_eq!(selected(&opened, cx), Some(ids[0]), "pagedown moves down");
    opened.press(cx, "pageup");
    assert_eq!(selected(&opened, cx), Some(ids[2]), "pageup moves up");

    // ツールバーを押した後も、キーは一覧に効く。
    opened.click_at(cx, point(px(700.), px(48.)));
    opened.press(cx, "down");
    assert_eq!(
        selected(&opened, cx),
        Some(ids[1]),
        "the toolbar keeps the keys on the list"
    );

    // Escで選択を外すと、詳細は案内の文に戻る。
    opened.press(cx, "escape");
    assert_eq!(selected(&opened, cx), None, "escape clears the selection");
    assert_eq!(screen(&opened, cx).detail, None);
    assert!(opened.exists(cx, ids::RECORDS_CHOOSE));

    // 選び直して開き、記録の画面へ戻ってもキーは効く。
    opened.click(cx, ids::row(1));
    opened.press(cx, "enter");
    assert_eq!(opened.front(cx), ScreenName::Play, "enter opens the record");
    cx.dispatch_action(opened.handle, ShowScreen(ScreenName::Records));
    opened.render(cx);
    opened.press(cx, "down");
    assert_eq!(
        selected(&opened, cx),
        Some(ids[0]),
        "the keys work after returning to the list"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 記録を開けずに帯が出た後も、キーは一覧に効く。
#[gpui_kit::test]
fn the_keys_work_after_a_record_does_not_open(cx: &mut gpui_kit::TestAppContext) {
    let cards = common::test_cards();
    let root = common::temp_root("keys-after-failure");
    let mut store = common::store(&root);
    let record = common::record(&cards, 7, 5);
    let text = write_record(&record);
    let good = common::insert(&mut store, &text);
    let played = record.format.value.environment;
    let newer = text.replace(
        &format!(
            "format rotation environment:{}.{}",
            played.card_set.number(),
            played.revision
        ),
        "format rotation environment:99.0",
    );
    let bad = common::insert(&mut store, &newer);
    drop(store);
    let opened = common::open_records(cx, Arc::new(cards), root.join("user").join("cardsim.db"));

    opened.click(cx, ids::row(0));
    assert_eq!(selected(&opened, cx), Some(bad));
    opened.press(cx, "enter");
    assert_eq!(opened.front(cx), ScreenName::Records);
    assert!(opened.exists(cx, ids::RECORDS_BAND));

    opened.press(cx, "down");
    assert_eq!(
        selected(&opened, cx),
        Some(good),
        "the keys still move the selection"
    );
    let _ = std::fs::remove_dir_all(root);
}
