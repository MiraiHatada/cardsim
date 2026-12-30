use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use cardsim_app::{
    Action, AgentKind, Button as GameButton, Cards, DeckId, Environment, FormatWord, GameForm,
    HandView, Labels, Match, MulliganState, MulliganView, NewGame as NewGameSettings, Notice,
    RecordId, RenameOutcome, ScreenName, Seat, Session, TurnOrder,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, FocusHandle, Focusable as _, PathPromptOptions, Pixels, ScrollHandle,
    Size, Subscription, Window,
};

use cardsim_gui_board::{Board, Stage};
use cardsim_gui_frame::{Front, RecordNames, RecordRename, SettingsStore, Shared};
use cardsim_gui_parts::art::{ArtSize, ArtStore};
use cardsim_gui_parts::widgets::InfoCard;
use cardsim_gui_playback::{Director, Gap};

use super::clock::Clock;

use super::layout::FOLLOW_FRAMES;
use super::panels::{Panel, Panels};
use super::screen::{Controls, PlayScreen};
use super::selection::SelectionState;
use super::setup::{Field, Picker, Setup, random_seed};
use super::{PlayOptions, seed_from_time};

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

/// 対局検証のタブ1つ分の状態。対局は多くても1つ。
pub struct PlayView {
    /// 最新の環境のカードデータ。対局を開いていないときに使う。
    pub(super) shared_cards: Arc<Cards>,
    /// 始める前の画面の値。対局を始めた後も残す。
    pub(super) setup: Setup,
    /// 手と手の間。
    pub(super) gap: Gap,
    /// 対局開始時に選択内容を保存する設定ストア。
    settings: Entity<SettingsStore>,
    /// この画面が開いている対局。対局の開始前は `None`。
    pub(super) game: Option<Match>,
    /// `game` の表示位置とCPUの手を適用するタイミングを管理する。対局が無ければ `None`。
    pub(super) director: Option<Director>,
    pub(super) clock: Clock,
    pub(super) selection: SelectionState,
    pub(super) show_hidden: bool,
    /// 対局開始時に設定の保存に失敗したときの通知。対局画面に出す。
    start_notice: Option<Notice>,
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
    /// `info_card` がマリガンの場面の札なら、その持ち主。
    pub(super) info_seat: Option<Seat>,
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
        let new_game = options
            .new_game
            .unwrap_or_else(|| *shared.settings.read(cx).new_game());
        let setup = Setup::new(
            &shared.cards,
            new_game,
            options.seed,
            options.decks,
            &shared.user_db,
        );
        let record_names = shared.record_names.clone();
        let names_observed = cx.subscribe(&record_names, |this, _, event: &RecordRename, cx| {
            this.record_renamed(event, cx);
        });
        let shared_observed = [
            cx.observe(&shared.art, |this, _, cx| this.changed_screen(cx)),
            cx.observe(&shared.settings, |this, _, cx| this.changed_screen(cx)),
            cx.observe(&shared.front, |this, _, cx| {
                if this.in_front(cx) {
                    this.refresh_setup();
                }
                this.keep_playing(cx);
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
            setup,
            gap: options.gap,
            settings: shared.settings,
            game: None,
            director: None,
            clock: Clock::default(),
            selection: SelectionState::default(),
            show_hidden: options.show_hidden,
            start_notice: None,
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
            info_seat: None,
            labels: shared.labels,
            name: options.name,
            record_file_name: options.record_file_name,
            record_names,
            number,
            tab_in_front: true,
        };
        if let Some(game) = game {
            view.set_game(game);
            // 両デッキの絵を描く前に読み始める。
            view.prefetch_decks(cx);
            // 記録から始めた盤面がCPUの手番なら、その手をすぐに選ばせる。
            view.changed(cx);
        }
        // 表示データは次の `render` で作る。絵が続けて届いても、作り直しは1フレームに1回で済む。
        view.observed = Some(cx.observe_self(|this, cx| {
            this.revision += 1;
            this.board.update(cx, |board, cx| board.redraw(cx));
            this.redraw_panels(cx);
        }));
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
    pub(super) fn cards_arc(&self) -> Arc<Cards> {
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

    /// 選択中の対局設定。
    pub fn new_game(&self) -> NewGameSettings {
        self.setup.new_game
    }

    /// シード欄の入力文字列。
    pub fn seed_text(&self) -> &str {
        &self.setup.seed
    }

    /// 始める前の画面で選んでいる環境。
    pub fn environment(&self) -> Environment {
        self.setup.environment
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
            self.refresh_setup();
            self.changed(cx);
        } else {
            self.setup.open = None;
            self.keep_playing(cx);
        }
    }

    pub fn thinking(&self) -> bool {
        self.game.as_ref().is_some_and(Match::thinking)
    }

    /// 画面に「考えています」と出すか。考え終えて、対局に入れる時を待っている手があるときも出す。
    /// 過去の盤面を表示中は、適用待ちの手があっても思考中でなければ表示しない。
    fn shows_cpu_working(&self) -> bool {
        self.game.as_ref().is_some_and(|game| {
            game.thinking() || (game.has_agent_move() && game.session().at_latest())
        })
    }

    /// まとめ役が描いている盤面。`PlayScreen` の盤面と食い違わないことを確かめる。
    pub fn playback_board(&self) -> Option<&cardsim_app::BoardView> {
        self.director
            .as_ref()
            .map(|director| director.frame().board)
    }

    /// 対局を差し替え、まとめ役を作り直す。
    fn set_game(&mut self, game: Match) {
        self.director = Some(self.director_for(&game));
        self.game = Some(game);
    }

    /// 操作の可否。メニューの「ターン終了」、行動の一覧、盤面、ボタンの全部がこれを通る。
    fn controls(&self) -> Controls {
        self.game.as_ref().zip(self.director.as_ref()).map_or_else(
            Controls::default,
            |(game, director)| Controls {
                operable: director.operable(game),
                can_back: director.can_back(game),
                can_forward: director.can_forward(game),
            },
        )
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
            self.controls(),
            self.shows_cpu_working(),
            self.show_hidden,
            self.mulligan_view(),
            self.labels,
        ))
    }

    /// 表示中の盤面に対応するマリガンの表示データ。
    fn mulligan_view(&self) -> Option<MulliganView> {
        let game = self.game.as_ref()?;
        game.mulligan(game.session().visibility(self.show_hidden))
    }

    /// 表示データを通知の版に合わせて作り直す。
    /// 作り直したら盤面へ渡し、キャッシュする全部の子のビューへ通知する。
    /// 点滅が祖先として汚しただけのフレームでは、版が変わらないので作り直さない。
    pub(super) fn refresh_screen(&mut self, cx: &mut Context<Self>) {
        if self.screen_revision == Some(self.revision) {
            return;
        }
        if let Some(session) = self.session() {
            let mut screen = PlayScreen::build(
                self.cards(),
                session,
                &self.selection,
                self.controls(),
                self.shows_cpu_working(),
                self.show_hidden,
                self.mulligan_view(),
                self.labels,
            );
            if screen.notice.is_none() {
                screen.notice = self.start_notice.clone();
            }
            self.metrics.borrow_mut().screen_builds += 1;
            self.screen_data = Some(Rc::new(screen));
        } else {
            self.screen_data = None;
        }
        self.screen_revision = Some(self.revision);
        let scene = self.screen_data.as_ref().map(|screen| screen.scene());
        self.board.update(cx, |board, cx| board.show(scene, cx));
        self.redraw_panels(cx);
    }

    fn redraw_panels(&self, cx: &mut Context<Self>) {
        for panel in self.panels.all() {
            panel.update(cx, |_, cx| Context::notify(cx));
        }
    }

    /// 始める前の画面で、DBのデッキの一覧を読み直す。
    fn refresh_setup(&mut self) {
        if self.is_setup() {
            self.setup.reload(&self.user_db);
        }
    }

    /// 選んだ通りに対局を始める。始められないときは何もしない。
    pub fn start(&mut self, cx: &mut Context<Self>) {
        let new_game = self.setup.new_game;
        if self.setup.blocker(self.labels).is_some() {
            return;
        }
        let Ok(seed) = self.setup.seed_value() else {
            return;
        };
        let (Some(left), Some(right)) = (self.setup.deck(0), self.setup.deck(1)) else {
            return;
        };
        let seating = new_game.seating(seed);
        let [first, second] = seating.arrange([&left.stored, &right.stored]);
        let started = Match::start(
            self.setup.cards.clone(),
            [first, second],
            seating.humans,
            new_game.agent,
            seed,
        );
        match started {
            Ok(game) => {
                self.set_game(game);
                self.setup.open = None;
                self.setup.notice = None;
                self.reset_display();
                let saved = self
                    .settings
                    .update(cx, |settings, cx| settings.set_new_game(new_game, cx));
                self.start_notice = saved
                    .err()
                    .map(|error| Notice::SettingsSaveFailed { error });
                self.input("start");
                self.prefetch_decks(cx);
                self.changed(cx);
            }
            Err(notice) => {
                self.setup.notice = Some(self.labels.notice(&notice));
                self.changed_screen(cx);
            }
        }
    }

    /// 未作成の入力欄を初期化する。
    pub(super) fn ensure_setup_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.setup.seed_field.is_none() {
            let text = self.setup.seed.clone();
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(text)
                    .validate(|value, _| value.bytes().all(|byte| byte.is_ascii_digit()))
            });
            let changed = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.setup.seed = input.read(cx).value().to_string();
                    this.setup.notice = None;
                    this.changed_screen(cx);
                }
            });
            self.setup.seed_field = Some(Field {
                input,
                _changed: changed,
            });
        }
        if self.setup.search_field.is_none() {
            let placeholder = self.labels.deck_search_placeholder();
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            let changed = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.changed_screen(cx);
                }
            });
            self.setup.search_field = Some(Field {
                input,
                _changed: changed,
            });
        }
    }

    /// 一覧を開くか閉じる。開くときは検索と畳んだ行を元に戻す。
    pub(super) fn set_picker(
        &mut self,
        picker: Picker,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if open {
            self.setup.open = Some(picker);
            self.setup.unusable_open = false;
            if let Some(field) = &self.setup.search_field {
                field.input.update(cx, |input, cx| {
                    input.set_value("", window, cx);
                    // デッキ一覧を開いたら検索欄にフォーカスを移す。
                    if matches!(picker, Picker::Deck(_)) {
                        input.focus_handle(cx).focus(window, cx);
                    }
                });
            }
        } else if self.setup.open == Some(picker) {
            self.setup.open = None;
        }
        self.changed_screen(cx);
    }

    /// 枠 `side` のデッキを選んで一覧を閉じる。
    pub(super) fn pick_deck(&mut self, side: usize, deck: DeckId, cx: &mut Context<Self>) {
        self.setup.new_game.decks[side] = Some(deck);
        self.setup.open = None;
        self.setup_changed(cx);
    }

    pub(super) fn pick_agent(&mut self, agent: AgentKind, cx: &mut Context<Self>) {
        self.setup.new_game.agent = agent;
        self.setup.open = None;
        self.setup_changed(cx);
    }

    pub(super) fn toggle_unusable(&mut self, cx: &mut Context<Self>) {
        self.setup.unusable_open = !self.setup.unusable_open;
        self.changed_screen(cx);
    }

    pub(super) fn swap_decks(&mut self, cx: &mut Context<Self>) {
        self.setup.new_game.decks.swap(0, 1);
        self.setup_changed(cx);
    }

    pub(super) fn set_game_form(&mut self, form: GameForm, cx: &mut Context<Self>) {
        self.setup.new_game.form = form;
        self.setup_changed(cx);
    }

    pub(super) fn set_turn_order(&mut self, order: TurnOrder, cx: &mut Context<Self>) {
        self.setup.new_game.turn_order = order;
        self.setup_changed(cx);
    }

    pub(super) fn reroll_seed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let seed = random_seed().to_string();
        if let Some(field) = &self.setup.seed_field {
            let text = seed.clone();
            field
                .input
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        self.setup.seed = seed;
        self.setup_changed(cx);
    }

    pub(super) fn set_setup_format(&mut self, format: FormatWord, cx: &mut Context<Self>) {
        let environment = self.setup.environment;
        self.setup
            .set_cards(&self.shared_cards, format, environment);
        self.changed_screen(cx);
    }

    pub(super) fn set_environment(&mut self, environment: Environment, cx: &mut Context<Self>) {
        let format = self.setup.new_game.format;
        self.setup
            .set_cards(&self.shared_cards, format, environment);
        self.changed_screen(cx);
    }

    /// 始める前の画面の値を変えた。直前に失敗した理由は消す。
    fn setup_changed(&mut self, cx: &mut Context<Self>) {
        self.setup.notice = None;
        self.changed_screen(cx);
    }

    /// デッキのファイルを選んで取り込む。
    pub(super) fn choose_deck_file(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.labels.import_damo().into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            this.update(cx, |this, cx| {
                if let Some(path) = paths.first() {
                    this.import_deck_file(path, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// `path` のデッキを利用者のDBに入れ、一覧を読み直す。
    fn import_deck_file(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let imported = cardsim_app::UserStore::open(&self.user_db)
            .and_then(|mut store| cardsim_app::import_deck(&mut store, path, &self.shared_cards));
        match imported {
            Ok(_) => {
                self.setup.notice = None;
                self.setup.reload(&self.user_db);
            }
            Err(error) => {
                let file = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
                self.setup.notice = Some(self.labels.deck_import_failed(&file, &error));
            }
        }
        self.changed_screen(cx);
    }

    /// 始める前の画面に戻す。CPUが計算中の手は破棄する。
    /// 対局開始前に最後のタブを閉じると `PlayTabs` が呼ぶ。設定を新しいタブと同じ初期値に戻す。
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.name = None;
        self.record_file_name = None;
        self.game = None;
        self.director = None;
        self.show_hidden = false;
        self.reset_display();
        let decks = std::mem::take(&mut self.setup.decks);
        self.setup = Setup::new(
            &self.shared_cards,
            *self.settings.read(cx).new_game(),
            None,
            decks.into_iter().map(|deck| deck.stored).collect(),
            &self.user_db,
        );
        self.changed_screen(cx);
    }

    /// 対局を替えたときに、見え方の状態を初めに戻す。対局の中身と、非公開情報を出すかと、左のタブは変えない。
    fn reset_display(&mut self) {
        self.selection = SelectionState::default();
        self.info_card = None;
        self.info_seat = None;
        self.setup.notice = None;
        self.start_notice = None;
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
        self.set_game(game);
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

    /// 利用者が非公開情報の表示を切り替えられるか。
    /// 対局が無い間と、全て手動・CPU同士の対局では切り替えを無効にする。
    pub(super) fn can_toggle_hidden(&self) -> bool {
        self.session().is_some_and(|session| {
            let humans = session.human_seats();
            session.is_read_only() || humans[0] != humans[1]
        })
    }

    /// ツールバー、メニュー、キーの「非公開情報を表示」。
    pub(super) fn toggle_show_hidden(&mut self, cx: &mut Context<Self>) {
        if self.can_toggle_hidden() {
            self.set_show_hidden(!self.show_hidden, cx);
        }
    }

    pub fn set_show_hidden(&mut self, show_hidden: bool, cx: &mut Context<Self>) {
        self.show_hidden = show_hidden;
        let moved = !show_hidden && self.settle_on_visible_step(cx);
        if let Some(game) = self.game.as_ref() {
            let visibility = game.session().visibility(show_hidden);
            self.direct(cx, |director, game| {
                director.set_visibility(game, visibility);
            });
        }
        if !show_hidden {
            self.hide_info_card();
        }
        if moved {
            self.changed(cx);
        } else {
            self.keep_playing(cx);
            self.changed_screen(cx);
        }
    }

    /// カード情報の欄に、伏せた手札のカードを残さない。
    /// マリガン中は手札が見える側の札なら残し、それ以外は見える手札から情報を表示できる最初の札に替える。
    fn hide_info_card(&mut self) {
        self.selection.reading = None;
        let Some(shown) = self.info_card.take() else {
            return;
        };
        let seat = self.info_seat.take();
        let Some(view) = self.mulligan_view().filter(|view| {
            view.seats
                .iter()
                .any(|seat| seat.state != MulliganState::Decided)
        }) else {
            return;
        };
        let visible = view.seats.iter().filter_map(|frame| {
            let info = frame.cards.iter().find_map(|card| match card {
                HandView::FaceUp(card) => card.info.clone().map(|info| InfoCard {
                    image_key: card.image_key.clone(),
                    info,
                }),
                HandView::Hidden => None,
            })?;
            Some((frame.seat, info))
        });
        let kept = visible
            .clone()
            .find(|(own, _)| Some(*own) == seat)
            .map(|(own, _)| (own, shown));
        if let Some((own, card)) = kept.or_else(|| visible.clone().next()) {
            self.info_card = Some(card);
            self.info_seat = Some(own);
        }
    }

    /// 表示位置を、見える行が指す手へ合わせる。動いたら `true`。
    /// 隠した手の手前に残ると、進む操作も対局を続ける操作もできなくなる。
    fn settle_on_visible_step(&mut self, cx: &Context<Self>) -> bool {
        let step = self
            .screen()
            .and_then(|screen| screen.timeline.session_step(screen.timeline.current));
        let Some((current, step)) = self.session().map(Session::current).zip(step) else {
            return false;
        };
        if current == step {
            return false;
        }
        self.direct(cx, |director, game| director.jump(game, step));
        self.selection.clear();
        true
    }

    /// 再生の操作。1手の単位で表示位置を動かす。最後の手へ戻ると、相手の手番ならCPUが続ける。
    ///
    /// 「最後へ」は隠した手も含めて履歴の末尾へ移る。末尾の手が非公開でも対局を続けられるようにするため [rule:extra-pp.arm-hidden]。
    pub(super) fn navigate(&mut self, to: Nav, cx: &mut Context<Self>) {
        let moved = self.direct(cx, |director, game| match to {
            Nav::First => director.first(game),
            Nav::Previous => director.previous(game),
            Nav::Next => director.next(game),
            Nav::Last => director.last(game),
        });
        if moved.is_none() {
            return;
        }
        self.selection.clear();
        self.changed(cx);
    }

    /// ログの行の操作。手 `index` を出す（0は開始時の盤面）。その手が無ければ `false`。
    pub fn go_to(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let Some(moved) = self.direct(cx, |director, game| {
            let in_range = index < game.session().len();
            director.jump(game, index);
            in_range
        }) else {
            return false;
        };
        self.selection.clear();
        self.changed(cx);
        moved
    }

    pub(super) fn set_left_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        self.left_tab = tab;
        self.changed_screen(cx);
    }

    /// マリガンの場面の札の情報を出す。`seat` は札の持ち主。
    pub(super) fn show_mulligan_info(
        &mut self,
        seat: Seat,
        card: &InfoCard,
        cx: &mut Context<Self>,
    ) {
        self.show_info(card, None, cx);
        self.info_seat = Some(seat);
    }

    /// マリガンの場面で `seat` の `column` の札に戻す印を付けるか外す。
    /// 人が選んでいる間だけ効く。
    pub fn set_mulligan_swap(
        &mut self,
        seat: Seat,
        column: usize,
        swap: bool,
        cx: &mut Context<Self>,
    ) {
        let started = Instant::now();
        let choosing = self.mulligan_view().is_some_and(|view| {
            view.seats[seat.index()]
                .choice
                .is_some_and(|choice| !choice.queued)
        });
        if let Some(game) = self.game.as_mut().filter(|_| choosing) {
            game.set_mulligan_swap(column, swap);
            self.pending_input = Some(("mulligan-toggle", "drag", started));
            self.changed_screen(cx);
        }
    }

    /// マリガンを決める。伏せた先攻のCPUがまだ決めていなければ、決めた内容を覚えて後で指す。
    pub fn decide_mulligan(&mut self, seat: Seat, cx: &mut Context<Self>) {
        let started = Instant::now();
        if self.direct(cx, |director, game| director.decide_mulligan(game, seat)) == Some(true) {
            self.selection.clear();
            self.pending_input = Some(("mulligan", "click", started));
            self.changed(cx);
        }
    }

    /// 利用者の操作で対局を動かしてよいか。
    ///
    /// 盤面のクリックやドロップ、ボタン、行動の一覧、メニューやキーの「ターン終了」はすべてこの判定を通す。
    /// 判定結果は盤面にも [`BoardScene::operable`](cardsim_gui_board::BoardScene::operable) で渡す。
    pub(super) fn operable(&self) -> bool {
        self.controls().operable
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
            (GameButton::FuseDone, _) => self.decide_fusion(cx),
            (GameButton::DisarmExtraPp, _) => {
                if self.direct(cx, |director, game| {
                    director.operate(game, Match::disarm_extra_pp)
                }) == Some(true)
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
        self.press_legal(
            |button| matches!(button, GameButton::ArmExtraPp | GameButton::DisarmExtraPp),
            cx,
        );
    }

    /// 有効なボタンのうち `wanted` を満たすものを押す。
    pub(super) fn press_legal(
        &mut self,
        wanted: impl Fn(GameButton) -> bool,
        cx: &mut Context<Self>,
    ) {
        let button = self.session().and_then(|session| {
            let buttons = self.cards().interaction(session).buttons();
            buttons.into_iter().find(|&(button, _)| wanted(button))
        });
        if let Some((button, action)) = button {
            self.press_button(button, action, cx);
        }
    }

    /// `action` を履歴の末尾に適用する。`Interaction` が出した行動だけを、`operable` を確かめてから渡す。
    pub(super) fn apply(
        &mut self,
        action: Action,
        via: &'static str,
        started: Instant,
        cx: &mut Context<Self>,
    ) {
        let applied = self.direct(cx, |director, game| {
            director.operate(game, |game| game.apply(action))
        });
        if applied == Some(true) {
            self.selection.clear();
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
        if self.direct(cx, |_, game| game.resume(seed_from_time())) != Some(true) {
            return;
        }
        self.selection.clear();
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

    pub(super) fn input(&mut self, kind: &'static str) {
        self.pending_input = Some((kind, "click", Instant::now()));
    }

    pub(super) fn changed(&mut self, cx: &mut Context<Self>) {
        self.follow = FOLLOW_FRAMES;
        self.keep_playing(cx);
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
