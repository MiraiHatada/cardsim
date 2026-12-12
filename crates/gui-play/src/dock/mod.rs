use cardsim_app::{Action, Button as GameButton};

use cardsim_gui_parts::widgets::Handler;

use super::view::Nav;

mod actions;
mod log;
mod think;

pub(super) use actions::actions_pane;
pub(super) use log::log_pane;
pub(super) use think::think_pane;

/// 下の欄の部品が呼び側へ返す入力。`PlayView::dock_input` が作る。
#[derive(Clone)]
pub(super) struct DockInput {
    /// 指せる手の上にマウスを置いた（`Some`）か離れた（`None`）。
    pub hover: Handler<Option<Action>>,
    /// 指せる手をクリックした。
    pub press: Handler<Action>,
    /// 盤面の外のボタンをクリックした。
    pub button: Handler<(GameButton, Option<Action>)>,
    /// ログの行をクリックした。`usize` は履歴の手の添え字で、0は開始時の盤面。
    pub go_to: Handler<usize>,
    /// ログの下の再生の操作をクリックした。
    pub navigate: Handler<Nav>,
}
