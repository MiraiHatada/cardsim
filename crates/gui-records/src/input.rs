//! 詳細へ渡す入力の配線。部品が返す値を `RecordsView` の操作へつなぐ。

use std::rc::Rc;

use cardsim_app::{DeckId, DeckVersionId, MatchKind, Seat};
use cardsim_gui_parts::widgets::Handler;
use gpui_kit::Context;

use crate::edit::PlayerPick;
use crate::screen::FilterValue;
use crate::trash_panel::TrashInput;
use crate::view::RecordsView;

/// 一覧・ツールバー・帯へ渡す入力。
#[derive(Clone)]
pub(super) struct RecordsInput {
    /// 選んだ記録を開く。
    pub open: Handler<()>,
    /// `.kamo` を取り込む。
    pub import: Handler<()>,
    /// 選んだ記録をごみ箱へ入れる。
    pub trash: Handler<()>,
    /// 選んだ記録を書き出す。
    pub export: Handler<()>,
    /// 帯を閉じる。
    pub close_band: Handler<()>,
    /// 一覧をもう一度読む。
    pub retry: Handler<()>,
}

/// 絞り込みの欄へ渡す入力。
#[derive(Clone)]
pub(super) struct FilterInput {
    /// 条件を1つ変える。
    pub value: Handler<FilterValue>,
    /// 効いている条件をすべて外す。
    pub clear: Handler<()>,
    /// 欄を畳む。
    pub fold: Handler<()>,
    /// 畳んだ帯を開く。
    pub unfold: Handler<()>,
}

/// 詳細の直せる欄へ渡す入力。
#[derive(Clone)]
pub(super) struct DetailInput {
    /// 対戦の種類を選ぶ。
    pub kind: Handler<MatchKind>,
    /// 席のプレイヤーを選ぶ。
    pub player: Handler<(Seat, PlayerPick)>,
    /// 席のデッキを選ぶ。
    pub deck: Handler<(Seat, DeckId)>,
    /// 席のデッキの版を選ぶ。
    pub version: Handler<(Seat, DeckVersionId)>,
    /// タグを足す。
    pub tag_add: Handler<String>,
    /// タグを外す。
    pub tag_remove: Handler<String>,
}

/// まとめて直す欄へ渡す入力。
#[derive(Clone)]
pub(super) struct BulkInput {
    /// 対戦の種類を変える。
    pub kind: Handler<MatchKind>,
    /// 自分の席のデッキを変える。
    pub deck: Handler<DeckId>,
    /// 自分の席のデッキの版を変える。
    pub version: Handler<DeckVersionId>,
    /// 選んだ記録をごみ箱へ入れる。
    pub trash: Handler<()>,
    /// 選んだ記録を書き出す。
    pub export: Handler<()>,
    /// タグを外す。
    pub tag_remove: Handler<String>,
}

impl RecordsView {
    /// 部品へ渡す入力を束ねる。
    pub(super) fn records_input(&self, cx: &Context<Self>) -> RecordsInput {
        RecordsInput {
            open: Rc::new(cx.listener(|this, (): &(), _, cx| this.open_selected(cx))),
            import: Rc::new(cx.listener(|this, (): &(), _, cx| this.pick_and_import(cx))),
            trash: Rc::new(cx.listener(|this, (): &(), _, cx| this.trash_selected(cx))),
            export: Rc::new(cx.listener(|this, (): &(), _, cx| this.export_selected(cx))),
            close_band: Rc::new(cx.listener(|this, (): &(), _, cx| this.close_band(cx))),
            retry: Rc::new(cx.listener(|this, (): &(), _, cx| this.refresh(cx))),
        }
    }

    /// 絞り込みの欄へ渡す入力を束ねる。
    pub(super) fn filter_input(&self, cx: &Context<Self>) -> FilterInput {
        FilterInput {
            value: Rc::new(
                cx.listener(|this, value: &FilterValue, _, cx| this.apply_filter(value, cx)),
            ),
            clear: Rc::new(cx.listener(|this, (): &(), _, cx| this.clear_filter(cx))),
            fold: Rc::new(cx.listener(|this, (): &(), _, cx| this.set_filter_open(false, cx))),
            unfold: Rc::new(cx.listener(|this, (): &(), _, cx| this.set_filter_open(true, cx))),
        }
    }

    /// 詳細へ渡す入力を束ねる。
    pub(super) fn detail_input(&self, cx: &Context<Self>) -> DetailInput {
        DetailInput {
            kind: Rc::new(cx.listener(|this, kind: &MatchKind, _, cx| this.select_kind(*kind, cx))),
            player: Rc::new(
                cx.listener(|this, (seat, pick): &(Seat, PlayerPick), window, cx| {
                    this.select_player(*seat, *pick, window, cx);
                }),
            ),
            deck: Rc::new(cx.listener(|this, (seat, deck): &(Seat, DeckId), _, cx| {
                this.select_deck(*seat, *deck, cx);
            })),
            version: Rc::new(cx.listener(
                |this, (seat, version): &(Seat, DeckVersionId), _, cx| {
                    this.select_version(*seat, *version, cx);
                },
            )),
            tag_add: Rc::new(cx.listener(|this, text: &String, window, cx| {
                this.add_tag(text, window, cx);
            })),
            tag_remove: Rc::new(cx.listener(|this, tag: &String, _, cx| {
                this.remove_tag(tag, cx);
            })),
        }
    }

    /// まとめて直す欄へ渡す入力を束ねる。
    pub(super) fn bulk_input(&self, cx: &Context<Self>) -> BulkInput {
        BulkInput {
            kind: Rc::new(
                cx.listener(|this, kind: &MatchKind, _, cx| this.select_bulk_kind(*kind, cx)),
            ),
            deck: Rc::new(cx.listener(|this, deck: &DeckId, _, cx| {
                this.select_bulk_deck(*deck, cx);
            })),
            version: Rc::new(cx.listener(|this, version: &DeckVersionId, _, cx| {
                this.select_bulk_version(*version, cx);
            })),
            trash: Rc::new(cx.listener(|this, (): &(), _, cx| this.trash_selected(cx))),
            export: Rc::new(cx.listener(|this, (): &(), _, cx| this.export_selected(cx))),
            tag_remove: Rc::new(cx.listener(|this, tag: &String, _, cx| {
                this.remove_bulk_tag(tag, cx);
            })),
        }
    }

    /// ごみ箱のダイアログへ渡す入力を束ねる。
    pub(super) fn trash_input(&self, cx: &Context<Self>) -> TrashInput {
        TrashInput {
            select: Rc::new(
                cx.listener(|this, index: &usize, _, cx| this.select_trash(*index, cx)),
            ),
            restore: Rc::new(cx.listener(|this, (): &(), _, cx| this.restore_trash(cx))),
            delete: Rc::new(
                cx.listener(|this, (): &(), window, cx| this.ask_delete_trash(window, cx)),
            ),
            empty: Rc::new(
                cx.listener(|this, (): &(), window, cx| this.ask_empty_trash(window, cx)),
            ),
            close: Rc::new(cx.listener(|this, (): &(), window, cx| this.close_trash(window, cx))),
        }
    }
}
