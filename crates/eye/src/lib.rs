//! 目（eye）の入口。実機の窓を撮り、窓口の `cardsim-vision` に渡す。
//!
//! この crate は入力を受けるプロセスの入口で、画面を撮る。読むのは `cardsim-vision` で、
//! この crate はその [`Capture`](cardsim_vision::serve::Capture) を実装する。
//! bin `cardsim-eye` が目のプロトコルを標準入出力で回し、example `window` が撮影を使う開発の口（`snap`・`watch`・`list-windows`）を持つ。
//!
//! 撮った画面は `user/eye/` に置き、データディレクトリは `cardsim-vision` の [`data_dirs`](cardsim_vision::data_dirs) で解く。

#[cfg(windows)]
pub mod capture;
#[cfg(windows)]
pub mod window;
#[cfg(windows)]
pub use window::WindowSource;
