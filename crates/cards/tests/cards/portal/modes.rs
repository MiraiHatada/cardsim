//! 【モード】と選択肢。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10472120)。
#[test]
fn ilsa_modes() {
    let db = card_db();

    // モード1: ランダム1体に4ダメージを3回
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 15);
        give_hand(&mut game, ILSA);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();

        let p2 = game.player(Seat::Second);
        assert_eq!(p2.board[0].life, 3); // 15 - 12
    }

    // モード2: 相手プレイヤーに4ダメージ
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        give_hand(&mut game, ILSA);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();

        let p2 = game.player(Seat::Second);
        assert_eq!(p2.life, 16); // 20 - 4
    }
}

// (card:10771310)。
#[test]
fn street_run_modes_and_condition() {
    let db = card_db();

    // 3種類以上なら両方手札に加わる（選択なし）。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::player_mut(&mut game, Seat::First)
            .tally
            .artifacts_entered = vec![
            CardId::new(ANALYZE_ARTIFACT),
            CardId::new(ANCIENT_ARTIFACT),
            CardId::new(MYSTIC_ARTIFACT),
        ];
        give_hand(&mut game, STREET_RUN);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Main(Seat::First));
        let p1 = game.player(Seat::First);
        assert_eq!(p1.hand.len(), 2);
    }

    // 3種類未満なら1つ選んで加える
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        common::player_mut(&mut game, Seat::First)
            .tally
            .artifacts_entered = vec![];
        give_hand(&mut game, STREET_RUN);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.hand.len(), 1);
        assert_eq!(p1.hand[0].card(), CardId::new(ANALYZE_ARTIFACT));
    }
}

// (card:10971310)。
#[test]
fn dimensional_selection_modes() {
    let db = card_db();

    // モード1: 相手のフォロワー全体に5ダメージ
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 6);
        give_hand(&mut game, DIMENSIONAL_SELECTION);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 1);
    }

    // モード2: (card:90071150) を2体場に出す。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        give_hand(&mut game, DIMENSIONAL_SELECTION);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 2);
        assert_eq!(p1.board[0].card, CardId::new(MYSTIC_ARTIFACT));
        assert_eq!(p1.board[1].card, CardId::new(MYSTIC_ARTIFACT));
    }
}

/// 《文面:10173120》
///
/// ドローと回復の両方のモード。
#[test]
fn sylvia_modes_draw_or_heal() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[SYLVIA], 6));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert_eq!(
        g.player(Seat::First).hand.len(),
        2,
        "two cards from the deck"
    );
    assert_eq!(g.player(Seat::First).life, 20, "no heal");

    let mut g = setup(&db, &Setup::evolvable(&[SYLVIA], 6));
    common::player_mut(&mut g, Seat::First).life = 14;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert_eq!(g.player(Seat::First).life, 18, "heals 4");
    assert_eq!(g.player(Seat::First).hand.len(), 0, "no draw");
}

/// 《文面:10574110》
///
/// 3種類が1回ずつ働き、その次のターン開始時からは何も働かない [rule:random.unused-option]。
#[test]
fn slow_works_a_different_option_each_turn_then_stops() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[SLOW, common::QUICKBLADER], common::QUICKBLADER, 42),
    );
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.life = 15;
    }
    play(&mut g, &db, SLOW);

    let mut fired = Vec::new();
    for _ in 0..3 {
        // 「ターン終了まで」のコスト変更は前のターンの終了で切れているので、比較のために0に戻す。
        {
            let state = common::player_mut(&mut g, Seat::First).hand[0].state_mut();
            state.cost = cardsim_core::Timed::settled(state.cost.permanent());
        }
        let before = slow_option_signature(&g);
        end_turn(&mut g, &db); // 相手のターン
        end_turn(&mut g, &db); // 自分のターン開始（選択肢が1つ働く）
        let after = slow_option_signature(&g);
        let option = if after.2 != 0 {
            0 // 手札のコスト-1
        } else if after.1 > before.1 {
            1 // 自分の場のフォロワーすべて+2/+2
        } else if after.0 > before.0 {
            2 // 自分のリーダーを3回復
        } else {
            panic!("no option worked: {before:?} -> {after:?}");
        };
        assert!(
            !fired.contains(&option),
            "the same option does not work twice: {option}"
        );
        fired.push(option);
    }
    fired.sort_unstable();
    assert_eq!(fired, vec![0, 1, 2], "each of the three options works once");

    // 3種類が働き終わった後は何も働かない。
    {
        let state = common::player_mut(&mut g, Seat::First).hand[0].state_mut();
        state.cost = cardsim_core::Timed::settled(state.cost.permanent());
    }
    let before = slow_option_signature(&g);
    end_turn(&mut g, &db);
    end_turn(&mut g, &db);
    assert_eq!(
        slow_option_signature(&g),
        before,
        "nothing works after all three"
    );
}

/// (card:10574110) の働いた選択肢は、詳細のグレーアウトで相手にも見える [rule:visible.random-option]。
#[test]
fn slow_reveals_the_worked_option_to_the_opponent() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[SLOW, common::QUICKBLADER], common::QUICKBLADER, 42),
    );
    play(&mut g, &db, SLOW);
    let start = g.trace().expect("the test game is sealed").len();
    end_turn(&mut g, &db); // 相手のターン
    end_turn(&mut g, &db); // 自分のターン開始（選択肢が1つ働く）
    common::assert_options_revealed_to_both(&g, start);
}
