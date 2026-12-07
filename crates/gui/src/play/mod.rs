//! 対戦画面。人間が指す対局と、開いた記録を読むだけの対局（[`Session::is_read_only`]）を描く。
//!
//! | 役割                                                 | 実装                                 |
//! | ---------------------------------------------------- | ------------------------------------ |
//! | 対局の設定・セッション・選択・ドラッグ・計測の状態   | [`PlayView`]                         |
//! | 盤面・ログ・クリックできる場所・強調する場所などの表示データ | [`PlayScreen`]                       |
//! | 表示データからgpuiの要素を構築                       | `impl Render` と `*_panel`・`*_tile` |
//! | クリック・ドラッグ・ボタンから行動を選ぶ             | `press_*`・`dropped`・`apply`        |
//! | 相手のCPUの手を別のスレッドで選ぶ                    | `schedule_agent`・`agent_moved`      |
//!
//! 合法手、操作の起点と落とし先、強調対象は [`Cards::interaction`](cardsim_app::Cards::interaction) の `Interaction` から取得する。
//! 画面は行動が合法かを判定しない。
//! 手札の公開範囲は [`Session::visibility`] に従う。

use std::path::PathBuf;
use std::time::Duration;

use cardsim_app::{AgentKind, Session, Settings, StoredDeck};

mod agent;
mod board;
mod chrome;
mod dock;
mod drag;
mod input;
mod layout;
mod panels;
mod screen;
mod setup;
mod side;
mod view;

pub use drag::{DragCard, DragPreview};
pub use panels::Panel;
pub use screen::PlayScreen;
pub use setup::DELAYS_MS;
pub use view::{Metrics, PlayView, Response, SelectionState};

/// 人間が操作する席。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Humans {
    First,
    Second,
    Both,
}

impl Humans {
    pub fn seats(self) -> [bool; 2] {
        match self {
            Humans::First => [true, false],
            Humans::Second => [false, true],
            Humans::Both => [true, true],
        }
    }
}

/// 時刻から新しい乱数の seed を作る。seed を作るのは画面で、`Session` は渡されたものを使うだけ。
pub fn seed_from_time() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    ((nanos >> 64) as u64) ^ (nanos as u64)
}

/// 対局の開始画面で指定する設定。
#[derive(Clone, Debug)]
pub struct PlayConfig {
    /// 先攻・後攻のデッキ（`PlayOptions::decks` の番号）。
    pub decks: [usize; 2],
    pub humans: Humans,
    pub agent: AgentKind,
    pub seed: u64,
    /// 相手の着手までの最短待ち時間。
    pub delay: Duration,
}

impl Default for PlayConfig {
    fn default() -> Self {
        Self {
            decks: [0, 1],
            humans: Humans::First,
            agent: AgentKind::Greedy,
            seed: 1,
            delay: Duration::from_millis(DELAYS_MS[1]),
        }
    }
}

/// 対戦ウィンドウの設定。
pub struct PlayOptions {
    /// 選べるデッキ（利用者のDBの `id` の昇順）。
    pub decks: Vec<StoredDeck>,
    pub config: PlayConfig,
    /// 開いた記録か、記録から再開するセッション。`Some` なら対局の開始画面を省略する。
    pub initial_session: Option<Session>,
    /// 起動時に非公開情報を表示するか。
    pub show_hidden: bool,
    /// カード画像のディレクトリ。`None` の場合は画像を使わずカード名を表示する。
    pub images_dir: Option<PathBuf>,
    /// 記録を保存する利用者のDB。
    pub user_db: PathBuf,
    pub title: String,
    /// 起動時にキーボードフォーカスを要求するか。
    pub focus: bool,
    /// ウィンドウを見える状態で開く。
    pub show: bool,
    /// ファイルから読んだ設定。メニューで選んだテーマはここに書き込んで保存する。
    pub saved_settings: Settings,
    /// 起動の引数を重ねた、いまの設定。表示に使う。
    pub settings: Settings,
    /// 設定のファイル。`None` なら保存しない。
    pub settings_path: Option<PathBuf>,
}
