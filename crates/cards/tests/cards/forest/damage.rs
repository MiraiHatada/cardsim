//! ダメージと破壊。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10012110》
// 【コンボ】はプレイしたカード自身も数える。
// 同じターンに3枚目としてプレイした(card:10012110) の【コンボ_3】は働く《カードQ&A:10012110》。
#[test]
fn adventure_elf_may_damages_at_combo_three() {
    let db = card_db();

    // 【コンボ_3】に届かなければ選ばず、ダメージも与えない。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, ADVENTURE_ELF_MAY);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.phase, Phase::Main(Seat::First));
        assert_eq!(game.player(Seat::Second).board[0].life, 5);
    }

    // 【コンボ_3】を満たすと相手のフォロワーを選んで3ダメージ。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 2;
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, ADVENTURE_ELF_MAY);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        assert_eq!(game.player(Seat::Second).board[0].life, 2);
    }
}

// 《文面:10512310》
#[test]
fn quiet_cheer_raises_damage_at_combo_three() {
    let db = card_db();

    // 【コンボ_3】に届かなければ1ダメージ。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, QUIET_CHEER);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p2 = game.player(Seat::Second);
        assert_eq!(p2.board[0].life, 4);
        assert_eq!(p2.board[1].life, 4);
        assert_eq!(p2.life, 19);
    }

    // 【コンボ_3】を満たすと2ダメージ。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 2;
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, QUIET_CHEER);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p2 = game.player(Seat::Second);
        assert_eq!(p2.board[0].life, 3);
        assert_eq!(p2.board[1].life, 3);
        assert_eq!(p2.life, 18);
    }
}

// 《文面:10712120》
#[test]
fn archer_commander_damages_and_raises_combo() {
    let db = card_db();
    let mut game = setup_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 1;

    add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
    add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 5, 5);

    give_hand(&mut game, Seat::First, ARCHER_COMMANDER);

    // 【ファンファーレ】を解決する。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board[0].life, 1); // 5 - 4 = 1
    // プレイで+1、能力で+1なので `combo` は2。
    assert_eq!(game.player(Seat::First).combo, 2);

    // 【進化時】の能力。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();

    assert_eq!(game.player(Seat::Second).board[1].life, 1);
    // 【進化時】の能力でさらに `combo` が1増える。
    assert_eq!(game.player(Seat::First).combo, 3);
}

// 《文面:10914110》
#[test]
fn magachiyo_hits_one_or_all_by_combo() {
    let db = card_db();

    // 【コンボ_3】に届かなければ相手のフォロワーを1枚選んで4ダメージ。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, MAGACHIYO);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 1);
        assert_eq!(game.player(Seat::Second).board[1].life, 5);
    }

    // 【コンボ_3】を満たすと選ばずに相手のフォロワーすべてへ4ダメージ。
    {
        let mut game = setup_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.combo = 2;
        p1.turns_taken = 7;
        p1.sep = 1;

        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, MAGACHIYO);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.phase, Phase::Main(Seat::First));
        assert_eq!(game.player(Seat::Second).board[0].life, 1);
        assert_eq!(game.player(Seat::Second).board[1].life, 1);

        // 超進化すると【疾走】を持つ。
        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        assert!(
            game.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::STORM)
        );
    }
}

// 《文面:10611310》
#[test]
fn celestial_spear_bestowal_damages_and_summons_fairies() {
    let db = card_db();
    let mut game = setup_game(&db);
    add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 4);
    add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 1, 5);

    give_hand(&mut game, Seat::First, CELESTIAL_SPEAR_BESTOWAL);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.board.len(), 1);
    assert_eq!(p2.board[0].life, 1);

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.board[0].card, CardId::new(VERDANT_FAIRY));
    assert_eq!(p1.board[1].card, CardId::new(VERDANT_FAIRY));
}

/// 《文面:10111150》
///
/// 【コンボ_3】では、生きている相手フォロワーから重複なしで3枚を選び、それぞれに3ダメージ。
/// 同じフォロワーに6・9ダメージは入らない [rule:random.distinct]。
#[test]
fn elder_weedman_damages_distinct_followers_by_combo() {
    let db = card_db();
    fn lives(g: &Game) -> Vec<i32> {
        let mut lives: Vec<i32> = g
            .player(Seat::Second)
            .board
            .iter()
            .map(|u| u.life)
            .collect();
        lives.sort_unstable();
        lives
    }

    // 【コンボ_3】に届かないときは1枚に3ダメージ。プレイしたカード自身はコンボに数える。
    let mut g = setup_hand(&db, &[ELDER_WEEDMAN], 4);
    for i in 0..3 {
        add_follower(&mut g, Seat::Second, 700 + i, QUICKBLADER, 1, 20);
    }
    common::player_mut(&mut g, Seat::First).combo = 1;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        lives(&g),
        vec![17, 20, 20],
        "combo 2 with the played card: one follower takes 3"
    );

    // 【コンボ_3】で1枚しかいなければ、その1枚に1回だけ3ダメージ（9ダメージにはならない）。
    let mut g = setup_hand(&db, &[ELDER_WEEDMAN], 4);
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 1, 20);
    common::player_mut(&mut g, Seat::First).combo = 2;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(lives(&g), vec![17], "one follower takes 3 once");

    // 2枚しかいなければ、それぞれに3ダメージ（1枚に6ダメージは入らない）。
    let mut g = setup_hand(&db, &[ELDER_WEEDMAN], 4);
    for i in 0..2 {
        add_follower(&mut g, Seat::Second, 700 + i, QUICKBLADER, 1, 20);
    }
    common::player_mut(&mut g, Seat::First).combo = 2;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(lives(&g), vec![17, 17], "two followers take 3 each");

    // 3枚以上いるときは、重複なしで3枚に3ダメージ。
    let mut g = setup_hand(&db, &[ELDER_WEEDMAN], 4);
    for i in 0..4 {
        add_follower(&mut g, Seat::Second, 700 + i, QUICKBLADER, 1, 20);
    }
    common::player_mut(&mut g, Seat::First).combo = 2;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        lives(&g),
        vec![17, 17, 17, 20],
        "three distinct followers take 3 each"
    );
}

/// 《文面:10211120》
///
/// 【コンボ_3】なら選ばずにすべてへ4ダメージ。
#[test]
fn wooden_hammer_dwarf_hits_one_or_all_by_combo() {
    let db = card_db();
    let total = |g: &Game| -> i32 { g.player(Seat::Second).board.iter().map(|u| u.life).sum() };

    let mut g = setup_hand(&db, &[WOODEN_HAMMER_DWARF], 5);
    for i in 0..3 {
        add_follower(&mut g, Seat::Second, 700 + i, QUICKBLADER, 1, 6);
    }
    common::player_mut(&mut g, Seat::First).combo = 2;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.phase, Phase::Main(Seat::First));
    assert_eq!(total(&g), 6, "three times 4 damage");

    let mut g = setup_hand(&db, &[WOODEN_HAMMER_DWARF], 5);
    for i in 0..3 {
        add_follower(&mut g, Seat::Second, 700 + i, QUICKBLADER, 1, 6);
    }
    common::player_mut(&mut g, Seat::First).combo = 1;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    let me = g.player(Seat::Second);
    assert_eq!(
        me.board[1].life, 2,
        "only the chosen follower takes 4 damage"
    );
    assert_eq!(me.board[0].life, 6, "the others are unchanged");
}

/// 《文面:10212310》
///
/// 合計2ダメージと4ダメージ。
#[test]
fn ambush_from_the_trees_once_or_twice_by_combo() {
    let db = card_db();
    let total = |g: &Game| -> i32 { g.player(Seat::Second).board.iter().map(|u| u.life).sum() };

    let mut g = setup_hand(&db, &[AMBUSH_FROM_THE_TREES], 1);
    for i in 0..3 {
        add_follower(&mut g, Seat::Second, 700 + i, QUICKBLADER, 1, 6);
    }
    common::player_mut(&mut g, Seat::First).combo = 2;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(total(&g), 14, "twice 2 damage");

    let mut g = setup_hand(&db, &[AMBUSH_FROM_THE_TREES], 1);
    for i in 0..3 {
        add_follower(&mut g, Seat::Second, 700 + i, QUICKBLADER, 1, 6);
    }
    common::player_mut(&mut g, Seat::First).combo = 1;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(total(&g), 16, "only once");
}

/// 《文面:10311310》
///
/// 4ダメージと、【コンボ_3】でのドロー。
#[test]
fn wild_onslaught_damages_and_draws_at_combo_three() {
    let db = card_db();
    let mut g = setup_hand(&db, &[WILD_ONSLAUGHT], 2);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 1, 6);
    common::player_mut(&mut g, Seat::First).combo = 2;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 2, "4 damage");
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![QUICKBLADER],
        "one card is drawn at combo 3"
    );
}

/// 《文面:90014320》
///
/// 場に(card:10314120) があるときだけ20ダメージ。
#[test]
fn death_strike_deals_twenty_with_ezdea_on_the_board() {
    let db = card_db();
    let mut g = setup_hand(&db, &[DEATH_STRIKE], 6);
    common::player_mut(&mut g, Seat::Second).life = 30;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::Second).life,
        24,
        "6 because Ezdea is not on the board"
    );

    let mut g = setup_hand(&db, &[DEATH_STRIKE], 6);
    common::player_mut(&mut g, Seat::Second).life = 30;
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, EZDEA, 6, 6)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::Second).life, 10, "20 damage instead of 6");
}

// 《文面:10511310》
#[test]
fn flight_of_insect_flower_deals_damage_by_life() {
    let db = card_db();

    // 割りふり。古いフォロワーから体力の分だけ与え、余りは最後のフォロワーに与える。
    {
        let mut game = setup_game(&db);
        // 相手3体。体力は1・1・3。
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 1);
        add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 1, 1);
        add_follower(&mut game, Seat::Second, 203, QUICKBLADER, 1, 3);

        give_hand(&mut game, Seat::First, FLIGHT_OF_INSECT_FLOWER);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let opp = game.player(Seat::Second);
        // 201（体力1）と202（体力1）は破壊され、203（体力3）は残り1ダメージで体力2。
        assert_eq!(opp.board.len(), 1);
        assert_eq!(opp.board[0].id.0, test_id(203).0);
        assert_eq!(opp.board[0].life, 2);

        // (card:90011110) 1枚が手札に加わる。
        let me = game.player(Seat::First);
        assert_eq!(me.hand.len(), 1);
        assert_eq!(me.hand[0].card(), CardId::new(FAIRY));
    }

    // 余りのダメージは最後のフォロワーに入り、リーダーには飛ばない。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 1);
        add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 1, 1);

        give_hand(&mut game, Seat::First, FLIGHT_OF_INSECT_FLOWER);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let opp = game.player(Seat::Second);
        assert!(opp.board.is_empty());
        assert_eq!(opp.life, 20);
    }
}

// 《文面:10943310》
#[test]
fn ungia_raises_damage_after_a_leader_attack() {
    let db = card_db();

    // 直前の自分のターンにリーダーを攻撃していなければ3ダメージを割りふる。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 2);
        add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 1, 2);

        give_hand(&mut game, Seat::First, UNGIA);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let opp = game.player(Seat::Second);
        // 201に2ダメージ（破壊）、202に1ダメージ（残り1）。
        assert_eq!(opp.board.len(), 1);
        assert_eq!(opp.board[0].life, 1);
    }

    // 直前の自分のターンにリーダーを攻撃していれば6ダメージを割りふる。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First)
            .tally
            .attacked_leader_last_turn = true;

        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 2);
        add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 1, 2);
        add_follower(&mut game, Seat::Second, 203, QUICKBLADER, 1, 3);

        give_hand(&mut game, Seat::First, UNGIA);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let opp = game.player(Seat::Second);
        // 6ダメージの割りふり。201（体力2）と202（体力2）は破壊され、203（体力3）は残り1。
        assert_eq!(opp.board.len(), 1);
        assert_eq!(opp.board[0].id.0, test_id(203).0);
        assert_eq!(opp.board[0].life, 1);
    }
}

// 《文面:11114120》
#[test]
fn queen_piercy_draws_recovers_and_strikes_on_other_plays() {
    let db = card_db();
    let mut g = setup_hand(&db, &[11114120], 6);
    add_follower(&mut g, Seat::Second, 801, QUICKBLADER, 1, 9);
    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    assert_eq!((me.hand.len(), me.pp), (2, 3));
    assert_eq!(stats(&g, Seat::Second), [(1, 9)], "not for itself");

    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(stats(&g, Seat::Second), [(1, 7)]);
}
