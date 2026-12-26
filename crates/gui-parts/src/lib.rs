//! 画面の部品。配色、カードの絵、どの画面でも使う要素。
//!
//! ここはどの画面も、画面の枠も知らない。値と [`widgets::Handler`] を受けて要素を返す。
//! 読むのは `cardsim_app` の表示の型だけ。

pub mod art;
pub mod mark;
pub mod palette;
mod primer;
pub mod tabs;
pub mod unit;
pub mod widgets;

use gpui_kit::{ElementId, SharedString};

/// 名前の id（`ElementId::Name`）。`window.find("…")` が `&str` から作る形。
pub fn id(name: impl Into<SharedString>) -> ElementId {
    ElementId::Name(name.into())
}
