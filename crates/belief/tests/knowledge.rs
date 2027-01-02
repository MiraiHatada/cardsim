//! 観測者の知識：射影と公開の盤面。

use cardsim_belief::{
    CheckKind, Hypothesis, KnowledgeError, KnowledgeEvent, KnowledgeSource, OpponentHidden,
    PlayerKnowledge, PublicBoard, Reveal, check, project,
};
use cardsim_core::{
    Ability, Action, BoardLoss, CardDb, CardDef, CardFilter, CardId, CardKind, ChoiceFilter, Cond,
    Effect, Event, Evolution, EvolutionKind, EvolutionMethod, FusionFilter, Game, GroupRef,
    HandOrigin, HandPublic, Held, InstanceId, Keywords, Latent, LeaveTo, Narrow, Phase, Pick,
    RandomClass, ReserveCard, ReserveMutation, ReserveZone, Seat, SeatSet, Selector, Timed, Trace,
    Tribes, Trigger, TurnSide, Unit, Watch, Zone,
};

mod common;
use common::{
    ADDED_TOKEN, BANISH_HAND_SPELL, BLANK_SPELL, BOARD_GRANT_SPELL, BOOST_SPELL,
    CHOOSE_BUFF_FOLLOWER, CHOOSE_TRANSFORM_FOLLOWER, CLUE_AMULET, COPY_DECK_SPELL, COPY_HAND_SPELL,
    DEDUPE_SPELL, DISCARD_CLUE_SPELL, DISCOUNT_FOLLOWER, DRAW_SPELL, FAT, FUSE_SPELL,
    GROWING_SPELL, GROWN_TOKEN, HAND_GRANT_SPELL, HAND_KEYWORD_SPELL, HAND_LOSE_WORDS_SPELL,
    HAND_OTHER_GRANT_SPELL, HEAVY, KIND_TRANSFORM_SPELL, LAST_WORDS_FOLLOWER, PICK_SPELL,
    PRIVATE_OPTION_SPELL, PUBLIC_OPTION_SPELL, RANDOM_FOLLOWERS_SPELL, RANDOM_PICK_SPELL,
    SUMMON_SPELL, ZONE_TRANSFORM_SPELL, choose_hand, db, end_turn, end_turn_with, fuse, hand_index,
    play, play_with, world,
};

/// 後攻が `first`・`second` の順に手札のフォロワーへテキストを付与してから場に出す。
/// `board_grant` が真なら場でテキストを追加する。
fn granted_hand_game(db: &CardDb, first: u32, second: u32, board_grant: bool) -> Game {
    let mut hand = vec![first, second, FAT, HEAVY];
    if board_grant {
        hand.push(BOARD_GRANT_SPELL);
    }
    let mut game = world(db, &[1, 2, 3], &[1; 6], &hand, &[3, 3, 3], 1);
    end_turn(&mut game, db);
    play(&mut game, db, Seat::Second, first);
    let index = hand_index(&game, Seat::Second, FAT);
    choose_hand(&mut game, db, index);
    play(&mut game, db, Seat::Second, second);
    let index = hand_index(&game, Seat::Second, FAT);
    choose_hand(&mut game, db, index);
    play(&mut game, db, Seat::Second, FAT);
    if board_grant {
        play(&mut game, db, Seat::Second, BOARD_GRANT_SPELL);
        game.step(db, Action::Choose(Pick::Ally(0)))
            .expect("choose the follower");
    }
    game
}

/// 手札で付与されたテキストは、カードが場に出ると【ラストワード】以外も相手に見える [rule:copy.steal-reveals]。
#[test]
fn all_hand_granted_texts_are_visible_on_the_board() {
    let db = db();
    let game = granted_hand_game(&db, HAND_OTHER_GRANT_SPELL, HAND_GRANT_SPELL, false);
    let unit = &game.player(Seat::Second).board[0];
    let expected = vec![
        (CardId::new(HAND_OTHER_GRANT_SPELL), 1),
        (CardId::new(HAND_GRANT_SPELL), 1),
    ];
    assert_eq!(unit.granted, expected);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let public = &knowledge.board().players[Seat::Second.index()].board[0];
    assert_eq!(public.granted, expected, "every hand text is visible");
    assert_eq!(public.hand_granted, 2);
}

/// 登場時の公開の付与には手札で与えられたテキストだけが並び、場での付与は混ざらない [rule:copy.steal-reveals]。
#[test]
fn a_play_entry_shows_only_the_hand_granted_texts_at_entry() {
    let db = db();
    let game = granted_hand_game(&db, HAND_OTHER_GRANT_SPELL, HAND_GRANT_SPELL, true);
    let hand_granted = vec![
        (CardId::new(HAND_OTHER_GRANT_SPELL), 1),
        (CardId::new(HAND_GRANT_SPELL), 1),
    ];
    assert_eq!(game.player(Seat::Second).board[0].granted.len(), 3);
    for observer in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, observer).expect("knowledge");
        let entries: Vec<_> = knowledge
            .events()
            .iter()
            .filter_map(|event| match event {
                KnowledgeEvent::Leave {
                    seat: Seat::Second,
                    to: LeaveTo::Played,
                    played: Some(play),
                    ..
                } => play.entry.clone(),
                _ => None,
            })
            .collect();
        assert_eq!(entries.len(), 1, "{observer:?}: one follower enters");
        assert_eq!(entries[0].granted, hand_granted, "{observer:?}");
    }
}

/// 公開の盤面からユニットを復元しても、手札と場での付与順は保たれる [rule:text.granted-after-printed]。
#[test]
fn the_granted_order_round_trips_through_the_public_board() {
    let db = db();
    for (first, second) in [
        (HAND_OTHER_GRANT_SPELL, HAND_GRANT_SPELL),
        (HAND_GRANT_SPELL, HAND_OTHER_GRANT_SPELL),
    ] {
        let game = granted_hand_game(&db, first, second, true);
        let original = &game.player(Seat::Second).board[0];
        assert_eq!(original.granted.len(), 3);
        assert_eq!(original.hand_granted, 2);
        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        let public = &knowledge.board().players[Seat::Second.index()].board[0];
        assert_eq!(public.granted, original.granted);
        assert_eq!(public.hand_granted, 2);
        let hidden = OpponentHidden::from_truth(&game, Seat::First);
        let assembled = knowledge
            .board()
            .assemble(Seat::First, knowledge.own(), &hidden, 0);
        let restored = &assembled.player(Seat::Second).board[0];
        assert_eq!(restored.granted, original.granted);
        assert_eq!(restored.hand_granted, original.hand_granted);
        assert_eq!(
            restored.last_words(&db).collect::<Vec<_>>(),
            original.last_words(&db).collect::<Vec<_>>()
        );
        assert_eq!(
            restored.abilities(&db).collect::<Vec<_>>(),
            original.abilities(&db).collect::<Vec<_>>()
        );
    }
}

/// 手札で失った能力は相手の知識に出ない [rule:copy.steal-reveals]。
#[test]
fn an_ability_lost_in_the_hand_stays_hidden_from_the_opponent() {
    let db = db();
    let hand = [HAND_LOSE_WORDS_SPELL, LAST_WORDS_FOLLOWER, FAT];
    let mut a = world(&db, &[], &[1; 6], &hand, &[3, 3, 3], 1);
    let mut b = world(&db, &[], &[1; 6], &hand, &[3, 3, 3], 1);
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
        play(game, &db, Seat::Second, HAND_LOSE_WORDS_SPELL);
    }
    let target = hand_index(&a, Seat::Second, LAST_WORDS_FOLLOWER);
    choose_hand(&mut a, &db, target);
    let other = hand_index(&b, Seat::Second, FAT);
    choose_hand(&mut b, &db, other);
    for game in [&mut a, &mut b] {
        play(game, &db, Seat::Second, LAST_WORDS_FOLLOWER);
    }
    assert!(a.player(Seat::Second).board[0].lost_last_words(&db));
    assert!(!b.player(Seat::Second).board[0].lost_last_words(&db));
    assert_same_for_first_but_not_for_second(&a, &b);
    let first = PlayerKnowledge::observe(&a, Seat::First).expect("knowledge");
    assert_eq!(
        first.board().players[Seat::Second.index()].board[0].board_loss,
        BoardLoss::None
    );
}

/// 手札で融合した種類の数は相手の知識に出ない [rule:copy.steal-reveals]。
#[test]
fn fused_kinds_in_the_hand_stay_hidden_from_the_opponent() {
    const FUSER: u32 = 89;
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(FUSER),
        name: "belief test fuser".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![
            Ability::new(Trigger::Fused, Effect::Seq(Vec::new())).choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::NONE,
                }),
                2,
            ),
        ],
        ..Default::default()
    });
    let mut a = world(&db, &[], &[1; 6], &[FUSER, 1, 1], &[3, 3, 3], 1);
    let mut b = world(&db, &[], &[1; 6], &[FUSER, 1, 2], &[3, 3, 3], 1);
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
    }
    let fuser = |game: &Game| hand_index(game, Seat::Second, FUSER);
    let first = fuser(&a);
    let second = fuser(&b);
    a.step(&db, Action::Fuse { hand: first }).expect("fuse");
    b.step(&db, Action::Fuse { hand: second }).expect("fuse");
    let hand_a = &a.player(Seat::Second).hand;
    let picks_a: Vec<usize> = hand_a
        .iter()
        .enumerate()
        .filter(|(_, h)| h.card() == CardId::new(1))
        .map(|(i, _)| i)
        .take(2)
        .collect();
    assert_eq!(picks_a.len(), 2);
    let hand_b = &b.player(Seat::Second).hand;
    let picks_b: Vec<usize> = [1u32, 2]
        .into_iter()
        .map(|card| {
            hand_b
                .iter()
                .position(|h| h.card() == CardId::new(card))
                .expect("a material")
        })
        .collect();
    for &index in &picks_a {
        a.step(&db, Action::Choose(Pick::Hand(index)))
            .expect("pick");
    }
    for &index in &picks_b {
        b.step(&db, Action::Choose(Pick::Hand(index)))
            .expect("pick");
    }
    for game in [&mut a, &mut b] {
        if matches!(game.phase, Phase::Choosing(_)) {
            game.step(&db, Action::Choose(Pick::Done)).expect("done");
        }
        play(game, &db, Seat::Second, FUSER);
    }
    assert_eq!(a.player(Seat::Second).board[0].fused_kinds, 1);
    assert_eq!(b.player(Seat::Second).board[0].fused_kinds, 2);
    assert_same_for_first_but_not_for_second(&a, &b);
    for game in [&a, &b] {
        let first = PlayerKnowledge::observe(game, Seat::First).expect("knowledge");
        assert_eq!(
            first.board().players[Seat::Second.index()].board[0].public_fused_kinds,
            None
        );
    }
}

fn choice_unit(id: u32, card: u32, kind: CardKind, atk: i32, life: i32) -> Unit {
    Unit {
        id: cardsim_core::InstanceId(id),
        card: CardId::new(card),
        kind,
        atk,
        life,
        max_life: life,
        keywords: Keywords::NONE,
        atk_parts: Timed::settled(atk),
        keyword_parts: Timed::settled(Keywords::NONE),
        evolution: Evolution::None,
        entered_turn: 2,
        destroyed: false,
        attacks: 0,
        countdown: None,
        sigils: 0,
        fused_kinds: 0,
        engage_used: false,
        once_used: false,
        options_used: 0,
        seq_step: 0,
        granted: Vec::new(),
        held: Held::ALL,
        hand_granted: 0,
        fused_public: false,
        copy_source: cardsim_core::InstanceId::NONE,
        board_loss: BoardLoss::None,
        tribes: Tribes::NONE,
    }
}

/// 相手が選んでいる間に観測者が得る公開の盤面は、宣言直前の公開の盤面と等しい [rule:choose.pending-hidden] [rule:fusion.target-while-choosing]。
#[test]
fn the_public_board_during_every_choice_equals_the_board_before_the_declaration() {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(90),
        name: "belief test evolve chooser".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        abilities: vec![
            Ability::new(Trigger::Evolve, Effect::Seq(Vec::new()))
                .choose(ChoiceFilter::AllyHandFollower, 1),
        ],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(91),
        name: "belief test engage chooser".to_string(),
        kind: CardKind::Amulet,
        cost: 1,
        abilities: vec![
            Ability::new(Trigger::Engage(1), Effect::Seq(Vec::new()))
                .choose(ChoiceFilter::AllyHandFollower, 1),
        ],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(92),
        name: "belief test fuse chooser".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![
            Ability::new(Trigger::Fused, Effect::Seq(Vec::new())).choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::NONE,
                }),
                8,
            ),
        ],
        ..Default::default()
    });
    let check = |before: &Game, after: &Game| {
        assert!(matches!(after.phase, Phase::Choosing(Seat::First)));
        assert_eq!(
            PublicBoard::from_game(before, Seat::Second),
            PublicBoard::from_game(after, Seat::Second)
        );
    };
    // プレイ。
    {
        let mut game = world(&db, &[PICK_SPELL, 1], &[1; 6], &[3, 3, 3], &[1; 6], 1);
        let before = game.clone();
        game.step(&db, Action::Play { hand: 0 }).expect("play");
        check(&before, &game);
    }
    // 進化。
    {
        let mut game = world(&db, &[1], &[1; 6], &[3, 3, 3], &[1; 6], 1);
        game.turn = 5;
        game.players[Seat::First.index()].turns_taken = 5;
        game.players[Seat::First.index()].board.push(choice_unit(
            900,
            90,
            CardKind::Follower,
            2,
            2,
        ));
        let before = game.clone();
        game.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
        check(&before, &game);
    }
    // アクト。
    {
        let mut game = world(&db, &[1], &[1; 6], &[3, 3, 3], &[1; 6], 1);
        game.players[Seat::First.index()]
            .board
            .push(choice_unit(901, 91, CardKind::Amulet, 0, 0));
        let before = game.clone();
        game.step(&db, Action::Engage { unit: 0 }).expect("engage");
        check(&before, &game);
    }
    // 融合。
    {
        let mut game = world(&db, &[92, 1], &[1; 6], &[3, 3, 3], &[1; 6], 1);
        let before = game.clone();
        game.step(&db, Action::Fuse { hand: 0 }).expect("fuse");
        check(&before, &game);
    }
}

/// 先攻の観測者の知識が等しく、後攻（秘密を持つ側）の知識は違う。
fn assert_same_for_first_but_not_for_second(a: &Game, b: &Game) {
    let first_a = PlayerKnowledge::observe(a, Seat::First).expect("knowledge");
    let first_b = PlayerKnowledge::observe(b, Seat::First).expect("knowledge");
    assert_eq!(first_a, first_b, "the observer cannot tell the games apart");
    let second_a = PlayerKnowledge::observe(a, Seat::Second).expect("knowledge");
    let second_b = PlayerKnowledge::observe(b, Seat::Second).expect("knowledge");
    assert_ne!(
        second_a, second_b,
        "the secret holder knows the difference, so the test can tell the games apart"
    );
}

#[test]
fn games_that_differ_only_in_the_opponent_deck_order_give_the_same_knowledge() {
    let db = db();
    let mut a = world(&db, &[3], &[1, 2, 3], &[], &[1, 2, 3, 4, 5, 2], 1);
    let mut b = world(&db, &[3], &[1, 2, 3], &[], &[4, 2, 5, 2, 1, 3], 1);
    // 後攻のターンが始まると、後攻は1枚引く（隠れた引き）。
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
        assert_eq!(game.phase, Phase::Main(Seat::Second));
    }
    assert_same_for_first_but_not_for_second(&a, &b);
}

#[test]
fn games_that_differ_only_in_the_opponent_deck_list_give_the_same_knowledge() {
    let db = db();
    let a = world(&db, &[], &[1; 6], &[], &[1, 1, 2, 2, 3, 3], 1);
    let b = world(&db, &[], &[1; 6], &[], &[4, 4, 5, 5, 6, 6], 1);
    assert_same_for_first_but_not_for_second(&a, &b);
}

/// 初期デッキの個体IDがカードIDの昇順に振られる対局で、相手のデッキの中身だけが違っても知識は等しい。
/// 相手が同じ種類のカードを引いてプレイした後も、その個体IDから初期デッキ内でのカードIDの順位を推測できない。
#[test]
fn numbered_initial_decks_with_different_contents_give_the_same_knowledge() {
    let db = db();
    let first: Vec<CardId> = vec![CardId::new(1); 10];
    let deck_a: Vec<CardId> = [1, 1, 1, 1, 2, 2, 2, 2, 2, 2].map(CardId::new).to_vec();
    let deck_b: Vec<CardId> = [1, 1, 1, 1, 1, 2, 2, 2, 2, 2].map(CardId::new).to_vec();
    let mut a = Game::new(&db, [first.clone(), deck_a], 5).expect("setup");
    let mut b = Game::new(&db, [first, deck_b], 5).expect("setup");
    for game in [&mut a, &mut b] {
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("first mulligan");
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("second mulligan");
        second_draws_and_plays(game, &db, 2, false);
    }
    assert_same_for_first_but_not_for_second(&a, &b);
}

/// 初期デッキの個体IDがカードIDの昇順に振られる対局で、相手のデッキの入力の並びだけが違っても知識は等しい。
/// 相手が同じ種類のカードを引いてプレイした後も、入力の並びは知識に出ない。
#[test]
fn numbered_initial_decks_with_different_input_order_give_the_same_knowledge() {
    let db = db();
    let first: Vec<CardId> = vec![CardId::new(1); 10];
    let deck_a: Vec<CardId> = [1, 2, 1, 2, 1, 2, 1, 2, 2, 2].map(CardId::new).to_vec();
    let deck_b: Vec<CardId> = [2, 2, 1, 1, 2, 2, 1, 1, 2, 2].map(CardId::new).to_vec();
    let mut a = Game::new(&db, [first.clone(), deck_a], 1).expect("setup");
    let mut b = Game::new(&db, [first, deck_b], 1).expect("setup");
    for game in [&mut a, &mut b] {
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("first mulligan");
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("second mulligan");
        second_draws_and_plays(game, &db, 2, true);
    }
    assert_same_for_first_but_not_for_second(&a, &b);
}

/// 後攻のターン開始時に `card` を1枚引かせ、同じ種類のカードをプレイする。
/// `play_drawn` が真なら引いた個体、偽なら引いた後の手札にある同種の先頭の個体をプレイする。
fn second_draws_and_plays(game: &mut Game, db: &CardDb, card: u32, play_drawn: bool) {
    let state = game
        .player(Seat::Second)
        .deck
        .iter()
        .find(|h| h.card() == CardId::new(card))
        .map(|h| {
            (*h.state() != cardsim_core::ReserveState::default())
                .then(|| Box::new(h.state().clone()))
        })
        .expect("the card is in the deck");
    let before: Vec<InstanceId> = game
        .player(Seat::Second)
        .hand
        .iter()
        .map(|h| h.id)
        .collect();
    let values = vec![cardsim_core::RandomValue::DeckCard {
        seat: Seat::Second,
        card: CardId::new(card),
        state,
    }];
    end_turn_with(game, db, values);
    let index = if play_drawn {
        game.player(Seat::Second)
            .hand
            .iter()
            .position(|h| !before.contains(&h.id))
            .expect("the drawn card")
    } else {
        game.player(Seat::Second)
            .hand
            .iter()
            .position(|h| h.card() == CardId::new(card))
            .expect("the card in the hand")
    };
    assert_eq!(
        game.player(Seat::Second).hand[index].card(),
        CardId::new(card)
    );
    game.step(db, Action::Play { hand: index })
        .expect("play the card");
}

/// 相手が手札で先に秘密の変身をしても、自分の秘密の変身に振られるまとまりの番号は変わらない。
#[test]
fn an_opponents_private_transform_does_not_shift_the_observers_private_group() {
    let db = db();
    let mut a = world(
        &db,
        &[BOOST_SPELL, GROWING_SPELL, 1],
        &[1; 6],
        &[BOOST_SPELL, GROWING_SPELL, 1],
        &[3; 4],
        1,
    );
    let mut b = world(
        &db,
        &[BOOST_SPELL, GROWING_SPELL, 1],
        &[1; 6],
        &[BOOST_SPELL, 1, 2],
        &[3; 4],
        1,
    );
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
        play(game, &db, Seat::Second, BOOST_SPELL);
        end_turn(game, &db);
        play(game, &db, Seat::First, BOOST_SPELL);
    }
    assert_same_for_first_but_not_for_second(&a, &b);
}

#[test]
fn games_that_differ_only_in_the_opponent_initial_hand_give_the_same_knowledge() {
    let db = db();
    let a = world(&db, &[], &[1; 6], &[1, 2], &[3, 4, 5, 6], 1);
    let b = world(&db, &[], &[1; 6], &[3, 4], &[3, 4, 5, 6], 1);
    assert_same_for_first_but_not_for_second(&a, &b);
}

/// 相手のエクストラPPの有効化は、消費が確定するまで観測者の知識に出ない [rule:extra-pp.arm-hidden]。
#[test]
fn the_opponent_extra_pp_arm_is_hidden_from_the_opponent_knowledge() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[BLANK_SPELL], &[3, 3, 3], 5);
    end_turn(&mut game, &db);
    let second = &mut game.players[Seat::Second.index()];
    second.pp = 1;
    second.extra_pp = true;
    let before = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    game.step(&db, Action::ArmExtraPp).expect("arm");
    let armed = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    assert_eq!(before, armed, "the observer does not see the arm");
    let owner = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
    assert!(
        owner.board().players[Seat::Second.index()].extra_pp_armed,
        "the owner sees the arm"
    );
    // 真の隠れた値から組み立てると、有効化が戻る。
    let hidden = OpponentHidden::from_truth(&game, Seat::First);
    assert!(hidden.extra_pp_armed);
    let assembled = armed.board().assemble(Seat::First, armed.own(), &hidden, 0);
    assert!(assembled.player(Seat::Second).extra_pp_armed);

    // 解除しただけなら、相手の知識は有効化していない盤面のものと等しい。
    game.players[Seat::Second.index()].extra_pp_armed = false;
    let disarmed = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    assert_eq!(before, disarmed);
}

/// エクストラPPの消費が確定すると、そのPPと権利の変化が観測者にも見える。
#[test]
fn the_opponent_sees_the_extra_pp_spent() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[BLANK_SPELL], &[3, 3, 3], 6);
    end_turn(&mut game, &db);
    let second = &mut game.players[Seat::Second.index()];
    second.pp = 1;
    second.extra_pp = true;
    let before = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    assert!(before.board().players[Seat::Second.index()].extra_pp);
    game.step(&db, Action::ArmExtraPp).expect("arm");
    play(&mut game, &db, Seat::Second, BLANK_SPELL);
    let after = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    assert!(!after.board().players[Seat::Second.index()].extra_pp);
    assert_eq!(after.board().players[Seat::Second.index()].pp, 0);
    assert_ne!(before, after);
}

/// カードを引く【モード】を2つ持つスペル（89番）と、コスト3のスペル（88番）を足した定義。形は(card:10353310)。
fn two_drawing_modes() -> CardDb {
    let filtered = |kind| {
        let filter = CardFilter {
            kind: Some(kind),
            ..CardFilter::default()
        };
        Effect::DrawFiltered(filter, 1)
    };
    let modes = Ability::new(
        Trigger::Spell,
        Effect::Modes(vec![
            filtered(CardKind::Follower),
            filtered(CardKind::Spell),
        ]),
    )
    .choose(ChoiceFilter::Mode(2), 1);
    let mut db = db();
    for (id, cost, abilities) in [(88, 3, Vec::new()), (89, 1, vec![modes])] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("belief test modes {id}"),
            kind: CardKind::Spell,
            cost,
            abilities,
            ..Default::default()
        });
    }
    db
}

/// 後攻が、デッキ `deck` から引く【モード】の `mode` 番を選んだ直後。
fn after_drawing_mode(db: &CardDb, deck: &[u32], mode: usize) -> Game {
    let mut game = world(db, &[], &[1; 6], &[89], deck, 1);
    end_turn(&mut game, db);
    play(&mut game, db, Seat::Second, 89);
    game.step(db, Action::Choose(Pick::Mode(mode)))
        .expect("choose a mode");
    game
}

/// カードを引く2つの【モード】のどちらを選んでも、相手に分かるのは1枚引いたことだけ [rule:visible.choices]。
#[test]
fn which_drawing_mode_was_chosen_is_hidden_from_the_opponent() {
    let db = two_drawing_modes();
    // ターンの始めに1枚引いた後も、フォロワーとスペルが両方残る。
    let [a, b] = [0, 1].map(|mode| after_drawing_mode(&db, &[1, 1, 88, 88], mode));
    let drawn = |game: &Game| {
        game.player(Seat::Second)
            .hand
            .last()
            .expect("a card")
            .card()
    };
    assert_eq!((drawn(&a), drawn(&b)), (CardId::new(1), CardId::new(88)));
    assert_same_for_first_but_not_for_second(&a, &b);
}

/// 引けなかったときも、どちらの【モード】で引けなかったかは相手に分からない [rule:visible.choices]。
#[test]
fn which_drawing_mode_missed_is_hidden_from_the_opponent() {
    let db = two_drawing_modes();
    let followers = after_drawing_mode(&db, &[1, 1, 1], 1);
    let spells = after_drawing_mode(&db, &[88, 88, 88], 0);
    for game in [&followers, &spells] {
        assert_eq!(game.player(Seat::Second).hand.len(), 1, "nothing was drawn");
    }
    assert_same_for_first_but_not_for_second(&followers, &spells);
}

#[test]
fn a_hidden_choice_from_the_opponent_hand_gives_the_same_knowledge() {
    let db = db();
    // 後攻が手札から1枚を選んでコストを下げる。どれを選んだかは後攻だけが知る。
    let hand = [PICK_SPELL, 1, 2];
    let mut a = world(&db, &[], &[1; 6], &hand, &[3, 3, 3], 1);
    let mut b = world(&db, &[], &[1; 6], &hand, &[3, 3, 3], 1);
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
    }
    play(&mut a, &db, Seat::Second, PICK_SPELL);
    play(&mut b, &db, Seat::Second, PICK_SPELL);
    choose_hand(&mut a, &db, 0);
    choose_hand(&mut b, &db, 1);
    assert_same_for_first_but_not_for_second(&a, &b);
}

#[test]
fn a_random_choice_from_the_opponent_hand_gives_the_same_knowledge() {
    let db = db();
    // 手札から乱数で選ぶ。乱数の結果が違う2つの盤面で、先攻の知識が等しい。
    let hand = [RANDOM_PICK_SPELL, 1, 2, 3];
    let mut seen = 0;
    for seed in 1..40u64 {
        let mut a = world(&db, &[], &[1; 6], &hand, &[3, 3, 3], seed);
        let mut b = world(&db, &[], &[1; 6], &hand, &[3, 3, 3], seed + 1000);
        for game in [&mut a, &mut b] {
            end_turn(game, &db);
            play(game, &db, Seat::Second, RANDOM_PICK_SPELL);
        }
        let costs = |g: &Game| -> Vec<u8> {
            g.player(Seat::Second)
                .hand
                .iter()
                .map(|h| h.cost(db.get(h.card())))
                .collect()
        };
        if costs(&a) == costs(&b) {
            continue;
        }
        seen += 1;
        assert_same_for_first_but_not_for_second(&a, &b);
    }
    assert!(seen > 0, "the random choices differ in some seed");
}

/// 選択肢の結果を両者が知るカードでは、相手の側の観測者の知識にも乱数の出来事が入る [rule:visible.random-option]。
#[test]
fn a_public_random_option_is_known_to_the_opponent() {
    let db = db();
    let keyword = |game: &Game| {
        game.player(Seat::Second)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(ADDED_TOKEN))
            .map(|h| h.state().keywords)
    };
    let mut compared = 0;
    for seed in 1..40u64 {
        let mut a = world(
            &db,
            &[],
            &[1; 6],
            &[PUBLIC_OPTION_SPELL, 1, 2],
            &[3, 3, 3],
            seed,
        );
        let mut b = world(
            &db,
            &[],
            &[1; 6],
            &[PUBLIC_OPTION_SPELL, 1, 2],
            &[3, 3, 3],
            seed + 1000,
        );
        for game in [&mut a, &mut b] {
            end_turn(game, &db);
            play(game, &db, Seat::Second, PUBLIC_OPTION_SPELL);
        }
        if keyword(&a) == keyword(&b) {
            continue;
        }
        compared += 1;
        let first_a = PlayerKnowledge::observe(&a, Seat::First).expect("knowledge");
        let first_b = PlayerKnowledge::observe(&b, Seat::First).expect("knowledge");
        let public_random = |knowledge: &PlayerKnowledge| {
            knowledge.events().iter().any(|event| {
                matches!(
                    event,
                    KnowledgeEvent::Random {
                        class: RandomClass::Public,
                        seat: Seat::Second,
                        ..
                    }
                )
            })
        };
        assert!(
            public_random(&first_a) && public_random(&first_b),
            "the opponent's knowledge has the public random event"
        );
        assert_ne!(
            first_a, first_b,
            "the opponent learns which option was chosen"
        );
    }
    assert!(compared > 0, "the option differs in some pair of seeds");
}

/// 結果の見えない選択肢を持ち、働いた能力の表示も無いカードでは、相手の側の観測者の知識に乱数の出来事が入らない [rule:visible.random-option-hidden]。
#[test]
fn a_hidden_random_option_is_not_known_to_the_opponent() {
    let db = db();
    let keyword = |game: &Game| {
        game.player(Seat::Second)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(ADDED_TOKEN))
            .map(|h| h.state().keywords)
    };
    let mut compared = 0;
    for seed in 1..40u64 {
        let mut a = world(
            &db,
            &[],
            &[1; 6],
            &[PRIVATE_OPTION_SPELL, 1, 2],
            &[3, 3, 3],
            seed,
        );
        let mut b = world(
            &db,
            &[],
            &[1; 6],
            &[PRIVATE_OPTION_SPELL, 1, 2],
            &[3, 3, 3],
            seed + 1000,
        );
        for game in [&mut a, &mut b] {
            end_turn(game, &db);
            play(game, &db, Seat::Second, PRIVATE_OPTION_SPELL);
        }
        if keyword(&a) == keyword(&b) {
            continue;
        }
        compared += 1;
        assert_same_for_first_but_not_for_second(&a, &b);
    }
    assert!(compared > 0, "the option differs in some pair of seeds");
}

/// 結果を隠す選択肢の `Private` は手札で働く能力の段ではない。検査器はそれを手札の段として扱わない（真の仮説が通る）。
#[test]
fn a_hidden_option_result_does_not_break_the_check() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PRIVATE_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PRIVATE_OPTION_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let report = check(&db, &knowledge, &truth);
    assert!(report.passed(), "{report:?}");
}

/// 結果を隠す選択肢の段を仮説から落とすと、検査器はキーワードを持たない候補を通さない [rule:visible.random-option-hidden]。
#[test]
fn a_hypothesis_without_the_hidden_option_step_is_rejected() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PRIVATE_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PRIVATE_OPTION_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let mut completed = Trace::new();
    for event in truth.completed.events() {
        // 隠れた選択肢がキーワードを与えた段だけを落とす。
        if matches!(
            event,
            Event::Private { event, .. }
                if matches!(
                    **event,
                    Event::Mutate {
                        op: ReserveMutation::GrantKeywords(_),
                        ..
                    }
                )
        ) {
            continue;
        }
        completed.push(event.clone());
    }
    let hypothesis = Hypothesis {
        opponent_deck: truth.opponent_deck,
        completed,
    };
    let report = check(&db, &knowledge, &hypothesis);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::HiddenOption),
        "{report:?}"
    );
}

/// 結果を隠す選択肢の変化を、加えたカードではない手札のカードに当てた仮説は、検査器が落とす [rule:visible.random-option-hidden]。
#[test]
fn a_hidden_option_on_another_card_is_rejected() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PRIVATE_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PRIVATE_OPTION_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let other = Selector::Zone {
        seat: Seat::Second,
        zone: ReserveZone::Hand,
        filter: Box::new(CardFilter {
            card: Some(CardId::new(1)),
            ..CardFilter::ANY
        }),
        narrow: Narrow::All,
    };
    let mut completed = Trace::new();
    for event in truth.completed.events() {
        if let Event::Private {
            owner,
            event: inner,
        } = event
            && *owner == Seat::Second
            && let Event::Mutate { op, .. } = &**inner
            && matches!(op, ReserveMutation::GrantKeywords(_))
        {
            completed.push(Event::Private {
                owner: *owner,
                event: Box::new(Event::Mutate {
                    at: other.clone(),
                    op: op.clone(),
                }),
            });
            continue;
        }
        completed.push(event.clone());
    }
    let hypothesis = Hypothesis {
        opponent_deck: truth.opponent_deck,
        completed,
    };
    let report = check(&db, &knowledge, &hypothesis);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::HiddenOption),
        "{report:?}"
    );
}

/// 観測者は自分の手札の状態（キーワード・コスト・攻撃力と体力）も知っているので、仮説の手札の状態が違えば検査器は落とす。
#[test]
fn a_hypothesis_with_a_different_own_hand_state_is_rejected() {
    let db = db();
    let game = world(&db, &[1, 2], &[3, 3], &[1; 6], &[3, 3, 3], 1);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    // 相手が観測者の手札に与えたキーワードは、観測者の射影に無い。仮説のたどり直しだけが変わる。
    let mut completed = Trace::new();
    for event in truth.completed.events() {
        completed.push(event.clone());
    }
    completed.push(Event::Private {
        owner: Seat::Second,
        event: Box::new(Event::Mutate {
            at: Selector::Zone {
                seat: Seat::First,
                zone: ReserveZone::Hand,
                filter: Box::new(CardFilter::ANY),
                narrow: Narrow::All,
            },
            op: ReserveMutation::GrantKeywords(Keywords::BANE),
        }),
    });
    let hypothesis = Hypothesis {
        opponent_deck: truth.opponent_deck,
        completed,
    };
    let report = check(&db, &knowledge, &hypothesis);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::OwnHand),
        "{report:?}"
    );
}
/// 結果を隠す選択肢がキーワードを1つ与える所で2つ与えた仮説は、選んだ組との照らし合わせで落ちる [rule:visible.random-option-hidden]。
#[test]
fn a_hidden_option_with_two_keywords_is_rejected() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PRIVATE_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PRIVATE_OPTION_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let mut completed = Trace::new();
    let mut duplicated = false;
    for event in truth.completed.events() {
        if let Event::Private {
            owner,
            event: inner,
        } = event
            && *owner == Seat::Second
            && let Event::Mutate { at, op } = &**inner
            && let ReserveMutation::GrantKeywords(keywords) = op
            && !duplicated
        {
            completed.push(event.clone());
            let other = if *keywords == Keywords::BANE {
                Keywords::WARD
            } else {
                Keywords::BANE
            };
            completed.push(Event::Private {
                owner: *owner,
                event: Box::new(Event::Mutate {
                    at: at.clone(),
                    op: ReserveMutation::GrantKeywords(other),
                }),
            });
            duplicated = true;
            continue;
        }
        completed.push(event.clone());
    }
    let hypothesis = Hypothesis {
        opponent_deck: truth.opponent_deck,
        completed,
    };
    let report = check(&db, &knowledge, &hypothesis);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::HiddenOption),
        "{report:?}"
    );
}

/// 手札で働く能力の段にも、結果を隠す選択肢の段にも当たらない相手の `Private` は、検査器が落とす [rule:visible.hand-events] [rule:visible.random-option-hidden]。
#[test]
fn a_stray_private_is_rejected() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[PRIVATE_OPTION_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, PRIVATE_OPTION_SPELL);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&game, Seat::First).expect("sealed");
    let mut completed = Trace::new();
    let mut inserted = false;
    for event in truth.completed.events() {
        completed.push(event.clone());
        if !inserted && matches!(event, Event::Enter { .. }) {
            completed.push(Event::Private {
                owner: Seat::Second,
                event: Box::new(Event::Gathered {
                    group: GroupRef::public(9999),
                    cards: Latent::new(Vec::new(), SeatSet::ALL),
                    from: None,
                }),
            });
            inserted = true;
        }
    }
    let hypothesis = Hypothesis {
        opponent_deck: truth.opponent_deck,
        completed,
    };
    let report = check(&db, &knowledge, &hypothesis);
    assert!(
        report
            .failures
            .iter()
            .any(|finding| finding.kind == CheckKind::UnexpectedPrivate),
        "{report:?}"
    );
}

/// 乱数を使わない効果が相手の手札のカードに与えたキーワードは、相手の側の知識にも入る（固定の効果なので、与えるキーワードは文面から決まる）。
/// 持ち主だけが知るのは、どのカードを選んだか [rule:choose.hand-hidden]。
#[test]
fn a_fixed_keyword_grant_to_the_opponent_hand_is_known() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[HAND_KEYWORD_SPELL, 1, 2],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, HAND_KEYWORD_SPELL);
    choose_hand(&mut game, &db, 0);
    let first = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    assert!(
        first.events().iter().any(|event| matches!(
            event,
            KnowledgeEvent::Mutate {
                op: cardsim_core::ReserveMutation::GrantKeywords(keywords),
                ..
            } if *keywords == cardsim_core::Keywords::BANE
        )),
        "the fixed keyword is part of the opponent's knowledge"
    );
}

#[test]
fn the_number_of_randomly_chosen_hand_cards_is_hidden() {
    let db = db();
    // 選ぶ数は手札のフォロワーの数で決まる（最大3枚）。数も後攻だけが知る。
    let mut a = world(
        &db,
        &[],
        &[1; 6],
        &[RANDOM_FOLLOWERS_SPELL, 1, BLANK_SPELL, BLANK_SPELL],
        &[3, 3, 3],
        1,
    );
    let mut b = world(
        &db,
        &[],
        &[1; 6],
        &[RANDOM_FOLLOWERS_SPELL, 1, 2, BLANK_SPELL],
        &[3, 3, 3],
        1,
    );
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
        play(game, &db, Seat::Second, RANDOM_FOLLOWERS_SPELL);
    }
    assert_same_for_first_but_not_for_second(&a, &b);
}

#[test]
fn a_constrained_random_hides_its_range_and_result_from_the_opponent() {
    let db = db();
    // 適合するカードの数が違うデッキ（候補の数が1と2）。同じ個体のカードが出る seed で、先攻の知識が等しい。
    let mut compared = 0;
    for seed in 1..80u64 {
        let mut a = world(
            &db,
            &[],
            &[1; 6],
            &[SUMMON_SPELL],
            &[1, BLANK_SPELL, BLANK_SPELL, BLANK_SPELL],
            seed,
        );
        let mut b = world(
            &db,
            &[],
            &[1; 6],
            &[SUMMON_SPELL],
            &[1, 2, BLANK_SPELL, BLANK_SPELL],
            seed,
        );
        for game in [&mut a, &mut b] {
            end_turn(game, &db);
            play(game, &db, Seat::Second, SUMMON_SPELL);
        }
        let summoned = |g: &Game| g.player(Seat::Second).board.first().map(|u| (u.id, u.card));
        // 後攻のターンの始まりの引きでデッキの1枚が手札に移るので、出る個体のIDが同じ盤面だけを比べる。
        if summoned(&a).is_none() || summoned(&a) != summoned(&b) {
            continue;
        }
        compared += 1;
        let first_a = PlayerKnowledge::observe(&a, Seat::First).expect("knowledge");
        let first_b = PlayerKnowledge::observe(&b, Seat::First).expect("knowledge");
        assert_eq!(first_a, first_b);
        let second_a = PlayerKnowledge::observe(&a, Seat::Second).expect("knowledge");
        let second_b = PlayerKnowledge::observe(&b, Seat::Second).expect("knowledge");
        assert_ne!(second_a, second_b);
    }
    assert!(
        compared > 0,
        "some seed summons the same individual in both"
    );
}

#[test]
fn fusion_materials_are_hidden_from_the_opponent() {
    let db = db();
    // 後攻が、種類の違う素材で融合する。素材の種類は融合したプレイヤーだけが知る。
    let mut a = world(&db, &[], &[1; 6], &[FUSE_SPELL, 1], &[3, 3, 3], 1);
    let mut b = world(&db, &[], &[1; 6], &[FUSE_SPELL, 2], &[3, 3, 3], 1);
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
        let hand = hand_index(game, Seat::Second, FUSE_SPELL);
        game.step(&db, Action::Fuse { hand }).expect("fuse");
        let material = game
            .player(Seat::Second)
            .hand
            .iter()
            .position(|h| h.card() != CardId::new(FUSE_SPELL))
            .expect("a material");
        game.step(&db, Action::Choose(Pick::Hand(material)))
            .expect("choose the material");
        if matches!(game.phase, Phase::Choosing(_)) {
            game.step(&db, Action::Choose(Pick::Done)).expect("done");
        }
    }
    assert_same_for_first_but_not_for_second(&a, &b);
}

#[test]
fn the_opponent_knows_the_kind_but_not_which_copy_was_fused() {
    let db = db();
    // 同じ手札で、同名の別の個体に融合する [rule:fusion.revealed]。
    let hand = [FUSE_SPELL, FUSE_SPELL, 1, 1];
    let mut a = world(&db, &[], &[1; 6], &hand, &[3, 3, 3], 1);
    let mut b = world(&db, &[], &[1; 6], &hand, &[3, 3, 3], 1);
    end_turn(&mut a, &db);
    end_turn(&mut b, &db);
    fuse(&mut a, &db, 0);
    fuse(&mut b, &db, 1);
    assert_same_for_first_but_not_for_second(&a, &b);
    let first = PlayerKnowledge::observe(&a, Seat::First).expect("knowledge");
    assert!(
        first.events().iter().any(|event| matches!(
            event,
            cardsim_belief::KnowledgeEvent::Pick {
                from: Selector::FuseTarget { seat: Seat::Second, card, .. },
                picked: cardsim_belief::Reveal::Hidden,
                ..
            } if *card == CardId::new(FUSE_SPELL)
        )),
        "the fused kind is public, the individual is not"
    );
}

#[test]
fn the_fusion_applies_to_the_hidden_pick_without_the_material_kinds() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[FUSE_SPELL, 1], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    fuse(&mut game, &db, 0);
    let first = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let group = first.events().iter().find_map(|event| match event {
        cardsim_belief::KnowledgeEvent::Pick {
            from: Selector::FuseTarget { .. },
            out,
            ..
        } => Some(*out),
        _ => None,
    });
    let group = group.expect("the fusion is in the knowledge");
    assert!(first.events().iter().any(|event| matches!(
        event,
        cardsim_belief::KnowledgeEvent::Mutate {
            at: Selector::Group(at),
            op: cardsim_core::ReserveMutation::Fuse { materials, .. },
        } if *at == group && materials.is_empty()
    )));
}

#[test]
fn the_recorded_fuse_target_matches_the_true_candidates_on_a_second_fusion() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[FUSE_SPELL, FUSE_SPELL, 1, 1],
        &[3, 3, 3],
        1,
    );
    game.set_trace_verification(true);
    end_turn(&mut game, &db);
    fuse(&mut game, &db, 0);
    fuse(&mut game, &db, 1);
    // 真の候補と記録の当て先が違えば、たどり直しが `SelectorMismatch` を返す。
    cardsim_belief::replay_truth(&db, game.trace().expect("sealed")).expect("replays");
}

/// 相手のカードをコピーしたとき、コピー元のどの個体かを知る者はない [rule:copy.source-hidden]。
#[test]
fn copying_an_enemy_card_does_not_tell_which_individual_it_was() {
    let db = db();
    // 相手のデッキがすべて同じ種類なら、どの個体をコピーしても見えるものは同じ。記録でも、コピー元の個体は誰も知らない。
    let mut game = world(&db, &[], &[1; 6], &[COPY_DECK_SPELL], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, COPY_DECK_SPELL);
    let of = game
        .trace()
        .expect("sealed")
        .events()
        .find_map(|event| match event {
            cardsim_core::Event::Enter {
                source: cardsim_core::EnterSource::CopyOf { of, .. },
                ..
            } => Some(of),
            _ => None,
        })
        .expect("the copy is recorded");
    assert_eq!(
        of.known_to,
        cardsim_core::SeatSet::NONE,
        "nobody knows which individual was copied"
    );
    for seat in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, seat).expect("knowledge");
        assert!(
            knowledge.events().iter().all(|event| !matches!(
                event,
                KnowledgeEvent::Enter {
                    source: KnowledgeSource::CopyOf {
                        of: Reveal::Known(_),
                        ..
                    },
                    ..
                }
            )),
            "{seat:?}: the copy source is not in the knowledge"
        );
        // 写しの出来事は知識に残り、コピー元の個体は隠れたまま。
        assert!(
            knowledge.events().iter().any(|event| matches!(
                event,
                KnowledgeEvent::Enter {
                    source: KnowledgeSource::CopyOf {
                        of: Reveal::Hidden,
                        ..
                    },
                    ..
                }
            )),
            "{seat:?}: the copy is in the knowledge with a hidden source"
        );
    }
}

/// コピーした側に分かるのはコピーしたカードの種類までで、元の手札・デッキの位置は分からない [rule:copy.source-hidden]。
#[test]
fn copying_an_enemy_card_does_not_tell_its_position() {
    let db = db();
    for spell in [COPY_DECK_SPELL, COPY_HAND_SPELL] {
        let mut game = world(&db, &[1, 2, 3], &[1, 2, 3], &[spell], &[3, 3, 3], 1);
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, spell);
        let copier = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
        assert!(
            !copier
                .events()
                .iter()
                .any(|event| matches!(event, cardsim_belief::KnowledgeEvent::Random { .. })),
            "the random number is a position in the enemy's cards"
        );
    }
}

#[test]
fn the_opponent_deck_list_is_not_in_the_knowledge() {
    let db = db();
    // 相手の初期デッキは枚数だけが分かる。観測者自身の初期デッキは種類も分かる。
    let game = world(&db, &[], &[1, 1, 2], &[], &[3, 4, 5], 1);
    let first = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    assert_eq!(
        first.own_deck_list(),
        &[CardId::new(1), CardId::new(1), CardId::new(2)]
    );
    let opponent_initial = first
        .events()
        .iter()
        .filter(|e| {
            matches!(
                e,
                cardsim_belief::KnowledgeEvent::Enter {
                    seat: Seat::Second,
                    zone: cardsim_core::ReserveZone::Deck,
                    at: None,
                    source: cardsim_belief::KnowledgeSource::Initial {
                        card: cardsim_belief::Reveal::Hidden
                    },
                    cards: cardsim_belief::Reveal::Hidden,
                    len: 1,
                    ..
                }
            )
        })
        .count();
    assert_eq!(opponent_initial, 3);
}

#[test]
fn an_unsealed_game_has_no_knowledge() {
    let db = db();
    let mut game =
        Game::new(&db, [vec![CardId::new(1); 10], vec![CardId::new(1); 10]], 1).expect("setup");
    game.detach_with_seed(1);
    assert_eq!(
        PlayerKnowledge::observe(&game, Seat::First),
        Err(KnowledgeError::NoSetup)
    );
}

#[test]
fn renewing_the_random_does_not_change_the_known_deck() {
    let db = db();
    let mut game = world(&db, &[], &[1, 2, 3, 4, 5, 6], &[], &[6, 5, 4, 3, 2, 1], 3);
    let seat = Seat::First;
    let before = PlayerKnowledge::observe(&game, seat).expect("knowledge");
    let cards = |knowledge: &PlayerKnowledge| {
        let mut cards: Vec<CardId> = knowledge.own().deck.iter().map(ReserveCard::card).collect();
        cards.sort_unstable();
        cards
    };
    let observed = cards(&before);

    // 乱数だけを替える。山札は順の無い集まりなので、集まりは変わらない。
    game.renew_random(9);
    let after = PlayerKnowledge::observe(&game, seat).expect("knowledge");
    assert_eq!(cards(&after), observed, "the deck's cards do not change");
}

#[test]
fn a_board_assembled_from_the_truth_is_the_truth() {
    let db = db();
    let mut game = world(
        &db,
        &[BLANK_SPELL],
        &[1, 2, 3],
        &[SUMMON_SPELL, 1],
        &[1, 2, 3, 4],
        5,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, SUMMON_SPELL);
    for seat in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, seat).expect("knowledge");
        let hidden = OpponentHidden::from_truth(&game, seat);
        let mut assembled = knowledge
            .board()
            .assemble(seat, knowledge.own(), &hidden, 0);
        let mut truth = game.clone();
        // 山札は順の無い集まりで、`Game` の等値比較はその並びによらない。消滅は種類の順にそろえる。
        let own = &mut truth.players[seat.index()];
        own.banished.sort_unstable();
        truth.detach_with_seed(0);
        assembled.detach_with_seed(0);
        assert_eq!(assembled, truth, "{seat:?}");
        assert_eq!(assembled.state_hash(), truth.state_hash());
    }
}

#[test]
fn a_constrained_random_is_unknown_to_the_deck_owner() {
    let db = db();
    // 候補が秘密の乱数の範囲と結果は、デッキの持ち主も知らない（持ち主の知識に出来事が無い）。
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[SUMMON_SPELL],
        &[1, 2, BLANK_SPELL, BLANK_SPELL],
        3,
    );
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, SUMMON_SPELL);
    for seat in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, seat).expect("knowledge");
        assert!(
            !knowledge.events().iter().any(|e| matches!(
                e,
                cardsim_belief::KnowledgeEvent::Random {
                    class: cardsim_core::RandomClass::Constrained,
                    ..
                }
            )),
            "{seat:?}"
        );
    }
}

/// デッキの並びは誰にも見えない [rule:visible.counts]。
#[test]
fn the_deck_order_is_unknown_to_the_deck_owner() {
    let db = db();
    // 同じ多重集合で、`Vec` の並びだけが違う。山札は順の無い集まりなので、持ち主の知識も等しい。
    let make = |reverse: bool| {
        let mut game = world(&db, &[], &[1; 6], &[], &[1, 2, 3, 4, 5, 6, 1, 2], 1);
        let p = &mut game.players[Seat::Second.index()];
        if reverse {
            let reversed: Vec<_> = p.deck.cards().iter().rev().cloned().collect();
            p.deck = reversed.into();
        }
        game
    };
    let (a, b) = (make(false), make(true));
    assert_ne!(
        a.player(Seat::Second).deck.cards(),
        b.player(Seat::Second).deck.cards(),
        "the second deck vector is reversed"
    );
    for seat in [Seat::First, Seat::Second] {
        assert_eq!(
            PlayerKnowledge::observe(&a, seat).expect("knowledge"),
            PlayerKnowledge::observe(&b, seat).expect("knowledge"),
            "{seat:?}"
        );
    }
}

#[test]
fn the_banished_cards_do_not_depend_on_the_deck_order() {
    let db = db();
    // 山札は同じカードIDの3枚（状態はすべて違う）と、2の2枚。
    let play_dedupe = |order: &[usize]| {
        let mut game = world(&db, &[DEDUPE_SPELL], &[1, 1, 1, 2, 2], &[], &[3; 4], 1);
        game.players[0].deck[1].state_mut().cost = cardsim_core::Timed::settled(1);
        game.players[0].deck[2].state_mut().cost = cardsim_core::Timed::settled(2);
        // 封をした後の並べ替え：同じ個体の集まりで、並びだけを変える。
        let deck = game.player(Seat::First).deck.cards().to_vec();
        let permuted: Vec<_> = order.iter().map(|&i| deck[i].clone()).collect();
        game.players[0].deck = permuted.into();
        play(&mut game, &db, Seat::First, DEDUPE_SPELL);
        game
    };
    let a = play_dedupe(&[0, 1, 2, 3, 4]);
    let b = play_dedupe(&[2, 0, 1, 3, 4]);
    let banished = |g: &Game| g.player(Seat::First).banished.clone();
    assert_eq!(banished(&a), banished(&b), "the deck order decides nothing");
    let ka = PlayerKnowledge::observe(&a, Seat::First).expect("knowledge");
    let kb = PlayerKnowledge::observe(&b, Seat::First).expect("knowledge");
    assert_eq!(ka, kb);
}

#[test]
fn the_reserve_deck_compares_without_the_vector_order() {
    // `Reserve` のデッキは順の無い集まり。並びだけが違う2つは等しい。
    use cardsim_belief::Reserve;
    use cardsim_core::{InstanceId, ReserveCard};
    let card = |id: u32, card: u32| ReserveCard::new(InstanceId(id), CardId::new(card));
    let a = Reserve {
        hand: vec![card(9, 1)],
        deck: vec![card(1, 2), card(2, 1), card(3, 2)],
    };
    let b = Reserve {
        hand: vec![card(9, 1)],
        deck: vec![card(3, 2), card(1, 2), card(2, 1)],
    };
    assert_eq!(a, b, "the deck vector order is not part of the reserve");
}

#[test]
fn a_hand_ability_that_worked_leaves_nothing_in_the_opponent_knowledge() {
    let db = db();
    // 片方の手札でだけ、スペルブーストでコストが下がる能力が働く。相手には見えない。
    let mut a = world(
        &db,
        &[],
        &[1; 6],
        &[BOOST_SPELL, DISCOUNT_FOLLOWER, 1],
        &[3; 4],
        1,
    );
    let mut b = world(&db, &[], &[1; 6], &[BOOST_SPELL, 2, 1], &[3; 4], 1);
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
        play(game, &db, Seat::Second, BOOST_SPELL);
    }
    // スペルのプレイと `BOOST_SPELL` の効果の2回ぶん下がる。
    assert_eq!(
        a.player(Seat::Second).hand[0].state().cost.permanent(),
        -2,
        "the ability worked in the first game"
    );
    assert_same_for_first_but_not_for_second(&a, &b);
}

#[test]
fn a_hand_transform_leaves_no_gap_in_the_public_numbers() {
    let db = db();
    // 片方の手札でだけ変身が起きる。後で場に出るユニットのIDと、後の起点グループの番号に差が出ない。
    let mut a = world(
        &db,
        &[],
        &[1; 6],
        &[BOOST_SPELL, GROWING_SPELL, 1],
        &[3; 4],
        1,
    );
    let mut b = world(&db, &[], &[1; 6], &[BOOST_SPELL, 2, 1], &[3; 4], 1);
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
        play(game, &db, Seat::Second, BOOST_SPELL);
        play(game, &db, Seat::Second, 1);
    }
    assert_eq!(
        a.player(Seat::Second).board[0].id,
        b.player(Seat::Second).board[0].id
    );
    assert_same_for_first_but_not_for_second(&a, &b);
}

#[test]
fn the_number_of_hand_cards_a_public_card_transforms_is_hidden() {
    let db = db();
    // 公開のスペルが手札のコスト1以下すべてを変身させる。適合する枚数は持ち主だけが知る。
    let mut a = world(
        &db,
        &[],
        &[1; 6],
        &[ZONE_TRANSFORM_SPELL, 1, 2, BLANK_SPELL],
        &[3; 4],
        1,
    );
    let mut b = world(
        &db,
        &[],
        &[1; 6],
        &[ZONE_TRANSFORM_SPELL, 1, BLANK_SPELL, BLANK_SPELL],
        &[3; 4],
        1,
    );
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
        play(game, &db, Seat::Second, ZONE_TRANSFORM_SPELL);
        play(game, &db, Seat::Second, GROWN_TOKEN);
    }
    assert_same_for_first_but_not_for_second(&a, &b);
}

#[test]
fn the_number_of_cards_a_kind_transform_changes_is_hidden() {
    let db = db();
    // 種類がまとめて変わる効果の枚数は持ち主だけが知る。後のIDに差が出ない。
    let mut a = world(
        &db,
        &[],
        &[1; 6],
        &[KIND_TRANSFORM_SPELL, 4],
        &[2, 2, 5, 6],
        1,
    );
    let mut b = world(
        &db,
        &[],
        &[1; 6],
        &[KIND_TRANSFORM_SPELL, 4],
        &[2, 5, 5, 6],
        1,
    );
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
        play(game, &db, Seat::Second, KIND_TRANSFORM_SPELL);
        play(game, &db, Seat::Second, 4);
    }
    assert_same_for_first_but_not_for_second(&a, &b);
}

#[test]
fn a_published_transformed_card_does_not_tell_how_many_transforms_happened() {
    let db = db();
    // 変身した2枚のうち2枚目をプレイする対局と、変身した1枚をプレイする対局。個体のIDの差が知識に出ない。
    let mut a = world(
        &db,
        &[],
        &[1; 6],
        &[BOOST_SPELL, GROWING_SPELL, GROWING_SPELL, 1],
        &[3; 4],
        1,
    );
    let mut b = world(
        &db,
        &[],
        &[1; 6],
        &[BOOST_SPELL, GROWING_SPELL, 1, 2],
        &[3; 4],
        1,
    );
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
        play(game, &db, Seat::Second, BOOST_SPELL);
        let hand = game
            .player(Seat::Second)
            .hand
            .iter()
            .rposition(|c| c.card() == CardId::new(GROWN_TOKEN))
            .expect("a token");
        game.step(&db, Action::Play { hand }).expect("play");
    }
    assert_same_for_first_but_not_for_second(&a, &b);
}

// 手札のフォロワーを選ぶ能力の、選べるカードがある対局と無い対局。選んだかどうかは見えない [rule:choose.hand-hidden]。
#[test]
fn whether_a_hand_card_was_chosen_is_hidden() {
    let db = db();
    for chooser in [CHOOSE_BUFF_FOLLOWER, CHOOSE_TRANSFORM_FOLLOWER] {
        let mut a = world(
            &db,
            &[],
            &[1; 6],
            &[chooser, 1, BLANK_SPELL],
            &[BLANK_SPELL; 4],
            1,
        );
        let mut b = world(
            &db,
            &[],
            &[1; 6],
            &[chooser, BLANK_SPELL, BLANK_SPELL],
            &[BLANK_SPELL; 4],
            1,
        );
        for game in [&mut a, &mut b] {
            end_turn(game, &db);
            play(game, &db, Seat::Second, chooser);
        }
        // 片方だけ選択の段階に入る。
        choose_hand(&mut a, &db, 0);
        assert!(!matches!(b.phase, Phase::Choosing(_)), "nothing to choose");
        // 同じ個体をプレイする。後の出来事の番号にも差が出ない。
        for game in [&mut a, &mut b] {
            let hand = game
                .player(Seat::Second)
                .hand
                .iter()
                .rposition(|c| c.card() == CardId::new(BLANK_SPELL))
                .expect("a spell");
            game.step(&db, Action::Play { hand }).expect("play");
        }
        assert_same_for_first_but_not_for_second(&a, &b);
    }
}

// 記録の有無で盤面は変わらない。隠れた個体のIDの進みも同じ。
#[test]
fn a_sealed_and_an_unsealed_board_transform_alike() {
    let db = db();
    for (spell, hand) in [
        (BOOST_SPELL, [BOOST_SPELL, GROWING_SPELL, 1]),
        (ZONE_TRANSFORM_SPELL, [ZONE_TRANSFORM_SPELL, 1, BLANK_SPELL]),
    ] {
        let mut sealed = world(&db, &[], &[1; 6], &hand, &[BLANK_SPELL; 4], 1);
        let mut unsealed = sealed.clone();
        unsealed.detach_with_seed(1);
        for game in [&mut sealed, &mut unsealed] {
            end_turn(game, &db);
            play(game, &db, Seat::Second, spell);
        }
        assert!(unsealed.trace().is_none());
        assert_eq!(sealed.state_hash(), unsealed.state_hash());
    }
}

#[test]
fn a_remembered_hand_choice_stays_hidden_after_a_group_transform() {
    use cardsim_core::effect::Target;
    use cardsim_core::{Ability, CardDef, CardKind, ChoiceFilter, Effect, Trigger};
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(CHOOSE_BUFF_FOLLOWER),
        name: "belief test chooser".into(),
        kind: CardKind::Follower,
        cost: 0,
        atk: 1,
        life: 1,
        abilities: vec![
            Ability::new(
                Trigger::Fanfare,
                Effect::Seq(vec![
                    Effect::Remember(Target::Chosen(0)),
                    Effect::Transform(Target::AllyHandCards, CardId::new(GROWN_TOKEN)),
                    Effect::Buff(Target::Remembered, 1, 1),
                ]),
            )
            .choose(ChoiceFilter::AllyHandFollower, 1),
        ],
        ..Default::default()
    });
    let mut a = world(
        &db,
        &[],
        &[1; 6],
        &[CHOOSE_BUFF_FOLLOWER, 1, BLANK_SPELL],
        &[BLANK_SPELL; 4],
        1,
    );
    let mut b = world(
        &db,
        &[],
        &[1; 6],
        &[CHOOSE_BUFF_FOLLOWER, BLANK_SPELL, BLANK_SPELL],
        &[BLANK_SPELL; 4],
        1,
    );
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
        play(game, &db, Seat::Second, CHOOSE_BUFF_FOLLOWER);
    }
    choose_hand(&mut a, &db, 0);
    for game in [&a, &b] {
        let knowledge = PlayerKnowledge::observe(game, Seat::First).expect("knowledge");
        let truth = Hypothesis::from_truth(game, Seat::First).expect("sealed");
        let report = check(&db, &knowledge, &truth);
        assert!(report.passed(), "{report:?}");
    }
    assert_same_for_first_but_not_for_second(&a, &b);
}

/// 手札から消滅したカードは持ち主だけが知る。相手には消滅したことだけが見える [rule:leave.banish-hand-hidden]。
/// 手札の枚数の増減は両者に見える [rule:visible.counts]。
#[test]
fn a_banished_hand_card_stays_with_its_owner() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[BANISH_HAND_SPELL, 1], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, BANISH_HAND_SPELL);

    for seat in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, seat).expect("knowledge");
        let mut banished = 0;
        for event in knowledge.events() {
            if let KnowledgeEvent::Leave {
                to: LeaveTo::Banished,
                from: ReserveZone::Hand,
                cards,
                kinds,
                ..
            } = event
            {
                banished += 1;
                if seat == Seat::Second {
                    assert!(
                        matches!(cards, Reveal::Known(_)),
                        "the owner knows the individual"
                    );
                    assert!(
                        matches!(kinds, Reveal::Known(_)),
                        "the owner knows the kind"
                    );
                } else {
                    assert!(
                        matches!(cards, Reveal::Hidden),
                        "the opponent does not know the individual"
                    );
                    assert!(
                        matches!(kinds, Reveal::Hidden),
                        "the opponent does not know the kind"
                    );
                }
            }
        }
        assert_eq!(banished, 1, "{seat:?}: one hand card is banished");
    }
}

/// 手札からランダムに選んだ結果は持ち主だけが知る [rule:visible.random-result]。
#[test]
fn the_owner_sees_the_hand_banish_random() {
    let db = db();
    let mut game = world(&db, &[], &[1; 6], &[BANISH_HAND_SPELL, 1], &[3, 3, 3], 1);
    end_turn(&mut game, &db);
    play(&mut game, &db, Seat::Second, BANISH_HAND_SPELL);

    for seat in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, seat).expect("knowledge");
        let random = knowledge
            .events()
            .iter()
            .filter(|event| matches!(event, KnowledgeEvent::Random { .. }))
            .count();
        if seat == Seat::Second {
            assert_eq!(random, 1, "the owner sees the chosen card");
        } else {
            assert_eq!(random, 0, "the opponent does not see the chosen card");
        }
    }
}

/// 手札の証拠アミュレットを1枚乱数で捨てる選択も、候補数と結果は持ち主だけが知る [rule:visible.random-result]。
/// 捨てたカードも持ち主だけが知り、相手には手札から墓場へ1枚動いたことだけが見える [rule:discard.hidden]。
#[test]
fn the_owner_sees_the_hand_clue_discard_random_candidates_and_result() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 6],
        &[DISCARD_CLUE_SPELL, CLUE_AMULET, CLUE_AMULET, 1],
        &[3, 3, 3],
        1,
    );
    end_turn(&mut game, &db);
    let clues: Vec<(usize, _)> = game
        .player(Seat::Second)
        .hand
        .iter()
        .enumerate()
        .filter(|&(_, h)| h.card() == CardId::new(CLUE_AMULET))
        .map(|(i, h)| (i, h.id))
        .collect();
    assert_eq!(clues.len(), 2, "two candidates");
    play(&mut game, &db, Seat::Second, DISCARD_CLUE_SPELL);

    let remaining: Vec<_> = game
        .player(Seat::Second)
        .hand
        .iter()
        .filter(|h| h.card() == CardId::new(CLUE_AMULET))
        .map(|h| h.id)
        .collect();
    assert_eq!(remaining.len(), 1, "one clue is discarded");
    let discarded = clues
        .iter()
        .position(|&(_, id)| id != remaining[0])
        .expect("one candidate is discarded");

    for seat in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, seat).expect("knowledge");
        let random: Vec<_> = knowledge
            .events()
            .iter()
            .filter_map(|event| match event {
                KnowledgeEvent::Random { n, value, .. } => Some((n, value)),
                _ => None,
            })
            .collect();
        if seat == Seat::Second {
            assert_eq!(random.len(), 1, "the owner sees the random");
            assert_eq!(
                random[0].0.known().copied(),
                Some(2),
                "the owner sees the two candidates"
            );
            let chosen = random[0]
                .1
                .known()
                .cloned()
                .expect("the owner sees the chosen value");
            // 選んだ時点の手札は、プレイしたスペルが抜けた後の [CLUE_AMULET, CLUE_AMULET, 1, …]。
            // 2枚のクルーは0番目と1番目なので、先のクルーを捨てたなら0、後のクルーなら1。
            let remaining_clue = clues
                .iter()
                .position(|&(_, id)| id == remaining[0])
                .expect("the remaining clue");
            let position = u8::from(discarded >= remaining_clue);
            assert_eq!(
                chosen,
                cardsim_core::RandomValue::HandCard {
                    seat: Seat::Second,
                    position,
                    card: CardId::new(CLUE_AMULET),
                },
                "the owner sees which candidate was chosen"
            );
        } else {
            assert_eq!(random.len(), 0, "the opponent does not see the random");
        }

        let (kinds, len) = knowledge
            .events()
            .iter()
            .find_map(|event| match event {
                KnowledgeEvent::Leave {
                    seat: Seat::Second,
                    to: LeaveTo::Cemetery,
                    from: ReserveZone::Hand,
                    kinds,
                    len,
                    ..
                } => Some((kinds, *len)),
                _ => None,
            })
            .expect("the discard leaves the hand for the cemetery");
        assert_eq!(len, 1, "both see that one card was discarded");
        if seat == Seat::Second {
            assert_eq!(
                kinds.known(),
                Some(&vec![CardId::new(CLUE_AMULET)]),
                "the owner sees the discarded clue"
            );
        } else {
            assert!(
                kinds.known().is_none(),
                "the opponent does not see the discarded card"
            );
        }
    }
}

/// 手札の起点グループを記録して射影する。`extra` は同じ出来事から作った追加の記録。
fn group_trace(origin: HandOrigin, controller: Seat, extra: Option<Event>) -> Trace {
    let mut trace = Trace::new();
    if let Some(event) = extra {
        trace.push(event);
    }
    let group = trace.alloc_group();
    trace.push(Event::HandGroupQueued {
        group,
        controller,
        origin,
        snapshot: Latent::new(
            vec![(InstanceId(10), CardId::new(1))],
            SeatSet::of(controller),
        ),
        subject: Some(InstanceId(10)),
        public: HandPublic {
            leader_life: 20,
            combo: 0,
            active: Some(Seat::First),
        },
    });
    trace
}

fn projected_group(trace: &Trace, observer: Seat, controller: Seat) -> (HandOrigin, bool) {
    project(trace, observer)
        .into_iter()
        .find_map(|event| match event {
            KnowledgeEvent::HandGroupQueued {
                controller: c,
                origin,
                snapshot,
                ..
            } if c == controller => Some((origin, matches!(snapshot, Reveal::Known(_)))),
            _ => None,
        })
        .expect("the hand group is projected")
}

/// 非公開の欄が無い手札の起点は、両プレイヤーに同じ形で見える。
/// 手札のスナップショットは持ち主だけに見える。
#[test]
fn public_hand_origins_are_visible_to_both_observers() {
    let origins = [
        HandOrigin::AllyAmuletEngaged {
            card: CardId::new(9),
            tribes: Tribes::CLUE,
        },
        HandOrigin::AllyEvolved {
            kind: EvolutionKind::Evolved,
            method: EvolutionMethod::Points,
            card: CardId::new(1),
            tribes: Tribes::OFFICER,
            keywords: Keywords::WARD,
        },
        HandOrigin::EnemySuperEvolved {
            kind: EvolutionKind::SuperEvolved,
            method: EvolutionMethod::Points,
            card: CardId::new(1),
            tribes: Tribes::PIXIE,
            keywords: Keywords::STORM,
        },
        HandOrigin::CardEnters {
            entered: CardId::new(1),
            tribes: Tribes::OFFICER,
            keywords: Keywords::WARD,
            super_evolved: true,
        },
        HandOrigin::AllyFollowerLeft,
        HandOrigin::EarthRite,
        HandOrigin::Spellboosted,
    ];
    for origin in origins {
        let trace = group_trace(origin.clone(), Seat::Second, None);
        for observer in [Seat::First, Seat::Second] {
            let (projected, known) = projected_group(&trace, observer, Seat::Second);
            assert_eq!(known, observer == Seat::Second, "{origin:?} snapshot");
            assert_eq!(projected, origin, "{origin:?} for {observer:?}");
        }
    }
}

/// 引いたカードの起点は、引いたカード・コスト・キーワードを持ち主にだけ見せ、
/// 同じドローの `Enter` がカードを伏せるのと同じ側に伏せる。
#[test]
fn a_drawn_hand_origin_hides_with_the_drawn_enter() {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(200),
        name: "belief hidden drawn card".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 1,
        life: 1,
        keywords: Keywords::WARD,
        ..Default::default()
    });
    let mut game = world(&db, &[DRAW_SPELL], &[200, 1, 1], &[], &[1; 6], 1);
    let values = common::next_draw_value(&game, Seat::First, 200);
    play_with(&mut game, &db, Seat::First, DRAW_SPELL, values);
    let drawn_id = game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(200))
        .expect("the drawn card is in hand")
        .id;
    for observer in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, observer).expect("knowledge");
        let events = knowledge.events();
        let enter_cards = events
            .iter()
            .find_map(|event| match event {
                KnowledgeEvent::Enter {
                    seat: Seat::First,
                    zone: ReserveZone::Hand,
                    source: KnowledgeSource::Drawn { .. },
                    cards,
                    ..
                } => Some(cards),
                _ => None,
            })
            .expect("the draw enters the hand");
        let known = matches!(enter_cards, Reveal::Known(ids) if ids.contains(&drawn_id));
        let (card, cost, keywords) = events
            .iter()
            .find_map(|event| match event {
                KnowledgeEvent::HandGroupQueued {
                    controller: Seat::First,
                    origin:
                        HandOrigin::Drawn {
                            card,
                            cost,
                            keywords,
                        },
                    ..
                } => Some((*card, *cost, *keywords)),
                _ => None,
            })
            .expect("the drawn hand origin is queued");
        assert_eq!(card.is_some(), known, "{observer:?}: card visibility");
        assert_eq!(cost.is_some(), known, "{observer:?}: cost visibility");
        assert_eq!(
            keywords != Keywords::NONE,
            known,
            "{observer:?}: keyword visibility"
        );
        if observer == Seat::First {
            assert_eq!(card, Some(CardId::new(200)));
            assert_eq!(cost, Some(2));
            assert_eq!(keywords, Keywords::WARD);
        } else {
            assert_eq!(card, None);
            assert_eq!(cost, None);
            assert_eq!(keywords, Keywords::NONE);
        }
    }
}

/// `Leave(Played)` はプレイしたカードを公開する。手札の起点ではコスト変更の有無を持ち主だけに見せる。
#[test]
fn a_played_hand_origin_hides_only_the_cost_change_from_the_opponent() {
    let db = db();
    let mut game = world(&db, &[1], &[1; 6], &[], &[1; 6], 1);
    game.players[Seat::First.index()].hand[0].state_mut().cost = cardsim_core::Timed::settled(-1);
    play(&mut game, &db, Seat::First, 1);
    for observer in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, observer).expect("knowledge");
        let events = knowledge.events();
        let (public_play, leave_known) = events
            .iter()
            .find_map(|event| match event {
                KnowledgeEvent::Leave {
                    seat: Seat::First,
                    to: LeaveTo::Played,
                    played: Some(public_play),
                    cards,
                    kinds,
                    ..
                } => Some((
                    public_play.clone(),
                    matches!(cards, Reveal::Known(_)) && matches!(kinds, Reveal::Known(_)),
                )),
                _ => None,
            })
            .expect("the play leaves the hand");
        let mut origins = Vec::new();
        for event in events {
            match event {
                KnowledgeEvent::HandGroupQueued {
                    controller: Seat::First,
                    origin: HandOrigin::CardPlayed { played },
                    ..
                }
                | KnowledgeEvent::HandGroupResolved {
                    controller: Seat::First,
                    origin: HandOrigin::CardPlayed { played },
                    ..
                } => origins.push(*played),
                _ => {}
            }
        }
        assert!(
            !origins.is_empty(),
            "{observer:?}: the played origin exists"
        );
        for origin in origins {
            assert_eq!(
                origin.card,
                CardId::new(1),
                "{observer:?}: the played card is public"
            );
            assert_eq!(
                origin.enhanced,
                public_play.enhance > 0,
                "{observer:?}: enhance matches the public play"
            );
            if observer == Seat::First {
                assert_eq!(origin.cost_changed_follower, Some(true));
            } else {
                assert_eq!(origin.cost_changed_follower, None);
            }
        }
        assert!(leave_known, "{observer:?}: the played card is public");
    }
}

/// ターン終了時の条件を決めた手札の起点は、その条件と手札の個体を持ち主にだけ見せ、
/// 同じ起点グループの手札のスナップショットを伏せるのと同じ側に伏せる。
#[test]
fn an_own_turn_end_origin_hides_settled_conditions_with_the_hand_snapshot() {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(201),
        name: "belief hidden turn end card".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(cardsim_core::effect::Event::TurnEnd(TurnSide::Own)).at(Zone::HAND),
            Effect::If(Cond::ComboAtLeast(1), Box::new(Effect::Seq(Vec::new()))),
        )],
        ..Default::default()
    });
    let mut game = world(&db, &[201], &[1; 6], &[], &[1; 6], 1);
    let hand_id = game.player(Seat::First).hand[0].id;
    end_turn(&mut game, &db);
    for observer in [Seat::First, Seat::Second] {
        let knowledge = PlayerKnowledge::observe(&game, observer).expect("knowledge");
        let (settled, known) = knowledge
            .events()
            .iter()
            .find_map(|event| match event {
                KnowledgeEvent::HandGroupQueued {
                    controller: Seat::First,
                    origin: HandOrigin::OwnTurnEnd { settled },
                    snapshot,
                    ..
                } => Some((settled.clone(), matches!(snapshot, Reveal::Known(_)))),
                _ => None,
            })
            .expect("the turn-end hand origin is queued");
        assert_eq!(
            settled.is_empty(),
            !known,
            "{observer:?}: settled visibility follows the snapshot"
        );
        if observer == Seat::First {
            assert!(
                settled.iter().any(|((id, _), _)| *id == hand_id),
                "the owner sees the settled entry for the hand card"
            );
        } else {
            assert!(settled.is_empty(), "the opponent sees no settled entry");
        }
    }
}

/// 相手が先に非公開の変身をしても、相手の手札の能力が使う選択肢のまとまりの番号は観測者には変わらない。
#[test]
fn a_secret_transform_before_a_hand_option_does_not_shift_the_option_group() {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(300),
        name: "belief test turn end option".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(cardsim_core::effect::Event::TurnEnd(TurnSide::Own)).at(Zone::HAND),
            Effect::Seq(vec![
                Effect::AddToHand(CardId::new(ADDED_TOKEN), cardsim_core::Value::Const(1)),
                Effect::RandomOptions(
                    cardsim_core::OptionReveal::Owner,
                    1,
                    vec![
                        Effect::Grant(cardsim_core::effect::Target::Added, Keywords::BANE.into()),
                        Effect::Grant(cardsim_core::effect::Target::Added, Keywords::WARD.into()),
                    ],
                ),
            ]),
        )],
        ..Default::default()
    });
    let mut a = world(
        &db,
        &[],
        &[1; 6],
        &[BOOST_SPELL, GROWING_SPELL, 300, 1],
        &[3; 4],
        1,
    );
    let mut b = world(&db, &[], &[1; 6], &[BOOST_SPELL, 2, 300, 1], &[3; 4], 1);
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
        play(game, &db, Seat::Second, BOOST_SPELL);
        end_turn(game, &db);
    }
    assert_same_for_first_but_not_for_second(&a, &b);
}
