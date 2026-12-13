//! 枠の要素の `ElementId`。テストと `gui-ctl` が選ぶ名前で、`shell-` で始める。

use cardsim_app::{MenuName, ScreenName};
use cardsim_gui_parts::id;
use gpui_kit::ElementId;

/// ウィンドウの中身の全体。
pub const SHELL: &str = "shell";
/// メニューバー。
pub const SHELL_MENU_BAR: &str = "shell-menu-bar";
/// 左の一覧。
pub const SHELL_NAV: &str = "shell-nav";
/// 画面の中身を出す所。
pub const SHELL_CONTENT: &str = "shell-content";
/// まだ作っていない画面の代わりに出す文。
pub const SHELL_UNAVAILABLE: &str = "shell-unavailable";
/// ステータスバーの、数秒で消える枠の知らせ。
pub const SHELL_NOTICE: &str = "shell-notice";
/// ステータスバーの右のカードデータの環境。
pub const SHELL_ENVIRONMENT: &str = "shell-environment";
/// ウィンドウの中に描く確認のダイアログの、問いの文。
pub const SHELL_PROMPT_MESSAGE: &str = "shell-prompt-message";

/// ウィンドウの中に描く確認のダイアログのボタン。`index` は `window.prompt` に渡した答えの順。
pub fn prompt(index: usize) -> ElementId {
    id(format!("shell-prompt-{index}"))
}

/// メニューバーの見出し。
pub fn menu(menu: MenuName) -> ElementId {
    id(format!("shell-menu-{}", menu_key(menu)))
}

/// 左の一覧の行。
pub fn nav(screen: ScreenName) -> ElementId {
    id(format!("shell-nav-{}", screen_key(screen)))
}

/// プロセスの外に出すメニューの名前。
pub(crate) fn menu_key(menu: MenuName) -> &'static str {
    match menu {
        MenuName::File => "file",
        MenuName::Edit => "edit",
        MenuName::Screen => "screen",
        MenuName::Game => "game",
        MenuName::Records => "records",
        MenuName::View => "view",
        MenuName::Help => "help",
    }
}

/// プロセスの外に出す画面の名前。
pub(crate) fn screen_key(screen: ScreenName) -> &'static str {
    match screen {
        ScreenName::Home => "home",
        ScreenName::Play => "play",
        ScreenName::Deck => "deck",
        ScreenName::Records => "records",
        ScreenName::Stats => "stats",
        ScreenName::Import => "import",
        ScreenName::Arena => "arena",
        ScreenName::Data => "data",
        ScreenName::Download => "download",
        ScreenName::Settings => "settings",
    }
}
