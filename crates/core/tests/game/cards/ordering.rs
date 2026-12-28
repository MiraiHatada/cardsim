//! 処理待ちの順番のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::effect::{EvolveKind, FaithDef, FaithGain, Target};
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Cond, Effect, Game,
    Keywords, Rewrite, Seat, Trigger, TurnSide, Value, Watch, Zone,
};

pub(crate) const SPELL: u32 = 100;

/// 2/2。ラストワード：自分のフォロワーすべてに+1/+1。
pub(crate) const LW_BUFFER: u32 = 110;

/// 2/2。場に出たとき相手のフォロワーをすべて破壊する。
pub(crate) const ENTER_DESTROYER: u32 = 111;

/// 能力の無い2/2。
pub(crate) const PLAIN: u32 = 112;

/// 2/2。自分がスペルを使うたび、相手のリーダーへ2ダメージ。
pub(crate) const WATCHER: u32 = 113;

/// カウントダウン2のアミュレット。ラストワード：`PLAIN` を出す。
pub(crate) const AMULET_LW: u32 = 114;

/// カウントダウン1のアミュレット。ラストワード：`DIRECT_SUMMONER` を出す。
pub(crate) const AMULET_LW_DIRECT: u32 = 126;

/// カウントダウン1のアミュレット。ラストワード：持ち主のリーダーの体力を1戻す。
pub(crate) const AMULET_LW_HEAL: u32 = 128;

/// 手札のフォロワー。スペルブーストしたとき、自分の他のフォロワーは能力で破壊されなくなる。
pub(crate) const BOOSTED: u32 = 115;

/// デッキのフォロワー。引いたとき、相手のフォロワーをすべて破壊する。
pub(crate) const DRAWN_DESTROYER: u32 = 116;

/// 2/2。自分のフォロワーが出るたび、自身を+2/+2する。
pub(crate) const ENTER_BUFFER: u32 = 117;

/// 2/2。ラストワード：自分のフォロワーすべてを4/4にする。
pub(crate) const LW_SETTER: u32 = 118;

/// 2/2。ラストワード：`ENTER_GROWER` を出す。
pub(crate) const LW_SUMMONER: u32 = 119;

/// 2/2。場に出たとき、自身を+1/+1する。
pub(crate) const ENTER_GROWER: u32 = 120;

/// 1/1。【信仰】を持つ。ファンファーレ：自分の場の、これ以外の進化していないフォロワー1枚を進化させる。
/// その後、信仰値を-1して、`FAITH_REWARD` を手札に加える。信仰値は自分のフォロワーの進化で+1。
pub(crate) const FAITH_GROWER: u32 = 121;

/// 信仰の報酬。2/2。
pub(crate) const FAITH_REWARD: u32 = 122;

/// 2/2。デッキにある間、持ち主のターンが始まるときに【直接召喚】する。
/// 直接召喚で場に出た直後に、自身を3/3にする。
pub(crate) const DIRECT_SUMMONER: u32 = 123;

/// 2/2。持ち主のターンが始まるとき、`DIRECT_SUMMONER` が場にいれば、相手プレイヤーに3ダメージ、自分のフォロワーすべてに+1/+1。
pub(crate) const START_CHECKER: u32 = 124;

/// 手札のフォロワー。Xは0から始まる。【スペルブースト時】Xを+1し、相手プレイヤーにXダメージ。
pub(crate) const RAISE_X_PING: u32 = 125;

/// クレスト。カウントダウン1。ラストワード：`ENTER_GROWER` を出す。
pub(crate) const CREST_LW: u32 = 127;

pub(crate) fn order_db(spell: Effect) -> CardDb {
    let mut db = db();
    let follower = |id: u32, name: &str, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: name.to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        abilities,
        ..Default::default()
    };
    db.insert(CardDef {
        id: CardId::new(SPELL),
        name: "test spell".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Spell, spell)],
        ..Default::default()
    });
    db.insert(follower(
        LW_BUFFER,
        "2/2 last words: buff own followers",
        vec![Ability::new(
            Trigger::last_words(),
            Effect::Buff(Target::AllyFollowers, 1, 1),
        )],
    ));
    db.insert(follower(
        ENTER_DESTROYER,
        "2/2 this enters: destroy enemy followers",
        vec![Ability::new(
            Watch::on(Event::Entered),
            Effect::Destroy(Target::EnemyFollowers),
        )],
    ));
    db.insert(follower(PLAIN, "2/2", vec![]));
    db.insert(follower(
        WATCHER,
        "2/2 spell played: 2 to the enemy leader",
        vec![Ability::new(
            Watch::on(Event::Played)
                .by(Actor::Ally)
                .kind(CardKind::Spell),
            Effect::Damage(Target::EnemyLeader, 2.into()),
        )],
    ));
    db.insert(CardDef {
        id: CardId::new(AMULET_LW),
        name: "amulet countdown 2, last words: summon".to_string(),
        kind: CardKind::Amulet,
        cost: 2,
        countdown: Some(2),
        abilities: vec![Ability::new(
            Trigger::last_words(),
            Effect::Summon(CardId::new(PLAIN), 1.into()),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(AMULET_LW_DIRECT),
        name: "amulet countdown 1, last words: summon the direct summoner".to_string(),
        kind: CardKind::Amulet,
        cost: 1,
        countdown: Some(1),
        abilities: vec![Ability::new(
            Trigger::last_words(),
            Effect::Summon(CardId::new(DIRECT_SUMMONER), 1.into()),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(AMULET_LW_HEAL),
        name: "amulet countdown 1, last words: heal own leader".to_string(),
        kind: CardKind::Amulet,
        cost: 1,
        countdown: Some(1),
        abilities: vec![Ability::new(
            Trigger::last_words(),
            Effect::Heal(Target::OwnLeader, 1.into()),
        )],
        ..Default::default()
    });
    db.insert(follower(
        BOOSTED,
        "2/2 spellboosted: own followers become indestructible",
        vec![Ability::new(
            Trigger::spellboosted(),
            Effect::Grant(
                Target::OtherAllyFollowers,
                Rewrite::IndestructibleByAbilities.into(),
            ),
        )],
    ));
    db.insert(follower(
        DRAWN_DESTROYER,
        "2/2 drawn: destroy enemy followers",
        vec![Ability::new(
            Watch::on(Event::Drawn).at(Zone::HAND),
            Effect::Destroy(Target::EnemyFollowers),
        )],
    ));
    db.insert(follower(
        ENTER_BUFFER,
        "2/2 ally follower enters: +2/+2 to itself",
        vec![Ability::new(
            Watch::on(Event::Entered)
                .by(Actor::OtherAlly)
                .kind(CardKind::Follower),
            Effect::Buff(Target::This, 2, 2),
        )],
    ));
    db.insert(follower(
        LW_SETTER,
        "2/2 last words: own followers become 4/4",
        vec![Ability::new(
            Trigger::last_words(),
            Effect::SetStats {
                target: Target::AllyFollowers,
                atk: Some(4.into()),
                life: Some(4.into()),
            },
        )],
    ));
    db.insert(follower(
        LW_SUMMONER,
        "2/2 last words: summon the enter grower",
        vec![Ability::new(
            Trigger::last_words(),
            Effect::Summon(CardId::new(ENTER_GROWER), 1.into()),
        )],
    ));
    db.insert(follower(
        ENTER_GROWER,
        "2/2 this enters: +1/+1 to itself",
        vec![Ability::new(
            Watch::on(Event::Entered),
            Effect::Buff(Target::This, 1, 1),
        )],
    ));
    db.insert(CardDef {
        id: CardId::new(FAITH_GROWER),
        name: "faith grower".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        faith: Some(FaithDef {
            start: 0,
            gain: FaithGain::AllyEvolved,
        }),
        abilities: vec![
            Ability::new(
                Trigger::Fanfare,
                Effect::Seq(vec![
                    Effect::EvolveTargets(Target::Chosen(0), EvolveKind::Evolve),
                    Effect::PayFaith {
                        cost: 1,
                        then: Box::new(Effect::AddToHand(CardId::new(FAITH_REWARD), 1.into())),
                    },
                ]),
            )
            .choose(ChoiceFilter::OtherAllyUnevolvedFollower, 1),
        ],
        ..Default::default()
    });
    db.insert(follower(FAITH_REWARD, "2/2 reward", vec![]));
    db.insert(follower(
        DIRECT_SUMMONER,
        "2/2 deck: direct summon on own turn start",
        vec![
            Ability::new(
                Watch::on(Event::TurnStart(TurnSide::Own)).at(Zone::DECK),
                Effect::If(Cond::OwnTurn, Box::new(Effect::DirectSummon)),
            ),
            Ability::new(
                Watch::on(Event::DirectSummoned),
                Effect::SetStats {
                    target: Target::This,
                    atk: Some(3.into()),
                    life: Some(3.into()),
                },
            ),
        ],
    ));
    db.insert(follower(
        START_CHECKER,
        "2/2 own turn start: if the direct summoner is on the board, 3 to the enemy leader",
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            Effect::If(
                Cond::OwnNamedOnBoard(CardId::new(DIRECT_SUMMONER)),
                Box::new(Effect::Seq(vec![
                    Effect::Damage(Target::EnemyLeader, 3.into()),
                    Effect::Buff(Target::AllyFollowers, 1, 1),
                ])),
            ),
        )],
    ));
    db.insert(follower(
        RAISE_X_PING,
        "2/2 spellboosted: raise X by 1, then X damage to the enemy leader",
        vec![Ability::new(
            Trigger::spellboosted(),
            Effect::Seq(vec![
                Effect::RaiseX(1),
                Effect::Damage(Target::EnemyLeader, Value::XFrom(0)),
            ]),
        )],
    ));
    db.insert(CardDef {
        id: CardId::new(CREST_LW),
        name: "crest countdown 1, last words: summon the enter grower".to_string(),
        kind: CardKind::Crest,
        cost: 0,
        countdown: Some(1),
        abilities: vec![Ability::new(
            Trigger::last_words(),
            Effect::Summon(CardId::new(ENTER_GROWER), 1.into()),
        )],
        ..Default::default()
    });
    db
}

/// テストのスペルを手札の0番に持ち5 PPの `Seat::First` のメインの段階。
pub(crate) fn setup(db: &CardDb) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 1);
    let me = player_mut(&mut g, Seat::First);
    me.hand = vec![make_hand_card(900, SPELL)];
    me.max_pp = 5;
    me.pp = 5;
    g
}

pub(crate) fn cast(g: &mut Game, db: &CardDb) {
    g.step(db, Action::Play { hand: 0 }).expect("spell plays");
}

pub(crate) fn enemy(g: &mut Game, lives: &[i32]) {
    player_mut(g, Seat::Second).board = lives
        .iter()
        .enumerate()
        .map(|(i, &life)| {
            make_unit(
                500 + i as u32,
                2,
                CardKind::Follower,
                1,
                life,
                Keywords::NONE,
                0,
            )
        })
        .collect();
}

pub(crate) fn unit(id: u32, card: u32) -> cardsim_core::Unit {
    make_unit(id, card, CardKind::Follower, 2, 2, Keywords::NONE, 0)
}
