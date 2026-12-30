//! 盤面の並びを推定し、カードごとの数字を所定の位置から読む。
//!
//! 枠は探さない。枚数（片側0〜5枚）と超進化の位置を組み合わせた63通りから、位置ごとの点の合計が最も高い並びを選ぶ。
//! 空いた位置にカードが無いと判断でき、覆いの下に枚数の異なる並びがありえないときだけ枚数を返す。
//! 攻撃や演出で列が上下に動くため、空いた位置は列の中心から上下にずらしても調べる。

use cardsim_cv::imgproc::{
    Interpolation, connected_components_with_stats, match_template, resize, rgb_to_gray, rgb_to_hsv,
};
use cardsim_cv::objdetect::hog;
use cardsim_cv::{Channels, Image8, Image8Buf};
use cardsim_nerve::{BoardKind, Tone};
use image::RgbaImage;

use crate::board::{Rect, Side};
use crate::digits::{DigitKind, Digits, Reader};
use crate::layout::{Anchor, Place, Region, normalized};

/// 成果物のマジックナンバー。
const MAGIC: &[u8; 4] = b"SVBM";
/// 成果物の形式の版。
const VERSION: u32 = 2;

/// 片側のカードの横位置を決める値。単位は1080pの1画素の10分の1。
#[derive(Clone, Copy)]
struct Spacing {
    /// 画面中央に対する並びの中央のずれ。
    centre: i32,
    /// 隣のカードの中心の間隔。
    pitch: i32,
    /// 超進化が外側を押し出す幅。
    push: i32,
}

/// 自分の場は相手の場より間隔が少し広い。
const ENEMY_SPACING: Spacing = Spacing {
    centre: -1,
    pitch: 2241,
    push: 332,
};
const ME_SPACING: Spacing = Spacing {
    centre: -4,
    pitch: 2266,
    push: 334,
};
/// 片側の枚数の最大。
const MAX_CARDS: usize = 5;

/// 16:9の窓での列の中心の高さ（画面中央を原点とし、1080pの画素で表す）。
const ENEMY_ROW: i32 = -192;
const ME_ROW: i32 = 61;
/// 16:9より縦長の窓で、余った高さに掛けて列の上下のずれを求める係数。
const ENEMY_RISE: f64 = -0.0513;
const ME_RISE: f64 = 0.0924;
/// 空いた位置を再確認するときに列の中心からずらす量（1080pの画素。上が負）。
const MOVES: [i32; 4] = [-24, -12, 12, 24];
/// 再確認に使う帯が元の帯から上下にはみ出す幅の上限。
const MOVE_REACH: i32 = 24;

/// 位置の特徴を取る帯の左右と上下の半分の幅（1080pの画素）と、縮めた帯の大きさ。
const STRIP_HALF: (f32, f32) = (700.0, 128.0);
const STRIP_SIZE: (usize, usize) = (350, 64);
/// 帯を1080pから縮める倍率。
const SHRINK: usize = 4;
/// HOGの窓。縮めた帯の画素。
const WINDOW: (usize, usize) = (56, 64);
const HOG: hog::Config = hog::Config {
    window: WINDOW,
    block: (16, 16),
    block_stride: (8, 8),
    cell: (8, 8),
    bins: 9,
};
/// 位置ごとの特徴量の次元。
const FEATURES: usize = 1512;

/// この点以上の位置はカードがあると言い切る。
const CARD_AT_LEAST: f32 = -0.35;
/// この点より低い位置はカードが無いと言い切る。
const NONE_BELOW: f32 = -0.1;
/// 選んだカードの中心からこれ以上離れた位置は、空いた所として確かめる。
const EMPTY_DISTANCE: i32 = 180;

/// カードの矩形の半分の幅と高さ（1080pの画素）と、超進化の中心が上へ寄る量。
const CARD_HALF: (f32, f32) = (82.5, 117.5);
const SUPER_HALF: (f32, f32) = (102.0, 146.0);
const SUPER_LIFT: f32 = 15.0;
/// カードの矩形のこの割合以上が覆いに重なる位置は見えないとする。
const COVERED_SHARE: f32 = 0.15;
/// 覆いの目印にする緑の丸の、直径の下限と上限（1080pの画素）とHSVの下限と上限。
/// 1つめは手に持ったカードと大写し。2つめは大写しが光る演出で色が飛んだ丸で、盤の緑の光を拾わないよう大きい丸に限る。
const DISCS: [(f32, f32, [u8; 3], [u8; 3]); 2] = [
    (40.0, 125.0, [32, 150, 110], [70, 255, 255]),
    (85.0, 125.0, [45, 30, 225], [85, 150, 255]),
];
/// 手に持ったカードの丸の直径。覆いの矩形はこれより大きい丸に比例して広げる。
const HELD_DISC: f32 = 60.0;
/// 盤面の切り出しの左上（1920×1080の中央寄せ）と大きさ。列の高さのずれと超進化の端まで入る。
const BOARD_CORNER: (i32, i32) = (230, 150);
const BOARD_SIZE: (i32, i32) = (1460, 680);
/// 切り出しの左上の、画面の中央からの1080pの座標。
const BOARD_ORIGIN: (i32, i32) = (BOARD_CORNER.0 - 960, BOARD_CORNER.1 - 540);

/// 数字を読む所（カードの中心からの1080pの座標）。超進化は枠が広いので横に広がる。
const ATTACK_SPOT: [(i32, i32); 2] = [(-74, 74), (-89, 74)];
const HEALTH_SPOT: [(i32, i32); 2] = [(70, 72), (85, 74)];
const COUNT_SPOT: (i32, i32) = (78, 62);
/// 数字の中心を探す左右の幅と、縦のずれ。
const DIGIT_REACH: (i32, i32) = (45, 16);
/// 見本が帯からはみ出さないように足す左右の余白。
const DIGIT_MARGIN: i32 = 26;
/// 2桁の字の中心の間隔の上限。
const DIGIT_PITCH: i32 = 46;

/// 位置ごとの点。ふつうのカードと超進化。
pub type Scores = [f32; 2];

/// 盤面の並びの読みに使う重み。
#[derive(Clone, Debug, PartialEq)]
pub struct BoardModel {
    /// ふつう・超進化の順の重み。最後の値は定数の項。
    weights: [Vec<f32>; 2],
}

impl BoardModel {
    /// バイト列から読み込む。形式か大きさが合わなければ理由を返す。
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let mut reader = Reader { bytes, pos: 0 };
        if reader.take(4)? != MAGIC {
            return Err("bad magic".to_string());
        }
        let version = reader.u32()?;
        if version != VERSION {
            return Err(format!("bad version {version}, expected {VERSION}"));
        }
        let features = reader.u32()? as usize;
        if features != FEATURES {
            return Err(format!(
                "bad feature length {features}, expected {FEATURES}"
            ));
        }
        let floats = |data: &[u8]| -> Vec<f32> {
            data.as_chunks::<4>()
                .0
                .iter()
                .map(|v| f32::from_le_bytes(*v))
                .collect()
        };
        let normal_weights = floats(reader.take((FEATURES + 1) * 4)?);
        let super_weights = floats(reader.take((FEATURES + 1) * 4)?);
        if reader.pos != bytes.len() {
            return Err(format!(
                "{} extra byte(s) after the weights",
                bytes.len() - reader.pos
            ));
        }
        let weights = [normal_weights, super_weights];
        if weights.iter().any(|v| v.iter().any(|x| !x.is_finite())) {
            return Err("a value is not finite".to_string());
        }
        Ok(Self { weights })
    }

    fn score(&self, features: &[f32]) -> Scores {
        let dot = |weights: &[f32]| {
            features
                .iter()
                .zip(weights)
                .map(|(x, w)| x * w)
                .sum::<f32>()
                + weights[FEATURES]
        };
        [dot(&self.weights[0]), dot(&self.weights[1])]
    }
}

/// 画面中央を原点とする各カードの横座標（1080pの画素）。`supers` は超進化の有無を画面の左から並べたもの。
/// 超進化は外側のカードを押し出す。
pub fn layout(side: Side, supers: &[bool]) -> Vec<i32> {
    let spacing = match side {
        Side::Enemy => ENEMY_SPACING,
        Side::Me => ME_SPACING,
    };
    // 中心からの距離は2倍した整数で比べる。
    let n = supers.len() as i32;
    let offset = |i: i32| 2 * i - (n - 1);
    (0..n)
        .map(|i| {
            let here = offset(i);
            let sign = here.signum();
            // 超進化で外側に押し出す幅の倍率。中央のカードは動かない。
            let mut pushes = i32::from(supers[i as usize]);
            for j in 0..n {
                let other = offset(j);
                let inner = other.abs() < here.abs() && (other == 0 || other.signum() == sign);
                if inner && supers[j as usize] {
                    pushes += if other == 0 { 1 } else { 2 };
                }
            }
            // 1画素の20分の1を単位に合計し、最も近い整数画素に丸める（中間なら大きい方）。
            let twentieths =
                2 * spacing.centre + spacing.pitch * here + 2 * sign * pushes * spacing.push;
            (twentieths + 10).div_euclid(20)
        })
        .collect()
}

/// 窓の大きさから求めた列の中心の高さ（画面中央を原点とし、1080pの画素で表す）。
fn row_of(side: Side, width: u32, height: u32) -> i32 {
    let (row, rise) = match side {
        Side::Enemy => (ENEMY_ROW, ENEMY_RISE),
        Side::Me => (ME_ROW, ME_RISE),
    };
    let excess = (f64::from(height) * 1920.0 / f64::from(width) - 1080.0).max(0.0);
    row + (rise * excess + 0.5).floor() as i32
}

/// 全部の並び（0〜5枚と超進化の組み合わせ）。
fn patterns() -> Vec<Vec<bool>> {
    let mut out = vec![Vec::new()];
    for n in 1..=MAX_CARDS {
        for bits in 0..(1u32 << n) {
            out.push((0..n).map(|i| bits & (1 << (n - 1 - i)) != 0).collect());
        }
    }
    out
}

/// いずれかの候補でカードが置かれる位置。左から。
pub fn positions(side: Side) -> Vec<i32> {
    let mut out: Vec<i32> = patterns().iter().flat_map(|p| layout(side, p)).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// 片側を一定の高さで調べた結果。`scores` と `covered` は調べた位置の順。[`choose`] には [`positions`] の全位置の結果を渡す。
#[derive(Clone, Debug)]
pub struct Row {
    pub scores: Vec<Scores>,
    /// 覆いで見えない位置。
    pub covered: Vec<bool>,
}

impl Row {
    /// `i` 番目の位置にカードの候補が無いか。覆われて見えない位置はここでは無視する。
    fn clear(&self, i: usize) -> bool {
        self.covered[i] || top(self.scores[i]) < NONE_BELOW
    }
}

/// 通常と超進化の点のうち高い方。
fn top(scores: Scores) -> f32 {
    scores[0].max(scores[1])
}

/// 選んだ並びのうち、覆いがなくカードの存在を確認できた位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub x: i32,
    pub super_evolved: bool,
}

/// 片側の認識結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arrangement {
    /// 片側の枚数。判断できなければ `None`。
    pub count: Option<u8>,
    /// 見えたカード。左から。
    pub cards: Vec<Placed>,
}

/// 空いているかを調べる位置。`cards` のどの位置からも `EMPTY_DISTANCE` 以上離れている。
fn apart(side: Side, cards: &[i32]) -> Vec<i32> {
    positions(side)
        .into_iter()
        .filter(|&x| cards.iter().all(|&c| (x - c).abs() >= EMPTY_DISTANCE))
        .collect()
}

/// 点から並びを選ぶ。
pub fn choose(side: Side, row: &Row) -> Arrangement {
    let positions = positions(side);
    let at = |x: i32| positions.binary_search(&x).expect("a layout position");
    let patterns = patterns();
    let mut best: Option<(f32, usize)> = None;
    for (p, pattern) in patterns.iter().enumerate() {
        let total: f32 = layout(side, pattern)
            .iter()
            .zip(pattern)
            .map(|(&x, &sup)| row.scores[at(x)][usize::from(sup)])
            .sum();
        if best.is_none_or(|(value, _)| total > value) {
            best = Some((total, p));
        }
    }
    let Some((_, p)) = best else {
        return Arrangement::default();
    };
    let chosen = &patterns[p];
    let xs = layout(side, chosen);
    let mut cards = Vec::new();
    let mut sure = true;
    for (&x, &super_evolved) in xs.iter().zip(chosen) {
        let i = at(x);
        if row.covered[i] || row.scores[i][usize::from(super_evolved)] < CARD_AT_LEAST {
            sure = false;
        } else {
            cards.push(Placed { x, super_evolved });
        }
    }
    // 空いた所にカードが無いと言えなければ、枚数は言わない。
    sure &= apart(side, &xs).into_iter().all(|x| row.clear(at(x)));
    // 隠れた所に枚数の違うカードの並びがありえるなら、枚数は言わない。
    sure &= patterns
        .iter()
        .filter(|other| other.len() != chosen.len())
        .all(|other| {
            let places: Vec<usize> = layout(side, other).iter().map(|&x| at(x)).collect();
            !places.iter().any(|&i| row.covered[i])
                || places
                    .iter()
                    .any(|&i| !row.covered[i] && top(row.scores[i]) < NONE_BELOW)
        });
    Arrangement {
        count: sure.then_some(chosen.len() as u8),
        cards,
    }
}

/// 画面の中央からの1080pの矩形。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Area {
    fn around(x: f32, y: f32, half: (f32, f32)) -> Self {
        Self {
            x0: x - half.0,
            y0: y - half.1,
            x1: x + half.0,
            y1: y + half.1,
        }
    }

    /// `self` のうち `other` に重なる面積の割合。
    fn share_covered_by(&self, other: &Area) -> f32 {
        let width = (self.x1.min(other.x1) - self.x0.max(other.x0)).max(0.0);
        let height = (self.y1.min(other.y1) - self.y0.max(other.y0)).max(0.0);
        width * height / ((self.x1 - self.x0) * (self.y1 - self.y0))
    }
}

/// カードの位置が覆いで見えないか。
fn covered(occluders: &[Area], x: i32, row: i32) -> bool {
    let card = Area::around(x as f32, row as f32, CARD_HALF);
    occluders
        .iter()
        .any(|area| card.share_covered_by(area) > COVERED_SHARE)
}

/// 覆いが載っている所の矩形を、緑のコストの丸の中心と直径から決める。`x`・`y` は画面の中央からの1080pの座標。
///
/// つかんだカードと大写しは丸の右下に、丸の大きさに比例して広がる。
/// 左上の説明の枠は画面の左を上から下まで使う。
fn area_of_disc(x: f32, y: f32, diameter: f32, left: f32, top: f32) -> Area {
    if x - left < 130.0 && y - top < 200.0 {
        Area {
            x0: left,
            y0: top,
            x1: left + 660.0,
            y1: top + 900.0,
        }
    } else {
        let k = (diameter / HELD_DISC).max(1.0);
        Area {
            x0: x - 40.0 * k,
            y0: y - 40.0 * k,
            x1: x + 240.0 * k,
            y1: y + 330.0 * k,
        }
    }
}

/// 盤面に重なる覆い（つかんだカード・大写し・説明の枠）を、緑のコストの丸で探す。
fn occluders(frame: &RgbaImage) -> Vec<Area> {
    let (width, height) = (frame.width(), frame.height());
    let s = Place::new(width, height).scale;
    if s <= 0.0 {
        return Vec::new();
    }
    // 手札の丸より上だけを見る。
    let bottom = ((height as f32 / 2.0 + 290.0 * s).round().max(0.0) as u32).min(height);
    let half_width = (width as f32 / s / 2.0).round() as usize;
    let half_height = (bottom as f32 / s / 2.0).round() as usize;
    let Some(small) = sampled(frame, bottom, half_width, half_height) else {
        return Vec::new();
    };
    let Some(hsv) = rgb_to_hsv(small.view()) else {
        return Vec::new();
    };
    let left = -(width as f32 / s) / 2.0;
    let top = -(height as f32 / s) / 2.0;
    let mut found = Vec::new();
    for (smallest, largest, low, high) in DISCS {
        let diameters = smallest..=largest;
        let Some(mask) = cardsim_cv::core::in_range(hsv.view(), low, high) else {
            continue;
        };
        let Some(components) = connected_components_with_stats(mask.view()) else {
            continue;
        };
        for c in components.stats.iter().skip(1) {
            let (w, h) = (c.width as f32 * 2.0, c.height as f32 * 2.0);
            let fill = c.area as f32 / (c.width * c.height) as f32;
            // 丸は手に持つと直径60画素ほど、大写しで110画素ほど。中の数字の分だけ塗りが欠ける。
            if diameters.contains(&w)
                && diameters.contains(&h)
                && (0.75..=1.33).contains(&(w / h))
                && (0.45..=0.75).contains(&fill)
            {
                let x = left + (c.left as f32 + c.width as f32 / 2.0) * 2.0;
                let y = top + (c.top as f32 + c.height as f32 / 2.0) * 2.0;
                found.push(area_of_disc(x, y, (c.width + c.height) as f32, left, top));
            }
        }
    }
    found
}
/// `frame` の上から `bottom` 行までを `wide`×`tall` に間引いたRGB。画素は元の2×2の平均。
///
/// 緑のコストの丸の検出には全面の面積平均を取る必要がない。
fn sampled(frame: &RgbaImage, bottom: u32, wide: usize, tall: usize) -> Option<Image8Buf> {
    let (width, height) = (frame.width() as usize, bottom as usize);
    if width < 2 || height < 2 || wide == 0 || tall == 0 {
        return None;
    }
    let at = |i: usize, from: usize, to: usize| {
        (((i as f32 + 0.5) * from as f32 / to as f32 - 1.0).max(0.0) as usize).min(from - 2)
    };
    let columns: Vec<usize> = (0..wide).map(|i| at(i, width, wide) * 4).collect();
    let raw = frame.as_raw();
    let stride = width * 4;
    let mut data = Vec::with_capacity(wide * tall * 3);
    for j in 0..tall {
        let top = at(j, height, tall) * stride;
        for &left in &columns {
            let (a, b) = (top + left, top + stride + left);
            for c in 0..3 {
                let sum = u16::from(raw[a + c])
                    + u16::from(raw[a + 4 + c])
                    + u16::from(raw[b + c])
                    + u16::from(raw[b + 4 + c]);
                data.push(((sum + 2) / 4) as u8);
            }
        }
    }
    Image8Buf::from_vec(data, wide, tall, Channels::Three)
}

/// `frame` の矩形をRGBにする。
fn rgb_of(frame: &RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) -> Option<Image8Buf> {
    if x1 <= x0 || y1 <= y0 || x1 > frame.width() || y1 > frame.height() {
        return None;
    }
    let (width, height) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut data = Vec::with_capacity(width * height * 3);
    let stride = frame.width() as usize * 4;
    let raw = frame.as_raw();
    for y in y0 as usize..y1 as usize {
        let row = &raw[y * stride + x0 as usize * 4..y * stride + x1 as usize * 4];
        for pixel in row.as_chunks::<4>().0 {
            data.extend_from_slice(&pixel[..3]);
        }
    }
    Image8Buf::from_vec(data, width, height, Channels::Three)
}

/// `row + from`（1080pの画素）を上端とする帯を `rows` 行に縮小し、グレースケールに変換する。
///
/// 縮小後の行数と上端の移動量（行数）を3の倍数にすると、1440pと1080pでは高さごとに帯を縮小したときと画素の区切りが一致する。
fn shrunk(frame: &RgbaImage, row: i32, from: i32, rows: usize) -> Option<Image8Buf> {
    let (width, height) = (frame.width(), frame.height());
    let s = Place::new(width, height).scale;
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0 + row as f32 * s);
    let to = from + (rows * SHRINK) as i32;
    let round = |value: f32, limit: u32| (value.round().max(0.0) as u32).min(limit);
    let strip = rgb_of(
        frame,
        round(cx - STRIP_HALF.0 * s, width),
        round(cy + from as f32 * s, height),
        round(cx + STRIP_HALF.0 * s, width),
        round(cy + to as f32 * s, height),
    )?;
    let strip = resize(strip.view(), STRIP_SIZE.0, rows, Interpolation::Area)?;
    rgb_to_gray(strip.view())
}

/// 列の中心の高さ `row` に合わせて帯を縮小し、グレースケールに変換する。下に余った行は使わない。
fn band(frame: &RgbaImage, row: i32) -> Option<Image8Buf> {
    let rows = STRIP_SIZE.1.next_multiple_of(3);
    shrunk(frame, row, -(STRIP_HALF.1 as i32), rows)
}

/// 縮小した帯で横座標 `x` に最も近い列。特徴量を取る領域の中心にする。
fn column(x: i32) -> i32 {
    STRIP_SIZE.0 as i32 / 2 + (x + SHRINK as i32 / 2).div_euclid(SHRINK as i32)
}

/// 帯の行の並び。
fn lines_of(data: &[u8]) -> &[[u8; STRIP_SIZE.0]] {
    data.as_chunks::<{ STRIP_SIZE.0 }>().0
}

/// `lines` の先頭から帯を切り出し、`places` の各位置の点を求める。
fn row_scores(
    lines: &[[u8; STRIP_SIZE.0]],
    model: &BoardModel,
    places: &[i32],
) -> Option<Vec<Scores>> {
    let lines = lines.get(..STRIP_SIZE.1)?;
    places
        .iter()
        .map(|&x| {
            let start = usize::try_from(column(x)).ok()?.checked_sub(WINDOW.0 / 2)?;
            let mut window = Vec::with_capacity(WINDOW.0 * WINDOW.1);
            for line in lines {
                window.extend_from_slice(line.get(start..start + WINDOW.0)?);
            }
            let view = Image8::gray(&window, WINDOW.0, WINDOW.1)?;
            Some(model.score(&hog::compute(view, HOG)?))
        })
        .collect()
}

/// 中心の高さが `row` の帯で `places` の各位置の点と覆いの有無を調べる。行が足りなければ `None`。
fn look(
    lines: &[[u8; STRIP_SIZE.0]],
    model: &BoardModel,
    occluders: &[Area],
    places: &[i32],
    row: i32,
) -> Option<Row> {
    let scores = row_scores(lines, model, places)?;
    let covered = places.iter().map(|&x| covered(occluders, x, row)).collect();
    Some(Row { scores, covered })
}

/// [`MOVES`] の各高さで `places` の各位置を調べる。元の帯 `band` の上下に足りない行だけを追加する。
fn moved_rows(
    frame: &RgbaImage,
    band: &Image8Buf,
    model: &BoardModel,
    occluders: &[Area],
    places: &[i32],
    row: i32,
) -> Option<Vec<Row>> {
    let more = MOVE_REACH as usize / SHRINK;
    let top = -(STRIP_HALF.1 as i32);
    let bottom = top + (band.height() * SHRINK) as i32;
    let mut data = shrunk(frame, row, top - MOVE_REACH, more)?.data().to_vec();
    data.extend_from_slice(band.data());
    data.extend_from_slice(shrunk(frame, row, bottom, more)?.data());
    let lines = lines_of(&data);
    MOVES
        .iter()
        .map(|&lift| {
            let start = (lift + MOVE_REACH) as usize / SHRINK;
            look(lines.get(start..)?, model, occluders, places, row + lift)
        })
        .collect()
}

/// 選んだカードから離れた位置を上下にずらして再確認する。返すカードは変えない。
/// 覆いの無い位置にカードの候補があるか、再確認できなければ枚数を `None` にする。
/// `moved` は再確認が必要なときだけ呼ぶ。調べる位置を受け取り、高さごとの結果を返す。
fn recheck(
    side: Side,
    mut arrangement: Arrangement,
    moved: impl FnOnce(&[i32]) -> Option<Vec<Row>>,
) -> Arrangement {
    if arrangement.count.is_none() {
        return arrangement;
    }
    // 枚数を言えるのは、選んだ並びのカードを全部返すときだけ。
    let cards: Vec<i32> = arrangement.cards.iter().map(|card| card.x).collect();
    let places = apart(side, &cards);
    if places.is_empty() {
        return arrangement;
    }
    let clear = moved(&places).is_some_and(|rows| {
        rows.iter()
            .all(|row| (0..places.len()).all(|i| row.clear(i)))
    });
    if !clear {
        arrangement.count = None;
    }
    arrangement
}

/// 高さ `row` で片側の並びを読む。帯が取れなければ枚数もカードも返さない。
fn read_side(
    frame: &RgbaImage,
    model: &BoardModel,
    occluders: &[Area],
    side: Side,
    row: i32,
) -> Arrangement {
    let Some(band) = band(frame, row) else {
        return Arrangement::default();
    };
    let lines = lines_of(band.data());
    let Some(here) = look(lines, model, occluders, &positions(side), row) else {
        return Arrangement::default();
    };
    recheck(side, choose(side, &here), |places| {
        moved_rows(frame, &band, model, occluders, places, row)
    })
}
/// 盤面の切り出し（1080p相当のRGB）。要る矩形だけを、そのたびにフレームから作る。
struct View<'a> {
    frame: &'a RgbaImage,
}

impl View<'_> {
    /// 画面中央を原点とする座標を、切り出し領域の左上を原点とする座標に変換する。
    fn point(&self, x: i32, y: i32) -> (i32, i32) {
        (x - BOARD_ORIGIN.0, y - BOARD_ORIGIN.1)
    }

    /// 切り出しの座標の矩形をRGBで取る。外に出れば `None`。
    fn rgb(&self, x0: i32, y0: i32, x1: i32, y1: i32) -> Option<Image8Buf> {
        let (width, height) = BOARD_SIZE;
        if x0 < 0 || y0 < 0 || x1 > width || y1 > height || x1 <= x0 || y1 <= y0 {
            return None;
        }
        // 画面の中央から3の倍数の所で切ると、1440pと1080pでは盤面をまとめて縮めたときと同じ画素になる。
        let down = |v: i32| v - v.rem_euclid(3);
        let (left, top) = (down(x0 + BOARD_CORNER.0), down(y0 + BOARD_CORNER.1));
        let region = Region::anchored(
            left as u32,
            top as u32,
            down(x1 + BOARD_CORNER.0 + 2) as u32,
            down(y1 + BOARD_CORNER.1 + 2) as u32,
            Anchor::Centre,
            Anchor::Centre,
        );
        let part = normalized(self.frame, &region)?;
        let (skip_x, skip_y) = (
            (x0 + BOARD_CORNER.0 - left) as usize,
            (y0 + BOARD_CORNER.1 - top) as usize,
        );
        let (wide, tall) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let mut data = Vec::with_capacity(wide * tall * 3);
        for line in part
            .data()
            .chunks_exact(part.width() * 3)
            .skip(skip_y)
            .take(tall)
        {
            data.extend_from_slice(&line[skip_x * 3..(skip_x + wide) * 3]);
        }
        Image8Buf::from_vec(data, wide, tall, Channels::Three)
    }
}

/// 認識した数値と字・地の色。
#[derive(Clone, Copy, Debug)]
struct Glyphs {
    value: u8,
    /// 下限を超えた分。同じ所に2種類の字を当てて、超えた分の大きいほうを取る。
    excess: f32,
    /// 字の色（RGBの中央値）。
    ink: [f32; 3],
    /// 字のまわりの色。
    ground: [f32; 3],
}

#[derive(Clone, Copy)]
struct Rule {
    kind: DigitKind,
    low: f32,
    /// 最良の字と次点の字の点差の下限。
    gap: f32,
    /// 数の中心と、読む所の中心のずれの上限。
    off: i32,
}

const FILL: Rule = Rule {
    kind: DigitKind::BoardFill,
    low: 0.78,
    gap: 0.10,
    off: 10,
};
const DAMAGED: Rule = Rule {
    kind: DigitKind::BoardDamaged,
    low: 0.57,
    gap: 0.08,
    off: 10,
};
const COUNTDOWN: Rule = Rule {
    kind: DigitKind::BoardCountdown,
    low: 0.52,
    gap: 0.08,
    off: 12,
};

struct Hit {
    /// 読む所の中心からの、字の中心の横のずれ。
    x: i32,
    digit: u8,
    score: f32,
    margin: f32,
    row: i32,
    width: i32,
    height: i32,
}

/// 緑の明るさの帯に数字の見本を当て、2桁までの数を読む。
fn number_at(board: &View, digits: &Digits, rule: Rule, spot: (i32, i32)) -> Option<Glyphs> {
    let samples = digits.samples(rule.kind);
    let tall = samples.iter().map(|s| s.height as i32).max()?;
    let (reach, shift) = DIGIT_REACH;
    let (u, v) = board.point(spot.0, spot.1);
    let (x0, y0) = (u - reach - DIGIT_MARGIN, v - tall / 2 - shift);
    let strip = board.rgb(
        x0,
        y0,
        u + reach + DIGIT_MARGIN,
        v + tall - tall / 2 + shift,
    )?;
    let green: Vec<u8> = strip
        .data()
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| p[1])
        .collect();
    let strip_view = Image8::gray(&green, strip.width(), strip.height())?;
    let columns = 2 * reach as usize + 1;
    let mut maps = vec![vec![-1.0f32; columns]; samples.len()];
    let mut rows = vec![vec![0i32; columns]; samples.len()];
    for (d, sample) in samples.iter().enumerate() {
        let template = Image8::gray(&sample.gray, sample.width as usize, sample.height as usize)?;
        let scores = match_template(strip_view, template)?;
        let first = (DIGIT_MARGIN - sample.width as i32 / 2).max(0) as usize;
        for (y, line) in scores.data().chunks_exact(scores.width()).enumerate() {
            for (column, &score) in line.iter().skip(first).take(columns).enumerate() {
                if score > maps[d][column] {
                    maps[d][column] = score;
                    rows[d][column] = y as i32;
                }
            }
        }
    }
    let mut best: Vec<f32> = (0..columns)
        .map(|c| maps.iter().fold(-1.0f32, |value, map| value.max(map[c])))
        .collect();
    let mut hits: Vec<Hit> = Vec::new();
    while hits.len() < 3 {
        let c = (0..columns).fold(0, |a, b| if best[b] > best[a] { b } else { a });
        if best[c] < rule.low {
            break;
        }
        let near: Vec<f32> = maps
            .iter()
            .map(|map| {
                map[c.saturating_sub(4)..(c + 5).min(columns)]
                    .iter()
                    .fold(-1.0f32, |value, &s| value.max(s))
            })
            .collect();
        let d = (0..near.len()).fold(0, |a, b| if near[b] > near[a] { b } else { a });
        let second = near
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != d)
            .fold(-1.0f32, |value, (_, &s)| value.max(s));
        let (width, height) = (samples[d].width as i32, samples[d].height as i32);
        hits.push(Hit {
            x: c as i32 - reach,
            digit: samples[d].digit,
            score: near[d],
            margin: near[d] - second,
            row: rows[d][c],
            width,
            height,
        });
        let radius = (width as f32 * 0.62) as usize;
        best[c.saturating_sub(radius)..(c + radius + 1).min(columns)].fill(-1.0);
    }
    hits.sort_by_key(|hit| hit.x);
    let (first, last) = (hits.first()?, hits.last()?);
    let off = (first.x * 2 - first.width + last.x * 2 + last.width) / 4;
    let count = hits.len() as i32;
    let allowed = match rule.kind {
        DigitKind::BoardCountdown => rule.off,
        _ => rule.off * count,
    };
    let joined = count == 1
        || (first.digit > 0 && (first.row - last.row).abs() <= 5 && last.x - first.x < DIGIT_PITCH);
    if count > 2 || hits.iter().any(|h| h.margin < rule.gap) || off.abs() > allowed || !joined {
        return None;
    }
    // 字の色と地の色は、左の字の所で見る。
    let left = x0 + DIGIT_REACH.0 + DIGIT_MARGIN + first.x - first.width / 2;
    let top = y0 + first.row;
    let area = board.rgb(left, top, left + first.width, top + first.height)?;
    let sample = samples.iter().find(|s| s.digit == first.digit)?;
    let median_of = |keep: &dyn Fn(u8) -> bool| -> [f32; 3] {
        let mut channels = [Vec::new(), Vec::new(), Vec::new()];
        for (pixel, &value) in area.data().as_chunks::<3>().0.iter().zip(&sample.gray) {
            if keep(value) {
                for (channel, &p) in channels.iter_mut().zip(pixel) {
                    channel.push(p);
                }
            }
        }
        channels.map(|mut values| {
            values.sort_unstable();
            values.get(values.len() / 2).copied().map_or(0.0, f32::from)
        })
    };
    let ink = if rule.kind == DigitKind::BoardDamaged {
        // ふちの見本では字の中が抜けるので、字の色は塗りの見本で拾う。
        let fill = digits
            .samples(DigitKind::BoardFill)
            .iter()
            .find(|s| s.digit == first.digit)?;
        ink_of(&area, fill.width as usize, fill.height as usize, &fill.gray)
    } else {
        median_of(&|value| value > 200)
    };
    let score = hits.iter().fold(1.0f32, |value, h| value.min(h.score));
    Some(Glyphs {
        value: hits.iter().fold(0, |value, h| value * 10 + h.digit),
        excess: score - rule.low,
        ink,
        ground: median_of(&|value| value < 12),
    })
}

/// 画像と見本の中心をそろえ、見本の濃い部分に対応する画素の色を取る。
fn ink_of(area: &Image8Buf, width: usize, height: usize, gray: &[u8]) -> [f32; 3] {
    let mut channels = [Vec::new(), Vec::new(), Vec::new()];
    let dx = (area.width() as isize - width as isize) / 2;
    let dy = (area.height() as isize - height as isize) / 2;
    for y in 0..height {
        for x in 0..width {
            let (ax, ay) = (x as isize + dx, y as isize + dy);
            if gray[y * width + x] <= 200
                || ax < 0
                || ay < 0
                || ax >= area.width() as isize
                || ay >= area.height() as isize
            {
                continue;
            }
            let at = (ay as usize * area.width() + ax as usize) * 3;
            for (channel, &p) in channels.iter_mut().zip(&area.data()[at..at + 3]) {
                channel.push(p);
            }
        }
    }
    channels.map(|mut values| {
        values.sort_unstable();
        values.get(values.len() / 2).copied().map_or(0.0, f32::from)
    })
}

/// 数の下の地の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ground {
    Blue,
    Red,
    Brown,
    /// 灰色がかった丸。
    Silver,
}

fn ground_of([r, g, b]: [f32; 3]) -> Option<Ground> {
    if b > 1.5 * r && b > 60.0 {
        Some(Ground::Blue)
    } else if r > 1.8 * g && r > 60.0 {
        Some(Ground::Red)
    } else if r > 1.2 * b && g > 0.55 * r {
        Some(Ground::Brown)
    } else if b >= r && r > 0.7 * b && (60.0..200.0).contains(&b) {
        Some(Ground::Silver)
    } else {
        None
    }
}

/// 字の色の別。どの色か分からなければ `None`。
fn tone_of([r, g, b]: [f32; 3]) -> Option<Tone> {
    let (low, high) = (r.min(g).min(b), r.max(g).max(b));
    if r > 1.4 * g && r > 60.0 {
        Some(Tone::Damaged)
    } else if g > 1.35 * r && g > 1.5 * b {
        Some(Tone::Raised)
    } else if low > 150.0 && high - low < 70.0 {
        Some(Tone::Base)
    } else {
        None
    }
}

/// カードから読んだ数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Numbers {
    pub attack: Option<(u8, Option<Tone>)>,
    pub health: Option<(u8, Option<Tone>)>,
    pub countdown: Option<u8>,
    pub stack: Option<u8>,
}

/// 数の窓が覆いに重なるか。`x`・`y` は画面の中央からの座標。
fn spot_hidden(occluders: &[Area], x: i32, y: i32) -> bool {
    let window = Area::around(x as f32, y as f32, (25.0, 28.0));
    occluders
        .iter()
        .any(|area| window.share_covered_by(area) > 0.0)
}

fn read_numbers(
    board: &View,
    digits: &Digits,
    occluders: &[Area],
    centre: (i32, i32),
    super_evolved: bool,
) -> Numbers {
    let kind = usize::from(super_evolved);
    let spot = |offset: (i32, i32)| (centre.0 + offset.0, centre.1 + offset.1);
    let visible = |offset: (i32, i32)| {
        let (x, y) = spot(offset);
        !spot_hidden(occluders, x, y)
    };
    let mut out = Numbers::default();
    let attack = visible(ATTACK_SPOT[kind])
        .then(|| number_at(board, digits, FILL, spot(ATTACK_SPOT[kind])))
        .flatten();
    // アミュレットには攻撃力の字がない。
    // 演出で地の色が変わっても、攻撃力の位置に字があれば体力をスタックやカウントダウンとして読まない。
    let amulet = !super_evolved && attack.is_none();
    if let Some(glyphs) = attack
        && ground_of(glyphs.ground) == Some(Ground::Blue)
    {
        out.attack = Some((glyphs.value, tone_of(glyphs.ink)));
    }
    if visible(HEALTH_SPOT[kind]) {
        let at = spot(HEALTH_SPOT[kind]);
        let fill = number_at(board, digits, FILL, at);
        let damaged = number_at(board, digits, DAMAGED, at);
        let best = [fill, damaged]
            .into_iter()
            .flatten()
            .max_by(|a, b| a.excess.total_cmp(&b.excess));
        if let Some(glyphs) = best
            && ground_of(glyphs.ground) == Some(Ground::Red)
        {
            out.health = Some((glyphs.value, tone_of(glyphs.ink)));
        }
        // スタックはダメージを受けないので、塗りの字で読めたときだけ答える。
        // ふちの見本は下限が低く、アミュレットのカウントダウンの大きい字を拾う。
        if amulet
            && out.health.is_none()
            && let Some(glyphs) = fill
            && matches!(
                ground_of(glyphs.ground),
                Some(Ground::Brown | Ground::Silver)
            )
        {
            out.stack = Some(glyphs.value);
        }
    }
    if amulet
        && out.health.is_none()
        && out.stack.is_none()
        && visible(COUNT_SPOT)
        && let Some(glyphs) = number_at(board, digits, COUNTDOWN, spot(COUNT_SPOT))
    {
        let [r, g, b] = glyphs.ink;
        if g > 1.07 * r && g > b && g > 200.0 {
            out.countdown = Some(glyphs.value);
        }
    }
    out
}

/// 盤面のカードの認識結果。
#[derive(Clone, Debug, PartialEq)]
pub struct SeenCard {
    pub side: Side,
    /// その側の左からの番号。枚数を言い切れなければ `None`。
    pub index: Option<u32>,
    /// フレームの画素座標。
    pub rect: Rect,
    pub super_evolved: bool,
    /// 数字の欄から読んだ種類。
    pub kind: Option<BoardKind>,
    pub numbers: Numbers,
}

/// 盤面の並びと、カードごとの読み。同定はしない。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub my_count: Option<u8>,
    pub enemy_count: Option<u8>,
    pub cards: Vec<SeenCard>,
}

/// 並びと数字を読む。数字の見本が無ければ数は答えない。
pub fn read_layout(frame: &RgbaImage, model: &BoardModel, digits: Option<&Digits>) -> Layout {
    let (width, height) = (frame.width(), frame.height());
    let s = Place::new(width, height).scale;
    if s <= 0.0 {
        return Layout::default();
    }
    let occluders = occluders(frame);
    let board = View { frame };
    let mut out = Layout::default();
    for side in [Side::Enemy, Side::Me] {
        let row = row_of(side, width, height);
        let arrangement = read_side(frame, model, &occluders, side, row);
        match side {
            Side::Enemy => out.enemy_count = arrangement.count,
            Side::Me => out.my_count = arrangement.count,
        }
        for (position, placed) in arrangement.cards.iter().enumerate() {
            let centre = (placed.x, row);
            let numbers = digits.map_or_else(Numbers::default, |digits| {
                read_numbers(&board, digits, &occluders, centre, placed.super_evolved)
            });
            let kind = if numbers.attack.is_some() || numbers.health.is_some() {
                Some(BoardKind::Follower)
            } else if numbers.countdown.is_some() || numbers.stack.is_some() {
                Some(BoardKind::Amulet)
            } else {
                None
            };
            out.cards.push(SeenCard {
                side,
                index: arrangement.count.map(|_| position as u32),
                rect: card_rect(width, height, s, centre, placed.super_evolved),
                super_evolved: placed.super_evolved,
                kind,
                numbers,
            });
        }
    }
    out
}

/// カードの矩形（フレームの画素）。
fn card_rect(width: u32, height: u32, s: f32, centre: (i32, i32), super_evolved: bool) -> Rect {
    let (half, lift) = if super_evolved {
        (SUPER_HALF, SUPER_LIFT)
    } else {
        (CARD_HALF, 0.0)
    };
    let cx = width as f32 / 2.0 + centre.0 as f32 * s;
    let cy = height as f32 / 2.0 + (centre.1 as f32 - lift) * s;
    Rect {
        x0: cx - half.0 * s,
        y0: cy - half.1 * s,
        x1: cx + half.0 * s,
        y1: cy + half.1 * s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    const DIGITS: &[u8] = include_bytes!("../../../assets/recognition/digits.bin");
    const MODEL: &[u8] = include_bytes!("../../../assets/recognition/board.bin");

    const BLUE: [u8; 3] = [40, 90, 200];
    const RED: [u8; 3] = [190, 60, 55];
    const WHITE: [u8; 3] = [250, 245, 235];

    /// 自分の場で `cards` に指定した位置と分類だけに正の点を与える。他の点は負。
    fn row(cards: &[(i32, bool)]) -> Row {
        let positions = positions(Side::Me);
        let mut scores = vec![[-1.0, -1.0]; positions.len()];
        for &(x, sup) in cards {
            let i = positions.binary_search(&x).expect("a layout position");
            scores[i][usize::from(sup)] = 1.0;
        }
        Row {
            covered: vec![false; positions.len()],
            scores,
        }
    }

    fn at(x: i32) -> usize {
        positions(Side::Me)
            .binary_search(&x)
            .expect("a layout position")
    }

    fn choose_me(row: &Row) -> Arrangement {
        choose(Side::Me, row)
    }

    fn placed(x: i32, super_evolved: bool) -> Placed {
        Placed { x, super_evolved }
    }

    // 期待する位置は、撮影の攻撃力と体力のバッジの中心を測った値から手で書いたもの。
    #[test]
    fn my_cards_are_spaced_wider_than_the_enemy_cards() {
        let flat = [false; 5];
        assert_eq!(layout(Side::Me, &flat), [-454, -227, 0, 226, 453]);
        assert_eq!(layout(Side::Enemy, &flat), [-448, -224, 0, 224, 448]);
        assert_eq!(layout(Side::Me, &[false; 4]), [-340, -114, 113, 340]);
    }

    #[test]
    fn a_super_evolved_card_pushes_itself_and_the_cards_outside_it() {
        assert_eq!(layout(Side::Me, &[false, true, false]), [-260, 0, 260]);
        assert_eq!(layout(Side::Me, &[true, false, false]), [-260, 0, 226]);
        assert_eq!(layout(Side::Me, &[true, false]), [-147, 113]);
        assert_eq!(
            layout(Side::Me, &[false, false, false, false, true]),
            [-454, -227, 0, 226, 486]
        );
        assert_eq!(layout(Side::Enemy, &[true, false, false]), [-257, 0, 224]);
        assert_eq!(layout(Side::Enemy, &[true, false]), [-145, 112]);
    }

    #[test]
    fn the_row_moves_with_the_height_the_window_has_to_spare() {
        // 4つの窓の大きさと、そこで測った列の高さ（画面の中央からの1080pの画素）。
        for ((width, height), enemy, me) in [
            ((2560, 1098), -192.0, 61.4),
            ((2138, 1227), -193.25, 63.4),
            ((1869, 1227), -201.2, 77.9),
            ((1856, 1392), -210.5, 94.8),
        ] {
            for (side, measured) in [(Side::Enemy, enemy), (Side::Me, me)] {
                let row = row_of(side, width, height);
                assert!(
                    (f64::from(row) - measured).abs() <= 1.0,
                    "{width}x{height} {side:?}: {row} against {measured}"
                );
            }
        }
    }

    #[test]
    fn every_position_has_a_whole_window_in_the_strip() {
        let half = WINDOW.0 as i32 / 2;
        for side in [Side::Enemy, Side::Me] {
            for x in positions(side) {
                let centre = column(x);
                assert!(
                    centre - half >= 0 && centre + half <= STRIP_SIZE.0 as i32,
                    "{side:?} {x}: column {centre}"
                );
            }
        }
    }

    #[test]
    fn the_cards_are_counted_when_every_other_position_is_clearly_empty() {
        let got = choose_me(&row(&[(-114, false), (146, true)]));
        assert_eq!(got.count, Some(2));
        assert_eq!(got.cards, [placed(-114, false), placed(146, true)]);
        assert_eq!(choose_me(&row(&[])).count, Some(0));
    }

    /// 自分の場で `chosen` を選んだ後、`MOVES` の `height` 番目の高さにだけ `seen` のカードがあるときの結果。
    fn rechecked(chosen: &[(i32, bool)], height: usize, seen: &[(i32, bool)]) -> Arrangement {
        recheck(Side::Me, choose_me(&row(chosen)), |places| {
            Some(
                (0..MOVES.len())
                    .map(|i| moved_row(places, if i == height { seen } else { &[] }))
                    .collect(),
            )
        })
    }

    /// 位置 `places` を調べた結果で、`cards` に指定した位置と分類だけが正の点を持つ。
    fn moved_row(places: &[i32], cards: &[(i32, bool)]) -> Row {
        let score = |x, sup| {
            if cards.contains(&(x, sup)) { 1.0 } else { -1.0 }
        };
        Row {
            scores: places
                .iter()
                .map(|&x| [score(x, false), score(x, true)])
                .collect(),
            covered: vec![false; places.len()],
        }
    }

    #[test]
    fn a_card_apart_from_the_chosen_ones_at_a_moved_height_leaves_the_count_unsaid() {
        let two = [(-114, false), (113, false)];
        for height in 0..MOVES.len() {
            assert_eq!(rechecked(&[], height, &[]).count, Some(0));
            assert_eq!(rechecked(&[], height, &[(113, false)]).count, None);
            assert_eq!(rechecked(&two, height, &[]).count, Some(2));
            for seen in [(340, false), (-340, true)] {
                let got = rechecked(&two, height, &[seen]);
                assert_eq!(got.count, None, "{height} {seen:?}");
                assert_eq!(got.cards, [placed(-114, false), placed(113, false)]);
            }
        }
        // 帯が取れなければ、空いた所を確かめられていない。
        let chosen = choose_me(&row(&two));
        assert_eq!(recheck(Side::Me, chosen, |_| None).count, None);
    }

    #[test]
    fn a_card_next_to_a_chosen_one_at_a_moved_height_keeps_the_count() {
        let two = [(-114, false), (113, false)];
        // 選んだカードの中心から180画素未満なら、同じカードがずれて見えている可能性がある。
        for seen in [(113, false), (0, false), (-147, true)] {
            assert_eq!(rechecked(&two, 0, &[seen]).count, Some(2), "{seen:?}");
        }
    }

    #[test]
    fn a_covered_position_at_a_moved_height_is_not_looked_at() {
        let got = recheck(Side::Me, choose_me(&row(&[])), |places| {
            let mut hidden = moved_row(places, &[(113, false)]);
            let i = places.iter().position(|&x| x == 113).expect("a place");
            hidden.covered[i] = true;
            Some(vec![hidden])
        });
        assert_eq!(got.count, Some(0));
    }

    #[test]
    fn the_moved_heights_are_not_taken_when_there_is_nothing_to_check() {
        let five = [-454, -227, 0, 226, 453].map(|x| (x, false));
        let mut unsure = row(&[(-114, false), (113, false)]);
        unsure.covered[at(113)] = true;
        for (chosen, count) in [
            (choose_me(&row(&five)), Some(5)),
            (choose_me(&unsure), None),
        ] {
            assert_eq!(chosen.count, count);
            let got = recheck(Side::Me, chosen.clone(), |_| {
                panic!("the moved heights were read")
            });
            assert_eq!(got, chosen);
        }
    }

    /// 上下に行を追加して求めた点が、高さごとに帯を切り出して求めた点と一致する。
    #[test]
    fn the_rows_added_for_a_moved_height_match_a_band_taken_there() {
        for (width, height) in [(1920, 1080), (2560, 1440)] {
            let frame = RgbaImage::from_fn(width, height, |x, y| {
                let v = ((x * 7 + y * 13) % 251) as u8;
                image::Rgba([v, v.wrapping_add(90), v.wrapping_mul(3), 255])
            });
            for (side, row) in [(Side::Enemy, ENEMY_ROW), (Side::Me, ME_ROW)] {
                let model = BoardModel::from_bytes(MODEL).expect("the embedded model");
                let places = positions(side);
                let here = band(&frame, row).expect("a band");
                let moved =
                    moved_rows(&frame, &here, &model, &[], &places, row).expect("the moved rows");
                assert_eq!(moved.len(), MOVES.len());
                for (lift, got) in MOVES.into_iter().zip(moved) {
                    let there = band(&frame, row + lift).expect("a band");
                    let expected = row_scores(lines_of(there.data()), &model, &places);
                    assert_eq!(
                        Some(got.scores),
                        expected,
                        "{width}x{height} {side:?} {lift}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_position_that_is_not_clearly_empty_leaves_the_count_unsaid() {
        let mut unsure = row(&[(-114, false), (113, false)]);
        unsure.scores[at(453)] = [0.0, -1.0];
        let got = choose_me(&unsure);
        assert_eq!(got.count, None);
        assert_eq!(got.cards, [placed(-114, false), placed(113, false)]);
    }

    #[test]
    fn a_card_that_looks_like_the_other_kind_is_not_answered_as_the_chosen_one() {
        // 右のカードは超進化らしいが、超進化の並びが置く位置からずれている。
        let mut mixed = row(&[(-114, false)]);
        mixed.scores[at(113)] = [-0.6, 1.0];
        let got = choose_me(&mixed);
        assert_eq!(got.count, None);
        assert_eq!(got.cards, [placed(-114, false)]);
    }

    #[test]
    fn a_covered_card_leaves_the_count_unsaid_and_keeps_the_others() {
        let mut covered = row(&[(-114, false), (113, false)]);
        covered.covered[at(113)] = true;
        let got = choose_me(&covered);
        assert_eq!(got.count, None);
        assert_eq!(got.cards, [placed(-114, false)]);
    }

    #[test]
    fn a_covered_position_that_could_hold_another_card_leaves_the_count_unsaid() {
        let mut empty = row(&[]);
        empty.covered[at(0)] = true;
        assert_eq!(choose_me(&empty).count, None);
    }

    #[test]
    fn a_covered_position_that_visible_ones_rule_out_does_not_hide_the_count() {
        let mut row = row(&[(-114, false), (113, false)]);
        row.covered[at(-587)] = true;
        assert_eq!(choose_me(&row).count, Some(2));
    }

    #[test]
    fn the_washed_out_disc_of_a_glowing_card_still_hides() {
        let mut frame = RgbaImage::from_pixel(1920, 1080, image::Rgba([60, 60, 60, 255]));
        for y in 0..1080u32 {
            for x in 0..1920u32 {
                let (dx, dy) = (x as i32 - 750, y as i32 - 250);
                if dx * dx + dy * dy <= 50 * 50 && !(dx.abs() < 15 && dy.abs() < 28) {
                    frame.put_pixel(x, y, image::Rgba([196, 255, 210, 255]));
                }
            }
        }
        assert!(covered(&occluders(&frame), 0, ENEMY_ROW));
    }

    #[test]
    fn the_large_disc_of_an_enlarged_card_hides_a_wider_area() {
        let mut frame = RgbaImage::from_pixel(1920, 1080, image::Rgba([60, 60, 60, 255]));
        // 画面の中央から (-210, -290) に直径106の丸。
        for y in 0..1080u32 {
            for x in 0..1920u32 {
                let (dx, dy) = (x as i32 - 750, y as i32 - 250);
                if dx * dx + dy * dy <= 53 * 53 && !(dx.abs() < 15 && dy.abs() < 28) {
                    frame.put_pixel(x, y, image::Rgba([110, 220, 40, 255]));
                }
            }
        }
        let found = occluders(&frame);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(covered(&found, 0, ENEMY_ROW));
        assert!(covered(&found, 0, ME_ROW));
        assert!(covered(&found, 224, ME_ROW));
        assert!(!covered(&found, -448, ME_ROW));
    }

    #[test]
    fn a_green_cost_disc_hides_the_cards_below_and_beside_it() {
        let mut frame = RgbaImage::from_pixel(1920, 1080, image::Rgba([60, 60, 60, 255]));
        // 画面の中央から (-40, -250) に直径60の丸。
        for y in 0..1080u32 {
            for x in 0..1920u32 {
                let (dx, dy) = (x as i32 - 920, y as i32 - 290);
                if dx * dx + dy * dy <= 900 && !(dx.abs() < 8 && dy.abs() < 16) {
                    frame.put_pixel(x, y, image::Rgba([110, 220, 40, 255]));
                }
            }
        }
        let found = occluders(&frame);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(covered(&found, 0, ENEMY_ROW));
        assert!(!covered(&found, -448, ENEMY_ROW));
    }

    fn digits() -> &'static Digits {
        static SAMPLES: OnceLock<Digits> = OnceLock::new();
        SAMPLES.get_or_init(|| Digits::from_bytes(DIGITS).expect("the embedded samples"))
    }

    fn blank_screen() -> RgbaImage {
        RgbaImage::from_pixel(1920, 1080, image::Rgba([60, 60, 60, 255]))
    }

    /// 画面の中央からの座標の画素を塗る。
    fn put(frame: &mut RgbaImage, x: i32, y: i32, color: [u8; 3]) {
        frame.put_pixel(
            (x + 960) as u32,
            (y + 540) as u32,
            image::Rgba([color[0], color[1], color[2], 255]),
        );
    }

    /// `spot` のまわりを地の色で塗り、`number` の塗りの字を中央にそろえて描く。
    fn paint(frame: &mut RgbaImage, spot: (i32, i32), number: &[u8], ground: [u8; 3]) {
        paint_kind(frame, spot, number, ground, DigitKind::BoardFill);
    }

    /// `spot` のまわりを地の色で塗り、`kind` の見本の字を中央にそろえて描く。
    fn paint_kind(
        frame: &mut RgbaImage,
        spot: (i32, i32),
        number: &[u8],
        ground: [u8; 3],
        kind: DigitKind,
    ) {
        let (u, v) = spot;
        for y in v - 34..v + 34 {
            for x in u - 40..u + 40 {
                put(frame, x, y, ground);
            }
        }
        let digits = digits();
        let glyphs: Vec<_> = number
            .iter()
            .map(|d| {
                digits
                    .samples(kind)
                    .iter()
                    .find(|s| s.digit == *d)
                    .expect("a sample of every digit")
            })
            .collect();
        let total: i32 = glyphs.iter().map(|g| g.width as i32 - 8).sum();
        let mut left = u - total / 2 - 4;
        for glyph in glyphs {
            let (w, h) = (glyph.width as i32, glyph.height as i32);
            for y in 0..h {
                for x in 0..w {
                    let alpha = f32::from(glyph.gray[(y * w + x) as usize]) / 255.0;
                    let (px, py) = (left + x, v - h / 2 + y);
                    let under = frame.get_pixel((px + 960) as u32, (py + 540) as u32).0;
                    let mixed = std::array::from_fn(|c| {
                        let under = f32::from(under[c]);
                        (under + (f32::from(WHITE[c]) - under) * alpha) as u8
                    });
                    put(frame, px, py, mixed);
                }
            }
            left += w - 8;
        }
    }
    fn spots(centre: (i32, i32)) -> [(i32, i32); 2] {
        [
            (centre.0 + ATTACK_SPOT[0].0, centre.1 + ATTACK_SPOT[0].1),
            (centre.0 + HEALTH_SPOT[0].0, centre.1 + HEALTH_SPOT[0].1),
        ]
    }

    #[test]
    fn the_numbers_are_read_on_their_own_ground_colours() {
        let centre = (0, ME_ROW);
        let [attack, health] = spots(centre);
        let mut screen = blank_screen();
        paint(&mut screen, attack, &[3], BLUE);
        paint(&mut screen, health, &[1, 2], RED);
        let got = read_numbers(&View { frame: &screen }, digits(), &[], centre, false);
        assert_eq!(got.attack, Some((3, Some(Tone::Base))));
        assert_eq!(got.health, Some((12, Some(Tone::Base))));
    }

    #[test]
    fn a_number_on_the_wrong_ground_colour_is_not_answered() {
        let centre = (0, ME_ROW);
        let [attack, health] = spots(centre);
        let mut screen = blank_screen();
        paint(&mut screen, attack, &[3], RED);
        paint(&mut screen, health, &[4], BLUE);
        let got = read_numbers(&View { frame: &screen }, digits(), &[], centre, false);
        assert_eq!((got.attack, got.health, got.stack), (None, None, None));
    }

    #[test]
    fn a_stack_is_read_from_the_filled_glyphs_and_not_from_the_outlined_ones() {
        const BROWN: [u8; 3] = [140, 100, 60];
        let centre = (0, ME_ROW);
        let [_, health] = spots(centre);
        let mut screen = blank_screen();
        paint(&mut screen, health, &[4], BROWN);
        let got = read_numbers(&View { frame: &screen }, digits(), &[], centre, false);
        assert_eq!(got.stack, Some(4));

        let mut outlined = blank_screen();
        paint_kind(&mut outlined, health, &[4], BROWN, DigitKind::BoardDamaged);
        let view = View { frame: &outlined };
        // ふちの見本の下限は超えているので、塗りの字に限らなければスタックと答える。
        assert!(number_at(&view, digits(), DAMAGED, health).is_some());
        let got = read_numbers(&view, digits(), &[], centre, false);
        assert_eq!(got.stack, None);
    }

    #[test]
    fn a_health_under_a_visible_attack_is_not_a_stack_when_an_effect_tints_the_card() {
        const TINTED: [u8; 3] = [140, 100, 60];
        let centre = (0, ME_ROW);
        let [attack, health] = spots(centre);
        let mut screen = blank_screen();
        paint(&mut screen, attack, &[8], TINTED);
        paint(&mut screen, health, &[8], TINTED);
        let got = read_numbers(&View { frame: &screen }, digits(), &[], centre, false);
        assert_eq!(got, Numbers::default());
    }

    #[test]
    fn a_number_with_a_covered_digit_is_not_answered() {
        let centre = (0, ME_ROW);
        let [_, health] = spots(centre);
        let mut screen = blank_screen();
        paint(&mut screen, health, &[1, 2], RED);
        // 右の字の所を地の色で塗りつぶす。
        let (u, v) = health;
        for y in v - 34..v + 34 {
            for x in u + 2..u + 40 {
                put(&mut screen, x, y, RED);
            }
        }
        let got = read_numbers(&View { frame: &screen }, digits(), &[], centre, false);
        assert_eq!(got.health, None);
    }

    #[test]
    fn a_number_under_an_occluder_is_not_answered() {
        let centre = (0, ME_ROW);
        let [attack, _] = spots(centre);
        let mut screen = blank_screen();
        paint(&mut screen, attack, &[3], BLUE);
        let edge = Area {
            x0: attack.0 as f32 + 10.0,
            y0: attack.1 as f32 - 50.0,
            x1: attack.0 as f32 + 200.0,
            y1: attack.1 as f32 + 50.0,
        };
        let got = read_numbers(&View { frame: &screen }, digits(), &[edge], centre, false);
        assert_eq!(got.attack, None);
    }

    #[test]
    fn a_small_or_empty_frame_reads_nothing_without_panicking() {
        let model = BoardModel::from_bytes(MODEL).expect("the embedded model");
        let digits = digits();
        for (width, height) in [(0, 0), (1, 1), (3, 15), (15, 3), (160, 90)] {
            let frame = RgbaImage::new(width, height);
            let got = read_layout(&frame, &model, Some(digits));
            assert!(got.cards.is_empty(), "{width}x{height}: {got:?}");
        }
    }

    #[test]
    fn a_broken_model_file_is_an_error() {
        assert!(BoardModel::from_bytes(MODEL).is_ok());
        let cut = &MODEL[..MODEL.len() - 1];
        let mut longer = MODEL.to_vec();
        longer.push(0);
        let mut magic = MODEL.to_vec();
        magic[0] = b'X';
        let mut version = MODEL.to_vec();
        version[4] = 9;
        let mut features = MODEL.to_vec();
        features[8] = 1;
        let mut not_a_number = MODEL.to_vec();
        not_a_number[12..16].copy_from_slice(&f32::NAN.to_le_bytes());
        for broken in [
            cut,
            &longer,
            &magic,
            &version,
            &features,
            &not_a_number,
            &[][..],
        ] {
            assert!(BoardModel::from_bytes(broken).is_err());
        }
    }
}
