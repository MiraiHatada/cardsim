//! 【モード】のカード：選択の流れ、全モードを選ぶ条件。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_core::ReserveCard;

#[test]
fn gold_coin_draws_or_damages_by_mode() {
    let db = card_db();
    let mut game = common::init_game(&db);
    set_enemy_lives(&db, &mut game, &[2]);
    put_in_hand(&mut game, Seat::First, &[GOLD_COIN], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert!(game.player(Seat::Second).board.is_empty(), "2 damage");

    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[GOLD_COIN], 10);
    let deck = game.player(Seat::First).deck.len();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert_eq!(game.player(Seat::First).deck.len(), deck - 1, "drew");
}

// (card:10423110)：3つのうち1つを選ぶ。【エンハンス_8】では全部が働く。
#[test]
fn golden_knight_picks_one_mode_or_all_when_enhanced() {
    let db = card_db();

    // 6 PP：モードを1つ選ぶ。（1）の超進化を選ぶ。
    let mut game = hand_game(&db, &[GOLDEN_KNIGHT], 6);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    let modes: Vec<usize> = game
        .legal_actions(&db)
        .into_iter()
        .filter_map(|a| match a {
            Action::Choose(Pick::Mode(i)) => Some(i),
            _ => None,
        })
        .collect();
    assert_eq!(modes, vec![0, 1, 2]);
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    let knight = &game.player(Seat::First).board[0];
    assert_eq!(knight.evolution, Evolution::SuperEvolved);
    assert_eq!((knight.atk, knight.life), (9, 9));
    assert_eq!(game.player(Seat::First).sep, 2, "no SEP spent");

    // 8 PP：選ばずに全部が働く。
    let mut game = hand_game(&db, &[GOLDEN_KNIGHT], 8);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.life = 10;
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
        2,
        DRAGON_FOLLOWER,
        CardKind::Follower,
        2,
        4,
        Keywords::NONE,
        0,
    )];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::First));
    assert_eq!(
        game.player(Seat::First).board[0].evolution,
        Evolution::SuperEvolved
    );
    assert!(game.player(Seat::Second).board.is_empty());
    assert_eq!(game.player(Seat::First).life, 14);
}

// (card:10823310)：自分の場のカードが2枚以上なら両方のモードが働く。
#[test]
fn halved_days_runs_all_modes_with_two_board_cards() {
    let db = card_db();
    for (board, choosing) in [(1, true), (2, false)] {
        let mut game = hand_game(&db, &[HALVED_DAYS], 2);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.life = 10;
        p1.board = (0..board)
            .map(|i| {
                common::make_unit_with_tribes(
                    10 + i,
                    KNIGHT,
                    CardKind::Follower,
                    1,
                    1,
                    Keywords::NONE,
                    0,
                    cardsim_core::Tribes::OFFICER,
                )
            })
            .collect();
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            game.phase == Phase::Choosing(Seat::First),
            choosing,
            "board {board}"
        );
        if !choosing {
            assert_eq!(game.player(Seat::First).life, 12);
        }
    }
}

#[test]
fn shining_coin_draws_or_damages_by_mode() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[GOLD_COIN], 0);
    let before = game.player(Seat::First).deck.len();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert_eq!(game.player(Seat::First).deck.len(), before - 1, "drew");

    let mut game = common::init_game(&db);
    enemy_followers_of(&db, &mut game, FEROCIOUS_COMMANDER, 1);
    put_in_hand(&mut game, Seat::First, &[GOLD_COIN], 0);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    let e = &game.player(Seat::Second).board[0];
    assert_eq!(e.life, e.max_life - 2);
}

#[test]
fn usurpation_hideout_adds_loot_in_either_mode() {
    let db = card_db();

    // モード(1)：(card:90021310) と(card:90021340) を加え、アミュレットは破壊される。
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[USURPATION_HIDEOUT], 1);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 1);
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();

    assert!(game.player(Seat::First).board.is_empty());
    assert_eq!(
        game.player(Seat::First).tally.destroyed_amulets,
        vec![CardId::new(USURPATION_HIDEOUT)]
    );
    assert_eq!(game.player(Seat::First).cemetery, 1);
    let hand_ids: Vec<CardId> = game
        .player(Seat::First)
        .hand
        .iter()
        .map(ReserveCard::card)
        .collect();
    assert_eq!(
        hand_ids,
        vec![CardId::new(GOLDEN_SWORD), CardId::new(GOLDEN_NECKLACE)]
    );

    // モード(2)：(card:90021320) と(card:90021330) を加え、アミュレットは破壊される。
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[USURPATION_HIDEOUT], 1);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();

    assert!(game.player(Seat::First).board.is_empty());
    let hand_ids: Vec<CardId> = game
        .player(Seat::First)
        .hand
        .iter()
        .map(ReserveCard::card)
        .collect();
    assert_eq!(
        hand_ids,
        vec![CardId::new(GOLDEN_CUP), CardId::new(GOLDEN_SHOES)]
    );
}

/// 《文面:10423310》
#[test]
fn ritter_schneid_applies_the_chosen_option() {
    use cardsim_core::Keywords;
    let db = card_db();
    let royal = crate::common::QUICKBLADER;
    let setup = || {
        let mut game = hand_game(&db, &[10423310], 10);
        common::player_mut(&mut game, Seat::First).board =
            vec![follower(700, royal, 2, 2), follower(701, royal, 2, 2)];
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game
    };
    let mut game = setup();
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    let board = &game.player(Seat::First).board;
    assert!(board[0].keywords.contains(Keywords::DOUBLE_ATTACK));
    assert!(!board[1].keywords.contains(Keywords::DOUBLE_ATTACK));

    let mut game = setup();
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    for u in &game.player(Seat::First).board {
        assert_eq!((u.atk, u.life), (3, 3));
        assert!(u.keywords.contains(Keywords::BARRIER));
    }

    let mut game = setup();
    let pp = game.player(Seat::First).pp;
    common::player_mut(&mut game, Seat::First).ep = 0;
    game.step(&db, Action::Choose(Pick::Mode(2))).unwrap();
    assert_eq!(game.player(Seat::First).pp, pp + 2);
    assert_eq!(game.player(Seat::First).ep, 1);

    let mut game = setup();
    common::player_mut(&mut game, Seat::First).life = 10;
    game.step(&db, Action::Choose(Pick::Mode(3))).unwrap();
    assert_eq!(game.player(Seat::First).life, 16);
}
