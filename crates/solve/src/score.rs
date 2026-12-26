//! [`find`](crate::find) が探索順を決めるための局面の採点。

use cardsim_core::{HiddenGame, Keywords};

use crate::Goal;
use crate::rules::Rules;

// 局面の点の重み。
const ENEMY_LIFE: i64 = -10;
const OWN_ATTACK: i64 = 4;
const ENEMY_WARD: i64 = -6;
const PP: i64 = 5;
const COMBO: i64 = 3;
const HAND: i64 = 2;

/// 解く本人に見える値だけで局面を採点する。点が高いほど目標に近いとみなす。
pub(crate) fn score(rules: &Rules<'_>, game: &HiddenGame) -> i64 {
    let me = game.side(rules.seat);
    let foe = game.side(rules.seat.other());
    let mut score = match rules.goal {
        Goal::Lethal => ENEMY_LIFE * i64::from(foe.life),
        Goal::ClearBoard => 0,
    };
    for unit in foe.board {
        if !unit.is_follower() || unit.is_dead() {
            continue;
        }
        let bulk = i64::from(3 + unit.life);
        // 一掃が目標なら、相手のフォロワー1体につき体力に3を加えた値で減点する。
        if rules.goal == Goal::ClearBoard {
            score += ENEMY_LIFE * bulk;
        }
        if unit.keywords.contains(Keywords::WARD) {
            score += ENEMY_WARD * bulk;
        }
    }
    for unit in me.board {
        if !unit.is_follower() || unit.is_dead() {
            continue;
        }
        let ready = if unit.attacks == 0 { 2 } else { 1 };
        score += OWN_ATTACK * ready * i64::from(unit.atk);
    }
    let pp = i64::from(me.pp) + i64::from(me.extra_pp && me.extra_pp_armed);
    score + PP * pp + COMBO * i64::from(me.combo) + HAND * me.hand_len as i64
}
