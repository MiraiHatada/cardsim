//! 盤面の寸法の単位。等倍で1画素になる `rem`。
//!
//! gpuiは要素の木構造をまとめて拡大できない。
//! 寸法を `rem` で書くと、`Window::with_rem_size` で囲んだ所だけを字も枠も同じ倍率で描ける。
//! 囲まない所では `rem` の基準が16なので、画素で書いたときと同じ大きさになる。

use gpui_kit::{Rems, Window, rems};

/// `rem` の基準（画素）。部品のテーマの字の大きさと同じ。
pub const REM: f32 = 16.;

/// 等倍で `value` 画素になる長さ。
pub fn unit(value: f32) -> Rems {
    rems(value / REM)
}

/// 描いている所の倍率。`rem` で書けない影と線画に掛ける。
pub fn zoom(window: &Window) -> f32 {
    window.rem_size().as_f32() / REM
}
