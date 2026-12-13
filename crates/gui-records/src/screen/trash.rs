//! ごみ箱のダイアログに描くもの。gpui を使わない。
//!
//! ごみ箱の記録を、入れた新しい順に一覧と同じ列で並べ、1件だけ選ぶ。
//! 戻す・完全に削除・空にするのは画面の操作で、ここは `Labels` が返した文を並べるだけ。

use cardsim_app::{Labels, RecordId, RecordLibrary};

use crate::screen::RecordRow;
use crate::view::Band;

/// ごみ箱のダイアログの表示データ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashPanel {
    /// 題。
    pub title: String,
    /// ごみ箱の記録。入れた新しい順。
    pub rows: Vec<RecordRow>,
    /// 選んでいる行（`rows` の添え字）。
    pub selected: Option<usize>,
    /// ごみ箱が空か。
    pub empty: bool,
    /// ごみ箱を読めなかった理由。
    pub read_error: Option<String>,
    /// 戻す・消す・空にするのに失敗した理由。
    pub band: Option<Band>,
}

impl TrashPanel {
    /// ごみ箱の記録から作る。
    pub fn of(
        library: &RecordLibrary,
        selected: Option<RecordId>,
        band: Option<Band>,
        labels: Labels,
    ) -> Self {
        let rows: Vec<RecordRow> = library
            .records
            .iter()
            .map(|summary| RecordRow::of(summary, labels))
            .collect();
        let selected = selected.and_then(|id| rows.iter().position(|row| row.id == id));
        Self {
            title: labels.trash_title(rows.len()),
            empty: rows.is_empty() && library.error.is_none(),
            read_error: library.error.clone(),
            band,
            rows,
            selected,
        }
    }

    /// 選んでいる記録。
    pub fn selected_id(&self) -> Option<RecordId> {
        self.selected
            .and_then(|index| self.rows.get(index))
            .map(|row| row.id)
    }

    /// 描く文字を全部返す。テストと `gui-ctl state` が読む。
    pub fn texts(&self, labels: Labels) -> Vec<String> {
        let mut texts = vec![self.title.clone()];
        texts.extend(self.rows.iter().map(|row| row.text.clone()));
        texts.push(labels.trash_restore().to_string());
        texts.push(labels.trash_delete().to_string());
        texts.push(labels.trash_empty().to_string());
        texts.push(labels.trash_close().to_string());
        if self.empty {
            texts.push(labels.trash_empty_list().to_string());
        }
        if let Some(error) = &self.read_error {
            texts.push(labels.band_line(labels.trash_unreadable(), error));
        }
        if let Some(band) = &self.band {
            texts.extend(band.texts(labels));
        }
        texts
    }
}
