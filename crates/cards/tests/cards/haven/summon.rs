//! フォロワーを場に出す効果。

use super::*;
use crate::common;

/// 《文面:10264110》
///
/// コスト3以下の3種類だけが出る。
#[test]
fn aether_fanfare_summons_three_distinct_low_followers() {
    let db = common::card_db();
    let mut g = setup(&db, &[AETHER], 7);
    let mut deck = common::deck_cards(&mut g, QUICKBLADER, 1);
    deck.extend(common::deck_cards(&mut g, AFFIRMER, 1));
    deck.extend(common::deck_cards(&mut g, 10161140, 1)); // (card:10161140) 2コスト
    deck.extend(common::deck_cards(&mut g, WILBERT, 1)); // コスト6（対象外）
    common::player_mut(&mut g, Seat::First).deck = deck.into();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 4, "itself plus 3 distinct cards");
    let summoned: Vec<u32> = me
        .board
        .iter()
        .filter(|u| u.card != CardId::new(AETHER))
        .map(|u| u.card.raw())
        .collect();
    assert_eq!(summoned.len(), 3);
    for id in [QUICKBLADER, AFFIRMER, 10161140] {
        assert!(summoned.contains(&id), "{id} is summoned: {summoned:?}");
    }
    assert_eq!(me.deck.len(), 1, "the cost 6 follower is not summoned");
}

/// 《文面:11062110》
#[test]
fn earth_bane_tamer_adds_a_rabbit_and_recovers_pp_on_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &[11062110], 3);

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First)
            .hand
            .iter()
            .map(|h| h.card().raw())
            .collect::<Vec<u32>>(),
        vec![90061140],
        "the rabbit comes to the hand"
    );

    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).pp, 1, "1 PP recovered");
}

/// 《文面:11062120》
#[test]
fn winged_player_summons_a_falcon_and_buffs_the_others_on_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &[11062120], 4);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        g.player(Seat::First)
            .board
            .iter()
            .any(|u| u.card == CardId::new(HOLY_FALCON)),
        "the falcon is summoned"
    );

    g.step(&db, Action::Evolve { unit: 1 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        (me.board[0].atk, me.board[0].life),
        (2, 2),
        "the other follower gets +1/+1"
    );
    let falcon = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(HOLY_FALCON))
        .expect("the falcon stays");
    assert_eq!(
        (falcon.atk, falcon.life),
        (3, 3),
        "the falcon gets +1/+1 as well"
    );
}

/// 《文面:11062310》
#[test]
fn barren_breeding_summons_two_rabbits_or_four_with_enhance() {
    let db = common::card_db();

    let mut g = setup(&db, &[11062310], 5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2, "two rabbits");
    assert!(
        me.board
            .iter()
            .all(|u| u.card == CardId::new(90061140) && u.atk == 3 && u.life == 3),
        "each rabbit evolved"
    );

    let mut g = setup(&db, &[11062310], 8);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board.len(), 4, "four rabbits");
}

/// 《文面:11063110》
#[test]
fn earth_bane_corrector_banishes_and_fills_the_board_with_rabbits() {
    let db = common::card_db();
    let mut g = setup(&db, &[11063110], 8);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 9, 9)];

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let opp = g.player(Seat::Second);
    assert!(opp.board.is_empty(), "the chosen follower is banished");
    assert_eq!(opp.banished, vec![CardId::new(QUICKBLADER)]);
    let me = g.player(Seat::First);
    let rabbits = me
        .board
        .iter()
        .filter(|u| u.card == CardId::new(90061140))
        .count();
    assert_eq!(rabbits, 2, "two rabbits");
}

/// 《文面:11063110》
///
/// 【超進化時】は2枚引き、リーダーを2回復する。
#[test]
fn earth_bane_corrector_draws_and_heals_on_super_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, 11063110)];
    common::player_mut(&mut g, Seat::First).life = 15;
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 5]);
    let hand_before = g.player(Seat::First).hand.len();

    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), hand_before + 2, "two cards drawn");
    assert_eq!(me.life, 17, "2 healed");
}

// (card:11161110) は(card:90001130) を2枚出し、【疾走】を持つ。
#[test]
fn snowbound_sprinter_summons_two_snow_knights() {
    let db = common::card_db();
    let mut g = setup(&db, &[SNOWBOUND_SPRINTER], 8);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![SNOWBOUND_SPRINTER, SNOW_KNIGHT, SNOW_KNIGHT]
    );
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::STORM)
    );
}

/// 破壊されたアミュレットのうち、元のコストが2以下で【ラストワード】を持つものが1枚ずつ抽選の候補になる。
/// 2枚目の抽選では1枚目と同名のカードを除く 《FAQ:bka8hmi5weh9》。
/// 同じ種類が2枚あっても場に出るのは1枚ずつで、3種類あればどの2つの組も出る。
#[test]
fn kandima_picks_two_different_amulets_from_the_destroyed_ones() {
    let db = common::card_db();
    let kandima = 10664110;
    let church = 10161210;
    let pact = 10163210;
    let statue = 10062210;
    let run = |destroyed: &[u32], seed: u64| {
        let mut g = common::build_game(
            &db,
            [common::deck(QUICKBLADER, 40), common::deck(QUICKBLADER, 40)],
            seed,
        );
        let me = common::player_mut(&mut g, Seat::First);
        me.hand = vec![common::make_hand_card(900, kandima)];
        me.board.clear();
        me.pp = 4;
        me.max_pp = 4;
        me.tally.destroyed_amulets = destroyed.iter().map(|&c| CardId::new(c)).collect();
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let mut ids = board_ids(&g, Seat::First);
        ids.retain(|&c| c != kandima);
        ids.sort_unstable();
        ids
    };
    for seed in 0..10 {
        assert_eq!(run(&[church, church], seed), vec![church]);
        assert_eq!(run(&[church, church, pact], seed), vec![church, pact]);
    }
    let mut pairs: Vec<Vec<u32>> = (0..60)
        .map(|seed| run(&[church, church, pact, statue], seed))
        .collect();
    pairs.sort_unstable();
    pairs.dedup();
    assert_eq!(
        pairs,
        vec![vec![statue, church], vec![statue, pact], vec![church, pact],]
    );
}
