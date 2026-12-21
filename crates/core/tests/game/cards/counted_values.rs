//! 数える値（`Value`）のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, Game, InstanceId, Keywords,
    Seat, Tribes, Trigger, Value, Watch,
};

/// (card:10111130)：場に出たとき1枚引き、リーダーをX回復する。Xは手札の枚数。
pub(crate) const HAND_COUNT: u32 = 600;

/// (card:10114130)：場に出たとき+X/+Xする。Xは手札にある妖精フォロワーの数。
pub(crate) const HAND_FAIRIES: u32 = 601;

/// (card:90031110)。
pub(crate) const GOLEM: u32 = 602;

/// (card:10132120)：進化したときゴーレム1枚を場に出し、相手フォロワー全部にXダメージを与える。
/// Xは自分の場にいるゴーレムフォロワーの数。
pub(crate) const EMIL: u32 = 603;

/// (card:10371110)：場に出たとき+X/+Xする（Xは自分の場にある他のカードの数）。
pub(crate) const DESTROYER: u32 = 604;

/// Xが自分のクレストの数になる点で(card:10362210) と同じスペル。相手のリーダーへXダメージ。
pub(crate) const CREST_COUNT: u32 = 605;

/// (card:10163110)：自分のアミュレットをすべて破壊し、相手フォロワー全部とリーダーへXダメージ。Xはこの効果で破壊した枚数。
pub(crate) const SKULLFAIN: u32 = 606;

/// (card:10262310)：自分の場のフォロワーを1枚+0/+1し、相手フォロワー1枚をランダムに選んでXダメージ。
/// Xは+0/+1したフォロワーの体力。
pub(crate) const DIVINE_GUARD: u32 = 607;

/// (card:90034110)：4/5の式神。
pub(crate) const SHIKIGAMI_A: u32 = 608;

/// (card:90031140)：3/3の式神。
pub(crate) const SHIKIGAMI_B: u32 = 609;

/// (card:90034120)：場に出たとき+X/+Yする（X/Yはこのターンに破壊された自分の式神フォロワーの元の攻撃力と体力の合計）。
pub(crate) const NOBLE: u32 = 610;

/// 自分の式神フォロワーをすべて破壊する（破壊された記録を作るため）。
pub(crate) const DESTROY_SHIKIGAMI: u32 = 611;

/// 妖精のタイプ（タイプID 5）。
pub(crate) const FAIRY: Tribes = Tribes::from_id(5);

/// ゴーレムのタイプ（タイプID 12）。
pub(crate) const GOLEM_TRIBE: Tribes = Tribes::from_id(12);

/// 式神のタイプ（タイプID 13）。
pub(crate) const SHIKIGAMI: Tribes = Tribes::from_id(13);

pub(crate) fn counted_values_db() -> CardDb {
    let mut db = db();
    let follower = |id: u32, cost: u8, atk: i32, life: i32, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("value test {id}"),
        kind: CardKind::Follower,
        cost,
        atk,
        life,
        abilities,
        ..Default::default()
    };
    let spell = |id: u32, cost: u8, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("value test {id}"),
        kind: CardKind::Spell,
        cost,
        abilities,
        ..Default::default()
    };
    let heal_hand_count = Effect::Seq(vec![
        Effect::Draw(1.into()),
        Effect::Heal(
            Target::OwnLeader,
            Value::HandCount(cardsim_core::CardFilter::default()),
        ),
    ]);
    db.insert(follower(
        HAND_COUNT,
        2,
        2,
        2,
        vec![Ability::new(Trigger::Fanfare, heal_hand_count)],
    ));
    let fairies = Value::HandCount(cardsim_core::CardFilter {
        kind: Some(CardKind::Follower),
        tribe: FAIRY,
        ..Default::default()
    });
    db.insert(follower(
        HAND_FAIRIES,
        3,
        2,
        2,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::BuffX(Target::This, fairies.clone(), fairies),
        )],
    ));
    let mut golem = follower(GOLEM, 3, 1, 1, Vec::new());
    golem.tribes = GOLEM_TRIBE;
    db.insert(golem);
    db.insert(follower(
        EMIL,
        5,
        2,
        2,
        vec![Ability::new(
            Trigger::Evolve,
            Effect::Seq(vec![
                Effect::Summon(CardId::new(GOLEM), 1.into()),
                Effect::Damage(
                    Target::EnemyFollowers,
                    Value::AllyFollowerCountOfTribe(GOLEM_TRIBE),
                ),
            ]),
        )],
    ));
    db.insert(follower(
        DESTROYER,
        4,
        4,
        4,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::BuffX(
                Target::This,
                Value::OtherAllyCardCount,
                Value::OtherAllyCardCount,
            ),
        )],
    ));
    db.insert(spell(
        CREST_COUNT,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Damage(Target::EnemyLeader, Value::CrestCount),
        )],
    ));
    db.insert(follower(
        SKULLFAIN,
        6,
        4,
        4,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::Seq(vec![
                Effect::Destroy(Target::AllyAmulets),
                Effect::Damage(Target::EnemyFollowers, Value::DestroyedCount),
                Effect::Damage(Target::EnemyLeader, Value::DestroyedCount),
            ]),
        )],
    ));
    db.insert(spell(
        DIVINE_GUARD,
        1,
        vec![
            Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::Buff(Target::Chosen(0), 0, 1),
                    Effect::Damage(Target::RandomEnemyFollowers(1), Value::ChosenLife(0)),
                ]),
            )
            .choose(ChoiceFilter::AllyFollower, 1),
        ],
    ));
    for (id, atk, life) in [(SHIKIGAMI_A, 4, 5), (SHIKIGAMI_B, 3, 3)] {
        let mut def = follower(id, 2, atk, life, Vec::new());
        def.tribes = SHIKIGAMI;
        db.insert(def);
    }
    let mut noble = follower(
        NOBLE,
        10,
        1,
        1,
        vec![Ability::new(
            Watch::on(Event::Entered),
            Effect::BuffX(
                Target::This,
                Value::DestroyedTribeAtkThisTurn(SHIKIGAMI),
                Value::DestroyedTribeLifeThisTurn(SHIKIGAMI),
            ),
        )],
    );
    noble.tribes = SHIKIGAMI;
    db.insert(noble);
    db.insert(spell(
        DESTROY_SHIKIGAMI,
        1,
        vec![Ability::new(
            Trigger::Spell,
            Effect::Destroy(Target::AllyFollowersOfTribe(SHIKIGAMI)),
        )],
    ));
    db
}

/// `hand` と10 PPを持つ先攻のメインの段階。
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

pub(crate) fn my_unit(g: &mut Game, id: u32, card: u32, atk: i32, life: i32) -> InstanceId {
    my_unit_with_tribes(g, id, card, atk, life, Tribes::NONE)
}

pub(crate) fn my_unit_with_tribes(
    g: &mut Game,
    id: u32,
    card: u32,
    atk: i32,
    life: i32,
    tribes: Tribes,
) -> InstanceId {
    let unit = make_unit_with_tribes(
        id,
        card,
        CardKind::Follower,
        atk,
        life,
        Keywords::NONE,
        0,
        tribes,
    );
    let u = unit.id;
    player_mut(g, Seat::First).board.push(unit);
    u
}
