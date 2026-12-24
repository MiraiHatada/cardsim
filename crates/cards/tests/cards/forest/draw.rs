//! デッキから引く効果と、手札をデッキに戻して引く効果。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_core::Class;

// 《文面:10513310》
#[test]
fn graceful_flower_draws_by_combo() {
    let db = card_db();

    // `combo` 0からプレイするとプレイ時点で1になるので1枚引く。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, GRACEFUL_FLOWER);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.player(Seat::First).hand.len(), 1);
    }

    // `combo` 2からプレイするとプレイ時点で3になるので3枚引く。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 2;
        give_hand(&mut game, Seat::First, GRACEFUL_FLOWER);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.player(Seat::First).hand.len(), 3);
    }
}

// 《文面:10713110》
#[test]
fn frozen_archer_draws_at_turn_end_at_combo_three() {
    let db = card_db();

    // 【ファンファーレ】で攻撃力ぶんの3ダメージ。
    // ターン終了時は【コンボ_3】に届かないので引かない。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, FROZEN_ARCHER);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        assert_eq!(game.player(Seat::Second).board[0].life, 2); // 5 - 3 = 2

        // ターン終了。このターンの `combo` は1なので引かない。
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::First).hand.len(), 0);
    }

    // ターン終了時に【コンボ_3】を満たすので1枚引く。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 2;
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, FROZEN_ARCHER);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        // この時点で `combo` は3。
        assert_eq!(game.player(Seat::First).combo, 3);
        assert_eq!(game.player(Seat::First).hand.len(), 0);

        game.step(&db, Action::EndTurn).unwrap();
        // ターン終了時に1枚引いた。
        assert_eq!(game.player(Seat::First).hand.len(), 1);
    }
}

// 《文面:10911110》
#[test]
fn sprouting_crew_draws_at_combo_three() {
    let db = card_db();

    // 【コンボ_3】に届かなければ引かない。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, SPROUTING_CREW);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.player(Seat::First).hand.len(), 0);
        assert!(
            game.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::RUSH)
        );
    }

    // 【コンボ_3】を満たすと1枚引く。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 2;
        give_hand(&mut game, Seat::First, SPROUTING_CREW);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.player(Seat::First).hand.len(), 1);
    }
}

// 《文面:10411310》
#[test]
fn houkiboshi_draws_only_with_an_evolved_follower() {
    let db = card_db();

    // 進化後のフォロワーがいなければ引かない。
    {
        let mut game = setup_game(&db);
        add_unit(
            &mut game,
            Seat::Second,
            201,
            QUICKBLADER,
            CardKind::Follower,
            1,
            5,
            Keywords::NONE,
            Evolution::None,
        );
        give_hand(&mut game, Seat::First, HOUKIBOSHI);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 1);
        assert_eq!(game.player(Seat::First).hand.len(), 0);
    }

    // 進化後のフォロワーがいれば1枚引く。
    {
        let mut game = setup_game(&db);
        add_unit(
            &mut game,
            Seat::First,
            101,
            QUICKBLADER,
            CardKind::Follower,
            3,
            3,
            Keywords::NONE,
            Evolution::Evolved,
        );
        add_unit(
            &mut game,
            Seat::Second,
            201,
            QUICKBLADER,
            CardKind::Follower,
            1,
            5,
            Keywords::NONE,
            Evolution::None,
        );
        give_hand(&mut game, Seat::First, HOUKIBOSHI);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 1);
        assert_eq!(game.player(Seat::First).hand.len(), 1);
    }
}

// 《文面:10511110》
#[test]
fn prudent_tanuki_draws_on_evolve() {
    let db = card_db();
    let mut game = setup_game(&db);
    add_unit(
        &mut game,
        Seat::First,
        101,
        PRUDENT_TANUKI,
        CardKind::Follower,
        1,
        3,
        Keywords::AMBUSH,
        Evolution::None,
    );
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).hand.len(), 1);
}

/// 《文面:10112310》
///
/// 手札に1枚加え、デッキから1枚引く。
#[test]
fn fragrant_yearning_adds_and_draws() {
    let db = card_db();
    let mut g = setup_hand(&db, &[FRAGRANT_YEARNING], 3);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![FOREST_MYSTERY, QUICKBLADER]);
}

// 手札をデッキに戻すカード。
#[test]
fn hand_cards_that_return_to_the_deck_are_drawn_back() {
    let db = card_db();

    // (card:10711120)。
    // 手札1枚をデッキに戻し、(card:90011110)2枚を手札に加える。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, ELF_TRAPPER);
        give_hand(&mut game, Seat::First, QUICKBLADER);
        let initial_deck = game.player(Seat::First).deck.len();

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

        let me = game.player(Seat::First);
        // (card:10021110) がデッキに戻り、(card:90011110)2枚が手札に加わる。
        assert_eq!(me.deck.len(), initial_deck + 1);
        assert_eq!(me.hand.len(), 2);
        assert_eq!(me.hand[0].card(), CardId::new(FAIRY));
        assert_eq!(me.hand[1].card(), CardId::new(FAIRY));
    }

    // (card:10711310)。手札2枚をデッキに戻して2枚引く。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, MIND_SHIFT);
        give_hand(&mut game, Seat::First, QUICKBLADER);
        give_hand(&mut game, Seat::First, FAIRY);
        let initial_deck = game.player(Seat::First).deck.len();

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Hand(1))).unwrap();

        let me = game.player(Seat::First);
        // 2枚戻して2枚引いたのでデッキの枚数は変わらない。
        assert_eq!(me.deck.len(), initial_deck);
        assert_eq!(me.hand.len(), 2);
    }

    // (card:10811130)。手札1枚をデッキに戻して1枚引く。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, MOERU);
        give_hand(&mut game, Seat::First, QUICKBLADER);
        let initial_deck = game.player(Seat::First).deck.len();

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

        let me = game.player(Seat::First);
        assert_eq!(me.deck.len(), initial_deck);
        assert_eq!(me.hand.len(), 1);
    }

    // (card:10021310) と(card:10621120)。
    // 手札1枚をデッキに戻し、ロイヤル・フォロワーを2枚引く。
    for &card in &[MAID_ETIQUETTE, LAZY_MAID] {
        let mut game = setup_game(&db);
        // デッキを2枚のロイヤル・フォロワーと1枚のスペル（または非フォロワー）にする。
        common::set_deck(
            &mut game,
            Seat::First,
            &[QUICKBLADER, MAID_ETIQUETTE, QUICKBLADER],
        );

        give_hand(&mut game, Seat::First, card);
        give_hand(&mut game, Seat::First, FAIRY);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

        let me = game.player(Seat::First);
        assert_eq!(me.hand.len(), 2);
        // 引いた2枚はどちらもロイヤル・フォロワー。
        for h in &me.hand {
            let def = db.get(h.card());
            assert_eq!(def.kind, CardKind::Follower);
            assert_eq!(def.class, Class::Sword);
        }
    }
}

// (card:10021310) で【疾走】を持つ(card:10022120) をデッキに戻して引き直すと、その【疾走】は残る《カードQ&A:10021310》。
#[test]
fn maid_etiquette_returns_a_storm_rusty_and_draws_it_back_with_storm() {
    let db = card_db();
    let rusty = 10022120;
    let mut game = setup_game(&db);
    common::set_deck(&mut game, Seat::First, &[]);
    give_hand(&mut game, Seat::First, MAID_ETIQUETTE);
    give_hand(&mut game, Seat::First, rusty);
    common::player_mut(&mut game, Seat::First).hand[1]
        .state_mut()
        .keywords = Keywords::STORM;

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

    let me = game.player(Seat::First);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(rusty));
    assert!(
        me.hand[0].state().keywords.contains(Keywords::STORM),
        "the storm stays on the returned and redrawn card"
    );
}

// 《文面:10711310》
// 《文面:10811130》
//
// 手札を選ぶスペルは指定の枚数を選べないとプレイできない。
// ファンファーレは選べる手札が無くても出せ、戻す部分は何もせず続きが働く [rule:hand-to-deck.choose] [rule:discard.fanfare-noop]。
#[test]
fn hand_to_deck_spells_need_the_chosen_cards_but_fanfares_do_not() {
    let db = card_db();

    // 手札が(card:10711310) ともう1枚だけなら、2枚を選べないのでプレイできない。
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, MIND_SHIFT);
    give_hand(&mut game, Seat::First, QUICKBLADER);
    assert!(
        !game.legal_actions(&db).contains(&Action::Play { hand: 0 }),
        "a spell that returns two hand cards is not playable with one other card"
    );

    // 手札が(card:10811130) 1枚だけでも出せて、1枚引く。
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, MOERU);
    let deck = game.player(Seat::First).deck.len();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.hand.len(), 1, "the fanfare draws one card");
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.deck.len(), deck - 1);
}

// 《文面:10612310》
#[test]
fn flower_dedication_draws_two_after_an_evolve() {
    let db = card_db();
    let mut game = setup_game(&db);

    give_hand(&mut game, Seat::First, FLOWER_DEDICATION);
    assert_eq!(cost_of(&game, &db, FLOWER_DEDICATION), 5);

    add_follower(&mut game, Seat::First, 101, QUICKBLADER, 1, 1);

    // 自分のフォロワーが進化する。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(cost_of(&game, &db, FLOWER_DEDICATION), 4);

    // プレイすると2枚引く。
    let deck_len = game.player(Seat::First).deck.len();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.deck.len(), deck_len - 2);
    assert_eq!(me.hand.len(), 2);
}

// 《文面:11014120》
#[test]
fn life_sowing_aberration_draws_and_puts_forest_followers_until_the_board_is_full() {
    let db = card_db();
    let mut game = setup_game(&db);
    for i in 0..3 {
        add_follower_with_tribes(
            &mut game,
            Seat::First,
            101 + i,
            FAIRY,
            1,
            1,
            cardsim_core::Tribes::PIXIE,
        );
    }
    common::set_deck(
        &mut game,
        Seat::First,
        &[LIFE_SOWING_ABERRATION, LIFE_SOWING_ABERRATION],
    );
    give_hand(&mut game, Seat::First, LIFE_SOWING_ABERRATION);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    // 1枚目に引いた(card:11014120) は場に出て、2枚目は場が埋まっているので手札に残る 《カードQ&A:11014120#1》。
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 5);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(LIFE_SOWING_ABERRATION));
    assert!(me.deck.is_empty());
}

#[test]
fn life_sowing_aberration_does_not_put_a_card_burned_from_the_full_hand() {
    let db = card_db();
    let mut game = setup_game(&db);
    add_follower(&mut game, Seat::First, 101, LIFE_SOWING_ABERRATION, 6, 6);
    for i in 0..9 {
        common::player_mut(&mut game, Seat::First)
            .hand
            .push(common::make_hand_card(300 + i, QUICKBLADER));
    }
    common::set_deck(
        &mut game,
        Seat::First,
        &[LIFE_SOWING_ABERRATION, LIFE_SOWING_ABERRATION],
    );

    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

    // 引いた2枚は手札の上限で燃えるので、「その中」に無く、場にも出ない 《カードQ&A:11014120#2》。
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.hand.len(), 9);
    assert_eq!(me.cemetery, 2);
    assert!(me.deck.is_empty());
}

#[test]
fn life_sowing_aberration_leaves_other_drawn_cards_in_hand() {
    let db = card_db();
    let mut game = setup_game(&db);
    // デッキにエルフのフォロワーとそうでないフォロワー。2回引くので、どちらの順でもエルフだけが場に出る。
    common::set_deck(
        &mut game,
        Seat::First,
        &[LIFE_SOWING_ABERRATION, QUICKBLADER],
    );
    give_hand(&mut game, Seat::First, LIFE_SOWING_ABERRATION);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert_eq!(me.board[1].card, CardId::new(LIFE_SOWING_ABERRATION));
    assert_eq!(
        me.board[1].evolution,
        Evolution::None,
        "it is put on the board, not played"
    );
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(QUICKBLADER));
}

// 《文面:11112310》
#[test]
fn passing_lessons_deals_four_and_draws_a_spell() {
    let db = card_db();
    let mut g = setup_hand(&db, &[11112310], 3);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER, 11113310, QUICKBLADER]);
    add_follower(&mut g, Seat::Second, 801, QUICKBLADER, 1, 5);
    step(&mut g, &db, Action::Play { hand: 0 });
    choose(&mut g, &db, cardsim_core::Pick::Enemy(0));
    assert_eq!(stats(&g, Seat::Second), [(1, 1)]);
    assert_eq!(hand_ids(&g, Seat::First), [11113310]);
}
