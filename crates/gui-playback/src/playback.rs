//! 1手の再生。時間を進め、今の盤面・構え・動き・状態を答える。
//!
//! 盤面を替える時刻と動きを1手分の表にまとめる。途中で方針が変わったら、次のまとまりから新しい方針を適用する。
//! 経過時間の合計で表を引くので、同じ時間を一度に渡しても細かく分けても表示は変わらない。
//!
//! 盤面の番号は、0が始まりの盤面、`i + 1` が経過の `i` 番目の直後の盤面、`経過の数 + 1` が終わりの盤面。

use std::time::Duration;

use cardsim_app::{
    AttackTarget, BoardView, CardId, Chosen, Declaration, HandView, InstanceId, KeywordChange,
    LeaderMarkChange, MomentEvent, MoveOrigin, PhaseView, ReplayMove, Seat, SeatView, StageKind,
    StatsChange,
};

use crate::assemble::{Group, assemble};
use crate::lengths::{self, Amount, Policy, Tempo};
use crate::values::{Anchor, Frame, Motion, MotionKind, MotionStyle, PlayState, Stance, Wake};

/// 動きの開始時刻と内容。`duration` が `u64::MAX` なら終了時刻は未定。
#[derive(Clone, Debug)]
struct Cue {
    at: u64,
    duration: u64,
    kind: MotionKind,
    target: Anchor,
    source: Option<Anchor>,
    from_board: usize,
    to_board: usize,
    style: MotionStyle,
}

/// 構えを出している間。
#[derive(Clone, Debug)]
struct StanceSpan {
    from: u64,
    to: u64,
    /// 構えが整うまで。0ならすぐ整う。
    ramp: u64,
    stance: Stance,
}

/// 作った1手の時間の表。
#[derive(Clone, Debug, Default)]
struct Timeline {
    /// 盤面を替える時刻と盤面の番号。時刻の順。
    commits: Vec<(u64, usize)>,
    cues: Vec<Cue>,
    stances: Vec<StanceSpan>,
    /// 予告、まとまり、締めの始まりの時刻。
    starts: Vec<u64>,
    /// ターン開始の盤面を出す時刻。
    turn: Option<u64>,
    /// 手の終わりの盤面に切り替わる時刻。
    caught: u64,
    /// 手と手の間の終わり。
    gap_end: u64,
    /// 動きがすべて消える時刻。
    motion_end: u64,
}

/// この手の後に、手と手の間を置くか。
///
/// マリガンは見える経過が無くても置く。後から決めるCPUの手が、人の決定と同時に出ないようにする。
fn paced(replay: &ReplayMove) -> bool {
    replay.has_moments || matches!(replay.declaration, Some(Declaration::Mulligan { .. }))
}

/// 1手の再生。
#[derive(Clone, Debug)]
pub struct Playback {
    replay: ReplayMove,
    groups: Vec<Group>,
    /// 最初に見せる経過の添字。マリガンの手は、最初の `TurnStarted` の前を見せない。
    first: usize,
    /// 手札を見せていない席の札の仮の位置を決める数。
    temp: u64,
    /// ターン開始の盤面で始める。
    hold_turn: bool,
    /// どのまとまりから、どの方針で見せるか。
    switches: Vec<(usize, Policy)>,
    policy: Policy,
    line: Timeline,
    time: u64,
}

impl Playback {
    /// `replay` を `policy` で再生する。`temp` は手札を見せていない席の札の仮の位置を決める数。
    ///
    /// 経過の生成を省いた手（`replay.moments` が空で `has_moments` が真）は、演出の量が「なし」のときだけ使う。
    pub fn new(replay: ReplayMove, policy: Policy, temp: u64) -> Self {
        Self::build(replay, policy, temp, false)
    }

    /// `replay` の `TurnStarted` の直後の盤面で始める。「なし」の方針でも、そこで始まる。
    pub fn at_turn_start(replay: ReplayMove, policy: Policy, temp: u64) -> Self {
        let mut playback = Self::build(replay, policy, temp, true);
        playback.time = playback.line.turn.unwrap_or(playback.line.caught);
        playback
    }

    fn build(replay: ReplayMove, policy: Policy, temp: u64, hold_turn: bool) -> Self {
        let first = first_shown(&replay);
        let groups = assemble(&replay.moments, first);
        let switches = vec![(0, policy)];
        let line = layout(&replay, &groups, first, temp, hold_turn, &switches);
        Self {
            replay,
            groups,
            first,
            temp,
            hold_turn,
            switches,
            policy,
            line,
            time: 0,
        }
    }

    /// 経過時間の分だけ進める。
    pub fn advance(&mut self, elapsed: Duration) {
        self.advance_ticks(lengths::ticks_of(elapsed, self.policy.speed));
    }

    /// `ticks` だけ進め、手と手の間を過ぎた分を返す。
    pub(crate) fn advance_ticks(&mut self, ticks: u64) -> u64 {
        let before = self.time;
        self.time = before.saturating_add(ticks);
        self.time.saturating_sub(before.max(self.line.gap_end))
    }

    /// 演出を飛ばして、終わりの盤面で静止する。間も終える。
    pub fn skip(&mut self) {
        self.time = self
            .time
            .max(self.line.caught)
            .max(self.line.gap_end)
            .max(self.line.motion_end);
    }

    /// 方針を替える。倍速はすぐ効く。量と間は、今のまとまりの次から。「なし」ならすぐ静止にする。
    /// 手の終わりの盤面になった後は、倍速以外の変更は次の手から適用する。
    pub fn set_policy(&mut self, policy: Policy) {
        let old = self.policy;
        self.policy = policy;
        if self.caught() || (old.amount == policy.amount && old.gap == policy.gap) {
            return;
        }
        if policy.amount == Amount::None && old.amount != Amount::None {
            self.line = Timeline {
                commits: vec![(0, self.end_number())],
                caught: self.time,
                gap_end: self.time.saturating_add(lengths::gap(policy.gap)),
                motion_end: self.time,
                ..Timeline::default()
            };
            return;
        }
        let now = self
            .line
            .starts
            .iter()
            .rposition(|&start| start <= self.time)
            .unwrap_or(0);
        self.switches.retain(|&(from, _)| from <= now);
        self.switches.push((now + 1, policy));
        self.line = layout(
            &self.replay,
            &self.groups,
            self.first,
            self.temp,
            self.hold_turn,
            &self.switches,
        );
    }

    fn end_number(&self) -> usize {
        self.replay.moments.len() + 1
    }

    /// 今描く盤面の番号。
    pub fn board_number(&self) -> usize {
        self.line
            .commits
            .iter()
            .rev()
            .find(|&&(at, _)| at <= self.time)
            .map_or(0, |&(_, number)| number)
    }

    /// 今描く盤面。
    pub fn board(&self) -> &BoardView {
        self.board_at(self.board_number())
    }

    /// `number` 番の盤面。動きの始まりと終わりの盤面から、消えた札や動く札を描くのに使う。
    pub fn board_at(&self, number: usize) -> &BoardView {
        board_of(&self.replay, number)
    }

    pub fn stance(&self) -> Option<Stance> {
        self.line
            .stances
            .iter()
            .find(|span| span.from <= self.time && self.time < span.to)
            .map(|span| Stance {
                progress: progress(self.time - span.from, span.ramp),
                ..span.stance.clone()
            })
    }

    pub fn motions(&self) -> Vec<Motion> {
        self.line
            .cues
            .iter()
            .filter(|cue| cue.at <= self.time && self.time - cue.at < cue.duration)
            .map(|cue| Motion {
                kind: cue.kind,
                target: cue.target,
                source: cue.source,
                progress: progress(self.time - cue.at, cue.duration),
                from_board: cue.from_board,
                to_board: cue.to_board,
                style: cue.style,
            })
            .collect()
    }

    pub fn state(&self) -> PlayState {
        if !self.caught() {
            PlayState::Progress
        } else if !self.motions_done() {
            PlayState::Afterglow
        } else {
            PlayState::Still
        }
    }

    /// 手の終わりの盤面に切り替わったか。
    pub fn caught(&self) -> bool {
        self.time >= self.line.caught
    }

    /// 手と手の間が終わったか。
    pub fn gap_over(&self) -> bool {
        self.time >= self.line.gap_end
    }

    /// 動きがすべて消えたか。
    pub fn motions_done(&self) -> bool {
        self.time >= self.line.motion_end
    }

    /// 画面が次に起きる時。
    pub fn wake(&self) -> Wake {
        if self.time < self.line.caught.max(self.line.motion_end) {
            Wake::EveryFrame
        } else if self.time < self.line.gap_end {
            Wake::After(lengths::real_time(
                self.line.gap_end - self.time,
                self.policy.speed,
            ))
        } else {
            Wake::Idle
        }
    }

    /// 今描くもの。`board_key` の前半は呼ぶ側の印。
    pub(crate) fn frame(&self, key: u64) -> Frame<'_> {
        Frame {
            board: self.board(),
            board_key: (key, self.board_number()),
            stance: self.stance(),
            motions: self.motions(),
            state: self.state(),
            gap_left: !self.gap_over(),
        }
    }
}

fn progress(passed: u64, length: u64) -> f32 {
    if length == 0 || passed >= length {
        return 1.0;
    }
    (passed as f64 / length as f64) as f32
}

fn board_of(replay: &ReplayMove, number: usize) -> &BoardView {
    match number.checked_sub(1) {
        None => &replay.start,
        Some(index) => replay
            .moments
            .get(index)
            .map_or(&replay.end, |moment| &moment.board),
    }
}

/// マリガンの手は、最初の `TurnStarted` の前を見せない。無ければどの経過も見せない。
fn first_shown(replay: &ReplayMove) -> usize {
    if !matches!(replay.declaration, Some(Declaration::Mulligan { .. })) {
        return 0;
    }
    replay
        .moments
        .iter()
        .position(|moment| matches!(moment.event, MomentEvent::TurnStarted { .. }))
        .unwrap_or(replay.moments.len())
}

/// 左の空きに置いた、場に無いカードの札。
#[derive(Clone, Copy)]
struct Left {
    cue: usize,
    card: CardId,
    /// 次の札と替わるまで残す（倒れた後の【ラストワード】）。
    persist: bool,
    /// 札を下げられる最も早い時刻。
    earliest_end: u64,
}

/// 時間の表を作っている途中の値。
struct Layout<'a> {
    replay: &'a ReplayMove,
    temp: u64,
    policy: Policy,
    time: u64,
    /// 働いた能力の数。
    fired: u32,
    /// 今の盤面の番号。
    board: usize,
    line: Timeline,
    /// 攻撃の構えの、攻撃する側と相手。
    attack: Option<(Anchor, Anchor)>,
    /// 終わりの決まっていない攻撃の構え。
    open_stance: Option<usize>,
    left: Option<Left>,
    /// 手札の仮の位置として使った添字（席ごと）。
    used: [Vec<usize>; 2],
    /// 予告で持ち上げた裏の札。
    lifted: Option<(Seat, usize)>,
    /// 選択した対象のうち、まだ光らせていないもの。
    targets: Vec<Anchor>,
}

fn layout(
    replay: &ReplayMove,
    groups: &[Group],
    first: usize,
    temp: u64,
    hold_turn: bool,
    switches: &[(usize, Policy)],
) -> Timeline {
    let policy_at = |segment: usize| {
        switches
            .iter()
            .rev()
            .find(|&&(from, _)| from <= segment)
            .map_or(switches[0].1, |&(_, policy)| policy)
    };
    let mut layout = Layout {
        replay,
        temp,
        policy: policy_at(0),
        time: 0,
        fired: 0,
        board: 0,
        line: Timeline::default(),
        attack: None,
        open_stance: None,
        left: None,
        used: [Vec::new(), Vec::new()],
        lifted: None,
        targets: replay.chosen.iter().filter_map(target_anchor).collect(),
    };
    if layout.policy.amount == Amount::None {
        return layout.without_motion(hold_turn);
    }
    layout.line.starts.push(0);
    layout.mulligan(first);
    layout.preview();
    for (index, group) in groups.iter().enumerate() {
        layout.policy = policy_at(index + 1);
        layout.line.starts.push(layout.time);
        layout.group(group);
    }
    layout.policy = policy_at(groups.len() + 1);
    layout.line.starts.push(layout.time);
    layout.finish()
}

fn target_anchor(chosen: &Chosen) -> Option<Anchor> {
    match *chosen {
        Chosen::Unit(id) => Some(Anchor::Unit(id)),
        Chosen::Leader(seat) => Some(Anchor::Leader(seat)),
        Chosen::Hand { seat, slot } => Some(Anchor::Hand { seat, slot }),
        Chosen::Mode(_) => None,
    }
}

fn seat_view(board: &BoardView, seat: Seat) -> &SeatView {
    &board.seats[seat.index()]
}

fn unit_seat(board: &BoardView, id: InstanceId) -> Option<Seat> {
    [Seat::First, Seat::Second].into_iter().find(|&seat| {
        seat_view(board, seat)
            .board
            .iter()
            .any(|card| card.instance == id)
    })
}

fn is_crest(board: &BoardView, id: InstanceId) -> bool {
    board
        .seats
        .iter()
        .any(|seat| seat.crests.iter().any(|crest| crest.instance == id))
}

fn crest_of(board: &BoardView, seat: Seat, card: CardId) -> Option<InstanceId> {
    seat_view(board, seat)
        .crests
        .iter()
        .find(|crest| crest.card == card)
        .map(|crest| crest.instance)
}

/// 手札の並び。裏の札は、枚数だけが分かる。
fn hand_ids(board: &BoardView, seat: Seat) -> Vec<Option<CardId>> {
    seat_view(board, seat)
        .hand
        .iter()
        .map(|card| match card {
            HandView::Hidden => None,
            HandView::FaceUp(card) => Some(card.id),
        })
        .collect()
}

/// 仮の位置を決める数の混ぜ方。
fn mix(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Layout<'_> {
    fn scale(&self, ticks: u64) -> u64 {
        lengths::scaled(ticks, self.policy.amount, self.fired)
    }

    fn style(&self) -> MotionStyle {
        match self.policy.amount {
            Amount::Low => MotionStyle::Low,
            Amount::Full | Amount::None => MotionStyle::Full,
        }
    }

    fn face_up(&self, seat: Seat) -> bool {
        self.replay.visibility.hand_face_up[seat.index()]
    }

    fn end_number(&self) -> usize {
        self.replay.moments.len() + 1
    }

    fn cue(&mut self, at: u64, duration: u64, kind: MotionKind, target: Anchor, to_board: usize) {
        self.cue_from(at, duration, kind, target, None, to_board);
    }

    fn cue_from(
        &mut self,
        at: u64,
        duration: u64,
        kind: MotionKind,
        target: Anchor,
        source: Option<Anchor>,
        to_board: usize,
    ) {
        if duration == 0 {
            return;
        }
        let style = self.style();
        self.line.cues.push(Cue {
            at,
            duration,
            kind,
            target,
            source,
            from_board: self.board,
            to_board,
            style,
        });
    }

    /// 盤面を `number` に替える。並びが変わったら、残った札が詰まる動きを出す。
    fn commit(&mut self, at: u64, number: usize) {
        if self.policy.amount == Amount::Full {
            let replay = self.replay;
            let (before, after) = (board_of(replay, self.board), board_of(replay, number));
            let slide = self.scale(lengths::SLIDE);
            for seat in [Seat::First, Seat::Second] {
                let field = |board| {
                    seat_view(board, seat)
                        .board
                        .iter()
                        .map(|card| card.instance)
                        .collect::<Vec<_>>()
                };
                if field(before) != field(after) {
                    self.cue(at, slide, MotionKind::Slide, Anchor::Field(seat), number);
                }
                if hand_ids(before, seat) != hand_ids(after, seat) {
                    self.cue(at, slide, MotionKind::Slide, Anchor::HandRow(seat), number);
                }
            }
        }
        self.line.commits.push((at, number));
        self.board = number;
    }

    /// 演出の量が「なし」の表。ターン開始で止める場合だけ途中の盤面を出す。
    fn without_motion(mut self, hold_turn: bool) -> Timeline {
        let end = self.end_number();
        let turn = self
            .replay
            .moments
            .iter()
            .position(|moment| matches!(moment.event, MomentEvent::TurnStarted { .. }))
            .filter(|_| hold_turn);
        if let Some(index) = turn {
            self.line.commits.push((0, index + 1));
            self.line.commits.push((1, end));
            self.line.turn = Some(0);
            self.line.caught = 1;
        } else {
            self.line.commits.push((0, end));
        }
        self.line.motion_end = self.line.caught;
        self.line.gap_end = self.line.caught;
        if paced(self.replay) {
            self.line.gap_end += lengths::gap(self.policy.gap);
        }
        self.line
    }

    fn mulligan(&mut self, first: usize) {
        if first > 0 {
            self.line.commits.push((0, first));
            self.board = first;
        }
    }

    /// 宣言を見せる予告。人が今入力した手には付けない。
    fn preview(&mut self) {
        if self.replay.origin == MoveOrigin::Input || !self.replay.has_moments {
            return;
        }
        let Some(declaration) = self.replay.declaration else {
            return;
        };
        let mut stance = Stance {
            lifted: None,
            arc: None,
            glow: Vec::new(),
            progress: 0.0,
        };
        let mut destination = false;
        match declaration {
            Declaration::Play { seat, hand } | Declaration::Fuse { seat, hand } => {
                let slot = hand.unwrap_or_else(|| {
                    let len = seat_view(&self.replay.start, seat).hand_len;
                    let slot = self.temp_slot(seat, len);
                    self.lifted = Some((seat, slot));
                    slot
                });
                stance.lifted = Some(Anchor::Hand { seat, slot });
            }
            Declaration::Act { unit, .. } => stance.lifted = Some(Anchor::Unit(unit)),
            Declaration::Attack {
                seat,
                attacker,
                target,
            } => {
                let target = match target {
                    AttackTarget::Leader => Anchor::Leader(seat.other()),
                    AttackTarget::Unit(unit) => Anchor::Unit(unit),
                };
                stance.lifted = Some(Anchor::Unit(attacker));
                stance.arc = Some((Anchor::Unit(attacker), target));
                stance.glow = vec![target];
                destination = true;
            }
            Declaration::Evolve { seat, unit } | Declaration::SuperEvolve { seat, unit } => {
                let orb = if matches!(declaration, Declaration::SuperEvolve { .. }) {
                    Anchor::Sep(seat)
                } else {
                    Anchor::Ep(seat)
                };
                stance.arc = Some((orb, Anchor::Unit(unit)));
                stance.glow = vec![orb, Anchor::Unit(unit)];
                destination = true;
            }
            Declaration::Mulligan { .. }
            | Declaration::EndTurn { .. }
            | Declaration::ArmExtraPp { .. }
            | Declaration::DisarmExtraPp { .. } => return,
        }
        let length = lengths::preview(destination, self.policy);
        if length == 0 {
            return;
        }
        let attack = matches!(declaration, Declaration::Attack { .. });
        if attack {
            self.open_stance = Some(self.line.stances.len());
        }
        self.line.stances.push(StanceSpan {
            from: 0,
            to: if attack { u64::MAX } else { length },
            ramp: length,
            stance,
        });
        self.time = length;
    }

    /// 手札を見せていない席の札の仮の位置。同じ手では、まだ使っていない位置を選ぶ。
    fn temp_slot(&mut self, seat: Seat, len: usize) -> usize {
        if len == 0 {
            return 0;
        }
        let used = &mut self.used[seat.index()];
        let free: Vec<usize> = (0..len).filter(|slot| !used.contains(slot)).collect();
        let number = mix(self.temp ^ ((seat.index() as u64) << 32) ^ used.len() as u64);
        let slot = match free.len() {
            0 => (number % len as u64) as usize,
            count => free[(number % count as u64) as usize],
        };
        used.push(slot);
        slot
    }

    /// 手札から出ていく札の位置。`taken` は同じ出来事で使った位置。
    fn leaving_slot(&mut self, seat: Seat, card: Option<CardId>, taken: &mut Vec<usize>) -> usize {
        let board = board_of(self.replay, self.board);
        let len = seat_view(board, seat).hand_len;
        if self.face_up(seat) {
            let hand = hand_ids(board, seat);
            let found = card.and_then(|card| {
                (0..hand.len()).find(|slot| hand[*slot] == Some(card) && !taken.contains(slot))
            });
            if let Some(slot) = found {
                taken.push(slot);
                return slot;
            }
        }
        if let Some((lifted_seat, slot)) = self.lifted
            && lifted_seat == seat
        {
            self.lifted = None;
            return slot;
        }
        self.temp_slot(seat, len)
    }

    /// 手札に入る札の位置。表なら右端、裏なら画面の左端。
    fn arriving_slot(&self, seat: Seat, to_board: usize) -> usize {
        if self.face_up(seat) {
            seat_view(board_of(self.replay, to_board), seat)
                .hand_len
                .saturating_sub(1)
        } else {
            0
        }
    }

    /// プレイした札の手札の位置。
    fn played_slot(&mut self, seat: Seat, card: CardId) -> usize {
        match self.replay.declaration {
            Some(Declaration::Play {
                seat: declared,
                hand: Some(hand),
            }) if declared == seat => hand,
            _ => self.leaving_slot(seat, Some(card), &mut Vec::new()),
        }
    }

    /// 左の札を下げる。
    fn close_left(&mut self, end: u64) {
        if let Some(left) = self.left.take() {
            let cue = &mut self.line.cues[left.cue];
            cue.duration = end.saturating_sub(cue.at);
        }
    }

    fn open_left(&mut self, card: CardId, at: u64, persist: bool, earliest_end: u64) {
        self.close_left(at);
        let style = self.style();
        self.left = Some(Left {
            cue: self.line.cues.len(),
            card,
            persist,
            earliest_end,
        });
        self.line.cues.push(Cue {
            at,
            duration: u64::MAX,
            kind: MotionKind::Source { card },
            target: Anchor::Left,
            source: None,
            from_board: self.board,
            to_board: self.board,
            style,
        });
    }

    fn after_results(&self) -> u64 {
        let last = self.line.commits.last().map_or(0, |&(at, _)| at);
        last + self.scale(lengths::AFTER_RESULT)
    }

    fn group(&mut self, group: &Group) {
        let Some(&last) = group.members.last() else {
            return;
        };
        let after = last + 1;
        if group.summon {
            self.summon(group.members[0], after);
            return;
        }
        let replay = self.replay;
        let start = self.time;
        let combat = group.stage == Some(StageKind::Combat);
        let sweeps = if group.stage == Some(StageKind::Damage) {
            self.swept_sides(group)
        } else {
            Vec::new()
        };
        if let MomentEvent::AbilityFired { .. } = replay.moments[group.members[0]].event {
            self.fired += 1;
        }
        let lead = if combat {
            self.scale(lengths::HIT)
        } else if sweeps.is_empty() {
            0
        } else {
            self.scale(lengths::SWEEP_LEAD)
        };
        let commit = group
            .members
            .iter()
            .map(|&member| {
                let tempo = self.tempo(&replay.moments[member].event);
                self.scale(lengths::table(tempo).commit)
            })
            .max()
            .unwrap_or(0)
            .max(lead);
        if combat && let Some((attacker, target)) = self.attack.take() {
            let length = self.scale(lengths::table(Tempo::Lunge).total);
            self.cue_from(
                start,
                length,
                MotionKind::Lunge,
                target,
                Some(attacker),
                after,
            );
            let burst = self.scale(lengths::BURST);
            self.cue(start + lead, burst, MotionKind::Burst, target, after);
            self.close_stance(start);
        }
        for seat in sweeps {
            let length = self.scale(lengths::SWEEP);
            self.cue(start, length, MotionKind::Sweep, Anchor::Field(seat), after);
        }
        let mut next = 0;
        let mut taken = Vec::new();
        for &member in &group.members {
            let event = replay.moments[member].event;
            next = next.max(self.member(&event, start, start + commit, after, &mut taken));
        }
        // 攻撃や横の線の演出では、ダメージを見せ始めてから次のまとまりまでの時間を数える。
        next += lead;
        next = next.max(commit);
        next += self.run_tail(group);
        self.commit(start + commit, after);
        self.time = start + next;
    }

    /// 手札に続けてカードを引くか加えるとき、最後の1枚の後に足す時間。
    fn run_tail(&self, group: &Group) -> u64 {
        let replay = self.replay;
        let is_arrival = |event: &MomentEvent| {
            matches!(
                event,
                MomentEvent::Drawn { .. } | MomentEvent::AddedToHand { .. }
            )
        };
        let tail =
            group
                .members
                .iter()
                .rev()
                .find_map(|&member| match replay.moments[member].event {
                    MomentEvent::Drawn { .. } => Some(lengths::DRAW_TAIL),
                    MomentEvent::AddedToHand { .. } => Some(lengths::ADD_TAIL),
                    _ => None,
                });
        let followed = group
            .members
            .last()
            .and_then(|&last| replay.moments.get(last + 1))
            .is_some_and(|moment| is_arrival(&moment.event));
        match tail {
            Some(tail) if !followed => self.scale(tail),
            _ => 0,
        }
    }

    /// 線を走らせる側。同時のダメージが場のフォロワー全部（2体以上）に及ぶ側。
    fn swept_sides(&self, group: &Group) -> Vec<Seat> {
        let damaged: Vec<InstanceId> = group
            .members
            .iter()
            .filter_map(|&member| match self.replay.moments[member].event {
                MomentEvent::UnitDamaged { unit, .. } => Some(unit),
                _ => None,
            })
            .collect();
        let board = board_of(self.replay, self.board);
        [Seat::First, Seat::Second]
            .into_iter()
            .filter(|&seat| {
                let followers: Vec<InstanceId> = seat_view(board, seat)
                    .board
                    .iter()
                    .filter(|card| card.is_follower)
                    .map(|card| card.instance)
                    .collect();
                followers.len() >= 2 && followers.iter().all(|id| damaged.contains(id))
            })
            .collect()
    }

    fn summon(&mut self, played: usize, after: usize) {
        let replay = self.replay;
        let MomentEvent::Played { seat, card } = replay.moments[played].event else {
            return;
        };
        let Some(MomentEvent::Entered { unit, .. }) =
            replay.moments.get(played + 1).map(|moment| moment.event)
        else {
            return;
        };
        let start = self.time;
        let slot = self.played_slot(seat, card);
        let length = self.scale(lengths::table(Tempo::FieldPlay).total);
        self.cue_from(
            start,
            length,
            MotionKind::Summon { card },
            Anchor::Unit(unit),
            Some(Anchor::Hand { seat, slot }),
            after,
        );
        let next = self.scale(lengths::table(Tempo::FieldPlay).next);
        self.commit(start, after);
        self.time = start + next;
    }

    /// 出来事の見せ方の種類。
    fn tempo(&self, event: &MomentEvent) -> Tempo {
        match *event {
            MomentEvent::TurnStarted { .. } => Tempo::TurnBanner,
            MomentEvent::DirectAbilityStarted { .. } => Tempo::DirectAbility {
                targets: !self.targets.is_empty(),
            },
            MomentEvent::AbilityFired { .. } => Tempo::AbilityGlow,
            MomentEvent::Played { .. } => Tempo::Cast {
                input: self.replay.origin == MoveOrigin::Input,
            },
            MomentEvent::UnitDamaged { .. }
            | MomentEvent::LeaderDamaged { .. }
            | MomentEvent::LeaderHealed { .. } => Tempo::Damage,
            MomentEvent::LeaderLifeSet { .. } => Tempo::LifeSet,
            MomentEvent::Destroyed { .. } => Tempo::Destroy,
            MomentEvent::Banished { .. } => Tempo::Banish,
            MomentEvent::ReturnedToHand { .. } => Tempo::ReturnToHand,
            MomentEvent::SentToCemetery { .. } => Tempo::ToCemetery,
            MomentEvent::Entered { .. } => Tempo::Enter,
            MomentEvent::Transformed { .. } => Tempo::Transform,
            MomentEvent::Evolved { .. } => Tempo::Evolve,
            // 期限切れで戻る数は、数だけを替える。
            MomentEvent::StatsChanged {
                change: StatsChange::Expired { .. },
                ..
            } => Tempo::Instant,
            MomentEvent::StatsChanged { .. } => Tempo::Stats,
            MomentEvent::KeywordsChanged {
                change: KeywordChange::Expired { .. },
                ..
            }
            | MomentEvent::LeaderMarksChanged {
                change: LeaderMarkChange::Expired { .. },
                ..
            } => Tempo::Instant,
            MomentEvent::KeywordsChanged { .. } | MomentEvent::LeaderMarksChanged { .. } => {
                Tempo::Keywords
            }
            MomentEvent::TextGranted { .. } => Tempo::TextGranted,
            MomentEvent::LastWordsLost { .. } => Tempo::LastWordsLost,
            MomentEvent::CountdownChanged { unit, .. } => Tempo::Countdown {
                crest: is_crest(board_of(self.replay, self.board), unit),
            },
            MomentEvent::SigilsChanged { .. } => Tempo::Sigils,
            MomentEvent::CrestGained { .. } => Tempo::CrestGain,
            MomentEvent::CrestLost { .. } => Tempo::CrestLose,
            MomentEvent::Drawn { seat, .. } => Tempo::Draw {
                hidden: !self.face_up(seat),
            },
            MomentEvent::AddedToHand { .. } => Tempo::Add,
            MomentEvent::Burned { .. } => Tempo::Burn,
            MomentEvent::Discarded { .. } => Tempo::Discard,
            MomentEvent::BanishedFromHand { .. } => Tempo::BanishHand,
            MomentEvent::DeckOut { .. } => Tempo::DeckOut,
            MomentEvent::TurnEnded { .. }
            | MomentEvent::AbilityEnded { .. }
            | MomentEvent::Attacked { .. }
            | MomentEvent::FaithChanged { .. }
            | MomentEvent::PutInCemetery { .. }
            | MomentEvent::CemeteryChanged { .. }
            | MomentEvent::HandReduced { .. } => Tempo::Instant,
        }
    }

    /// 出来事に対応する動きを追加し、次のまとまりまでの時間を返す。
    /// `start` はまとまりの始まり、`commit` は盤面を替える時刻、`after` はまとまりの後の盤面の番号。
    fn member(
        &mut self,
        event: &MomentEvent,
        start: u64,
        commit: u64,
        after: usize,
        taken: &mut Vec<usize>,
    ) -> u64 {
        let tempo = self.tempo(event);
        let length = lengths::table(tempo);
        let total = self.scale(length.total);
        let next = self.scale(length.next);
        let label = lengths::label(self.policy.amount);
        let shake = self.scale(lengths::SHAKE);
        let board = board_of(self.replay, self.board);
        match *event {
            MomentEvent::TurnStarted { seat } => {
                self.cue(
                    start,
                    total,
                    MotionKind::TurnBanner { seat },
                    Anchor::Screen,
                    after,
                );
                self.line.turn.get_or_insert(commit);
            }
            MomentEvent::DirectAbilityStarted { source, .. } => {
                if let Some(unit) = source.filter(|&id| unit_seat(board, id).is_some()) {
                    self.cue(start, total, MotionKind::Glow, Anchor::Unit(unit), after);
                }
                let aim = self.scale(lengths::AIM);
                for target in std::mem::take(&mut self.targets) {
                    self.cue(start, aim, MotionKind::Aim, target, after);
                }
            }
            MomentEvent::AbilityFired { seat, source, card } => {
                let glow = match source {
                    Some(id) if unit_seat(board, id).is_some() => Some(Anchor::Unit(id)),
                    Some(id) if is_crest(board, id) => Some(Anchor::Crest(id)),
                    Some(_) => None,
                    // クレストの能力は、席とカードで定まる。
                    None => crest_of(board, seat, card).map(Anchor::Crest),
                };
                if let Some(anchor) = glow {
                    self.cue(start, total, MotionKind::Glow, anchor, after);
                } else {
                    let shown = self.scale(lengths::table(Tempo::AbilityCard).total);
                    self.open_left(card, start, source.is_some(), start + shown);
                }
            }
            MomentEvent::AbilityEnded { card, .. } => {
                if let Some(left) = self.left
                    && left.card == card
                    && !left.persist
                {
                    let end = left.earliest_end.max(self.after_results());
                    self.close_left(end);
                }
            }
            MomentEvent::Played { seat, card } => {
                let slot = self.played_slot(seat, card);
                let source = Some(Anchor::Hand { seat, slot });
                if self.policy.amount == Amount::Full {
                    self.cue_from(
                        start,
                        total,
                        MotionKind::Cast { card },
                        Anchor::Screen,
                        source,
                        after,
                    );
                    self.open_left(card, start + total, false, start + total);
                } else {
                    self.open_left(card, start, false, start + total);
                }
            }
            MomentEvent::Attacked { attacker, target } => {
                let target = match target {
                    AttackTarget::Leader => {
                        Anchor::Leader(unit_seat(board, attacker).map_or(Seat::Second, Seat::other))
                    }
                    AttackTarget::Unit(unit) => Anchor::Unit(unit),
                };
                let attacker = Anchor::Unit(attacker);
                self.attack = Some((attacker, target));
                if self.open_stance.is_none() {
                    self.open_stance = Some(self.line.stances.len());
                    self.line.stances.push(StanceSpan {
                        from: start,
                        to: u64::MAX,
                        ramp: 0,
                        stance: Stance {
                            lifted: Some(attacker),
                            arc: Some((attacker, target)),
                            glow: vec![target],
                            progress: 0.0,
                        },
                    });
                }
            }
            MomentEvent::UnitDamaged { unit, amount } => {
                let target = Anchor::Unit(unit);
                self.cue(
                    commit,
                    label,
                    MotionKind::Number { delta: -amount },
                    target,
                    after,
                );
                self.cue(commit, shake, MotionKind::Shake, target, after);
            }
            MomentEvent::LeaderDamaged { seat, amount } => {
                let target = Anchor::Leader(seat);
                self.cue(
                    commit,
                    label,
                    MotionKind::Number { delta: -amount },
                    target,
                    after,
                );
                self.cue(commit, shake, MotionKind::Shake, target, after);
            }
            MomentEvent::LeaderHealed { seat, amount } => {
                let target = Anchor::Leader(seat);
                self.cue(
                    commit,
                    label,
                    MotionKind::Number { delta: amount },
                    target,
                    after,
                );
                let glow = self.scale(lengths::HEAL_GLOW);
                self.cue(commit, glow, MotionKind::Glow, target, after);
            }
            MomentEvent::LeaderLifeSet { seat, .. } => {
                self.cue(
                    start,
                    total,
                    MotionKind::LifeSet,
                    Anchor::Leader(seat),
                    after,
                );
            }
            MomentEvent::LeaderMarksChanged { seat, change } => {
                if tempo != Tempo::Instant {
                    let target = Anchor::Leader(seat);
                    self.cue(start, label, MotionKind::Marks { change }, target, after);
                }
            }
            MomentEvent::Destroyed { unit, .. } => {
                self.cue(start, total, MotionKind::Destroy, Anchor::Unit(unit), after);
            }
            MomentEvent::Banished { unit, .. } => {
                self.cue(start, total, MotionKind::Banish, Anchor::Unit(unit), after);
            }
            MomentEvent::SentToCemetery { unit, .. } => {
                self.cue(
                    start,
                    total,
                    MotionKind::ToCemetery,
                    Anchor::Unit(unit),
                    after,
                );
            }
            MomentEvent::ReturnedToHand { seat, unit, .. } => {
                let slot = if self.face_up(seat) {
                    self.arriving_slot(seat, after)
                } else {
                    let len = seat_view(board_of(self.replay, after), seat).hand_len;
                    self.temp_slot(seat, len)
                };
                self.cue_from(
                    start,
                    total,
                    MotionKind::ReturnToHand,
                    Anchor::Hand { seat, slot },
                    Some(Anchor::Unit(unit)),
                    after,
                );
            }
            MomentEvent::Entered { unit, .. } => {
                self.cue(start, total, MotionKind::Enter, Anchor::Unit(unit), after);
            }
            MomentEvent::Transformed { from, to, .. } => {
                self.cue_from(
                    start,
                    total,
                    MotionKind::Transform,
                    Anchor::Unit(from),
                    Some(Anchor::Unit(to)),
                    after,
                );
            }
            MomentEvent::Evolved { unit, super_evolve } => {
                let kind = MotionKind::Evolve { super_evolve };
                self.cue(start, total, kind, Anchor::Unit(unit), after);
            }
            MomentEvent::StatsChanged { unit, change } => {
                if tempo != Tempo::Instant {
                    let target = Anchor::Unit(unit);
                    self.cue(start, label, MotionKind::Stats { change }, target, after);
                }
            }
            MomentEvent::KeywordsChanged { unit, change } => {
                if tempo != Tempo::Instant {
                    let target = Anchor::Unit(unit);
                    self.cue(start, label, MotionKind::Keywords { change }, target, after);
                }
            }
            MomentEvent::TextGranted { unit, .. } => {
                self.cue(start, total, MotionKind::Glow, Anchor::Unit(unit), after);
            }
            MomentEvent::LastWordsLost { unit } => {
                let target = Anchor::Unit(unit);
                self.cue(start, label, MotionKind::LastWordsLost, target, after);
            }
            MomentEvent::CountdownChanged { unit, .. } => {
                let target = if is_crest(board, unit) {
                    Anchor::Crest(unit)
                } else {
                    Anchor::Unit(unit)
                };
                self.cue(start, total, MotionKind::Countdown, target, after);
            }
            MomentEvent::SigilsChanged { unit } => {
                self.cue(start, total, MotionKind::Sigils, Anchor::Unit(unit), after);
            }
            MomentEvent::CrestGained { seat, card } => {
                let fresh = seat_view(board_of(self.replay, after), seat)
                    .crests
                    .iter()
                    .find(|crest| crest.card == card && !is_crest(board, crest.instance))
                    .map(|crest| crest.instance);
                if let Some(id) = fresh {
                    self.cue(
                        start,
                        total,
                        MotionKind::CrestGain,
                        Anchor::Crest(id),
                        after,
                    );
                }
            }
            MomentEvent::CrestLost { seat, card } => {
                if let Some(id) = crest_of(board, seat, card) {
                    self.cue(
                        start,
                        total,
                        MotionKind::CrestLose,
                        Anchor::Crest(id),
                        after,
                    );
                }
            }
            MomentEvent::Drawn { seat, card } => {
                let slot = self.arriving_slot(seat, after);
                self.cue_from(
                    start,
                    total,
                    MotionKind::Draw { card },
                    Anchor::Hand { seat, slot },
                    Some(Anchor::Deck(seat)),
                    after,
                );
            }
            MomentEvent::AddedToHand { seat, card } => {
                let slot = self.arriving_slot(seat, after);
                let target = Anchor::Hand { seat, slot };
                self.cue(start, total, MotionKind::AddToHand { card }, target, after);
            }
            MomentEvent::Burned {
                seat,
                card,
                from_deck,
            } => {
                let target = if from_deck {
                    Anchor::Deck(seat)
                } else {
                    Anchor::HandRow(seat)
                };
                self.cue(start, total, MotionKind::Burn { card }, target, after);
            }
            MomentEvent::Discarded { seat, card } => {
                let slot = self.leaving_slot(seat, card, taken);
                let target = Anchor::Hand { seat, slot };
                self.cue(start, total, MotionKind::Discard { card }, target, after);
            }
            MomentEvent::BanishedFromHand { seat, count } => {
                for slot in self.banished_slots(seat, count, after, taken) {
                    let target = Anchor::Hand { seat, slot };
                    self.cue(start, total, MotionKind::BanishFromHand, target, after);
                }
            }
            MomentEvent::DeckOut { seat, .. } => {
                self.cue(start, total, MotionKind::Glow, Anchor::Deck(seat), after);
            }
            MomentEvent::TurnEnded { .. }
            | MomentEvent::FaithChanged { .. }
            | MomentEvent::PutInCemetery { .. }
            | MomentEvent::CemeteryChanged { .. }
            | MomentEvent::HandReduced { .. } => {}
        }
        next
    }

    /// 手札から消滅した札の位置。表の手札は、盤面の差から実際の位置を出す。
    fn banished_slots(
        &mut self,
        seat: Seat,
        count: usize,
        after: usize,
        taken: &mut Vec<usize>,
    ) -> Vec<usize> {
        let mut slots = Vec::with_capacity(count);
        if self.face_up(seat) {
            let before = hand_ids(board_of(self.replay, self.board), seat);
            let mut rest = hand_ids(board_of(self.replay, after), seat);
            for (slot, card) in before.iter().enumerate() {
                match rest.iter().position(|left| left == card) {
                    Some(found) => {
                        rest.remove(found);
                    }
                    None if slots.len() < count && !taken.contains(&slot) => slots.push(slot),
                    None => {}
                }
            }
        }
        while slots.len() < count {
            slots.push(self.leaving_slot(seat, None, taken));
        }
        slots
    }

    fn close_stance(&mut self, at: u64) {
        if let Some(index) = self.open_stance.take() {
            self.line.stances[index].to = at;
        }
    }

    fn finish(mut self) -> Timeline {
        let end = self.end_number();
        if board_of(self.replay, self.board) != &self.replay.end {
            self.commit(self.time, end);
        }
        let preview = self.line.stances.first().map_or(0, |span| span.ramp);
        let last = self.line.commits.last().map_or(0, |&(at, _)| at);
        let caught = last.max(preview);
        let over = |board: &BoardView| matches!(board.phase, PhaseView::Over { .. });
        if over(&self.replay.end) && !over(&self.replay.start) {
            // 左の札は薄れさせず、結果と入れ替える。
            self.close_left(self.time);
            let length = lengths::game_over(self.policy.amount);
            self.cue(self.time, length, MotionKind::GameOver, Anchor::Screen, end);
        }
        if let Some(left) = self.left {
            let shown = left.earliest_end.max(self.after_results());
            self.close_left(shown);
        }
        self.close_stance(caught);
        self.line.caught = caught;
        self.line.gap_end = caught;
        if paced(self.replay) {
            self.line.gap_end += lengths::gap(self.policy.gap);
        }
        let motions = self
            .line
            .cues
            .iter()
            .map(|cue| cue.at.saturating_add(cue.duration));
        let stances = self.line.stances.iter().map(|span| span.to);
        self.line.motion_end = motions.chain(stances).fold(caught, u64::max);
        self.line
    }
}
