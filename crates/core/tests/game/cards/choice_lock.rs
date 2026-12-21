//! 相手の能力が選ぶ対象を制限するキーワードのテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, Evolution, Game,
    InstanceId, Keywords, Pick, Seat, Trigger,
};

/// (card:90074120)：1/6。相手の能力が選ぶ対象をこのカードだけに絞る。
pub(crate) const LLOYD: u32 = 780;

/// 《カードQ&A:90074120》の場面に立つ【守護】のフォロワーの偽物（1/6）。
/// 実在の(card:10174120) は5/5で【守護】を持たない。
pub(crate) const ORKIS: u32 = 781;

/// (card:10201310)：場のフォロワー1枚を+2/-2する。
pub(crate) const REVERSE_CHANGE: u32 = 782;

/// (card:10261110)：進化したとき、超進化後の相手フォロワー1枚を破壊する。
pub(crate) const CRUSHER: u32 = 783;

/// (card:10173120) の【超進化時】を模した選択テスト用フォロワー。
/// 2枚選び、その両方を破壊する。《カードQ&A:90074120》。
pub(crate) const SYLVIA: u32 = 784;

pub(crate) fn follower(id: u32, cost: u8, atk: i32, life: i32, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("choice test {id}"),
        kind: CardKind::Follower,
        cost,
        atk,
        life,
        abilities,
        ..Default::default()
    }
}

pub(crate) fn spell(id: u32, cost: u8, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("choice test {id}"),
        kind: CardKind::Spell,
        cost,
        abilities,
        ..Default::default()
    }
}

pub(crate) fn choice_lock_db() -> CardDb {
    let mut db = db();
    let mut lloyd = follower(LLOYD, 3, 1, 6, Vec::new());
    // 相手の選択肢をこのカードだけに絞るキーワード（【守護】も持つ）。
    lloyd.keywords = Keywords::WARD | Keywords::CHOICE_LOCK;
    db.insert(lloyd);
    let mut orkis = follower(ORKIS, 3, 1, 6, Vec::new());
    orkis.keywords = Keywords::WARD;
    db.insert(orkis);
    db.insert(spell(
        REVERSE_CHANGE,
        2,
        vec![
            Ability::new(Trigger::Spell, Effect::Buff(Target::Chosen(0), 2, -2))
                .choose(ChoiceFilter::BoardFollower, 1),
        ],
    ));
    db.insert(follower(
        CRUSHER,
        3,
        2,
        4,
        vec![
            Ability::new(Trigger::Evolve, Effect::Destroy(Target::Chosen(0)))
                .choose(ChoiceFilter::EnemySuperEvolvedFollower, 1),
        ],
    ));
    db.insert(follower(
        SYLVIA,
        6,
        5,
        5,
        vec![
            Ability::new(Trigger::SuperEvolve, Effect::Destroy(Target::AllChosen))
                .choose(ChoiceFilter::EnemyFollower, 2),
        ],
    ));
    db
}

/// `hand` と10 PPを持つ先攻のメインの段階。
pub(crate) fn start(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 23);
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

pub(crate) fn my_unit(g: &mut Game, id: u32, card: u32, atk: i32, life: i32) -> InstanceId {
    let unit = make_unit(id, card, CardKind::Follower, atk, life, Keywords::NONE, 0);
    let u = unit.id;
    player_mut(g, Seat::First).board.push(unit);
    u
}

pub(crate) fn enemy_unit(g: &mut Game, id: u32, card: u32, atk: i32, life: i32) -> InstanceId {
    let unit = make_unit(id, card, CardKind::Follower, atk, life, Keywords::NONE, 0);
    let u = unit.id;
    player_mut(g, Seat::Second).board.push(unit);
    u
}

/// 選択中の候補（`Phase::Choosing`）。
pub(crate) fn picks(g: &Game, db: &CardDb) -> Vec<Pick> {
    g.legal_actions(db)
        .into_iter()
        .filter_map(|a| match a {
            Action::Choose(p) => Some(p),
            _ => None,
        })
        .collect()
}

/// 【進化】できるターンにする（先攻は5ターン目から）。
pub(crate) fn ready_to_evolve(g: &mut Game) {
    let me = player_mut(g, Seat::First);
    me.turns_taken = 7;
    me.ep = 2;
    me.sep = 2;
    g.turn = 7;
}

/// (card:90074120)を相手の場に置く。
/// 場のカードはテストが pub の欄で作るので、キーワードも書き込む（相手の選択肢をこのカードだけに絞るキーワード）。
pub(crate) fn enemy_lloyd(g: &mut Game, id: u32) {
    enemy_unit(g, id, LLOYD, 1, 6);
    let i = g.player(Seat::Second).board.len() - 1;
    player_mut(g, Seat::Second).board[i].keyword_parts =
        cardsim_core::Timed::settled(Keywords::WARD | Keywords::CHOICE_LOCK);
    player_mut(g, Seat::Second).board[i].refresh_keywords();
}

/// 超進化後の(card:90074120)を相手の場に置く。
pub(crate) fn enemy_super_evolved_lloyd(g: &mut Game, id: u32) {
    enemy_lloyd(g, id);
    let i = g.player(Seat::Second).board.len() - 1;
    player_mut(g, Seat::Second).board[i].evolution = Evolution::SuperEvolved;
}

/// 超進化後のフォロワーを1体置く（`ChoiceFilter::EnemySuperEvolvedFollower` の候補になる）。
pub(crate) fn enemy_super_evolved(g: &mut Game, id: u32, card: u32) {
    enemy_unit(g, id, card, 1, 6);
    let i = g.player(Seat::Second).board.len() - 1;
    player_mut(g, Seat::Second).board[i].evolution = Evolution::SuperEvolved;
}
