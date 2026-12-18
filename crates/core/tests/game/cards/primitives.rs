//! 効果の基本の部品のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Class, Effect, Game,
    Keywords, Seat, Trigger,
};

pub(crate) const SPELL: u32 = 100;

pub(crate) const LW_FOLLOWER: u32 = 101;

pub(crate) const DRAGON_SPELL: u32 = 102;

pub(crate) fn spell_db(effect: Effect, choose: Option<ChoiceFilter>) -> CardDb {
    let mut db = db();
    let mut ability = Ability::new(Trigger::Spell, effect);
    if let Some(f) = choose {
        ability = ability.choose(f, 1);
    }
    db.insert(CardDef {
        id: CardId::new(SPELL),
        name: "test spell".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![ability],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(LW_FOLLOWER),
        name: "2/2 last words: draw 1".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        abilities: vec![Ability::new(Trigger::last_words(), Effect::Draw(1.into()))],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(DRAGON_SPELL),
        name: "dragon spell cost 2".to_string(),
        class: Class::Dragon,
        kind: CardKind::Spell,
        cost: 2,
        ..Default::default()
    });
    db
}

/// テストのスペルだけを手札に持ち5 PPの先攻のメインの段階。
pub(crate) fn setup(db: &CardDb, seed: u64) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], seed);
    let me = player_mut(&mut g, Seat::First);
    me.hand = vec![make_hand_card(900, SPELL)];
    me.max_pp = 5;
    me.pp = 5;
    g
}

pub(crate) fn enemy(g: &mut Game, units: &[(u32, u32, i32, Keywords)]) {
    player_mut(g, Seat::Second).board = units
        .iter()
        .map(|&(id, card, life, kw)| make_unit(id, card, CardKind::Follower, 1, life, kw, 0))
        .collect();
}

pub(crate) fn cast(g: &mut Game, db: &CardDb) {
    g.step(db, Action::Play { hand: 0 })
        .expect("spell is playable");
}

pub(crate) fn mode_spell(count: cardsim_core::Value) -> CardDb {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(SPELL),
        name: "mode spell".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![
            Ability::new(
                Trigger::Spell,
                Effect::Modes(vec![
                    Effect::Damage(Target::EnemyLeader, 1.into()),
                    Effect::Damage(Target::EnemyLeader, 2.into()),
                    Effect::Damage(Target::EnemyLeader, 4.into()),
                ]),
            )
            .choose(ChoiceFilter::Mode(3), count),
        ],
        ..Default::default()
    });
    db
}
