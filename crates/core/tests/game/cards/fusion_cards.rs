//! 【融合】のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::{
    Ability, Actor, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Cond, Effect, FusionFilter,
    Game, Rewrite, Seat, Tribes, Trigger, Value, Watch,
};

/// アミュレットのコア。アーティファクトのアミュレットを【融合】の素材にでき、融合すると `ATTACK` へ変身する。プレイはできない。
pub(crate) const CORE_A: u32 = 500;

pub(crate) const CORE_B: u32 = 501;

/// アーティファクトフォロワー5/1。
/// アーティファクトのカードを【融合】の素材にでき、融合した総コストが1なら `ALPHA`、2なら `BETA`、3以上なら `GAMMA` に変身する。
pub(crate) const ATTACK: u32 = 502;

pub(crate) const ALPHA: u32 = 503;

pub(crate) const BETA: u32 = 504;

pub(crate) const GAMMA: u32 = 505;

/// スペル。カードを【融合】でき、デッキから1枚引く。融合していれば1枚ではなく2枚引く。
pub(crate) const GARDEN: u32 = 506;

/// アーティファクトフォロワー。コスト2（素材）。
pub(crate) const ART2: u32 = 507;

/// 場にある間、融合一般でリーダーに2点、アミュレット素材の融合で1点。
pub(crate) const FUSION_WATCHER: u32 = 508;

/// 何にでも融合できるアミュレット（プレイできない）。
pub(crate) const ANY_CORE: u32 = 509;

/// 素材にするアミュレット。
pub(crate) const PLAIN_AMULET: u32 = 510;

/// 素材にするフォロワー。
pub(crate) const PLAIN_FOLLOWER: u32 = 511;

pub(crate) fn materials(kind: Option<CardKind>, tribe: Tribes) -> ChoiceFilter {
    ChoiceFilter::FusionMaterial(FusionFilter::Kind {
        kind,
        class: None,
        tribe,
    })
}

pub(crate) fn fusion(filter: ChoiceFilter, effect: Effect) -> Ability {
    Ability::new(Trigger::Fused, effect).choose(filter, 9)
}

pub(crate) fn fusion_db() -> CardDb {
    let mut db = db();
    let card = |id: u32, kind: CardKind, cost: u8, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("fusion test {id}"),
        kind,
        cost,
        atk: 1,
        life: 1,
        tribes: Tribes::ARTIFACT,
        abilities,
        ..Default::default()
    };
    let core = |id| CardDef {
        rewrites: vec![Rewrite::Unplayable],
        ..card(
            id,
            CardKind::Amulet,
            1,
            vec![fusion(
                materials(Some(CardKind::Amulet), Tribes::ARTIFACT),
                Effect::TransformInHand(CardId::new(ATTACK)),
            )],
        )
    };
    let by_cost = Effect::Seq(vec![
        Effect::If(
            Cond::FusedCostAtLeast(3),
            Box::new(Effect::TransformInHand(CardId::new(GAMMA))),
        ),
        Effect::If(
            Cond::Not(Box::new(Cond::FusedCostAtLeast(3))),
            Box::new(Effect::If(
                Cond::FusedCostAtLeast(2),
                Box::new(Effect::TransformInHand(CardId::new(BETA))),
            )),
        ),
        Effect::If(
            Cond::Not(Box::new(Cond::FusedCostAtLeast(2))),
            Box::new(Effect::TransformInHand(CardId::new(ALPHA))),
        ),
    ]);
    for def in [
        core(CORE_A),
        core(CORE_B),
        card(
            ATTACK,
            CardKind::Follower,
            3,
            vec![fusion(materials(None, Tribes::ARTIFACT), by_cost)],
        ),
        card(ALPHA, CardKind::Follower, 5, vec![]),
        card(BETA, CardKind::Follower, 5, vec![]),
        card(GAMMA, CardKind::Follower, 5, vec![]),
        card(ART2, CardKind::Follower, 2, vec![]),
        CardDef {
            tribes: Tribes::NONE,
            ..card(
                GARDEN,
                CardKind::Spell,
                1,
                vec![
                    fusion(materials(None, Tribes::NONE), Effect::Seq(vec![])),
                    Ability::new(
                        Trigger::Spell,
                        Effect::RepeatX(
                            Value::when(Cond::FusedKindsAtLeast(1), 2, 1),
                            Box::new(Effect::Draw(1.into())),
                        ),
                    ),
                ],
            )
        },
        CardDef {
            tribes: Tribes::NONE,
            ..card(
                FUSION_WATCHER,
                CardKind::Follower,
                2,
                vec![
                    Ability::new(
                        Watch::on(Event::Fused).by(Actor::Ally),
                        Effect::Damage(cardsim_core::effect::Target::EnemyLeader, 2.into()),
                    ),
                    Ability::new(
                        Watch::on(Event::Fused).by(Actor::Ally).amulet_material(),
                        Effect::Damage(cardsim_core::effect::Target::EnemyLeader, 1.into()),
                    ),
                ],
            )
        },
        CardDef {
            rewrites: vec![Rewrite::Unplayable],
            tribes: Tribes::NONE,
            ..card(
                ANY_CORE,
                CardKind::Amulet,
                1,
                vec![fusion(materials(None, Tribes::NONE), Effect::Seq(vec![]))],
            )
        },
        CardDef {
            tribes: Tribes::NONE,
            ..card(PLAIN_AMULET, CardKind::Amulet, 1, vec![])
        },
        CardDef {
            tribes: Tribes::NONE,
            ..card(PLAIN_FOLLOWER, CardKind::Follower, 1, vec![])
        },
    ] {
        db.insert(def);
    }
    db
}

pub(crate) fn setup(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 9);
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

pub(crate) fn hand_cards(g: &Game) -> Vec<u32> {
    g.player(Seat::First)
        .hand
        .iter()
        .map(|h| h.card.raw())
        .collect()
}
