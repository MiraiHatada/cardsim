//! 手札のカードのコスト変更。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10212120》
///
/// 超進化で手札のコストが1になる。
#[test]
fn fairy_fencer_costs_one_after_an_ally_super_evolves() {
    let db = card_db();
    let mut g = setup_hand(&db, &[FAIRY_FENCER], 2);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    assert_eq!(hand_costs(&db, &g), vec![(FAIRY_FENCER, 2)]);
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(
        hand_costs(&db, &g),
        vec![(FAIRY_FENCER, 1)],
        "its cost becomes 1"
    );
}

/// 《文面:10113130》
///
/// 自分のフォロワーが破壊されても手札に戻っても（場を離れる）コストが-1。
/// 何も離れなければ8のまま。
/// 相手のターン中に破壊されても-1 《カードQ&A:10113130》。
#[test]
fn bayle_costs_one_less_when_a_follower_leaves_the_board() {
    let db = card_db();
    // 1. 破壊（1/1が5/5に攻撃して倒れる）。
    let mut g = setup_hand(&db, &[BAYLE], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit_with_tribes(
        600,
        FAIRY,
        1,
        1,
        cardsim_core::Tribes::PIXIE,
    )];
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 5, 5);
    assert_eq!(cost_of(&g, &db, BAYLE), 8, "cost 8 in the hand");
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: ActionTarget::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(cost_of(&g, &db, BAYLE), 7, "destroyed and left the board");

    // 2. 手札に戻す（(card:10112130) の【ファンファーレ】）。
    let mut g = setup_hand(&db, &[BAYLE, BABY_CARBUNCLE], 3);
    common::player_mut(&mut g, Seat::First).board = vec![unit_with_tribes(
        600,
        FAIRY,
        1,
        1,
        cardsim_core::Tribes::PIXIE,
    )];
    g.step(&db, Action::Play { hand: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(
        cost_of(&g, &db, BAYLE),
        7,
        "returning to the hand leaves the board"
    );

    // 3. 相手のターン中に、相手のフォロワーに破壊される 《カードQ&A:10113130》。
    let mut g = setup_hand(&db, &[BAYLE], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit_with_tribes(
        600,
        FAIRY,
        1,
        1,
        cardsim_core::Tribes::PIXIE,
    )];
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 5, 5);
    g.step(&db, Action::EndTurn).unwrap();
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: ActionTarget::Follower(0),
        },
    )
    .unwrap();
    assert!(
        g.player(Seat::First).board.is_empty(),
        "destroyed during the opponent's turn"
    );
    assert_eq!(
        cost_of(&g, &db, BAYLE),
        7,
        "one less even on the opponent's turn"
    );
}

// 実機：場の(card:10112120) が破壊された。
// 【ラストワード】の後に手札の(card:10113130) のコストが下がった [rule:lastword.destroyed-order]。
#[test]
fn bayle_cheapens_after_the_destroyed_followers_last_words() {
    let db = card_db();
    let mut g = setup_hand(&db, &[BAYLE], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, PURE_WATER_FAIRY, 1, 1)];
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 5, 5);

    let moments = g
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: ActionTarget::Follower(0),
            },
        )
        .expect("the fairy attacks and is destroyed");
    let steps: Vec<String> = moments
        .iter()
        .filter_map(|m| match m.event {
            cardsim_core::ViewEvent::AbilityFired { card, .. } => {
                Some(format!("fired {}", card.raw()))
            }
            cardsim_core::ViewEvent::AddedToHand { seat, .. } => Some(format!("added {seat:?}")),
            _ => None,
        })
        .collect();
    assert_eq!(
        steps,
        vec![
            format!("fired {PURE_WATER_FAIRY}"),
            "added First".to_string(),
            format!("fired {BAYLE}"),
        ],
        "the last words add the fairy before Bayle cheapens"
    );
    assert_eq!(cost_of(&g, &db, BAYLE), 7);
    assert!(hand_ids(&g, Seat::First).contains(&FAIRY));
}

/// 《文面:90014320》
///
/// 自分のターン終了時に6から5になる。
#[test]
fn death_strike_costs_one_less_at_own_turn_end() {
    let db = card_db();
    let mut g = setup_hand(&db, &[DEATH_STRIKE, FAIRY], 0);
    assert_eq!(cost_of(&g, &db, DEATH_STRIKE), 6);
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        cost_of(&g, &db, DEATH_STRIKE),
        5,
        "one less at the end of the own turn"
    );
}

// 《文面:10913310》
#[test]
fn higan_tousui_lowers_its_cost_at_combo_three() {
    let db = card_db();
    let mut game = setup_game(&db);

    give_hand(&mut game, Seat::First, HIGAN_TOUSUI);
    assert_eq!(cost_of(&game, &db, HIGAN_TOUSUI), 4);

    // 【コンボ】2でターン終了してもコストは下がらない。
    common::player_mut(&mut game, Seat::First).combo = 2;
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(cost_of(&game, &db, HIGAN_TOUSUI), 4);

    // 相手のターンを終了する。
    game.step(&db, Action::EndTurn).unwrap();

    // 【コンボ】3でターン終了するとコストが4から3になる。
    common::player_mut(&mut game, Seat::First).combo = 3;
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(cost_of(&game, &db, HIGAN_TOUSUI), 3);

    // 相手のターンを終了してからプレイする。
    game.step(&db, Action::EndTurn).unwrap();
    add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 1);
    let deck_len = game.player(Seat::First).deck.len();

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let opp = game.player(Seat::Second);
    assert!(opp.board.is_empty(), "the enemy follower is destroyed");
    let me = game.player(Seat::First);
    assert_eq!(me.deck.len(), deck_len - 1, "one card is drawn");
}

// 実機：手札の(card:10913310) のコスト-1が、場の(card:10704120) の1枚引きより先だった [rule:in-hand.turn-end]。
const ELTARO: u32 = 10704120; // (card:10704120)
#[test]
fn higan_tousui_cheapens_before_eltaro_draws_at_turn_end() {
    let db = card_db();
    let mut g = setup_game(&db);
    add_follower(&mut g, Seat::First, 700, ELTARO, 0, 3);
    give_hand(&mut g, Seat::First, HIGAN_TOUSUI);
    common::player_mut(&mut g, Seat::First).combo = 3;

    let moments = g
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    let fired: Vec<u32> = moments
        .iter()
        .filter_map(|m| match m.event {
            cardsim_core::ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![HIGAN_TOUSUI, ELTARO],
        "the hand card works before the board card"
    );
    assert_eq!(cost_of(&g, &db, HIGAN_TOUSUI), 3);
}

// 《文面:10914120》
//
// 同じターンに2枚プレイすると-1が重なって9から7になる [rule:cost.temp-minus-stacks]。
#[test]
fn hien_lowers_its_cost_and_returns_on_last_words() {
    let db = card_db();
    let mut game = setup_game(&db);

    give_hand(&mut game, Seat::First, HIEN);
    give_hand(&mut game, Seat::First, QUICKBLADER);
    give_hand(&mut game, Seat::First, QUICKBLADER);

    assert_eq!(cost_of(&game, &db, HIEN), 9);

    // 1枚プレイするとコストは8。
    game.step(&db, Action::Play { hand: 1 }).unwrap();
    assert_eq!(cost_of(&game, &db, HIEN), 8);

    // 2枚目をプレイするとコストは7。
    game.step(&db, Action::Play { hand: 1 }).unwrap();
    assert_eq!(cost_of(&game, &db, HIEN), 7);

    // 自分のターン終了でコストは9に戻り、相手のターンを終えても9のまま。
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(cost_of(&game, &db, HIEN), 9);
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(cost_of(&game, &db, HIEN), 9);

    // 【ファンファーレ】で相手のフォロワーに4ダメージ。
    add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 4);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let opp = game.player(Seat::Second);
    assert!(
        opp.board.is_empty(),
        "the enemy follower is destroyed by 4 damage"
    );

    // 【ラストワード】。破壊されると(card:10914120) が場に出る。
    let me = common::player_mut(&mut game, Seat::First);
    assert_eq!(me.board.len(), 3); // クイック2体+(card:10914120)
    // 場の(card:10914120) に【突進】を与え、相手の10/10に攻撃して破壊される。
    let hien_unit = me.board.last_mut().unwrap();
    assert_eq!(hien_unit.card, CardId::new(HIEN));
    hien_unit.life = 0;
    let me = common::player_mut(&mut game, Seat::First);
    me.board[2].life = 4;
    me.board[2].add_keywords(Keywords::RUSH);
    add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 10, 10);
    game.step(
        &db,
        Action::Attack {
            attacker: 2,
            target: ActionTarget::Follower(0),
        },
    )
    .unwrap();

    let me = game.player(Seat::First);
    // 【ラストワード】で新しい(card:10914120) が場に出る。
    assert!(me.board.iter().any(|u| u.card == CardId::new(HIEN)));
}

/// (card:10114120)。
const ROSE_QUEEN: u32 = 10114120;
/// (card:10101110)。
const GREED_KELP_RUBY: u32 = 10101110;
/// (card:10102310)。
const SERAPHIC_GOSPEL: u32 = 10102310;

/// デッキから `card` を引く乱数の結果。カードの現時点の状態も持つ。
fn draw_value(game: &Game, seat: Seat, card: u32) -> cardsim_core::RandomValue {
    let h = game
        .player(seat)
        .deck
        .iter()
        .find(|h| h.card() == CardId::new(card))
        .expect("the card is in the deck");
    let state =
        (*h.state() != cardsim_core::ReserveState::default()).then(|| Box::new(h.state().clone()));
    cardsim_core::RandomValue::DeckCard {
        seat,
        card: CardId::new(card),
        state,
    }
}

/// 先攻のデッキにある `card` の現時点のコスト。
fn deck_cost(game: &Game, db: &CardDb, card: u32) -> u8 {
    let h = game
        .player(Seat::First)
        .deck
        .iter()
        .find(|h| h.card() == CardId::new(card))
        .expect("the card is in the deck");
    cardsim_core::state::deck_card_cost(h, db.get(h.card()))
}

/// 実機：(card:10101110) で(card:10914120) をデッキに戻した。
/// このプレイで働いた能力がコストを下げるため、(card:10102310) で引き直したカードのコストは8 [rule:in-hand.held-at-resolve]。
/// ターン終了時は引き直した場合もデッキに残った場合もコストが9に戻る。
#[test]
fn hien_returned_to_the_deck_lowers_its_cost_and_restores_it_at_turn_end() {
    let db = card_db();

    // 引き直した場合。
    {
        let mut g = setup_hand(&db, &[GREED_KELP_RUBY, HIEN, SERAPHIC_GOSPEL], 10);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let values = vec![draw_value(&g, Seat::First, common::QUICKBLADER)];
        common::deal(&mut g, &db, Action::Choose(Pick::Hand(0)), values);
        assert_eq!(
            deck_cost(&g, &db, HIEN),
            8,
            "the played card lowers the cost of Hien in the deck"
        );

        let values = vec![
            draw_value(&g, Seat::First, common::QUICKBLADER),
            draw_value(&g, Seat::First, HIEN),
        ];
        let hand = g
            .player(Seat::First)
            .hand
            .iter()
            .position(|h| h.card() == CardId::new(SERAPHIC_GOSPEL))
            .expect("the card is in the hand");
        common::deal(&mut g, &db, Action::Play { hand }, values);
        assert_eq!(cost_of(&g, &db, HIEN), 8, "drawn Hien keeps cost 8");
        let values = vec![draw_value(&g, Seat::Second, common::QUICKBLADER)];
        common::deal(&mut g, &db, Action::EndTurn, values);
        assert_eq!(
            cost_of(&g, &db, HIEN),
            9,
            "the change until end of turn expires in the hand"
        );
    }

    // デッキに残った場合。
    {
        let mut g = setup_hand(&db, &[GREED_KELP_RUBY, HIEN], 10);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let values = vec![draw_value(&g, Seat::First, common::QUICKBLADER)];
        common::deal(&mut g, &db, Action::Choose(Pick::Hand(0)), values);
        assert_eq!(deck_cost(&g, &db, HIEN), 8);
        let values = vec![draw_value(&g, Seat::Second, common::QUICKBLADER)];
        common::deal(&mut g, &db, Action::EndTurn, values);
        assert_eq!(
            deck_cost(&g, &db, HIEN),
            9,
            "the change until end of turn expires in the deck"
        );
    }
}
/// (card:90011310)。0コストのスペル。
const FOREST_MYSTERY: u32 = 90011310;
/// (card:90011110)。1コストのエルフのフォロワー。
const FAIRY: u32 = 90011110;

// 実機の盤面：(card:90011310) を6回プレイして(card:10914120) を3コストにし、(card:10114120) をプレイする。
// 手札で働く-1はファンファーレの後に働くので、ファンファーレの時点では3コストのまま変身せず、その後に2コストになる。
// 手札にあった1コストの(card:90011110) は変身する [rule:in-hand.card-played]。
#[test]
fn hien_lowers_its_cost_after_the_rose_queen_fanfare() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, HIEN);
    give_hand(&mut game, Seat::First, FAIRY);
    give_hand(&mut game, Seat::First, ROSE_QUEEN);
    for _ in 0..6 {
        give_hand(&mut game, Seat::First, FOREST_MYSTERY);
    }

    for _ in 0..6 {
        game.step(&db, Action::Play { hand: 3 }).unwrap();
    }
    assert_eq!(cost_of(&game, &db, HIEN), 3, "9 lowered six times");

    game.step(&db, Action::Play { hand: 2 }).unwrap();
    let hand: Vec<u32> = game
        .player(Seat::First)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect();
    assert_eq!(
        hand,
        vec![HIEN, ROSE_FLASH],
        "the fanfare transforms the fairy but not the 3-cost hien"
    );
    assert_eq!(
        cost_of(&game, &db, HIEN),
        2,
        "the in-hand trigger lowers it after the fanfare"
    );
}
