//! 局面を解く仕事の振る舞い。盤面は手で作り、手数は手で数える。
//!
//! ほとんどのテストは仕事をその場で実行する。

mod common;

use std::sync::{Arc, OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use cardsim_app::{
    Cards, Goal, Plan, Shortness, SolveAnswer, SolveError, SolveHandle, SolveJob, SolveOutcome,
    SolveRefusal, Standpoint, Visibility,
};
use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    Ability, Action, BoardLoss, CardDef, CardId, CardKind, Effect, Evolution, Game, Held,
    InstanceId, Keywords, Outcome, Phase, ReserveCard, ReserveMutation, ReserveZone, Seat, Timed,
    Tribes, Trigger, Unit,
};
use cardsim_solve::{Question, STACK_BYTES, solve};

use common::table_cards;

/// (card:90011110)。1/1のトークン。
const FAIRY: u32 = 90011110;
/// (card:10041310)。1コスト、相手のフォロワー1枚に2ダメージ。
const DRAGONEWT_CRUSH: u32 = 10041310;
/// (card:10031310)。1コスト、1枚引くスペル。
const FORESIGHT: u32 = 10031310;
/// (card:10021110)。1/1、【疾走】。
const QUICKBLADER: u32 = 10021110;
/// (card:10942110)。2コスト1/2、【疾走】。
const MARAUDER: u32 = 10942110;
/// (card:10061120)。
const WHITE_FOX: u32 = 10061120;

fn cards() -> Arc<Cards> {
    static CARDS: OnceLock<Arc<Cards>> = OnceLock::new();
    CARDS.get_or_init(|| Arc::new(table_cards(None))).clone()
}

/// 先攻の5ターン目。両者の手札と場、先攻の山札は空。ターン終了後に山札切れにならないように後攻の山札は残す。
fn base_game(cards: &Cards) -> Game {
    let deck: Vec<CardId> = (0..40).map(|_| CardId::new(FAIRY)).collect();
    let mut game = Game::new(cards.db(), [deck.clone(), deck], 1).expect("a valid game");
    for _ in 0..2 {
        game.step(cards.db(), Action::Mulligan { swap: 0 })
            .expect("a mulligan");
    }
    assert_eq!(game.phase, Phase::Main(Seat::First));
    for player in &mut game.players {
        player.max_pp = 10;
        player.pp = 10;
        player.ep = 0;
        player.sep = 0;
        player.turns_taken = 5;
        player.hand.clear();
        player.deck = Vec::new().into();
        player.board.clear();
    }
    game.turn = 5;
    set_deck(&mut game, Seat::Second, &[FAIRY; 5]);
    game
}

fn set_hand(game: &mut Game, seat: Seat, cards: &[u32]) {
    game.players[seat.index()].hand = cards
        .iter()
        .map(|&card| ReserveCard::new(game.alloc_id(), CardId::new(card)))
        .collect();
}

fn set_deck(game: &mut Game, seat: Seat, cards: &[u32]) {
    let deck: Vec<ReserveCard> = cards
        .iter()
        .map(|&card| ReserveCard::new(game.alloc_id(), CardId::new(card)))
        .collect();
    game.players[seat.index()].deck = deck.into();
}

/// 前のターンに出たフォロワーを場に置く。`(カード, 攻撃力, 体力, キーワード)`。
fn set_board(game: &mut Game, seat: Seat, units: &[(u32, i32, i32, Keywords)]) {
    game.players[seat.index()].board = units
        .iter()
        .map(|&(card, atk, life, keywords)| Unit {
            id: game.alloc_id(),
            card: CardId::new(card),
            kind: CardKind::Follower,
            atk,
            life,
            max_life: life,
            keywords,
            atk_parts: Timed::settled(atk),
            keyword_parts: Timed::settled(keywords),
            evolution: Evolution::None,
            entered_turn: 4,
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
            copy_source: InstanceId::NONE,
            board_loss: BoardLoss::None,
            tribes: Tribes::NONE,
        })
        .collect();
}

/// 相手の【守護】を(card:10041310) で倒してから、体力1のリーダーを攻撃すれば2手で勝つ。
/// `extra` は手札に足すカード。
fn ward_position(cards: &Cards, extra: &[u32]) -> Game {
    let mut game = base_game(cards);
    set_board(&mut game, Seat::First, &[(FAIRY, 1, 1, Keywords::NONE)]);
    set_board(
        &mut game,
        Seat::Second,
        &[(WHITE_FOX, 1, 1, Keywords::WARD)],
    );
    let mut hand = vec![DRAGONEWT_CRUSH];
    hand.extend_from_slice(extra);
    set_hand(&mut game, Seat::First, &hand);
    game.players[Seat::Second.index()].life = 1;
    game
}

const FACE_UP: Visibility = Visibility {
    hand_face_up: [true; 2],
};

fn job(cards: &Arc<Cards>, game: &Game, standpoint: Standpoint) -> (SolveJob, SolveHandle) {
    SolveJob::new(cards.clone(), game, FACE_UP, standpoint, Goal::Lethal).expect("a solvable board")
}

/// 仕事をその場で実行し、途中で渡された手順と結果を返す。
fn run(job: SolveJob) -> (Vec<Plan>, SolveOutcome) {
    let mut handed = Vec::new();
    let outcome = job.run(|plan| handed.push(plan.clone()));
    (handed, outcome)
}

/// 最短と言い切れた手順。
fn proven(outcome: &SolveOutcome) -> &Plan {
    match &outcome.answer {
        SolveAnswer::Found {
            plan,
            shortness: Shortness::Proven,
        } => plan,
        answer => panic!("the shortest line is expected: {answer:?}"),
    }
}

#[test]
fn a_line_is_handed_over_once_and_then_answered_as_shortest() {
    let cards = cards();
    let (job, handle) = job(&cards, &ward_position(&cards, &[]), Standpoint::Own);
    let (handed, outcome) = run(job);
    assert_eq!(handed.len(), 1);
    assert_eq!(proven(&outcome).length(), 2);
    assert_eq!(outcome.steps, handle.steps());
    assert!(outcome.steps > 0);
}

#[test]
fn a_shorter_line_replaces_the_one_handed_over() {
    let cards = cards();
    // (card:90011110) を出すと評価が上がるため、最初に見つかる手順にはこの1手が加わって3手になる。
    let (job, _handle) = job(&cards, &ward_position(&cards, &[FAIRY]), Standpoint::Own);
    let (handed, outcome) = run(job);
    assert_eq!(handed.len(), 1);
    assert_eq!(
        handed[0].length(),
        3,
        "the premise: the first line found is not the shortest"
    );
    assert_eq!(proven(&outcome).length(), 2);
}

#[test]
fn a_line_of_the_same_length_as_the_shortest_is_kept() {
    let cards = cards();
    let mut game = base_game(&cards);
    set_board(
        &mut game,
        Seat::First,
        &[(FAIRY, 1, 1, Keywords::NONE), (FAIRY, 2, 2, Keywords::NONE)],
    );
    game.players[Seat::Second.index()].life = 3;
    let question = Question::own(game.clone()).expect("a turn");
    let exhaustive = solve(cards.db(), &question, |_| true);

    let (job, _handle) = job(&cards, &game, Standpoint::Own);
    let (handed, outcome) = run(job);
    let plan = proven(&outcome);
    assert_eq!(plan, &handed[0]);
    assert_eq!(plan.length(), 2);
    assert_ne!(
        exhaustive.answer,
        cardsim_solve::Answer::Found(plan.clone()),
        "the premise: the two searches pick different lines"
    );
}

#[test]
fn a_board_without_a_win_hands_over_nothing() {
    let cards = cards();
    let mut game = base_game(&cards);
    set_board(&mut game, Seat::First, &[(FAIRY, 1, 1, Keywords::NONE)]);
    let (job, _handle) = job(&cards, &game, Standpoint::Own);
    let (handed, outcome) = run(job);
    assert!(handed.is_empty());
    assert_eq!(
        outcome.answer,
        SolveAnswer::NoWin {
            hidden_branches: false
        }
    );
}

#[test]
fn the_goal_is_passed_to_the_search() {
    let cards = cards();
    let mut game = ward_position(&cards, &[]);
    game.players[Seat::Second.index()].life = 20;
    let (job, _handle) = SolveJob::new(
        cards.clone(),
        &game,
        FACE_UP,
        Standpoint::Own,
        Goal::ClearBoard,
    )
    .expect("a solvable board");
    let (_, outcome) = run(job);
    // (card:90011110) で攻撃すれば相打ちになり、相手の場が空になる。
    assert_eq!(proven(&outcome).length(), 1);
}

#[test]
fn stopping_when_the_line_arrives_returns_it_unproven() {
    let cards = cards();
    let (job, handle) = job(&cards, &ward_position(&cards, &[FAIRY]), Standpoint::Own);
    let mut handed = None;
    let outcome = job.run(|plan| {
        handle.stop();
        handed = Some((plan.clone(), handle.steps()));
    });
    let (plan, steps) = handed.expect("a line is found");
    assert_eq!(
        outcome.answer,
        SolveAnswer::Found {
            plan,
            shortness: Shortness::Unproven { tested: 0 }
        }
    );
    assert_eq!(outcome.steps, steps, "no move is tried after the stop");
}

#[test]
fn a_job_stopped_before_it_starts_is_unknown() {
    let cards = cards();
    let game = ward_position(&cards, &[]);

    let (stopped, handle) = job(&cards, &game, Standpoint::Own);
    handle.stop();
    let (dropped, gone) = job(&cards, &game, Standpoint::Own);
    drop(gone);

    for job in [stopped, dropped] {
        let (handed, outcome) = run(job);
        assert!(handed.is_empty());
        assert_eq!(
            outcome,
            SolveOutcome {
                answer: SolveAnswer::Unknown { tested: 0 },
                steps: 0
            }
        );
    }
    assert_eq!(handle.steps(), 0);
}

#[test]
fn a_board_with_the_hand_of_the_player_to_move_face_down_is_refused() {
    let cards = cards();
    let mut game = ward_position(&cards, &[]);
    let refusal = |game: &Game, hand_face_up: [bool; 2]| {
        SolveJob::new(
            cards.clone(),
            game,
            Visibility { hand_face_up },
            Standpoint::Own,
            Goal::Lethal,
        )
        .err()
    };

    assert_eq!(
        refusal(&game, [false, true]),
        Some(SolveRefusal::HandFaceDown)
    );
    assert_eq!(refusal(&game, [true, false]), None);

    game.phase = Phase::Main(Seat::Second);
    assert_eq!(
        refusal(&game, [true, false]),
        Some(SolveRefusal::HandFaceDown)
    );
    assert_eq!(refusal(&game, [false, true]), None);
}

#[test]
fn a_board_outside_a_turn_is_refused() {
    let cards = cards();
    let not_a_turn = Some(SolveRefusal::Unsolvable(SolveError::NotATurn));
    let refusal = |game: &Game| {
        SolveJob::new(cards.clone(), game, FACE_UP, Standpoint::Own, Goal::Lethal).err()
    };

    let deck: Vec<CardId> = (0..40).map(|_| CardId::new(FAIRY)).collect();
    let mulligan = Game::new(cards.db(), [deck.clone(), deck], 1).expect("a valid game");
    assert_eq!(refusal(&mulligan), not_a_turn);

    let mut over = ward_position(&cards, &[]);
    over.phase = Phase::Over(Outcome::Win(Seat::First));
    assert_eq!(refusal(&over), not_a_turn);
}

#[test]
fn the_hand_only_standpoint_does_not_win_by_the_contents_of_the_own_deck() {
    let cards = cards();
    // どちらを引いても【疾走】を持つが、「手札だけの本人」の立場では引いたカードの中身が見えず、プレイできない。
    let mut game = base_game(&cards);
    set_hand(&mut game, Seat::First, &[FORESIGHT]);
    set_deck(&mut game, Seat::First, &[QUICKBLADER, MARAUDER]);
    game.players[Seat::Second.index()].life = 1;

    let (own, _own_handle) = job(&cards, &game, Standpoint::Own);
    assert_eq!(proven(&run(own).1).length(), 3);

    let (hand_only, _handle) = job(&cards, &game, Standpoint::HandOnly);
    let (handed, outcome) = run(hand_only);
    assert!(handed.is_empty());
    assert_eq!(
        outcome.answer,
        SolveAnswer::NoWin {
            hidden_branches: true
        }
    );
}

#[test]
fn solving_leaves_the_given_board_as_it_was() {
    let cards = cards();
    let game = ward_position(&cards, &[FAIRY]);
    let before = game.clone();
    let (job, _handle) = job(&cards, &game, Standpoint::Own);
    run(job);
    assert_eq!(game, before);
}

/// テスト用の0コストのスペル。プレイすると同じカードを手札に加えるので、手順は何手でも続く。
const ENDLESS_SPELL: u32 = 999_001;
/// テスト用の0コストのスペル。相手のリーダーに1ダメージを与えて、同じカードを手札に加える。
const ENDLESS_BOLT: u32 = 999_002;

fn endless_cards() -> Arc<Cards> {
    let mut db = cardsim_cards::card_db();
    let spell = |card, effect| CardDef {
        id: CardId::new(card),
        name: "test".to_string(),
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![Ability::new(Trigger::Spell, effect)],
        ..Default::default()
    };
    let again = |card| Effect::AddToHand(CardId::new(card), 1.into());
    db.insert(spell(ENDLESS_SPELL, again(ENDLESS_SPELL)));
    db.insert(spell(
        ENDLESS_BOLT,
        Effect::Seq(vec![
            Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
            again(ENDLESS_BOLT),
        ]),
    ));
    let catalog = cardsim_testcards::catalog_of(&db);
    let table = cardsim_testcards::table_of(&db);
    Arc::new(Cards::from_parts(db, catalog, table))
}

#[test]
fn a_line_that_never_ends_is_unknown_without_a_stop() {
    let cards = endless_cards();
    let mut game = base_game(&cards);
    set_hand(&mut game, Seat::First, &[ENDLESS_SPELL]);
    let (job, _handle) = job(&cards, &game, Standpoint::Own);
    let (handed, outcome) = run(job);
    assert!(handed.is_empty());
    assert_eq!(outcome.answer, SolveAnswer::Unknown { tested: 64 });
}

#[test]
fn a_job_on_another_thread_stops_when_the_handle_is_dropped() {
    const LIMIT: Duration = Duration::from_secs(20);
    // `find` は最初の経路で40手の手順を見つける。手を試した回数がここまで増えるのは `solve` に進んだ後。
    const LONG_AFTER_THE_FIRST_SEARCH: u64 = 2_000;

    let cards = endless_cards();
    let mut game = base_game(&cards);
    // 同じスペル5枚のどれを使うかで局面が分かれるため、`solve` は制限時間内に40手まで調べられない。
    set_hand(&mut game, Seat::First, &[ENDLESS_BOLT; 5]);
    game.players[Seat::Second.index()].life = 40;
    game.players[Seat::Second.index()].max_life = 40;
    let (job, handle) = job(&cards, &game, Standpoint::Own);

    let (sender, receiver) = mpsc::channel();
    let worker = thread::spawn(move || {
        let _ = sender.send(run(job));
    });
    let start = Instant::now();
    while handle.steps() < LONG_AFTER_THE_FIRST_SEARCH {
        assert!(start.elapsed() < LIMIT, "the job does not advance");
        thread::yield_now();
    }
    drop(handle);

    let (handed, outcome) = receiver
        .recv_timeout(LIMIT)
        .expect("the job stops after the handle is dropped");
    worker.join().expect("the worker thread");
    assert_eq!(handed.len(), 1);
    assert_eq!(handed[0].length(), 40);
    assert!(
        matches!(
            outcome.answer,
            SolveAnswer::Found {
                shortness: Shortness::Unproven { tested },
                ..
            } if tested > 0
        ),
        "the shortest search was cut: {outcome:?}"
    );
}

/// (card:10113210)。3コストのアミュレット。【アクト】で自身を破壊し、味方の別のカードを手札に戻す。
const STAFF: u32 = 10113210;
/// (card:10112210)。2コストのアミュレット。【アクト】で自身を破壊し、味方のフォロワーを+1/+1する。
const ROCK: u32 = 10112210;
/// (card:10031210)。土の印を持つアミュレット。
const CAULDRON: u32 = 10031210;
/// (card:10234120)。6コスト5/5。
const NORMAN: u32 = 10234120;
/// (card:90031120)。3コスト3/3、【守護】。
const GOLEM: u32 = 90031120;
/// (card:90011310)。0コストのスペル。自分のリーダーの体力を1回復する。
const BOUNTY: u32 = 90011310;
/// (card:10112130)。2コスト2/2。
const CARBUNCLE: u32 = 10112130;
/// (card:10113130)。8コスト4/4。
const BAYLE: u32 = 10113130;
/// (card:10012110)。1コスト1/1。
const MAY: u32 = 10012110;
/// (card:10113140)。3コスト、【疾走】。
const RHINOCEROUS: u32 = 10113140;

/// 場の `index` 番をアミュレットにする。
fn make_amulet(game: &mut Game, seat: Seat, index: usize) {
    let unit = &mut game.players[seat.index()].board[index];
    unit.kind = CardKind::Amulet;
    unit.atk_parts = Timed::settled(0);
}

/// 先攻の8ターン目の盤面。(card:10113140) を出し直して17手で勝つクイズ。
fn rhinoceros_quiz(cards: &Cards) -> Game {
    let mut game = base_game(cards);
    game.turn = 15;
    game.players[Seat::First.index()].turns_taken = 8;
    game.players[Seat::Second.index()].turns_taken = 7;
    let me = &mut game.players[Seat::First.index()];
    me.life = 17;
    me.max_pp = 8;
    me.pp = 8;
    me.sep = 2;
    set_board(
        &mut game,
        Seat::First,
        &[(STAFF, 0, 0, Keywords::NONE), (ROCK, 0, 0, Keywords::NONE)],
    );
    make_amulet(&mut game, Seat::First, 0);
    make_amulet(&mut game, Seat::First, 1);
    set_hand(
        &mut game,
        Seat::First,
        &[
            BOUNTY,
            BOUNTY,
            CARBUNCLE,
            BAYLE,
            RHINOCEROUS,
            FAIRY,
            BOUNTY,
            ROCK,
            MAY,
        ],
    );
    // (card:10113130) はコストが3になっている。
    game.players[Seat::First.index()].hand[3].apply_mutation(
        cards.db(),
        ReserveZone::Hand,
        &ReserveMutation::AddCost(-5),
    );
    set_deck(&mut game, Seat::First, &[FAIRY; 23]);

    let golem = Keywords::WARD | Keywords::BARRIER;
    set_board(
        &mut game,
        Seat::Second,
        &[
            (CAULDRON, 0, 0, Keywords::NONE),
            (NORMAN, 7, 2, Keywords::NONE),
            (GOLEM, 3, 3, golem),
            (GOLEM, 3, 3, golem),
        ],
    );
    make_amulet(&mut game, Seat::Second, 0);
    let board = &mut game.players[Seat::Second.index()].board;
    board[0].sigils = 5;
    // 進化した5/5は7/7 [rule:evolve.bonus]。ダメージを受けて体力が2まで減っている。
    board[1].max_life = 7;
    board[1].evolution = Evolution::Evolved;
    set_hand(&mut game, Seat::Second, &[FAIRY; 6]);
    set_deck(&mut game, Seat::Second, &[FAIRY; 24]);
    for player in &mut game.players {
        for unit in &mut player.board {
            unit.tribes = cards.db().get(unit.card).tribes;
        }
    }
    game
}

#[test]
#[ignore = "solves the whole quiz; takes about a minute in a release build"]
fn a_long_combo_line_is_handed_over() {
    const LIMIT: Duration = Duration::from_secs(600);

    let cards = cards();
    let (job, handle) = job(&cards, &rhinoceros_quiz(&cards), Standpoint::Own);
    let (done, waiting) = mpsc::channel::<()>();
    let handed = thread::scope(|scope| {
        // 手順が渡されないときに、仕事を終わらせる。
        let watched = &handle;
        scope.spawn(move || {
            if waiting.recv_timeout(LIMIT).is_err() {
                watched.stop();
            }
        });
        let solving = thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, || {
                let mut handed = None;
                job.run(|plan| {
                    handed = Some(plan.clone());
                    handle.stop();
                });
                handed
            })
            .expect("a thread for the job");
        let handed = solving.join().expect("the job");
        done.send(()).expect("the watchdog waits");
        handed
    });
    let plan = handed.expect("a line is handed over");
    assert!(plan.length() >= 17, "shorter than the shortest win");
}
