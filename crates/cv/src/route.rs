//! 見本の照合で使う相関の計算法。

/// 相関の計算法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(feature = "paths"),
    expect(unreachable_pub, reason = "外へ出すのは `paths` feature のときだけ")
)]
pub enum MatchRoute {
    /// OpenCVの `crossCorr` と同じDFT。
    Dft,
    /// 各照合位置で画素値の積を直接足し合わせる。
    Direct,
}
