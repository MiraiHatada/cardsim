//! 記録の一覧。`DataTable` が列と行を描き、列の幅は見出しの境目のドラッグで変えられる。

use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::table::{DataTable, TableState};
use gpui_kit::component::{FocusableExt as _, Sizable as _, Size};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Entity, IntoElement, ParentElement, div};

use crate::table::RecordsTable;

/// 一覧の欄。表を残りの高さいっぱいに置く。
///
/// スクロールバーは `scrollbars`（縦, 横）が真の向きにだけ出す。中身が流れる向きかは呼び出し側が決める。
pub(super) fn panel(
    table: &Entity<TableState<RecordsTable>>,
    scrollbars: (bool, bool),
) -> AnyElement {
    let (vertical, horizontal) = scrollbars;
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .child(
            DataTable::new(table)
                .with_size(Size::XSmall)
                // 欄の境目の線は隣の部品が引く。キーを使ったときの枠は欄の外へはみ出すので出さない。
                .bordered(false)
                .focus_ring(false)
                // 固定した列の右端の線は、どこまでが動かないかを示す。全部の列が収まるときは要らない。
                .fixed_cols_border(horizontal)
                .stripe(false)
                .scrollbar_mode(ScrollbarMode::Always)
                .scrollbar_visible(vertical, horizontal),
        )
        .into_any_element()
}
