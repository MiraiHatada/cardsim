//! 【モード】の選択と効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, CardId, Keywords, Phase, Pick, Seat};

// スペル自身が解決後に墓場へ送られるので、+4に加えて墓場が1増える [rule:graveyard.direct-add]。
#[test]
fn departure_exit_applies_the_two_chosen_modes() {
    let db = common::card_db();

    let mut g = setup(&db, &[DEPARTURE_EXIT], 3);
    common::player_mut(&mut g, Seat::First).cemetery = 0;
    assert_eq!(g.player(Seat::First).cemetery, 0);

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    // 相手リーダーへの1ダメージと自分の墓場への+4を選ぶ。
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(3))).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(g.player(Seat::Second).life, 19);
    // 効果の+4とスペル自身の1枚で合計5枚。
    assert_eq!(me.cemetery, 5);
}

/// 《文面:10254110》
/// どちらのモードも働く。
#[test]
fn ginsetsu_modes_foxes_or_destruction() {
    let db = common::card_db();

    let mut g = setup(&db, &[10254110], 9);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 5);
    assert!(
        me.board[1..]
            .iter()
            .all(|u| u.card == CardId::new(HITOTSUO))
    );

    let mut g = setup(&db, &[10254110], 9);
    common::player_mut(&mut g, Seat::First).life = 10;
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 1), unit(701, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "four random picks with only two followers"
    );
    assert_eq!(g.player(Seat::First).life, 14, "the leader is healed for 4");
}

/// 《文面:10351110》
/// 2つのモードをそれぞれ選び、進化時に【ファンファーレ】を繰り返すことを確かめる。
#[test]
fn affirmer_modes_on_fanfare_and_evolve() {
    let db = common::card_db();

    let mut g = setup(&db, &[10351110], 3);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 3)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 2);
    assert_eq!(g.player(Seat::First).board[0].atk, 1, "not mode 2");

    let mut g = setup(&db, &[10351110], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert_eq!(g.player(Seat::First).board[0].atk, 3, "+2/+2");
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert_eq!(
        g.player(Seat::First).board[0].atk,
        7,
        "the evolution bonus and the mode bonus"
    );
}

/// 《文面:10352110》
/// 2つのモードをそれぞれ選び、進化時にもう一度モードを選ぶことを確かめる。
#[test]
fn priest_modes_on_fanfare_and_evolve() {
    let db = common::card_db();

    let mut g = setup(&db, &[10352110], 4);
    common::player_mut(&mut g, Seat::First).life = 10;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert_eq!(g.player(Seat::First).life, 12);

    let mut g = setup(&db, &[10352110], 4);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 2);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        g.phase,
        Phase::Choosing(Seat::First),
        "the evolution repeats the modes"
    );
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert!(g.player(Seat::Second).board.is_empty(), "3 more damage");
}

/// 《文面:10353110》
/// 3つのモードから1つを選ぶ。
#[test]
fn synergy_unifier_modes() {
    let db = common::card_db();

    let mut g = setup(&db, &[10353110], 5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2, "one copy is summoned");
    assert_eq!(me.board[1].card, CardId::new(10353110));
    assert!(
        me.board.iter().all(|u| u.keywords.contains(Keywords::RUSH)),
        "both gain rush"
    );

    let mut g = setup(&db, &[10353110], 5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert!(
        g.player(Seat::First)
            .board
            .iter()
            .all(|u| u.keywords.contains(Keywords::WARD)),
        "both gain ward"
    );

    let mut g = setup(&db, &[10353110], 5);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 10353110)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(2))).unwrap();
    let me = g.player(Seat::First);
    assert!(
        me.board.iter().all(|u| (u.atk, u.life) == (6, 6)),
        "all copies gain +2/+2: {:?}",
        me.board.iter().map(|u| (u.atk, u.life)).collect::<Vec<_>>()
    );
    // 超進化時も【モード】をもう一度選ぶ。
    g.step(&db, Action::SuperEvolve { unit: 1 }).unwrap();
    assert_eq!(g.phase, Phase::Choosing(Seat::First));
}

/// 《文面:10353310》
/// モードを2つ選ぶ。
#[test]
fn screams_and_hatred_picks_two_modes() {
    let db = common::card_db();
    let mut g = setup(&db, &[10353310], 3);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(3))).unwrap();
    assert_eq!(g.player(Seat::First).pp, 1, "pay 3 and recover 1");
    assert_eq!(g.player(Seat::Second).board[0].life, 1, "4 damage");
}

/// 《文面:10354120》
/// 選んだモードのトークンが手札に加わる。
#[test]
fn lulunai_modes_add_the_token_spells() {
    let db = common::card_db();

    let mut g = setup(&db, &[LULUNAI], 7);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert_eq!(
        g.player(Seat::First).hand[0].card(),
        CardId::new(SCREAM_SPREAD)
    );

    let mut g = setup(&db, &[LULUNAI], 7);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert_eq!(
        g.player(Seat::First).hand[0].card(),
        CardId::new(LOVE_FLIGHT)
    );
}

/// 《文面:10354110》
/// 《カードQ&A:10354110》2回使えば+2される。【モード】を2つ選んでも信仰値は+1だけ。
#[test]
fn sham_nakua_adds_a_mode_choice_through_faith() {
    use cardsim_core::{Action, Gained, Pick, Rewrite, Seat};
    let db = common::card_db();
    let sham = 10354110;
    let mode_spell = 10803310;
    let mut game = setup(&db, &[sham, mode_spell], 10);
    common::player_mut(&mut game, Seat::First)
        .leader_area
        .faiths
        .push(cardsim_core::Faith {
            source: cardsim_core::CardId::new(sham),
            value: 10,
            granted: Vec::new(),
        });
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let faith = &game.player(Seat::First).leader_area.faiths[0];
    assert_eq!(faith.value, 0);
    assert_eq!(
        faith.granted,
        vec![Gained::Rewrite(Rewrite::ModeCountPlus(1))]
    );
    // 1つを選ぶ【モード】が2つを選ぶようになる（(card:10803310)）。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert!(
        matches!(game.phase, Phase::Choosing(_)),
        "a second mode is chosen"
    );
}

/// 信仰値が10未満なら【ファンファーレ】で信仰値は減らず、選べる【モード】の数も増えない [rule:faith.spend] 《FAQ:5uu_go907apy》。
#[test]
fn sham_nakua_without_enough_faith_leaves_the_mode_count_unchanged() {
    use cardsim_core::{Action, Gained, Pick, Seat};
    let db = common::card_db();
    let sham = 10354110;
    let mut game = setup(&db, &[sham, 10803310], 10);
    common::player_mut(&mut game, Seat::First)
        .leader_area
        .faiths
        .push(cardsim_core::Faith {
            source: CardId::new(sham),
            value: 9,
            granted: Vec::new(),
        });
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let faith = &game.player(Seat::First).leader_area.faiths[0];
    assert_eq!(faith.value, 9);
    assert_eq!(faith.granted, Vec::<Gained>::new());
    // 【モード】を1つ選ぶとメインに戻る。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(matches!(game.phase, Phase::Choosing(_)));
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert!(matches!(game.phase, Phase::Main(_)));
}

/// 別の信仰があっても書き換えを受けるのは紐づく信仰だけ [rule:faith.linked]。
#[test]
fn sham_nakua_grants_only_its_linked_faith_alongside_another_faith() {
    use cardsim_core::{Action, Gained, Pick, Rewrite, Seat};
    const IDOMETA: u32 = 10624120;
    let db = common::card_db();
    let sham = 10354110;
    let mut game = setup(&db, &[sham, 10803310], 10);
    common::player_mut(&mut game, Seat::First)
        .leader_area
        .faiths = vec![
        cardsim_core::Faith {
            source: CardId::new(IDOMETA),
            value: 0,
            granted: vec![Gained::Text(CardId::new(IDOMETA), 2)],
        },
        cardsim_core::Faith {
            source: CardId::new(sham),
            value: 10,
            granted: Vec::new(),
        },
    ];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let faiths = &game.player(Seat::First).leader_area.faiths;
    assert_eq!(
        faiths[0].granted,
        vec![Gained::Text(CardId::new(IDOMETA), 2)]
    );
    assert_eq!(
        faiths[1].granted,
        vec![Gained::Rewrite(Rewrite::ModeCountPlus(1))]
    );
    assert_eq!(faiths[1].value, 0);
    // 【モード】は3択から2つ選ぶ。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(matches!(game.phase, Phase::Choosing(_)));
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert!(
        matches!(game.phase, Phase::Choosing(_)),
        "a second mode is chosen"
    );
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert!(matches!(game.phase, Phase::Main(_)));
}

#[test]
fn sham_nakua_takes_the_same_name_on_super_evolve() {
    use cardsim_core::{Action, Pick, Seat};
    let db = common::card_db();
    let mut game = setup(&db, &[], 10);
    let p = common::player_mut(&mut game, Seat::First);
    p.board = vec![board_card(&db, 10354110)];
    p.sep = 1;
    p.turns_taken = 10;
    common::player_mut(&mut game, Seat::Second).board = vec![unit(900, 10021110, 1, 2)];
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(game.player(Seat::Second).board.is_empty());
    assert_eq!(game.player(Seat::First).hand[0].card().raw(), 10021110);
}

/// 【ファンファーレ】を2回使うと選べる【モード】の数が2増える 《カードQ&A:10354110》 《FAQ:7fyzdg-1w》。
/// 【モード】を2つ以上選んでも信仰値は1しか増えない [rule:faith.increase]。
#[test]
fn sham_nakua_stacks_and_faith_gains_one_per_mode_play() {
    use cardsim_core::{Action, CardId, Gained, Rewrite, Seat};
    let db = common::card_db();
    let sham = 10354110;
    let mut game = setup(&db, &[sham, sham, 10803310], 10);
    common::player_mut(&mut game, Seat::First)
        .leader_area
        .faiths
        .push(cardsim_core::Faith {
            source: CardId::new(sham),
            value: 20,
            granted: Vec::new(),
        });
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let faith = &game.player(Seat::First).leader_area.faiths[0];
    assert_eq!(
        faith.granted,
        vec![
            Gained::Rewrite(Rewrite::ModeCountPlus(1)),
            Gained::Rewrite(Rewrite::ModeCountPlus(1)),
        ]
    );
    assert_eq!(faith.value, 0);
    // 1つを選ぶ3択が3つになるので、聞かずにすべてが働く。
    // （1）の相手、（2）で戻る(card:10021110) を置く。
    common::player_mut(&mut game, Seat::Second).board = vec![unit(901, 10021110, 1, 2)];
    common::player_mut(&mut game, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(10021110)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(matches!(game.phase, Phase::Main(_)), "no mode is asked");
    assert!(game.player(Seat::Second).board.is_empty(), "mode 1 dealt 3");
    let me = game.player(Seat::First);
    assert_eq!(
        me.board
            .iter()
            .map(|u| (u.card.raw(), u.atk))
            .collect::<Vec<_>>(),
        vec![(sham, 3), (sham, 3), (10021110, 2)],
        "mode 2 brought the follower back and mode 3 raised every attack by 1"
    );
    assert_eq!(me.leader_area.faiths[0].value, 1);
}

/// (card:10353310) のプレイで【モード】を2つ選んでも、信仰値は1しか増えない 《FAQ:gx0w6jdoyy》。
#[test]
fn sham_nakua_faith_rises_once_for_two_modes_of_one_play() {
    use cardsim_core::{Action, Pick, Seat};
    let db = common::card_db();
    let sham = 10354110;
    let mut game = setup(&db, &[10353310], 10);
    common::player_mut(&mut game, Seat::First)
        .leader_area
        .faiths
        .push(cardsim_core::Faith {
            source: CardId::new(sham),
            value: 0,
            granted: Vec::new(),
        });
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert!(matches!(game.phase, Phase::Main(_)));
    assert_eq!(game.player(Seat::First).leader_area.faiths[0].value, 1);
}
