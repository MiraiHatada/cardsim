//! 記録の画面の状態と操作。
//!
//! 一覧は `cardsim-app` の [`RecordLibrary`] で読み、選んでいる記録は行の位置ではなく `RecordId` で覚える。
//! 開くのは [`cardsim_app::open_record`] で、成功したら枠の `Shared::requests` に預ける。

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use cardsim_app::{
    Cards, Labels, RecordChoices, RecordId, RecordLibrary, ScreenName, UserStore,
    import_kamo_files, open_record,
};
use cardsim_gui_frame::{Front, RecordNames, Request, Requests, Shared};
use gpui_kit::base::ScrollbarHandle as _;
use gpui_kit::component::table::{TableEvent, TableState};
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, PathPromptOptions, Subscription,
    Window,
};

use crate::columns::Column;
use crate::edit::{MemoField, NameField, NewPlayerField, TagField};
use crate::screen::RecordsScreen;
use crate::table::RecordsTable;

/// 選んだ行を一覧の見える所へ動かすフレーム数。表のスクロールは次のフレームで効く。
const FOLLOW_FRAMES: u8 = 3;

/// 帯の1行。何に失敗したかと、その理由を別に持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BandLine {
    /// 何に失敗したか。太字で出す。
    pub what: String,
    /// 理由。空なら出さない。
    pub why: String,
}

impl BandLine {
    /// 何に失敗したかと理由から作る。
    pub fn new(what: impl Into<String>, why: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            why: why.into(),
        }
    }
}

/// 誤りを出す帯。ツールバーと一覧の間に出す。
///
/// 一覧を読めなかった帯は閉じられず、読めるまで消えない（これは画面の `read_error` が持つ）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Band {
    /// 並べる行。
    pub lines: Vec<BandLine>,
}

impl Band {
    /// 読み上げに使う文。行ごとに、何に失敗したかと理由をつなぐ。
    pub fn texts(&self, labels: Labels) -> Vec<String> {
        line_texts(&self.lines, labels)
    }
}

/// 帯の行ごとの読み上げの文。一覧を読めない帯は `Band` を持たないので、行から作る。
pub(crate) fn line_texts(lines: &[BandLine], labels: Labels) -> Vec<String> {
    lines
        .iter()
        .map(|line| labels.band_line(&line.what, &line.why))
        .collect()
}

/// 記録の画面の状態。
pub struct RecordsView {
    /// 利用者のDBの場所。
    pub(super) user_db: PathBuf,
    /// 最新のカードデータ。記録を開くときに、その記録の環境へ選び直す。
    cards: Arc<Cards>,
    /// 画面から別の画面への頼み。
    requests: Entity<Requests>,
    /// 前にある画面。前に出たときに読み直す。
    front: Entity<Front>,
    /// 画面の文言の言語。
    pub(super) labels: Labels,
    /// 一覧。読めなかった理由も持つ。
    pub(super) library: RecordLibrary,
    /// 選んでいる記録。行の位置ではなくIDで覚える。
    pub(super) selected: Option<RecordId>,
    /// 開けない・取り込めない・保存できないときの帯。
    pub(super) band: Option<Band>,
    /// 直前に取り込んだ結果。
    import_result: Option<String>,
    /// 一覧の表。スクロールの位置・列の幅・選んだ行を持つ。
    table: Entity<TableState<RecordsTable>>,
    /// 向きごとにスクロールバーを出すか。表の大きさは描いた後に決まるので、次のフレームで合わせる。
    scrollbars: (bool, bool),
    /// 選んだ行を一覧の見える所へ動かす残りのフレーム数。
    follow: u8,
    /// 表の選択の知らせ。
    _table_events: Subscription,
    /// 共有の状態の見張り（設定と、前にある画面）。
    _shared_observed: [Subscription; 2],
    /// アプリを終えるときに、書いている途中の名前とメモを保存する。
    _quit: Subscription,
    /// 自分の `cx.notify()` を数える購読。
    observed: Option<Subscription>,
    /// 表示データを作り直すきっかけの版。
    revision: u64,
    /// `revision` のときに作った表示データ。
    screen_data: Option<Rc<RecordsScreen>>,
    /// 表示データを作ったときの `revision`。
    screen_revision: Option<u64>,
    /// 記録の名前が変わったことの知らせ。
    pub(super) record_names: Entity<RecordNames>,
    /// 詳細の欄のフォーカス。入力欄のEscを詳細の欄で受ける。
    pub(super) detail_focus: FocusHandle,
    /// 名前の入力欄。編集を始めた記録のIDを持つ。
    pub(super) name_field: Option<NameField>,
    /// メモの入力欄。編集を始めた記録のIDを持つ。
    pub(super) memo_field: Option<MemoField>,
    /// タグを足す入力欄。
    pub(super) tag_field: Option<TagField>,
    /// 新しいプレイヤーの名前の入力欄（先攻・後攻の順）。
    pub(super) new_player_fields: [Option<NewPlayerField>; 2],
    /// 選んだ記録の選択肢。
    pub(super) choices: Option<RecordChoices>,
    /// 選択肢を読んだ記録と、そのときの一覧の版。
    pub(super) choices_key: Option<(RecordId, u64)>,
    /// 一覧を読み直すたびに進める版。選択肢を読み直すきっかけ。
    pub(super) list_revision: u64,
}

impl RecordsView {
    pub fn new(shared: Shared, window: &mut gpui_kit::Window, cx: &mut Context<Self>) -> Self {
        let library = RecordLibrary::read(&shared.user_db);
        let labels = shared.labels;
        let screen = Rc::new(RecordsScreen::build(&library, None, None, None, labels));
        let table = cx.new(|cx| {
            TableState::new(RecordsTable::new(Rc::clone(&screen)), window, cx)
                .row_selectable(true)
                .col_selectable(false)
                .cell_selectable(false)
                .sortable(false)
                .col_movable(false)
                .loop_selection(false)
        });
        let table_events =
            cx.subscribe_in(&table, window, |this, _, event: &TableEvent, window, cx| {
                this.table_event(event, window, cx);
            });
        let shared_observed = [
            cx.observe(&shared.settings, |this, _, cx| this.changed_screen(cx)),
            cx.observe_in(&shared.front, window, |this, _, window, cx| {
                if this.in_front(cx) {
                    this.refresh(cx);
                } else {
                    // 画面が後ろへ回ったら、書いている途中の名前とメモを保存する。
                    this.commit_detail(window, cx);
                }
            }),
        ];
        let quit = cx.on_app_quit(|this, cx| {
            // 終えるときはウィンドウが無く、変換中の範囲を読めないので、メモは最後に覚えた確定した文字を書く。
            this.commit_name(cx);
            this.save_memo_committed(cx);
            std::future::ready(())
        });
        let mut view = Self {
            user_db: shared.user_db,
            cards: shared.cards,
            requests: shared.requests,
            front: shared.front,
            labels,
            library,
            selected: None,
            band: None,
            import_result: None,
            table,
            scrollbars: (false, false),
            follow: 0,
            _table_events: table_events,
            _shared_observed: shared_observed,
            _quit: quit,
            observed: None,
            revision: 0,
            screen_data: Some(screen),
            screen_revision: Some(0),
            record_names: shared.record_names,
            detail_focus: cx.focus_handle(),
            name_field: None,
            memo_field: None,
            tag_field: None,
            new_player_fields: [None, None],
            choices: None,
            choices_key: None,
            list_revision: 0,
        };
        view.observed = Some(cx.observe_self(|this, _| this.revision += 1));
        view
    }

    /// 表示データ。テストと `gui-ctl state` が読む。
    pub fn screen(&self) -> RecordsScreen {
        RecordsScreen::build(
            &self.library,
            self.selected,
            self.band.clone(),
            self.import_result.clone(),
            self.labels,
        )
    }

    /// 列の安定した名前と、今の幅（並びの順）。
    pub fn columns(&self, cx: &App) -> Vec<(&'static str, f32)> {
        let table = self.table.read(cx);
        Column::ALL
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let width = table
                    .col_width(index)
                    .map_or_else(|| column.width(), gpui_kit::Pixels::as_f32);
                (column.key(), width)
            })
            .collect()
    }

    /// 選んだ行を一覧の見える所へ動かす残りのフレーム数。
    pub(super) fn follow_remaining(&self) -> u8 {
        self.follow
    }

    /// 選んだ行を見える所へ動かす残りのフレーム数を1つ減らす。
    pub(super) fn advance_follow(&mut self) {
        self.follow = self.follow.saturating_sub(1);
    }

    /// 選んだ行が無いので、見える所へ動かすのをやめる。
    pub(super) fn stop_follow(&mut self) {
        self.follow = 0;
    }

    /// 選んだ行を一覧の見える所へ動かす。
    pub(super) fn scroll_to_selected(&self, index: usize, cx: &App) {
        self.table
            .read(cx)
            .vertical_scroll_handle
            .clone()
            .scroll_to_item(index, gpui_kit::ScrollStrategy::Top);
    }

    /// 画面のフォーカス。キーは表が受けるので、表のものを返す。
    pub(super) fn table_focus(&self, cx: &App) -> FocusHandle {
        self.table.read(cx).focus_handle(cx)
    }

    /// 一覧の表。
    pub(super) fn table(&self) -> &Entity<TableState<RecordsTable>> {
        &self.table
    }

    /// 向きごとに、中身が表に収まらずスクロールバーが要るか。最後に描いた大きさで比べる。
    pub(super) fn scrollbars(&self, cx: &App) -> (bool, bool) {
        let table = self.table.read(cx);
        (
            table.vertical_scroll_handle.content_size().height
                > table.vertical_scroll_handle.viewport_bounds().size.height,
            table.horizontal_scroll_handle.content_size().width
                > table.horizontal_scroll_handle.viewport_bounds().size.width,
        )
    }

    /// スクロールバーを出すかを覚える。
    pub(super) fn set_scrollbars(&mut self, scrollbars: (bool, bool)) {
        self.scrollbars = scrollbars;
    }

    /// 覚えているスクロールバーの有無。
    pub(super) fn scrollbar_visibility(&self) -> (bool, bool) {
        self.scrollbars
    }

    /// 画面の文言の言語。
    pub(super) fn labels(&self) -> Labels {
        self.labels
    }

    /// 一覧の記録の件数。
    pub(super) fn count(&self) -> usize {
        self.library.records.len()
    }

    /// 直前に取り込んだ結果。
    pub(super) fn import_result(&self) -> Option<String> {
        self.import_result.clone()
    }

    /// 一覧を読み直す。選んだ記録はIDで覚えているので、行の位置がずれても選んだまま。
    /// 無くなっていたら、選んでいない状態に戻す。
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.library = RecordLibrary::read(&self.user_db);
        self.list_revision = self.list_revision.wrapping_add(1);
        if let Some(id) = self.selected
            && !self.library.records.iter().any(|summary| summary.id == id)
        {
            self.selected = None;
            self.name_field = None;
            self.memo_field = None;
            self.tag_field = None;
            self.new_player_fields = [None, None];
        }
        self.changed_screen(cx);
    }

    /// 選んでいる記録。
    pub fn selected(&self) -> Option<RecordId> {
        self.selected
    }

    /// 選んだ記録の選択肢。読めていなければ `None`。
    pub(super) fn choices(&self) -> Option<&RecordChoices> {
        self.choices.as_ref()
    }

    /// 表示データの `index` 番目の行の記録。
    ///
    /// 表の知らせの行は、表に描いている表示データから引く。
    /// 読み直した後の一覧から引くと、保存で一覧を読み直した直後、描き直す前に届いた番号が別の記録を指しうる。
    fn display_row_id(&self, index: usize) -> Option<RecordId> {
        self.screen_data
            .as_ref()
            .and_then(|screen| screen.rows.get(index))
            .map(|row| row.id)
            .or_else(|| self.library.records.get(index).map(|summary| summary.id))
    }

    /// 1回のクリックは選ぶだけ。ダブルクリックは選んでから開く。
    ///
    /// 別の記録を選ぶ前に、書いている途中の名前とメモを、それまでの記録へ保存する。
    pub(super) fn press_row(
        &mut self,
        index: usize,
        double: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.display_row_id(index) else {
            return;
        };
        if self.selected != Some(id) {
            self.commit_detail(window, cx);
        }
        self.selected = Some(id);
        self.import_result = None;
        self.changed_screen(cx);
        if double {
            self.open_selected(cx);
        }
    }

    /// 表から届いた選択の知らせを画面へ写す。
    fn table_event(&mut self, event: &TableEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            // こちらから合わせた選択が戻ってきただけなら、取り込みの結果も消さない。
            TableEvent::SelectRow(index) => {
                if self.selected_row_index() != Some(*index) {
                    self.press_row(*index, false, window, cx);
                }
            }
            TableEvent::DoubleClickedRow(index) => self.press_row(*index, true, window, cx),
            TableEvent::ClearSelection => {
                if self.selected.take().is_some() {
                    self.import_result = None;
                    self.follow = 0;
                    self.name_field = None;
                    self.memo_field = None;
                    self.tag_field = None;
                    self.new_player_fields = [None, None];
                    self.changed_screen(cx);
                }
            }
            _ => {}
        }
    }

    /// 表が選んでいる行の番号。
    fn selected_row_index(&self) -> Option<usize> {
        self.screen_data.as_ref().and_then(|screen| screen.selected)
    }

    /// 選んだ記録を盤面検証で開き、枠に預ける。
    /// 開けなければ画面を移さず、帯に理由を出す。
    pub fn open_selected(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected else {
            return;
        };
        self.import_result = None;
        let title = self.labels.record_title(&id.to_string());
        match open_record(&self.cards, &self.user_db, id) {
            Ok((game, name)) => {
                self.band = None;
                self.requests.update(cx, |requests, cx| {
                    requests.put(Request::OpenMatch { game, title, name }, cx);
                });
            }
            Err(error) => {
                // 名前のある記録は名前で言う。一覧の行と同じ呼び方にする。
                let named = self
                    .library
                    .records
                    .iter()
                    .find(|summary| summary.id == id)
                    .and_then(|summary| summary.name.clone());
                let what = self
                    .labels
                    .record_open_failed(named.as_deref().unwrap_or(&title));
                self.band = Some(Band {
                    lines: vec![BandLine::new(what, error)],
                });
                // 帯の分だけ一覧が縮むので、選んだ行をもう一度見える所へ動かす。
                self.follow = FOLLOW_FRAMES;
            }
        }
        // 開けたら盤面検証へ移る。この画面も描き直して、前の帯を消す。
        self.changed_screen(cx);
    }

    /// `.kamo` をいくつも取り込む。1つが失敗しても残りを続ける。
    ///
    /// 入れた記録が1つだけなら、その行を選ぶ。
    pub fn import_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let before: Vec<RecordId> = self
            .library
            .records
            .iter()
            .map(|summary| summary.id)
            .collect();
        let report = match UserStore::open(&self.user_db) {
            Ok(mut store) => import_kamo_files(&mut store, paths),
            Err(error) => {
                self.band = Some(Band {
                    lines: vec![BandLine::new(self.labels.import_unavailable(), error)],
                });
                self.changed_screen(cx);
                return;
            }
        };
        self.import_result = Some(self.labels.import_status(
            report.records,
            report.guesses,
            report.existing,
        ))
        .filter(|text| !text.is_empty());
        self.refresh(cx);
        if report.records == 1 {
            let fresh: Vec<RecordId> = self
                .library
                .records
                .iter()
                .map(|summary| summary.id)
                .filter(|id| !before.contains(id))
                .collect();
            if let [id] = fresh.as_slice() {
                self.selected = Some(*id);
            }
        }
        self.band = if report.failures.is_empty() {
            None
        } else {
            let mut lines: Vec<BandLine> = report
                .failures
                .iter()
                .take(3)
                .map(|failure| {
                    BandLine::new(
                        self.labels.import_file_failed(&file_name(&failure.path)),
                        self.labels.import_reason(&failure.error),
                    )
                })
                .collect();
            if let Some(more) = report.failures.len().checked_sub(3)
                && more > 0
            {
                lines.push(BandLine::new(self.labels.import_more(more), ""));
            }
            Some(Band { lines })
        };
        self.changed_screen(cx);
    }

    /// ファイルを選ばせ、選ばれた `.kamo` を取り込む。やめたら何もしない。
    ///
    /// OSのダイアログを出すので、`gui-ctl` からは押さない。
    pub(super) fn pick_and_import(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(self.labels.import_kamo().into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let chosen = receiver.await;
            this.update(cx, |this, cx| {
                if let Ok(Ok(Some(paths))) = chosen {
                    this.import_paths(&paths, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// 帯を閉じる。一覧を読めない帯は画面の `read_error` が持つので、ここでは消せない。
    pub(super) fn close_band(&mut self, cx: &mut Context<Self>) {
        if self.band.take().is_some() {
            self.changed_screen(cx);
        }
    }

    /// この画面が前にあるか。
    fn in_front(&self, cx: &App) -> bool {
        self.front.read(cx).screen() == ScreenName::Records
    }

    /// 画面の状態が変わったことを伝え、次の `render` で表示データを作り直させる。
    pub(super) fn changed_screen(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        cx.notify();
    }

    /// 表示データを通知の版に合わせて作り直し、表の行と選択を合わせる。
    /// 選んだ行が変わっていたら、見える所へ動かす。
    pub(super) fn refresh_screen(&mut self, cx: &mut Context<Self>) {
        if self.screen_revision == Some(self.revision) {
            return;
        }
        let previous = self.screen_data.as_ref().and_then(|screen| screen.selected);
        let screen = Rc::new(self.screen());
        if screen.selected.is_some() && screen.selected != previous {
            self.follow = FOLLOW_FRAMES;
        }
        self.screen_data = Some(Rc::clone(&screen));
        self.screen_revision = Some(self.revision);
        self.table.update(cx, |table, cx| {
            table.delegate_mut().set_screen(Rc::clone(&screen));
            cx.notify();
        });
        self.select_in_table(cx);
    }

    /// 表の選んだ行を、画面が選んでいる記録に合わせる。
    fn select_in_table(&mut self, cx: &mut Context<Self>) {
        let wanted = self.screen_data.as_ref().and_then(|screen| screen.selected);
        self.table.update(cx, |table, cx| {
            if table.selected_row() == wanted {
                return;
            }
            match wanted {
                Some(index) => table.set_selected_row(index, cx),
                None => table.clear_selection(cx),
            }
        });
    }

    /// 今の `revision` の表示データ。
    pub(super) fn screen_data(&self) -> Option<&Rc<RecordsScreen>> {
        self.screen_data.as_ref()
    }
}

/// 取り込めなかったファイルの表示名。
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
