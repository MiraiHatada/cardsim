//! 盤面のカードのフレーム・縁の光・球・能力バッジを認識する。
//!
//! 縁の光は攻撃可能な対象や選択状態を示す。
//! 効果の球、守護の盾、レアリティのフレームとは区別する。
//! 色だけで決めず、フレームとの位置関係と手番を使って判定する。
//!
//! [`refine_rect`] は攻撃力と体力のバッジから推定した矩形を輪郭の色差で補正する。
//! フレームとイラストの境界にも色差があるため、補正だけではフレームの外縁は確定しない。
//! `scan_line_edge` が外側からフレームを探し、その隣の帯を測定する。
//! 隣のカードの絵を背景と取り違えないよう、背景の推定より先にフレームを探す。
//!
//! 能力バッジは [`read_ability_badge`] で認識する。
//! 表示が順に切り替わるため、検出できないことから能力がないとは判断しない。
//! 認識結果は [`crate::reading`] が `cardsim-nerve` の「見えたもの」の欄に写す。

use cardsim_core::Rarity;
use image::RgbaImage;

use crate::board::{Rect, SLOT_ASPECT, Side};
use cardsim_nerve::Side as Turn;

/// 色相順の色の分類。攻撃可能を示す青緑と【バリア】の青は色だけでは区別しにくいため、側と手番も [`read_edge`] で判定する。
pub const RED: &str = "red";
pub const ORANGE: &str = "orange";
pub const YELLOW: &str = "yellow";
pub const LIME: &str = "lime";
pub const GREEN: &str = "green";
pub const CYAN: &str = "cyan";
pub const BLUE: &str = "blue";
pub const VIOLET: &str = "violet";
pub const MAGENTA: &str = "magenta";

/// 色相に対応する色の分類。
pub fn colour_of_hue(hue: f32) -> &'static str {
    let h = hue.rem_euclid(360.0);
    match h {
        h if h < 15.0 => RED,
        h if h < 45.0 => ORANGE,
        h if h < 70.0 => YELLOW,
        h if h < 95.0 => LIME,
        h if h < 185.0 => GREEN,
        h if h < 205.0 => CYAN,
        h if h < 255.0 => BLUE,
        h if h < 300.0 => VIOLET,
        h if h < 345.0 => MAGENTA,
        _ => RED,
    }
}

/// 縁の光が示す操作の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// 手番側の緑・青緑。リーダーを攻撃できる。
    Leader,
    /// 手番側の黄。フォロワーだけを攻撃できる。
    Follower,
    /// 手番側の橙。操作を選択中のカード。
    Selecting,
    /// 相手側の橙。手番側が選べる対象の候補。
    Target,
}

impl Edge {
    pub fn name(self) -> &'static str {
        match self {
            Edge::Leader => "leader",
            Edge::Follower => "follower",
            Edge::Selecting => "selecting",
            Edge::Target => "target",
        }
    }

    pub fn parse(s: &str) -> Option<Edge> {
        match s {
            "leader" => Some(Edge::Leader),
            "follower" => Some(Edge::Follower),
            "selecting" => Some(Edge::Selecting),
            "target" => Some(Edge::Target),
            _ => None,
        }
    }
}

// カードの矩形

/// カードの輪郭を探す範囲。矩形の幅に対する割合で両側へ広げる。
pub const REFINE_WINDOW: f32 = 0.035;
/// 2回目の探索範囲の縮小率。1回目で数px以内に絞る。
pub const REFINE_WINDOW_2: f32 = 0.021;
/// カードの輪郭として採用する色差の下限。RGB各成分の差の最大値（0〜255）。
pub const REFINE_STEP_MIN: f32 = 50.0;
/// 攻撃力と体力のバッジから推定した矩形に対して許容する移動量。幅に対する割合を超える補正は採用しない。
pub const REFINE_MAX_SHIFT: f32 = 0.12;

/// 行の範囲 `[lo, hi)` で隣接画素の色差が最大となるx座標。閾値以上の色差がなければ `None`。
pub fn strongest_step_x(frame: &RgbaImage, y: f32, lo: f32, hi: f32) -> Option<f32> {
    let h = frame.height() as i32;
    let yi = (y as i32).clamp(0, h - 1) as u32;
    let w = frame.width() as i32;
    let a = (lo as i32).clamp(1, w - 1);
    let b = (hi as i32).clamp(1, w - 1);
    if b - a < 2 {
        return None;
    }
    let raw = frame.as_raw();
    let stride = frame.width() as usize;
    let mut best: Option<(f32, f32)> = None;
    for x in (a as u32)..(b as u32) {
        let i = ((yi as usize) * stride + x as usize) * 4;
        let d = channel_step(raw, i, i - 4);
        if d < REFINE_STEP_MIN {
            continue;
        }
        if best.is_none_or(|(_, bd)| d > bd) {
            best = Some((x as f32, d));
        }
    }
    best.map(|(x, _)| x)
}

/// RGB成分の差の最大値。`i` と `j` はRGBAデータ内のバイトオフセット。
fn channel_step(raw: &[u8], i: usize, j: usize) -> f32 {
    (0..3)
        .map(|k| (f32::from(raw[i + k]) - f32::from(raw[j + k])).abs())
        .fold(0.0f32, f32::max)
}

/// 列の範囲 `[lo, hi)` で隣接画素の色差が最大となるy座標。閾値以上の色差がなければ `None`。
pub fn strongest_step_y(frame: &RgbaImage, x: f32, lo: f32, hi: f32) -> Option<f32> {
    let w = frame.width() as i32;
    let xi = (x as i32).clamp(0, w - 1) as u32;
    let h = frame.height() as i32;
    let a = (lo as i32).clamp(1, h - 1);
    let b = (hi as i32).clamp(1, h - 1);
    if b - a < 2 {
        return None;
    }
    let raw = frame.as_raw();
    let stride = frame.width() as usize;
    let mut best: Option<(f32, f32)> = None;
    for y in (a as u32)..(b as u32) {
        let i = ((y as usize) * stride + xi as usize) * 4;
        let d = channel_step(raw, i, i - stride * 4);
        if d < REFINE_STEP_MIN {
            continue;
        }
        if best.is_none_or(|(_, bd)| d > bd) {
            best = Some((y as f32, d));
        }
    }
    best.map(|(y, _)| y)
}

fn median(values: &mut [f32]) -> Option<f32> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    Some(values[values.len() / 2])
}

/// 攻撃力と体力のバッジから推定した矩形をカードの輪郭へ補正する。
///
/// 左右の辺を11行、アーチ上部を7列で走査し、色差が最大の位置の中央値を採る。
/// 広い範囲と狭い範囲で2回探索する。
/// 下端は攻撃力と体力のバッジと能力バッジで隠れるため測らず、幅と [`SLOT_ASPECT`] から高さを求める。
pub fn refine_rect(frame: &RgbaImage, rect: &Rect) -> Rect {
    let pass = |r: &Rect, window: f32| -> Option<Rect> {
        let w = r.width();
        let h = r.height();
        let wx = (window * w).max(2.0);
        let wy = (window * h).max(2.0);
        let mut left = Vec::new();
        let mut right = Vec::new();
        let mut top = Vec::new();
        for k in 0..11 {
            let v = 0.30 + 0.03 * k as f32;
            let y = r.y0 + v * h;
            if let Some(x) = strongest_step_x(frame, y, r.x0 - wx, r.x0 + wx) {
                left.push(x);
            }
            if let Some(x) = strongest_step_x(frame, y, r.x1 - wx, r.x1 + wx) {
                right.push(x);
            }
        }
        for k in 0..7 {
            let u = 0.40 + 0.0333 * k as f32;
            let x = r.x0 + u * w;
            if let Some(y) = strongest_step_y(frame, x, r.y0 - wy, r.y0 + wy) {
                top.push(y);
            }
        }
        // 走査した行の過半数が一致しない辺は補正しない。
        let x0 = if left.len() >= 7 {
            median(&mut left)?
        } else {
            r.x0
        };
        let x1 = if right.len() >= 7 {
            median(&mut right)?
        } else {
            r.x1
        };
        let y0 = if top.len() >= 5 {
            median(&mut top)?
        } else {
            r.y0
        };
        let nw = x1 - x0;
        // 隣のカードや遠くの光を拾ったと考えられる矩形は採用せず、入力を使う。
        if nw < 0.75 * w || nw > 1.35 * w || (y0 - r.y0).abs() > 0.10 * h {
            return None;
        }
        Some(Rect {
            x0,
            y0,
            x1: x0 + nw,
            y1: y0 + nw / SLOT_ASPECT,
        })
    };
    let mut out = *rect;
    if let Some(r) = pass(rect, REFINE_WINDOW) {
        out = r;
        if let Some(r2) = pass(&r, REFINE_WINDOW_2) {
            out = r2;
        }
    }
    let shift = (out.x0 - rect.x0).hypot(out.y0 - rect.y0);
    if shift > REFINE_MAX_SHIFT * rect.width() {
        return *rect;
    }
    out
}

// 色の帯

/// フレームや光の帯の測定値。鮮やかな画素の割合と色相の中央値。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BandColour {
    /// 明度と彩度の条件を満たす画素の割合（0〜1）。
    pub lit: f32,
    /// 条件を満たす画素の色相の中央値。該当画素が無ければ0。単位は度。
    pub hue: f32,
}

impl BandColour {
    /// 背景や絵ではなく光と判定できるか。
    pub fn is_lit(&self) -> bool {
        self.lit >= LIT_MIN
    }
}

/// 光と判定する鮮やかな画素の割合の下限。
/// 測定では光が帯の35〜75%、背景や絵が20%未満だった。
/// 鮮やかな背景は例外になるため、帯同士の一致も確認する。
pub const LIT_MIN: f32 = 0.20;
/// 光の画素に必要な彩度と明度の下限（0〜1）。
pub const SAT_MIN: f32 = 0.45;
pub const VAL_MIN: f32 = 0.35;
/// 2つの帯が同じ色と判定する色相差の上限。単位は度。
pub const HUE_AGREE: f32 = 35.0;
/// 光の帯と外側の背景に必要な色相差の下限。
/// 色付きの背景はカードの近くでも遠くでも同じ色になるため、コントラストで区別する。
pub const CONTRAST_HUE: f32 = 40.0;

/// 矩形に対する `(u0, u1, v0, v1)` で指定する測定帯。カードの隣、外側の背景、カード上部を測る。
pub const NEAR_LEFT: (f32, f32, f32, f32) = (0.045, 0.105, 0.24, 0.56);
pub const FAR_LEFT: (f32, f32, f32, f32) = (0.005, 0.045, 0.24, 0.56);
pub const NEAR_RIGHT: (f32, f32, f32, f32) = (0.895, 0.955, 0.24, 0.56);
pub const FAR_RIGHT: (f32, f32, f32, f32) = (0.955, 0.995, 0.24, 0.56);
pub const HALO_TOP: (f32, f32, f32, f32) = (0.25, 0.75, 0.005, 0.085);

/// 補正後の矩形から背景を測る位置。
/// 幅・高さに対する割合。
/// フレームと光は幅の0.18以内に収まるため、それより外側を使う。
pub const ARENA_LEFT: (f32, f32, f32, f32) = (-0.34, -0.22, 0.28, 0.60);
pub const ARENA_RIGHT: (f32, f32, f32, f32) = (1.22, 1.34, 0.28, 0.60);
pub const ARENA_TOP: (f32, f32, f32, f32) = (0.36, 0.64, -0.30, -0.20);
/// 各辺でシルエットを探す範囲。背景側から矩形の内側へ走査する。
pub const SILHOUETTE_LEFT: (f32, f32) = (-0.22, 0.055);
pub const SILHOUETTE_RIGHT: (f32, f32) = (0.945, 1.22);
pub const SILHOUETTE_TOP: (f32, f32) = (-0.22, 0.055);
/// 背景とみなすOKLab距離の上限。
pub const ARENA_TOL: f32 = 0.085;
/// シルエットとフレームの間で光を読む帯の最大幅。矩形の幅に対する割合。
pub const LIGHT_MAX: f32 = 0.14;
/// シルエットの内側でフレームを探す深さ。矩形の幅に対する割合。
pub const FRAME_SEARCH: f32 = 0.065;

/// カードの片側の測定値。カードの隣と、その外側の背景の色。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SideLight {
    pub near: BandColour,
    pub far: BandColour,
}

/// フレームの基準色の色相。
/// フレーム自身の色を光から除くために使う。
/// 銀のフレームはほぼ灰色で光と混同しないため `None`。
pub fn frame_hue(r: Rarity) -> Option<f32> {
    let c = FRAME_COLOURS.iter().find(|(k, _)| *k == r)?.1;
    let (rr, gg, bb) = (
        f32::from(c[0]) / 255.0,
        f32::from(c[1]) / 255.0,
        f32::from(c[2]) / 255.0,
    );
    let mx = rr.max(gg).max(bb);
    let mn = rr.min(gg).min(bb);
    let d = mx - mn;
    if d <= 1e-6 || (mx > 1e-6 && d / mx < 0.12) {
        return None;
    }
    Some(if mx == rr {
        (60.0 * (gg - bb) / d).rem_euclid(360.0)
    } else if mx == gg {
        60.0 * (bb - rr) / d + 120.0
    } else {
        60.0 * (rr - gg) / d + 240.0
    })
}

/// 球と判定するために3つの帯すべてに必要な光の割合。細い縁の光を除く。
pub const BALL_LIT_MIN: f32 = 0.45;

/// フレーム自身とみなす色相差の上限。単位は度。
pub const FRAME_HUE_AGREE: f32 = 30.0;
/// 2つの色相の差（0〜180度）。
pub fn hue_diff(a: f32, b: f32) -> f32 {
    let d = (a - b).abs() % 360.0;
    d.min(360.0 - d)
}

impl SideLight {
    /// カードの隣が明るく、外側の背景と色が異なる場合の光。
    /// 色付きの背景に置かれたカードはコントラストの条件で除く。
    pub fn light(&self) -> Option<&'static str> {
        if !self.near.is_lit() {
            return None;
        }
        if self.far.is_lit() && hue_diff(self.near.hue, self.far.hue) <= CONTRAST_HUE {
            return None;
        }
        Some(colour_of_hue(self.near.hue))
    }
}

/// カードの左右と上部の光の測定値。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Halo {
    pub left: SideLight,
    pub right: SideLight,
    pub top: BandColour,
}

impl Halo {
    /// 左右で一致した光の色。一致しなければ `None`。
    fn sides_agree(&self) -> Option<(&'static str, f32)> {
        let l = self.left.near;
        let r = self.right.near;
        if !l.is_lit() || !r.is_lit() || hue_diff(l.hue, r.hue) > HUE_AGREE {
            return None;
        }
        Some((colour_of_hue(l.hue), l.hue))
    }

    /// カード上部にも光が広がっているか。球は上部にも現れ、縁の光は輪郭に沿う。
    fn shows_above(&self, hue: f32) -> bool {
        self.top.is_lit() && hue_diff(self.top.hue, hue) <= HUE_AGREE
    }

    /// 縁の光の色の分類と色相。左右の光が一致し、外側の背景やカード上部へ続かない場合に返す。
    pub fn edge_light(&self) -> Option<(&'static str, f32)> {
        let (colour, hue) = self.sides_agree()?;
        if self.shows_above(hue) {
            return None;
        }
        for side in [&self.left, &self.right] {
            if side.far.is_lit() && hue_diff(side.near.hue, side.far.hue) <= CONTRAST_HUE {
                return None;
            }
        }
        Some((colour, hue))
    }

    /// 左右とカード上部で色が一致した球の色。
    /// 球の光は幅があり帯を満たすため、3つの帯すべてが [`BALL_LIT_MIN`] を超える必要がある。
    /// 細い縁の光の誤認を防ぐ。
    pub fn ball(&self) -> Option<(&'static str, f32)> {
        let (colour, hue) = self.sides_agree()?;
        self.shows_above(hue).then_some((colour, hue)).filter(|_| {
            [self.left.near, self.right.near, self.top]
                .iter()
                .all(|b| b.lit >= BALL_LIT_MIN)
        })
    }

    /// 測定から得た光の色の分類。光が無いか判定できなければ `None`。
    pub fn colour(&self) -> Option<(&'static str, f32)> {
        self.ball().or_else(|| self.edge_light())
    }

    /// いずれかの帯に光があるか。生の測定値の報告用。
    pub fn any_lit(&self) -> bool {
        self.left.near.is_lit()
            || self.right.near.is_lit()
            || self.top.is_lit()
            || self.left.far.is_lit()
            || self.right.far.is_lit()
    }
}

/// 帯に含まれる鮮やかな画素の割合と、その色相の中央値を読む。
pub fn band_colour(frame: &RgbaImage, rect: &Rect, band: (f32, f32, f32, f32)) -> BandColour {
    let (u0, u1, v0, v1) = band;
    let (w, h) = (frame.width() as f32, frame.height() as f32);
    let x0 = ((rect.x0 + u0 * rect.width()) as i32).clamp(0, w as i32) as u32;
    let x1 = ((rect.x0 + u1 * rect.width()) as i32).clamp(0, w as i32) as u32;
    let y0 = ((rect.y0 + v0 * rect.height()) as i32).clamp(0, h as i32) as u32;
    let y1 = ((rect.y0 + v1 * rect.height()) as i32).clamp(0, h as i32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return BandColour::default();
    }
    let raw = frame.as_raw();
    let stride = frame.width() as usize;
    let mut hues: Vec<f32> = Vec::new();
    let mut total = 0u32;
    // 帯には数十pxの幅があるため、画素を1つおきに読む。
    for y in (y0..y1).step_by(2) {
        for x in (x0..x1).step_by(2) {
            let i = ((y as usize) * stride + x as usize) * 4;
            let (r, g, b) = (
                f32::from(raw[i]) / 255.0,
                f32::from(raw[i + 1]) / 255.0,
                f32::from(raw[i + 2]) / 255.0,
            );
            total += 1;
            let mx = r.max(g).max(b);
            let mn = r.min(g).min(b);
            let d = mx - mn;
            let sat = if mx > 1e-6 { d / mx } else { 0.0 };
            if sat < SAT_MIN || mx < VAL_MIN {
                continue;
            }
            let hue = if d <= 1e-6 {
                0.0
            } else if mx == r {
                (60.0 * (g - b) / d).rem_euclid(360.0)
            } else if mx == g {
                60.0 * (b - r) / d + 120.0
            } else {
                60.0 * (r - g) / d + 240.0
            };
            hues.push(hue);
        }
    }
    if total == 0 || hues.is_empty() {
        return BandColour::default();
    }
    let lit = hues.len() as f32 / total as f32;
    hues.sort_by(f32::total_cmp);
    BandColour {
        lit,
        hue: hues[hues.len() / 2],
    }
}

/// カードの周囲の光を読む。
///
/// 各辺を背景側から走査し、シルエットとフレームの間の帯を測る。
/// フレームが見つからなければ光も出力しない。
/// ブロンズやゴールドのフレーム自身を光と誤認しうるため。
pub fn read_halo(frame: &RgbaImage, rect: &Rect) -> Halo {
    let left = scan_side(frame, rect, Side::Me);
    let right = scan_side(frame, rect, Side::Enemy);
    let top = scan_top(frame, rect);
    Halo {
        left: SideLight {
            near: left.light,
            far: left.arena,
        },
        right: SideLight {
            near: right.light,
            far: right.arena,
        },
        top: top.light,
    }
}

/// 左右とアーチ上部の走査結果。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlotScan {
    pub left: SideScan,
    pub right: SideScan,
    pub top: SideScan,
}

impl SlotScan {
    /// 3方向の走査で多数を占めたレアリティ。同数なら基準色に近い方を採用する。
    pub fn rarity(&self) -> Option<Rarity> {
        let frames: Vec<(Rarity, f32)> = [self.left, self.right, self.top]
            .iter()
            .filter_map(|s| s.frame)
            .collect();
        // 1方向の装飾や光だけで決めないよう、3方向のうち2方向の一致を必要とする。
        let mut counts: Vec<(Rarity, usize, f32)> = Vec::new();
        for r in [Rarity::Bronze, Rarity::Silver, Rarity::Gold, Rarity::Legend] {
            let hits: Vec<f32> = frames
                .iter()
                .filter(|(f, _)| *f == r)
                .map(|(_, d)| *d)
                .collect();
            if !hits.is_empty() {
                counts.push((
                    r,
                    hits.len(),
                    hits.iter().copied().fold(f32::INFINITY, f32::min),
                ));
            }
        }
        let best = counts
            .iter()
            .max_by(|a, b| a.1.cmp(&b.1).then(b.2.total_cmp(&a.2)))?;
        (best.1 >= 2).then_some(best.0)
    }

    pub fn halo(&self) -> Halo {
        Halo {
            left: SideLight {
                near: self.left.light,
                far: self.left.arena,
            },
            right: SideLight {
                near: self.right.light,
                far: self.right.arena,
            },
            top: self.top.light,
        }
    }
}

/// 左右とアーチ上部を走査する。
pub fn scan_slot(frame: &RgbaImage, rect: &Rect) -> SlotScan {
    SlotScan {
        left: scan_side(frame, rect, Side::Me),
        right: scan_side(frame, rect, Side::Enemy),
        top: scan_top(frame, rect),
    }
}

/// カードの片側の走査結果。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SideScan {
    /// 光の帯。フレームや帯が見つからなければ空。
    pub light: BandColour,
    /// コントラスト判定に使う背景の帯（`SideLight::light`）。
    pub arena: BandColour,
    /// 最も近いフレームの基準色と、その基準値。
    pub frame: Option<(Rarity, f32)>,
}

/// sRGB画素（0〜255）をOKLabへ変換する。
fn pixel_lab(frame: &RgbaImage, x: i32, y: i32) -> [f32; 3] {
    let (w, h) = (frame.width() as i32, frame.height() as i32);
    let x = x.clamp(0, w - 1) as u32;
    let y = y.clamp(0, h - 1) as u32;
    let p = frame.get_pixel(x, y);
    let (l, a, b) = srgb_to_oklab(
        f32::from(p[0]) / 255.0,
        f32::from(p[1]) / 255.0,
        f32::from(p[2]) / 255.0,
    );
    [l, a, b]
}

/// 2つの色のOKLab距離。
fn lab_distance(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// レアリティに対応するフレームの基準色（OKLab）。
fn frame_refs() -> Vec<(Rarity, [f32; 3])> {
    FRAME_COLOURS
        .iter()
        .map(|(r, c)| {
            let (l, a, b) = srgb_to_oklab(
                f32::from(c[0]) / 255.0,
                f32::from(c[1]) / 255.0,
                f32::from(c[2]) / 255.0,
            );
            (*r, [l, a, b])
        })
        .collect()
}

/// 画素に最も近いフレームの基準色と、その距離。
fn nearest_frame(lab: &[f32; 3], refs: &[(Rarity, [f32; 3])]) -> (Rarity, f32) {
    let mut best = (refs[0].0, f32::INFINITY);
    for (r, c) in refs {
        let d = lab_distance(lab, c);
        if d < best.1 {
            best = (*r, d);
        }
    }
    best
}

/// フレームの探索を始める位置。
/// 辺の長さに対する矩形外側の割合。
/// 攻撃力と体力のバッジから求めた矩形は輪郭とずれるため、外側から内側へ探す。
pub const FRAME_SEARCH_OUT: f32 = 0.10;
/// 矩形の内側でフレームの外縁を探す深さ。直線部分に使う。
pub const FRAME_SEARCH_IN: f32 = 0.065;
/// アーチの肩で探す深さ。肩は頂点より低く、カードの高さの0.15〜0.25に上端がある。
pub const SHOULDER_SEARCH_IN: f32 = 0.34;
/// フレームの外縁から光を探す距離。辺の長さに対する割合。
pub const LIGHT_OUT: f32 = 0.14;
/// コントラスト判定で背景として使う、光の外側の帯。
pub const FAR_OUT: f32 = 0.05;

/// 矩形を横断する走査線の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EdgeDir {
    Left,
    Right,
    Top,
}

/// フレームを先に探す走査線の測定値。
#[derive(Clone, Copy, Debug, Default)]
struct EdgeLine {
    /// フレームの色、基準色との距離、矩形から外縁までの距離（px）。内側を正とする。
    frame: Option<(Rarity, f32, i32)>,
    /// フレームの外縁の隣の帯。
    light: Option<BandColour>,
    /// 光より外側にある背景の帯。
    far: Option<BandColour>,
}

/// 外側から内側へ走査し、フレームを特定してから隣の光を測る。
///
/// 隣のカードの絵を背景と誤認しうるため、背景色との比較より先に [`FRAME_COLOURS`] に近い色を探す。
/// さらに外側の帯も測り、背景色が続いている場合はコントラストの判定で除く。
fn scan_line_edge(
    frame: &RgbaImage,
    rect: &Rect,
    dir: EdgeDir,
    along: f32,
    reach_in: f32,
    refs: &[(Rarity, [f32; 3])],
) -> EdgeLine {
    let (w, h) = (rect.width(), rect.height());
    let span = match dir {
        EdgeDir::Left | EdgeDir::Right => w,
        EdgeDir::Top => h,
    };
    let out = FRAME_SEARCH_OUT * span;
    let reach = (FRAME_SEARCH_OUT + reach_in) * span;
    // `t` は矩形の外側の `out` pxから、走査線に沿ってカードの内側へ進む。
    let (start, step) = match dir {
        EdgeDir::Left => ((rect.x0 - out, rect.y0 + along * h), (1.0f32, 0.0f32)),
        EdgeDir::Right => ((rect.x1 + out, rect.y0 + along * h), (-1.0f32, 0.0f32)),
        EdgeDir::Top => ((rect.x0 + along * w, rect.y0 - out), (0.0f32, 1.0f32)),
    };
    let at = |px: f32| {
        (
            (start.0 + step.0 * px).round() as i32,
            (start.1 + step.1 * px).round() as i32,
        )
    };
    let mut found: Option<(Rarity, f32, i32)> = None;
    let mut px = 0.0f32;
    while px <= reach {
        let (x, y) = at(px);
        let (rarity, d) = nearest_frame(&pixel_lab(frame, x, y), refs);
        if d <= FRAME_D_MAX {
            found = Some((rarity, d, (px - out).round() as i32));
            break;
        }
        px += 1.0;
    }
    let Some((rarity, distance, edge)) = found else {
        return EdgeLine::default();
    };
    // 帯の位置は走査線の始点からのpx数。フレームの外縁は `edge + out` にある。
    let edge_px = (edge as f32 + out).max(1.0);
    let light_lo = (edge_px - LIGHT_OUT * span).max(1.0);
    let far_lo = (light_lo - FAR_OUT * span).max(1.0);
    let band = |t0: f32, t1: f32| -> BandColour {
        if t1 <= t0 {
            return BandColour::default();
        }
        let mut hues: Vec<f32> = Vec::new();
        let mut total = 0u32;
        let mut t = t0;
        while t < t1 {
            let (x, y) = at(t);
            let (hue, sat, val) = pixel_hsv(frame, x, y);
            total += 1;
            if sat >= SAT_MIN && val >= VAL_MIN {
                hues.push(hue);
            }
            t += 1.0;
        }
        if total == 0 || hues.is_empty() {
            return BandColour::default();
        }
        hues.sort_by(f32::total_cmp);
        BandColour {
            lit: hues.len() as f32 / total as f32,
            hue: hues[hues.len() / 2],
        }
    };
    EdgeLine {
        frame: Some((rarity, distance, edge)),
        light: Some(band(light_lo, edge_px)),
        far: Some(band(far_lo, light_lo)),
    }
}

/// `count` 本の走査線からフレームの色、隣の光、外側の背景を求める。
fn scan_lines(
    frame: &RgbaImage,
    rect: &Rect,
    dir: EdgeDir,
    u0: f32,
    step: f32,
    count: usize,
    reach_in: f32,
) -> SideScan {
    let refs = frame_refs();
    let mut frames: Vec<(Rarity, f32)> = Vec::new();
    let mut lights: Vec<BandColour> = Vec::new();
    let mut fars: Vec<BandColour> = Vec::new();
    for k in 0..count {
        let along = u0 + step * k as f32;
        let line = scan_line_edge(frame, rect, dir, along, reach_in, &refs);
        if let Some((rarity, d, _)) = line.frame {
            frames.push((rarity, d));
        }
        if let Some(light) = line.light
            && light.is_lit()
        {
            lights.push(light);
        }
        if let Some(far) = line.far
            && far.is_lit()
        {
            fars.push(far);
        }
    }
    let frame = vote_frame(&frames);
    SideScan {
        light: reject_frame_hue(median_band(&lights), frame),
        arena: median_band(&fars),
        frame,
    }
}

/// 走査線の投票からフレームのレアリティを求める。
///
/// フレームは辺から一定の位置にあるため、複数の走査線が同じ色を示す。
/// 絵の色を拾った1本だけで決めず、半数以上の一致を必要とする。
fn vote_frame(frames: &[(Rarity, f32)]) -> Option<(Rarity, f32)> {
    let need = frames.len().div_ceil(2);
    if frames.len() < 3 {
        return None;
    }
    let mut counts: Vec<(Rarity, usize, f32)> = Vec::new();
    for r in [Rarity::Bronze, Rarity::Silver, Rarity::Gold, Rarity::Legend] {
        let hits: Vec<f32> = frames.iter().filter(|f| f.0 == r).map(|f| f.1).collect();
        if !hits.is_empty() {
            let d = hits.iter().copied().fold(f32::INFINITY, f32::min);
            counts.push((r, hits.len(), d));
        }
    }
    let best = counts
        .iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.2.total_cmp(&a.2)))?;
    (best.1 >= need).then_some((best.0, best.2))
}

/// カードの左右の直線部分を走査する。
///
/// 9本の走査線でフレームと外側の帯を読む。背景の模様は走査線ごとに位置が変わるため、一致する線からカードの辺を判定する。
fn scan_side(frame: &RgbaImage, rect: &Rect, side: Side) -> SideScan {
    let dir = match side {
        Side::Me => EdgeDir::Left,
        Side::Enemy => EdgeDir::Right,
    };
    scan_lines(frame, rect, dir, 0.30, 0.035, 9, FRAME_SEARCH_IN)
}

/// カード中央のアーチの頂点を走査する。
fn scan_top(frame: &RgbaImage, rect: &Rect) -> SideScan {
    scan_lines(frame, rect, EdgeDir::Top, 0.40, 0.0333, 7, FRAME_SEARCH_IN)
}

/// アーチの肩を走査する。肩の上端は頂点より低いため、フレームの探索範囲を深くする。
fn scan_shoulder(frame: &RgbaImage, rect: &Rect, side: Side) -> SideScan {
    match side {
        Side::Me => scan_lines(
            frame,
            rect,
            EdgeDir::Top,
            0.135,
            0.0300,
            4,
            SHOULDER_SEARCH_IN,
        ),
        Side::Enemy => scan_lines(
            frame,
            rect,
            EdgeDir::Top,
            0.765,
            0.0300,
            4,
            SHOULDER_SEARCH_IN,
        ),
    }
}

/// フレーム自身の色に近い光を除く。
/// ブロンズやゴールドのぼやけた外縁を光と誤認しうるため、特定したフレームの色相と比較する。
fn reject_frame_hue(light: BandColour, frame: Option<(Rarity, f32)>) -> BandColour {
    let Some((rarity, _)) = frame else {
        return light;
    };
    let Some(fh) = frame_hue(rarity) else {
        return light;
    };
    if light.is_lit() && hue_diff(light.hue, fh) <= FRAME_HUE_AGREE {
        return BandColour::default();
    }
    light
}

/// 複数の走査線の帯から求める光の割合と色相の中央値。
fn median_band(bands: &[BandColour]) -> BandColour {
    if bands.is_empty() {
        return BandColour::default();
    }
    let mut lits: Vec<f32> = bands.iter().map(|b| b.lit).collect();
    lits.sort_by(f32::total_cmp);
    let mut hues: Vec<f32> = bands.iter().filter(|b| b.is_lit()).map(|b| b.hue).collect();
    hues.sort_by(f32::total_cmp);
    BandColour {
        lit: lits[lits.len() / 2],
        hue: if hues.is_empty() {
            0.0
        } else {
            hues[hues.len() / 2]
        },
    }
}

/// HUDのターンボタンから求める手番側。
pub fn turn_side(turn: Option<Turn>) -> Option<Side> {
    match turn {
        Some(Turn::Me) => Some(Side::Me),
        Some(Turn::Enemy) => Some(Side::Enemy),
        None => None,
    }
}

/// 縁の光が示す可能な操作。光が無いか縁の光と判定できなければ `None`。
///
/// 色に加えて側と手番で意味を判断する。手番と反対側の緑は攻撃可能の表示として扱わず、球は [`read_sphere`] で判定する。
pub fn read_edge(halo: &Halo, side: Side, turn: Option<Turn>) -> Option<Edge> {
    if halo.ball().is_some() {
        // 球はカード全体を包むため、縁の光として扱わない。
        return None;
    }
    let (colour, _) = halo.edge_light()?;
    let mine = turn_side(turn)? == side;
    match colour {
        ORANGE | RED => Some(if mine { Edge::Selecting } else { Edge::Target }),
        GREEN | CYAN if mine => Some(Edge::Leader),
        YELLOW | LIME if mine => Some(Edge::Follower),
        _ => None,
    }
}

/// カードを包む球の色。球が無いか確定できなければ `None`。
///
/// 青は【バリア】。青・紫・赤紫だけを報告する。緑・青緑・黄は形からも縁の光と区別できない場合があるため出力しない。
pub fn read_sphere(halo: &Halo, _side: Side, _turn: Option<Turn>) -> Option<&'static str> {
    let (colour, _) = halo.ball()?;
    match colour {
        BLUE | VIOLET | MAGENTA => Some(colour),
        _ => None,
    }
}

/// 盤面の枠のフレームと光の認識結果。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlotOverlay {
    pub halo: Halo,
    /// 測定した帯で一致した光の色の分類。光が無いか不確かなら `None`。
    pub light: Option<&'static str>,
    pub edge: Option<Edge>,
    /// 球の色。青は【バリア】。
    pub sphere: Option<&'static str>,
    pub rarity: Option<Rarity>,
    /// 左右とアーチ上部の構造的な走査から得るレアリティ。
    /// レジェンドの肩は淡い紫、頂点はクリーム色になるため、アーチ中央の行とは別に測る。
    pub shoulder_rarity: Option<Rarity>,
    /// 攻撃力と体力のバッジの間に見えている能力バッジ。
    /// 能力の表示は切り替わるため、能力バッジが見えないことから能力の有無を判定しない。
    pub ability_badge: Option<AbilityBadge>,
}

// 攻撃力と体力のバッジの間の能力バッジ

/// 攻撃力と体力のバッジの間に出る能力バッジ。
/// 髑髏は【ラストワード】、緑の旗はターン開始時・終了時の能力、紫の鎌は【必殺】、赤い勾玉は【ドレイン】、黄色い星は【アクト】を示す。
///
/// 複数の能力があると表示が順に切り替わる。検出できた能力バッジだけを出力し、不検出から能力の有無を判断しない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilityBadge {
    LastWords,
    TurnFlag,
    Bane,
    Drain,
    Engage,
}

impl AbilityBadge {
    pub fn name(self) -> &'static str {
        match self {
            AbilityBadge::LastWords => "last_words",
            AbilityBadge::TurnFlag => "turn_flag",
            AbilityBadge::Bane => "bane",
            AbilityBadge::Drain => "drain",
            AbilityBadge::Engage => "engage",
        }
    }

    /// 能力バッジの正規名を読む。`none` はアイコンが出ていないことを表し、ここでは読まない。
    pub fn parse(s: &str) -> Result<AbilityBadge, String> {
        match s {
            "last_words" => Ok(AbilityBadge::LastWords),
            "turn_flag" => Ok(AbilityBadge::TurnFlag),
            "bane" => Ok(AbilityBadge::Bane),
            "drain" => Ok(AbilityBadge::Drain),
            "engage" => Ok(AbilityBadge::Engage),
            _ => Err(format!(
                "unknown ability_badge '{s}' (canonical: last_words, turn_flag, bane, drain, engage; none for no icon)"
            )),
        }
    }

    /// 能力バッジの種類ごとの基準色相。単位は度。
    fn hue_range(self) -> (f32, f32) {
        match self {
            AbilityBadge::LastWords => (8.0, 32.0),
            AbilityBadge::Engage => (38.0, 62.0),
            AbilityBadge::TurnFlag => (80.0, 175.0),
            AbilityBadge::Bane => (250.0, 320.0),
            AbilityBadge::Drain => (320.0, 368.0),
        }
    }
}

/// 能力バッジの円盤の中心 `(u, v)` と半径。
/// 攻撃力と体力のバッジから推定した矩形に対する割合で指定する。
/// 測定した円盤の直径は幅170pxの矩形で52px。
pub const ABILITY_BADGE_CU: f32 = 0.480;
pub const ABILITY_BADGE_CV: f32 = 0.865;
pub const ABILITY_BADGE_R: f32 = 0.155;
/// 円盤の内側のリング（半径0.70〜0.94）の平均明度に対する上限。
/// 測定値は円盤で0.24〜0.31、カードの下部で0.37〜0.93。
pub const ABILITY_BADGE_DARK_MAX: f32 = 0.35;
/// 外縁の明度と内側の最も暗いリングに必要な明度差の下限。
/// 測定した円盤では0.34〜0.49、円盤が無い場合は最大0.25。
pub const ABILITY_BADGE_RIM_MIN: f32 = 0.15;
/// アイコン名を確定するために円盤の内側（半径0.70未満）に必要な色の割合。
pub const ABILITY_BADGE_ICON_MIN: f32 = 0.10;
/// 円盤の半径を `2 * ABILITY_BADGE_STEPS + 1` 点に分けて格子状に測る。
const ABILITY_BADGE_STEPS: i32 = 14;
/// リングの明度を平均する方向の数。
const ABILITY_BADGE_ANGLES: usize = 48;

/// sRGB画素を色相（度）・彩度・明度へ変換する。彩度と明度は0〜1。
fn pixel_hsv(frame: &RgbaImage, x: i32, y: i32) -> (f32, f32, f32) {
    let (w, h) = (frame.width() as i32, frame.height() as i32);
    let x = x.clamp(0, w - 1) as u32;
    let y = y.clamp(0, h - 1) as u32;
    let p = frame.get_pixel(x, y);
    let (r, g, b) = (
        f32::from(p[0]) / 255.0,
        f32::from(p[1]) / 255.0,
        f32::from(p[2]) / 255.0,
    );
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let sat = if mx > 1e-6 { d / mx } else { 0.0 };
    let hue = if d <= 1e-6 {
        0.0
    } else if mx == r {
        (60.0 * (g - b) / d).rem_euclid(360.0)
    } else if mx == g {
        60.0 * (b - r) / d + 120.0
    } else {
        60.0 * (r - g) / d + 240.0
    };
    (hue, sat, mx)
}

/// 能力バッジの中心から半径 `r * ABILITY_BADGE_R` のリングの平均明度。
fn ability_badge_ring_value(frame: &RgbaImage, cx: f32, cy: f32, radius: f32) -> f32 {
    let mut sum = 0.0f32;
    for k in 0..ABILITY_BADGE_ANGLES {
        let a = std::f32::consts::TAU * k as f32 / ABILITY_BADGE_ANGLES as f32;
        let x = (cx + radius * a.cos()).round() as i32;
        let y = (cy + radius * a.sin()).round() as i32;
        sum += pixel_hsv(frame, x, y).2;
    }
    sum / ABILITY_BADGE_ANGLES as f32
}

/// 円盤内側の最も暗いリング、外縁の最も明るいリング、アイコンの色の割合。
/// 正解つきの撮影での採点とパラメーターの調整に使う。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AbilityBadgeReading {
    /// 円盤の内側のリングの平均明度（半径0.70〜0.94）。
    pub dark: f32,
    /// 外縁で最も明るいリング（半径0.95〜1.15）。
    pub rim: f32,
    /// 検出したアイコン。検出できなければ `None`。
    pub ability_badge: Option<AbilityBadge>,
    /// 検出したアイコンの色が占める円盤の割合。検出できなければ0。
    pub icon: f32,
}

/// 暗い円盤と明るい外縁を探し、内部の色から能力バッジを読む。
///
/// ブロンズのカード下部は髑髏と同じ橙色を持つため、円盤の形でも区別する。
/// 内側の暗さと外縁との明度差が確定しなければ出力しない。
/// 薄くなったアイコンもこの条件で除く。
pub fn read_ability_badge(frame: &RgbaImage, rect: &Rect) -> AbilityBadgeReading {
    let w = rect.width();
    let cx = rect.x0 + ABILITY_BADGE_CU * w;
    let cy = rect.y0 + ABILITY_BADGE_CV * rect.height();
    let radius = ABILITY_BADGE_R * w;
    let mut dark = f32::INFINITY;
    for k in 0..7 {
        dark = dark.min(ability_badge_ring_value(
            frame,
            cx,
            cy,
            radius * (0.70 + 0.04 * k as f32),
        ));
    }
    let mut rim = 0.0f32;
    for k in 0..5 {
        rim = rim.max(ability_badge_ring_value(
            frame,
            cx,
            cy,
            radius * (0.95 + 0.05 * k as f32),
        ));
    }
    let mut out = AbilityBadgeReading {
        dark,
        rim,
        ability_badge: None,
        icon: 0.0,
    };
    if dark > ABILITY_BADGE_DARK_MAX || rim - dark < ABILITY_BADGE_RIM_MIN {
        return out;
    }
    // 円盤内部にあるアイコンの色。
    let mut counts = [0u32; 5];
    let mut total = 0u32;
    let inner = 0.70 * radius;
    for j in -ABILITY_BADGE_STEPS..=ABILITY_BADGE_STEPS {
        for i in -ABILITY_BADGE_STEPS..=ABILITY_BADGE_STEPS {
            if (i * i + j * j) as f32 > (0.70 * ABILITY_BADGE_STEPS as f32).powi(2) {
                continue;
            }
            let x = (cx + i as f32 * inner / ABILITY_BADGE_STEPS as f32).round() as i32;
            let y = (cy + j as f32 * inner / ABILITY_BADGE_STEPS as f32).round() as i32;
            total += 1;
            let (hue, sat, val) = pixel_hsv(frame, x, y);
            if sat < 0.40 || val < 0.45 {
                continue;
            }
            for (k, ability_badge) in [
                AbilityBadge::LastWords,
                AbilityBadge::Engage,
                AbilityBadge::TurnFlag,
                AbilityBadge::Bane,
                AbilityBadge::Drain,
            ]
            .into_iter()
            .enumerate()
            {
                let (lo, hi) = ability_badge.hue_range();
                let hit = if hi <= 360.0 {
                    hue >= lo && hue < hi
                } else {
                    hue >= lo || hue < hi - 360.0
                };
                if hit {
                    counts[k] += 1;
                    break;
                }
            }
        }
    }
    if total == 0 {
        return out;
    }
    let (k, best) = counts
        .iter()
        .enumerate()
        .max_by_key(|(k, v)| (**v, std::cmp::Reverse(*k)))
        .map(|(k, v)| (k, *v))
        .unwrap_or((0, 0));
    let share = best as f32 / total as f32;
    if share >= ABILITY_BADGE_ICON_MIN {
        out.ability_badge = Some(
            [
                AbilityBadge::LastWords,
                AbilityBadge::Engage,
                AbilityBadge::TurnFlag,
                AbilityBadge::Bane,
                AbilityBadge::Drain,
            ][k],
        );
        out.icon = share;
    }
    out
}

/// 盤面のカードのフレーム・縁の光・球・能力バッジを認識する。
///
/// レアリティはアーチの中央と肩の色から求める。
/// 縁の光と球は [`scan_slot`] の測定値から判定する。
/// この関数は出力項目を制限しない。
/// 写す欄は `crate::reading` が決める。
/// `debug` があれば、帯の調整に使う生の測定値をそこへ書く。
/// 出すかどうかは呼んだ側が決める。
pub fn read_overlay(
    frame: &RgbaImage,
    rect: &Rect,
    side: Side,
    turn: Option<Turn>,
    debug: Option<&mut dyn std::io::Write>,
) -> SlotOverlay {
    let scan = scan_slot(frame, rect);
    let halo = scan.halo();
    let light = halo.colour().map(|(c, _)| c);
    let ability_badge = read_ability_badge(frame, rect);
    let out = SlotOverlay {
        halo,
        light,
        edge: read_edge(&halo, side, turn),
        sphere: read_sphere(&halo, side, turn),
        rarity: read_rarity(frame, rect),
        shoulder_rarity: read_shoulder_rarity(frame, rect),
        ability_badge: ability_badge.ability_badge,
    };
    // 帯の調整に使う生の測定値。書くかどうかは呼んだ側が決める。
    if let Some(writer) = debug {
        let f = |s: SideScan| {
            format!(
                "{:.2}@{:.0}/{:.0} {:?}@{:.0}",
                s.light.lit,
                s.arena.lit,
                s.light.hue,
                s.frame.map(|f| f.0),
                s.arena.hue
            )
        };
        let _ = writeln!(
            writer,
            "OVERLAY {}: left {} | right {} | top {} | shoulders {:?} {:?} -> light {:?} edge {:?} sphere {:?} rarity {:?} shoulder {:?} ability_badge {:?} ({:.2}/{:.2} {:.2})",
            side.name(),
            f(scan.left),
            f(scan.right),
            f(scan.top),
            scan_shoulder(frame, rect, Side::Me).frame,
            scan_shoulder(frame, rect, Side::Enemy).frame,
            out.light,
            out.edge.map(Edge::name),
            out.sphere,
            out.rarity.map(cardsim_core::Rarity::name),
            out.shoulder_rarity.map(cardsim_core::Rarity::name),
            ability_badge.ability_badge.map(AbilityBadge::name),
            ability_badge.dark,
            ability_badge.rim,
            ability_badge.icon,
        );
    }
    out
}

/// 盤面に描かれるブロンズ・シルバー・ゴールド・レジェンドのフレームの基準色。
/// 公式のカード画像とは銀やレジェンドの色が異なる。
///
/// レジェンドはクリーム色から紫になる頂点と、淡い紫の肩で基準色を分ける。
/// 肩を頂点の色で照合すると閾値を外れるため、肩にも基準色を持つ。
pub const FRAME_COLOURS: [(Rarity, [u8; 3]); 5] = [
    (Rarity::Bronze, [150, 95, 60]),
    (Rarity::Silver, [188, 190, 202]),
    (Rarity::Gold, [211, 175, 98]),
    (Rarity::Legend, [139, 153, 255]),
    (Rarity::Legend, [170, 172, 255]),
];
/// アーチ中央の上部を走査する行。補正後の矩形に対する割合。
pub const ARCH_V0: f32 = 0.015;
pub const ARCH_V1: f32 = 0.17;
/// 走査する行の間隔。矩形の高さに対する割合。
pub const ARCH_STEP: f32 = 0.005;
/// アーチを走査する水平方向の範囲。矩形に対する割合。
pub const ARCH_U0: f32 = 0.32;
pub const ARCH_U1: f32 = 0.68;
/// 帯の色とフレームの基準色を一致とみなすOKLab距離の上限。
/// 閾値を緩めると絵の装飾をフレームとして拾いやすくなる。
pub const FRAME_D_MAX: f32 = 0.018;
/// アーチの両肩の色から求めるフレームのレアリティ。
/// 頂点が銀や金に見えるレジェンドを淡い紫の肩で区別する。
/// 両肩が一致しなければ `None`。
pub fn read_shoulder_rarity(frame: &RgbaImage, rect: &Rect) -> Option<Rarity> {
    let left = scan_shoulder(frame, rect, Side::Me).frame;
    let right = scan_shoulder(frame, rect, Side::Enemy).frame;
    match (left, right) {
        (Some((a, _)), Some((b, _))) if a == b => Some(a),
        _ => None,
    }
}

/// カードのレアリティ。レジェンドは肩の色で判定し、それ以外はアーチの行（[`read_rarity`]）から求める。
pub fn read_rarity_full(frame: &RgbaImage, rect: &Rect) -> Option<Rarity> {
    if read_shoulder_rarity(frame, rect) == Some(Rarity::Legend) {
        return Some(Rarity::Legend);
    }
    read_rarity(frame, rect)
}

/// カードの上部中央で、絵のすぐ外側にある細い帯からレアリティを読む。
///
/// 上から下へ走査し、同じフレームの基準色に近い行が2行続いた最初の位置を採る。
/// 進化後の装飾や球で帯が隠れている場合は `None`。
pub fn read_rarity(frame: &RgbaImage, rect: &Rect) -> Option<Rarity> {
    let w = frame.width() as f32;
    let x0 = ((rect.x0 + ARCH_U0 * rect.width()) as i32).clamp(0, w as i32) as u32;
    let x1 = ((rect.x0 + ARCH_U1 * rect.width()) as i32).clamp(0, w as i32) as u32;
    if x1 <= x0 {
        return None;
    }
    let raw = frame.as_raw();
    let stride = frame.width() as usize;
    let height = frame.height() as usize;
    let refs: Vec<(Rarity, [f32; 3])> = FRAME_COLOURS
        .iter()
        .map(|(r, c)| {
            let (l, a, b) = srgb_to_oklab(
                f32::from(c[0]) / 255.0,
                f32::from(c[1]) / 255.0,
                f32::from(c[2]) / 255.0,
            );
            (*r, [l, a, b])
        })
        .collect();
    // 帯を走査した行に最も近いフレームの基準色。
    let row = |v: f32| -> Option<(Rarity, f32)> {
        let y = (rect.y0 + v * rect.height()) as i32;
        let y1 = (y + 2).clamp(0, height as i32);
        let y0 = y.clamp(0, height as i32);
        if y1 <= y0 {
            return None;
        }
        let mut lab = [0.0f32; 3];
        let mut n = 0u32;
        for yy in y0..y1 {
            for x in x0..x1 {
                let i = ((yy as usize) * stride + x as usize) * 4;
                let (l, a, b) = srgb_to_oklab(
                    f32::from(raw[i]) / 255.0,
                    f32::from(raw[i + 1]) / 255.0,
                    f32::from(raw[i + 2]) / 255.0,
                );
                lab[0] += l;
                lab[1] += a;
                lab[2] += b;
                n += 1;
            }
        }
        if n == 0 {
            return None;
        }
        let med = [lab[0] / n as f32, lab[1] / n as f32, lab[2] / n as f32];
        let mut best: Option<(Rarity, f32)> = None;
        for (r, c) in &refs {
            let d = ((med[0] - c[0]).powi(2) + (med[1] - c[1]).powi(2) + (med[2] - c[2]).powi(2))
                .sqrt();
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((*r, d));
            }
        }
        best
    };
    let mut prev: Option<(Rarity, f32)> = None;
    for k in 0.. {
        let v = ARCH_V0 + k as f32 * ARCH_STEP;
        if v > ARCH_V1 {
            break;
        }
        let Some((rarity, d)) = row(v) else { continue };
        if let Some((prev_rarity, _)) = prev
            && prev_rarity == rarity
            && d <= FRAME_D_MAX
        {
            return Some(rarity);
        }
        prev = Some((rarity, d));
    }
    None
}

/// sRGB（0..1）をOKLab（L, a, b）に変換する。
#[expect(
    clippy::excessive_precision,
    reason = "the constants are the values of the published OKLab formula"
)]
fn srgb_to_oklab(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let to_linear = |c: f32| -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let lr = to_linear(r.clamp(0.0, 1.0));
    let lg = to_linear(g.clamp(0.0, 1.0));
    let lb = to_linear(b.clamp(0.0, 1.0));

    let l = 0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb;
    let m = 0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb;
    let s = 0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb;

    let l_ = l.cbrt();
    let m_ = m.cbrt();
    let s_ = s.cbrt();

    let lab_l = 0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_;
    let lab_a = 1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_;
    let lab_b = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_;

    (lab_l, lab_a, lab_b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hue_bins_follow_the_catalogue() {
        assert_eq!(colour_of_hue(0.0), RED);
        assert_eq!(colour_of_hue(359.0), RED);
        assert_eq!(colour_of_hue(100.0), GREEN);
        assert_eq!(colour_of_hue(195.0), CYAN);
        assert_eq!(colour_of_hue(210.0), BLUE);
        assert_eq!(colour_of_hue(270.0), VIOLET);
    }

    fn halo(left: (f32, f32, f32, f32), right: (f32, f32, f32, f32), top: (f32, f32)) -> Halo {
        let side = |near_lit: f32, near_hue: f32, far_lit: f32, far_hue: f32| SideLight {
            near: BandColour {
                lit: near_lit,
                hue: near_hue,
            },
            far: BandColour {
                lit: far_lit,
                hue: far_hue,
            },
        };
        Halo {
            left: side(left.0, left.1, left.2, left.3),
            right: side(right.0, right.1, right.2, right.3),
            top: BandColour {
                lit: top.0,
                hue: top.1,
            },
        }
    }

    #[test]
    fn three_lit_bands_of_one_colour_agree() {
        let h = halo((0.6, 140.0, 0.1, 0.0), (0.5, 150.0, 0.1, 0.0), (0.1, 0.0));
        assert_eq!(h.edge_light(), Some((GREEN, 140.0)));
        // 上部の帯は光っていないため、球ではなく縁の光。
        assert_eq!(h.ball(), None);
    }

    #[test]
    fn a_colour_that_continues_farther_out_is_the_arena_not_a_light() {
        // カードの隣と外側が同じ緑なので、光ではなく背景。
        let h = halo(
            (0.8, 140.0, 0.8, 150.0),
            (0.8, 141.0, 0.7, 145.0),
            (0.1, 0.0),
        );
        assert_eq!(h.edge_light(), None);
        assert_eq!(h.ball(), None);
    }

    #[test]
    fn disagreeing_sides_are_refused() {
        let h = halo((0.6, 140.0, 0.1, 0.0), (0.5, 250.0, 0.1, 0.0), (0.1, 0.0));
        assert_eq!(h.edge_light(), None);
    }

    #[test]
    fn one_lit_side_is_not_enough() {
        let h = halo((0.7, 140.0, 0.1, 0.0), (0.1, 140.0, 0.1, 0.0), (0.1, 0.0));
        assert_eq!(h.edge_light(), None);
    }

    #[test]
    fn the_edge_needs_the_turn_side() {
        let green = halo((0.6, 140.0, 0.1, 0.0), (0.5, 145.0, 0.1, 0.0), (0.1, 0.0));
        assert_eq!(
            read_edge(&green, Side::Me, Some(Turn::Me)),
            Some(Edge::Leader)
        );
        // 相手側の同じ光は攻撃可能の表示にならない。
        assert_eq!(read_edge(&green, Side::Enemy, Some(Turn::Me)), None);
        // 手番が分からなければ意味を判定しない。
        assert_eq!(read_edge(&green, Side::Me, None), None);
    }

    #[test]
    fn orange_means_selecting_on_the_turn_side_and_target_on_the_other() {
        let orange = halo((0.6, 25.0, 0.1, 0.0), (0.5, 28.0, 0.1, 0.0), (0.1, 0.0));
        assert_eq!(
            read_edge(&orange, Side::Me, Some(Turn::Me)),
            Some(Edge::Selecting)
        );
        assert_eq!(
            read_edge(&orange, Side::Enemy, Some(Turn::Me)),
            Some(Edge::Target)
        );
    }

    #[test]
    fn a_ball_shows_above_the_card_and_is_never_an_edge() {
        let blue = halo(
            (0.6, 210.0, 0.6, 220.0),
            (0.5, 212.0, 0.6, 215.0),
            (0.5, 208.0),
        );
        assert_eq!(
            read_sphere(&blue, Side::Enemy, Some(Turn::Enemy)),
            Some(BLUE)
        );
        assert_eq!(read_edge(&blue, Side::Enemy, Some(Turn::Enemy)), None);
        // 手番側の緑の球は縁の光と区別しにくいため報告しない。
        // カード上部にも光があるので `edge_light` も返さない。
        let green = halo(
            (0.6, 140.0, 0.6, 145.0),
            (0.5, 142.0, 0.6, 140.0),
            (0.5, 141.0),
        );
        assert_eq!(read_sphere(&green, Side::Me, Some(Turn::Me)), None);
        assert_eq!(read_edge(&green, Side::Me, Some(Turn::Me)), None);
    }
    #[test]
    fn refine_rect_finds_the_card_outline_and_keeps_the_aspect() {
        // 暗い背景上の明るいカード。攻撃力と体力のバッジから推定した矩形を4%大きく、左へ3.5pxずらす。
        let mut img = image::RgbaImage::from_pixel(400, 400, image::Rgba([20, 20, 30, 255]));
        let truth = Rect {
            x0: 100.0,
            y0: 90.0,
            x1: 265.0,
            y1: 325.0,
        };
        for y in (truth.y0 as u32)..(truth.y1 as u32) {
            for x in (truth.x0 as u32)..(truth.x1 as u32) {
                img.put_pixel(x, y, image::Rgba([200, 200, 210, 255]));
            }
        }
        let estimated = Rect {
            x0: 96.5,
            y0: 86.0,
            x1: 268.5,
            y1: 330.0,
        };
        let out = refine_rect(&img, &estimated);
        assert!(
            (out.width() - truth.width()).abs() <= 4.0,
            "width {} vs {}",
            out.width(),
            truth.width()
        );
        assert!(
            (out.x0 - truth.x0).abs() <= 4.0,
            "x0 {} vs {}",
            out.x0,
            truth.x0
        );
        assert!((out.height() / out.width() - SLOT_ASPECT.recip()).abs() < 0.02);
    }

    /// 能力バッジの位置に暗い円盤と金の外縁、中央に `icon` のsRGB色を描く合成カード。
    /// 認識器へ渡すカードの矩形を返す。
    fn ability_badge_card(icon: Option<[u8; 3]>) -> (image::RgbaImage, Rect) {
        let rect = Rect {
            x0: 100.0,
            y0: 100.0,
            x1: 270.0,
            y1: 342.0,
        };
        // 円盤が背景から区別できる明るさの茶色をカード下部に使う。
        let mut img = image::RgbaImage::from_pixel(500, 500, image::Rgba([120, 80, 45, 255]));
        let w = rect.width();
        let cx = rect.x0 + ABILITY_BADGE_CU * w;
        let cy = rect.y0 + ABILITY_BADGE_CV * rect.height();
        let r = ABILITY_BADGE_R * w;
        for y in 0..500u32 {
            for x in 0..500u32 {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                if d <= r {
                    img.put_pixel(x, y, image::Rgba([26, 30, 42, 255]));
                }
            }
        }
        if let Some(icon) = icon {
            // 円盤の直径の60%をアイコンの色で塗る。
            let ir = 0.55 * r;
            for y in 0..500u32 {
                for x in 0..500u32 {
                    let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                    if d <= ir {
                        img.put_pixel(x, y, image::Rgba([icon[0], icon[1], icon[2], 255]));
                    }
                }
            }
        }
        // 半径 `r` に3px幅の金の外縁を描く。
        for y in 0..500u32 {
            for x in 0..500u32 {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                if (d - r).abs() <= 1.5 {
                    img.put_pixel(x, y, image::Rgba([222, 196, 132, 255]));
                }
            }
        }
        (img, rect)
    }

    #[test]
    fn a_dark_disc_with_a_golden_rim_and_an_orange_icon_is_last_words() {
        let (img, rect) = ability_badge_card(Some([192, 109, 68]));
        assert_eq!(
            read_ability_badge(&img, &rect).ability_badge,
            Some(AbilityBadge::LastWords)
        );
        // 緑のアイコンはターンの旗、紫は【必殺】。
        let (img, rect) = ability_badge_card(Some([96, 190, 70]));
        assert_eq!(
            read_ability_badge(&img, &rect).ability_badge,
            Some(AbilityBadge::TurnFlag)
        );
        let (img, rect) = ability_badge_card(Some([150, 110, 230]));
        assert_eq!(
            read_ability_badge(&img, &rect).ability_badge,
            Some(AbilityBadge::Bane)
        );
        // 赤い勾玉は【ドレイン】。
        let (img, rect) = ability_badge_card(Some([210, 50, 90]));
        assert_eq!(
            read_ability_badge(&img, &rect).ability_badge,
            Some(AbilityBadge::Drain)
        );
    }

    #[test]
    fn a_card_bottom_like_the_arch_reads_no_ability_badge() {
        // カード下部のブロンズ色は髑髏と同じ橙になるため、円盤の形で区別する。
        let rect = Rect {
            x0: 100.0,
            y0: 100.0,
            x1: 270.0,
            y1: 342.0,
        };
        let plain = image::RgbaImage::from_pixel(500, 500, image::Rgba([205, 120, 65, 255]));
        let reading = read_ability_badge(&plain, &rect);
        assert_eq!(reading.ability_badge, None);
        // 全体が中程度の明るさで暗い円盤が無い。
        assert!(
            reading.dark > ABILITY_BADGE_DARK_MAX,
            "dark {}",
            reading.dark
        );
        // 円盤があってもアイコンが無ければ能力バッジ名は返さない。
        let (img, rect) = ability_badge_card(None);
        let reading = read_ability_badge(&img, &rect);
        assert!(
            reading.dark <= ABILITY_BADGE_DARK_MAX,
            "dark {}",
            reading.dark
        );
        assert_eq!(reading.ability_badge, None);
    }

    #[test]
    fn a_faded_icon_is_refused() {
        // 暗い円盤に薄いアイコン。表示の切り替え途中は色が弱い。
        let (img, rect) = ability_badge_card(Some([110, 90, 80]));
        assert_eq!(read_ability_badge(&img, &rect).ability_badge, None);
    }

    #[test]
    fn ability_badge_names_are_canonical() {
        for b in [
            AbilityBadge::LastWords,
            AbilityBadge::TurnFlag,
            AbilityBadge::Bane,
            AbilityBadge::Drain,
            AbilityBadge::Engage,
        ] {
            assert_eq!(AbilityBadge::parse(b.name()), Ok(b));
        }
        assert!(AbilityBadge::parse("skull").is_err());
        assert!(AbilityBadge::parse("flag:7").is_err());
        assert!(AbilityBadge::parse("crescent").is_err());
        assert!(AbilityBadge::parse("last_word").is_err());
        assert!(AbilityBadge::parse("act").is_err());
        assert!(AbilityBadge::parse("none").is_err());
        assert!(AbilityBadge::parse("").is_err());
    }
}
