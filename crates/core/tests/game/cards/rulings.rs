//! 公式のFAQ・カードのQ&Aが決めたルールのテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::effect::Event;
use cardsim_core::effect::{EvolveKind, Target};
use cardsim_core::state::Faith;
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Cond, Crest, Effect, Game, Keywords,
    Seat, Trigger, TurnSide, Watch,
};

/// スペル。両方のリーダーへ3ダメージ。
pub(crate) const BOTH3: u32 = 400;

/// スペル。相手のリーダーへ3ダメージ、自分のリーダーへ2ダメージ（(card:10153310) の形）。
pub(crate) const SNAKE: u32 = 401;

/// フォロワー1/2。破壊されたとき自分のリーダーを2回復する（(card:90054120) の形）。
pub(crate) const LW_HEAL: u32 = 402;

/// フォロワー3/3。攻撃したとき、交戦した相手を破壊する。
pub(crate) const ATTACK_KILL: u32 = 403;

/// フォロワー1/1【潜伏】。自分のターンが終わるとき、相手のリーダーへ1ダメージ。
pub(crate) const STEALTH_PING: u32 = 404;

/// フォロワー1/1。場に出たとき相手のリーダーへ1ダメージを与え、自身は【潜伏】を得る（(card:10123120) の形）。
pub(crate) const PING_THEN_STEALTH: u32 = 405;

/// フォロワー1/1。自分のターンが終わるとき、自身が進化後なら相手のリーダーへ2ダメージ（(card:10461120) の形）。
pub(crate) const END_IF_EVOLVED: u32 = 406;

/// フォロワー1/1。自分のターンが終わるとき、自分の場にいる進化前のフォロワーをすべて進化させる（(card:10464110) の形）。
pub(crate) const END_EVOLVE_ALL: u32 = 407;

/// フォロワー1/1。相手のフォロワーが出るたび、相手のリーダーへ1ダメージ（(card:10224120) の形）。
pub(crate) const ENEMY_ENTERS_PING: u32 = 408;

/// フォロワー1/1。場に出たとき相手のフォロワーをすべて破壊する。
pub(crate) const FANFARE_WIPE: u32 = 409;

/// クレスト。自分のフォロワーが出るたび、そのフォロワーを-1/-1する（(card:10314112) の形）。
pub(crate) const CREST_ENTER_SHRINK: u32 = 410;

/// クレスト。フォロワーをプレイするたび、そのフォロワーは進化する（(card:10554112) の形）。
pub(crate) const CREST_PLAY_EVOLVE: u32 = 411;

/// クレスト。自分のリーダーが回復するたび、自分のターンに1回だけ自分のリーダーへ1ダメージ。
pub(crate) const CREST_HEAL_PING: u32 = 412;

/// スペル。相手のリーダーの体力を1回復する。
pub(crate) const HEAL_ENEMY: u32 = 413;

/// スペル。自分のリーダーの体力を1回復する。
pub(crate) const HEAL_OWN: u32 = 414;

/// スペル。自分はクレストを得て、デッキから1枚引く。
pub(crate) const GAIN_CREST_DRAW: u32 = 415;

/// 能力の無いクレスト（`GAIN_CREST_DRAW` が与えるもの）。
pub(crate) const PLAIN_CREST: u32 = 416;

/// リーダーエリアの枠を埋めるのに使う、能力の無いクレスト。
pub(crate) const FILLER_CREST: u32 = 420;

/// フォロワー1/1。自分のターンが終わるとき、相手のリーダーへXダメージ。Xは自身が進化後なら2、進化前なら0。
/// （(card:10742120) の「1回復ではなく2回復」の形）
pub(crate) const END_VALUE_IF_EVOLVED: u32 = 430;

/// フォロワー1/1。自分のターンが終わるとき、デッキから1枚引く。
/// 手札にスペルがあれば相手のリーダーへ2ダメージ（(card:10863210) の形。引く段の後の条件）。
pub(crate) const END_DRAW_THEN_IF: u32 = 431;

/// フォロワー1/1。
/// 自分のターンが終わるとき、デッキから1枚引き、その後、手札にスペルがあれば相手のリーダーへ2ダメージ（(card:10553312) の形）。
pub(crate) const END_DRAW_AFTERWARDS_IF: u32 = 432;

/// 相手フォロワー全部とリーダーへ2ダメージを与える効果を2つの段に分けたもの。
pub(crate) const TWO_STEP_DAMAGE: u32 = 440;

/// 同じ効果を1つの段で書いたもの（`Target::EnemyFollowersAndLeader`）。
pub(crate) const ONE_STEP_DAMAGE: u32 = 441;

/// フォロワー1/1。ターン開始時の能力で敵リーダーの体力をX減らす。Xは持ち主の手札の枚数。
/// そのターンのドローより先に働く [rule:turn-start.order]。
pub(crate) const START_PING_BY_HAND: u32 = 450;

/// クレスト。ターン終了時、持ち主はデッキから1枚引く [rule:turn-end.order]。
pub(crate) const CREST_END_DRAW: u32 = 451;

/// フォロワー1/1。ターン終了時の能力で敵リーダーの体力をX減らす。Xは持ち主の手札の枚数。
pub(crate) const END_PING_BY_HAND: u32 = 452;

/// クレスト。相手のターンの終わりに、持ち主はデッキから1枚引く [rule:turn-end.enemy-crests]。
pub(crate) const CREST_OPP_END_DRAW: u32 = 453;

/// フォロワー1/1。相手のターンの終わりに、敵リーダーの体力をX減らす。Xは持ち主の手札の枚数。
pub(crate) const OPP_END_PING_BY_HAND: u32 = 454;

/// フォロワー1/1。破壊されたとき、敵リーダーの体力を1減らす [rule:lastword.destroyed-order]。
pub(crate) const LW_PING_ENEMY: u32 = 455;

/// フォロワー1/1。破壊されたとき、持ち主のリーダーの体力を1戻す [rule:lastword.destroyed-order]。
pub(crate) const LW_HEAL_OWN: u32 = 456;

/// スペル。持ち主のリーダーの体力を2戻してから1減らす。
/// 段の順で結果が変わる（回復が先なら満タンで0回復、その後に1減る） [rule:resolve.text-order]。
pub(crate) const HEAL_THEN_HURT: u32 = 457;

/// スペル。両方の場のフォロワーを1つの段でまとめて破壊する。
pub(crate) const WIPE_FOLLOWERS: u32 = 458;

/// フォロワー1/1。【ファンファーレ】で1枚引いた後に【モード】の選択肢（1つ）が働く。
/// 選択肢は「その能力が働く」の文の位置で働く [rule:mode.at-trigger-sentence]。
pub(crate) const LEAD_THEN_MODE: u32 = 459;

/// スペル。手札のカード1枚を選び、ターン終了までそのコストを1にする [rule:cost.temp-set-then-mod]。
pub(crate) const SET_COST_UNTIL_END: u32 = 460;

/// スペル。手札のカード1枚を選び、そのコストを+2する [rule:cost.temp-set-then-mod]。
pub(crate) const RAISE_HAND_COST: u32 = 461;

/// クレスト。カウントダウン1。ターン開始に敵リーダーへ1点。
pub(crate) const CREST_START_PING_ONE: u32 = 462;

/// クレスト。カウントダウン1。ラストワードで持ち主のリーダーの体力を1増やす。
pub(crate) const CREST_LAST_WORD_HEAL_ONE: u32 = 463;

/// フォロワー1/1。ターン開始に、持ち主のリーダーの体力が19以下なら敵リーダーへ1点。
pub(crate) const START_PING_IF_HURT: u32 = 464;

/// クレスト。自分のターン開始時、手札すべてのコストをターン終了まで+1する（(card:10574112) の（1）の形）。
pub(crate) const CREST_RAISE_HAND: u32 = 465;

/// アミュレット。ラストワードで2枚引く（(card:10161210) の形）。
pub(crate) const AMULET_LW_DRAW_TWO: u32 = 466;

pub(crate) fn faq_db() -> CardDb {
    let mut db = db();
    let spell = |id: u32, effect: Effect| CardDef {
        id: CardId::new(id),
        name: format!("faq test {id}"),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Spell, effect)],
        ..Default::default()
    };
    let follower =
        |id: u32, atk: i32, life: i32, keywords: Keywords, abilities: Vec<Ability>| CardDef {
            id: CardId::new(id),
            name: format!("faq test {id}"),
            kind: CardKind::Follower,
            cost: 1,
            atk,
            life,
            keywords,
            abilities,
            ..Default::default()
        };
    let crest = |id: u32, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("faq test crest {id}"),
        kind: CardKind::Crest,
        abilities,
        ..Default::default()
    };
    let none = Keywords::NONE;
    for def in [
        spell(BOTH3, Effect::Damage(Target::AllLeaders, 3.into())),
        spell(
            SNAKE,
            Effect::Seq(vec![
                Effect::Damage(Target::EnemyLeader, 3.into()),
                Effect::Damage(Target::OwnLeader, 2.into()),
            ]),
        ),
        follower(
            LW_HEAL,
            1,
            2,
            none,
            vec![Ability::new(
                Trigger::last_words(),
                Effect::Heal(Target::OwnLeader, 2.into()),
            )],
        ),
        follower(
            ATTACK_KILL,
            3,
            3,
            none,
            vec![Ability::new(
                Trigger::strike(),
                Effect::Destroy(Target::Engaged),
            )],
        ),
        follower(
            STEALTH_PING,
            1,
            1,
            Keywords::AMBUSH,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Damage(Target::EnemyLeader, 1.into()),
            )],
        ),
        follower(
            PING_THEN_STEALTH,
            1,
            1,
            none,
            vec![Ability::new(
                Trigger::Fanfare,
                Effect::Seq(vec![
                    Effect::Damage(Target::EnemyLeader, 1.into()),
                    Effect::Grant(Target::This, Keywords::AMBUSH.into()),
                ]),
            )],
        ),
        follower(
            END_IF_EVOLVED,
            1,
            1,
            none,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::If(
                    Cond::ThisEvolved,
                    Box::new(Effect::Damage(Target::EnemyLeader, 2.into())),
                ),
            )],
        ),
        follower(
            END_EVOLVE_ALL,
            1,
            1,
            none,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::EvolveTargets(Target::AllyUnevolvedFollowers, EvolveKind::Evolve),
            )],
        ),
        follower(
            ENEMY_ENTERS_PING,
            1,
            1,
            none,
            vec![Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::Enemy)
                    .kind(CardKind::Follower),
                Effect::Damage(Target::EnemyLeader, 1.into()),
            )],
        ),
        follower(
            FANFARE_WIPE,
            1,
            1,
            none,
            vec![Ability::new(
                Trigger::Fanfare,
                Effect::Destroy(Target::EnemyFollowers),
            )],
        ),
        crest(
            CREST_ENTER_SHRINK,
            vec![Ability::new(
                Watch::on(Event::Entered)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower),
                Effect::Buff(Target::Entering, -1, -1),
            )],
        ),
        crest(
            CREST_PLAY_EVOLVE,
            vec![Ability::new(
                Watch::on(Event::Played)
                    .by(Actor::OtherAlly)
                    .kind(CardKind::Follower),
                Effect::EvolveTargets(Target::Entering, EvolveKind::Evolve),
            )],
        ),
        crest(
            CREST_HEAL_PING,
            vec![Ability::new(
                Watch::on(Event::LeaderHealed).by(Actor::Ally),
                Effect::OncePerTurn(Box::new(Effect::Damage(Target::OwnLeader, 1.into()))),
            )],
        ),
        spell(HEAL_ENEMY, Effect::Heal(Target::EnemyLeader, 1.into())),
        spell(HEAL_OWN, Effect::Heal(Target::OwnLeader, 1.into())),
        spell(
            GAIN_CREST_DRAW,
            Effect::Seq(vec![
                Effect::GainCrest {
                    crest: CardId::new(PLAIN_CREST),
                    enemy: false,
                },
                Effect::Draw(1.into()),
            ]),
        ),
        crest(PLAIN_CREST, Vec::new()),
    ] {
        db.insert(def);
    }
    for k in 0..5 {
        db.insert(crest(FILLER_CREST + k, Vec::new()));
    }
    let spell_in_hand_ping = || {
        Effect::If(
            Cond::HandSpellsAtLeast(1),
            Box::new(Effect::Damage(Target::EnemyLeader, 2.into())),
        )
    };
    for def in [
        follower(
            END_VALUE_IF_EVOLVED,
            1,
            1,
            none,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Damage(
                    Target::EnemyLeader,
                    cardsim_core::Value::when(Cond::ThisEvolved, 2, 0),
                ),
            )],
        ),
        follower(
            END_DRAW_THEN_IF,
            1,
            1,
            none,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Seq(vec![Effect::Draw(1.into()), spell_in_hand_ping()]),
            )],
        ),
        follower(
            END_DRAW_AFTERWARDS_IF,
            1,
            1,
            none,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Seq(vec![
                    Effect::Draw(1.into()),
                    Effect::Afterwards(Box::new(spell_in_hand_ping())),
                ]),
            )],
        ),
        spell(
            TWO_STEP_DAMAGE,
            Effect::Seq(vec![
                Effect::Damage(Target::EnemyFollowers, 2.into()),
                Effect::Damage(Target::EnemyLeader, 2.into()),
            ]),
        ),
        spell(
            ONE_STEP_DAMAGE,
            Effect::Damage(Target::EnemyFollowersAndLeader, 2.into()),
        ),
    ] {
        db.insert(def);
    }
    // 「自分のターン開始時」「自分のターン終了時」「相手のターン終了時」の段の順を、手札の枚数を読む効果で見る（先の段が引いたカードを、後の段が数える）。
    let hand_count = || cardsim_core::Value::HandCount(cardsim_core::CardFilter::default());
    for def in [
        follower(
            START_PING_BY_HAND,
            1,
            1,
            none,
            vec![Ability::new(
                Watch::on(Event::TurnStart(TurnSide::Own)),
                Effect::Damage(Target::EnemyLeader, hand_count()),
            )],
        ),
        crest(
            CREST_END_DRAW,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Draw(1.into()),
            )],
        ),
        follower(
            END_PING_BY_HAND,
            1,
            1,
            none,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Damage(Target::EnemyLeader, hand_count()),
            )],
        ),
        crest(
            CREST_OPP_END_DRAW,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Opponent)),
                Effect::Draw(1.into()),
            )],
        ),
        follower(
            OPP_END_PING_BY_HAND,
            1,
            1,
            none,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Opponent)),
                Effect::Damage(Target::EnemyLeader, hand_count()),
            )],
        ),
        follower(
            LW_PING_ENEMY,
            1,
            1,
            none,
            vec![Ability::new(
                Trigger::last_words(),
                Effect::Damage(Target::EnemyLeader, 1.into()),
            )],
        ),
        follower(
            LW_HEAL_OWN,
            1,
            1,
            none,
            vec![Ability::new(
                Trigger::last_words(),
                Effect::Heal(Target::OwnLeader, 1.into()),
            )],
        ),
        spell(
            HEAL_THEN_HURT,
            Effect::Seq(vec![
                Effect::Heal(Target::OwnLeader, 2.into()),
                Effect::Damage(Target::OwnLeader, 1.into()),
            ]),
        ),
        spell(WIPE_FOLLOWERS, Effect::Destroy(Target::AllFollowers)),
        follower(
            LEAD_THEN_MODE,
            1,
            1,
            none,
            vec![
                Ability::new(
                    Trigger::Fanfare,
                    Effect::Seq(vec![
                        Effect::Draw(1.into()),
                        Effect::Modes(vec![Effect::Damage(Target::EnemyLeader, hand_count())]),
                    ]),
                )
                .choose(
                    cardsim_core::ChoiceFilter::Mode(1),
                    cardsim_core::Value::Const(1),
                ),
            ],
        ),
        CardDef {
            id: CardId::new(SET_COST_UNTIL_END),
            name: format!("faq test {SET_COST_UNTIL_END}"),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::SetCostUntilEndOfTurn(Target::Chosen(0), 1),
                )
                .choose(
                    cardsim_core::ChoiceFilter::AllyHandCard,
                    cardsim_core::Value::Const(1),
                ),
            ],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(RAISE_HAND_COST),
            name: format!("faq test {RAISE_HAND_COST}"),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::ModifyCost(Target::Chosen(0), 2)).choose(
                    cardsim_core::ChoiceFilter::AllyHandCard,
                    cardsim_core::Value::Const(1),
                ),
            ],
            ..Default::default()
        },
    ] {
        db.insert(def);
    }
    let mut start_ping = crest(
        CREST_START_PING_ONE,
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            Effect::Damage(Target::EnemyLeader, 1.into()),
        )],
    );
    start_ping.countdown = Some(1);
    db.insert(start_ping);
    let mut last_word_heal = crest(
        CREST_LAST_WORD_HEAL_ONE,
        vec![Ability::new(
            Trigger::last_words(),
            Effect::Heal(Target::OwnLeader, 1.into()),
        )],
    );
    last_word_heal.countdown = Some(1);
    db.insert(last_word_heal);
    db.insert(follower(
        START_PING_IF_HURT,
        1,
        1,
        none,
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            Effect::If(
                Cond::OwnLeaderLifeAtMost(19),
                Box::new(Effect::Damage(Target::EnemyLeader, 1.into())),
            ),
        )],
    ));
    db.insert(crest(
        CREST_RAISE_HAND,
        vec![Ability::new(
            Watch::on(Event::TurnStart(TurnSide::Own)),
            Effect::ModifyCostUntilEndOfTurn(Target::AllyHandCards, 1),
        )],
    ));
    db.insert(CardDef {
        id: CardId::new(AMULET_LW_DRAW_TWO),
        name: format!("faq test {AMULET_LW_DRAW_TWO}"),
        kind: CardKind::Amulet,
        cost: 1,
        countdown: Some(3),
        abilities: vec![Ability::new(Trigger::last_words(), Effect::Draw(2.into()))],
        ..Default::default()
    });
    db
}

pub(crate) fn setup(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 5);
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

pub(crate) fn unit(id: u32, card: u32, atk: i32, life: i32) -> cardsim_core::Unit {
    make_unit(id, card, CardKind::Follower, atk, life, Keywords::NONE, 0)
}

pub(crate) fn crest_of(id: u32, card: u32) -> Crest {
    Crest {
        id: test_id(id),
        card: CardId::new(card),
        countdown: None,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }
}

pub(crate) fn play(g: &mut Game, db: &CardDb, hand: usize) {
    g.step(db, Action::Play { hand }).expect("playable");
}

// ----- リーダーエリアは5枠（クレストと信仰で共有） --------------------------

pub(crate) fn fill_leader_area(g: &mut Game, crests: u32, faiths: u32) {
    let me = player_mut(g, Seat::First);
    for k in 0..crests {
        me.leader_area
            .crests
            .push(crest_of(60 + k, FILLER_CREST + k));
    }
    for _ in 0..faiths {
        me.leader_area.faiths.push(Faith {
            source: CardId::new(1),
            value: 0,
            granted: Vec::new(),
        });
    }
}
