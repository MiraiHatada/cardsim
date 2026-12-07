use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use cardsim_app::{
    Action, Button as GameButton, Cards, Labels, Notice, Opponent, Place, Session, Settings,
    StoredDeck, Theme, UserStore, Zone,
};
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, Bounds, Context, DismissEvent, Entity, FocusHandle, Focusable as _,
    Pixels, RenderImage, ScrollHandle, Size, Subscription, Window, WindowBounds, WindowOptions, px,
    size,
};

use crate::{
    About, CancelSelection, EndTurn, NewGame, Quit, ResumeFromHere, SaveRecord, ThemeDark,
    ThemeLight, ToggleHidden,
};

use crate::art::{ArtSize, ArtStore};

use super::agent::AGENT_SEED_SALT;
use super::layout::FOLLOW_FRAMES;
use super::panels::{Panel, Panels};
use super::screen::PlayScreen;
use super::{PlayConfig, PlayOptions, seed_from_time};

/// 右のカード情報の欄に出すカード。
#[derive(Clone, Debug)]
pub(super) struct InfoCard {
    pub(super) image_key: Option<String>,
    pub(super) info: cardsim_app::CardInfo,
}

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

/// ウィンドウごとに保持する対戦画面の状態。
pub struct PlayView {
    pub(super) cards: Arc<Cards>,
    pub(super) decks: Vec<StoredDeck>,
    pub(super) config: PlayConfig,
    pub(super) session: Option<Session>,
    /// 相手のCPU。手を選んでいる間は別のスレッドが持つので `None`。
    pub(super) opponent: Option<Opponent>,
    pub(super) thinking: bool,
    /// 対局ごとに増やす世代番号。過去の対局の計算結果を破棄するために使う。
    pub(super) generation: u64,
    pub(super) selection: SelectionState,
    pub(super) show_hidden: bool,
    /// 対局の開始画面に表示する通知（デッキの誤りなど）。
    pub(super) setup_notice: Option<Notice>,
    /// カード画像。描画はここから状態を読むだけ。
    pub(super) art: ArtStore,
    pub(super) user_db: PathBuf,
    pub(super) focus: FocusHandle,
    pub(super) log_scroll: ScrollHandle,
    pub(super) follow: u8,
    /// 前のフレームのウィンドウの大きさ。変わったらログを画面の手まで動かし直す。
    pub(super) viewport: Option<Size<Pixels>>,
    pub(super) metrics: Rc<RefCell<Metrics>>,
    /// ドラッグ中の絵を毎フレーム描き直すか。`gui-ctl drag` の `interval_ms` が0の間だけ真。
    pub(super) drag_frames: Rc<Cell<bool>>,
    /// まだ描画していない入力の種類と時刻。
    pub(super) pending_input: Option<(&'static str, &'static str, Instant)>,
    /// `render` を実行した回数。`gui-ctl` は `frames` として報告する。
    pub renders: usize,
    /// 表示データを作り直すきっかけの版。`changed_screen` と `cx.notify()` の購読が進める。
    revision: u64,
    /// `revision` のときに作った表示データ。点滅だけのフレームでは作り直さない。
    pub(super) screen_data: Option<Rc<PlayScreen>>,
    /// 表示データを作ったときの `revision`。`None` ならまだ作っていない。
    screen_revision: Option<u64>,
    /// キャッシュする子のビュー（欄と場の段）。
    pub(super) panels: Panels,
    /// 自分の `cx.notify()` を数える購読。
    observed: Option<Subscription>,
    /// 左のタブ（画面のタブの番号）。
    pub(super) left_tab: usize,
    /// 右のカード情報の欄のカード。最後にクリックしたカードを表示し続ける。
    pub(super) info_card: Option<InfoCard>,
    /// 開いているメニューの番号（メニューバーの見出しの添え字）とメニューのエンティティ。
    pub(super) menu_open: Option<usize>,
    pub(super) menu_popup: Option<Entity<PopupMenu>>,
    pub(super) menu_dismiss: Option<Subscription>,
    /// 画面の文言の言語。
    pub(super) labels: Labels,
    /// ファイルから読んだ設定。メニューで選んだテーマだけを書き換えて保存する。
    pub(super) saved: Settings,
    /// 起動の引数を重ねた、いまの設定。表示に使う。
    pub(super) settings: Settings,
    pub(super) settings_path: Option<PathBuf>,
}

impl PlayView {
    pub fn new(
        cards: Arc<Cards>,
        options: PlayOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let session = options.initial_session;
        let opponent = session
            .as_ref()
            .map(|_| Opponent::new(options.config.agent, options.config.seed ^ AGENT_SEED_SALT));
        let mut view = Self {
            cards,
            decks: options.decks,
            config: options.config,
            session,
            opponent,
            thinking: false,
            generation: 0,
            selection: SelectionState::default(),
            show_hidden: options.show_hidden,
            setup_notice: None,
            art: ArtStore::new(options.images_dir),
            user_db: options.user_db,
            focus,
            log_scroll: ScrollHandle::new(),
            follow: 0,
            viewport: None,
            metrics: Rc::default(),
            drag_frames: Rc::default(),
            pending_input: None,
            renders: 0,
            revision: 0,
            screen_data: None,
            screen_revision: None,
            panels: Panels::new(cx),
            observed: None,
            left_tab: 0,
            info_card: None,
            menu_open: None,
            menu_popup: None,
            menu_dismiss: None,
            labels: Labels::new(options.settings.lang),
            saved: options.saved_settings,
            settings: options.settings,
            settings_path: options.settings_path,
        };
        if view.session.is_some() {
            // 両デッキの絵を描く前に読み始める。
            view.prefetch_decks(cx);
            // 記録から始めた盤面がCPUの手番なら、その手をすぐに選ばせる。
            view.changed(cx);
        }
        view.observed = Some(cx.observe_self(|this, _| this.revision += 1));
        view
    }

    pub fn open(
        cards: Arc<Cards>,
        options: PlayOptions,
        cx: &mut App,
    ) -> gpui_kit::Result<(AnyWindowHandle, Entity<Self>)> {
        let (width, height) = crate::WINDOW_SIZE;
        let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
        let title = options.title.clone();
        let focus = options.focus;
        let show = options.show;
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui_kit::TitlebarOptions {
                    title: Some(title.into()),
                    ..Default::default()
                }),
                focus,
                show,
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| PlayView::new(cards, options, window, cx)),
        )
    }

    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    pub fn cards(&self) -> &Cards {
        &self.cards
    }

    pub fn art(&self) -> &ArtStore {
        &self.art
    }

    /// 両デッキのカード画像の読み込みを始める。
    /// セットを受け取る所から呼ぶ。
    /// 横長の領域（`Wide`）は超進化のカードが出たときに、描く前の頼みで読む。
    fn prefetch_decks(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let keys = self.cards.deck_art_keys(session);
        let wanted: Vec<(String, ArtSize)> =
            keys.into_iter().map(|key| (key, ArtSize::Card)).collect();
        self.art.request(&wanted, cx);
    }

    /// 絵の読み込みの結果を書き込んで描き直す。
    pub(crate) fn art_loaded(
        &mut self,
        key: &str,
        size: ArtSize,
        image: Option<Arc<RenderImage>>,
        cx: &mut Context<Self>,
    ) {
        self.art.loaded(key, size, image);
        self.changed_screen(cx);
    }

    pub fn config(&self) -> &PlayConfig {
        &self.config
    }

    pub fn thinking(&self) -> bool {
        self.thinking
    }

    pub fn show_hidden(&self) -> bool {
        self.show_hidden
    }

    /// 開いているメニューの番号（メニューバーの見出しの添え字）。閉じていれば `None`。
    pub fn menu_open(&self) -> Option<usize> {
        self.menu_open
    }

    /// 行動一覧でマウスを置いている行動の種類。置いていなければ `None`。
    pub fn hovered_action(&self) -> Option<&'static str> {
        self.selection.hovered.map(action_kind)
    }

    /// いまのテーマ。
    pub fn theme(&self) -> Theme {
        self.settings.theme
    }

    pub fn labels(&self) -> Labels {
        self.labels
    }

    /// 右のカード情報の欄に出しているカードの名前。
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
        let session = self.session.as_ref()?;
        Some(PlayScreen::build(
            &self.cards,
            session,
            &self.selection,
            self.thinking,
            self.show_hidden,
            self.labels,
        ))
    }

    /// 表示データを通知の版に合わせて作り直す。
    /// 作り直したらキャッシュする全部の子のビューへ通知する。
    /// 点滅が祖先として汚しただけのフレームでは、版が変わらないので作り直さない。
    pub(super) fn refresh_screen(&mut self, cx: &mut Context<Self>) {
        if self.screen_revision == Some(self.revision) {
            return;
        }
        if let Some(session) = self.session.as_ref() {
            let screen = PlayScreen::build(
                &self.cards,
                session,
                &self.selection,
                self.thinking,
                self.show_hidden,
                self.labels,
            );
            self.metrics.borrow_mut().screen_builds += 1;
            self.screen_data = Some(Rc::new(screen));
        } else {
            self.screen_data = None;
        }
        self.screen_revision = Some(self.revision);
        for panel in self.panels.all() {
            panel.update(cx, |_, cx| Context::notify(cx));
        }
    }

    pub fn set_config(&mut self, config: PlayConfig, cx: &mut Context<Self>) {
        self.config = config;
        self.changed_screen(cx);
    }

    /// テーマを選ぶ。画面全体の色を変え、設定のファイルに保存する。
    ///
    /// 保存するのはファイルから読んだ設定のテーマだけ。
    /// 起動の引数で重ねた言語は保存しない。
    /// 表示中のテーマと同じでも、メニューで選ばれたら保存する。
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.settings.theme = theme;
        crate::set_theme(theme, cx);
        self.saved.theme = theme;
        if let Some(path) = &self.settings_path
            && let Err(error) = self.saved.save(path)
        {
            self.setup_notice = Some(Notice::SettingsSaveFailed { error });
        }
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
        let rejections = self
            .cards
            .deck_rejections([(&first.file, first.name()), (&second.file, second.name())]);
        if !rejections.is_empty() {
            self.setup_notice = Some(Notice::DeckRejected {
                problems: rejections,
            });
            self.changed_screen(cx);
            return;
        }
        let humans = config.humans.seats();
        let agents = humans.map(|human| if human { "human" } else { config.agent.name() });
        let session = self
            .cards
            .deck_setup(
                config.seed,
                [(&first.file, first.name()), (&second.file, second.name())],
                agents,
            )
            .and_then(|setup| {
                Session::start(&self.cards, setup).map_err(|error| format!("{error:?}"))
            });
        match session {
            Ok(session) => {
                self.session = Some(session);
                self.opponent = Some(Opponent::new(config.agent, config.seed ^ AGENT_SEED_SALT));
                self.thinking = false;
                self.generation += 1;
                self.selection = SelectionState::default();
                self.setup_notice = None;
                self.input("start");
                self.prefetch_decks(cx);
                self.changed(cx);
            }
            Err(error) => {
                self.setup_notice = Some(Notice::SetupFailed { error });
                self.changed_screen(cx);
            }
        }
    }

    /// 対局の開始画面へ戻る。CPUが計算中の手は破棄する。開いていた記録の題名も戻す。
    pub fn new_game(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.set_window_title(self.labels.play_title());
        self.session = None;
        self.opponent = None;
        self.thinking = false;
        self.generation += 1;
        self.selection = SelectionState::default();
        self.changed_screen(cx);
    }

    pub fn set_show_hidden(&mut self, show_hidden: bool, cx: &mut Context<Self>) {
        self.show_hidden = show_hidden;
        // 右の欄に、伏せた手札のカードを残さない。
        if !show_hidden {
            self.info_card = None;
        }
        self.changed_screen(cx);
    }

    /// 再生の操作。表示位置だけを動かす。最後の手へ戻ると、相手の手番ならCPUが続ける。
    pub(super) fn navigate(&mut self, to: Nav, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        // 前後は表示上の手だけを動かす。
        // 端は履歴の端へ移る（末尾が隠した手でも対局を続けられる） [rule:extra-pp.arm-hidden]。
        let step = match to {
            Nav::First => Some(0),
            Nav::Previous => self
                .screen_data
                .as_ref()
                .and_then(|screen| screen.timeline.previous_step()),
            Nav::Next => self
                .screen_data
                .as_ref()
                .and_then(|screen| screen.timeline.next_step()),
            Nav::Last => Some(session.len().saturating_sub(1)),
        };
        if let Some(step) = step {
            session.goto(step);
        }
        self.selection = SelectionState::default();
        self.changed(cx);
    }

    /// ログの行の操作。手 `index` を出す（0は開始時の盤面）。その手が無ければ `false`。
    pub fn go_to(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        let moved = session.goto(index);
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

    /// 盤面のクリックを処理する。
    /// 対象の選択、マリガンの交換指定、選択済みカードの着手、カードの選択を行う。
    /// 対応する手が無ければ、選べないカードとリーダーでは選択を変えず、場の行の空いた所では解除する。
    pub fn press_zone(&mut self, zone: Zone, cx: &mut Context<Self>) {
        let started = Instant::now();
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let interaction = self.cards.interaction(session);
        if let Some(seat) = interaction.mulligan_seat() {
            if let Place::Hand(slot) = zone.place
                && zone.seat == seat
            {
                session.toggle_mulligan_swap(slot);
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
        match (button, action) {
            (GameButton::DisarmExtraPp, _) => {
                if let Some(session) = self.session.as_mut()
                    && session.disarm_extra_pp()
                {
                    self.pending_input = Some(("other", "click", started));
                    self.changed(cx);
                }
            }
            (_, Some(action)) => self.apply(action, "click", started, cx),
            (_, None) => {}
        }
    }

    /// 選択したカードの行動一覧から指定された行動を適用する。
    pub fn press_action(&mut self, action: Action, cx: &mut Context<Self>) {
        self.apply(action, "click", Instant::now(), cx);
    }

    /// `from` のカードを `onto` にドロップする。対応する合法手がなければ何もしない。
    pub fn dropped(&mut self, from: Zone, onto: Zone, cx: &mut Context<Self>) {
        let started = Instant::now();
        self.selection.dragging = None;
        let Some(session) = self.session.as_ref() else {
            return;
        };
        match self.cards.interaction(session).drop_action(from, onto) {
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

    /// `action` を履歴の末尾に適用する。`Interaction` が出した行動だけを渡す。
    fn apply(
        &mut self,
        action: Action,
        via: &'static str,
        started: Instant,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        if session.apply(&self.cards, action) {
            self.selection = SelectionState::default();
            self.pending_input = Some((action_kind(action), via, started));
            self.changed(cx);
        }
    }

    /// 対局を記録に保存する。読むだけの対局は保存しない。
    pub fn save(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self
            .session
            .as_mut()
            .filter(|session| !session.is_read_only())
        else {
            return;
        };
        let db = self.user_db.clone();
        let cards = &self.cards;
        if let Err(error) =
            UserStore::open(&db).and_then(|mut store| session.save_record(cards, &mut store))
        {
            session.set_notice(Notice::RecordSaveFailed { error });
        }
        self.changed_screen(cx);
    }

    /// 表示している盤面から、新しい乱数で続ける。seed は時刻から作る [arch:record.branch]。
    pub(super) fn resume_from_here(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        if !session.resume(seed_from_time()) {
            return;
        }
        self.selection = SelectionState::default();
        self.changed(cx);
    }

    /// メニューの「ターン終了」。ターン終了が合法手に含まれる場合だけ適用する。
    pub(super) fn end_turn(&mut self, cx: &mut Context<Self>) {
        let legal = self.session.as_ref().is_some_and(|session| {
            self.cards
                .interaction(session)
                .buttons()
                .iter()
                .any(|(_, action)| *action == Some(Action::EndTurn))
        });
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

impl PlayView {
    /// メニュー `index` を開く。開いていれば閉じる。
    pub(super) fn toggle_menu(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.menu_open == Some(index) {
            self.close_menu(window, cx);
        } else {
            self.open_menu(index, window, cx);
        }
    }

    /// メニュー `index` を開き、中身にフォーカスを移す（↑↓とEnterで選べる）。
    /// 選んだ項目のアクションを画面のルート要素へ送る。
    /// キーバインドはショートカットの表示にも使う。
    pub(super) fn open_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.focus.clone();
        let show_hidden = self.show_hidden;
        let labels = self.labels;
        let theme = self.settings.theme;
        // 表示している盤面から続けられるか。最新の盤面と、読むだけの対局では続けられない。
        let branchable = self
            .session
            .as_ref()
            .is_some_and(|session| !session.at_latest() && !session.is_read_only());
        let popup = PopupMenu::build(window, cx, move |menu, _, _| {
            let menu = menu.action_context(focus).min_w(px(240.));
            match index {
                0 => menu
                    .menu(labels.menu_new_game(), Box::new(NewGame))
                    .menu(labels.menu_save_record(), Box::new(SaveRecord))
                    .separator()
                    .menu(labels.menu_quit(), Box::new(Quit)),
                1 => menu
                    .menu_with_disabled(
                        labels.menu_resume_from_here(),
                        Box::new(ResumeFromHere),
                        !branchable,
                    )
                    .separator()
                    .menu(labels.menu_end_turn(), Box::new(EndTurn))
                    .menu(labels.menu_cancel_selection(), Box::new(CancelSelection)),
                2 => menu
                    .menu_with_check(
                        labels.menu_show_hidden(),
                        show_hidden,
                        Box::new(ToggleHidden),
                    )
                    .separator()
                    .menu_with_check(
                        labels.theme_light(),
                        theme == Theme::Light,
                        Box::new(ThemeLight),
                    )
                    .menu_with_check(
                        labels.theme_dark(),
                        theme == Theme::Dark,
                        Box::new(ThemeDark),
                    ),
                _ => menu.menu(labels.menu_about(), Box::new(About)),
            }
        });
        self.menu_dismiss = Some(cx.subscribe_in(
            &popup,
            window,
            |this, _, _: &DismissEvent, window, cx| this.close_menu(window, cx),
        ));
        window.focus(&popup.focus_handle(cx), cx);
        self.menu_open = Some(index);
        self.menu_popup = Some(popup);
        self.changed_screen(cx);
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu_open = None;
        self.menu_popup = None;
        self.menu_dismiss = None;
        window.focus(&self.focus, cx);
        self.changed_screen(cx);
    }

    pub(super) fn about(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = self.session.as_mut() {
            session.set_notice(Notice::About {
                version: env!("CARGO_PKG_VERSION").to_string(),
            });
            self.changed_screen(cx);
        }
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
