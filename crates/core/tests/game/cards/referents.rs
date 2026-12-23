//! 「それ」のまとまりのテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, Effect, Game, Seat, Trigger,
};

pub(crate) const SPELL: u32 = 100;

/// 2/2（テストのカード2）。
pub(crate) const PAIR: u32 = 2;

/// 1/1【必殺】（テストのカード6）。
pub(crate) const LONE: u32 = 6;

/// コスト3のスペル（コスト4の `PRICY` と合わせて `Value::AddedCost` を確かめる）。
pub(crate) const CHEAP: u32 = 120;

/// コスト4のフォロワー（テストのカード11）。
pub(crate) const PRICY: u32 = 11;

/// 【ファンファーレ】で1枚加え、次の【ファンファーレ】でそのコストを-1する（`AddedThisActivation`）。
pub(crate) const ENTRY: u32 = 130;

/// 同じ【ファンファーレ】の中で加えて `AddedThisActivation` を読む（同じ能力のカードは含まない）。
pub(crate) const SAME: u32 = 131;

/// 【ファンファーレ】で `AddedThisActivation` を読むだけ（前の発動のカードを指さないことの確認）。
pub(crate) const LATER: u32 = 132;

pub(crate) fn test_db(ability: Ability) -> CardDb {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(SPELL),
        name: "test spell".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![ability],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(CHEAP),
        name: "cost 3 spell".to_string(),
        kind: CardKind::Spell,
        cost: 3,
        ..Default::default()
    });
    db
}

/// テストのスペルだけを手札に持ち5 PPの先攻のメインの段階。
pub(crate) fn setup(db: &CardDb) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 1);
    let me = player_mut(&mut g, Seat::First);
    me.hand = vec![make_hand_card(900, SPELL)];
    me.max_pp = 5;
    me.pp = 5;
    g
}

pub(crate) fn cast(g: &mut Game, db: &CardDb) {
    g.step(db, Action::Play { hand: 0 }).expect("spell plays");
}

/// 同じ発動の中で前の能力が加えたカードのテストのカード（`ENTRY`・`SAME`・`LATER`）と `CHEAP`。
pub(crate) fn activation_db() -> CardDb {
    let mut db = db();
    let cards = [
        (
            ENTRY,
            vec![
                Ability::new(
                    Trigger::Fanfare,
                    Effect::AddToHand(CardId::new(CHEAP), 1.into()),
                ),
                Ability::new(
                    Trigger::Fanfare,
                    Effect::ModifyCost(Target::AddedThisActivation, -1),
                ),
            ],
        ),
        (
            SAME,
            vec![Ability::new(
                Trigger::Fanfare,
                Effect::Seq(vec![
                    Effect::AddToHand(CardId::new(CHEAP), 1.into()),
                    Effect::ModifyCost(Target::AddedThisActivation, -1),
                ]),
            )],
        ),
        (
            LATER,
            vec![Ability::new(
                Trigger::Fanfare,
                Effect::ModifyCost(Target::AddedThisActivation, -1),
            )],
        ),
    ];
    for (id, abilities) in cards {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("activation referent card {id}"),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities,
            ..Default::default()
        });
    }
    db.insert(CardDef {
        id: CardId::new(CHEAP),
        name: "cost 3 spell".to_string(),
        kind: CardKind::Spell,
        cost: 3,
        ..Default::default()
    });
    db
}

/// `hand` をその順に持ち、5 PPの先攻のメインの段階。
pub(crate) fn activation_setup(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 1);
    let me = player_mut(&mut g, Seat::First);
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &card)| make_hand_card(900 + i as u32, card))
        .collect();
    me.max_pp = 5;
    me.pp = 5;
    g
}

/// 先攻の手札にある `card` の現時点のコスト。
pub(crate) fn hand_cost(g: &Game, db: &CardDb, card: u32) -> u8 {
    g.player(Seat::First)
        .hand
        .iter()
        .find(|held| held.card() == CardId::new(card))
        .map(|held| held.cost(db.get(held.card())))
        .expect("the card is in the hand")
}
