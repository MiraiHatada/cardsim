//! 場に出す効果とトークン。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_core::{FollowerStats, ViewEvent};

// (card:10671120)。
#[test]
fn bright_creator_summons_alpha() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    give_hand(&mut game, BRIGHT_CREATOR);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.board[1].card, CardId::new(DESTROY_ARTIFACT_ALPHA));
    assert!(p1.board[1].keywords.contains(Keywords::BANE));
    assert!(p1.board[1].keywords.contains(Keywords::WARD));
}

// (card:10672310)。
#[test]
fn common_blueprint_summons_and_buffs() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    give_hand(&mut game, COMMON_BLUEPRINT);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 3);
    assert_eq!(p1.board[0].card, CardId::new(FOOLISH_WEAPON));
    assert_eq!(p1.board[0].life, 5); // 4 + 1
    assert_eq!(p1.board[1].card, CardId::new(INFERIOR_TOY));
    assert_eq!(p1.board[1].life, 4); // 3 + 1
    assert_eq!(p1.board[2].card, CardId::new(CLUMSY_PUPPET));
    assert_eq!(p1.board[2].life, 2); // 1 + 1
}

// (card:10771120)。
#[test]
fn dope_dancer_artifact_kinds() {
    let db = card_db();

    // 3種類以上なら2枚召喚（計3体）。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::player_mut(&mut game, Seat::First)
            .tally
            .artifacts_entered = vec![
            CardId::new(ANALYZE_ARTIFACT),
            CardId::new(ANCIENT_ARTIFACT),
            CardId::new(MYSTIC_ARTIFACT),
        ];
        give_hand(&mut game, DOPE_DANCER);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).board.len(), 3);
    }

    // 3種類未満なら1枚召喚（計2体）。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::player_mut(&mut game, Seat::First)
            .tally
            .artifacts_entered = vec![];
        give_hand(&mut game, DOPE_DANCER);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).board.len(), 2);
    }
}

// (card:10772110)。
#[test]
fn chill_skater_fanfare_and_evolve() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    set_turn(&mut game, 5);
    common::player_mut(&mut game, Seat::First).ep = 1;
    give_hand(&mut game, CHILL_SKATER);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).hand.len(), 1);
    assert_eq!(
        game.player(Seat::First).hand[0].card(),
        CardId::new(ANCIENT_ARTIFACT)
    );

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).hand.len(), 2);
    assert_eq!(
        game.player(Seat::First).hand[1].card(),
        CardId::new(ANCIENT_ARTIFACT)
    );
}

// (card:10772120)。
#[test]
fn bold_painter_artifact_kinds() {
    let db = card_db();

    // 3種類以上: 相手を破壊し、2体召喚。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::player_mut(&mut game, Seat::First)
            .tally
            .artifacts_entered = vec![
            CardId::new(ANALYZE_ARTIFACT),
            CardId::new(ANCIENT_ARTIFACT),
            CardId::new(MYSTIC_ARTIFACT),
        ];
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
        give_hand(&mut game, BOLD_PAINTER);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board.len(), 0);
        assert_eq!(game.player(Seat::First).board.len(), 3); // ペインター + 2体
    }

    // 3種類未満: 相手を破壊するだけ。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::player_mut(&mut game, Seat::First)
            .tally
            .artifacts_entered = vec![];
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
        give_hand(&mut game, BOLD_PAINTER);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board.len(), 0);
        assert_eq!(game.player(Seat::First).board.len(), 1); // ペインターのみ
    }
}

// (card:10774120)。
#[test]
fn miu_damages_on_artifact_entry_and_gains_storm_on_super_evolve() {
    let db = card_db();

    // アーティファクトが出たときにランダムな敵フォロワーに3ダメージ。進化で(card:90071140) を召喚。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 5);
        add_follower(&mut game, Seat::First, 1, MIU, 3, 5);
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 10);
        common::player_mut(&mut game, Seat::First).ep = 1;

        game.step(&db, Action::Evolve { unit: 0 }).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 2);
        assert_eq!(p1.board[1].card, CardId::new(ANCIENT_ARTIFACT));

        let p2 = game.player(Seat::Second);
        // (card:90071140) が出たことで(card:10774120) の能力が誘発し、3ダメージ。
        assert_eq!(p2.board[0].life, 7);
    }

    // 超進化時: アーティファクトの種類が3以上なら【疾走】。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 7);
        common::player_mut(&mut game, Seat::First).sep = 1;
        common::player_mut(&mut game, Seat::First)
            .tally
            .artifacts_entered = vec![
            CardId::new(ANALYZE_ARTIFACT),
            CardId::new(ANCIENT_ARTIFACT),
            CardId::new(MYSTIC_ARTIFACT),
        ];
        add_follower(&mut game, Seat::First, 1, MIU, 3, 5);

        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert!(p1.board[0].keywords.contains(Keywords::STORM));
    }

    // 超進化時: アーティファクトの種類が3未満なら【疾走】なし。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 7);
        common::player_mut(&mut game, Seat::First).sep = 1;
        common::player_mut(&mut game, Seat::First)
            .tally
            .artifacts_entered = vec![];
        add_follower(&mut game, Seat::First, 1, MIU, 3, 5);

        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert!(!p1.board[0].keywords.contains(Keywords::STORM));
    }
}

// (card:10873110)。
#[test]
fn miriam_destroys_a_follower_and_summons_a_radiant_artifact() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
    give_hand(&mut game, RECIPROCATE_MIRIAM);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board.len(), 0);
    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.board[1].card, CardId::new(RADIANT_ARTIFACT));
}

// (card:10971120)。
#[test]
fn twin_drone_girl_fanfare_and_evolve() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    set_turn(&mut game, 5);
    common::player_mut(&mut game, Seat::First).ep = 1;
    give_hand(&mut game, TWIN_DRONE_GIRL);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 2);
    assert_eq!(
        game.player(Seat::First).board[1].card,
        CardId::new(ANALYZE_ARTIFACT)
    );

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 3);
    assert_eq!(
        game.player(Seat::First).board[2].card,
        CardId::new(ANALYZE_ARTIFACT)
    );
}

// (card:10972120)。
#[test]
fn knife_stringer_summons_and_puppet_burn() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    give_hand(&mut game, KNIFE_STRINGER);

    // プレイすると(card:90071120) と(card:90071110) が召喚され、人形が出るたび相手プレイヤーに1ダメージ（計2ダメージ）。
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 3);
    assert_eq!(p1.board[1].card, CardId::new(IMPROVED_PUPPET));
    assert_eq!(p1.board[2].card, CardId::new(PUPPET));

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.life, 18); // 20 - 2
}

// (card:10974120)。
#[test]
fn eyes_eden_fanfare_and_trigger() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    set_turn(&mut game, 7);
    common::player_mut(&mut game, Seat::First).sep = 1;
    add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
    add_follower(&mut game, Seat::Second, 3, 10041110, 1, 5);
    give_hand(&mut game, EYES_EDEN);

    // プレイで(card:90074150) が召喚される。
    // (card:90074150) はアーティファクトフォロワーなので、(card:10974120) の能力が誘発し、相手のフォロワー1体を破壊する。
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.board[1].card, CardId::new(FIRING_PIN_JAILER));

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board.len(), 1);

    // 超進化時: 再び(card:90074150) が召喚され、残りの敵フォロワーも破壊される。
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 3);
    assert_eq!(game.player(Seat::Second).board.len(), 0);
}

// (card:90071110)。
#[test]
fn puppet_destroyed_at_opponent_turn_end() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    add_follower_with_tribes(
        &mut game,
        Seat::First,
        1,
        PUPPET,
        1,
        1,
        cardsim_core::Tribes::PUPPETRY,
    );

    // 自分のターン終了では残る
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 1);

    // 相手のターン終了で破壊される
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 0);
}

// (card:90071120)。
#[test]
fn improved_puppet_destroyed_at_opponent_turn_end() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    add_follower_with_tribes(
        &mut game,
        Seat::First,
        1,
        IMPROVED_PUPPET,
        3,
        3,
        cardsim_core::Tribes::PUPPETRY,
    );

    // 相手のターン終了で破壊される
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 0);
}

// (card:90071130)。
#[test]
fn analyze_artifact_draws_on_enter() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    give_hand(&mut game, ANALYZE_ARTIFACT);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.player(Seat::First).hand.len(), 1);
}

/// 《文面:10171120》
///
/// データどおりの1/5【守護】が場に出る。
#[test]
fn dirk_summons_castle_artifact() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[DIRK], 5));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(board_ids(&g, Seat::First), vec![DIRK, CASTLE_ARTIFACT]);
    assert_eq!((me.board[1].atk, me.board[1].life), (1, 5));
    assert!(me.board[1].keywords.contains(Keywords::WARD));
}

/// 《文面:10171310》
///
/// 2枚出る。
#[test]
fn doll_substitute_summons_two_improved_puppets() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[SUBSTITUTE], 3));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![IMPROVED_PUPPET, IMPROVED_PUPPET]
    );
}

/// 《文面:10172110》
///
/// ファンファーレで2枚のコアが手札に加わり、進化で(card:90072110) が場に出る。
#[test]
fn lukina_adds_cores_and_evolve_summons_attack_artifact() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[LUKINA], 4));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![FUTURE_CORE, PAST_CORE]);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(board_ids(&g, Seat::First), vec![LUKINA, ATTACK_ARTIFACT]);
}

/// 《文面:10173140》
///
/// 手札のカードは残り、コピーが場に出る。
#[test]
fn aruette_evolve_copies_an_artifact_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[ARUETTE, ANALYZE_ARTIFACT], 5));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![ANALYZE_ARTIFACT, FUTURE_CORE, PAST_CORE]
    );
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(board_ids(&g, Seat::First), vec![ARUETTE, ANALYZE_ARTIFACT]);
    assert!(
        me.hand.iter().any(|h| h.card().raw() == ANALYZE_ARTIFACT),
        "the original card stays in hand"
    );
}

/// 《文面:10174120》
///
/// 超進化で(card:90071120) が2枚出る。
#[test]
fn orchis_super_evolve_summons_two_improved_puppets() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[ORCHIS], 8));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let ids = board_ids(&g, Seat::First);
    assert_eq!(
        ids.len(),
        4,
        "the card, its token, and two improved puppets"
    );
    assert_eq!(ids[2..], [IMPROVED_PUPPET, IMPROVED_PUPPET]);
}

/// 《文面:10174130》
///
/// 2枚しかなくても、選べるだけ選ぶ。《カードQ&A:10174130》。
#[test]
fn lamia_copies_as_many_as_possible() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(&[LAMIA, ANALYZE_ARTIFACT, ANCIENT_ARTIFACT], 8),
    );
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![LAMIA, ANALYZE_ARTIFACT, ANCIENT_ARTIFACT],
        "two copies enter"
    );
}

/// 《文面:10271110》
///
/// ファンファーレと進化で、(card:90072110) が場に、(card:90071220) が手札に加わる。
#[test]
fn engine_blader_on_fanfare_and_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[ENGINE_BLADE], 6));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![ENGINE_BLADE, ATTACK_ARTIFACT]
    );
    assert_eq!(hand_ids(&g, Seat::First), vec![PAST_CORE]);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![ENGINE_BLADE, ATTACK_ARTIFACT, ATTACK_ARTIFACT]
    );
    assert_eq!(hand_ids(&g, Seat::First), vec![PAST_CORE, PAST_CORE]);
}

/// 《文面:10272120》
///
/// 攻撃力5のフォロワーは候補にない。コピーは進化の状態もコピーする。《カードQ&A:10272120》。
#[test]
fn akim_steals_a_copy_of_a_weak_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[AKIM], 5));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 3, 3, 0),
        unit(701, common::QUICKBLADER, 5, 5, 0),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let actions = g.legal_actions(&db);
    assert!(
        actions.contains(&Action::Choose(Pick::Enemy(0))),
        "attack 3 is selectable"
    );
    assert!(
        !actions.contains(&Action::Choose(Pick::Enemy(1))),
        "attack 5 is not selectable"
    );
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    {
        let enemy = g.player(Seat::Second);
        assert_eq!(enemy.board.len(), 1, "banishes it");
        assert_eq!(
            enemy.cemetery, 0,
            "banished, so it does not go to the cemetery"
        );
    }
    let me = g.player(Seat::First);
    assert_eq!(board_ids(&g, Seat::First), vec![AKIM, common::QUICKBLADER]);
    assert_eq!((me.board[1].atk, me.board[1].life), (3, 3), "copy");
}

/// 《文面:10273310》
///
/// (card:90074120) と(card:90074130) が場に出る。
#[test]
fn combat_summons_loid_and_victoria() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[COMBAT], 6));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(board_ids(&g, Seat::First), vec![LOID, VICTORIA]);
}

/// 《文面:10274110》
///
/// 出した(card:90074130) は人形なので【守護】を持ち、`SYMPHONIA` 自身は持たない。
/// 進化で出る(card:90071120) も【守護】を持つ。
#[test]
fn symphonia_heart_summons_victoria_and_a_puppet_on_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[SYMPHONIA], 5));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(board_ids(&g, Seat::First), vec![SYMPHONIA, VICTORIA]);
    let me = g.player(Seat::First);
    assert!(
        me.board[1].keywords.contains(Keywords::WARD),
        "the puppet follower has ward"
    );
    assert!(
        !me.board[0].keywords.contains(Keywords::WARD),
        "the card itself is not a puppet, so it has no ward"
    );

    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![SYMPHONIA, VICTORIA, IMPROVED_PUPPET]
    );
    assert!(
        g.player(Seat::First).board[2]
            .keywords
            .contains(Keywords::WARD),
        "the improved puppet also has ward"
    );
}

/// 《文面:10274120》
///
/// 手札のアーティファクトフォロワーのコピーが場に出る。超進化すると、攻撃できる回数が2回になる。
#[test]
fn kalla_copies_and_grants_double_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[KALLA, ANALYZE_ARTIFACT], 5));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![KALLA, ANALYZE_ARTIFACT],
        "a copy of the hand artifact enters"
    );
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::DOUBLE_ATTACK)
    );
}

/// 《文面:10371310》
///
/// 相手のフォロワーを破壊し、(card:90071110) 2枚を手札に加える。
#[test]
fn string_assault_destroys_and_adds_two_puppets() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[STRING_ASSAULT], 4));
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 9, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(g.player(Seat::Second).board.is_empty());
    assert_eq!(hand_ids(&g, Seat::First), vec![PUPPET, PUPPET]);
}

/// 《文面:10373310》
///
/// 自分のカードを破壊し、(card:90074210) を場に出す。
#[test]
fn annihilation_summons_the_white_chapter() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[ANNIHILATION], 2));
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, common::QUICKBLADER, 1, 1, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(board_ids(&g, Seat::First), vec![WHITE_CHAPTER]);
    assert_eq!(me.board[0].countdown, Some(1), "countdown 1");
}

/// 《文面:10374120》
///
/// 進化で(card:90074210) を場に出す。
#[test]
fn lishena_evolve_summons_white_chapter() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[LISHENA], 4));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(board_ids(&g, Seat::First), vec![LISHENA, WHITE_CHAPTER]);
}

/// 《文面:10572110》
///
/// コピーが場に出て、手札のカードは残る。コストは手札での現在のコストで判定する [rule:hand-to-board.copy]。
#[test]
fn geographer_copies_a_hand_artifact_follower_to_the_board() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[GEOGRAPHER, MYSTIC_ARTIFACT], common::QUICKBLADER, 42),
    );
    set_turn(&mut g, 7);
    common::player_mut(&mut g, Seat::First).sep = 2;
    play(&mut g, &db, GEOGRAPHER);
    // ファンファーレで(card:90073120) が手札に加わる。
    assert!(
        hand_ids(&g, Seat::First).contains(&DESTROY_ARTIFACT_BETA),
        "the fanfare adds beta"
    );
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let mystic = g
        .player(Seat::First)
        .hand
        .iter()
        .position(|h| h.card() == CardId::new(MYSTIC_ARTIFACT))
        .expect("the mystic artifact is in hand");
    choose(&mut g, &db, Pick::Hand(mystic));
    assert!(
        board_ids(&g, Seat::First).contains(&MYSTIC_ARTIFACT),
        "the copy enters"
    );
    assert!(
        hand_ids(&g, Seat::First).contains(&MYSTIC_ARTIFACT),
        "the hand card remains"
    );
}

/// 《文面:10574120》
#[test]
fn imari_summons_a_goblin_on_a_spell_when_evolved() {
    let db = card_db();
    let mut g = setup(&db, &Setup::with_deck(&[IMARI], common::QUICKBLADER, 42));
    play(&mut g, &db, IMARI);
    step(&mut g, &db, Action::Evolve { unit: 0 });
    // 進化後にスペルをプレイする。
    common::player_mut(&mut g, Seat::First)
        .hand
        .push(common::make_hand_card(600, common::FOREST_MYSTERY));
    play(&mut g, &db, common::FOREST_MYSTERY);
    assert!(
        board_ids(&g, Seat::First).contains(&IMARI_GOBLIN),
        "the goblin enters"
    );

    // 進化前なら出ない。
    let mut g = setup(
        &db,
        &Setup::with_deck(&[IMARI, common::FOREST_MYSTERY], common::QUICKBLADER, 42),
    );
    play(&mut g, &db, IMARI);
    choose(&mut g, &db, Pick::Hand(0));
    common::player_mut(&mut g, Seat::First)
        .hand
        .push(common::make_hand_card(600, common::FOREST_MYSTERY));
    play(&mut g, &db, common::FOREST_MYSTERY);
    assert!(
        !board_ids(&g, Seat::First).contains(&IMARI_GOBLIN),
        "it does not enter before evolving"
    );
}

/// 《文面:10174130》
///
/// 選ぶ順を手札の右からにしても、コピーは手札の左から順に場に出る [rule:order.multi-enter]。
#[test]
fn lamia_puts_the_copies_out_in_hand_order() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(
            &[LAMIA, ANCIENT_ARTIFACT, MYSTIC_ARTIFACT, RADIANT_ARTIFACT],
            8,
        ),
    );
    play(&mut g, &db, LAMIA);
    choose(&mut g, &db, Pick::Hand(2));
    choose(&mut g, &db, Pick::Hand(1));
    choose(&mut g, &db, Pick::Hand(0));
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![LAMIA, ANCIENT_ARTIFACT, MYSTIC_ARTIFACT, RADIANT_ARTIFACT],
        "the copies enter from the left of the hand"
    );
}

/// 空きが選んだ枚数より少ないときも、出るコピーは手札の左から決まる [rule:order.multi-enter]。
#[test]
fn lamia_fills_the_last_slot_with_the_leftmost_chosen_card() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(
            &[LAMIA, ANCIENT_ARTIFACT, MYSTIC_ARTIFACT, RADIANT_ARTIFACT],
            8,
        ),
    );
    for i in 0..3 {
        add_follower(&mut g, Seat::First, 700 + i, common::QUICKBLADER, 1, 1);
    }
    play(&mut g, &db, LAMIA);
    choose(&mut g, &db, Pick::Hand(2));
    choose(&mut g, &db, Pick::Hand(1));
    choose(&mut g, &db, Pick::Hand(0));
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![
            common::QUICKBLADER,
            common::QUICKBLADER,
            common::QUICKBLADER,
            LAMIA,
            ANCIENT_ARTIFACT
        ],
        "only the leftmost chosen card enters"
    );
    let me = g.player(Seat::First);
    assert_eq!(
        me.banished,
        vec![CardId::new(MYSTIC_ARTIFACT), CardId::new(RADIANT_ARTIFACT)],
        "the copies that do not fit are banished from the left of the hand"
    );
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![ANCIENT_ARTIFACT, MYSTIC_ARTIFACT, RADIANT_ARTIFACT],
        "the originals stay in hand"
    );
}

/// 《文面:10172320》
///
/// 選ぶ順を手札の右からにしても、コピーは手札の左から順に場に出て、どちらも与えられたテキストを持つ [rule:order.multi-enter]。
#[test]
fn rekido_puts_the_copies_out_in_hand_order() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(&[REKIDO, ANCIENT_ARTIFACT, MYSTIC_ARTIFACT], 5),
    );
    play(&mut g, &db, REKIDO);
    choose(&mut g, &db, Pick::Hand(1));
    choose(&mut g, &db, Pick::Hand(0));
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![ANCIENT_ARTIFACT, MYSTIC_ARTIFACT],
        "the copies enter from the left of the hand"
    );
    for u in &g.player(Seat::First).board {
        assert_eq!(u.granted.len(), 1, "each copy has the text");
    }
}

/// 空きが選んだ枚数より少ないときも、出るコピーは手札の左から決まる [rule:order.multi-enter]。
#[test]
fn rekido_fills_the_last_slot_with_the_leftmost_chosen_card() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(&[REKIDO, ANCIENT_ARTIFACT, MYSTIC_ARTIFACT], 5),
    );
    for i in 0..4 {
        add_follower(&mut g, Seat::First, 700 + i, common::QUICKBLADER, 1, 1);
    }
    play(&mut g, &db, REKIDO);
    choose(&mut g, &db, Pick::Hand(1));
    choose(&mut g, &db, Pick::Hand(0));
    let me = g.player(Seat::First);
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![
            common::QUICKBLADER,
            common::QUICKBLADER,
            common::QUICKBLADER,
            common::QUICKBLADER,
            ANCIENT_ARTIFACT
        ],
        "only the leftmost chosen card enters"
    );
    assert_eq!(
        me.banished,
        vec![CardId::new(MYSTIC_ARTIFACT)],
        "the copy that does not fit is banished"
    );
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![ANCIENT_ARTIFACT, MYSTIC_ARTIFACT],
        "the originals stay in hand"
    );
}

/// 《文面:10172320》
///
/// 場の空きが1枠のときにコピーを2枚出すと、後のコピーは現れてすぐ消滅する [rule:zones.board-overflow-created]。
/// その攻撃力と体力は手札で受けた変化を含み、両者に見える [fact:screen.vanishing-card]。
/// 消滅したカードの詳細は開けず、印も出ないのでキーワードは知らせない [fact:screen.card-detail]。
#[test]
fn a_copy_that_does_not_fit_is_told_with_the_stats_it_would_have_had() {
    let db = card_db();
    for keywords in [Keywords::NONE, Keywords::WARD] {
        let mut g = setup(
            &db,
            &Setup::evolvable(&[REKIDO, DESTROY_ARTIFACT_ALPHA, DESTROY_ARTIFACT_ALPHA], 5),
        );
        let later = &mut common::player_mut(&mut g, Seat::First).hand[2];
        later.state_mut().life_mod = 2;
        later.state_mut().keywords = keywords;
        for i in 0..4 {
            add_follower(&mut g, Seat::First, 700 + i, common::QUICKBLADER, 1, 1);
        }

        let mut moments = Vec::new();
        for action in [
            Action::Play { hand: 0 },
            Action::Choose(Pick::Hand(0)),
            Action::Choose(Pick::Hand(1)),
        ] {
            moments.extend(g.step_recording(&db, action).expect("a legal action"));
        }

        let first = &g.player(Seat::First).board[4];
        assert_eq!(
            (first.card, first.atk, first.life),
            (CardId::new(DESTROY_ARTIFACT_ALPHA), 3, 5)
        );
        let vanished: Vec<ViewEvent> = moments
            .iter()
            .map(|m| m.event)
            .filter(|event| matches!(event, ViewEvent::Vanished { .. }))
            .collect();
        assert_eq!(
            vanished,
            [ViewEvent::Vanished {
                seat: Seat::First,
                card: CardId::new(DESTROY_ARTIFACT_ALPHA),
                stats: Some(FollowerStats { atk: 3, life: 7 }),
            }]
        );
    }
}

/// 《文面:11072120》
#[test]
fn launcher_cat_summons_attack_and_ancient_artifacts() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[LAUNCHER_CAT], 6));
    play(&mut g, &db, LAUNCHER_CAT);

    assert_eq!(
        board_ids(&g, Seat::First),
        vec![LAUNCHER_CAT, ATTACK_ARTIFACT, ANCIENT_ARTIFACT]
    );
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::RUSH)
    );
}

/// 《文面:11073110》
#[test]
fn gentleman_fanfare_adds_two_clues_and_it_has_ward() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[OBLIVIATION_GENTLEMAN], 8));
    play(&mut g, &db, OBLIVIATION_GENTLEMAN);

    assert_eq!(hand_ids(&g, Seat::First), vec![CLUE, CLUE]);
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::WARD)
    );
}

/// 《文面:11171120》
#[test]
fn resting_mechanic_adds_an_artifact_and_summons_a_snow_knight_on_evolve() {
    let db = card_db();
    let mut g = setup(&db, &Setup::evolvable(&[RESTING_MECHANIC], 3));
    play(&mut g, &db, RESTING_MECHANIC);
    assert_eq!(hand_ids(&g, Seat::First), [MYSTIC_ARTIFACT]);
    assert_eq!(board_ids(&g, Seat::First), [RESTING_MECHANIC]);

    step(&mut g, &db, Action::Evolve { unit: 0 });
    assert_eq!(board_ids(&g, Seat::First), [RESTING_MECHANIC, SNOW_KNIGHT]);
}

/// 《文面:11171310》
#[test]
fn menacing_excavation_summons_three_artifacts_in_order() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[EXCAVATION], 7));
    play(&mut g, &db, EXCAVATION);

    assert_eq!(
        board_ids(&g, Seat::First),
        [RADIANT_ARTIFACT, ANCIENT_ARTIFACT, MYSTIC_ARTIFACT]
    );
}

/// 《文面:11172110》
#[test]
fn iceberg_puppeteer_wards_only_allied_puppets_on_evolve() {
    let db = card_db();
    let mut g = setup(&db, &Setup::evolvable(&[PUPPETEER], 4));
    add_follower(&mut g, Seat::First, 950, CAT, 1, 1);
    play(&mut g, &db, PUPPETEER);
    assert_eq!(
        board_ids(&g, Seat::First),
        [CAT, PUPPETEER, IMPROVED_PUPPET]
    );
    assert_eq!(hand_ids(&g, Seat::First), [IMPROVED_PUPPET]);
    assert!(
        g.player(Seat::First).board[1]
            .keywords
            .contains(Keywords::AURA)
    );

    step(&mut g, &db, Action::Evolve { unit: 1 });
    let ward: Vec<bool> = g
        .player(Seat::First)
        .board
        .iter()
        .map(|u| u.keywords.contains(Keywords::WARD))
        .collect();
    assert_eq!(ward, [false, false, true]);
}

/// 《文面:11172310》
#[test]
fn puppet_production_adds_three_puppets() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[PUPPET_PRODUCTION], 2));
    play(&mut g, &db, PUPPET_PRODUCTION);

    assert_eq!(hand_ids(&g, Seat::First), [PUPPET; 3]);
}
