//! `.kamo` の取り込み。ファイルを選ばせて取り込み、結果はステータスバーに、失敗は帯に出す。

use std::path::{Path, PathBuf};

use cardsim_app::{RecordId, UserStore, import_kamo_files};
use gpui_kit::{Context, PathPromptOptions};

use crate::view::{Band, BandLine, RecordsView};

impl RecordsView {
    /// `.kamo` をいくつも取り込む。1つが失敗しても残りを続ける。
    ///
    /// 入れた記録が1つだけなら、その行を選ぶ。
    pub fn import_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        self.clear_results();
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
                self.select_only(*id);
                // 絞り込みに適合しない記録は選ばない（見えない記録をメニューから開かせない）。
                self.drop_unmatched_selection();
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
        // ごみ箱のダイアログが開いている間は、後ろの一覧を変えない。
        if self.trash_open {
            return;
        }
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
}

/// 取り込めなかったファイルの表示名。
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
