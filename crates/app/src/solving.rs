//! 画面から局面の探索を始めるためのAPI。
//!
//! [`SolveJob::new`] は仕事と取っ手を返す。呼び出し側は取っ手を手元に残し、別のスレッドを起こして [`SolveJob::run`] を実行する。
//! まず [`find`] で手順を1つ探し、見つかればすぐに渡す。手順が無いと分かった場合を除き、続いて [`solve`] で最短の手順を探す。
//! 回数と時間の上限は無い。途中で止めるには [`SolveHandle::stop`] を呼ぶか、取っ手を捨てる。
//! [`solve`] は手数の上限まで調べても答えが決まらなければ「分からない」を返す。
//! 分岐が多いと現実的な時間内に上限まで調べられないので、探索を止める手段を必ず用意する。
//! スレッドのスタックは [`STACK_BYTES`](cardsim_solve::STACK_BYTES) 以上にする。

use std::any::Any;
use std::error;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use cardsim_core::{Game, Phase};
use cardsim_solve::{Answer, Goal, Plan, Question, Solution, SolveError, find, solve};

use crate::board::Visibility;
use crate::cards::Cards;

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
    /// 分からない。探索を止めたか、手数の上限まで調べても決まらなかった。`tested` の意味は [`Shortness::Unproven`] と同じ。
    Unknown { tested: u32 },
    /// 計算中または手順を渡すときにパニックが起きた。`message` はそのメッセージ。先に渡した手順も信用できない。
    Broken { message: String },
}

/// 仕事の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolveOutcome {
    pub answer: SolveAnswer,
    /// 手を試した回数。2つの探し方の合計。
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

    /// 答えが出るか停止の合図を受けるまで、手数の上限の範囲で探索する。
    ///
    /// [`find`] で手順が見つかれば、最短かどうかを調べる前に `on_found` に1回だけ渡す。
    /// [`solve`] で初めて見つかった手順は結果にだけ含める。
    /// 探索中や `on_found` でパニックが起きた場合は [`SolveAnswer::Broken`] を返す。
    pub fn run(self, on_found: impl FnOnce(&Plan)) -> SolveOutcome {
        let db = self.cards.db();
        let question = &self.question;
        let progress = &*self.progress;
        let keep_going = |_| progress.keep_going();
        let answer = caught(|| {
            settle(
                progress,
                on_found,
                || find(db, question, keep_going),
                || solve(db, question, keep_going),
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

    /// ここまでに手を試した回数。2つの探し方の合計。
    pub fn steps(&self) -> u64 {
        self.progress.steps()
    }
}

impl Drop for SolveHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 2つの探索結果から答えを決める。停止の合図があれば次の探索を始めない。
fn settle(
    progress: &Progress,
    on_found: impl FnOnce(&Plan),
    find: impl FnOnce() -> Solution,
    solve: impl FnOnce() -> Solution,
) -> SolveAnswer {
    if progress.stopped() {
        return SolveAnswer::Unknown { tested: 0 };
    }
    let first = match find().answer {
        Answer::Found(plan) => {
            on_found(&plan);
            Some(plan)
        }
        Answer::NoWin { hidden_branches } => return SolveAnswer::NoWin { hidden_branches },
        Answer::Unknown { .. } => None,
    };
    if progress.stopped() {
        return match first {
            Some(plan) => cut_short(plan, 0),
            None => SolveAnswer::Unknown { tested: 0 },
        };
    }
    match (first, solve().answer) {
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
    use cardsim_core::{Action, ReserveCard, Seat};

    use super::*;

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

    /// `find` と `solve` の答えを指定して仕事の答えを求める。
    fn settled(first: Answer, second: Answer) -> SolveAnswer {
        settle(
            &Progress::default(),
            |_| {},
            || answered(first),
            || answered(second),
        )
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
                || answered(Answer::Found(plan)),
                || {
                    answered(Answer::NoWin {
                        hidden_branches: false,
                    })
                },
            )
        });
        assert!(
            matches!(answer, SolveAnswer::Broken { .. }),
            "the two searches disagree: {answer:?}"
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
            || {
                progress.stop.store(true, Ordering::Relaxed);
                answered(Answer::Unknown { tested: 0 })
            },
            || panic!("the search for the shortest line must not start"),
        );
        assert_eq!(answer, SolveAnswer::Unknown { tested: 0 });

        // 停止の合図があれば最初の探索も始めない。
        let answer = settle(
            &progress,
            |_| {},
            || panic!("the first search must not start"),
            || panic!("the search for the shortest line must not start"),
        );
        assert_eq!(answer, SolveAnswer::Unknown { tested: 0 });
    }

    #[test]
    fn a_line_is_shortest_once_every_shorter_length_is_ruled_out() {
        assert!(is_shortest(3, 2));
        assert!(!is_shortest(3, 1));
        assert!(!is_shortest(1, 0));
        assert!(is_shortest(0, 0));
    }
}
