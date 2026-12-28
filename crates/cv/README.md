# cardsim-cv

画像の処理を、OpenCV から外部のクレートに頼らずに移したもの。目（eye）が実機の画面を読むのに使う。

モジュールは OpenCV のモジュールの分け方（`imgproc`・`objdetect` など）に合わせ、各ファイルの頭に、移した元の版とファイルを書く。

## メタレコード

| 一般名     | 種別            | 関心       | 主たる不変条件                         |
| ---------- | --------------- | ---------- | -------------------------------------- |
| cardsim-cv | Functional Core | 画像の処理 | 移した関数が OpenCV と同じ答えを返すこと |

## 不変条件

- 移した関数は、移した元の OpenCV の同じ関数と同じ答えを返す。画素を返す処理は全画素が一致する。小数を返す処理は、計算の順や丸め方の違いでわずかにずれてよい。
- 形の合わない入力と設定は `None` を返し、パニックしない。例外は答え合わせ用の `paths` だけで、そのCPUにない命令（AVX2など）を使うよう指定するとパニックする。
- KD木の近傍探索とRANSACは、OpenCVと乱数の作り方が違うので、答えが食い違うことがある。乱数のシードは設定で渡せる。入力と設定が同じなら、いつも同じ答えを返す。

## 知識

- OpenCV の処理の順・定数・端の扱いを知る。
- 画面やカードのことを知らない。どこを読み、何と照らすかは呼び出し側が決める。

## 例

```rust
use cardsim_cv::Image8;
use cardsim_cv::objdetect::hog;

let pixels = vec![0u8; 56 * 64];
let image = Image8::gray(&pixels, 56, 64).unwrap();
let config = hog::Config {
    window: (56, 64),
    block: (16, 16),
    block_stride: (8, 8),
    cell: (8, 8),
    bins: 9,
};
let descriptor = hog::compute(image, config).unwrap();
// 56×64の窓1つ：ブロックは横6×縦7、ブロックごとにセル4つ×向き9。
assert_eq!(descriptor.len(), 6 * 7 * 4 * 9);
```

## 公開API

製品のビルドで使える関数は、この表が全部。画像は、断りが無ければ8ビットの1チャンネル。カラー画像はRGBの順に渡す。

| OpenCV | `cardsim_cv::` | 扱う範囲 |
| --- | --- | --- |
| `absdiff` | `core::absdiff` | 1・3チャンネル |
| `inRange` | `core::in_range` | 3チャンネルだけ |
| `copyMakeBorder` | `core::copy_make_border` | 1・3チャンネル。余白は0か、端の画素の複製 |
| `magnitude` | `core::magnitude` | `f32` |
| `minMaxLoc` | `core::min_max_loc`<br>`core::min_max_loc_f32` | 8ビットと `f32`。マスクは無い |
| `cvtColor` | `imgproc::rgb_to_gray`<br>`imgproc::rgb_to_hsv` | `COLOR_RGB2GRAY` と `COLOR_RGB2HSV`（Hは0〜179） |
| `resize` | `imgproc::resize` | 1・3チャンネル。`INTER_AREA` と `INTER_CUBIC`。OpenCVの既定の `INTER_LINEAR` は無い |
| `warpAffine` | `imgproc::warp_affine` | 1・3チャンネル。`INTER_LINEAR` だけ。画像の外は0 |
| `remap` | `imgproc::remap` | 3チャンネルだけ。`INTER_LINEAR` と `BORDER_REPLICATE`。地図は `f32` の2枚 |
| `matchTemplate` | `imgproc::match_template`<br>`imgproc::match_template_f32` | 8ビットと `f32`。`TM_CCOEFF_NORMED` だけ。マスクは無い |
| `GaussianBlur` | `imgproc::gaussian_blur`<br>`imgproc::gaussian_blur_f32` | 8ビットと `f32` |
| `Sobel` | `imgproc::sobel` | 横か縦の1次微分。核は3×3、出力は `f32` |
| `threshold` | `imgproc::threshold` | `THRESH_BINARY` と `THRESH_BINARY_INV`。閾値は指定するか、大津の方法で決める |
| `getStructuringElement` | `imgproc::get_structuring_element` | 矩形と楕円。幅と高さは奇数 |
| `erode` | `imgproc::erode` | 反復は1回 |
| `dilate` | `imgproc::dilate` | 反復は1回 |
| `morphologyEx` | `imgproc::morphology_ex` | `MORPH_CLOSE` だけ。反復は1回 |
| `connectedComponentsWithStats` | `imgproc::connected_components_with_stats` | 8近傍だけ |
| `findContours` | `imgproc::find_contours` | `RETR_EXTERNAL` と `CHAIN_APPROX_SIMPLE` だけ。`hierarchy` は返さない |
| `contourArea` | `imgproc::contour_area` | 整数の座標。面積に符号は付かない |
| `minEnclosingCircle` | `imgproc::min_enclosing_circle` | 整数の座標 |
| `convexHull` | `imgproc::convex_hull` | 整数の座標。添字ではなく頂点の座標を返す |
| `HOGDescriptor::compute` | `objdetect::hog::compute` | 窓の移動間隔はセルの寸法。ガンマ補正はしない |
| `SIFT::detectAndCompute` | `features::extract`<br>`features::extract_with_stages` | マスクは無い。`extract_with_stages` は、時間を測れるように段の始まりを知らせる |
| `FlannBasedMatcher::knnMatch` | `flann::DescriptorIndex` | 128次元の記述子。`build` で索引を作り、`knn2` で近い順に2つを返す |
| `BFMatcher::knnMatch` | `flann::brute_force_knn2` | 128次元の記述子。L2の距離で、近い順に2つを返す |
| `estimateAffinePartial2D` | `geometry::estimate_affine_partial` | RANSACだけ。OpenCVが最後に行う微調整（`refineIters`）はしない |
