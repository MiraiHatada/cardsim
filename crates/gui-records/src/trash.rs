//! ごみ箱：選んだ記録を入れる・直前に入れた分を戻す・完全に消す。ダイアログの開閉と選択も持つ。
//!
//! 入れるのは一覧の操作（Delete・ツールバー・まとめて直す欄・メニュー）で、取引1つ。
//! 戻すのは「編集(E)」の「元に戻す」で、直前にごみ箱へ入れたひとまとまりだけ。
//! ダイアログの「元に戻す」「完全に削除…」「ごみ箱を空にする…」の操作もここで行う。
//! 「完全に削除…」と「ごみ箱を空にする…」は、確認のダイアログで聞いてから行う。

use std::collections::BTreeSet;

use cardsim_app::{
    BulkEdit, RecordId, RecordLibrary, delete_record, edit_records, empty_trash, restore_records,
};
use cardsim_gui_parts::widgets::confirm::{Answer, Confirm, confirm};
use gpui_kit::{App, Context, SharedString, Window};

use crate::view::{Band, BandLine, RecordsView};

/// 確認の問いへの答えを待っている操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TrashPending {
    /// 選んだ1件を完全に削除する。
    Delete(RecordId),
    /// ごみ箱を空にする。
    Empty,
}

impl RecordsView {
    /// ごみ箱のダイアログを開く。記録を読み直し、選択を外して、ダイアログへフォーカスを移す。
    pub fn open_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.trash_library =
            RecordLibrary::read_trash(&self.user_db, &cardsim_app::builtin_archetypes());
        self.trash_open = true;
        self.trash_selected = None;
        self.trash_band = None;
        let focus = self.trash_focus.clone();
        window.focus(&focus, cx);
        self.changed_screen(cx);
    }

    /// ごみ箱のダイアログを閉じ、一覧へフォーカスを戻す。一覧の選択は変えない。
    pub fn close_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_trash();
        let focus = self.table_focus(cx);
        window.focus(&focus, cx);
        self.changed_screen(cx);
    }

    /// ダイアログの状態を捨てる。フォーカスは動かさない（画面が後ろへ回ったときにも使う）。
    pub(super) fn dismiss_trash(&mut self) {
        self.trash_open = false;
        self.trash_selected = None;
        self.trash_band = None;
    }

    /// ダイアログの行を1件選ぶ。
    pub fn select_trash(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(id) = self
            .trash_library
            .records
            .get(index)
            .map(|summary| summary.id)
        else {
            return;
        };
        self.trash_selected = Some(id);
        self.changed_screen(cx);
    }

    /// 選んだ記録をごみ箱へ入れ、一覧を読み直す。
    ///
    /// 入れた記録のうち一覧でいちばん下にあったものの次の行を選ぶ。無ければ前の行、どちらも無ければ選ばない。
    pub fn trash_selected(&mut self, cx: &mut Context<Self>) {
        // ごみ箱のダイアログが開いている間は、後ろの一覧を変えない。
        if self.trash_open {
            return;
        }
        let ids = self.selected_ids();
        if ids.is_empty() {
            return;
        }
        let before: Vec<RecordId> = self
            .screen_data()
            .map(|screen| screen.rows.iter().map(|row| row.id).collect())
            .unwrap_or_default();
        match edit_records(
            &self.user_db,
            &cardsim_app::builtin_archetypes(),
            &ids,
            &BulkEdit::Trash,
        ) {
            Ok(()) => {
                self.band = None;
                self.clear_results();
                self.undo_trash = Some(ids.clone());
                self.refresh(cx);
                match next_row_after(&before, &ids) {
                    Some(id) => self.select_only(id),
                    None => self.clear_selection(),
                }
                self.trash_result = Some(self.labels.trash_status(ids.len()));
                self.changed_screen(cx);
            }
            Err(error) => {
                self.band = Some(Band {
                    lines: vec![BandLine::new(
                        self.labels.record_trash_failed(ids.len()),
                        error,
                    )],
                });
                self.changed_screen(cx);
            }
        }
    }

    /// 直前にごみ箱へ入れたひとまとまりを戻し、戻した記録を選ぶ。戻せるのは1回だけ。
    pub fn undo_trash(&mut self, cx: &mut Context<Self>) {
        // ごみ箱のダイアログが開いている間は、後ろの一覧を変えない。
        if self.trash_open {
            return;
        }
        let Some(ids) = self.undo_trash.clone() else {
            return;
        };
        match restore_records(&self.user_db, &ids) {
            Ok(()) => {
                self.undo_trash = None;
                self.band = None;
                self.clear_results();
                self.refresh(cx);
                self.select_restored(&ids, cx);
                self.changed_screen(cx);
            }
            Err(error) => {
                // 戻せなかったので、元に戻す対象は残す。メニューも有効のまま。
                self.band = Some(Band {
                    lines: vec![BandLine::new(
                        self.labels.trash_restore_failed(ids.len()),
                        error,
                    )],
                });
                self.changed_screen(cx);
            }
        }
    }

    /// ダイアログで選んだ記録をごみ箱から戻す。一覧に帰り、ダイアログの選択は外れる。
    pub fn restore_trash(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.trash_selected_id() else {
            return;
        };
        match restore_records(&self.user_db, &[id]) {
            Ok(()) => {
                self.trash_band = None;
                self.undo_trash = None;
                self.trash_selected = None;
                self.clear_results();
                self.reload_trash();
                self.refresh(cx);
                self.changed_screen(cx);
            }
            Err(error) => {
                self.trash_band = Some(Band {
                    lines: vec![BandLine::new(self.labels.trash_restore_failed(1), error)],
                });
                self.changed_screen(cx);
            }
        }
    }

    /// ダイアログで選んだ記録を完全に削除してよいかを聞く。
    pub fn ask_delete_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.trash_selected_id() else {
            return;
        };
        let question = self.trash_question(
            self.labels.trash_confirm_delete(1),
            self.labels.trash_confirm_delete_forever(),
            self.labels.trash_confirm_delete_button(),
        );
        self.ask(TrashPending::Delete(id), question, window, cx);
    }

    /// ごみ箱を空にしてよいかを、ごみ箱の件数を添えて聞く。
    pub fn ask_empty_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.trash_library.records.len();
        if count == 0 {
            return;
        }
        let question = self.trash_question(
            self.labels.trash_confirm_empty(),
            self.labels.trash_confirm_empty_forever(count),
            self.labels.trash_confirm_empty_button(),
        );
        self.ask(TrashPending::Empty, question, window, cx);
    }

    /// 記録を完全に消す前の問い。
    fn trash_question(
        &self,
        title: impl Into<SharedString>,
        message: impl Into<SharedString>,
        lose: &'static str,
    ) -> Confirm {
        Confirm {
            title: title.into(),
            message: message.into(),
            lose: lose.into(),
            save: None,
            cancel: self.labels.prompt_cancel().into(),
        }
    }

    /// 確認の問いを出し、答えを待つ。
    fn ask(
        &mut self,
        pending: TrashPending,
        question: Confirm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = confirm(question, window, cx);
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |view, cx| view.trash_answered(pending, answer, cx))
                .ok();
        })
        .detach();
    }

    /// 確認の問いへの答え。取り消されたら何も変えない。
    fn trash_answered(&mut self, pending: TrashPending, answer: Answer, cx: &mut Context<Self>) {
        if answer != Answer::Lose {
            return;
        }
        let result = match pending {
            TrashPending::Delete(id) => delete_record(&self.user_db, id).map(|()| 1),
            TrashPending::Empty => empty_trash(&self.user_db),
        };
        match result {
            Ok(_) => {
                self.trash_band = None;
                self.undo_trash = None;
                self.trash_selected = None;
                self.clear_results();
                self.reload_trash();
                self.refresh(cx);
            }
            Err(error) => {
                let what = match pending {
                    TrashPending::Delete(_) => self.labels.trash_delete_failed(),
                    TrashPending::Empty => self.labels.trash_empty_failed(),
                };
                self.trash_band = Some(Band {
                    lines: vec![BandLine::new(what, error)],
                });
            }
        }
        self.changed_screen(cx);
    }

    /// ごみ箱の記録を読み直す。選んでいる記録が無くなっていたら選択を外す。
    fn reload_trash(&mut self) {
        self.trash_library =
            RecordLibrary::read_trash(&self.user_db, &cardsim_app::builtin_archetypes());
        if self
            .trash_selected
            .is_some_and(|id| !self.trash_library.records.iter().any(|row| row.id == id))
        {
            self.trash_selected = None;
        }
    }

    /// ダイアログで選んでいる記録。
    fn trash_selected_id(&self) -> Option<RecordId> {
        self.trash_selected
    }

    /// 戻した記録を、一覧の並びで選ぶ。見えている記録が無ければ選択を外す。
    fn select_restored(&mut self, ids: &[RecordId], cx: &App) {
        let screen = self.screen(cx);
        let restored: BTreeSet<RecordId> = screen
            .rows
            .iter()
            .map(|row| row.id)
            .filter(|id| ids.contains(id))
            .collect();
        if restored.is_empty() {
            self.clear_selection();
            return;
        }
        self.selected = restored;
        let first = screen
            .rows
            .iter()
            .find(|row| self.selected.contains(&row.id))
            .map(|row| row.id);
        self.anchor = first;
        self.cursor = first;
    }
}

/// ごみ箱へ入れる前の一覧の並びから、入れた記録のうちいちばん下の次の行を返す。
/// 次が無ければ、いちばん下より前で入れた記録でない直近の行。どちらも無ければ `None`。
fn next_row_after(before: &[RecordId], trashed: &[RecordId]) -> Option<RecordId> {
    let last = before.iter().rposition(|id| trashed.contains(id))?;
    before.get(last + 1).copied().or_else(|| {
        before[..last]
            .iter()
            .rev()
            .copied()
            .find(|id| !trashed.contains(id))
    })
}
