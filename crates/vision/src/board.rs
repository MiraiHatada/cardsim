//! 盤面画像からフォロワーの位置とカードIDを認識する。
//!
//! 攻撃力を示す青い菱形と体力を示す赤い盾を検出し、位置関係からカードの表示領域を推定する。
//! 表示領域内のイラストを公式カード画像から合成したテンプレートと照合する。
//! テンプレートは画像の切り出しと配置で作成し、モデルの学習は行わない。
//!
//! 1080pでの基準寸法と位置は実際の盤面画像から求めた。
//! - カードの表示領域は約165×235px。楕円形のカードフレームと装飾を含む。
//! - 攻撃力と体力の表示の中心はそれぞれ領域内の相対座標 `(0.055, 0.817)` と `(0.897, 0.834)`。
//!   水平方向の間隔は領域幅の0.842倍で、この間隔から領域の幅を逆算する。
//! - イラストは領域内の相対座標y=0.03付近から0.79付近までを占め、下部には攻撃力と体力のバッジが重なる。

use image::RgbaImage;

/// 画像のピクセル座標で表した軸平行矩形。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }

    pub fn center(&self) -> (f32, f32) {
        (
            f32::midpoint(self.x0, self.x1),
            f32::midpoint(self.y0, self.y1),
        )
    }

    /// `self` の矩形を下辺の中点を基準に `scale` 倍したもの。
    #[must_use]
    pub fn scaled_from_bottom(&self, scale: f32) -> Rect {
        let cx = f32::midpoint(self.x0, self.x1);
        let h = self.height() * scale;
        let w = self.width() * scale;
        Rect {
            x0: cx - w / 2.0,
            y0: self.y1 - h,
            x1: cx + w / 2.0,
            y1: self.y1,
        }
    }
}

/// 盤面の自分側／相手側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Me,
    Enemy,
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Side::Me => "me",
            Side::Enemy => "enemy",
        }
    }

    pub fn parse(s: &str) -> Option<Side> {
        match s {
            "me" => Some(Side::Me),
            "enemy" => Some(Side::Enemy),
            _ => None,
        }
    }
}

/// 画像から検出した攻撃力または体力の表示。
///
/// `cx`・`cy` は画素の重心、`bbox_cx`・`bbox_cy` は外接矩形の中心。
/// 攻撃力と体力のバッジは数字で色の成分が分断されるため、重心は数pxずれる。
/// 組の判定と矩形の推定には横は外接矩形の中心、縦は重心を使う。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatBadge {
    pub cx: f32,
    pub cy: f32,
    pub bbox_cx: f32,
    pub bbox_cy: f32,
    pub w: f32,
    pub h: f32,
    /// 画素数。近接する断片をまとめるときの重みに使う。
    pub area: usize,
}

/// 検出したフォロワーの位置。自分側／相手側、左から0オリジンの番号、表示領域を保持する。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub side: Side,
    pub index: usize,
    pub rect: Rect,
    pub attack: StatBadge,
    pub health: StatBadge,
}

impl Slot {
    /// 覆い（フレーム・光・球）を読むための矩形。
    ///
    /// 攻撃力と体力のバッジの重心から求めた矩形で、フレームの走査位置が実測と合う。
    /// カードIDの照合と出力には、横は外接矩形の中心、縦は重心から求めた [`Slot::rect`] を使う。
    pub fn overlay_rect(&self) -> Rect {
        let w = (self.health.cx - self.attack.cx) / STAT_BADGE_SPAN;
        let h = w / SLOT_ASPECT;
        let x0 = self.attack.cx - ATTACK_CX * w;
        let y0 = self.attack.cy - ATTACK_CY * h;
        Rect {
            x0,
            y0,
            x1: x0 + w,
            y1: y0 + h,
        }
    }
}

// カードの表示領域に対する、攻撃力と体力の表示の中心座標。
pub const ATTACK_CX: f32 = 0.055;
pub const ATTACK_CY: f32 = 0.817;
pub const HEALTH_CX: f32 = 0.897;
pub const HEALTH_CY: f32 = 0.834;
/// 攻撃力と体力の表示の水平間隔を、カードの表示領域の幅で割った値。
pub const STAT_BADGE_SPAN: f32 = HEALTH_CX - ATTACK_CX;
/// カードの表示領域の縦横比（幅／高さ）。
pub const SLOT_ASPECT: f32 = 165.0 / 235.0;

/// 特徴抽出に使うイラスト領域。
/// カードの表示領域に対する相対座標。
/// 下部の攻撃力と体力のバッジが重ならないよう、y=0.68付近から始まるバッジの上で切り取る。
pub const ART_AREA: Rect = Rect {
    x0: 0.06,
    y0: 0.06,
    x1: 0.94,
    y1: 0.66,
};

/// 公式カード画像内のイラスト領域。
/// 画像全体に対する相対座標。
/// 盤面にはカード名やコストを表示しないため、その部分を除いてテンプレートを作る。
pub const OFFICIAL_ART: Rect = Rect {
    x0: 0.07,
    y0: 0.18,
    x1: 0.93,
    y1: 0.81,
};

/// イラストの特徴抽出に使う格子の幅と高さ。単位はセル。
pub const FEAT_W: usize = 8;
pub const FEAT_H: usize = 10;

/// 攻撃力と体力の表示を探索する範囲。画像全体に対する相対座標。
const BAND_X0: f32 = 0.12;
const BAND_X1: f32 = 0.78;
const BAND_Y0: f32 = 0.21;
const BAND_Y1: f32 = 0.70;

/// 検出候補となる連結成分の大きさの範囲。1080pでのピクセル数。
const STAT_BADGE_MIN_1080: f32 = 26.0;
const STAT_BADGE_MAX_1080: f32 = 80.0;

fn is_attack_blue(p: &[u8]) -> bool {
    let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
    b > 95 && b - r > 45 && b - g > 18
}

fn is_health_red(p: &[u8]) -> bool {
    let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
    r > 90 && r - g > 40 && r - b > 35
}

/// 体力のバッジの内側の濃い赤。枠やUIの暗い赤と区別するため、バッジの位置の検査で使う。
fn is_health_badge_red(p: &[u8]) -> bool {
    let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
    r > 180 && r - g > 100 && r - b > 100
}

/// 探索範囲を `mask` で二値化し、連結成分を検出する。
///
/// 寸法の下限・縦横比・充填率はここでは見ない。
/// 攻撃力と体力のバッジは数字で複数の断片に分かれるため、[`merge_fragments`] で同じ色の近接した断片をまとめてから形を判定する。
fn components(frame: &RgbaImage, mask: fn(&[u8]) -> bool) -> Vec<StatBadge> {
    let (w, h) = frame.dimensions();
    let k = h as f32 / 1080.0;
    let min_area = (STAT_BADGE_MIN_1080 * k * STAT_BADGE_MIN_1080 * k * 0.3) as usize;
    let max_size = STAT_BADGE_MAX_1080 * k;
    let x0 = (BAND_X0 * w as f32) as u32;
    let x1 = ((BAND_X1 * w as f32) as u32).min(w);
    let y0 = (BAND_Y0 * h as f32) as u32;
    let y1 = ((BAND_Y1 * h as f32) as u32).min(h);
    let (aw, ah) = ((x1 - x0) as usize, (y1 - y0) as usize);
    if aw == 0 || ah == 0 {
        return Vec::new();
    }
    let raw = frame.as_raw();
    let at = |x: usize, y: usize| -> &[u8] {
        let i = ((y + y0 as usize) * w as usize + x + x0 as usize) * 4;
        &raw[i..i + 4]
    };

    let mut label = vec![0u32; aw * ah];
    let mut out: Vec<StatBadge> = Vec::new();
    let mut stack = Vec::new();
    for y in 0..ah {
        for x in 0..aw {
            if label[y * aw + x] != 0 || !mask(at(x, y)) {
                continue;
            }
            let id = out.len() as u32 + 1;
            label[y * aw + x] = id;
            stack.push((x, y));
            let (mut bx0, mut by0, mut bx1, mut by1) = (x, y, x + 1, y + 1);
            let mut area = 0usize;
            let (mut sx, mut sy) = (0f64, 0f64);
            while let Some((cx, cy)) = stack.pop() {
                bx0 = bx0.min(cx);
                by0 = by0.min(cy);
                bx1 = bx1.max(cx + 1);
                by1 = by1.max(cy + 1);
                area += 1;
                sx += cx as f64;
                sy += cy as f64;
                let mut visit = |nx: usize, ny: usize| {
                    let j = ny * aw + nx;
                    if label[j] == 0 && mask(at(nx, ny)) {
                        label[j] = id;
                        stack.push((nx, ny));
                    }
                };
                if cx > 0 {
                    visit(cx - 1, cy);
                }
                if cx + 1 < aw {
                    visit(cx + 1, cy);
                }
                if cy > 0 {
                    visit(cx, cy - 1);
                }
                if cy + 1 < ah {
                    visit(cx, cy + 1);
                }
            }
            if area < min_area {
                continue;
            }
            let (mw, mh) = ((bx1 - bx0) as f32, (by1 - by0) as f32);
            // これより大きい成分は光や背景とつながっている。断片をまとめる対象にしない。
            if mw > max_size || mh > max_size {
                continue;
            }
            let bx = x0 as f32 + bx0 as f32;
            let by = y0 as f32 + by0 as f32;
            out.push(StatBadge {
                cx: x0 as f32 + (sx / area as f64) as f32,
                cy: y0 as f32 + (sy / area as f64) as f32,
                bbox_cx: bx + mw / 2.0,
                bbox_cy: by + mh / 2.0,
                w: mw,
                h: mh,
                area,
            });
        }
    }
    out
}

/// 同じ色の近接した断片をまとめる。攻撃力と体力のバッジの数字が色の成分を分断するため。
///
/// まとめた外接矩形が [`STAT_BADGE_MAX_1080`] を画面の高さに合わせて拡縮した値を超えるものはまとめない。
/// 光や絵の同系色を数値のバッジに取り込まないための上限。
fn merge_fragments(stat_badges: &mut Vec<StatBadge>, k: f32) {
    let gap = MERGE_GAP_1080 * k;
    let max_size = STAT_BADGE_MAX_1080 * k;
    loop {
        let mut merged = false;
        'outer: for i in 0..stat_badges.len() {
            for j in i + 1..stat_badges.len() {
                let (a, b) = (stat_badges[i], stat_badges[j]);
                let ax0 = a.bbox_cx - a.w / 2.0;
                let ax1 = a.bbox_cx + a.w / 2.0;
                let ay0 = a.bbox_cy - a.h / 2.0;
                let ay1 = a.bbox_cy + a.h / 2.0;
                let bx0 = b.bbox_cx - b.w / 2.0;
                let bx1 = b.bbox_cx + b.w / 2.0;
                let by0 = b.bbox_cy - b.h / 2.0;
                let by1 = b.bbox_cy + b.h / 2.0;
                let touch =
                    ax0 <= bx1 + gap && bx0 <= ax1 + gap && ay0 <= by1 + gap && by0 <= ay1 + gap;
                if !touch {
                    continue;
                }
                let nw = ax1.max(bx1) - ax0.min(bx0);
                let nh = ay1.max(by1) - ay0.min(by0);
                if nw > max_size || nh > max_size {
                    continue;
                }
                // まとめた形が数値のバッジの縦横比から外れるなら、絵や光の同系色を取り込んでいる。
                if !(STAT_BADGE_ASPECT.0..=STAT_BADGE_ASPECT.1).contains(&(nw / nh)) {
                    continue;
                }
                let area = a.area + b.area;
                let cx = (a.cx * a.area as f32 + b.cx * b.area as f32) / area as f32;
                let cy = (a.cy * a.area as f32 + b.cy * b.area as f32) / area as f32;
                let x0 = ax0.min(bx0);
                let y0 = ay0.min(by0);
                stat_badges[i] = StatBadge {
                    cx,
                    cy,
                    bbox_cx: x0 + nw / 2.0,
                    bbox_cy: y0 + nh / 2.0,
                    w: nw,
                    h: nh,
                    area,
                };
                stat_badges.swap_remove(j);
                merged = true;
                break 'outer;
            }
        }
        if !merged {
            break;
        }
    }
}

/// 数値のバッジの形として採用するか。寸法・縦横比・充填率をまとめて見る。
fn is_stat_badge_shape(b: &StatBadge, k: f32) -> bool {
    let (w, h) = (b.w, b.h);
    if !(STAT_BADGE_MIN_1080 * k..=STAT_BADGE_MAX_1080 * k).contains(&w)
        || !(STAT_BADGE_MIN_1080 * k..=STAT_BADGE_MAX_1080 * k).contains(&h)
    {
        return false;
    }
    let aspect = w / h;
    if !(0.55..=1.8).contains(&aspect) {
        return false;
    }
    (b.area as f32) >= 0.32 * w * h
}

/// 画像から攻撃力の菱形と体力の盾を検出する。座標と寸法の単位はピクセル。
pub fn find_stat_badges(frame: &RgbaImage) -> (Vec<StatBadge>, Vec<StatBadge>) {
    let k = frame.height() as f32 / 1080.0;
    let mut attacks = components(frame, is_attack_blue);
    let mut healths = components(frame, is_health_red);
    merge_fragments(&mut attacks, k);
    merge_fragments(&mut healths, k);
    attacks.retain(|b| is_stat_badge_shape(b, k));
    healths.retain(|b| is_stat_badge_shape(b, k));
    (attacks, healths)
}

/// 攻撃力と体力のバッジの位置から推定するスロットの矩形。
/// 攻撃力と体力のバッジの数字で重心が横にずれるため、幅は外接矩形の中心から求める。
/// 縦は重心を使う。
fn rect_from_pair(attack: &StatBadge, health: &StatBadge) -> Rect {
    let w = (health.bbox_cx - attack.bbox_cx) / STAT_BADGE_SPAN;
    let h = w / SLOT_ASPECT;
    let x0 = attack.bbox_cx - ATTACK_CX * w;
    let y0 = attack.cy - ATTACK_CY * h;
    Rect {
        x0,
        y0,
        x1: x0 + w,
        y1: y0 + h,
    }
}

/// カードの表示として採用する連結成分の幅と高さの範囲。
/// 1080pでの基準値。
/// EPやリーダーのライフの表示を誤検出しないよう、約57×70pxの形状に絞る。
const STAT_BADGE_MIN_W_1080: f32 = 42.0;
const STAT_BADGE_MAX_W_1080: f32 = 80.0;
const STAT_BADGE_MIN_H_1080: f32 = 52.0;
const STAT_BADGE_MAX_H_1080: f32 = 90.0;
/// 攻撃力と体力の表示で許容する縦横比（幅／高さ）。実測値は約0.81。
const STAT_BADGE_ASPECT: (f32, f32) = (0.62, 1.00);
/// 同じ色の数値のバッジの断片をまとめる距離。数字の幅より少し広い。1080pでの基準値。
const MERGE_GAP_1080: f32 = 10.0;
/// 攻撃力と体力の表示の水平間隔。
/// 1080pでの基準値。
/// 組み合わせる候補間の水平間隔と高低差には、それぞれ許容範囲を設ける。
const STAT_BADGE_DX_1080: f32 = 139.0;
const STAT_BADGE_DX_TOL_1080: f32 = 12.0;
const STAT_BADGE_DY_MAX_1080: f32 = 12.0;

/// 盤面の索引に既定で登録する倍率。実測した枠の絵の倍率0.27〜0.74の分布に合わせ、0.30〜0.70に置く。
pub const DEFAULT_LOOK_SCALES: [f32; 6] = [0.30, 0.40, 0.45, 0.50, 0.55, 0.70];

/// 盤面の索引に既定で登録する中心。実測した中心x0.33〜0.66、y0.18〜0.53の分布に合わせて置く。
pub const DEFAULT_LOOK_CENTERS: [(f32, f32); 14] = [
    (0.50, 0.35),
    (0.50, 0.45),
    (0.45, 0.35),
    (0.55, 0.35),
    (0.35, 0.20),
    (0.35, 0.50),
    (0.45, 0.20),
    (0.45, 0.50),
    (0.55, 0.20),
    (0.55, 0.50),
    (0.65, 0.20),
    (0.65, 0.50),
    (0.35, 0.35),
    (0.65, 0.35),
];

/// serve と read がカードIDを出す、マージンの既定の下限。下回る枠のカードIDは null にする。
///
/// `read` と同じクラス指定なしの経路で、既定の索引（6倍率×14中心、`rect:0.12`、ローテーションとトークン）を盤面40フレームと見本26フレームの正解36枠で測ると、下限0で正解19・誤り17。
/// 誤りの最大のマージンは21.45、その上で次に来る正解は21.89、次にカードIDを出す枠は23.36。
/// 21.5で誤り0・正解18だが誤りとの差が0.05しかないため、正解21.89の1枠を捨てて23.0にする。
/// 23.0で誤り0・正解17、誤りとの差1.55、次の出力との差0.36。
/// この値はこの画像に合わせたもので、別の画面での保証ではない。
/// カードIDを出す条件は正解つきの撮影での採点で決める（誤りのある欄は出さない、という考え）。
pub const DEFAULT_CARD_GATE: f32 = 23.0;

/// `board-index` の既定のマスク。絵の縁に出る光を落とす。
pub const DEFAULT_LOOK_MASK: Mask = Mask::Rect(0.12);

/// 検出候補の寸法と縦横比が、攻撃力または体力のバッジに適合するか。
fn is_stat_badge(b: &StatBadge, k: f32) -> bool {
    let (w, h) = (b.w, b.h);
    if !(STAT_BADGE_MIN_W_1080 * k..=STAT_BADGE_MAX_W_1080 * k).contains(&w)
        || !(STAT_BADGE_MIN_H_1080 * k..=STAT_BADGE_MAX_H_1080 * k).contains(&h)
    {
        return false;
    }
    let aspect = w / h;
    (STAT_BADGE_ASPECT.0..=STAT_BADGE_ASPECT.1).contains(&aspect)
}

/// 予測した枠の左右と上に、カードの輪郭とみなせる色の段差があるか。
///
/// 広い間隔で組んだ攻撃力と体力のバッジが、隣り合う2枚のカードにまたがっていないかを確かめる。
fn box_has_edges(frame: &RgbaImage, rect: &Rect) -> bool {
    let w = rect.width();
    let h = rect.height();
    let wx = (0.04 * w).max(3.0);
    let wy = (0.04 * h).max(3.0);
    let right = |v: f32| {
        let y = rect.y0 + v * h;
        crate::overlay::strongest_step_x(frame, y, rect.x0 - wx, rect.x0 + wx).is_some()
            && crate::overlay::strongest_step_x(frame, y, rect.x1 - wx, rect.x1 + wx).is_some()
    };
    if !right(0.30) || !right(0.45) || !right(0.60) {
        return false;
    }
    (0..3).all(|i| {
        let x = rect.x0 + (0.35 + 0.15 * i as f32) * w;
        crate::overlay::strongest_step_y(frame, x, rect.y0 - wy, rect.y0 + wy).is_some()
    })
}

/// 攻撃力と体力の表示を組にしてフォロワーの位置を検出する。
/// 結果は自分側／相手側に分け、それぞれ左から順に番号を付ける。
/// アミュレットは検出対象外。
pub fn find_slots(frame: &RgbaImage) -> Vec<Slot> {
    let (attacks, healths) = find_stat_badges(frame);
    slots_from_stat_badges(frame, &attacks, &healths)
}

/// 検出済みの数値のバッジからフォロワーの位置を求める。
fn slots_from_stat_badges(
    frame: &RgbaImage,
    attacks: &[StatBadge],
    healths: &[StatBadge],
) -> Vec<Slot> {
    let h = frame.height() as f32;
    let k = h / 1080.0;

    // EPの円とライフの結晶を攻撃力と体力のバッジと誤認しないよう、大きさと縦横比で絞る。
    let attacks: Vec<StatBadge> = attacks
        .iter()
        .filter(|b| is_stat_badge(b, k))
        .copied()
        .collect();
    let healths: Vec<StatBadge> = healths
        .iter()
        .filter(|b| is_stat_badge(b, k))
        .copied()
        .collect();

    // 位置と寸法が許容範囲内の体力表示から、組み合わせのコストが最小の候補を選ぶ。
    let partner = |a: &StatBadge, healths: &[StatBadge]| -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for (i, s) in healths.iter().enumerate() {
            let dx = s.bbox_cx - a.bbox_cx;
            let dy = (s.cy - a.cy).abs();
            if (dx - STAT_BADGE_DX_1080 * k).abs() > STAT_BADGE_DX_TOL_1080 * k
                || dy > STAT_BADGE_DY_MAX_1080 * k
            {
                continue;
            }
            let cost = (dx - STAT_BADGE_DX_1080 * k).abs() + dy * 3.0;
            if best.is_none_or(|(_, c)| cost < c) {
                best = Some((i, cost));
            }
        }
        best
    };
    let back_partner = |s: &StatBadge| -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (i, a) in attacks.iter().enumerate() {
            let dx = s.bbox_cx - a.bbox_cx;
            let dy = (s.cy - a.cy).abs();
            if (dx - STAT_BADGE_DX_1080 * k).abs() > STAT_BADGE_DX_TOL_1080 * k
                || dy > STAT_BADGE_DY_MAX_1080 * k
            {
                continue;
            }
            let cost = (dx - STAT_BADGE_DX_1080 * k).abs() + dy * 3.0;
            if best.is_none_or(|(_, c)| cost < c) {
                best = Some((i, cost));
            }
        }
        best.map(|(i, _)| i)
    };
    // 攻撃力側からも体力側からも互いに最良候補となる組だけを採用する。
    // 片方の表示だけの誤検出が、別のカードの表示と結びつくのを抑える。
    let mut pairs: Vec<(StatBadge, StatBadge, Rect)> = Vec::new();
    let mut used_attacks = vec![false; attacks.len()];
    let mut used_healths = vec![false; healths.len()];
    for (ai, a) in attacks.iter().enumerate() {
        let Some((hi, _)) = partner(a, &healths) else {
            continue;
        };
        let s = healths[hi];
        if back_partner(&s) != Some(ai) {
            continue;
        }
        used_attacks[ai] = true;
        used_healths[hi] = true;
        pairs.push((*a, s, rect_from_pair(a, &s)));
    }
    // マウスが乗って拡大されたカードは、攻撃力と体力の間隔が広い。
    // 通常の許容範囲で組にならなかった表示だけを、広い範囲で組み直す。
    // 拡大率の上限はカードの幅が1.5倍まで。
    for (ai, a) in attacks.iter().enumerate() {
        if used_attacks[ai] {
            continue;
        }
        let mut best: Option<(usize, f32)> = None;
        for (hi, s) in healths.iter().enumerate() {
            if used_healths[hi] {
                continue;
            }
            let dx = s.bbox_cx - a.bbox_cx;
            let dy = (s.cy - a.cy).abs();
            if !(STAT_BADGE_DX_1080 * 0.85 * k..=STAT_BADGE_DX_1080 * 1.5 * k).contains(&dx)
                || dy > STAT_BADGE_DY_MAX_1080 * k
            {
                continue;
            }
            let cost = (dx - STAT_BADGE_DX_1080 * k).abs() + dy * 3.0;
            if best.is_none_or(|(_, c)| cost < c) {
                best = Some((hi, cost));
            }
        }
        let Some((hi, _)) = best else { continue };
        // 体力側からも、未使用の攻撃力の中でこの組が最良であることを確かめる。
        let s = healths[hi];
        let mut back: Option<(usize, f32)> = None;
        for (oi, oa) in attacks.iter().enumerate() {
            if used_attacks[oi] {
                continue;
            }
            let dx = s.bbox_cx - oa.bbox_cx;
            let dy = (s.cy - oa.cy).abs();
            if !(STAT_BADGE_DX_1080 * 0.85 * k..=STAT_BADGE_DX_1080 * 1.5 * k).contains(&dx)
                || dy > STAT_BADGE_DY_MAX_1080 * k
            {
                continue;
            }
            let cost = (dx - STAT_BADGE_DX_1080 * k).abs() + dy * 3.0;
            if back.is_none_or(|(_, c)| cost < c) {
                back = Some((oi, cost));
            }
        }
        if back.map(|(oi, _)| oi) != Some(ai) {
            continue;
        }
        let rect = rect_from_pair(a, &s);
        // 広い間隔の組は、隣り合うカードの攻撃力と体力のバッジどうしを結んでいることがある。
        // 予測した枠の辺にカードの輪郭があるものだけを採る。
        if !box_has_edges(frame, &rect) {
            continue;
        }
        used_attacks[ai] = true;
        used_healths[hi] = true;
        pairs.push((*a, s, rect));
    }

    // 数字で分断された青い領域から、同じカードの候補が複数できることがある。
    // 採用済みの矩形と大きく重なる候補は除外する。
    pairs.sort_by(|a, b| a.2.x0.total_cmp(&b.2.x0));
    let mut slots: Vec<Slot> = Vec::new();
    for (a, s, rect) in pairs {
        let area = rect.width() * rect.height();
        let overlaps = slots.iter().any(|o: &Slot| {
            let ox = (o.rect.x1.min(rect.x1) - o.rect.x0.max(rect.x0)).max(0.0);
            let oy = (o.rect.y1.min(rect.y1) - o.rect.y0.max(rect.y0)).max(0.0);
            ox * oy > 0.5 * area
        });
        if overlaps {
            continue;
        }
        let side = if rect.y0 + rect.height() / 2.0 > h * 0.5 {
            Side::Me
        } else {
            Side::Enemy
        };
        slots.push(Slot {
            side,
            index: 0,
            rect,
            attack: a,
            health: s,
        });
    }

    slots.sort_by(|a, b| {
        a.side
            .name()
            .cmp(b.side.name())
            .then(a.rect.x0.total_cmp(&b.rect.x0))
    });
    let mut next = [0usize; 2];
    for slot in &mut slots {
        let i = match slot.side {
            Side::Me => 1,
            Side::Enemy => 0,
        };
        slot.index = next[i];
        next[i] += 1;
    }
    slots
}

/// 検出したアミュレットの位置。自分側／相手側、その側のアミュレットの中での左からの番号、表示領域を保持する。
///
/// 番号は検出した並びのもので、ラベルの `index` とは違うことがある（正解との対応は矩形でする）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Amulet {
    pub side: Side,
    pub index: usize,
    pub rect: Rect,
}

// 盤面のカードの格子。1080pでの値。x0 は幅の左端、pitch は隣の列との間隔。
const SLOT_GRID_X0: f32 = 93.0;
const SLOT_GRID_PITCH: f32 = 112.05;
const SLOT_GRID_W: f32 = 169.7;
const SLOT_GRID_H: f32 = 241.7;
/// 上段（相手）と下段（自分）のカードの上端。1080pでの値。
const BAND_ENEMY_Y0: f32 = 227.6;
const BAND_ME_Y0: f32 = 479.3;

/// アミュレットの有無を測る手がかり。
///
/// 攻撃力と体力のバッジが無いので、格子の候補の四辺に、カードの輪郭とみなせる色の段差がそろっているかを見る。
/// 段差の位置が行・列の間でそろうほど、そこにカードの枠がある。
#[derive(Clone, Copy, Debug, Default)]
struct AmuletScore {
    total: usize,
    left: usize,
    right: usize,
    variance: f32,
}

/// 段差の位置のうち、中央値から `tolerance` px以内のものの数。
fn agree_count(positions: &mut [f32], tolerance: f32) -> usize {
    if positions.len() < 3 {
        return 0;
    }
    positions.sort_by(f32::total_cmp);
    let median = positions[positions.len() / 2];
    positions
        .iter()
        .filter(|p| (*p - median).abs() <= tolerance)
        .count()
}

/// イラストの内側のRGBごとの標準偏差の平均。
fn inner_variance(frame: &RgbaImage, rect: &Rect) -> f32 {
    let (w, h) = (rect.width(), rect.height());
    let x0 = (rect.x0 + 0.15 * w).max(0.0) as u32;
    let x1 = (rect.x0 + 0.85 * w).min(frame.width() as f32) as u32;
    let y0 = (rect.y0 + 0.10 * h).max(0.0) as u32;
    let y1 = (rect.y0 + 0.60 * h).min(frame.height() as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    let mut sum = [0f64; 3];
    let mut sum2 = [0f64; 3];
    let mut n = 0f64;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = frame.get_pixel(x, y);
            for c in 0..3 {
                let v = f64::from(p[c]);
                sum[c] += v;
                sum2[c] += v * v;
            }
            n += 1.0;
        }
    }
    let mut total = 0.0;
    for c in 0..3 {
        let mean = sum[c] / n;
        total += (sum2[c] / n - mean * mean).max(0.0).sqrt();
    }
    (total / 3.0) as f32
}

/// アミュレットの枠を探すときの、隣接画素の色差の下限。
/// フォロワーの枠の補正より緩くする。
/// アミュレットの枠は絵と明るさが近く、段差が小さい。
const AMULET_STEP_MIN: f32 = 40.0;

/// 行 `y` の範囲 `[lo, hi]` で、隣接画素の色差が最大のxと、その色差。
fn amulet_step_x(frame: &RgbaImage, y: f32, lo: f32, hi: f32) -> Option<(f32, f32)> {
    let w = frame.width() as i32;
    let yi = (y as i32).clamp(0, frame.height() as i32 - 1) as u32;
    let a = (lo as i32).clamp(1, w - 1) as u32;
    let b = (hi as i32).clamp(1, w - 1) as u32;
    if b <= a {
        return None;
    }
    let stride = frame.width() as usize;
    let raw = frame.as_raw();
    let mut best: Option<(f32, f32)> = None;
    for x in a..b {
        let i = (yi as usize * stride + x as usize) * 4;
        let d = (0..3)
            .map(|k| (f32::from(raw[i + k]) - f32::from(raw[i - 4 + k])).abs())
            .fold(0.0f32, f32::max);
        if d < AMULET_STEP_MIN {
            continue;
        }
        if best.is_none_or(|(_, bd)| d > bd) {
            best = Some((x as f32, d));
        }
    }
    best
}

/// 列 `x` の範囲 `[lo, hi]` で、隣接画素の色差が最大のyと、その色差。
fn amulet_step_y(frame: &RgbaImage, x: f32, lo: f32, hi: f32) -> Option<(f32, f32)> {
    let h = frame.height() as i32;
    let xi = (x as i32).clamp(0, frame.width() as i32 - 1) as u32;
    let a = (lo as i32).clamp(1, h - 1) as u32;
    let b = (hi as i32).clamp(1, h - 1) as u32;
    if b <= a {
        return None;
    }
    let stride = frame.width() as usize;
    let raw = frame.as_raw();
    let mut best: Option<(f32, f32)> = None;
    for y in a..b {
        let i = (y as usize * stride + xi as usize) * 4;
        let d = (0..3)
            .map(|k| (f32::from(raw[i + k]) - f32::from(raw[i - stride * 4 + k])).abs())
            .fold(0.0f32, f32::max);
        if d < AMULET_STEP_MIN {
            continue;
        }
        if best.is_none_or(|(_, bd)| d > bd) {
            best = Some((y as f32, d));
        }
    }
    best
}

/// 格子の候補にアミュレットの枠があるかを測る。
fn amulet_score(frame: &RgbaImage, rect: &Rect) -> AmuletScore {
    let (w, h) = (rect.width(), rect.height());
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut top = Vec::new();
    let mut bottom = Vec::new();
    for i in 0..11 {
        let y = rect.y0 + (0.25 + 0.05 * i as f32) * h;
        if let Some((x, _)) = amulet_step_x(frame, y, rect.x0 - 0.10 * w, rect.x0 + 0.06 * w) {
            left.push(x);
        }
        if let Some((x, _)) = amulet_step_x(frame, y, rect.x1 - 0.06 * w, rect.x1 + 0.10 * w) {
            right.push(x);
        }
    }
    for i in 0..7 {
        let x = rect.x0 + (0.30 + 0.05 * i as f32) * w;
        if let Some((y, _)) = amulet_step_y(frame, x, rect.y0 - 0.06 * h, rect.y0 + 0.06 * h) {
            top.push(y);
        }
        let x = rect.x0 + (0.12 + 0.12 * i as f32) * w;
        if let Some((y, _)) = amulet_step_y(frame, x, rect.y1 - 0.10 * h, rect.y1 + 0.04 * h) {
            bottom.push(y);
        }
    }
    let left_n = agree_count(&mut left, 3.0);
    let right_n = agree_count(&mut right, 3.0);
    // 上端のアーチと下端の飾りは、列によって高さが数pxから十数px変わる。
    // 位置のそろいではなく、段差が見つかった列の数を使う。
    let top_n = top.len();
    let bottom_n = bottom.len();
    AmuletScore {
        total: left_n + right_n + top_n + bottom_n,
        left: left_n,
        right: right_n,
        variance: inner_variance(frame, rect),
    }
}

/// 格子の候補の四辺にカードの枠があるか。
///
/// 攻撃力と体力のバッジが無いアミュレットの有無を、格子の位置で測る。
/// 誤検出を出さない側に寄せ、左右の段差がそろい、絵の内側に色の変化がある候補だけを採る。
fn looks_like_amulet(score: &AmuletScore) -> bool {
    score.total >= 21 && score.left >= 6 && score.right >= 6 && score.variance >= 42.0
}

fn rects_overlap(a: &Rect, b: &Rect) -> bool {
    let ox = (a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0);
    let oy = (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0);
    let inter = ox * oy;
    let area = a.width() * a.height();
    inter > 0.15 * area
}

/// 中心から外へ向かって、明るい内側から暗い外側へ落ちる位置。カードの枠の外側を探す。
fn outer_edge(values: &[f32]) -> Option<usize> {
    let n = values.len();
    for i in (8..n).rev() {
        let low = values[i..n.min(i + 5)].iter().sum::<f32>() / (n.min(i + 5) - i) as f32;
        if values[i] < values[i - 1] - 22.0
            && values[i] < values[i - 8] - 40.0
            && low < values[i - 8] - 28.0
        {
            return Some(i);
        }
    }
    None
}

/// 候補の枠の実際の幅。左右の枠の外側の位置の中央値から求める。
///
/// 大きく表示されたカード（プレイされたカードの表示）は、格子の枠より広い。
fn measured_width(frame: &RgbaImage, rect: &Rect) -> Option<f32> {
    let w = frame.width() as i32;
    let h = frame.height() as i32;
    let half = (0.75 * rect.width()) as i32;
    let mut lefts = Vec::new();
    let mut rights = Vec::new();
    for i in 0..7 {
        let y = (rect.y0 + (0.2 + 0.1 * i as f32) * rect.height()) as i32;
        if !(0..h).contains(&y) {
            continue;
        }
        let cx = f32::midpoint(rect.x0, rect.x1) as i32;
        let a = (cx - half).max(0) as usize;
        let b = (cx + half).min(w) as usize;
        let mut row = Vec::with_capacity(b - a);
        for x in a..b {
            let p = frame.get_pixel(x as u32, y as u32);
            row.push(0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2]));
        }
        let mid = (cx as usize).saturating_sub(a);
        if mid < row.len() && mid > 8 {
            let rightward = &row[mid..];
            if let Some(i) = outer_edge(rightward) {
                rights.push(a as f32 + mid as f32 + i as f32);
            }
            let leftward: Vec<f32> = row[..=mid].iter().rev().copied().collect();
            if let Some(i) = outer_edge(&leftward) {
                lefts.push(a as f32 + mid as f32 - i as f32);
            }
        }
    }
    if lefts.len() < 3 || rights.len() < 3 {
        return None;
    }
    lefts.sort_by(f32::total_cmp);
    rights.sort_by(f32::total_cmp);
    Some(rights[rights.len() / 2] - lefts[lefts.len() / 2])
}

/// 体力のバッジの位置の濃い赤の割合。
///
/// 攻撃力と体力のバッジがUIや枠とつながって [`find_stat_badges`] に出ないフォロワーを、絵の色と区別して見つける。
/// 体力のバッジの内側の濃い赤は、アミュレットの絵にはほとんど出ない。
fn red_fraction_near(frame: &RgbaImage, rect: &Rect) -> f32 {
    let (w, h) = (rect.width(), rect.height());
    let px = rect.x0 + HEALTH_CX * w;
    let py = rect.y0 + HEALTH_CY * h;
    let x0 = (px - 0.10 * w).max(0.0) as u32;
    let x1 = (px + 0.10 * w).min(frame.width() as f32) as u32;
    let y0 = (py - 0.18 * h).max(0.0) as u32;
    let y1 = (py + 0.18 * h).min(frame.height() as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    let mut hit = 0usize;
    let mut all = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            all += 1;
            if is_health_badge_red(&frame.get_pixel(x, y).0) {
                hit += 1;
            }
        }
    }
    if all == 0 {
        0.0
    } else {
        hit as f32 / all as f32
    }
}

/// 盤面のアミュレットの位置を検出する。
///
/// フォロワーは攻撃力と体力のバッジの組で検出するが、アミュレットには攻撃力と体力のバッジが無い。
/// 盤面のカードは枚数に応じて中央寄せで並ぶので、その格子（[`SLOT_GRID_X0`] など）の候補を走査し、四辺の枠の段差がそろったものをアミュレットとする。
/// 攻撃力と体力のバッジの組で見つかったフォロワーの枠は除く。
/// 結果は自分側／相手側に分け、それぞれ左から順に番号を付ける。
/// 番号はフォロワーとは別に数える。
fn amulets_from_stat_badges(
    frame: &RgbaImage,
    followers: &[Slot],
    attacks: &[StatBadge],
    healths: &[StatBadge],
) -> Vec<Amulet> {
    let k = frame.height() as f32 / 1080.0;
    let mut out: Vec<Amulet> = Vec::new();
    for (side, band_y0) in [(Side::Enemy, BAND_ENEMY_Y0), (Side::Me, BAND_ME_Y0)] {
        for m in 3..=11 {
            let x0 = (SLOT_GRID_X0 + SLOT_GRID_PITCH * m as f32) * k;
            let rect = Rect {
                x0,
                y0: band_y0 * k,
                x1: x0 + SLOT_GRID_W * k,
                y1: (band_y0 + SLOT_GRID_H) * k,
            };
            if followers.iter().any(|s| rects_overlap(&s.rect, &rect)) {
                continue;
            }
            // 攻撃力と体力のバッジの組が、本来の位置と間隔でそろっていれば、フォロワーの枠（攻撃力と体力のバッジの色や大きさが変わって `find_slots` に出なかったもの）とみなす。
            // 2つの数値のバッジの中点と間隔で見るので、絵の同系色が1つ混ざっても組にならない。
            let stat_badge_mid_x = rect.x0 + f32::midpoint(ATTACK_CX, HEALTH_CX) * rect.width();
            let stat_badge_mid_y = rect.y0 + f32::midpoint(ATTACK_CY, HEALTH_CY) * rect.height();
            let has_stat_badge_pair = attacks.iter().any(|a| {
                healths.iter().any(|h| {
                    let dx = h.bbox_cx - a.bbox_cx;
                    let dy = (h.cy - a.cy).abs();
                    let mid_x = f32::midpoint(a.bbox_cx, h.bbox_cx);
                    let mid_y = f32::midpoint(a.cy, h.cy);
                    (0.70 * STAT_BADGE_DX_1080 * k..=1.15 * STAT_BADGE_DX_1080 * k).contains(&dx)
                        && dy <= 0.08 * rect.height()
                        && (mid_x - stat_badge_mid_x).abs() <= 0.10 * rect.width()
                        && (mid_y - stat_badge_mid_y).abs() <= 0.12 * rect.height()
                })
            });
            if has_stat_badge_pair {
                continue;
            }
            // 攻撃力と体力のバッジの色が変わったフォロワーは組にならない。
            // 本来の位置にある数値のバッジ1つでも除く。
            // 位置の許容は、拡大された枠でも数値のバッジの中心が入る幅にする。
            // 絵の同系色を数値のバッジと取り違えないよう、数値のバッジの形を満たすものだけを見る。
            let has_stat_badge = attacks.iter().any(|a| {
                is_stat_badge(a, k)
                    && (a.bbox_cx - (rect.x0 + ATTACK_CX * rect.width())).abs()
                        <= 0.18 * rect.width()
                    && (a.cy - (rect.y0 + ATTACK_CY * rect.height())).abs() <= 0.15 * rect.height()
            }) || healths.iter().any(|h| {
                is_stat_badge(h, k)
                    && (h.bbox_cx - (rect.x0 + HEALTH_CX * rect.width())).abs()
                        <= 0.18 * rect.width()
                    && (h.cy - (rect.y0 + HEALTH_CY * rect.height())).abs() <= 0.15 * rect.height()
            }) || red_fraction_near(frame, &rect) > 0.11;
            if has_stat_badge {
                continue;
            }
            // プレイされたカードの表示は、盤面の枠より大きく描かれる。盤面のカードではない。
            if measured_width(frame, &rect).is_some_and(|w| w > 1.15 * rect.width()) {
                continue;
            }
            let score = amulet_score(frame, &rect);
            if looks_like_amulet(&score) {
                out.push(Amulet {
                    side,
                    index: 0,
                    rect,
                });
            }
        }
    }
    out.sort_by(|a, b| {
        a.side
            .name()
            .cmp(b.side.name())
            .then(a.rect.x0.total_cmp(&b.rect.x0))
    });
    let mut next = [0usize; 2];
    for amulet in &mut out {
        let i = match amulet.side {
            Side::Me => 1,
            Side::Enemy => 0,
        };
        amulet.index = next[i];
        next[i] += 1;
    }
    out
}

/// 1回の走査で得た盤面の検出結果。
#[derive(Clone, Debug)]
pub struct BoardScan {
    /// フォロワーの位置。[`find_slots`] と同じ。
    pub slots: Vec<Slot>,
    /// アミュレットの位置。
    pub amulets: Vec<Amulet>,
    /// 検出した攻撃力のバッジ。
    pub attacks: Vec<StatBadge>,
    /// 検出した体力のバッジ。
    pub healths: Vec<StatBadge>,
}

/// 攻撃力と体力のバッジを1回検出し、フォロワーとアミュレットの位置をまとめて返す。
pub fn scan_board(frame: &RgbaImage) -> BoardScan {
    let (attacks, healths) = find_stat_badges(frame);
    let slots = slots_from_stat_badges(frame, &attacks, &healths);
    let amulets = amulets_from_stat_badges(frame, &slots, &attacks, &healths);
    BoardScan {
        slots,
        amulets,
        attacks,
        healths,
    }
}

/// 正規化した座標が、イラスト領域に内接する楕円内にあるか。
fn in_art_oval(fu: f32, fv: f32) -> bool {
    let du = (fu - 0.5) / 0.5;
    let dv = (fv - 0.5) / 0.5;
    du * du + dv * dv <= 1.0
}

/// イラスト領域のうち、特徴抽出に使うセルを指定するマスク。
///
/// カード周辺の光や効果の表示が、絵の照合に使うセルへ重なることがある。
/// 色によってマスクを切り替えず、位置で使用するセルを決める。
/// [`Mask::Rect`] は絵の外周の帯を除く。
/// すべての効果表示を除去できるとは限らない。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mask {
    /// イラスト領域に内接する楕円を使う。
    Full,
    /// [`Mask::Full`] の楕円を中心に向かって `radius` 倍に縮小する。1.0なら同じ範囲。
    Ellipse(f32),
    /// イラスト領域の各辺から、幅または高さの `inset` 倍だけ内側の矩形を使う。
    /// 楕円による切り取りは行わず、矩形の角も特徴抽出に含める。
    Rect(f32),
}

impl Mask {
    /// [`Mask::Full`] の楕円を0.72倍に縮小したマスク。
    pub const RIM: Mask = Mask::Ellipse(0.72);

    pub fn name(self) -> String {
        match self {
            Mask::Full => "full".to_string(),
            Mask::Ellipse(r) => format!("ellipse:{r:.2}"),
            Mask::Rect(i) => format!("rect:{i:.2}"),
        }
    }

    /// `full`・`oval`・`rim`・`ellipse:F`・`rect:I` をマスク指定として解釈する。
    pub fn parse(s: &str) -> Result<Mask, String> {
        match s.trim() {
            "full" | "oval" => return Ok(Mask::Full),
            "rim" => return Ok(Mask::RIM),
            _ => {}
        }
        if let Some(v) = s.trim().strip_prefix("ellipse:") {
            let r: f32 = v
                .parse()
                .map_err(|_| format!("bad ellipse radius in mask '{s}'"))?;
            if !(0.1..=1.0).contains(&r) {
                return Err(format!("ellipse radius must be in 0.1..=1.0: '{s}'"));
            }
            return Ok(Mask::Ellipse(r));
        }
        if let Some(v) = s.trim().strip_prefix("rect:") {
            let i: f32 = v.parse().map_err(|_| format!("bad inset in mask '{s}'"))?;
            if !(0.0..=0.4).contains(&i) {
                return Err(format!("rect inset must be in 0.0..=0.4: '{s}'"));
            }
            return Ok(Mask::Rect(i));
        }
        Err(format!(
            "unknown mask '{s}' (want full, rim, ellipse:F or rect:I)"
        ))
    }

    /// 保存用のマスクのパラメータ。
    /// 楕円の縮小率または矩形の切り取り率を返す。
    /// [`Mask::Full`] は0。
    /// インデックスの読み込み時に同じ特徴抽出条件を復元するために使う。
    pub fn param(self) -> f32 {
        match self {
            Mask::Full => 0.0,
            Mask::Ellipse(r) => r,
            Mask::Rect(i) => i,
        }
    }

    /// イラスト領域内の相対座標 `(fu, fv)` を特徴抽出に使うか。
    pub fn used(self, fu: f32, fv: f32) -> bool {
        match self {
            Mask::Full => in_art_oval(fu, fv),
            Mask::Ellipse(radius) => {
                if !in_art_oval(fu, fv) {
                    return false;
                }
                let du = (fu - 0.5) / 0.5;
                let dv = (fv - 0.5) / 0.5;
                du * du + dv * dv <= radius * radius
            }
            Mask::Rect(inset) => {
                (inset..=1.0 - inset).contains(&fu) && (inset..=1.0 - inset).contains(&fv)
            }
        }
    }
}

/// 公式カード画像から表示テンプレートを合成するときの配置方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mapping {
    /// 公式カード画像全体を表示領域の `scale` 倍に拡大縮小し、下辺の中点を合わせる。
    Card,
    /// [`OFFICIAL_ART`] から切り出した範囲を、盤面の [`ART_AREA`] に合わせる。
    /// 切り出す範囲の幅と高さは元の領域の `scale` 倍で、中心は `LookSpec::center` が指定する。
    Art,
}

impl Mapping {
    pub fn name(self) -> &'static str {
        match self {
            Mapping::Card => "card",
            Mapping::Art => "art",
        }
    }
}

/// 表示テンプレートの配置方法・倍率・切り出し位置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookSpec {
    pub mapping: Mapping,
    /// [`Mapping::Card`] では表示領域に対する画像の倍率。
    /// [`Mapping::Art`] では元のイラスト領域に対する切り出し範囲の比率。
    pub scale: f32,
    /// 切り出し範囲の中心。[`Mapping::Art`] の場合だけ使い、元のイラスト領域に対する相対座標で指定する。
    pub center: (f32, f32),
}

impl LookSpec {
    pub fn label(&self) -> String {
        match self.mapping {
            Mapping::Card => format!("card x{:.2}", self.scale),
            Mapping::Art => format!(
                "art x{:.2} c{:.2},{:.2}",
                self.scale, self.center.0, self.center.1
            ),
        }
    }

    /// 表示領域内の相対座標 `(u, v)` を、公式カード画像のピクセル座標へ変換する。
    pub fn official_point(
        &self,
        u: f32,
        v: f32,
        official_w: f32,
        official_h: f32,
    ) -> Option<(f32, f32)> {
        match self.mapping {
            Mapping::Art => {
                if u < ART_AREA.x0 || u > ART_AREA.x1 || v < ART_AREA.y0 || v > ART_AREA.y1 {
                    return None;
                }
                let fu = (u - ART_AREA.x0) / ART_AREA.width();
                let fv = (v - ART_AREA.y0) / ART_AREA.height();
                // `center` を中心に、元のイラスト領域の幅と高さを `scale` 倍した範囲を切り出す。
                let (acx, acy) = (
                    (OFFICIAL_ART.x0 + self.center.0 * OFFICIAL_ART.width()) * official_w,
                    (OFFICIAL_ART.y0 + self.center.1 * OFFICIAL_ART.height()) * official_h,
                );
                let vis_w = OFFICIAL_ART.width() * official_w * self.scale;
                let vis_h = OFFICIAL_ART.height() * official_h * self.scale;
                Some((acx + (fu - 0.5) * vis_w, acy + (fv - 0.5) * vis_h))
            }
            Mapping::Card => {
                // 画像全体を表示領域の `scale` 倍に拡大縮小し、下辺の中点を合わせる。
                let x = 0.5 + (u - 0.5) / self.scale;
                let y = 1.0 + (v - 1.0) / self.scale;
                if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                    return None;
                }
                Some((x * official_w, y * official_h))
            }
        }
    }
}

/// カード画像が通常版か進化後か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Normal,
    Evolved,
}

impl Look {
    pub fn name(self) -> &'static str {
        match self {
            Look::Normal => "normal",
            Look::Evolved => "evolved",
        }
    }

    pub fn parse(s: &str) -> Option<Look> {
        match s {
            "normal" | "base" => Some(Look::Normal),
            "evolved" | "evo" => Some(Look::Evolved),
            _ => None,
        }
    }
}

/// 盤面画像のイラスト領域からチャネルごとに正規化したOKLabの特徴ベクトルを作る。
pub fn slot_feature(frame: &RgbaImage, rect: &Rect, mask: Mask) -> Vec<f32> {
    let art = Rect {
        x0: rect.x0 + ART_AREA.x0 * rect.width(),
        y0: rect.y0 + ART_AREA.y0 * rect.height(),
        x1: rect.x0 + ART_AREA.x1 * rect.width(),
        y1: rect.y0 + ART_AREA.y1 * rect.height(),
    };
    let used = move |fu: f32, fv: f32| mask.used(fu, fv);
    crate::art::extract_masked_feature(frame, art, FEAT_W, FEAT_H, used)
}

/// 公式カード画像を `spec` に従って配置し、照合用の特徴ベクトルを作る。
pub fn template_feature(official: &RgbaImage, spec: &LookSpec, mask: Mask) -> Option<Vec<f32>> {
    let (ow, oh) = (official.width() as f32, official.height() as f32);
    let (iw, ih) = official.dimensions();
    let raw = official.as_raw();
    let mut feat = vec![0.0f32; FEAT_W * FEAT_H * 3];
    let mut used = vec![false; FEAT_W * FEAT_H];
    let mut count = 0usize;
    for ty in 0..FEAT_H {
        for tx in 0..FEAT_W {
            let fu = (tx as f32 + 0.5) / FEAT_W as f32;
            let fv = (ty as f32 + 0.5) / FEAT_H as f32;
            if !mask.used(fu, fv) {
                continue;
            }
            let u = ART_AREA.x0 + fu * ART_AREA.width();
            let v = ART_AREA.y0 + fv * ART_AREA.height();
            let Some((ox, oy)) = spec.official_point(u, v, ow, oh) else {
                continue;
            };
            let (r, g, b) = crate::art::sample_bilinear(raw, iw, ih, ox, oy);
            let (l, a, bb) = crate::art::srgb_to_oklab(r, g, b);
            let idx = (ty * FEAT_W + tx) * 3;
            feat[idx] = l;
            feat[idx + 1] = a;
            feat[idx + 2] = bb;
            used[ty * FEAT_W + tx] = true;
            count += 1;
        }
    }
    let cells = (0..FEAT_H)
        .flat_map(|ty| (0..FEAT_W).map(move |tx| (tx, ty)))
        .filter(|&(tx, ty)| {
            mask.used(
                (tx as f32 + 0.5) / FEAT_W as f32,
                (ty as f32 + 0.5) / FEAT_H as f32,
            )
        })
        .count();
    if count < cells * 3 / 4 {
        return None;
    }
    let _ = in_art_oval;
    crate::art::normalize_used(&mut feat, &used);
    Some(feat)
}

/// カードID・画像の種類・配置条件に対応する表示テンプレートの特徴。
#[derive(Clone, Debug, PartialEq)]
pub struct BoardTemplate {
    pub card_id: u32,
    pub look: Look,
    pub spec: LookSpec,
    pub feat: Vec<f32>,
}

/// カード画像と配置条件ごとの表示テンプレートを保持するインデックス。
#[derive(Clone, Debug, PartialEq)]
pub struct BoardIndex {
    pub fetched_at: String,
    pub specs: Vec<LookSpec>,
    pub templates: Vec<BoardTemplate>,
    /// テンプレートと認識対象画像の両方に適用するマスク。
    pub mask: Mask,
}

/// インデックスに登録する配置条件。指定された倍率ごとに画像全体とイラスト領域の配置を作る。
pub fn look_specs(scales: &[f32], centers: &[(f32, f32)]) -> Vec<LookSpec> {
    let mut out = Vec::new();
    for &scale in scales {
        for &center in centers {
            out.push(LookSpec {
                mapping: Mapping::Art,
                scale,
                center,
            });
        }
    }
    out
}

/// カードの公式画像の見た目（通常・進化・スタイル・再録）を、画像のハッシュとともに返す。
///
/// 同じカード定義でも、名前と絵が違うスタイルと、絵が違う再録を別の見た目として並べる。
pub fn card_looks(
    catalog: &cardsim_data::CardCatalog,
    meta: &cardsim_data::CardMeta,
) -> Vec<(Look, String)> {
    let mut looks: Vec<(Look, String)> = Vec::new();
    if !meta.image_hash.is_empty() {
        looks.push((Look::Normal, meta.image_hash.clone()));
    }
    if let Some(h) = &meta.evo_image_hash
        && !h.is_empty()
    {
        looks.push((Look::Evolved, h.clone()));
    }
    for s in &meta.styles {
        if !s.image_hash.is_empty() {
            looks.push((Look::Normal, s.image_hash.clone()));
        }
        if let Some(h) = &s.evo_image_hash
            && !h.is_empty()
        {
            looks.push((Look::Evolved, h.clone()));
        }
    }
    // 再録の絵も同じカード定義の見た目として登録する。原書の絵は上で足した。
    for &print in catalog.printings_of(meta.def.id) {
        let Some(printing) = catalog.printing(print) else {
            continue;
        };
        if print.0 == meta.def.id.raw() {
            continue;
        }
        if !printing.image_hash.is_empty() {
            looks.push((Look::Normal, printing.image_hash.clone()));
        }
        if let Some(h) = &printing.evo_image_hash
            && !h.is_empty()
        {
            looks.push((Look::Evolved, h.clone()));
        }
    }
    looks
}

impl BoardIndex {
    /// 既定の下限は既定の切り方とマスクの索引で測った値なので、ほかの索引には当てない。
    /// マージンは索引の切り方で変わり、古い索引に当てると誤ったカードIDを出す。
    pub fn check_default_gate(&self) -> Result<(), String> {
        if self.mask == DEFAULT_LOOK_MASK
            && self.specs == look_specs(&DEFAULT_LOOK_SCALES, &DEFAULT_LOOK_CENTERS)
        {
            return Ok(());
        }
        Err(
            "the board index was not built with the default looks, so the default gate does not apply: rebuild it with `board-index` or pass --board-gate"
                .to_string(),
        )
    }

    /// カタログの各画像と `specs` の組み合わせから表示テンプレートを作る。
    /// 登録順はカタログ順、各カードの画像順、配置条件の順で決まる。
    ///
    /// `include_all` が false ならローテーション対象とトークンだけを含む。
    /// trueならローテーション対象外のカードも含む。
    pub fn build(
        catalog: &cardsim_data::CardCatalog,
        images_dir: &std::path::Path,
        scales: &[f32],
        centers: &[(f32, f32)],
        mask: Mask,
        include_all: bool,
    ) -> Self {
        let fetched_at = catalog.fetched_at().unwrap_or_default().to_string();
        let specs = look_specs(scales, centers);
        let mut templates = Vec::new();
        for meta in catalog.iter() {
            if !include_all && !meta.rotation && !meta.is_token {
                continue;
            }
            for (look, hash) in card_looks(catalog, meta) {
                let path = images_dir.join(format!("{hash}.png"));
                let Ok(img) = image::open(&path) else {
                    continue;
                };
                let rgba = img.into_rgba8();
                for spec in &specs {
                    if let Some(feat) = template_feature(&rgba, spec, mask) {
                        templates.push(BoardTemplate {
                            card_id: meta.def.id.raw(),
                            look,
                            spec: *spec,
                            feat,
                        });
                    }
                }
            }
        }
        BoardIndex {
            fetched_at,
            specs,
            templates,
            mask,
        }
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = Vec::with_capacity(self.templates.len() * 160);
        out.extend_from_slice(b"SVBRD");
        out.extend_from_slice(&3u32.to_le_bytes());
        out.push(match self.mask {
            Mask::Full => 0,
            Mask::Ellipse(_) => 1,
            Mask::Rect(_) => 2,
        });
        out.extend_from_slice(&self.mask.param().to_le_bytes());
        let ts = self.fetched_at.as_bytes();
        out.extend_from_slice(&(ts.len() as u32).to_le_bytes());
        out.extend_from_slice(ts);
        out.extend_from_slice(&(self.specs.len() as u32).to_le_bytes());
        for spec in &self.specs {
            out.push(match spec.mapping {
                Mapping::Card => 0,
                Mapping::Art => 1,
            });
            out.extend_from_slice(&spec.scale.to_le_bytes());
            out.extend_from_slice(&spec.center.0.to_le_bytes());
            out.extend_from_slice(&spec.center.1.to_le_bytes());
        }
        out.extend_from_slice(&(FEAT_W as u32).to_le_bytes());
        out.extend_from_slice(&(FEAT_H as u32).to_le_bytes());
        out.extend_from_slice(&(self.templates.len() as u32).to_le_bytes());
        for t in &self.templates {
            out.extend_from_slice(&t.card_id.to_le_bytes());
            out.push(match t.look {
                Look::Normal => 0,
                Look::Evolved => 1,
            });
            let spec_idx = self.specs.iter().position(|s| *s == t.spec).unwrap_or(0) as u32;
            out.extend_from_slice(&spec_idx.to_le_bytes());
            for &f in &t.feat {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        std::fs::write(path, out)
    }

    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let bytes =
            std::fs::read(path).map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
        let mut pos = 0usize;
        let take = |n: usize, pos: &mut usize| -> Result<&[u8], String> {
            if *pos + n > bytes.len() {
                return Err(format!("truncated index '{}'", path.display()));
            }
            let s = &bytes[*pos..*pos + n];
            *pos += n;
            Ok(s)
        };
        if take(5, &mut pos)? != b"SVBRD" {
            return Err(format!("invalid magic in '{}'", path.display()));
        }
        let version = u32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap());
        if version != 2 && version != 3 {
            return Err(format!("unsupported index version {version}"));
        }
        let mask = {
            let kind = take(1, &mut pos)?[0];
            // 版2では種類番号からマスクを復元する。版3では楕円の縮小率または矩形の切り取り率も読み込む。
            let param = if version >= 3 {
                f32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap())
            } else {
                match kind {
                    1 => 0.72,
                    _ => 0.0,
                }
            };
            match kind {
                0 => Mask::Full,
                1 => Mask::Ellipse(param),
                2 => Mask::Rect(param),
                other => return Err(format!("unknown mask kind {other}")),
            }
        };
        let ts_len = u32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap()) as usize;
        let fetched_at = String::from_utf8_lossy(take(ts_len, &mut pos)?).into_owned();
        let spec_count = u32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap()) as usize;
        let mut specs = Vec::with_capacity(spec_count);
        for _ in 0..spec_count {
            let m = take(1, &mut pos)?[0];
            let scale = f32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap());
            let cx = f32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap());
            let cy = f32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap());
            specs.push(LookSpec {
                mapping: if m == 0 { Mapping::Card } else { Mapping::Art },
                scale,
                center: (cx, cy),
            });
        }
        let tw = u32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap()) as usize;
        let th = u32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap()) as usize;
        if tw != FEAT_W || th != FEAT_H {
            return Err(format!(
                "feature size mismatch: index {tw}x{th}, expected {FEAT_W}x{FEAT_H}"
            ));
        }
        let count = u32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap()) as usize;
        let mut templates = Vec::with_capacity(count);
        for _ in 0..count {
            let card_id = u32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap());
            let look = if take(1, &mut pos)?[0] == 0 {
                Look::Normal
            } else {
                Look::Evolved
            };
            let spec_idx = u32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap()) as usize;
            if spec_idx >= specs.len() {
                return Err("template references a missing spec".to_string());
            }
            let mut feat = vec![0.0f32; FEAT_W * FEAT_H * 3];
            for f in &mut feat {
                *f = f32::from_le_bytes(take(4, &mut pos)?.try_into().unwrap());
            }
            templates.push(BoardTemplate {
                card_id,
                look,
                spec: specs[spec_idx],
                feat,
            });
        }
        Ok(BoardIndex {
            fetched_at,
            specs,
            templates,
            mask,
        })
    }

    /// `spec` に一致するテンプレートとの二乗距離の最小値。カードIDごとに集計して距離順に返す。
    pub fn distances(
        &self,
        feat: &[f32],
        spec: &LookSpec,
        allowed: Option<&std::collections::HashSet<u32>>,
    ) -> Vec<(u32, f32)> {
        let mut best: std::collections::HashMap<u32, f32> = std::collections::HashMap::new();
        for t in &self.templates {
            if t.spec != *spec {
                continue;
            }
            if allowed.is_some_and(|a| !a.contains(&t.card_id)) {
                continue;
            }
            let d = crate::art::distance_sq(feat, &t.feat);
            let e = best.entry(t.card_id).or_insert(f32::INFINITY);
            if d < *e {
                *e = d;
            }
        }
        let mut out: Vec<(u32, f32)> = best.into_iter().collect();
        out.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        out
    }
}

/// 検出したフォロワーの位置・カードID・表示効果の認識結果。
#[derive(Clone, Debug, PartialEq)]
pub struct BoardSlotReading {
    pub side: Side,
    pub index: usize,
    pub rect: Rect,
    /// カードIDの判断。出すカードIDは `decision.card_id`、決まらなければ `None`。
    pub decision: crate::decide::CardDecision,
    /// カードフレームの色・縁の光・カードを包む球の認識結果。
    pub overlay: crate::overlay::SlotOverlay,
}

/// 検出済みのフォロワーの各表示領域をカード画像のテンプレートと照合する。
/// 最良候補と次点候補の距離差を `gate` と比較し、採用できるカードIDを返す。
/// `gate` に届かなかった枠は、`ncc` があれば候補を相関で並べ直して判定する（[`crate::decide::decide_card`]）。
/// `turn` はHUDから認識した手番。
/// `None` の場合は、縁の光が表す操作を判定しない。
/// `debug` があれば、各枠の帯の測定値をそこへ書く。
/// 出すかどうかは呼んだ側が決める。
pub fn read_board(
    frame: &RgbaImage,
    slots: &[Slot],
    index: &BoardIndex,
    allowed: Option<&std::collections::HashSet<u32>>,
    gate: f32,
    turn: Option<crate::hud::Turn>,
    ncc: Option<&crate::ncc::NccJudge>,
    mut debug: Option<&mut dyn std::io::Write>,
) -> Vec<BoardSlotReading> {
    let mut readings = Vec::with_capacity(slots.len());
    for slot in slots {
        // フレームと縁の光の探索範囲は攻撃力と体力のバッジから推定した矩形を基準にしている。
        // `refine_rect` で補正すると探索範囲がずれるため、補正前の矩形を使う。
        let rect = slot.rect;
        let writer = debug
            .as_mut()
            .map(|writer| &mut **writer as &mut dyn std::io::Write);
        let overlay =
            crate::overlay::read_overlay(frame, &slot.overlay_rect(), slot.side, turn, writer);
        let decision = crate::decide::decide_card(frame, &rect, index, allowed, gate, ncc);
        readings.push(BoardSlotReading {
            side: slot.side,
            index: slot.index,
            rect,
            decision,
            overlay,
        });
    }
    readings
}

/// スロットの矩形とラベルを `frame` のコピーに描く（デバッグの出力）。
pub fn overlay(frame: &RgbaImage, slots: &[Slot]) -> RgbaImage {
    let mut out = frame.clone();
    let (w, h) = out.dimensions();
    let color = |side: Side| match side {
        Side::Me => [0, 255, 0, 255],
        Side::Enemy => [255, 0, 255, 255],
    };
    for slot in slots {
        let c = color(slot.side);
        let r = slot.rect;
        let (x0, y0, x1, y1) = (
            r.x0.max(0.0) as u32,
            r.y0.max(0.0) as u32,
            (r.x1.max(0.0) as u32).min(w),
            (r.y1.max(0.0) as u32).min(h),
        );
        for x in x0..x1 {
            for y in [y0, y1.saturating_sub(1)] {
                if y < h {
                    out.put_pixel(x, y, image::Rgba(c));
                }
            }
        }
        for y in y0..y1 {
            for x in [x0, x1.saturating_sub(1)] {
                if x < w {
                    out.put_pixel(x, y, image::Rgba(c));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_from_pair_reproduces_the_measured_box() {
        // 攻撃力と体力のバッジの中心を実測した（自分のカード1）。
        let attack = StatBadge {
            cx: 774.0,
            cy: 672.0,
            bbox_cx: 774.0,
            bbox_cy: 672.0,
            w: 55.0,
            h: 74.0,
            area: 4000,
        };
        let health = StatBadge {
            cx: 913.0,
            cy: 676.0,
            bbox_cx: 913.0,
            bbox_cy: 676.0,
            w: 56.0,
            h: 70.0,
            area: 3900,
        };
        let r = rect_from_pair(&attack, &health);
        assert!((r.x0 - 764.9).abs() < 1.5, "x0={}", r.x0);
        assert!((r.x1 - 930.0).abs() < 1.5, "x1={}", r.x1);
        assert!((r.y0 - 480.0).abs() < 1.5, "y0={}", r.y0);
        assert!((r.width() / r.height() - SLOT_ASPECT).abs() < 1e-4);
    }

    #[test]
    fn the_pair_uses_the_bbox_x_and_the_centroid_y() {
        // 数字で数値のバッジが分断されると重心は横にずれる。外接矩形の中心は動かない。
        let attack = StatBadge {
            cx: 105.0,
            cy: 500.0,
            bbox_cx: 100.0,
            bbox_cy: 490.0,
            w: 55.0,
            h: 74.0,
            area: 4000,
        };
        let health = StatBadge {
            cx: 244.0,
            cy: 505.0,
            bbox_cx: 239.0,
            bbox_cy: 495.0,
            w: 55.0,
            h: 70.0,
            area: 3900,
        };
        let r = rect_from_pair(&attack, &health);
        let w = (239.0 - 100.0) / STAT_BADGE_SPAN;
        assert!((r.x0 - (100.0 - ATTACK_CX * w)).abs() < 1e-4, "x0={}", r.x0);
        assert!(
            (r.y0 - (500.0 - ATTACK_CY * (w / SLOT_ASPECT))).abs() < 1e-4,
            "y0={} (the centroid y, not the bbox y)",
            r.y0
        );
    }

    #[test]
    fn split_stat_badge_fragments_merge_but_a_wide_glow_does_not() {
        let fragment = |x: f32, w: f32, h: f32| StatBadge {
            cx: x,
            cy: 100.0,
            bbox_cx: x,
            bbox_cy: 100.0,
            w,
            h,
            area: (w * h * 0.6) as usize,
        };
        // 数字1つ分（10px以下）の隙間で分かれた数値のバッジは1つにまとまる。
        let mut split = vec![fragment(80.0, 20.0, 60.0), fragment(110.0, 22.0, 60.0)];
        merge_fragments(&mut split, 1.0);
        assert_eq!(
            split.len(),
            1,
            "the two fragments must become one stat badge"
        );
        assert!(
            (split[0].bbox_cx - 95.5).abs() < 0.5,
            "bbox_cx={}",
            split[0].bbox_cx
        );

        // 横に広い光を取り込むと数値のバッジの縦横比から外れる。まとめない。
        let mut wide = vec![fragment(15.0, 30.0, 60.0), fragment(60.0, 40.0, 60.0)];
        merge_fragments(&mut wide, 1.0);
        assert_eq!(wide.len(), 2, "a wide glow must not join the stat badge");
    }

    #[test]
    fn the_edge_check_accepts_a_card_and_rejects_a_shifted_box() {
        let mut frame = RgbaImage::new(320, 420);
        for y in 0..420u32 {
            for x in 0..320u32 {
                frame.put_pixel(x, y, image::Rgba([20, 20, 24, 255]));
            }
        }
        for y in 100..335u32 {
            for x in 100..266u32 {
                frame.put_pixel(x, y, image::Rgba([200, 180, 60, 255]));
            }
        }
        let card = Rect {
            x0: 100.0,
            y0: 100.0,
            x1: 266.0,
            y1: 335.0,
        };
        assert!(box_has_edges(&frame, &card));
        // 左へずらすと、予測した辺は背景の中にあり、段差が無い。
        let shifted = Rect { x0: 50.0, ..card };
        assert!(!box_has_edges(&frame, &shifted));
    }

    #[test]
    fn art_mapping_stays_inside_the_official_art_window() {
        let spec = LookSpec {
            mapping: Mapping::Art,
            scale: 1.0,
            center: (0.5, 0.5),
        };
        let p = spec
            .official_point(ART_AREA.x0, ART_AREA.y0, 530.0, 687.0)
            .unwrap();
        assert!((p.0 - OFFICIAL_ART.x0 * 530.0).abs() < 1e-3);
        let p = spec
            .official_point(ART_AREA.x1, ART_AREA.y1, 530.0, 687.0)
            .unwrap();
        assert!((p.0 - OFFICIAL_ART.x1 * 530.0).abs() < 1e-3);
        assert!(spec.official_point(0.0, 0.5, 530.0, 687.0).is_none());
    }

    #[test]
    fn card_mapping_scales_around_the_bottom_centre() {
        let spec = LookSpec {
            mapping: Mapping::Card,
            scale: 1.0,
            center: (0.5, 0.5),
        };
        let (x, y) = spec.official_point(0.5, 1.0, 530.0, 687.0).unwrap();
        assert!((x - 265.0).abs() < 1e-3);
        assert!((y - 687.0).abs() < 1e-3);
        let small = LookSpec {
            mapping: Mapping::Card,
            scale: 0.5,
            center: (0.5, 0.5),
        };
        assert!(small.official_point(0.05, 0.5, 530.0, 687.0).is_none());
    }

    #[test]
    fn the_oval_keeps_the_centre_and_drops_the_corners() {
        assert!(in_art_oval(0.5, 0.5));
        assert!(!in_art_oval(0.02, 0.02));
        assert!(!in_art_oval(0.98, 0.98));
    }

    #[test]
    fn the_default_specs_cover_the_measured_art_crops() {
        // 正解の付いた枠で測った切り方（倍率, 中心x, 中心y）。既定の格子がこの範囲を覆う。
        let measured = [
            (0.272, 0.622, 0.176),
            (0.704, 0.557, 0.457),
            (0.740, 0.552, 0.365),
            (0.548, 0.656, 0.413),
            (0.532, 0.657, 0.264),
            (0.408, 0.335, 0.346),
            (0.388, 0.433, 0.360),
            (0.500, 0.489, 0.345),
        ];
        // 測定値は小数3桁に丸めてあり、0.740と0.700の差は f32 で0.04をわずかに超える。
        let scale_tolerance = 0.04 + 1e-5;
        let specs = look_specs(&DEFAULT_LOOK_SCALES, &DEFAULT_LOOK_CENTERS);
        for &(scale, cx, cy) in &measured {
            let covered = specs.iter().any(|s| {
                (s.scale - scale).abs() <= scale_tolerance
                    && ((s.center.0 - cx).powi(2) + (s.center.1 - cy).powi(2)).sqrt() <= 0.07
            });
            assert!(
                covered,
                "no default spec covers scale {scale} center {cx},{cy}"
            );
        }
    }

    #[test]
    fn the_default_gate_applies_only_to_an_index_with_the_default_looks() {
        let index = |specs, mask| BoardIndex {
            fetched_at: "test".to_string(),
            specs,
            templates: Vec::new(),
            mask,
        };
        let default = look_specs(&DEFAULT_LOOK_SCALES, &DEFAULT_LOOK_CENTERS);
        assert!(
            index(default.clone(), Mask::Rect(0.12))
                .check_default_gate()
                .is_ok()
        );
        // 倍率3つと中心4つの古い索引は、切り方の数で弾く。
        let old = look_specs(
            &[0.45, 0.50, 0.55],
            &[(0.45, 0.35), (0.50, 0.35), (0.55, 0.35), (0.50, 0.45)],
        );
        assert_eq!(old.len(), 12);
        assert!(index(old, Mask::Rect(0.12)).check_default_gate().is_err());
        assert!(index(default, Mask::Full).check_default_gate().is_err());
    }

    #[test]
    fn the_default_gate_keeps_the_measured_wrong_answer_out() {
        // 測定値：誤りの最大21.45、その上の正解21.89、次に出す枠23.36。誤りとの差を確保するため正解21.89を捨てる。
        let wrong = 21.45;
        let correct = 21.89;
        let next_output = 23.36;
        assert!(DEFAULT_CARD_GATE > wrong);
        assert!(DEFAULT_CARD_GATE > correct);
        assert!(DEFAULT_CARD_GATE < next_output);
    }
}

#[cfg(test)]
mod consistency {
    use super::*;
    use image::Rgba;

    /// 同じ画像と配置条件から得たテンプレートと盤面特徴の二乗距離が、許容値以内となることを確かめる。
    #[test]
    fn template_and_slot_feature_agree() {
        // テンプレートはセルごとに1点、スロットの特徴は2×2点の平均を使う。
        // サンプリング方法の差が出にくい、色が滑らかに変化する画像を使う。
        let (ow, oh) = (530u32, 687u32);
        let mut official = RgbaImage::new(ow, oh);
        for y in 0..oh {
            for x in 0..ow {
                let fx = x as f32 / ow as f32;
                let fy = y as f32 / oh as f32;
                let r = ((0.5 + 0.5 * (fx * 9.0).sin()) * 255.0) as u8;
                let g = ((0.5 + 0.5 * (fy * 7.0).cos()) * 255.0) as u8;
                let b = ((0.5 + 0.5 * ((fx + fy) * 5.0).sin()) * 255.0) as u8;
                official.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        let spec = LookSpec {
            mapping: Mapping::Art,
            scale: 0.7,
            center: (0.45, 0.42),
        };
        let template = template_feature(&official, &spec, Mask::Full).expect("template");
        let rect = Rect {
            x0: 100.0,
            y0: 50.0,
            x1: 265.0,
            y1: 285.0,
        };
        let mut frame = RgbaImage::new(400, 400);
        for y in 0..400u32 {
            for x in 0..400u32 {
                let u = (x as f32 - rect.x0) / rect.width();
                let v = (y as f32 - rect.y0) / rect.height();
                let px = spec
                    .official_point(u, v, ow as f32, oh as f32)
                    .map(|(ox, oy)| {
                        let (r, g, b) =
                            crate::art::sample_bilinear(official.as_raw(), ow, oh, ox, oy);
                        Rgba([
                            (r * 255.0).round() as u8,
                            (g * 255.0).round() as u8,
                            (b * 255.0).round() as u8,
                            255,
                        ])
                    })
                    .unwrap_or(Rgba([0, 0, 0, 255]));
                frame.put_pixel(x, y, px);
            }
        }
        let query = slot_feature(&frame, &rect, Mask::Full);
        let d = crate::art::distance_sq(&query, &template);
        assert!(d < 0.02 * (FEAT_W * FEAT_H * 3) as f32, "distance {d}");
    }
}

#[cfg(test)]
mod eye27_tests {
    use super::*;

    /// 8x10の特徴の格子でマスクが使うセル。
    fn cells(mask: Mask) -> usize {
        (0..FEAT_H)
            .flat_map(|ty| (0..FEAT_W).map(move |tx| (tx, ty)))
            .filter(|&(tx, ty)| {
                mask.used(
                    (tx as f32 + 0.5) / FEAT_W as f32,
                    (ty as f32 + 0.5) / FEAT_H as f32,
                )
            })
            .count()
    }

    #[test]
    fn the_rect_mask_drops_the_outer_ring_of_cells() {
        // 切り取り率0.12では左右を1列ずつ、上下を1行ずつ除き、6×8セルを使う。
        assert_eq!(cells(Mask::Rect(0.12)), 6 * 8);
        assert_eq!(cells(Mask::Full), 64);
        // 切り取り率を増やすと使用セルがさらに減る。少し減らした場合は同じ6×8セルとなる。
        assert_eq!(cells(Mask::Rect(0.10)), 6 * 8);
        assert!(cells(Mask::Rect(0.18)) < cells(Mask::Rect(0.12)));
        // 矩形マスクは楕円マスクと異なり、矩形の四隅のセルも含める。
        assert!(Mask::Rect(0.12).used(0.1875, 0.15));
        assert!(!Mask::Full.used(0.0625, 0.05));
    }

    #[test]
    fn mask_names_round_trip() {
        for m in [
            Mask::Full,
            Mask::RIM,
            Mask::Ellipse(0.6),
            Mask::Rect(0.12),
            Mask::Rect(0.0),
        ] {
            let name = m.name();
            assert_eq!(Mask::parse(&name).unwrap(), m, "mask {name}");
        }
        assert_eq!(Mask::parse("rim").unwrap(), Mask::RIM);
        assert!(Mask::parse("ellipse:2.0").is_err());
        assert!(Mask::parse("rect:0.9").is_err());
        assert!(Mask::parse("nonsense").is_err());
    }

    #[test]
    fn the_index_round_trips_every_mask_kind() {
        let dir = std::env::temp_dir().join(format!("cardsim-board-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (i, mask) in [Mask::Full, Mask::Ellipse(0.72), Mask::Rect(0.12)]
            .into_iter()
            .enumerate()
        {
            let spec = LookSpec {
                mapping: Mapping::Art,
                scale: 0.5,
                center: (0.5, 0.35),
            };
            let index = BoardIndex {
                fetched_at: "test".to_string(),
                specs: vec![spec],
                templates: vec![BoardTemplate {
                    card_id: 1,
                    look: Look::Normal,
                    spec,
                    feat: vec![0.25; FEAT_W * FEAT_H * 3],
                }],
                mask,
            };
            let path = dir.join(format!("board-{i}.bin"));
            index.save(&path).unwrap();
            let back = BoardIndex::load(&path).unwrap();
            assert_eq!(back.mask, mask);
            assert_eq!(back.templates.len(), 1);
            assert_eq!(back.specs, index.specs);
            std::fs::remove_file(&path).ok();
        }
        std::fs::remove_dir(&dir).ok();
    }

    #[test]
    fn a_version_2_index_reads_as_the_eye22_masks() {
        // 版2のファイルは種類だけを保存した（0 = 全体、1 = 0.72の外側の楕円）。
        for (byte, want) in [(0u8, Mask::Full), (1u8, Mask::RIM)] {
            let mut out = Vec::new();
            out.extend_from_slice(b"SVBRD");
            out.extend_from_slice(&2u32.to_le_bytes());
            out.push(byte);
            let ts = b"old";
            out.extend_from_slice(&(ts.len() as u32).to_le_bytes());
            out.extend_from_slice(ts);
            out.extend_from_slice(&1u32.to_le_bytes()); // one spec
            out.push(1); // art mapping
            out.extend_from_slice(&0.5f32.to_le_bytes());
            out.extend_from_slice(&0.5f32.to_le_bytes());
            out.extend_from_slice(&0.35f32.to_le_bytes());
            out.extend_from_slice(&(FEAT_W as u32).to_le_bytes());
            out.extend_from_slice(&(FEAT_H as u32).to_le_bytes());
            out.extend_from_slice(&1u32.to_le_bytes()); // one template
            out.extend_from_slice(&7u32.to_le_bytes());
            out.push(0); // normal look
            out.extend_from_slice(&0u32.to_le_bytes()); // spec 0
            for _ in 0..FEAT_W * FEAT_H * 3 {
                out.extend_from_slice(&0.0f32.to_le_bytes());
            }
            let dir = std::env::temp_dir().join(format!("cardsim-board-v2-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(format!("v2-{byte}.bin"));
            std::fs::write(&path, &out).unwrap();
            let index = BoardIndex::load(&path).unwrap();
            assert_eq!(index.mask, want);
            std::fs::remove_file(&path).ok();
            std::fs::remove_dir(&dir).ok();
        }
    }
}

#[cfg(test)]
mod eye22_tests {
    use super::*;

    #[test]
    fn the_rim_mask_is_inside_the_full_one() {
        for ty in 0..FEAT_H {
            for tx in 0..FEAT_W {
                let fu = (tx as f32 + 0.5) / FEAT_W as f32;
                let fv = (ty as f32 + 0.5) / FEAT_H as f32;
                if Mask::RIM.used(fu, fv) {
                    assert!(
                        Mask::Full.used(fu, fv),
                        "rim cell outside the oval at ({fu}, {fv})"
                    );
                }
            }
        }
        let full = (0..FEAT_H)
            .flat_map(|ty| (0..FEAT_W).map(move |tx| (tx, ty)))
            .filter(|&(tx, ty)| {
                Mask::Full.used(
                    (tx as f32 + 0.5) / FEAT_W as f32,
                    (ty as f32 + 0.5) / FEAT_H as f32,
                )
            })
            .count();
        let rim = (0..FEAT_H)
            .flat_map(|ty| (0..FEAT_W).map(move |tx| (tx, ty)))
            .filter(|&(tx, ty)| {
                Mask::RIM.used(
                    (tx as f32 + 0.5) / FEAT_W as f32,
                    (ty as f32 + 0.5) / FEAT_H as f32,
                )
            })
            .count();
        assert!(rim < full, "the rim mask must drop cells ({rim} of {full})");
        assert!(
            rim * 2 > full,
            "the rim mask must keep most of the art ({rim} of {full})"
        );
    }
}

#[cfg(test)]
mod amulet_tests {
    use super::*;
    use image::Rgba;

    /// 1080pの格子の1枠に、明るい枠と色の変わる絵を持つカードを描く。
    fn draw_card(frame: &mut RgbaImage, x0: f32, y0: f32, w: f32, h: f32) {
        for y in y0 as u32..(y0 + h) as u32 {
            for x in x0 as u32..(x0 + w) as u32 {
                let inner = x > x0 as u32 + 6
                    && x < (x0 + w) as u32 - 6
                    && y > y0 as u32 + 6
                    && y < (y0 + h) as u32 - 6;
                let p = if inner {
                    if (y / 4) % 2 == 0 {
                        Rgba([230, 60, 200, 255])
                    } else {
                        Rgba([40, 200, 60, 255])
                    }
                } else {
                    Rgba([200, 170, 90, 255])
                };
                frame.put_pixel(x, y, p);
            }
        }
    }

    fn blank() -> RgbaImage {
        let mut frame = RgbaImage::new(1280, 720);
        for y in 0..frame.height() {
            for x in 0..frame.width() {
                frame.put_pixel(x, y, Rgba([20, 30, 45, 255]));
            }
        }
        frame
    }

    /// 自分の段の中央（m=7）の枠。1280x720では0.667倍。
    fn me_centre(k: f32) -> (f32, f32, f32, f32) {
        (
            (SLOT_GRID_X0 + SLOT_GRID_PITCH * 7.0) * k,
            BAND_ME_Y0 * k,
            SLOT_GRID_W * k,
            SLOT_GRID_H * k,
        )
    }

    #[test]
    fn a_card_without_stat_badges_is_found_as_an_amulet() {
        let mut frame = blank();
        let k = frame.height() as f32 / 1080.0;
        let (x0, y0, w, h) = me_centre(k);
        draw_card(&mut frame, x0, y0, w, h);
        let amulets = scan_board(&frame).amulets;
        assert_eq!(amulets.len(), 1, "one amulet at the centre: {amulets:?}");
        assert_eq!(amulets[0].side, Side::Me);
        assert_eq!(amulets[0].index, 0);
    }

    #[test]
    fn a_card_with_the_two_stat_badges_is_not_an_amulet() {
        let mut frame = blank();
        let k = frame.height() as f32 / 1080.0;
        let (x0, y0, w, h) = me_centre(k);
        draw_card(&mut frame, x0, y0, w, h);
        // 攻撃力のひし形と体力の盾を、攻撃力と体力のバッジの位置に描く。
        let (ax, ay) = (x0 + ATTACK_CX * w, y0 + ATTACK_CY * h);
        let (hx, hy) = (x0 + HEALTH_CX * w, y0 + HEALTH_CY * h);
        for (cx, cy, colour) in [
            (ax, ay, Rgba([40, 100, 180, 255])),
            (hx, hy, Rgba([180, 50, 50, 255])),
        ] {
            for dy in -22i32..=22 {
                for dx in -22i32..=22 {
                    if dx.abs() + dy.abs() <= 22 {
                        let (x, y) = (cx as i32 + dx, cy as i32 + dy);
                        if x >= 0
                            && y >= 0
                            && (x as u32) < frame.width()
                            && (y as u32) < frame.height()
                        {
                            frame.put_pixel(x as u32, y as u32, colour);
                        }
                    }
                }
            }
        }
        let amulets = scan_board(&frame).amulets;
        assert!(
            amulets.is_empty(),
            "a card with both stat badges must not be an amulet: {amulets:?}"
        );
    }

    #[test]
    fn a_card_with_only_the_health_stat_badge_is_not_an_amulet() {
        // 攻撃力のバッジがUIに隠れたフォロワー（test7_151114-121）の形。
        let mut frame = blank();
        let k = frame.height() as f32 / 1080.0;
        let (x0, y0, w, h) = me_centre(k);
        draw_card(&mut frame, x0, y0, w, h);
        let (hx, hy) = (x0 + HEALTH_CX * w, y0 + HEALTH_CY * h);
        for dy in -28i32..=28 {
            for dx in -22i32..=22 {
                if dx.abs() + dy.abs() <= 28 {
                    let (x, y) = (hx as i32 + dx, hy as i32 + dy);
                    if x >= 0 && y >= 0 && (x as u32) < frame.width() && (y as u32) < frame.height()
                    {
                        frame.put_pixel(x as u32, y as u32, Rgba([217, 71, 71, 255]));
                    }
                }
            }
        }
        let amulets = scan_board(&frame).amulets;
        assert!(
            amulets.is_empty(),
            "a card with a health stat badge must not be an amulet: {amulets:?}"
        );
    }

    #[test]
    fn a_blank_board_has_no_amulets() {
        assert!(scan_board(&blank()).amulets.is_empty());
    }

    #[test]
    fn the_scan_returns_the_followers_and_the_stat_badges_of_the_separate_detectors() {
        let mut frame = blank();
        let k = frame.height() as f32 / 1080.0;
        let (x0, y0, w, h) = me_centre(k);
        draw_card(&mut frame, x0, y0, w, h);
        let (ax, ay) = (x0 + ATTACK_CX * w, y0 + ATTACK_CY * h);
        let (hx, hy) = (x0 + HEALTH_CX * w, y0 + HEALTH_CY * h);
        for (cx, cy, colour) in [
            (ax, ay, Rgba([40, 100, 180, 255])),
            (hx, hy, Rgba([217, 71, 71, 255])),
        ] {
            for dy in -24i32..=24 {
                for dx in -19i32..=19 {
                    if dx.abs() as f32 / 19.0 + dy.abs() as f32 / 24.0 <= 1.0 {
                        frame.put_pixel((cx as i32 + dx) as u32, (cy as i32 + dy) as u32, colour);
                    }
                }
            }
        }
        let scan = scan_board(&frame);
        assert_eq!(scan.slots.len(), 1, "one follower: {:?}", scan.slots);
        assert_eq!(scan.slots, find_slots(&frame));
        let (attacks, healths) = find_stat_badges(&frame);
        assert_eq!(scan.attacks, attacks);
        assert_eq!(scan.healths, healths);
    }
}
