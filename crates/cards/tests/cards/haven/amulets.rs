//! アミュレットの【アクト】・【カウントダウン】・【ラストワード】。

use super::*;
use crate::common;
use cardsim_core::Evolution;

// (card:10461210) の【アクト】でフォロワーから変身したアミュレットは、変身した同じターンに【アクト】できる [rule:transform.amulet-act]。
#[test]
fn the_transformed_lilie_amulet_can_engage_in_the_same_turn() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 4);
    common::player_mut(&mut g, Seat::First).board = vec![
        amulet(600, LILIE_LIGHTS, None),
        unit(601, QUICKBLADER, 1, 1),
        unit(602, QUICKBLADER, 1, 1),
    ];
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert_eq!(me.board[0].card, CardId::new(LILIE_LIGHTS));
    assert!(
        !me.board[0].engage_used,
        "the transformed amulet has not engaged"
    );
    assert!(
        g.legal_actions(&db).contains(&Action::Engage { unit: 0 }),
        "the transformed amulet can engage in the same turn"
    );
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.pp, 0, "paid 2 twice");
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(LILIE_LIGHTS));
}

/// アクト効果自体でアミュレットが壊れる場合でも、アクトの見張りは働く [rule:amulet.act-trigger-self-destroy]。
#[test]
fn tycho_and_true_drain_on_amulet_engaged() {
    let db = common::card_db();
    let mut g = setup(&db, &[QUICKBLADER], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.life = 15;
    me.board = vec![
        unit(600, TYCHO, 0, 4),
        unit(601, TRUE, 2, 1),
        amulet_with_tribes(
            602,
            SUNLIGHT_EARRING,
            None,
            cardsim_core::Tribes::from_id(20),
        ),
    ];
    g.step(&db, Action::Engage { unit: 2 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2, "earring is destroyed");
    assert_eq!(me.life, 16, "tycho healed 1 life");
    assert!(
        me.board[1].keywords.contains(Keywords::DRAIN),
        "true gained drain"
    );
}

#[test]
fn airship_in_hand_cost_reduction_on_amulet_engaged() {
    let db = common::card_db();
    let mut g = setup(&db, &[AIRSHIP, QUICKBLADER], 0);
    common::player_mut(&mut g, Seat::First).board = vec![amulet_with_tribes(
        600,
        SUNLIGHT_EARRING,
        None,
        cardsim_core::Tribes::from_id(20),
    )];
    let airship_def = db.get(CardId::new(AIRSHIP));
    assert_eq!(g.player(Seat::First).hand[0].cost(airship_def), 4);

    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.hand[0].cost(airship_def), 3, "airship cost reduced by 1");
}

#[test]
fn sublime_scripture_pp_recovery_and_last_words_summon() {
    let db = common::card_db();

    // ケースA: 自分のアミュレット(card:10661210) を選ぶと破壊されてPPが2回復。
    let mut g = setup(&db, &[SUBLIME_SCRIPTURE], 4);
    common::player_mut(&mut g, Seat::First).board = vec![amulet(600, DEFILED_HOLY_WATER, None)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(g.player(Seat::First).pp, 2, "recovered 2 pp");

    // ケースB: 相手のフォロワーを選ぶとPPは回復しない。
    let mut g = setup(&db, &[SUBLIME_SCRIPTURE], 4);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::First).pp, 0, "did not recover pp");

    // 相手のアミュレットを選ぶと破壊するがPPは回復しない。持ち主は選んだときの場で決まる。
    let mut g = setup(&db, &[SUBLIME_SCRIPTURE], 4);
    common::player_mut(&mut g, Seat::Second).board = vec![amulet(700, DEFILED_HOLY_WATER, None)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(g.player(Seat::Second).board.is_empty(), "destroyed");
    assert_eq!(
        g.player(Seat::First).pp,
        0,
        "an enemy amulet is not an own amulet"
    );

    // ケースC: カウントダウンで破壊されたとき、破壊されたアミュレットの記録からアミュレットが出る。
    let mut g = setup(&db, &[], 0);
    let mut scripture = amulet_with_tribes(
        600,
        SUBLIME_SCRIPTURE,
        None,
        cardsim_core::Tribes::ENCROACHER,
    );
    scripture.countdown = Some(1);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![scripture];
    me.tally.destroyed_amulets = vec![CardId::new(DEFILED_HOLY_WATER)];

    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(
        me.board[0].card,
        CardId::new(DEFILED_HOLY_WATER),
        "defiled holy water summoned by last words"
    );
}

#[test]
fn holy_planner_damage_with_three_amulets() {
    let db = common::card_db();

    // アミュレット3枚: 対象を選んで5ダメージ。
    let mut g = setup(&db, &[HOLY_PLANNER], 2);
    common::player_mut(&mut g, Seat::First).board = vec![
        amulet_with_tribes(
            600,
            SUNLIGHT_EARRING,
            None,
            cardsim_core::Tribes::from_id(20),
        ),
        amulet_with_tribes(
            601,
            SUNLIGHT_EARRING,
            None,
            cardsim_core::Tribes::from_id(20),
        ),
        amulet_with_tribes(
            602,
            SUNLIGHT_EARRING,
            None,
            cardsim_core::Tribes::from_id(20),
        ),
    ];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 6)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 1, "dealt 5 damage");

    // アミュレット2枚: 選択肢なしで何も起きない。
    let mut g = setup(&db, &[HOLY_PLANNER], 2);
    common::player_mut(&mut g, Seat::First).board = vec![
        amulet_with_tribes(
            600,
            SUNLIGHT_EARRING,
            None,
            cardsim_core::Tribes::from_id(20),
        ),
        amulet_with_tribes(
            601,
            SUNLIGHT_EARRING,
            None,
            cardsim_core::Tribes::from_id(20),
        ),
    ];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 6)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 6, "no damage dealt");
}

/// 《文面:10964120》
///
/// アミュレットを破壊するたびに（1）（2）（3）の順で1つ働く。
#[test]
fn ormelio_in_turn_sequence_on_amulet_destroyed() {
    let db = common::card_db();
    let mut g = setup(&db, &[QUICKBLADER, QUICKBLADER, QUICKBLADER], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.life = 10;
    me.board = vec![
        unit(600, ORMELIO, 3, 5),
        amulet_with_tribes(
            601,
            SUNLIGHT_EARRING,
            None,
            cardsim_core::Tribes::from_id(20),
        ),
        amulet_with_tribes(
            602,
            SUNLIGHT_EARRING,
            None,
            cardsim_core::Tribes::from_id(20),
        ),
        amulet_with_tribes(
            603,
            SUNLIGHT_EARRING,
            None,
            cardsim_core::Tribes::from_id(20),
        ),
    ];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 10)];

    // 1枚目のアミュレット破壊で（1）が働く。相手のフォロワーに3ダメージ。
    g.step(&db, Action::Engage { unit: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        7,
        "step 1: 3 damage dealt"
    );
    assert_eq!(g.player(Seat::First).life, 10);

    // 2枚目のアミュレット破壊で（2）が働く。リーダーを2回復する。
    g.step(&db, Action::Engage { unit: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert_eq!(g.player(Seat::First).life, 12, "step 2: healed 2 life");

    // 3枚目のアミュレット破壊で（3）が働く。(card:90061110) が場に出る。
    g.step(&db, Action::Engage { unit: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let me = g.player(Seat::First);
    assert!(
        me.board.iter().any(|u| u.card == CardId::new(HOLY_FALCON)),
        "step 3: holy falcon summoned"
    );
}

// 実機：(card:10463110) がいる場で、カウント1の(card:10161210) を【アクト】する。
// 教会の破壊、フォロワーの能力で1回復、教会の【ラストワード】で2枚引く順 [rule:in-hand.act] [rule:resolve.queue-order]。
#[test]
fn tycho_heals_before_the_church_draws_on_engage() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 1);
    let me = common::player_mut(&mut g, Seat::First);
    me.life = 15;
    me.board = vec![unit(600, TYCHO, 0, 4), amulet(601, GENTLE_CHURCH, Some(1))];
    let moments = g
        .step_recording(&db, Action::Engage { unit: 1 })
        .expect("the church engages");
    assert_eq!(
        common::event_trace(&moments),
        vec![
            format!("countdown changed {GENTLE_CHURCH}"),
            format!("destroyed First {GENTLE_CHURCH}"),
            format!("fired First {TYCHO}"),
            "healed First 1".to_string(),
            format!("fired First {GENTLE_CHURCH}"),
            format!("drawn First {QUICKBLADER}"),
            format!("drawn First {QUICKBLADER}"),
        ],
        "the amulet breaks, Tycho heals, then the last word draws two"
    );
    assert_eq!(g.player(Seat::First).life, 16);
    assert_eq!(g.player(Seat::First).hand.len(), 2);
}

// 実機：(card:10162210) 2枚、(card:10161210)、(card:10964120)、教会の順に場に出ている。
// そのフォロワーを超進化させると、アミュレット4枚を破壊する。
// （1）→（2）→ 古い教会で2枚引く →（3）→ 新しい教会で2枚引く →（1）の順に働く [rule:resolve.queue-order] [rule:amulet.sequential-end]。
#[test]
fn ormelio_queues_each_destroyed_amulets_last_words_before_the_next_watcher() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.life = 15;
    me.board = vec![
        amulet(600, SECRET_HOLY_LAND, None),
        amulet(601, SECRET_HOLY_LAND, None),
        amulet(602, GENTLE_CHURCH, Some(3)),
        unit(603, ORMELIO, 3, 5),
        amulet(604, GENTLE_CHURCH, Some(3)),
    ];
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 1, 10),
        unit(701, common::QUICKBLADER, 1, 10),
    ];
    let moments = g
        .step_recording(&db, Action::SuperEvolve { unit: 3 })
        .expect("ormelio super evolves");
    assert_eq!(
        common::event_trace(&moments),
        vec![
            format!("evolved {ORMELIO} super=true"),
            format!("destroyed First {SECRET_HOLY_LAND}"),
            format!("destroyed First {SECRET_HOLY_LAND}"),
            format!("destroyed First {GENTLE_CHURCH}"),
            format!("destroyed First {GENTLE_CHURCH}"),
            format!("fired First {ORMELIO}"),
            format!("damaged {QUICKBLADER} 3"),
            format!("damaged {QUICKBLADER} 3"),
            format!("fired First {ORMELIO}"),
            "healed First 2".to_string(),
            format!("fired First {GENTLE_CHURCH}"),
            format!("drawn First {QUICKBLADER}"),
            format!("drawn First {QUICKBLADER}"),
            format!("fired First {ORMELIO}"),
            format!("entered First {HOLY_FALCON}"),
            format!("fired First {GENTLE_CHURCH}"),
            format!("drawn First {QUICKBLADER}"),
            format!("drawn First {QUICKBLADER}"),
            format!("fired First {ORMELIO}"),
            format!("damaged {QUICKBLADER} 3"),
            format!("damaged {QUICKBLADER} 3"),
        ],
        "each destroyed amulet queues its own last word before the watcher, and the fourth option returns to (1)"
    );
    assert_eq!(g.player(Seat::First).life, 17);
    assert_eq!(
        g.player(Seat::Second)
            .board
            .iter()
            .map(|u| u.life)
            .collect::<Vec<_>>(),
        vec![4, 4]
    );
}

// 《文面:10562210》
//
// 【守護】の数が0と2の両方で確かめる。
#[test]
fn protection_shell_draws_one_per_ward_follower() {
    let db = common::card_db();

    // 【守護】が居なければ引かない。
    let mut g = setup(&db, &[PROTECTION_SHELL], 2);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 0, "0 ward followers, so 0 draws");
    assert!(me.board.is_empty(), "engage destroys itself");

    // 【守護】2枚なら2枚引く。
    let mut g = setup(&db, &[PROTECTION_SHELL], 2);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    common::player_mut(&mut g, Seat::First).board = vec![
        unit_with_keywords(600, QUICKBLADER, 1, 1, Keywords::WARD),
        unit_with_keywords(601, QUICKBLADER, 1, 1, Keywords::WARD),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 2 }).unwrap();
    assert_eq!(
        g.player(Seat::First).hand.len(),
        2,
        "2 ward followers, so 2 draws"
    );
}

// 《文面:10863210》
//
// 進化後なし・進化後・超進化後の3つの場合を確かめる。
#[test]
fn friends_class_heals_one_or_two_when_an_evolved_follower_is_out() {
    let db = common::card_db();

    // 進化後のフォロワーが居なければ引くだけ。
    let mut g = setup(&db, &[FRIENDS_CLASS], 2);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    common::player_mut(&mut g, Seat::First).life = 15;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 1, "draws 1 at turn end");
    assert_eq!(me.life, 15, "no evolved follower, so no heal");

    // 進化後のフォロワー1体なら1回復。
    let mut g = setup(&db, &[FRIENDS_CLASS], 2);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    common::player_mut(&mut g, Seat::First).life = 15;
    let mut evolved = unit(600, QUICKBLADER, 1, 1);
    evolved.evolution = Evolution::Evolved;
    common::player_mut(&mut g, Seat::First).board = vec![evolved];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(g.player(Seat::First).life, 16, "heals 1");

    // 超進化後のフォロワーなら2回復（超進化なら進化でもある）。
    let mut g = setup(&db, &[FRIENDS_CLASS], 2);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    common::player_mut(&mut g, Seat::First).life = 15;
    let mut super_evolved = unit(600, QUICKBLADER, 1, 1);
    super_evolved.evolution = Evolution::SuperEvolved;
    common::player_mut(&mut g, Seat::First).board = vec![super_evolved];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(g.player(Seat::First).life, 17, "heals 2 instead of 1");
}

/// 《文面:10161140》
///
/// アミュレットのアクトで、ターン終了まで攻撃力が1上がる。
#[test]
fn lurking_mainyu_gains_attack_when_an_amulet_engages() {
    let db = common::card_db();
    let mut g = setup(&db, &[10161140], 6);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::AURA),
        "aura"
    );
    common::player_mut(&mut g, Seat::First)
        .hand
        .push(common::make_hand_card(950, 10261210)); // (card:10261210)
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 1 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1, "engage destroys the amulet");
    assert_eq!(
        me.board[0].atk_parts.until(Seat::First),
        1,
        "this gains +1/+0 until turn end"
    );
}

/// 《文面:10161210》
///
/// アクトでカウントが1減り、0で破壊されて2枚引く。
#[test]
fn gentle_church_engage_counts_down_and_last_words_draw() {
    let db = common::card_db();
    let mut g = setup(&db, &[GENTLE_CHURCH], 3);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 5]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].countdown, Some(3));
    common::player_mut(&mut g, Seat::First).board[0].countdown = Some(1);
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(me.board.is_empty(), "destroyed at count 0");
    assert_eq!(me.hand.len(), 2, "last words draw 2");
}

/// 《文面:10162210》
///
/// アクトでフォロワーが+1/+1、リーダーが1回復。
#[test]
fn secret_holy_land_engage_buffs_and_heals() {
    let db = common::card_db();
    let mut g = setup(&db, &[SECRET_HOLY_LAND], 4);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    common::player_mut(&mut g, Seat::First).life = 15;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.board[0].atk, me.board[0].life), (2, 2));
    assert_eq!(me.life, 16);
}

/// 自分の場にフォロワーがいなくても【アクト】でき、リーダーを1回復する。《カードQ&A:10162210》
#[test]
fn secret_holy_land_engages_without_a_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[SECRET_HOLY_LAND], 4);
    common::player_mut(&mut g, Seat::First).life = 15;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.life, 16, "heals the leader by 1");
    assert_eq!(me.board.len(), 1, "the amulet remains");
}

/// 《文面:10162220》
///
/// 4ダメージ、1回復、アミュレットは破壊。
#[test]
fn sacred_injection_engage_damages_and_heals() {
    let db = common::card_db();
    let mut g = setup(&db, &[10162220], 4);
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 1);
    let me = g.player(Seat::First);
    assert_eq!(me.life, 16);
    assert!(me.board.is_empty(), "destroys itself");
}

/// 相手の場にフォロワーがいなくても【アクト】でき、リーダーを1回復する。《カードQ&A:10162220》
#[test]
fn sacred_injection_engages_without_an_enemy_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[10162220], 4);
    common::player_mut(&mut g, Seat::First).life = 15;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(me.board.is_empty(), "destroys itself");
    assert_eq!(me.life, 16, "heals the leader by 1");
}

/// 《文面:10163210》
///
/// アクトで1になり、次の自分のターン開始時に0になって(card:90061120) が出る。
#[test]
fn beast_princess_oath_engage_and_last_words() {
    let db = common::card_db();
    let mut g = setup(&db, &[10163210], 6);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].countdown, Some(2));
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].countdown, Some(1));
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    let me = g.player(Seat::First);
    assert!(me.board.iter().all(|u| u.kind != CardKind::Amulet));
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(HOLYFLAME_TIGER));
}

/// 《文面:10163220》
///
/// 両方の盤面のフォロワーが破壊される。
#[test]
fn cult_vessel_engage_destroys_all_followers() {
    let db = common::card_db();
    let mut g = setup(&db, &[10163220], 6);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 1 }).unwrap();
    assert!(
        g.player(Seat::First).board.is_empty(),
        "itself and the amulet"
    );
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "the enemy board too"
    );
}

/// 《文面:10261210》
///
/// 4回復して消える。
#[test]
fn light_censer_engage_destroys_and_heals_four() {
    let db = common::card_db();
    let mut g = setup(&db, &[10261210], 4);
    common::player_mut(&mut g, Seat::First).life = 15;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(me.board.is_empty());
    assert_eq!(me.life, 19);
}

/// 《文面:10262110》
///
/// アミュレットが0枚なら1回だけ。
#[test]
fn collet_hits_once_without_two_amulets() {
    let db = common::card_db();
    let mut g = setup(&db, &[10262110], 3);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 10)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 8, "2 damage once");
}

/// アミュレットが2枚以上なら2回働く。
#[test]
fn collet_hits_twice_with_two_amulets() {
    let db = common::card_db();
    let mut g = setup(&db, &[10262110], 3);
    common::player_mut(&mut g, Seat::First).board = vec![
        amulet(600, GENTLE_CHURCH, Some(3)),
        amulet(601, SECRET_HOLY_LAND, Some(0)),
    ];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 10)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 6, "2 damage twice");
}

/// 《文面:10362220》
///
/// アクトと自分のターン開始でカウントが1ずつ減り、0になると2枚が出る。
#[test]
fn winged_lion_statue_engage_and_last_words() {
    let db = common::card_db();
    let mut g = setup(&db, &[WINGED_LION], 6);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].countdown, Some(3));
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].countdown, Some(2));
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        g.player(Seat::First).board[0].countdown,
        Some(1),
        "2 to 1 at the start of the turn"
    );
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert!(me.board.iter().any(|u| u.card == CardId::new(HOLY_FALCON)));
    assert!(
        me.board
            .iter()
            .any(|u| u.card == CardId::new(HOLYFLAME_TIGER))
    );
}

/// （3）が働いた後にアミュレットが破壊されると、順番が戻って（1）が働く《カードQ&A:10964120》。
#[test]
fn ormelio_returns_to_the_first_option_after_the_third() {
    let db = common::card_db();
    let mut g = setup(&db, &[QUICKBLADER, QUICKBLADER], 0);
    let mut ormelio = unit(600, ORMELIO, 3, 5);
    ormelio.seq_step = 2;
    common::player_mut(&mut g, Seat::First).board = vec![
        ormelio,
        amulet_with_tribes(
            601,
            SUNLIGHT_EARRING,
            None,
            cardsim_core::Tribes::from_id(20),
        ),
        amulet_with_tribes(
            602,
            SUNLIGHT_EARRING,
            None,
            cardsim_core::Tribes::from_id(20),
        ),
    ];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 10), unit(701, QUICKBLADER, 1, 10)];

    // 1枚目の破壊で（3）が働き、(card:90061110) が出る。
    g.step(&db, Action::Engage { unit: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert!(
        g.player(Seat::First)
            .board
            .iter()
            .any(|u| u.card == CardId::new(HOLY_FALCON)),
        "the third option works first"
    );

    // 2枚目の破壊では（1）に戻り、ランダム2枚に3ダメージ。
    g.step(&db, Action::Engage { unit: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board[0].life, 7);
    assert_eq!(opp.board[1].life, 7);
}
