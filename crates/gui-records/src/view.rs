//! 記録の画面の状態と操作。
//!
//! 一覧は `cardsim-app` の [`RecordLibrary`] で読み、選んでいる記録は行の位置ではなく `RecordId` で覚える。
//! 開くのは [`cardsim_app::open_record`] で、成功したら枠の `Shared::requests` に預ける。

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use cardsim_app::{
    Cards, Labels, RecordId, RecordLibrary, ScreenName, UserStore, import_kamo_files, open_record,
};
use cardsim_gui_frame::{Front, Request, Requests, Shared};
use gpui_kit::{
    App, Context, Entity, FocusHandle, PathPromptOptions, Subscription, UniformListScrollHandle,
};

use crate::screen::RecordsScreen;

/// 選んだ行を一覧の見える所へ動かすフレーム数。`uniform_list` のスクロールは次のフレームで効く。
const FOLLOW_FRAMES: u8 = 3;

/// 誤りを出す帯。ツールバーと一覧の間に出す。
///
/// 一覧を読めなかった帯は閉じられず、読めるまで消えない（これは画面の `read_error` が持つ）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Band {
    /// 並べる文。1行に1つ。
    pub lines: Vec<String>,
}

/// 一覧の選択を動かす向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Move {
    Next,
    Previous,
    First,
    Last,
}

/// 記録の画面の状態。
pub struct RecordsView {
    /// 利用者のDBの場所。
    user_db: PathBuf,
    /// 最新のカードデータ。記録を開くときに、その記録の環境へ選び直す。
    cards: Arc<Cards>,
    /// 画面から別の画面への頼み。
    requests: Entity<Requests>,
    /// 前にある画面。前に出たときに読み直す。
    front: Entity<Front>,
    /// 画面の文言の言語。
    labels: Labels,
    /// 一覧。読めなかった理由も持つ。
    library: RecordLibrary,
    /// 選んでいる記録。行の位置ではなくIDで覚える。
    selected: Option<RecordId>,
    /// 開けない・取り込めないときの帯。
    band: Option<Band>,
    /// 直前に取り込んだ結果。
    import_result: Option<String>,
    /// 一覧のスクロール。
    list_scroll: UniformListScrollHandle,
    /// 選んだ行を一覧の見える所へ動かす残りのフレーム数。
    follow: u8,
    focus: FocusHandle,
    /// 共有の状態の見張り（設定と、前にある画面）。
    _shared_observed: [Subscription; 2],
    /// 自分の `cx.notify()` を数える購読。
    observed: Option<Subscription>,
    /// 表示データを作り直すきっかけの版。
    revision: u64,
    /// `revision` のときに作った表示データ。
    screen_data: Option<Rc<RecordsScreen>>,
    /// 表示データを作ったときの `revision`。
    screen_revision: Option<u64>,
}

impl RecordsView {
    pub fn new(shared: Shared, cx: &mut Context<Self>) -> Self {
        let library = RecordLibrary::read(&shared.user_db);
        let shared_observed = [
            cx.observe(&shared.settings, |this, _, cx| this.changed_screen(cx)),
            cx.observe(&shared.front, |this, _, cx| {
                if this.in_front(cx) {
                    this.refresh(cx);
                }
            }),
        ];
        let mut view = Self {
            user_db: shared.user_db,
            cards: shared.cards,
            requests: shared.requests,
            front: shared.front,
            labels: shared.labels,
            library,
            selected: None,
            band: None,
            import_result: None,
            list_scroll: UniformListScrollHandle::default(),
            follow: 0,
            focus: cx.focus_handle(),
            _shared_observed: shared_observed,
            observed: None,
            revision: 0,
            screen_data: None,
            screen_revision: None,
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

    /// 一覧の箱のスクロール。
    pub(super) fn list_scroll(&self) -> &UniformListScrollHandle {
        &self.list_scroll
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

    /// 画面のフォーカス。
    pub(super) fn focus(&self) -> &FocusHandle {
        &self.focus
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
        if let Some(id) = self.selected
            && !self.library.records.iter().any(|summary| summary.id == id)
        {
            self.selected = None;
        }
        self.changed_screen(cx);
    }

    /// 選んでいる記録。
    pub fn selected(&self) -> Option<RecordId> {
        self.selected
    }

    /// 1回のクリックは選ぶだけ。ダブルクリックは選んでから開く。
    pub(super) fn press_row(&mut self, index: usize, double: bool, cx: &mut Context<Self>) {
        let Some(summary) = self.library.records.get(index) else {
            return;
        };
        let id = summary.id;
        self.selected = Some(id);
        self.import_result = None;
        self.changed_screen(cx);
        if double {
            self.open_selected(cx);
        }
    }

    /// 選んだ行を1つ前か後ろ、または先頭か末尾へ動かす。端では動かない。
    pub(super) fn move_selection(&mut self, to: Move, cx: &mut Context<Self>) {
        let count = self.library.records.len();
        if count == 0 {
            return;
        }
        let index = match (self.selected_index(), to) {
            (None, Move::Next | Move::First) => 0,
            (None, Move::Previous | Move::Last) => count - 1,
            (Some(index), Move::Next) => (index + 1).min(count - 1),
            (Some(index), Move::Previous) => index.saturating_sub(1),
            (Some(_), Move::First) => 0,
            (Some(_), Move::Last) => count - 1,
        };
        let id = self.library.records[index].id;
        if self.selected != Some(id) {
            self.selected = Some(id);
            self.import_result = None;
            self.changed_screen(cx);
        }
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
                self.band = Some(Band {
                    lines: vec![self.labels.record_open_failed(&title), error],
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
                self.band = Some(Band { lines: vec![error] });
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
            let mut lines: Vec<String> = report
                .failures
                .iter()
                .take(3)
                .map(|failure| {
                    self.labels
                        .import_failure(&file_name(&failure.path), &failure.error)
                })
                .collect();
            if let Some(more) = report.failures.len().checked_sub(3)
                && more > 0
            {
                lines.push(self.labels.import_more(more));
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

    /// 選んでいる記録の、一覧の中の位置。
    fn selected_index(&self) -> Option<usize> {
        self.selected.and_then(|id| {
            self.library
                .records
                .iter()
                .position(|summary| summary.id == id)
        })
    }

    /// 画面の状態が変わったことを伝え、次の `render` で表示データを作り直させる。
    pub(super) fn changed_screen(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        cx.notify();
    }

    /// 表示データを通知の版に合わせて作り直す。選んだ行が変わっていたら、見える所へ動かす。
    pub(super) fn refresh_screen(&mut self) {
        if self.screen_revision == Some(self.revision) {
            return;
        }
        let previous = self.screen_data.as_ref().and_then(|screen| screen.selected);
        let screen = self.screen();
        if screen.selected.is_some() && screen.selected != previous {
            self.follow = FOLLOW_FRAMES;
        }
        self.screen_data = Some(Rc::new(screen));
        self.screen_revision = Some(self.revision);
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
