//! 【コンボ】のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, Cond, Effect, Game, Seat, Trigger,
    TurnSide, Value, Watch,
};

/// スペル。相手のリーダーへXダメージ。Xは自分の【コンボ】。
pub(crate) const X_SPELL: u32 = 200;

/// フォロワー1/1。場に出たとき【コンボ】を1増やす（(card:10011120) の形）。
pub(crate) const ADD_COMBO: u32 = 201;

/// フォロワー1/1。場に出たとき【コンボ】が3以上なら自身を+1/+1する（(card:10111110) の形）。
pub(crate) const COMBO_3_BUFF: u32 = 202;

/// スペル。フォロワー（id 1）を2枚自分の場に出す。
pub(crate) const SUMMON_SPELL: u32 = 203;

/// アミュレット。自分のターンが終わるとき【コンボ】が3以上ならデッキから1枚引く（(card:10113210) の形）。
pub(crate) const END_AMULET: u32 = 204;

/// スペル。デッキからX枚引く。Xの値は自分の【コンボ】（(card:10513310) の形）。
pub(crate) const DRAW_X: u32 = 205;

/// フォロワー3/3。場に出たとき相手のリーダーへXダメージ。Xは自身の攻撃力。
pub(crate) const ATK_X: u32 = 206;

pub(crate) fn combo_db() -> CardDb {
    let mut db = db();
    let card = |id: u32, kind: CardKind, atk: i32, life: i32, ability: Ability| CardDef {
        id: CardId::new(id),
        name: format!("combo test {id}"),
        kind,
        cost: 1,
        atk,
        life,
        abilities: vec![ability],
        ..Default::default()
    };
    db.insert(card(
        X_SPELL,
        CardKind::Spell,
        0,
        0,
        Ability::new(
            Trigger::Spell,
            Effect::Damage(Target::EnemyLeader, Value::Combo),
        ),
    ));
    db.insert(card(
        ADD_COMBO,
        CardKind::Follower,
        1,
        1,
        Ability::new(Trigger::Fanfare, Effect::AddCombo(1)),
    ));
    db.insert(card(
        COMBO_3_BUFF,
        CardKind::Follower,
        1,
        1,
        Ability::new(
            Trigger::Fanfare,
            Effect::If(
                Cond::ComboAtLeast(3),
                Box::new(Effect::Buff(Target::This, 1, 1)),
            ),
        ),
    ));
    db.insert(card(
        SUMMON_SPELL,
        CardKind::Spell,
        0,
        0,
        Ability::new(Trigger::Spell, Effect::Summon(CardId::new(1), 2.into())),
    ));
    db.insert(card(
        END_AMULET,
        CardKind::Amulet,
        0,
        0,
        Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Effect::If(Cond::ComboAtLeast(3), Box::new(Effect::Draw(1.into()))),
        ),
    ));
    db.insert(card(
        DRAW_X,
        CardKind::Spell,
        0,
        0,
        Ability::new(
            Trigger::Spell,
            Effect::RepeatX(Value::Combo, Box::new(Effect::Draw(1.into()))),
        ),
    ));
    db.insert(card(
        ATK_X,
        CardKind::Follower,
        3,
        3,
        Ability::new(
            Trigger::Fanfare,
            Effect::Damage(Target::EnemyLeader, Value::ThisAtk),
        ),
    ));
    db
}

/// `hand` と10 PPを持つ先攻のメインの段階。
pub(crate) fn setup(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 1);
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

pub(crate) fn play_first(g: &mut Game, db: &CardDb) {
    g.step(db, Action::Play { hand: 0 }).expect("playable");
}

pub(crate) fn enemy_life(g: &Game) -> i32 {
    g.player(Seat::Second).life
}
