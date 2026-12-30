//! 画面の部品。観測対象の要素・カードの部品・カードの文面。
//!
//! カードの部品は場と手札で同じものを使う。
//! 上から絵、カード名の段、数の段の順に積み、絵の左上にコスト、下端にキーワードを重ねる。
//! 大きさと色は画面の見本の `tokens.css` に揃える。
//!
//! 値と [`Handler`] を受けて要素を返す。持ち主の画面を知らない。

use std::rc::Rc;

use cardsim_app::Labels;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::*;
use gpui_kit::{App, Role, SharedString, Window, div};

use crate::art::ArtStore;
use crate::palette::Palette;

mod button;
mod card;
mod card_info;
mod card_row;
pub mod confirm;
mod controls;
mod copies;
mod cost_curve;
mod fold;
mod menu;
mod modal;
mod select;

pub use button::*;
pub use card::*;
pub use card_info::*;
pub use card_row::*;
pub use controls::*;
pub use copies::*;
pub use cost_curve::*;
pub use fold::*;
pub use menu::*;
pub use modal::*;
pub use select::*;

/// 部品が描くのに使う、画面に共通のもの。画面の `render` の始めに1つ作り、部品へ値で渡す。
#[derive(Clone, Copy)]
pub struct Ui<'a> {
    pub palette: &'static Palette,
    pub labels: Labels,
    pub art: &'a ArtStore,
    /// 描画時の倍率。`rem` で指定できない影や縞の寸法に掛ける。
    pub zoom: f32,
}

/// 部品が呼び側へ値を返す関数。
/// 呼び側が `cx.listener` で作り、`Rc` に包んで渡す。
/// 部品は値を作って呼ぶだけで、画面の状態を読まない。
pub type Handler<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// ASCIIのID・役割・ラベルを持つ観測対象の要素。
/// ラベルは `gui-ctl tree` とテストが読むアクセシビリティ名で、描画する文字とは別に設定する。
///
/// ビルダーの最後に `.test_support()` を付ける。
/// `test-support` が有効なら `Observed<…>` で包む。
/// ラップ後はスタイルを設定できないため、最後に呼ぶ。
pub fn labelled(
    id: impl Into<gpui_kit::ElementId>,
    role: Role,
    label: impl Into<SharedString>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let label = label.into();
    div()
        .id(id)
        .role(role)
        .aria_label(label.clone())
        .aria_value(label)
        .relative()
}

pub fn with_tooltip(
    tile: gpui_kit::Stateful<gpui_kit::Div>,
    label: Option<String>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    match label {
        Some(text) => {
            let text: SharedString = text.into();
            tile.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
        }
        None => tile,
    }
}
