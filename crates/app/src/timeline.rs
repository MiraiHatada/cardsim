//! マリガン・ターンごとの行動ログと `Agent` の探索結果。
//!
//! 手の行の下に、その手の中の経過を起きた順に出す。
//! ターン開始の経過の位置にターンの見出しを置く。
//! 能力が働いている間の経過は、「〇〇の効果」の段にまとめる。
//!
//! 表示位置の手に `think` があれば候補を表示する。
//! 探索回数・評価値の順に降順で並べる。
//! ログと候補のカード名の公開範囲は盤面と同じ `Visibility` に従う。
//! 説明文は `describe_step` と `describe_candidate` で作る。

use std::cmp::Ordering;

use cardsim_core::{Action, CardDb, CardId, Game, Phase, Seat};
use cardsim_data::CardCatalog;
use cardsim_describe::{card_name, describe_candidate, describe_step};

use crate::board::{HiddenChoices, Visibility};
use crate::labels::Labels;
use crate::moments::{MomentEvent, visible_event};
use crate::rows::{LogPart, RowContext, row};
use crate::session::{Session, Step};

/// ログの中の経過の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MomentAt {
    /// 表示上の手の添え字。
    pub step: usize,
    /// その手の見える経過の中の添え字。`Cards::moments` が返す並びの位置。
    pub index: usize,
}

/// 能力が働いている間の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogSection {
    /// 能力の持ち主の席。
    pub seat: Seat,
    /// 能力を持つカード。
    pub card: CardId,
    /// 段の入れ子の深さ。いちばん外側は1。
    pub depth: usize,
}

/// 行動ログの見出しまたは行動の説明。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimelineEntry {
    /// `── マリガン ──` の見出し。
    Mulligan,
    /// 席ごとのターン番号とプレイヤーの見出し。
    /// `at` はターンが始まった経過の位置。経過から作っていない見出しでは `None`。
    Turn {
        turn: u32,
        seat: Seat,
        at: Option<MomentAt>,
    },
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
    /// 効果の段の頭。`at` は能力が働き始めた経過の位置。
    Effect {
        at: MomentAt,
        section: LogSection,
        description: String,
    },
    /// 手の途中の経過。`step` は表示上の手の添え字、`index` は見える経過の中の添え字。
    /// `index` は `Cards::moments` が返す並びの位置。ログに行を出さない経過も数える。
    /// `section` はその行を含むいちばん内側の段。
    Moment {
        step: usize,
        index: usize,
        section: Option<LogSection>,
        event: MomentEvent,
        parts: Vec<LogPart>,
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
    /// 見える最後の行は、後続の隠した手を含む履歴の末尾を指す。
    session_steps: Vec<usize>,
    /// 表示上の手の添え字から、経過を読んだ履歴の手の添え字への対応。
    moment_steps: Vec<usize>,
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
            moment_steps: (0..total).collect(),
        }
    }

    /// 経過の位置（[`MomentAt::step`]）が指す履歴の手の添え字。範囲外なら `None`。
    ///
    /// [`Self::session_step`] と違い、見える最後の行でも経過を持つ手を指す。
    pub fn moment_step(&self, index: usize) -> Option<usize> {
        self.moment_steps.get(index).copied()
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

    /// 前へ進む操作（次へ・最後へ）を有効にするか。
    /// 見える次の手があるときだけ。
    /// 先に隠した手しか無いときは、生の末尾にいてもいなくても無効にする。
    pub fn can_go_forward(&self) -> bool {
        self.current + 1 < self.total
    }

    /// `visibility` に従って公開範囲を制限した行動ログと探索結果を作る。
    /// 見ている席 `viewer` を基準に、文中の「自分」と「相手」を使い分ける。
    pub fn build(
        session: &Session,
        db: &CardDb,
        catalog: &CardCatalog,
        visibility: Visibility,
        viewer: Seat,
        labels: Labels,
    ) -> Self {
        let view = LogView {
            db,
            catalog,
            visibility,
            viewer,
            labels,
        };
        Self::of_steps(session.steps(), session.current(), view)
    }

    /// 履歴 `steps` と表示位置 `raw_current` から作る。
    pub fn of_steps(steps: &[Step], raw_current: usize, view: LogView<'_>) -> Self {
        let LogView {
            db: _,
            catalog,
            visibility,
            viewer: _,
            labels,
        } = view;
        let hidden = HiddenChoices::of(steps, visibility);
        let visible = visible_steps(steps, visibility, &hidden);
        let mut entries = Vec::with_capacity(steps.len());
        let mut session_steps = Vec::with_capacity(steps.len());
        let mut current = 0;
        let mut current_move = 0;
        // 選択とエクストラPPの有効化・解除は、手に付随する操作なので手数に入れない。
        let mut moves = 0;
        let mut last_group: Option<Group> = None;
        for (index, step) in steps.iter().enumerate() {
            let hidden_step = hidden.hidden[index];
            if !hidden_step {
                if let Some(declaration) = hidden.declaration[index] {
                    if steps[declaration]
                        .action
                        .is_some_and(cardsim_record::counts_as_move)
                    {
                        moves += 1;
                    }
                } else if step.action.is_some_and(cardsim_record::counts_as_move) {
                    moves += 1;
                }
            }
            // 見える行があるまとまりにだけ見出しを出す。
            let revealed = visible.reveal[index];
            if hidden_step || (revealed.is_none() && !visible.show[index]) {
                continue;
            }
            let before = if index == 0 {
                &steps[0].game
            } else {
                &steps[index - 1].game
            };
            // マリガン中や途中の盤面から始めた対局など、ターン開始の経過が無いときは行動前の盤面から見出しを作る。
            let group = group_of(before);
            if last_group != Some(group) {
                last_group = Some(group);
                entries.push(match group {
                    Group::Mulligan => TimelineEntry::Mulligan,
                    Group::Turn { turn, seat } => TimelineEntry::Turn {
                        turn,
                        seat,
                        at: None,
                    },
                });
            }
            // 隠した有効化は、消費が確定した手の直前に見せる。有効化そのものの手は出さない。
            if let Some(arm) = revealed {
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
            let declaration = hidden.declaration[index];
            let description = if let Some(declaration) = declaration {
                let before_declaration = if declaration == 0 {
                    &steps[0].game
                } else {
                    &steps[declaration - 1].game
                };
                let action = steps[declaration]
                    .action
                    .expect("a choosing declaration has an action");
                describe_step(
                    before_declaration,
                    catalog,
                    action,
                    visibility.hand_face_up,
                    labels.lang(),
                )
            } else if index == 0 {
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
            view.push_moments(&mut entries, step, before, display, &mut last_group);
        }
        let total = session_steps.len();
        // 表示中の手が隠れていれば、その直前の見える手の思考を出す。隠した手の思考は見せない。
        // 最後の行を履歴の末尾に対応づける前に思考を取得し、隠した手が続いても表示を変えない。
        let thought = session_steps.get(current).copied().and_then(|raw| {
            let source = hidden
                .declaration
                .get(raw)
                .copied()
                .flatten()
                .unwrap_or(raw);
            steps.get(source).and_then(|step| {
                let think = step.thought.as_ref()?;
                let before = if source == 0 {
                    &steps[0].game
                } else {
                    &steps[source - 1].game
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
        let moment_steps = session_steps.clone();
        // 隠した手が続いても盤面の見え方は変わらない。
        // 最後の行を選んだときに履歴の末尾から対局を続けられるようにする。
        if let Some(last) = session_steps.last_mut() {
            *last = steps.len().saturating_sub(1);
        }
        Self {
            entries,
            current,
            total,
            moves,
            current_move,
            thought,
            session_steps,
            moment_steps,
        }
    }
}

/// ログの表示に使うカードの定義と目録、公開範囲、視点、言語。
#[derive(Clone, Copy)]
pub struct LogView<'a> {
    pub db: &'a CardDb,
    pub catalog: &'a CardCatalog,
    pub visibility: Visibility,
    /// 見ている席。
    pub viewer: Seat,
    pub labels: Labels,
}

impl LogView<'_> {
    /// 表示上の手 `display` の経過を行にして足す。`before` は行動前の盤面。
    ///
    /// 段の頭は、中に出す行ができたときに外側から出す。出す行が無い段は頭も出ない。
    fn push_moments(
        self,
        entries: &mut Vec<TimelineEntry>,
        step: &Step,
        before: &Game,
        display: usize,
        last_group: &mut Option<Group>,
    ) {
        let mut turn_owner = seat_of(before);
        // 開いている段ごとに、見出しを出すまで段の開始位置を覚えておく。
        let mut open: Vec<(LogSection, Option<usize>)> = Vec::new();
        // 添え字から隠した経過の数が分からないよう、見る側が知る経過だけを数える。
        let mut shown = 0;
        for moment in &step.moments {
            let Some(event) = visible_event(moment, self.visibility) else {
                continue;
            };
            let index = shown;
            shown += 1;
            match event {
                MomentEvent::TurnStarted { seat } => {
                    turn_owner = seat;
                    let turn = moment.game.player(seat).turns_taken;
                    let group = Group::Turn { turn, seat };
                    if *last_group != Some(group) {
                        *last_group = Some(group);
                        entries.push(TimelineEntry::Turn {
                            turn,
                            seat,
                            at: Some(MomentAt {
                                step: display,
                                index,
                            }),
                        });
                    }
                }
                MomentEvent::AbilityFired { seat, card, .. }
                | MomentEvent::DirectAbilityStarted { seat, card, .. } => {
                    let depth = open.len() + 1;
                    open.push((LogSection { seat, card, depth }, Some(index)));
                }
                MomentEvent::AbilityEnded { .. } => {
                    open.pop();
                }
                _ => {
                    let ctx = RowContext {
                        db: self.db,
                        catalog: self.catalog,
                        labels: self.labels,
                        viewer: self.viewer,
                        owner: open.last().map_or(turn_owner, |(section, _)| section.seat),
                        in_section: !open.is_empty(),
                    };
                    let Some(parts) = row(event, &moment.game, &ctx) else {
                        continue;
                    };
                    for (section, started) in &mut open {
                        if let Some(index) = started.take() {
                            let name = card_name(self.catalog, section.card);
                            entries.push(TimelineEntry::Effect {
                                at: MomentAt {
                                    step: display,
                                    index,
                                },
                                section: *section,
                                description: self.labels.lang().effect_heading(name),
                            });
                        }
                    }
                    entries.push(TimelineEntry::Moment {
                        step: display,
                        index,
                        section: open.last().map(|(section, _)| *section),
                        event,
                        parts,
                    });
                }
            }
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
fn visible_steps(steps: &[Step], visibility: Visibility, hidden: &HiddenChoices) -> Visible {
    let mut show = vec![true; steps.len()];
    let mut reveal = vec![None; steps.len()];
    // 席ごとに隠した有効化の手。
    let mut hidden_arm: [Option<usize>; 2] = [None, None];
    // 宣言でエクストラPPを仮に消費した手。対応する有効化は確定の手の直前に見せる。
    let mut deferred: [Option<usize>; 2] = [None, None];
    for (index, step) in steps.iter().enumerate() {
        if hidden.hidden[index] {
            show[index] = false;
        }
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
                if hidden.hidden[index] {
                    // 消費が確定するまで、有効化を表示しない。
                    deferred[s] = Some(index);
                } else {
                    // 消費が確定した。隠した有効化をこの手の直前に見せる。
                    reveal[index] = hidden_arm[s].take();
                }
            } else {
                // 解除（ターン終了で切れた分も同じ）。隠した有効化は出さない。
                hidden_arm[s] = None;
                if step.action.is_none() && !visibility.shows_extra_pp_arm(seat) {
                    show[index] = false;
                }
            }
        }
        if hidden.declaration[index].is_some() && deferred[s].take().is_some() {
            reveal[index] = hidden_arm[s].take();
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
