//! マリガン・ターンごとの行動ログと `Agent` の探索結果。
//!
//! 表示位置の手に `think` があれば候補を表示する。
//! 探索回数・評価値の順に降順で並べる。
//! ログと候補のカード名の公開範囲は盤面と同じ `Visibility` に従う。
//! 説明文は `describe_step` と `describe_candidate` で作る。

use std::cmp::Ordering;

use cardsim_core::{Action, CardDb, Game, Phase, Seat};
use cardsim_data::CardCatalog;
use cardsim_describe::{describe_candidate, describe_step};

use crate::board::Visibility;
use crate::labels::Labels;
use crate::moments::{MomentEvent, visible_event};
use crate::session::Session;

/// 行動ログの見出しまたは行動の説明。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimelineEntry {
    /// `── マリガン ──` の見出し。
    Mulligan,
    /// 席ごとのターン番号とプレイヤーの見出し。
    Turn { turn: u32, seat: Seat },
    /// 行動の行。
    /// `index` は表示の行の添え字（選択も1行）。
    /// `number` は利用者に見せる手の番号。選択の行は直前の手の番号を持ち、エクストラPPの有効化・解除の行は持たない。
    Step {
        index: usize,
        number: Option<usize>,
        description: String,
    },
    /// 消費が確定した、隠していたエクストラPPの有効化。手ではないので手の番号を持たない [rule:extra-pp.arm-hidden]。
    ExtraPpArmed { description: String },
    /// 手の途中の経過。`step` は表示上の手の添え字、`index` は見える経過の中の添え字。
    Moment {
        step: usize,
        index: usize,
        event: MomentEvent,
        description: String,
    },
}

/// 行動ログと表示位置の手の探索結果。
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineView {
    pub entries: Vec<TimelineEntry>,
    /// 表示中の手の表示上の添え字。0は開始時の盤面。
    pub current: usize,
    /// 表示の行の数（開始時の盤面を含む）。選択も1行と数える。
    pub total: usize,
    /// 手数（選択と、エクストラPPの有効化・解除を数えない）。開始時の盤面を含まない。
    pub moves: usize,
    /// 表示中の盤面の手数。開始時の盤面は0。
    pub current_move: usize,
    /// 表示位置の手に記録された探索結果。
    pub thought: Option<ThoughtView>,
    /// 表示上の手の添え字から、履歴の手の添え字への対応。
    session_steps: Vec<usize>,
    /// 表示中の履歴の手の添え字。
    session_current: usize,
    /// 履歴の手の数（開始時の盤面を含む）。
    session_total: usize,
}

/// `Agent` の行動選択時の候補と探索結果。
#[derive(Clone, Debug, PartialEq)]
pub struct ThoughtView {
    pub agent: String,
    pub summary: Option<String>,
    /// 探索回数・評価値の順に降順で並べた候補。同順位は記録順。
    pub candidates: Vec<ThoughtCandidateView>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThoughtCandidateView {
    pub action: Action,
    pub description: String,
    pub visits: Option<u32>,
    pub value: Option<f32>,
    /// 記録された行動と一致する候補か。
    pub chosen: bool,
}

impl TimelineView {
    /// 表示上の手の添え字と履歴の手の添え字が同じ並びのビューを作る。隠した手が無いときとテスト用。
    /// `moves` は選択と有効化・解除を数えない手数、`current_move` は表示中の手数。
    pub fn from_entries(
        entries: Vec<TimelineEntry>,
        current: usize,
        total: usize,
        moves: usize,
        current_move: usize,
        thought: Option<ThoughtView>,
    ) -> Self {
        Self {
            entries,
            current,
            total,
            moves,
            current_move,
            thought,
            session_steps: (0..total).collect(),
            session_current: current,
            session_total: total,
        }
    }

    /// 表示上の手 `index` に対応する履歴の手の添え字。範囲外なら `None`。
    pub fn session_step(&self, index: usize) -> Option<usize> {
        self.session_steps.get(index).copied()
    }

    /// 表示中の手の次に見える手（履歴の添え字）。隠した手は飛ばす。
    pub fn next_step(&self) -> Option<usize> {
        self.session_steps.get(self.current + 1).copied()
    }

    /// 表示中の手の前の見える手（履歴の添え字）。隠した手は飛ばす。
    pub fn previous_step(&self) -> Option<usize> {
        self.current
            .checked_sub(1)
            .and_then(|index| self.session_steps.get(index).copied())
    }

    /// 前へ進む操作（Next）を有効にするか。
    /// 見える次の手があるときだけ。
    /// 先に隠した手しか無いときは、生の末尾にいてもいなくても無効にする。
    pub fn can_go_forward(&self) -> bool {
        self.current + 1 < self.total
    }

    /// 末尾へ進む操作（Last）を有効にするか。生の末尾にいなければ、隠した手へも着ける。
    pub fn can_go_last(&self) -> bool {
        !self.at_raw_end()
    }

    /// 表示中の手が履歴の末尾にあるか。
    pub fn at_raw_end(&self) -> bool {
        self.session_current + 1 >= self.session_total
    }

    /// `visibility` に従って公開範囲を制限した行動ログと探索結果を作る。
    pub fn build(
        session: &Session,
        db: &CardDb,
        catalog: &CardCatalog,
        visibility: Visibility,
        labels: Labels,
    ) -> Self {
        let steps = session.steps();
        let visible = visible_steps(session, visibility);
        let raw_current = session.current();
        let mut entries = Vec::with_capacity(steps.len());
        let mut session_steps = Vec::with_capacity(steps.len());
        let mut current = 0;
        let mut current_move = 0;
        // 選択とエクストラPPの有効化・解除は、手に付随する操作なので手数に入れない。
        let mut moves = 0;
        let mut last_group: Option<Group> = None;
        for (index, step) in steps.iter().enumerate() {
            if step.action.is_some_and(cardsim_record::counts_as_move) {
                moves += 1;
            }
            let before = if index == 0 {
                &steps[0].game
            } else {
                &steps[index - 1].game
            };
            let group = group_of(before);
            if last_group != Some(group) {
                last_group = Some(group);
                entries.push(match group {
                    Group::Mulligan => TimelineEntry::Mulligan,
                    Group::Turn { turn, seat } => TimelineEntry::Turn { turn, seat },
                });
            }
            // 隠した有効化は、消費が確定した手の直前に見せる。有効化そのものの手は出さない。
            if let Some(arm) = visible.reveal[index] {
                let arm_before = if arm == 0 {
                    &steps[0].game
                } else {
                    &steps[arm - 1].game
                };
                entries.push(TimelineEntry::ExtraPpArmed {
                    description: describe_step(
                        arm_before,
                        catalog,
                        Action::ArmExtraPp,
                        visibility.hand_face_up,
                        labels.lang(),
                    ),
                });
            }
            if !visible.show[index] {
                continue;
            }
            let display = session_steps.len();
            // 説明文は公開範囲に従って行動前の盤面から作り直す。言語もこのときの `labels` を使う。
            let description = if index == 0 {
                labels.battle_start().to_string()
            } else if let Some(action) = step.action {
                describe_step(
                    before,
                    catalog,
                    action,
                    visibility.hand_face_up,
                    labels.lang(),
                )
            } else {
                labels.disarm().to_string()
            };
            // エクストラPPの有効化と解除は手ではないので、手の番号を付けない。
            let number = match step.action {
                Some(Action::ArmExtraPp) => None,
                None if index > 0 => None,
                _ => Some(moves),
            };
            entries.push(TimelineEntry::Step {
                index: display,
                number,
                description,
            });
            session_steps.push(index);
            // 表示中の手が隠れていれば、その直前の見える手を表示する。
            if index <= raw_current {
                current = display;
                current_move = moves;
            }
            // その手の中の経過を、起きた順に行動の下へ出す。
            // 見る側が知らない経過は出さず、添え字も出した経過だけで数える（隠した経過の数を添え字から読ませない）。
            let mut shown = 0;
            for moment in &step.moments {
                if let Some((event, description)) =
                    visible_event(moment, db, catalog, visibility, labels)
                {
                    entries.push(TimelineEntry::Moment {
                        step: display,
                        index: shown,
                        event,
                        description,
                    });
                    shown += 1;
                }
            }
        }
        let total = session_steps.len();
        // 表示中の手が隠れていれば、その直前の見える手の思考を出す。隠した手の思考は見せない。
        let thought = session_steps.get(current).copied().and_then(|raw| {
            steps.get(raw).and_then(|step| {
                let think = step.thought.as_ref()?;
                let before = if raw == 0 {
                    &steps[0].game
                } else {
                    &steps[raw - 1].game
                };
                let acting = seat_of(before);
                let mut candidates: Vec<ThoughtCandidateView> = think
                    .candidates
                    .iter()
                    .filter(|candidate| {
                        let action: Action = candidate.action;
                        action != Action::ArmExtraPp || visibility.shows_extra_pp_arm(acting)
                    })
                    .map(|candidate| {
                        let action: Action = candidate.action;
                        ThoughtCandidateView {
                            action,
                            description: describe_candidate(
                                before,
                                catalog,
                                action,
                                step.action,
                                visibility.hand_face_up,
                                labels.lang(),
                            ),
                            visits: candidate.visits,
                            value: candidate.value,
                            chosen: step.action == Some(action),
                        }
                    })
                    .collect();
                candidates.sort_by(by_visits_then_value);
                Some(ThoughtView {
                    agent: think.agent.clone(),
                    summary: think.summary.clone(),
                    candidates,
                })
            })
        });
        Self {
            entries,
            current,
            total,
            moves,
            current_move,
            thought,
            session_steps,
            session_current: raw_current,
            session_total: steps.len(),
        }
    }
}

/// 見る側に出す手と、消費が確定した手で見せる有効化。
struct Visible {
    /// 手ごとに、その手の行を出すか。
    show: Vec<bool>,
    /// 消費が確定した手（生の添え字）→ 見せる有効化の手（生の添え字）。
    reveal: Vec<Option<usize>>,
}

/// 相手プレイヤーのエクストラPPの有効化と解除は、消費が確定するまで隠す [rule:extra-pp.arm-hidden]。
/// 隠した有効化は、消費が確定した手の直前で見せる。
fn visible_steps(session: &Session, visibility: Visibility) -> Visible {
    let steps = session.steps();
    let mut show = vec![true; steps.len()];
    let mut reveal = vec![None; steps.len()];
    // 席ごとに隠した有効化の手。
    let mut hidden_arm: [Option<usize>; 2] = [None, None];
    for (index, step) in steps.iter().enumerate() {
        let before = if index == 0 {
            &steps[0].game
        } else {
            &steps[index - 1].game
        };
        let Some(seat) = before.deciding_seat() else {
            continue;
        };
        let s = seat.index();
        let was_armed = before.player(seat).extra_pp_armed;
        let is_armed = step.game.player(seat).extra_pp_armed;
        if step.action == Some(Action::ArmExtraPp) {
            if !visibility.shows_extra_pp_arm(seat) {
                show[index] = false;
                hidden_arm[s] = Some(index);
            }
        } else if was_armed && !is_armed {
            if before.player(seat).extra_pp && !step.game.player(seat).extra_pp {
                // 消費が確定した。隠した有効化をこの手の直前に見せる。
                reveal[index] = hidden_arm[s].take();
            } else {
                // 解除（ターン終了で切れた分も同じ）。隠した有効化は出さない。
                hidden_arm[s] = None;
                if step.action.is_none() && !visibility.shows_extra_pp_arm(seat) {
                    show[index] = false;
                }
            }
        }
    }
    Visible { show, reveal }
}

/// その手が属するログのまとまり。前の盤面で決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Mulligan,
    Turn { turn: u32, seat: Seat },
}

fn group_of(game: &Game) -> Group {
    if matches!(game.phase, Phase::Mulligan(_)) {
        Group::Mulligan
    } else {
        let seat = seat_of(game);
        Group::Turn {
            turn: game.player(seat).turns_taken,
            seat,
        }
    }
}

/// 行動前の盤面で行動するプレイヤーの席。終局では先攻を返す。
fn seat_of(game: &Game) -> Seat {
    game.deciding_seat().unwrap_or(Seat::First)
}

/// 探索回数・評価値の順に降順で比較する。
/// 値がある候補は無い候補より先。
/// 同順位は記録順を保つため `Equal` を返す。
fn by_visits_then_value(a: &ThoughtCandidateView, b: &ThoughtCandidateView) -> Ordering {
    let visits = match (a.visits, b.visits) {
        (Some(left), Some(right)) => right.cmp(&left),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    };
    visits.then_with(|| match (a.value, b.value) {
        (Some(left), Some(right)) => right.partial_cmp(&left).unwrap_or(Ordering::Equal),
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (None, None) => Ordering::Equal,
    })
}
