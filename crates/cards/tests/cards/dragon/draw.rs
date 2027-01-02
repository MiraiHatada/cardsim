//! カードを引く。

use super::*;
use crate::common;
use cardsim_core::{ReserveCard, ViewEvent};

// (card:10241120) は【覚醒】なら【ファンファーレ】で1枚引き、【突進】を持つ。
#[test]
fn ivory_dragon_fanfare_overflow() {
    let db = card_db();

    // 1. PP最大値6（【覚醒】でない）: 引かない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 1;
        p1.max_pp = 6;
        let deck_len = p1.deck.len();
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, IVORY_DRAGON));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.hand.len(), 0);
        assert_eq!(p1.deck.len(), deck_len);
        assert!(p1.board[0].keywords.contains(Keywords::RUSH));
    }

    // 2. PP最大値7（【覚醒】）: 1枚引く
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 1;
        p1.max_pp = 7;
        let deck_len = p1.deck.len();
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, IVORY_DRAGON));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.hand.len(), 1);
        assert_eq!(p1.deck.len(), deck_len - 1);
    }
}

// (card:10142310) は2枚引き、【覚醒】ならリーダーを2回復。
#[test]
fn glorious_strings_draws_two_and_heals_when_overflow() {
    let db = card_db();

    // 1. PP最大値6: 2枚引き、回復しない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 3;
        p1.max_pp = 6;
        p1.life = 15;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10142310));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.hand.len(), 2);
        assert_eq!(p1.life, 15);
    }

    // 2. PP最大値7: 2枚引き、2回復
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 3;
        p1.max_pp = 7;
        p1.life = 15;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10142310));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.hand.len(), 2);
        assert_eq!(p1.life, 17);
    }
}

// 《文面:10042310》
#[test]
fn dragon_oracle_raises_max_pp_and_draws_at_ten() {
    let db = card_db();

    // 1. PP最大値5から6に上がり、引かない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 5;
        p1.max_pp = 5;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10042310));
        let deck_before = p1.deck.len();

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.max_pp, 6);
        assert_eq!(p1.hand.len(), 0); // 1枚プレイ、0枚引く
        assert_eq!(p1.deck.len(), deck_before);
    }

    // 2. PP最大値9から10に上がり、1枚引く
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 9;
        p1.max_pp = 9;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10042310));
        let deck_before = p1.deck.len();

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.max_pp, 10);
        assert_eq!(p1.hand.len(), 1); // 1枚プレイ、1枚引く
        assert_eq!(p1.deck.len(), deck_before - 1);
    }
}

// (card:10341110) はダメージを受けて生き残った場合は、自分のターンにだけドラゴン・フォロワーを1枚引く。
#[test]
fn contempt_affirmer_draws_only_on_its_own_turn() {
    let db = common::card_db();

    // 自分のターン: ドラゴン・フォロワーを引く（ニュートラルは引かない）。
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![follower(600, 10341110, 2, 2)];
    let mut deck: Vec<cardsim_core::ReserveCard> = Vec::new();
    for _ in 0..5 {
        deck.extend(common::deck_cards(&mut g, 10101110, 1)); // ニュートラル・フォロワー
        deck.extend(common::deck_cards(&mut g, PHILRAIN, 1)); // ドラゴン・フォロワー
    }
    common::player_mut(&mut g, Seat::First).deck = deck.into();
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 9)];
    attack(&db, &mut g, 0, Target::Follower(0));
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![PHILRAIN],
        "draws a dragon follower"
    );

    // 相手のターン: 働かない。
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![follower(600, 10341110, 2, 2)];
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 1)];
    g.step(&db, Action::EndTurn).unwrap();
    attack(&db, &mut g, 0, Target::Follower(0));
    assert!(hand_ids(&g, Seat::First).is_empty(), "own turn only");
}

#[test]
fn princess_draws_two_with_a_super_evolved_ally() {
    let db = card_db();
    for (evo, drawn) in [(Evolution::SuperEvolved, 2), (Evolution::Evolved, 0)] {
        let mut game = common::init_game(&db);
        let mut u = unit(&db, 1, QUICKBLADER);
        u.evolution = evo;
        common::player_mut(&mut game, Seat::First).board = vec![u];
        play(&db, &mut game, Seat::First, PRINCESS, 10);
        assert_eq!(game.player(Seat::First).hand.len(), drawn, "{evo:?}");
    }
}

// (card:10241310) は【覚醒】ならデッキからこのカードと同じカードを1枚引く。
#[test]
fn orca_call_draws_a_copy_when_overflow() {
    let db = card_db();
    for (pp, drawn) in [(6, 0), (7, 1)] {
        let mut game = common::init_game(&db);
        common::set_deck(&mut game, Seat::First, &[10241310, 10021110, 10021110]);
        play(&db, &mut game, Seat::First, ORCA_CALL, pp);
        let me = game.player(Seat::First);
        assert_eq!(me.board[0].card, ORCA);
        let copies = me
            .hand
            .iter()
            .filter(|h| h.card() == CardId::new(10241310))
            .count();
        assert_eq!(copies, drawn, "pp {pp}");
    }
}

/// 《文面:10443310》
#[test]
fn primal_absorption_banishes_and_takes_the_same_name() {
    use cardsim_core::{Action, Pick, Seat};
    let db = card_db();
    let mut game = setup(&db, &[10443310], 10);
    enemy_follower(&mut game, 1, 2, cardsim_core::Keywords::NONE);
    let card = game.player(Seat::Second).board[0].card;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(game.player(Seat::Second).board.is_empty());
    assert!(
        game.player(Seat::Second)
            .tally
            .destroyed_followers
            .is_empty()
    );
    assert_eq!(game.player(Seat::First).hand[0].card(), card);
}

/// 《文面:10741310》
#[test]
fn bored_gaze_transforms_copies_in_hand_and_deck() {
    use cardsim_core::{Action, Seat};
    let db = card_db();
    let (gaze, nap) = (10741310, 10742310);
    let mut game = setup(&db, &[gaze, gaze], 5);
    common::set_deck(&mut game, Seat::First, &[gaze, common::QUICKBLADER]);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.max_pp, 6);
    assert_eq!(me.hand[0].card().raw(), nap);
    // デッキの(card:10741310) も(card:10742310) になり、ほかのカードは変わらない。
    let deck: Vec<u32> = me.deck.iter().map(|c| c.card().raw()).collect();
    assert_eq!(deck, vec![nap, common::QUICKBLADER]);
}

/// (card:10741310) の変身は公開の出来事1つで、変身した枚数は持ち主だけが知る。
/// 観測者の候補は、枚数を知らなくても、手札とデッキのこのカードをすべて(card:10742310) にする。
#[test]
fn bored_gaze_hides_the_count_and_the_candidate_transforms_every_copy() {
    use cardsim_belief::{KnownList, PlayerKnowledge, generate, open_decklist};
    use cardsim_core::{Action, CardId, Event, Game, Phase, Seat};
    let db = card_db();
    let (gaze, nap) = (CardId::new(10741310), CardId::new(10742310));
    let filler = CardId::new(10021110);
    let mut first: Vec<CardId> = vec![gaze; 3];
    first.extend(std::iter::repeat_n(filler, 37));
    // 手札を書き換えると封と食い違うので、初手に来る seed を探す。
    let (mut game, hand) = (0..200)
        .find_map(|seed| {
            let mut game = Game::new(&db, [first.clone(), vec![filler; 40]], seed).unwrap();
            while let Phase::Mulligan(_) = game.phase {
                game.step(&db, Action::Mulligan { swap: 0 }).unwrap();
            }
            let hand = game
                .player(Seat::First)
                .hand
                .iter()
                .position(|h| h.card() == gaze)?;
            Some((game, hand))
        })
        .expect("a seed with the card in the opening hand");
    let p = common::player_mut(&mut game, Seat::First);
    p.pp = 4;
    p.max_pp = 4;
    game.step(&db, Action::Play { hand }).unwrap();
    let events: Vec<&Event> = game
        .trace()
        .unwrap()
        .events()
        .filter(|e| matches!(e, Event::TransformKind { .. }))
        .collect();
    assert_eq!(events.len(), 1, "one event whatever the count");
    game.step(&db, Action::EndTurn).unwrap();

    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).unwrap();
    let prior = KnownList::new(open_decklist(&game, Seat::Second).unwrap());
    for seed in 0..10 {
        let candidate = generate(&db, &knowledge, &prior, seed).unwrap().game;
        let p = candidate.player(Seat::First);
        let cards: Vec<CardId> = p
            .hand
            .iter()
            .chain(p.deck.iter())
            .map(ReserveCard::card)
            .collect();
        assert!(!cards.contains(&gaze), "seed {seed}");
        assert_eq!(
            cards.iter().filter(|&&c| c == nap).count(),
            2,
            "seed {seed}"
        );
    }
}

/// (card:10741310) の変身の個体は持ち主だけが知る。変身後のカードを出した後も、相手の候補は検査を通る。
#[test]
fn bored_gaze_ids_stay_with_the_owner_and_candidates_survive_the_reveal() {
    use cardsim_belief::{
        KnowledgeEvent, KnownList, PlayerKnowledge, Reveal, check, generate, open_decklist,
    };
    use cardsim_core::{Action, CardId, Game, Phase, Seat};
    let db = card_db();
    let (gaze, nap) = (CardId::new(10741310), CardId::new(10742310));
    let filler = CardId::new(10021110);
    let mut first: Vec<CardId> = vec![gaze; 3];
    first.extend(std::iter::repeat_n(filler, 37));
    // 手札を書き換えると封と食い違うので、初手に2枚来る seed を探す。
    let mut game = (0..4000)
        .find_map(|seed| {
            let mut game = Game::new(&db, [first.clone(), vec![filler; 40]], seed).unwrap();
            while let Phase::Mulligan(_) = game.phase {
                game.step(&db, Action::Mulligan { swap: 0 }).unwrap();
            }
            let held = game
                .player(Seat::First)
                .hand
                .iter()
                .filter(|h| h.card() == gaze)
                .count();
            (held >= 2).then_some(game)
        })
        .expect("a seed with two copies in the opening hand");
    let p = common::player_mut(&mut game, Seat::First);
    p.pp = 7;
    p.max_pp = 7;
    let at = |game: &Game, card| {
        game.player(Seat::First)
            .hand
            .iter()
            .position(|h| h.card() == card)
            .expect("the card is in the hand")
    };
    game.step(
        &db,
        Action::Play {
            hand: at(&game, gaze),
        },
    )
    .unwrap();

    let ids_known = |seat| {
        PlayerKnowledge::observe(&game, seat)
            .unwrap()
            .events()
            .iter()
            .find_map(|e| match e {
                KnowledgeEvent::TransformKind { ids, .. } => Some(matches!(ids, Reveal::Known(_))),
                _ => None,
            })
            .expect("the event is public")
    };
    assert!(ids_known(Seat::First));

    game.step(
        &db,
        Action::Play {
            hand: at(&game, nap),
        },
    )
    .unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    let knowledge = PlayerKnowledge::observe(&game, Seat::Second).unwrap();
    assert!(knowledge.events().iter().any(|e| matches!(
        e,
        KnowledgeEvent::TransformKind {
            ids: Reveal::Hidden,
            ..
        }
    )));
    let prior = KnownList::new(open_decklist(&game, Seat::Second).unwrap());
    for seed in 0..20 {
        let candidate = generate(&db, &knowledge, &prior, seed).unwrap();
        let report = check(&db, &knowledge, &candidate.hypothesis);
        assert!(report.passed(), "seed {seed}: {report:?}");
    }
}

// (card:11142120) の【ファンファーレ】は【覚醒】のときだけ1枚引く。
#[test]
fn zell_mistralreader_draws_only_in_overflow() {
    let db = card_db();
    for (pp, drawn) in [(6, 0), (7, 1)] {
        let mut g = setup(&db, &[], pp);
        play(&db, &mut g, Seat::First, ZELL_MISTRAL, pp);
        assert_eq!(g.player(Seat::First).hand.len(), drawn, "max PP {pp}");
    }
}

/// 《文面:10843310》
///
/// デッキに加えて引くので枚数は戻るが、増えたことは出来事として残る [rule:visible.counts]。
#[test]
fn foxfire_tells_the_deck_grew_before_it_draws() {
    let db = card_db();
    let mut game = setup(&db, &[FOXFIRE], 7);
    let deck_len = game.player(Seat::First).deck.len();

    let mut moments = game
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the spell is playable");
    moments.extend(
        game.step_recording(&db, Action::Choose(Pick::EnemyLeader))
            .expect("the enemy leader is a target"),
    );

    let deck: Vec<(Option<i32>, usize)> = moments
        .iter()
        .filter_map(|m| {
            let amount = match m.event {
                ViewEvent::DeckCountChanged {
                    seat: Seat::First,
                    amount,
                } => Some(amount),
                ViewEvent::Drawn {
                    seat: Seat::First, ..
                } => None,
                _ => return None,
            };
            Some((amount, m.game.player(Seat::First).deck.len()))
        })
        .collect();
    assert_eq!(deck, [(Some(1), deck_len + 1), (None, deck_len)]);
}
