//! 最初の盤面からの探索を測る。版間比較用に測定結果を1行に出力し、答えを確かめる。
//!
//! タブ区切りで、先頭から順に見出し `quiz-measure`、問の名前（テストの名前）、答え、手数、`steps`、`replays`、`solve` の時間（ミリ秒）。
//! 答えは `win`・`no-win`・`no-win-hidden`（見えない分岐を除くと勝ちは無い）・`cut`（打ち切り）。
//! 手数は勝つなら解の手数、打ち切りなら `tested`、ほかは空。

use std::thread;
use std::time::Instant;

use cardsim_core::{CardDb, Game};
use cardsim_solve::{Answer, Question, solve};

use crate::common::follow;

/// 探索を打ち切るまでに行動を流す回数の上限。
const CUT_STEPS: u64 = 3_000_000;

/// 期待する答え。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Expected {
    /// この手数で勝つ。
    Win(u32),
    NoWin,
    /// [`CUT_STEPS`] で打ち切る。値は知られている勝ち方の手数。
    Cut(u32),
}

/// 「手札だけの本人」の立場の問い。
pub(crate) fn hand_only(game: Game) -> Question {
    Question::hand_only(game).expect("a question inside a turn")
}

/// `question` を1回だけ解く。勝つ手順を実際に指して確かめる時間は測定に含めない。
#[expect(
    clippy::print_stdout,
    reason = "the measurement line is the output that versions are compared by"
)]
pub(crate) fn measure(db: &CardDb, question: &Question, expected: Expected) {
    let thread = thread::current();
    let name = thread
        .name()
        .expect("the test harness names the thread after the test");
    let limit = match expected {
        Expected::Cut(_) => Some(CUT_STEPS),
        Expected::Win(_) | Expected::NoWin => None,
    };

    let start = Instant::now();
    let solution = solve(db, question, |steps| {
        limit.is_none_or(|limit| steps < limit)
    });
    let elapsed = start.elapsed();

    let (answer, moves) = match &solution.answer {
        Answer::Found(plan) => ("win", Some(plan.length())),
        Answer::NoWin {
            hidden_branches: false,
        } => ("no-win", None),
        Answer::NoWin {
            hidden_branches: true,
        } => ("no-win-hidden", None),
        Answer::Unknown { tested } => ("cut", Some(*tested)),
    };
    let moves = moves.map(|moves| moves.to_string()).unwrap_or_default();
    println!(
        "quiz-measure\t{name}\t{answer}\t{moves}\t{}\t{}\t{:.3}",
        solution.steps,
        solution.replays,
        elapsed.as_secs_f64() * 1000.0
    );

    let found = match &solution.answer {
        Answer::Found(plan) => Some(plan),
        Answer::NoWin { .. } | Answer::Unknown { .. } => None,
    };
    let as_expected = match (expected, &solution.answer) {
        (Expected::Win(length), Answer::Found(plan)) => plan.length() == length,
        (Expected::NoWin, Answer::NoWin { .. }) => true,
        (Expected::Cut(known), Answer::Found(plan)) => plan.length() <= known,
        (Expected::Cut(known), Answer::Unknown { tested }) => *tested < known,
        (Expected::Win(_), Answer::NoWin { .. } | Answer::Unknown { .. })
        | (Expected::NoWin, Answer::Found(_) | Answer::Unknown { .. })
        | (Expected::Cut(_), Answer::NoWin { .. }) => false,
    };
    assert!(
        as_expected,
        "{name}: expected {expected:?}, but the answer is {:?}",
        solution.answer
    );
    if let Some(plan) = found {
        follow(db, question, plan, 0, name);
    }
}
