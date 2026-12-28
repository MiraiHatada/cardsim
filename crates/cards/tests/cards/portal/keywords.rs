//! キーワードと能力を失う効果。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10474120》
///
/// 能力を失ったフォロワーは【ラストワード】もキーワードも失う [rule:silence.scope] [rule:silence.no-lastword] [rule:text.lost-with-abilities]。
/// 相手のリーダーは受けるダメージが1増える 《FAQ:hinlfe74c》。
#[test]
fn beelzebub_silences_and_kills_without_last_words_and_the_leader_takes_one_extra() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(&[BEELZEBUB], 9));
    let mut warden = unit(701, common::QUICKBLADER, 1, 20, 0);
    warden.keyword_parts = cardsim_core::Timed::settled(Keywords::WARD | Keywords::STORM);
    warden.refresh_keywords();
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, ISAAC, 2, 2, 0), warden];
    let opp_hand = g.player(Seat::Second).hand.len();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.hand.len(), opp_hand, "no last words");
    assert_eq!(opp.board.len(), 1);
    let w = &opp.board[0];
    // (card:10021110) はキーワード以外の印刷された能力を持たない。
    // 能力を失うとキーワードも消えるので、キーワードが空になったことを手がかりにする。
    assert_eq!((w.life, w.keywords), (11, Keywords::NONE));
    assert_eq!(opp.leader_damage_taken_bonus, 1);
    // 相手のリーダーは攻撃でさらに1ダメージを受ける。
    common::player_mut(&mut g, Seat::First)
        .board
        .push(unit(602, common::QUICKBLADER, 2, 2, 0));
    let life = g.player(Seat::Second).life;
    g.step(
        &db,
        Action::Attack {
            attacker: 1,
            target: Target::Leader,
        },
    )
    .unwrap();
    assert_eq!(g.player(Seat::Second).life, life - 3);
    // 攻撃力0の攻撃でも1ダメージを与える [rule:damage.taken-plus-one-zero]。
    common::player_mut(&mut g, Seat::First)
        .board
        .push(unit(603, common::QUICKBLADER, 0, 2, 0));
    g.step(
        &db,
        Action::Attack {
            attacker: 2,
            target: Target::Leader,
        },
    )
    .unwrap();
    assert_eq!(g.player(Seat::Second).life, life - 4);
}

/// (card:10474120) が相手リーダーに与えるダメージ増加は重複する《カードQ&A:10474120#1》 《FAQ:m40wp2v8u1》 [rule:damage.taken-plus-one-stacks]。
#[test]
fn beelzebub_damage_bonus_stacks() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[BEELZEBUB, BEELZEBUB], 9));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 1, 30, 0),
        unit(701, common::QUICKBLADER, 1, 30, 0),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    let attacker = g.player(Seat::First).board.len();
    common::player_mut(&mut g, Seat::First)
        .board
        .push(unit(602, common::QUICKBLADER, 1, 2, 0));
    let life = g.player(Seat::Second).life;
    g.step(
        &db,
        Action::Attack {
            attacker,
            target: Target::Leader,
        },
    )
    .unwrap();
    assert_eq!(g.player(Seat::Second).life, life - 3);
}

/// 自分のリーダーが受けるダメージが1増えていると、(card:10152120) の【ファンファーレ】で4ダメージを受ける [rule:damage.taken-plus-one-all] 《カードQ&A:10474120#2》。
#[test]
fn beelzebub_bonus_raises_velly_self_damage_to_four() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[10152120], 2));
    common::player_mut(&mut g, Seat::First).leader_damage_taken_bonus = 1;
    let life = g.player(Seat::First).life;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, life - 4);
}

/// 自分のリーダーが受けるダメージが1増えていると、相手の超進化によるぶっとびで2ダメージを受ける [rule:damage.taken-plus-one-all] 《カードQ&A:10474120#3》。
#[test]
fn beelzebub_bonus_raises_the_super_evolution_knockout_to_two() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[], 10));
    common::player_mut(&mut g, Seat::First).leader_damage_taken_bonus = 1;
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, common::QUICKBLADER, 1, 1, 0)];
    let mut attacker = unit(700, common::QUICKBLADER, 4, 4, 0);
    attacker.evolution = Evolution::SuperEvolved;
    common::player_mut(&mut g, Seat::Second).board = vec![attacker];
    g.step(&db, Action::EndTurn).unwrap();
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(g.player(Seat::First).life, 18);
}

/// 《文面:10224120》
///
/// 誘発済みの能力はそのユニットが能力をすべて失った後でも解決される。
#[test]
fn a_waiting_ability_resolves_after_its_unit_loses_all_abilities() {
    /// (card:10224120)。5/7。
    const JULIUS: u32 = 10224120;
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(&[BEELZEBUB], 9));
    let julius = common::make_unit_with_tribes(
        700,
        JULIUS,
        CardKind::Follower,
        5,
        10,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::LEVIN,
    );
    common::player_mut(&mut g, Seat::Second).board = vec![julius];
    common::player_mut(&mut g, Seat::Second).life = 15;
    let my_life = g.player(Seat::First).life;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert!(opp.board[0].lost_all_abilities(&db));
    assert_eq!(opp.board[0].life, 1, "9 damage, not destroyed");
    assert_eq!(opp.life, 16, "Julius healed its leader by 1");
    let me = g.player(Seat::First);
    assert_eq!(me.life, my_life - 1, "Julius dealt 1 to the Beelzebub side");
    assert!(me.board[0].keywords.contains(Keywords::CANNOT_ATTACK));
}

// (card:10471110)。
#[test]
fn sho_barrier_on_super_evolve_turn() {
    let db = card_db();

    // 超進化可能ターンならバリアを持つ
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 7);
        give_hand(&mut game, SHO);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert!(p1.board[0].keywords.contains(Keywords::BARRIER));
    }

    // 超進化可能ターンでなければバリアを持たない
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 5);
        give_hand(&mut game, SHO);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert!(!p1.board[0].keywords.contains(Keywords::BARRIER));
    }
}

// (card:10773110)。
#[test]
fn wild_caster_rush_grant_and_enhance() {
    let db = card_db();

    // 通常3 PP: 出た(card:90071130) に【突進】がつき、出たとき1枚引く。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 3);
        give_hand(&mut game, WILD_CASTER);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 2);
        assert_eq!(p1.board[1].card, CardId::new(ANALYZE_ARTIFACT));
        assert!(p1.board[1].keywords.contains(Keywords::RUSH));
        assert_eq!(p1.hand.len(), 1); // `ANALYZE_ARTIFACT` の出たとき能力で1枚引いた
    }

    // 【エンハンス_5】: `ANALYZE_ARTIFACT` と `MYSTIC_ARTIFACT` の両方が出る。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 5);
        give_hand(&mut game, WILD_CASTER);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 3);
        assert_eq!(p1.board[1].card, CardId::new(ANALYZE_ARTIFACT));
        assert_eq!(p1.board[2].card, CardId::new(MYSTIC_ARTIFACT));
    }
}

// (card:10871120)。
#[test]
fn riona_super_evolve_gives_stealth() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    set_turn(&mut game, 7);
    common::player_mut(&mut game, Seat::First).sep = 1;
    add_follower(&mut game, Seat::First, 1, RIONA, 2, 2);
    add_follower(&mut game, Seat::First, 2, MARIONETTE_LANCER, 2, 1);

    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Ally(1))).unwrap();

    let p1 = game.player(Seat::First);
    assert!(p1.board[1].keywords.contains(Keywords::AMBUSH));
}

// (card:10973110)。
#[test]
fn iron_confidant_highlander() {
    let db = card_db();

    // ハイランダーなら相手のフォロワーを破壊して疾走を持つ。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::set_deck(&mut game, Seat::First, &[10071120, 10071130]);
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
        give_hand(&mut game, IRON_CONFIDANT);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board.len(), 0);
        let p1 = game.player(Seat::First);
        assert!(p1.board[0].keywords.contains(Keywords::STORM));
    }

    // ハイランダーでないなら破壊のみで疾走を持たない。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::set_deck(&mut game, Seat::First, &[10071120, 10071120]);
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
        give_hand(&mut game, IRON_CONFIDANT);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board.len(), 0);
        let p1 = game.player(Seat::First);
        assert!(!p1.board[0].keywords.contains(Keywords::STORM));
    }
}

/// 《文面:10171140》
///
/// (card:10171310) で2枚出ても【必殺】は1枚目だけ 《カードQ&A:10171140》。
#[test]
fn automata_assassin_grants_bane_once_per_turn() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[SUBSTITUTE], 3));
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, AUTOMATA, 2, 2, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3, "the assassin and two improved puppets");
    assert_eq!(me.board[1].card, CardId::new(IMPROVED_PUPPET));
    assert!(
        me.board[1].keywords.contains(Keywords::BANE),
        "the first has bane"
    );
    assert!(
        !me.board[2].keywords.contains(Keywords::BANE),
        "the second does not (once per turn)"
    );
}

/// 《文面:10174120》
///
/// 出した(card:90074120) が2つのキーワードを持つ。
#[test]
fn orchis_summons_loid_with_storm_and_bane() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[ORCHIS], 8));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(board_ids(&g, Seat::First), vec![ORCHIS, LOID]);
    assert!(
        me.board[1].keywords.contains(Keywords::STORM)
            && me.board[1].keywords.contains(Keywords::BANE),
        "a puppet follower, so storm and bane"
    );
}

/// 《文面:10273110》
///
/// 付与した効果は働くが、体力0の破壊は止まらない。《カードQ&A:10273110》。
#[test]
fn jasper_grants_ward_and_indestructible_but_damage_still_kills() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[JASPER, ANCIENT_ARTIFACT], 5));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![ANCIENT_ARTIFACT, PAST_CORE]);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    {
        let hand = &g.player(Seat::First).hand;
        assert!(
            hand[0].state().keywords.contains(Keywords::WARD)
                && hand[0].state().keywords.contains(Keywords::INDESTRUCTIBLE)
        );
    }

    // 場に出してダメージで体力0にすると、体力0による破壊は止まらない。
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        g.player(Seat::First).board[1]
            .keywords
            .contains(Keywords::INDESTRUCTIBLE),
        "still has it on the board"
    );
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 9, 0)];
    attack_follower(&mut g, &db, 1, 0);
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![JASPER],
        "destroyed at zero life"
    );
}

/// 《文面:90074120》
///
/// 1/6で2つのキーワードを持つ。
#[test]
fn loid_has_ward_and_choice_lock() {
    let db = common::card_db();
    let def = db.get(CardId::new(LOID));
    assert!(def.keywords.contains(Keywords::WARD));
    assert!(def.rewrites.contains(&Rewrite::ChoiceLock));
    assert_eq!((def.atk, def.life), (1, 6));
}

/// 《文面:90074120》
///
/// 1枚目で(card:90074120)、2枚目で(card:10174120) を選んで両方破壊できる。《カードQ&A:90074120》。
#[test]
fn choice_lock_applies_only_to_the_first_pick() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[SYLVIA], 6));
    common::player_mut(&mut g, Seat::Second).board =
        vec![board_card(&db, 700, ORCHIS), board_card(&db, 701, LOID)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let actions = g.legal_actions(&db);
    assert!(
        actions.contains(&Action::Choose(Pick::Enemy(1))),
        "the choice-locked follower is selectable"
    );
    assert!(
        !actions.contains(&Action::Choose(Pick::Enemy(0))),
        "the other follower is not selectable while the choice-locked one is a candidate"
    );
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "free choice after the first pick"
    );
}

/// 《文面:90074120》
///
/// 「相手の場のフォロワーと相手のリーダーのどちらか1つを選ぶ形」は、【守護】がいてもリーダーを選べるが、(card:90074120) がいると候補からリーダーが外れる [rule:choose.leader-always]。
#[test]
fn loid_takes_the_leader_out_of_the_follower_or_leader_choice() {
    /// (card:10123310)。相手のフォロワーとリーダーのどちらか1つを選ぶ。
    const TENTACLE_BITE: u32 = 10123310;
    let db = common::card_db();

    // 【守護】だけの盤面では、リーダーも候補に残る。
    let mut g = setup(&db, &Setup::new(&[TENTACLE_BITE], 7));
    common::player_mut(&mut g, Seat::Second).board = vec![board_card(&db, 700, OBLIVIATION_BUTLER)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        legal_choices(&g, &db),
        vec![Pick::Enemy(0), Pick::EnemyLeader],
        "without the locked follower the leader is a candidate"
    );

    // (card:90074120) と【守護】のフォロワーがいれば、候補は前者だけになり、リーダーは選べない。
    let mut g = setup(&db, &Setup::new(&[TENTACLE_BITE], 7));
    common::player_mut(&mut g, Seat::Second).board = vec![
        board_card(&db, 700, OBLIVIATION_BUTLER),
        board_card(&db, 701, LOID),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        legal_choices(&g, &db),
        vec![Pick::Enemy(1)],
        "with the locked follower only it is a candidate"
    );
}

/// 《文面:11071110》
///
/// 《文面:11071120》
#[test]
fn butler_and_otherworld_visitor_have_their_printed_keywords() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[OBLIVIATION_BUTLER], 2));
    play(&mut g, &db, OBLIVIATION_BUTLER);
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::WARD)
    );

    let mut g = setup(&db, &Setup::new(&[OTHERWORLD_VISITOR], 6));
    play(&mut g, &db, OTHERWORLD_VISITOR);
    let visitor = &g.player(Seat::First).board[0];
    assert!(visitor.keywords.contains(Keywords::STORM));
    assert!(visitor.keywords.contains(Keywords::AURA));
}

/// 《文面:11071310》
///
/// 手札に加えた(card:90071120) は【必殺】か【守護】のどちらか一方だけを持つ。
/// 複数の seed で、どちらの能力も選ばれうる。
#[test]
fn assembly_failure_adds_an_improved_puppet_with_one_of_two_random_keywords() {
    let db = card_db();
    let mut seen_bane = false;
    let mut seen_ward = false;
    for seed in 1..=24u64 {
        let mut g = setup(&db, &Setup::new(&[ASSEMBLY_FAILURE], 1));
        g.detach_with_seed(seed);
        play(&mut g, &db, ASSEMBLY_FAILURE);

        let hand = &g.player(Seat::First).hand;
        assert_eq!(hand.len(), 1);
        let puppet = &hand[0];
        assert_eq!(puppet.card(), CardId::new(IMPROVED_PUPPET));
        let keywords = puppet.state().keywords;
        assert_ne!(
            keywords.contains(Keywords::BANE),
            keywords.contains(Keywords::WARD),
            "seed {seed}: exactly one of bane and ward: {keywords:?}"
        );
        seen_bane |= keywords.contains(Keywords::BANE);
        seen_ward |= keywords.contains(Keywords::WARD);
    }
    assert!(seen_bane && seen_ward, "both bane and ward can be chosen");
}

/// 加えたカードがどちらのキーワードを持つかは手札の中のことなので、持ち主だけが知る [rule:visible.random-option-hidden] [rule:visible.hand-events]。
#[test]
fn assembly_failure_hides_the_chosen_keyword_from_the_opponent() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[ASSEMBLY_FAILURE], 1));
    let start = g.trace().expect("the test game is sealed").len();
    play(&mut g, &db, ASSEMBLY_FAILURE);
    common::assert_options_hidden_from_opponent(&g, start);
}

/// 《文面:11172120》
#[test]
fn devotion_jasper_adds_a_castle_with_barrier_and_copies_it_on_super_evolve() {
    let db = card_db();
    let mut g = setup(&db, &Setup::evolvable(&[DEVOTION_JASPER], 2));
    play(&mut g, &db, DEVOTION_JASPER);
    assert_eq!(hand_ids(&g, Seat::First), [CASTLE_ARTIFACT]);
    assert!(
        g.player(Seat::First).hand[0]
            .state()
            .keywords
            .contains(Keywords::BARRIER)
    );

    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    choose(&mut g, &db, Pick::Hand(0));
    assert_eq!(
        board_ids(&g, Seat::First),
        [DEVOTION_JASPER, CASTLE_ARTIFACT]
    );
    assert!(
        g.player(Seat::First).board[1]
            .keywords
            .contains(Keywords::BARRIER)
    );
    assert_eq!(hand_ids(&g, Seat::First), [CASTLE_ARTIFACT]);
}

/// コスト5のアーティファクトフォロワーは選べる。コスト10やアーティファクトタイプでないフォロワーは選べない。
#[test]
fn devotion_jasper_copies_only_artifacts_costing_five_or_less() {
    let db = card_db();
    let mut g = setup(&db, &Setup::evolvable(&[DEVOTION_JASPER], 2));
    play(&mut g, &db, DEVOTION_JASPER);
    give_hand(&mut g, OMEGA);
    give_hand(&mut g, DESTROY_ARTIFACT_ALPHA);
    give_hand(&mut g, CAT);

    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let picks: Vec<Action> = g
        .legal_actions(&db)
        .into_iter()
        .filter(|a| matches!(a, Action::Choose(_)))
        .collect();
    assert_eq!(
        picks,
        [Action::Choose(Pick::Hand(0)), Action::Choose(Pick::Hand(2))]
    );
}

/// (card:10871120) で【潜伏】を得た(card:10774120) は、相手の場にフォロワーがなければ進化しても【潜伏】を失わない 《カードQ&A:10871120》。
#[test]
fn myuu_keeps_the_ambush_when_nothing_is_damaged() {
    let db = card_db();
    let mut g = setup(&db, &Setup::evolvable(&[], 10));
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, 10871120),
        board_card(&db, 601, 10774120),
    ];
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::Evolve { unit: 1 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3, "the artifact entered");
    assert!(me.board[1].keywords.contains(Keywords::AMBUSH));
}
