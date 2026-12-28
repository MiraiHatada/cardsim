//! 実行経路を指定して計算結果を比較するためのAPI。
//!
//! CPUが対応しない経路を指定するとパニックする。画像や設定が無効なら `None` を返す。

use crate::imgproc::Interpolation;
use crate::simd::assert_supported;
use crate::{Image8, Image8Buf, ImageF32, ImageF32Buf, Point};

pub use crate::route::MatchRoute;
pub use crate::simd::{PATHS, Simd};

/// 経路を指定してベクトルの大きさを求める。
pub fn magnitude(x: ImageF32<'_>, y: ImageF32<'_>, path: Simd) -> Option<ImageF32Buf> {
    assert_supported(path);
    crate::core::magnitude_path(x, y, path)
}

/// 経路を指定して輪郭を返す。
pub fn find_contours(image: Image8<'_>, path: Simd) -> Option<Vec<Vec<Point>>> {
    assert_supported(path);
    crate::imgproc::find_contours_path(image, path)
}

/// 経路を指定して拡大縮小する。
pub fn resize(
    image: Image8<'_>,
    width: usize,
    height: usize,
    interpolation: Interpolation,
    path: Simd,
) -> Option<Image8Buf> {
    assert_supported(path);
    crate::imgproc::resize_path(image, width, height, interpolation, path)
}

/// 経路を指定して `f32` の画像をぼかす。
pub fn gaussian_blur_f32(
    image: ImageF32<'_>,
    ksize: (usize, usize),
    sigma_x: f64,
    sigma_y: f64,
    path: Simd,
) -> Option<ImageF32Buf> {
    assert_supported(path);
    crate::imgproc::gaussian_blur_f32_path(image, ksize, sigma_x, sigma_y, path)
}

/// 経路を指定して8ビットの見本を照合する。
pub fn match_template(image: Image8<'_>, template: Image8<'_>, path: Simd) -> Option<ImageF32Buf> {
    assert_supported(path);
    crate::imgproc::match_template_path(image, template, path)
}

/// 実行経路と相関の計算法を指定して8ビットの見本を照合する。指定したDFTを準備できなければ `None`。
/// 見本の全画素が同じ値なら、DFTを準備せずにすべてのスコアを1にする。
pub fn match_template_route(
    image: Image8<'_>,
    template: Image8<'_>,
    route: MatchRoute,
    path: Simd,
) -> Option<ImageF32Buf> {
    assert_supported(path);
    crate::imgproc::match_template_path_inner(image, template, path, Some(route))
}

/// 経路を指定して `f32` の見本を照合する。
pub fn match_template_f32(
    image: ImageF32<'_>,
    template: ImageF32<'_>,
    path: Simd,
) -> Option<ImageF32Buf> {
    assert_supported(path);
    crate::imgproc::match_template_f32_path(image, template, path)
}

/// 実行経路と相関の計算法を指定して `f32` の見本を照合する。指定したDFTを準備できなければ `None`。
/// 見本の全画素が同じ値なら、DFTを準備せずにすべてのスコアを1にする。
pub fn match_template_f32_route(
    image: ImageF32<'_>,
    template: ImageF32<'_>,
    route: MatchRoute,
    path: Simd,
) -> Option<ImageF32Buf> {
    assert_supported(path);
    crate::imgproc::match_template_f32_path_inner(image, template, path, Some(route))
}

/// 経路を指定してアフィン変換する。
pub fn warp_affine(
    image: Image8<'_>,
    matrix: &[f64; 6],
    width: usize,
    height: usize,
    path: Simd,
) -> Option<Image8Buf> {
    assert_supported(path);
    crate::imgproc::warp_affine_path(image, matrix, width, height, path)
}

/// 実行経路を指定し、座標マップに従って画像を再サンプリングする。
pub fn remap(
    image: Image8<'_>,
    map_x: ImageF32<'_>,
    map_y: ImageF32<'_>,
    path: Simd,
) -> Option<Image8Buf> {
    assert_supported(path);
    crate::imgproc::remap_path(image, map_x, map_y, path)
}

/// 実行経路を指定するHOGの記述子計算。
pub mod hog {
    use crate::Image8;
    use crate::objdetect::hog::Config;

    use super::Simd;

    /// 経路を指定して記述子を計算する。
    pub fn compute(image: Image8<'_>, config: Config, path: Simd) -> Option<Vec<f32>> {
        crate::simd::assert_supported(path);
        crate::objdetect::hog::compute_path(image, config, path)
    }
}
