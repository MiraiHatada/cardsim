//! 記録の画面：一覧・選択・開く・取り込み・帯。

use std::path::PathBuf;
use std::sync::Arc;

use cardsim_app::{RecordId, ScreenName};
use cardsim_gui_frame::{Request, ShowScreen};
use cardsim_gui_records::ids;
use cardsim_kamo::{parse_record, write_record};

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
    cx.update(|cx| opened.view.read(cx).screen())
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

    // 1回のクリックは選ぶだけ。頼みを預けると盤面検証が前に出るので、前にある画面が変わらないことを見る。
    opened.click(cx, ids::row(0));
    assert_eq!(opened.front(cx), ScreenName::Records);
    let selected = cx.update(|cx| opened.view.read(cx).selected());
    assert_eq!(selected, Some(ids[2]), "the largest id is first");
    let view = screen(&opened, cx);
    assert_eq!(view.selected, Some(0));
    let _ = std::fs::remove_dir_all(root);
}

/// Enter は選んだ記録を盤面検証で開く。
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
        common::opened_record(&opened, cx).as_deref(),
        Some("記録 #2"),
        "the selected record is the one that opens"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// ダブルクリックは、その行を選んで盤面検証で開く。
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
    assert_eq!(
        common::opened_record(&opened, cx).as_deref(),
        Some("記録 #2")
    );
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
    assert_eq!(
        common::opened_record(&opened, cx).as_deref(),
        Some("記録 #1")
    );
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
        view.selected,
        Some(2),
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
        band.contains("を開けませんでした"),
        "the band names the failure: {band}"
    );
    assert!(
        band.contains("newer than the card data"),
        "the band has the reason: {band}"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 盤面検証が新しい記録を開くと、前に開けなかった記録の帯は残らない。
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

    // 盤面検証に、保存していない対局を置いてから戻る。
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
            let title = "unsaved".to_string();
            requests.put(
                Request::OpenMatch {
                    game,
                    title,
                    name: None,
                },
                cx,
            );
        });
    });
    assert_eq!(opened.front(cx), ScreenName::Play);
    cx.dispatch_action(opened.handle, ShowScreen(ScreenName::Records));

    // 先頭の行は新しい環境の記録で、開けない。
    opened.click(cx, ids::row(0));
    opened.press(cx, "enter");
    assert!(opened.exists(cx, ids::RECORDS_BAND), "the band is shown");

    // 次は開ける。盤面検証へ移り、帯は残らない。
    opened.click(cx, ids::row(1));
    opened.press(cx, "enter");
    assert_eq!(
        opened.front(cx),
        ScreenName::Play,
        "the record opens in the board screen"
    );
    assert_eq!(
        common::opened_record(&opened, cx).as_deref(),
        Some(format!("記録 #{opened_id}").as_str()),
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
    assert_eq!(view.selected, Some(0), "the imported row is selected");
    let band = view.band.expect("the broken file is reported");
    assert!(
        band.lines.iter().any(|line| line.contains("broken.kamo")),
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
