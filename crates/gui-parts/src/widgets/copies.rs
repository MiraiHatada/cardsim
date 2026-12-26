//! 札と行に表示する枚数と増減ボタン。
//!
//! 部品は [`CardPress`] を通知するだけで、枚数を変えない。
//! 上限やデッキのルールは呼び出し側が扱う。追加できるかは [`CopyEdit::can_add`] で渡す。

use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Div, FontWeight, MouseButton, Role, SharedString, Stateful,
    TestSupportExt as _, div, px,
};

use super::{CardFace, CardFrame, CardSize, Handler, Ui, card, labelled};
use crate::palette::Palette;

/// 札や行のクリックで通知する操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardPress {
    /// カードを選ぶ。
    Pick,
    /// 1枚入れる。
    Add,
    /// 1枚抜く。
    Remove,
}

/// 枚数を増減する操作。
#[derive(Clone)]
pub struct CopyEdit {
    /// あと1枚入れられるか。`false` なら ＋ を薄くし、`Add` を知らせない。
    pub can_add: bool,
    /// − と ＋ のアクセシビリティ名。
    pub remove_label: SharedString,
    pub add_label: SharedString,
    pub press: Handler<CardPress>,
}

/// − と ＋ の一辺。
const BUTTON: f32 = 20.;
/// 札の枚数の枠の高さ、絵の下端からの距離、角の丸み。
const PLATE_H: f32 = 24.;
const PLATE_BOTTOM: f32 = 4.;
const PLATE_RADIUS: f32 = 6.;
/// − と ＋ が無いときの枠の左右の余白。
const PLATE_PAD: f32 = 12.;
/// − と ＋ が数字の余白へ入り込む幅。数字との間を5にする。
const TUCK: f32 = PLATE_PAD - 5.;
/// 枠の地の不透明度。
const PLATE_GROUND: f32 = 0.86;
/// 押せない − と ＋ の不透明度。
const OFF: f32 = 0.35;

/// 枚数付きの札。枚数と増減ボタンのIDは、`id` に `-count`・`-minus`・`-plus` を付けて作る。
///
/// 増減ボタン以外を1回押すと `Pick`、追加できる札をダブルクリックすると `Add` を通知する。
/// − と ＋ は選択中かホバー中に表示する。枠と数字が同時に変わらないよう、ボタンは `Pick` を通知しない。
/// ドラッグ・ドロップの処理と `.test_support()` は呼び出し側が付ける。
pub fn counted_card(
    ui: Ui,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    size: CardSize,
    face: &CardFace,
    frame: CardFrame,
    count: u8,
    edit: CopyEdit,
) -> Stateful<Div> {
    let id = id.into();
    let edit = CopyEdit {
        can_add: edit.can_add && !face.unusable,
        ..edit
    };
    let picked = frame == CardFrame::Picked;
    let plate = div()
        .absolute()
        .left_0()
        .right_0()
        .top(px(size.art_bottom() - PLATE_BOTTOM - PLATE_H))
        .flex()
        .justify_center()
        .child(plate(ui.palette, &id, count, picked, &edit));
    let double = edit.can_add.then_some(CardPress::Add);
    card(ui, id.clone(), label, size, face, frame)
        .group(id)
        .on_click(on_card_click(edit.press, double))
        .child(plate)
}

/// 札の枚数の枠。`open` が `false` ならホバーするまで − と ＋ を隠す。
///
/// − と ＋ は隠している間も場所を取るので、出しても数字は動かない。
fn plate(
    palette: &'static Palette,
    id: &SharedString,
    count: u8,
    open: bool,
    edit: &CopyEdit,
) -> Div {
    let ground = palette.background.opacity(PLATE_GROUND);
    let group = id.clone();
    let reveal = move |button: Stateful<Div>| {
        button.when(!open, |button| {
            button
                .invisible()
                .group_hover(group.clone(), Styled::visible)
        })
    };
    let number = number(id, count)
        .px(px(PLATE_PAD))
        .h(px(PLATE_H))
        .rounded(px(PLATE_RADIUS))
        // ボタンを出すときは数字の背景を透過させ、枠と重なって濃くなるのを防ぐ。
        .when(!open, |number| {
            number.bg(ground).group_hover(id.clone(), |style| {
                style.bg(palette.background.opacity(0.)).visible()
            })
        })
        .when(!open && count == 0, Styled::invisible);
    div()
        .flex()
        .items_center()
        .h(px(PLATE_H))
        .px(px(2.))
        .rounded(px(PLATE_RADIUS))
        .text_color(palette.text)
        .map(|plate| {
            if open {
                plate.bg(ground)
            } else {
                plate.group_hover(id.clone(), move |style| style.bg(ground))
            }
        })
        .child(minus(palette, id, count, edit, |button| {
            reveal(button.mr(px(-TUCK)))
        }))
        .child(number.test_support())
        .child(plus(palette, id, edit, |button| {
            reveal(button.ml(px(-TUCK)))
        }))
}

/// 行の右端に枚数を表示する。`edit` が無くてもボタンの幅を確保し、数字の位置を揃える。
pub(super) fn row_copies(
    palette: &'static Palette,
    id: &SharedString,
    count: u8,
    edit: Option<&CopyEdit>,
) -> AnyElement {
    let slot = || div().flex_none().w(px(BUTTON));
    let (minus, plus) = match edit {
        Some(edit) => (
            minus(palette, id, count, edit, |button| button),
            plus(palette, id, edit, |button| button),
        ),
        None => (slot().into_any_element(), slot().into_any_element()),
    };
    div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(5.))
        .mr(px(-4.))
        .text_color(palette.text)
        .child(minus)
        .child(number(id, count).test_support())
        .child(plus)
        .into_any_element()
}

/// 枚数の数字。
fn number(id: &SharedString, count: u8) -> Stateful<Div> {
    labelled(format!("{id}-count"), Role::Label, count.to_string())
        .flex_none()
        .min_w(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .line_height(px(BUTTON))
        .font_weight(FontWeight::SEMIBOLD)
        .child(count.to_string())
}

fn minus(
    palette: &'static Palette,
    id: &SharedString,
    count: u8,
    edit: &CopyEdit,
    style: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
) -> AnyElement {
    let press = (count > 0).then_some(CardPress::Remove);
    let id = format!("{id}-minus");
    copy_button(
        palette,
        id,
        &edit.remove_label,
        "−",
        press,
        &edit.press,
        style,
    )
}

fn plus(
    palette: &'static Palette,
    id: &SharedString,
    edit: &CopyEdit,
    style: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
) -> AnyElement {
    let press = edit.can_add.then_some(CardPress::Add);
    let id = format!("{id}-plus");
    copy_button(
        palette,
        id,
        &edit.add_label,
        "＋",
        press,
        &edit.press,
        style,
    )
}

/// − または ＋ のボタン。`press` が無ければ薄く表示し、クリックを通知しない。`style` は配置に応じた装飾。
fn copy_button(
    palette: &'static Palette,
    id: String,
    label: &SharedString,
    sign: &'static str,
    press: Option<CardPress>,
    handler: &Handler<CardPress>,
    style: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
) -> AnyElement {
    let handler = handler.clone();
    let button = labelled(id, Role::Button, label.clone())
        .flex_none()
        .size(px(BUTTON))
        .rounded(px(4.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.panel2)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .line_height(px(BUTTON))
        .font_weight(FontWeight::NORMAL)
        .when(press.is_none(), |button| button.opacity(OFF))
        .when(press.is_some(), |button| {
            button.hover(|style| style.bg(palette.mark_hover))
        })
        // 連打や押したままの移動をカードの操作にしない。無効なボタンでもイベントを伝播させない。
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            if let Some(press) = press {
                handler(&press, window, cx);
            }
        })
        .child(sign);
    style(button)
        .test_support()
        .a11y_disabled(press.is_none())
        .into_any_element()
}

/// 札や行のクリック処理。`double` はダブルクリックで通知する操作。
///
/// 続けて4回押したら2回のダブルクリックと数える。
pub(super) fn on_card_click(
    press: Handler<CardPress>,
    double: Option<CardPress>,
) -> impl Fn(&ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static {
    move |event, window, cx| {
        if event.click_count() % 2 == 1 {
            press(&CardPress::Pick, window, cx);
        } else if let Some(double) = double {
            press(&double, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use cardsim_app::{CardKind, Class, Evolution, Labels, Theme};
    use gpui_kit::base::Root;
    use gpui_kit::test::{ClickOptions, TestWindowExt as _};
    use gpui_kit::{
        AnyWindowHandle, App, Context, Pixels, Render, TestAppContext, Window, WindowOptions,
    };

    use super::super::{CardNumbers, CardRow, RowMark, card_row};
    use super::*;
    use crate::art::ArtStore;
    use crate::palette::set_theme;

    type Log = Rc<RefCell<Vec<(&'static str, CardPress)>>>;

    struct Host {
        art: ArtStore,
        log: Log,
        /// 札をつかんだ回数。
        grabs: Rc<Cell<usize>>,
    }

    /// つかんでいる間に描くもの。
    struct Grabbed;

    impl Render for Grabbed {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    impl Host {
        fn edit(&self, name: &'static str, can_add: bool) -> CopyEdit {
            let log = self.log.clone();
            CopyEdit {
                can_add,
                remove_label: "remove".into(),
                add_label: "add".into(),
                press: Rc::new(move |press, _, _| log.borrow_mut().push((name, *press))),
            }
        }

        fn tile(
            &self,
            ui: Ui,
            name: &'static str,
            count: u8,
            can_add: bool,
            unusable: bool,
            frame: CardFrame,
        ) -> AnyElement {
            let face = CardFace {
                name,
                class: Some(Class::Dragon),
                kind: Some(CardKind::Follower),
                image_key: None,
                evolution: Evolution::None,
                cost: Some((1, 1)),
                keywords: Vec::new(),
                numbers: CardNumbers::Blank,
                unusable,
            };
            let edit = self.edit(name, can_add);
            let grabs = self.grabs.clone();
            counted_card(
                ui,
                name,
                name,
                CardSize::tile(112.),
                &face,
                frame,
                count,
                edit,
            )
            .on_drag((), move |(), _, _, cx| {
                grabs.set(grabs.get() + 1);
                cx.new(|_| Grabbed)
            })
            .test_support()
            .into_any_element()
        }

        fn row(
            &self,
            ui: Ui,
            name: &'static str,
            count: u8,
            mark: Option<RowMark>,
            edit: Option<CopyEdit>,
        ) -> AnyElement {
            let row = CardRow {
                name,
                cost: Some((1, 1)),
                image_key: None,
                count,
                mark,
                picked: false,
            };
            card_row(ui, name, name, &row, edit)
                .test_support()
                .into_any_element()
        }
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let ui = Ui {
                palette: crate::palette::current(cx),
                labels: Labels::JA,
                art: &self.art,
                zoom: 1.,
            };
            let plain = CardFrame::Plain;
            div()
                .size_full()
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(self.tile(ui, "tile", 2, true, false, plain))
                        .child(self.tile(ui, "picked", 2, true, false, CardFrame::Picked))
                        .child(self.tile(ui, "none", 0, true, false, plain))
                        .child(self.tile(ui, "full", 3, false, false, plain))
                        .child(self.tile(ui, "banned", 1, true, true, plain)),
                )
                .child(
                    div()
                        .w(px(320.))
                        .child(self.row(ui, "row", 2, None, Some(self.edit("row", true))))
                        .child(self.row(
                            ui,
                            "row-full",
                            3,
                            None,
                            Some(self.edit("row-full", false)),
                        ))
                        .child(self.row(ui, "row-gone", 0, None, Some(self.edit("row-gone", true))))
                        .child(self.row(
                            ui,
                            "row-banned",
                            1,
                            Some(RowMark::Unusable("banned")),
                            Some(self.edit("row-banned", true)),
                        ))
                        .child(self.row(ui, "row-read", 2, None, None)),
                )
        }
    }

    fn open(cx: &mut TestAppContext, grabs: Rc<Cell<usize>>) -> (AnyWindowHandle, Log) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            set_theme(Theme::default(), cx);
        });
        let log = Log::default();
        let host_log = log.clone();
        let task = cx.update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, move |_, cx| {
                cx.new(|_| Host {
                    art: ArtStore::new(None),
                    log: host_log,
                    grabs,
                })
            })
        });
        let (window, _) = cx
            .foreground_executor()
            .block_test(task)
            .expect("open the test window");
        (window.downcast::<Root>().expect("a Base Root").into(), log)
    }

    /// 描画したウィンドウを操作し、通知された操作を順に返す。
    fn run(
        cx: &mut TestAppContext,
        act: impl FnOnce(&mut Window, &mut App),
    ) -> Vec<(&'static str, CardPress)> {
        let (window, log) = open(cx, Rc::default());
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            act(window, cx);
        })
        .expect("the window is open");
        log.take()
    }

    /// 同じ要素を `count` 回クリックする。gpui のイベントには連続クリックの回数が入る。
    fn press_rapidly(window: &mut Window, id: &'static str, count: usize, cx: &mut App) {
        window.click_with_options(id, ClickOptions::new().with_count(count), cx);
    }

    fn center(window: &Window, id: &'static str) -> Pixels {
        window.find(id).bounds().center().x
    }

    #[gpui_kit::test]
    fn a_double_click_anywhere_on_a_card_adds_one_copy(cx: &mut TestAppContext) {
        let presses = run(cx, |window, cx| {
            press_rapidly(window, "tile", 2, cx);
            press_rapidly(window, "tile-count", 2, cx);
        });
        let once = [("tile", CardPress::Pick), ("tile", CardPress::Add)];
        assert_eq!(presses, [once, once].concat());
    }

    #[gpui_kit::test]
    fn a_double_click_on_a_row_removes_one_copy(cx: &mut TestAppContext) {
        let presses = run(cx, |window, cx| {
            press_rapidly(window, "row", 2, cx);
            press_rapidly(window, "row-gone", 2, cx);
        });
        assert_eq!(
            presses,
            [
                ("row", CardPress::Pick),
                ("row", CardPress::Remove),
                ("row-gone", CardPress::Pick),
            ]
        );
    }

    #[gpui_kit::test]
    fn rapid_presses_of_the_buttons_count_one_by_one(cx: &mut TestAppContext) {
        let presses = run(cx, |window, cx| {
            window.hover("tile", cx);
            press_rapidly(window, "tile-minus", 5, cx);
            press_rapidly(window, "tile-plus", 4, cx);
            press_rapidly(window, "row-minus", 3, cx);
        });
        let expected = [
            vec![("tile", CardPress::Remove); 5],
            vec![("tile", CardPress::Add); 4],
            vec![("row", CardPress::Remove); 3],
        ]
        .concat();
        assert_eq!(presses, expected);
    }

    /// − と ＋ からはドラッグを始めず、札そのものからは始める。
    #[gpui_kit::test]
    fn dragging_from_a_button_does_not_grab_the_card(cx: &mut TestAppContext) {
        let grabs = Rc::new(Cell::new(0));
        let (window, log) = open(cx, grabs.clone());
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            for id in ["picked-minus", "picked-plus"] {
                window.drag_to(id, "row", cx);
            }
            assert_eq!(grabs.get(), 0);
            window.drag_to("picked", "row", cx);
            assert_eq!(grabs.get(), 1);
        })
        .expect("the window is open");
        assert_eq!(*log.borrow(), []);
    }

    #[gpui_kit::test]
    fn a_button_that_cannot_be_used_reports_nothing(cx: &mut TestAppContext) {
        let presses = run(cx, |window, cx| {
            for (card, button) in [
                ("full", "full-plus"),
                ("banned", "banned-plus"),
                ("none", "none-minus"),
            ] {
                window.hover(card, cx);
                press_rapidly(window, button, 2, cx);
            }
            for id in ["row-full-plus", "row-banned-plus", "row-gone-minus"] {
                press_rapidly(window, id, 2, cx);
            }
        });
        assert_eq!(presses, []);
    }

    #[gpui_kit::test]
    fn a_double_click_on_a_card_that_takes_no_more_only_picks_it(cx: &mut TestAppContext) {
        let presses = run(cx, |window, cx| {
            press_rapidly(window, "full", 2, cx);
            press_rapidly(window, "banned", 2, cx);
        });
        assert_eq!(
            presses,
            [("full", CardPress::Pick), ("banned", CardPress::Pick)]
        );
    }

    #[gpui_kit::test]
    fn the_buttons_appear_without_moving_the_number(cx: &mut TestAppContext) {
        run(cx, |window, cx| {
            window.hover("row", cx);
            assert!(!window.find("tile-plus").visible());
            assert!(window.find("tile-count").visible());
            assert!(window.find("picked-plus").visible());
            assert!(!window.find("none-count").visible());
            let before = center(window, "tile-count");
            assert_eq!(before, center(window, "tile"));
            assert_eq!(center(window, "picked-count"), center(window, "picked"));

            window.hover("tile", cx);
            assert!(window.find("tile-plus").visible());
            assert!(window.find("tile-minus").visible());
            assert_eq!(center(window, "tile-count"), before);

            window.hover("none", cx);
            assert!(window.find("none-count").visible());
            assert!(!window.find("tile-plus").visible());
        });
    }

    #[gpui_kit::test]
    fn a_read_only_row_keeps_the_number_in_place_and_ignores_presses(cx: &mut TestAppContext) {
        let presses = run(cx, |window, cx| {
            assert!(window.try_find("row-read-plus").is_none());
            assert_eq!(
                center(window, "row-read-count"),
                center(window, "row-count")
            );
            press_rapidly(window, "row-read", 2, cx);
        });
        assert_eq!(presses, []);
    }
}
