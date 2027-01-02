//! 手順がいつまでも続く局面では、手数の上限まで調べて「分からない」と答える。
//! スタックは通常のテストでは2MiB、1手で乱数を20回使うテストでは [`STACK_BYTES`] を確保する。
//!
//! 局面は、0コストで「プレイすると同じカードを手札に加える」テスト用のスペルで作る。

mod common;

use std::thread;

use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, Game, Keywords,
    Phase, Seat, StepError, Tribes, Trigger, ValuesFailure,
};
use cardsim_solve::{Answer, STACK_BYTES, Solution, find, solve};

use common::*;

/// テスト用のスペル。プレイすると同じカードを手札に加えるだけ。
const ENDLESS: u32 = 999_001;
/// テスト用のスペル。相手のリーダーに1ダメージを与えて、同じカードを手札に加える。
const ENDLESS_BOLT: u32 = 999_002;
/// テスト用のスペル。自分のフォロワーを1枚選んでから、同じカードを手札に加える。
const ENDLESS_CHOICE: u32 = 999_003;
/// テスト用のスペル。相手のフォロワーからランダムに選んだ1枚に0ダメージを与え、同じカードを手札に加える。
const ENDLESS_RANDOM: u32 = 999_004;
/// テスト用のスペル。`ENDLESS_RANDOM` と違い、対象をランダムに選んで0ダメージを与える処理を20回繰り返す。
const ENDLESS_MANY_RANDOM: u32 = 999_005;

fn endless_db() -> CardDb {
    let mut db = db();
    let again = |card| Effect::AddToHand(CardId::new(card), 1.into());
    let spell = |card, ability| CardDef {
        id: CardId::new(card),
        name: "test".to_string(),
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![ability],
        ..Default::default()
    };
    let bolt = Effect::Seq(vec![
        Effect::Damage(cardsim_core::effect::Target::EnemyLeader, 1.into()),
        again(ENDLESS_BOLT),
    ]);
    let random = Effect::Seq(vec![
        Effect::Damage(
            cardsim_core::effect::Target::RandomEnemyFollowers(1),
            0.into(),
        ),
        again(ENDLESS_RANDOM),
    ]);
    db.insert(spell(ENDLESS, Ability::new(Trigger::Spell, again(ENDLESS))));
    db.insert(spell(ENDLESS_BOLT, Ability::new(Trigger::Spell, bolt)));
    db.insert(spell(
        ENDLESS_CHOICE,
        Ability::new(Trigger::Spell, again(ENDLESS_CHOICE)).choose(ChoiceFilter::AllyFollower, 1),
    ));
    db.insert(spell(ENDLESS_RANDOM, Ability::new(Trigger::Spell, random)));
    let many = Effect::Seq(vec![
        Effect::Repeat(
            20,
            Box::new(Effect::Damage(
                cardsim_core::effect::Target::RandomEnemyFollowers(1),
                0.into(),
            )),
        ),
        again(ENDLESS_MANY_RANDOM),
    ]);
    db.insert(spell(
        ENDLESS_MANY_RANDOM,
        Ability::new(Trigger::Spell, many),
    ));
    db
}

fn game_holding(db: &CardDb, spell: u32) -> Game {
    let mut game = base_game(db, 1);
    set_hand(&mut game, Seat::First, &[spell]);
    game
}

/// 環境変数の設定によらず、スタックの大きさを `std::thread` の既定値の2MiBに固定する。
fn run_on_a_default_thread(
    search: fn(&CardDb, &Game) -> Solution,
    db: CardDb,
    game: Game,
) -> Solution {
    thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || search(&db, &game))
        .expect("a thread")
        .join()
        .expect("the search does not panic")
}

fn solve_on_a_default_thread(db: CardDb, game: Game) -> Solution {
    run_on_a_default_thread(|db, game| solve(db, &own(game), |_| true), db, game)
}

/// 上限の64手以内に勝てないと分かったが、65手以上で勝てるかは分からない。
const CUT_AT_THE_LIMIT: Answer = Answer::Unknown { tested: 64 };

#[test]
fn a_line_that_never_ends_is_cut_at_the_depth_limit() {
    let db = endless_db();
    let game = game_holding(&db, ENDLESS);
    assert_eq!(solve_on_a_default_thread(db, game).answer, CUT_AT_THE_LIMIT);
}

#[test]
fn a_line_that_chooses_a_target_on_every_move_is_cut_at_the_depth_limit() {
    let db = endless_db();
    let mut game = game_holding(&db, ENDLESS_CHOICE);
    let turn = game.turn;
    set_board(
        &mut game,
        Seat::First,
        &[(FAIRY, 1, 1, Keywords::NONE, turn, Tribes::NONE)],
    );

    let mut played = game.clone();
    played
        .step(&db, Action::Play { hand: 0 })
        .expect("the spell can be played");
    assert!(
        matches!(played.phase, Phase::Choosing(Seat::First)),
        "the premise: a move asks for a target"
    );
    assert_eq!(solve_on_a_default_thread(db, game).answer, CUT_AT_THE_LIMIT);
}

#[test]
fn a_line_that_branches_on_a_random_value_on_every_move_is_cut_at_the_depth_limit() {
    let db = endless_db();
    let mut game = game_holding(&db, ENDLESS_RANDOM);
    let enemy = (FAIRY, 1, 1, Keywords::NONE, 0, Tribes::NONE);
    set_board(&mut game, Seat::Second, &[enemy, enemy]);

    let mut hidden = game.hide(&[]).expect("nothing to hide");
    let (answers, asked) = hidden.step_with_values(&db, Action::Play { hand: 0 }, Vec::new());
    assert!(
        matches!(
            (&asked, answers.failure()),
            (Err(StepError::Stopped), Some(ValuesFailure::Exhausted(request)))
                if request.candidates.len() == 2
        ),
        "the premise: a move has two random outcomes: {asked:?} {:?}",
        answers.failure()
    );
    assert_eq!(solve_on_a_default_thread(db, game).answer, CUT_AT_THE_LIMIT);
}

/// 1手で乱数を20回使う手順が64手続いても、[`STACK_BYTES`] のスレッドなら落ちない。
#[test]
fn many_random_values_on_every_move_fit_in_the_stack_the_crate_asks_for() {
    let db = endless_db();
    let mut game = game_holding(&db, ENDLESS_MANY_RANDOM);
    let enemy = (FAIRY, 1, 1, Keywords::NONE, 0, Tribes::NONE);
    set_board(&mut game, Seat::Second, &[enemy]);
    let solution = thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(move || solve(&db, &own(&game), |_| true))
        .expect("a thread")
        .join()
        .expect("the search does not panic");
    assert_eq!(solution.answer, CUT_AT_THE_LIMIT);
}

#[test]
fn a_line_as_long_as_the_limit_is_found_and_one_move_longer_is_unknown() {
    let db = endless_db();
    let mut game = game_holding(&db, ENDLESS_BOLT);

    set_life(&mut game, Seat::Second, 64);
    let solution = solve_on_a_default_thread(endless_db(), game.clone());
    let Answer::Found(plan) = &solution.answer else {
        panic!("64 bolts win: {:?}", solution.answer);
    };
    assert_eq!(plan.length(), 64);
    // `solve` の上限ちょうどの手順を `find` でも見つけられる。
    let found =
        run_on_a_default_thread(|db, game| find(db, &own(game), |_| true), db, game.clone());
    assert!(
        matches!(&found.answer, Answer::Found(line) if line.length() == 64),
        "{:?}",
        found.answer
    );

    set_life(&mut game, Seat::Second, 65);
    assert_eq!(
        solve_on_a_default_thread(endless_db(), game).answer,
        CUT_AT_THE_LIMIT
    );
}
