//! 画面から別の画面へ渡す頼み。
//!
//! 画面は宛先の画面の型を知らない。`Shared::requests` に預け、枠が取り出して宛先へ渡す。
//! 複製できないもの（対局など）を運ぶので、gpui の action ではなくこの箱で渡す。
//! 頼みは1つだけ預かり、枠が取り出したら消える。

use cardsim_app::{Match, ScreenName};
use gpui_kit::{AppContext as _, Context, Entity};

/// 画面から別の画面へ渡す頼み。
pub enum Request {
    /// 盤面検証で開いてほしい対局と、題名に足す名前。
    /// `title` は名前が無いときにタブへ出す語（「記録 #12」）。
    /// `name` はDBに付いている名前。付いていなければ `None`。
    OpenMatch {
        game: Match,
        title: String,
        name: Option<String>,
    },
}

impl Request {
    /// 頼みを届ける画面。
    pub fn screen(&self) -> ScreenName {
        match self {
            Self::OpenMatch { .. } => ScreenName::Play,
        }
    }
}

/// 画面が枠に預ける頼み。1つだけ預かる。
#[derive(Default)]
pub struct Requests {
    pending: Option<Request>,
}

impl Requests {
    /// 頼みを預ける。前の頼みは捨てる。
    pub fn put(&mut self, request: Request, cx: &mut Context<Self>) {
        self.pending = Some(request);
        cx.notify();
    }

    /// 預かった頼みを取り出す。1回だけ。
    pub fn take(&mut self) -> Option<Request> {
        self.pending.take()
    }
}

/// 画面の `Entity` として預かりを作る。
pub(crate) fn new(cx: &mut gpui_kit::App) -> Entity<Requests> {
    cx.new(|_| Requests::default())
}
