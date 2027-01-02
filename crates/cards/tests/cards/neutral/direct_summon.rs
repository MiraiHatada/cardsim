//! デッキで働く【直接召喚】と、バトル全体の記録を読むカード。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_core::{Action, CardKind, Keywords, Phase, Seat};

const SANDALPHON: u32 = 10404110;
const SANDALPHON_CREST: u32 = 10404112;
const LAPIS_CREST: u32 = 10163132;
const LAPIS: u32 = 10163130;
const ZERAEL: u32 = 10904110;
const AZVOLT: u32 = 10903210;
const QUIET_CHURCH: u32 = 10161210;
const FORESIGHT: u32 = 10031310;

/// 《文面:10404110》
/// 進化回数はプレイヤーごとのバトル通算で数える。手札の各カードの奥義ゲージとは別 [rule:ougi.battle-evolve-count]。
#[test]
fn sandalphon_direct_summons_at_six_evolutions_and_returns_to_hand_with_the_crest() {
    let db = card_db();
    for (evolves, summoned) in [(5, false), (6, true)] {
        let mut game = setup(&db, &[], 5);
        common::set_deck(&mut game, Seat::Second, &[SANDALPHON, 10021110, 10021110]);
        common::player_mut(&mut game, Seat::Second)
            .tally
            .battle_evolves = evolves;
        game.step(&db, Action::EndTurn).unwrap();
        let p = game.player(Seat::Second);
        assert_eq!(
            p.leader_area
                .crests
                .iter()
                .any(|c| c.card.raw() == SANDALPHON_CREST),
            summoned
        );
        // 手札に戻った1枚と、ターン開始時のドローの1枚。
        let in_hand = hand_ids(&game, Seat::Second)
            .iter()
            .filter(|&&c| c == SANDALPHON)
            .count();
        assert_eq!(in_hand > 0, summoned || in_hand > 0);
        if summoned {
            assert_eq!(in_hand, 1);
            assert!(p.board.is_empty());
            assert!(p.deck.iter().all(|c| c.card().raw() != SANDALPHON));
        }
    }
}

/// 自分のフォロワーの進化をバトル全体で数える [rule:ougi.battle-evolve-count]。
/// デッキ内のカードの奥義ゲージは0のままでも、進化が6回に達すると【直接召喚】される。
#[test]
fn sandalphon_direct_summons_after_six_real_evolutions_while_in_the_deck() {
    let db = card_db();
    let mut game = setup(&db, &[common::QUICKBLADER], 10);
    for i in 0..6u32 {
        // 前のターンに引いた場合も、進化の前にデッキに置き直す。
        let mut cards = vec![SANDALPHON];
        cards.extend([10021110; 10]);
        common::set_deck(&mut game, Seat::First, &cards);
        {
            let p = common::player_mut(&mut game, Seat::First);
            p.turns_taken = 10;
            p.pp = 10;
            p.max_pp = 10;
            p.ep = 1;
            p.sep = 1;
            p.board = vec![unit(700 + i, common::QUICKBLADER, 1, 1, Keywords::NONE)];
        }
        if i % 3 == 2 {
            game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        } else {
            game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        }
        let p = game.player(Seat::First);
        assert_eq!(p.tally.battle_evolves, (i + 1) as u16);
        assert_eq!(
            p.hand[0].state().evolutions_seen,
            (i + 1) as u8,
            "the hand card's gauge counts the evolutions"
        );
        let in_deck = p
            .deck
            .iter()
            .find(|c| c.card().raw() == SANDALPHON)
            .expect("Sandalphon is in the deck");
        assert_eq!(
            in_deck.state().evolutions_seen,
            0,
            "the deck card has its own hand gauge of zero"
        );
        if i < 5 {
            game.step(&db, Action::EndTurn).unwrap();
            game.step(&db, Action::EndTurn).unwrap();
        }
    }
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    let me = game.player(Seat::First);
    assert!(
        me.leader_area
            .crests
            .iter()
            .any(|c| c.card.raw() == SANDALPHON_CREST),
        "the direct summon happens after six real evolutions"
    );
    assert!(hand_ids(&game, Seat::First).contains(&SANDALPHON));
}

/// 進化回数はプレイヤーごとに数えるため、相手の進化は【直接召喚】の条件に含めない [rule:ougi.battle-evolve-count]。
#[test]
fn sandalphon_counts_only_its_owners_evolutions() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    let has_sandalphon_crest = |game: &Game, seat: Seat| {
        game.player(seat)
            .leader_area
            .crests
            .iter()
            .any(|c| c.card.raw() == SANDALPHON_CREST)
    };

    // 先攻の1回目の進化では後攻の進化回数は増えない。
    common::player_mut(&mut game, Seat::First).ep = 1;
    common::player_mut(&mut game, Seat::First).board =
        vec![unit(700, common::QUICKBLADER, 1, 1, Keywords::NONE)];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).tally.battle_evolves, 1);
    assert_eq!(game.player(Seat::Second).tally.battle_evolves, 0);

    // 後攻の1回目の進化では先攻の進化回数は増えない。
    game.step(&db, Action::EndTurn).unwrap();
    common::player_mut(&mut game, Seat::Second).ep = 1;
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(900, common::QUICKBLADER, 1, 1, Keywords::NONE)];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).tally.battle_evolves, 1);
    assert_eq!(game.player(Seat::Second).tally.battle_evolves, 1);

    // 先攻の2〜5回目の進化でも先攻の進化回数だけが増える。
    for i in 2..=5u16 {
        common::set_deck(&mut game, Seat::First, &[SANDALPHON, common::QUICKBLADER]);
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::First).tally.battle_evolves, i - 1);
        assert!(
            !has_sandalphon_crest(&game, Seat::First),
            "no direct summon at {} own evolutions",
            i - 1
        );
        common::player_mut(&mut game, Seat::First).ep = 1;
        common::player_mut(&mut game, Seat::First).board = vec![unit(
            700 + u32::from(i),
            common::QUICKBLADER,
            1,
            1,
            Keywords::NONE,
        )];
        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).tally.battle_evolves, i);
        assert_eq!(game.player(Seat::Second).tally.battle_evolves, 1);
        game.step(&db, Action::EndTurn).unwrap();
    }

    // 両者で6回進化しても先攻は5回なので、先攻のターン開始時に【直接召喚】されない。
    common::set_deck(&mut game, Seat::First, &[SANDALPHON, common::QUICKBLADER]);
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).tally.battle_evolves, 5);
    assert_eq!(game.player(Seat::Second).tally.battle_evolves, 1);
    assert!(
        !has_sandalphon_crest(&game, Seat::First),
        "an enemy evolution does not count toward the direct summon"
    );

    // 先攻が6回目の進化をした後、先攻の次のターン開始時に【直接召喚】される。
    common::player_mut(&mut game, Seat::First).ep = 1;
    common::player_mut(&mut game, Seat::First).board =
        vec![unit(800, common::QUICKBLADER, 1, 1, Keywords::NONE)];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).tally.battle_evolves, 6);
    assert_eq!(game.player(Seat::Second).tally.battle_evolves, 1);
    game.step(&db, Action::EndTurn).unwrap();
    common::player_mut(&mut game, Seat::First).hand.clear();
    common::set_deck(&mut game, Seat::First, &[SANDALPHON, common::QUICKBLADER]);
    game.step(&db, Action::EndTurn).unwrap();
    assert!(
        has_sandalphon_crest(&game, Seat::First),
        "the sixth own evolution direct-summons Sandalphon"
    );
    assert!(hand_ids(&game, Seat::First).contains(&SANDALPHON));
}

/// 《カードQ&A:10404110》コストが変わった個体でも、手札に戻ると新しいカードなのでコスト6。
#[test]
fn sandalphon_returns_as_a_new_card_without_its_deck_cost_change() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::set_deck(&mut game, Seat::Second, &[10021110, SANDALPHON, 10021110]);
    let p = common::player_mut(&mut game, Seat::Second);
    p.tally.battle_evolves = 6;
    for c in p.deck.iter_mut().filter(|c| c.card().raw() == SANDALPHON) {
        c.state_mut().deck_cost_add = -3;
    }
    game.step(&db, Action::EndTurn).unwrap();
    let def = db.get(CardId::new(SANDALPHON));
    let card = game
        .player(Seat::Second)
        .hand
        .iter()
        .find(|h| h.card().raw() == SANDALPHON)
        .expect("the card returned to the hand");
    assert_eq!(card.cost(def), 6);
}

/// 《FAQ:qomv5-cztf》場が埋まっていれば場に出ない。デッキに残る [rule:zones.board-overflow-direct-summon]。
#[test]
fn sandalphon_stays_in_the_deck_when_the_board_is_full() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::set_deck(&mut game, Seat::Second, &[10021110, 10021110, SANDALPHON]);
    let p = common::player_mut(&mut game, Seat::Second);
    p.tally.battle_evolves = 6;
    p.board = (0..5).map(|i| board_card(&db, 700 + i, 10021110)).collect();
    game.step(&db, Action::EndTurn).unwrap();
    let p = game.player(Seat::Second);
    assert!(p.leader_area.crests.is_empty());
    assert_eq!(p.board.len(), 5);
}

/// 場に空きがなければ【直接召喚】は働かず、カードはデッキに残る [rule:zones.board-overflow-direct-summon]。
#[test]
fn a_direct_summon_stays_in_the_deck_when_the_board_is_full() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::set_deck(&mut game, Seat::First, &[ZERAEL, 10021110]);
    let p = common::player_mut(&mut game, Seat::First);
    p.tally.played_original_costs = 0b1_1111_1110;
    p.board = (0..5).map(|i| board_card(&db, 700 + i, 10021110)).collect();
    game.step(&db, Action::EndTurn).unwrap();
    let me = game.player(Seat::First);
    assert!(
        me.board.iter().all(|u| u.card.raw() != ZERAEL),
        "the direct summon does not enter the full board"
    );
    assert_eq!(me.board.len(), 5);
    assert!(
        me.deck.iter().any(|c| c.card().raw() == ZERAEL),
        "the direct summon does not happen on a full board, so the card stays in the deck"
    );
}

/// (card:10163132) をカウントダウン1で持たせ、自分の場を `board` 枚にする。
/// デッキには直接召喚の条件を満たした(card:10404110) を入れておく。
fn lapis_crest_game(db: &CardDb, board: u32) -> Game {
    let mut game = setup(db, &[], 5);
    common::set_deck(&mut game, Seat::First, &[10021110, SANDALPHON, 10021110]);
    let p = common::player_mut(&mut game, Seat::First);
    p.tally.battle_evolves = 6;
    p.board = (0..board)
        .map(|i| board_card(db, 700 + i, common::QUICKBLADER))
        .collect();
    hold_crest(&mut game, Seat::First, 800, LAPIS_CREST, Some(1));
    // 2回ターンを終えると、先攻の次のターン開始になる。
    game.step(db, Action::EndTurn).unwrap();
    game.step(db, Action::EndTurn).unwrap();
    game
}

/// カウントダウンで割れた(card:10163132) の【ラストワード】は、【直接召喚】の後 [rule:turn-start.order]。
/// 場が4枚なら、5枠目に(card:10404110) が出て、(card:10163130) は6枠目であふれて消滅する。
#[test]
fn a_crest_last_word_cannot_summon_when_the_direct_summon_fills_the_board() {
    let db = card_db();
    let game = lapis_crest_game(&db, 4);
    let me = game.player(Seat::First);
    assert!(
        me.leader_area
            .crests
            .iter()
            .any(|c| c.card.raw() == SANDALPHON_CREST),
        "the direct summon gave the crest"
    );
    assert!(
        hand_ids(&game, Seat::First).contains(&SANDALPHON),
        "the direct summoner returned to the hand"
    );
    assert_eq!(me.board.len(), 4);
    assert!(
        me.board.iter().all(|u| u.card.raw() == common::QUICKBLADER),
        "the board keeps the original cards"
    );
}

/// 場に空きがあれば、直接召喚の後に(card:10163132) の【ラストワード】で(card:10163130) が場に出る。
#[test]
fn a_crest_last_word_summons_lapis_when_the_board_has_room() {
    let db = card_db();
    let game = lapis_crest_game(&db, 2);
    let me = game.player(Seat::First);
    assert!(
        me.leader_area
            .crests
            .iter()
            .any(|c| c.card.raw() == SANDALPHON_CREST),
        "the direct summon gave the crest"
    );
    assert!(
        hand_ids(&game, Seat::First).contains(&SANDALPHON),
        "the direct summoner returned to the hand"
    );
    assert!(
        !me.board.iter().any(|u| u.card.raw() == SANDALPHON),
        "the direct summoner left the board"
    );
    let lapis = me
        .board
        .iter()
        .find(|u| u.card.raw() == LAPIS)
        .expect("the last word summons Lapis");
    assert!(lapis.keywords.contains(Keywords::STORM));
    assert_eq!(me.board.len(), 3);
}

/// 《FAQ:uloaaq5ue7》《カードQ&A:10404110#4》カウントダウンで破壊されたアミュレットが場を空け、召喚 → ラストワード → 手札に戻る → ドローの順。
/// (card:10161210) のラストワードが2枚引いた後で戻るので、戻ったカードが手札の右端の手前に並ぶ。
#[test]
fn sandalphon_summons_before_the_last_words_of_a_broken_amulet_and_returns_after_them() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::set_deck(
        &mut game,
        Seat::Second,
        &[10021110, 10021110, 10021110, 10021110, SANDALPHON],
    );
    let p = common::player_mut(&mut game, Seat::Second);
    p.tally.battle_evolves = 6;
    let mut church = board_card(&db, 700, QUIET_CHURCH);
    church.countdown = Some(1);
    p.board = vec![church];
    let moments = game.step_recording(&db, Action::EndTurn).unwrap();
    assert_order(
        &common::event_trace(&moments),
        &[
            format!("destroyed Second {QUIET_CHURCH}"),
            format!("entered Second {SANDALPHON}"),
            "drawn Second".to_string(),
            format!("returned Second {SANDALPHON}"),
            "drawn Second".to_string(),
        ],
    );
    let hand = hand_ids(&game, Seat::Second);
    assert_eq!(hand.len(), 4, "two by the last words, the return, the draw");
    assert_eq!(hand[2], SANDALPHON);
}

/// 《文面:10904110》
#[test]
fn zerael_direct_summons_at_turn_end_when_costs_one_to_eight_were_played() {
    let db = card_db();
    for (costs, summoned) in [(0b0_1111_1110_u16, false), (0b1_1111_1110, true)] {
        let mut game = setup(&db, &[], 5);
        common::set_deck(&mut game, Seat::First, &[ZERAEL, 10021110]);
        common::player_mut(&mut game, Seat::First)
            .tally
            .played_original_costs = costs;
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(
            game.player(Seat::First)
                .board
                .iter()
                .any(|u| u.card.raw() == ZERAEL),
            summoned
        );
    }
}

/// プレイ時に印刷コストを記録する。
#[test]
fn playing_a_card_records_its_original_cost() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    let def_cost = db.get(CardId::new(common::QUICKBLADER)).cost;
    play(&db, &mut game, common::QUICKBLADER, 5);
    assert_eq!(
        game.player(Seat::First).tally.played_original_costs,
        1 << def_cost
    );
}

/// 《文面:10903210》
/// 《カードQ&A:10903210》破壊 → (card:10904110) の【直接召喚】 → ラストワードの順なので、そのフォロワーも+3/+3する。
#[test]
fn azvolt_breaks_then_zerael_enters_then_the_last_words_buff_both() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::set_deck(&mut game, Seat::First, &[ZERAEL, 10021110, 10021110]);
    let p = common::player_mut(&mut game, Seat::First);
    p.tally.played_original_costs = 0b1_1111_1110;
    p.tally.destroyed_followers = vec![
        CardId::new(common::QUICKBLADER),
        CardId::new(common::QUICKBLADER),
    ];
    p.board = vec![board_card(&db, 700, AZVOLT)];
    game.step(&db, Action::EndTurn).unwrap();
    let board = &game.player(Seat::First).board;
    assert!(board.iter().all(|u| u.card.raw() != AZVOLT));
    let zerael = board.iter().find(|u| u.card.raw() == ZERAEL).unwrap();
    assert_eq!((zerael.atk, zerael.life), (12, 12));
    // 同じ種類は1枚だけ出る。
    let copies: Vec<_> = board
        .iter()
        .filter(|u| u.card.raw() == common::QUICKBLADER)
        .collect();
    assert_eq!(copies.len(), 1);
    let def = db.get(CardId::new(common::QUICKBLADER));
    assert_eq!(copies[0].atk, def.atk + 3);
}

/// 《文面:10901310》
#[test]
fn rinne_adds_the_highest_cost_destroyed_follower_to_the_deck_and_draws() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::set_deck(&mut game, Seat::First, &[]);
    common::player_mut(&mut game, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(common::QUICKBLADER), CardId::new(ZERAEL)];
    play(&db, &mut game, 10901310, 5);
    assert_eq!(hand_ids(&game, Seat::First), vec![ZERAEL]);
    assert_ne!(game.phase, Phase::Over(cardsim_core::Outcome::Draw));
}

/// 《文面:10803110》
#[test]
fn aika_adds_a_destroyed_follower_to_the_hand() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::player_mut(&mut game, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(ZERAEL)];
    play(&db, &mut game, 10803110, 5);
    assert_eq!(hand_ids(&game, Seat::First), vec![ZERAEL]);
}

/// 同名のカードは印刷どおりの新しいカードとして手札に加わり、手札が上限なら加わらず墓場を増やす [rule:count.destroyed-same-name-new]。
#[test]
fn aika_adds_a_new_printed_card_and_burns_it_when_the_hand_is_full() {
    use cardsim_core::ReserveState;
    use cardsim_core::state::MAX_HAND;

    let db = card_db();
    // 破壊されたフォロワーと同じ種類のカードを手札に持っていても、加わるのは印刷どおりの新しい1枚。
    let mut game = setup(&db, &[10803110], 5);
    {
        let p = common::player_mut(&mut game, Seat::First);
        p.tally.destroyed_followers = vec![CardId::new(ZERAEL)];
        let mut modified = common::make_hand_card(800, ZERAEL);
        modified.state_mut().atk_mod = 3;
        modified.state_mut().life_mod = 2;
        modified.state_mut().cost = cardsim_core::Timed::settled(-2);
        p.hand.push(modified);
    }
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let p = game.player(Seat::First);
    assert_eq!(p.hand.len(), 2);
    let added = &p.hand[1];
    assert_eq!(added.card(), CardId::new(ZERAEL));
    assert_eq!(
        *added.state(),
        ReserveState::default(),
        "the new card has the printed state"
    );
    assert_ne!(added.id, p.hand[0].id, "a new card, not the modified one");

    // 手札が上限に達していれば新しいカードは燃え、墓場が増える。
    let mut game = setup(&db, &[], 5);
    {
        let p = common::player_mut(&mut game, Seat::First);
        p.tally.destroyed_followers = vec![CardId::new(ZERAEL)];
        p.board = vec![board_card(&db, 700, 10803110)];
        while p.hand.len() < MAX_HAND {
            p.hand.push(common::make_hand_card(
                800 + p.hand.len() as u32,
                common::QUICKBLADER,
            ));
        }
    }
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let p = game.player(Seat::First);
    assert_eq!(p.hand.len(), MAX_HAND, "no room for the new card");
    assert!(!hand_ids(&game, Seat::First).contains(&ZERAEL));
    assert_eq!(p.cemetery, 1, "the overflowed card goes to the cemetery");
}

/// 《文面:10501110》
/// 相手の場のカードも数える。
#[test]
fn tatsuhitsu_counts_cost_one_cards_on_both_boards() {
    let db = card_db();
    for (enemy, atk) in [None, Some(common::QUICKBLADER)].into_iter().zip([1, 2]) {
        let mut game = setup(&db, &[], 5);
        if let Some(card) = enemy {
            common::player_mut(&mut game, Seat::Second).board = vec![board_card(&db, 900, card)];
        }
        play(&db, &mut game, 10501110, 5);
        assert_eq!(game.player(Seat::First).board[0].atk, atk);
    }
}

/// 《文面:10503210》
/// 相手の場のカードも数える。プレイしたカード自身は数えない。
/// コスト2のカードをプレイしても、カウントは2ではなく1減る 《FAQ:9fj2szjd7hh》。
#[test]
fn big_game_world_counts_down_only_with_another_card_of_the_same_original_cost() {
    let db = card_db();
    let cost_two = 10001110;
    let mut game = setup(&db, &[], 9);
    let mut world = board_card(&db, 700, 10503210);
    world.countdown = Some(5);
    common::player_mut(&mut game, Seat::First).board = vec![world];
    play(&db, &mut game, cost_two, 9);
    assert_eq!(game.player(Seat::First).board[0].countdown, Some(5));
    common::player_mut(&mut game, Seat::Second).board = vec![board_card(&db, 900, cost_two)];
    play(&db, &mut game, cost_two, 9);
    assert_eq!(game.player(Seat::First).board[0].countdown, Some(4));
}

/// 《文面:10804120》
/// 始めのSEPを超えない [rule:zones.sep-recover-cap]。
#[test]
fn olivier_recovers_sep_up_to_the_starting_value() {
    let db = card_db();
    let mut game = setup(&db, &[], 9);
    common::player_mut(&mut game, Seat::First).sep = 1;
    play(&db, &mut game, 10804120, 9);
    assert_eq!(game.player(Seat::First).sep, 2);
    assert!(
        game.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::WARD)
    );
}

/// 《文面:10604110》
/// 攻撃力の増加とPPの回復量、相手リーダーの体力を確かめる [rule:enter.activate-again]。
#[test]
fn omega_otep_always_activates_two_options() {
    let db = card_db();
    for seed in 0..40 {
        let mut game = common::build_game(
            &db,
            [common::deck(10021110, 40), common::deck(10021110, 40)],
            seed,
        );
        let p = common::player_mut(&mut game, Seat::First);
        p.hand.clear();
        p.board.clear();
        let life = game.player(Seat::Second).life;
        play(&db, &mut game, 10604110, 9);
        let me = game.player(Seat::First);
        let unit = &me.board[0];
        let buffs = (unit.atk - 4) / 4;
        assert!(buffs >= 0 && (unit.atk - 4).rem_euclid(4) == 0);
        assert!(me.pp.is_multiple_of(2) && game.player(Seat::Second).life <= life);
        assert!(!game.is_over());
    }
}

/// (card:10604110) の選んだ選択肢は、結果がどれも見える [rule:visible.random-option]。
#[test]
fn omega_otep_reveals_the_chosen_options_to_the_opponent() {
    let db = card_db();
    let mut game = setup(&db, &[], 9);
    let start = game.trace().expect("the test game is sealed").len();
    play(&db, &mut game, 10604110, 9);
    common::assert_options_revealed_to_both(&game, start);
}

/// 《文面:10704110》
/// 相手のフォロワーは、持ち主のターン終了時に消滅する。
#[test]
fn heilem_marks_the_engaged_follower_for_banishment_on_its_own_turn_end() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::player_mut(&mut game, Seat::First).board = vec![board_card(&db, 700, 10704110)];
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(900, common::QUICKBLADER, 1, 5, Keywords::NONE)];
    attack_follower(&mut game, &db, 0, 0);
    // 【バリア】が交戦のダメージを0にして失われる。
    assert_eq!(game.player(Seat::First).board[0].life, 4);
    assert!(
        game.player(Seat::Second).board[0]
            .keywords
            .contains(Keywords::CANNOT_ATTACK)
    );
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::Second).board.len(), 1);
    game.step(&db, Action::EndTurn).unwrap();
    assert!(game.player(Seat::Second).board.is_empty());
    assert!(
        game.player(Seat::Second)
            .tally
            .destroyed_followers
            .is_empty()
    );
}

/// 《文面:10704112》
#[test]
fn heilem_crest_brings_it_back_evolved() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    hold_crest(&mut game, Seat::First, 800, 10704112, Some(1));
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    let u = &game.player(Seat::First).board[0];
    assert_eq!(u.card.raw(), 10704110);
    assert_ne!(u.evolution, cardsim_core::Evolution::None);
}

/// 《文面:10602210》
/// 《カードQ&A:10602210》手札が無くても【アクト】できて、何も起きない。相手のデッキは減らない。
#[test]
fn invaded_world_turns_a_hand_card_into_a_copy_from_the_enemy_deck() {
    let db = card_db();
    let mut game = setup(&db, &[common::FAIRY], 5);
    common::set_deck(&mut game, Seat::Second, &[ZERAEL]);
    common::player_mut(&mut game, Seat::First).board = vec![board_card(&db, 700, 10602210)];
    assert_eq!(engages(&db, &game), vec![0]);
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(cardsim_core::Pick::Hand(0)))
        .unwrap();
    assert_eq!(hand_ids(&game, Seat::First), vec![ZERAEL]);
    assert_eq!(game.player(Seat::Second).deck.len(), 1);

    let mut empty = setup(&db, &[], 5);
    common::player_mut(&mut empty, Seat::First).board = vec![board_card(&db, 700, 10602210)];
    empty.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert!(hand_ids(&empty, Seat::First).is_empty());
}

/// 《文面:10303210》
/// 今の版の【アクト】はコスト1、`PATCH_5_1` より前はコスト0。
#[test]
fn trial_slab_act_costs_one_now_and_zero_before_the_patch() {
    let db = card_db();
    assert_eq!(db.get(CardId::new(10303210)).engage_cost(), Some(1));
    let mut old = db.clone();
    cardsim_cards::install_at(&mut old, &[cardsim_cards::PATCH_5_1]).unwrap();
    assert_eq!(old.get(CardId::new(10303210)).engage_cost(), Some(0));
    let _ = CardKind::Amulet;
}

/// 《文面:10114120》
/// `PATCH_4_2` より前は2回攻撃の性質が無い。
#[test]
fn rose_queen_lacks_double_attack_before_the_patch() {
    let db = card_db();
    assert!(
        db.get(CardId::new(10114120))
            .marks()
            .contains(Keywords::DOUBLE_ATTACK)
    );
    let mut old = db.clone();
    cardsim_cards::install_at(
        &mut old,
        &[cardsim_cards::PATCH_5_1, cardsim_cards::PATCH_4_2],
    )
    .unwrap();
    assert!(
        !old.get(CardId::new(10114120))
            .marks()
            .contains(Keywords::DOUBLE_ATTACK)
    );
}

/// 《文面:10104120》
#[test]
fn satan_replaces_the_deck_with_the_apocalypse_deck() {
    let db = card_db();
    let mut game = setup(&db, &[], 10);
    play(&db, &mut game, 10104120, 10);
    let mut deck: Vec<u32> = game
        .player(Seat::First)
        .deck
        .iter()
        .map(|c| c.card().raw())
        .collect();
    deck.sort_unstable();
    assert_eq!(
        deck,
        vec![
            90004110, 90004110, 90004110, 90004120, 90004120, 90004120, 90004130, 90004130,
            90004130, 90004310
        ]
    );
}

/// 《文面:10304112》
/// デッキは第3弾のカードから(card:10304110) を除いたもの [rule:deck.replaced]。
#[test]
fn mazelbane_crest_replaces_the_deck_and_wins_on_deck_out() {
    let db = card_db();
    let mut game = setup(&db, &[common::FAIRY, 90004320], 5);
    common::player_mut(&mut game, Seat::First).board = vec![board_card(&db, 700, 10304110)];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.leader_area.crests[0].card.raw(), 10304112);
    let mut deck: Vec<u32> = me.deck.iter().map(|c| c.card().raw()).collect();
    deck.sort_unstable();
    let mut card_set: Vec<u32> = cardsim_cards::card_id_table()
        .card_set(3)
        .into_iter()
        .map(cardsim_core::CardId::raw)
        .filter(|&c| c != 10304110)
        .collect();
    card_set.sort_unstable();
    assert_eq!(deck, card_set);

    // ターン終了時：(card:90004320) だけを残して6枚引く。
    game.step(&db, Action::EndTurn).unwrap();
    let hand = hand_ids(&game, Seat::First);
    assert!(!hand.contains(&common::FAIRY));
    assert_eq!(hand.len(), 7);

    // デッキが0枚で引くと勝つ。
    let mut game = setup(&db, &[], 5);
    let p = common::player_mut(&mut game, Seat::First);
    p.deck.clear();
    p.deck_bottom = cardsim_core::DeckBottom::Victory;
    hold_crest(&mut game, Seat::First, 800, 10304112, None);
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        game.phase,
        Phase::Over(cardsim_core::Outcome::Win(Seat::First))
    );
}

/// デッキを引ききった後にもう一度ドローする。
fn draw_until_deck_out(db: &CardDb, game: &mut Game) {
    let mut drawn = 0;
    while !game.player(Seat::First).deck.is_empty() {
        let before = game.player(Seat::First).deck.len();
        play(db, game, FORESIGHT, 10);
        assert_eq!(game.player(Seat::First).deck.len(), before - 1);
        assert!(
            !game.is_over(),
            "the deck still has a card after {drawn} draws"
        );
        drawn += 1;
    }
    assert!(drawn > 0);
    play(db, game, FORESIGHT, 10);
}

/// (card:10304112) でデッキの下を勝利のカードに変身させる。
/// その後に(card:10104120) で【アポカリプスデッキ】に置き換えても、勝利のカードは残る [rule:zones.deck-bottom-kept] [rule:zones.deck-out]。
#[test]
fn the_deck_bottom_stays_victory_when_the_deck_is_replaced_after_it() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::player_mut(&mut game, Seat::First).board = vec![board_card(&db, 700, 10304110)];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        game.player(Seat::First).deck_bottom,
        cardsim_core::DeckBottom::Victory
    );
    play(&db, &mut game, 10104120, 10);
    let me = game.player(Seat::First);
    assert_eq!(me.deck.len(), 10, "the apocalypse deck");
    assert_eq!(
        me.deck_bottom,
        cardsim_core::DeckBottom::Victory,
        "replacing the deck keeps the deck bottom"
    );
    draw_until_deck_out(&db, &mut game);
    assert_eq!(
        game.phase,
        Phase::Over(cardsim_core::Outcome::Win(Seat::First)),
        "drawing past the replaced deck draws the victory card"
    );
}

/// デッキの置き換えが先でも、後から変身させればデッキの下は勝利のカードになる [rule:zones.deck-bottom-kept] [rule:zones.deck-out]。
#[test]
fn the_deck_bottom_is_transformed_after_the_deck_is_replaced_first() {
    let db = card_db();
    let mut game = setup(&db, &[10104120], 10);
    play(&db, &mut game, 10104120, 10);
    assert_eq!(
        game.player(Seat::First).deck_bottom,
        cardsim_core::DeckBottom::Reaper
    );
    common::player_mut(&mut game, Seat::First).board = vec![board_card(&db, 700, 10304110)];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        game.player(Seat::First).deck_bottom,
        cardsim_core::DeckBottom::Victory
    );
    draw_until_deck_out(&db, &mut game);
    assert_eq!(
        game.phase,
        Phase::Over(cardsim_core::Outcome::Win(Seat::First)),
        "drawing past the deck draws the victory card"
    );
}

/// クレストの能力が働いた後に【直接召喚】され、手札に戻る。最後にターン開始時のドロー 《FAQ:ou7i9z25jss》 《カードQ&A:10404110#3》。
#[test]
fn sandalphon_summons_after_the_crest_abilities() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::set_deck(&mut game, Seat::Second, &[10021110, 10021110, SANDALPHON]);
    common::player_mut(&mut game, Seat::Second)
        .tally
        .battle_evolves = 6;
    hold_crest(&mut game, Seat::Second, 800, 10214112, None);
    let moments = game.step_recording(&db, Action::EndTurn).unwrap();
    assert_order(
        &common::event_trace(&moments),
        &[
            format!("added Second {}", common::FAIRY),
            format!("entered Second {SANDALPHON}"),
            format!("returned Second {SANDALPHON}"),
            "drawn Second".to_string(),
        ],
    );
    assert_eq!(
        hand_ids(&game, Seat::Second),
        vec![common::FAIRY, SANDALPHON, 10021110]
    );
}

/// 《カードQ&A:10904110》【アクセラレート】でプレイしたカードは、プレイした形の元のコストで数える。
#[test]
fn an_accelerated_card_records_the_cost_of_the_played_form() {
    let db = card_db();
    let warden = 10901110;
    let form = db.get(CardId::new(warden)).alt_forms[0];
    let form_cost = db.get(form).cost;
    let mut game = setup(&db, &[warden], form_cost);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        game.player(Seat::First).tally.played_original_costs,
        1 << form_cost
    );
}

// 実機：場に(card:10503210) と(card:10022210) があり、
// 4コストのフォロワーをプレイすると、(card:10503210) のカウント-1が(card:10022210) の+1/+1より先だった [rule:play.other-same-cost-on-board]。
#[test]
fn big_game_world_counts_down_before_the_crown_buffs_the_played_follower() {
    let db = card_db();
    let mut game = setup(&db, &[10001130], 4);
    let mut world = board_card(&db, 700, 10503210);
    world.countdown = Some(5);
    let mut crown = board_card(&db, 701, CROWN);
    crown.countdown = Some(4);
    common::player_mut(&mut game, Seat::First).board = vec![crown, world];

    let moments = game
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the four-cost follower is played");
    let fired: Vec<u32> = moments
        .iter()
        .filter_map(|m| match m.event {
            cardsim_core::ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![10503210, CROWN],
        "the world counts down before the crown buffs the follower"
    );
    let me = game.player(Seat::First);
    assert_eq!(me.board[1].countdown, Some(4), "the world counts down");
    let goliath = &me.board[2];
    assert_eq!(goliath.card, CardId::new(10001130));
    assert_eq!((goliath.atk, goliath.life), (5, 6), "the crown buffs it");
}

/// 《カードQ&A:10503210》相手の(card:10001130) だけがある場で(card:10103310) をプレイすると、対象が消えてもカウントは-1される。
/// 場を見るのは能力が働く前 [rule:play.other-same-cost-on-board] 《FAQ:g8bws_syte》。
#[test]
fn big_game_world_reads_the_board_before_the_played_card_resolves() {
    let db = card_db();
    let mut game = setup(&db, &[], 9);
    let mut world = board_card(&db, 700, 10503210);
    world.countdown = Some(5);
    common::player_mut(&mut game, Seat::First).board = vec![world];
    common::player_mut(&mut game, Seat::Second).board = vec![board_card(&db, 900, 10001130)];
    play(&db, &mut game, 10103310, 9);
    assert!(game.player(Seat::Second).board.is_empty());
    assert_eq!(game.player(Seat::First).board[0].countdown, Some(4));
}

/// (card:10503210) 自身をプレイしてもカウントは下がらない。
/// 場にあるときに元のコスト1のカードをプレイすれば、自身を数えて下がる [rule:play.other-same-cost-on-board]。
#[test]
fn big_game_world_counts_itself_only_for_later_plays() {
    let db = card_db();
    let mut game = setup(&db, &[], 9);
    play(&db, &mut game, 10503210, 9);
    assert_eq!(game.player(Seat::First).board[0].countdown, Some(5));
    play(&db, &mut game, common::QUICKBLADER, 9);
    assert_eq!(game.player(Seat::First).board[0].countdown, Some(4));
}

/// 《FAQ:bkv-lxowe》再発動は20回まで。
/// +4/+4は最大21回で、攻撃力は最大で4 + 4 × 21。
/// 《カードQ&A:10604110》(card:10554112) があれば、（4）は+4/+4だけ。
#[test]
fn omega_otep_activates_its_fanfare_at_most_twenty_times() {
    let db = card_db();
    for seed in 0..400 {
        let mut game = common::build_game(
            &db,
            [common::deck(10021110, 40), common::deck(10021110, 40)],
            seed,
        );
        let p = common::player_mut(&mut game, Seat::First);
        p.hand.clear();
        p.board.clear();
        play(&db, &mut game, 10604110, 9);
        assert!(game.player(Seat::First).board[0].atk <= 4 + 4 * 21);
    }
    for seed in 0..80 {
        let mut game = common::build_game(
            &db,
            [common::deck(10021110, 40), common::deck(10021110, 40)],
            seed,
        );
        let p = common::player_mut(&mut game, Seat::First);
        p.board = vec![board_card(&db, 700, 10604110)];
        p.sep = 1;
        p.turns_taken = 10;
        hold_crest(&mut game, Seat::First, 800, MILTIO_CREST, None);
        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        // 超進化の+3/+3と、1回だけの+4/+4。
        assert!(game.player(Seat::First).board[0].atk <= 4 + 3 + 4);
    }
}

const MILTIO_CREST: u32 = 10554112;

/// 《文面:10304110》
/// クレストを持つと、デッキが0枚で引いても勝つ状態になる。
#[test]
fn mazelbane_adds_the_proof_and_its_crest_sets_the_win_on_deck_out() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    play(&db, &mut game, 10304110, 5);
    assert_eq!(hand_ids(&game, Seat::First), vec![90004320]);
    assert_eq!(
        game.player(Seat::First).deck_bottom,
        cardsim_core::DeckBottom::Reaper
    );
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    common::player_mut(&mut game, Seat::First).ep = 2;
    common::player_mut(&mut game, Seat::First).turns_taken = 10;
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        game.player(Seat::First).deck_bottom,
        cardsim_core::DeckBottom::Victory
    );
}

/// 《文面:10503210》
#[test]
fn big_game_world_draws_two_when_it_counts_out() {
    let db = card_db();
    let mut game = setup(&db, &[], 9);
    let mut world = board_card(&db, 700, 10503210);
    world.countdown = Some(1);
    common::player_mut(&mut game, Seat::First).board = vec![world];
    let deck = game.player(Seat::First).deck.len();
    play(&db, &mut game, common::QUICKBLADER, 9);
    let me = game.player(Seat::First);
    assert!(me.board.iter().all(|u| u.card.raw() != 10503210));
    assert_eq!(me.deck.len(), deck - 2);
    assert_eq!(me.hand.len(), 2);
}

/// 《FAQ:bkv-lxowe》ランダム2つが働き、（4）が選ばれた分だけもう一度2つが働く。
/// 働いた能力の数は、結果から数えて `2 × (もう一度働いた回数 + 1)`。
#[test]
fn omega_otep_activates_exactly_two_options_each_time() {
    let db = card_db();
    for seed in 0..200 {
        let mut game = common::build_game(
            &db,
            [common::deck(10021110, 40), common::deck(10021110, 40)],
            seed,
        );
        let p = common::player_mut(&mut game, Seat::First);
        p.hand.clear();
        p.board.clear();
        let enemies = 5;
        common::player_mut(&mut game, Seat::Second).board = (0..enemies)
            .map(|i| unit(950 + i, common::QUICKBLADER, 1, 1, Keywords::NONE))
            .collect();
        let life = game.player(Seat::Second).life;
        play(&db, &mut game, 10604110, 9);
        let (me, opp) = (game.player(Seat::First), game.player(Seat::Second));
        // 破壊の相手か、回復するPPの余地が尽きた局は数えられない。
        if opp.board.is_empty() || me.pp == 9 || game.is_over() {
            continue;
        }
        let buffs = (me.board[0].atk - 4) / 4;
        let fired = buffs
            + (enemies as i32 - opp.board.len() as i32)
            + (life - opp.life) / 2
            + i32::from(me.pp) / 2;
        assert_eq!(fired, 2 * (buffs + 1), "seed {seed}");
    }
}

/// 《カードQ&A:10604110》(card:10554112) があれば、（4）は+4/+4だけで、もう一度は働かない。
/// 働くのは【超進化時】の2つだけ。
#[test]
fn omega_otep_does_not_activate_again_under_the_crest() {
    let db = card_db();
    let mut seen_the_buff = false;
    for seed in 0..80 {
        let mut game = common::build_game(
            &db,
            [common::deck(10021110, 40), common::deck(10021110, 40)],
            seed,
        );
        let p = common::player_mut(&mut game, Seat::First);
        p.pp = 0;
        p.max_pp = 9;
        p.board = vec![board_card(&db, 700, 10604110)];
        p.sep = 1;
        p.turns_taken = 10;
        hold_crest(&mut game, Seat::First, 800, 10554112, None);
        common::player_mut(&mut game, Seat::Second).board =
            vec![unit(950, common::QUICKBLADER, 1, 1, Keywords::NONE)];
        let life = game.player(Seat::Second).life;
        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        let (me, opp) = (game.player(Seat::First), game.player(Seat::Second));
        let buff = i32::from(me.board[0].atk == 4 + 3 + 4);
        seen_the_buff |= buff == 1;
        let fired =
            buff + i32::from(opp.board.is_empty()) + (life - opp.life) / 2 + i32::from(me.pp) / 2;
        assert_eq!(fired, 2, "seed {seed}");
    }
    assert!(seen_the_buff);
}

/// 《文面:10704110》
/// 能力で破壊しても働く。
#[test]
fn heilem_gains_its_crest_when_destroyed() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    let mut enemy = common::make_unit(950, 10704110, CardKind::Follower, 1, 1, Keywords::NONE, 0);
    enemy.max_life = 4;
    common::player_mut(&mut game, Seat::Second).board = vec![enemy];
    common::player_mut(&mut game, Seat::First).board =
        vec![unit(700, common::QUICKBLADER, 5, 5, Keywords::NONE)];
    attack_follower(&mut game, &db, 0, 0);
    assert_eq!(
        game.player(Seat::Second).leader_area.crests[0].card.raw(),
        10704112
    );
}

/// 《文面:10803110》
#[test]
fn aika_adds_a_destroyed_follower_on_evolve_too() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    let p = common::player_mut(&mut game, Seat::First);
    p.tally.destroyed_followers = vec![CardId::new(ZERAEL)];
    p.board = vec![board_card(&db, 700, 10803110)];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(hand_ids(&game, Seat::First), vec![ZERAEL]);
}

/// 《文面:10904110》
#[test]
fn zerael_deals_nine_with_its_fanfare() {
    let db = card_db();
    let mut game = setup(&db, &[ZERAEL], 9);
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(950, common::QUICKBLADER, 1, 12, Keywords::NONE)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(cardsim_core::Pick::Enemy(0)))
        .unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 3);
}

/// 【結晶】や【アクセラレート】でプレイしたカードの元のコストは、それぞれの能力に示された値 《FAQ:tj6dh0zhwo》 《FAQ:t6a_y_vd15lf》 [rule:accelerate.original-cost]。
/// (card:10661110) の【結晶】と(card:10671110) の【アクセラレート】はどちらもコスト2。
/// 場にコスト2のカードがあれば(card:10503210) のカウントが1減る。
#[test]
fn big_game_world_counts_a_crystal_or_accelerate_play_by_its_own_value() {
    let db = card_db();
    for card in [10661110, 10671110] {
        let mut game = setup(&db, &[], 2);
        let mut world = board_card(&db, 700, 10503210);
        world.countdown = Some(5);
        common::player_mut(&mut game, Seat::First).board =
            vec![world, board_card(&db, 701, 10001110)];
        play(&db, &mut game, card, 2);
        assert_eq!(
            game.player(Seat::First).board[0].countdown,
            Some(4),
            "card {card}"
        );
    }
}

/// (card:10503210) は元のコストを参照する。
/// 元のコストが7の(card:10133320) を2PPでプレイしても、場にコスト2のカードがあってもコスト7のカードがなければカウントは減らない 《FAQ:5erv-0p680vq》。
#[test]
fn big_game_world_ignores_the_paid_cost_of_a_discounted_card() {
    let db = card_db();
    let demonic_call = 10133320;
    let mut game = setup(&db, &[demonic_call], 2);
    let mut world = board_card(&db, 700, 10503210);
    world.countdown = Some(5);
    let me = common::player_mut(&mut game, Seat::First);
    me.board = vec![world, board_card(&db, 701, 10001110)];
    me.hand[0].state_mut().spellboosts = 5;
    me.hand[0].state_mut().cost = cardsim_core::Timed::settled(-5);
    let def = db.get(CardId::new(demonic_call));
    assert_eq!(game.player(Seat::First).hand[0].cost(def), 2);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board[0].countdown, Some(5));
}

/// (card:10244120) でコストが半分の3になっても、【直接召喚】の後に手札に戻ると新しいカードとして扱うのでコストは6 《カードQ&A:10404110#1》 《FAQ:yzbqj75mbu》。
#[test]
fn a_halved_sandalphon_returns_to_the_hand_at_its_original_cost() {
    let db = card_db();
    let def = db.get(CardId::new(SANDALPHON));
    // 進化が6回に満たなければ、デッキで半分になったコスト3のまま引く。6回なら【直接召喚】で戻る。
    for (evolves, cost) in [(0, 3), (6, 6)] {
        let mut game = setup(&db, &[10244120], 8);
        common::set_deck(&mut game, Seat::First, &[SANDALPHON]);
        common::set_deck(&mut game, Seat::Second, &[10021110; 10]);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        if evolves == 6 {
            // 手札に戻った後、ターン開始時に引くカード。
            let spare = common::deck_card(&mut game, 10021110);
            common::player_mut(&mut game, Seat::First).deck.push(spare);
        }
        common::player_mut(&mut game, Seat::First)
            .tally
            .battle_evolves = evolves;
        game.step(&db, Action::EndTurn).unwrap();
        let card = game
            .player(Seat::First)
            .hand
            .iter()
            .find(|h| h.card().raw() == SANDALPHON)
            .expect("Sandalphon is in the hand");
        assert_eq!(card.cost(def), cost, "{evolves} evolutions");
    }
}

/// 【直接召喚】でなく手札からプレイした(card:10404110) は、クレストを持たせない 《FAQ:40t5ctj313vw》。
#[test]
fn a_played_sandalphon_does_not_give_its_crest() {
    let db = card_db();
    let mut game = setup(&db, &[SANDALPHON], 6);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.board[0].card.raw(), SANDALPHON);
    assert!(me.leader_area.crests.is_empty());
}

/// 【直接召喚】された(card:10404110) が手札に戻ると場を離れたことになり、(card:10113130) のコストは-1 《FAQ:v-pnzzw3o_b》。
#[test]
fn bayle_counts_the_returning_sandalphon_as_leaving() {
    let db = card_db();
    let bayle = 10113130;
    let mut game = setup(&db, &[], 5);
    common::set_deck(&mut game, Seat::Second, &[10021110, 10021110, SANDALPHON]);
    hand(&mut game, Seat::Second, 800, &[bayle]);
    common::player_mut(&mut game, Seat::Second)
        .tally
        .battle_evolves = 6;
    game.step(&db, Action::EndTurn).unwrap();
    let def = db.get(CardId::new(bayle));
    let held = &game.player(Seat::Second).hand[0];
    assert_eq!(held.card().raw(), bayle);
    assert_eq!(held.cost(def), 7);
}

/// (card:10163210) の【ラストワード】が働く前に【直接召喚】で場が埋まるので、(card:90061120) は出ない 《カードQ&A:10404110#5》。
#[test]
fn sandalphon_fills_the_last_slot_before_the_pacts_last_words() {
    let db = card_db();
    let pact = 10163210;
    let falcon = 90061110;
    let mut game = setup(&db, &[], 5);
    common::set_deck(&mut game, Seat::Second, &[10021110, 10021110, SANDALPHON]);
    let p = common::player_mut(&mut game, Seat::Second);
    p.tally.battle_evolves = 6;
    let mut amulet = board_card(&db, 700, pact);
    amulet.countdown = Some(1);
    p.board = std::iter::once(amulet)
        .chain((1..5).map(|i| board_card(&db, 700 + i, falcon)))
        .collect();
    let moments = game.step_recording(&db, Action::EndTurn).unwrap();
    assert_order(
        &common::event_trace(&moments),
        &[
            format!("destroyed Second {pact}"),
            format!("entered Second {SANDALPHON}"),
            format!("returned Second {SANDALPHON}"),
            "drawn Second".to_string(),
        ],
    );
    let me = game.player(Seat::Second);
    assert_eq!(me.board.len(), 4);
    assert!(me.board.iter().all(|u| u.card.raw() == falcon));
    assert!(hand_ids(&game, Seat::Second).contains(&SANDALPHON));
}

/// `expected` の各文字列で始まる行が `trace` にこの順で現れることを確かめる。
fn assert_order(trace: &[String], expected: &[String]) {
    let mut rest = trace.iter();
    for want in expected {
        assert!(
            rest.any(|line| line.starts_with(want.as_str())),
            "{want} is missing in order: {trace:?}"
        );
    }
}

/// 【直接召喚】の条件は、両者に見える値だけを読む。
/// 出なかったことから山札に無いと分かるのは、条件を満たしたことが両者に見えるから。隠れた値を読む条件のカードが増えたら、記録する所を見直す。
#[test]
fn direct_summon_conditions_read_only_public_values() {
    use cardsim_core::{Cond, Effect};
    let db = card_db();
    let mut found = Vec::new();
    for def in db.iter() {
        for (_, ability) in def.card_abilities() {
            if let Effect::If(cond, then) = &ability.effect
                && matches!(**then, Effect::DirectSummon)
            {
                assert!(
                    matches!(
                        cond,
                        Cond::BattleEvolvesAtLeast(_) | Cond::PlayedOriginalCostsInclude(..)
                    ),
                    "{}: {cond:?}",
                    def.id.raw()
                );
                found.push(def.id.raw());
            }
        }
    }
    assert_eq!(found, [SANDALPHON, ZERAEL]);
}
