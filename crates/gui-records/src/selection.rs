//! 一覧の選択。クリック・修飾キー・キーから、選んだ記録の集まりと範囲の起点・動く端を変える。
//!
//! 表が持つ選択は1行だけなので、複数の選択は画面が持つ。表の選択は範囲の起点の行に合わせる。起点が選択に無ければ、選んでいる先頭の行に合わせる。
//! 絞り込みで見えなくなった記録を落とすのは `filtering.rs`。

use std::collections::BTreeSet;

use cardsim_app::RecordId;
use gpui_kit::component::table::TableEvent;
use gpui_kit::{Context, Window};

use crate::table::RowClick;
use crate::view::RecordsView;

impl RecordsView {
    /// 表示データの `index` 番目の行の記録。
    ///
    /// 表の知らせの行は、表に描いている表示データから引く。
    /// 読み直した後の一覧から引くと、保存で一覧を読み直した直後、描き直す前に届いた番号が別の記録を指しうる。
    pub(super) fn display_row_id(&self, index: usize) -> Option<RecordId> {
        self.screen_data()
            .as_ref()
            .and_then(|screen| screen.rows.get(index))
            .map(|row| row.id)
    }

    /// 表の並びの記録のID。
    fn row_ids(&self) -> Vec<RecordId> {
        self.screen_data()
            .as_ref()
            .map(|screen| screen.rows.iter().map(|row| row.id).collect())
            .unwrap_or_default()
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
        let already = self.one_selected() == Some(id);
        if !already {
            self.commit_detail(window, cx);
            self.clear_results();
        }
        self.select_only(id);
        self.changed_screen(cx);
        if double {
            self.open_selected(cx);
        }
    }

    /// 修飾キーつきのクリック。Ctrlは1件ずつ足し引きし、Shiftは起点からの範囲を選ぶ。
    pub(super) fn press_row_with(
        &mut self,
        index: usize,
        click: RowClick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.display_row_id(index) else {
            return;
        };
        self.commit_detail(window, cx);
        match click {
            RowClick::Toggle => {
                if !self.selected.remove(&id) {
                    self.selected.insert(id);
                }
                self.anchor = Some(id);
                self.cursor = Some(id);
                // 表はCtrlのクリックでも1行を選び、`SelectRow` を返す。ここで選んだ集まりを崩さないように、その知らせは捨てる。
                self.ignore_table_selection = true;
            }
            RowClick::Range => self.range_from_anchor(index),
        }
        self.clear_results();
        self.changed_screen(cx);
    }

    /// 選択を1件に置き換え、その記録を範囲の起点と動く端にする。
    pub(super) fn select_only(&mut self, id: RecordId) {
        self.selected.clear();
        self.selected.insert(id);
        self.anchor = Some(id);
        self.cursor = Some(id);
    }

    /// 起点から `index` の行までの範囲を選び、`index` を動く端にする。起点が無ければ `index` を起点にする。
    fn range_from_anchor(&mut self, index: usize) {
        let ids = self.row_ids();
        let Some(id) = ids.get(index).copied() else {
            return;
        };
        self.cursor = Some(id);
        let Some(anchor) = self
            .anchor
            .and_then(|anchor| ids.iter().position(|row| *row == anchor))
        else {
            self.anchor = Some(id);
            self.selected.clear();
            self.selected.insert(id);
            return;
        };
        let (start, end) = if anchor <= index {
            (anchor, index)
        } else {
            (index, anchor)
        };
        self.selected = ids[start..=end].iter().copied().collect();
    }

    /// 絞り込みに適合する行を全部選ぶ。Shift＋↑↓の起点は、今の起点が残っていればそのまま。
    pub(super) fn select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(screen) = self.screen_data().cloned() else {
            return;
        };
        let ids: BTreeSet<RecordId> = screen.rows.iter().map(|row| row.id).collect();
        let first = screen.rows.first().map(|row| row.id);
        if ids.is_empty() {
            return;
        }
        self.commit_detail(window, cx);
        self.selected = ids;
        if !self
            .anchor
            .is_some_and(|anchor| self.selected.contains(&anchor))
        {
            self.anchor = first;
        }
        if !self
            .cursor
            .is_some_and(|cursor| self.selected.contains(&cursor))
        {
            self.cursor = self.anchor.or(first);
        }
        self.clear_results();
        self.changed_screen(cx);
    }

    /// Shift＋↑↓。起点はそのままで、動く端を1行動かし、起点から動く端までを選ぶ。
    pub(super) fn extend_selection(&mut self, up: bool, cx: &mut Context<Self>) {
        let ids = self.row_ids();
        let Some(last) = ids.len().checked_sub(1) else {
            return;
        };
        let from = self
            .cursor
            .and_then(|id| ids.iter().position(|row| *row == id))
            .or_else(|| {
                self.anchor
                    .and_then(|id| ids.iter().position(|row| *row == id))
            })
            .or_else(|| ids.iter().position(|id| self.selected.contains(id)));
        let Some(from) = from else {
            // 何も選んでいないときは、↓なら先頭、↑なら末尾の行を選ぶ。
            let index = if up { last } else { 0 };
            let id = ids[index];
            self.anchor = Some(id);
            self.cursor = Some(id);
            self.selected.clear();
            self.selected.insert(id);
            self.clear_results();
            self.changed_screen(cx);
            return;
        };
        let anchor = self
            .anchor
            .and_then(|id| ids.iter().position(|row| *row == id))
            .unwrap_or(from);
        self.anchor = Some(ids[anchor]);
        let end = if up {
            from.saturating_sub(1)
        } else {
            (from + 1).min(last)
        };
        self.cursor = Some(ids[end]);
        let (start, end) = if end <= anchor {
            (end, anchor)
        } else {
            (anchor, end)
        };
        self.selected = ids[start..=end].iter().copied().collect();
        self.clear_results();
        self.changed_screen(cx);
    }

    /// 修飾なしの↑↓。動く端から1行動いた行だけを選び、起点もそこへ移す。
    pub(super) fn move_selection(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.row_ids();
        let Some(last) = ids.len().checked_sub(1) else {
            return;
        };
        let from = self
            .cursor
            .and_then(|id| ids.iter().position(|row| *row == id))
            .or_else(|| {
                self.anchor
                    .and_then(|id| ids.iter().position(|row| *row == id))
            })
            .or_else(|| ids.iter().position(|id| self.selected.contains(id)));
        let index = match from {
            Some(from) if up => from.saturating_sub(1),
            Some(from) => (from + 1).min(last),
            None if up => last,
            None => 0,
        };
        let id = ids[index];
        if self.one_selected() == Some(id) && self.cursor == Some(id) {
            return;
        }
        self.commit_detail(window, cx);
        self.select_only(id);
        self.clear_results();
        self.changed_screen(cx);
    }

    /// 表から届いた選択の知らせを画面へ写す。
    pub(super) fn table_event(
        &mut self,
        event: &TableEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.ignore_table_selection {
            self.ignore_table_selection = false;
            if matches!(event, TableEvent::SelectRow(_) | TableEvent::ClearSelection) {
                return;
            }
        }
        match event {
            // 届いた行がすでに唯一の選択で、起点と動く端でもあるなら何もしない（取り込みの結果も消さない）。
            TableEvent::SelectRow(index) => {
                // 起点か動く端がCtrlで外した行を指したままなら、押した行へ移す。
                let id = self.display_row_id(*index);
                let same = id.is_some()
                    && self.one_selected() == id
                    && self.anchor == id
                    && self.cursor == id;
                if !same {
                    self.press_row(*index, false, window, cx);
                }
            }
            // 修飾キーつきの2回目のクリックは足し引きか範囲で、開かない。
            TableEvent::DoubleClickedRow(index) => {
                if std::mem::take(&mut self.ignore_double_click) {
                    return;
                }
                self.press_row(*index, true, window, cx);
            }
            // 境目を引き終えたときと、ダブルクリックで合わせたときだけ届く。引いている途中には届かない。
            TableEvent::ColumnWidthsChanged(widths) => self.save_column_widths(widths, cx),
            TableEvent::ClearSelection => {
                if !self.selected.is_empty() || self.anchor.is_some() {
                    self.clear_results();
                    self.follow = 0;
                    self.clear_selection();
                    self.changed_screen(cx);
                }
            }
            _ => {}
        }
    }

    /// 表の選んだ行を、画面が選んでいる記録に合わせる。
    ///
    /// 表の選択は1行だけなので、選んでいる行のうち範囲の起点を選ぶ。
    /// Ctrl＋クリックで行を外すと起点は外した行を指すので、そのときは選んでいる先頭の行を選ぶ。選んでいる行が無ければ表の選択を外す。
    pub(super) fn select_in_table(&mut self, cx: &mut Context<Self>) {
        let wanted = self.screen_data().cloned().and_then(|screen| {
            screen
                .anchor
                .filter(|anchor| screen.selected_rows.contains(anchor))
                .or_else(|| screen.selected_rows.first().copied())
        });
        if self.table.read(cx).selected_row() == wanted {
            return;
        }
        // `set_selected_row` も `clear_selection` も知らせを返す。写しである表の選択で画面の状態を書き換えないように、その知らせは捨てる。
        self.ignore_table_selection = true;
        self.table.update(cx, |table, cx| match wanted {
            Some(index) => table.set_selected_row(index, cx),
            None => table.clear_selection(cx),
        });
    }
}
