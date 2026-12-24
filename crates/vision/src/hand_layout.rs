//! コストバッジの位置から手札の並びを選ぶ。
//!
//! 手札は上げた形（大きい並び）か下げた形（小さい並び）で、枚数が決まればバッジの位置が決まる。
//! 位置は画面中央からの横の距離と下端からの高さで表す。単位は1080pでの画素。
//! 各位置では、バッジ内側の輪の緑の割合から、すぐ外側の輪の緑の割合を引く。
//! 一様な緑の背景をバッジと区別するためにこの差を使う。各位置の差から基準値を引き、その合計が最大の並びを選ぶ。
//! 選んだ並びにバッジの中心と大きさが適合するかを確かめる。
//! 並びを判定できなければ、0枚ではなく `None` を返す。

use cardsim_cv::Image8Buf;
use cardsim_cv::core::in_range;
use cardsim_cv::imgproc::{connected_components_with_stats, rgb_to_hsv};
use cardsim_nerve::HandLayout;
use image::RgbaImage;

use crate::hand::CostBadge;
use crate::layout::{Anchor, Place, Region, normalized};

/// 上げた形を調べる帯。下端から高さ110〜265画素で、中央から左へ700、右へ780まで。
const RAISED_BAND: Region = Region::anchored(260, 815, 1740, 970, Anchor::Centre, Anchor::End);
/// 下げた形を調べる帯。下端から高さ90〜180画素で、中央の右170〜750。
const LOWERED_BAND: Region = Region::anchored(1130, 900, 1710, 990, Anchor::Centre, Anchor::End);

/// コストバッジの緑とみなすHSVの範囲（OpenCVの8ビット表現）。暗い画面や色の付いた画面でも認識できるよう広く取る。
const GREEN_LOW: [u8; 3] = [34, 70, 25];
const GREEN_HIGH: [u8; 3] = [65, 255, 255];

/// 大きい並びのバッジの中心。添字が枚数−1で、中央からの横と下端からの高さ。弧を描く。
const RAISED: [&[(f32, f32)]; 9] = [
    &[(-30.0, 181.0)],
    &[(-132.0, 179.0), (73.0, 182.0)],
    &[(-238.0, 178.0), (-30.0, 205.0), (180.0, 183.0)],
    &[
        (-349.0, 177.0),
        (-136.0, 203.0),
        (77.0, 205.0),
        (292.0, 184.0),
    ],
    &[
        (-453.0, 177.0),
        (-242.0, 198.0),
        (-30.0, 207.0),
        (183.0, 203.0),
        (398.0, 185.0),
    ],
    &[
        (-523.0, 176.0),
        (-326.0, 195.0),
        (-129.0, 205.0),
        (70.0, 207.0),
        (269.0, 201.0),
        (470.0, 186.0),
    ],
    &[
        (-543.0, 175.0),
        (-372.0, 191.0),
        (-201.0, 203.0),
        (-29.0, 208.0),
        (143.0, 207.0),
        (317.0, 200.0),
        (492.0, 187.0),
    ],
    &[
        (-564.0, 175.0),
        (-412.0, 190.0),
        (-260.0, 200.0),
        (-106.0, 206.0),
        (48.0, 208.0),
        (202.0, 206.0),
        (358.0, 199.0),
        (514.0, 188.0),
    ],
    &[
        (-584.0, 174.0),
        (-446.0, 187.0),
        (-308.0, 198.0),
        (-169.0, 205.0),
        (-29.0, 208.0),
        (111.0, 208.0),
        (252.0, 205.0),
        (394.0, 199.0),
        (536.0, 189.0),
    ],
];
/// 小さい並びのバッジの横の位置。高さは左から右へわずかに下がる（[`lowered_height`]）。
const LOWERED: [&[f32]; 9] = [
    &[463.0],
    &[399.0, 525.0],
    &[335.0, 461.0, 588.0],
    &[272.0, 397.0, 524.0, 650.0],
    &[216.0, 338.0, 460.0, 583.0, 707.0],
    &[215.0, 312.0, 410.0, 508.0, 607.0, 706.0],
    &[216.0, 298.0, 379.0, 461.0, 543.0, 625.0, 708.0],
    &[214.0, 284.0, 354.0, 423.0, 493.0, 564.0, 636.0, 706.0],
    &[
        214.0, 274.0, 335.0, 396.0, 458.0, 520.0, 581.0, 644.0, 706.0,
    ],
];

/// バッジの半径。
const RAISED_RADIUS: f32 = 24.0;
const LOWERED_RADIUS: f32 = 15.5;

/// 数字を囲む輪の、内側と外側の半径。バッジの半径に対する比。
const RING: (f32, f32) = (0.68, 0.92);
/// バッジのすぐ外側の輪の、内側と外側の半径。バッジの半径に対する比。
const NEAR: (f32, f32) = (1.10, 1.35);
/// 緑の縁の半径を測る薄い輪の、外側の半径の比（0.05ずつ増やす）。
const EDGE_FIRST: u32 = 14;
const EDGE_LAST: u32 = 28;
const EDGE_STEP: f32 = 0.05;

/// 差がこれより低い位置は点を引く。
const EVIDENCE_ZERO: f32 = 0.4;
/// 答える合計の下限。
const MIN_SCORE: f32 = 0.25;
/// 次に高い並びとの差の下限。
const MIN_MARGIN: f32 = 0.3;
/// バッジが見えたと言う差の下限。
const SEEN_EVIDENCE: f32 = 0.55;
/// 並びの外の丸を、はっきり見えると数える差の下限。
const OUTSIDE_EVIDENCE: f32 = 0.7;
/// 輪の中心を振るずれ。同じ枚数でも画面によって数画素ずれる。
const SHIFT: i32 = 5;
/// 中心を取り直すときに振る幅と刻み。
const REFINE_RANGE: i32 = 10;
const REFINE_STEP: usize = 2;
/// 最も高い差からこれだけ低いずれまでを、中心の平均に入れる。
const REFINE_PLATEAU: f32 = 0.03;
/// 見えたバッジの中心のずれの、中央値からの散らばりと中央値の大きさの上限。
const MAX_SPREAD: f32 = 5.0;
const MAX_OFFSET: f32 = 9.0;
/// 緑の縁の半径の、並びの半径に対する比の中央値の範囲。
const EDGE_RANGE: (f32, f32) = (0.925, 1.075);
/// 見えている位置の、丸の塊で中心を取り直す距離の上限。
const SNAP: f32 = 8.0;

/// 手札の並びの候補。
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub layout: HandLayout,
    /// 位置ごとの丸の証拠。輪の緑の割合からすぐ外の輪の緑の割合を引いた差（0以上）。件数が枚数。
    pub evidence: Vec<f32>,
    /// この並びのどの位置でもない所に、同じ大きさの丸がはっきり見える。
    pub outside: bool,
}

impl Candidate {
    /// 位置ごとの差から [`EVIDENCE_ZERO`] を引いた値の合計。
    pub fn score(&self) -> f32 {
        self.evidence.iter().map(|e| e - EVIDENCE_ZERO).sum()
    }
}

/// 実機の画面で位置を確かめた並びか。確かめていない並びは推定のままなので、選んでも答えない。
fn verified(layout: HandLayout, count: usize) -> bool {
    !(layout == HandLayout::Raised && count == 1)
}

/// 合計点が最も高い候補を選ぶ。言い切れなければ `None`。
///
/// 最も高い候補が次のどれかに当たれば答えず、次点には替えない：合計点が下限に届かない、並びの外に丸が見える、
/// 位置を撮影で確かめていない、1〜2枚の並びで見えないバッジがある、次点との差が小さい。
/// 並びの外に丸が見える候補は、差を測る次点から除く。
pub fn choose(candidates: &[Candidate]) -> Option<usize> {
    let (best, first) = candidates
        .iter()
        .enumerate()
        // 同点なら、外に丸が見えない方を選ぶ。
        .max_by(|a, b| {
            let score = a.1.score().total_cmp(&b.1.score());
            score.then_with(|| b.1.outside.cmp(&a.1.outside))
        })?;
    let count = first.evidence.len();
    // 1〜2枚は、1つ欠けると別の並びと区別できない。
    let small_and_hidden = count <= 2 && first.evidence.iter().any(|&e| e < SEEN_EVIDENCE);
    if first.score() < MIN_SCORE
        || first.outside
        || !verified(first.layout, count)
        || small_and_hidden
    {
        return None;
    }
    let runner_up = candidates
        .iter()
        .enumerate()
        .filter(|&(i, c)| i != best && !c.outside)
        .map(|(_, c)| c.score())
        .max_by(f32::total_cmp);
    match runner_up {
        Some(second) if first.score() - second < MIN_MARGIN => None,
        _ => Some(best),
    }
}

/// 見えたバッジの中心のずれと、緑の縁の半径の比。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// 表の位置からのずれ。1080pの画素で、右と下が正。
    pub dx: f32,
    pub dy: f32,
    /// 緑の縁の半径の、並びの半径に対する比。
    pub size: f32,
}

fn median(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    let middle = values.len() / 2;
    if values.len().is_multiple_of(2) {
        f32::midpoint(values[middle - 1], values[middle])
    } else {
        values[middle]
    }
}

/// 見えたバッジの中心が揃って表の位置の近くにあり、大きさが並びの半径に合うか。
/// 上げた形と下げた形の切り替わりの途中は、どちらかが合わない。
pub fn fits(measured: &[Fit]) -> bool {
    if measured.is_empty() {
        return false;
    }
    let mid_x = median(&mut measured.iter().map(|f| f.dx).collect::<Vec<_>>());
    let mid_y = median(&mut measured.iter().map(|f| f.dy).collect::<Vec<_>>());
    let size = median(&mut measured.iter().map(|f| f.size).collect::<Vec<_>>());
    mid_x.hypot(mid_y) <= MAX_OFFSET
        && measured
            .iter()
            .all(|f| (f.dx - mid_x).hypot(f.dy - mid_y) <= MAX_SPREAD)
        && (EDGE_RANGE.0..=EDGE_RANGE.1).contains(&size)
}

/// 選んだ並びにおけるカードの位置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    /// バッジの中心と直径。フレームの画素。見えない位置は並びの表の値。
    pub badge: CostBadge,
    /// バッジが見えたか。偽は見えなかったことだけを表し、理由は言わない。
    pub seen: bool,
}

/// 選んだ並び。位置は画面の左から右の順。
#[derive(Clone, Debug, PartialEq)]
pub struct Arrangement {
    pub layout: HandLayout,
    pub positions: Vec<Position>,
}

/// 帯の上の丸。
#[derive(Clone, Copy, Debug)]
struct Circle {
    /// 中央からの横と下端からの高さ。
    x: f32,
    height: f32,
    diameter: f32,
}

/// 1080pにそろえた帯の、緑の画素（255）。
struct Strip {
    mask: Image8Buf,
    /// 左端の列の、画面の中央からの位置。
    left: f32,
    /// 上端の行の、下端からの高さ。
    top: f32,
}

impl Strip {
    /// 切り出せなければ `None`。
    fn new(frame: &RgbaImage, region: &Region) -> Option<Self> {
        let band = normalized(frame, region)?;
        let hsv = rgb_to_hsv(band.view())?;
        let mask = in_range(hsv.view(), GREEN_LOW, GREEN_HIGH)?;
        let (x0, y0, _, _) = region.box_1080();
        Some(Self {
            mask,
            left: x0.round() - 960.0,
            top: 1080.0 - y0.round(),
        })
    }

    /// 中央からの横と下端からの高さを、帯の列と行にする。
    fn pixel(&self, x: f32, height: f32) -> (i32, i32) {
        (
            (x - self.left).round() as i32,
            (self.top - height).round() as i32,
        )
    }

    /// `(cx, cy)` を中心にした輪の緑の割合。輪が帯をはみ出すなら `None`。
    fn green(&self, offsets: &Offsets, cx: i32, cy: i32) -> Option<f32> {
        let (width, height) = (self.mask.width() as i32, self.mask.height() as i32);
        let reach = offsets.reach;
        if offsets.cells.is_empty()
            || cx < reach
            || cy < reach
            || cx + reach >= width
            || cy + reach >= height
        {
            return None;
        }
        let data = self.mask.data();
        let count = offsets
            .cells
            .iter()
            .filter(|&&(dx, dy)| data[((cy + dy) * width + cx + dx) as usize] != 0)
            .count();
        Some(count as f32 / offsets.cells.len() as f32)
    }
}
/// 輪の画素の、中心からのずれ。
struct Offsets {
    cells: Vec<(i32, i32)>,
    reach: i32,
}

/// 中心からの距離が `low` 以上 `high` 以下の画素。
fn annulus(low: f32, high: f32) -> Offsets {
    let reach = high as i32 + 1;
    let mut cells = Vec::new();
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let distance = (dx as f32).hypot(dy as f32);
            if distance >= low && distance <= high {
                cells.push((dx, dy));
            }
        }
    }
    Offsets { cells, reach }
}

/// 並びごとの輪。
struct Rings {
    ring: Offsets,
    near: Offsets,
}

impl Rings {
    fn new(radius: f32) -> Self {
        Self {
            ring: annulus(RING.0 * radius, RING.1 * radius),
            near: annulus(NEAR.0 * radius, NEAR.1 * radius),
        }
    }

    /// `(cx, cy)` を中心にした丸の証拠。輪の緑の割合からすぐ外の輪の緑の割合を引いた差。
    fn contrast(&self, strip: &Strip, cx: i32, cy: i32) -> Option<f32> {
        let near = strip.green(&self.near, cx, cy)?;
        let ring = strip.green(&self.ring, cx, cy)?;
        Some(ring - near)
    }
}

/// 帯の位置 `(x, height)` の周りで中心を [`SHIFT`] だけ振った、丸の証拠の最大（0以上）。
fn measure(strip: &Strip, rings: &Rings, x: f32, height: f32) -> f32 {
    let (px, py) = strip.pixel(x, height);
    let mut best = 0.0f32;
    for sy in [-SHIFT, 0, SHIFT] {
        for sx in [-SHIFT, 0, SHIFT] {
            if let Some(difference) = rings.contrast(strip, px + sx, py + sy) {
                best = best.max(difference);
            }
        }
    }
    best
}
/// 見えた位置の中心を細かく取り直し、緑の縁の半径を測る。
fn refine(strip: &Strip, rings: &Rings, radius: f32, x: f32, height: f32) -> Option<Fit> {
    let (px, py) = strip.pixel(x, height);
    let mut found = Vec::new();
    for dy in (-REFINE_RANGE..=REFINE_RANGE).step_by(REFINE_STEP) {
        for dx in (-REFINE_RANGE..=REFINE_RANGE).step_by(REFINE_STEP) {
            if let Some(difference) = rings.contrast(strip, px + dx, py + dy) {
                found.push((difference, dx, dy));
            }
        }
    }
    let top = found.iter().map(|f| f.0).max_by(f32::total_cmp)?;
    let near: Vec<(i32, i32)> = found
        .iter()
        .filter(|f| f.0 >= top - REFINE_PLATEAU)
        .map(|f| (f.1, f.2))
        .collect();
    let dx = near.iter().map(|n| n.0).sum::<i32>() as f32 / near.len() as f32;
    let dy = near.iter().map(|n| n.1).sum::<i32>() as f32 / near.len() as f32;
    let (cx, cy) = (px + dx.round() as i32, py + dy.round() as i32);
    let mut size = 0.0;
    for step in EDGE_FIRST..=EDGE_LAST {
        let factor = step as f32 * EDGE_STEP;
        let thin = annulus((factor - EDGE_STEP) * radius, factor * radius);
        let Some(share) = strip.green(&thin, cx, cy) else {
            continue;
        };
        if share >= 0.5 {
            size = factor;
        } else if size > 0.0 {
            break;
        }
    }
    Some(Fit { dx, dy, size })
}

/// 並びの `count` 枚の位置。中央からの横と下端からの高さ。
fn positions(layout: HandLayout, count: usize) -> Vec<(f32, f32)> {
    match layout {
        HandLayout::Raised => RAISED[count - 1].to_vec(),
        HandLayout::Lowered => LOWERED[count - 1]
            .iter()
            .enumerate()
            .map(|(i, &x)| (x, lowered_height(i, count)))
            .collect(),
    }
}

/// 小さい並びの `count` 枚の左から `index` 番目のバッジの高さ。
fn lowered_height(index: usize, count: usize) -> f32 {
    135.0 - 3.0 * index as f32 / (count.max(2) - 1) as f32
}

fn radius(layout: HandLayout) -> f32 {
    match layout {
        HandLayout::Raised => RAISED_RADIUS,
        HandLayout::Lowered => LOWERED_RADIUS,
    }
}

/// 帯の緑の塊のうち、バッジの大きさの丸で、証拠がはっきりあるもの。
fn circles(strip: &Strip, rings: &Rings, layout: HandLayout) -> Vec<Circle> {
    let Some(components) = connected_components_with_stats(strip.mask.view()) else {
        return Vec::new();
    };
    // 丸の中心の下端からの高さの範囲。
    let (low, high) = match layout {
        HandLayout::Raised => (150.0, 235.0),
        HandLayout::Lowered => (110.0, 160.0),
    };
    let size = 2.0 * radius(layout);
    let mut found = Vec::new();
    for stats in components.stats.iter().skip(1) {
        let (width, height) = (stats.width as f32, stats.height as f32);
        let fits = [width, height]
            .iter()
            .all(|&side| side >= 0.8 * size && side <= 1.12 * size);
        if !fits || !(0.75..=1.33).contains(&(width / height)) {
            continue;
        }
        let x = strip.left + stats.left as f32 + width / 2.0;
        let from_bottom = strip.top - (stats.top as f32 + height / 2.0);
        if !(low..=high).contains(&from_bottom) {
            continue;
        }
        if measure(strip, rings, x, from_bottom) >= OUTSIDE_EVIDENCE {
            found.push(Circle {
                x,
                height: from_bottom,
                diameter: f32::midpoint(width, height),
            });
        }
    }
    found
}

/// 上げた形か下げた形に対応する探索範囲と測定結果。
struct Kind {
    strip: Strip,
    rings: Rings,
    /// 9通りの並びの位置ごとの証拠。添字は枚数−1と位置。
    measured: Vec<Vec<f32>>,
    circles: Vec<Circle>,
}

impl Kind {
    fn new(frame: &RgbaImage, layout: HandLayout) -> Option<Self> {
        let region = match layout {
            HandLayout::Raised => &RAISED_BAND,
            HandLayout::Lowered => &LOWERED_BAND,
        };
        let strip = Strip::new(frame, region)?;
        let rings = Rings::new(radius(layout));
        let measured = (1..=9)
            .map(|count| {
                positions(layout, count)
                    .iter()
                    .map(|&(x, height)| measure(&strip, &rings, x, height))
                    .collect()
            })
            .collect();
        let circles = circles(&strip, &rings, layout);
        Some(Self {
            strip,
            rings,
            measured,
            circles,
        })
    }

    /// `count` 枚の並びの外に、同じ大きさの丸がはっきり見えるか。丸の塊と、他の枚数の表の位置の両方を見る。
    fn outside(&self, layout: HandLayout, count: usize) -> bool {
        let table = positions(layout, count);
        let near_table = |x: f32, height: f32| {
            table
                .iter()
                .any(|&(tx, th)| (x - tx).hypot(height - th) <= radius(layout))
        };
        let circle = self.circles.iter().any(|c| !near_table(c.x, c.height));
        circle
            || (1..=9).any(|other| {
                positions(layout, other)
                    .iter()
                    .zip(&self.measured[other - 1])
                    .any(|(&(x, height), &evidence)| {
                        evidence >= OUTSIDE_EVIDENCE && !near_table(x, height)
                    })
            })
    }
}

/// フレームの手札の並びを読む。言い切れなければ `None`。
pub fn find(frame: &RgbaImage) -> Option<Arrangement> {
    let kinds = [
        (HandLayout::Raised, Kind::new(frame, HandLayout::Raised)?),
        (HandLayout::Lowered, Kind::new(frame, HandLayout::Lowered)?),
    ];
    let mut candidates = Vec::with_capacity(18);
    for (layout, kind) in &kinds {
        for count in 1..=9 {
            candidates.push(Candidate {
                layout: *layout,
                evidence: kind.measured[count - 1].clone(),
                outside: kind.outside(*layout, count),
            });
        }
    }
    let chosen = choose(&candidates)?;
    let layout = candidates[chosen].layout;
    let count = candidates[chosen].evidence.len();
    let kind = &kinds[usize::from(layout == HandLayout::Lowered)].1;
    let table = positions(layout, count);
    let seen: Vec<bool> = kind.measured[count - 1]
        .iter()
        .map(|&evidence| evidence >= SEEN_EVIDENCE)
        .collect();
    let refined: Vec<Option<Fit>> = table
        .iter()
        .zip(&seen)
        .map(|(&(x, height), &seen)| {
            seen.then(|| refine(&kind.strip, &kind.rings, radius(layout), x, height))
                .flatten()
        })
        .collect();
    if !fits(&refined.iter().copied().flatten().collect::<Vec<_>>()) {
        return None;
    }
    let place = Place::new(frame.width(), frame.height());
    let positions = table
        .iter()
        .zip(&seen)
        .zip(&refined)
        .map(|((&(x, height), &seen), &fit)| {
            let near = kind
                .circles
                .iter()
                .map(|c| ((c.x - x).hypot(c.height - height), c))
                .filter(|&(distance, _)| fit.is_some() && distance <= SNAP)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, c)| c);
            let (x, height, diameter) = match (near, fit) {
                (Some(circle), _) => (circle.x, circle.height, circle.diameter),
                (None, Some(fit)) => (x + fit.dx, height - fit.dy, 2.0 * radius(layout)),
                (None, None) => (x, height, 2.0 * radius(layout)),
            };
            Position {
                badge: CostBadge {
                    cx: frame.width() as f32 / 2.0 + x * place.scale,
                    cy: frame.height() as f32 - height * place.scale,
                    d: diameter * place.scale,
                },
                seen,
            }
        })
        .collect();
    Some(Arrangement { layout, positions })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(layout: HandLayout, evidence: &[f32]) -> Candidate {
        Candidate {
            layout,
            evidence: evidence.to_vec(),
            outside: false,
        }
    }

    /// 合計は、位置ごとの差から0.4を引いた和。持ち上げた位置は点を引く。
    #[test]
    fn a_held_card_lowers_the_score_of_the_layout() {
        let held = candidate(HandLayout::Raised, &[0.9, 0.0, 0.9]);
        assert!((held.score() - 0.6).abs() < 1e-6, "{}", held.score());
    }

    #[test]
    fn the_highest_scoring_layout_is_chosen() {
        let candidates = [
            candidate(HandLayout::Raised, &[0.9, 0.9, 0.9]),
            candidate(HandLayout::Lowered, &[0.9, 0.9, 0.9, 0.9]),
        ];
        assert_eq!(choose(&candidates), Some(1));
    }

    #[test]
    fn a_layout_below_the_score_threshold_is_not_answered() {
        assert_eq!(
            choose(&[candidate(HandLayout::Raised, &[0.6, 0.4, 0.4])]),
            None
        );
        assert_eq!(choose(&[candidate(HandLayout::Raised, &[0.0; 3])]), None);
    }

    #[test]
    fn two_layouts_too_close_to_tell_apart_are_not_answered() {
        let candidates = [
            candidate(HandLayout::Raised, &[0.9, 0.9, 0.9]),
            candidate(HandLayout::Lowered, &[0.9, 0.9, 0.7]),
        ];
        assert_eq!(choose(&candidates), None);
    }

    #[test]
    fn a_circle_outside_the_chosen_layout_stops_the_answer() {
        let mut chosen = candidate(HandLayout::Raised, &[0.9, 0.9, 0.9]);
        chosen.outside = true;
        assert_eq!(choose(&[chosen]), None);
    }

    /// 外に丸が見える候補は答えられないので、差を測る相手にならない。
    #[test]
    fn a_layout_with_an_outside_circle_is_not_a_rival() {
        let mut subset = candidate(HandLayout::Lowered, &[0.9, 0.9, 0.9]);
        subset.outside = true;
        let candidates = [candidate(HandLayout::Raised, &[0.9, 0.9, 0.9]), subset];
        assert_eq!(choose(&candidates), Some(0));
    }

    /// 上げた形の1枚だけは、位置を実機で確かめていない。
    #[test]
    fn only_verified_layouts_are_answered() {
        let one = |layout| choose(&[candidate(layout, &[0.95])]);
        let two = |layout| choose(&[candidate(layout, &[0.95; 2])]);
        assert_eq!(one(HandLayout::Raised), None);
        assert_eq!(one(HandLayout::Lowered), Some(0));
        assert_eq!(two(HandLayout::Raised), Some(0));
        assert_eq!(two(HandLayout::Lowered), Some(0));
    }

    #[test]
    fn a_small_layout_with_a_hidden_badge_is_not_answered() {
        let hidden = candidate(HandLayout::Lowered, &[1.0, 0.5]);
        assert!(hidden.score() >= MIN_SCORE);
        assert_eq!(choose(&[hidden]), None);
    }

    fn fit(dx: f32, dy: f32, size: f32) -> Fit {
        Fit { dx, dy, size }
    }

    #[test]
    fn badges_that_agree_with_the_layout_fit() {
        assert!(fits(&[fit(4.0, 1.0, 1.05), fit(-4.0, 1.0, 1.0)]));
        assert!(fits(&[fit(0.0, 7.0, 1.0)]));
    }

    #[test]
    fn badges_shifted_unevenly_do_not_fit() {
        let uneven = [fit(0.0, 0.0, 1.0), fit(0.0, 0.0, 1.0), fit(8.0, 0.0, 1.0)];
        assert!(!fits(&uneven));
    }

    #[test]
    fn badges_far_from_the_table_or_of_another_size_do_not_fit() {
        assert!(!fits(&[fit(9.0, 10.0, 1.0); 3]));
        assert!(!fits(&[fit(0.0, 0.0, 1.15); 3]));
        assert!(!fits(&[fit(0.0, 0.0, 0.85); 3]));
        assert!(!fits(&[]));
    }

    /// 1080pの黒い画面に、中心を指定した緑の丸（中央は数字の代わりの白）を描く。
    fn frame_with_badges(badges: &[(u32, u32)], radius: f32) -> RgbaImage {
        let mut frame = RgbaImage::from_pixel(1920, 1080, image::Rgba([0, 0, 0, 255]));
        for &(cx, cy) in badges {
            let reach = radius as u32 + 1;
            for y in cy - reach..=cy + reach {
                for x in cx - reach..=cx + reach {
                    let r = (x as f32 - cx as f32).hypot(y as f32 - cy as f32);
                    let colour = match r {
                        _ if r <= 10.0 => [255, 255, 255, 255],
                        _ if r <= radius => [100, 200, 40, 255],
                        _ => continue,
                    };
                    frame.put_pixel(x, y, image::Rgba(colour));
                }
            }
        }
        frame
    }

    /// 撮影の大きい並び5枚の、バッジの中心。左から4枚目は持ち上げられていて見えない。
    const FIVE_WITH_A_HELD_CARD: [(u32, u32); 4] =
        [(507, 903), (718, 882), (930, 873), (1358, 895)];

    fn seen_of(found: &Arrangement) -> Vec<bool> {
        found.positions.iter().map(|p| p.seen).collect()
    }

    #[test]
    fn a_held_card_is_counted_and_returned_as_unseen() {
        let found = find(&frame_with_badges(&FIVE_WITH_A_HELD_CARD, 25.0)).expect("a hand");
        assert_eq!(found.layout, HandLayout::Raised);
        assert_eq!(seen_of(&found), [true, true, true, false, true]);
    }

    /// 持ち上げられた位置の背景が緑一色でも、バッジと数えない。
    #[test]
    fn a_green_background_is_not_a_badge() {
        let mut frame = frame_with_badges(&FIVE_WITH_A_HELD_CARD, 25.0);
        for y in 815..945 {
            for x in 1075..1215 {
                frame.put_pixel(x, y, image::Rgba([100, 200, 40, 255]));
            }
        }
        let found = find(&frame).expect("a hand");
        assert_eq!(found.positions.len(), 5);
        assert!(!found.positions[3].seen);
    }

    #[test]
    fn a_lowered_hand_with_a_hidden_badge_keeps_its_position() {
        // 下げた形の5枚の、左から3枚目を除いたバッジの中心。
        let badges = [(1176, 945), (1298, 946), (1543, 947), (1667, 948)];
        let found = find(&frame_with_badges(&badges, 16.0)).expect("a hand");
        assert_eq!(found.layout, HandLayout::Lowered);
        assert_eq!(seen_of(&found), [true, true, false, true, true]);
    }
    #[test]
    fn a_screen_without_badges_has_no_hand() {
        assert_eq!(find(&frame_with_badges(&[], 25.0)), None);
    }

    #[test]
    fn a_badge_outside_the_chosen_layout_stops_the_answer() {
        let mut badges = FIVE_WITH_A_HELD_CARD.to_vec();
        badges.push((1600, 900));
        assert_eq!(find(&frame_with_badges(&badges, 25.0)), None);
    }

    #[test]
    fn badges_shifted_unevenly_from_the_table_are_not_answered() {
        let shifted: Vec<(u32, u32)> = FIVE_WITH_A_HELD_CARD
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| if i % 2 == 0 { (x + 7, y) } else { (x - 7, y) })
            .collect();
        assert_eq!(find(&frame_with_badges(&shifted, 25.0)), None);
    }

    /// 切り替わりの途中の大きさのバッジは、どちらの並びにも合わせない。
    #[test]
    fn badges_of_another_size_are_not_answered() {
        assert_eq!(find(&frame_with_badges(&FIVE_WITH_A_HELD_CARD, 29.0)), None);
    }

    #[test]
    fn small_frames_have_no_hand() {
        for (width, height) in [(1, 1), (16, 9), (100, 60), (320, 40), (40, 320)] {
            let frame = RgbaImage::from_pixel(width, height, image::Rgba([100, 200, 40, 255]));
            assert_eq!(find(&frame), None, "{width}x{height}");
        }
    }

    #[test]
    fn the_ring_measures_the_share_of_green_pixels() {
        let mut mask = Image8Buf::zeroed(100, 100, cardsim_cv::Channels::One).expect("a mask");
        // 左半分だけを緑にすると、割合はおよそ半分になる。
        for y in 0..100 {
            for x in 0..50 {
                mask.data_mut()[y * 100 + x] = 255;
            }
        }
        let strip = Strip {
            mask,
            left: 0.0,
            top: 100.0,
        };
        let ring = annulus(RING.0 * RAISED_RADIUS, RING.1 * RAISED_RADIUS);
        assert!(ring.cells.iter().all(|&(dx, dy)| {
            let distance = f64::from(dx * dx + dy * dy).sqrt();
            (16.32..=22.08).contains(&distance)
        }));
        let share = strip.green(&ring, 50, 50).expect("inside the strip");
        assert!((0.45..0.55).contains(&share), "{share}");
        // 輪が帯をはみ出す中心は数えない。
        assert_eq!(strip.green(&ring, 0, 0), None);
    }
}
