//! 盤面のビュー。渡された1枚の盤面と印を描き、押された場所を返す。
//!
//! | 役割                                         | 実装                       |
//! | -------------------------------------------- | -------------------------- |
//! | 盤面を描くビューと、段ごとのキャッシュ       | [`Board`]・[`Stage`]       |
//! | 画面から渡すもの                             | [`BoardScene`]・[`Marks`]  |
//! | 画面に返すもの                               | [`BoardInput`]             |
//! | マリガンの場面                               | [`MulliganScene`]          |
//! | カードをつかんでいる間、カーソルに付ける絵   | [`DragPreview`]            |
//!
//! 合法手・選択の決まり・対局の履歴は知らない。
//! 印を付ける場所と操作を受けてよいかどうかは画面側で決める。

mod counts;
mod crests;
mod drag;
mod fuse;
mod hand;
pub mod ids;
mod input;
mod leader;
mod lift;
mod mode;
mod mulligan;
mod overlay;
mod reach;
mod row;
mod scene;
mod turn;
mod veil;
mod view;
mod zoom;

pub use drag::{DragCard, DragPreview};
pub use input::{BoardInput, DragHandler};
pub use mulligan::{MulliganButton, MulliganCard, MulliganFrame, MulliganScene};
pub use scene::{BoardScene, Marks, ResultView, art_keys};
pub use view::{Board, Stage};

/// 部品の単体テスト用のウィンドウと、入力の記録。
#[cfg(test)]
mod testing {
    use std::cell::RefCell;
    use std::rc::Rc;

    use cardsim_app::{Seat, Theme, Zone};
    use cardsim_gui_parts::palette;
    use gpui_kit::base::Root;
    use gpui_kit::prelude::*;
    use gpui_kit::{AnyWindowHandle, Bounds, Render, TestAppContext, WindowBounds, WindowOptions};

    use crate::{BoardInput, DragPreview, ids};
    use cardsim_gui_parts::widgets::InfoCard;

    /// 起きたことの記録。
    pub(crate) type Log = Rc<RefCell<Vec<String>>>;

    /// 部品が返した入力を順に記録する。
    pub(crate) fn recording(log: &Log) -> BoardInput {
        let (a, b, c, d, e) = (
            log.clone(),
            log.clone(),
            log.clone(),
            log.clone(),
            log.clone(),
        );
        BoardInput {
            inspect: Rc::new(move |(_, card): &(Zone, InfoCard), _, _| {
                a.borrow_mut().push(format!("inspect {}", card.info.name));
            }),
            inspect_crest: Rc::new(|_: &(cardsim_app::CrestKey, InfoCard), _, _| {}),
            press: Rc::new(move |zone: &Zone, _, _| {
                b.borrow_mut().push(format!("press {}", ids::zone(*zone)));
            }),
            drop: Rc::new(move |&(from, onto): &(Zone, Zone), _, _| {
                c.borrow_mut()
                    .push(format!("drop {} {}", ids::zone(from), ids::zone(onto)));
            }),
            drag: Rc::new(move |card, _, cx| {
                d.borrow_mut()
                    .push(format!("drag {}", ids::zone(card.from)));
                cx.new(|_| DragPreview::new(card, |_| {}))
            }),
            cancel: Rc::new(move |(): &(), _, _| e.borrow_mut().push("cancel".to_string())),
            end_turn: Rc::new(|(): &(), _, _| {}),
            latest: Rc::new(|(): &(), _, _| {}),
            extra_pp: Rc::new(|(): &(), _, _| {}),
            mode: Rc::new(|_: &usize, _, _| {}),
            fuse: Rc::new(|(): &(), _, _| {}),
            card_action: Rc::new(|_: &cardsim_app::Action, _, _| {}),
            mulligan_inspect: Rc::new(|_: &(Seat, InfoCard), _, _| {}),
            mulligan_swap: Rc::new(|_: &(Seat, usize, bool), _, _| {}),
            mulligan_decide: Rc::new(|_: &Seat, _, _| {}),
        }
    }

    /// `build` のビューを、画面いっぱいのテスト用のウィンドウで開く。
    pub(crate) fn open<V: Render>(
        cx: &mut TestAppContext,
        build: impl FnOnce() -> V + 'static,
    ) -> AnyWindowHandle {
        let options = cx.update(|cx| {
            gpui_kit::init(cx);
            palette::set_theme(Theme::default(), cx);
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::maximized(None, cx))),
                ..Default::default()
            }
        });
        let task =
            cx.update(|cx| gpui_kit::open_window(options, cx, move |_, cx| cx.new(|_| build())));
        let (window, _) = cx
            .foreground_executor()
            .block_test(task)
            .expect("open the test window");
        window.downcast::<Root>().expect("a Base Root").into()
    }
}
