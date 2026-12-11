//! 記録の名前が変わったことを、画面の間で知らせる。
//!
//! 運ぶのは記録のIDと新しい名前だけ。画面どうしは互いの型を知らないまま。
//! 届ける先を前に出す [`Request`](crate::Request) は使わない。

use cardsim_app::RecordId;
use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter};

/// 記録の名前が変わったこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordRename {
    pub id: RecordId,
    /// 新しい名前。付いていなければ `None`。
    pub name: Option<String>,
}

/// 記録の名前の知らせを運ぶ口。変えた画面が知らせ、受けたい画面が見張る。知らせは貯めない。
#[derive(Default)]
pub struct RecordNames {}

impl EventEmitter<RecordRename> for RecordNames {}

impl RecordNames {
    /// 記録 `id` の名前が `name` になったことを知らせる。
    ///
    /// 知らせるのは、DBへの書き込みが済んだ後だけ。
    pub fn rename(&mut self, id: RecordId, name: Option<String>, cx: &mut Context<Self>) {
        cx.emit(RecordRename { id, name });
    }
}

/// `Shared` に置く口を作る。
pub(crate) fn new(cx: &mut App) -> Entity<RecordNames> {
    cx.new(|_| RecordNames {})
}
