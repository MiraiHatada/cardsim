//! 対局を受け持つ型。
//!
//! [`Match`] は対局の状態を [`Session`] に持ち、対局を始めるAPI・変えるAPIとCPUの手番の進行を受け持つ。
//! 画面は [`Match`] を通してのみ対局を変える。画面が自分で持つのは、見え方の状態と、別のスレッドで回す・待つという動かし方だけ。

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cardsim_core::{Action, Class, Game};
use cardsim_kamo::{Record, SeatClass};
use cardsim_store::{LocalTime, RecordId, StoredDeck, UserStore};

use crate::cards::Cards;
use crate::notice::Notice;
use crate::opponent::{AgentKind, AgentTurn, Opponent};
use crate::session::{Session, ThinkRecord};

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
    /// デッキを2つ選べないときの [`Notice::NoDecks`] は、番号で選ぶ画面の側が出すので、ここでは返さない。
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

    /// マリガンで最初の手札の `index` 番目を交換するかを切り替える。
    pub fn toggle_mulligan_swap(&mut self, index: usize) {
        self.session.toggle_mulligan_swap(index);
    }

    /// 有効化しただけでまだ確定していないエクストラPPのスイッチを戻す [rule:extra-pp.disarm]。
    pub fn disarm_extra_pp(&mut self) -> bool {
        self.session.disarm_extra_pp()
    }

    /// 表示している盤面から、新しい乱数 `seed` で続ける。
    pub fn resume(&mut self, seed: u64) -> bool {
        self.session.resume(seed)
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
        self.record.filter(|_| !self.has_unsaved_changes())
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
        !self.session.is_read_only() && self.saved_version != self.session.version()
    }

    /// CPUの番なら、別のスレッドへ渡せる仕事を返し、この `Match` は考え中になる。
    /// もう考え中、人間の番、終局、読むだけ、過去の手を見ているときは `None`。
    pub fn start_agent(&mut self) -> Option<AgentJob> {
        if self.thinking {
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

    /// `result` を受け取り、CPUを戻し、「考え中」を解く。
    /// 考え始めたときから履歴の版が変わっておらず、適用できる手なら適用して `true`。そうでなければ手を捨てて `false`。
    /// 別の `Match` が始めた仕事の結果は、何も変えずに捨てる。
    pub fn finish_agent(&mut self, result: AgentOutcome) -> bool {
        if !self.owns(&result) {
            return false;
        }
        self.thinking = false;
        self.opponent = Some(result.opponent);
        self.session
            .apply_agent_move(&self.cards, result.version, result.action, result.thought)
    }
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
    /// 複製した盤面。CPUに渡す盤面の乱数の状態を見るのに使う。
    pub fn game(&self) -> &Game {
        &self.turn.game
    }

    /// 手を選び、結果を返す。
    pub fn think(self) -> AgentOutcome {
        let started = Instant::now();
        let mut opponent = self.opponent;
        let (action, thought) = opponent.think(&self.cards, &self.turn.game);
        AgentOutcome {
            token: self.token,
            version: self.turn.version,
            opponent,
            action,
            thought,
            elapsed: started.elapsed(),
        }
    }
}

/// [`AgentJob::think`] の結果。選んだ手と探索の候補、仕事に渡したCPUを持つ。
pub struct AgentOutcome {
    token: Arc<()>,
    version: u64,
    opponent: Opponent,
    action: Action,
    thought: Option<ThinkRecord>,
    /// 手を選ぶのにかかった時間。
    pub elapsed: Duration,
}
