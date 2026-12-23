//! 手札・デッキのカードの攻撃力・体力のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, Game, Seat, Trigger,
    Value,
};

/// スペル。自分の手札にあるフォロワーすべての攻撃力と体力に+1/+1を与える（範囲は `Target::AllyHandCards`）。
pub(crate) const BUFF_HAND_ALL: u32 = 500;

/// スペル。自分の手札1枚をデッキに戻し、そのカードの攻撃力と体力に+2/+2を与える。
/// （1枚を名指しし、デッキに戻した後も同じ id を指す。`Game::buff` のデッキの経路）
pub(crate) const RETURN_AND_BUFF: u32 = 501;

/// スペル。手札にあるカードすべての攻撃力を9にする（`Effect::SetStats`。手札には書き込まないので、何も変わらない）。
pub(crate) const SET_HAND_ATK: u32 = 502;

pub(crate) fn spell(id: u32, ability: Ability) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("reserve stats test {id}"),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![ability],
        ..Default::default()
    }
}

/// `common` の `db`（8 = スペル、9 = アミュレット、2 = フォロワー2/2）に、確かめるスペルを足す。
pub(crate) fn reserve_db() -> CardDb {
    let mut db = db();
    for def in [
        spell(
            BUFF_HAND_ALL,
            Ability::new(Trigger::Spell, Effect::Buff(Target::AllyHandCards, 1, 1)),
        ),
        spell(
            RETURN_AND_BUFF,
            Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::HandToDeck(0),
                    Effect::Buff(Target::Chosen(0), 2, 2),
                ]),
            )
            .choose(ChoiceFilter::AllyHandCard, 1),
        ),
        spell(
            SET_HAND_ATK,
            Ability::new(
                Trigger::Spell,
                Effect::SetStats {
                    target: Target::AllyHandCards,
                    atk: Some(Value::Const(9)),
                    life: None,
                },
            ),
        ),
    ] {
        db.insert(def);
    }
    db
}

/// `hand` を先攻の手札に置き、10 PPにしたメインの段階のゲーム（id 900、901、…）。
pub(crate) fn setup(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 3);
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

pub(crate) fn play(g: &mut Game, db: &CardDb, hand: usize) {
    g.step(db, Action::Play { hand }).expect("playable");
}

/// 手札のカードをカードIDで引く。
pub(crate) fn in_hand(g: &Game, card: u32) -> &cardsim_core::ReserveCard {
    g.player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(card))
        .unwrap_or_else(|| panic!("card {card} is in the hand"))
}
