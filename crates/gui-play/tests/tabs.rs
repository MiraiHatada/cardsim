#![allow(
    clippy::disallowed_methods,
    reason = "the tests compare the screen with the game and the card data"
)]

//! 対局検証のタブ：記録の出し入れ、新しい対局、後ろのタブのCPU、閉じる前の確認。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cardsim_app::{
    Action, AgentKind, Cards, Match, MenuName, RecordId, ScreenName, Session, StoredDeck, UserStore,
};
use cardsim_gui_board::ids as board_ids;
use cardsim_gui_frame::Request;
use cardsim_gui_parts::widgets::confirm::{CONFIRM_CANCEL, CONFIRM_LOSE, CONFIRM_SAVE};
use cardsim_gui_play::{CloseTab, Gap, PlayOptions, PlayView, ids};
use cardsim_kamo::parse_record;
use gpui_kit::test::{TestInput, TestWindowExt as _};
use gpui_kit::{
    AppContext, ElementInputHandler, Entity, Focusable as _, TestAppContext, point, px,
};

mod common;

use common::{Humans, NORMAL_GAP, click, config, frame, open_setup as open, press, start};

/// ウィンドウを前に出す。フォーカスが外れた知らせは、前にあるウィンドウにだけ届く。
fn activate(opened: &common::OpenedPlay, cx: &mut TestAppContext) {
    cx.update_window(opened.handle, |_, window, _| window.activate_window())
        .expect("the window is open");
    cx.run_until_parked();
    frame(cx, opened.handle);
}

/// 前のタブに文字を打つ。入力欄にフォーカスがあることが前提。
fn type_text(opened: &common::OpenedPlay, cx: &mut TestAppContext, text: &str) {
    frame(cx, opened.handle);
    cx.update_window(opened.handle, |_, window, cx| window.input(text, cx))
        .expect("the window is open");
}

/// 1回の押下と解放を、続けて押した2回目（`click_count` が2）として送る。
fn click_as_second(opened: &common::OpenedPlay, cx: &mut TestAppContext, id: gpui_kit::ElementId) {
    frame(cx, opened.handle);
    cx.update_window(opened.handle, |_, window, cx| {
        common::click_without_rendering_count(window, id, 2, cx);
    })
    .expect("the window is open");
    frame(cx, opened.handle);
}

/// タブのラベル（観測の木の名前）。
fn tab_label(opened: &common::OpenedPlay, cx: &mut TestAppContext, index: usize) -> Option<String> {
    frame(cx, opened.handle);
    cx.update_window(opened.handle, |_, window, _| {
        window
            .find(ids::play_doc_tab(index))
            .label()
            .map(str::to_string)
    })
    .expect("the window is open")
}

/// タブに未保存の印が出ているか。
fn unsaved_mark(opened: &common::OpenedPlay, cx: &mut TestAppContext, index: usize) -> bool {
    frame(cx, opened.handle);
    cx.update_window(opened.handle, |_, window, _| {
        window.try_find(ids::play_doc_tab_unsaved(index)).is_some()
    })
    .expect("the window is open")
}

/// 名前を編集しているか。
fn editing(opened: &common::OpenedPlay, cx: &mut TestAppContext) -> bool {
    frame(cx, opened.handle);
    cx.update_window(opened.handle, |_, window, _| {
        window.try_find(ids::TAB_EDIT).is_some()
    })
    .expect("the window is open")
}

/// 名前の入力欄の中身。
fn input_value(opened: &common::OpenedPlay, cx: &mut TestAppContext) -> String {
    frame(cx, opened.handle);
    cx.update_window(opened.handle, |_, window, _| {
        window
            .find(ids::TAB_EDIT)
            .value()
            .unwrap_or_default()
            .to_string()
    })
    .expect("the window is open")
}

/// 前のタブの名前を、F2で付ける。
fn rename(opened: &common::OpenedPlay, cx: &mut TestAppContext, name: &str) {
    press(opened, cx, "f2");
    type_text(opened, cx, name);
    press(opened, cx, "enter");
    frame(cx, opened.handle);
}

/// DBの記録の名前。
fn stored_name(db: &Path, id: RecordId) -> String {
    UserStore::open(db)
        .expect("the store opens")
        .list_records()
        .expect("the records are listed")
        .into_iter()
        .find(|entry| entry.id == id)
        .expect("the record is in the store")
        .name
}

/// DBの記録のID（最後に保存したもの）。
fn last_record(db: &Path) -> RecordId {
    UserStore::open(db)
        .expect("the store opens")
        .list_records()
        .expect("the records are listed")
        .first()
        .expect("a record is saved")
        .id
}

/// 確認のダイアログが出ているか。
fn asking(opened: &common::OpenedPlay, cx: &mut TestAppContext) -> bool {
    cx.update_window(opened.handle, |_, window, _| window.has_active_prompt())
        .expect("the window is open")
}

/// 前のタブ。
fn front<C: AppContext>(opened: &common::OpenedPlay, cx: &C) -> Entity<PlayView> {
    opened
        .tabs
        .read_with(cx, |tabs, _| tabs.front_view().clone())
}

fn tab_count<C: AppContext>(opened: &common::OpenedPlay, cx: &C) -> usize {
    opened.tabs.read_with(cx, |tabs, _| tabs.tab_count())
}

/// タブの並びの `index` 番目のタブを押す。
fn select_tab(opened: &common::OpenedPlay, cx: &mut TestAppContext, index: usize) {
    click(opened, cx, ids::play_doc_tab(index));
}

/// 両方の席のマリガンを終える。対局に手が入り、保存できるようになる。
fn mulligan(opened: &common::OpenedPlay, cx: &mut TestAppContext) {
    click(opened, cx, ids::play_button(cardsim_app::Button::Mulligan));
    click(opened, cx, ids::play_button(cardsim_app::Button::Mulligan));
    frame(cx, opened.handle);
}

/// 記録を見るだけの対局。1手進んだ記録を持つ。
fn opened_record(cards: Arc<Cards>, seed: u64) -> Match {
    let [first, second] = [common::test_sword(), common::test_dragon()];
    let players = [
        common::player(&first, "human"),
        common::player(&second, "greedy"),
    ];
    let setup = cardsim_app::GameSetup::new(
        seed,
        [first.deck_list().expand(), second.deck_list().expand()],
        players,
    );
    let mut session = Session::start(&cards, setup).expect("valid decks");
    assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
    let record = session.to_record(&cards).expect("the record writes");
    Match::open(cards, &record, "test", 0, AgentKind::Greedy, 1).expect("the record opens")
}

/// 記録を開く頼みを対局検証へ出す。`record` が `Some` なら対局にそのIDを持たせる。
fn put(
    opened: &common::OpenedPlay,
    cx: &mut TestAppContext,
    game: Match,
    record: Option<RecordId>,
) {
    put_with_name(opened, cx, game, record, None);
}

/// DBに保存された名前も添えて、記録を開く頼みを出す。
fn put_with_name(
    opened: &common::OpenedPlay,
    cx: &mut TestAppContext,
    game: Match,
    record: Option<RecordId>,
    name: Option<&str>,
) {
    let game = match record {
        Some(id) => game.with_record(id),
        None => game,
    };
    let requests = opened.requests.clone();
    cx.update(|cx| {
        requests.update(cx, |requests, cx| {
            requests.put(
                Request::OpenMatch {
                    game,
                    name: name.map(str::to_string),
                },
                cx,
            );
        });
    });
}

fn steps<C: AppContext>(view: &Entity<PlayView>, cx: &C) -> usize {
    view.read_with(cx, |view, _| view.session().map_or(0, Session::len))
}

/// 表示している手。
fn position<C: AppContext>(view: &Entity<PlayView>, cx: &C) -> usize {
    view.read_with(cx, |view, _| {
        view.screen().map_or(0, |screen| screen.timeline.current)
    })
}

/// 保存できる版を持つデッキを入れたDB。
fn store_decks(db: &Path) -> Vec<StoredDeck> {
    let mut store = UserStore::open(db).expect("the store opens");
    for file in [common::test_sword(), common::test_dragon()] {
        let cards: Vec<cardsim_app::CardEntry> =
            file.deck.cards.iter().map(|card| card.value).collect();
        let name = file.deck.name().unwrap_or_default();
        let mut write = store.write().expect("the write starts");
        write
            .insert_deck(&cardsim_app::NewDeck {
                name,
                class: file.class(),
                format: cardsim_app::Format::rotation(cardsim_app::Environment::new(10, 0)),
                cards: &cards,
            })
            .expect("the deck is inserted");
        write.commit().expect("the write commits");
    }
    store.list_decks().expect("the decks are listed")
}

fn record_count(db: &Path) -> usize {
    UserStore::open(db)
        .expect("the store opens")
        .list_records()
        .expect("the records are listed")
        .len()
}

/// 一時ディレクトリのDB。
fn temp_db(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("cardsim-play-tabs-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root.join("user").join("cardsim.db")
}

/// 対局の途中で記録を開くとタブが2つになり、戻ると手数も表示位置もそのまま。
#[gpui_kit::test]
fn a_record_opened_during_a_game_keeps_the_game_and_its_position(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards.clone(),
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    // 2手進めて、1手戻した所を見ている。
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");
    press(&opened, cx, "end");
    press(&opened, cx, "left");
    let game = opened.view.clone();
    let (steps_before, position_before) = cx.update(|cx| (steps(&game, cx), position(&game, cx)));
    assert!(steps_before > 1, "the game has moves");
    assert!(position_before > 0);

    put(&opened, cx, opened_record(cards, 7), Some(RecordId::new(7)));
    frame(cx, opened.handle);
    assert_eq!(tab_count(&opened, cx), 2, "the record opens in its own tab");
    assert!(
        cx.update(|cx| front(&opened, cx).read(cx).is_read_only()),
        "the record is in front"
    );

    select_tab(&opened, cx, 0);
    assert_eq!(
        cx.update(|cx| (steps(&game, cx), position(&game, cx))),
        (steps_before, position_before),
        "the game keeps its moves and position"
    );
}

/// 同じ記録をもう一度開くと、タブは増えず、見ていた手の位置のまま前に出る。
#[gpui_kit::test]
fn opening_the_same_record_again_returns_to_its_tab(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards.clone(),
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    let id = RecordId::new(7);
    put(&opened, cx, opened_record(cards.clone(), 7), Some(id));
    frame(cx, opened.handle);
    // 記録のタブで最後の手を見る。
    press(&opened, cx, "end");
    let record_tab = front(&opened, cx);
    let seen = cx.update(|cx| position(&record_tab, cx));
    assert!(seen > 0);
    // 対局のタブへ戻る。
    select_tab(&opened, cx, 0);
    assert!(!cx.update(|cx| front(&opened, cx).read(cx).is_read_only()));

    put(&opened, cx, opened_record(cards, 7), Some(id));
    frame(cx, opened.handle);
    assert_eq!(tab_count(&opened, cx), 2, "the record is not opened twice");
    assert_eq!(
        cx.update(|cx| front(&opened, cx)),
        record_tab,
        "the open record's tab comes to the front"
    );
    assert_eq!(
        cx.update(|cx| position(&record_tab, cx)),
        seen,
        "the step it was showing stays"
    );
}

/// 始める前の画面が前にあるときに記録を開くと、タブは増えない。
#[gpui_kit::test]
fn a_record_opened_before_a_game_reuses_the_setup_tab(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards.clone(),
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    put(&opened, cx, opened_record(cards, 7), Some(RecordId::new(7)));
    frame(cx, opened.handle);
    assert_eq!(
        tab_count(&opened, cx),
        1,
        "the setup tab becomes the record"
    );
    let front = front(&opened, cx);
    assert!(cx.update(|cx| front.read(cx).is_read_only()));
    assert_eq!(
        cx.update(|cx| front.read(cx).record_file_name().map(str::to_string)),
        None
    );
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("無題"));
}

/// 対局の途中の「新しい対局」で、前の対局が消えない。
#[gpui_kit::test]
fn a_new_game_keeps_the_previous_game(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");
    let first = opened.view.clone();
    let first_steps = cx.update(|cx| steps(&first, cx));
    // 「新しい対局」のタブは今の更新を終えてから足すので、更新を分ける（`click` が描き直す）。
    click(&opened, cx, ids::PLAY_NEW.into());
    assert_eq!(tab_count(&opened, cx), 2);
    start(&opened, cx);
    let second = front(&opened, cx);
    assert_ne!(second, first, "the new game is another tab");
    assert!(cx.update(|cx| second.read(cx).session().is_some()));
    assert_eq!(
        cx.update(|cx| steps(&first, cx)),
        first_steps,
        "the previous game is untouched"
    );
}

/// 非公開情報を出しているタブから新しい対局を始めても、相手の手札は伏せたまま。
#[gpui_kit::test]
fn a_new_game_after_showing_hidden_information_starts_hidden(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::First),
        PathBuf::new(),
    );
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::PLAY_TOGGLE_HIDDEN, cx);
    })
    .expect("the window is open");
    assert!(cx.update(|cx| opened.view.read(cx).show_hidden()));

    click(&opened, cx, ids::PLAY_NEW.into());
    start(&opened, cx);
    let game = front(&opened, cx);
    assert!(
        !cx.update(|cx| game.read(cx).show_hidden()),
        "the new tab hides"
    );

    let texts = cx.update(|cx| game.read(cx).screen().expect("a game").texts());
    assert!(
        texts.iter().any(|text| text == "SV:WB"),
        "the opponent hand is a card back in the texts"
    );
    frame(cx, opened.handle);
    let label = cx
        .update_window(opened.handle, |_, window, _| {
            window
                .find(board_ids::mulligan_card(cardsim_app::Seat::Second, 0))
                .label()
                .map(str::to_string)
        })
        .expect("the window is open");
    assert_eq!(
        label.as_deref(),
        Some("SV:WB"),
        "the tree shows a card back"
    );
}

/// CPUの思考中に別のタブへ移ると、選んだ手は元のタブに戻ってから対局に入る。
#[gpui_kit::test]
fn a_move_of_a_background_tab_is_held_until_the_tab_returns(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let mut config = config(Humans::Second);
    config.gap = Gap::Normal;
    let opened = open(cx, cards, common::test_decks(), config, PathBuf::new());
    start(&opened, cx);
    let game = opened.view.clone();
    assert!(
        cx.update(|cx| game.read(cx).thinking()),
        "the mulligan starts"
    );
    // 先攻のCPUのマリガンを終わらせ、後攻の人間のマリガンでCPUの手番にする。
    cx.run_until_parked();
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");
    assert!(
        cx.update(|cx| game.read(cx).thinking()),
        "the first seat starts its turn"
    );

    // タブを後ろに回す。CPUの思考は終わっても、選んだ手は対局に入れない。
    let before = cx.update(|cx| steps(&game, cx));
    click(&opened, cx, ids::PLAY_NEW.into());
    assert_eq!(tab_count(&opened, cx), 2);
    cx.run_until_parked();
    cx.executor().advance_clock(NORMAL_GAP * 10);
    cx.run_until_parked();
    let held = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let view = game.read(cx);
            (
                view.thinking(),
                view.game().is_some_and(Match::has_agent_move),
            )
        })
    };
    assert_eq!(cx.update(|cx| steps(&game, cx)), before);
    assert_eq!(held(cx), (false, true), "the move waits behind");

    // タブに戻ると、保持していた手が対局に入る。
    select_tab(&opened, cx, 0);
    cx.executor().advance_clock(NORMAL_GAP);
    cx.run_until_parked();
    assert!(
        cx.update(|cx| steps(&game, cx)) > before,
        "the game goes on after the return"
    );
}

/// 保存していない対局のタブを閉じると、先に聞く。キャンセルすると残る。
#[gpui_kit::test]
fn closing_an_unsaved_tab_asks_and_cancel_keeps_it(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("cancel");
    let decks = store_decks(&db);
    let opened = open(cx, cards, decks, config(Humans::Both), db);
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");
    assert!(cx.update(|cx| opened.view.read(cx).has_unsaved_changes()));

    click(&opened, cx, ids::play_doc_tab_close(0));
    assert!(asking(&opened, cx), "the question comes first");
    click(&opened, cx, CONFIRM_CANCEL.into());
    cx.run_until_parked();
    assert_eq!(tab_count(&opened, cx), 1, "the tab stays");
    assert!(
        cx.update(|cx| opened.view.read(cx).session().is_some()),
        "the game stays"
    );
    assert!(
        cx.update(|cx| opened.view.read(cx).has_unsaved_changes()),
        "nothing is saved"
    );
}

/// 問いを待つ間に並びが変わっても、閉じるのは番号で覚えたタブ。
#[gpui_kit::test]
fn a_tab_closed_while_asking_is_remembered_by_its_number(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards.clone(),
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    // 左から、見るだけの記録、対局、見るだけの記録。
    put(
        &opened,
        cx,
        opened_record(cards.clone(), 7),
        Some(RecordId::new(7)),
    );
    frame(cx, opened.handle);
    click(&opened, cx, ids::PLAY_NEW.into());
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");
    put(
        &opened,
        cx,
        opened_record(cards.clone(), 8),
        Some(RecordId::new(8)),
    );
    frame(cx, opened.handle);
    assert_eq!(tab_count(&opened, cx), 3);

    // 対局のタブを閉じようとすると聞く。
    click(&opened, cx, ids::play_doc_tab_close(1));
    assert!(asking(&opened, cx));
    // 待つ間に、左の記録のタブが前に出て閉じる。対局のタブの位置が変わる。
    // 画面は問いに覆われて押せないので、操作を記録のタブへ直に送る。
    put(&opened, cx, opened_record(cards, 7), Some(RecordId::new(7)));
    frame(cx, opened.handle);
    let record = front(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        let focus = record.focus_handle(cx);
        focus.dispatch_action(&CloseTab, window, cx);
    })
    .expect("the window is open");
    cx.run_until_parked();
    assert_eq!(tab_count(&opened, cx), 2);
    assert!(asking(&opened, cx), "the question still waits");

    // 答えは、最初に閉じようとした対局のタブに効く。
    click(&opened, cx, CONFIRM_LOSE.into());
    cx.run_until_parked();
    assert_eq!(tab_count(&opened, cx), 1);
    assert!(
        cx.update(|cx| front(&opened, cx).read(cx).is_read_only()),
        "the game is the tab that closed"
    );
}

/// 保存せずに閉じると、対局は消えてDBの記録は増えない。
#[gpui_kit::test]
fn closing_without_saving_removes_the_game_and_adds_no_record(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("without-saving");
    let decks = store_decks(&db);
    let opened = open(cx, cards, decks, config(Humans::Both), db.clone());
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");
    assert!(cx.update(|cx| opened.view.read(cx).has_unsaved_changes()));

    click(&opened, cx, ids::play_doc_tab_close(0));
    click(&opened, cx, CONFIRM_LOSE.into());
    cx.run_until_parked();
    assert_eq!(tab_count(&opened, cx), 1);
    assert!(
        cx.update(|cx| front(&opened, cx).read(cx).is_setup()),
        "the last tab goes back to the screen before a game"
    );
    assert_eq!(record_count(&db), 0, "nothing is saved");
}

/// 保存して閉じると、DBに1件増えてタブは始める前の画面に戻る。
#[gpui_kit::test]
fn closing_after_saving_adds_a_record_and_closes_the_tab(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("save");
    let decks = store_decks(&db);
    let opened = open(cx, cards, decks, config(Humans::Both), db.clone());
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");
    assert!(cx.update(|cx| opened.view.read(cx).has_unsaved_changes()));

    click(&opened, cx, ids::play_doc_tab_close(0));
    click(&opened, cx, CONFIRM_SAVE.into());
    cx.run_until_parked();
    assert_eq!(record_count(&db), 1, "the game is saved once");
    assert_eq!(tab_count(&opened, cx), 1);
    assert!(
        cx.update(|cx| front(&opened, cx).read(cx).is_setup()),
        "the last tab goes back to the screen before a game"
    );
}

/// 保存に失敗したら、タブを閉じない。
#[gpui_kit::test]
fn closing_a_tab_whose_save_fails_keeps_it(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let root = std::env::temp_dir().join(format!(
        "cardsim-play-tabs-{}-save-fails",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    // DBの場所をディレクトリにして、保存を失敗させる。
    std::fs::create_dir_all(&root).expect("a temporary directory");
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        root.clone(),
    );
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");

    click(&opened, cx, ids::play_doc_tab_close(0));
    click(&opened, cx, CONFIRM_SAVE.into());
    cx.run_until_parked();
    assert_eq!(tab_count(&opened, cx), 1);
    assert!(
        cx.update(|cx| front(&opened, cx).read(cx).session().is_some()),
        "the game stays when it cannot be saved"
    );
    assert!(cx.update(|cx| front(&opened, cx).read(cx).has_unsaved_changes()));
    let _ = std::fs::remove_dir_all(root);
}

/// 見るだけの記録と、始める前の画面は、問いを出さずに閉じる。
#[gpui_kit::test]
fn a_record_for_reading_and_the_setup_screen_close_without_asking(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards.clone(),
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    // 始める前の画面を閉じる。
    click(&opened, cx, ids::play_doc_tab_close(0));
    assert!(!asking(&opened, cx), "the setup screen does not ask");
    assert_eq!(tab_count(&opened, cx), 1);

    // 見るだけの記録を閉じる。
    put(&opened, cx, opened_record(cards, 7), Some(RecordId::new(7)));
    frame(cx, opened.handle);
    assert!(cx.update(|cx| front(&opened, cx).read(cx).is_read_only()));
    click(&opened, cx, ids::play_doc_tab_close(0));
    assert!(!asking(&opened, cx), "a read-only record does not ask");
    assert!(cx.update(|cx| front(&opened, cx).read(cx).is_setup()));
}

/// 後ろのタブを閉じても、前のタブは変わらない。
#[gpui_kit::test]
fn closing_a_tab_behind_keeps_the_tab_in_front(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards.clone(),
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    // 始める前の画面のタブが記録になり、記録を2つ足して3つにする。
    put(
        &opened,
        cx,
        opened_record(cards.clone(), 7),
        Some(RecordId::new(7)),
    );
    frame(cx, opened.handle);
    put(
        &opened,
        cx,
        opened_record(cards.clone(), 8),
        Some(RecordId::new(8)),
    );
    frame(cx, opened.handle);
    put(&opened, cx, opened_record(cards, 9), Some(RecordId::new(9)));
    frame(cx, opened.handle);
    assert_eq!(tab_count(&opened, cx), 3);
    let front_before = cx.update(|cx| front(&opened, cx));

    // 前にあるタブより左の記録を閉じる。問いは出ない。
    click(&opened, cx, ids::play_doc_tab_close(0));
    assert!(!asking(&opened, cx), "a record for reading does not ask");
    assert_eq!(tab_count(&opened, cx), 2);
    assert_eq!(
        cx.update(|cx| front(&opened, cx)),
        front_before,
        "the tab in front stays"
    );
}

/// タブを移った後の矢印キーは、前のタブの手だけを動かす。
#[gpui_kit::test]
fn the_arrow_keys_move_only_the_tab_in_front(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");
    let first = opened.view.clone();
    press(&opened, cx, "end");
    let first_position = cx.update(|cx| position(&first, cx));
    assert!(first_position > 0, "the first game has moves");

    // 2つ目の対局のタブを足して始める。
    click(&opened, cx, ids::PLAY_NEW.into());
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");
    press(&opened, cx, "end");
    let second = front(&opened, cx);
    let second_position = cx.update(|cx| position(&second, cx));
    assert!(second_position > 0);

    // 1つ目のタブへ戻って矢印キーを押すと、1つ目だけが動く。
    select_tab(&opened, cx, 0);
    press(&opened, cx, "left");
    let (moved, kept) = cx.update(|cx| (position(&first, cx), position(&second, cx)));
    assert_eq!(moved, first_position - 1, "the tab in front moves");
    assert_eq!(kept, second_position, "the tab behind does not move");
}

/// 画面を移って戻っても、タブはそのまま。
#[gpui_kit::test]
fn the_tabs_stay_when_another_screen_is_in_front(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::PLAY_NEW, cx);
    })
    .expect("the window is open");
    // 更新を分けて、後回しにした「新しい対局」を実行させる。
    frame(cx, opened.handle);
    assert_eq!(tab_count(&opened, cx), 2);
    cx.update_window(opened.handle, |_, window, cx| {
        opened
            .shell
            .update(cx, |shell, cx| shell.show(ScreenName::Records, window, cx));
    })
    .expect("the window is open");
    cx.update_window(opened.handle, |_, window, cx| {
        opened
            .shell
            .update(cx, |shell, cx| shell.show(ScreenName::Play, window, cx));
    })
    .expect("the window is open");
    assert_eq!(tab_count(&opened, cx), 2, "the tabs stay");
    assert!(
        cx.update(|cx| front(&opened, cx).read(cx).is_setup()),
        "the tab in front stays"
    );
}

/// 名前の無いDBの記録は「無題」。未保存の対局と始める前の画面は「新しい対局 (番号)」。
#[gpui_kit::test]
fn the_tab_names_follow_the_content(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards.clone(),
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    frame(cx, opened.handle);
    let label = cx
        .update_window(opened.handle, |_, window, _| {
            window
                .find(ids::play_doc_tab(0))
                .label()
                .map(str::to_string)
        })
        .expect("the window is open");
    assert_eq!(label.as_deref(), Some("新しい対局 (1)"));

    start(&opened, cx);
    frame(cx, opened.handle);
    let label = cx
        .update_window(opened.handle, |_, window, _| {
            window
                .find(ids::play_doc_tab(0))
                .label()
                .map(str::to_string)
        })
        .expect("the window is open");
    assert_eq!(label.as_deref(), Some("新しい対局 (1)"));

    put(&opened, cx, opened_record(cards, 7), Some(RecordId::new(7)));
    frame(cx, opened.handle);
    let label = cx
        .update_window(opened.handle, |_, window, _| {
            window
                .find(ids::play_doc_tab(1))
                .label()
                .map(str::to_string)
        })
        .expect("the window is open");
    assert_eq!(label.as_deref(), Some("無題"));
}

/// タブのラベルは名前だけ。閉じるボタンと足すボタンは、呼び出し側が渡した日本語の語。
/// 保存していない印は、保存していないタブだけに木へ出る。
#[gpui_kit::test]
fn the_tab_labels_and_the_marks_are_what_the_pointer_uses(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    frame(cx, opened.handle);
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("新しい対局 (1)"));
    let (close, add, dot) = cx
        .update_window(opened.handle, |_, window, _| {
            (
                window
                    .find(ids::play_doc_tab_close(0))
                    .label()
                    .map(str::to_string),
                window.find(ids::PLAY_DOC_ADD).label().map(str::to_string),
                window.try_find(ids::play_doc_tab_unsaved(0)).is_some(),
            )
        })
        .expect("the window is open");
    assert_eq!(close.as_deref(), Some("タブを閉じる"));
    assert_eq!(add.as_deref(), Some("新しい対局"));
    assert!(!dot, "the setup screen is saved");

    start(&opened, cx);
    mulligan(&opened, cx);
    frame(cx, opened.handle);
    let (dot, dot_center, close_center) = cx
        .update_window(opened.handle, |_, window, _| {
            (
                window.try_find(ids::play_doc_tab_unsaved(0)).is_some(),
                window.find(ids::play_doc_tab_unsaved(0)).bounds().center(),
                window.find(ids::play_doc_tab_close(0)).bounds().center(),
            )
        })
        .expect("the window is open");
    assert!(dot, "the game has unsaved moves");
    assert_eq!(
        dot_center, close_center,
        "the dot is centered in the close frame, where the cross is drawn"
    );
}

/// 始める前の画面を閉じても、番号は増えない。
#[gpui_kit::test]
fn closing_the_setup_screen_keeps_its_number(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    frame(cx, opened.handle);
    assert_eq!(cx.update(|cx| front(&opened, cx).read(cx).number()), 1);
    click(&opened, cx, ids::play_doc_tab_close(0));
    frame(cx, opened.handle);
    assert_eq!(tab_count(&opened, cx), 1);
    assert_eq!(cx.update(|cx| front(&opened, cx).read(cx).number()), 1);
    click(&opened, cx, ids::play_doc_tab_close(0));
    frame(cx, opened.handle);
    assert_eq!(cx.update(|cx| front(&opened, cx).read(cx).number()), 1);
}

/// 対局のタブを閉じると、次に残る始める前の画面は次の番号になる。閉じた番号は使わない。
#[gpui_kit::test]
fn a_closed_game_gives_the_next_setup_screen_the_next_number(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    mulligan(&opened, cx);
    assert_eq!(cx.update(|cx| front(&opened, cx).read(cx).number()), 1);
    click(&opened, cx, ids::play_doc_tab_close(0));
    assert!(asking(&opened, cx));
    click(&opened, cx, CONFIRM_LOSE.into());
    cx.run_until_parked();
    frame(cx, opened.handle);
    assert!(cx.update(|cx| front(&opened, cx).read(cx).is_setup()));
    assert_eq!(
        cx.update(|cx| front(&opened, cx).read(cx).number()),
        2,
        "the closed number is not reused"
    );

    start(&opened, cx);
    click(&opened, cx, ids::PLAY_NEW.into());
    frame(cx, opened.handle);
    assert_eq!(
        cx.update(|cx| front(&opened, cx).read(cx).number()),
        3,
        "a new game gets the next number"
    );
}

/// 後ろのタブのダブルクリックは、1回目で前に出て、2回目で名前の編集を始める。
#[gpui_kit::test]
fn double_clicking_a_back_tab_brings_it_forward_and_starts_renaming(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    click(&opened, cx, ids::PLAY_NEW.into());
    frame(cx, opened.handle);
    let first = cx.update(|cx| opened.tabs.read(cx).tab_view(0).cloned().unwrap());
    cx.update_window(opened.handle, |_, window, cx| {
        window.double_click(ids::play_doc_tab(0), cx);
    })
    .expect("the window is open");
    frame(cx, opened.handle);
    assert_eq!(cx.update(|cx| front(&opened, cx)), first);
    assert!(editing(&opened, cx), "the second click starts renaming");
    assert_eq!(input_value(&opened, cx), "新しい対局 (1)");
    frame(cx, opened.handle);
    assert!(editing(&opened, cx), "the editing stays on the next frame");
}

/// F2で前のタブの名前を変える。打った文字は名前に入り、非公開情報は変わらない。
#[gpui_kit::test]
fn f2_renames_the_tab_in_front(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    mulligan(&opened, cx);
    click(&opened, cx, ids::play_doc_tab(0));
    press(&opened, cx, "f2");
    assert!(editing(&opened, cx));
    assert_eq!(input_value(&opened, cx), "新しい対局 (1)");
    press(&opened, cx, "h");
    assert_eq!(input_value(&opened, cx), "h");
    assert!(!cx.update(|cx| front(&opened, cx).read(cx).show_hidden()));
    press(&opened, cx, "enter");
    frame(cx, opened.handle);
    assert!(!editing(&opened, cx));
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("h"));
    assert_eq!(
        cx.update(|cx| opened.shell.read(cx).title().to_string()),
        "cardsim 対局検証 — h"
    );
}

/// 「対局」メニューの「名前を変更」でも編集を始める。
#[gpui_kit::test]
fn the_game_menu_renames_the_tab_in_front(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    frame(cx, opened.handle);
    click(&opened, cx, cardsim_gui_frame::ids::menu(MenuName::Game));
    frame(cx, opened.handle);
    // 「名前を変更」はメニューの2番目の項目。メニューの左上から (120, 45) の所にある。
    cx.update_window(opened.handle, |_, window, cx| {
        window.click_at("popup-menu", point(px(120.), px(45.)), cx);
    })
    .expect("the window is open");
    frame(cx, opened.handle);
    assert!(editing(&opened, cx), "the menu item starts renaming");
}

/// 編集中にメニューを開くと、名前が決まり、メニューは開いたまま残る。
#[gpui_kit::test]
fn opening_a_menu_while_renaming_commits_the_name_and_keeps_the_menu(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    activate(&opened, cx);
    for (by_key, name) in [(false, "マウスで開く"), (true, "キーで開く")] {
        press(&opened, cx, "f2");
        type_text(&opened, cx, name);
        if by_key {
            press(&opened, cx, "alt-g");
        } else {
            click(&opened, cx, cardsim_gui_frame::ids::menu(MenuName::Game));
        }
        // フォーカスが外れた知らせは次のフレームで届く。
        for _ in 0..3 {
            frame(cx, opened.handle);
        }
        assert!(!editing(&opened, cx), "{name}: the editing ends");
        assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some(name));
        let (menu, focus_in_tabs) = cx
            .update_window(opened.handle, |_, window, cx| {
                (
                    window.try_find("popup-menu").is_some(),
                    opened.tabs.focus_handle(cx).is_focused(window),
                )
            })
            .expect("the window is open");
        assert!(menu, "{name}: the menu stays open");
        assert!(!focus_in_tabs, "{name}: the menu keeps the focus");
        press(&opened, cx, "escape");
        frame(cx, opened.handle);
    }
}

/// フォーカスを受けない所を押しても、編集は決定で終わる。
#[gpui_kit::test]
fn clicking_a_place_without_focus_commits_the_name(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    activate(&opened, cx);
    press(&opened, cx, "f2");
    type_text(&opened, cx, "並びの空き");
    frame(cx, opened.handle);
    cx.update_window(opened.handle, |_, window, cx| {
        // 「＋」の右は、タブの並びの空いた所。
        let add = window.find(ids::PLAY_DOC_ADD).bounds();
        common::click_position(window, point(add.right() + px(120.), add.center().y), 1, cx);
    })
    .expect("the window is open");
    assert!(!editing(&opened, cx), "the editing ends");
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("並びの空き"));
    press(&opened, cx, "f2");
    assert!(editing(&opened, cx), "the keys of the board work again");
}
/// 編集の間は、対局検証のキーが1つも効かない。終えた後はまた効く。
#[gpui_kit::test]
fn the_board_keys_do_not_work_while_renaming(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("rename-keys");
    let decks = store_decks(&db);
    let opened = open(cx, cards, decks, config(Humans::Both), db.clone());
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");
    press(&opened, cx, "home");
    let position_before = cx.update(|cx| position(&opened.view, cx));
    assert_eq!(position_before, 0);
    let records_before = record_count(&db);

    click(&opened, cx, ids::play_doc_tab(0));
    press(&opened, cx, "f2");
    press(&opened, cx, "h");
    assert_eq!(input_value(&opened, cx), "h");
    press(&opened, cx, "right");
    press(&opened, cx, "home");
    press(&opened, cx, "ctrl-w");
    press(&opened, cx, "ctrl-s");
    frame(cx, opened.handle);
    assert_eq!(
        cx.update(|cx| position(&opened.view, cx)),
        position_before,
        "the arrows and Home do not move the board"
    );
    assert_eq!(tab_count(&opened, cx), 1, "Ctrl+W does not close the tab");
    assert_eq!(record_count(&db), records_before, "Ctrl+S does not save");
    assert!(!cx.update(|cx| opened.view.read(cx).show_hidden()));
    assert!(editing(&opened, cx));

    press(&opened, cx, "escape");
    frame(cx, opened.handle);
    assert!(!editing(&opened, cx));
    press(&opened, cx, "right");
    assert_eq!(
        cx.update(|cx| position(&opened.view, cx)),
        position_before + 1,
        "the keys work again after the editing"
    );
}

/// Enterで決まり、Escで取り消す。取り消した名前は、フォーカスが移っても入らない。
#[gpui_kit::test]
fn enter_commits_the_name_and_escape_cancels_it(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    activate(&opened, cx);
    click(&opened, cx, ids::play_doc_tab(0));
    press(&opened, cx, "f2");
    type_text(&opened, cx, "foo");
    press(&opened, cx, "enter");
    frame(cx, opened.handle);
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("foo"));

    press(&opened, cx, "f2");
    type_text(&opened, cx, "bar");
    press(&opened, cx, "escape");
    frame(cx, opened.handle);
    assert!(!editing(&opened, cx));
    assert_eq!(
        tab_label(&opened, cx, 0).as_deref(),
        Some("foo"),
        "the cancelled name stays out"
    );
    // フォーカスの移動で、取り消した名前が後から入らない。
    click(&opened, cx, ids::PLAY_START.into());
    frame(cx, opened.handle);
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("foo"));
}

/// 別のタブを押すと、名前を決めてから移る。
#[gpui_kit::test]
fn clicking_another_tab_commits_the_name_before_it_moves(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    click(&opened, cx, ids::PLAY_NEW.into());
    frame(cx, opened.handle);
    click(&opened, cx, ids::play_doc_tab(0));
    press(&opened, cx, "f2");
    type_text(&opened, cx, "名前");
    click(&opened, cx, ids::play_doc_tab(1));
    frame(cx, opened.handle);
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("名前"));
    assert!(
        cx.update(|cx| front(&opened, cx).read(cx).is_setup()),
        "the other tab is in front"
    );
}

/// 空にすると元の呼び名（「新しい対局 (1)」）に戻り、変えずに決定しても名前を付けたことにしない。
#[gpui_kit::test]
fn an_empty_name_returns_to_the_default_and_an_unchanged_name_is_not_stored(
    cx: &mut TestAppContext,
) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    click(&opened, cx, ids::play_doc_tab(0));
    press(&opened, cx, "f2");
    press(&opened, cx, "enter");
    frame(cx, opened.handle);
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("新しい対局 (1)"));
    assert_eq!(
        cx.update(|cx| front(&opened, cx).read(cx).name().map(str::to_string)),
        None
    );

    press(&opened, cx, "f2");
    type_text(&opened, cx, "foo");
    press(&opened, cx, "enter");
    frame(cx, opened.handle);
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("foo"));

    press(&opened, cx, "f2");
    press(&opened, cx, "backspace");
    press(&opened, cx, "enter");
    frame(cx, opened.handle);
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("新しい対局 (1)"));
    assert_eq!(
        cx.update(|cx| front(&opened, cx).read(cx).name().map(str::to_string)),
        None
    );
}

/// 「＋」を素早く2回押しても、その場所へ来たタブの編集は始まらない。
#[gpui_kit::test]
fn a_quick_add_does_not_start_renaming(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    mulligan(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::PLAY_DOC_ADD, cx);
    })
    .expect("the window is open");
    frame(cx, opened.handle);
    assert_eq!(tab_count(&opened, cx), 2, "the click adds the setup tab");
    // 「＋」の直後に、その場所へ来たタブを押した1回目が2回目として数えられても、名前の編集は始めない。
    // 最初のクリックは「＋」の上だった。
    click_as_second(&opened, cx, ids::play_doc_tab(1));
    assert!(
        !editing(&opened, cx),
        "the add button does not start renaming"
    );
}

/// 記録のタブの×を素早く2回押しても、その場所へ来た始める前の画面の編集は始まらない。
#[gpui_kit::test]
fn a_quick_close_does_not_start_renaming(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let record = opened_record(cards.clone(), 7).with_record(RecordId::new(7));
    let options = config(Humans::Both).options(common::test_decks(), Some(record));
    let opened = common::open_play(cx, cards, options, None, PathBuf::new(), None);
    frame(cx, opened.handle);
    assert!(cx.update(|cx| front(&opened, cx).read(cx).is_read_only()));
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_doc_tab_close(0), cx);
    })
    .expect("the window is open");
    frame(cx, opened.handle);
    // ×で記録が消えた場所に、始める前の画面が来ている。
    // そこを押した1回目が2回目として数えられても、名前の編集は始めない。最初のクリックは×の上だった。
    click_as_second(&opened, cx, ids::play_doc_tab(0));
    assert!(
        !editing(&opened, cx),
        "the close button does not start renaming"
    );
    assert!(cx.update(|cx| front(&opened, cx).read(cx).is_setup()));
}

/// 編集中に別の画面から記録が届くと、名前は元のタブに入り、届いた記録には入らない。
#[gpui_kit::test]
fn a_record_arriving_while_renaming_keeps_the_name_on_its_tab(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards.clone(),
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    click(&opened, cx, ids::PLAY_NEW.into());
    start(&opened, cx);
    frame(cx, opened.handle);
    press(&opened, cx, "f2");
    type_text(&opened, cx, "編集中");
    put(&opened, cx, opened_record(cards, 7), Some(RecordId::new(7)));
    frame(cx, opened.handle);
    assert_eq!(
        tab_label(&opened, cx, 1).as_deref(),
        Some("編集中"),
        "the name goes to the tab that was being renamed"
    );
    assert_eq!(
        tab_label(&opened, cx, 2).as_deref(),
        Some("無題"),
        "the arriving record gets its own name"
    );
    assert!(!editing(&opened, cx));
}

/// 変換の途中のEnterでは終わらず、確定した後のEnterで終わる。
#[gpui_kit::test]
fn an_enter_during_the_conversion_does_not_end_the_editing(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    click(&opened, cx, ids::play_doc_tab(0));
    press(&opened, cx, "f2");
    frame(cx, opened.handle);
    let input = cx
        .update(|cx| opened.tabs.read(cx).editing_input())
        .expect("the input is there");
    let bounds = cx
        .update_window(opened.handle, |_, window, _| {
            window.find(ids::TAB_EDIT).bounds()
        })
        .expect("the window is open");
    cx.update_window(opened.handle, |_, window, cx| {
        let mut test = TestInput::new(ElementInputHandler::new(bounds, input), window);
        test.compose_text(None, "てすと", Some(3..3), cx);
    })
    .expect("the window is open");
    press(&opened, cx, "enter");
    frame(cx, opened.handle);
    assert!(editing(&opened, cx), "the enter only ends the conversion");

    let input = cx
        .update(|cx| opened.tabs.read(cx).editing_input())
        .expect("the input is there");
    let bounds = cx
        .update_window(opened.handle, |_, window, _| {
            window.find(ids::TAB_EDIT).bounds()
        })
        .expect("the window is open");
    cx.update_window(opened.handle, |_, window, cx| {
        let mut test = TestInput::new(ElementInputHandler::new(bounds, input), window);
        test.commit_text("テスト", cx);
    })
    .expect("the window is open");
    press(&opened, cx, "enter");
    frame(cx, opened.handle);
    assert!(!editing(&opened, cx));
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("テスト"));
}

/// 変換の途中のEscでは終わらず、確定した後のEscで取り消す。
#[gpui_kit::test]
fn an_escape_during_the_conversion_does_not_end_the_editing(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    click(&opened, cx, ids::play_doc_tab(0));
    press(&opened, cx, "f2");
    frame(cx, opened.handle);
    let input = cx
        .update(|cx| opened.tabs.read(cx).editing_input())
        .expect("the input is there");
    let bounds = cx
        .update_window(opened.handle, |_, window, _| {
            window.find(ids::TAB_EDIT).bounds()
        })
        .expect("the window is open");
    cx.update_window(opened.handle, |_, window, cx| {
        let mut test = TestInput::new(ElementInputHandler::new(bounds, input), window);
        test.compose_text(None, "てすと", Some(3..3), cx);
    })
    .expect("the window is open");
    press(&opened, cx, "escape");
    frame(cx, opened.handle);
    assert!(editing(&opened, cx), "the escape only ends the conversion");
    press(&opened, cx, "escape");
    frame(cx, opened.handle);
    assert!(
        !editing(&opened, cx),
        "the next escape cancels the renaming"
    );
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("新しい対局 (1)"));
}

/// 変換の途中でほかの所を押したら、見えている文字で決定する。
#[gpui_kit::test]
fn a_blur_during_the_conversion_commits_the_visible_text(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        PathBuf::new(),
    );
    start(&opened, cx);
    click(&opened, cx, ids::PLAY_NEW.into());
    frame(cx, opened.handle);
    click(&opened, cx, ids::play_doc_tab(0));
    press(&opened, cx, "f2");
    frame(cx, opened.handle);
    let input = cx
        .update(|cx| opened.tabs.read(cx).editing_input())
        .expect("the input is there");
    let bounds = cx
        .update_window(opened.handle, |_, window, _| {
            window.find(ids::TAB_EDIT).bounds()
        })
        .expect("the window is open");
    cx.update_window(opened.handle, |_, window, cx| {
        let mut test = TestInput::new(ElementInputHandler::new(bounds, input), window);
        test.compose_text(None, "てすと", Some(3..3), cx);
    })
    .expect("the window is open");
    click(&opened, cx, ids::play_doc_tab(1));
    frame(cx, opened.handle);
    assert!(!editing(&opened, cx));
    assert!(
        tab_label(&opened, cx, 0)
            .unwrap_or_default()
            .contains("てすと"),
        "the visible conversion text is decided by the blur"
    );
}

/// 再生中の記録の名前はDBにすぐ書き込む。空にすると「無題」に戻る。
#[gpui_kit::test]
fn a_name_of_a_record_for_reading_is_written_at_once(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("read-only-name");
    let decks = store_decks(&db);
    let opened = open(cx, cards.clone(), decks, config(Humans::Both), db.clone());
    start(&opened, cx);
    mulligan(&opened, cx);
    click(&opened, cx, ids::PLAY_SAVE.into());
    frame(cx, opened.handle);
    let id = last_record(&db);
    assert_eq!(stored_name(&db, id), "");

    let (game, name) = cardsim_app::open_record(&cards, &db, id).expect("the record opens");
    assert_eq!(name, None);
    put(&opened, cx, game, Some(id));
    frame(cx, opened.handle);
    let tab = tab_count(&opened, cx) - 1;
    assert_eq!(tab_label(&opened, cx, tab).as_deref(), Some("無題"));

    // 「無題」のまま決定しても、名前を付けたことにしない。
    press(&opened, cx, "f2");
    assert_eq!(input_value(&opened, cx), "無題");
    press(&opened, cx, "enter");
    frame(cx, opened.handle);
    assert_eq!(stored_name(&db, id), "");
    assert_eq!(tab_label(&opened, cx, tab).as_deref(), Some("無題"));

    press(&opened, cx, "f2");
    type_text(&opened, cx, "DBで付けた名前");
    press(&opened, cx, "enter");
    frame(cx, opened.handle);
    assert_eq!(stored_name(&db, id), "DBで付けた名前");
    assert_eq!(
        tab_label(&opened, cx, tab).as_deref(),
        Some("DBで付けた名前")
    );

    press(&opened, cx, "f2");
    press(&opened, cx, "backspace");
    press(&opened, cx, "enter");
    frame(cx, opened.handle);
    assert_eq!(stored_name(&db, id), "");
    assert_eq!(tab_label(&opened, cx, tab).as_deref(), Some("無題"));
}

/// 保存していない対局の名前はタブが持ち、保存のときに記録といっしょに書く。
#[gpui_kit::test]
fn a_name_of_an_unsaved_game_is_written_with_the_record(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("unsaved-name");
    let decks = store_decks(&db);
    let opened = open(cx, cards, decks, config(Humans::Both), db.clone());
    start(&opened, cx);
    mulligan(&opened, cx);
    rename(&opened, cx, "未保存の名前");
    assert_eq!(
        record_count(&db),
        0,
        "the name alone does not save the game"
    );
    click(&opened, cx, ids::PLAY_SAVE.into());
    frame(cx, opened.handle);
    let id = last_record(&db);
    assert_eq!(stored_name(&db, id), "未保存の名前");
}

/// 保存した後に変化の無い対局の名前は、保存した記録にすぐ書く。開き直しても残る。
#[gpui_kit::test]
fn a_name_of_a_saved_game_is_written_at_once_while_it_has_not_changed(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("saved-name");
    let decks = store_decks(&db);
    let opened = open(cx, cards.clone(), decks, config(Humans::Both), db.clone());
    start(&opened, cx);
    mulligan(&opened, cx);
    click(&opened, cx, ids::PLAY_SAVE.into());
    frame(cx, opened.handle);
    let id = last_record(&db);
    assert_eq!(record_count(&db), 1);

    rename(&opened, cx, "後から付けた名前");
    assert_eq!(stored_name(&db, id), "後から付けた名前");
    assert_eq!(record_count(&db), 1, "renaming does not add another record");
    let (_, name) = cardsim_app::open_record(&cards, &db, id).expect("the record opens");
    assert_eq!(name.as_deref(), Some("後から付けた名前"));
}

/// 保存した後に手を進めた対局の名前は、次の保存まで持つ。前の記録の名前は変えない。
#[gpui_kit::test]
fn a_name_after_a_move_is_written_only_by_the_next_save(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("moved-name");
    let decks = store_decks(&db);
    let opened = open(cx, cards, decks, config(Humans::Both), db.clone());
    start(&opened, cx);
    cx.update_window(opened.handle, |_, window, cx| {
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
        window.click(ids::play_button(cardsim_app::Button::Mulligan), cx);
    })
    .expect("the window is open");
    click(&opened, cx, ids::PLAY_SAVE.into());
    frame(cx, opened.handle);
    let first = last_record(&db);
    assert_eq!(stored_name(&db, first), "");

    // 手を1つ進める。
    cx.update(|cx| {
        opened.view.update(cx, |view, cx| {
            let action = *view
                .session()
                .expect("a game")
                .game()
                .legal_actions(view.cards().db())
                .first()
                .expect("a legal action");
            view.press_action(action, cx);
        });
    });
    frame(cx, opened.handle);
    assert!(
        cx.update(|cx| opened.view.read(cx).has_unsaved_changes()),
        "the move leaves the game unsaved"
    );

    rename(&opened, cx, "次の保存の名前");
    assert_eq!(
        stored_name(&db, first),
        "",
        "the name of the earlier record does not change"
    );
    assert_eq!(record_count(&db), 1);

    click(&opened, cx, ids::PLAY_SAVE.into());
    frame(cx, opened.handle);
    let second = last_record(&db);
    assert_ne!(second, first);
    assert_eq!(stored_name(&db, second), "次の保存の名前");
    assert_eq!(stored_name(&db, first), "");
}

/// DBに書けないときは、名前を元のままにして、理由を保存の失敗と同じ所に出す。
#[gpui_kit::test]
fn a_name_that_cannot_be_written_keeps_the_old_name_and_shows_why(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("name-fails");
    let decks = store_decks(&db);
    let opened = open(cx, cards, decks, config(Humans::Both), db.clone());
    start(&opened, cx);
    mulligan(&opened, cx);
    click(&opened, cx, ids::PLAY_SAVE.into());
    frame(cx, opened.handle);
    assert_eq!(record_count(&db), 1);
    let before = tab_label(&opened, cx, 0);

    // DBの場所をディレクトリにして、名前の書き込みを失敗させる。
    std::fs::remove_file(&db).expect("the database file is removed");
    std::fs::create_dir_all(&db).expect("a directory at the database path");

    rename(&opened, cx, "書けない名前");
    assert_eq!(
        tab_label(&opened, cx, 0),
        before,
        "the name does not change when it cannot be written"
    );
    let texts = cx.update(|cx| {
        front(&opened, cx)
            .read(cx)
            .screen()
            .expect("a game")
            .texts()
    });
    assert!(
        texts.iter().any(|text| text.contains("記録を保存できない")),
        "the reason is shown where a failed save is shown"
    );
    let _ = std::fs::remove_dir_all(db);
}

/// 記録の名前の知らせを受けた側は、その記録を開いているタブの名前を替え、DBには書かない。
#[gpui_kit::test]
fn an_announced_name_reaches_the_tabs_of_the_same_record(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("sync-two-tabs");
    let opened = open(
        cx,
        cards.clone(),
        store_decks(&db),
        config(Humans::Both),
        db.clone(),
    );
    start(&opened, cx);
    mulligan(&opened, cx);
    press(&opened, cx, "ctrl-s");
    frame(cx, opened.handle);
    let id = last_record(&db);
    for _ in 0..2 {
        let (game, _) = cardsim_app::open_record(&cards, &db, id).expect("the record opens");
        put(&opened, cx, game, Some(id));
        frame(cx, opened.handle);
    }
    assert_eq!(
        tab_count(&opened, cx),
        2,
        "the saved game and the one opened record"
    );
    let announced = "知らせた名前";
    cx.update(|cx| {
        opened.record_names.update(cx, |names, cx| {
            names.rename(id, Some(announced.to_string()), cx);
        });
    });
    frame(cx, opened.handle);
    for index in 0..2 {
        assert_eq!(
            tab_label(&opened, cx, index).as_deref(),
            Some(announced),
            "every tab of the record takes the announced name"
        );
    }
    assert_eq!(
        stored_name(&db, id),
        "",
        "the tab that receives the name does not write the DB"
    );
}

/// 保存した後に手を進めた対局のタブは、知らせを受けても名前を替えない。次の保存で自分の名前を書く。
#[gpui_kit::test]
fn a_tab_with_unsaved_changes_keeps_its_name_until_it_saves(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("sync-unsaved");
    let opened = open(
        cx,
        cards.clone(),
        store_decks(&db),
        config(Humans::Both),
        db.clone(),
    );
    start(&opened, cx);
    mulligan(&opened, cx);
    press(&opened, cx, "ctrl-s");
    frame(cx, opened.handle);
    let id = last_record(&db);

    let text = UserStore::open(&db)
        .expect("the store opens")
        .record(id)
        .expect("the record reads")
        .expect("the record is stored")
        .text;
    let record = parse_record(&text).expect("the stored record parses");
    let mut resumed = Match::resume_record(
        cards.clone(),
        &record,
        "test",
        None,
        Some([true, true]),
        AgentKind::Greedy,
        7,
    )
    .expect("the record resumes");
    let actions = resumed.session().game().legal_actions(resumed.cards().db());
    let action = actions.into_iter().next().expect("there is a move");
    assert!(resumed.apply(action), "the move is legal");
    put(&opened, cx, resumed, Some(id));
    frame(cx, opened.handle);
    // 読むだけのタブは、再開したタブとは別に開く。
    let (read_only, _) = cardsim_app::open_record(&cards, &db, id).expect("the record opens");
    put(&opened, cx, read_only, Some(id));
    frame(cx, opened.handle);
    assert_eq!(
        tab_count(&opened, cx),
        3,
        "the saved game, the resumed tab and the read-only tab"
    );

    let announced = "知らせた名前";
    cx.update(|cx| {
        opened.record_names.update(cx, |names, cx| {
            names.rename(id, Some(announced.to_string()), cx);
        });
    });
    frame(cx, opened.handle);
    assert_eq!(
        tab_label(&opened, cx, 2).as_deref(),
        Some(announced),
        "the read-only tab takes the name"
    );
    assert_eq!(
        tab_label(&opened, cx, 1).as_deref(),
        Some("無題"),
        "the tab with unsaved changes keeps its name"
    );

    // 名前を打ち直しても、保存するまではDBに書かれない。
    select_tab(&opened, cx, 1);
    rename(&opened, cx, "進めた後の名前");
    assert_eq!(
        stored_name(&db, id),
        "",
        "the deferred name is not written before the save"
    );
    press(&opened, cx, "ctrl-s");
    frame(cx, opened.handle);
    let names: Vec<String> = UserStore::open(&db)
        .expect("the store opens")
        .list_records()
        .expect("the records are listed")
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert!(
        names.iter().any(|name| name == "進めた後の名前"),
        "the next save writes the tab's own name: {names:?}"
    );
}

/// タブで付けた名前は、同じ記録を開いているほかのタブにも届き、DBにも書かれる。
#[gpui_kit::test]
fn renaming_a_tab_announces_the_name_to_the_other_tabs(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("sync-rename-tab");
    let opened = open(
        cx,
        cards.clone(),
        store_decks(&db),
        config(Humans::Both),
        db.clone(),
    );
    start(&opened, cx);
    mulligan(&opened, cx);
    press(&opened, cx, "ctrl-s");
    frame(cx, opened.handle);
    let id = last_record(&db);
    let (game, _) = cardsim_app::open_record(&cards, &db, id).expect("the record opens");
    put(&opened, cx, game, Some(id));
    frame(cx, opened.handle);
    assert_eq!(tab_count(&opened, cx), 2);

    select_tab(&opened, cx, 0);
    rename(&opened, cx, "タブで付けた名前");
    assert_eq!(
        tab_label(&opened, cx, 0).as_deref(),
        Some("タブで付けた名前")
    );
    assert_eq!(
        tab_label(&opened, cx, 1).as_deref(),
        Some("タブで付けた名前"),
        "the other tab of the same record takes the name"
    );
    assert_eq!(
        stored_name(&db, id),
        "タブで付けた名前",
        "the name is written to the DB"
    );
}

/// 知らせは、その記録を開いていないタブには届かない。
#[gpui_kit::test]
fn an_announced_name_does_not_reach_another_record(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("sync-other-record");
    let opened = open(
        cx,
        cards.clone(),
        store_decks(&db),
        config(Humans::Both),
        db.clone(),
    );
    start(&opened, cx);
    mulligan(&opened, cx);
    press(&opened, cx, "ctrl-s");
    frame(cx, opened.handle);
    let id = last_record(&db);
    let text = UserStore::open(&db)
        .expect("the store opens")
        .record(id)
        .expect("the record reads")
        .expect("the record is stored")
        .text;
    let other = {
        let mut store = UserStore::open(&db).expect("the store opens");
        let mut write = store.write().expect("the write starts");
        let id = write.insert_record(&text).expect("the record is inserted");
        write.commit().expect("the write commits");
        id
    };
    let (first, _) = cardsim_app::open_record(&cards, &db, id).expect("the record opens");
    put(&opened, cx, first, Some(id));
    frame(cx, opened.handle);
    let (second, _) = cardsim_app::open_record(&cards, &db, other).expect("the record opens");
    put(&opened, cx, second, Some(other));
    frame(cx, opened.handle);
    assert_eq!(tab_count(&opened, cx), 3);
    let announced = "知らせた名前";
    cx.update(|cx| {
        opened.record_names.update(cx, |names, cx| {
            names.rename(id, Some(announced.to_string()), cx);
        });
    });
    frame(cx, opened.handle);
    assert_eq!(tab_label(&opened, cx, 1).as_deref(), Some(announced));
    assert_eq!(
        tab_label(&opened, cx, 2).as_deref(),
        Some("無題"),
        "the tab of another record keeps its name"
    );
}

/// DBに書けなかった名前は、ほかのタブに出さない。
#[gpui_kit::test]
fn a_name_that_could_not_be_written_is_not_announced(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("sync-write-failure");
    let opened = open(
        cx,
        cards.clone(),
        store_decks(&db),
        config(Humans::Both),
        db.clone(),
    );
    start(&opened, cx);
    mulligan(&opened, cx);
    press(&opened, cx, "ctrl-s");
    frame(cx, opened.handle);
    let id = last_record(&db);
    let (game, _) = cardsim_app::open_record(&cards, &db, id).expect("the record opens");
    put(&opened, cx, game, Some(id));
    frame(cx, opened.handle);
    assert_eq!(tab_count(&opened, cx), 2);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
    }
    select_tab(&opened, cx, 0);
    rename(&opened, cx, "書けない名前");
    assert_eq!(
        tab_label(&opened, cx, 1).as_deref(),
        Some("無題"),
        "the other tab does not take a name that could not be written"
    );
}

/// 名前を付けずに保存すると、タブは「無題」になりDBの名前は空のまま。
/// 手を進めると「無題」のまま未保存の印が付く。
#[gpui_kit::test]
fn saving_without_a_name_renames_the_tab_to_untitled_and_marks_a_later_move_unsaved(
    cx: &mut TestAppContext,
) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("untitled-save");
    let opened = open(
        cx,
        cards,
        store_decks(&db),
        config(Humans::Both),
        db.clone(),
    );
    start(&opened, cx);
    mulligan(&opened, cx);
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("新しい対局 (1)"));

    click(&opened, cx, ids::PLAY_SAVE.into());
    frame(cx, opened.handle);
    let id = last_record(&db);
    assert_eq!(stored_name(&db, id), "");
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("無題"));
    assert!(!unsaved_mark(&opened, cx, 0));

    // 「無題」のまま決定しても、名前を付けたことにしない。
    press(&opened, cx, "f2");
    assert_eq!(input_value(&opened, cx), "無題");
    press(&opened, cx, "enter");
    frame(cx, opened.handle);
    assert_eq!(stored_name(&db, id), "");
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("無題"));

    cx.update(|cx| {
        opened.view.update(cx, |view, cx| {
            let action = *view
                .session()
                .expect("a game")
                .game()
                .legal_actions(view.cards().db())
                .first()
                .expect("a legal action");
            view.press_action(action, cx);
        });
    });
    frame(cx, opened.handle);
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("無題"));
    assert!(unsaved_mark(&opened, cx, 0));
    assert_eq!(stored_name(&db, id), "");
}

/// 保存に失敗したら、タブは「新しい対局 (1)」のまま。
#[gpui_kit::test]
fn a_failed_save_keeps_the_new_game_tab_name(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let root = std::env::temp_dir().join(format!(
        "cardsim-play-tabs-{}-failed-save-name",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary directory");
    let opened = open(
        cx,
        cards,
        common::test_decks(),
        config(Humans::Both),
        root.clone(),
    );
    start(&opened, cx);
    mulligan(&opened, cx);
    click(&opened, cx, ids::PLAY_SAVE.into());
    frame(cx, opened.handle);
    assert_eq!(tab_label(&opened, cx, 0).as_deref(), Some("新しい対局 (1)"));
    assert!(cx.update(|cx| front(&opened, cx).read(cx).has_unsaved_changes()));
    let _ = std::fs::remove_dir_all(root);
}

/// DBの記録に付けた名前と、ファイルから開いた記録のファイル名をタブに出す。
#[gpui_kit::test]
fn a_named_record_and_a_file_record_name_their_tabs(cx: &mut TestAppContext) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("tab-names");
    let opened = open(
        cx,
        cards.clone(),
        store_decks(&db),
        config(Humans::Both),
        db.clone(),
    );
    start(&opened, cx);
    mulligan(&opened, cx);
    click(&opened, cx, ids::PLAY_SAVE.into());
    frame(cx, opened.handle);
    let id = last_record(&db);
    {
        let mut store = UserStore::open(&db).expect("the store opens");
        let mut write = store.write().expect("the write starts");
        write
            .set_record_name(id, "付けた名前")
            .expect("the name is written");
        write.commit().expect("the write commits");
    }
    let (game, name) = cardsim_app::open_record(&cards, &db, id).expect("the record opens");
    assert_eq!(name.as_deref(), Some("付けた名前"));
    put_with_name(&opened, cx, game, None, name.as_deref());
    frame(cx, opened.handle);
    assert_eq!(tab_label(&opened, cx, 1).as_deref(), Some("付けた名前"));

    let file_game = opened_record(cards.clone(), 9);
    let options = PlayOptions {
        record_file_name: Some("game.kamo".to_string()),
        ..config(Humans::Both).options(common::test_decks(), Some(file_game))
    };
    let file_opened = common::open_play(cx, cards, options, None, PathBuf::new(), None);
    frame(cx, file_opened.handle);
    assert_eq!(tab_label(&file_opened, cx, 0).as_deref(), Some("game.kamo"));
}

/// 保存した対局とDBから開いた記録のタブにだけ日時を出す。
/// 対戦日時が無ければ取り込んだ日時を使う。
#[gpui_kit::test]
fn the_tab_description_adds_the_date_for_a_db_record_and_uses_the_added_time_when_unplayed(
    cx: &mut TestAppContext,
) {
    let cards = Arc::new(common::test_cards());
    let db = temp_db("tab-date");
    let opened = open(
        cx,
        cards.clone(),
        store_decks(&db),
        config(Humans::Both),
        db.clone(),
    );
    start(&opened, cx);
    mulligan(&opened, cx);
    frame(cx, opened.handle);
    let before = cx
        .update(|cx| opened.tabs.read(cx).tab_tooltip(0, cx))
        .expect("a tooltip");
    assert_eq!(
        before.lines().count(),
        2,
        "the unsaved game has only the name and the deck matchup: {before}"
    );

    click(&opened, cx, ids::PLAY_SAVE.into());
    frame(cx, opened.handle);
    let id = last_record(&db);
    let expected = {
        let store = UserStore::open(&db).expect("the store opens");
        let played_at = store
            .record(id)
            .expect("the record reads")
            .expect("the record is stored")
            .entry
            .played_at
            .expect("a saved game has the played time");
        let time = store.local_time(played_at).expect("the time converts");
        cardsim_app::Labels::JA.time_text(&time)
    };
    let saved = cx
        .update(|cx| opened.tabs.read(cx).tab_tooltip(0, cx))
        .expect("a tooltip");
    assert_eq!(
        saved.lines().count(),
        3,
        "the saved game adds the date: {saved}"
    );
    assert_eq!(saved.lines().last(), Some(expected.as_str()));

    // 対戦日時を取り込んだ日時から離し、どちらを出しているかを見分ける。
    let played_long_ago = 1_600_000_000;
    let expected_played = {
        let mut store = UserStore::open(&db).expect("the store opens");
        let mut write = store.write().expect("the write starts");
        write
            .set_record_played_at(id, Some(played_long_ago))
            .expect("the played time is rewritten");
        write.commit().expect("the write commits");
        let time = store
            .local_time(played_long_ago)
            .expect("the time converts");
        cardsim_app::Labels::JA.time_text(&time)
    };
    let (record_game, _) = cardsim_app::open_record(&cards, &db, id).expect("the record opens");
    put_with_name(&opened, cx, record_game, None, None);
    frame(cx, opened.handle);
    let record_tab = tab_count(&opened, cx) - 1;
    let record_tip = cx
        .update(|cx| opened.tabs.read(cx).tab_tooltip(record_tab, cx))
        .expect("a tooltip");
    assert_eq!(
        record_tip.lines().last(),
        Some(expected_played.as_str()),
        "the opened record has the played date: {record_tip}"
    );

    // 対戦日時が無い場合は取り込んだ日時を出す。
    let text = UserStore::open(&db)
        .expect("the store opens")
        .record(id)
        .expect("the record reads")
        .expect("the record is stored")
        .text;
    let other = {
        let mut store = UserStore::open(&db).expect("the store opens");
        let mut write = store.write().expect("the write starts");
        let id = write.insert_record(&text).expect("the record is inserted");
        write.commit().expect("the write commits");
        id
    };
    let expected_added = {
        let store = UserStore::open(&db).expect("the store opens");
        let entry = store
            .record(other)
            .expect("the record reads")
            .expect("the record is stored")
            .entry;
        assert_eq!(entry.played_at, None);
        let time = store.local_time(entry.added_at).expect("the time converts");
        cardsim_app::Labels::JA.time_text(&time)
    };
    let (other_game, _) = cardsim_app::open_record(&cards, &db, other).expect("the record opens");
    put_with_name(&opened, cx, other_game, None, None);
    frame(cx, opened.handle);
    let other_tab = tab_count(&opened, cx) - 1;
    let other_tip = cx
        .update(|cx| opened.tabs.read(cx).tab_tooltip(other_tab, cx))
        .expect("a tooltip");
    assert_eq!(
        other_tip.lines().last(),
        Some(expected_added.as_str()),
        "a record without the played time uses the added time: {other_tip}"
    );
}
