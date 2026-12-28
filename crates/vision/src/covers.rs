//! 盤面のフォロワーの【守護】と【バリア】を、1枚の画像と枠から読む。
//!
//! `vase/eye/src/vase_eye/covers.py` が作る重み（`assets/recognition/covers.bin`）を実行ファイルに埋め込んで使う。
//! 印ごとに次の2通りで判定し、両方が「ある」なら「ある」、両方が「無い」なら「無い」、ほかは「分からない」とする。
//! 攻撃力と体力のバッジ（超進化では体力だけ）の地の色が変わっていれば、演出などが重なったとみなして「分からない」とする。
//!
//! - `points`：曲線に沿って点を打ち、法線方向の色の変化が条件を満たす点の割合を求める。
//! - 帯：曲線の法線に沿って画素を取り、帯状に並べる。縁が直線になるように位置を合わせ、半径方向の色の差から特徴量を求めて加重和を取る。
//!
//! 超進化の枠では、【守護】の曲線を拡大縮小して平行移動する。【バリア】の判定には横長の楕円と専用の重みを使う。
//!
//! 重みを作る側と同じ答えにするため、演算の順と `f32`・`f64` の別を道具に揃える。総和は前から順に足す。

use cardsim_cv::imgproc::remap;
use cardsim_cv::{Image8, ImageF32};
use image::RgbaImage;

use crate::board::{self, Rect, Side};

const MAGIC: &[u8; 4] = b"CCVR";
const VERSION: u32 = 2;

/// 帯を引く半径の範囲と、位置を合わせた帯で特徴にする範囲（枠の幅の1/100、両端を含む）。
#[derive(Clone, Copy)]
struct Shape {
    strip: (i32, i32),
    base: (i32, i32),
    /// `points` が法線の向きに引く位置（枠の幅の1/1000）。
    offsets: &'static [i32],
}

/// 線の帯の12点と、外と内の点。
const WARD: Shape = Shape {
    strip: (-39, 33),
    base: (-17, 11),
    offsets: &[
        -90, -80, -70, -60, -50, -40, -30, -20, -10, 0, 10, 20, 70, -170,
    ],
};
/// 縁の6点、外の3点、内の1点。
const BARRIER: Shape = Shape {
    strip: (-36, 36),
    base: (-14, 14),
    offsets: &[-40, -30, -20, -10, 0, 10, 50, 65, 80, -90],
};
const BARRIER_RIM: usize = 6;
const BARRIER_OUT: usize = 3;

/// バッジの中心の周りの、地の色を引く点（数字の白を避ける）。
const BADGE_AROUND: [(f32, f32); 6] = [
    (-0.085, 0.0),
    (0.085, 0.0),
    (0.0, -0.10),
    (0.0, 0.085),
    (-0.06, -0.05),
    (0.06, -0.05),
];
const ATTACK_BADGE: (f32, f32) = (0.05, 1.16);
const HEALTH_BADGE: (f32, f32) = (0.92, 1.16);

const EDGE_CAP: f32 = 40.0;
const SCALE: f32 = 64.0;
const CLIP: f32 = 1.5;

/// 位置合わせで動かす (横, 縦, 半径)。1/100。
type Move = [i32; 3];

/// 曲線の点と外向きの単位ベクトル。枠の幅が単位。
#[derive(Clone, Default)]
struct Curve {
    x: Vec<f32>,
    y: Vec<f32>,
    nx: Vec<f32>,
    ny: Vec<f32>,
}

impl Curve {
    /// 超進化の枠に合わせて【守護】の曲線を中心の周りで拡大縮小し、平行移動する。法線の向きは変わらない。
    fn placed(&self, center: [f32; 2], transform: [f32; 3]) -> Curve {
        let [dx, dy, scale] = transform;
        let place = |values: &[f32], c: f32, d: f32| {
            values.iter().map(|&v| c + (v - c) * scale + d).collect()
        };
        Curve {
            x: place(&self.x, center[0], dx),
            y: place(&self.y, center[1], dy),
            nx: self.nx.clone(),
            ny: self.ny.clone(),
        }
    }

    /// 法線の向きに `offsets` だけずらした点を、(offsets, 点) の順に並べる。
    fn at(&self, offsets: &[f32], into: &mut Vec<[f32; 2]>) {
        for &o in offsets {
            for k in 0..self.x.len() {
                into.push([self.x[k] + o * self.nx[k], self.y[k] + o * self.ny[k]]);
            }
        }
    }
}

/// 半径方向に線形補間する位置。
#[derive(Clone, Copy)]
struct Place {
    index: u16,
    fraction: f32,
}

impl Place {
    /// 半径が `low`（1/100）から0.01刻みで `count` 個並ぶ帯の、半径 `at` の位置。
    fn new(at: f32, low: i32, count: usize) -> Self {
        let first = low as f32 / 100.0;
        let bound = (count as f64 - 1.001) as f32;
        let position = ((at - first) / 0.01).max(0.0).min(bound);
        let index = position as u16;
        Self {
            index,
            fraction: position - f32::from(index),
        }
    }

    /// (半径, 角度) の面の、角度 `angle` の値を読む。
    fn read(self, plane: &[f32], angles: usize, angle: usize) -> f32 {
        let at = usize::from(self.index) * angles + angle;
        plane[at] * (1.0 - self.fraction) + plane[at + angles] * self.fraction
    }
}

/// 印ごとの判定に使うパラメーター。
#[derive(Clone)]
struct Mark {
    shape: Shape,
    /// `points` で色の差に設けるしきい値と、青い縁の候補にする `B - G` の下限。
    step: f32,
    gate: f32,
    points_low: f64,
    points_high: f64,
    /// 帯の角度ごとの外向きの単位法線ベクトル。
    normals: Vec<[f32; 2]>,
    /// `ward` の特徴で角度を丸める区切りの番号。`barrier` は空。
    bins: Vec<usize>,
    /// 位置合わせの候補。粗い刻みがあれば、その刻みの全部。
    moves: Vec<Move>,
    /// 粗い刻み（1/100）。0なら `moves` が全部の候補。
    coarse: i32,
    /// `moves` の候補ごと・角度ごとに読む位置。
    places: Vec<Place>,
    mean: Vec<f64>,
    weights: Vec<f64>,
    band_low: f64,
    band_high: f64,
    /// 画素値を取得する点の座標（枠の座標系）。`points` の点、帯の点の順。
    grid: Vec<[f32; 2]>,
    /// `points` の曲線の点の数。
    curve_points: usize,
}

/// (横, 縦, 半径) の組。小さく動かすものを先に並べ、同点では動かさない方を選ぶ。
fn candidates(limit: Move, step: i32) -> Vec<Move> {
    let spans = limit.map(|v| v / step);
    let mut moves = Vec::new();
    for x in -spans[0]..=spans[0] {
        for y in -spans[1]..=spans[1] {
            for r in -spans[2]..=spans[2] {
                moves.push([x * step, y * step, r * step]);
            }
        }
    }
    moves.sort_by_key(|m| m[0].abs() + m[1].abs() + m[2].abs());
    moves
}

/// 位置合わせの候補と法線から求めた半径方向のずれ。
fn radial_shift(normal: [f32; 2], step: Move) -> f32 {
    let [x, y, r] = step.map(|v| v as f32 / 100.0);
    r + x * normal[0] + y * normal[1]
}

impl Mark {
    fn angles(&self) -> usize {
        self.normals.len()
    }

    fn radii(&self) -> usize {
        (self.shape.strip.1 - self.shape.strip.0 + 1) as usize
    }

    fn places_of(&self, moves: &[Move]) -> Vec<Place> {
        moves
            .iter()
            .flat_map(|&step| {
                self.normals.iter().map(move |&normal| {
                    Place::new(radial_shift(normal, step), self.shape.strip.0, self.radii())
                })
            })
            .collect()
    }

    /// 縁の強さを角度について足した値が最も大きい候補。同じなら先の候補。
    fn best(&self, strength: &[f32], moves: &[Move], places: &[Place]) -> Move {
        let angles = self.angles();
        let mut best = (f32::NEG_INFINITY, [0; 3]);
        for (&step, row) in moves.iter().zip(places.chunks_exact(angles)) {
            let mut score = 0.0f32;
            for (angle, place) in row.iter().enumerate() {
                score += place.read(strength, angles, angle);
            }
            if score > best.0 {
                best = (score, step);
            }
        }
        best.1
    }

    /// 外へ向かって印の色が落ちる強さ。(半径, 角度) で、半径の端は0。
    fn edge_strength(&self, strip: &[Vec<f32>; 3], barrier: bool) -> Vec<f32> {
        let [r, g, b] = strip;
        let angles = self.angles();
        let plane: Vec<f32> = (0..r.len())
            .map(|k| {
                if barrier {
                    (b[k] - r[k]).max(0.0)
                } else {
                    (g[k] - b[k]).max(0.0) * ((g[k] - r[k] + 15.0) / 30.0).clamp(0.0, 1.0)
                }
            })
            .collect();
        let mut out = vec![0.0f32; plane.len()];
        for i in 0..self.radii() - 5 {
            for a in 0..angles {
                let at = |k: usize| plane[(i + k) * angles + a];
                let inner = (at(0) + at(1) + at(2)) / 3.0;
                let outer = (at(3) + at(4) + at(5)) / 3.0;
                out[(i + 2) * angles + a] = (inner - outer).clamp(0.0, EDGE_CAP);
            }
        }
        out
    }

    /// 縁がいちばんまっすぐに並ぶ候補。粗く探してから周りを探し直す。
    fn align(&self, strip: &[Vec<f32>; 3], barrier: bool) -> Move {
        if self.moves.len() == 1 {
            return self.moves[0];
        }
        let strength = self.edge_strength(strip, barrier);
        let found = self.best(&strength, &self.moves, &self.places);
        if self.coarse == 0 {
            return found;
        }
        let limit: Move =
            std::array::from_fn(|k| self.moves.iter().map(|m| m[k].abs()).max().unwrap_or(0));
        let spread = limit.map(|v| if v > 0 { self.coarse - 1 } else { 0 });
        let around: Vec<Move> = candidates(spread, 1)
            .into_iter()
            .map(|step| std::array::from_fn(|k| (found[k] + step[k]).clamp(-limit[k], limit[k])))
            .collect();
        self.best(&strength, &around, &self.places_of(&around))
    }

    /// 位置合わせ後の帯で内側3点と外側3点の色の平均の差を求め、正規化して半径方向に2点ずつ平均する。
    /// 【守護】では角度の区間ごとの平均を使い、【バリア】では全角度の値を小さい順に並べて四分位点の値を使う。
    fn features(&self, strip: &[Vec<f32>; 3], barrier: bool) -> Vec<f32> {
        let step = self.align(strip, barrier);
        let angles = self.angles();
        let (low, high) = self.shape.base;
        let rows = (high - low + 1) as usize;
        let places: Vec<Place> = (low..=high)
            .flat_map(|radius| {
                self.normals.iter().map(move |&normal| {
                    let at = radius as f32 / 100.0 + radial_shift(normal, step);
                    Place::new(at, self.shape.strip.0, self.radii())
                })
            })
            .collect();
        let pairs = (rows - 5) / 2;
        // (色, 半径の組, 角度) の順。
        let mut differences = Vec::with_capacity(3 * pairs * angles);
        for channel in strip {
            let aligned: Vec<f32> = places
                .iter()
                .enumerate()
                .map(|(k, place)| place.read(channel, angles, k % angles))
                .collect();
            let difference = |i: usize, a: usize| {
                let at = |k: usize| aligned[(i + k) * angles + a];
                let inner = (at(0) + at(1) + at(2)) / 3.0;
                let outer = (at(3) + at(4) + at(5)) / 3.0;
                ((inner - outer) / SCALE).clamp(-CLIP, CLIP)
            };
            for pair in 0..pairs {
                for a in 0..angles {
                    differences.push(f32::midpoint(
                        difference(2 * pair, a),
                        difference(2 * pair + 1, a),
                    ));
                }
            }
        }
        if barrier {
            let ranks =
                [0.25, 0.5, 0.75].map(|q| (q * (angles - 1) as f64).round_ties_even() as usize);
            let mut out = Vec::with_capacity(3 * pairs * ranks.len());
            for row in differences.chunks_exact(angles) {
                let mut sorted = row.to_vec();
                sorted.sort_by(f32::total_cmp);
                out.extend(ranks.map(|rank| sorted[rank]));
            }
            return out;
        }
        let pools = self.bins.iter().max().map_or(0, |&b| b + 1);
        let mut out = Vec::with_capacity(3 * pairs * pools);
        for row in differences.chunks_exact(angles) {
            let mut total = vec![0.0f32; pools];
            let mut count = vec![0u32; pools];
            for (&value, &bin) in row.iter().zip(&self.bins) {
                total[bin] += value;
                count[bin] += 1;
            }
            out.extend(total.iter().zip(&count).map(|(t, &n)| t / n as f32));
        }
        out
    }

    fn band_score(&self, strip: &[Vec<f32>; 3], barrier: bool) -> f64 {
        let values = self.features(strip, barrier);
        let mut score = 0.0f64;
        for ((&value, &mean), &weight) in values.iter().zip(&self.mean).zip(&self.weights) {
            score += (f64::from(value) - mean) * weight;
        }
        score
    }

    /// 曲線上で法線方向の色の変化が印の条件を満たす点の割合。
    fn points_score(&self, rgb: &[Vec<f32>; 3], barrier: bool) -> f64 {
        let [r, g, b] = rgb;
        let n = self.curve_points;
        let count = self.shape.offsets.len();
        let hits = (0..n)
            .filter(|&k| {
                if barrier {
                    let at = |offset: usize| offset * n + k;
                    let blue = |offset: usize| b[at(offset)] - r[at(offset)];
                    let light = |offset: usize| {
                        let i = at(offset);
                        (r[i] + 2.0 * g[i] + b[i]) / 4.0
                    };
                    let rim = (0..BARRIER_RIM).fold(f32::NEG_INFINITY, |best, o| {
                        let lit = b[at(o)] > 150.0 && b[at(o)] - g[at(o)] > self.gate;
                        best.max(if lit { blue(o) } else { -255.0 })
                    });
                    let outside = (BARRIER_RIM..BARRIER_RIM + BARRIER_OUT)
                        .fold(f32::INFINITY, |least, o| least.min(blue(o)))
                        .max(0.0);
                    let brightest =
                        (0..BARRIER_RIM).fold(f32::NEG_INFINITY, |best, o| best.max(light(o)));
                    rim - outside > self.step && brightest > light(count - 1) - 10.0
                } else {
                    let lime = |offset: usize| {
                        let i = offset * n + k;
                        (g[i] - b[i]).max(0.0) * ((g[i] - r[i] + 15.0) / 30.0).clamp(0.0, 1.0)
                    };
                    let line = (0..count - 2).fold(f32::NEG_INFINITY, |best, o| best.max(lime(o)));
                    let around = f32::midpoint(lime(count - 2), lime(count - 1));
                    line - around > self.step
                }
            })
            .count();
        hits as f64 / n as f64
    }

    /// 両方の読みが同じ答えならそれ、ほかは `None`。
    fn answer(&self, points: f64, band: f64) -> Option<bool> {
        let threshold = |score: f64, low: f64, high: f64| {
            if score >= high {
                Some(true)
            } else if score <= low {
                Some(false)
            } else {
                None
            }
        };
        let by_points = threshold(points, self.points_low, self.points_high);
        by_points.filter(|_| by_points == threshold(band, self.band_low, self.band_high))
    }
}

/// 印ごとの判定結果と点数。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MarkRead {
    /// `None` は「分からない」。
    pub answer: Option<bool>,
    /// 曲線上で色の条件を満たす点の割合。
    pub points: f64,
    /// 帯の点数。
    pub band: f64,
}

/// 1枚のカードの読み。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CoverRead {
    pub ward: MarkRead,
    pub barrier: MarkRead,
}

/// 読み込んだ重み。
pub struct CoverModel {
    /// 覆いの無い枠のバッジの地の色の下限。攻撃力は `B - R`、体力は `R - B`。
    badges: [f64; 2],
    /// 添字は超進化なら1、それ以外は0。【守護】は曲線の配置だけが異なる。
    ward: [Mark; 2],
    barrier: [Mark; 2],
}

/// 6点の第3四分位数。小さい順に4番目の値から5番目の値までの3/4の位置を線形補間する。
/// 強化を示す緑の数字に一部の点が重なっても、バッジの地の色を拾うため。
fn upper_quartile(values: [f32; 6]) -> f64 {
    let mut sorted = values.map(f64::from);
    sorted.sort_by(f64::total_cmp);
    sorted[3] + 0.75 * (sorted[4] - sorted[3])
}

impl CoverModel {
    /// 重みのバイト列を読み込む。形式や版が対応外ならエラー。
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let mut cursor = Cursor(bytes);
        if cursor.take::<4>()? != *MAGIC {
            return Err("not a covers file".to_owned());
        }
        let version = cursor.u32()?;
        if version != VERSION {
            return Err(format!("unsupported covers file version {version}"));
        }
        let badges = [cursor.f64()?, cursor.f64()?];
        let center = [cursor.f32()?, cursor.f32()?];
        let transform = [cursor.f32()?, cursor.f32()?, cursor.f32()?];
        let (ward, [points, band]) = Mark::read(&mut cursor, WARD, false)?;
        let super_ward = Mark {
            grid: grid(
                ward.shape,
                &points.placed(center, transform),
                &band.placed(center, transform),
            ),
            ..ward.clone()
        };
        let (barrier, _) = Mark::read(&mut cursor, BARRIER, true)?;
        let (super_barrier, _) = Mark::read(&mut cursor, BARRIER, true)?;
        if !cursor.0.is_empty() {
            return Err("the covers file has trailing bytes".to_owned());
        }
        Ok(Self {
            badges,
            ward: [ward, super_ward],
            barrier: [barrier, super_barrier],
        })
    }

    /// 枠 `rect` のフォロワーを読む。枠の幅が正でないか、画像が空なら「分からない」。
    pub fn read(
        &self,
        frame: &RgbaImage,
        rect: &Rect,
        side: Side,
        super_evolved: bool,
    ) -> CoverRead {
        let (x0, y0, width) = board::overlay_origin(rect, side);
        if !(width > 0.0 && x0.is_finite() && y0.is_finite() && width.is_finite()) {
            return CoverRead::default();
        }
        let state = usize::from(super_evolved);
        let (ward, barrier) = (&self.ward[state], &self.barrier[state]);
        let badges = badge_points();
        let mut xs = Vec::with_capacity(badges.len() + ward.grid.len() + barrier.grid.len());
        let mut ys = Vec::with_capacity(xs.capacity());
        for &[x, y] in badges.iter().chain(&ward.grid).chain(&barrier.grid) {
            xs.push(x0 + x * width - 0.5);
            ys.push(y0 + y * width - 0.5);
        }
        let Some(rgb) = pull(frame, xs, ys) else {
            return CoverRead::default();
        };

        let colour = |k: usize, channel: usize| f32::from(rgb[k * 3 + channel]);
        let attack = upper_quartile(std::array::from_fn(|k| colour(k, 2) - colour(k, 0)));
        let health = upper_quartile(std::array::from_fn(|k| colour(k + 6, 0) - colour(k + 6, 2)));
        // 超進化の枠は攻撃力のバッジの位置が違うので、体力のバッジだけを見る。
        let clear = health >= self.badges[1] && (super_evolved || attack >= self.badges[0]);

        let mut start = badges.len();
        let mut mark_read = |mark: &Mark, is_barrier: bool| {
            let points = mark.shape.offsets.len() * mark.curve_points;
            let strip = mark.radii() * mark.angles();
            let mut planes = |count: usize| -> [Vec<f32>; 3] {
                let from = start;
                start += count;
                std::array::from_fn(|channel| {
                    (from..from + count).map(|k| colour(k, channel)).collect()
                })
            };
            let points_rgb = planes(points);
            let strip_rgb = planes(strip);
            let points = mark.points_score(&points_rgb, is_barrier);
            let band = mark.band_score(&strip_rgb, is_barrier);
            MarkRead {
                answer: mark.answer(points, band).filter(|_| clear),
                points,
                band,
            }
        };
        CoverRead {
            ward: mark_read(ward, false),
            barrier: mark_read(barrier, true),
        }
    }
}

/// 2つのバッジの周りの点。攻撃力の6点、体力の6点の順。
fn badge_points() -> [[f32; 2]; 12] {
    std::array::from_fn(|k| {
        let (cx, cy) = if k < 6 { ATTACK_BADGE } else { HEALTH_BADGE };
        let (dx, dy) = BADGE_AROUND[k % 6];
        [cx + dx, cy + dy]
    })
}

/// 画面の座標の点の色を、RGBの並びで返す。点を含む範囲だけをRGBに写してから、1回の `remap` で引く。
/// 範囲は画像の端で切るので、端の複製は画面全体に対するものと同じ。
fn pull(frame: &RgbaImage, mut xs: Vec<f32>, mut ys: Vec<f32>) -> Option<Vec<u8>> {
    let span = |values: &[f32], size: u32| {
        let low = values.iter().copied().fold(f32::INFINITY, f32::min);
        let high = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let last = size.checked_sub(1)? as usize;
        let from = (low.floor().max(0.0) as usize).min(last);
        let to = (high.floor().max(0.0) as usize).saturating_add(2);
        Some((from, to.clamp(from + 1, last + 1)))
    };
    let (left, right) = span(&xs, frame.width())?;
    let (top, bottom) = span(&ys, frame.height())?;
    let (width, height) = (right - left, bottom - top);
    let stride = frame.width() as usize * 4;
    let mut crop = vec![0u8; width * height * 3];
    for (row, out) in crop.chunks_exact_mut(width * 3).enumerate() {
        let start = (top + row) * stride + left * 4;
        let source = &frame.as_raw()[start..start + width * 4];
        for (to, from) in out
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(source.as_chunks::<4>().0)
        {
            to.copy_from_slice(&from[..3]);
        }
    }
    // 整数だけ引くので、`f32` の値の端数は変わらない。
    for x in &mut xs {
        *x -= left as f32;
    }
    for y in &mut ys {
        *y -= top as f32;
    }
    let count = xs.len();
    let out = remap(
        Image8::rgb(&crop, width, height)?,
        ImageF32::new(&xs, count, 1)?,
        ImageF32::new(&ys, count, 1)?,
    )?;
    Some(out.data().to_vec())
}

/// 重みのファイルの残り。数はリトルエンディアン。
struct Cursor<'a>(&'a [u8]);

impl Cursor<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let (head, rest) = self
            .0
            .split_first_chunk::<N>()
            .ok_or_else(|| "the covers file is truncated".to_owned())?;
        self.0 = rest;
        Ok(*head)
    }

    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take()?))
    }

    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take()?))
    }

    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.take()?))
    }

    fn f64(&mut self) -> Result<f64, String> {
        Ok(f64::from_le_bytes(self.take()?))
    }

    /// 要素の数。`limit` を超えるものは壊れている。
    fn count(&mut self, limit: usize) -> Result<usize, String> {
        let count = self.u32()? as usize;
        if count > limit {
            return Err("the covers file has an impossible count".to_owned());
        }
        Ok(count)
    }

    fn many<T>(
        &mut self,
        count: usize,
        mut one: impl FnMut(&mut Self) -> Result<T, String>,
    ) -> Result<Vec<T>, String> {
        (0..count).map(|_| one(self)).collect()
    }

    fn curve(&mut self) -> Result<Curve, String> {
        let count = self.count(MAX_CURVE)?;
        if count == 0 {
            return Err("the covers file has an empty curve".to_owned());
        }
        Ok(Curve {
            x: self.many(count, Self::f32)?,
            y: self.many(count, Self::f32)?,
            nx: self.many(count, Self::f32)?,
            ny: self.many(count, Self::f32)?,
        })
    }
}

/// 曲線の点の数の上限。
const MAX_CURVE: usize = 360;
/// 位置合わせで動かす幅の上限（1/100）。
const MAX_LIMIT: u16 = 30;

/// 画素値を取得する点を枠の座標系で求める。`points` の点、帯の点の順。
fn grid(shape: Shape, points: &Curve, band: &Curve) -> Vec<[f32; 2]> {
    let offsets: Vec<f32> = shape.offsets.iter().map(|&v| v as f32 / 1000.0).collect();
    let radii: Vec<f32> = (shape.strip.0..=shape.strip.1)
        .map(|v| v as f32 / 100.0)
        .collect();
    let mut grid = Vec::new();
    points.at(&offsets, &mut grid);
    band.at(&radii, &mut grid);
    grid
}

impl Mark {
    /// 印のパラメーターと `points`・帯の曲線を読み込む。
    fn read(
        cursor: &mut Cursor<'_>,
        shape: Shape,
        barrier: bool,
    ) -> Result<(Self, [Curve; 2]), String> {
        let step = cursor.f32()?;
        let gate = cursor.f32()?;
        let points_low = cursor.f64()?;
        let points_high = cursor.f64()?;
        let band_low = cursor.f64()?;
        let band_high = cursor.f64()?;
        let limit = [cursor.u16()?, cursor.u16()?, cursor.u16()?];
        let coarse = cursor.u16()?;
        if limit.iter().any(|&v| v > MAX_LIMIT) || coarse > MAX_LIMIT {
            return Err("the covers file has an impossible search range".to_owned());
        }
        let points_curve = cursor.curve()?;
        let band_curve = cursor.curve()?;
        let angles = band_curve.x.len();
        let bin_count = cursor.count(MAX_CURVE)?;
        if bin_count != if barrier { 0 } else { angles } {
            return Err("the covers file has the wrong number of angle bins".to_owned());
        }
        let bins: Vec<usize> = cursor.many(bin_count, |c| c.u16().map(usize::from))?;
        let pools = bins.iter().max().map_or(0, |&b| b + 1);
        if (0..pools).any(|pool| !bins.contains(&pool)) {
            return Err("the covers file has an empty angle bin".to_owned());
        }
        let pairs = (shape.base.1 - shape.base.0 + 1 - 5) as usize / 2;
        let expected = 3 * pairs * if barrier { 3 } else { pools };
        let feature_count = cursor.count(expected)?;
        if feature_count != expected {
            return Err("the covers file has the wrong number of weights".to_owned());
        }
        let mean = cursor.many(expected, Cursor::f64)?;
        let weights = cursor.many(expected, Cursor::f64)?;

        let coarse = i32::from(coarse);
        let moves = candidates(limit.map(i32::from), coarse.max(1));
        let mut mark = Mark {
            shape,
            step,
            gate,
            points_low,
            points_high,
            normals: band_curve
                .nx
                .iter()
                .zip(&band_curve.ny)
                .map(|(&x, &y)| [x, y])
                .collect(),
            bins,
            moves,
            coarse,
            places: Vec::new(),
            mean,
            weights,
            band_low,
            band_high,
            grid: grid(shape, &points_curve, &band_curve),
            curve_points: points_curve.x.len(),
        };
        mark.places = mark.places_of(&mark.moves);
        Ok((mark, [points_curve, band_curve]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &[u8] = include_bytes!("../../../assets/recognition/covers.bin");

    /// データの欠落、末尾の余分なバイト、形式の違い、未対応の版を検出する。
    #[test]
    fn broken_and_unsupported_files_are_rejected() {
        assert!(CoverModel::from_bytes(MODEL).is_ok());
        for length in [0, 3, 4, 8, 100, MODEL.len() / 2, MODEL.len() - 1] {
            assert!(
                CoverModel::from_bytes(&MODEL[..length]).is_err(),
                "{length}"
            );
        }
        let mut longer = MODEL.to_vec();
        longer.push(0);
        assert!(CoverModel::from_bytes(&longer).is_err());
        let mut other = MODEL.to_vec();
        other[0] ^= 1;
        assert!(CoverModel::from_bytes(&other).is_err());
        let mut newer = MODEL.to_vec();
        newer[MAGIC.len()] += 1;
        assert!(CoverModel::from_bytes(&newer).is_err());
        // 超進化の【バリア】の印を持たない版1。
        let mut older = MODEL.to_vec();
        older[MAGIC.len()..MAGIC.len() + 4].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(
            CoverModel::from_bytes(&older).err().as_deref(),
            Some("unsupported covers file version 1")
        );
    }

    /// 超進化の【バリア】は中心が `(0.49, 0.795)`、横の半径が0.715、縦の半径が0.61の楕円に沿って読む。
    /// 期待値は楕円の式から手で計算した点と法線（真円の法線とは違う）。
    #[test]
    fn super_barriers_are_read_on_the_ellipse() {
        let model = CoverModel::from_bytes(MODEL).expect("the tracked model");
        let mark = &model.barrier[1];
        let n = mark.curve_points;
        // `points` の点は `offsets` の順に並ぶ。法線方向の距離が0の行は5番目、+0.010の行は6番目。帯では距離が0の行は37番目。
        let row = |k: usize| &mark.grid[k * n..(k + 1) * n];
        let band = &mark.grid[mark.shape.offsets.len() * n + 36 * mark.angles()..][..mark.angles()];
        let has = |points: &[[f32; 2]], x: f32, y: f32| {
            points
                .iter()
                .any(|p| (p[0] - x).abs() < 1e-5 && (p[1] - y).abs() < 1e-5)
        };
        assert!(has(row(4), 1.205, 0.795));
        assert!(has(row(4), -0.225, 0.795));
        // 315度の点と、そこから外向きの法線に沿って0.010進んだ点。
        assert!(has(row(4), 0.995_581, 0.363_665));
        assert!(has(row(5), 1.002_072, 0.356_057));
        // 帯の312度の点と法線。
        assert!(has(band, 0.968_428, 0.341_682));
        assert!(has(&mark.normals, 0.609_186, -0.793_028));
    }

    /// 画面の端にかかる枠や外の枠でも落ちない。大きさの無い枠は「分からない」。
    #[test]
    fn boxes_at_and_beyond_the_edges_are_safe() {
        let model = CoverModel::from_bytes(MODEL).expect("the tracked model");
        let frame = RgbaImage::new(320, 240);
        let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect { x0, y0, x1, y1 };
        let reads = |rect: &Rect| {
            [Side::Me, Side::Enemy].map(|side| {
                [false, true].map(|super_evolved| model.read(&frame, rect, side, super_evolved))
            })
        };
        for edge in [
            rect(0.0, 0.0, 110.0, 160.0),
            rect(-60.0, -80.0, 50.0, 80.0),
            rect(260.0, 160.0, 370.0, 320.0),
            rect(2000.0, 2000.0, 2110.0, 2160.0),
            rect(-500.0, -500.0, -390.0, -340.0),
        ] {
            reads(&edge);
        }
        for empty in [
            rect(10.0, 10.0, 10.0, 10.0),
            rect(50.0, 10.0, 10.0, 90.0),
            rect(f32::NAN, 10.0, 90.0, 90.0),
        ] {
            assert_eq!(reads(&empty), [[CoverRead::default(); 2]; 2], "{empty:?}");
        }
        let no_frame = RgbaImage::new(0, 0);
        assert_eq!(
            model.read(&no_frame, &rect(0.0, 0.0, 110.0, 160.0), Side::Me, false),
            CoverRead::default()
        );
    }
}
