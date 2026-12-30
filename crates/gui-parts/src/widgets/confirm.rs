//! 取り消せない操作の前に表示する確認ダイアログ。
//!
//! 画面は [`Confirm`] を渡して [`Answer`] を待つ。箱は窓のいちばん手前に描く。
//! 表示中は後ろの画面へのマウスとキーの入力を遮り、次の問いも重ねない。
//! 既定のボタンは、保存できるなら保存、できなければキャンセル。呼び出し側からは変更できない。

use std::rc::Rc;

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, KeyDownEvent,
    ParentElement, PromptButton, PromptLevel, PromptResponse, Render, Role, SharedString,
    TestSupportExt as _, Window, div, px,
};

use crate::mark::close_mark;
use crate::palette;
use crate::palette::Palette;
use crate::widgets::modal::{DialogFrame, button_row};
use crate::widgets::{Handler, ModalButton, labelled};

/// ダイアログのID。箱は末尾に `-box` を付ける。
pub const CONFIRM: &str = "confirm";
/// 問いの補足。
pub const CONFIRM_MESSAGE: &str = "confirm-message";
/// ✕。取り消す。
pub const CONFIRM_CLOSE: &str = "confirm-close";
/// 取り消せない操作のボタン。
pub const CONFIRM_LOSE: &str = "confirm-lose";
/// 保存して進むボタン。
pub const CONFIRM_SAVE: &str = "confirm-save";
/// 取り消すボタン。
pub const CONFIRM_CANCEL: &str = "confirm-cancel";

/// 箱の幅。
const WIDTH: f32 = 440.;
/// 箱の端から中身までの空き。
const PAD: f32 = 18.;

/// 確認する内容。`title` に問い、`message` に操作によって失うものを書く。
pub struct Confirm {
    pub title: SharedString,
    pub message: SharedString,
    /// 取り消せない操作のボタンの文字。
    pub lose: SharedString,
    /// 保存して進むボタンの文字。保存できない場合は `None`。
    pub save: Option<SharedString>,
    /// 取り消すボタンの文字。
    pub cancel: SharedString,
}

/// 確認のダイアログへの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 取り消し。Escや✕で閉じた場合と、答える前にダイアログが消えた場合も含む。
    Cancel,
    /// 保存して進む。
    Save,
    /// 失うことを承知で進む。
    Lose,
}

/// 確認のダイアログを使えるようにする。ウィンドウを開く前に1回呼ぶ。
pub fn init(cx: &mut App) {
    cx.set_prompt_builder(|_, title, message, answers, handle, window, cx| {
        let view = cx.new(|cx| ConfirmView::new(title, message, answers, cx));
        handle.with_view(view, window, cx)
    });
}

/// 確認のダイアログを出し、答えを待つ。
///
/// 答えるとフォーカスは元の位置に戻る。別の問いが出ていれば、新しい問いは表示せずに [`Answer::Cancel`] を返す。
pub fn confirm(
    question: Confirm,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = Answer> + use<> {
    let asked = (!window.has_active_prompt()).then(|| ask(question, window, cx));
    async move {
        match asked {
            Some(answer) => answer.await,
            None => Answer::Cancel,
        }
    }
}

/// 問いを出し、答えを待つ。
fn ask(
    question: Confirm,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = Answer> + use<> {
    // 並びは左から。`ConfirmView` はボタンの種類で役割を見分ける。
    let mut answers = vec![(Answer::Lose, PromptButton::new(question.lose))];
    if let Some(save) = question.save {
        answers.push((Answer::Save, PromptButton::ok(save)));
    }
    answers.push((Answer::Cancel, PromptButton::cancel(question.cancel)));
    let (meanings, buttons): (Vec<Answer>, Vec<PromptButton>) = answers.into_iter().unzip();
    let receiver = window.prompt(
        PromptLevel::Warning,
        &question.title,
        Some(&question.message),
        &buttons,
        cx,
    );
    async move {
        receiver
            .await
            .ok()
            .and_then(|index| meanings.get(index).copied())
            .unwrap_or(Answer::Cancel)
    }
}

/// 確認のダイアログのビュー。
struct ConfirmView {
    title: SharedString,
    message: SharedString,
    answers: Vec<(PromptButton, FocusHandle)>,
    focus: FocusHandle,
}

impl ConfirmView {
    fn new(
        title: &str,
        message: Option<&str>,
        answers: &[PromptButton],
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            title: title.to_string().into(),
            message: message.unwrap_or_default().to_string().into(),
            answers: answers
                .iter()
                .map(|answer| (answer.clone(), cx.focus_handle()))
                .collect(),
            focus: cx.focus_handle(),
        }
    }

    /// フォーカスがボタンから外れていたら、既定のボタンへ戻す。
    ///
    /// 問いが出た後にメニューが閉じたり画面が切り替わったりすると、後ろの画面にフォーカスが移ることがある。
    /// キー入力は再描画後に届くので、描画のたびにフォーカスを確かめる。
    fn hold_focus(&self, window: &mut Window, cx: &mut App) {
        if !self
            .answers
            .iter()
            .any(|(_, focus)| focus.is_focused(window))
        {
            window.focus(&self.focus_handle(cx), cx);
        }
    }

    /// 左右の矢印で、隣のボタンへ移る。端では反対の端へ回る。
    fn step(&self, forward: bool, window: &mut Window, cx: &mut App) {
        let count = self.answers.len();
        let Some(at) = self
            .answers
            .iter()
            .position(|(_, focus)| focus.is_focused(window))
        else {
            return;
        };
        let next = if forward { at + 1 } else { at + count - 1 } % count;
        window.focus(&self.answers[next].1, cx);
    }
}

impl EventEmitter<PromptResponse> for ConfirmView {}

impl Focusable for ConfirmView {
    /// 既定のボタン。出したときにここへフォーカスが当たる。
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        let of = |wanted: fn(&PromptButton) -> bool| {
            self.answers
                .iter()
                .find(|(answer, _)| wanted(answer))
                .map(|(_, focus)| focus.clone())
        };
        of(|answer| matches!(answer, PromptButton::Ok(_)))
            .or_else(|| of(PromptButton::is_cancel))
            .unwrap_or_else(|| self.focus.clone())
    }
}

impl Render for ConfirmView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.hold_focus(window, cx);
        let palette = palette::current(cx);
        let respond = |index: usize| {
            Rc::new(cx.listener(move |_, (): &(), _, cx| cx.emit(PromptResponse(index))))
        };
        let buttons = self
            .answers
            .iter()
            .enumerate()
            .map(|(index, (answer, focus))| {
                let label = answer.label().to_string();
                match answer {
                    PromptButton::Other(_) => {
                        ModalButton::new(CONFIRM_LOSE, label, respond(index)).danger()
                    }
                    PromptButton::Ok(_) => ModalButton::new(CONFIRM_SAVE, label, respond(index))
                        .primary()
                        .far(),
                    PromptButton::Cancel(_) => {
                        ModalButton::new(CONFIRM_CANCEL, label, respond(index)).far()
                    }
                }
                .focus(focus.clone())
            })
            .collect();
        let cancel = self
            .answers
            .iter()
            .position(|(answer, _)| answer.is_cancel())
            .unwrap_or_default();
        let cancel_label = self
            .answers
            .get(cancel)
            .map(|(answer, _)| answer.label().clone())
            .unwrap_or_default();
        let message = labelled(CONFIRM_MESSAGE, Role::Label, self.message.clone())
            .px(px(PAD))
            .pt(px(6.))
            .pb(px(22.))
            .text_size(px(13.))
            .line_height(px(20.))
            .child(self.message.clone())
            .test_support()
            .into_any_element();
        div()
            .size_full()
            // 箱の余白を押しても、ボタンからフォーカスを外さない。
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let forward = match event.keystroke.key.as_str() {
                    "right" => true,
                    "left" => false,
                    _ => return,
                };
                cx.stop_propagation();
                this.step(forward, window, cx);
            }))
            .child(DialogFrame {
                palette,
                id: CONFIRM,
                name: self.title.clone(),
                width: WIDTH,
                focus: self.focus.clone(),
                close: respond(cancel),
                shaded: true,
                rows: vec![
                    heading(palette, self.title.clone(), cancel_label, respond(cancel)),
                    message,
                    button_row(palette, buttons)
                        .px(px(PAD))
                        .pb(px(PAD))
                        .into_any_element(),
                ],
            })
    }
}

/// 問いの見出しと✕。見出しは1行で、長い名前が入って収まらなければ、問いの終わりが残るように途中を「…」にする。
fn heading(
    palette: &'static Palette,
    title: SharedString,
    close_label: SharedString,
    close: Handler<()>,
) -> AnyElement {
    h_flex()
        .flex_none()
        .items_start()
        .gap(px(8.))
        .pt(px(PAD))
        .pl(px(PAD))
        .pr(px(10.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(16.))
                .line_height(px(24.))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis_middle()
                .child(title),
        )
        .child(close_mark(
            palette,
            CONFIRM_CLOSE,
            close_label,
            22.,
            None,
            close,
        ))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AnyWindowHandle, Entity, Task, TestAppContext, WindowOptions};

    use super::*;
    use crate::widgets::{ButtonRole, RoleButton};

    /// 後ろの画面。ボタンを1つ持ち、押された回数を数える。
    struct Behind {
        focus: FocusHandle,
        pressed: Rc<Cell<usize>>,
    }

    impl Render for Behind {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let pressed = self.pressed.clone();
            div().size_full().child(
                RoleButton::new(palette::current(cx), "behind", ButtonRole::Normal, "behind")
                    .focus(Some(self.focus.clone()))
                    .on_click(move |_, _, _| pressed.set(pressed.get() + 1)),
            )
        }
    }

    struct Opened {
        handle: AnyWindowHandle,
        behind: Entity<Behind>,
        pressed: Rc<Cell<usize>>,
    }

    /// 後ろの画面のボタンにフォーカスを当てて開く。
    fn open(cx: &mut TestAppContext) -> Opened {
        cx.update(|cx| {
            gpui_kit::init(cx);
            palette::set_theme(cardsim_app::Theme::default(), cx);
            init(cx);
        });
        let pressed = Rc::new(Cell::new(0));
        let count = pressed.clone();
        let task = cx.update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    window.focus(&focus, cx);
                    Behind {
                        focus,
                        pressed: count,
                    }
                })
            })
        });
        let (window, behind) = cx
            .foreground_executor()
            .block_test(task)
            .expect("open the test window");
        Opened {
            handle: window,
            behind,
            pressed,
        }
    }

    impl Opened {
        fn ask(&self, cx: &mut TestAppContext, save: bool) -> Task<Answer> {
            self.ask_titled(cx, "title".into(), save)
        }

        fn ask_titled(
            &self,
            cx: &mut TestAppContext,
            title: SharedString,
            save: bool,
        ) -> Task<Answer> {
            let question = Confirm {
                title,
                message: "message".into(),
                lose: "lose".into(),
                save: save.then(|| "save".into()),
                cancel: "cancel".into(),
            };
            let answer = cx
                .update_window(self.handle, |_, window, cx| {
                    let answer = confirm(question, window, cx);
                    window.render_frame(cx);
                    answer
                })
                .expect("the window is open");
            cx.foreground_executor().spawn(answer)
        }

        fn press(&self, cx: &mut TestAppContext, key: &str) {
            cx.update_window(self.handle, |_, window, cx| {
                window.press(key, cx);
                window.render_frame(cx);
            })
            .expect("the window is open");
        }

        fn click(&self, cx: &mut TestAppContext, id: &'static str) {
            cx.update_window(self.handle, |_, window, cx| {
                window.click(id, cx);
                window.render_frame(cx);
            })
            .expect("the window is open");
        }

        /// フォーカスのあるボタン。
        fn focused(&self, cx: &mut TestAppContext) -> Vec<&'static str> {
            cx.update_window(self.handle, |_, window, _| {
                [CONFIRM_LOSE, CONFIRM_SAVE, CONFIRM_CANCEL, "behind"]
                    .into_iter()
                    .filter(|id| {
                        window
                            .try_find(*id)
                            .is_some_and(|button| button.focused() == Some(true))
                    })
                    .collect()
            })
            .expect("the window is open")
        }
    }

    fn answered(cx: &TestAppContext, answer: Task<Answer>) -> Answer {
        cx.foreground_executor().block_test(answer)
    }

    /// 保存できるなら保存する側、できなければ取り消す側が既定になり、Enterで選ばれる。
    #[gpui_kit::test]
    fn enter_never_loses_anything(cx: &mut TestAppContext) {
        let opened = open(cx);
        for (save, button, expected) in [
            (true, CONFIRM_SAVE, Answer::Save),
            (false, CONFIRM_CANCEL, Answer::Cancel),
        ] {
            let answer = opened.ask(cx, save);
            assert_eq!(opened.focused(cx), [button]);
            opened.press(cx, "enter");
            assert_eq!(answered(cx, answer), expected);
        }
    }

    /// Escと✕は取り消す側の答えになり、フォーカスは出す前の所へ戻る。
    #[gpui_kit::test]
    fn escape_and_the_close_mark_cancel_and_give_the_focus_back(cx: &mut TestAppContext) {
        let opened = open(cx);
        for by_key in [true, false] {
            let answer = opened.ask(cx, true);
            if by_key {
                opened.press(cx, "escape");
            } else {
                opened.click(cx, CONFIRM_CLOSE);
            }
            assert_eq!(answered(cx, answer), Answer::Cancel);
            let back = cx.update_window(opened.handle, |_, window, cx| {
                opened.behind.read(cx).focus.is_focused(window)
            });
            assert!(back.expect("the window is open"), "the focus comes back");
        }
    }

    /// 後ろの画面にフォーカスが移っても、キー入力は確認ダイアログに届く。
    #[gpui_kit::test]
    fn a_focus_taken_by_the_screen_behind_comes_back(cx: &mut TestAppContext) {
        let opened = open(cx);
        let answer = opened.ask(cx, true);
        cx.update_window(opened.handle, |_, window, cx| {
            let behind = opened.behind.read(cx).focus.clone();
            window.focus(&behind, cx);
        })
        .expect("the window is open");
        opened.press(cx, "enter");
        assert_eq!(opened.pressed.get(), 0, "the screen behind gets no key");
        assert_eq!(answered(cx, answer), Answer::Save);
    }

    /// 2つ目の問いは表示せずに取り消し、最初の問いにはそのまま答えられる。
    #[gpui_kit::test]
    fn a_second_question_is_cancelled_and_the_first_one_stays(cx: &mut TestAppContext) {
        let opened = open(cx);
        let first = opened.ask(cx, true);
        let second = opened.ask(cx, false);
        assert_eq!(answered(cx, second), Answer::Cancel);
        assert_eq!(opened.focused(cx), [CONFIRM_SAVE]);
        opened.press(cx, "enter");
        assert_eq!(answered(cx, first), Answer::Save);
    }

    /// 見出しに長い名前が入っても、箱の高さは変わらず、ボタンは箱の中に残る。
    #[gpui_kit::test]
    fn a_long_title_keeps_the_buttons_in_the_box(cx: &mut TestAppContext) {
        let opened = open(cx);
        let mut heights = Vec::new();
        for length in [1000, 5000] {
            let answer = opened.ask_titled(cx, "name ".repeat(length / 5).into(), true);
            let (frame, button) = cx
                .update_window(opened.handle, |_, window, _| {
                    let frame = window.find("confirm-box").bounds();
                    (frame, window.find(CONFIRM_SAVE).bounds())
                })
                .expect("the window is open");
            assert!(button.bottom() < frame.bottom(), "{button:?} in {frame:?}");
            heights.push(frame.size.height);
            opened.press(cx, "escape");
            assert_eq!(answered(cx, answer), Answer::Cancel);
        }
        assert_eq!(heights[0], heights[1], "the title stops growing");
    }

    /// Tabと左右の矢印は、ダイアログの中のボタンだけを回る。後ろのボタンは押せない。
    #[gpui_kit::test]
    fn the_keys_go_round_inside_the_dialog(cx: &mut TestAppContext) {
        let opened = open(cx);
        let answer = opened.ask(cx, true);
        for (forward, back) in [("tab", "shift-tab"), ("right", "left")] {
            for expected in [CONFIRM_CANCEL, CONFIRM_LOSE, CONFIRM_SAVE, CONFIRM_CANCEL] {
                opened.press(cx, forward);
                assert_eq!(opened.focused(cx), [expected], "{forward}");
            }
            for expected in [CONFIRM_SAVE, CONFIRM_LOSE, CONFIRM_CANCEL, CONFIRM_SAVE] {
                opened.press(cx, back);
                assert_eq!(opened.focused(cx), [expected], "{back}");
            }
        }
        opened.click(cx, CONFIRM_MESSAGE);
        assert_eq!(
            opened.focused(cx),
            [CONFIRM_SAVE],
            "pressing the text keeps the focus"
        );
        opened.click(cx, "behind");
        assert_eq!(opened.pressed.get(), 0, "the screen behind is covered");
        opened.press(cx, "left");
        opened.press(cx, "space");
        assert_eq!(answered(cx, answer), Answer::Lose);
    }
}
