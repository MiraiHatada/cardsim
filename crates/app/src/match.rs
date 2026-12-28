//! 対局を受け持つ型。
//!
//! [`Match`] は対局の状態を [`Session`] に持ち、対局を始めるAPI・変えるAPIとCPUの手番の進行を受け持つ。
//! 画面は [`Match`] を通してのみ対局を変える。画面が自分で持つのは、見え方の状態と、別のスレッドで回す・待つという動かし方だけ。

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cardsim_core::{Action, Class, Game, Phase, Seat};
use cardsim_kamo::{Record, SeatClass};
use cardsim_store::{LocalTime, RecordId, StoredDeck, UserStore};

use crate::board::Visibility;
use crate::cards::Cards;
use crate::mulligan::MulliganView;
use crate::notice::Notice;
use crate::opponent::{AgentKind, AgentTurn, Opponent};
use crate::session::{Session, Step, ThinkRecord};

/// 対局の `seed` に混ぜて、CPUの乱数の `seed` を作る値。
/// 同じ `seed` の対局では、CPUの選ぶ手は変わらない。
const AGENT_SEED_SALT: u64 = 0x5EED_A6E7;

/// 席のデッキの呼び名の材料。タブのツールチップに出すデッキの組み合わせに使う。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckTitle {
    /// 利用者が付けたデッキ名。
    pub name: Option<String>,
    /// 席のリーダーのクラス。読めなかった席では分からない。
    pub class: Option<Class>,
}

/// 記録の名前を変えた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenameOutcome {
    /// DBに書いた。ほかのタブにも知らせてよい。
    Written,
    /// 今の内容は記録に入っていない（まだ保存していない・保存した後に変化した）ので、次の保存で書く。
    Deferred,
    /// 書けなかった。失敗は通知に入れた。
    Failed,
}

impl RenameOutcome {
    /// 対局の名前を、[`Match::rename`] に渡した名前に変えてよいか。書けなかったときだけ偽。
    pub fn accepted(self) -> bool {
        !matches!(self, Self::Failed)
    }
}

/// 対局。
///
/// 対局の途中で違うカードデータを渡せないように、カードデータを自分で持ち、対局の間は替えない。
pub struct Match {
    session: Session,
    cards: Arc<Cards>,
    /// この対局のCPUの種類。
    agent: AgentKind,
    /// 相手のCPU。手を選んでいる間は [`AgentJob`] が持つので `None`。
    opponent: Option<Opponent>,
    thinking: bool,
    /// 受け取って、まだ対局に入れていないCPUの手。持っている間は次の仕事を始めない。
    held: Option<HeldMoves>,
    /// CPUより先にマリガンを決めた人の席。CPUが決めた直後にその人の手を指す。
    queued_mulligan: Option<Seat>,
    /// この `Match` の印。別の `Match` が始めた仕事の結果を見分ける。
    token: Arc<()>,
    /// 保存したときの履歴の版。これと今の版が違えば、保存していない変化がある。
    saved_version: u64,
    /// この対局が入っているDBの記録。開いた記録ならその記録、保存した対局なら最後に保存した記録。
    record: Option<RecordId>,
    /// DBにあるこの対局の記録の日時（ローカル時刻）。
    record_time: Option<LocalTime>,
}

impl Match {
    /// `cards` で新しい対局を始める。
    /// デッキを検査し、対局の設定を作って [`Session::start`] に渡す。
    ///
    /// デッキを2つ揃えるのは呼ぶ側の仕事で、ここでは [`Notice::NoDecks`] を返さない。
    pub fn start(
        cards: Arc<Cards>,
        decks: [&StoredDeck; 2],
        humans: [bool; 2],
        agent: AgentKind,
        seed: u64,
    ) -> Result<Self, Notice> {
        let names = [decks[0].name(), decks[1].name()];
        let files = [(&decks[0].file, names[0]), (&decks[1].file, names[1])];
        let rejections = cards.deck_rejections(files);
        if !rejections.is_empty() {
            return Err(Notice::DeckRejected {
                problems: rejections,
            });
        }
        let agents = humans.map(|human| if human { "human" } else { agent.name() });
        let setup = cards
            .deck_setup(seed, files, agents)
            .map(|setup| {
                setup.with_deck_versions([Some(decks[0].version_id), Some(decks[1].version_id)])
            })
            .and_then(|setup| Session::start(&cards, setup).map_err(|error| format!("{error:?}")));
        let session = setup.map_err(|error| Notice::SetupFailed { error })?;
        Ok(Self::from_session(cards, session, agent, seed))
    }

    /// 記録の途中から対局を続ける。
    /// `step` が `None` なら、値か合法手の食い違いで止まった記録は止まった指し手の直前の盤面、それ以外は最後の盤面から再開する。
    /// 再開した盤面は続きを指す前に新しい乱数が要るので、渡された `seed` で [`Session::resume`] まで済ませる。
    pub fn resume_record(
        cards: Arc<Cards>,
        record: &Record,
        source: &str,
        step: Option<usize>,
        humans: Option<[bool; 2]>,
        agent: AgentKind,
        seed: u64,
    ) -> Result<Self, String> {
        let mut session = Session::default();
        session.resume_record(&cards, record, source, step, humans, agent.name())?;
        let reseeded = session.resume(seed);
        debug_assert!(reseeded, "a resumed record can continue with a new seed");
        Ok(Self::from_session(cards, session, agent, seed))
    }

    /// 記録を見るだけで開く。手を進めない対局になる。
    /// `step` が履歴の範囲の外なら、先頭の盤面のまま。
    pub fn open(
        cards: Arc<Cards>,
        record: &Record,
        source: &str,
        step: usize,
        agent: AgentKind,
        seed: u64,
    ) -> Result<Self, String> {
        let mut session = Session::default();
        session.open(&cards, record, source)?;
        session.goto(step);
        Ok(Self::from_session(cards, session, agent, seed))
    }

    /// 作った `session` の対局を受け持つ。上の3つの土台で、テストも使う。
    pub fn from_session(cards: Arc<Cards>, session: Session, agent: AgentKind, seed: u64) -> Self {
        let saved_version = session.version();
        Self {
            session,
            cards,
            agent,
            opponent: Some(Opponent::new(agent, seed ^ AGENT_SEED_SALT)),
            thinking: false,
            held: None,
            queued_mulligan: None,
            token: Arc::new(()),
            saved_version,
            record: None,
            record_time: None,
        }
    }

    /// DBの `id` の記録を開いた対局にする。
    #[must_use]
    pub fn with_record(mut self, id: RecordId) -> Self {
        self.record = Some(id);
        self.record_time = None;
        self
    }

    /// DBの記録の日時（ローカル時刻）を設定する。日時を取得できなければ `None` を渡す。
    #[must_use]
    pub fn with_record_time(mut self, time: Option<LocalTime>) -> Self {
        self.record_time = time;
        self
    }

    /// 対局の履歴と表示位置。
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// この対局のCPUの種類。ステータスバーに出すのは次の対局の設定ではなくこれ。
    pub fn agent(&self) -> AgentKind {
        self.agent
    }

    /// CPUが手を選んでいる途中か。
    pub fn thinking(&self) -> bool {
        self.thinking
    }

    /// この対局に使うカードデータ。
    pub fn cards(&self) -> &Cards {
        &self.cards
    }

    /// この対局に使うカードデータの `Arc` の複製。画面が対局を可変で借りている間もカードデータを読めるようにする。
    pub fn cards_arc(&self) -> Arc<Cards> {
        self.cards.clone()
    }

    /// 席ごとのデッキの呼び名の材料（先攻・後攻の順）。
    ///
    /// 対局の設定を持たない対局では `None`。
    pub fn deck_titles(&self) -> Option<[DeckTitle; 2]> {
        let setup = self.session.setup()?;
        Some([0, 1].map(|index| {
            let player = &setup.players[index];
            DeckTitle {
                name: player.deck.as_ref().and_then(|deck| deck.name.clone()),
                class: match player.class {
                    SeatClass::Class(class) => Some(class),
                    SeatClass::Hidden | SeatClass::Unread => None,
                },
            }
        }))
    }

    /// 履歴の末尾に `action` を適用する。適用できなければ `false`。
    pub fn apply(&mut self, action: Action) -> bool {
        self.session.apply(&self.cards, action)
    }

    /// 表示位置を履歴の `index` に移す。範囲外なら `false`。
    pub fn goto(&mut self, index: usize) -> bool {
        self.session.goto(index)
    }

    /// 次の手が先攻のマリガンか。先攻のCPUが考えている間も後攻の人は戻すカードを選べる。
    pub fn awaits_first_mulligan(&self) -> bool {
        self.session.game().phase == Phase::Mulligan(Seat::First)
    }

    /// 表示している盤面のマリガンの場面。[`Cards::mulligan`] に、先に決めた内容を加える。
    pub fn mulligan(&self, visibility: Visibility) -> Option<MulliganView> {
        let mut view = self
            .cards
            .mulligan(&self.session, self.session.current(), visibility)?;
        if let Some(seat) = self.queued_mulligan
            && let Some(choice) = view.seats[seat.index()].choice.as_mut()
        {
            choice.queued = true;
        }
        Some(view)
    }

    /// マリガンで最初の手札の `index` 番目を戻すかを指定する。決定済みなら何もしない。
    pub fn set_mulligan_swap(&mut self, index: usize, swap: bool) {
        if self.queued_mulligan.is_none() {
            self.session.set_mulligan_swap(index, swap);
        }
    }

    /// 人が操作する席 `seat` のマリガンを、戻す印に従って確定する。
    /// 相手のCPUがまだ決めていなければ覚えておき、CPUが決めた直後に指す。
    /// 決められる場面でなければ `false`。
    pub fn decide_mulligan(&mut self, seat: Seat) -> bool {
        if self.queued_mulligan.is_some()
            || !self.session.can_advance()
            || !self.session.human_seats()[seat.index()]
        {
            return false;
        }
        match self.session.game().phase {
            Phase::Mulligan(acting) if acting == seat => {
                let action = self.mulligan_action();
                self.apply(action)
            }
            Phase::Mulligan(Seat::First) if !self.session.human_seats()[Seat::First.index()] => {
                self.queued_mulligan = Some(seat);
                true
            }
            _ => false,
        }
    }

    /// 戻す印から作るマリガン。
    fn mulligan_action(&self) -> Action {
        self.cards.interaction(&self.session).mulligan_action()
    }

    /// 有効化しただけでまだ確定していないエクストラPPのスイッチを戻す [rule:extra-pp.disarm]。
    pub fn disarm_extra_pp(&mut self) -> bool {
        self.session.disarm_extra_pp()
    }

    /// 人が選んでいる途中の行動をやめ、始める直前の盤面に戻す。詳細は [`Session::cancel_choice`]。
    ///
    /// 始める直前の内容を保存してあれば、戻した後も未保存の変更に数えない。
    pub fn cancel_choice(&mut self) -> bool {
        let saved_before = self.saved_before_choice();
        let cancelled = self.session.cancel_choice();
        if cancelled && saved_before {
            self.saved_version = self.session.version();
        }
        cancelled
    }

    /// 選んでいる途中の【モード】から `index` 番だけを外す。詳細は [`Session::unpick_mode`]。
    pub fn unpick_mode(&mut self, index: usize) -> bool {
        let saved_before = self.saved_before_choice();
        let unpicked = self.session.unpick_mode(&self.cards, index);
        if unpicked && saved_before {
            // この後に選択をやめても、保存した内容に戻ったと分かるようにする。
            self.saved_version = self.session.version() - self.choice_steps().len() as u64;
        }
        unpicked
    }

    /// 選んでいる途中の【融合】を決める。詳細は [`Session::fuse`]。
    pub fn fuse(&mut self, slots: &[usize]) -> bool {
        self.session.fuse(&self.cards, slots)
    }

    /// 選び始めてからの履歴。選んでいる途中でなければ空。
    fn choice_steps(&self) -> &[Step] {
        let steps = self.session.steps();
        self.session
            .before_choice()
            .map_or(&[], |before| &steps[before + 1..])
    }

    /// 選び始める直前の内容を保存してあるか。
    fn saved_before_choice(&self) -> bool {
        let taken = self.choice_steps();
        // 行動1つで版は1つ増える。途中で乱数を作り直していれば、保存した内容とは続きが違う。
        !taken.is_empty()
            && taken.iter().all(|step| step.next_seed.is_none())
            && self.saved_version + taken.len() as u64 == self.session.version()
    }

    /// 表示している盤面から、新しい乱数 `seed` で続ける。
    pub fn resume(&mut self, seed: u64) -> bool {
        let resumed = self.session.resume(seed);
        if resumed {
            self.queued_mulligan = None;
        }
        resumed
    }

    /// この対局が入っているDBの記録。開いた記録ならその記録、保存した対局なら最後に保存した記録。
    /// ファイルから開いた記録と、まだ保存していない対局では `None`。
    pub fn record(&self) -> Option<RecordId> {
        self.record
    }

    /// DBにあるこの対局の記録の日時（ローカル時刻）。
    /// 記録が無いか日時を取得できなければ `None`。
    pub fn record_time(&self) -> Option<LocalTime> {
        self.record_time
    }

    /// 対局を利用者のDBに保存し、保存した記録のIDを返す。`name` が `None` なら名前は空になる。
    /// 失敗したら [`Notice::RecordSaveFailed`] を通知に入れ、`None` を返す。
    /// 読むだけの対局は何もしない。
    /// 保存できたら、保存した版を今の版にし、記録のIDを覚える。
    pub fn save(&mut self, db: &Path, name: Option<&str>) -> Option<RecordId> {
        if self.session.is_read_only() {
            return None;
        }
        let saved = UserStore::open(db).and_then(|mut store| {
            let id = self.session.save_record(&self.cards, &mut store, name)?;
            // 保存は完了しているので日時の取得に失敗してもエラーにしない。
            Ok((id, stored_record_time(&store, id)))
        });
        match saved {
            Ok((id, time)) => {
                self.saved_version = self.session.version();
                self.record = Some(id);
                self.record_time = time;
                Some(id)
            }
            Err(error) => {
                self.session.set_notice(Notice::RecordSaveFailed { error });
                None
            }
        }
    }

    /// 今の内容がDBの記録に入っていれば、その記録の名前を変える。
    ///
    /// まだ保存していない対局と、保存した後に変化した対局は、名前を次の保存で書くので何もしない。
    /// 前に保存した記録は別の内容なので、その名前は変えない。
    /// 書けなかったら [`Notice::RecordSaveFailed`] を通知に入れ、[`RenameOutcome::Failed`] を返す。
    pub fn rename(&mut self, db: &Path, name: Option<&str>) -> RenameOutcome {
        let Some(id) = self.rename_target() else {
            return RenameOutcome::Deferred;
        };
        let result = UserStore::open(db).and_then(|mut store| {
            let mut write = store.write()?;
            write.set_record_name(id, name.unwrap_or(""))?;
            write.commit()
        });
        match result {
            Ok(()) => RenameOutcome::Written,
            Err(error) => {
                self.session.set_notice(Notice::RecordSaveFailed { error });
                RenameOutcome::Failed
            }
        }
    }

    /// 名前をDBに書ける記録。今の内容がその記録に入っていて、変化が無ければ、その記録のID。
    fn rename_target(&self) -> Option<RecordId> {
        self.record.filter(|_| !self.changed_since_save())
    }

    /// 名前が変わった記録が、この対局に入っているか。
    ///
    /// [`Match::rename`] が名前を書く記録と同じ判定を使う。
    pub fn accepts_record_name(&self, id: RecordId) -> bool {
        self.rename_target() == Some(id)
    }

    /// 保存していない変化があるか。
    ///
    /// 表示位置を動かしただけでは版が変わらないので、`false` のまま。
    /// 見るだけの対局は保存しないので、いつも `false`。
    pub fn has_unsaved_changes(&self) -> bool {
        self.changed_since_save()
    }

    /// 保存してから履歴が変わったか。
    fn changed_since_save(&self) -> bool {
        !self.session.is_read_only() && self.saved_version != self.session.version()
    }

    /// CPUの番なら、別のスレッドへ渡せる仕事を返し、この `Match` は考え中になる。
    /// CPUが考え中か、受け取った手をまだ対局に入れていなければ `None`。
    /// 人間の手番、終局後、読み取り専用の対局、過去の盤面を表示中の場合も `None`。
    pub fn start_agent(&mut self) -> Option<AgentJob> {
        self.drop_stale_agent_move();
        if self.thinking || self.held.is_some() {
            return None;
        }
        let turn = self.session.agent_turn()?;
        let opponent = self.opponent.take()?;
        self.thinking = true;
        Some(AgentJob {
            token: self.token.clone(),
            cards: self.cards.clone(),
            turn,
            opponent,
        })
    }

    /// `result` は、この `Match` が始めた仕事の結果か。
    pub fn owns(&self, result: &AgentOutcome) -> bool {
        Arc::ptr_eq(&self.token, &result.token)
    }

    /// `result` からCPUを戻して「考え中」を解除する。選んだ手は対局に入れずに保持する。
    /// 手を保持したら `true`。考え始めたときから履歴の版が変わっていれば、手を捨てて `false`。
    /// 別の `Match` が始めた仕事の結果は、何も変えずに捨てる。
    pub fn receive_agent(&mut self, result: AgentOutcome) -> bool {
        if !self.owns(&result) {
            return false;
        }
        self.thinking = false;
        self.opponent = Some(result.opponent);
        if result.version != self.session.version() {
            return false;
        }
        self.held = Some(HeldMoves {
            version: result.version,
            moves: result.moves,
        });
        true
    }

    /// 対局に入れられる版のCPUの手を保持しているか。
    pub fn has_agent_move(&self) -> bool {
        self.held
            .as_ref()
            .is_some_and(|held| held.version == self.session.version())
    }

    /// 持っているCPUの手を、全部まとめて対局に入れる。入れたら `true`。
    ///
    /// 最新の手を見ていなければ、捨てずに持ち続ける。
    /// 履歴の版が変わっていた場合と、適用できない手がある場合は、何も入れずに捨てる。
    pub fn commit_agent(&mut self) -> bool {
        self.drop_stale_agent_move();
        if !self.session.at_latest() {
            return false;
        }
        let Some(held) = self.held.take() else {
            return false;
        };
        let unchanged = !self.changed_since_save();
        let applied = self
            .session
            .apply_agent_moves(&self.cards, held.version, held.moves);
        // 後攻が人なら、先攻のCPUがマリガンを決めただけでは未保存の変更に数えない。
        // タブに未保存の印が付くと、相手の手札を伏せていても決定が分かってしまう。
        if applied && unchanged && self.session.only_agent_mulligan() {
            self.saved_version = self.session.version();
        }
        if applied
            && let Some(seat) = self.queued_mulligan
            && self.session.game().phase == Phase::Mulligan(seat)
        {
            self.queued_mulligan = None;
            let action = self.mulligan_action();
            self.apply(action);
        }
        applied
    }

    /// 履歴の版が変わった後のCPUの手は、もう入れられないので捨てる。
    fn drop_stale_agent_move(&mut self) {
        if self
            .held
            .as_ref()
            .is_some_and(|held| held.version != self.session.version())
        {
            self.held = None;
        }
    }
}

/// 受け取って、まだ対局に入れていないCPUの手。宣言から確定の選択まで。
struct HeldMoves {
    /// 考え始めたときの履歴の版。
    version: u64,
    moves: Vec<(Action, Option<ThinkRecord>)>,
}

/// DBの記録 `id` の対戦日時（無ければ取り込んだ日時）をローカル時刻で返す。
/// 日時を取得できなければ `None`。
fn stored_record_time(store: &UserStore, id: RecordId) -> Option<LocalTime> {
    let read = store.read().ok()?;
    let stored = read.record(id).ok()??;
    let seconds = stored.entry.played_at.unwrap_or(stored.entry.added_at);
    read.local_time(seconds).ok()
}

/// CPUに手を選ばせる仕事。別のスレッドへ渡せる。
///
/// 選ぶのに要るものだけを持ち、[`Match`] に触れない。
pub struct AgentJob {
    token: Arc<()>,
    cards: Arc<Cards>,
    turn: AgentTurn,
    opponent: Opponent,
}

impl AgentJob {
    /// CPUが考え始める前に複製した盤面。乱数の状態を確かめるのに使う。
    pub fn game(&self) -> &Game {
        &self.turn.game
    }

    /// 手を選び、結果を返す。
    ///
    /// 宣言して選択を求められたら、確定するまで続けて選ぶ。複製した盤面の上で進めるので、対局には何も入らない。
    /// 選択中の盤面も履歴に残るが、CPUが選んでいる途中で画面には出さない。
    pub fn think(self) -> AgentOutcome {
        let started = Instant::now();
        let mut opponent = self.opponent;
        let mut game = self.turn.game;
        let seat = game.deciding_seat();
        let mut moves = Vec::new();
        loop {
            let (action, thought) = opponent.think(&self.cards, &game);
            moves.push((action, thought));
            // 適用できない行動も結果に含め、対局に入れるときに1手分をまとめて棄却する。
            if game.step(self.cards.db(), action).is_err() {
                break;
            }
            let same_seat_still_choosing =
                matches!(game.phase, Phase::Choosing(choosing) if Some(choosing) == seat);
            if !same_seat_still_choosing {
                break;
            }
        }
        AgentOutcome {
            token: self.token,
            version: self.turn.version,
            opponent,
            moves,
            elapsed: started.elapsed(),
        }
    }
}

/// [`AgentJob::think`] の結果。選んだ行動の並びと探索の候補、仕事に渡したCPUを持つ。
pub struct AgentOutcome {
    token: Arc<()>,
    version: u64,
    opponent: Opponent,
    moves: Vec<(Action, Option<ThinkRecord>)>,
    /// 手を選ぶのにかかった時間。
    pub elapsed: Duration,
}
