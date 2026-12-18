//! 条件（`Cond`）のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Actor, CardDb, CardDef, CardId, CardKind, Class, Cond, Crest, Effect, Game, Keywords,
    Seat, Trigger, TurnSide, Watch,
};

/// (card:10223120)（`Cond::OwnNamedOnBoard` が名前で参照するカード）。
pub(crate) const PRIM: u32 = 700;

/// (card:90023110)：場に出たとき、自分の場に(card:10223120)があれば、自身を+1/+1し、【必殺】を得る。
pub(crate) const NONYA: u32 = 701;

/// (card:10174112)（手札の枚数の条件の版）：自分のターンが終わるとき、手札が5枚以下のとき1枚引く。
/// 6枚以上のときはリーダーを1回復する。
pub(crate) const ACE_CREST: u32 = 702;

/// 両者のPPの最大値が10のとき(card:90004330)を手札に加える。
pub(crate) const GILNELISE_SPELL: u32 = 703;

/// (card:90004330)（手札に加えるトークン）。
pub(crate) const GILNELISE_TOKEN: u32 = 704;

/// (card:10362112)：自分のターンが終わるとき、そのターン、自分のフォロワーが一度も攻撃していなければ、自分のリーダーの体力を1回復する。
pub(crate) const REST_CREST: u32 = 705;

/// (card:10343110)：自分のターンが終わるとき、自身の体力が3以下なら、手札にあるドラゴン・フォロワー全部を+1/+1する。
pub(crate) const SCORNFUL: u32 = 706;

/// 手札に入れておくドラゴン・フォロワー。
pub(crate) const DRAGON_HAND: u32 = 707;

/// (card:10264122)：自分の【守護】持ちフォロワーが場に出るたび、そのフォロワーを+1/+2する。
pub(crate) const WILBERT_CREST: u32 = 708;

/// 何もしない1コストのスペル（手札の枚数の条件で手札を埋める）。
pub(crate) const NOTHING: u32 = 709;

/// 1コスト1/1。出たとき、他のコスト1のカードが2枚以上あれば+2/+1する。
pub(crate) const ORIGINAL_COST_OTHER: u32 = 710;

/// 1コスト1/1。出たとき、コスト1のカードが2枚以上あれば+2/+1する（自身も数える）。
pub(crate) const ORIGINAL_COST_SELF: u32 = 711;

pub(crate) fn conditions_db() -> CardDb {
    let mut db = db();
    let follower = |id: u32, cost: u8, atk: i32, life: i32, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("cond test {id}"),
        kind: CardKind::Follower,
        cost,
        atk,
        life,
        abilities,
        ..Default::default()
    };
    let spell = |id: u32, cost: u8, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("cond test {id}"),
        kind: CardKind::Spell,
        cost,
        abilities,
        ..Default::default()
    };
    // クレストはカードとして定義し、能力はリーダーエリアが持つ間働く。
    let crest = |id: u32, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("cond test {id}"),
        kind: CardKind::Crest,
        abilities,
        ..Default::default()
    };
    db.insert(follower(PRIM, 2, 2, 2, Vec::new()));
    db.insert(follower(
        NONYA,
        2,
        2,
        2,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::If(
                Cond::OwnNamedOnBoard(CardId::new(PRIM)),
                Box::new(Effect::Seq(vec![
                    Effect::Buff(Target::This, 1, 1),
                    Effect::Grant(Target::This, Keywords::BANE.into()),
                ])),
            ),
        )],
    ));
    db.insert(crest(
        ACE_CREST,
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Effect::Seq(vec![
                Effect::If(
                    Cond::HandCountAtLeast(6),
                    Box::new(Effect::Heal(Target::OwnLeader, 1.into())),
                ),
                Effect::If(
                    Cond::Not(Box::new(Cond::HandCountAtLeast(6))),
                    Box::new(Effect::Draw(1.into())),
                ),
            ]),
        )],
    ));
    db.insert(spell(
        GILNELISE_SPELL,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::If(
                Cond::BothMaxPpAtLeast(10),
                Box::new(Effect::AddToHand(CardId::new(GILNELISE_TOKEN), 1.into())),
            ),
        )],
    ));
    db.insert(spell(GILNELISE_TOKEN, 1, Vec::new()));
    db.insert(crest(
        REST_CREST,
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Effect::If(
                Cond::NoAllyFollowerAttackedThisTurn,
                Box::new(Effect::Heal(Target::OwnLeader, 1.into())),
            ),
        )],
    ));
    db.insert(follower(
        SCORNFUL,
        6,
        5,
        7,
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Effect::If(
                Cond::ThisLifeAtMost(3),
                Box::new(Effect::Buff(
                    Target::AllyHandCardsOfClass(Class::Dragon),
                    1,
                    1,
                )),
            ),
        )],
    ));
    let mut dragon = follower(DRAGON_HAND, 2, 2, 2, Vec::new());
    dragon.class = Class::Dragon;
    db.insert(dragon);
    db.insert(crest(
        WILBERT_CREST,
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower),
            Effect::If(
                Cond::SubjectHasKeyword(Keywords::WARD),
                Box::new(Effect::Buff(Target::Entering, 1, 2)),
            ),
        )],
    ));
    db.insert(spell(NOTHING, 1, Vec::new()));
    for (id, other) in [(ORIGINAL_COST_OTHER, true), (ORIGINAL_COST_SELF, false)] {
        db.insert(follower(
            id,
            1,
            1,
            1,
            vec![Ability::new(
                Watch::on(Event::Entered),
                Effect::If(
                    Cond::OwnCardsOfOriginalCostAtLeast {
                        cost: 1,
                        count: 2,
                        other,
                    },
                    Box::new(Effect::Buff(Target::This, 2, 1)),
                ),
            )],
        ));
    }
    db
}

pub(crate) fn start(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 5);
    let me = player_mut(&mut g, Seat::First);
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &c)| make_hand_card(100 + i as u32, c))
        .collect();
    me.pp = 10;
    me.max_pp = 10;
    g
}

pub(crate) fn give_crest(g: &mut Game, id: u32, card: u32) {
    player_mut(g, Seat::First).leader_area.crests.push(Crest {
        id: test_id(id),
        card: CardId::new(card),
        countdown: Some(4),
        once_used: false,
        options_used: 0,
    });
}
