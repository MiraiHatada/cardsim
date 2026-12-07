//! 選ぶ候補（`ChoiceFilter`）のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, Game, InstanceId,
    Keywords, Pick, Seat, Trigger,
};

/// (card:10161110)：進化したとき、手札のアミュレット1枚のコストを-1する。
pub(crate) const PRIEST: u32 = 700;

/// (card:10204110)：場に出たとき、相手プレイヤーの場のカード1枚を消滅させる。
pub(crate) const ODIN: u32 = 701;

/// (card:10201310)：場のフォロワー1枚を+2/-2する。
pub(crate) const REVERSE_CHANGE: u32 = 702;

/// (card:10261110)：進化したとき、超進化後の相手フォロワー1枚を破壊する。
pub(crate) const CRUSHER: u32 = 703;

/// (card:10272120)：進化したとき、攻撃力4以下の相手フォロワー1枚を消滅させ、コピーを1枚自分の場に出す。
pub(crate) const AKIM: u32 = 704;

/// (card:10262310)：自分の場の【守護】持ちフォロワー1枚を+0/+1し、相手フォロワー1枚をランダムに選んでXダメージ。
/// Xは+0/+1したフォロワーの体力。
pub(crate) const DIVINE_GUARD: u32 = 705;

pub(crate) fn choice_filters_db() -> CardDb {
    let mut db = db();
    let follower = |id: u32, cost: u8, atk: i32, life: i32, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("choice test {id}"),
        kind: CardKind::Follower,
        cost,
        atk,
        life,
        abilities,
        ..Default::default()
    };
    let spell = |id: u32, cost: u8, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("choice test {id}"),
        kind: CardKind::Spell,
        cost,
        abilities,
        ..Default::default()
    };
    db.insert(follower(
        PRIEST,
        3,
        2,
        2,
        vec![
            Ability::new(Trigger::Evolve, Effect::ModifyCost(Target::Chosen(0), -1))
                .choose(ChoiceFilter::AllyHandAmulet, 1),
        ],
    ));
    db.insert(follower(
        ODIN,
        7,
        4,
        2,
        vec![
            Ability::new(Trigger::Fanfare, Effect::Banish(Target::Chosen(0)))
                .choose(ChoiceFilter::EnemyBoardCard, 1),
        ],
    ));
    db.insert(spell(
        REVERSE_CHANGE,
        2,
        vec![
            Ability::new(Trigger::Spell, Effect::Buff(Target::Chosen(0), 2, -2))
                .choose(ChoiceFilter::BoardFollower, 1),
        ],
    ));
    let mut crusher = follower(
        CRUSHER,
        3,
        2,
        4,
        vec![
            Ability::new(Trigger::Evolve, Effect::Destroy(Target::Chosen(0)))
                .choose(ChoiceFilter::EnemySuperEvolvedFollower, 1),
        ],
    );
    crusher.keywords = Keywords::WARD;
    db.insert(crusher);
    db.insert(follower(
        AKIM,
        5,
        3,
        3,
        vec![
            Ability::new(Trigger::Evolve, Effect::StealCopy(Target::Chosen(0)))
                .choose(ChoiceFilter::EnemyFollowerAtkAtMost(4), 1),
        ],
    ));
    db.insert(spell(
        DIVINE_GUARD,
        1,
        vec![
            Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::Buff(Target::Chosen(0), 0, 1),
                    Effect::Damage(
                        Target::RandomEnemyFollowers(1),
                        cardsim_core::Value::ChosenLife(0),
                    ),
                ]),
            )
            .choose(ChoiceFilter::AllyFollowerWithKeyword(Keywords::WARD), 1),
        ],
    ));
    db
}

/// `hand` と10 PPを持つ先攻のメインの段階。
pub(crate) fn start(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 7);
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
    me.turns_taken = 5;
    me.ep = 2;
    g.turn = 5;
}
