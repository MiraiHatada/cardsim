//! 盤面の演出を再生する。
//!
//! 不変条件はこの crate の `README.md` が持つ。
//!
//! [`Policy`] と長さの表から演出時間を求め、一緒に見せる経過をまとめる。
//! [`Playback`] が1手を再生し、[`Director`] が手の移動や連続再生を受け持つ。

mod assemble;
mod director;
mod lengths;
mod playback;
mod values;

pub use director::{Director, DoublePress, Press};
pub use lengths::{Amount, Gap, Policy, Speed};
pub use playback::Playback;
pub use values::{Anchor, Frame, Motion, MotionKind, MotionStyle, PlayState, Stance, Wake};
