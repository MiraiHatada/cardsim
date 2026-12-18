//! 与えられたテキストのテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, FusionFilter,
    Game, Seat, Tribes, Trigger, TurnSide, Watch,
};

/// 持ち主のターンが終わるとき自身を破壊する能力を与えるテキスト。
pub(crate) const GIVE_DESTROY: u32 = 880;

/// ターンが終わるとき自分のリーダーへ1ダメージを与える能力を与えるテキスト。
pub(crate) const GIVE_LEADER_DAMAGE: u32 = 881;

/// 破壊されたとき、自身が進化後なら相手のリーダーへ4ダメージ。
pub(crate) const EVOLVED_LAST_WORDS: u32 = 882;

/// 自分がカードを融合したとき、相手プレイヤーのリーダーへ2ダメージを与えるアミュレット。
pub(crate) const SPITFIRE: u32 = 883;

/// 【融合】を持つ手札のカードと、その素材。
pub(crate) const FUSER: u32 = 884;

pub(crate) const MATERIAL: u32 = 885;

/// 自分のフォロワーをすべて破壊するスペル（【ラストワード】を起こすため）。
pub(crate) const WRATH: u32 = 886;

pub(crate) fn follower(id: u32, cost: u8, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("test {id}"),
        kind: CardKind::Follower,
        cost,
        atk: 1,
        life: 1,
        abilities,
        ..Default::default()
    }
}

pub(crate) fn granted_text_db() -> CardDb {
    let mut db = db();
    db.insert(follower(
        GIVE_DESTROY,
        1,
        vec![Ability::granted(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Effect::Destroy(Target::This),
        )],
    ));
    db.insert(follower(
        GIVE_LEADER_DAMAGE,
        1,
        vec![Ability::granted(
            Watch::on(Event::TurnEnd(TurnSide::Either)),
            Effect::Damage(Target::OwnLeader, 1.into()),
        )],
    ));
    db.insert(follower(
        EVOLVED_LAST_WORDS,
        2,
        vec![Ability::new(
            Trigger::last_words(),
            Effect::If(
                cardsim_core::Cond::ThisEvolved,
                Box::new(Effect::Damage(Target::EnemyLeader, 4.into())),
            ),
        )],
    ));
    db.insert(CardDef {
        id: CardId::new(SPITFIRE),
        name: format!("test {SPITFIRE}"),
        kind: CardKind::Amulet,
        cost: 5,
        abilities: vec![Ability::new(
            Watch::on(Event::Fused).by(Actor::Ally),
            Effect::Damage(Target::EnemyLeader, 2.into()),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(FUSER),
        name: format!("test {FUSER}"),
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        tribes: Tribes::ARTIFACT,
        abilities: vec![
            Ability::new(Trigger::Fused, Effect::Seq(Vec::new())).choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: Some(CardKind::Amulet),
                    class: None,
                    tribe: Tribes::ARTIFACT,
                }),
                9,
            ),
        ],
        ..Default::default()
    });
    db.insert(CardDef {
        tribes: Tribes::ARTIFACT,
        ..CardDef {
            id: CardId::new(MATERIAL),
            name: format!("test {MATERIAL}"),
            kind: CardKind::Amulet,
            cost: 1,
            ..Default::default()
        }
    });
    db.insert(CardDef {
        id: CardId::new(WRATH),
        name: format!("test {WRATH}"),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Destroy(Target::AllyFollowers),
        )],
        ..Default::default()
    });
    db
}

/// 両者の手札・場・墓場・クレストを空にし、`turns_taken` を10にした盤面。
pub(crate) fn setup(db: &CardDb) -> Game {
    let mut g = build_game(db, [deck(1, 40), deck(1, 40)], 7);
    for seat in [Seat::First, Seat::Second] {
        let p = player_mut(&mut g, seat);
        p.hand.clear();
        p.board.clear();
        p.cemetery = 0;
        p.cards_sent_to_cemetery = 0;
        p.leader_area.crests.clear();
        p.turns_taken = 10;
    }
    g
}

/// ターン終了を `n` 回行う。
pub(crate) fn end_turns(g: &mut Game, db: &CardDb, n: usize) {
    for _ in 0..n {
        g.step(db, Action::EndTurn).expect("end turn");
    }
}
