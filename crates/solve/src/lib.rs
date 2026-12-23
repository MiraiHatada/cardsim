//! そのターンの問いを解く。手番のプレイヤーが必ず目標を達成できるかを調べ、できるなら最短の手順を返す。
//!
//! 目標 [`Goal`] はリーサルと、相手の場からフォロワーを一掃すること。
//! 問いの終わりは目標で決まり、ターン番号では区切らない。
//! リーサルは相手の最初の入力待ちか決着までを調べる。相手のターン開始時の処理で決まる勝ちも数える。
//! 場を空にする目標はターン終了を選ぶ前の自分の入力待ちで判定する。ただし勝ちはリーサルと同じ範囲で達成と数える。
//! どちらも探索の形は同じで、達成の判定だけが違う。
//!
//! 答えは「見つかった（手順）」「無い（調べ切った）」「分からない（打ち切った）」の3つ。
//! 乱数の分岐は [`cardsim_core::RandomRequest`] の候補をすべて試し、そのすべてで目標を達成できるときだけ達成できるとする。
//!
//! 問いは [`Question`] で、局面・中身の見えないカードの集まり・目標を持つ。
//! 今は「本人」の立場（相手の手札と山札が見えない）だけを解ける。ほかの集まりは [`SolveError::UnsupportedHiddenCards`] で断る。
//!
//! 探索は局面を [`cardsim_core::Game::state_hash`] でまとめる。
//! 64ビットのハッシュは別の局面を同じとみなす可能性があるが、局面を丸ごと比べるコストを払わないための妥協。
//!
//! 乱数は [`cardsim_core::Game::give_values`] に値を足して流し直し、分岐させる。行動が乱数を何度か引くと、その回数だけ流し直す。
//! 自分のターン中に相手が山札全体から1枚引くだけなら、目標の達成は引いたカードに依らないので先頭の1枚で代表させる。
//! 手順ではその値を [`BranchValue::OpponentDraw`] にして、何を引いても適合する形で残す。
//! 相手のターンに入った後は、開始時ドローなどの見えないカードの乱数に当たった時点で打ち切り、その行動では目標を達成できないとみなす。
//! 公開の乱数と山札切れは自分のターン中と同じように処理する。
//! 乱数を挟まずに相手の手札の中身を読む能力が働く行動も、達成と数えない。
//! 今のカードプールでは(card:10502120) の【進化時】がこれにあたる。

#![no_std]

extern crate alloc;

mod plan;
mod question;
mod search;

use core::fmt;

use cardsim_core::{CardDb, Game, Phase};

pub use plan::{Branch, BranchValue, Next, Node, NodeId, Plan};
pub use question::{Goal, HiddenCards, Question};

/// 問いの終わりまでに目標を達成できるかの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 見つかった。手順と、最も長い分岐での自分の行動の数。
    Found(Plan),
    /// この立場の範囲を調べ切ったが、必ず達成できる手順は無い。
    NoWin {
        /// 自分のターン中に、見えないカードの中身に結果が左右されるため除外した分岐があったか。
        /// 相手の開始時ドローで打ち切った分岐は、ほとんどの局面に現れるため数えない。偽でも、ドローの後に勝てることはある。
        hidden_branches: bool,
    },
    /// 打ち切った。`tested` 手まで調べて無かった。
    Unknown { tested: u32 },
}

/// 解いた答えと、調べた量。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Solution {
    pub answer: Answer,
    /// `Game::step` を呼んだ回数。値を足して流し直した分も入れる。
    pub steps: u64,
    /// `steps` のうち、値が尽きて（`ActionError::NeedsValue`）捨てた回数。
    pub replays: u64,
    /// 自分の山札のカードを候補にした、候補が秘密の乱数の要求（引く・選ぶ）の数。
    pub deck_requests: u64,
    /// 自分のターン中に見えないカードの乱数で打ち切った回数と、乱数を挟まずに相手の手札の中身を読むため除外した行動の回数の合計。
    /// 深さを変えて調べ直した分も数える。
    pub hidden_branches: u64,
}

/// 解けなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolveError {
    /// マリガン中か、終局している。
    NotATurn,
    /// 渡された中身の見えないカードの集まりが「本人」の集まりではない。
    UnsupportedHiddenCards,
}

impl fmt::Display for SolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotATurn => f.write_str("the question is not inside a turn"),
            Self::UnsupportedHiddenCards => {
                f.write_str("the hidden cards are not the owner's hidden cards")
            }
        }
    }
}

impl core::error::Error for SolveError {}

/// `question` を解く。`keep_going` は調べた局面の数を受け取り、続けるなら `true` を返す。
///
/// 答えは同じ入力で同じになる。行動は `Game::legal_actions` の順、値は core が返した順に試す。
pub fn solve(
    db: &CardDb,
    question: &Question,
    mut keep_going: impl FnMut(u64) -> bool,
) -> Result<Solution, SolveError> {
    let game = question.game();
    let seat = match game.phase {
        Phase::Main(seat) | Phase::Choosing(seat) => seat,
        Phase::Mulligan(_) | Phase::Over(_) => return Err(SolveError::NotATurn),
    };
    if !question.hidden().matches_own(game, seat) {
        return Err(SolveError::UnsupportedHiddenCards);
    }
    // 問いの局面は写してから記録を外す。封を持ったまま流すと、探索の1手ごとに記録を積む。
    // 乱数は毎回 `Game::give_values` で与えるので、乱数を作り直す seed は答えに効かない。
    let mut detached = game.clone();
    detached.detach_with_seed(0);
    let mut search = search::Search::new(db, seat, detached.turn, question.goal(), &mut keep_going);
    Ok(search.run(&detached))
}

/// 局面の手番のプレイヤー。マリガン中と終局では `None`。
pub(crate) fn seat_of(game: &Game) -> Option<cardsim_core::Seat> {
    match game.phase {
        Phase::Main(seat) | Phase::Choosing(seat) => Some(seat),
        Phase::Mulligan(_) | Phase::Over(_) => None,
    }
}
