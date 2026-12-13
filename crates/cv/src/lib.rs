//! ゲームを知らない画像処理の部品。
//!
//! 不変条件は `README.md` が持つ。モジュールはOpenCVのモジュールの区切りに対応する：
//!
//! - [`imgproc`]：画像の型、拡大縮小（`resize`）、色の変換（`cvtColor`）、見本の照合
//!   （`matchTemplate`）、アフィン変換（`warpAffine`）、SIFTが使うぼかし（`GaussianBlur`）。
//! - [`core`]：画素ごとの演算（`absdiff`・`inRange`）。
//! - [`features`]：SIFT（`features2d`）。記述子の次元は [`features::DESCRIPTOR_DIM`]。
//! - [`flann`]：乱択のKD木と総当たりの近傍。
//! - [`geometry`]：相似変換のRANSAC（`calib3d` の `estimateAffinePartial2D`）。
//!
//! 純粋さは `clippy.toml` と `pnpm ward crate-deps` が見る。並列は呼び出し側が取る。処理の順と定数はOpenCV 4.14.0に合わせた。

#![deny(unsafe_code)]

pub mod core;
pub mod features;
pub mod flann;
pub mod geometry;
pub mod imgproc;
