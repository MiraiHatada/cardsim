//! 実機のウィンドウの「目」の読み手。撮った画面から、見えているものを読む。読むだけで、入力を送らない。
//!
//! 目のプロセスは画面と別に動き、標準入力の命令と標準出力の1件1行で受け渡す。
//! その本体が [`serve`] で、撮影の元は [`serve::Capture`]、読み手は [`serve::Reader`] として差し替えられる。
//! 本物の窓の元は入口の `cardsim-eye` が持ち、保存したセッションの元は [`serve::SessionSource`]。
//! どちらを渡しても同じ約束で回る。
//!
//! 1枚から読めたものは [`reading::SeenFrame`] が持ち、`cardsim-nerve` の「見えたもの」に写す。
//! 目は意味づけ（合法手が無い・攻撃できる）をしない。
//!
//! 撮った画面は `user/eye/`、作り直せる見本は `cache/eye/`、開発の素材は `data/dev/eye/` に置く。
//! 実機の画面から作った認識の成果物は、入口が実行ファイルに埋め込み、読み手には中身を渡す。
//! データディレクトリの既定は [`data_dirs`] で解き、入口はここを通す。

pub mod board;
pub mod board_read;
pub mod covers;
pub mod crests;
pub mod detect;
pub mod digits;
pub mod gallery;
pub mod hand;
pub mod hand_layout;
pub mod hand_memory;
pub mod hud;
pub mod identify;
pub mod layout;
pub mod marks;
pub mod names;
pub mod ocr;
pub mod overlay;
pub mod reader;
pub mod reading;
pub mod scene;
pub mod serve;
pub mod timefmt;

pub use cardsim_files::DataDirs;

/// データディレクトリを起動の環境から解く。入口はここを通して解く。
pub fn data_dirs() -> Result<DataDirs, String> {
    DataDirs::from_env(None)
}
