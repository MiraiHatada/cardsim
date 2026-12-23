//! fuzz の不変条件「手札・デッキのフォロワーでないカードの攻撃力・体力の変化は0」が、わざと変化を付けた状態で失敗することを確かめる（`fuzz::check_reserve_stats` を直接呼ぶ）。

use cardsim_core::{Action, CardDb, CardDef, CardId, CardKind, Game, Seat};
use cardsim_probe::fuzz;

const SPELL: u32 = 1;
const FOLLOWER: u32 = 2;

fn db() -> CardDb {
    let mut db = CardDb::new();
    db.insert(CardDef {
        id: CardId::new(SPELL),
        name: "spell".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(FOLLOWER),
        name: "follower".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        ..Default::default()
    });
    db
}

/// 先攻の手札はスペルだけ、後攻の手札はフォロワーだけ。
fn game(db: &CardDb) -> Game {
    let mut g = Game::new(
        db,
        [
            vec![CardId::new(SPELL); 40],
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

#[test]
fn a_stat_change_on_a_non_follower_in_the_hand_or_deck_fails_the_invariant() {
    let db = db();
    let mut g = game(&db);
    let first = Seat::First.index();
    let second = Seat::Second.index();
    assert!(!g.players[first].hand.is_empty());
    assert!(
        g.players[first]
            .hand
            .iter()
            .all(|h| h.card() == CardId::new(SPELL)),
        "the first player's hand holds spells only"
    );
    assert!(
        fuzz::check_reserve_stats(&db, &g).is_ok(),
        "the opening position holds no stat change on a spell"
    );

    // 手札のスペルに、手札の欄（`atk_mod`）の変化を付ける。
    g.players[first].hand[0].state_mut().atk_mod = 1;
    let err = fuzz::check_reserve_stats(&db, &g).expect_err("a stat change on a hand spell");
    assert!(err.contains("hand"), "{err}");
    assert!(err.contains("+1/+0"), "{err}");
    g.players[first].hand[0].state_mut().atk_mod = 0;

    // デッキのスペルに、デッキの欄（`deck_life_mod`）の変化を付ける。
    g.players[first].deck[0].state_mut().deck_life_mod = 1;
    let err = fuzz::check_reserve_stats(&db, &g).expect_err("a stat change on a deck spell");
    assert!(err.contains("deck"), "{err}");
    assert!(err.contains("+0/+1"), "{err}");
    g.players[first].deck[0].state_mut().deck_life_mod = 0;

    // フォロワーは手札・デッキで変化を持ってよい（不変条件はフォロワーを参照しない）。
    g.players[second].hand[0].state_mut().atk_mod = 1;
    g.players[second].deck[0].state_mut().deck_life_mod = 1;
    assert!(
        fuzz::check_reserve_stats(&db, &g).is_ok(),
        "a follower in the hand or deck may take a stat change"
    );
}
