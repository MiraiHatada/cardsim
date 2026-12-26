//! 手番プレイヤーのカードが取れる行動を示す印。
//!
//! 操作の起点（[`Interaction::sources`](crate::Interaction::sources)）とは別に、記録の再生中やCPUの手番でも表示する。

use cardsim_core::{Action, CardDb, Game, Phase, Target};

use crate::board::Visibility;
use crate::interaction::Zone;

/// カード1枚に付ける行動の印。実機の枠の意味に合わせて区別する [fact:screen.card-frames]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionCue {
    /// 手札：プレイできる。
    Play,
    /// 手札：プレイでき、プレイ時の能力の条件も満たす。
    PlayMeetsCondition,
    /// 手札：【アクセラレート】か【結晶】の形でプレイできる。
    PlayAltForm,
    /// 場：リーダーを攻撃できる。
    AttackLeader,
    /// 場：攻撃できるのはフォロワーだけ。
    AttackFollowers,
    /// 場：【アクト】できる。
    Engage,
}

/// 手番プレイヤーの合法手からカードの印を作る。
///
/// プレイできるカードがあることを明かさないため、裏向きの手札には印を付けない。
/// 進化か【融合】だけができるカードにも付けない。
pub fn action_cues(game: &Game, db: &CardDb, visibility: Visibility) -> Vec<(Zone, ActionCue)> {
    let Phase::Main(seat) = game.phase else {
        return Vec::new();
    };
    let player = game.player(seat);
    let hand_shown = visibility.hand_face_up[seat.index()];
    // 有効化したエクストラPPが見えない側には、それで払える【アクト】も見せない [rule:extra-pp.arm-hidden]。
    let shown_pp = if visibility.shows_extra_pp_arm(seat) {
        player.available_pp()
    } else {
        player.pp
    };
    let mut cues: Vec<(Zone, ActionCue)> = Vec::new();
    for action in game.legal_actions(db) {
        let (zone, cue) = match action {
            Action::Play { hand } if hand_shown => {
                let cue = match game.played_form(db, seat, &player.hand[hand]) {
                    Some(_) => ActionCue::PlayAltForm,
                    // 条件を満たすか判定できなければ、条件のないカードと同じ緑の枠にする。
                    None => match game.meets_play_condition(db, seat, hand) {
                        Ok(true) => ActionCue::PlayMeetsCondition,
                        Ok(false) | Err(_) => ActionCue::Play,
                    },
                };
                (Zone::hand(seat, hand), cue)
            }
            Action::Attack { attacker, target } => {
                let cue = match target {
                    Target::Leader => ActionCue::AttackLeader,
                    Target::Follower(_) => ActionCue::AttackFollowers,
                };
                (Zone::board(seat, attacker), cue)
            }
            Action::Engage { unit } => {
                let cost = db.get(player.board[unit].card).engage_cost();
                if cost.is_none_or(|cost| cost > shown_pp) {
                    continue;
                }
                (Zone::board(seat, unit), ActionCue::Engage)
            }
            _ => continue,
        };
        match cues.iter_mut().find(|(known, _)| *known == zone) {
            // リーダーを攻撃できるなら、フォロワーも攻撃できる場合でもリーダー攻撃の印を付ける。
            Some((_, known)) if cue == ActionCue::AttackLeader => *known = cue,
            Some(_) => {}
            None => cues.push((zone, cue)),
        }
    }
    cues
}
