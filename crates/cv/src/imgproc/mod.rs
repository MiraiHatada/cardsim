//! OpenCV 4.14.0の `imgproc` の関数。
//!
//! - [`resize`]：拡大縮小（`resize` の `INTER_AREA` と `INTER_CUBIC`）。
//! - [`rgb_to_gray`]・[`rgb_to_hsv`]：RGBから灰色とHSVへの変換（`cvtColor`）。
//! - [`match_template`]・[`match_template_f32`]：見本の照合（`matchTemplate` の `TM_CCOEFF_NORMED`）。
//! - [`warp_affine`]：アフィン変換（`warpAffine` の `INTER_LINEAR`）。
//! - [`remap`]：座標マップに従って画像を再サンプリングする（`remap` の `INTER_LINEAR`）。
//! - [`sobel`]：Sobelの微分（`Sobel`）。
//! - [`threshold`]：二値化（`threshold`）。
//! - [`get_structuring_element`]・[`erode`]・[`dilate`]・[`morphology_ex`]：形の処理（`getStructuringElement`・`erode`・`dilate`・`morphologyEx`）。
//! - [`gaussian_blur`]・[`gaussian_blur_f32`]：ガウスぼかし（`GaussianBlur`）。
//! - [`connected_components_with_stats`]：塊のラベルと統計（`connectedComponentsWithStats`）。
//! - [`find_contours`]：輪郭（`findContours` の `RETR_EXTERNAL`・`CHAIN_APPROX_SIMPLE`）。
//! - [`contour_area`]・[`min_enclosing_circle`]：輪郭の面積と最小外接円（`contourArea`・`minEnclosingCircle`）。
//! - [`convex_hull`]：凸包（`convexHull`）。
//!
//! 端の扱いはOpenCVの既定。ぼかしは `BORDER_REFLECT_101`。
//! `INTER_CUBIC` と双線形の拡大（どちらかの軸を拡大する `INTER_AREA` を含む）は端の画素の複製。
//! どちらの軸も拡大しない `INTER_AREA` は画像に収まる範囲の面積の重み、`warpAffine` は0。
//! `remap` は端の画素の複製。色の変換は画素ごとで、端を扱わない。

mod color;
mod connectedcomponents;
mod connectedcomponents_forest;
mod contours;
mod convhull;
mod deriv;
mod morph;
mod remap;
mod resize;
mod shapedescr;
mod smooth;
mod templmatch;
mod thresh;
mod warp;

pub use color::{rgb_to_gray, rgb_to_hsv};
pub use connectedcomponents::{ComponentStats, Components, connected_components_with_stats};
pub use contours::find_contours;
pub use convhull::convex_hull;
pub use deriv::{Derivative, sobel};
pub use morph::{
    Kernel, Morphology, StructuringShape, dilate, erode, get_structuring_element, morphology_ex,
};
pub use remap::remap;
pub use resize::{Interpolation, resize};
pub use shapedescr::{Circle, contour_area, min_enclosing_circle};
pub use smooth::{gaussian_blur, gaussian_blur_f32};
pub use templmatch::{match_template, match_template_f32};
pub use thresh::{ThresholdKind, Thresholded, threshold};
pub use warp::warp_affine;

#[cfg(feature = "paths")]
pub(crate) use contours::find_contours_path;
#[cfg(feature = "paths")]
pub(crate) use remap::remap_path;
#[cfg(feature = "paths")]
pub(crate) use resize::resize_path;
#[cfg(feature = "paths")]
pub(crate) use smooth::gaussian_blur_f32_path;
#[cfg(feature = "paths")]
pub(crate) use templmatch::{
    match_template_f32_path, match_template_f32_path_inner, match_template_path,
    match_template_path_inner,
};
#[cfg(feature = "paths")]
pub(crate) use warp::warp_affine_path;

/// 行の番号からリングバッファの枠への表。`slots[row] == row % rows`。
/// 行ごとに割り算をせずに枠を引くために、呼び出しの始めに一度だけ作る。
pub(crate) fn ring_slots(height: usize, rows: usize) -> Vec<usize> {
    let mut slots = Vec::with_capacity(height);
    let mut slot = 0;
    for _ in 0..height {
        slots.push(slot);
        slot += 1;
        if slot == rows {
            slot = 0;
        }
    }
    slots
}

/// 画像外の行番号を `BORDER_REFLECT_101` で折り返した表。
/// 出力の `y` 行目で参照する行の番号は `rows[y..=y + 2 * half]`。
pub(crate) fn reflected_rows(height: usize, half: usize) -> Vec<usize> {
    (0..height + 2 * half)
        .map(|index| crate::core::reflect101(index as isize - half as isize, height))
        .collect()
}
