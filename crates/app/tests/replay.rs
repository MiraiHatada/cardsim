//! 再生時の手の区切り、再生に渡す値、CPUの手の受け取りと対局への適用。

use std::sync::Arc;

use cardsim_app::{
    Action, AgentKind, CardId, Cards, Chosen, DeckFile, Declaration, GameSetup, Match, MomentEvent,
    MoveList, MoveOrigin, MoveSpan, ReplayMove, Seat, Session, Visibility,
};
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, CardDb, CardDef, CardKind, Class, Effect, Game, Phase, Pick, Rng, Trigger,
};
use cardsim_eumenides::GreedyAgent;
use cardsim_testcards::{PICK_ENEMY_SPELL, PICK_HAND_SPELL};

mod common;

/// 対局の `seed` に混ぜて、CPUの乱数の `seed` を作る値。実装の値を手で写す。
const AGENT_SEED_SALT: u64 = 0x5EED_A6E7;

/// 両方の手札が見える。
const OPEN: Visibility = Visibility {
    hand_face_up: [true, true],
};
/// 先攻の手札だけが見える。
const FIRST_ONLY: Visibility = Visibility {
    hand_face_up: [true, false],
};
/// 後攻の手札だけが見える。
const SECOND_ONLY: Visibility = Visibility {
    hand_face_up: [false, true],
};

fn start(cards: &Cards, decks: [&DeckFile; 2], agents: [&str; 2], seed: u64) -> Session {
    let players = [
        cardsim_app::deck_player(decks[0], agents[0]),
        cardsim_app::deck_player(decks[1], agents[1]),
    ];
    let lists = [decks[0].deck_list().expand(), decks[1].deck_list().expand()];
    Session::start(cards, GameSetup::new(seed, lists, players)).expect("the test decks are valid")
}

fn test_start(cards: &Cards, agents: [&str; 2], seed: u64) -> Session {
    start(
        cards,
        [&common::test_sword(), &common::test_dragon()],
        agents,
        seed,
    )
}

/// プレイすると選択を求められる `card` のプレイ行動。
fn play_that_asks(game: &Game, cards: &Cards, card: CardId) -> Option<Action> {
    let Phase::Main(seat) = game.phase else {
        return None;
    };
    game.legal_actions(cards.db()).into_iter().find(|&action| {
        let Action::Play { hand } = action else {
            return false;
        };
        let is_card = game
            .player(seat)
            .hand
            .get(hand)
            .is_some_and(|held| held.card() == card);
        let mut after = game.clone();
        is_card
            && after.step(cards.db(), action).is_ok()
            && matches!(after.phase, Phase::Choosing(_))
    })
}

/// `seat` が `card` をプレイして選択を求められる盤面まで進めた対局と、そのプレイ。
fn before_a_choice(cards: &Cards, seat: Seat, card: CardId) -> (Session, Action) {
    for seed in 0..40 {
        let mut session = test_start(cards, ["human", "human"], seed);
        let found = common::drive_to(&mut session, cards, &mut Rng::new(seed), |game| {
            game.phase == Phase::Main(seat) && play_that_asks(game, cards, card).is_some()
        });
        if found {
            let play = play_that_asks(session.game(), cards, card).expect("found above");
            return (session, play);
        }
    }
    panic!("no board where the card asks for a choice");
}

/// 選択中の盤面で、最初の合法な `Choose`。
fn first_choice(session: &Session, cards: &Cards) -> Action {
    session
        .game()
        .legal_actions(cards.db())
        .into_iter()
        .find(|action| matches!(action, Action::Choose(_)))
        .expect("a choice is legal")
}

fn last_span(session: &Session, visibility: Visibility) -> MoveSpan {
    *MoveList::of(session, visibility)
        .moves()
        .last()
        .expect("a move was made")
}

/// 宣言から確定の `Choose` までが1手で、‹ › は選択の途中で止まらない。
#[test]
fn a_move_runs_from_the_declaration_to_the_confirming_choice() {
    let cards = common::test_cards();
    let (mut session, play) = before_a_choice(&cards, Seat::First, PICK_HAND_SPELL);
    let before = session.len() - 1;
    let count = MoveList::of(&session, OPEN).moves().len();
    assert!(session.apply(&cards, play));
    assert!(session.apply(&cards, first_choice(&session, &cards)));
    let moves = MoveList::of(&session, OPEN);
    assert_eq!(moves.moves().len(), count + 1, "one move for two actions");
    assert_eq!(
        last_span(&session, OPEN),
        MoveSpan {
            start: before,
            declared: before + 1,
            confirmed: before + 2,
            end: before + 2,
        }
    );
    assert_eq!(moves.waiting(), None);
    assert_eq!(moves.latest(), before + 2);
    assert_eq!(moves.previous_stop(before + 2), Some(before));
    assert_eq!(moves.next_stop(before), Some(before + 2));
    // ログの行で選択の途中へ移っても、前後はその手の両端。
    assert_eq!(moves.previous_stop(before + 1), Some(before));
    assert_eq!(moves.next_stop(before + 1), Some(before + 2));
}

/// 人が選んでいる途中の最新の盤面は「入力待ち」で、区切りにしない。
#[test]
fn a_choice_still_being_made_waits_for_input() {
    let cards = common::test_cards();
    let (mut session, play) = before_a_choice(&cards, Seat::First, PICK_HAND_SPELL);
    let before = session.len() - 1;
    let count = MoveList::of(&session, OPEN).moves().len();
    assert!(session.apply(&cards, play));

    let moves = MoveList::of(&session, OPEN);
    assert_eq!(moves.moves().len(), count);
    assert_eq!(moves.waiting(), Some(before + 1));
    assert_eq!(moves.previous_stop(before + 1), Some(before));
    assert_eq!(moves.next_stop(before), Some(before + 1));
}

/// 見せていない手札の選択は、途中でも確定しても、区切りの数に出ない。
#[test]
fn hidden_choices_do_not_show_in_the_number_of_moves() {
    let cards = common::test_cards();
    let (mut session, play) = before_a_choice(&cards, Seat::Second, PICK_HAND_SPELL);
    let before = session.len() - 1;
    let count = MoveList::of(&session, FIRST_ONLY).moves().len();
    assert!(session.apply(&cards, play));

    let choosing = MoveList::of(&session, FIRST_ONLY);
    assert_eq!(
        choosing.moves().len(),
        count,
        "the choice is not a move yet"
    );
    assert_eq!(choosing.waiting(), None, "the viewer does not choose");
    assert_eq!(choosing.latest(), before + 1);
    assert_eq!(
        choosing.moves().last().map(|span| span.end),
        Some(before + 1),
        "the hidden step belongs to the previous move"
    );

    assert!(session.apply(&cards, first_choice(&session, &cards)));
    let decided = MoveList::of(&session, FIRST_ONLY);
    assert_eq!(decided.moves().len(), count + 1);
    assert_eq!(last_span(&session, FIRST_ONLY).start, before);
}

/// エクストラPPの有効化は、見えるなら1手、見えないなら続く手に含める [rule:extra-pp.arm-hidden]。
#[test]
fn a_hidden_extra_pp_switch_joins_the_next_move() {
    let cards = common::test_cards();
    let (mut session, arm_at) = (0..60)
        .find_map(|seed| {
            let mut session = test_start(&cards, ["human", "human"], seed);
            common::drive_to(&mut session, &cards, &mut Rng::new(seed), |game| {
                common::can_arm_then_spend(game, &cards)
            })
            .then(|| {
                let at = session.len() - 1;
                (session, at)
            })
        })
        .expect("a board where the extra PP can be armed");
    let hidden_count = MoveList::of(&session, FIRST_ONLY).moves().len();
    let seen_count = MoveList::of(&session, OPEN).moves().len();

    assert!(session.apply(&cards, Action::ArmExtraPp));
    assert_eq!(
        MoveList::of(&session, OPEN).moves().len(),
        seen_count + 1,
        "a visible switch is a move"
    );
    let armed = MoveList::of(&session, FIRST_ONLY);
    assert_eq!(armed.moves().len(), hidden_count);
    assert_eq!(
        armed.latest(),
        arm_at + 1,
        "the last move reaches the latest board"
    );

    let pp = session.game().player(Seat::Second).pp;
    let spend = session
        .game()
        .legal_actions(cards.db())
        .into_iter()
        .find(|action| {
            matches!(action, Action::Play { hand }
                if session.game().player(Seat::Second).hand[*hand]
                    .cost(cards.db().get(session.game().player(Seat::Second).hand[*hand].card()))
                    > pp)
        })
        .expect("a play that spends the extra PP");
    assert!(session.apply(&cards, spend));
    while matches!(session.game().phase, Phase::Choosing(_)) {
        assert!(session.apply(&cards, first_choice(&session, &cards)));
    }
    let moves = MoveList::of(&session, FIRST_ONLY);
    assert_eq!(moves.moves().len(), hidden_count + 1);
    let span = last_span(&session, FIRST_ONLY);
    assert_eq!(span.start, arm_at, "the switch is part of the play");
    assert_eq!(span.declared, arm_at + 2);
    // 解除も同じ扱い。
    let (mut session, _) = (0..60)
        .find_map(|seed| {
            let mut session = test_start(&cards, ["human", "human"], seed);
            common::drive_to(&mut session, &cards, &mut Rng::new(seed), |game| {
                common::can_arm_then_spend(game, &cards)
            })
            .then_some((session, seed))
        })
        .expect("a board where the extra PP can be armed");
    let count = MoveList::of(&session, FIRST_ONLY).moves().len();
    assert!(session.apply(&cards, Action::ArmExtraPp));
    assert!(session.disarm_extra_pp());
    assert_eq!(MoveList::of(&session, FIRST_ONLY).moves().len(), count);
    assert_eq!(MoveList::of(&session, OPEN).moves().len(), seen_count + 2);
}

/// 後攻の人にまだ見せていない先攻のマリガンは、区切りに出ない [fact:screen.mulligan]。
#[test]
fn the_first_mulligan_is_not_a_move_until_the_second_player_decides() {
    let cards = common::test_cards();
    let mut session = test_start(&cards, ["greedy", "human"], 3);
    assert!(session.apply(&cards, Action::Mulligan { swap: 1 }));
    let undecided = MoveList::of(&session, SECOND_ONLY);
    assert_eq!(undecided.moves().len(), 0);
    assert_eq!(undecided.previous_stop(undecided.latest()), None);
    assert_eq!(MoveList::of(&session, OPEN).moves().len(), 1);

    assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
    assert_eq!(MoveList::of(&session, SECOND_ONLY).moves().len(), 2);
}

fn replay_of(
    cards: &Cards,
    session: &Session,
    visibility: Visibility,
    origin: MoveOrigin,
) -> ReplayMove {
    cards
        .replay_move(
            session,
            last_span(session, visibility),
            visibility,
            origin,
            true,
        )
        .expect("the span is in the history")
}

/// 人が今入力した手は確定の直前の盤面から、ほかは宣言の前の盤面から始める。
#[test]
fn an_input_move_starts_from_the_board_just_before_the_confirmation() {
    let cards = common::test_cards();
    let (mut session, play) = before_a_choice(&cards, Seat::First, PICK_HAND_SPELL);
    let before = session.len() - 1;
    assert!(session.apply(&cards, play));
    assert!(session.apply(&cards, first_choice(&session, &cards)));
    let board = |step: usize| {
        cards
            .board_at(&session, step, OPEN)
            .expect("in the history")
    };
    let input = replay_of(&cards, &session, OPEN, MoveOrigin::Input);
    assert_eq!(input.start, board(before + 1));
    assert_eq!(input.end, board(before + 2));
    let other = replay_of(&cards, &session, OPEN, MoveOrigin::Other);
    assert_eq!(other.start, board(before));
    assert_eq!(other.end, board(before + 2));
}

/// 経過の生成を省いても、終わりの盤面と宣言は変わらない。
#[test]
fn moments_are_built_only_when_asked_for() {
    let cards = common::test_cards();
    let (mut session, play) = before_a_choice(&cards, Seat::First, PICK_HAND_SPELL);
    assert!(session.apply(&cards, play));
    assert!(session.apply(&cards, first_choice(&session, &cards)));
    let with = replay_of(&cards, &session, OPEN, MoveOrigin::Other);
    let without = cards
        .replay_move(
            &session,
            last_span(&session, OPEN),
            OPEN,
            MoveOrigin::Other,
            false,
        )
        .expect("the span is in the history");
    assert!(!with.moments.is_empty());
    assert_eq!(without.moments, Vec::new());
    assert_eq!(with.end, without.end);
    assert_eq!(with.declaration, without.declaration);
}

/// 見せていない手札の位置と、そこから選んだことは入れない [rule:choose.hand-hidden]。
#[test]
fn a_hidden_hand_keeps_the_positions_out_of_the_replay() {
    let cards = common::test_cards();
    let (mut session, play) = before_a_choice(&cards, Seat::First, PICK_HAND_SPELL);
    let Action::Play { hand } = play else {
        panic!("the move plays a card");
    };
    assert!(session.apply(&cards, play));
    let choice = first_choice(&session, &cards);
    let Action::Choose(Pick::Hand(slot)) = choice else {
        panic!("the spell picks a hand card");
    };
    assert!(session.apply(&cards, choice));
    let seen = replay_of(&cards, &session, OPEN, MoveOrigin::Other);
    assert_eq!(
        seen.declaration,
        Some(Declaration::Play {
            seat: Seat::First,
            hand: Some(hand),
        })
    );
    assert_eq!(
        seen.chosen,
        vec![Chosen::Hand {
            seat: Seat::First,
            slot,
        }]
    );
    let hidden = replay_of(&cards, &session, SECOND_ONLY, MoveOrigin::Other);
    assert_eq!(
        hidden.declaration,
        Some(Declaration::Play {
            seat: Seat::First,
            hand: None,
        })
    );
    assert_eq!(hidden.chosen, Vec::new());
}

/// 場の相手を選んだことは、手札を見せていない席でも残る。
#[test]
fn a_chosen_board_unit_is_kept_for_a_hidden_hand() {
    let cards = common::test_cards();
    let (mut session, play) = before_a_choice(&cards, Seat::Second, PICK_ENEMY_SPELL);
    let enemy_units: Vec<_> = session
        .game()
        .player(Seat::First)
        .board
        .iter()
        .map(|unit| unit.id)
        .collect();
    assert!(session.apply(&cards, play));
    let choice = first_choice(&session, &cards);
    let Action::Choose(Pick::Enemy(index)) = choice else {
        panic!("the spell picks an enemy follower");
    };
    assert!(session.apply(&cards, choice));
    let replay = replay_of(&cards, &session, FIRST_ONLY, MoveOrigin::Other);
    assert_eq!(replay.chosen, vec![Chosen::Unit(enemy_units[index])]);
}

const LAST_WORDS: u32 = 1;
const PLAIN: u32 = 2;
const ERASER: u32 = 3;

fn last_words_db() -> CardDb {
    let follower = |id: u32, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: format!("test follower {id}"),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities,
        ..Default::default()
    };
    let mut db = CardDb::new();
    db.insert(follower(
        LAST_WORDS,
        vec![Ability::new(Trigger::last_words(), Effect::Draw(1.into()))],
    ));
    db.insert(follower(PLAIN, Vec::new()));
    db.insert(CardDef {
        id: CardId::new(ERASER),
        name: "test eraser".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::LoseLastWords(Target::EnemyFollowers),
        )],
        ..Default::default()
    });
    db
}

/// 先攻が `enemy` を1体出し、後攻が「【ラストワード】を失う」呪文を使った手の経過。
fn moments_of_erasing(enemy: u32) -> Vec<MomentEvent> {
    let db = last_words_db();
    let catalog = cardsim_testcards::catalog_of(&db);
    let table = cardsim_testcards::table_of(&db);
    let cards = Cards::from_parts(db, catalog, table);
    let players = [
        cardsim_app::PlayerRecord::new(
            None,
            cardsim_app::SeatClass::Class(Class::Sword),
            cardsim_app::AgentRecord::new("human"),
        ),
        cardsim_app::PlayerRecord::new(
            None,
            cardsim_app::SeatClass::Class(Class::Dragon),
            cardsim_app::AgentRecord::new("human"),
        ),
    ];
    let decks = [vec![CardId::new(enemy); 40], vec![CardId::new(ERASER); 40]];
    let mut session = Session::start(&cards, GameSetup::new(1, decks, players)).expect("the decks");
    for action in [
        Action::Mulligan { swap: 0 },
        Action::Mulligan { swap: 0 },
        Action::Play { hand: 0 },
        Action::EndTurn,
        Action::Play { hand: 0 },
    ] {
        assert!(session.apply(&cards, action), "{action:?}");
    }
    replay_of(&cards, &session, OPEN, MoveOrigin::Other)
        .moments
        .into_iter()
        .map(|moment| moment.event)
        .filter(|event| matches!(event, MomentEvent::LastWordsLost { .. }))
        .collect()
}

#[test]
fn losing_last_words_is_shown_only_when_there_is_something_to_lose() {
    assert_eq!(moments_of_erasing(LAST_WORDS).len(), 1);
    assert_eq!(moments_of_erasing(PLAIN), Vec::new());
}

/// CPU同士の対局。CPUの手を受け取るたびに対局に適用し、終局まで進める。
fn batched(cards: &Arc<Cards>, seed: u64) -> Match {
    let session = test_start(cards, ["greedy", "greedy"], seed);
    let mut matched = Match::from_session(cards.clone(), session, AgentKind::Greedy, seed);
    while let Some(job) = matched.start_agent() {
        assert!(matched.receive_agent(job.think()));
        assert!(matched.commit_agent());
        assert!(
            !matches!(matched.session().game().phase, Phase::Choosing(_)),
            "no board stays in the middle of a choice"
        );
    }
    matched
}

/// 確定まで続けて選ばせても、選ぶ手と乱数の進み方は、1つずつ選ばせたときと同じ。
#[test]
fn batched_choices_play_the_same_game_as_one_action_at_a_time() {
    let cards = Arc::new(common::test_cards());
    let mut choices = 0;
    let mut chose_hand = false;
    let mut chose_enemy = false;
    // 3局のうちに手札と相手の場からそれぞれ1回以上選ぶ。
    for seed in [0, 2, 5] {
        let mut one_by_one = test_start(&cards, ["greedy", "greedy"], seed);
        let mut greedy = GreedyAgent::new(seed ^ AGENT_SEED_SALT);
        while !one_by_one.is_over() {
            one_by_one
                .step_agent(&cards, &mut greedy)
                .expect("the agent acts");
        }
        let matched = batched(&cards, seed);
        let actions = |session: &Session| -> Vec<(Option<Action>, u64)> {
            session
                .steps()
                .iter()
                .map(|step| (step.action, step.game.state_hash()))
                .collect()
        };
        assert_eq!(
            actions(matched.session()),
            actions(&one_by_one),
            "seed {seed}"
        );
        for step in one_by_one.steps() {
            if let Some(Action::Choose(pick)) = step.action {
                choices += 1;
                chose_hand |= matches!(pick, Pick::Hand(_));
                chose_enemy |= matches!(pick, Pick::Enemy(_));
            }
        }
    }
    assert!(choices > 0, "the games must have choices");
    assert!(
        chose_hand && chose_enemy,
        "the games must have hand and enemy choices"
    );
}

fn cpu_match(cards: &Arc<Cards>, seed: u64) -> Match {
    let session = test_start(cards, ["greedy", "greedy"], seed);
    Match::from_session(cards.clone(), session, AgentKind::Greedy, seed)
}

/// 受け取った手は、過去の手を見ている間は持ち続け、最新に戻ったら入る。
#[test]
fn a_received_move_waits_while_a_past_board_is_shown() {
    let cards = Arc::new(common::test_cards());
    let mut matched = cpu_match(&cards, 2);
    let job = matched.start_agent().expect("the agent's turn");
    assert!(matched.receive_agent(job.think()));
    assert!(matched.commit_agent());
    let len = matched.session().len();
    let job = matched.start_agent().expect("the agent's turn");
    assert!(matched.receive_agent(job.think()));
    assert!(!matched.thinking(), "the job is done");
    assert!(matched.has_agent_move());
    assert!(
        matched.start_agent().is_none(),
        "no job while a move is held"
    );
    assert!(matched.goto(0));
    assert!(!matched.commit_agent());
    assert!(matched.has_agent_move(), "the move is not thrown away");
    assert_eq!(matched.session().len(), len);
    assert!(matched.goto(len - 1));
    assert!(matched.commit_agent());
    assert!(matched.session().len() > len);
    assert!(!matched.has_agent_move());
    assert!(!matched.commit_agent(), "a move enters only once");
}

/// 履歴の版が変わったら、変更前に受け取った手を適用せずに捨てる。
#[test]
fn a_received_move_is_dropped_when_the_history_changes() {
    let cards = Arc::new(common::test_cards());
    let mut matched = cpu_match(&cards, 4);
    let len = matched.session().len();
    let job = matched.start_agent().expect("the agent's turn");
    assert!(matched.receive_agent(job.think()));
    assert!(matched.resume(77));
    assert!(!matched.has_agent_move());
    assert!(!matched.commit_agent());
    assert_eq!(matched.session().len(), len);
    assert!(matched.start_agent().is_some(), "the agent thinks again");
}
