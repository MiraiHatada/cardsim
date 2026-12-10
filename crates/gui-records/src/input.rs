//! 部品へ渡す入力の配線。部品が返す値を `RecordsView` の操作へつなぐ。
//!
//! 部品は `RecordsView` を読まないので、`cx.listener` で作った関数をここで束ねて渡す。

use std::rc::Rc;

use cardsim_gui_parts::widgets::Handler;
use gpui_kit::Context;

use crate::view::RecordsView;

/// 一覧・ツールバー・帯へ渡す入力。
#[derive(Clone)]
pub(super) struct RecordsInput {
    /// 行を押した。`true` ならダブルクリック。
    pub select: Handler<(usize, bool)>,
    /// 選んだ記録を開く。
    pub open: Handler<()>,
    /// `.kamo` を取り込む。
    pub import: Handler<()>,
    /// 帯を閉じる。
    pub close_band: Handler<()>,
    /// 一覧をもう一度読む。
    pub retry: Handler<()>,
}

impl RecordsView {
    /// 部品へ渡す入力を束ねる。
    pub(super) fn records_input(&self, cx: &Context<Self>) -> RecordsInput {
        RecordsInput {
            select: Rc::new(
                cx.listener(|this, &(index, double): &(usize, bool), _, cx| {
                    this.press_row(index, double, cx);
                }),
            ),
            open: Rc::new(cx.listener(|this, (): &(), _, cx| this.open_selected(cx))),
            import: Rc::new(cx.listener(|this, (): &(), _, cx| this.pick_and_import(cx))),
            close_band: Rc::new(cx.listener(|this, (): &(), _, cx| this.close_band(cx))),
            retry: Rc::new(cx.listener(|this, (): &(), _, cx| this.refresh(cx))),
        }
    }
}
