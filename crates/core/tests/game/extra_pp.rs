//! エクストラPP [rule:extra-pp.rights] ほか。

use crate::common::*;
use cardsim_core::{Action, Phase, Seat};

// 後攻のエクストラPP：PP1の後攻は自分の1ターン目にコスト2のカードをプレイできる。
// プレイすると extra_pp は偽、pp == 0。先攻は extra_pp を決して持たない。
#[test]
fn second_player_extra_pp() {
    let db = db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);

    assert!(!game.player(Seat::First).extra_pp);
    player_mut(&mut game, Seat::First)
        .hand
        .push(make_hand_card(1001, 2));
    let p1_card_idx = game.player(Seat::First).hand.len() - 1;
    assert!(
        !game
            .legal_actions(&db)
            .contains(&Action::Play { hand: p1_card_idx })
    );

    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::Second));
    assert_eq!(game.player(Seat::Second).turns_taken, 1);
    assert_eq!(game.player(Seat::Second).pp, 1);
    assert!(game.player(Seat::Second).extra_pp);

    player_mut(&mut game, Seat::Second)
        .hand
        .push(make_hand_card(1002, 2));
    let p2_card_idx = game.player(Seat::Second).hand.len() - 1;

    // エクストラPPのスイッチを入れるまでプレイできない。
    assert!(
        !game
            .legal_actions(&db)
            .contains(&Action::Play { hand: p2_card_idx })
    );
    game.step(&db, Action::ArmExtraPp).unwrap();
    assert!(
        game.legal_actions(&db)
            .contains(&Action::Play { hand: p2_card_idx })
    );
    game.step(&db, Action::Play { hand: p2_card_idx }).unwrap();

    let p2 = game.player(Seat::Second);
    assert!(!p2.extra_pp);
    assert_eq!(p2.pp, 0);

    assert!(!game.player(Seat::First).extra_pp);
}

// エクストラPPは要るときだけ使う。PP3とエクストラを持つ後攻がコスト2をプレイすると、エクストラはまだ真でpp 1。
// もう1枚コスト2をプレイすると、エクストラは偽でpp 0。
#[test]
fn extra_pp_consumed_only_when_needed() {
    let db = db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    game.step(&db, Action::EndTurn).unwrap(); // 後攻の1ターン目

    let p2 = player_mut(&mut game, Seat::Second);
    p2.pp = 3;
    p2.max_pp = 3;
    p2.extra_pp = true;
    p2.hand.clear();
    p2.hand.push(make_hand_card(1001, 2)); // コスト2
    p2.hand.push(make_hand_card(1002, 2)); // コスト2

    game.step(&db, Action::ArmExtraPp).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(game.player(Seat::Second).extra_pp);
    assert_eq!(game.player(Seat::Second).pp, 1);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(!game.player(Seat::Second).extra_pp);
    assert_eq!(game.player(Seat::Second).pp, 0);
}

// エクストラPPの補充：後攻の自分の6ターン目に、前に使っていても extra_pp はまた真になる。
// 5ターン目まで使わなくても6ターン目の権利は1つだけで、6ターン目に使えばコスト11まで払える（PPの最大値10の場面。pp 10とエクストラでコスト11を払えるので、カード10がプレイできる）。
#[test]
fn extra_pp_refresh_and_reach_eleven_pp() {
    let db = db();

    // 1. 前に使っていても6ターン目に extra_pp はまた真になる
    {
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        game.step(&db, Action::EndTurn).unwrap(); // 後攻の1ターン目
        player_mut(&mut game, Seat::Second).extra_pp = false;

        for _ in 1..6 {
            game.step(&db, Action::EndTurn).unwrap(); // 先攻
            game.step(&db, Action::EndTurn).unwrap(); // 後攻
        }
        assert_eq!(game.player(Seat::Second).turns_taken, 6);
        assert!(game.player(Seat::Second).extra_pp);
    }

    // 2. 5ターン目まで使わなくても6ターン目の権利は1つで、PPの最大値10でコスト11を払える
    {
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        game.step(&db, Action::EndTurn).unwrap(); // 後攻の1ターン目

        for _ in 1..6 {
            game.step(&db, Action::EndTurn).unwrap(); // 先攻
            game.step(&db, Action::EndTurn).unwrap(); // 後攻
        }
        assert_eq!(game.player(Seat::Second).turns_taken, 6);
        assert!(game.player(Seat::Second).extra_pp);

        let p2 = player_mut(&mut game, Seat::Second);
        p2.max_pp = 10;
        p2.pp = 10;
        p2.hand.push(make_hand_card(1010, 10)); // カード10はコスト11
        let hand_idx = p2.hand.len() - 1;

        game.step(&db, Action::ArmExtraPp).unwrap();
        assert!(
            game.legal_actions(&db)
                .contains(&Action::Play { hand: hand_idx })
        );
        game.step(&db, Action::Play { hand: hand_idx }).unwrap();

        assert!(!game.player(Seat::Second).extra_pp);
        assert_eq!(game.player(Seat::Second).pp, 0);
    }
}
