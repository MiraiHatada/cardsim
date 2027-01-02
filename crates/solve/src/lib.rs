//! そのターンの問いを解く。手番のプレイヤーが必ず目標を達成できるかを調べ、できるなら手順を返す。
//!
//! [`solve`] は最短の手順を返す。
//! [`find`] は点の高い手から深さ優先で探索し、最初に見つけた手順を返す。手順は最短とは限らない。
//! [`find`] は手順が見つからず、調べ漏れも無いと分かれば「無い」と答える。
//! [`learn`] は試行を繰り返し、評価の高い手順に含まれる手を選びやすくする。長い手順も探せるが、「無い」とは答えない。
//!
//! 以下はどの関数にも共通する決まり。
//!
//! 目標 [`Goal`] はリーサルと、相手の場からフォロワーを一掃すること。
//! 問いの終わりは目標で決まり、ターン番号では区切らない。
//! リーサルは相手の最初の入力待ちか決着までを調べる。相手のターン開始時の処理で決まる勝ちも数える。
//! 場を空にする目標はターン終了を選ぶ前の自分の入力待ちで判定する。ただし勝ちはリーサルと同じ範囲で達成と数える。
//! どちらの目標も探索の形は同じで、達成の判定だけが違う。
//!
//! 答えは「見つかった（手順）」「無い（調べ切った）」「分からない」の3つ。
//! 手順がいつまでも続く局面で再帰が際限なく深くならないように、[`solve`] が調べる手数に上限を設ける。
//! 上限まで調べて決まらなければ「無い」とはせず「分からない」と答える。
//! 乱数の分岐は [`cardsim_core::Unanswered`] の候補をすべて試し、そのすべてで目標を達成できるときだけ達成できるとする。
//!
//! 問いは [`Question`] で、局面・中身の見えないカードの集まり・目標を持つ。
//! 「本人」（相手の手札と山札が見えない）と「手札だけの本人」（自分の山札も見えない）の立場で解ける。
//! ほかの集まりと解けない局面は、[`Question`] を作るときに [`SolveError`] で断る。
//! 「手札だけの本人」が自分の山札から引くと、引いた札は中身の無いまま手札に入る。その札を使う手は合法手から落ちる。
//!
//! 探索は局面を [`cardsim_core::Game::state_hash_up_to_ids`] でまとめる。番号だけが違う局面は同じとみなす。
//! 64ビットのハッシュは別の局面を同じとみなす可能性があるが、局面を丸ごと比べるコストを払わないための妥協。
//!
//! 解き始めるときに [`cardsim_core::Game::hide`] で見えないカードの中身を抜き、探索は [`cardsim_core::HiddenGame`] だけを見る。
//! 中身を尋ねた所だけが止まる。行動を流す途中ならその行動、合法手を並べる途中ならその候補。
//! 問いのターンに止まった行動は達成と数えず、[`Solution::hidden_branches`] に数える。相手のターンに入ってから止まった行動は数えない。
//!
//! 乱数を要求されるたびに、候補の値を1つずつ試す。同じ値はまとめ、値を追加して行動を最初から流し直す。
//! 手順は、解く本人に分からない結果で手を選び分けない。
//! 相手だけが知る乱数の結果が2通り以上あれば、その行動を達成と数えない。中身の無い山札から引く場合は値が1つにまとまるので先へ進む。
//! 相手のターンに入った後は、相手だけが知る乱数の値を試さずに打ち切る。公開の乱数と山札切れは処理を続ける。
//! ほとんどの「ターン終了」で相手の開始時ドローが起きるので、`hidden_branches` には数えない。

#![no_std]

extern crate alloc;

mod finder;
mod learner;
mod mark;
mod plan;
mod question;
mod rules;
mod runner;
mod score;
mod search;

use core::fmt;

use cardsim_core::{CardDb, Game, HideError, Phase};

pub use finder::find;
pub use learner::learn;
pub use plan::{Branch, Next, Node, NodeId, Plan};
pub use question::{Goal, HiddenCards, Question};

/// 問いの終わりまでに目標を達成できるかの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 見つかった。手順と、最も長い分岐での自分の行動の数。
    Found(Plan),
    /// この立場の範囲を調べ切ったが、必ず達成できる手順は無い。
    NoWin {
        /// 問いのターンに見えない情報に左右されるため除外した分岐に出会ったか（[`Solution::hidden_branches`]）。
        /// 相手の開始時ドローで打ち切った分岐は、ほとんどの局面に現れるため数えない。偽でも、ドローの後に勝てることはある。
        hidden_branches: bool,
    },
    /// 分からない。探索を打ち切ったか、[`solve`] が手数の上限まで調べても決まらなかった。
    /// `tested` は達成できる手順が無いと確認した手数の上限。[`find`] は何手まで調べ切ったか分からないので常に0。
    Unknown { tested: u32 },
}

/// [`solve`] と [`find`] が返す答えと探索量。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Solution {
    pub answer: Answer,
    /// 行動を流した回数。値を足して流し直した分も入れる。
    pub steps: u64,
    /// `steps` のうち、値が尽きて（[`cardsim_core::ValuesFailure::Exhausted`]）捨てた回数。
    pub replays: u64,
    /// 自分の山札のカードを候補にした、候補が秘密の乱数の要求（引く・選ぶ）の数。
    pub deck_requests: u64,
    /// 問いのターンに見えない情報に左右されるため除外した分岐の数。[`solve`] が深さを変えて調べ直した分も数える。
    /// 札の中身を尋ねて止まった行動と、相手だけが知る乱数の結果が複数あって止まった行動を数える。
    /// 合法手の候補を落とした場合は、候補の数によらず局面ごとに1回と数える。
    pub hidden_branches: u64,
}

/// 解けなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolveError {
    /// マリガン中か、終局している。
    NotATurn,
    /// 見えないカードの指定が「本人」にも「手札だけの本人」にも該当しない。
    UnsupportedHiddenCards,
    /// 盤面から見えないカードの中身を抜けない。
    Unhideable(HideError),
}

impl fmt::Display for SolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotATurn => f.write_str("the question is not inside a turn"),
            Self::UnsupportedHiddenCards => f.write_str(
                "the hidden cards are those of neither the owner nor the hand-only owner",
            ),
            Self::Unhideable(error) => write!(f, "the cards cannot be hidden: {error}"),
        }
    }
}

impl core::error::Error for SolveError {}

/// [`solve`] を呼び出すスレッドに確保するスタックの大きさ。
///
/// 再帰は1手ごとに1段深くなり、対象の選択や乱数の値が1つ増えるたびにさらに1段深くなる。スタック使用量は1段あたり約2〜3.5KB。
/// 上限があるのは手数だけなので、1手で乱数を何十回も使う手順が続くと `std::thread` の既定の2MiBでは足りない。
pub const STACK_BYTES: usize = 8 * 1024 * 1024;

/// `question` の目標を達成する最短の手順を探す。
///
/// 手数の上限まで調べても答えが決まらなければ [`Answer::Unknown`] を返す。
/// 手数の上限は [`find`] が見つけるどの手順の長さも下回らない。
/// 呼び出すスレッドのスタックは [`STACK_BYTES`] 以上にする。
///
/// 行動を実行する前に毎回 `keep_going` にそれまでの実行回数（乱数の値を追加して再実行した分も含む）を渡す。
/// `false` が返ったら、その行動を実行せずに探索を打ち切る。
///
/// 答えは同じ入力で同じになる。行動は `Game::legal_actions` の順、値は core が返した順に試す。
pub fn solve(
    db: &CardDb,
    question: &Question,
    mut keep_going: impl FnMut(u64) -> bool,
) -> Solution {
    // 手番があることと中身を抜けることは、問いを作るときに確かめている。
    let root = question.hide().expect("the question was checked when made");
    let seat = root.active().expect("the question is inside a turn");
    let rules = rules::Rules::new(db, seat, root.turn(), question.goal());
    let mut search = search::Search::new(runner::Runner::new(rules, &mut keep_going));
    search.run(&root)
}

/// 局面の手番のプレイヤー。マリガン中と終局では `None`。
pub(crate) fn seat_of(game: &Game) -> Option<cardsim_core::Seat> {
    match game.phase {
        Phase::Main(seat) | Phase::Choosing(seat) => Some(seat),
        Phase::Mulligan(_) | Phase::Over(_) => None,
    }
}
