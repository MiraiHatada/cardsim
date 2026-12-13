//! 枠が画面に求めるもの。

use cardsim_app::{MenuName, Notice, ScreenName};
use gpui_kit::prelude::*;
use gpui_kit::{
    Action, AnyElement, AnyEntity, AnyView, App, Context, Entity, FocusHandle, Focusable,
    Subscription, Window,
};

#[cfg(feature = "control")]
use crate::control::Controlled;
use crate::{Request, Shared, Shell};

/// 外から操作する口の無いビルドでは、画面に何も求めない。
#[cfg(not(feature = "control"))]
pub trait Controlled {}

#[cfg(not(feature = "control"))]
impl<V> Controlled for V {}

/// 左の一覧に並ぶ画面1つ。
///
/// 枠はここにあるものだけを読み、画面の `cx.notify()` を受けて読み直す。
/// 画面は初めて前に出たときに作られ、アプリを終えるまで残る。
/// 移って戻っても、絞り込みやスクロールの位置はそのまま。
///
/// [`Focusable`] が返すものは、画面が前に出たときとメニューを閉じたときのフォーカスの戻り先で、メニューで選んだ操作もそこへ送る。
pub trait Screen: Render + Focusable + Controlled + Sized {
    const NAME: ScreenName;

    /// ウィンドウの題名に足す語（開いている記録の名前など）。
    fn title_detail(&self, _cx: &App) -> Option<String> {
        None
    }

    /// メニューバーに足す項目。
    fn menus(&self, _cx: &App) -> ScreenMenus {
        ScreenMenus::default()
    }

    /// ステータスバーの左に出す、この画面の状態。
    fn status(&self, _cx: &App) -> Option<AnyElement> {
        None
    }

    /// 保存していないものの数。ウィンドウを閉じる前に聞くかの判断に使う。
    fn unsaved_count(&self, _cx: &App) -> usize {
        0
    }

    /// 枠が届ける頼みを受け取る。断るなら理由の知らせを返す。
    ///
    /// 頼みが届くのは、`Request::screen` が指す画面だけ。ほかの画面の既定の実装は、届くはずの無い頼みなので落とす。
    fn accept(&mut self, _request: Request, _cx: &mut Context<Self>) -> Result<(), Notice> {
        debug_assert!(false, "this screen does not take requests");
        Ok(())
    }
}

/// 画面がメニューバーに足す項目。
#[derive(Default)]
pub struct ScreenMenus {
    /// 「ファイル」の先頭に入る。
    pub file: Vec<MenuItem>,
    /// 「編集」に入る。空なら見出しを薄くする。
    pub edit: Vec<MenuItem>,
    /// この画面だけのメニュー。「画面」と「表示」の間に入る。
    pub own: Option<(MenuName, Vec<MenuItem>)>,
    /// 「表示」の先頭に入る。
    pub view: Vec<MenuItem>,
}

/// メニューの項目。
pub enum MenuItem {
    Separator,
    /// 選ぶと `action` を送る。`enabled` が偽なら選べない。
    Action {
        label: String,
        action: Box<dyn Action>,
        enabled: bool,
    },
    /// 今の状態に印を付ける項目。
    Check {
        label: String,
        action: Box<dyn Action>,
        checked: bool,
    },
}

impl MenuItem {
    pub fn action(label: impl Into<String>, action: impl Action) -> Self {
        Self::enabled_if(true, label, action)
    }

    pub fn enabled_if(enabled: bool, label: impl Into<String>, action: impl Action) -> Self {
        Self::Action {
            label: label.into(),
            action: Box::new(action),
            enabled,
        }
    }

    pub fn check(checked: bool, label: impl Into<String>, action: impl Action) -> Self {
        Self::Check {
            label: label.into(),
            action: Box::new(action),
            checked,
        }
    }
}

type Build = Box<dyn FnOnce(&Shared, &mut Window, &mut App) -> Box<dyn ScreenHandle>>;

/// 入口が枠に渡す、画面の作り方。
pub struct ScreenEntry {
    pub(crate) name: ScreenName,
    pub(crate) build: Build,
}

impl ScreenEntry {
    /// `build` は、画面が初めて前に出るときに1回呼ばれる。
    pub fn new<S: Screen>(
        build: impl FnOnce(Shared, &mut Window, &mut Context<S>) -> S + 'static,
    ) -> Self {
        Self {
            name: S::NAME,
            build: Box::new(move |shared, window, cx| {
                let shared = shared.clone();
                Box::new(cx.new(|cx| build(shared, window, cx)))
            }),
        }
    }
}

/// 型を消した画面。[`Screen`] を満たす型の `Entity` が実装する。
pub(crate) trait ScreenHandle {
    fn view(&self) -> AnyView;
    fn entity(&self) -> AnyEntity;
    /// 画面が変わるたびに、枠が題名を合わせて描き直す。
    fn observe(&self, window: &mut Window, cx: &mut Context<Shell>) -> Subscription;
    fn focus_handle(&self, cx: &App) -> FocusHandle;
    fn title_detail(&self, cx: &App) -> Option<String>;
    fn menus(&self, cx: &App) -> ScreenMenus;
    fn status(&self, cx: &App) -> Option<AnyElement>;
    fn unsaved_count(&self, cx: &App) -> usize;
    fn accept(&self, request: Request, cx: &mut Context<Shell>) -> Result<(), Notice>;
    #[cfg(feature = "control")]
    fn state(&self, cx: &App) -> serde_json::Value;
    #[cfg(feature = "control")]
    fn set_drag_frames(&self, on: bool, cx: &mut App);
    #[cfg(feature = "control")]
    fn input(&self, id: &str, cx: &App) -> Option<gpui_kit::component::input::AnyInputState>;
}

impl<S: Screen> ScreenHandle for Entity<S> {
    fn view(&self) -> AnyView {
        self.clone().into()
    }

    fn entity(&self) -> AnyEntity {
        self.clone().into_any()
    }

    fn observe(&self, window: &mut Window, cx: &mut Context<Shell>) -> Subscription {
        cx.observe_in(self, window, |shell, _, window, cx| {
            shell.sync_title(window, cx);
            cx.notify();
        })
    }

    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.read(cx).focus_handle(cx)
    }

    fn title_detail(&self, cx: &App) -> Option<String> {
        self.read(cx).title_detail(cx)
    }

    fn menus(&self, cx: &App) -> ScreenMenus {
        self.read(cx).menus(cx)
    }

    fn status(&self, cx: &App) -> Option<AnyElement> {
        self.read(cx).status(cx)
    }

    fn unsaved_count(&self, cx: &App) -> usize {
        self.read(cx).unsaved_count(cx)
    }

    fn accept(&self, request: Request, cx: &mut Context<Shell>) -> Result<(), Notice> {
        self.update(cx, |screen, cx| screen.accept(request, cx))
    }

    #[cfg(feature = "control")]
    fn state(&self, cx: &App) -> serde_json::Value {
        self.read(cx).state(cx)
    }

    #[cfg(feature = "control")]
    fn set_drag_frames(&self, on: bool, cx: &mut App) {
        self.update(cx, |screen, cx| screen.set_drag_frames(on, cx));
    }

    #[cfg(feature = "control")]
    fn input(&self, id: &str, cx: &App) -> Option<gpui_kit::component::input::AnyInputState> {
        self.read(cx).input(id, cx)
    }
}
