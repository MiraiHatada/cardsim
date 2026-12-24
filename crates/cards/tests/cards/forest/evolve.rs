//! 進化と、【進化時】の能力。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_core::state::Faith;
use cardsim_core::{Gained, ViewEvent};

// 《文面:10611120》
#[test]
fn paradise_monkey_evolves_at_combo_three() {
    let db = card_db();

    // 【コンボ_3】に届かなければ進化しない。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, PARADISE_MONKEY);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).board[0].evolution, Evolution::None);
    }

    // 【コンボ_3】を満たすと進化する。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 2;
        give_hand(&mut game, Seat::First, PARADISE_MONKEY);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            game.player(Seat::First).board[0].evolution,
            Evolution::Evolved
        );
    }
}

// 《文面:10411120》
#[test]
fn manamaru_evolves_at_turn_end_and_damages() {
    let db = card_db();
    let mut game = setup_game(&db);
    add_unit(
        &mut game,
        Seat::First,
        101,
        MANAMARU,
        CardKind::Follower,
        2,
        1,
        Keywords::NONE,
        Evolution::None,
    );
    add_unit(
        &mut game,
        Seat::Second,
        201,
        QUICKBLADER,
        CardKind::Follower,
        1,
        3,
        Keywords::NONE,
        Evolution::None,
    );
    add_unit(
        &mut game,
        Seat::Second,
        202,
        QUICKBLADER,
        CardKind::Follower,
        1,
        3,
        Keywords::NONE,
        Evolution::None,
    );

    game.step(&db, Action::EndTurn).unwrap();
    let manamaru = &game.player(Seat::First).board[0];
    assert_eq!(manamaru.evolution, Evolution::Evolved);
    assert_eq!(game.player(Seat::Second).board[0].life, 2);
    assert_eq!(game.player(Seat::Second).board[1].life, 2);
}

// 《文面:90011120》
#[test]
fn verdant_fairy_evolves_at_turn_end() {
    let db = card_db();
    let mut game = setup_game(&db);
    add_unit_with_tribes(
        &mut game,
        Seat::First,
        101,
        VERDANT_FAIRY,
        CardKind::Follower,
        1,
        1,
        Keywords::WARD,
        Evolution::None,
        cardsim_core::Tribes::PIXIE,
    );

    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        game.player(Seat::First).board[0].evolution,
        Evolution::Evolved
    );
}

// 効果による進化では【進化時】は働かない [rule:evolve.on-evolve-triggers]。
#[test]
fn heavenly_spear_abyss_evolves_an_unevolved_follower() {
    let db = card_db();
    let mut g = setup_with(&db, &[HEAVENLY_SPEAR_ABYSS], QUICKBLADER, 42);
    common::player_mut(&mut g, Seat::First).board = vec![unit(9001, QUICKBLADER, 1, 1)];
    play(&mut g, &db, HEAVENLY_SPEAR_ABYSS);
    choose(&mut g, &db, Pick::Ally(0));
    let u = &g.player(Seat::First).board[0];
    assert_eq!(
        u.evolution,
        Evolution::Evolved,
        "the unevolved follower evolves"
    );
    assert_eq!((u.atk, u.life), (3, 3), "+2/+2 from evolving");

    // 進化前のフォロワーがいなければ、このスペルはプレイできない。
    let mut g = setup_with(&db, &[HEAVENLY_SPEAR_ABYSS], QUICKBLADER, 42);
    {
        let me = common::player_mut(&mut g, Seat::First);
        let mut u = unit(9001, QUICKBLADER, 1, 1);
        u.evolution = Evolution::Evolved;
        me.board = vec![u];
    }
    assert!(
        !g.legal_actions(&db).contains(&Action::Play { hand: 0 }),
        "a spell with no target cannot be played"
    );
}

// 《文面:11011310》
#[test]
fn natures_rebirth_summons_an_evolved_fairy_and_three_with_enhance() {
    let db = card_db();

    // PPが3なら1枚だけ出て、それが進化する。
    {
        let mut game = setup_game(&db);
        let me = common::player_mut(&mut game, Seat::First);
        me.pp = 3;
        me.max_pp = 3;
        give_hand(&mut game, Seat::First, NATURES_REBIRTH);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let board = &game.player(Seat::First).board;
        assert_eq!(board.len(), 1);
        assert_eq!(board[0].card, CardId::new(FAIRY));
        assert_eq!(board[0].evolution, Evolution::Evolved);
    }

    // 【エンハンス_6】なら3枚出て、3枚とも進化する。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, NATURES_REBIRTH);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let board = &game.player(Seat::First).board;
        assert_eq!(board.len(), 3);
        assert!(
            board.iter().all(|u| u.card == CardId::new(FAIRY)),
            "three fairies"
        );
        assert!(
            board.iter().all(|u| u.evolution == Evolution::Evolved),
            "all three evolve"
        );
    }
}

// 実機：(card:10613110) がいる場で(card:10114110) をプレイし、EPで進化させる。
// (card:90011110) 3体が場に出てから、手札の(card:10612310) のコストが1下がり、側近が1回復する。
// 最後にクレストがその3体に【疾走】を与える [rule:evolve.ally-evolved-order] [rule:resolve.queue-order]。
#[test]
fn aria_evolve_summons_fairies_then_hand_board_and_crest_work_in_order() {
    let db = card_db();
    let mut g = setup_hand(&db, &[ARIA, FLOWER_DEDICATION], 10);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.life = 15;
        me.board = vec![unit(9001, ATTENDANT, 5, 5)];
    }
    play(&mut g, &db, ARIA);
    let moments = g
        .step_recording(&db, Action::Evolve { unit: 1 })
        .expect("aria evolves");
    assert_eq!(
        common::event_trace(&moments),
        vec![
            format!("evolved {ARIA} super=false"),
            format!("entered First {FAIRY}"),
            format!("entered First {FAIRY}"),
            format!("entered First {FAIRY}"),
            format!("fired First {FLOWER_DEDICATION}"),
            format!("fired First {ATTENDANT}"),
            "healed First 1".to_string(),
            format!("fired First {ARIA_CREST}"),
            format!("keywords changed {FAIRY}"),
            format!("fired First {ARIA_CREST}"),
            format!("keywords changed {FAIRY}"),
            format!("fired First {ARIA_CREST}"),
            format!("keywords changed {FAIRY}"),
        ],
        "the fairies enter first, then the hand cost, the attendant heal, and the crest storm"
    );
    let me = g.player(Seat::First);
    assert_eq!(me.life, 16);
    assert_eq!(cost_of(&g, &db, FLOWER_DEDICATION), 4);
    for fairy in me.board.iter().filter(|u| u.card == CardId::new(FAIRY)) {
        assert!(fairy.keywords.contains(Keywords::STORM));
    }
}

// 《文面:10612310》
// 《文面:10614120》
// 《文面:10613110》
// 進化の後は、手札、信仰、場のカードの順 [rule:evolve.ally-evolved-order] [rule:in-hand.evolve]。
#[test]
fn hand_faith_and_board_work_in_that_order_after_an_evolve() {
    let db = card_db();
    let mut g = setup_game(&db);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.life = 15;
        me.board = vec![unit(9001, ATTENDANT, 5, 5), unit(9002, QUICKBLADER, 1, 1)];
        me.hand = vec![common::make_hand_card(9003, FLOWER_DEDICATION)];
        me.leader_area.faiths = vec![Faith {
            source: CardId::new(SASANID),
            value: 0,
            granted: vec![Gained::Text(CardId::new(SASANID), 1)],
        }];
    }
    let moments = g
        .step_recording(&db, Action::Evolve { unit: 1 })
        .expect("the follower evolves");
    let fired: Vec<u32> = moments
        .iter()
        .filter_map(|m| match m.event {
            ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![FLOWER_DEDICATION, SASANID, ATTENDANT],
        "the hand card, the faith, then the board card"
    );
    assert_eq!(g.player(Seat::First).life, 16, "the attendant heals");
    assert_eq!(g.player(Seat::Second).life, 19, "the faith damages");
    assert_eq!(
        cost_of(&g, &db, FLOWER_DEDICATION),
        4,
        "the hand card's cost falls"
    );
}

/// 超進化では、超進化した側の手札・信仰・場の能力を処理してから相手の手札の能力を処理する [rule:evolve.ally-evolved-order]。
/// 手札の「自分のフォロワーが進化したとき」の能力は超進化でも働く [rule:in-hand.evolve]。
#[test]
fn opponent_hand_works_after_all_own_stages_of_a_super_evolve() {
    let db = card_db();
    let mut g = setup_game(&db);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.life = 15;
        me.board = vec![unit(9001, ATTENDANT, 5, 5), unit(9002, QUICKBLADER, 1, 1)];
        me.hand = vec![common::make_hand_card(9003, FLOWER_DEDICATION)];
        me.leader_area.faiths = vec![Faith {
            source: CardId::new(SASANID),
            value: 0,
            granted: vec![Gained::Text(CardId::new(SASANID), 1)],
        }];
    }
    // 《文面:10303110》
    const COURAGEOUS_FULFILLED: u32 = 10303110;
    common::player_mut(&mut g, Seat::Second).hand =
        vec![common::make_hand_card(9100, COURAGEOUS_FULFILLED)];
    let moments = g
        .step_recording(&db, Action::SuperEvolve { unit: 1 })
        .expect("the follower super evolves");
    let fired: Vec<u32> = moments
        .iter()
        .filter_map(|m| match m.event {
            ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![FLOWER_DEDICATION, SASANID, ATTENDANT, COURAGEOUS_FULFILLED],
        "the own hand, faith, and board stages run before the enemy hand"
    );
    assert!(
        g.player(Seat::Second).hand[0]
            .state()
            .keywords
            .contains(Keywords::STORM),
        "the enemy hand card gained storm"
    );
    assert_eq!(g.player(Seat::First).life, 16, "the attendant heals");
    assert_eq!(g.player(Seat::Second).life, 19, "1 from the faith");
}

// 《文面:10514110》
// 「それ」は同じ超進化の【進化時】で加えたコピー [rule:referent.evolve-and-super]。
// 通常の進化でコピーのコストが下がらないことは hand.rs で確かめている。
#[test]
fn lholesforce_super_evolve_discounts_the_six_copies() {
    let db = card_db();
    let mut game = setup_game(&db);
    let opp_deck = vec![
        common::deck_card(&mut game, GENTLE_TRENT),
        common::deck_card(&mut game, STRAY_BEASTMAN),
        common::deck_card(&mut game, GOBLIN),
        common::deck_card(&mut game, ALFHEIM),
        common::deck_card(&mut game, QUICKBLADER),
        common::deck_card(&mut game, TIA),
    ];
    let opp = common::player_mut(&mut game, Seat::Second);
    opp.deck = opp_deck.into();
    let opp_deck_len = opp.deck.len();
    give_hand(&mut game, Seat::First, LHOLESFORCE);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

    let me = game.player(Seat::First);
    assert_eq!(me.hand.len(), 6, "six copies replace the discarded hand");
    let mut copied: Vec<u32> = me.hand.iter().map(|h| h.card().raw()).collect();
    copied.sort_unstable();
    let mut dealt = vec![
        GENTLE_TRENT,
        STRAY_BEASTMAN,
        GOBLIN,
        ALFHEIM,
        QUICKBLADER,
        TIA,
    ];
    dealt.sort_unstable();
    assert_eq!(copied, dealt, "the copies come from the enemy deck");
    for h in &me.hand {
        let def = db.get(h.card());
        assert_eq!(
            h.cost(def),
            def.cost - 1,
            "the super evolve discounts each copy by 1"
        );
    }
    assert_eq!(
        game.player(Seat::Second).deck.len(),
        opp_deck_len,
        "copying does not take the cards"
    );
}

// 《文面:11114110》
//
// 《文面:11114112》
// SEPを使った超進化では【進化時】も働く [rule:evolve.on-evolve-triggers]。
#[test]
fn illumination_smith_rayne_gains_and_hurries_her_crest() {
    let db = card_db();
    let has_storm = |g: &cardsim_core::Game, i: usize| {
        g.player(Seat::First).board[i]
            .keywords
            .contains(cardsim_core::Keywords::STORM)
    };

    // 進化ではクレストを持ち、次から数えて自分の2回目のターン開始時に【ラストワード】が働く。
    let mut g = setup_hand(&db, &[11114110], 4);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(board_cards(&g, Seat::First), [11114110, 90001120]);
    assert_eq!(stats(&g, Seat::First)[1], (3, 3));
    step(&mut g, &db, Action::Evolve { unit: 0 });
    assert!(has_crest(&g, 11114112));
    for _ in 0..4 {
        step(&mut g, &db, Action::EndTurn);
    }
    assert!(!has_crest(&g, 11114112));
    assert_eq!(board_cards(&g, Seat::First), [11114110, 90001120, 90001120]);
    assert_eq!(stats(&g, Seat::First)[2], (3, 3));
    assert!(has_storm(&g, 2) && !has_storm(&g, 1));

    // 超進化では持ったクレストのカウントがすぐに0になる。
    let mut g = setup_game(&db);
    give_hand(&mut g, Seat::First, 11114110);
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    assert!(!has_crest(&g, 11114112));
    assert_eq!(board_cards(&g, Seat::First), [11114110, 90001120, 90001120]);
    assert!(has_storm(&g, 2));
}
