//! テキスト入力のIME変換を検査する。
//!
//! 対戦画面には入力欄が無いため、gpui-component の `Input` を持つテスト画面を使う。
//! `TestInput::compose_text` で未確定の文字、`commit_text` で確定文字を入力する。
//! 範囲の単位はUTF-16。
//! OSの候補ウィンドウとフォーカスの変化は手動で確かめる。

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, Bounds, Context, ElementInputHandler, Entity, IntoElement, Render,
    TestAppContext, Window, WindowBounds, WindowOptions, base::Root, div, test::TestInput,
    test::TestWindowExt as _,
};

/// テストが選ぶ id（`<screen>-<field>`、ASCII）。
const NAME: &str = "wizard-deck-name";

struct Form {
    name: Entity<InputState>,
}

impl Form {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("デッキの名前"));
        Self { name }
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // gpui-component の Input は自分の id で自分を観測する（`.test_support()` は要らない）。
        div().size_full().child(Input::new(&self.name).id(NAME))
    }
}

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Form>) {
    cx.update(cardsim_gui_frame::init);
    cx.update(|cx: &mut App| {
        let (window, view) = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::maximized(None, cx))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Form::new(window, cx)),
        )
        .expect("open the test window");
        (window.downcast::<Root>().expect("a Base Root").into(), view)
    })
}

#[gpui_kit::test]
fn composing_then_committing_japanese_fills_the_input(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, window, cx| {
        window.click(NAME, cx); // focus the input through the real hit test
        let state = view.read(cx).name.clone();
        let bounds = window.find(NAME).bounds();
        let mut input = TestInput::new(ElementInputHandler::new(bounds, state.clone()), window);

        // 変換中：ひらがな、次にカタカナ。どちらも変換中のまま。
        input.compose_text(None, "てすと", Some(3..3), cx);
        assert_eq!(input.marked_text_range(cx), Some(0..3));
        input.compose_text(None, "テスト", Some(3..3), cx);
        assert_eq!(input.marked_text_range(cx), Some(0..3));
        // 確定：変換中の文字が1度だけ置き換わり、何も変換中に残らない。
        input.commit_text("テスト用ロイヤル", cx);
        assert_eq!(input.marked_text_range(cx), None);
        drop(input);

        // 観測要素の木構造（`gui-ctl tree` の出力）と入力状態から値を確認する。
        assert_eq!(window.find(NAME).value(), Some("テスト用ロイヤル"));
        assert_eq!(state.read(cx).value().as_ref(), "テスト用ロイヤル");
    })
    .unwrap();
}
