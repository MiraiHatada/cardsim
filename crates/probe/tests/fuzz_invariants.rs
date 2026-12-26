//! fuzz の不変条件のうち、盤面を壊すと落ちることを確かめる。
//! 個体のIDの重複、リーダーエリアの枠 [rule:crest.leader-area-limit]、通しのターン番号と各自のターン数の対応、対局の途中で残った処理待ち。
//!
//! `Game::check_instance_ids` は `Game` のメソッド。
//! 残りの3つは `fuzz::check_*` の関数で、どれも `check_state` から呼ばれる。
//! テストは関数を直接呼ぶ。

use cardsim_core::Timed;
use cardsim_core::{
    Action, CardDb, CardDef, CardId, CardKind, Crest, Faith, Game, InstanceId, Seat,
};
use cardsim_probe::fuzz;

const FOLLOWER: u32 = 1;
const OTHER: u32 = 2;

fn db() -> CardDb {
    let mut db = CardDb::new();
    for (id, name) in [(FOLLOWER, "follower"), (OTHER, "other")] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: name.to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });
    }
    db
}

/// マリガンを終えた先攻の1ターン目の盤面。
fn game(db: &CardDb) -> Game {
    let mut g = Game::new(
        db,
        [
            vec![CardId::new(FOLLOWER); 40],
            vec![CardId::new(FOLLOWER); 40],
        ],
        7,
    )
    .expect("valid decks");
    for _ in 0..2 {
        g.step(db, Action::Mulligan { swap: 0 }).expect("mulligan");
    }
    g
}

fn crest(id: u32) -> Crest {
    Crest {
        id: InstanceId(id),
        card: CardId::new(OTHER),
        countdown: None,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }
}

fn faith() -> Faith {
    Faith {
        source: CardId::new(OTHER),
        value: 0,
        granted: Vec::new(),
    }
}

/// `id` の、場に置くだけのフォロワー `card`。`fuzz` の不変条件を壊すテストが場を作るのに使う。
fn unit(id: InstanceId, card: CardId) -> cardsim_core::Unit {
    cardsim_core::Unit {
        id,
        card,
        kind: CardKind::Follower,
        atk: 1,
        life: 1,
        max_life: 1,
        keywords: cardsim_core::Keywords::NONE,
        atk_parts: Timed::settled(1),
        keyword_parts: Timed::settled(cardsim_core::Keywords::NONE),
        evolution: cardsim_core::Evolution::None,
        entered_turn: 0,
        attacks: 0,
        destroyed: false,
        countdown: None,
        sigils: 0,
        fused_kinds: 0,
        engage_used: false,
        once_used: false,
        seq_step: 0,
        options_used: 0,
        granted: Vec::new(),
        held: cardsim_core::Held::ALL,
        hand_granted: 0,
        board_loss: cardsim_core::BoardLoss::None,
        copy_source: InstanceId::NONE,
        fused_public: false,
        tribes: cardsim_core::Tribes::NONE,
    }
}

/// 手札と場で同じIDを持つと `check_instance_ids` が落ちる。両方の領域を見ていることの確認。
#[test]
fn a_hand_and_board_that_share_an_id_fail_the_invariant() {
    let db = db();
    let mut g = game(&db);
    assert_eq!(
        g.check_instance_ids(),
        Ok(()),
        "the opening position has no duplicate"
    );

    // 手札の1枚をそのまま場にも置く。
    let hand = g.player(Seat::First).hand[0].clone();
    let mut placed = unit(g.alloc_id(), hand.card());
    placed.id = hand.id;
    g.players[Seat::First.index()].board.push(placed);

    let error = g
        .check_instance_ids()
        .expect_err("the same id in hand and board");
    assert_eq!(error.id, hand.id);
    assert_eq!(error.zone, "board");
    assert_eq!(error.first, "hand");
}

/// 場のユニットどうしの重複も見る。
#[test]
fn two_units_on_the_board_that_share_an_id_fail_the_invariant() {
    let db = db();
    let mut g = game(&db);
    let id = g.alloc_id();
    let placed = unit(id, CardId::new(FOLLOWER));
    g.players[Seat::First.index()].board.push(placed.clone());
    g.players[Seat::First.index()].board.push(placed);
    let error = g.check_instance_ids().expect_err("two units with one id");
    assert_eq!(error.id, id);
    assert_eq!((error.first, error.zone), ("board", "board"));
}

/// 手札とデッキで同じIDを持つと落ちる。デッキも検査の対象であることの確認。
#[test]
fn a_hand_and_deck_that_share_an_id_fail_the_invariant() {
    let db = db();
    let mut g = game(&db);
    let hand = g.player(Seat::First).hand[0].clone();
    g.players[Seat::First.index()].deck.push(hand.clone());
    let error = g
        .check_instance_ids()
        .expect_err("the same id in hand and deck");
    assert_eq!(error.id, hand.id);
    assert_eq!((error.first, error.zone), ("hand", "deck"));
}

/// 写しが正と食い違うユニットのIDを返す。
#[test]
fn a_stale_timed_copy_fails_the_invariant() {
    let db = db();
    let mut g = game(&db);
    assert_eq!(g.check_timed_parts(), None, "the opening position agrees");
    let id = g.alloc_id();
    let mut unit = unit(id, CardId::new(FOLLOWER));
    g.players[Seat::First.index()].board.push(unit.clone());
    assert_eq!(g.check_timed_parts(), None, "the fresh unit agrees");

    // 攻撃力の写しだけを書き換える。
    unit.atk = 5;
    g.players[Seat::First.index()].board[0] = unit;
    assert_eq!(g.check_timed_parts(), Some(id));

    // 正から作り直せば食い違いは無くなる。
    g.players[Seat::First.index()].board[0].refresh_atk();
    assert_eq!(g.check_timed_parts(), None);
}

/// 手札とクレストで同じIDを持つと落ちる。クレストも検査の対象であることの確認。
#[test]
fn a_hand_and_crest_that_share_an_id_fail_the_invariant() {
    let db = db();
    let mut g = game(&db);
    let hand = g.player(Seat::First).hand[0].clone();
    g.players[Seat::First.index()]
        .leader_area
        .crests
        .push(crest(hand.id.0));
    let error = g
        .check_instance_ids()
        .expect_err("the same id in hand and crests");
    assert_eq!(error.id, hand.id);
    assert_eq!((error.first, error.zone), ("hand", "crests"));
}

/// `Game::step` は、手を進めた後にIDの重複を debug のビルドで確かめる。
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "DuplicateInstanceId")]
fn a_duplicate_id_fails_the_step_invariant() {
    let db = db();
    let mut g = game(&db);
    let hand = g.player(Seat::First).hand[0].clone();
    g.players[Seat::First.index()].deck.push(hand);
    let _ = g.step(&db, Action::EndTurn);
}

/// リーダーエリアの枠：クレストと信仰を合わせて5つまで [rule:crest.leader-area-limit]。
#[test]
fn a_leader_area_over_the_limit_fails_the_invariant() {
    let db = db();
    let mut g = game(&db);
    assert!(
        fuzz::check_leader_area(&g).is_ok(),
        "the opening area is empty"
    );

    let me = &mut g.players[Seat::First.index()];
    me.leader_area.crests = (0..3).map(crest).collect();
    me.leader_area.faiths = (0..2).map(|_| faith()).collect();
    assert!(
        fuzz::check_leader_area(&g).is_ok(),
        "three crests and two faiths fill the five slots"
    );

    g.players[Seat::First.index()]
        .leader_area
        .faiths
        .push(faith());
    let error = fuzz::check_leader_area(&g).expect_err("six cards in the leader area");
    assert!(error.contains("6 cards"), "{error}");
    assert!(error.contains("3 crests"), "{error}");
    assert!(error.contains("3 faiths"), "{error}");
}

/// 通しのターン番号 `Game::turn` は、両者の `turns_taken` の和。最初のターンは先攻で1。
#[test]
fn the_turn_counts_must_agree() {
    let db = db();
    let mut g = Game::new(
        &db,
        [
            vec![CardId::new(FOLLOWER); 40],
            vec![CardId::new(FOLLOWER); 40],
        ],
        11,
    )
    .unwrap();
    assert_eq!(
        (g.turn, g.players[0].turns_taken, g.players[1].turns_taken),
        (0, 0, 0)
    );
    assert!(fuzz::check_turn_counts(&g).is_ok(), "before the mulligan");

    g.step(&db, Action::Mulligan { swap: 0 }).unwrap();
    g.step(&db, Action::Mulligan { swap: 0 }).unwrap();
    assert_eq!(
        (g.turn, g.players[0].turns_taken, g.players[1].turns_taken),
        (1, 1, 0)
    );
    assert!(fuzz::check_turn_counts(&g).is_ok(), "the first turn");

    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        (g.turn, g.players[0].turns_taken, g.players[1].turns_taken),
        (2, 1, 1)
    );
    assert!(fuzz::check_turn_counts(&g).is_ok(), "the second turn");

    // 通しの番号だけを進める。
    g.turn += 1;
    let error = fuzz::check_turn_counts(&g).expect_err("the turn number alone");
    assert!(error.contains("turn 3"), "{error}");
    g.turn -= 1;

    // 片方のターン数だけを進める。
    g.players[Seat::First.index()].turns_taken = 3;
    let error = fuzz::check_turn_counts(&g).expect_err("the first seat's turns alone");
    assert!(error.contains("do not alternate"), "{error}");
}

/// 対局が終わっていないのに処理待ちが残る状態は、不変条件に反する。終わった対局は残ってよい。
#[test]
fn a_queue_left_at_a_decision_point_fails_the_invariant() {
    // 行動と行動の間：処理待ちは空。
    assert!(fuzz::check_not_resolving(false, false).is_ok());
    // 終わった対局：処理待ちの有無を問わない。
    assert!(fuzz::check_not_resolving(true, false).is_ok());
    assert!(fuzz::check_not_resolving(true, true).is_ok());
    // 対局の途中：処理待ちが残ってはならない。
    let error = fuzz::check_not_resolving(false, true).expect_err("a queue at a decision point");
    assert!(error.contains("queue"), "{error}");
}
