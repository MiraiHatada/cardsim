//! そのターンの問いを解く。手番のプレイヤーがこのターンに必ず目標を達成できるかを調べ、できるなら最短の手順を返す。
//!
//! 目標 [`Goal`] は2つで、このターンに勝つリーサルと、相手の場のフォロワーを全部いなくすること。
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
//! 相手プレイヤーが山札の全部から1枚引くだけの乱数は、何を引いても目標を達成できるかは変わらないので先頭の1枚で代表させる。
//! 手順ではその値を [`BranchValue::OpponentDraw`] にして、何を引いても適合する形で残す。
//! 問いのターンが終わった後の乱数は先を流さず、その行動を「何手かけても達成できない」にする。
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

/// このターンに目標を達成できるかの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 見つかった。手順と、最も長い分岐での自分の行動の数。
    Found(Plan),
    /// この立場の範囲を調べ切ったが、必ず達成できる手順は無い。
    NoWin {
        /// 中身の見えないカードに結果が左右されるので達成と数えなかった分岐があったか。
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
    /// 中身の見えないカードの乱数に当たった回数と、乱数を挟まずに相手の手札の中身を読む行動を数えなかった回数の合計（深さごとの調べ直しも数える）。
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
