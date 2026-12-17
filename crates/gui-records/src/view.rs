//! 記録の画面の状態と操作。
//!
//! 一覧は `cardsim-app` の [`RecordLibrary`] で読み、選んでいる記録は行の位置ではなく `RecordId` で覚える。
//! 開くのは [`cardsim_app::open_record`] で、成功したら枠の `Shared::requests` に預ける。

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use cardsim_app::{
    Cards, Labels, RecordChoices, RecordFilter, RecordFilterChoices, RecordId, RecordLibrary,
    ScreenName, open_record,
};
use cardsim_gui_frame::{Front, RecordNames, Request, Requests, SettingsStore, Shared};
use gpui_kit::base::ScrollbarHandle as _;
use gpui_kit::component::table::{TableEvent, TableState};
use gpui_kit::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, Subscription};

use crate::batch::BulkTagField;
use crate::columns::Column;
use crate::edit::{MemoField, NameField, NewPlayerField, TagField};
use crate::filtering::now_seconds;
use crate::screen::{RecordsScreen, Selection};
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
    /// 設定。列の幅と、絞り込みの欄を開いているかを読み、保存する。
    pub(super) settings: Entity<SettingsStore>,
    /// 前にある画面。前に出たときに読み直す。
    front: Entity<Front>,
    /// 画面の文言の言語。
    pub(super) labels: Labels,
    /// 一覧。読めなかった理由も持つ。
    pub(super) library: RecordLibrary,
    /// 選んでいる記録。行の位置ではなくIDで覚える。
    pub(super) selected: BTreeSet<RecordId>,
    /// Shift＋クリックとShift＋↑↓で広げる範囲の起点。無ければ `None`。Ctrl＋クリックで外した記録を指すこともある。
    pub(super) anchor: Option<RecordId>,
    /// 最後にクリック・キーで動かした行（動く端）。選択の範囲の端と、↑↓が動き出す行。
    pub(super) cursor: Option<RecordId>,
    /// 開けない・取り込めない・保存できない・書き出せないときの帯。
    pub(super) band: Option<Band>,
    /// 直前に取り込んだ結果。
    pub(super) import_result: Option<String>,
    /// 直前に書き出した結果。
    pub(super) export_result: Option<String>,
    /// 直前にごみ箱へ入れた結果。
    pub(super) trash_result: Option<String>,
    /// ごみ箱のダイアログを開いているか。
    pub(super) trash_open: bool,
    /// ごみ箱の記録。ダイアログを開いたときと、記録を戻したり消したりしたときに読み直す。
    pub(super) trash_library: RecordLibrary,
    /// ごみ箱のダイアログで選んでいる記録。
    pub(super) trash_selected: Option<RecordId>,
    /// ごみ箱のダイアログの操作の誤り。
    pub(super) trash_band: Option<Band>,
    /// 直前にごみ箱へ入れたひとまとまり。ダイアログで戻すか消したら捨てる。
    pub(super) undo_trash: Option<Vec<RecordId>>,
    /// ごみ箱のダイアログのルートのフォーカス。
    pub(super) trash_focus: FocusHandle,
    /// 確認の問いを出している間の操作。
    pub(super) trash_pending: Option<crate::trash::TrashPending>,
    /// 一覧の表。スクロールの位置・列の幅・選んだ行を持つ。
    pub(super) table: Entity<TableState<RecordsTable>>,
    /// 向きごとにスクロールバーを出すか。表の大きさは描いた後に決まるので、次のフレームで合わせる。
    scrollbars: (bool, bool),
    /// 選んだ行を一覧の見える所へ動かす残りのフレーム数。
    pub(super) follow: u8,
    /// 真なら、次に表から届く選択の知らせを捨てる。画面から表の選択を合わせるときと、Ctrl＋クリックのときに立てる。
    pub(super) ignore_table_selection: bool,
    /// 真なら、次に表から届くダブルクリックの知らせを捨てる。修飾キーつきの2回目のクリックで立てる。
    pub(super) ignore_double_click: bool,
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
    /// まとめて直す欄でタグを足す入力欄。
    pub(super) bulk_tag_field: Option<BulkTagField>,
    /// 新しいプレイヤーの名前の入力欄（先攻・後攻の順）。
    pub(super) new_player_fields: [Option<NewPlayerField>; 2],
    /// 選んだ記録の選択肢。
    pub(super) choices: Option<RecordChoices>,
    /// 選択肢を読んだ記録（2件以上なら `None`）と、そのときの一覧の版。
    pub(super) choices_key: Option<(Option<RecordId>, u64)>,
    /// 一覧を読み直すたびに進める版。選択肢を読み直すきっかけ。
    pub(super) list_revision: u64,
    /// 絞り込みの条件。画面を移って戻っても残り、アプリを閉じると消える（保存しない）。
    pub(super) filter: RecordFilter,
    /// 絞り込みの欄の選択肢。絞り込む前の全部の記録から作る。
    pub(super) filter_choices: RecordFilterChoices,
}

impl RecordsView {
    pub fn new(shared: Shared, window: &mut gpui_kit::Window, cx: &mut Context<Self>) -> Self {
        let library = RecordLibrary::read(&shared.user_db, &cardsim_app::builtin_archetypes());
        let labels = shared.labels;
        let filter = RecordFilter::default();
        let filter_choices = RecordFilterChoices::of(&library.records);
        let open = shared.settings.read(cx).record_filter_open();
        let screen = Rc::new(RecordsScreen::build(
            &library,
            &crate::screen::ScreenState {
                filter: &filter,
                choices: &filter_choices,
                records: None,
                open,
                now: now_seconds(),
                selection: Selection {
                    ids: &BTreeSet::new(),
                    anchor: None,
                    cursor: None,
                },
                band: None,
                import_result: None,
                trash_result: None,
                export_result: None,
            },
            labels,
        ));
        // 保存した列の幅を、起動のときの列に当てる。
        let widths = Column::applied_widths(shared.settings.read(cx).column_widths());
        // 表は範囲の選択も足し引きもできないので、修飾キーつきのクリックは行の要素から画面へ送る。
        let view = cx.entity().downgrade();
        let press: crate::table::RowClickHandler =
            Rc::new(move |index, click, double, window, cx| {
                view.update(cx, |this, cx| {
                    this.ignore_double_click = double;
                    this.press_row_with(index, click, window, cx);
                })
                .ok();
            });
        let table = cx.new(|cx| {
            TableState::new(
                RecordsTable::new(Rc::clone(&screen), widths, press),
                window,
                cx,
            )
            .row_selectable(true)
            .col_selectable(false)
            .cell_selectable(false)
            .sortable(false)
            .col_movable(false)
            .loop_selection(false)
            .select_on_modifier_click(false)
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
                    // ごみ箱のダイアログは閉じる。開いたままだと、戻ったときに後ろの一覧を押せない。
                    this.commit_detail(window, cx);
                    this.dismiss_trash();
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
            settings: shared.settings,
            front: shared.front,
            labels,
            library,
            selected: BTreeSet::new(),
            anchor: None,
            cursor: None,
            band: None,
            import_result: None,
            export_result: None,
            trash_result: None,
            trash_open: false,
            trash_library: RecordLibrary::default(),
            trash_selected: None,
            trash_band: None,
            undo_trash: None,
            trash_focus: cx.focus_handle(),
            trash_pending: None,
            table,
            scrollbars: (false, false),
            follow: 0,
            ignore_table_selection: false,
            ignore_double_click: false,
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
            bulk_tag_field: None,
            new_player_fields: [None, None],
            choices: None,
            choices_key: None,
            list_revision: 0,
            filter,
            filter_choices,
        };
        view.observed = Some(cx.observe_self(|this, _| this.revision += 1));
        view
    }

    /// 表示データ。テストと `gui-ctl state` が読む。
    pub fn screen(&self, cx: &App) -> RecordsScreen {
        let mut screen = RecordsScreen::build(
            &self.library,
            &crate::screen::ScreenState {
                filter: &self.filter,
                choices: &self.filter_choices,
                records: self.choices.as_ref(),
                open: self.filter_open(cx),
                now: now_seconds(),
                selection: Selection {
                    ids: &self.selected,
                    anchor: self.anchor,
                    cursor: self.cursor,
                },
                band: self.band.clone(),
                import_result: self.import_result.clone(),
                trash_result: self.trash_result.clone(),
                export_result: self.export_result.clone(),
            },
            self.labels,
        );
        if self.trash_open {
            screen.trash = Some(crate::screen::TrashPanel::of(
                &self.trash_library,
                self.trash_selected,
                self.trash_band.clone(),
                self.labels,
            ));
        }
        screen
    }

    /// 選んだ行を一覧の見える所へ動かす残りのフレーム数。
    pub(super) fn follow_remaining(&self) -> u8 {
        self.follow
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

    /// 直前に書き出した結果。
    pub(super) fn export_result(&self) -> Option<String> {
        self.export_result.clone()
    }

    /// 直前にごみ箱へ入れた結果。
    pub(super) fn trash_result(&self) -> Option<String> {
        self.trash_result.clone()
    }

    /// 直前にごみ箱へ入れたひとまとまりを戻せるか。
    pub(super) fn can_undo(&self) -> bool {
        self.undo_trash.is_some()
    }

    /// 選んでいる記録の数。
    pub(super) fn selection_len(&self) -> usize {
        self.selected.len()
    }

    /// 一覧を読み直す。選んだ記録はIDで覚えているので、行の位置がずれても選んだまま。
    /// 無くなるか条件に適合しなくなっていたら、選択から落とす。
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.library = RecordLibrary::read(&self.user_db, &cardsim_app::builtin_archetypes());
        self.filter_choices = RecordFilterChoices::of(&self.library.records);
        self.list_revision = self.list_revision.wrapping_add(1);
        let known: BTreeSet<RecordId> = self
            .library
            .records
            .iter()
            .map(|summary| summary.id)
            .collect();
        self.selected.retain(|id| known.contains(id));
        self.drop_unmatched_selection();
        if self.selected.is_empty() {
            self.clear_selection();
        }
        self.changed_screen(cx);
    }

    /// 記録の選択を外し、詳細の入力欄を捨てる。
    pub(super) fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        self.name_field = None;
        self.memo_field = None;
        self.tag_field = None;
        self.bulk_tag_field = None;
        self.new_player_fields = [None, None];
    }

    /// 1件だけ選んでいるなら、その記録。
    pub fn selected(&self) -> Option<RecordId> {
        self.one_selected()
    }

    /// 1件だけ選んでいるときの記録。2件以上では `None`。
    pub(super) fn one_selected(&self) -> Option<RecordId> {
        (self.selected.len() == 1)
            .then(|| self.selected.iter().next().copied())
            .flatten()
    }

    /// 選んだ記録の選択肢。読めていなければ `None`。
    pub(super) fn choices(&self) -> Option<&RecordChoices> {
        self.choices.as_ref()
    }

    /// 選んだ記録を対局検証で開き、枠に預ける。
    /// 開くのは1件だけを選んでいるとき。開けなければ画面を移さず、帯に理由を出す。
    pub fn open_selected(&mut self, cx: &mut Context<Self>) {
        // ごみ箱のダイアログが開いている間は、後ろの一覧を変えない。
        if self.trash_open {
            return;
        }
        let Some(id) = self.one_selected() else {
            return;
        };
        self.clear_results();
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
        // 開けたら対局検証へ移る。この画面も描き直して、前の帯を消す。
        self.changed_screen(cx);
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

    /// 取り込み・書き出し・ごみ箱の結果を消す。
    pub(super) fn clear_results(&mut self) {
        self.import_result = None;
        self.export_result = None;
        self.trash_result = None;
    }

    /// 表示データを通知の版に合わせて作り直し、表の行と選択を合わせる。
    /// 動く端の行が変わっていたら、その行が見える所まで一覧を動かす。
    pub(super) fn refresh_screen(&mut self, cx: &mut Context<Self>) {
        if self.screen_revision == Some(self.revision) {
            return;
        }
        let previous = self.screen_data.as_ref().and_then(|screen| screen.cursor);
        let screen = Rc::new(self.screen(cx));
        if screen.cursor.is_some() && screen.cursor != previous {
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

    /// 今の `revision` の表示データ。
    pub(super) fn screen_data(&self) -> Option<&Rc<RecordsScreen>> {
        self.screen_data.as_ref()
    }
}
