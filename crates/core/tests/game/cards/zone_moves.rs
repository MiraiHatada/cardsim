//! 割りふり・手札に戻す・手札から場に出す・手札をデッキに戻す・手札で働く能力のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::effect::{EvolveKind, Target};
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardFilter, CardId, CardKind, ChoiceFilter, Class,
    Effect, EvolutionKind, EvolutionMethod, Game, Keywords, Seat, Tribes, Trigger, TurnSide, Value,
    Watch, Zone,
};

/// スペル。相手フォロワー全部に5ダメージを割りふる。
pub(crate) const SPLIT5: u32 = 300;

/// スペル。自分の場のカード1枚を手札に戻す。
pub(crate) const BOUNCE_OWN: u32 = 301;

/// スペル。相手の場のフォロワーを1枚手札に戻す。
pub(crate) const BOUNCE_ENEMY: u32 = 302;

/// スペル。自分の手札のフォロワーを1枚自分の場に出す。
pub(crate) const PUT: u32 = 303;

/// スペル。自分の手札1枚をデッキに戻す。
pub(crate) const TO_DECK: u32 = 304;

/// スペル。手札にある間も働く。自分のターンが終わるとき、自身のコストを1下げる。プレイしても何もしない。
pub(crate) const HAND_END: u32 = 305;

/// スペル。手札にある間も、自分のフォロワーが進化するたび、自身のコストを1下げる。
pub(crate) const HAND_EVOLVED: u32 = 306;

/// スペル。手札にある間も、自分がカードをプレイするたび、ターン終了まで自身のコストを1下げる。
pub(crate) const HAND_PLAYED: u32 = 307;

/// フォロワー2/2。破壊されたとき、デッキから1枚引く。
pub(crate) const LW_DRAW: u32 = 308;

/// フォロワー1/1。場に出たとき、相手プレイヤーのリーダーへ1ダメージ。
pub(crate) const FANFARE_PING: u32 = 309;

/// スペル。自分の場にいる進化前のフォロワーをすべて進化させる。
pub(crate) const EVOLVE_ALL: u32 = 310;

/// スペル。自分の手札からフォロワー2枚を出す。
pub(crate) const PUT_TWO: u32 = 311;

/// スペル。デッキから引いた1枚のうちエルフ・フォロワーを場に出すことを2回行う。
pub(crate) const DRAW_PUT: u32 = 312;

/// エルフの1/1フォロワー。出たときに相手リーダーへ1点（ファンファーレが働かないことの目印）。
pub(crate) const FOREST_FOLLOWER: u32 = 313;

/// フォロワー。自分のターン終了時、`DRAW_PUT` と同じことをする。
pub(crate) const DRAW_PUT_END: u32 = 314;

/// スペル。手札にあるコストが2以下のフォロワーをまとめて `CHEAP_COPY` に変身させる。
pub(crate) const TRANSFORM_CHEAP: u32 = 315;

/// コスト3のフォロワー。手札にある間も、自分のプレイのたびにターン終了まで自身のコストを-1する。
pub(crate) const COSTLY: u32 = 316;

/// 変身先のコスト1のフォロワー。
pub(crate) const CHEAP_COPY: u32 = 317;

/// エルフ・フォロワーだけを通すフィルター。
fn forest_follower_filter() -> cardsim_core::CardFilter {
    cardsim_core::CardFilter {
        kind: Some(CardKind::Follower),
        class: Some(Class::Forest),
        ..Default::default()
    }
}

/// デッキから引いた1枚のうちエルフ・フォロワーを場に出すことを2回行う。
fn draw_and_put_forest_followers() -> Effect {
    Effect::Repeat(
        2,
        Box::new(Effect::Seq(vec![
            Effect::Draw(1.into()),
            Effect::PutOnBoard(Target::Added, forest_follower_filter()),
        ])),
    )
}

pub(crate) fn mech_db() -> CardDb {
    let mut db = db();
    let spell = |id: u32, cost: u8, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("mechanism test {id}"),
        kind: CardKind::Spell,
        cost,
        abilities,
        ..Default::default()
    };
    let cost_down = |trigger: Trigger| Ability::new(trigger, Effect::ModifyCost(Target::This, -1));
    for def in [
        spell(
            SPLIT5,
            1,
            vec![Ability::new(
                Trigger::Spell,
                Effect::SplitDamage(Target::EnemyFollowers, 5.into()),
            )],
        ),
        spell(
            BOUNCE_OWN,
            1,
            vec![
                Ability::new(Trigger::Spell, Effect::ReturnToHand(Target::Chosen(0)))
                    .choose(ChoiceFilter::AllyCard, 1),
            ],
        ),
        spell(
            BOUNCE_ENEMY,
            1,
            vec![
                Ability::new(Trigger::Spell, Effect::ReturnToHand(Target::Chosen(0)))
                    .choose(ChoiceFilter::EnemyFollower, 1),
            ],
        ),
        spell(
            PUT,
            1,
            vec![
                Ability::new(Trigger::Spell, Effect::PutFromHand(0))
                    .choose(ChoiceFilter::AllyHandFollower, 1),
            ],
        ),
        spell(
            TO_DECK,
            1,
            vec![
                Ability::new(Trigger::Spell, Effect::HandToDeck(0))
                    .choose(ChoiceFilter::AllyHandCard, 1),
            ],
        ),
        spell(
            HAND_END,
            5,
            vec![cost_down(
                Watch::on(Event::TurnEnd(TurnSide::Own))
                    .at(Zone::HAND)
                    .into(),
            )],
        ),
        spell(
            HAND_EVOLVED,
            5,
            vec![cost_down(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either,
                })
                .by(Actor::Ally)
                .at(Zone::HAND)
                .kind(CardKind::Follower)
                .into(),
            )],
        ),
        spell(
            HAND_PLAYED,
            5,
            vec![Ability::new(
                Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
                Effect::ModifyCostUntilEndOfTurn(Target::This, -1),
            )],
        ),
        spell(
            EVOLVE_ALL,
            1,
            vec![Ability::new(
                Trigger::Spell,
                Effect::EvolveTargets(Target::AllyUnevolvedFollowers, EvolveKind::Evolve),
            )],
        ),
        spell(
            PUT_TWO,
            1,
            vec![
                Ability::new(Trigger::Spell, Effect::PutFromHand(0))
                    .choose(ChoiceFilter::AllyHandFollower, 2),
            ],
        ),
        spell(
            DRAW_PUT,
            1,
            vec![Ability::new(
                Trigger::Spell,
                draw_and_put_forest_followers(),
            )],
        ),
    ] {
        db.insert(def);
    }
    db.insert(CardDef {
        id: CardId::new(DRAW_PUT_END),
        name: "end turn draw and put".to_string(),
        class: Class::Forest,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            draw_and_put_forest_followers(),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(FOREST_FOLLOWER),
        name: "forest follower 1/1 ping".to_string(),
        class: Class::Forest,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Trigger::Fanfare,
            Effect::Damage(Target::EnemyLeader, 1.into()),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(LW_DRAW),
        name: "2/2 last words: draw".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        abilities: vec![Ability::new(Trigger::last_words(), Effect::Draw(1.into()))],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(FANFARE_PING),
        name: "1/1 fanfare: ping".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Trigger::Fanfare,
            Effect::Damage(Target::EnemyLeader, 1.into()),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(TRANSFORM_CHEAP),
        name: "transform cheap followers in hand".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Transform(
                Target::AllyHandCardsMatching(CardFilter {
                    kind: Some(CardKind::Follower),
                    max_cost: Some(2),
                    ..Default::default()
                }),
                CardId::new(CHEAP_COPY),
            ),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(COSTLY),
        name: "3-cost follower: cost down on play".to_string(),
        kind: CardKind::Follower,
        cost: 3,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::Played).by(Actor::Ally).at(Zone::HAND),
            Effect::ModifyCostUntilEndOfTurn(Target::This, -1),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(CHEAP_COPY),
        name: "1-cost follower".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        ..Default::default()
    });
    db
}

pub(crate) fn setup(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 3);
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

pub(crate) fn unit(id: u32, card: u32, life: i32) -> cardsim_core::Unit {
    make_unit(id, card, CardKind::Follower, 1, life, Keywords::NONE, 0)
}

pub(crate) fn play(g: &mut Game, db: &CardDb, hand: usize) {
    g.step(db, Action::Play { hand }).expect("playable");
}

pub(crate) fn lives(g: &Game, seat: Seat) -> Vec<i32> {
    g.player(seat).board.iter().map(|u| u.life).collect()
}

// ----- ステータス上昇時・デッキから場に出す・コピー ------------------

/// フォロワー1/1。攻撃力か体力が場で上がるたび、相手のリーダーへ1ダメージ。
pub(crate) const STAT_WATCH: u32 = 320;

pub(crate) fn stat_up_and_copy_db() -> CardDb {
    let mut db = mech_db();
    let spell = |id: u32, effect: Effect| CardDef {
        id: CardId::new(id),
        name: format!("mechanism2 test {id}"),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Spell, effect)],
        ..Default::default()
    };
    db.insert(CardDef {
        id: CardId::new(STAT_WATCH),
        name: "1/1 stat watcher".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::StatRaised),
            Effect::Damage(Target::EnemyLeader, 1.into()),
        )],
        ..Default::default()
    });
    for def in [
        spell(321, Effect::Buff(Target::AllyFollowers, 1, 0)),
        spell(322, Effect::Buff(Target::AllyFollowers, 0, 1)),
        spell(323, Effect::Buff(Target::AllyFollowers, -1, 0)),
        spell(324, Effect::BuffUntilEndOfTurn(Target::AllyFollowers, 1)),
        spell(
            325,
            Effect::SummonFromDeck {
                filter: cardsim_core::CardFilter {
                    kind: Some(CardKind::Follower),
                    max_cost: Some(2),
                    ..Default::default()
                },
                count: 2,
                distinct: true,
            },
        ),
        spell(326, Effect::CopyEnemyHand(1)),
        spell(327, Effect::CopyEnemyDeck(5)),
        spell(
            328,
            Effect::BuffX(
                Target::AllyFollowers,
                cardsim_core::Value::Combo,
                cardsim_core::Value::Combo,
            ),
        ),
    ] {
        db.insert(def);
    }
    db
}

// ----- 手札で働く ------------------------------------------------------------

pub(crate) fn cost_of(g: &Game, db: &CardDb, card: u32) -> u8 {
    let h = g
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(card))
        .unwrap();
    h.cost(db.get(h.card()))
}

// ----- 手札の条件つきの捨てる ----------------------------------------------

/// 証拠タイプのアミュレット。
pub(crate) const CLUE_AMULET: u32 = 330;

/// 証拠タイプではないアミュレット。
pub(crate) const PLAIN_AMULET: u32 = 331;

/// 2枚目の証拠アミュレット。候補をカードIDで区別するために、1枚目と別のIDにする。
pub(crate) const OTHER_CLUE_AMULET: u32 = 334;

/// スペル。手札の証拠アミュレットをすべて捨て、その枚数だけ相手リーダーにダメージ。
pub(crate) const DISCARD_ALL_CLUES: u32 = 332;

/// スペル。手札に証拠アミュレットがあれば、その中から1枚を乱数で捨て、相手リーダーに1ダメージ。
pub(crate) const DISCARD_ONE_CLUE: u32 = 333;

/// スペル。手札からランダムに1枚捨てた場合に、相手リーダーへ1ダメージ。
pub(crate) const DISCARD_RANDOM_ANY: u32 = 336;

fn clue_filter() -> CardFilter {
    CardFilter {
        kind: Some(CardKind::Amulet),
        tribe: Tribes::CLUE,
        ..CardFilter::ANY
    }
}

pub(crate) fn discard_db() -> CardDb {
    let mut db = db();
    for (id, tribes) in [
        (CLUE_AMULET, Tribes::CLUE),
        (OTHER_CLUE_AMULET, Tribes::CLUE),
        (PLAIN_AMULET, Tribes::NONE),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("discard test amulet {id}"),
            kind: CardKind::Amulet,
            cost: 1,
            tribes,
            ..Default::default()
        });
    }
    let spell = |id: u32, effect: Effect| CardDef {
        id: CardId::new(id),
        name: format!("discard test spell {id}"),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Spell, effect)],
        ..Default::default()
    };
    db.insert(spell(
        DISCARD_ALL_CLUES,
        Effect::Seq(vec![
            Effect::DiscardHandMatching(clue_filter()),
            Effect::Damage(Target::EnemyLeader, Value::DiscardedCount),
        ]),
    ));
    db.insert(spell(
        DISCARD_ONE_CLUE,
        Effect::DiscardRandomHandMatching {
            filter: clue_filter(),
            then: Box::new(Effect::Damage(Target::EnemyLeader, 1.into())),
        },
    ));
    db.insert(spell(
        DISCARD_RANDOM_ANY,
        Effect::DiscardRandomHandMatching {
            filter: CardFilter::ANY,
            then: Box::new(Effect::Damage(Target::EnemyLeader, 1.into())),
        },
    ));
    db
}
