//! 手札のカードのコスト変更と、コストを条件にする能力。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10922310)：コスト3ならコスト1のコピーを手札に加える。コピーをプレイしても何も加えない。
#[test]
fn burning_ties_copies_itself_once() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::Second).board = vec![follower(900, QUICKBLADER, 1, 20)];
    put_in_hand(&mut game, Seat::First, &[BURNING_TIES], 4);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(hand_costs(&db, &game), vec![(BURNING_TIES, 1)]);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(hand_costs(&db, &game).is_empty());
    assert_eq!(game.player(Seat::First).pp, 0);
    assert_eq!(game.player(Seat::Second).board[0].life, 10);
}

// マリガンの引き直しで配られたカードでは「これを引いたとき」は働かない。ターン開始時に引いた1枚だけが3コストになる [rule:draw.when-drawn-mulligan]。
#[test]
fn fighter_keeps_its_full_cost_after_a_mulligan_redraw() {
    let db = card_db();
    let deck = common::deck(FIGHTER, 40);
    let mut game = cardsim_core::Game::new(&db, [deck.clone(), deck], 1).unwrap();
    game.step(&db, Action::Mulligan { swap: 0b1111 }).unwrap();
    game.step(&db, Action::Mulligan { swap: 0b1111 }).unwrap();
    let def = db.get(CardId::new(FIGHTER));
    let hand = &game.player(Seat::First).hand;
    assert_eq!(hand.len(), 5);
    let costs: Vec<u8> = hand.iter().map(|h| h.cost(def)).collect();
    assert_eq!(
        costs.iter().filter(|&&cost| cost == 6).count(),
        4,
        "the mulligan hand is not drawn: {costs:?}"
    );
    assert_eq!(
        costs.iter().filter(|&&cost| cost == 3).count(),
        1,
        "only the turn-start draw is cheap: {costs:?}"
    );
}

// (card:10223110)：【エンハンス_5】で安いロイヤル・フォロワーを引き、引いたカードのコストを0にする。
#[test]
fn rose_enhance_draws_at_cost_zero() {
    let db = card_db();
    for (pp, drawn) in [(3, vec![]), (5, vec![(QUICKBLADER, 0)])] {
        let mut game = common::init_game(&db);
        common::set_deck(&mut game, Seat::First, &[BLADE, QUICKBLADER]);
        put_in_hand(&mut game, Seat::First, &[ROSE], pp);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(hand_costs(&db, &game), drawn, "pp {pp}");
    }
}

// ターン開始時のドローと効果によるドローで働く [rule:draw.when-drawn-draws]。
#[test]
fn fighter_costs_three_on_the_turn_it_is_drawn() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).hand.clear();
    let card = common::deck_card(&mut game, FIGHTER);
    // 山札は順の無い集まりなので、引くカードを1枚だけにして選ばせる。
    let p = common::player_mut(&mut game, Seat::First);
    p.deck.clear();
    p.deck.push(card);
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    let def = db.get(CardId::new(FIGHTER));
    let h = game.player(Seat::First).hand.last().unwrap().clone();
    assert_eq!(h.card(), CardId::new(FIGHTER));
    assert_eq!(h.cost(def), 3);

    // コスト変更はターン終了で切れる。
    game.step(&db, Action::EndTurn).unwrap();
    let h = game.player(Seat::First).hand.last().unwrap();
    assert_eq!(h.cost(def), 6);
    assert_eq!(h.state().cost.until(Seat::First), 0);
}

// 相手のターンに引いても3になり、その相手のターンの終わりに戻る [rule:draw.when-drawn-by-opponent] [rule:stats.until-turn-end]。
#[test]
fn fighter_drawn_on_the_opponents_turn_is_back_to_full_cost_on_its_owners_turn() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::set_deck(&mut game, Seat::Second, &[FIGHTER, FIGHTER]);
    common::player_mut(&mut game, Seat::Second).hand.clear();
    put_in_hand(&mut game, Seat::First, &[CLOSED_DEAL], 2);
    let costs = |game: &Game| -> Vec<(u32, u8)> {
        let hand = &game.player(Seat::Second).hand;
        hand.iter()
            .map(|h| (h.card().raw(), h.cost(db.get(h.card()))))
            .collect()
    };
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(costs(&game), vec![(FIGHTER, 3)]);
    // 自分のターンの開始時に引いた2枚目だけが3になる。
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(costs(&game), vec![(FIGHTER, 6), (FIGHTER, 3)]);
}

// 効果で引いたときも働く [rule:draw.when-drawn-draws]。
#[test]
fn fighter_drawn_by_an_effect_is_cheap_and_playable_this_turn() {
    let db = card_db();
    let mut game = common::init_game(&db);
    // 別の(card:10522110) の【ファンファーレ】で山札から1枚引く。山札は(card:10522110) 1枚だけ。
    let card = common::deck_card(&mut game, FIGHTER);
    // 山札は順の無い集まりなので、引くカードを1枚だけにして選ばせる。
    let p = common::player_mut(&mut game, Seat::First);
    p.deck.clear();
    p.deck.push(card);
    put_in_hand(&mut game, Seat::First, &[FIGHTER], 9);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let def = db.get(CardId::new(FIGHTER));
    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].cost(def), 3);
    assert_eq!(p1.pp, 3);
    assert!(game.legal_actions(&db).contains(&Action::Play { hand: 0 }));
}

// (card:10623110)：相手フォロワー1体を破壊。強化するとPPを3回復し、(card:10621110) を手札に加える。
#[test]
fn fierce_tactician_destroys_and_enhance_recovers_pp() {
    let db = card_db();

    // 1. 4 PPでは強化しない。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[FIERCE_TACTICIAN], 4);
        common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
            10,
            DRAGON_FOLLOWER,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        )];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board.len(), 0);
        let p1 = game.player(Seat::First);
        assert_eq!(p1.pp, 0);
        assert_eq!(p1.hand.len(), 0);
    }

    // 2. 6 PPでは強化する。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[FIERCE_TACTICIAN], 6);
        common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
            10,
            DRAGON_FOLLOWER,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        )];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board.len(), 0);
        let p1 = game.player(Seat::First);
        assert_eq!(p1.pp, 3); // 6消費して3回復。
        assert_eq!(p1.hand.len(), 1);
        assert_eq!(p1.hand[0].card(), CardId::new(VALIANT_SOLDIER));
    }
}

#[test]
fn surging_first_mate_fanfare_evolve_and_super_evolve_adds_zero_cost_cards() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 5;
    p1.max_pp = 5;
    p1.turns_taken = 7;
    p1.sep = 2;
    p1.hand = vec![common::make_hand_card(100, SURGING_FIRST_MATE)];
    common::player_mut(&mut game, Seat::Second).board = vec![
        common::make_unit_with_tribes(
            20,
            KNIGHT,
            CardKind::Follower,
            2,
            3,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
        common::make_unit_with_tribes(
            21,
            KNIGHT,
            CardKind::Follower,
            2,
            4,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
    ];

    // 【ファンファーレ】で選んだ相手のフォロワーに3ダメージを与え、(card:90021210) を出す。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(game.player(Seat::Second).board.len(), 1);
    assert_eq!(game.player(Seat::First).board.len(), 2);
    assert_eq!(
        game.player(Seat::First).board[1].card,
        CardId::new(PIRATE_FLAG)
    );

    // 超進化で【進化時】（選んだ相手のフォロワーに3ダメージ、【守護】の(card:90021210) を出す）が働く。
    // あわせて【超進化時】（(card:90021310) と(card:90021340) をコスト0で手札に加える）も働く。
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board[0].life, 1);
    assert_eq!(game.player(Seat::First).board.len(), 3);
    assert_eq!(
        game.player(Seat::First).board[2].card,
        CardId::new(PIRATE_FLAG)
    );

    let hand = &game.player(Seat::First).hand;
    assert_eq!(hand.len(), 2);
    assert_eq!(hand[0].card(), CardId::new(GOLDEN_SWORD));
    assert_eq!(hand[1].card(), CardId::new(GOLDEN_NECKLACE));
    assert_eq!(hand[0].cost(db.get(hand[0].card())), 0);
    assert_eq!(hand[1].cost(db.get(hand[1].card())), 0);
}
