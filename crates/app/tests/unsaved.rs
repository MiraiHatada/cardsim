//! 対局に保存していない変化があるか。

use std::path::PathBuf;
use std::sync::Arc;

use cardsim_app::{AgentKind, Cards, GameSetup, Match, PlayerRecord, Session};

mod common;

/// 自作のカードで始めた対局。
fn started(cards: &Cards, seed: u64) -> Match {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let players: [PlayerRecord; 2] = [
        cardsim_app::deck_player(&sword, "human"),
        cardsim_app::deck_player(&dragon, "greedy"),
    ];
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        players,
    );
    let session = Session::start(cards, setup).expect("valid decks");
    Match::from_session(Arc::new(cards.clone()), session, AgentKind::Greedy, seed)
}

/// テストのデータディレクトリ。`name` ごとに分ける。
fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("cardsim-unsaved-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary root");
    root
}

/// `game` の合法手を1つ指す。
fn one_move(game: &mut Match) -> bool {
    let legal = game.session().game().legal_actions(game.cards().db());
    let Some(action) = legal.first() else {
        return false;
    };
    game.apply(*action)
}

/// 始めた直後は無く、1手指すとあり、保存すると無くなる。
/// 表示位置を動かしただけでは「ある」にならず、もう1手指すと「ある」に戻る。
#[test]
fn unsaved_changes_start_empty_appear_with_a_move_and_clear_on_save() {
    let cards = common::test_cards();
    let root = temp_root("plain");
    let db = root.join("user").join("cardsim.db");
    let mut game = started(&cards, 7);
    assert!(
        !game.has_unsaved_changes(),
        "a fresh game has nothing to save"
    );
    assert!(one_move(&mut game), "the game has a legal action");
    assert!(game.has_unsaved_changes(), "a move is not saved yet");

    assert!(game.save(&db, None).is_some(), "the save stores a record");
    assert!(!game.has_unsaved_changes(), "the save clears the change");
    assert!(
        game.session().notice().is_some(),
        "the save leaves a notice"
    );

    // 表示位置を動かすだけでは版が変わらない。
    assert!(game.goto(0), "the first board is shown");
    assert!(
        !game.has_unsaved_changes(),
        "showing a board is not a change"
    );

    // 末尾へ戻してから、もう1手。
    let last = game.session().len().saturating_sub(1);
    assert!(game.goto(last), "the last board is shown again");
    assert!(one_move(&mut game), "the game has another legal action");
    assert!(game.has_unsaved_changes(), "a second move is not saved");
    let _ = std::fs::remove_dir_all(root);
}

/// 見るだけの対局は保存しないので、いつも「無い」。
#[test]
fn an_opened_record_never_has_unsaved_changes() {
    let cards = common::test_cards();
    let mut game = started(&cards, 11);
    assert!(one_move(&mut game), "the game has a legal action");
    let record = game
        .session()
        .to_record(game.cards())
        .expect("the record writes");
    let opened = Match::open(
        Arc::new(cards.clone()),
        &record,
        "test",
        0,
        AgentKind::Greedy,
        1,
    )
    .expect("the record opens");
    assert!(
        !opened.has_unsaved_changes(),
        "a read-only game has nothing to save"
    );
}

/// 保存に失敗したら「ある」のまま。
#[test]
fn a_failed_save_keeps_the_change() {
    let cards = common::test_cards();
    let root = temp_root("failure");
    // DBのパスがディレクトリなので開けない。
    let db = root.clone();
    let mut game = started(&cards, 13);
    assert!(one_move(&mut game), "the game has a legal action");
    assert!(
        game.save(&db, None).is_none(),
        "the save cannot open the store"
    );
    assert!(
        game.has_unsaved_changes(),
        "a failed save leaves the change"
    );
    let _ = std::fs::remove_dir_all(root);
}
