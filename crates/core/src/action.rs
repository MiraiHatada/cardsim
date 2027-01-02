//! プレイヤーの決断。番号は行動をした時点の位置を指す（手札の並び、場の並び＝古さの順）。

use crate::effect::MAX_MODES;
use crate::state::{MAX_BOARD, MAX_HAND, OPENING_HAND, Pick};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Leader,
    /// 相手の場の番号。
    Follower(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// ビットiが立っていれば初手のi番のカードを戻す。
    Mulligan {
        swap: u8,
    },
    Play {
        hand: usize,
    },
    Attack {
        attacker: usize,
        target: Target,
    },
    Evolve {
        unit: usize,
    },
    SuperEvolve {
        unit: usize,
    },
    /// 後攻がエクストラPPのスイッチを押して有効化する [rule:extra-pp.arm]。有効化したスイッチはこのターンの間だけ効く。
    ArmExtraPp,
    /// `Phase::Choosing` の間に対象を1つ選ぶ。
    Choose(Pick),
    EndTurn,
    /// 自分の場にあるアミュレットの【アクト】を使う。
    Engage {
        unit: usize,
    },
    /// 手札の `hand` 番のカードへの【融合】：その後、素材を `Choose(Pick::Hand(i))` で選び、`Choose(Pick::Done)` で終える。
    Fuse {
        hand: usize,
    },
}

/// [`Action::index`] が使う固定の行動の空間の大きさ（強化学習の方策の出力と合法手のマスク）。並び：
///
/// | 範囲   | 行動                                                         |
/// |--------|--------------------------------------------------------------|
/// | 0..16  | `Mulligan { swap }`、番号 = swap                             |
/// | 16..25 | `Play { hand }`                                              |
/// | 25..55 | `Attack`、25 + attacker * 6 + (0 = リーダー, 1 + フォロワー) |
/// | 55..60 | `Evolve { unit }`                                            |
/// | 60..65 | `SuperEvolve { unit }`                                       |
/// | 65     | `ArmExtraPp`                                                 |
/// | 66..71 | `Choose(Pick::Enemy(i))`                                     |
/// | 71..76 | `Choose(Pick::Ally(i))`                                      |
/// | 76..85 | `Choose(Pick::Hand(i))`                                      |
/// | 85     | `EndTurn`                                                    |
/// | 86..90 | `Choose(Pick::Mode(i))`                                      |
/// | 90..95 | `Engage { unit }`                                            |
/// | 95     | `Choose(Pick::EnemyLeader)`                                  |
/// | 96..105| `Fuse { hand }`                                              |
/// | 105    | `Choose(Pick::Done)`（【融合】の素材を選び終える）           |
pub const ACTION_SPACE: usize = 106;

const PLAY: usize = 16;
const ATTACK: usize = PLAY + MAX_HAND;
const EVOLVE: usize = ATTACK + MAX_BOARD * (MAX_BOARD + 1);
const SUPER_EVOLVE: usize = EVOLVE + MAX_BOARD;
const ARM: usize = SUPER_EVOLVE + MAX_BOARD;
const CHOOSE_ENEMY: usize = ARM + 1;
const CHOOSE_ALLY: usize = CHOOSE_ENEMY + MAX_BOARD;
const CHOOSE_HAND: usize = CHOOSE_ALLY + MAX_BOARD;
const END_TURN: usize = CHOOSE_HAND + MAX_HAND;
const CHOOSE_MODE: usize = END_TURN + 1;
const ENGAGE: usize = CHOOSE_MODE + MAX_MODES;
const CHOOSE_ENEMY_LEADER: usize = ENGAGE + MAX_BOARD;
const FUSE: usize = CHOOSE_ENEMY_LEADER + 1;
const CHOOSE_DONE: usize = FUSE + MAX_HAND;
const _: () = assert!(CHOOSE_DONE + 1 == ACTION_SPACE);

/// マリガンの行動は `swap` のビットで交換するカードを選ぶ。行動の空間の先頭は `Mulligan` に16通りを割いている（`PLAY` が16）。
/// `swap` は `u8` なので、手札がどちらの範囲にも収まることを確かめる。`OPENING_HAND` が範囲を超えるとコンパイルが止まる。
const _: () = assert!(OPENING_HAND <= u8::BITS as usize && (1usize << OPENING_HAND) <= PLAY);

impl Action {
    /// 固定の行動の空間（`0..ACTION_SPACE`）での位置。手札と場の大きさに上限があるので、どの合法手にも位置がある。
    pub fn index(self) -> usize {
        match self {
            Action::Mulligan { swap } => swap as usize,
            Action::Play { hand } => PLAY + hand,
            Action::Attack { attacker, target } => {
                let t = match target {
                    Target::Leader => 0,
                    Target::Follower(i) => 1 + i,
                };
                ATTACK + attacker * (MAX_BOARD + 1) + t
            }
            Action::Evolve { unit } => EVOLVE + unit,
            Action::SuperEvolve { unit } => SUPER_EVOLVE + unit,
            Action::ArmExtraPp => ARM,
            Action::Choose(Pick::Enemy(i)) => CHOOSE_ENEMY + i,
            Action::Choose(Pick::EnemyLeader) => CHOOSE_ENEMY_LEADER,
            Action::Choose(Pick::Ally(i)) => CHOOSE_ALLY + i,
            Action::Choose(Pick::Hand(i)) => CHOOSE_HAND + i,
            Action::Choose(Pick::Mode(i)) => CHOOSE_MODE + i,
            Action::EndTurn => END_TURN,
            Action::Engage { unit } => ENGAGE + unit,
            Action::Fuse { hand } => FUSE + hand,
            Action::Choose(Pick::Done) => CHOOSE_DONE,
        }
    }

    /// [`Action::index`] の逆関数。`i >= ACTION_SPACE` なら None。
    pub fn from_index(i: usize) -> Option<Action> {
        Some(match i {
            0..PLAY => Action::Mulligan { swap: i as u8 },
            PLAY..ATTACK => Action::Play { hand: i - PLAY },
            ATTACK..EVOLVE => {
                let k = i - ATTACK;
                let target = match k % (MAX_BOARD + 1) {
                    0 => Target::Leader,
                    t => Target::Follower(t - 1),
                };
                Action::Attack {
                    attacker: k / (MAX_BOARD + 1),
                    target,
                }
            }
            EVOLVE..SUPER_EVOLVE => Action::Evolve { unit: i - EVOLVE },
            SUPER_EVOLVE..ARM => Action::SuperEvolve {
                unit: i - SUPER_EVOLVE,
            },
            ARM => Action::ArmExtraPp,
            CHOOSE_ENEMY..CHOOSE_ALLY => Action::Choose(Pick::Enemy(i - CHOOSE_ENEMY)),
            CHOOSE_ALLY..CHOOSE_HAND => Action::Choose(Pick::Ally(i - CHOOSE_ALLY)),
            CHOOSE_HAND..END_TURN => Action::Choose(Pick::Hand(i - CHOOSE_HAND)),
            END_TURN => Action::EndTurn,
            CHOOSE_MODE..ENGAGE => Action::Choose(Pick::Mode(i - CHOOSE_MODE)),
            ENGAGE..CHOOSE_ENEMY_LEADER => Action::Engage { unit: i - ENGAGE },
            CHOOSE_ENEMY_LEADER => Action::Choose(Pick::EnemyLeader),
            FUSE..CHOOSE_DONE => Action::Fuse { hand: i - FUSE },
            CHOOSE_DONE => Action::Choose(Pick::Done),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionError {
    /// `Game::legal_actions` に存在しない行動。
    Illegal,
    /// 乱数の種を持たない対局（[`crate::Game::new_with`]）を [`crate::Game::step`] で進めようとした。盤面は変わらない。
    Unseeded,
}

/// [`crate::Game::step_with`] の失敗。盤面は返らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepError {
    /// `Game::legal_actions` に存在しない行動。
    Illegal,
    /// 進行役がやめた。[`crate::Dealer::finish`] が断ったときも含む。
    Stopped,
    /// 進行役の答えた番号が候補の外。
    OutOfRange,
    /// 中身の無い札を参照しようとして指し手が止まった。
    /// `turn` は停止時点の通しのターン番号。呼び出し側は相手のターンに移った後で止まったかを判別できる。
    Unseen { turn: u32 },
}
