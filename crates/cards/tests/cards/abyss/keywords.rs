//! キーワードを持つ・与えるカード。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::effect::Effect;
use cardsim_core::{Action, CardId, Evolution, Keywords, Pick, Seat};

#[test]
fn ghost_is_banished_by_battle_and_at_own_turn_end() {
    let db = common::card_db();

    // 戦闘で体力が0になると消滅し、墓場にも破壊されたフォロワーの記録にも残らない。
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit_with_tribes(
        600,
        GHOST,
        1,
        1,
        cardsim_core::Tribes::DEPARTED,
    )];
    // (card:90051130) に印刷された書き換えを場の印に写す。
    assert!(
        db.get(CardId::new(GHOST))
            .marks()
            .contains(Keywords::BANISH_ON_LEAVE)
    );
    common::player_mut(&mut g, Seat::First).board[0].keyword_parts =
        cardsim_core::Timed::settled(db.get(CardId::new(GHOST)).marks());
    common::player_mut(&mut g, Seat::First).board[0].refresh_keywords();
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 1)];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    let me = g.player(Seat::First);
    assert!(me.board.is_empty());
    assert!(me.banished.contains(&CardId::new(GHOST)));
    assert_eq!(me.cemetery, 0, "banish does not fill the cemetery");
    assert!(!me.tally.destroyed_followers.contains(&CardId::new(GHOST)));

    // 自分のターン終了時にも消滅する。
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit_with_tribes(
        600,
        GHOST,
        1,
        1,
        cardsim_core::Tribes::DEPARTED,
    )];
    g.step(&db, Action::EndTurn).unwrap();
    let me = g.player(Seat::First);
    assert!(me.board.is_empty());
    assert!(me.banished.contains(&CardId::new(GHOST)));

    // (card:10433110) で能力をすべて失うと、消滅せずに破壊される。
    let mut g = setup(&db, &[10433110], 3);
    common::player_mut(&mut g, Seat::Second).board = vec![unit_with_tribes(
        700,
        GHOST,
        1,
        1,
        cardsim_core::Tribes::DEPARTED,
    )];
    common::player_mut(&mut g, Seat::Second).board[0].keyword_parts =
        cardsim_core::Timed::settled(db.get(CardId::new(GHOST)).marks());
    common::player_mut(&mut g, Seat::Second).board[0].refresh_keywords();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert!(opp.board.is_empty());
    assert!(opp.banished.is_empty(), "the banish replacement is gone");
    assert_eq!(opp.cemetery, 1, "destroyed normally");
    assert!(opp.tally.destroyed_followers.contains(&CardId::new(GHOST)));
}

/// (card:10754110) は、場に出た自分の他のナイトメア・フォロワーに【突進】を持たせ、ほかのクラスのフォロワーには持たせない。
#[test]
fn adahime_grants_rush_to_an_abyss_follower_at_the_enter_event() {
    const ADAHIME: u32 = 10754110;
    let db = common::card_db();
    let mut g = setup(&db, &[BAT_SUMMON], 2);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, ADAHIME)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let bat = g
        .player(Seat::First)
        .board
        .iter()
        .find(|u| u.card == CardId::new(BAT))
        .expect("the abyss token entered");
    assert!(bat.keywords.contains(Keywords::RUSH));

    let db = common::db_with_spell(Effect::Summon(CardId::new(QUICKBLADER), 1.into()));
    let mut g = setup(&db, &[common::TEST_SPELL], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, ADAHIME)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let quickblader = g
        .player(Seat::First)
        .board
        .iter()
        .find(|u| u.card == CardId::new(QUICKBLADER))
        .expect("the sword follower entered");
    assert!(!quickblader.keywords.contains(Keywords::RUSH));
}

/// 超進化した(card:10654110) に(card:90034350) で2回攻撃を付与する。
/// 両方の印が残り、3回攻撃できる [rule:combat.attack-limit]。
#[test]
fn armes_keeps_both_attack_marks_after_super_evolve_and_double_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &[90034350], 1);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, ARMES)];
    common::player_mut(&mut g, Seat::First).sep = 1;
    common::player_mut(&mut g, Seat::First).turns_taken = 7;
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::TRIPLE_ATTACK)
    );
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let u = &g.player(Seat::First).board[0];
    assert!(u.keywords.contains(Keywords::TRIPLE_ATTACK));
    assert!(u.keywords.contains(Keywords::DOUBLE_ATTACK));
    common::player_mut(&mut g, Seat::Second).board.clear();
    common::player_mut(&mut g, Seat::Second).life = 100;
    for _ in 0..3 {
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: cardsim_core::Target::Leader,
            },
        )
        .unwrap();
    }
    let u = &g.player(Seat::First).board[0];
    assert!(u.keywords.contains(Keywords::TRIPLE_ATTACK));
    assert!(u.keywords.contains(Keywords::DOUBLE_ATTACK));
    assert!(u.out_of_attacks());
    assert!(
        !g.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. }))
    );
}

#[test]
fn armes_survives_bane_and_destruction_and_gains_triple_attack() {
    let db = common::card_db();

    // 相手の【必殺】を持つフォロワーと交戦しても破壊されない。
    let mut g = setup(&db, &[], 0);
    let mut armes = unit(600, ARMES, 10, 10);
    armes.keyword_parts = cardsim_core::Timed::settled(db.get(CardId::new(ARMES)).marks());
    armes.refresh_keywords();
    common::player_mut(&mut g, Seat::First).board = vec![armes];
    let mut wolf = unit(700, WOLF_MASTER, 3, 6);
    // 交戦時の破壊を耐えさせ、戦闘の【必殺】を働かせるため、(card:10051110) にINDESTRUCTIBLEを付与する。
    wolf.keyword_parts = cardsim_core::Timed::settled(
        db.get(CardId::new(WOLF_MASTER)).marks() | Keywords::INDESTRUCTIBLE,
    );
    wolf.refresh_keywords();
    assert!(wolf.keywords.contains(Keywords::BANE));
    common::player_mut(&mut g, Seat::Second).board = vec![wolf];

    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    // 【必殺】を受けても破壊されず、戦闘ダメージの3点だけで体力7が残る。
    assert_eq!(g.player(Seat::First).board.len(), 1);
    assert_eq!(g.player(Seat::First).board[0].life, 7);

    // (card:10952120) の破壊効果でも破壊されない。
    let mut g = setup(&db, &[TWINKLE_DEVIL], 7);
    let mut armes_opp = unit(700, ARMES, 10, 10);
    // 選べるよう【オーラ】を外し、INDESTRUCTIBLEだけを残す。
    armes_opp.keyword_parts =
        cardsim_core::Timed::settled(db.get(CardId::new(ARMES)).marks().without(Keywords::AURA));
    armes_opp.refresh_keywords();
    assert!(armes_opp.keywords.contains(Keywords::INDESTRUCTIBLE));
    common::player_mut(&mut g, Seat::Second).board = vec![armes_opp];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    // 相手リーダーに2ダメージが入り、選んだ相手のフォロワーは残る。
    assert_eq!(g.player(Seat::Second).life, 18);
    assert_eq!(g.player(Seat::Second).board.len(), 1);
    assert_eq!(g.player(Seat::Second).board[0].card, CardId::new(ARMES));

    // 《文面:10654110》
    let mut g = setup(&db, &[], 0);
    let mut armes = unit(600, ARMES, 10, 10);
    armes.keyword_parts = cardsim_core::Timed::settled(db.get(CardId::new(ARMES)).marks());
    armes.refresh_keywords();
    common::player_mut(&mut g, Seat::First).board = vec![armes];
    common::player_mut(&mut g, Seat::First).sep = 1;
    common::player_mut(&mut g, Seat::First).turns_taken = 7;
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let u = &g.player(Seat::First).board[0];
    assert!(u.keywords.contains(Keywords::TRIPLE_ATTACK));
    assert_eq!(u.evolution, Evolution::SuperEvolved);
    assert!(!u.out_of_attacks());
}

/// 守護を無視するフォロワーは、相手に守護がいてもほかのフォロワーやリーダーを攻撃できる [rule:keyword.ward-priority]。
#[test]
fn anserge_can_attack_through_ward() {
    let db = common::card_db();

    let mut g = setup(&db, &[], 0);
    let mut anserge = unit(600, ANSERGE, 2, 3);
    anserge.keyword_parts = cardsim_core::Timed::settled(db.get(CardId::new(ANSERGE)).marks());
    anserge.refresh_keywords();
    assert!(anserge.keywords.contains(Keywords::IGNORE_WARD));
    common::player_mut(&mut g, Seat::First).board = vec![anserge];

    // 相手の場に【守護】持ちと持たないフォロワーを置く。
    let mut warden = unit(700, QUICKBLADER, 1, 1);
    warden.keyword_parts = cardsim_core::Timed::settled(Keywords::WARD);
    warden.refresh_keywords();
    let non_ward = unit(701, QUICKBLADER, 1, 1);
    common::player_mut(&mut g, Seat::Second).board = vec![warden, non_ward];

    let actions = g.legal_actions(&db);
    // 【守護】があってもリーダーとどちらのフォロワーにも攻撃できる。
    assert!(actions.contains(&Action::Attack {
        attacker: 0,
        target: cardsim_core::Target::Leader,
    }));
    assert!(actions.contains(&Action::Attack {
        attacker: 0,
        target: cardsim_core::Target::Follower(0),
    }));
    assert!(actions.contains(&Action::Attack {
        attacker: 0,
        target: cardsim_core::Target::Follower(1),
    }));
}

/// 《文面:10253110》
/// ファンファーレで【必殺】、超進化で【疾走】を付与する。
#[test]
fn laura_grants_bane_then_storm() {
    let db = common::card_db();
    let mut g = setup(&db, &[10253110], 3);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::BANE)
    );
    g.step(&db, Action::SuperEvolve { unit: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::STORM)
    );
}

/// 《文面:90054320》
/// 選んだ1枚だけが【疾走】を得る。
#[test]
fn love_flight_grants_storm_to_the_chosen_one() {
    let db = common::card_db();
    let mut g = setup(&db, &[LOVE_FLIGHT], 0);
    common::player_mut(&mut g, Seat::First).board =
        vec![unit(600, LULUNAI, 5, 5), unit(601, LULUNAI, 5, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    let me = g.player(Seat::First);
    assert!(!me.board[0].keywords.contains(Keywords::STORM));
    assert!(me.board[1].keywords.contains(Keywords::STORM));
}

// (card:11152110) の【進化時】で選ばれたフォロワーは相手のターンが終わるまで攻撃できない。
#[test]
fn seductive_spideress_locks_the_chosen_follower_until_the_enemy_turn_ends() {
    let db = common::card_db();
    let mut g = setup(&db, &[SPIDERESS], 2);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(950, QUICKBLADER, 1, 5)];
    let own = g.player(Seat::First).life;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, own - 1);
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::WARD)
    );
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let locked = |g: &Game| {
        g.player(Seat::Second).board[0]
            .keywords
            .contains(Keywords::CANNOT_ATTACK)
    };
    assert!(locked(&g));
    g.step(&db, Action::EndTurn).unwrap();
    assert!(locked(&g), "still locked on the opponent's turn");
    assert!(
        !g.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { .. }))
    );
    g.step(&db, Action::EndTurn).unwrap();
    assert!(!locked(&g), "freed when the opponent's turn ends");
}
