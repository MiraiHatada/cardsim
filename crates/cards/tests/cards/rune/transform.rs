//! 変身：場・手札・デッキのカードが別のカードになる効果。

use super::*;
use crate::common;
use cardsim_core::Target;
use std::collections::BTreeSet;

// (card:10534120) の【進化時】は、他のフォロワー1枚を対象に変身させる。
// 自分の場と相手の場のフォロワーが候補で、進化したフォロワー自身は選べない [rule:transform.state-not-kept]。
#[test]
fn ara_evolve_transforms_any_other_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![ARA], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![unit(9001, QUICKBLADER, 1, 1, Keywords::NONE, 1)];
        me.turns_taken = 5;
        me.ep = 2;
    }
    let slot = hand_index(&g, ARA);
    step(&mut g, &db, Action::Play { hand: slot });
    assert_eq!(
        g.phase,
        Phase::Main(Seat::First),
        "the opponent board is empty, so nothing happens"
    );
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(7001, QUICKBLADER, 1, 1, Keywords::NONE, 1)];

    step(&mut g, &db, Action::Evolve { unit: 1 });
    assert_eq!(g.phase, Phase::Choosing(Seat::First));
    assert_eq!(
        g.legal_actions(&db).len(),
        2,
        "own other follower and enemy follower; this one cannot be chosen"
    );
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));

    assert_eq!(
        g.player(Seat::Second).board[0].card,
        CardId::new(VALIANT_FALCON),
        "the enemy follower transforms"
    );
    assert_eq!(
        g.player(Seat::First).board[0].card,
        CardId::new(QUICKBLADER),
        "the unchosen follower stays"
    );
}

// (card:10534120) の【進化時】は、このターンにすでに攻撃した自分のフォロワーも選べる。
// 変身したカードはこのターンに攻撃したかを引き継がない [rule:transform.state-not-kept]。
// (card:90061130) は【疾走】なので、もう一度攻撃できる [rule:transform.rush-attack]。
#[test]
fn ara_can_transform_an_attacked_follower_which_attacks_again() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![ARA], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        let mut attacked = unit(9001, QUICKBLADER, 1, 1, Keywords::NONE, 1);
        attacked.attacks = 1;
        me.board = vec![attacked];
        me.ep = 2;
    }
    let attack_with_first = Action::Attack {
        attacker: 0,
        target: Target::Leader,
    };
    assert!(
        !g.legal_actions(&db).contains(&attack_with_first),
        "the follower has already attacked"
    );
    let slot = hand_index(&g, ARA);
    step(&mut g, &db, Action::Play { hand: slot });
    step(&mut g, &db, Action::Evolve { unit: 1 });
    assert_eq!(g.phase, Phase::Choosing(Seat::First));
    assert!(
        g.legal_actions(&db)
            .contains(&Action::Choose(Pick::Ally(0))),
        "a follower that has attacked can be chosen"
    );
    step(&mut g, &db, Action::Choose(Pick::Ally(0)));

    assert_eq!(
        g.player(Seat::First).board[0].card,
        CardId::new(VALIANT_FALCON)
    );
    assert!(
        g.legal_actions(&db).contains(&attack_with_first),
        "the transformed storm follower can attack again this turn"
    );
}

// デッキのカードを消費せず、デッキ枚数は減らない [rule:transform.deck-copy-no-decrease]。
#[test]
fn magnificent_maika_transforms_into_deck_followers() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![FLOWER], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![
            unit_with_tribes(
                9001,
                CELESTIAL_HAND,
                1,
                1,
                Keywords::NONE,
                1,
                cardsim_core::Tribes::ENCROACHER,
            ),
            unit_with_tribes(
                9002,
                GUARDIAN_GOLEM,
                3,
                3,
                Keywords::NONE,
                1,
                cardsim_core::Tribes::from_id(12),
            ),
        ];
    }
    let deck = g.player(Seat::First).deck.len();
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert!(
        me.board.iter().all(|u| u.card == CardId::new(QUICKBLADER)),
        "transforms into copies of deck followers"
    );
    assert_eq!(
        me.board[0].atk, 1,
        "the new card does not inherit the old stats"
    );
    assert_eq!(me.deck.len(), deck, "the deck does not shrink");
}

/// (card:10533310) はフォロワーごとに変身先を抽選する [rule:transform.deck-copy-independent] 《カードQ&A:10533310》。
/// 2体が同じカードに変身する場合も、別々のカードに変身する場合もある。
#[test]
fn magnificent_maika_draws_independently_for_each_follower() {
    let db = common::card_db();
    let fighter = 10001110; // (card:10001110)
    let goliath = 10001130; // (card:10001130)
    let mut pairs = BTreeSet::new();
    for seed in 0..32u64 {
        let mut g = setup(
            &db,
            &Setup {
                seed,
                ..Setup::main(vec![FLOWER], 10)
            },
        );
        common::player_mut(&mut g, Seat::First).board = vec![
            unit_with_tribes(
                9001,
                CLAY_GOLEM,
                2,
                2,
                Keywords::NONE,
                1,
                cardsim_core::Tribes::from_id(12),
            ),
            unit_with_tribes(
                9002,
                CLAY_GOLEM,
                2,
                2,
                Keywords::NONE,
                1,
                cardsim_core::Tribes::from_id(12),
            ),
        ];
        common::set_deck(&mut g, Seat::First, &[fighter, goliath]);
        step(&mut g, &db, Action::Play { hand: 0 });
        let me = g.player(Seat::First);
        assert_eq!(me.deck.len(), 2, "the deck does not shrink");
        let cards: Vec<u32> = me.board.iter().map(|u| u.card.raw()).collect();
        assert!(
            cards.iter().all(|&c| c == fighter || c == goliath),
            "each follower becomes a copy of a deck follower"
        );
        pairs.insert((cards[0], cards[1]));
    }
    assert_eq!(
        pairs,
        BTreeSet::from([
            (fighter, fighter),
            (fighter, goliath),
            (goliath, fighter),
            (goliath, goliath),
        ]),
        "each follower draws on its own, so all four ordered pairs appear"
    );
}

// デッキにフォロワーが無ければ変身しない [rule:transform.deck-copy-none]。
#[test]
fn magnificent_maika_does_nothing_without_deck_followers() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![FLOWER], 10));
    {
        let deck = common::deck_cards(&mut g, WISDOM, 10);
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![unit_with_tribes(
            9001,
            CELESTIAL_HAND,
            1,
            1,
            Keywords::NONE,
            1,
            cardsim_core::Tribes::ENCROACHER,
        )];
        me.deck = deck.into();
    }
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(
        g.player(Seat::First).board[0].card,
        CardId::new(CELESTIAL_HAND),
        "no follower in the deck, so it does not transform"
    );
}

// 変身では「場に出たとき」の能力は働かない [rule:transform.no-enter] 《FAQ:0b04ud-9ak》。
// (card:10534112) は、変身した(card:10534110) には働かない。
#[test]
fn transformed_rinkle_does_not_fire_the_rinkle_crest() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup {
            deck: RINKLE,
            ..Setup::main(vec![RINKLE, FLOWER], 10)
        },
    );
    let slot = hand_index(&g, RINKLE);
    step(&mut g, &db, Action::Play { hand: slot });
    assert_eq!(g.player(Seat::Second).life, 20);

    let slot = hand_index(&g, FLOWER);

    step(&mut g, &db, Action::Play { hand: slot });
    assert_eq!(g.player(Seat::First).board[0].card, CardId::new(RINKLE));
    assert_eq!(
        (g.player(Seat::Second).life, g.player(Seat::Second).max_life),
        (20, 20),
        "transform is not entering, so the crest does not work"
    );
}

/// 《文面:10133310》
/// Xが5以上で手札で変身し、4以下なら変身しない。
#[test]
fn homework_becomes_the_grown_version_at_five_spellboosts() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![HOMEWORK, WISDOM], 3, 10));
    common::player_mut(&mut g, Seat::First).hand[0]
        .state_mut()
        .spellboosts = 5;
    step(&mut g, &db, Action::Play { hand: 1 }); // (card:10031310) で1回ブーストされてX＝6
    assert!(
        hand_ids(&g, Seat::First).contains(&GROWN_DESU),
        "transforms into the grown version"
    );

    let mut g = setup(&db, &Setup::evolve(vec![HOMEWORK, WISDOM], 3, 10));
    common::player_mut(&mut g, Seat::First).hand[0]
        .state_mut()
        .spellboosts = 3;
    step(&mut g, &db, Action::Play { hand: 1 }); // X＝4なので変身しない
    let hand = hand_ids(&g, Seat::First);
    assert!(hand.contains(&HOMEWORK), "does not transform at 4");
    assert!(!hand.contains(&GROWN_DESU));
}

/// 《文面:10334120》
/// デッキのフォロワーだけが-3、手札のスペルが変身してコスト0。
#[test]
fn world_devourer_leo_lowers_deck_costs_and_transforms_a_hand_spell() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![WORLD_DEVOURER_LEO, WISDOM], 9, 10));
    common::set_deck(&mut g, Seat::First, &[GOLIATH; 40]);
    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    assert!(
        me.deck
            .cards()
            .iter()
            .all(|c| cardsim_core::state::deck_card_cost(c, db.get(c.card())) == 1),
        "a 4-cost follower becomes 1 after -3"
    );
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![FALSE_PROOF],
        "the spell transforms"
    );
    assert_eq!(hand_cost(&db, &g, FALSE_PROOF), 0, "cost 0 until turn end");
}

/// Xが4の(card:10133310) を手札に置き、(card:10134310) をプレイする。
/// 【スペルブースト時】の能力は手札にある間に処理待ちに入り、スペルの効果でデッキへ戻った後に働く [rule:in-hand.held-at-resolve]。
/// 引き直した5枚に含まれなければデッキ内で(card:90033310) に変身する。
/// 変身後の個体IDは持ち主だけが知り、相手の知識には変身の出来事も現れない。
#[test]
fn homework_returned_to_the_deck_transforms_there() {
    let db = common::card_db();
    let mut g = common::build_game(
        &db,
        [common::deck(QUICKBLADER, 40), common::deck(QUICKBLADER, 40)],
        1,
    );
    g.detach_with_seed(1);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.hand = vec![
            ReserveCard::new(InstanceId(1), CardId::new(OVER_DIMENSION)),
            ReserveCard::new(InstanceId(2), CardId::new(HOMEWORK)),
        ];
        me.deck = (0..5)
            .map(|i| ReserveCard::new(InstanceId(100 + i), CardId::new(QUICKBLADER)))
            .collect::<Vec<_>>()
            .into();
        me.board.clear();
        me.max_pp = 10;
        me.pp = 10;
    }
    {
        let op = common::player_mut(&mut g, Seat::Second);
        op.hand.clear();
        op.deck = Vec::new().into();
        op.board.clear();
    }
    g.seal_setup(&db).expect("the setup seals");
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.hand[0].state_mut().cost = cardsim_core::Timed::settled(-8);
        me.hand[1].state_mut().spellboosts = 4;
    }
    let next_id = g.next_instance_id();
    let next_hidden = g.next_hidden_id(Seat::First);
    let filler = || cardsim_core::RandomValue::DeckCard {
        seat: Seat::First,
        card: CardId::new(QUICKBLADER),
        state: None,
    };
    g.give_values(vec![filler(), filler(), filler(), filler(), filler()]);
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 5);
    assert!(
        me.hand.iter().all(|h| h.card() == CardId::new(QUICKBLADER)),
        "the returned card was not drawn again"
    );
    assert_eq!(me.deck.len(), 1);
    let card = &me.deck[0];
    assert_eq!(
        card.card(),
        CardId::new(GROWN_DESU),
        "the queued boost transforms the returned card in the deck"
    );
    assert_eq!(
        *card.state(),
        cardsim_core::ReserveState::default(),
        "the new card does not inherit the old changes"
    );
    assert_eq!(
        card.id,
        InstanceId(next_hidden),
        "the new instance id comes from the hidden range for the owner"
    );
    assert_eq!(
        g.next_instance_id(),
        next_id,
        "the public instance ids do not advance"
    );

    let owner = cardsim_belief::PlayerKnowledge::observe(&g, Seat::First).expect("owner knowledge");
    assert!(owner.events().iter().any(|event| matches!(
        event,
        cardsim_belief::KnowledgeEvent::Transform {
            into: cardsim_belief::Reveal::Known(into),
            ids: cardsim_belief::Reveal::Known(ids),
            ..
        } if *into == CardId::new(GROWN_DESU) && ids == &[card.id]
    )));
    let opponent =
        cardsim_belief::PlayerKnowledge::observe(&g, Seat::Second).expect("opponent knowledge");
    assert!(
        !opponent
            .events()
            .iter()
            .any(|event| matches!(event, cardsim_belief::KnowledgeEvent::Transform { .. })),
        "the deck transform is hidden from the opponent"
    );
    let board = opponent.board();
    assert_eq!(board.players[Seat::First.index()].hand_len, 5);
    assert_eq!(board.players[Seat::First.index()].deck_len, 1);
}
