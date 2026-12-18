//! 効果の段（`Effect`）のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::effect::{EvolveKind, Target};
use cardsim_core::{
    Ability, Actor, CardDb, CardDef, CardFilter, CardId, CardKind, ChoiceFilter, Effect,
    EvolutionKind, EvolutionMethod, Game, InstanceId, Keywords, Seat, Tribes, Trigger, TurnSide,
    Value, Watch,
};

/// (card:10113110) の【コンボ_3】を模したテスト用フォロワー。
/// 【コンボ】の条件を付けずに体力変更の処理を検査する。
pub(crate) const LILY: u32 = 730;

/// (card:10364110)：超進化したとき、相手フォロワーすべての攻撃力を4にする。
pub(crate) const HIMEKA: u32 = 731;

/// (card:10362210)：カウントダウン4のアミュレット。【アクト】で自身のカウントをX下げる（Xは自分のクレストの数）。
pub(crate) const TEMPLE: u32 = 733;

/// (card:90064310)：相手フォロワー1枚をランダムに消滅させ、自分のクレストのカウントをすべて1増やす。
pub(crate) const DESPAIR: u32 = 734;

/// (card:10153110)：自分のターンが終わるとき、自分のリーダーの体力を2回復する。
/// 自身が超進化後なら4回復に増え、さらに【バリア】を得る。
pub(crate) const CELES: u32 = 735;

/// (card:10252110)：自分の場の別のフォロワーが超進化するたび、そのフォロワーと自身を+2/+0する。
pub(crate) const PIYURA: u32 = 736;

/// (card:10104110)：《カードQ&A:10104110》の場面。超進化したとき、自分の場にいる進化前のフォロワーを1枚超進化させる。
pub(crate) const OLIVIE: u32 = 737;

/// (card:10002110)：《カードQ&A:10252110》の場面で超進化させられる側。
/// 【超進化時】だけを持ち、2回復の【進化時】は持たない。効果による超進化では働かない [rule:evolve.on-evolve-triggers]。
pub(crate) const ANRIETTE: u32 = 738;

/// (card:10313110)：場に出たとき、自身のコピーを1枚自分の場に出し、そのコピーを-0/-1する。
pub(crate) const UNITY: u32 = 739;

/// 場に出たとき+X/+0する。Xは手札にある人形フォロワーの数。
pub(crate) const HAND_PUPPETS: u32 = 740;

/// (card:90071110)：人形フォロワー。
pub(crate) const PUPPET: u32 = 741;

/// 場に出たとき+X/+0する。Xは手札にあるウィッチ・カードの数（クラスで絞る）。
pub(crate) const HAND_RUNE: u32 = 742;

/// 人形のタイプ（タイプID 15）。
pub(crate) const PUPPET_TRIBE: Tribes = Tribes::from_id(15);

pub(crate) fn effect_steps_db() -> CardDb {
    let mut db = db();
    let follower = |id: u32, cost: u8, atk: i32, life: i32, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("effect test {id}"),
        kind: CardKind::Follower,
        cost,
        atk,
        life,
        abilities,
        ..Default::default()
    };
    let spell = |id: u32, cost: u8, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("effect test {id}"),
        kind: CardKind::Spell,
        cost,
        abilities,
        ..Default::default()
    };
    db.insert(follower(
        LILY,
        2,
        1,
        3,
        vec![
            Ability::new(
                Trigger::Fanfare,
                Effect::SetStats {
                    target: Target::Chosen(0),
                    atk: None,
                    life: Some(1.into()),
                },
            )
            .choose(ChoiceFilter::EnemyFollower, 1),
        ],
    ));
    db.insert(follower(
        HIMEKA,
        6,
        0,
        4,
        vec![Ability::new(
            Trigger::SuperEvolve,
            Effect::SetStats {
                target: Target::EnemyFollowers,
                atk: Some(4.into()),
                life: None,
            },
        )],
    ));
    let mut temple = follower(
        TEMPLE,
        3,
        0,
        0,
        vec![Ability::new(
            Trigger::Engage(1),
            Effect::AddCountdown(Value::Neg(Box::new(Value::CrestCount))),
        )],
    );
    temple.kind = CardKind::Amulet;
    temple.countdown = Some(4);
    db.insert(temple);
    db.insert(spell(
        DESPAIR,
        2,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Banish(Target::RandomEnemyFollowers(1)),
                Effect::AddAllCrestCountdown(Value::Const(1)),
            ]),
        )],
    ));
    db.insert(follower(
        CELES,
        4,
        1,
        4,
        vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Effect::Seq(vec![
                Effect::Heal(
                    Target::OwnLeader,
                    Value::If(
                        Box::new(cardsim_core::Cond::ThisSuperEvolved),
                        Box::new(Value::Const(4)),
                        Box::new(Value::Const(2)),
                    ),
                ),
                Effect::If(
                    cardsim_core::Cond::ThisSuperEvolved,
                    Box::new(Effect::Grant(Target::This, Keywords::BARRIER.into())),
                ),
            ]),
        )],
    ));
    db.insert(follower(
        PIYURA,
        3,
        2,
        4,
        vec![Ability::new(
            Watch::on(Event::Evolved {
                kind: EvolutionKind::SuperEvolved,
                method: EvolutionMethod::Either,
            })
            .by(Actor::OtherAlly)
            .kind(CardKind::Follower),
            Effect::Seq(vec![
                Effect::Buff(Target::Entering, 2, 0),
                Effect::Buff(Target::This, 2, 0),
            ]),
        )],
    ));
    db.insert(follower(
        OLIVIE,
        7,
        4,
        4,
        vec![
            Ability::new(
                Trigger::SuperEvolve,
                Effect::EvolveTargets(Target::Chosen(0), EvolveKind::SuperEvolve),
            )
            .choose(ChoiceFilter::OtherAllyUnevolvedFollower, 1),
        ],
    ));
    db.insert(follower(
        ANRIETTE,
        3,
        3,
        3,
        vec![Ability::new(
            Trigger::SuperEvolve,
            Effect::Heal(Target::OwnLeader, 4.into()),
        )],
    ));
    db.insert(follower(
        UNITY,
        9,
        4,
        6,
        vec![Ability::new(
            Watch::on(Event::Entered),
            Effect::Seq(vec![
                Effect::CopyToBoard(Target::This, 1.into()),
                Effect::Buff(Target::Summoned, 0, -1),
            ]),
        )],
    ));
    db.insert(follower(
        HAND_PUPPETS,
        2,
        2,
        2,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::BuffX(
                Target::This,
                Value::HandCount(CardFilter {
                    kind: Some(CardKind::Follower),
                    tribe: PUPPET_TRIBE,
                    ..Default::default()
                }),
                Value::Const(0),
            ),
        )],
    ));
    db.insert(follower(
        HAND_RUNE,
        2,
        2,
        2,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::BuffX(
                Target::This,
                Value::HandCount(CardFilter {
                    class: Some(cardsim_core::Class::Rune),
                    ..Default::default()
                }),
                Value::Const(0),
            ),
        )],
    ));
    let mut puppet = follower(PUPPET, 1, 2, 2, Vec::new());
    puppet.tribes = PUPPET_TRIBE;
    db.insert(puppet);
    db
}

/// `hand` と10 PPを持つ先攻のメインの段階。
pub(crate) fn start(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 13);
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
