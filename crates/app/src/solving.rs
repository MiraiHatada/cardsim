//! 画面から局面の探索を始めるためのAPI。
//!
//! [`SolveJob::new`] は仕事と取っ手を返す。呼び出し側は取っ手を手元に残し、別のスレッドを起こして [`SolveJob::run`] を実行する。
//! まず実行回数を制限して [`find`] で手順を探す。見つかればすぐに渡し、続いて [`solve`] で最短の手順を探す。
//! [`find`] で手順の有無が分からなければ、[`learn`] と [`solve`] を並行して実行する。
//! [`learn`] が手順を見つけたらすぐに渡し、[`solve`] は最短の手順を探し続ける。
//!
//! [`solve`] が実行回数の上限に達しても [`learn`] は止まらない。
//! 目標を達成できない局面では探索が終わらないことがあるので、必ず停止手段を用意する。
//! 途中で止めるには [`SolveHandle::stop`] を呼ぶか、取っ手を捨てる。
//! スレッドのスタックは [`STACK_BYTES`](cardsim_solve::STACK_BYTES) 以上にする。

use std::any::Any;
use std::error;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;

use cardsim_core::{Game, Phase};
use cardsim_solve::{
    Answer, Goal, Plan, Question, STACK_BYTES, Solution, SolveError, find, learn, solve,
};

use crate::board::Visibility;
use crate::cards::Cards;

/// [`find`] で行動を実行する回数の上限。実戦の100局面で測ると、この範囲で勝ち筋の有無が79局面で分かった。
const FIND_STEPS: u64 = 200_000;
/// [`solve`] で行動を実行する回数の上限。記憶する局面が増え続けるため、長いコンボの局面でメモリー使用量が約0.8GiBに収まった回数を採用した。
const SOLVE_STEPS: u64 = 30_000_000;
/// [`learn`] の乱数の種。
const LEARN_SEED: u64 = 0;

/// 解く立場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standpoint {
    /// 本人。自分の手札と山札の中身を知る。
    Own,
    /// 手札だけの本人。自分の山札の中身も知らない。
    HandOnly,
}

/// 仕事を作れなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolveRefusal {
    /// 手番のプレイヤーの手札が裏向き。解くと手順から手札の中身が分かってしまう。
    HandFaceDown,
    /// 解けない局面。
    Unsolvable(SolveError),
}

impl fmt::Display for SolveRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HandFaceDown => f.write_str("the hand of the player to move is face down"),
            Self::Unsolvable(error) => error.fmt(f),
        }
    }
}

impl error::Error for SolveRefusal {}

/// 見つけた手順が最短か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortness {
    /// 最短。
    Proven,
    /// 最短とは言い切れない。`tested` は手順が無いと確認した手数の上限。0の場合は0手の手順の有無も未確認のことがある。
    Unproven { tested: u32 },
}

/// 仕事の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SolveAnswer {
    /// 目標を達成する手順がある。
    Found { plan: Plan, shortness: Shortness },
    /// 指定した立場で必ず目標を達成できる手順は無い。
    /// `hidden_branches` は、問いのターンに見えない情報に左右されるため除外した分岐があったか（[`cardsim_solve::Answer::NoWin`]）。
    NoWin { hidden_branches: bool },
    /// 分からない。探索を止めたか、手数か回数の上限まで調べても決まらなかった。`tested` の意味は [`Shortness::Unproven`] と同じ。
    Unknown { tested: u32 },
    /// 計算中または手順を渡すときにパニックが起きた。`message` はそのメッセージ。先に渡した手順も信用できない。
    Broken { message: String },
}

/// 仕事の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolveOutcome {
    pub answer: SolveAnswer,
    /// 各探索で手を試した回数の合計。
    pub steps: u64,
}

/// 仕事と取っ手が共有する状態。
#[derive(Default)]
struct Progress {
    stop: AtomicBool,
    steps: AtomicU64,
}

impl Progress {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn steps(&self) -> u64 {
        self.steps.load(Ordering::Relaxed)
    }

    /// 手を試す直前に呼ぶ。停止の合図が無ければ回数を1増やして `true` を返す。
    fn keep_going(&self) -> bool {
        if self.stopped() {
            return false;
        }
        self.steps.fetch_add(1, Ordering::Relaxed);
        true
    }
}

/// 局面を解く仕事。盤面の写しを持ち、対局には触れない。別のスレッドに渡せる。
pub struct SolveJob {
    cards: Arc<Cards>,
    question: Question,
    progress: Arc<Progress>,
}

/// 仕事を止め、進み具合を読む取っ手。捨てると仕事も止まる。
pub struct SolveHandle {
    progress: Arc<Progress>,
}

impl SolveJob {
    /// `game` の手番のプレイヤーが `goal` を達成できるかを解く仕事と、その取っ手を作る。
    ///
    /// # Errors
    ///
    /// マリガン中や終局後など、`cardsim-solve` が解けない局面は断る。`visibility` で手番のプレイヤーの手札が裏向きの場合も断る。
    pub fn new(
        cards: Arc<Cards>,
        game: &Game,
        visibility: Visibility,
        standpoint: Standpoint,
        goal: Goal,
    ) -> Result<(Self, SolveHandle), SolveRefusal> {
        let (Phase::Main(seat) | Phase::Choosing(seat)) = game.phase else {
            return Err(SolveRefusal::Unsolvable(SolveError::NotATurn));
        };
        if !visibility.hand_face_up[seat.index()] {
            return Err(SolveRefusal::HandFaceDown);
        }
        let question = match standpoint {
            Standpoint::Own => Question::own(game.clone()),
            Standpoint::HandOnly => Question::hand_only(game.clone()),
        };
        let question = question.map_err(SolveRefusal::Unsolvable)?.with_goal(goal);
        let progress = Arc::new(Progress::default());
        let handle = SolveHandle {
            progress: progress.clone(),
        };
        let job = Self {
            cards,
            question,
            progress,
        };
        Ok((job, handle))
    }

    /// 答えが出るか停止の合図を受けるまで探索する。
    ///
    /// [`find`] か [`learn`] で手順が見つかれば、[`solve`] の結果を待たずに `on_found` に1回だけ渡す。
    /// [`solve`] で初めて見つかった手順は結果にだけ含める。
    /// [`learn`] と [`solve`] の進み具合によっては、同じ局面でも異なる手順を返す。両方が手順を見つけたら短い方を、同じ長さなら先に渡した方を返す。
    /// 探索中や `on_found` でパニックが起きた場合は [`SolveAnswer::Broken`] を返す。
    /// 探索用に起動したスレッドが終了してから戻る。
    pub fn run(self, on_found: impl FnOnce(&Plan)) -> SolveOutcome {
        let db = self.cards.db();
        let question = &self.question;
        let progress = &*self.progress;
        let answer = caught(|| {
            settle(
                progress,
                on_found,
                |go| find(db, question, go),
                |go| learn(db, question, LEARN_SEED, go),
                |go| solve(db, question, go),
            )
        });
        SolveOutcome {
            answer,
            steps: progress.steps(),
        }
    }
}

impl SolveHandle {
    /// 停止の合図を送る。探索は合図を確認した時点で次の手を試さずに終わる。
    pub fn stop(&self) {
        self.progress.stop.store(true, Ordering::Relaxed);
    }

    /// 各探索でここまでに手を試した回数の合計。
    pub fn steps(&self) -> u64 {
        self.progress.steps()
    }
}

impl Drop for SolveHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 探索を続けるかどうかを判定する関数。引数はその探索でここまでに手を試した回数。
type KeepGoing<'a> = &'a mut dyn FnMut(u64) -> bool;

/// 3つの探索結果から答えを決める。停止の合図があれば次の探索を始めない。
fn settle(
    progress: &Progress,
    on_found: impl FnOnce(&Plan),
    find: impl FnOnce(KeepGoing<'_>) -> Solution,
    learn: impl FnOnce(KeepGoing<'_>) -> Solution,
    solve: impl FnOnce(KeepGoing<'_>) -> Solution + Send,
) -> SolveAnswer {
    if progress.stopped() {
        return SolveAnswer::Unknown { tested: 0 };
    }
    let found = find(&mut |steps| steps < FIND_STEPS && progress.keep_going());
    let first = match found.answer {
        Answer::Found(plan) => plan,
        Answer::NoWin { hidden_branches } => return SolveAnswer::NoWin { hidden_branches },
        Answer::Unknown { .. } if progress.stopped() => return SolveAnswer::Unknown { tested: 0 },
        Answer::Unknown { .. } => return race(progress, on_found, learn, solve),
    };
    on_found(&first);
    if progress.stopped() {
        return cut_short(first, 0);
    }
    let shortest = solve(&mut |steps| steps < SOLVE_STEPS && progress.keep_going());
    conclude(Some(first), shortest.answer)
}

/// `learn` と `on_found` は呼び出し元のスレッドで、`solve` は別のスレッドで実行する。
///
/// `solve` が打ち切られずに終われば `learn` を止める。答えが「分からない」でも、`learn` が返せる手数の範囲は調べ尽くしている。
/// `solve` が実行回数の上限に達しただけなら `learn` を止めない。外部から停止の合図があれば両方を止める。
fn race(
    progress: &Progress,
    on_found: impl FnOnce(&Plan),
    learn: impl FnOnce(KeepGoing<'_>) -> Solution,
    solve: impl FnOnce(KeepGoing<'_>) -> Solution + Send,
) -> SolveAnswer {
    // 外部からの停止とは別に、`solve` の完了時か、どちらかのスレッドでパニックが起きたときにもう片方の探索を止める。
    let halt = AtomicBool::new(false);
    let halted = || halt.load(Ordering::Relaxed);
    let (handed, solved) = thread::scope(|scope| {
        let solving = thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, || {
                let _halt = HaltOnPanic(&halt);
                let mut cut = false;
                let solution = solve(&mut |steps| {
                    let go = !halted() && steps < SOLVE_STEPS && progress.keep_going();
                    cut |= !go;
                    go
                });
                if !cut {
                    halt.store(true, Ordering::Relaxed);
                }
                solution.answer
            })
            .expect("a thread for the search for the shortest line");
        let _halt = HaltOnPanic(&halt);
        let handed = match learn(&mut |_| !halted() && progress.keep_going()).answer {
            Answer::Found(plan) => {
                on_found(&plan);
                Some(plan)
            }
            Answer::NoWin { .. } | Answer::Unknown { .. } => None,
        };
        (handed, solving.join())
    });
    conclude(
        handed,
        solved.unwrap_or_else(|payload| panic::resume_unwind(payload)),
    )
}

/// パニックで抜けるときに、もう片方の探索を止める。
struct HaltOnPanic<'a>(&'a AtomicBool);

impl Drop for HaltOnPanic<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            self.0.store(true, Ordering::Relaxed);
        }
    }
}

/// 渡した手順と `solve` の答えから、仕事の答えを決める。
fn conclude(handed: Option<Plan>, solved: Answer) -> SolveAnswer {
    match (handed, solved) {
        (Some(first), Answer::Found(shortest)) => SolveAnswer::Found {
            // 同じ長さなら、すでに渡した手順を残す。
            plan: if shortest.length() < first.length() {
                shortest
            } else {
                first
            },
            shortness: Shortness::Proven,
        },
        (Some(_), Answer::NoWin { .. }) => {
            panic!("a line was found but the search for the shortest one says there is none")
        }
        (Some(first), Answer::Unknown { tested }) => cut_short(first, tested),
        (None, Answer::Found(plan)) => SolveAnswer::Found {
            plan,
            shortness: Shortness::Proven,
        },
        (None, Answer::NoWin { hidden_branches }) => SolveAnswer::NoWin { hidden_branches },
        (None, Answer::Unknown { tested }) => SolveAnswer::Unknown { tested },
    }
}

/// 手順が見つかった後、最短の手順の探索が終わる前に停止したときの答え。
fn cut_short(plan: Plan, tested: u32) -> SolveAnswer {
    let shortness = if is_shortest(plan.length(), tested) {
        Shortness::Proven
    } else {
        Shortness::Unproven { tested }
    };
    SolveAnswer::Found { plan, shortness }
}

/// `tested` 手以内に手順が無いことを確かめたとき、`length` 手の手順を最短と言い切れるか。
fn is_shortest(length: u32, tested: u32) -> bool {
    // `tested` が0のときは、対象を選ぶだけの0手の手順を調べ切ったか分からない。
    length == 0 || (tested > 0 && length <= tested.saturating_add(1))
}

/// 探索とコールバックのパニックを受け止める。
fn caught(compute: impl FnOnce() -> SolveAnswer) -> SolveAnswer {
    // パニックした計算の途中の状態は捨て、二度と読まない。
    panic::catch_unwind(AssertUnwindSafe(compute)).unwrap_or_else(|payload| SolveAnswer::Broken {
        message: panic_message(&*payload),
    })
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(&text) = payload.downcast_ref::<&str>() {
        text.to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "the panic carries no message".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use cardsim_core::{Action, ReserveCard, Seat};

    use super::*;

    /// テスト用の探索が合図を待つ時間の上限。停止の合図や手順が届かなければ、待ち続けずにテストを失敗させる。
    const PATIENCE: Duration = Duration::from_secs(10);

    /// 自作のカードで対局を始め、両者がマリガンを済ませた盤面。
    fn opening() -> (Cards, Game) {
        let db = cardsim_testcards::db();
        let catalog = cardsim_testcards::catalog_of(&db);
        let table = cardsim_testcards::table_of(&db);
        let decks = cardsim_testcards::decks().map(|deck| deck.ids());
        let mut game = Game::new(&db, decks, 1).expect("a valid game");
        for _ in 0..2 {
            game.step(&db, Action::Mulligan { swap: 0 })
                .expect("a mulligan");
        }
        (Cards::from_parts(db, catalog, table), game)
    }

    /// 最初から目標を達成しているため行動が不要な手順。
    fn empty_plan() -> Plan {
        let (cards, game) = opening();
        let question = Question::own(game)
            .expect("a turn")
            .with_goal(Goal::ClearBoard);
        match find(cards.db(), &question, |_| true).answer {
            Answer::Found(plan) => plan,
            answer => panic!("the enemy board is already clear: {answer:?}"),
        }
    }

    /// スペル3枚で相手のリーダーに1ダメージずつ与え、体力を3から0にする手順。
    fn three_move_plan() -> Plan {
        let (cards, mut game) = opening();
        let hand = (0..3)
            .map(|_| ReserveCard::new(game.alloc_id(), cardsim_testcards::MODE_SPELL))
            .collect();
        let player = &mut game.players[Seat::First.index()];
        player.hand = hand;
        player.max_pp = 10;
        player.pp = 10;
        game.players[Seat::Second.index()].life = 3;
        let question = Question::own(game).expect("a turn");
        match solve(cards.db(), &question, |_| true).answer {
            Answer::Found(plan) => {
                assert_eq!(plan.length(), 3, "the premise: one damage a move");
                plan
            }
            answer => panic!("three spells win: {answer:?}"),
        }
    }

    /// `find` と `solve` の答えを指定して仕事の答えを求める。`learn` は何も見つけずに終わる。
    fn settled(first: Answer, second: Answer) -> SolveAnswer {
        settle(
            &Progress::default(),
            |_| {},
            |_| answered(first),
            |_| answered(undecided()),
            |_| answered(second),
        )
    }

    fn undecided() -> Answer {
        Answer::Unknown { tested: 0 }
    }

    fn no_win() -> Answer {
        Answer::NoWin {
            hidden_branches: false,
        }
    }

    /// 停止を待つテスト用の探索。制限時間内に停止を確認したら `stopped` を立てる。
    fn until_stopped(go: KeepGoing<'_>, stopped: &AtomicBool) -> Solution {
        let start = Instant::now();
        while start.elapsed() < PATIENCE {
            if !go(0) {
                stopped.store(true, Ordering::Relaxed);
                break;
            }
            thread::yield_now();
        }
        answered(undecided())
    }

    fn answered(answer: Answer) -> Solution {
        Solution {
            answer,
            steps: 0,
            replays: 0,
            deck_requests: 0,
            hidden_branches: 0,
        }
    }

    #[test]
    fn a_panic_is_reported_as_broken_and_the_next_job_still_runs() {
        let number = 7;
        assert_eq!(
            caught(|| panic!("boom {number}")),
            SolveAnswer::Broken {
                message: "boom 7".to_owned()
            }
        );
        assert_eq!(
            caught(|| panic!("boom")),
            SolveAnswer::Broken {
                message: "boom".to_owned()
            }
        );

        let (cards, game) = opening();
        let (job, _handle) = SolveJob::new(
            Arc::new(cards),
            &game,
            Visibility {
                hand_face_up: [true; 2],
            },
            Standpoint::Own,
            Goal::ClearBoard,
        )
        .expect("a turn with its hand face up");
        assert!(matches!(
            job.run(|_| {}).answer,
            SolveAnswer::Found {
                shortness: Shortness::Proven,
                ..
            }
        ));
    }

    #[test]
    fn a_line_denied_by_the_exhaustive_search_is_broken() {
        let plan = empty_plan();
        let progress = Progress::default();
        let answer = caught(|| {
            settle(
                &progress,
                |_| {},
                |_| answered(Answer::Found(plan.clone())),
                |_| panic!("the learning search must not start"),
                |_| answered(no_win()),
            )
        });
        assert!(
            matches!(answer, SolveAnswer::Broken { .. }),
            "the two searches disagree: {answer:?}"
        );

        let (sender, handed) = mpsc::channel();
        let answer = caught(|| {
            settle(
                &progress,
                move |_| sender.send(()).expect("the other search listens"),
                |_| answered(undecided()),
                |_| answered(Answer::Found(plan.clone())),
                move |_| {
                    handed.recv_timeout(PATIENCE).expect("the line arrives");
                    answered(no_win())
                },
            )
        });
        assert!(
            matches!(answer, SolveAnswer::Broken { .. }),
            "the learned line is denied: {answer:?}"
        );
    }

    #[test]
    fn a_panic_while_handing_the_line_over_is_broken() {
        let (cards, game) = opening();
        let (job, _handle) = SolveJob::new(
            Arc::new(cards),
            &game,
            Visibility {
                hand_face_up: [true; 2],
            },
            Standpoint::Own,
            Goal::ClearBoard,
        )
        .expect("a turn with its hand face up");
        // `find` が見つけた手順を渡すときのパニック。
        assert_eq!(
            job.run(|_| panic!("boom")).answer,
            SolveAnswer::Broken {
                message: "boom".to_owned()
            }
        );
    }

    #[test]
    fn a_search_cut_short_says_how_far_the_line_is_proven() {
        let plan = three_move_plan();
        let cut_at = |tested| settled(Answer::Found(plan.clone()), Answer::Unknown { tested });
        assert_eq!(
            cut_at(2),
            SolveAnswer::Found {
                plan: plan.clone(),
                shortness: Shortness::Proven
            }
        );
        assert_eq!(
            cut_at(1),
            SolveAnswer::Found {
                plan: plan.clone(),
                shortness: Shortness::Unproven { tested: 1 }
            }
        );
    }

    #[test]
    fn the_exhaustive_search_answers_when_the_first_one_could_not() {
        let undecided = Answer::Unknown { tested: 0 };
        let plan = three_move_plan();
        assert_eq!(
            settled(undecided.clone(), Answer::Found(plan.clone())),
            SolveAnswer::Found {
                plan,
                shortness: Shortness::Proven
            }
        );
        assert_eq!(
            settled(
                undecided.clone(),
                Answer::NoWin {
                    hidden_branches: true
                }
            ),
            SolveAnswer::NoWin {
                hidden_branches: true
            }
        );
        assert_eq!(
            settled(undecided, Answer::Unknown { tested: 4 }),
            SolveAnswer::Unknown { tested: 4 }
        );
    }

    #[test]
    fn no_search_starts_after_the_stop() {
        let progress = Progress::default();
        let answer = settle(
            &progress,
            |_| {},
            |_| {
                progress.stop.store(true, Ordering::Relaxed);
                answered(undecided())
            },
            |_| panic!("the learning search must not start"),
            |_| panic!("the search for the shortest line must not start"),
        );
        assert_eq!(answer, SolveAnswer::Unknown { tested: 0 });

        // 停止の合図があれば最初の探索も始めない。
        let answer = settle(
            &progress,
            |_| {},
            |_| panic!("the first search must not start"),
            |_| panic!("the learning search must not start"),
            |_| panic!("the search for the shortest line must not start"),
        );
        assert_eq!(answer, SolveAnswer::Unknown { tested: 0 });
    }

    #[test]
    fn a_learned_line_is_handed_over_while_the_shortest_one_is_searched() {
        let learned = three_move_plan();
        let shortest = empty_plan();
        let (sender, arrived) = mpsc::channel();
        let mut handed = Vec::new();
        let answer = settle(
            &Progress::default(),
            |plan| {
                handed.push(plan.clone());
                sender.send(()).expect("the other search listens");
            },
            |_| answered(undecided()),
            |_| answered(Answer::Found(learned.clone())),
            {
                let shortest = shortest.clone();
                move |go| {
                    arrived.recv_timeout(PATIENCE).expect("the line arrives");
                    assert!(go(0), "a learned line does not stop the search");
                    answered(Answer::Found(shortest))
                }
            },
        );
        assert_eq!(handed, [learned]);
        assert_eq!(
            answer,
            SolveAnswer::Found {
                plan: shortest,
                shortness: Shortness::Proven
            }
        );
    }

    #[test]
    fn an_answer_of_the_exhaustive_search_stops_the_learning() {
        let plan = three_move_plan();
        for (second, expected) in [
            (
                Answer::Found(plan.clone()),
                SolveAnswer::Found {
                    plan: plan.clone(),
                    shortness: Shortness::Proven,
                },
            ),
            (
                no_win(),
                SolveAnswer::NoWin {
                    hidden_branches: false,
                },
            ),
            // 打ち切られずに「分からない」なら、手数の上限まで調べ切っている。
            (
                Answer::Unknown { tested: 64 },
                SolveAnswer::Unknown { tested: 64 },
            ),
        ] {
            let stopped = AtomicBool::new(false);
            let answer = settle(
                &Progress::default(),
                |_| panic!("no line is handed over"),
                |_| answered(undecided()),
                |go| until_stopped(go, &stopped),
                |_| answered(second),
            );
            assert_eq!(answer, expected);
            assert!(stopped.load(Ordering::Relaxed), "{expected:?}");
        }
    }

    #[test]
    fn the_learning_goes_on_after_the_exhaustive_search_hits_its_limit() {
        thread_local! {
            /// スレッドの終了時に送信側を破棄し、受信側に終了を知らせる。
            static ENDING: RefCell<Option<mpsc::Sender<()>>> = const { RefCell::new(None) };
        }
        let plan = three_move_plan();
        let (sender, ended) = mpsc::channel::<()>();
        let mut handed = Vec::new();
        let answer = settle(
            &Progress::default(),
            |plan| handed.push(plan.clone()),
            |_| answered(undecided()),
            |go| {
                assert_eq!(
                    ended.recv_timeout(PATIENCE),
                    Err(mpsc::RecvTimeoutError::Disconnected),
                    "the thread of the exhaustive search ends"
                );
                assert!(go(0), "the learning goes on");
                answered(Answer::Found(plan.clone()))
            },
            |go| {
                ENDING.set(Some(sender));
                assert!(!go(SOLVE_STEPS), "the limit is reached");
                answered(Answer::Unknown { tested: 1 })
            },
        );
        assert_eq!(handed, std::slice::from_ref(&plan));
        assert_eq!(
            answer,
            SolveAnswer::Found {
                plan,
                shortness: Shortness::Unproven { tested: 1 }
            }
        );
    }

    #[test]
    fn the_stop_ends_both_searches() {
        let progress = Progress::default();
        let [learning, exhaustive] = [AtomicBool::new(false), AtomicBool::new(false)];
        let answer = settle(
            &progress,
            |_| panic!("no line is handed over"),
            |_| answered(undecided()),
            |go| until_stopped(go, &learning),
            |go| {
                progress.stop.store(true, Ordering::Relaxed);
                until_stopped(go, &exhaustive)
            },
        );
        assert_eq!(answer, SolveAnswer::Unknown { tested: 0 });
        assert!(learning.load(Ordering::Relaxed));
        assert!(exhaustive.load(Ordering::Relaxed));
    }

    #[test]
    fn a_panic_on_either_thread_ends_the_other_search_and_is_broken() {
        let broken = SolveAnswer::Broken {
            message: "boom".to_owned(),
        };
        let plan = three_move_plan();

        let stopped = AtomicBool::new(false);
        let answer = caught(|| {
            settle(
                &Progress::default(),
                |_| {},
                |_| answered(undecided()),
                |_| panic!("boom"),
                |go| until_stopped(go, &stopped),
            )
        });
        assert_eq!(answer, broken);
        assert!(stopped.load(Ordering::Relaxed), "the learning panicked");

        let stopped = AtomicBool::new(false);
        let answer = caught(|| {
            settle(
                &Progress::default(),
                |_| {},
                |_| answered(undecided()),
                |go| until_stopped(go, &stopped),
                |_| panic!("boom"),
            )
        });
        assert_eq!(answer, broken);
        assert!(stopped.load(Ordering::Relaxed), "the other search panicked");

        let stopped = AtomicBool::new(false);
        let answer = caught(|| {
            settle(
                &Progress::default(),
                |_| panic!("boom"),
                |_| answered(undecided()),
                |_| answered(Answer::Found(plan.clone())),
                |go| until_stopped(go, &stopped),
            )
        });
        assert_eq!(answer, broken);
        assert!(stopped.load(Ordering::Relaxed), "handing the line panicked");
    }

    #[test]
    fn the_first_and_the_exhaustive_search_are_limited_and_every_step_counts() {
        let progress = Progress::default();
        settle(
            &progress,
            |_| {},
            |go| {
                assert!(go(FIND_STEPS - 1));
                assert!(!go(FIND_STEPS));
                answered(undecided())
            },
            |go| {
                assert!(go(u64::MAX), "the learning has no limit");
                answered(undecided())
            },
            |go| {
                assert!(go(SOLVE_STEPS - 1));
                assert!(!go(SOLVE_STEPS));
                answered(undecided())
            },
        );
        assert_eq!(progress.steps(), 3);

        // `find` が見つけた後の `solve` にも同じ上限がある。
        let plan = three_move_plan();
        settle(
            &Progress::default(),
            |_| {},
            |_| answered(Answer::Found(plan.clone())),
            |_| panic!("the learning search must not start"),
            |go| {
                assert!(go(SOLVE_STEPS - 1));
                assert!(!go(SOLVE_STEPS));
                answered(undecided())
            },
        );
    }

    #[test]
    fn a_line_is_shortest_once_every_shorter_length_is_ruled_out() {
        assert!(is_shortest(3, 2));
        assert!(!is_shortest(3, 1));
        assert!(!is_shortest(1, 0));
        assert!(is_shortest(0, 0));
    }
}
