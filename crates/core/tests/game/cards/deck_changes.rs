//! デッキに戻したカードとデッキのカードの変化のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Target;
use cardsim_core::state::deck_card_cost;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, Game, Seat, Trigger,
};

/// スペル。自分の手札1枚をデッキに戻す。
pub(crate) const TO_DECK: u32 = 400;

/// スペル。自分の手札をすべてデッキに戻す。
pub(crate) const ALL_TO_DECK: u32 = 401;

/// スペル。自分のデッキのカードのコストをすべて半分にする。
pub(crate) const HALVE: u32 = 402;

/// スペル。デッキからフォロワーをランダムに1枚自分の場に出す（コスト3以下だけ）。
pub(crate) const SUMMON: u32 = 403;

/// スペル。自分の手札1枚のコストを、ターン終了まで2下げる。
pub(crate) const CHEAPEN: u32 = 404;

/// スペル。自分の手札1枚をデッキに戻し、そのカードの攻撃力と体力に+2/+2を与える。
/// （汎用の `Effect::Buff` がデッキのカードに適用される経路）
pub(crate) const RETURN_AND_BUFF: u32 = 405;

/// フォロワー。コスト7、5/5：半分にすると7 → 4 → 2になる [rule:cost.halve-deck]。
pub(crate) const BIG7: u32 = 410;

/// スペル。デッキの印刷コスト4以下のカードをすべて消滅。
pub(crate) const BANISH_ORIGINAL: u32 = 411;

/// スペル。デッキから印刷コスト5以上のカードを1枚引く。
pub(crate) const DRAW_ORIGINAL: u32 = 412;

/// スペル。自分のデッキを [1, 410, 2] に置き換える。
pub(crate) const REPLACE: u32 = 413;

pub(crate) fn deck_db() -> CardDb {
    let mut db = db();
    let spell = |id: u32, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("deck state test {id}"),
        kind: CardKind::Spell,
        cost: 1,
        abilities,
        ..Default::default()
    };
    for def in [
        spell(
            TO_DECK,
            vec![
                Ability::new(Trigger::Spell, Effect::HandToDeck(0))
                    .choose(ChoiceFilter::AllyHandCard, 1),
            ],
        ),
        spell(
            ALL_TO_DECK,
            vec![Ability::new(Trigger::Spell, Effect::HandAllToDeck)],
        ),
        spell(
            HALVE,
            vec![Ability::new(Trigger::Spell, Effect::HalveDeckCosts)],
        ),
        spell(
            SUMMON,
            vec![Ability::new(
                Trigger::Spell,
                Effect::SummonFromDeck {
                    filter: cardsim_core::CardFilter {
                        kind: Some(CardKind::Follower),
                        max_cost: Some(3),
                        ..Default::default()
                    },
                    count: 1,
                    distinct: false,
                },
            )],
        ),
        spell(
            CHEAPEN,
            vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::ModifyCostUntilEndOfTurn(Target::Chosen(0), -2),
                )
                .choose(ChoiceFilter::AllyHandCard, 1),
            ],
        ),
        spell(
            RETURN_AND_BUFF,
            vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::Seq(vec![
                        Effect::HandToDeck(0),
                        Effect::Buff(Target::Chosen(0), 2, 2),
                    ]),
                )
                .choose(ChoiceFilter::AllyHandCard, 1),
            ],
        ),
        spell(
            BANISH_ORIGINAL,
            vec![Ability::new(
                Trigger::Spell,
                Effect::BanishDeck(cardsim_core::CardFilter {
                    max_original_cost: Some(4),
                    ..cardsim_core::CardFilter::ANY
                }),
            )],
        ),
        spell(
            DRAW_ORIGINAL,
            vec![Ability::new(
                Trigger::Spell,
                Effect::DrawFiltered(
                    cardsim_core::CardFilter {
                        min_original_cost: Some(5),
                        ..cardsim_core::CardFilter::ANY
                    },
                    1,
                ),
            )],
        ),
        spell(
            REPLACE,
            vec![Ability::new(
                Trigger::Spell,
                Effect::ReplaceDeck(vec![CardId::new(1), CardId::new(BIG7), CardId::new(2)]),
            )],
        ),
    ] {
        db.insert(def);
    }
    db.insert(CardDef {
        id: CardId::new(BIG7),
        name: "follower cost 7, 5/5".to_string(),
        kind: CardKind::Follower,
        cost: 7,
        atk: 5,
        life: 5,
        ..Default::default()
    });
    db
}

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

/// プレイヤーのデッキ内カードの現在のコスト。
pub(crate) fn deck_costs(db: &CardDb, g: &Game, seat: Seat) -> Vec<(u32, u8)> {
    g.player(seat)
        .deck
        .iter()
        .map(|h| (h.card().raw(), deck_card_cost(h, db.get(h.card()))))
        .collect()
}
