//! ウィンドウとその枠（メニューを兼ねるタイトルバー、左の一覧、ステータスバー）を描き、画面間で共有する状態を持つ。
//!
//! | 役割                                             | 実装        |
//! | ------------------------------------------------ | ----------- |
//! | 画面の切り替え、メニュー、フォーカスの戻し、題名 | [`Shell`]   |
//! | 枠が画面に求めるもの                             | [`Screen`]  |
//! | どの画面も使うもの（カード、DB、設定、絵）       | [`Shared`]  |
//! | 枠の要素の見た目                                 | `chrome`    |
//!
//! 枠はどの画面の型も知らない。
//! 画面は [`Screen`] を満たし、入口が [`ScreenEntry`] にして渡す。
//! 画面はほかの画面を知らない。

mod chrome;
/// 外部のプロセスがウィンドウを操作するポート（開発用）。
#[cfg(feature = "control")]
pub mod control;
#[cfg(windows)]
mod hwnd;
pub mod ids;
mod record_name;
mod request;
mod screen;
mod shared;
mod shell;
#[cfg(windows)]
mod system_menu;

pub use chrome::NAV_W;
pub use record_name::{RecordNames, RecordRename};
pub use request::{Request, Requests};
pub use screen::{MenuItem, Screen, ScreenEntry, ScreenMenus};
pub use shared::{Front, SettingsStore, Shared};
pub use shell::{Shell, WindowMode, open};

use cardsim_app::{MenuName, ScreenName, Theme};
use cardsim_gui_parts::palette;
use gpui_kit::{Action, App, KeyBinding};

/// ウィンドウの内側の大きさ（論理ピクセル）。左の一覧を除いた画面の幅は1600。
/// 高さはタイトルバーを含む。
pub const WINDOW_SIZE: (f32, f32) = (1684., 1031.);
/// ウィンドウの内側の最小寸法（論理ピクセル）。メニューの見出しとウィンドウ操作ボタンが重ならない幅を確保する。
pub const WINDOW_MIN_SIZE: (f32, f32) = (640., 400.);

/// `--control` の既定のポート（開発用。`gui-ctl` は指定が無ければこれを使う）。
pub const DEFAULT_CONTROL_PORT: u16 = 7351;

/// 枠のキーコンテキスト。どの画面が前にあっても効く。
const SHELL_KEY_CONTEXT: &str = "Shell";
/// メニューバーのポップアップ専用のキーコンテキスト。画面内の選ぶ欄には適用しない。
const MENU_KEY_CONTEXT: &str = "ShellMenu";

gpui_kit::actions!(
    shell,
    [
        /// アプリを終える（Alt+F4）。
        Quit,
        /// バージョン情報をステータスバーに出す。
        About,
        /// 左隣のメニューを開く（←）。
        PreviousMenu,
        /// 右隣のメニューを開く（→）。
        NextMenu,
    ]
);

/// メニューを開く（Alt+アクセスキー）。開いていれば閉じる。
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = shell, no_json)]
pub struct OpenMenu(pub MenuName);

/// 画面を前に出す（Ctrl+数字、設定はCtrl+,）。
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = shell, no_json)]
pub struct ShowScreen(pub ScreenName);

/// メニューで指定したテーマに切り替える。
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = shell, no_json)]
pub struct ChooseTheme(pub Theme);

/// gpui-kit と、どの画面でも効くキーを用意する。ウィンドウを開く前に1回呼ぶ。
pub fn init(cx: &mut App) {
    gpui_kit::init(cx);
    cardsim_gui_parts::widgets::confirm::init(cx);
    palette::set_theme(Theme::default(), cx);
    cx.bind_keys([KeyBinding::new("alt-f4", Quit, Some(SHELL_KEY_CONTEXT))]);
    // 部品は←→をサブメニューの操作に使う。同じ深さで後から登録した割り当てが優先される。
    let in_menu = format!("{MENU_KEY_CONTEXT} > PopupMenu");
    cx.bind_keys([
        KeyBinding::new("left", PreviousMenu, Some(&in_menu)),
        KeyBinding::new("right", NextMenu, Some(&in_menu)),
    ]);
    cx.bind_keys(
        MenuName::ALL
            .map(|menu| KeyBinding::new(menu_key(menu), OpenMenu(menu), Some(SHELL_KEY_CONTEXT))),
    );
    cx.bind_keys(ScreenName::ALL.map(|screen| {
        KeyBinding::new(
            show_key(screen),
            ShowScreen(screen),
            Some(SHELL_KEY_CONTEXT),
        )
    }));
}

/// メニューを開くキー。見出しの括弧の中の文字と同じ。
fn menu_key(menu: MenuName) -> &'static str {
    match menu {
        MenuName::File => "alt-f",
        MenuName::Edit => "alt-e",
        MenuName::Screen => "alt-w",
        MenuName::Game => "alt-g",
        MenuName::Records => "alt-r",
        MenuName::View => "alt-v",
        MenuName::Help => "alt-h",
    }
}

/// 画面を前に出すキー。ホームが0で、後は左の一覧の順。
fn show_key(screen: ScreenName) -> &'static str {
    match screen {
        ScreenName::Home => "ctrl-0",
        ScreenName::Play => "ctrl-1",
        ScreenName::Deck => "ctrl-2",
        ScreenName::Records => "ctrl-3",
        ScreenName::Stats => "ctrl-4",
        ScreenName::Import => "ctrl-5",
        ScreenName::Arena => "ctrl-6",
        ScreenName::Data => "ctrl-7",
        ScreenName::Download => "ctrl-8",
        ScreenName::Settings => "ctrl-,",
    }
}
