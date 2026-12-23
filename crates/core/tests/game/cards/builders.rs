//! テストで必要な能力だけを持つカードを組み立てる。
//! 初期盤面は `rulings::setup` に従う。

pub(crate) use crate::cards::rulings::{crest_of, play, setup, unit};
pub(crate) use crate::common::*;
use cardsim_core::{Ability, CardDb, CardDef, CardId, CardKind, Effect, Game, Seat, Trigger};

pub(crate) fn follower(id: u32, atk: i32, life: i32, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("builder card {id}"),
        kind: CardKind::Follower,
        cost: 1,
        atk,
        life,
        abilities,
        ..Default::default()
    }
}

/// コスト1のスペル。
pub(crate) fn spell(id: u32, effect: Effect) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("builder card {id}"),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Spell, effect)],
        ..Default::default()
    }
}

pub(crate) fn crest(id: u32, countdown: Option<u8>, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("builder card {id}"),
        kind: CardKind::Crest,
        countdown,
        abilities,
        ..Default::default()
    }
}

/// `common::db` に `cards` を足したDB。
pub(crate) fn db_with(cards: impl IntoIterator<Item = CardDef>) -> CardDb {
    let mut db = db();
    for card in cards {
        db.insert(card);
    }
    db
}

/// 乱数の種を指定して `setup` と同じ初期盤面を作る。
pub(crate) fn setup_seeded(db: &CardDb, hand: &[u32], seed: u64) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], seed);
    let me = player_mut(&mut g, Seat::First);
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &c)| make_hand_card(900 + i as u32, c))
        .collect();
    me.max_pp = 10;
    me.pp = 10;
    g
}
