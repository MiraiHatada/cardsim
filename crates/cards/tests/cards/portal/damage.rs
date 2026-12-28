//! ダメージと破壊。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10901110》
///
/// 選んだ1枚に6ダメージ。残りから無作為に1枚に2ダメージ。
#[test]
fn jailer_hits_the_chosen_follower_and_a_random_other_one() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(&[JAILER], 6));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 1, 9, 0),
        unit(701, common::QUICKBLADER, 1, 9, 0),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!((opp.board[0].life, opp.board[1].life), (3, 7));
}

/// 相手の場に【オーラ】を持つ(card:10234110) しかいなくても、ランダムな対象への2ダメージは働く《カードQ&A:10901110》。
#[test]
fn jailer_hits_the_unchosen_aura_follower_on_its_own() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(&[JAILER], 6));
    common::player_mut(&mut g, Seat::Second).board = vec![common::make_unit_with_tribes(
        700,
        10234110,
        CardKind::Follower,
        5,
        5,
        Keywords::AURA,
        0,
        cardsim_core::Tribes::from_id(20),
    )];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.phase,
        Phase::Main(Seat::First),
        "the aura cannot be chosen, so no pick is needed"
    );
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(opp.board[0].life, 3, "2 damage to the unchosen aura");
}

/// 「相手は能力でこれしか選べない」は選ぶ能力だけを縛り、ランダムな対象は縛らない [rule:choose.lock-not-random]。
#[test]
fn jailer_random_damage_ignores_the_choice_lock() {
    let db = common::card_db();
    let locked = |id| {
        common::make_unit_with_tribes(
            id,
            LOID,
            CardKind::Follower,
            1,
            10,
            Keywords::WARD | Keywords::CHOICE_LOCK,
            0,
            cardsim_core::Tribes::PUPPETRY,
        )
    };
    let mut hit_locked = false;
    let mut hit_unlocked = false;
    for seed in 1..=24u64 {
        let mut g = setup(&db, &Setup::new(&[JAILER], 6));
        g.detach_with_seed(seed);
        common::player_mut(&mut g, Seat::Second).board = vec![
            locked(700),
            locked(701),
            unit(702, common::QUICKBLADER, 1, 3, 0),
        ];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        let opp = g.player(Seat::Second);
        assert_eq!(
            opp.board[0].life, 4,
            "seed {seed}: the chosen locked follower"
        );
        let remaining_locked_hit = opp.board[1].life == 8;
        let unlocked_hit = opp.board[2].life == 1;
        assert_ne!(
            remaining_locked_hit, unlocked_hit,
            "seed {seed}: exactly one of the two unchosen followers takes 2 damage"
        );
        hit_locked |= remaining_locked_hit;
        hit_unlocked |= unlocked_hit;
    }
    assert!(
        hit_locked,
        "the other choice-locked follower can be chosen as a random target"
    );
    assert!(
        hit_unlocked,
        "the unlocked follower can be chosen even though a locked follower is still in the pool"
    );
}

// (card:10472310)。
#[test]
fn stone_break_deals_six_random_damage() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    add_follower(&mut game, Seat::Second, 2, 10041110, 1, 10);
    give_hand(&mut game, STONE_BREAK);

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board[0].life, 4); // 10 - 6
}

// (card:10672120)。
#[test]
fn timid_pioneer_banishes_a_follower_with_life_at_most_three() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    add_follower(&mut game, Seat::Second, 2, 10041110, 1, 3);
    give_hand(&mut game, TIMID_PIONEER);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board.len(), 0);
}

// (card:10673110) のダメージは、各カードの能力が働く時点の体力に従って割りふる [rule:damage.distribute-snapshot]。
#[test]
fn foolish_weapon_split_damage() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    add_follower(&mut game, Seat::Second, 2, 10041110, 1, 2);
    add_follower(&mut game, Seat::Second, 3, 10041110, 1, 10);
    give_hand(&mut game, FOOLISH_WEAPON);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    // ファンファーレで2枚を場に出す。
    assert_eq!(game.player(Seat::First).board.len(), 3);

    // ターン終了時に3枚がそれぞれ3ダメージを割り振る。体力2のフォロワーが破壊され、2体目は7ダメージを受ける。
    game.step(&db, Action::EndTurn).unwrap();
    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board.len(), 1);
    assert_eq!(p2.board[0].life, 3); // 10 - 7（9ダメージのうち2体目に7ダメージ）
}

// (card:10773310)。効果で直接出たアーティファクトも種類に含める [rule:count.artifact-kinds-tokens]。
#[test]
fn teleport_slash_damages_by_artifact_kinds() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    common::player_mut(&mut game, Seat::First)
        .tally
        .artifacts_entered = vec![CardId::new(ANALYZE_ARTIFACT), CardId::new(ANCIENT_ARTIFACT)];
    add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
    give_hand(&mut game, TELEPORT_SLASH);

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board[0].life, 3); // 5 - 2
    assert_eq!(p2.life, 19); // 20 - 1
}

// (card:10774110)。効果で直接出たアーティファクトも種類に含める [rule:count.artifact-kinds-tokens]。
#[test]
fn scarlet_damages_all_enemy_followers_by_artifact_kinds() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    common::player_mut(&mut game, Seat::First)
        .tally
        .artifacts_entered = vec![
        CardId::new(ANALYZE_ARTIFACT),
        CardId::new(ANCIENT_ARTIFACT),
        CardId::new(MYSTIC_ARTIFACT),
    ];
    add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
    give_hand(&mut game, SCARLET);

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board[0].life, 2); // 5 - 3
}

// (card:10971110)。
#[test]
fn rusted_rookie_highlander() {
    let db = card_db();

    // ハイランダーなら5ダメージ
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::set_deck(&mut game, Seat::First, &[10071120, 10071130]);
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 6);
        give_hand(&mut game, RUSTED_ROOKIE);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 1); // 6 - 5
    }

    // ハイランダーでないなら効果なし
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::set_deck(&mut game, Seat::First, &[10071120, 10071120]);
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 6);
        give_hand(&mut game, RUSTED_ROOKIE);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Main(Seat::First));
        assert_eq!(game.player(Seat::Second).board[0].life, 6);
    }
}

// (card:10973310)。
#[test]
fn hakuga_phosphor_highlander() {
    let db = card_db();

    // ハイランダーならすべて破壊 (選択なし)
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::set_deck(&mut game, Seat::First, &[10071120, 10071130]);
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
        add_follower(&mut game, Seat::Second, 3, 10041110, 1, 5);
        give_hand(&mut game, HAKUGA_PHOSPHOR);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Main(Seat::First));
        assert_eq!(game.player(Seat::Second).board.len(), 0);
    }

    // ハイランダーでないなら1枚選んで破壊
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::set_deck(&mut game, Seat::First, &[10071120, 10071120]);
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
        add_follower(&mut game, Seat::Second, 3, 10041110, 1, 5);
        give_hand(&mut game, HAKUGA_PHOSPHOR);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board.len(), 1);
    }
}

// (card:90073120)。
#[test]
fn destroy_artifact_beta_turn_end_damage() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    add_follower_with_tribes(
        &mut game,
        Seat::First,
        1,
        DESTROY_ARTIFACT_BETA,
        4,
        4,
        cardsim_core::Tribes::ARTIFACT,
    );

    // 自分のターンの終了時、相手プレイヤーに3ダメージ。
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::Second).life, 17); // 20 - 3
}

/// 《文面:10172310》
///
/// 相手の場にフォロワーがいないときはプレイできない。《カードQ&A:10172310》。
#[test]
fn lifes_current_needs_an_enemy_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[CASCADE], 2));
    assert!(
        !g.legal_actions(&db).contains(&Action::Play { hand: 0 }),
        "not playable without an enemy follower"
    );

    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 5, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 2);
    assert_eq!(hand_ids(&g, Seat::First), vec![PAST_CORE]);
}

/// 相手の場にフォロワーがいないときはプレイできない《カードQ&A:10071310》。
#[test]
fn bullet_from_beyond_needs_an_enemy_follower() {
    let db = common::card_db();
    let bullet_from_beyond = 10071310;
    let mut g = setup(&db, &Setup::new(&[bullet_from_beyond], 4));
    assert!(
        !g.legal_actions(&db).contains(&Action::Play { hand: 0 }),
        "not playable without an enemy follower"
    );
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 5, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(g.player(Seat::Second).board.is_empty());
    assert_eq!(hand_ids(&g, Seat::First), vec![FUTURE_CORE, PAST_CORE]);
}

/// 《文面:10372110》
///
/// 選んだカードを破壊できなくても、2ダメージを与える 《カードQ&A:10372110》 《FAQ:yxrw-1c_x》。
#[test]
fn prayer_damage_works_even_when_the_chosen_card_survives() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[PRAYER], 2));
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, LISHENA)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 2, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![LISHENA, PRAYER],
        "the chosen card cannot be destroyed"
    );
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "2 damage still works (the 1/2 is destroyed)"
    );
}

/// 「選んだなら、」は続く文すべてにかかる [rule:resolve.if-chosen-covers-rest]。
/// 選べるカードが無ければ2ダメージも働かない。
#[test]
fn prayer_does_nothing_with_nothing_to_choose() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[PRAYER], 2));
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 2, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.phase, Phase::Main(Seat::First), "nothing to choose");
    assert_eq!(board_ids(&g, Seat::First), vec![PRAYER]);
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        2,
        "not chosen, so no 2 damage"
    );
}

/// 《文面:10372110》
///
/// 進化でも選んで破壊し、2ダメージ。
#[test]
fn prayer_evolve_does_the_same() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[PRAYER], 2));
    common::player_mut(&mut g, Seat::First).board = vec![
        unit(600, common::QUICKBLADER, 1, 1, 0),
        unit(601, common::QUICKBLADER, 1, 1, 0),
    ];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 5, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    g.step(&db, Action::Evolve { unit: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(board_ids(&g, Seat::First), vec![PRAYER]);
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        1,
        "2 damage twice to 5 life"
    );
}

/// 《文面:90074220》
///
/// 次の自分のターン開始時にカウントが0になって働く。
#[test]
fn black_chapter_damages_and_summons_white_chapter() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[], 0));
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, BLACK_CHAPTER)];
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        g.player(Seat::Second).life,
        19,
        "1 damage to the enemy leader"
    );
    assert_eq!(board_ids(&g, Seat::First), vec![WHITE_CHAPTER]);
}

/// 《文面:90074310》
///
/// 選んだカードを破壊できなくても、4ダメージを与える 《カードQ&A:90074310》 《FAQ:bzxvrb09xiw》。
#[test]
fn soul_solo_damage_works_even_when_the_chosen_card_survives() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[SOUL_SOLO], 1));
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, LISHENA)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 5, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![LISHENA],
        "the chosen card cannot be destroyed"
    );
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        1,
        "4 damage still works"
    );
}

/// 《文面:10852120》
///
/// 相手のフォロワーと両方のリーダーが同じ段でダメージを受ける [rule:damage.followers-and-all-leaders]。
/// リーダーの体力が0になっても、その段のフォロワーへのダメージは入る。
/// フォロワーの体力が0になったときも、破壊は両方のリーダーへのダメージより後に記録する。
#[test]
fn marsha_damages_the_enemy_followers_and_the_leaders_in_one_step() {
    let db = card_db();
    let mut game = setup(
        &db,
        &Setup {
            hand_id_base: 100,
            ..Setup::new(&[MARSHA], 10)
        },
    );
    common::player_mut(&mut game, Seat::First).life = 20;
    common::player_mut(&mut game, Seat::Second).life = 5;
    let follower = unit(200, common::QUICKBLADER, 1, 1, 0);
    let follower_id = follower.id;
    common::player_mut(&mut game, Seat::Second).board = vec![follower];
    let moments = game
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("Marsha is playable");
    let events: Vec<cardsim_core::ViewEvent> = moments.iter().map(|moment| moment.event).collect();
    let index = |predicate: &dyn Fn(&cardsim_core::ViewEvent) -> bool| {
        events
            .iter()
            .position(predicate)
            .expect("the event is recorded")
    };
    let own_leader = index(&|event| {
        matches!(
            *event,
            cardsim_core::ViewEvent::LeaderDamaged {
                seat: Seat::First,
                amount: 1
            }
        )
    });
    let enemy_leader = index(&|event| {
        matches!(
            *event,
            cardsim_core::ViewEvent::LeaderDamaged {
                seat: Seat::Second,
                amount: 1
            }
        )
    });
    let follower_hit = index(&|event| {
        matches!(
            *event,
            cardsim_core::ViewEvent::UnitDamaged { unit, amount } if unit == follower_id && amount == 1
        )
    });
    let destroyed = index(
        &|event| matches!(*event, cardsim_core::ViewEvent::Destroyed { unit, .. } if unit == follower_id),
    );
    assert!(
        own_leader < destroyed,
        "the own leader takes damage before the follower is destroyed"
    );
    assert!(
        enemy_leader < destroyed,
        "the enemy leader takes damage before the follower is destroyed"
    );
    assert!(
        follower_hit < destroyed,
        "the follower takes its lethal damage before it is destroyed"
    );
    assert_eq!(game.player(Seat::First).life, 19, "the own leader took 1");
    assert_eq!(game.player(Seat::Second).life, 4, "the enemy leader took 1");
    assert!(
        game.player(Seat::Second).board.is_empty(),
        "the follower with lethal damage is destroyed"
    );

    let mut game = setup(
        &db,
        &Setup {
            hand_id_base: 100,
            ..Setup::new(&[MARSHA], 10)
        },
    );
    common::player_mut(&mut game, Seat::First).life = 20;
    common::player_mut(&mut game, Seat::Second).life = 1;
    common::player_mut(&mut game, Seat::Second).board = vec![unit_with_tribes(
        200,
        DOLL_SLAUGHTER,
        1,
        2,
        0,
        cardsim_core::Tribes::PUPPETRY,
    )];
    game.step(&db, Action::Play { hand: 0 })
        .expect("Marsha is playable");

    assert_eq!(game.phase, Phase::Over(Outcome::Win(Seat::First)));
    assert_eq!(game.player(Seat::First).life, 19, "the own leader took 1");
    let enemy = &game.player(Seat::Second).board;
    assert_eq!(enemy.len(), 1);
    assert_eq!(
        enemy[0].life, 1,
        "the follower of the same step took its damage"
    );
}

/// 両方のリーダーが同じ段で0以下なら、ターンプレイヤーでない側の勝ち [rule:zones.both-leaders-zero]。
#[test]
fn marsha_both_leaders_at_zero_the_turn_player_loses() {
    let db = card_db();
    let mut game = setup(
        &db,
        &Setup {
            hand_id_base: 100,
            ..Setup::new(&[MARSHA], 10)
        },
    );
    common::player_mut(&mut game, Seat::First).life = 1;
    common::player_mut(&mut game, Seat::Second).life = 1;
    game.step(&db, Action::Play { hand: 0 })
        .expect("Marsha is playable");
    assert_eq!(game.phase, Phase::Over(Outcome::Win(Seat::Second)));
}

/// 自分のリーダーだけが0なら相手の勝ち。
/// 相手のリーダーだけが0なら自分の勝ち。
/// どちらも、残った側のリーダーは受けたダメージを保つ。
#[test]
fn marsha_wins_or_loses_by_which_leader_reaches_zero() {
    let db = card_db();

    let mut game = setup(
        &db,
        &Setup {
            hand_id_base: 100,
            ..Setup::new(&[MARSHA], 10)
        },
    );
    common::player_mut(&mut game, Seat::First).life = 1;
    common::player_mut(&mut game, Seat::Second).life = 3;
    game.step(&db, Action::Play { hand: 0 })
        .expect("Marsha is playable");
    assert_eq!(game.phase, Phase::Over(Outcome::Win(Seat::Second)));
    assert_eq!(game.player(Seat::Second).life, 2);

    let mut game = setup(
        &db,
        &Setup {
            hand_id_base: 100,
            ..Setup::new(&[MARSHA], 10)
        },
    );
    common::player_mut(&mut game, Seat::First).life = 5;
    common::player_mut(&mut game, Seat::Second).life = 1;
    game.step(&db, Action::Play { hand: 0 })
        .expect("Marsha is playable");
    assert_eq!(game.phase, Phase::Over(Outcome::Win(Seat::First)));
    assert_eq!(game.player(Seat::First).life, 4);
}

/// 《文面:11174120》
#[test]
fn still_vesha_destroys_only_enemy_followers_at_own_turn_end() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[STILL_VESHA], 10));
    add_follower(&mut g, Seat::First, 950, CAT, 1, 1);
    add_follower(&mut g, Seat::Second, 951, CAT, 1, 1);
    add_follower(&mut g, Seat::Second, 952, IRON_BEAST, 4, 9);
    play(&mut g, &db, STILL_VESHA);
    assert_eq!(g.player(Seat::Second).board.len(), 2);

    end_turn(&mut g, &db);
    assert!(g.player(Seat::Second).board.is_empty());
    assert_eq!(board_ids(&g, Seat::First), [CAT, STILL_VESHA]);

    add_follower(&mut g, Seat::Second, 953, CAT, 1, 1);
    end_turn(&mut g, &db);
    assert_eq!(board_ids(&g, Seat::Second), [CAT]);
}
