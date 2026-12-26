use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use cardsim_app::{
    Action, Button as GameButton, Cards, Labels, Match, Notice, Place, RecordId, RenameOutcome,
    ScreenName, Session, StoredDeck, Zone,
};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, FocusHandle, Pixels, ScrollHandle, Size, Subscription};

use cardsim_gui_board::{Board, InfoCard, Stage};
use cardsim_gui_frame::{Front, RecordNames, RecordRename, Shared};
use cardsim_gui_parts::art::{ArtSize, ArtStore};

use super::layout::FOLLOW_FRAMES;
use super::panels::{Panel, Panels};
use super::screen::PlayScreen;
use super::{PlayConfig, PlayOptions, seed_from_time};

/// 再生の操作の行き先。
#[derive(Clone, Copy, Debug)]
pub(super) enum Nav {
    First,
    Previous,
    Next,
    Last,
}

/// 操作の応答時間の計測値（`gui-ctl state` の `metrics`）。
#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub responses: Vec<Response>,
    /// ドラッグ中の各フレームの描画時刻。ドラッグ開始からのミリ秒で記録し、ドラッグごとに保持する。
    pub drags: Vec<Vec<f64>>,
    /// 相手のCPUが手を選ぶのにかかった時間（ミリ秒）。
    pub agent_ms: Vec<f64>,
    /// 対局中の `PlayView::render` の所要時間（ミリ秒。要素の配置と描画は含まない）。
    pub render_ms: Vec<f64>,
    /// 対局中の `PlayView::render` の開始時刻（最初の計測からのミリ秒）。
    pub render_at: Vec<f64>,
    /// `refresh_screen` が表示データを作り直した回数。
    pub screen_builds: usize,
    /// 子のビューの種類ごとの `render` の回数（`Panel::ALL` の順）。
    pub panel_renders: [usize; Panel::COUNT],
    pub(super) origin: Option<Instant>,
    pub(super) drag_started: Option<Instant>,
}

impl Metrics {
    /// 子のビュー `panel` の `render` の回数。
    pub fn panel_renders(&self, panel: Panel) -> usize {
        self.panel_renders[panel.index()]
    }

    pub(super) fn count_render(&mut self, panel: Panel) {
        self.panel_renders[panel.index()] += 1;
    }

    /// 絵を描くたびにドラッグ開始からの経過時間を記録する。
    pub(super) fn drag_drawn(&mut self) {
        if let Some(started) = self.drag_started
            && let Some(frames) = self.drags.last_mut()
        {
            frames.push(started.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

/// 操作の応答時間。
#[derive(Clone, Debug)]
pub struct Response {
    /// `play`・`attack`・`end-turn`・`select` など。
    pub kind: &'static str,
    /// `click`（クリック・ボタン）か `drag`。
    pub via: &'static str,
    /// 入力を受けてから画面の `render` が呼ばれるまでのミリ秒。
    pub to_render_ms: f64,
    /// 入力を受けてから次のフレームが始まるまでのミリ秒。描画結果が表示に回るまでの時間の上限として使う。
    pub to_next_frame_ms: Option<f64>,
}

/// クリックで選んだもの・ドラッグ中のもの・マウスを置いた行動。
#[derive(Clone, Copy, Debug, Default)]
pub struct SelectionState {
    pub selected: Option<Zone>,
    pub dragging: Option<Zone>,
    pub hovered: Option<Action>,
}

/// 対局検証のタブ1つ分の状態。対局は多くても1つ。
pub struct PlayView {
    /// 最新の環境のカードデータ。対局を開いていないときに使う。
    pub(super) shared_cards: Arc<Cards>,
    pub(super) decks: Vec<StoredDeck>,
    pub(super) config: PlayConfig,
    /// この画面が開いている対局。対局の開始前は `None`。
    pub(super) game: Option<Match>,
    pub(super) selection: SelectionState,
    pub(super) show_hidden: bool,
    /// 対局の開始画面に表示する通知（デッキの誤りなど）。
    pub(super) setup_notice: Option<Notice>,
    /// カード画像。描画はここから状態を読むだけ。
    pub(super) art: Entity<ArtStore>,
    /// 前にある画面。
    front: Entity<Front>,
    /// 共有する状態の見張り。絵が届いたときとテーマが替わったときに表示データを作り直し、前に戻ったときにCPUを続けさせる。
    /// 記録の名前の知らせも受ける。
    _shared_observed: [Subscription; 4],
    user_db: PathBuf,
    pub(super) focus: FocusHandle,
    pub(super) log_scroll: ScrollHandle,
    pub(super) follow: u8,
    /// 前のフレームのウィンドウの大きさ。変わったらログを画面の手まで動かし直す。
    pub(super) viewport: Option<Size<Pixels>>,
    pub(super) metrics: Rc<RefCell<Metrics>>,
    /// ドラッグ中の絵を毎フレーム描き直すか。`gui-ctl drag` の `interval_ms` が0の間だけ真。
    #[cfg(feature = "control")]
    drag_frames: Rc<Cell<bool>>,
    /// まだ描画していない入力の種類と時刻。
    pub(super) pending_input: Option<(&'static str, &'static str, Instant)>,

    /// 表示データを作り直すきっかけの版。`changed_screen` と `cx.notify()` の購読が進める。
    revision: u64,
    /// `revision` のときに作った表示データ。点滅だけのフレームでは作り直さない。
    pub(super) screen_data: Option<Rc<PlayScreen>>,
    /// 表示データを作ったときの `revision`。`None` ならまだ作っていない。
    screen_revision: Option<u64>,
    /// 中央の盤面。表示データを作り直すたびに盤面を更新する。
    pub(super) board: Entity<Board>,
    /// キャッシュする子のビュー（盤面の外の欄）。
    pub(super) panels: Panels,
    /// 自分の `cx.notify()` を数える購読。
    observed: Option<Subscription>,
    /// 左のタブ（画面のタブの番号）。
    pub(super) left_tab: usize,
    /// カード情報の欄のカード。最後にクリックしたカードを表示し続ける。
    pub(super) info_card: Option<InfoCard>,
    /// 画面の文言の言語。
    pub(super) labels: Labels,
    /// 利用者が付けた名前。開いた記録ならDBで付いている名前。付いていなければ `None`。
    pub(super) name: Option<String>,
    /// 記録の名前が変わったことの知らせ。
    record_names: Entity<RecordNames>,
    /// 再生用に開いたファイルの名前。それ以外は `None`。
    pub(super) record_file_name: Option<String>,
    /// このタブの「新しい対局」の番号。記録のタブでは使わない。
    pub(super) number: usize,
    /// タブが前にあるか。対局検証が前にあっても、後ろのタブは考え始めない。
    pub(super) tab_in_front: bool,
}

impl PlayView {
    pub fn new(
        shared: Shared,
        options: PlayOptions,
        number: usize,
        cx: &mut Context<Self>,
    ) -> Self {
        let game = options.initial_match;
        let record_names = shared.record_names.clone();
        let names_observed = cx.subscribe(&record_names, |this, _, event: &RecordRename, cx| {
            this.record_renamed(event, cx);
        });
        let shared_observed = [
            cx.observe(&shared.art, |this, _, cx| this.changed_screen(cx)),
            cx.observe(&shared.settings, |this, _, cx| this.changed_screen(cx)),
            cx.observe(&shared.front, |this, _, cx| {
                this.schedule_agent(cx);
                this.changed_screen(cx);
            }),
            names_observed,
        ];
        let metrics: Rc<RefCell<Metrics>> = Rc::default();
        let drag_frames: Rc<Cell<bool>> = Rc::default();
        let board = {
            let input = Self::board_input(&metrics, &drag_frames, cx);
            let (art, labels, metrics) = (shared.art.clone(), shared.labels, metrics.clone());
            cx.new(|cx| {
                let count = move |stage: Stage| metrics.borrow_mut().count_render(stage.into());
                Board::new(art, labels, input, count, cx)
            })
        };
        let mut view = Self {
            shared_cards: shared.cards.clone(),
            decks: options.decks,
            config: options.config,
            game,
            selection: SelectionState::default(),
            show_hidden: options.show_hidden,
            setup_notice: None,
            art: shared.art,
            front: shared.front,
            _shared_observed: shared_observed,
            user_db: shared.user_db,
            focus: cx.focus_handle(),
            log_scroll: ScrollHandle::new(),
            follow: 0,
            viewport: None,
            metrics,
            #[cfg(feature = "control")]
            drag_frames,
            pending_input: None,
            revision: 0,
            screen_data: None,
            screen_revision: None,
            board,
            panels: Panels::new(cx),
            observed: None,
            left_tab: 0,
            info_card: None,
            labels: shared.labels,
            name: options.name,
            record_file_name: options.record_file_name,
            record_names,
            number,
            tab_in_front: true,
        };
        if view.game.is_some() {
            // 両デッキの絵を描く前に読み始める。
            view.prefetch_decks(cx);
            // 記録から始めた盤面がCPUの手番なら、その手をすぐに選ばせる。
            view.changed(cx);
        }
        view.observed = Some(cx.observe_self(|this, _| this.revision += 1));
        view
    }

    pub fn session(&self) -> Option<&Session> {
        self.game.as_ref().map(Match::session)
    }

    /// この画面が使うカードデータ。対局があればその対局のもの、無ければ最新のもの。
    /// 過去の環境の記録を開いた後でも、「新しい対局」は最新の環境で始まる。
    pub fn cards(&self) -> &Cards {
        self.game
            .as_ref()
            .map_or(&self.shared_cards, cardsim_app::Match::cards)
    }

    /// この画面が使うカードデータの `Arc` の複製。対局を可変で借りる所で使う。
    fn cards_arc(&self) -> Arc<Cards> {
        self.game
            .as_ref()
            .map_or_else(|| self.shared_cards.clone(), cardsim_app::Match::cards_arc)
    }

    pub fn art(&self) -> &Entity<ArtStore> {
        &self.art
    }

    /// 両デッキのカード画像の読み込みを始める。
    /// セットを受け取る所から呼ぶ。
    /// 横長の領域（`Wide`）は超進化のカードが出たときに、描く前の頼みで読む。
    fn prefetch_decks(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        let keys = self.cards().deck_art_keys(session);
        let wanted: Vec<(String, ArtSize)> =
            keys.into_iter().map(|key| (key, ArtSize::Card)).collect();
        self.art.update(cx, |art, cx| art.request(&wanted, cx));
    }

    pub fn config(&self) -> &PlayConfig {
        &self.config
    }

    /// この画面の対局。
    pub fn game(&self) -> Option<&Match> {
        self.game.as_ref()
    }

    /// 対局を始める前の画面か。
    pub fn is_setup(&self) -> bool {
        self.game.is_none()
    }

    /// 開いた記録を読むだけの対局か。
    pub fn is_read_only(&self) -> bool {
        self.session().is_some_and(Session::is_read_only)
    }

    /// DBの記録を読むだけで開いているなら、そのID。同じ記録のタブを探すのに使う。
    pub fn opened_record(&self) -> Option<RecordId> {
        self.game
            .as_ref()
            .filter(|_| self.is_read_only())
            .and_then(Match::record)
    }

    /// 利用者が付けた名前。開いた記録ならDBで付いている名前。
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// ファイルから開いた記録のファイル名。
    pub fn record_file_name(&self) -> Option<&str> {
        self.record_file_name.as_deref()
    }

    /// 表示中の対局に対応するDBの記録の日時（ローカル時刻）。
    /// 記録が無いか日時を取得できなければ `None`。
    pub fn record_time(&self) -> Option<cardsim_app::LocalTime> {
        self.game
            .as_ref()
            .filter(|game| game.record().is_some())
            .and_then(Match::record_time)
    }

    /// このタブの「新しい対局」の番号。記録のタブでは使わない。
    pub fn number(&self) -> usize {
        self.number
    }

    /// この画面の対局に、保存していない変化があるか。
    pub fn has_unsaved_changes(&self) -> bool {
        self.game.as_ref().is_some_and(Match::has_unsaved_changes)
    }

    /// タブのツールチップに出す、席ごとのデッキの呼び名の材料。
    pub fn deck_titles(&self) -> Option<[cardsim_app::DeckTitle; 2]> {
        self.game.as_ref().and_then(Match::deck_titles)
    }

    /// この画面が前にあるか。
    ///
    /// 対局検証が前にあり、かつ自分のタブが前にあるときだけ真。
    pub(super) fn in_front(&self, cx: &App) -> bool {
        self.tab_in_front && self.front.read(cx).screen() == ScreenName::Play
    }

    /// タブが前にあるかを伝える。前に出たタブは、CPUの番なら考え始める。
    pub(super) fn set_tab_in_front(&mut self, front: bool, cx: &mut Context<Self>) {
        if self.tab_in_front == front {
            return;
        }
        self.tab_in_front = front;
        if front {
            self.changed(cx);
        }
    }

    pub fn thinking(&self) -> bool {
        self.game.as_ref().is_some_and(Match::thinking)
    }

    pub fn show_hidden(&self) -> bool {
        self.show_hidden
    }

    /// 行動一覧でマウスを置いている行動の種類。置いていなければ `None`。
    pub fn hovered_action(&self) -> Option<&'static str> {
        self.selection.hovered.map(action_kind)
    }

    pub fn labels(&self) -> Labels {
        self.labels
    }

    /// カード情報の欄に出しているカードの名前。
    pub fn info_card_name(&self) -> Option<&str> {
        self.info_card.as_ref().map(|card| card.info.name.as_str())
    }

    pub fn metrics(&self) -> Metrics {
        self.metrics.borrow().clone()
    }

    /// ドラッグ中の絵を毎フレーム描き直させる（`gui-ctl drag` の `interval_ms` が0の測定用）。
    #[cfg(feature = "control")]
    pub fn set_drag_frames(&mut self, on: bool) {
        self.drag_frames.set(on);
    }

    /// 盤面の表示データ。対局の開始前は `None`。
    pub fn screen(&self) -> Option<PlayScreen> {
        let session = self.session()?;
        Some(PlayScreen::build(
            self.cards(),
            session,
            &self.selection,
            self.operable(),
            self.thinking(),
            self.show_hidden,
            self.labels,
        ))
    }

    /// 表示データを通知の版に合わせて作り直す。
    /// 作り直したら盤面へ渡し、キャッシュする全部の子のビューへ通知する。
    /// 点滅が祖先として汚しただけのフレームでは、版が変わらないので作り直さない。
    pub(super) fn refresh_screen(&mut self, cx: &mut Context<Self>) {
        if self.screen_revision == Some(self.revision) {
            return;
        }
        if let Some(session) = self.session() {
            let screen = PlayScreen::build(
                self.cards(),
                session,
                &self.selection,
                self.operable(),
                self.thinking(),
                self.show_hidden,
                self.labels,
            );
            self.metrics.borrow_mut().screen_builds += 1;
            self.screen_data = Some(Rc::new(screen));
        } else {
            self.screen_data = None;
        }
        self.screen_revision = Some(self.revision);
        let scene = self.screen_data.as_ref().map(|screen| screen.scene());
        self.board.update(cx, |board, cx| board.show(scene, cx));
        for panel in self.panels.all() {
            panel.update(cx, |_, cx| Context::notify(cx));
        }
    }

    pub fn set_config(&mut self, config: PlayConfig, cx: &mut Context<Self>) {
        self.config = config;
        self.changed_screen(cx);
    }

    /// `config` で対局を始める。
    pub fn start(&mut self, cx: &mut Context<Self>) {
        let config = self.config.clone();
        let (Some(first), Some(second)) = (
            self.decks.get(config.decks[0]),
            self.decks.get(config.decks[1]),
        ) else {
            self.setup_notice = Some(Notice::NoDecks);
            self.changed_screen(cx);
            return;
        };
        // 過去の環境の記録を開いた後でも、新しい対局は最新の環境で始める。
        match Match::start(
            self.shared_cards.clone(),
            [first, second],
            config.humans.seats(),
            config.agent,
            config.seed,
        ) {
            Ok(game) => {
                self.game = Some(game);
                self.setup_notice = None;
                self.reset_display();
                self.input("start");
                self.prefetch_decks(cx);
                self.changed(cx);
            }
            Err(notice) => {
                self.setup_notice = Some(notice);
                self.changed_screen(cx);
            }
        }
    }

    /// 始める前の画面に戻す。CPUが計算中の手は破棄する。
    /// タブの並びが、最後に残った始める前の画面のタブを閉じたときに呼ぶ。対局の設定はそのまま残し、非公開情報は伏せ、付けた名前は捨てる。
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.name = None;
        self.record_file_name = None;
        self.game = None;
        self.show_hidden = false;
        self.reset_display();
        self.changed_screen(cx);
    }

    /// 対局を替えたときに、見え方の状態を初めに戻す。対局の中身と、非公開情報を出すかと、左のタブは変えない。
    fn reset_display(&mut self) {
        self.selection = SelectionState::default();
        self.info_card = None;
        self.setup_notice = None;
        self.log_scroll = ScrollHandle::new();
        self.follow = FOLLOW_FRAMES;
    }

    /// 開いた記録をこの画面に出す。これまでの対局は捨てる。
    ///
    /// 同じ記録のタブを探すのはタブの並びの側で、ここでは受け取るだけ。
    /// 非公開情報を出すかはこの画面の設定のまま（起動の `--hidden` は最初のタブに効く）。
    pub(super) fn open_record(
        &mut self,
        game: Match,
        name: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.game = Some(game);
        self.name = name;
        self.record_file_name = None;
        self.reset_display();
        self.prefetch_decks(cx);
        self.changed(cx);
    }

    /// タブの名前を変える。
    ///
    /// DBにすぐ書くか次の保存で書くかは [`Match::rename`] が決める。
    /// 書けなかったら元の名前のままにし、理由は保存の失敗と同じ所に出す。
    /// DBに書いたら、`RecordNames` でほかのタブにも知らせる。
    /// 名前を付けただけでは、保存していない変化にはしない。
    pub(super) fn rename_to(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        let outcome = match self.game.as_mut() {
            Some(game) => game.rename(&self.user_db, name.as_deref()),
            None => RenameOutcome::Deferred,
        };
        if outcome.accepted() {
            self.name = name.clone();
        }
        if outcome == RenameOutcome::Written
            && let Some(id) = self.game.as_ref().and_then(Match::record)
        {
            self.record_names
                .update(cx, |names, cx| names.rename(id, name, cx));
        }
        self.changed_screen(cx);
    }

    /// 別の画面が記録の名前を変えた。
    ///
    /// 名前を受け入れるのは、今の内容がその記録に入っているタブだけ（[`Match::accepts_record_name`]）。
    /// 受けてもDBには書かない。
    fn record_renamed(&mut self, rename: &RecordRename, cx: &mut Context<Self>) {
        let Some(game) = self.game.as_ref() else {
            return;
        };
        if !game.accepts_record_name(rename.id) || self.name == rename.name {
            return;
        }
        self.name = rename.name.clone();
        self.changed_screen(cx);
    }
    pub fn set_show_hidden(&mut self, show_hidden: bool, cx: &mut Context<Self>) {
        self.show_hidden = show_hidden;
        // カード情報の欄に、伏せた手札のカードを残さない。
        if !show_hidden {
            self.info_card = None;
        }
        self.changed_screen(cx);
    }

    /// 再生の操作。表示位置だけを動かす。最後の手へ戻ると、相手の手番ならCPUが続ける。
    pub(super) fn navigate(&mut self, to: Nav, cx: &mut Context<Self>) {
        let Some(game) = self.game.as_mut() else {
            return;
        };
        // 前後は表示上の手だけを動かす。
        // 端は履歴の端へ移る（末尾が隠した手でも対局を続けられる） [rule:extra-pp.arm-hidden]。
        let step = match to {
            Nav::First => self
                .screen_data
                .as_ref()
                .and_then(|screen| screen.timeline.session_step(0)),
            Nav::Previous => self
                .screen_data
                .as_ref()
                .and_then(|screen| screen.timeline.previous_step()),
            Nav::Next => self
                .screen_data
                .as_ref()
                .and_then(|screen| screen.timeline.next_step()),
            Nav::Last => self
                .screen_data
                .as_ref()
                .and_then(|screen| screen.timeline.session_step(screen.last_step())),
        };
        if let Some(step) = step {
            game.goto(step);
        }
        self.selection = SelectionState::default();
        self.changed(cx);
    }

    /// ログの行の操作。手 `index` を出す（0は開始時の盤面）。その手が無ければ `false`。
    pub fn go_to(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let Some(game) = self.game.as_mut() else {
            return false;
        };
        let moved = game.goto(index);
        self.selection = SelectionState::default();
        self.changed(cx);
        moved
    }

    pub(super) fn set_left_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        self.left_tab = tab;
        self.changed_screen(cx);
    }

    pub(super) fn show_info(
        &mut self,
        image_key: Option<String>,
        info: Option<cardsim_app::CardInfo>,
        cx: &mut Context<Self>,
    ) {
        if let Some(info) = info
            && self.info_card.as_ref().is_none_or(|card| card.info != info)
        {
            self.info_card = Some(InfoCard { image_key, info });
            self.changed_screen(cx);
        }
    }

    pub fn cancel_selection(&mut self, cx: &mut Context<Self>) {
        self.selection.selected = None;
        self.changed_screen(cx);
    }

    /// 利用者の操作で対局を動かしてよいか。
    ///
    /// 盤面のクリックやドロップ、ボタン、行動の一覧、メニューやキーの「ターン終了」はすべてこの判定を通す。
    /// 判定結果は盤面にも [`BoardScene::operable`](cardsim_gui_board::BoardScene::operable) で渡す。
    fn operable(&self) -> bool {
        self.session()
            .is_some_and(|session| self.cards().interaction(session).operable())
    }

    /// 盤面のクリックを処理する。操作を受けない間は何もしない。
    /// 対象の選択、マリガンの交換指定、選択済みカードの着手、カードの選択を行う。
    /// 対応する手が無ければ、選べないカードとリーダーでは選択を変えず、場の行の空いた所では解除する。
    pub fn press_zone(&mut self, zone: Zone, cx: &mut Context<Self>) {
        let started = Instant::now();
        if !self.operable() {
            return;
        }
        let cards = self.cards_arc();
        let Some(game) = self.game.as_mut() else {
            return;
        };
        let interaction = cards.interaction(game.session());
        if let Some(seat) = interaction.mulligan_seat() {
            if let Place::Hand(slot) = zone.place
                && zone.seat == seat
            {
                game.toggle_mulligan_swap(slot);
                self.pending_input = Some(("mulligan-toggle", "click", started));
                self.changed_screen(cx);
            }
            return;
        }
        if let Some(action) = interaction.click(zone) {
            self.apply(action, "click", started, cx);
            return;
        }
        if let Some(from) = self.selection.selected
            && let Some(action) = interaction.drop_action(from, zone)
        {
            self.apply(action, "click", started, cx);
            return;
        }
        let selectable = interaction.sources().contains(&zone);
        if selectable {
            // 選択中のカードをもう一度クリックしても解除しない。
            self.selection.selected = Some(zone);
        } else if zone.place == Place::Field {
            self.selection.selected = None;
        }
        self.pending_input = Some(("select", "click", started));
        self.changed_screen(cx);
    }

    /// 盤面の外のボタン。
    pub fn press_button(
        &mut self,
        button: GameButton,
        action: Option<Action>,
        cx: &mut Context<Self>,
    ) {
        let started = Instant::now();
        if !self.operable() {
            return;
        }
        match (button, action) {
            (GameButton::DisarmExtraPp, _) => {
                if let Some(game) = self.game.as_mut()
                    && game.disarm_extra_pp()
                {
                    self.pending_input = Some(("other", "click", started));
                    self.changed(cx);
                }
            }
            (_, Some(action)) => self.apply(action, "click", started, cx),
            (_, None) => {}
        }
    }

    /// 盤面の「PP+1」でエクストラPPの有効化と解除を切り替える。
    pub(super) fn toggle_extra_pp(&mut self, cx: &mut Context<Self>) {
        let button = self.session().and_then(|session| {
            self.cards()
                .interaction(session)
                .buttons()
                .into_iter()
                .find(|(button, _)| {
                    matches!(button, GameButton::ArmExtraPp | GameButton::DisarmExtraPp)
                })
        });
        if let Some((button, action)) = button {
            self.press_button(button, action, cx);
        }
    }

    /// 選択したカードの行動一覧から指定された行動を適用する。
    pub fn press_action(&mut self, action: Action, cx: &mut Context<Self>) {
        if self.operable() {
            self.apply(action, "click", Instant::now(), cx);
        }
    }

    /// `from` のカードを `onto` にドロップする。対応する合法手がなければ何もしない。
    pub fn dropped(&mut self, from: Zone, onto: Zone, cx: &mut Context<Self>) {
        let started = Instant::now();
        self.selection.dragging = None;
        let action = self
            .session()
            .filter(|_| self.operable())
            .and_then(|session| self.cards().interaction(session).drop_action(from, onto));
        match action {
            Some(action) => self.apply(action, "drag", started, cx),
            None => self.changed_screen(cx),
        }
    }

    /// 行動一覧でホバーしている項目を更新する。
    pub fn hover_action(&mut self, action: Option<Action>, cx: &mut Context<Self>) {
        if self.selection.hovered != action {
            self.selection.hovered = action;
            self.changed_screen(cx);
        }
    }

    pub(super) fn drag_started(&mut self, from: Zone, cx: &mut Context<Self>) {
        self.selection.dragging = Some(from);
        self.selection.selected = None;
        self.metrics.borrow_mut().drag_started = Some(Instant::now());
        self.metrics.borrow_mut().drags.push(Vec::new());
        self.changed_screen(cx);
    }

    /// `action` を履歴の末尾に適用する。`Interaction` が出した行動だけを、`operable` を確かめてから渡す。
    fn apply(
        &mut self,
        action: Action,
        via: &'static str,
        started: Instant,
        cx: &mut Context<Self>,
    ) {
        let Some(game) = self.game.as_mut() else {
            return;
        };
        if game.apply(action) {
            self.selection = SelectionState::default();
            self.pending_input = Some((action_kind(action), via, started));
            self.changed(cx);
        }
    }

    /// 対局を記録に保存する。読むだけの対局は保存しない。
    pub fn save(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.game.as_mut() else {
            return;
        };
        let db = self.user_db.clone();
        let name = self.name.clone();
        game.save(&db, name.as_deref());
        self.changed_screen(cx);
    }

    /// 表示している盤面から、新しい乱数で続ける。seed は時刻から作る。
    pub(super) fn resume_from_here(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.game.as_mut() else {
            return;
        };
        if !game.resume(seed_from_time()) {
            return;
        }
        self.selection = SelectionState::default();
        self.changed(cx);
    }

    /// メニューの「ターン終了」。ターン終了が合法手に含まれる場合だけ適用する。
    pub(super) fn end_turn(&mut self, cx: &mut Context<Self>) {
        if !self.operable() {
            return;
        }
        let Some(game) = self.game.as_ref() else {
            return;
        };
        let legal = self
            .cards()
            .interaction(game.session())
            .buttons()
            .iter()
            .any(|(_, action)| *action == Some(Action::EndTurn));
        if legal {
            self.apply(Action::EndTurn, "menu", Instant::now(), cx);
        }
    }

    fn input(&mut self, kind: &'static str) {
        self.pending_input = Some((kind, "click", Instant::now()));
    }

    pub(super) fn changed(&mut self, cx: &mut Context<Self>) {
        self.follow = FOLLOW_FRAMES;
        self.schedule_agent(cx);
        self.changed_screen(cx);
    }

    /// 画面の状態が変わったことを伝え、次の `render` で表示データを作り直させる。
    ///
    /// `cx.observe_self` は `App::update` の終わりに呼ばれるので、同じ update の中で `render` するテストと `gui-ctl` の `settle` では通知が届かない。
    /// 状態を変える所はここを通して版を先に進める。
    /// 購読（`observed`）も通知を受けて版を進める。
    pub(super) fn changed_screen(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        cx.notify();
    }

    /// 描画の中で見つけた、表示データに影響する状態の変化。版だけを進める（通知は要らない）。
    pub(super) fn screen_changed(&mut self) {
        self.revision += 1;
    }
}

/// 計測で区別する操作の種類。
fn action_kind(action: Action) -> &'static str {
    match action {
        Action::Play { .. } => "play",
        Action::Attack { .. } => "attack",
        Action::EndTurn => "end-turn",
        Action::Evolve { .. } | Action::SuperEvolve { .. } => "evolve",
        Action::Choose(_) => "choose",
        Action::Mulligan { .. } => "mulligan",
        Action::Engage { .. } | Action::Fuse { .. } | Action::ArmExtraPp => "other",
    }
}
