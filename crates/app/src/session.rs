//! 対局の進行・履歴・再生位置・記録の作成。
//!
//! `Session` は行動と実行後の盤面を履歴に保存する。
//! `Agent` が候補を記録した場合は探索結果も保存する。
//! 対局の見出し・表示中の履歴の位置・記録の読み書きに関する通知（[Notice]）も管理する。
//! 画面からの対局の操作は [`Match`](crate::Match) を通す。
//!
//! 未確定のエクストラPPの有効化を解除する操作はゲームの行動ではない [rule:extra-pp.disarm]。
//! 履歴には行動を持たない手として保存する。
//! 記録形式には対応する行動が無いため、`Session::to_record` は有効化と解除の対を除く。
//! 間の行動を有効化前から再生して解除後と同じ盤面になる場合だけ記録できる。

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use cardsim_core::state::OPENING_HAND;
use cardsim_core::{
    Action, CardDb, CardId, Class, Game, Moment, Phase, Pick, Seat, SetupError, Values,
};
use cardsim_eumenides::Agent;
use cardsim_kamo::{Hash, Record, SeatClass, row_to_action, write_record};
use cardsim_record::{
    AgentRecord, BodyLine, DeckRecord, PlayerRecord, Recorder, RecorderError, Replay, SeatInput,
    Stop, action_count, actions, move_count, move_values, note, refresh_annotations, replay,
};
use cardsim_store::{
    DeckVersionId, MatchKind, PlayerId, RecordEntry, RecordId, SeatArchetype, UserStore,
};

use crate::board::Visibility;
use crate::cards::Cards;
use crate::interaction::Zone;
use crate::notice::{Notice, RecordProblem};
use crate::opponent::AgentTurn;

/// 対局の開始条件と記録の見出しに使う情報。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameSetup {
    /// この対局を始めた seed。
    /// 記録から開いた盤面は、記録が seed を持たないので `None`。
    /// 今見ている盤面の seed は [`Session::seed`] で求める。
    pub seed: Option<u64>,
    /// `Game::new` に渡すカードの並び。カードIDの昇順。
    pub decks: [Vec<CardId>; 2],
    /// 先攻・後攻の順に並べたプレイヤー情報。
    pub players: [PlayerRecord; 2],
    /// 先攻・後攻の順に並べた、対局に使うデッキの版。結んでいなければ `None`。
    /// [`GameSetup::new`] は空で作る。
    pub deck_versions: [Option<DeckVersionId>; 2],
}

impl GameSetup {
    pub fn new(seed: u64, mut decks: [Vec<CardId>; 2], players: [PlayerRecord; 2]) -> Self {
        // デッキをカードIDの昇順にして `Game::new` に渡す。
        // 記録のデッキの並びと一致させるため。
        for deck in &mut decks {
            deck.sort_unstable();
        }
        Self {
            seed: Some(seed),
            decks,
            players,
            deck_versions: [None; 2],
        }
    }

    /// 席ごとに、対局に使うデッキの版を結ぶ。
    #[must_use]
    pub fn with_deck_versions(mut self, versions: [Option<DeckVersionId>; 2]) -> Self {
        self.deck_versions = versions;
        self
    }
}

/// 履歴の1手。
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// 行動の後の盤面（最初の手では開始時の盤面）。
    pub game: Game,
    /// 開始時の盤面と有効化解除の履歴では `None` [rule:extra-pp.disarm]。
    pub action: Option<Action>,
    /// この盤面から先の乱数を作り直す seed。
    /// 分岐した直後だけ `Some`。
    pub next_seed: Option<u64>,
    /// 行動選択時の探索結果（メモリの上だけ。`.kamo` には書かない）。
    pub thought: Option<ThinkRecord>,
    /// この手の中の経過。開始時の盤面と有効化解除の履歴では空。
    pub moments: Vec<Moment>,
}

/// 行動選択時に比較した候補（メモリの上だけ）。
#[derive(Clone, Debug, PartialEq)]
pub struct ThinkRecord {
    /// `Agent` の種類（`mcts`・`greedy` など）。
    pub agent: String,
    pub candidates: Vec<CandidateRecord>,
    pub summary: Option<String>,
}

impl ThinkRecord {
    /// `(action, visits, value)` の候補をまとめる。
    pub fn from_candidates(
        agent: impl Into<String>,
        candidates: impl IntoIterator<Item = (Action, Option<u32>, Option<f32>)>,
        summary: Option<String>,
    ) -> Self {
        Self {
            agent: agent.into(),
            candidates: candidates
                .into_iter()
                .map(|(action, visits, value)| CandidateRecord {
                    action,
                    visits,
                    value: value.filter(|v| v.is_finite()),
                })
                .collect(),
            summary,
        }
    }
}

/// 行動選択時に比較した候補1つ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CandidateRecord {
    pub action: Action,
    /// 探索の回数（MCTS）。
    pub visits: Option<u32>,
    /// `Agent` の側から見た候補の値（MCTSの平均、greedy の点数）。
    pub value: Option<f32>,
}

/// セッションを記録に書けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordError {
    /// 対局が [`GameSetup`] から始まっていないか、中身の無い札の値を含む。
    NotRecordable,
    /// まだ1手も進んでいない。
    NoSteps,
    /// 封をしていない盤面（記録を持たない）。
    Unsealed,
    /// 行動の無い手（解除）の前に `ArmExtraPp` が無い。
    DisarmWithoutArm { step: usize },
    /// 作った記録を再生しても、その手の盤面にならない。
    StepMismatch { step: usize },
    /// 席のクラスが `?`・`!` なので、再現できる記録に書けない。
    SeatClassUnknown,
}

impl std::fmt::Display for RecordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecordError::NotRecordable => write!(f, "this game cannot be recorded"),
            RecordError::NoSteps => write!(f, "no action has been taken yet"),
            RecordError::Unsealed => write!(f, "the game has no record to write"),
            RecordError::DisarmWithoutArm { step } => {
                write!(f, "the extra-PP disarm at step {step} has no arm before it")
            }
            RecordError::StepMismatch { step } => {
                write!(f, "the record cannot reproduce the board at step {step}")
            }
            RecordError::SeatClassUnknown => {
                write!(
                    f,
                    "a seat's class is not known, so the record cannot name it"
                )
            }
        }
    }
}

impl std::error::Error for RecordError {}

impl From<RecorderError> for RecordError {
    fn from(error: RecorderError) -> Self {
        match error {
            RecorderError::Unsealed | RecorderError::OpeningValue(_) => RecordError::Unsealed,
            RecorderError::UnseenValue(_) => RecordError::NotRecordable,
        }
    }
}

/// 記録の途中から対局を再開するための設定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    /// 読み込み元のラベル。通知に使う。
    pub source: String,
    /// 再開する盤面までに進める指し手の数（選択も数える）。0は開始時の盤面。
    pub step: usize,
    /// 人間が操作する席。`None` なら `step` の盤面で行動する席。
    pub humans: Option<[bool; 2]>,
    /// 人間が操作しない席のCPUの種別。
    pub agent: String,
}

/// 対局の履歴と表示中の位置。
#[derive(Clone, Debug, Default)]
pub struct Session {
    steps: Vec<Step>,
    current: usize,
    /// 履歴の版。手を足す・戻した所から先を消す・乱数を作り直す・記録を開く・記録から再開するたびに増える。
    /// 表示位置を動かすだけでは増えない。
    version: u64,
    setup: Option<GameSetup>,
    /// 対局を始めた時刻（UNIXの秒）。記録の途中から再開した対局は、再開した時刻。
    started_at: i64,
    /// 記録から再開した対局の由来（`from` の行）。画面の中で戻しただけなら `None`。
    origin: Option<OriginRecord>,
    notice: Option<Notice>,
    /// マリガンの枠のトグル（`true` = 交換）。
    mulligan_swaps: [bool; OPENING_HAND],
    /// 開いた記録を見るだけで、手を進めない。
    read_only: bool,
    /// 記録から再開した直後で、まだ新しい乱数の seed を受け取っていない。
    /// 続きを指す前に [`Session::resume`] を通す。
    needs_seed: bool,
}

/// 分岐した記録の由来 [kamo:header]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OriginRecord {
    /// 元の記録のハッシュ。
    record: Hash,
    /// 元の記録と共有する指し手の数（選択も数える）。
    step: usize,
}

impl Session {
    /// `cards` で `setup` を新しい対局として始める。
    ///
    /// `setup` は seed を持つこと（`GameSetup::new` が作ったもの）。
    /// 記録から作った開始条件は seed を持たず、渡すとパニックする（呼び手の誤りで、デッキの誤りのようなエラーではない）。
    pub fn start(cards: &Cards, setup: GameSetup) -> Result<Self, SetupError> {
        // 新しい対局は `GameSetup::new` が seed を持つ。記録から作った開始条件で始めることはない。
        let seed = setup
            .seed
            .expect("a new game is started from a setup with a seed");
        let game = Game::new(cards.db(), setup.decks.clone(), seed)?;
        Ok(Self {
            steps: vec![Step {
                game,
                action: None,
                next_seed: None,
                thought: None,
                moments: Vec::new(),
            }],
            current: 0,
            version: 0,
            setup: Some(setup),
            started_at: now_seconds(),
            origin: None,
            notice: None,
            mulligan_swaps: [false; OPENING_HAND],
            read_only: false,
            needs_seed: false,
        })
    }

    /// 履歴。行動順に並べる。`steps()[0]` は開始時の盤面。
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub fn step(&self, index: usize) -> Option<&Step> {
        self.steps.get(index)
    }

    /// 履歴の `index` 番目の盤面の手数。選択と、エクストラPPの有効化・解除を数えない。
    /// `index` が末尾より後なら、最後の盤面の手数。
    pub fn move_number(&self, index: usize) -> usize {
        self.steps
            .iter()
            .skip(1)
            .take(index)
            .filter(|step| step.action.is_some_and(cardsim_record::counts_as_move))
            .count()
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// 対局の履歴が空か。
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// 履歴の版。手を足す・戻した所から先を消す・選択をやめる・乱数を作り直す・記録を開く・記録から再開するたびに増える。
    /// 表示位置を動かすだけでは増えない。
    /// 考え始めたときの版と比べ、古い手を捨てる。
    pub fn version(&self) -> u64 {
        self.version
    }

    /// 画面の盤面。
    ///
    /// 対局があることが前提。
    /// 空ならパニックする。
    /// 対局の有無は [`Session::is_empty`] で確認できる。
    pub fn game(&self) -> &Game {
        &self.steps[self.current].game
    }

    /// 表示中の履歴の添え字。0は開始時の盤面。
    pub fn current(&self) -> usize {
        self.current
    }

    /// 履歴の末尾を表示しているか。対局を進められるのは末尾だけ。
    pub fn at_latest(&self) -> bool {
        self.current + 1 >= self.steps.len()
    }

    /// 開いた記録を見るだけの対局か。席が `human` でも、終わっていなくても手を進めない。
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// 対局を進められるか。履歴の末尾を表示していて、読むだけの対局でも、新しい乱数を待つ状態でもない。
    pub fn can_advance(&self) -> bool {
        self.at_latest() && !self.read_only && !self.needs_seed
    }

    pub fn is_over(&self) -> bool {
        self.steps
            .get(self.current)
            .is_none_or(|step| step.game.is_over())
    }

    /// 記録の読み込み・保存・再生に関する通知。
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    pub fn set_notice(&mut self, notice: Notice) {
        self.notice = Some(notice);
    }

    /// 対局の開始条件と記録の見出し。
    /// `seed` は対局を始めた seed で、今見ている盤面の seed は [`Session::seed`] で求める。
    pub fn setup(&self) -> Option<&GameSetup> {
        self.setup.as_ref()
    }

    /// 見出しの `seat` の `agent` が `human` か。
    pub fn is_human(&self, seat: Seat) -> bool {
        self.setup
            .as_ref()
            .is_some_and(|setup| setup.players[seat.index()].agent.kind == "human")
    }

    /// 席のクラスを先攻・後攻の順に返す。記録で伏せられているか読めていなければ `None`。
    pub fn seat_classes(&self) -> [Option<Class>; 2] {
        [Seat::First, Seat::Second].map(|seat| {
            match self.setup.as_ref()?.players[seat.index()].class {
                SeatClass::Class(class) => Some(class),
                SeatClass::Hidden | SeatClass::Unread => None,
            }
        })
    }

    /// 人間が操作するかを先攻・後攻の順に返す。
    ///
    /// 操作権限と手札の公開範囲は対局の見出しを基準にする。
    /// 画面の「誰がプレイするか」の設定は次の対局に使う。
    pub fn human_seats(&self) -> [bool; 2] {
        [self.is_human(Seat::First), self.is_human(Seat::Second)]
    }

    /// 人間が操作するプレイヤーの手札を公開する。`show_hidden` なら両方の手札を公開する。
    /// CPU同士の対局では両方の手札を公開する。ただし、読み取り専用で開いた記録は除く。
    pub fn visibility(&self, show_hidden: bool) -> Visibility {
        let humans = self.human_seats();
        let no_human = !self.read_only && humans == [false, false];
        Visibility::for_seats(humans, show_hidden || no_human)
    }

    /// 画面のマリガンのトグル。
    pub fn mulligan_swaps(&self) -> [bool; OPENING_HAND] {
        self.mulligan_swaps
    }

    /// マリガンで最初の手札の `index` 番目を戻すかを指定する。範囲外なら何もしない。
    pub fn set_mulligan_swap(&mut self, index: usize, swap: bool) {
        if let Some(slot) = self.mulligan_swaps.get_mut(index) {
            *slot = swap;
        }
    }

    /// 表示位置を履歴の `index` に移す。範囲外なら `false`。
    pub fn goto(&mut self, index: usize) -> bool {
        if index >= self.steps.len() {
            return false;
        }
        self.current = index;
        true
    }

    pub fn goto_first(&mut self) {
        self.goto(0);
    }

    pub fn goto_previous(&mut self) {
        if self.current > 0 {
            self.goto(self.current - 1);
        }
    }

    pub fn goto_next(&mut self) {
        self.goto(self.current + 1);
    }

    pub fn goto_latest(&mut self) {
        self.goto(self.steps.len().saturating_sub(1));
    }

    /// 表示位置より後の履歴を削除し、表示している盤面から新しい乱数 `seed` で続ける。
    ///
    /// 最新の盤面でも、ここから乱数を作り直して続けられる。
    /// 対局が無いとき、読むだけの対局のときは何もしない。
    /// 続けられたら `true`。
    pub fn resume(&mut self, seed: u64) -> bool {
        if self.read_only || self.steps.is_empty() {
            return false;
        }
        // 記録から開いた直後の乱数の作り直しは、再開の通知（止まった理由と注釈の食い違い）を消さない。
        // `--play --from` は開いた直後にここを通る。
        let after_record =
            self.needs_seed && matches!(self.notice, Some(Notice::RecordResumed { .. }));
        if !self.at_latest() {
            self.steps.truncate(self.current + 1);
            self.mulligan_swaps = [false; OPENING_HAND];
            if let Some(origin) = &mut self.origin {
                // 元の記録と共有する指し手は、戻した所まで。
                origin.step = origin.step.min(self.current);
            }
        }
        // 記録から作った盤面には乱数の種が無いので、続きを指すときに使う種を保存する。
        self.steps[self.current].next_seed = Some(seed);
        self.needs_seed = false;
        self.version += 1;
        if !after_record {
            self.notice = Some(Notice::Reseeded {
                step: self.move_number(self.current),
            });
        }
        true
    }

    /// 表示中の選択を始める直前の盤面を指す履歴の添え字。選択中でなければ `None`。
    pub(crate) fn before_choice(&self) -> Option<usize> {
        self.before_choice_at(self.current)
    }

    /// [`Session::before_choice`] を、履歴の `at` 番目の盤面について返す。
    pub(crate) fn before_choice_at(&self, at: usize) -> Option<usize> {
        let choosing = |step: &Step| matches!(step.game.phase, Phase::Choosing(_));
        if !choosing(self.steps.get(at)?) {
            return None;
        }
        self.steps[..at].iter().rposition(|step| !choosing(step))
    }

    /// 人が選んでいる途中の行動をやめ、始める直前の盤面に戻す。いくつか選んだ後でも全部戻す。
    /// 履歴にも記録にも、やめた行動は残らない。同じ手を指し直せば同じ結果になる。
    /// CPUが選んでいるとき、対局を進められないときは何もせず `false`。
    pub fn cancel_choice(&mut self) -> bool {
        let Some(before) = self.before_choice().filter(|_| self.human_can_advance()) else {
            return false;
        };
        self.take_back(before);
        true
    }

    /// 人が選んでいる途中の【モード】から `index` 番だけを外し、残りは選んだ順のままにする。
    /// 履歴にも記録にも、外した選択は残らない。選んでいないとき、CPUが選んでいるとき、対局を進められないときは何もせず `false`。
    pub fn unpick_mode(&mut self, cards: &Cards, index: usize) -> bool {
        let Some(before) = self.before_choice().filter(|_| self.human_can_advance()) else {
            return false;
        };
        let unpicked = Some(Action::Choose(Pick::Mode(index)));
        let Some(at) = (before + 2..=self.current).find(|&at| self.steps[at].action == unpicked)
        else {
            return false;
        };
        let kept: Vec<Action> = self.steps[at + 1..=self.current]
            .iter()
            .filter_map(|step| step.action)
            .collect();
        self.take_back(at - 1);
        for action in kept {
            // 選択を1つ外しても、残りの【モード】を選ぶ順序と選択数の上限は変わらない。
            let applied = self.push_action(cards, action, None);
            debug_assert!(applied, "a kept mode is still legal");
        }
        true
    }

    /// 人が素材を選んでいる場合に、【融合】の宣言直後の盤面を指す履歴の添え字を返す。
    pub(crate) fn fusion_start(&self) -> Option<usize> {
        let start = self.before_choice().filter(|_| self.human_can_advance())? + 1;
        matches!(self.steps[start].action, Some(Action::Fuse { .. })).then_some(start)
    }

    /// 手札の位置 `slots` で指定した素材で【融合】を確定する。`slots` の順は問わない。
    ///
    /// 合法手として選べるのは手札の順だけで、最後の候補を選ぶとその場で融合が確定する。
    /// 好きな順に選んだり外したりできるように、画面側で選択を保持し、確定時にまとめて受け取る。
    /// 素材が無いか、素材にできない手札が混ざっていれば、何もせず `false`。
    pub fn fuse(&mut self, cards: &Cards, slots: &[usize]) -> bool {
        let (Some(start), Some(prompt)) = (self.fusion_start(), cards.fusion_prompt(self)) else {
            return false;
        };
        let mut slots = slots.to_vec();
        slots.sort_unstable();
        slots.dedup();
        let offered = |&slot: &usize| prompt.offers(Zone::hand(prompt.card.seat, slot));
        if slots.is_empty() || !slots.iter().all(offered) {
            return false;
        }
        if self.current > start {
            self.take_back(start);
        }
        for slot in slots {
            let applied = self.push_action(cards, Action::Choose(Pick::Hand(slot)), None);
            debug_assert!(applied, "a material in the order of the hand is legal");
        }
        let done = Action::Choose(Pick::Done);
        if self.game().is_legal(cards.db(), done) {
            let applied = self.push_action(cards, done, None);
            debug_assert!(applied, "a legal action applies");
        }
        true
    }

    /// 対局を進められて、次に行動を選ぶのが人か。
    fn human_can_advance(&self) -> bool {
        let seat = self.game().deciding_seat();
        self.can_advance() && seat.is_some_and(|seat| self.is_human(seat))
    }

    /// 履歴の `to` 番目より後を捨て、その盤面に戻す。
    fn take_back(&mut self, to: usize) {
        let taken = self.steps.split_off(to + 1);
        // 選んでいる途中から再開した対局では、新しい乱数を途中の盤面が持つ。
        // 記録から作った盤面には乱数の種が無いので、手を戻すときに種を引き継ぐ。
        if let Some(seed) = taken.iter().rev().find_map(|step| step.next_seed) {
            self.steps[to].next_seed = Some(seed);
        }
        if let Some(origin) = &mut self.origin {
            origin.step = origin.step.min(to);
        }
        self.current = to;
        self.version += 1;
    }

    /// 今見ている盤面の乱数の元。分岐した後は分岐の seed、分岐の前は元の seed。
    ///
    /// 記録から開いただけの盤面は seed を持たないので `None`。
    /// 表示する seed はこれを使い、`GameSetup::seed`（対局を始めた seed）とは分ける。
    pub fn seed(&self) -> Option<u64> {
        let branch = self
            .steps
            .get(..=self.current)
            .and_then(|steps| steps.iter().rev().find_map(|step| step.next_seed));
        branch.or_else(|| self.setup.as_ref().and_then(|setup| setup.seed))
    }

    /// 表示している盤面から続けるときの盤面。分岐した直後なら乱数を作り直す。
    fn continuation_game(&self) -> Game {
        let mut game = self.game().clone();
        if let Some(seed) = self.steps[self.current].next_seed {
            game.renew_random(seed);
        }
        game
    }

    /// 履歴の末尾に `action` を適用して実行後の盤面を表示する。
    /// 対局を進められない場合や行動を適用できない場合は `false`。
    pub fn apply(&mut self, cards: &Cards, action: Action) -> bool {
        if !self.can_advance() {
            return false;
        }
        self.push_action(cards, action, None)
    }

    /// `agent` が選んだ行動を適用して実行後の盤面を表示する。
    /// 終局・対局を進められない場合・不正な行動の場合は `None`。
    pub fn step_agent(&mut self, cards: &Cards, agent: &mut dyn Agent) -> Option<Action> {
        if !self.can_advance() || self.is_over() {
            return None;
        }
        // 分岐した直後なら乱数を作り直した盤面を、`agent_turn`・`apply` と同じく見せる。
        let game = self.continuation_game();
        let action = agent.act(cards.db(), &game);
        let thought = think_record(agent);
        self.push_action(cards, action, thought).then_some(action)
    }

    /// CPUが行動を選ぶために最新の盤面を複製する。
    /// セッションが空の場合、人間の手番、終局後、対局を進められない場合は `None`。
    pub(crate) fn agent_turn(&self) -> Option<AgentTurn> {
        if !self.can_advance() || self.is_empty() {
            return None;
        }
        let game = self.continuation_game();
        let seat = game.deciding_seat()?;
        if self.is_human(seat) {
            return None;
        }
        Some(AgentTurn {
            game,
            version: self.version,
        })
    }

    /// 履歴の版が `version` のときにCPUが選んだ行動を順に適用し、すべて成功したときだけ履歴に追加する。
    /// 版が変わった場合、対局を進められない場合、終局後、行動が空か違法な行動を含む場合は、何も追加せずに `false`。
    pub(crate) fn apply_agent_moves(
        &mut self,
        cards: &Cards,
        version: u64,
        moves: Vec<(Action, Option<ThinkRecord>)>,
    ) -> bool {
        if version != self.version || !self.can_advance() || self.is_over() || moves.is_empty() {
            return false;
        }
        let mut game = self.continuation_game();
        let mut steps = Vec::with_capacity(moves.len());
        for (action, thought) in moves {
            let Ok(moments) = game.step_recording(cards.db(), action) else {
                return false;
            };
            steps.push(Step {
                game: game.clone(),
                action: Some(action),
                next_seed: None,
                thought,
                moments,
            });
        }
        for step in steps {
            self.push(step);
        }
        true
    }

    fn push_action(&mut self, cards: &Cards, action: Action, thought: Option<ThinkRecord>) -> bool {
        let mut game = self.continuation_game();
        let Ok(moments) = game.step_recording(cards.db(), action) else {
            return false;
        };
        self.push(Step {
            game,
            action: Some(action),
            next_seed: None,
            thought,
            moments,
        });
        true
    }

    /// 有効化しただけでまだ確定していないエクストラPPのスイッチを戻す [rule:extra-pp.disarm]。
    /// 対局を進められない場合や解除できない場合は `false`。
    pub fn disarm_extra_pp(&mut self) -> bool {
        if !self.can_advance() {
            return false;
        }
        let game = self.game();
        let Phase::Main(seat) = game.phase else {
            return false;
        };
        if !game.player(seat).extra_pp_armed {
            return false;
        }
        let mut game = self.continuation_game();
        game.players[seat.index()].extra_pp_armed = false;
        self.push(Step {
            game,
            action: None,
            next_seed: None,
            thought: None,
            moments: Vec::new(),
        });
        true
    }

    /// 対局の開始条件と開始後の履歴があるか。記録への変換の成否は `to_record` で判定する。
    pub fn can_save(&self) -> bool {
        self.setup.is_some() && self.steps.len() > 1
    }

    /// 記録をこのビルドで再生して履歴を置き換え、読むだけの対局にする。
    /// `source` は通知に含める読み込み元のラベル。
    ///
    /// 記録の環境に合うデータは `Cards::for_record` で選んで渡す。
    /// 合わなければ再生しない。
    pub fn open(&mut self, cards: &Cards, record: &Record, source: &str) -> Result<(), String> {
        check_record_card_ids(cards, record)?;
        check_record_environment(cards, record)?;
        let replayed = replay(cards.db(), record).map_err(|error| error.to_string())?;
        let actions = actions(record);
        let played = replayed.games.len().saturating_sub(1);
        // 経過は再生のときに作り直す（記録の形式は変えない）。
        let mut recorded =
            replay_moments(cards.db(), &replayed.games, body_prefix(record, played))?.into_iter();
        let mut steps = Vec::with_capacity(replayed.games.len());
        steps.push(Step {
            game: replayed.games[0].clone(),
            action: None,
            next_seed: None,
            thought: None,
            moments: recorded.next().unwrap_or_default(),
        });
        for index in 0..played {
            steps.push(Step {
                game: replayed.games[index + 1].clone(),
                action: Some(actions[index]),
                next_seed: None,
                thought: None,
                moments: recorded.next().unwrap_or_default(),
            });
        }
        self.steps = steps;
        self.current = 0;
        self.mulligan_swaps = [false; OPENING_HAND];
        self.read_only = true;
        self.needs_seed = false;
        self.version += 1;
        self.setup = Some(setup_from_record(record));
        self.origin = None;
        self.notice = Some(Notice::RecordOpened {
            problem: record_problem(
                &replayed,
                record,
                action_count(record),
                ProblemKind::Noticed,
            ),
            annotations: annotation_mismatches(cards, record),
            source: source.to_string(),
        });
        Ok(())
    }

    /// 記録のファイルを読み込んで再生する。
    pub fn open_file(&mut self, cards: &Cards, path: &Path) -> Result<(), String> {
        let record = cardsim_files::read_file(path).map_err(|error| error.to_string())?;
        self.open(cards, &record, &path.display().to_string())
    }

    /// 記録の指し手を `resume.step` 個進めた盤面から再開する。
    ///
    /// `resume.humans` で指定した席を人間が操作し、そのほかの席は `resume.agent` に任せる。
    /// `humans` が `None` なら `step` の盤面で行動する席を人間が操作する。
    /// `step` より後の履歴は削除する。
    /// `step` までの再生が記録と一致しない場合はエラーにする。
    ///
    /// 記録の環境に合うデータは `Cards::for_record` で選んで渡す。
    /// 合わなければ再生しない。
    pub fn resume_from(
        &mut self,
        cards: &Cards,
        record: &Record,
        resume: &Resume,
    ) -> Result<(), String> {
        self.resume_recorded(cards, record, resume, None)
    }

    /// `resume.step` の盤面から再開する。
    /// `replayed` が `Some` ならその再生結果を使い、再生をもう一度行わない。
    fn resume_recorded(
        &mut self,
        cards: &Cards,
        record: &Record,
        resume: &Resume,
        replayed: Option<&Replay>,
    ) -> Result<(), String> {
        let step = resume.step;
        let last = actions(record).len();
        if step > last {
            return Err(format!(
                "step {step} is out of range (the record has {last} steps)"
            ));
        }
        check_record_card_ids(cards, record)?;
        if let Some(replayed) = replayed {
            return self.resume_replayed(cards, record, replayed, resume);
        }
        check_record_environment(cards, record)?;
        let replayed = replay(cards.db(), record).map_err(|error| error.to_string())?;
        self.resume_replayed(cards, record, &replayed, resume)
    }

    /// 再生結果 `replayed` で `resume.step` の盤面を作り直し、再開する。
    fn resume_replayed(
        &mut self,
        cards: &Cards,
        record: &Record,
        replayed: &Replay,
        resume: &Resume,
    ) -> Result<(), String> {
        let Resume {
            source,
            step,
            humans,
            agent,
        } = resume;
        let step = *step;
        let problem = record_problem(replayed, record, step, ProblemKind::Noticed);
        // 印と結果は盤面を変えないので、盤面を信用できるかの判定には使わない。
        if let Some(untrusted) = record_problem(replayed, record, step, ProblemKind::Untrusted) {
            return Err(match untrusted {
                RecordProblem::StartDiffers => format!(
                    "the board after action {step} cannot be trusted (the start of the replay differs from the record)"
                ),
                RecordProblem::ValueDiffers { step: stopped, .. }
                | RecordProblem::Illegal { step: stopped, .. } => format!(
                    "the board after action {step} cannot be trusted (the replay stops at move {stopped})"
                ),
                RecordProblem::CardDiffers { step: drifted }
                | RecordProblem::HashDiffers { step: drifted } => format!(
                    "the board after action {step} cannot be trusted (the replay drifts from move {drifted})"
                ),
                RecordProblem::MarkDiffers { .. } | RecordProblem::ResultDiffers => {
                    unreachable!("the trust analysis ignores the mark and the result")
                }
            });
        }
        let actions = actions(record);
        let Some(acting) = replayed.games[step].deciding_seat() else {
            return Err(format!("the game is already over at step {step}"));
        };
        let humans = (*humans).unwrap_or([acting == Seat::First, acting == Seat::Second]);

        let mut steps = Vec::with_capacity(step + 1);
        let mut recorded = replay_moments(
            cards.db(),
            &replayed.games[..=step],
            body_prefix(record, step),
        )?
        .into_iter();
        steps.push(Step {
            game: replayed.games[0].clone(),
            action: None,
            next_seed: None,
            thought: None,
            moments: recorded.next().unwrap_or_default(),
        });
        for (index, action) in actions[..step].iter().copied().enumerate() {
            steps.push(Step {
                game: replayed.games[index + 1].clone(),
                action: Some(action),
                next_seed: None,
                thought: None,
                moments: recorded.next().unwrap_or_default(),
            });
        }

        let mut setup = setup_from_record(record);
        for seat in [Seat::First, Seat::Second] {
            let kind = if humans[seat.index()] {
                "human"
            } else {
                agent.as_str()
            };
            setup.players[seat.index()].agent = AgentRecord::new(kind);
        }
        self.steps = steps;
        self.current = step;
        self.mulligan_swaps = [false; OPENING_HAND];
        self.read_only = false;
        // 記録から作った盤面には乱数の種が無いので、続きを指す前に種が要る。
        self.needs_seed = true;
        self.version += 1;
        self.setup = Some(setup);
        // 記録の途中から始めた対局の時刻は、再開したとき。
        self.started_at = now_seconds();
        self.origin = Some(OriginRecord {
            record: cardsim_kamo::record_hash(record),
            step,
        });
        self.notice = Some(Notice::RecordResumed {
            step: shown_step(record, step),
            problem,
            annotations: annotation_mismatches(cards, record),
            source: source.clone(),
        });
        Ok(())
    }

    /// 記録の指し手を `step` 個進めた盤面から再開する。
    /// `step` が `None` なら、値か合法手の食い違いで止まった記録は止まった指し手の直前の盤面、それ以外は最後の盤面にする。
    /// 止まった盤面から分岐で続けられるようにするため。
    pub fn resume_record(
        &mut self,
        cards: &Cards,
        record: &Record,
        source: &str,
        step: Option<usize>,
        humans: Option<[bool; 2]>,
        agent: &str,
    ) -> Result<(), String> {
        // 止まった手を求める再生も、記録と同じ版のデータで回す。
        check_record_environment(cards, record)?;
        let Some(step) = step else {
            // 止まった手を求める再生の結果を、再開する盤面にも使う。
            let replayed = replay(cards.db(), record).map_err(|error| error.to_string())?;
            let step = replayed
                .stop()
                .map_or_else(|| action_count(record), |(step, _)| step);
            let resume = Resume {
                source: source.to_string(),
                step,
                humans,
                agent: agent.to_string(),
            };
            return self.resume_recorded(cards, record, &resume, Some(&replayed));
        };
        self.resume_from(
            cards,
            record,
            &Resume {
                source: source.to_string(),
                step,
                humans,
                agent: agent.to_string(),
            },
        )
    }

    /// 記録のファイルの指し手を `step` 個進めた盤面から再開する。
    /// `step` が `None` なら、値か合法手の食い違いで止まった記録は止まった指し手の直前の盤面、それ以外は最後の盤面にする。
    /// 止まった盤面から分岐で続けられるようにするため。
    pub fn resume_file(
        &mut self,
        cards: &Cards,
        path: &Path,
        step: Option<usize>,
        humans: Option<[bool; 2]>,
        agent: &str,
    ) -> Result<(), String> {
        let record = cardsim_files::read_file(path).map_err(|error| error.to_string())?;
        self.resume_record(
            cards,
            &record,
            &path.display().to_string(),
            step,
            humans,
            agent,
        )
    }

    /// 履歴全体を記録にする。表示位置より後の行動も含む。
    ///
    /// 有効化と解除の対を除いても同じ盤面を再現できる場合だけ記録する。
    pub fn to_record(&self, cards: &Cards) -> Result<Record, RecordError> {
        let Some(setup) = &self.setup else {
            return Err(RecordError::NotRecordable);
        };
        if self.steps.len() < 2 {
            return Err(RecordError::NoSteps);
        }
        // 有効化は行動だが、解除は行動の無い手なので、対にして記録から除く。
        // 除いても同じ盤面になることは、作った記録の再生で確かめる。
        // 間の手の盤面はエクストラPPの印だけが違うので、その印を外して比べる（`same_board_without_arm`）。
        let mut dropped = vec![false; self.steps.len()];
        let mut folded = vec![false; self.steps.len()];
        for index in 1..self.steps.len() {
            if self.steps[index].action.is_some() {
                continue;
            }
            let Some(arm) = (1..index)
                .rev()
                .find(|&step| self.steps[step].action == Some(Action::ArmExtraPp))
            else {
                return Err(RecordError::DisarmWithoutArm { step: index });
            };
            for step in &self.steps[arm + 1..index] {
                // 間に行動の無い手（もう1つの解除）があれば、対になる有効化が無い。
                if step.action.is_none() {
                    return Err(RecordError::DisarmWithoutArm { step: index });
                }
            }
            dropped[arm] = true;
            dropped[index] = true;
            for folded_step in &mut folded[arm..=index] {
                *folded_step = true;
            }
        }

        let db = cards.db();
        let [first, second] = &setup.players;
        let mut game = self.steps[0].game.clone();
        let mut recorder = Recorder::new(
            &game,
            [
                seat_input(&setup.decks[0], first)?,
                seat_input(&setup.decks[1], second)?,
            ],
            cards.game_format(),
        )?;
        if let Some(origin) = &self.origin {
            // 親の記録と共有する指し手のうち、有効化と解除の対で落とした分を引く。
            // 親の末尾の指し手が有効化だったとき、解除と対にして落とすと共有する指し手も1つ減る。
            let shared = origin.step.min(self.steps.len() - 1);
            let folded = (1..=shared).filter(|&index| dropped[index]).count();
            let step = shared - folded;
            recorder.set_origin(origin.record, u32::try_from(step).unwrap_or(u32::MAX));
        }
        // 記録の盤面は、有効化と解除の対を除いた手を値で流し直して作る。
        // 値は実際の手の記録から読む（印だけが違う盤面でも、乱数は同じ順に使われている）。
        let mut cursor = game.trace().map_or(0, cardsim_core::Trace::len);
        for (index, step) in self.steps.iter().enumerate().skip(1) {
            let trace = step
                .game
                .trace()
                .expect("every step of the history keeps the record");
            let values: Vec<cardsim_core::RandomValue> = trace
                .events()
                .skip(cursor)
                .filter_map(|event| match event {
                    cardsim_core::Event::Random { value, .. } => Some(value.truth.clone()),
                    _ => None,
                })
                .collect();
            cursor = trace.len();
            if dropped[index] {
                continue;
            }
            let Some(action) = step.action else {
                return Err(RecordError::DisarmWithoutArm { step: index });
            };
            let before = note(&game, action);
            let (_, next) = game.step_with(db, action, Values::new(values));
            game = next.map_err(|_| RecordError::StepMismatch { step: index })?;
            recorder.record_with(&before, action, &game)?;
        }
        let mut record = recorder.finish(&game);
        refresh_annotations(&mut record, &|id| {
            db.contains(id).then(|| db.get(id).name.as_str())
        });
        // 作った記録が履歴の盤面を作り直せることを確かめる。
        // 有効化と解除は記録に無いので、比べる盤面は記録に残した指し手の数で数える。
        let replayed = replay(db, &record).map_err(|_| RecordError::StepMismatch { step: 0 })?;
        let mut recorded = 0;
        for (index, step) in self.steps.iter().enumerate() {
            if index > 0 && !dropped[index] {
                recorded += 1;
            }
            let Some(game) = replayed.games.get(recorded) else {
                return Err(RecordError::StepMismatch { step: index });
            };
            let same = if folded[index] {
                same_board_without_arm(game, &step.game)
            } else {
                game.state_hash() == step.game.state_hash()
            };
            if !same {
                return Err(RecordError::StepMismatch { step: index });
            }
        }
        Ok(record)
    }

    /// 対局を利用者のDBに保存し、記録のIDを返す。
    /// 保存したことを通知に設定する。
    ///
    /// 記録の行と、原文に無い欄は同じ取引で書く。`name` が `None` なら名前は空になる。
    /// 途中で落ちたら記録も残らない。
    /// 人間の席がちょうど1つなら、その席のプレイヤーを「自分」に、対戦の種類を `cpu` にする。
    /// 開いた記録を見るだけの対局は、自分の対局ではないので断る。
    pub fn save_record(
        &mut self,
        cards: &Cards,
        store: &mut UserStore,
        name: Option<&str>,
    ) -> Result<RecordId, String> {
        if self.read_only {
            return Err("an opened record is only shown and cannot be saved".to_string());
        }
        let record = self.to_record(cards).map_err(|error| error.to_string())?;
        let source = match &self.origin {
            Some(origin) => source_entry(store, origin.record)?,
            None => None,
        };
        let versions = self.record_deck_versions(source.as_ref());
        let humans = self.human_seats();
        let started_at = self.started_at;
        let mut write = store.write()?;
        let id = write.insert_record(&write_record(&record))?;
        write.set_record_name(id, name.unwrap_or(""))?;
        if let Some(seat) = single_human(humans) {
            write.set_record_player(id, seat, Some(PlayerId::SELF))?;
            write.set_record_match_kind(id, MatchKind::Cpu)?;
        }
        for seat in [Seat::First, Seat::Second] {
            if let Some(version) = versions[seat.index()] {
                write.set_record_deck_version(id, seat, Some(version))?;
            }
        }
        if let Some(source) = &source {
            for seat in [Seat::First, Seat::Second] {
                if let SeatArchetype::User { chosen } = source.seat_archetypes[seat.index()] {
                    write.set_record_archetype(id, seat, SeatArchetype::User { chosen })?;
                }
            }
        }
        write.set_record_played_at(id, Some(started_at))?;
        write.commit()?;
        self.notice = Some(Notice::RecordSaved { id });
        Ok(id)
    }

    /// この対局の席ごとのデッキの版。
    /// 記録の途中から始めた対局は、元の記録（`from` のハッシュ）の席の版を写す。
    fn record_deck_versions(&self, source: Option<&RecordEntry>) -> [Option<DeckVersionId>; 2] {
        let mut versions = self
            .setup
            .as_ref()
            .map_or([None; 2], |setup| setup.deck_versions);
        if let Some(source) = source {
            for seat in [Seat::First, Seat::Second] {
                let index = seat.index();
                versions[index] = source.deck_version_ids[index].or(versions[index]);
            }
        }
        versions
    }

    fn push(&mut self, step: Step) {
        // 人が先に付けた戻す印は、相手のCPUのマリガンでは消さない。
        let agent_mulligan = matches!(step.action, Some(Action::Mulligan { .. }))
            && self.steps.last().is_some_and(
                |last| matches!(last.game.phase, Phase::Mulligan(seat) if !self.is_human(seat)),
            );
        self.steps.push(step);
        self.current = self.steps.len() - 1;
        if !agent_mulligan {
            self.mulligan_swaps = [false; OPENING_HAND];
        }
        self.version += 1;
    }

    /// 後攻が人で、先攻のCPUがマリガンを決めたところか。
    /// 人の手はまだ履歴に無いので、未保存の変更に数えない。
    pub(crate) fn only_agent_mulligan(&self) -> bool {
        matches!(
            self.steps.as_slice(),
            [start, decided]
                if matches!(
                    start.game.phase,
                    Phase::Mulligan(seat) if !self.is_human(seat) && self.is_human(seat.other())
                )
                    && matches!(decided.action, Some(Action::Mulligan { .. }))
        )
    }
}

/// ハッシュが指す元の記録。ごみ箱の外の記録を先に使い、無ければごみ箱の記録を使う。
fn source_entry(store: &UserStore, hash: Hash) -> Result<Option<RecordEntry>, String> {
    let read = store.read()?;
    if let Some(id) = read.live_record_by_hash(hash)? {
        return Ok(read.record(id)?.map(|stored| stored.entry));
    }
    read.record_by_hash(hash)
}

/// 人間の席がちょうど1つなら、その席。
fn single_human(humans: [bool; 2]) -> Option<Seat> {
    match humans {
        [true, false] => Some(Seat::First),
        [false, true] => Some(Seat::Second),
        _ => None,
    }
}

/// 今の時刻（UNIXの秒）。時刻は shell のこの crate が持つ。
pub(crate) fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

/// 再生できた記録の席の山札。再生が席のクラスを確かめている。
fn replayed_deck(record: &Record, seat: Seat) -> Vec<CardId> {
    record
        .deck_list(seat)
        .expect("a replayed record has a concrete seat class")
        .expand()
}

/// 記録から対局の開始条件を作る。記録は seed を持たないので、`seed` は `None` にする。
fn setup_from_record(record: &Record) -> GameSetup {
    GameSetup {
        seed: None,
        decks: [
            replayed_deck(record, Seat::First),
            replayed_deck(record, Seat::Second),
        ],
        players: [
            player_from_record(record, Seat::First),
            player_from_record(record, Seat::Second),
        ],
        deck_versions: [None; 2],
    }
}

/// 記録の席の見出しとデッキの区画からプレイヤーの情報を作る。
fn player_from_record(record: &Record, seat: Seat) -> PlayerRecord {
    let section = &record.decks[seat.index()];
    PlayerRecord::new(
        Some(DeckRecord {
            name: section.deck.name().map(str::to_string),
        }),
        record.seats[seat.index()].value.class,
        AgentRecord::new(record.seats[seat.index()].value.agent.clone()),
    )
}

/// `Recorder` に渡す席の入力。デッキの並びとプレイヤーの情報から作る。
///
/// 再現できる記録の席はいつも具体的なクラスを持つので、`?`・`!` の席は記録に書けない。
fn seat_input(deck: &[CardId], player: &PlayerRecord) -> Result<SeatInput, RecordError> {
    let SeatClass::Class(class) = player.class else {
        return Err(RecordError::SeatClassUnknown);
    };
    Ok(SeatInput {
        deck: deck.to_vec(),
        name: player.deck.as_ref().and_then(|deck| deck.name.clone()),
        class,
        agent: player.agent.kind.clone(),
    })
}

/// `expected` で始まる手の列 `actions` を再生し、開始時の空の経過と各手の経過を返す。
///
/// 経過は記録に無いので、記録を開く・続けるときに同じ手順で作り直す。
/// `replay` が通した手なので、ここで合法でなくなれば記録と再生のずれとしてエラーにする。
/// 盤面をもう一度進めるので、各手の後の `state_hash` が `expected` と等しいことも確かめる。
///
/// `lines` は先頭から、`expected` の最後の盤面までの行。
/// 値の行は、再生と同じくその行と続く `turn` の行の下から読む [kamo:values]。
fn replay_moments(
    db: &CardDb,
    expected: &[Game],
    lines: &[BodyLine],
) -> Result<Vec<Vec<Moment>>, String> {
    let mut game = expected[0].clone();
    let mut all = Vec::with_capacity(expected.len());
    all.push(Vec::new());
    let mut index = 0;
    while index < lines.len() {
        let line = &lines[index];
        let Some(action) = row_to_action(line) else {
            index += 1;
            continue;
        };
        let (values, next_index) = move_values(lines, index);
        let given = Values::new(values.into_iter().map(|(value, _)| value).collect());
        let step = all.len();
        let (answers, result) = game.step_recording_with(db, action, given);
        let (next, moments) = result.map_err(|error| {
            let reason = answers.failure();
            format!("the moment log of step {step}: {error:?} {reason:?}")
        })?;
        game = next;
        if game.state_hash() != expected[step].state_hash() {
            return Err(format!(
                "the moment log of step {step} drifts from the replay"
            ));
        }
        all.push(moments);
        index = next_index;
    }
    assert_eq!(
        all.len(),
        expected.len(),
        "the replayed boards and the lines must pair"
    );
    Ok(all)
}

/// 記録の行を指し手として数えるか。
/// 再生と同じく、[`row_to_action`] が `Action` を返す行だけを指し手にする。
/// 文法が受け付ける行でも、位置が具体的でないなどで `Action` にならない行は指し手にしない（範囲外のマリガンの戻し先など）。
///
/// 記録の中の指し手を数える所（[`body_prefix`]）は、この判定を通す。
fn move_line(line: &BodyLine) -> bool {
    row_to_action(line).is_some()
}

/// 記録の本体の先頭から、指し手 `moves` 手ぶん（その手の行と、続く `turn` の行まで）の行。
fn body_prefix(record: &Record, moves: usize) -> &[BodyLine] {
    if moves == 0 {
        return &[];
    }
    let mut seen = 0;
    for (index, line) in record.body.iter().enumerate() {
        if !move_line(line) {
            continue;
        }
        seen += 1;
        if seen == moves {
            // 次の `turn` の下の値は、この指し手の値の列に含まれる [kamo:values]。
            return &record.body[..move_values(&record.body, index).1];
        }
    }
    &record.body[..]
}

/// `agent` の直前の行動選択の探索結果。
/// 対局中の画面の候補に使う（`.kamo` には書かない）。
/// `RandomAgent` など候補を比較しない `Agent` では `None`。
pub fn think_record(agent: &dyn Agent) -> Option<ThinkRecord> {
    agent.last_thought().map(|thought| {
        ThinkRecord::from_candidates(
            agent.name(),
            thought
                .candidates
                .into_iter()
                .map(|candidate| (candidate.action, candidate.visits, candidate.value)),
            thought.summary,
        )
    })
}

/// 記録のデッキと指し手が、開いた `CardDb` にあるカード定義のIDだけを持つか。
/// 印刷IDなら原書の定義を示して拒む。
fn check_record_card_ids(cards: &Cards, record: &Record) -> Result<(), String> {
    for id in cardsim_record::card_ids(record) {
        if cards.db().contains(CardId::new(id)) {
            continue;
        }
        if let Some(original) = cards.table().card_of(id) {
            return Err(format!(
                "record deck: card {id} is a printing of card {}; use the card definition id",
                original.raw()
            ));
        }
        return Err(format!(
            "record deck: card {id} is not in the card ID table"
        ));
    }
    Ok(())
}

/// 記録の環境が、読み込んだカードデータの環境と同じか。
/// 違えば再生しない（違うデータで計算し直して、盤面のずれとして出さない）。
///
/// 記録に合わせたデータの選択は `Cards::for_record` が行う。
/// ここは、開いたデータと記録が合っていることの最後の確かめ。
fn check_record_environment(cards: &Cards, record: &Record) -> Result<(), String> {
    let data = cards.data_environment();
    let recorded = record.format.value.environment;
    if data != recorded {
        return Err(format!(
            "the record was played in environment {}.{} but the card data is environment {}.{}",
            recorded.card_set.number(),
            recorded.revision,
            data.card_set.number(),
            data.revision
        ));
    }
    Ok(())
}

/// 開いたデータで照らした生成の注釈の食い違いの数。
///
/// 照らすのは、記録の環境に合わせて選んだデータで開いたとき [kamo:annotations]。
/// パッチはカードの名前を変えないので、巻き戻したデータの名前は目録の最新と同じ。
fn annotation_mismatches(cards: &Cards, record: &Record) -> usize {
    let data = cards.data_environment();
    if data != record.format.value.environment {
        return 0;
    }
    let db = cards.db();
    cardsim_kamo::check_annotations(record, &|id| {
        db.contains(id).then(|| db.get(id).name.as_str())
    })
    .len()
}

/// 不一致を探す目的。
#[derive(Clone, Copy)]
enum ProblemKind {
    /// 開いた・再開したときの知らせ。止まった理由、カード、ハッシュ、印、結果の順。
    Noticed,
    /// 指し手を `up_to` 個進めた盤面を信用できない理由。印と結果は盤面を変えないので参照しない。
    Untrusted,
}

/// 再生結果と記録の不一致。指し手を `up_to` 個進めた盤面までのものを返す。
///
/// [`ProblemKind::Noticed`] は、止まった理由、カード、ハッシュ、印、結果の順に探し、最初の不一致を返す。
/// 止まった指し手が `up_to` 個の直後の指し手でも返す（その盤面から先を読めないため）。
/// 全体を見るときは `up_to` に [`action_count`] を渡す。
/// 結果の食い違いは `up_to` が指し手の総数のときだけ返す。
///
/// [`ProblemKind::Untrusted`] は、指し手を `up_to` 個進めた盤面を信用できない理由だけを返す。
/// 止まった指し手が `up_to` 個の直後の指し手なら、その盤面は信用できる。
/// 止まった指し手がさらに後でも、`up_to` 個の中にカードかハッシュの食い違いがあれば返す。
/// 再生は止まった指し手より後を読まないので、食い違いが止まった指し手より後になることは無い。
fn record_problem(
    replayed: &Replay,
    record: &Record,
    up_to: usize,
    kind: ProblemKind,
) -> Option<RecordProblem> {
    if !replayed.initial_hash_matches {
        return Some(RecordProblem::StartDiffers);
    }
    // `up_to` は指し手の数、再生の食い違いの添え字は指し手の番号（0から）。表示する手数は選択と有効化・解除を数えない。
    let total = action_count(record);
    let steps = move_count(record);
    let shown = |index: usize| cardsim_record::move_number(record, index);
    if matches!(kind, ProblemKind::Untrusted) {
        if let Some((index, stop)) = replayed.stop().filter(|(index, _)| *index < up_to) {
            let step = shown(index);
            return Some(match stop {
                Stop::Value => RecordProblem::ValueDiffers { step, steps },
                Stop::Illegal => RecordProblem::Illegal { step, steps },
            });
        }
        let drift = [replayed.first_card_mismatch, replayed.first_hash_mismatch]
            .into_iter()
            .flatten()
            .filter(|&index| index < up_to)
            .min()?;
        return Some(if replayed.first_card_mismatch == Some(drift) {
            RecordProblem::CardDiffers { step: shown(drift) }
        } else {
            RecordProblem::HashDiffers { step: shown(drift) }
        });
    }
    if let Some((index, stop)) = replayed.stop().filter(|(index, _)| *index <= up_to) {
        let step = shown(index);
        return Some(match stop {
            Stop::Value => RecordProblem::ValueDiffers { step, steps },
            Stop::Illegal => RecordProblem::Illegal { step, steps },
        });
    }
    if let Some(index) = replayed.first_card_mismatch.filter(|&index| index < up_to) {
        return Some(RecordProblem::CardDiffers { step: shown(index) });
    }
    if let Some(index) = replayed.first_hash_mismatch.filter(|&index| index < up_to) {
        return Some(RecordProblem::HashDiffers { step: shown(index) });
    }
    if let Some(index) = replayed.first_mark_mismatch.filter(|&index| index < up_to) {
        return Some(RecordProblem::MarkDiffers { step: shown(index) });
    }
    if up_to == total && !replayed.result_matches {
        return Some(RecordProblem::ResultDiffers);
    }
    None
}

/// 指し手を `actions` 個再生した盤面の手数。選択と、エクストラPPの有効化・解除を数えない。
fn shown_step(record: &Record, actions: usize) -> usize {
    match actions {
        0 => 0,
        actions => cardsim_record::move_number(record, actions - 1),
    }
}

/// 有効化の印だけを除いた盤面が同じか。有効化と解除の間の盤面は、その印だけが違う。
fn same_board_without_arm(recorded: &Game, actual: &Game) -> bool {
    let mut recorded = recorded.clone();
    let mut actual = actual.clone();
    for seat in [Seat::First, Seat::Second] {
        recorded.players[seat.index()].extra_pp_armed = false;
        actual.players[seat.index()].extra_pp_armed = false;
    }
    recorded.state_hash() == actual.state_hash()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_core::Class;
    use cardsim_eumenides::RandomAgent;

    /// 自作のカードの `Cards` と、開始したばかりの対局。
    fn started(seed: u64) -> (Cards, Session) {
        let db = cardsim_testcards::db();
        let catalog = cardsim_testcards::catalog_of(&db);
        let table = cardsim_testcards::table_of(&db);
        let cards = Cards::from_parts(db, catalog, table);
        let [sword, dragon] = cardsim_testcards::decks();
        let player = || {
            PlayerRecord::new(
                None,
                SeatClass::Class(Class::Sword),
                AgentRecord::new("random"),
            )
        };
        let setup = GameSetup::new(seed, [sword.ids(), dragon.ids()], [player(), player()]);
        let session = Session::start(&cards, setup).expect("the test decks are valid");
        (cards, session)
    }

    /// エクストラPPを有効化できる盤面まで進めた対局。
    fn armed(cards: &Cards, seed: u64) -> Session {
        let [sword, dragon] = cardsim_testcards::decks();
        let player = || {
            PlayerRecord::new(
                None,
                SeatClass::Class(Class::Sword),
                AgentRecord::new("random"),
            )
        };
        let setup = GameSetup::new(seed, [sword.ids(), dragon.ids()], [player(), player()]);
        let mut session = Session::start(cards, setup).expect("the test decks are valid");
        let mut agent = RandomAgent::new(seed);
        for _ in 0..2_000 {
            if session
                .game()
                .legal_actions(cards.db())
                .contains(&Action::ArmExtraPp)
            {
                return session;
            }
            if session.is_over() || session.step_agent(cards, &mut agent).is_none() {
                break;
            }
        }
        panic!("no board where the extra PP can be armed");
    }

    /// 記録に残す時刻は、保存したときではなく対局を始めたとき。
    #[test]
    fn a_saved_record_keeps_the_time_the_game_started() {
        let root = std::env::temp_dir().join(format!("cardsim-started-at-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (cards, mut session) = started(7);
        assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
        session.started_at = 1_700_000_000;
        let mut store = UserStore::open(&root.join("cardsim.db")).expect("the store opens");
        let id = session
            .save_record(&cards, &mut store, None)
            .expect("the record is saved");
        let stored = store.record(id).expect("the record reads").expect("stored");
        assert_eq!(stored.entry.played_at, Some(1_700_000_000));
        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_seed_follows_the_board_shown() {
        let (cards, mut session) = started(7);
        assert_eq!(session.seed(), Some(7), "the starting board");
        let action = Action::Mulligan { swap: 0 };
        assert!(session.apply(&cards, action), "the first mulligan");
        assert_eq!(session.seed(), Some(7), "a board before the branch");
        assert!(session.resume(99), "the board branches with a new seed");
        assert_eq!(session.seed(), Some(99), "the branch board");
        session.goto(0);
        assert_eq!(
            session.seed(),
            Some(7),
            "a board before the branch has the original seed"
        );
        session.goto(1);
        assert!(session.resume(99), "the branch is set again");
        assert!(session.apply(&cards, action), "the branch continues");
        assert_eq!(
            session.seed(),
            Some(99),
            "a board after the branch has the branch seed"
        );
    }

    #[test]
    fn a_disarm_between_the_arm_and_its_pair_is_refused() {
        let (cards, _) = started(6);
        let mut session = armed(&cards, 6);
        assert!(session.apply(&cards, Action::ArmExtraPp));
        assert!(session.disarm_extra_pp(), "the first disarm");
        let step = session.len();
        let game = session.game().clone();
        session.steps.push(Step {
            game,
            action: None,
            next_seed: None,
            thought: None,
            moments: Vec::new(),
        });
        assert_eq!(
            session.to_record(&cards),
            Err(RecordError::DisarmWithoutArm { step })
        );
    }

    #[test]
    fn a_difference_between_the_arm_and_the_disarm_is_refused() {
        let (cards, _) = started(8);
        // 有効化を消費しない手を挟める盤面を探す。無ければその手は解除の前に置けない。
        let mut found = None;
        for seed in 0..30 {
            let base = armed(&cards, seed);
            let mut arm = base.clone();
            if !arm.apply(&cards, Action::ArmExtraPp) {
                continue;
            }
            for action in arm.game().legal_actions(cards.db()) {
                if matches!(action, Action::EndTurn | Action::ArmExtraPp) {
                    continue;
                }
                let mut trial = arm.clone();
                if trial.apply(&cards, action) && trial.disarm_extra_pp() {
                    found = Some(trial);
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let mut session = found.expect("a move between the arm and the disarm");
        let intermediate = session.len() - 2;
        // 途中の盤面だけを変える。解除後の盤面は元のまま。
        session.steps[intermediate].game.players[0].life -= 1;
        assert_eq!(
            session.to_record(&cards),
            Err(RecordError::StepMismatch { step: intermediate })
        );
    }

    #[test]
    fn moves_with_an_illegal_one_add_nothing() {
        let (cards, mut session) = started(7);
        let version = session.version();
        let mulligan = (Action::Mulligan { swap: 0 }, None);
        let illegal = (Action::Play { hand: 0 }, None);
        assert!(!session.apply_agent_moves(&cards, version, vec![mulligan.clone(), illegal]));
        assert_eq!(session.len(), 1);
        assert_eq!(session.version(), version);
        assert!(session.apply_agent_moves(&cards, version, vec![mulligan.clone(), mulligan]));
        assert_eq!(session.len(), 3);
    }

    #[test]
    fn a_disarm_without_an_arm_is_refused() {
        let (cards, mut session) = started(3);
        // 公開のAPIは有効化の手の後だけ解除を積むので、対の無い解除は履歴を直接作らないと現れない。
        // その状態でも `to_record` が断ることを、ここで確かめる。
        let game = session.game().clone();
        session.steps.push(Step {
            game,
            action: None,
            next_seed: None,
            thought: None,
            moments: Vec::new(),
        });
        assert_eq!(
            session.to_record(&cards),
            Err(RecordError::DisarmWithoutArm { step: 1 })
        );
    }

    #[test]
    fn a_board_that_the_record_cannot_reproduce_is_refused() {
        let (cards, mut session) = started(4);
        let action = Action::Mulligan { swap: 0 };
        assert!(session.apply(&cards, action), "the mulligan is legal");
        // 記録に残る手から作り直せない盤面にする（公開のAPIでは起きないが、履歴を直接直せる）。
        session.steps[1].game.players[0].life -= 1;
        assert_eq!(
            session.to_record(&cards),
            Err(RecordError::StepMismatch { step: 1 })
        );
    }

    /// 経過の再生が記録の再生と食い違えば、その手でエラーにする。
    #[test]
    fn a_moment_replay_that_drifts_from_the_replay_is_refused() {
        let (cards, mut session) = started(7);
        for _ in 0..2 {
            assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
        }
        let record = session.to_record(&cards).expect("the record");
        let replayed = replay(cards.db(), &record).expect("the record replays");
        let played = replayed.games.len() - 1;
        let mut games = replayed.games.clone();
        games[1].players[0].life -= 1;
        let error = replay_moments(cards.db(), &games, body_prefix(&record, played))
            .expect_err("the drifted board is refused");
        assert!(error.contains("drifts from the replay"), "{error}");
    }

    /// 記録を開くと、手の列から経過を作り直す。
    #[test]
    fn opening_a_record_rebuilds_the_moments() {
        let (cards, mut session) = started(11);
        for _ in 0..2 {
            assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
        }
        assert!(session.apply(&cards, Action::EndTurn), "the turn ends");
        let record = session.to_record(&cards).expect("the record");
        let events_of =
            |steps: &[Step]| -> Vec<Vec<(cardsim_core::ViewEvent, cardsim_core::SeatSet, u64)>> {
                steps
                    .iter()
                    .map(|step| {
                        step.moments
                            .iter()
                            .map(|moment| (moment.event, moment.known_to, moment.game.state_hash()))
                            .collect()
                    })
                    .collect()
            };
        let expected = events_of(&session.steps);
        assert!(
            expected.iter().any(|moments| !moments.is_empty()),
            "the moves have moments"
        );
        let mut opened = Session::default();
        opened
            .open(&cards, &record, "the test record")
            .expect("the record opens");
        assert_eq!(
            events_of(&opened.steps),
            expected,
            "the moments are rebuilt from the moves"
        );
    }
}
