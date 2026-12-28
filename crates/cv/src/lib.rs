//! ゲームを知らない画像処理の部品。
//!
//! 不変条件は `README.md` が持つ。モジュールはOpenCVのモジュールの区切りに対応する：
//!
//! - [`imgproc`]：変形・再サンプリング・色変換・照合・微分・二値化・モルフォロジー・ガウスぼかし・塊のラベル付け・輪郭抽出・点を使う図形処理。
//! - [`core`]：画素ごとの演算、余白の追加、ベクトルの大きさ、最小値と最大値。
//! - [`objdetect`]：HOG（勾配方向ヒストグラム）の記述子（`HOGDescriptor::compute`）。
//! - [`features`]：SIFT（`features2d`）。記述子の次元は [`features::DESCRIPTOR_DIM`]。
//! - [`flann`]：乱択のKD木と総当たりの近傍。
//! - [`geometry`]：相似変換のRANSAC（`calib3d` の `estimateAffinePartial2D`）。
//!
//! 画像と座標の型はクレートのルートから公開する。
//! 純粋さは `clippy.toml` と `pnpm ward crate-deps` が見る。並列は呼び出し側が取る。処理の順と定数はOpenCV 4.14.0に合わせた。

#![deny(unsafe_code)]

mod buffer;
pub mod core;
pub mod features;
pub mod flann;
pub mod geometry;
mod image;
pub mod imgproc;
pub mod objdetect;
mod route;
pub(crate) mod simd;
mod splitmix;

pub(crate) use buffer::{OutputBuffer, checked_allocation};
pub use image::{Channels, Image8, Image8Buf, ImageF32, ImageF32Buf, Point};

#[cfg(feature = "paths")]
pub mod paths;
