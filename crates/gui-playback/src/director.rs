//! まとめ役。手の移動、連続再生、時計を止めた理由、CPUの手を入れる時、操作の可否を受け持つ。タブに1つ。
//!
//! 対局（`Match`）は持たず、操作のたびに借りる。再生を始めるときに `Session` の表示位置をその手の終わりまで進める。
//! まとめ役を通さずに履歴の版や表示位置が変わったら、再生を止めてその位置の盤面を表示する。
//! 別の対局に替えるときはまとめ役を作り直す。

use std::time::Duration;

use cardsim_app::{
    AgentJob, AgentOutcome, BoardView, Match, MoveList, MoveOrigin, Seat, Visibility,
};

use crate::lengths::{self, Amount, Policy};
use crate::playback::Playback;
use crate::values::{Frame, PlayState, Wake};

/// 1回目のクリック時の再生状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press(Option<u64>);

/// ダブルクリックの2回目の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoublePress {
    /// 演出を飛ばした。
    Skip,
    /// 追いつく境目をまたいだので捨てる。
    Ignore,
    /// ふつうのクリックとして扱う。
    Normal,
}

/// 盤面の演出のまとめ役。
#[derive(Debug)]
pub struct Director {
    visibility: Visibility,
    policy: Policy,
    seed: u64,
    front: bool,
    /// 利用者が始めた連続再生。
    continuous: bool,
    /// 一度に追加された複数の手を順に再生しているか。
    catching_up: bool,
    user_stopped: bool,
    turn_stopped: bool,
    playback: Option<Playback>,
    /// 再生か静止の盤面が替わるたびに増える。
    key: u64,
    /// 再生していないときの盤面。
    still: BoardView,
    /// 最後に同期した履歴の版と表示位置。
    version: u64,
    current: usize,
}

impl Director {
    /// `m` の今の盤面を静止で出す。`seed` は、手札を見せていない席の札の仮の位置を決める数。
    pub fn new(m: &Match, visibility: Visibility, policy: Policy, seed: u64) -> Self {
        Self {
            visibility,
            policy,
            seed,
            front: true,
            continuous: false,
            catching_up: false,
            user_stopped: false,
            turn_stopped: false,
            playback: None,
            key: 0,
            still: m.cards().board(m.session(), visibility),
            version: m.session().version(),
            current: m.session().current(),
        }
    }

    pub fn policy(&self) -> Policy {
        self.policy
    }

    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    /// 連続再生の途中か。
    pub fn continuous(&self) -> bool {
        self.continuous
    }

    /// 今描くもの。
    pub fn frame(&self) -> Frame<'_> {
        match &self.playback {
            Some(playback) => playback.frame(self.key),
            None => Frame {
                board: &self.still,
                board_key: (self.key, 0),
                stance: None,
                motions: Vec::new(),
                state: PlayState::Still,
                gap_left: false,
            },
        }
    }

    /// 動きが指す番号の盤面。再生していなければ無い。
    pub fn board_at(&self, number: usize) -> Option<&BoardView> {
        self.playback
            .as_ref()
            .map(|playback| playback.board_at(number))
    }

    /// 描いている盤面が最新に追いついているか。
    pub fn caught_up(&self, m: &Match) -> bool {
        m.session().at_latest() && self.playback.as_ref().is_none_or(Playback::caught)
    }

    /// 対局の操作を受けてよいか。メニュー、行動の一覧、盤面、ボタンの全部が、これを通る。
    pub fn operable(&self, m: &Match) -> bool {
        self.caught_up(m) && m.cards().interaction(m.session()).operable()
    }

    /// 画面の状態からCPUの思考を始めてよいかを判定する。再生中でもよい。
    /// `Match` が仕事を渡せるかは [`Director::start_agent`] が見る。
    fn may_think(&self) -> bool {
        self.front
    }

    /// CPUの手を対局に入れてよいか。
    pub fn may_commit(&self, m: &Match) -> bool {
        self.front
            && !self.stopped()
            && m.has_agent_move()
            && m.session().at_latest()
            && self.caught_up(m)
            && self.playback.as_ref().is_none_or(Playback::gap_over)
    }

    /// ‹ と「最初へ」を押せるか。表示位置より前に移動先があれば押せる。
    pub fn can_back(&self, m: &Match) -> bool {
        self.moves(m).previous_stop(m.session().current()).is_some()
    }

    /// 「再生」と › を押せるか。最後の手を見終えていなければ押せる（流している途中も、途中で止まっていても）。
    pub fn can_forward(&self, m: &Match) -> bool {
        self.unfinished() || self.moves(m).next_stop(m.session().current()).is_some()
    }

    /// 画面が次に起きる時。時計を止めている間と後ろにいる間は起こさない。
    ///
    /// どの操作で静止に戻っても、適用できるCPUの手が残っていれば次のフレームで [`Director::advance`] を呼べるようにする。
    pub fn wake(&self, m: &Match) -> Wake {
        if self.may_commit(m) {
            return Wake::EveryFrame;
        }
        if !self.front || self.stopped() {
            return Wake::Idle;
        }
        self.playback.as_ref().map_or(Wake::Idle, Playback::wake)
    }

    /// 経過時間を渡す。何手か終わる長さなら、その分だけ手を進める。
    pub fn advance(&mut self, m: &mut Match, elapsed: Duration) {
        self.sync(m);
        if !self.front || self.stopped() {
            return;
        }
        let mut ticks = lengths::ticks_of(elapsed, self.policy.speed);
        loop {
            if let Some(playback) = &mut self.playback {
                ticks = playback.advance_ticks(ticks);
                if !playback.gap_over() {
                    break;
                }
            }
            // 次の手は `Session` の位置を必ず先へ進めるので、長さ0の手が続いても履歴の終わりで止まる。
            if !(self.follow(m) || self.commit_if_due(m)) {
                break;
            }
        }
    }

    /// 対局の操作 `f` を、受けてよいときだけ通す。受けなければ偽。
    pub fn operate(&mut self, m: &mut Match, f: impl FnOnce(&mut Match) -> bool) -> bool {
        self.sync(m);
        if !self.operable(m) {
            return false;
        }
        let len = m.session().len();
        let done = f(m);
        self.after_change(m, len, MoveOrigin::Input);
        self.advance(m, Duration::ZERO);
        done
    }

    /// 人の席のマリガンを決める。相手のCPUより先に決められるので、手番は問わない。
    pub fn decide_mulligan(&mut self, m: &mut Match, seat: Seat) -> bool {
        self.sync(m);
        if !self.caught_up(m) {
            return false;
        }
        let len = m.session().len();
        let done = m.decide_mulligan(seat);
        self.after_change(m, len, MoveOrigin::Input);
        self.advance(m, Duration::ZERO);
        done
    }

    /// CPUの仕事を始める。
    pub fn start_agent(&mut self, m: &mut Match) -> Option<AgentJob> {
        if !self.may_think() {
            return None;
        }
        m.start_agent()
    }

    /// CPUの仕事の結果を受け取り、入れてよければすぐ入れる。
    pub fn receive_agent(&mut self, m: &mut Match, outcome: AgentOutcome) -> bool {
        self.sync(m);
        if !m.receive_agent(outcome) {
            return false;
        }
        self.advance(m, Duration::ZERO);
        true
    }

    /// ‹：前の手の盤面へ。
    pub fn previous(&mut self, m: &mut Match) {
        self.sync(m);
        if let Some(stop) = self.moves(m).previous_stop(m.session().current()) {
            self.show_still_at(m, stop);
        }
    }

    /// ›：次の手を流す。途中で止まっていれば、その手の残りを流す。次が無ければ、今の手を切り上げる。
    pub fn next(&mut self, m: &mut Match) {
        self.sync(m);
        if !self.can_forward(m) {
            return;
        }
        if self.stopped() && self.unfinished() {
            self.resume_clock();
            return;
        }
        let moves = self.moves(m);
        self.catching_up = false;
        if let Some(index) = next_move(&moves, m.session().current()) {
            self.start(m, &moves, index, MoveOrigin::Other);
        } else if let Some(waiting) = moves
            .waiting()
            .filter(|&waiting| waiting > m.session().current())
        {
            self.show_still_at(m, waiting);
        } else if let Some(playback) = &mut self.playback {
            playback.skip();
        }
        self.advance(m, Duration::ZERO);
    }

    /// 最初の盤面へ。
    pub fn first(&mut self, m: &mut Match) {
        self.sync(m);
        let stop = self.moves(m).first();
        self.show_still_at(m, stop);
    }

    /// 最後の盤面へ。
    pub fn last(&mut self, m: &mut Match) {
        self.sync(m);
        let stop = self.moves(m).latest();
        self.show_still_at(m, stop);
        self.commit_if_due(m);
    }

    /// ログの行の盤面へ。`step` は履歴の盤面の添字で、ログの行の番号ではない。
    pub fn jump(&mut self, m: &mut Match, step: usize) {
        self.sync(m);
        self.show_still_at(m, step);
        self.commit_if_due(m);
    }

    /// ログのターンの見出し：`step` を含む手を、ターン開始の盤面で帯を出したまま止める。
    /// `step` は履歴の盤面の添字で、ログの行の番号ではない。
    pub fn turn_start(&mut self, m: &mut Match, step: usize) {
        self.sync(m);
        let moves = self.moves(m);
        let Some(index) = moves.move_at(step) else {
            self.show_still_at(m, step);
            return;
        };
        let span = moves.moves()[index];
        m.goto(span.end);
        let Some(replay) =
            m.cards()
                .replay_move(m.session(), span, self.visibility, MoveOrigin::Other, true)
        else {
            return;
        };
        self.playback = Some(Playback::at_turn_start(
            replay,
            self.policy,
            self.temp_number(index),
        ));
        self.began(m);
        self.continuous = false;
        self.catching_up = false;
        self.turn_stopped = true;
    }

    /// 「再生」：止まっていれば続きから流し、最後の手まで続ける。
    pub fn play(&mut self, m: &mut Match) {
        self.sync(m);
        if !self.can_forward(m) {
            return;
        }
        self.continuous = true;
        self.resume_clock();
        // 静止からは、間を待たずに次の手を流す。
        let motions_over = self.playback.as_ref().is_none_or(Playback::motions_done);
        if !self.unfinished() && motions_over {
            self.follow(m);
        }
        self.advance(m, Duration::ZERO);
    }

    /// 「停止」：連続再生を終える。進行中か、次の手がある余韻なら時計も止める。
    pub fn pause(&mut self, m: &mut Match) {
        self.sync(m);
        self.continuous = false;
        self.catching_up = false;
        let more = self.moves(m).next_stop(m.session().current()).is_some();
        if let Some(playback) = &self.playback
            && !(playback.caught() && playback.motions_done())
            && (!playback.caught() || more)
        {
            self.user_stopped = true;
        }
    }

    /// 1回目のクリック時の再生状態を記録する。
    pub fn press(&self) -> Press {
        Press(
            self.playback
                .as_ref()
                .filter(|playback| !playback.caught())
                .map(|_| self.key),
        )
    }

    /// ダブルクリックの2回目。両方が同じ手の進行中で、設定がオンなら演出を飛ばす。
    pub fn double_press(&mut self, m: &mut Match, first: Press) -> DoublePress {
        self.sync(m);
        match (first.0, self.press().0) {
            (Some(a), Some(b)) if a == b => {
                if !self.policy.skip {
                    return DoublePress::Normal;
                }
                if let Some(playback) = &mut self.playback {
                    playback.skip();
                }
                self.resume_clock();
                self.advance(m, Duration::ZERO);
                DoublePress::Skip
            }
            (None, None) => DoublePress::Normal,
            _ => DoublePress::Ignore,
        }
    }

    /// タブか画面が前にあるか。後ろにいる間の時間は数えない。
    pub fn set_front(&mut self, m: &mut Match, front: bool) {
        self.sync(m);
        self.front = front;
        self.advance(m, Duration::ZERO);
    }

    /// 設定を替える。
    pub fn set_policy(&mut self, m: &mut Match, policy: Policy) {
        self.sync(m);
        self.policy = policy;
        if let Some(playback) = &mut self.playback {
            playback.set_policy(policy);
            if playback.motions_done() {
                self.resume_clock();
            }
        }
        self.advance(m, Duration::ZERO);
    }

    /// 非公開情報の見せ方を替える。今の手を切り上げ、連続再生も止める。
    pub fn set_visibility(&mut self, m: &mut Match, visibility: Visibility) {
        self.sync(m);
        if visibility == self.visibility {
            return;
        }
        self.visibility = visibility;
        self.stop_all();
        self.show_current(m);
    }

    fn stopped(&self) -> bool {
        self.user_stopped || self.turn_stopped
    }

    /// 再生の途中の手があるか。
    fn unfinished(&self) -> bool {
        self.playback
            .as_ref()
            .is_some_and(|playback| !playback.caught())
    }

    fn resume_clock(&mut self) {
        self.user_stopped = false;
        self.turn_stopped = false;
    }

    fn stop_all(&mut self) {
        self.continuous = false;
        self.catching_up = false;
        self.resume_clock();
    }

    fn moves(&self, m: &Match) -> MoveList {
        MoveList::of(m.session(), self.visibility)
    }

    fn temp_number(&self, index: usize) -> u64 {
        self.seed ^ (index as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03)
    }

    /// 再生の開始時や静止画面への切り替え時に、盤面の識別子と同期位置を更新する。
    fn began(&mut self, m: &Match) {
        self.key += 1;
        self.resume_clock();
        self.version = m.session().version();
        self.current = m.session().current();
    }

    /// 区切り `index` を始めから流す。
    fn start(&mut self, m: &mut Match, moves: &MoveList, index: usize, origin: MoveOrigin) {
        let span = moves.moves()[index];
        m.goto(span.end);
        let with_moments = self.policy.amount != Amount::None;
        let Some(replay) =
            m.cards()
                .replay_move(m.session(), span, self.visibility, origin, with_moments)
        else {
            return;
        };
        self.playback = Some(Playback::new(replay, self.policy, self.temp_number(index)));
        self.began(m);
    }

    /// 表示位置の盤面を静止で出す。
    fn show_current(&mut self, m: &Match) {
        self.playback = None;
        self.still = m.cards().board(m.session(), self.visibility);
        self.began(m);
    }

    /// `step` の盤面へ移って静止する。連続再生も終える。
    fn show_still_at(&mut self, m: &mut Match, step: usize) {
        if !m.goto(step) {
            return;
        }
        self.stop_all();
        self.show_current(m);
    }

    /// 外で対局が替わっていれば、静止に戻す。
    fn sync(&mut self, m: &Match) {
        if m.session().version() != self.version || m.session().current() != self.current {
            self.stop_all();
            self.show_current(m);
        }
    }

    /// 対局を進めた後、追加された手を再生する。`len` は追加前の履歴の長さ。
    fn after_change(&mut self, m: &mut Match, len: usize, origin: MoveOrigin) -> bool {
        if m.session().version() == self.version {
            return false;
        }
        let moves = self.moves(m);
        if let Some(index) = moves.moves().iter().position(|span| span.confirmed >= len) {
            self.start(m, &moves, index, origin);
            self.catching_up = index + 1 < moves.moves().len();
            return true;
        }
        if moves.waiting().is_some() {
            // 選んでいる途中の盤面は、そのまま出す。
            self.show_current(m);
            return false;
        }
        // 見せない手だけが増えた。今の再生か静止の盤面を保つ。
        self.version = m.session().version();
        self.current = m.session().current();
        if self.playback.is_none() {
            let board = m.cards().board(m.session(), self.visibility);
            if board != self.still {
                self.still = board;
                self.key += 1;
            }
        }
        false
    }

    /// 連続再生か追いつく途中なら、次の手を流す。
    fn follow(&mut self, m: &mut Match) -> bool {
        if !(self.continuous || self.catching_up) {
            return false;
        }
        let moves = self.moves(m);
        if let Some(index) = next_move(&moves, m.session().current()) {
            self.start(m, &moves, index, MoveOrigin::Other);
            return true;
        }
        if let Some(waiting) = moves.waiting()
            && waiting > m.session().current()
        {
            self.show_still_at(m, waiting);
        }
        self.continuous = false;
        self.catching_up = false;
        false
    }

    /// CPUの手を適用できれば対局に追加し、追加した手を再生する。
    fn commit_if_due(&mut self, m: &mut Match) -> bool {
        if !self.may_commit(m) {
            return false;
        }
        let len = m.session().len();
        m.commit_agent() && self.after_change(m, len, MoveOrigin::Other)
    }
}

/// `at` より後で終わる最初の区切り。
fn next_move(moves: &MoveList, at: usize) -> Option<usize> {
    moves.moves().iter().position(|span| span.end > at)
}
