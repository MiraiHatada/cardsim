//! 枠の要素の `ElementId`。テストと `gui-ctl` が選ぶ名前で、`shell-` で始める。

use cardsim_app::{MenuName, ScreenName};
use cardsim_gui_parts::id;
use gpui_kit::{Action, ElementId};

use crate::{ChooseTheme, ShowScreen};

/// ウィンドウの中身の全体。
pub const SHELL: &str = "shell";
/// タイトルバー。
pub const SHELL_TITLE_BAR: &str = "shell-title-bar";
/// タイトルバーのドラッグ領域。
pub const SHELL_TITLE_GRIP: &str = "shell-title-grip";
/// ウィンドウを最小化するボタン。
pub const SHELL_MINIMIZE: &str = "shell-minimize";
/// ウィンドウを最大化するか、元の大きさに戻すボタン。
pub const SHELL_MAXIMIZE: &str = "shell-maximize";
/// ウィンドウを閉じるボタン。
pub const SHELL_CLOSE: &str = "shell-close";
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

/// 開いたメニューの項目のID。`shell-` でなく `menu-` に動作の型名を kebab-case で続ける。
/// 同じ動作を持つ項目を区別するため、画面やテーマの名前も末尾に付ける。
pub fn menu_item(action: &dyn Action) -> ElementId {
    let name = kebab_case(action.name());
    let action = action.as_any();
    let value = action
        .downcast_ref()
        .map(|ShowScreen(screen)| screen_key(*screen))
        .or_else(|| action.downcast_ref().map(|ChooseTheme(theme)| theme.code()));
    match value {
        Some(value) => id(format!("menu-{name}-{value}")),
        None => id(format!("menu-{name}")),
    }
}

/// 動作の名前の末尾を kebab-case にする。例：`play::NewGame` → `new-game`。
fn kebab_case(action: &str) -> String {
    let word = action.rsplit("::").next().unwrap_or(action);
    let mut kebab = String::new();
    for (index, letter) in word.chars().enumerate() {
        if letter.is_ascii_uppercase() && index > 0 {
            kebab.push('-');
        }
        kebab.push(letter.to_ascii_lowercase());
    }
    kebab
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
