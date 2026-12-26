//! 画面から切り出した絵を公式の絵の見本と照合する。
//!
//! 切り出した絵の特徴で投票し、上位の見本を総当たりで照合してRANSACで相似変換を推定する。
//! 点は相似変換で対応した特徴の数。デッキ・クラス・対戦形式では候補を絞らない。
//! 乱数の種と同点の順を固定するので、画像と見本が同じなら答えも同じになる。
//! 画面上の位置・拡大率・回転も返す。

use cardsim_core::CardId;
use cardsim_cv::flann::{Neighbor, brute_force_knn2};
use cardsim_cv::geometry::{AffineConfig, estimate_affine_partial};
use image::RgbaImage;

use crate::gallery::{ART_CENTER, Gallery, Look, MATCH_FEATURES, features_of, gray_crop};

/// 答えるのに要る点。
pub const ANSWER_INLIERS: u32 = 20;
/// この点以下なら合う見本が無いとみなす。
pub const NO_MATCH_INLIERS: u32 = 10;
/// 比の検定。
const RATIO: f64 = 0.78;
/// 票の上位のうち、置き方を確かめる枚数。
const TOP_LOOKS: usize = 24;
const AFFINE: AffineConfig = AffineConfig {
    reproj_threshold: 4.0,
    max_iters: 2000,
    confidence: 0.995,
    seed: 0x5eed_5eed_5eed_5eed,
};

/// 点が最も高い見本と画面上での置かれ方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matched {
    /// 見本番号（見本を作った並びの0からの番号）。同じカードの別の絵を区別する。
    pub sample: usize,
    pub card: CardId,
    pub look: Look,
    /// 置き方の揃った特徴の数。
    pub inliers: u32,
    /// 公式画像の画素から画面の画素への拡大率。
    pub scale: f32,
    /// 回転（度）。
    pub rotation: f32,
    /// 公式の絵の領域の中心を変換した位置（画面の画素座標）。
    pub center: [f32; 2],
    /// 公式画像の幅と高さ（画素）。
    pub size: [f32; 2],
}

impl Matched {
    /// 照合で得た相似変換で、公式画像の画素座標を画面の画素座標に写す。
    #[must_use]
    pub fn screen_of(&self, point: [f32; 2]) -> [f32; 2] {
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        let x = point[0] - self.size[0] * ART_CENTER[0];
        let y = point[1] - self.size[1] * ART_CENTER[1];
        [
            self.center[0] + self.scale * (cos * x - sin * y),
            self.center[1] + self.scale * (sin * x + cos * y),
        ]
    }
}

fn passes(pair: &[Option<Neighbor>; 2]) -> Option<usize> {
    let [Some(best), Some(second)] = pair else {
        return None;
    };
    (f64::from(best.distance) < RATIO * f64::from(second.distance)).then_some(best.index)
}

/// 得票順の見本番号。同票なら見本番号の昇順。得票0の見本は除く。
fn top_looks(votes: &[u32]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..votes.len()).filter(|&i| votes[i] > 0).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(votes[i]), i));
    order.truncate(TOP_LOOKS);
    order
}

impl Gallery {
    /// `frame` の `area`（`[x0, y0, x1, y1]`、画素）に写る絵を照合する。
    /// 相似変換を推定できた見本がなければ `None`。
    pub fn identify(&self, frame: &RgbaImage, area: [u32; 4]) -> Option<Matched> {
        let gray = gray_crop(frame, area)?;
        let query = features_of(gray.view(), MATCH_FEATURES)?;
        if query.keypoints.len() < 4 {
            return None;
        }
        let pairs = self.index.as_ref()?.knn2(&query.descriptors)?;
        let mut votes = vec![0u32; self.entries.len()];
        for found in pairs.iter().filter_map(passes) {
            let owner = self.offsets.partition_point(|&offset| offset <= found) - 1;
            votes[owner] += 1;
        }
        let order = top_looks(&votes);

        let points = query.points();
        // 点が同じなら得票の多い方を採り、同票なら見本番号の小さい方を採る。
        let mut best: Option<(u32, u32, Matched)> = None;
        for i in order {
            let entry = &self.entries[i];
            if entry.points.len() < 4 {
                continue;
            }
            let train: Vec<f32> = entry.descriptors.iter().map(|&v| f32::from(v)).collect();
            let pairs = brute_force_knn2(&train, &query.descriptors)?;
            let (from, to): (Vec<[f32; 2]>, Vec<[f32; 2]>) = pairs
                .iter()
                .enumerate()
                .filter_map(|(q, pair)| passes(pair).map(|m| (entry.points[m], points[q])))
                .unzip();
            if from.len() < 4 {
                continue;
            }
            let Some(found) = estimate_affine_partial(&from, &to, AFFINE) else {
                continue;
            };
            let inliers = u32::try_from(found.inliers).unwrap_or(u32::MAX);
            if best
                .as_ref()
                .is_some_and(|&(top, top_votes, _)| (inliers, votes[i]) <= (top, top_votes))
            {
                continue;
            }
            let [width, height] = entry.size.map(f32::from);
            let [x, y] = found
                .transform
                .apply([width * ART_CENTER[0], height * ART_CENTER[1]]);
            best = Some((
                inliers,
                votes[i],
                Matched {
                    sample: i,
                    card: entry.card,
                    look: entry.look,
                    inliers,
                    scale: found.transform.scale() as f32,
                    rotation: found.transform.rotation_degrees() as f32,
                    center: [x + area[0] as f32, y + area[1] as f32],
                    size: [width, height],
                },
            ));
        }
        best.map(|(_, _, matched)| matched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_are_checked_by_votes_and_equal_votes_keep_the_gallery_order() {
        assert_eq!(top_looks(&[2, 0, 5, 2, 5]), [2, 4, 0, 3]);
        let many = vec![1; TOP_LOOKS + 3];
        assert_eq!(top_looks(&many), (0..TOP_LOOKS).collect::<Vec<_>>());
    }
}
