//! 名前で指せるメニューの項目。
//!
//! 部品が付けるIDは番号だけなので、項目の中身を描く要素に名前のIDを付ける。

use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::prelude::*;
use gpui_kit::{ElementId, Pixels, Role, SharedString, TestSupportExt as _, div};

use super::labelled;

/// `id` で指せるメニュー項目。`text_size` が `None` なら `PopupMenuItem::new(label)` と同じ見た目で描く。
/// サイズを指定しても行の高さやショートカットの表示は変えず、ラベルの文字サイズだけを変える。
/// 選んだときの動作とチェックの印は呼び出し側が戻り値に設定する。
pub fn named_menu_item(
    id: ElementId,
    label: impl Into<SharedString>,
    disabled: bool,
    text_size: Option<Pixels>,
) -> PopupMenuItem {
    let label = label.into();
    let text = label.clone();
    PopupMenuItem::element(move |_, _| {
        // 部品の行は最小幅を指定しないため、ラベルの長さが最小幅になるとメニューからはみ出る。
        // 1列のグリッドで列の最小幅を0にする。ラベルが収まらなければ、部品の項目と同じく末尾を省略する。
        labelled(id.clone(), Role::Label, text.clone())
            .flex_1()
            .min_w_0()
            .grid()
            .grid_cols(1)
            .child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .when_some(text_size, gpui_kit::Styled::text_size)
                    .child(text.clone()),
            )
            .test_support()
            .a11y_disabled(disabled)
    })
    .accessibility_label(label)
    .disabled(disabled)
}
