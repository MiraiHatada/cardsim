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
