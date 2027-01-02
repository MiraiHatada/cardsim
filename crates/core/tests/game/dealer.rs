//! 乱数を引くたびに進行役に結果を尋ねる。進行役が希望すれば、出来事も起きた順に知らせる。

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::cards::primitives::{SPELL, spell_db};
use crate::common::*;
use cardsim_core::effect::{Target, TurnSide, Watch};
use cardsim_core::moments::Moment;
use cardsim_core::{
    Ability, Action, ActionError, CardDb, CardDef, CardFilter, CardId, CardKind, Class, Dealer,
    Effect, Event, FollowerStats, Game, HiddenGame, InstanceId, Keywords, Latent, Notice, Pick,
    Question, RandomClass, RandomValue, ReserveState, Seat, SeatSet, SetupError, Stage, StageKind,
    StepError, Unanswered, Values, ValuesFailure, ViewEvent, Zone,
};

/// 1回の問い合わせの控え。
struct Asked {
    class: RandomClass,
    seat: Seat,
    turn: u32,
    values: Vec<RandomValue>,
}

/// 決めた答えを順に返し、問い合わせの内容と `finish` の呼び出し回数を記録する進行役。
struct Script {
    /// 戻ったのが預けたものだと確かめる印。
    tag: u32,
    /// 問いの順の答え。尽きたら0番。
    answers: Vec<Option<usize>>,
    /// `finish` の返り値。
    accept: bool,
    asked: Vec<Asked>,
    finished: usize,
}

impl Script {
    fn new(tag: u32, answers: &[Option<usize>]) -> Self {
        Self {
            tag,
            answers: answers.to_vec(),
            accept: true,
            asked: Vec::new(),
            finished: 0,
        }
    }

    /// 預けた印・尋ねられた回数・`finish` の回数。
    fn calls(&self) -> (u32, usize, usize) {
        (self.tag, self.asked.len(), self.finished)
    }
}

impl Dealer for Script {
    fn deal(&mut self, question: &Question<'_>) -> Option<usize> {
        let answer = self
            .answers
            .get(self.asked.len())
            .copied()
            .unwrap_or(Some(0));
        self.asked.push(Asked {
            class: question.class(),
            seat: question.seat(),
            turn: question.turn(),
            values: (0..question.count()).map(|i| question.value(i)).collect(),
        });
        answer
    }

    fn finish(&mut self) -> bool {
        self.finished += 1;
        self.accept
    }
}

fn plain(seat: Seat, card: u32) -> RandomValue {
    RandomValue::DeckCard {
        seat,
        card: CardId::new(card),
        state: None,
    }
}

fn with_state(seat: Seat, card: u32, state: ReserveState) -> RandomValue {
    RandomValue::DeckCard {
        seat,
        card: CardId::new(card),
        state: Some(Box::new(state)),
    }
}

/// 攻撃力の変化だけを持つ状態。
fn buffed() -> ReserveState {
    ReserveState {
        atk_mod: 1,
        ..ReserveState::default()
    }
}

/// 先攻のメインフェイズ。先攻の手札はテスト用のスペル1枚だけ。
fn casting(effect: Effect, seed: u64) -> (CardDb, Game) {
    let db = spell_db(effect, None);
    let game = crate::cards::primitives::setup(&db, seed);
    (db, game)
}

const CAST: Action = Action::Play { hand: 0 };

fn deck_ids(game: &Game, seat: Seat) -> Vec<InstanceId> {
    game.player(seat).deck.iter().map(|card| card.id).collect()
}

/// `seat` の山札を中身の無い札にする。
fn hide_deck(game: &Game, seat: Seat) -> HiddenGame {
    game.hide(&deck_ids(game, seat)).expect("a whole deck")
}

fn forty() -> [Vec<CardId>; 2] {
    [deck(1, 40), deck(1, 40)]
}

#[test]
fn a_failed_deck_check_returns_the_dealer_without_asking() {
    let db = db();
    let (dealer, result) = Game::new_with(&db, [deck(1, 3), deck(1, 40)], Script::new(11, &[]));
    assert_eq!(
        result,
        Err(SetupError::DeckTooSmall {
            seat: Seat::First,
            len: 3
        })
    );
    assert_eq!(dealer.calls(), (11, 0, 0));
}

#[test]
fn an_illegal_action_returns_the_dealer_without_asking() {
    let db = db();
    let game = build_game(&db, forty(), 1);
    let (dealer, result) = game.step_with(&db, Action::Choose(Pick::Done), Script::new(12, &[]));
    assert_eq!(result.err(), Some(StepError::Illegal));
    assert_eq!(dealer.calls(), (12, 0, 0));
}

#[test]
fn a_quitting_dealer_stops_the_action_without_finishing() {
    let db = db();
    let game = build_game(&db, forty(), 1);
    let (dealer, result) = game.step_with(&db, Action::EndTurn, Script::new(13, &[None]));
    assert_eq!(result.err(), Some(StepError::Stopped));
    assert_eq!(dealer.calls(), (13, 1, 0));
}

#[test]
fn an_answer_outside_the_candidates_stops_the_action_without_finishing() {
    let (db, mut game) = casting(Effect::Draw(1.into()), 1);
    set_deck(&mut game, Seat::First, &[1, 1, 1, 1]);
    let (dealer, result) = game.step_with(&db, CAST, Script::new(14, &[Some(4)]));
    assert_eq!(result.err(), Some(StepError::OutOfRange));
    assert_eq!(dealer.calls(), (14, 1, 0));

    let (dealer, result) = Game::new_with(&db, forty(), Script::new(15, &[Some(40)]));
    assert_eq!(result, Err(SetupError::OutOfRange));
    assert_eq!(dealer.calls(), (15, 1, 0));
}

/// 中身の無い札だけの山札から1枚引いた後、条件に合うカードを引こうとして止まる盤面。
fn draw_then_search_an_unseen_deck() -> (CardDb, HiddenGame) {
    let (db, game) = casting(
        Effect::Seq(vec![
            Effect::Draw(1.into()),
            Effect::DrawHighestCost(CardFilter::ANY),
        ]),
        1,
    );
    let hidden = hide_deck(&game, Seat::First);
    (db, hidden)
}

#[test]
fn an_unseen_card_stops_the_action_without_finishing() {
    let (db, hidden) = draw_then_search_an_unseen_deck();
    let turn = hidden.turn();
    let (dealer, result) = hidden.step_with(&db, CAST, Script::new(16, &[]));
    assert_eq!(result.err(), Some(StepError::Unseen { turn }));
    assert_eq!(dealer.calls(), (16, 1, 0));
}

#[test]
fn an_unseen_card_wins_over_values_left_over() {
    let (db, hidden) = draw_then_search_an_unseen_deck();
    let turn = hidden.turn();
    let unseen = RandomValue::UnseenDeckCard { seat: Seat::First };
    let values = Values::new(vec![unseen.clone(), unseen]);
    let (values, result) = hidden.step_with(&db, CAST, values);
    assert_eq!(result.err(), Some(StepError::Unseen { turn }));
    assert_eq!(values.failure(), None);
}

#[test]
fn a_finished_action_asks_to_finish_once() {
    let db = db();
    let (dealer, game) = Game::new_with(&db, forty(), Script::new(17, &[]));
    assert_eq!(dealer.calls(), (17, 8, 1));
    let game = game.expect("the opening hands are drawn");

    // マリガンで何も戻さない手は運を引かない。
    let swap_nothing = Action::Mulligan { swap: 0 };
    let (dealer, result) = game
        .clone()
        .step_with(&db, swap_nothing, Script::new(18, &[]));
    assert!(result.is_ok());
    assert_eq!(dealer.calls(), (18, 0, 1));

    let refusing = Script {
        accept: false,
        ..Script::new(19, &[])
    };
    let (dealer, result) = game.step_with(&db, swap_nothing, refusing);
    assert_eq!(result.err(), Some(StepError::Stopped));
    assert_eq!(dealer.calls(), (19, 0, 1));

    let refusing = Script {
        accept: false,
        ..Script::new(20, &[])
    };
    let (dealer, result) = Game::new_with(&db, forty(), refusing);
    assert_eq!(result, Err(SetupError::Stopped));
    assert_eq!(dealer.calls(), (20, 8, 1));
}

#[test]
fn every_entrance_returns_the_dealer_when_it_quits() {
    let db = db();

    // 初手の1枚目。
    let (dealer, result) = Game::new_with(&db, forty(), Script::new(21, &[None]));
    assert_eq!(result, Err(SetupError::Stopped));
    assert_eq!(dealer.calls(), (21, 1, 0));
    assert_eq!(dealer.asked[0].values.len(), 40);
    assert_eq!(dealer.asked[0].seat, Seat::First);
    assert_eq!(dealer.asked[0].class, RandomClass::Constrained);

    // 後攻の初手の途中。
    let mut answers = vec![Some(0); 5];
    answers.push(None);
    let (dealer, result) = Game::new_with(&db, forty(), Script::new(22, &answers));
    assert_eq!(result, Err(SetupError::Stopped));
    assert_eq!(dealer.calls(), (22, 6, 0));
    assert_eq!(dealer.asked[5].seat, Seat::Second);
    assert_eq!(dealer.asked[5].values.len(), 39);

    let game = build_game(&db, forty(), 1);

    let (dealer, result) = game
        .clone()
        .step_with(&db, Action::EndTurn, Script::new(23, &[None]));
    assert_eq!(result.err(), Some(StepError::Stopped));
    assert_eq!(dealer.calls(), (23, 1, 0));
    assert_eq!(dealer.asked[0].turn, game.turn + 1);

    let (dealer, result) =
        game.clone()
            .step_recording_with(&db, Action::EndTurn, Script::new(24, &[None]));
    assert_eq!(result.err(), Some(StepError::Stopped));
    assert_eq!(dealer.calls(), (24, 1, 0));

    let hidden = game.hide(&[]).expect("nothing to hide");
    let (dealer, result) = hidden.step_with(&db, Action::EndTurn, Script::new(25, &[None]));
    assert_eq!(result.err(), Some(StepError::Stopped));
    assert_eq!(dealer.calls(), (25, 1, 0));
}

#[test]
fn quitting_at_the_second_of_three_draws_asks_twice() {
    let (db, game) = casting(Effect::Draw(3.into()), 1);
    let (dealer, result) = game.step_with(&db, CAST, Script::new(31, &[Some(0), None]));
    assert_eq!(result.err(), Some(StepError::Stopped));
    assert_eq!(dealer.calls(), (31, 2, 0));
}

#[test]
fn the_candidates_list_every_copy_in_deck_order() {
    let (db, mut game) = casting(Effect::Draw(1.into()), 1);
    set_deck(&mut game, Seat::First, &[1, 1, 2, 1]);
    let (dealer, result) = game.step_with(&db, CAST, Script::new(41, &[]));
    assert!(result.is_ok());
    let first = |card| plain(Seat::First, card);
    assert_eq!(
        dealer.asked[0].values,
        [first(1), first(1), first(2), first(1)]
    );
}

#[test]
fn any_copy_answered_takes_the_first_one_in_the_deck() {
    let (db, mut game) = casting(Effect::Draw(1.into()), 1);
    set_deck(&mut game, Seat::First, &[1, 2, 1, 1]);
    let ids = deck_ids(&game, Seat::First);
    for (answer, expected) in [(0, ids[0]), (1, ids[1]), (2, ids[0]), (3, ids[0])] {
        let (_, result) = game
            .clone()
            .step_with(&db, CAST, Script::new(0, &[Some(answer)]));
        let drawn = result.expect("the draw");
        let hand = &drawn.player(Seat::First).hand;
        assert_eq!(hand.last().map(|card| card.id), Some(expected), "{answer}");
    }
}

/// 中身が同じなら、山札の順ではなく進行役に見せた順で最初の個体を選ぶ。
#[test]
fn any_copy_answered_takes_the_first_one_among_the_shown_candidates() {
    let (db, mut game) = casting(Effect::DedupeDeck, 1);
    let older = deck_card(&mut game, 1);
    let newer = deck_card(&mut game, 1);
    let mut changed = deck_card(&mut game, 1);
    changed.state_mut().atk_mod = 1;
    let (older_id, changed_id) = (older.id, changed.id);
    // 山札では新しい個体が先に並ぶ。同名の候補は状態順に並び、状態も同じなら個体ID順に並ぶ。
    player_mut(&mut game, Seat::First).deck = vec![newer, older, changed].into();
    let first = plain(Seat::First, 1);
    for (answer, kept) in [(0, older_id), (1, older_id), (2, changed_id)] {
        let (dealer, result) = game
            .clone()
            .step_with(&db, CAST, Script::new(0, &[Some(answer)]));
        let after = result.expect("the duplicates are removed");
        assert_eq!(
            dealer.asked[0].values,
            [
                first.clone(),
                first.clone(),
                with_state(Seat::First, 1, buffed())
            ]
        );
        assert_eq!(deck_ids(&after, Seat::First), [kept], "{answer}");
    }
}

#[test]
fn a_game_without_a_seed_refuses_the_plain_step() {
    let db = db();
    let (_, game) = Game::new_with(&db, forty(), Script::new(0, &[]));
    let mut game = game.expect("the opening hands are drawn");
    let before = game.clone();
    let swap_nothing = Action::Mulligan { swap: 0 };

    assert_eq!(game.step(&db, swap_nothing), Err(ActionError::Unseeded));
    assert_eq!(
        game.step(&db, Action::EndTurn),
        Err(ActionError::Unseeded),
        "an illegal action is refused for the missing seed first"
    );
    assert_eq!(
        game.step_recording(&db, swap_nothing).err(),
        Some(ActionError::Unseeded)
    );
    assert_eq!(
        game.clone().step(&db, swap_nothing),
        Err(ActionError::Unseeded)
    );
    assert_eq!(game, before);
    assert_eq!(game.state_hash(), before.state_hash());

    let mut renewed = game.clone();
    renewed.renew_random(3);
    assert_eq!(renewed.step(&db, swap_nothing), Ok(()));
    game.detach_with_seed(3);
    assert_eq!(game.step(&db, swap_nothing), Ok(()));
}

/// 等値比較に入らない記録と経過も、断った手では変わらない。
#[test]
fn a_refused_plain_step_keeps_the_trace_and_records_no_moments() {
    let db = db();
    let (_, unseeded) = Game::new_with(&db, forty(), Script::new(0, &[]));
    let unseeded = unseeded.expect("the opening hands are drawn");
    let seeded = Game::new(&db, forty(), 0).expect("valid decks");
    let events = |game: &Game| -> Vec<Event> {
        let trace = game.trace().expect("the game is sealed");
        trace.events().cloned().collect()
    };
    for (start, error) in [
        (unseeded, ActionError::Unseeded),
        (seeded, ActionError::Illegal),
    ] {
        let mut game = start.clone();
        assert_eq!(game.step(&db, Action::EndTurn), Err(error.clone()));
        assert_eq!(game.step_recording(&db, Action::EndTurn).err(), Some(error));
        assert_eq!(game, start);
        assert_eq!(events(&game), events(&start));
        assert!(!game.is_recording_moments());
    }
}

#[test]
fn a_seeded_game_goes_on_with_the_plain_step_after_a_dealt_one() {
    let db = db();
    let zero = Game::new(&db, forty(), 0).expect("valid decks");
    assert_eq!(zero.clone().step(&db, Action::Mulligan { swap: 0 }), Ok(()));

    let game = build_game(&db, forty(), 0);
    let (_, dealt) = game.step_with(&db, Action::EndTurn, Script::new(0, &[]));
    let mut dealt = dealt.expect("the turn ends");
    assert_eq!(dealt.step(&db, Action::EndTurn), Ok(()));
}

#[test]
fn games_can_be_sent_and_shared_between_threads() {
    fn require<T: Send + Sync>() {}
    require::<Game>();
    require::<HiddenGame>();
}

/// 引いたときに、手札で相手のリーダーとフォロワー全体にダメージを与えるフォロワー。
const DRAWN_SWEEPER: u32 = 120;

/// 後攻のターン開始時に `DRAWN_SWEEPER` を引く。手札で働く能力が先攻のリーダーとフォロワー2体にダメージを与える。
/// 段のある出来事と、後攻だけが知る出来事がある。
fn sweeping_turn_end() -> (CardDb, Game) {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(DRAWN_SWEEPER),
        name: "drawn: 1 damage to the enemy leader and followers".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(cardsim_core::effect::Event::Drawn).at(Zone::HAND),
            Effect::Damage(Target::EnemyFollowersAndLeader, 1.into()),
        )],
        ..Default::default()
    });
    let mut game = build_game(&db, forty(), 9);
    set_deck(&mut game, Seat::Second, &[DRAWN_SWEEPER, DRAWN_SWEEPER]);
    for id in [700, 701] {
        let unit = make_unit(id, 1, CardKind::Follower, 1, 5, Keywords::NONE, 0);
        player_mut(&mut game, Seat::First).board.push(unit);
    }
    (db, game)
}

/// 乱数で進めた手と、その結果を進行役が答えた手で経過が一致する。
/// 段のある出来事と片方のプレイヤーだけが知る出来事を含む手で確かめる。
#[test]
fn a_dealt_step_records_the_same_moments_as_the_random_step() {
    let (db, game) = sweeping_turn_end();
    let start = game.trace().expect("the game is sealed").len();
    let mut random = game.clone();
    let expected = random
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    let values = drawn_values(&random, start);

    let (values, result) = game.step_recording_with(&db, Action::EndTurn, Values::new(values));
    let (dealt, moments) = result.unwrap_or_else(|error| panic!("{error:?}: {values:?}"));
    assert_eq!(dealt.state_hash(), random.state_hash());
    assert!(!dealt.is_recording_moments());
    let parts = |moments: &[Moment]| -> Vec<_> {
        moments
            .iter()
            .map(|m| (m.event, m.known_to, m.stage, m.game.state_hash()))
            .collect()
    };
    assert_eq!(parts(&moments), parts(&expected));
    let damage = |first| {
        moments.iter().any(|m| {
            m.stage
                .is_some_and(|stage| stage.kind == StageKind::Damage && stage.first == first)
        })
    };
    assert!(damage(true) && damage(false), "a stage of several moments");
    assert!(
        moments
            .iter()
            .any(|m| m.known_to == SeatSet::of(Seat::Second)),
        "a moment only its owner knows"
    );
}

/// 封をした盤面の記録から先頭の `start` 件を除いて集めた乱数の値。
fn drawn_values(game: &Game, start: usize) -> Vec<RandomValue> {
    game.trace()
        .expect("the game is sealed")
        .events()
        .skip(start)
        .filter_map(|event| match event {
            Event::Random { value, .. } => Some(value.truth.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn values_replay_the_opening_and_a_turn_of_a_seeded_game() {
    let db = db();
    let decks = [
        [deck(1, 20), deck(2, 20)].concat(),
        [deck(3, 20), deck(4, 20)].concat(),
    ];
    let mut random = Game::new(&db, decks.clone(), 5).expect("valid decks");
    let opening = drawn_values(&random, 0);
    let (opening, replayed) = Game::new_with(&db, decks, Values::new(opening));
    let mut replayed = replayed.unwrap_or_else(|error| panic!("{error:?}: {opening:?}"));
    assert_eq!(replayed.state_hash(), random.state_hash());

    let swap_all = Action::Mulligan { swap: 0b1111 };
    for action in [swap_all, swap_all, Action::EndTurn] {
        let start = random.trace().expect("the game is sealed").len();
        random.step(&db, action).expect("a legal action");
        let values = Values::new(drawn_values(&random, start));
        let (values, result) = replayed.step_with(&db, action, values);
        replayed = result.unwrap_or_else(|error| panic!("{error:?}: {values:?}"));
        assert_eq!(replayed.state_hash(), random.state_hash());
        assert_eq!(
            replayed.clone().step(&db, Action::EndTurn),
            Err(ActionError::Unseeded),
            "a dealt step gives no seed"
        );
    }
    let (_, recorded) = replayed.step_recording_with(&db, Action::EndTurn, Script::new(0, &[]));
    let (mut recorded, _) = recorded.expect("the turn ends");
    assert_eq!(
        recorded.step(&db, Action::EndTurn),
        Err(ActionError::Unseeded)
    );
}

#[test]
fn values_keep_why_they_did_not_go_through() {
    let (db, mut game) = casting(Effect::Draw(2.into()), 1);
    set_deck(&mut game, Seat::First, &[1, 2]);
    let turn = game.turn;
    let first = |card| plain(Seat::First, card);
    let run = |values: Vec<RandomValue>| {
        let (values, result) = game.clone().step_with(&db, CAST, Values::new(values));
        (result.err(), values.into_failure())
    };

    assert_eq!(run(vec![first(2), first(1)]), (None, None));
    assert_eq!(
        run(vec![first(2)]),
        (
            Some(StepError::Stopped),
            Some(ValuesFailure::Exhausted(Box::new(Unanswered {
                class: RandomClass::Constrained,
                seat: Seat::First,
                turn,
                candidates: vec![first(1)],
            })))
        )
    );
    assert_eq!(
        run(vec![first(3)]),
        (Some(StepError::Stopped), Some(ValuesFailure::Mismatch))
    );
    assert_eq!(
        run(vec![first(2), first(1), first(1)]),
        (Some(StepError::Stopped), Some(ValuesFailure::Leftover))
    );
}

/// 各候補を指定した値と総当たりで比較し、結果を記録して手を止める進行役。
struct Compare {
    probes: Vec<RandomValue>,
    /// 候補ごとの、値の並びに対する `equals` の結果。
    equals: Vec<Vec<bool>>,
    /// 候補ごとの、値を作って比べた結果。
    by_value: Vec<Vec<bool>>,
    /// 候補ごとの、値の並びに対する `RandomValue::matches` の結果。
    matches: Vec<Vec<bool>>,
}

impl Compare {
    fn new(probes: Vec<RandomValue>) -> Self {
        Self {
            probes,
            equals: Vec::new(),
            by_value: Vec::new(),
            matches: Vec::new(),
        }
    }
}

impl Dealer for Compare {
    fn deal(&mut self, question: &Question<'_>) -> Option<usize> {
        for i in 0..question.count() {
            let value = question.value(i);
            let probes = &self.probes;
            self.equals
                .push(probes.iter().map(|p| question.equals(i, p)).collect());
            self.by_value
                .push(probes.iter().map(|p| value == *p).collect());
            self.matches
                .push(probes.iter().map(|p| value.matches(p)).collect());
        }
        None
    }
}

#[test]
fn a_candidate_equals_only_the_value_of_its_own_contents() {
    let (db, mut game) = casting(Effect::Draw(1.into()), 1);
    set_deck(&mut game, Seat::First, &[1, 1]);
    player_mut(&mut game, Seat::First).deck[1]
        .state_mut()
        .atk_mod = 1;
    let probes = vec![
        plain(Seat::First, 1),
        with_state(Seat::First, 1, ReserveState::default()),
        with_state(Seat::First, 1, buffed()),
        plain(Seat::Second, 1),
        plain(Seat::First, 2),
        RandomValue::UnseenDeckCard { seat: Seat::First },
    ];
    let (compare, _) = game.step_with(&db, CAST, Compare::new(probes));
    let expected = [
        vec![true, false, false, false, false, false],
        vec![false, false, true, false, false, false],
    ];
    assert_eq!(compare.equals, expected);
    assert_eq!(compare.by_value, expected);
}

/// 中身の無い札は、値の列では中身のある値に当たらず、`matches` では当たる。
#[test]
fn an_unseen_candidate_matches_a_content_value_but_does_not_equal_it() {
    let (db, game) = casting(Effect::Draw(1.into()), 1);
    let hidden = hide_deck(&game, Seat::First);
    let unseen = RandomValue::UnseenDeckCard { seat: Seat::First };
    let actual = plain(Seat::First, 1);
    let probes = vec![
        actual.clone(),
        unseen.clone(),
        RandomValue::UnseenDeckCard { seat: Seat::Second },
    ];

    let (compare, _) = hidden.clone().step_with(&db, CAST, Compare::new(probes));
    assert!(!compare.equals.is_empty());
    assert!(
        compare
            .equals
            .iter()
            .all(|row| *row == [false, true, false])
    );
    assert_eq!(compare.equals, compare.by_value);
    assert!(compare.matches.iter().all(|row| row[1]));

    let (values, result) = hidden
        .clone()
        .step_with(&db, CAST, Values::new(vec![actual.clone()]));
    assert_eq!(result.err(), Some(StepError::Stopped));
    assert_eq!(values.failure(), Some(&ValuesFailure::Mismatch));
    assert!(unseen.matches(&actual));

    let (_, result) = hidden.step_with(&db, CAST, Values::new(vec![unseen]));
    assert!(result.is_ok());
}

/// 進行役が受け取った知らせと、その時点の盤面から読み取った値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Heard {
    event: ViewEvent,
    known_to: SeatSet,
    stage: Option<Stage>,
    hash: u64,
    /// 場に出たか破壊されたユニットが通知時に場にいれば、その体力。
    life: Option<i32>,
    /// 通知時に画面用の経過を記録しているか。盤面の写しでは必ず偽。
    recording: bool,
}

/// 進行役への呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Deal,
    Notice(ViewEvent),
    Finish,
}

/// 問い合わせ、出来事、手の完了を呼び出し順に記録する進行役。
struct Listener {
    listens: bool,
    /// 問い合わせ順に並べた答え。尽きたら0番を返す。
    answers: Vec<Option<usize>>,
    dealt: usize,
    asked_to_listen: AtomicUsize,
    calls: Vec<Call>,
    heard: Vec<Heard>,
}

impl Listener {
    fn new(listens: bool) -> Self {
        Self {
            listens,
            answers: Vec::new(),
            dealt: 0,
            asked_to_listen: AtomicUsize::new(0),
            calls: Vec::new(),
            heard: Vec::new(),
        }
    }

    /// `listens` と `notice` の呼び出し回数。
    fn listening(&self) -> (usize, usize) {
        (
            self.asked_to_listen.load(Ordering::Relaxed),
            self.heard.len(),
        )
    }

    fn parts(&self) -> Vec<(ViewEvent, SeatSet, Option<Stage>, u64)> {
        self.heard
            .iter()
            .map(|h| (h.event, h.known_to, h.stage, h.hash))
            .collect()
    }
}

impl Dealer for Listener {
    fn deal(&mut self, _: &Question<'_>) -> Option<usize> {
        let answer = self.answers.get(self.dealt).copied().unwrap_or(Some(0));
        self.dealt += 1;
        self.calls.push(Call::Deal);
        answer
    }

    fn listens(&self) -> bool {
        self.asked_to_listen.fetch_add(1, Ordering::Relaxed);
        self.listens
    }

    fn notice(&mut self, notice: &Notice<'_>) {
        let unit = match notice.event {
            ViewEvent::Entered { unit, .. } | ViewEvent::Destroyed { unit, .. } => Some(unit),
            _ => None,
        };
        let life = unit.and_then(|id| {
            let (seat, i) = notice.game.find_unit(id)?;
            Some(notice.game.player(seat).board[i].life)
        });
        self.calls.push(Call::Notice(notice.event));
        self.heard.push(Heard {
            event: notice.event,
            known_to: notice.known_to,
            stage: notice.stage,
            hash: notice.game.state_hash(),
            life,
            recording: notice.game.is_recording_moments(),
        });
    }

    fn finish(&mut self) -> bool {
        self.calls.push(Call::Finish);
        true
    }
}

fn moment_parts(moments: &[Moment]) -> Vec<(ViewEvent, SeatSet, Option<Stage>, u64)> {
    moments
        .iter()
        .map(|m| (m.event, m.known_to, m.stage, m.game.state_hash()))
        .collect()
}

#[test]
fn the_screen_and_the_dealer_hear_the_same_moments() {
    let (db, game) = sweeping_turn_end();
    let action = Action::EndTurn;

    // 画面だけ。
    let (deaf, result) = game
        .clone()
        .step_recording_with(&db, action, Listener::new(false));
    let (screen_board, screen) = result.expect("the turn ends");
    assert_eq!(deaf.listening(), (1, 0));
    // 進行役だけ。
    let (alone, result) = game.clone().step_with(&db, action, Listener::new(true));
    let alone_board = result.expect("the turn ends");
    // 両方。
    let (both, result) = game
        .clone()
        .step_recording_with(&db, action, Listener::new(true));
    let (both_board, both_screen) = result.expect("the turn ends");
    // どちらも無し。
    let (neither, result) = game.step_with(&db, action, Listener::new(false));
    let neither_board = result.expect("the turn ends");
    assert_eq!(neither.listening(), (1, 0));

    let expected = moment_parts(&screen);
    assert_eq!(alone.parts(), expected);
    assert_eq!(both.parts(), expected);
    assert_eq!(moment_parts(&both_screen), expected);
    // 進行役に見せるのは対局の盤面そのもので、写しではない。
    assert!(both.heard.iter().all(|h| h.recording));
    assert!(alone.heard.iter().all(|h| !h.recording));
    for board in [&screen_board, &alone_board, &both_board, &neither_board] {
        assert_eq!(board.state_hash(), screen_board.state_hash());
        assert!(!board.is_recording_moments());
    }

    let damage = |first| {
        screen.iter().any(|m| {
            m.stage
                .is_some_and(|stage| stage.kind == StageKind::Damage && stage.first == first)
        })
    };
    assert!(damage(true) && damage(false), "a stage of several moments");
    assert!(
        screen
            .iter()
            .any(|m| m.known_to == SeatSet::of(Seat::Second)),
        "a moment only its owner knows"
    );
}

/// 自分のターン終了時に手札にいると、相手のリーダーに1ダメージを与えるフォロワー。
const TURN_END_PINGER: u32 = 121;

#[test]
fn a_dealer_learns_that_only_the_owner_knows_a_hand_ability_starts_and_ends() {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(TURN_END_PINGER),
        name: "end of own turn, in hand: 1 damage to the enemy leader".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(cardsim_core::effect::Event::TurnEnd(TurnSide::Own)).at(Zone::HAND),
            Effect::Damage(Target::EnemyLeader, 1.into()),
        )],
        ..Default::default()
    });
    let mut game = build_game(&db, forty(), 1);
    player_mut(&mut game, Seat::First).hand = vec![make_hand_card(900, TURN_END_PINGER)];
    let (listener, result) = game.step_with(&db, Action::EndTurn, Listener::new(true));
    assert!(result.is_ok());

    let heard = &listener.heard;
    let fired = heard
        .iter()
        .position(|h| {
            matches!(
                h.event,
                ViewEvent::AbilityFired {
                    seat: Seat::First,
                    ..
                }
            )
        })
        .expect("the hand ability fires");
    let ended = heard
        .iter()
        .position(|h| matches!(h.event, ViewEvent::AbilityEnded { .. }))
        .expect("the hand ability ends");
    assert!(fired < ended);
    // 間のダメージは公開の変化なので、ここでは公開範囲を決めない。
    for at in [fired, ended] {
        assert_eq!(heard[at].known_to, SeatSet::of(Seat::First), "{heard:?}");
    }
    let after = &heard[ended + 1..];
    assert!(
        after
            .iter()
            .any(|h| matches!(h.event, ViewEvent::TurnStarted { seat: Seat::Second })),
        "the turn goes on after the hand ability"
    );
    assert!(
        after.iter().all(|h| h.known_to == SeatSet::ALL),
        "{after:?}"
    );
    assert!(
        heard[..fired].iter().all(|h| h.known_to == SeatSet::ALL),
        "{heard:?}"
    );
}

#[test]
fn asking_telling_and_finishing_come_in_the_order_they_happen() {
    let (db, mut game) = casting(Effect::Draw(2.into()), 1);
    set_deck(&mut game, Seat::First, &[1, 1, 1]);
    let (listener, result) = game.step_with(&db, CAST, Listener::new(true));
    assert!(result.is_ok());

    let (seat, card) = (Seat::First, CardId::new(SPELL));
    let drawn = ViewEvent::Drawn {
        seat,
        card: Latent::new(CardId::new(1), SeatSet::of(seat)),
    };
    assert_eq!(
        listener.calls,
        [
            Call::Notice(ViewEvent::Played {
                seat,
                card,
                paid: 1,
                enhance: 0,
                played_as: None
            }),
            Call::Notice(ViewEvent::DirectAbilityStarted {
                seat,
                source: None,
                card
            }),
            Call::Deal,
            Call::Notice(drawn),
            Call::Deal,
            Call::Notice(drawn),
            // スペルは、能力の区切りを閉じる前に墓場へ行く。
            Call::Notice(ViewEvent::PutInCemetery { seat, card }),
            Call::Notice(ViewEvent::AbilityEnded { seat, card }),
            Call::Finish,
        ]
    );
}

#[test]
fn a_notice_shows_the_board_right_after_its_event() {
    // 2/2を出して自分のフォロワーに2ダメージ。出たフォロワーは同じ手の中で破壊される。
    let (db, game) = casting(
        Effect::Seq(vec![
            Effect::Summon(CardId::new(2), 1.into()),
            Effect::Damage(Target::AllyFollowers, 2.into()),
        ]),
        1,
    );
    let (listener, result) = game.step_with(&db, CAST, Listener::new(true));
    let after = result.expect("the spell resolves");
    assert!(after.player(Seat::First).board.is_empty());

    let life = |wanted: fn(&ViewEvent) -> bool| {
        listener
            .heard
            .iter()
            .find(|h| wanted(&h.event))
            .map(|h| h.life)
    };
    assert_eq!(
        life(|e| matches!(e, ViewEvent::Entered { .. })),
        Some(Some(2)),
        "the follower is on the board with its life"
    );
    assert_eq!(
        life(|e| matches!(e, ViewEvent::Destroyed { .. })),
        Some(None),
        "the destroyed follower is gone"
    );
}

#[test]
fn a_dealer_is_asked_to_listen_once_and_only_on_a_legal_step_of_a_full_board() {
    let db = db();
    let game = build_game(&db, forty(), 1);

    let (deaf, result) = game
        .clone()
        .step_with(&db, Action::EndTurn, Listener::new(false));
    assert!(result.is_ok());
    assert_eq!(deaf.listening(), (1, 0));

    let (heeding, result) = game
        .clone()
        .step_with(&db, Action::EndTurn, Listener::new(true));
    assert!(result.is_ok());
    assert_eq!(heeding.listening().0, 1);
    assert!(!heeding.heard.is_empty());

    let (refused, result) =
        game.clone()
            .step_with(&db, Action::Choose(Pick::Done), Listener::new(true));
    assert_eq!(result.err(), Some(StepError::Illegal));
    assert_eq!(refused.listening(), (0, 0));

    let (dealer, result) = Game::new_with(&db, forty(), Listener::new(true));
    assert!(result.is_ok());
    assert_eq!(dealer.listening(), (0, 0));

    for hidden in [
        game.hide(&[]).expect("nothing to hide"),
        hide_deck(&game, Seat::Second),
    ] {
        let (dealer, result) = hidden.step_with(&db, Action::EndTurn, Listener::new(true));
        assert!(result.is_ok());
        assert_eq!(dealer.listening(), (0, 0));
    }
}

#[test]
fn a_stopped_step_tells_nothing_after_the_stop() {
    let (db, mut game) = casting(Effect::Draw(2.into()), 1);
    set_deck(&mut game, Seat::First, &[1, 1, 1]);
    let stopping = Listener {
        answers: vec![Some(0), None],
        ..Listener::new(true)
    };
    let (listener, result) = game.step_with(&db, CAST, stopping);
    assert_eq!(result.err(), Some(StepError::Stopped));

    let (seat, card) = (Seat::First, CardId::new(SPELL));
    let drawn = ViewEvent::Drawn {
        seat,
        card: Latent::new(CardId::new(1), SeatSet::of(seat)),
    };
    assert_eq!(
        listener.calls,
        [
            Call::Notice(ViewEvent::Played {
                seat,
                card,
                paid: 1,
                enhance: 0,
                played_as: None
            }),
            Call::Notice(ViewEvent::DirectAbilityStarted {
                seat,
                source: None,
                card
            }),
            Call::Deal,
            Call::Notice(drawn),
            Call::Deal,
        ]
    );
}

/// 非公開でカードを手札に加えたことは両者が知る。どのカードかは加えた側だけが知る [rule:visible.private-add]。
#[test]
fn a_privately_added_card_is_known_to_its_owner_only() {
    let (db, game) = casting(Effect::CopyEnemyHand(1), 1);
    let (listener, result) = game.step_with(&db, CAST, Listener::new(true));
    assert!(result.is_ok());
    let added = listener
        .heard
        .iter()
        .find_map(|h| match h.event {
            ViewEvent::AddedToHand { seat, card } => Some((seat, card, h.known_to)),
            _ => None,
        })
        .expect("a copy is added");
    assert_eq!(added.0, Seat::First);
    assert_eq!(added.1.known_to, SeatSet::of(Seat::First));
    assert_eq!(added.2, SeatSet::ALL);
}

/// 画面用の経過を記録しなくても、進行役にはすぐ消滅したフォロワーの攻撃力と体力も知らせる [rule:zones.board-overflow-created]。
#[test]
fn a_dealer_alone_hears_a_card_that_vanishes() {
    let (db, game) = casting(Effect::Summon(CardId::new(2), 6.into()), 1);
    let (listener, result) = game.step_with(&db, CAST, Listener::new(true));
    assert!(result.is_ok());
    let vanished: Vec<ViewEvent> = listener
        .heard
        .iter()
        .map(|h| h.event)
        .filter(|event| matches!(event, ViewEvent::Vanished { .. }))
        .collect();
    assert_eq!(
        vanished,
        [ViewEvent::Vanished {
            seat: Seat::First,
            card: CardId::new(2),
            stats: Some(FollowerStats { atk: 2, life: 2 }),
        }]
    );
}

/// 自分のターン終了時に手札で働く能力。デッキに1枚加え、場の上限を超えてフォロワーを6体出す。
const TURN_END_CROWD: u32 = 122;

/// 手札で働く能力の解決中でも、デッキの枚数の変化とすぐ消滅したカードは両者に見える [rule:visible.counts] [fact:screen.vanishing-card]。
#[test]
fn public_changes_inside_a_hand_ability_are_known_to_both() {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(TURN_END_CROWD),
        name: "end of own turn, in hand: add a card to the deck and overfill the board".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(cardsim_core::effect::Event::TurnEnd(TurnSide::Own)).at(Zone::HAND),
            Effect::Seq(vec![
                Effect::AddToDeck(CardId::new(1), 1),
                Effect::Summon(CardId::new(1), 6.into()),
            ]),
        )],
        ..Default::default()
    });
    let mut game = build_game(&db, forty(), 1);
    player_mut(&mut game, Seat::First).hand = vec![make_hand_card(900, TURN_END_CROWD)];
    let (listener, result) = game.step_with(&db, Action::EndTurn, Listener::new(true));
    assert!(result.is_ok());
    let knowers = |wanted: fn(&ViewEvent) -> bool| -> Vec<SeatSet> {
        listener
            .heard
            .iter()
            .filter(|h| wanted(&h.event))
            .map(|h| h.known_to)
            .collect()
    };
    assert_eq!(
        knowers(|e| matches!(e, ViewEvent::AbilityFired { .. })),
        [SeatSet::of(Seat::First)]
    );
    assert_eq!(
        knowers(|e| matches!(e, ViewEvent::DeckCountChanged { .. })),
        [SeatSet::ALL]
    );
    assert_eq!(
        knowers(|e| matches!(e, ViewEvent::Vanished { .. })),
        [SeatSet::ALL]
    );
}
