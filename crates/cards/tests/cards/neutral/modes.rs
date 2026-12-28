//! 【モード】の選択の流れと、選んだ選択肢が「その能力が働く。」の文の位置で働くこと。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, CardId, CardKind, Evolution, Keywords, Pick, Seat};

/// 《文面:10804110》
#[test]
fn albion_bahamut_banishes_followers_amulets_or_crests() {
    let db = card_db();
    let setup = || {
        let mut game = common::init_game(&db);
        enemy_followers(&db, &mut game, &[3, 3]);
        common::player_mut(&mut game, Seat::Second)
            .board
            .push(common::make_unit(
                950,
                CROWN,
                CardKind::Amulet,
                0,
                0,
                Keywords::NONE,
                0,
            ));
        hold_crest(&mut game, Seat::Second, 960, UNKEI_CREST, Some(4));
        common::player_mut(&mut game, Seat::First).board = vec![common::make_unit(
            940,
            QUICKBLADER,
            CardKind::Follower,
            1,
            2,
            Keywords::NONE,
            0,
        )];
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 10;
        p1.max_pp = 10;
        hand(&mut game, Seat::First, 600, &[ALBION]);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game
    };

    let mut game = setup();
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 1, "only Albion");
    assert_eq!(game.player(Seat::Second).board.len(), 1, "the amulet stays");
    assert_eq!(game.player(Seat::Second).cemetery, 0);

    let mut game = setup();
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert_eq!(game.player(Seat::Second).board.len(), 2, "followers stay");
    assert!(
        game.player(Seat::Second)
            .board
            .iter()
            .all(|u| u.kind == CardKind::Follower)
    );

    let mut game = setup();
    game.step(&db, Action::Choose(Pick::Mode(2))).unwrap();
    assert!(game.player(Seat::Second).leader_area.crests.is_empty());
    assert_eq!(game.player(Seat::Second).board.len(), 3);
}

// 《文面:10403110》
// 【モード】の文の直後の効果は、選んだモードより後に働く [rule:mode.at-trigger-sentence]。
// モードでカードを引いた後に進化するので、引いたカードも進化を目撃する（`ReserveState::evolutions_seen` は手札にあるカードだけを数える）。
#[test]
fn gran_djeeta_evolves_after_the_mode_draw() {
    let db = card_db();
    let mut game = game_with_hand(&db, GRAN_DJEETA, 4);
    let deck = common::deck_cards(&mut game, 10021110, 40);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 10; // 奥義ゲージ10。
    p1.deck = deck.into();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(modes(&game, &db), vec![0, 1]);
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();

    let gran = &game.player(Seat::First).board[0];
    assert_eq!(gran.evolution, Evolution::Evolved);
    assert_eq!((gran.atk, gran.life), (5, 4));
    let hand = &game.player(Seat::First).hand;
    assert_eq!(hand.len(), 2, "mode (2) draws two followers");
    for card in hand {
        assert_eq!(card.card(), CardId::new(10021110));
        assert_eq!(
            card.state().evolutions_seen,
            1,
            "cards drawn before the evolution witnessed it"
        );
    }
}

/// 《文面:10803310》
#[test]
fn inherited_will_applies_the_chosen_option() {
    let db = card_db();
    let setup_game = || {
        let mut game = setup(&db, &[10803310], 5);
        common::player_mut(&mut game, Seat::Second).board =
            vec![unit(950, common::QUICKBLADER, 1, 5, Keywords::NONE)];
        let p = common::player_mut(&mut game, Seat::First);
        p.board = vec![unit(700, common::QUICKBLADER, 1, 1, Keywords::NONE)];
        p.tally.destroyed_followers = vec![CardId::new(common::QUICKBLADER)];
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game
    };
    let mut game = setup_game();
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 2);
    let mut game = setup_game();
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 2);
    let mut game = setup_game();
    game.step(&db, Action::Choose(Pick::Mode(2))).unwrap();
    assert_eq!(game.player(Seat::First).board[0].atk, 2);
}

/// 《FAQ:e-j5a01rk5c3》【リアニメイト】の確率の分母は、破壊されたフォロワーの枚数。
/// Aが4回とBが1回破壊されていれば、Aが出る確率は4/5。
#[test]
fn reanimate_weighs_each_destroyed_follower_once() {
    let db = card_db();
    let (a, b) = (10001110, 10202110);
    let mut a_count = 0;
    let games = 600;
    for seed in 0..games {
        let mut game = common::build_game(
            &db,
            [common::deck(10021110, 40), common::deck(10021110, 40)],
            seed,
        );
        let p = common::player_mut(&mut game, Seat::First);
        p.board.clear();
        p.tally.destroyed_followers = [a, a, a, a, b].map(CardId::new).to_vec();
        p.hand = vec![common::make_hand_card(950, 10803310)];
        p.pp = 2;
        p.max_pp = 2;
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
        if game.player(Seat::First).board[0].card.raw() == a {
            a_count += 1;
        }
    }
    let rate = f64::from(a_count) / games as f64;
    assert!((0.74..=0.86).contains(&rate), "rate {rate}");
}

/// 《文面:11103310》
#[test]
fn lazy_snack_summons_snowmen_or_grants_its_crest() {
    let db = card_db();
    let mut g = setup(&db, &[11103310, 11103310], 4);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(modes(&g, &db), [0, 1]);
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    let board: Vec<u32> = g
        .player(Seat::First)
        .board
        .iter()
        .map(|u| u.card.raw())
        .collect();
    assert_eq!(board, [90001120, 90001120]);
    assert!(g.player(Seat::First).leader_area.crests.is_empty());

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    let crests: Vec<_> = me
        .leader_area
        .crests
        .iter()
        .map(|c| (c.card.raw(), c.countdown))
        .collect();
    assert_eq!(crests, [(11103312, Some(4))]);
}

/// (card:10804110) の（3）は信仰を消滅させない 《カードQ&A:10804110》 《FAQ:fqou6s1-310s》。
#[test]
fn albion_bahamut_leaves_both_players_faiths() {
    let db = card_db();
    let mut game = common::init_game(&db);
    for (seat, source) in [(Seat::First, 10624120), (Seat::Second, 10354110)] {
        common::player_mut(&mut game, seat).leader_area.faiths = vec![cardsim_core::Faith {
            source: CardId::new(source),
            value: 3,
            granted: Vec::new(),
        }];
    }
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 10;
    p1.max_pp = 10;
    hand(&mut game, Seat::First, 600, &[ALBION]);
    hold_crest(&mut game, Seat::Second, 960, UNKEI_CREST, Some(4));
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(2))).unwrap();
    assert!(game.player(Seat::Second).leader_area.crests.is_empty());
    for seat in [Seat::First, Seat::Second] {
        let faiths = &game.player(seat).leader_area.faiths;
        assert_eq!((faiths.len(), faiths[0].value), (1, 3), "{seat:?}");
    }
}
