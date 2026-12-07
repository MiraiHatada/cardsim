//! 自分の手札の位置とカードIDを認識する。
//!
//! 緑のコストバッジでカードの位置を検出し、その右側の名前をOCRで認識してカタログと照合する。
//! 名前の表示領域は、次のカードのコストバッジまでの範囲から求める。
//! 位置と寸法をコストバッジの直径に対する比率で表し、手札の拡大表示と縮小表示の両方に対応する。

use crate::names::NameMatcher;
use crate::ocr::Ocr;
use image::RgbaImage;
use serde::{Deserialize, Serialize};

/// 手札の位置ごとのカード識別結果。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HandCard {
    /// 手札の左からの位置（0オリジン）。持ち上げられたカードの穴も1枚として数える。
    pub index: usize,
    /// 同定したカードID（スタイル名は親カード）。同定できなければ `None`。
    pub card_id: Option<u32>,
    /// 一致した名前。表示どおり（カタログ名かスタイル名）。
    pub name: Option<String>,
    /// 名前の帯の見える部分の生のOCRテキスト。
    pub ocr: String,
    /// コストバッジの中心のx座標。フレーム幅に対する割合（間隔の穴は補間する）。
    pub cost_badge_x: f32,
    /// 画像照合によるカードID。マージンが `ART_MIN_MARGIN` 以上の場合に採用する。
    #[serde(default)]
    pub art_id: Option<u32>,
    /// 画像照合のマージン。他のカードの最良距離から、最良候補の距離を引いた値。
    #[serde(default)]
    pub art_conf: f32,
    /// OCRテキスト1文字あたりの名前照合コスト。
    /// 採用条件は0.42以下。
    /// 不採用の場合も記録し、採用条件との差を調べられるようにする。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_rate: Option<f32>,
    /// 一致した名前の、別カードの最良候補に対するマージン（大きいほどよい）。
    /// 受入閾値は0.9。
    /// `name_rate` と一緒に記録する。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_margin: Option<f32>,
}

/// 名前照合と画像照合の候補を照合してカードIDを確定する。
/// 両方に候補がある場合は、その名前が示すカード群に画像の候補が含まれることを要する。
/// 名前だけならその候補を使い、画像だけなら `restricted` が真の場合に限り採用する。
pub fn fuse(
    name: &Option<crate::names::NameMatch>,
    art_id: Option<u32>,
    names: &NameMatcher,
    restricted: bool,
) -> Option<u32> {
    match (name, art_id) {
        (Some(nm), Some(aid)) => {
            (nm.card_id == aid || names.ids_of_name(&nm.name).contains(&aid)).then_some(aid)
        }
        (Some(nm), None) => Some(nm.card_id),
        (None, Some(aid)) if restricted => Some(aid),
        (None, _) => None,
    }
}

/// 画像から認識した自分の手札。カードは左から右の順。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hand {
    pub cards: Vec<HandCard>,
}

/// フレームの画素で見つけたコストバッジ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CostBadge {
    pub cx: f32,
    pub cy: f32,
    /// 直径（画素）。
    pub d: f32,
}

/// コストバッジの検索領域。フレームに対する割合。
const AREA_X0: f32 = 0.17;
const AREA_X1: f32 = 0.90;
const AREA_Y0: f32 = 0.78;

/// 1080pの画素でのコストバッジの直径の範囲（上げた手札は約48、下げた手札は約31）。
const MIN_D_1080: f32 = 22.0;
const MAX_D_1080: f32 = 62.0;

/// 名前の帯の範囲。
/// コストバッジの中心を原点に、コストバッジの直径を単位とした座標（右向きのu、下向きのv）。
const BAR_U0: f32 = 0.50;
const BAR_U_END: f32 = 4.15;
const BAR_NEXT_MARGIN: f32 = 0.50;
const BAR_V0: f32 = -0.38;
const BAR_V1: f32 = 0.38;
/// OCR画像のコストバッジ直径あたりの出力画素（文字の高さは約0.3 d）。
const OCR_PX_PER_D: f32 = 135.0;

fn is_cost_badge_green(p: &[u8]) -> bool {
    let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
    g > 140 && g - b > 80 && g - r > 25
}

fn is_digit_white(p: &[u8]) -> bool {
    p[0].min(p[1]).min(p[2]) > 165
}

/// 自分の手札のコストバッジを求める。左から右に並べる。
pub fn find_cost_badges(frame: &RgbaImage) -> Vec<CostBadge> {
    let (w, h) = frame.dimensions();
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let k = h as f32 / 1080.0;
    let x0 = (AREA_X0 * w as f32) as u32;
    let x1 = ((AREA_X1 * w as f32) as u32).min(w);
    let y0 = (AREA_Y0 * h as f32) as u32;
    let (aw, ah) = ((x1 - x0) as usize, (h - y0) as usize);
    let raw = frame.as_raw();
    let px = |x: usize, y: usize| {
        let i = ((y + y0 as usize) * w as usize + x + x0 as usize) * 4;
        &raw[i..i + 4]
    };

    // 緑のマスクの連結成分（4連結、反復の塗りつぶし）。
    let mut label = vec![0u32; aw * ah];
    let mut boxes: Vec<[usize; 5]> = Vec::new(); // x0, y0, x1 (excl), y1 (excl), area
    let mut stack = Vec::new();
    for y in 0..ah {
        for x in 0..aw {
            if label[y * aw + x] != 0 || !is_cost_badge_green(px(x, y)) {
                continue;
            }
            let id = boxes.len() as u32 + 1;
            let mut bb = [x, y, x + 1, y + 1, 0];
            label[y * aw + x] = id;
            stack.push((x, y));
            while let Some((cx, cy)) = stack.pop() {
                bb[0] = bb[0].min(cx);
                bb[1] = bb[1].min(cy);
                bb[2] = bb[2].max(cx + 1);
                bb[3] = bb[3].max(cy + 1);
                bb[4] += 1;
                let mut visit = |nx: usize, ny: usize| {
                    let j = ny * aw + nx;
                    if label[j] == 0 && is_cost_badge_green(px(nx, ny)) {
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
            boxes.push(bb);
        }
    }

    // 数字がコストバッジを複数の成分に分ける。矩形が接する成分をマージする。
    let min_area = (12.0 * k * k) as usize;
    let mut groups: Vec<[usize; 5]> = boxes.into_iter().filter(|b| b[4] >= min_area).collect();
    let pad = (2.0 * k).ceil() as usize;
    loop {
        let mut merged = false;
        'outer: for i in 0..groups.len() {
            for j in i + 1..groups.len() {
                let (a, b) = (groups[i], groups[j]);
                let touch = a[0] <= b[2] + pad
                    && b[0] <= a[2] + pad
                    && a[1] <= b[3] + pad
                    && b[1] <= a[3] + pad;
                if touch {
                    let nw = a[2].max(b[2]) - a[0].min(b[0]);
                    let nh = a[3].max(b[3]) - a[1].min(b[1]);
                    if nw as f32 <= MAX_D_1080 * k && nh as f32 <= MAX_D_1080 * k {
                        groups[i] = [
                            a[0].min(b[0]),
                            a[1].min(b[1]),
                            a[2].max(b[2]),
                            a[3].max(b[3]),
                            a[4] + b[4],
                        ];
                        groups.swap_remove(j);
                        merged = true;
                        break 'outer;
                    }
                }
            }
        }
        if !merged {
            break;
        }
    }

    let mut cost_badges = Vec::new();
    for g in groups {
        let (gw, gh) = ((g[2] - g[0]) as f32, (g[3] - g[1]) as f32);
        let d = f32::midpoint(gw, gh);
        if d < MIN_D_1080 * k || d > MAX_D_1080 * k {
            continue;
        }
        let aspect = gw / gh;
        if !(0.75..=1.33).contains(&aspect) {
            continue;
        }
        let bbox_area = gw * gh;
        if (g[4] as f32) < 0.3 * bbox_area {
            continue;
        }
        // コストバッジは緑と白い数字で塗られた円なので、外接矩形内の占有率で候補を絞る。
        let mut disc = 0usize;
        for y in g[1]..g[3] {
            for x in g[0]..g[2] {
                let p = px(x, y);
                if is_cost_badge_green(p) || is_digit_white(p) {
                    disc += 1;
                }
            }
        }
        if (disc as f32) < 0.55 * bbox_area {
            continue;
        }
        cost_badges.push(CostBadge {
            cx: x0 as f32 + (g[0] + g[2]) as f32 / 2.0,
            cy: y0 as f32 + (g[1] + g[3]) as f32 / 2.0,
            d,
        });
    }

    // 手札の配置は1つずつ。大きさが中央値と合うコストバッジだけ残す。
    if cost_badges.len() > 1 {
        let mut ds: Vec<f32> = cost_badges.iter().map(|b| b.d).collect();
        ds.sort_by(f32::total_cmp);
        let med = ds[ds.len() / 2];
        cost_badges.retain(|b| (b.d / med - 1.0).abs() <= 0.2);
    }
    cost_badges.sort_by(|a, b| a.cx.total_cmp(&b.cx));
    cost_badges
}

/// 手札の枠。見つけたコストバッジか、穴の場所（マウスで持ち上げたカード）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    Card(CostBadge),
    Gap(f32),
}

/// コストバッジの間隔が普段よりずっと広いところに穴を入れる。
pub fn slots(cost_badges: &[CostBadge]) -> Vec<Slot> {
    let Some(first) = cost_badges.first() else {
        return Vec::new();
    };
    let d = cost_badges.iter().map(|b| b.d).sum::<f32>() / cost_badges.len() as f32;
    // カードの重なりは間隔が約4.45 d で止まる。これより広い間隔は想定しない。
    let mut gaps: Vec<f32> = cost_badges.windows(2).map(|p| p[1].cx - p[0].cx).collect();
    gaps.sort_by(f32::total_cmp);
    let typical = gaps
        .get(gaps.len() / 2)
        .copied()
        .unwrap_or(4.45 * d)
        .min(4.45 * d);
    let mut out = vec![Slot::Card(*first)];
    for pair in cost_badges.windows(2) {
        let s = pair[1].cx - pair[0].cx;
        if s > 1.6 * typical {
            let missing = ((s / typical).round() as usize).saturating_sub(1).max(1);
            for m in 1..=missing {
                out.push(Slot::Gap(pair[0].cx + s * m as f32 / (missing + 1) as f32));
            }
        }
        out.push(Slot::Card(pair[1]));
    }
    out
}

/// OCRに渡すカード名の画像。RGBAのピクセルと、末尾が他のカードに隠れている可能性を保持する。
pub struct Bar {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub truncated: bool,
}

/// `cost_badges[i]` の右側からカード名の画像を切り出し、OCR用に拡大する。
pub fn sample_bar(
    frame: &RgbaImage,
    cost_badges: &[CostBadge],
    i: usize,
    next_adjacent: bool,
) -> Bar {
    let b = cost_badges[i];
    let d = b.d;
    let mut u1 = BAR_U_END * d;
    let mut truncated = false;
    if next_adjacent && i + 1 < cost_badges.len() {
        let n = cost_badges[i + 1];
        let along = n.cx - b.cx - BAR_NEXT_MARGIN * d;
        if along < u1 {
            u1 = along;
            truncated = true;
        }
    }
    let u0 = BAR_U0 * d;
    let scale = OCR_PX_PER_D / d;
    let ow = ((u1 - u0).max(0.0) * scale).round() as u32;
    let oh = ((BAR_V1 - BAR_V0) * d * scale).round() as u32;
    let mut rgba = vec![0u8; (ow * oh * 4) as usize];
    let (fw, fh) = frame.dimensions();
    let raw = frame.as_raw();
    for oy in 0..oh {
        let sy = b.cy + BAR_V0 * d + (oy as f32 + 0.5) / scale - 0.5;
        for ox in 0..ow {
            let sx = b.cx + u0 + (ox as f32 + 0.5) / scale - 0.5;
            let p = bilinear(raw, fw, fh, sx, sy);
            let o = ((oy * ow + ox) * 4) as usize;
            rgba[o..o + 4].copy_from_slice(&p);
        }
    }
    Bar {
        rgba,
        w: ow,
        h: oh,
        truncated,
    }
}

fn bilinear(raw: &[u8], w: u32, h: u32, x: f32, y: f32) -> [u8; 4] {
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x.floor() as u32, y.floor() as u32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |xx: u32, yy: u32, c: usize| f32::from(raw[((yy * w + xx) * 4) as usize + c]);
    let mut out = [255u8; 4];
    for (c, o) in out.iter_mut().enumerate().take(3) {
        let top = at(x0, y0, c) * (1.0 - fx) + at(x1, y0, c) * fx;
        let bot = at(x0, y1, c) * (1.0 - fx) + at(x1, y1, c) * fx;
        *o = (top * (1.0 - fy) + bot * fy).round() as u8;
    }
    out
}

/// コストバッジからカードの位置を求め、名前をまとめてOCR処理してカタログと照合する。
/// 画像照合が有効なら、その結果と名前照合の候補を組み合わせる。
pub struct HandReader {
    ocr: Ocr,
    names: NameMatcher,
    art: Option<crate::art::ArtIndex>,
    allowed: Option<std::collections::HashSet<u32>>,
}

impl HandReader {
    pub fn new(ocr: Ocr, names: NameMatcher) -> Self {
        Self {
            ocr,
            names,
            art: None,
            allowed: None,
        }
    }

    #[must_use]
    pub fn with_art(mut self, art: Option<crate::art::ArtIndex>) -> Self {
        self.art = art;
        self
    }

    #[must_use]
    pub fn with_allowed(mut self, allowed: Option<std::collections::HashSet<u32>>) -> Self {
        self.allowed = allowed;
        self
    }

    pub fn art(&self) -> Option<&crate::art::ArtIndex> {
        self.art.as_ref()
    }

    pub fn allowed(&self) -> Option<&std::collections::HashSet<u32>> {
        self.allowed.as_ref()
    }

    pub fn names(&self) -> &NameMatcher {
        &self.names
    }

    /// 手札を認識する。名前を認識できない場合やカタログと照合できない場合は `card_id: None`。
    pub fn read(&self, frame: &RgbaImage) -> Hand {
        self.read_with_allowed(frame, self.allowed.as_ref())
    }

    /// 手札を認識し、`timing` があれば計測の行も書く。出すかどうかは呼んだ側が決める。
    pub fn read_with_timing(
        &self,
        frame: &RgbaImage,
        timing: Option<&mut dyn std::io::Write>,
    ) -> Hand {
        self.read_allowed(frame, self.allowed.as_ref(), timing)
    }

    /// 指定した候補カードIDの集合を使って手札を認識する。
    pub fn read_with_allowed(
        &self,
        frame: &RgbaImage,
        allowed: Option<&std::collections::HashSet<u32>>,
    ) -> Hand {
        self.read_allowed(frame, allowed, None)
    }

    /// 指定した候補カードIDの集合を使って手札を認識し、`timing` があれば計測の行も書く。
    pub fn read_with_allowed_timing(
        &self,
        frame: &RgbaImage,
        allowed: Option<&std::collections::HashSet<u32>>,
        timing: Option<&mut dyn std::io::Write>,
    ) -> Hand {
        self.read_allowed(frame, allowed, timing)
    }

    /// 手札を認識する。`timing` を渡すと、計測の行をそこへ書く。
    fn read_allowed(
        &self,
        frame: &RgbaImage,
        allowed: Option<&std::collections::HashSet<u32>>,
        timing: Option<&mut dyn std::io::Write>,
    ) -> Hand {
        let t0 = std::time::Instant::now();
        let cost_badges = find_cost_badges(frame);
        let t_cost_badges = t0.elapsed();
        let slots = slots(&cost_badges);
        if cost_badges.is_empty() {
            return Hand::default();
        }
        let t1 = std::time::Instant::now();
        // 穴の場所が次に来るカードは全体が見える（次のカードが持ち上げられている）。
        let mut bars = Vec::with_capacity(cost_badges.len());
        let mut bi = 0;
        for (si, s) in slots.iter().enumerate() {
            if let Slot::Card(_) = s {
                let next_adjacent = matches!(slots.get(si + 1), Some(Slot::Card(_)));
                bars.push(sample_bar(frame, &cost_badges, bi, next_adjacent));
                bi += 1;
            }
        }
        let t_sample = t1.elapsed();
        let t2 = std::time::Instant::now();
        let texts = self.recognize_bars(&mut bars);
        let t_ocr = t2.elapsed();

        let t3 = std::time::Instant::now();

        let fw = frame.width() as f32;
        let mut cards = Vec::with_capacity(slots.len());
        let mut bi = 0;
        for s in &slots {
            match *s {
                Slot::Card(b) => {
                    let ocr = texts[bi].clone();
                    // 採用・不採用にかかわらずスコアを記録し、閾値との差を後から調べられるようにする。
                    let ranked = self.names.rank(&ocr, bars[bi].truncated);
                    let m = ranked
                        .as_ref()
                        .filter(|(nm, _)| nm.accepted(&ocr))
                        .map(|(nm, _)| nm.clone());
                    let (name_rate, name_margin) =
                        ranked.as_ref().map_or((None, None), |(nm, _)| {
                            (Some(nm.rate(&ocr)), Some(nm.margin()))
                        });

                    let (art_id, art_conf) = if let Some(art) = &self.art {
                        let (accepted, margin, _) = art.classify(frame, &b, allowed);
                        (accepted, margin)
                    } else {
                        (None, 0.0)
                    };

                    let fused_id = fuse(&m, art_id, &self.names, allowed.is_some());

                    let name = m
                        .map(|m| m.name)
                        .or_else(|| fused_id.and_then(|id| self.names.name_of_id(id)));

                    cards.push(HandCard {
                        index: cards.len(),
                        card_id: fused_id,
                        name,
                        ocr,
                        cost_badge_x: b.cx / fw,
                        art_id,
                        art_conf,
                        name_rate,
                        name_margin,
                    });
                    bi += 1;
                }
                Slot::Gap(x) => cards.push(HandCard {
                    index: cards.len(),
                    card_id: None,
                    name: None,
                    ocr: String::new(),
                    cost_badge_x: x / fw,
                    art_id: None,
                    art_conf: 0.0,
                    name_rate: None,
                    name_margin: None,
                }),
            }
        }
        let t_match = t3.elapsed();
        if let Some(out) = timing {
            let _ = writeln!(
                out,
                "TIMING: cost_badges {:.2}ms, sample {:.2}ms, ocr {:.2}ms, match {:.2}ms, total {:.2}ms",
                t_cost_badges.as_secs_f64() * 1000.0,
                t_sample.as_secs_f64() * 1000.0,
                t_ocr.as_secs_f64() * 1000.0,
                t_match.as_secs_f64() * 1000.0,
                t0.elapsed().as_secs_f64() * 1000.0,
            );
        }
        Hand { cards }
    }

    /// OCRのエンジンで各名前の帯を認識する。
    pub fn recognize_bars(&self, bars: &mut [Bar]) -> Vec<String> {
        let mut texts = vec![String::new(); bars.len()];
        for (i, b) in bars.iter().enumerate() {
            if b.w < 10 || b.h < 10 {
                continue;
            }
            let lines = self.ocr.recognize(&b.rgba, b.w, b.h);
            texts[i] = lines
                .iter()
                .map(super::ocr::OcrLine::text)
                .collect::<String>();
        }
        texts
    }
}

/// 手札の認識器を組み立てられなかった理由。読めなかったものを、呼んだ側が伝えられるように分ける。
#[cfg(windows)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandBuildError {
    /// デッキの `.damo` を読めない。利用者の入力で、読むための成果物ではない。
    Deck(String),
    /// 絵の索引を読めない。状態 `missing_artifacts` の `index` として伝える。
    Index(String),
}

#[cfg(windows)]
impl HandBuildError {
    /// 人に出す文。
    pub fn message(&self) -> &str {
        match self {
            Self::Deck(message) | Self::Index(message) => message,
        }
    }
}

#[cfg(windows)]
impl std::fmt::Display for HandBuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

/// 文字列の誤りとして受け取れるようにする（`?` で `Result<_, String>` へ寄せる入口のため）。
#[cfg(windows)]
impl From<HandBuildError> for String {
    fn from(error: HandBuildError) -> Self {
        error.message().to_string()
    }
}

/// カタログから手札の認識器と、採点用の全カード名の照合器を作る。
/// 日本語OCRを利用できなければ `Ok(None)`。
/// 読み込みの警告は `warnings` に足し、呼んだ側が示す。
/// デッキや索引を読めなければエラーを返す。
#[cfg(windows)]
pub fn build_hand_reader(
    catalog: &cardsim_data::CardCatalog,
    deck: Option<&std::path::Path>,
    class: Option<cardsim_core::Class>,
    index: Option<&std::path::Path>,
    warnings: &mut Vec<String>,
) -> Result<Option<(HandReader, NameMatcher)>, HandBuildError> {
    // 索引はOCRの有無によらず先に開けるか見る。壊れた成果物は、手札を読めなくても伝える。
    let art = if let Some(idx_path) = index {
        if idx_path.exists() {
            Some(crate::art::ArtIndex::load(idx_path).map_err(HandBuildError::Index)?)
        } else {
            return Err(HandBuildError::Index(format!(
                "art index '{}' not found",
                idx_path.display()
            )));
        }
    } else {
        None
    };

    let Some(ocr) = crate::ocr::Ocr::new("ja") else {
        warnings.push("warning: Japanese OCR engine unavailable, skipping hand".to_string());
        return Ok(None);
    };

    let allowed = if let Some(deck_path) = deck {
        let deck_ids = crate::names::load_deck_ids(deck_path).map_err(HandBuildError::Deck)?;
        Some(crate::art::deck_candidate_ids(catalog, &deck_ids))
    } else {
        class.map(|cls| crate::art::class_candidate_ids(catalog, cls))
    };

    let names = NameMatcher::from_candidate_ids(catalog, allowed.as_ref());
    let full = NameMatcher::from_catalog(catalog, None);

    let reader = HandReader::new(ocr, names)
        .with_art(art)
        .with_allowed(allowed);
    Ok(Some((reader, full)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cost_badge(cx: f32) -> CostBadge {
        CostBadge {
            cx,
            cy: 900.0,
            d: 48.0,
        }
    }

    #[test]
    fn slots_insert_a_gap_for_a_lifted_card() {
        let b = [
            cost_badge(439.0),
            cost_badge(634.0),
            cost_badge(832.0),
            cost_badge(1230.0),
            cost_badge(1430.0),
        ];
        let s = slots(&b);
        assert_eq!(s.len(), 6);
        assert!(matches!(s[3], Slot::Gap(x) if (x - 1031.0).abs() < 1.0));
    }

    #[test]
    fn slots_keep_an_evenly_spaced_hand() {
        let b = [
            cost_badge(611.0),
            cost_badge(824.0),
            cost_badge(1038.0),
            cost_badge(1252.0),
        ];
        assert_eq!(slots(&b).len(), 4);
    }

    #[test]
    fn every_hand_card_serialises_its_position() {
        // 位置は穴のカードにも付く。nerve の `hand` の項目が並びの位置で復元できること。
        let hand = Hand {
            cards: vec![
                HandCard {
                    index: 0,
                    card_id: Some(1),
                    name: None,
                    ocr: String::new(),
                    cost_badge_x: 0.1,
                    art_id: None,
                    art_conf: 0.0,
                    name_rate: None,
                    name_margin: None,
                },
                HandCard {
                    index: 1,
                    card_id: None,
                    name: None,
                    ocr: String::new(),
                    cost_badge_x: 0.2,
                    art_id: None,
                    art_conf: 0.0,
                    name_rate: None,
                    name_margin: None,
                },
            ],
        };
        let value = serde_json::to_value(&hand).unwrap();
        assert_eq!(value["cards"][0]["index"], 0);
        assert_eq!(value["cards"][1]["index"], 1);
    }
}
