//! 選んだ記録を `.kamo` に書き出す。
//!
//! 1件なら保存先を選び、選ばれた名前へそのまま書く（OSが置き換えてよいかを利用者に聞いてから名前を返す）。
//! 2件以上ならフォルダを選び、同じ名前のファイルは上書きしない。
//! 結果はステータスバーに、書けなかった記録は帯に出す（取り込みの失敗と同じ出し方）。

use std::path::{Path, PathBuf};

use cardsim_app::{
    ExportFailure, RecordId, UserStore, export_file_name, export_record_replacing, export_records,
};
use gpui_kit::{Context, PathPromptOptions};

use crate::view::{Band, BandLine, RecordsView};

impl RecordsView {
    /// 選んだ記録を書き出す。1件なら保存のダイアログ、2件以上ならフォルダを選ぶダイアログを出す。
    ///
    /// OSのダイアログを出すので、`gui-ctl` からは押さない。
    pub fn export_selected(&mut self, cx: &mut Context<Self>) {
        // ごみ箱のダイアログが開いている間は、後ろの一覧を変えない。
        if self.trash_open {
            return;
        }
        let ids = self.selected_ids();
        if ids.is_empty() {
            return;
        }
        let dir = export_directory(&self.user_db);
        if let [id] = ids.as_slice() {
            let suggested = UserStore::open(&self.user_db)
                .ok()
                .and_then(|store| export_file_name(&store, *id).ok());
            let receiver = cx.prompt_for_new_path(&dir, suggested.as_deref());
            let id = *id;
            cx.spawn(async move |this, cx| {
                let chosen = receiver.await;
                this.update(cx, |this, cx| {
                    if let Ok(Ok(Some(path))) = chosen {
                        this.export_one_to(id, &path, cx);
                    }
                })
                .ok();
            })
            .detach();
            return;
        }
        let options = PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.labels.export_selected().into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let chosen = receiver.await;
            this.update(cx, |this, cx| {
                if let Ok(Ok(Some(paths))) = chosen
                    && let Some(dir) = paths.first()
                {
                    this.export_selected_to(dir, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// 選んだ記録を `dir` に1件ずつ書き出す。
    pub fn export_selected_to(&mut self, dir: &Path, cx: &mut Context<Self>) {
        let ids = self.selected_ids();
        if ids.is_empty() {
            return;
        }
        self.export_ids(&ids, dir, cx);
    }

    /// 記録 `id` を `path` に書き出す。1件の保存のダイアログで選ばれた先に、そのまま書く。
    pub fn export_one_to(&mut self, id: RecordId, path: &Path, cx: &mut Context<Self>) {
        // 取り込みとごみ箱の結果は書き出しの結果に置き換える。
        self.clear_results();
        let result = UserStore::open(&self.user_db)
            .and_then(|store| export_record_replacing(&store, id, path));
        match result {
            Ok(()) => {
                self.export_result = Some(self.labels.export_status(1));
                self.band = None;
            }
            Err(error) => {
                self.export_result = None;
                self.band = Some(Band {
                    lines: vec![BandLine::new(
                        self.labels.export_file_failed(&file_name(path)),
                        error,
                    )],
                });
            }
        }
        self.changed_screen(cx);
    }

    /// `ids` の記録を `dir` に1件ずつ書き出し、結果を画面に出す。
    fn export_ids(&mut self, ids: &[RecordId], dir: &Path, cx: &mut Context<Self>) {
        // 取り込みとごみ箱の結果は書き出しの結果に置き換える。
        self.clear_results();
        match UserStore::open(&self.user_db) {
            Ok(store) => {
                let report = export_records(&store, ids, dir);
                self.export_result =
                    (report.written > 0).then(|| self.labels.export_status(report.written));
                self.band = (!report.failures.is_empty()).then(|| Band {
                    lines: self.failure_lines(&report.failures, dir),
                });
            }
            Err(error) => {
                self.export_result = None;
                self.band = Some(Band {
                    lines: vec![BandLine::new(self.labels.export_unavailable(), error)],
                });
            }
        }
        self.changed_screen(cx);
    }

    /// 書けなかった記録の帯の行。3件まで名前と理由を並べ、残りは数だけ言う。
    fn failure_lines(&self, failures: &[ExportFailure], dir: &Path) -> Vec<BandLine> {
        let mut lines: Vec<BandLine> = failures
            .iter()
            .take(3)
            .map(|failure| {
                let name = if failure.path == dir {
                    self.labels.record_title(&failure.id.to_string())
                } else {
                    file_name(&failure.path)
                };
                BandLine::new(self.labels.export_file_failed(&name), failure.error.clone())
            })
            .collect();
        if let Some(more) = failures.len().checked_sub(3)
            && more > 0
        {
            lines.push(BandLine::new(self.labels.import_more(more), ""));
        }
        lines
    }
}

/// 書き出しのダイアログを開くディレクトリ。利用者のDBの隣。
fn export_directory(db: &Path) -> PathBuf {
    db.parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// パスの表示名。
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
