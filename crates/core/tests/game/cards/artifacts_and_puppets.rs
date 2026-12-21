//! 人形・アーティファクト・破壊の記録・ハイランダー・交戦時のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Cond, Effect, Game, Keywords,
    Seat, Target as AttackTarget, Tribes, Trigger, TurnSide, Watch,
};

/// 人形フォロワー1/1。相手のターンが終わるとき自身を破壊する。
pub(crate) const PUPPET: u32 = 400;

/// アーティファクトフォロワー1/1。場に出たときデッキから1枚引く。
pub(crate) const ANALYZE: u32 = 401;

/// アーティファクトフォロワー3/1（`ANALYZE` とは別名のカード）。
pub(crate) const ANCIENT: u32 = 402;

/// スペル。`ANALYZE` を1枚自分の場に出す。
pub(crate) const SUMMON_ANALYZE: u32 = 403;

/// スペル。このバトルで自分のフォロワーが破壊されたうち、ランダムに2種類を選び、それぞれと同名のカードを1枚ずつ手札に加える。
pub(crate) const REVIVE: u32 = 404;

/// スペル。デッキのカードがすべて別名なら、相手のリーダーへ1ダメージ。
pub(crate) const HIGHLANDER: u32 = 405;

/// フォロワー2/5。交戦した相手に3ダメージ。
pub(crate) const CLASHER: u32 = 406;

/// フォロワー1/5。攻撃したとき、交戦した相手に5ダメージ。
pub(crate) const ATTACKER: u32 = 407;

/// スペル。体力3以下の相手フォロワー1枚を消滅させる。
pub(crate) const PIONEER: u32 = 408;

pub(crate) fn portal_db() -> CardDb {
    let mut db = db();
    let follower =
        |id: u32, atk: i32, life: i32, tribes: Tribes, abilities: Vec<Ability>| CardDef {
            id: CardId::new(id),
            name: format!("portal test {id}"),
            kind: CardKind::Follower,
            cost: 1,
            atk,
            life,
            tribes,
            abilities,
            ..Default::default()
        };
    let spell = |id: u32, ability: Ability| CardDef {
        id: CardId::new(id),
        name: format!("portal test {id}"),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![ability],
        ..Default::default()
    };
    for def in [
        follower(
            PUPPET,
            1,
            1,
            Tribes::PUPPETRY,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Opponent)),
                Effect::Destroy(Target::This),
            )],
        ),
        follower(
            ANALYZE,
            1,
            1,
            Tribes::ARTIFACT,
            vec![Ability::new(
                Watch::on(Event::Entered),
                Effect::Draw(1.into()),
            )],
        ),
        follower(ANCIENT, 3, 1, Tribes::ARTIFACT, vec![]),
        spell(
            SUMMON_ANALYZE,
            Ability::new(
                Trigger::Spell,
                Effect::Summon(CardId::new(ANALYZE), 1.into()),
            ),
        ),
        spell(
            REVIVE,
            Ability::new(
                Trigger::Spell,
                Effect::AddDestroyedCopies {
                    tribe: Tribes::NONE,
                    count: 2,
                    distinct: true,
                },
            ),
        ),
        spell(
            HIGHLANDER,
            Ability::new(
                Trigger::Spell,
                Effect::If(
                    Cond::DeckHighlander,
                    Box::new(Effect::Damage(Target::EnemyLeader, 1.into())),
                ),
            ),
        ),
        follower(
            CLASHER,
            2,
            5,
            Tribes::NONE,
            vec![Ability::new(
                Trigger::clash(),
                Effect::Damage(Target::Engaged, 3.into()),
            )],
        ),
        follower(
            ATTACKER,
            1,
            5,
            Tribes::NONE,
            vec![Ability::new(
                Trigger::strike(),
                Effect::Damage(Target::Engaged, 5.into()),
            )],
        ),
        spell(
            PIONEER,
            Ability::new(Trigger::Spell, Effect::Banish(Target::Chosen(0)))
                .choose(ChoiceFilter::EnemyFollowerLifeAtMost(3), 1),
        ),
    ] {
        db.insert(def);
    }
    db
}

pub(crate) fn setup(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 5);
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

pub(crate) fn unit(id: u32, card: u32, atk: i32, life: i32) -> cardsim_core::Unit {
    unit_with_tribes(id, card, atk, life, Tribes::NONE)
}

pub(crate) fn unit_with_tribes(
    id: u32,
    card: u32,
    atk: i32,
    life: i32,
    tribes: Tribes,
) -> cardsim_core::Unit {
    make_unit_with_tribes(
        id,
        card,
        CardKind::Follower,
        atk,
        life,
        Keywords::NONE,
        0,
        tribes,
    )
}

pub(crate) fn attack_follower(g: &mut Game, db: &CardDb) {
    g.step(
        db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Follower(0),
        },
    )
    .expect("attack");
}
