//! リーダーの横に並ぶ丸い枠からクレストと信仰を読み取る。
//!
//! 各プレイヤーの5枠の位置は1080pを基準にする。自分の枠は手札と一緒に上下する。
//! 枠内の絵を見本と照合する。カードを特定できなければ、空の枠の輪とクレストや信仰の縁を見分ける。
//! 空かどうか判定できない枠は「分からない」とする。空と誤判定すると、盤面を解く側がクレストを見落とすため。

use cardsim_cards::CrestCrop;
use cardsim_core::CardId;
use cardsim_cv::{Image8, Image8Buf};
use cardsim_nerve::{CREST_SLOTS, CrestCount, CrestSlot, Crests};
use image::{RgbImage, RgbaImage};

use crate::digits::{DigitKind, Digits, Number, strip};
use crate::layout::{self, Anchor, Region};

/// 絵の見本の一辺の画素数。
pub const CREST_TILE: usize = 32;
/// 見本の1画素の幅（1080pの画素単位）。
pub const CREST_TILE_STEP: f32 = 2.0;
/// 対戦画面の丸の縁の内径（1080pの画素）。表の直径はこの径に当たる。
const DIAMETER: f32 = 70.0;

/// 枠ごとに切り出す欄の一辺（1080pの画素）。
const PATCH: usize = 112;
/// 切り出した画像内での枠の中心座標の整数部。
const LEAD: f32 = 52.0;
/// 相手の枠の中心（1080p）。番号はクレストが付いた順。
const ENEMY_CENTRES: [(f32, f32); CREST_SLOTS] = [
    (1535.0, 71.2),
    (1430.5, 71.2),
    (1326.5, 71.2),
    (1482.5, 155.8),
    (1378.5, 155.3),
];
/// 自分の枠の中心（1080p、手札を上げた形）。
const MY_CENTRES: [(f32, f32); CREST_SLOTS] = [
    (79.0, 869.3),
    (182.3, 868.8),
    (288.0, 869.3),
    (131.0, 785.3),
    (235.3, 785.3),
];
/// 手札を下げた形の自分の枠のずれ。
const LOWERED: (f32, f32) = (0.0, 65.75);

/// 相関の最大値がこの値以上で、他のカードの最高値との差が [`CARD_MARGIN`] 以上ならカードを特定する。
const CARD_SCORE: f32 = 0.9;
const CARD_MARGIN: f32 = 0.15;
/// 空の輪を検出せず、相関の最大値がこの範囲なら、撮影時のずれを考慮して周囲の8画素を中心に再照合する。
const NUDGE: std::ops::Range<f32> = 0.5..0.95;

/// 枠の輪の見本の一辺。
const RING: usize = 100;
/// 空の輪と縁の判定に使う相関の下限。両者の差が [`RING_MARGIN`] 未満なら判定を保留する。
const EMPTY_SCORE: f32 = 0.35;
const RIM_SCORE: f32 = 0.35;
const RING_MARGIN: f32 = 0.15;
/// 絵の1位がこの値以上で、2位との差が [`CARD_MARGIN`] 以上なら、輪がよく見えても空とは答えない。
/// 演出の下に絵が透けて残ることがあるため。
const FAINT_SCORE: f32 = 0.6;

/// 右下の絵と見本との相関がこの値以上なら、数字を探さずに札なしと判定する。
const BADGE_CLEAR: f32 = 0.97;
/// 数が読めないとき、右下の絵の相関がこの値以上なら数の札は無いとし、未満なら読めないとする。
/// 淡い字の札は右下の絵をあまり隠さないので、字を先に読む。
const BADGE_ART: f32 = 0.93;
/// 数字の照合スコアの下限。
const DIGIT_LOW: f32 = 0.8;
/// 数を探す帯（欄の中の左・上・右・下）。
const NUMBER_STRIP: [usize; 4] = [50, 63, 106, 103];
/// 手札を上げた位置でこの数以上の枠を判定できれば、下げた位置では照合しない。
/// 下げた形の画面では、上げた形の位置に輪は見えない。
const RAISED_ENOUGH: usize = CREST_SLOTS - 1;
/// 帯の中で数字の左端が入る範囲。1桁の場合と2桁の十の位・一の位で異なる。
/// 右下の札は場所が決まっているので、ほかの場所の字は重なった演出の字とみなす。
const ONE_DIGIT: std::ops::RangeInclusive<usize> = 17..=27;
const TENS_DIGIT: std::ops::RangeInclusive<usize> = 4..=12;
const UNITS_DIGIT: std::ops::RangeInclusive<usize> = 28..=36;

/// 表の指定どおりにカードの絵を切り出し、画面から切り出す画像と同じ大きさにした見本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrestSample {
    /// 付与元のカード [fact:card-id.parent]。
    pub card: CardId,
    /// `CREST_TILE` 四方のRGB。
    pub rgb: Vec<u8>,
}

impl CrestSample {
    /// 公式の絵から、表の丸を切り出して見本にする。表の座標は、画素の中心を整数とする。
    pub fn from_art(art: &RgbImage, crop: &CrestCrop) -> Self {
        let (width, height) = art.dimensions();
        let centre = (
            crop.x as f32 / 1000.0 * width as f32,
            crop.y as f32 / 1000.0 * height as f32,
        );
        let scale = crop.diameter as f32 / 1000.0 * width as f32 / DIAMETER;
        let source = Pixels {
            rgb: art.as_raw(),
            width: width as usize,
            height: height as usize,
        };
        Self {
            card: crop.parent(),
            rgb: tile(&source, centre, scale, 4)
                .into_iter()
                .map(|value| value.round() as u8)
                .collect(),
        }
    }
}

/// 行間にパディングの無いRGB画像。
struct Pixels<'a> {
    rgb: &'a [u8],
    width: usize,
    height: usize,
}

impl Pixels<'_> {
    /// 双線形補間で読む。外は端の画素を延ばす。
    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let x = x.clamp(0.0, (self.width - 1) as f32);
        let y = y.clamp(0.0, (self.height - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let pixel = |x: usize, y: usize| &self.rgb[(y * self.width + x) * 3..][..3];
        let (a, b, c, d) = (pixel(x0, y0), pixel(x1, y0), pixel(x0, y1), pixel(x1, y1));
        std::array::from_fn(|i| {
            let top = f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * fx;
            let bottom = f32::from(c[i]) + (f32::from(d[i]) - f32::from(c[i])) * fx;
            top + (bottom - top) * fy
        })
    }
}

/// `centre` を中心に、見本の1画素が画面の [`CREST_TILE_STEP`] 画素になる正方形を取る。
/// `scale` は画面の1画素が `source` の何画素か。1画素は `sub` 四方の点の平均。
fn tile(source: &Pixels<'_>, centre: (f32, f32), scale: f32, sub: usize) -> Vec<f32> {
    let half = CREST_TILE as f32 * CREST_TILE_STEP / 2.0;
    let offsets: Vec<f32> = (0..CREST_TILE * sub)
        .map(|i| ((i as f32 + 0.5) / sub as f32 * CREST_TILE_STEP - half) * scale)
        .collect();
    let mut out = vec![0.0; CREST_TILE * CREST_TILE * 3];
    for (i, dy) in offsets.iter().enumerate() {
        for (j, dx) in offsets.iter().enumerate() {
            let value = source.at(centre.0 + dx, centre.1 + dy);
            let at = ((i / sub) * CREST_TILE + j / sub) * 3;
            for (out, value) in out[at..at + 3].iter_mut().zip(value) {
                *out += value;
            }
        }
    }
    let count = (sub * sub) as f32;
    for value in &mut out {
        *value /= count;
    }
    out
}

/// カードの照合と札の有無の判定に使う画素の番号。前者は丸の内側から右下の札と上下の飾りを除き、後者は右下だけを使う。
fn masks() -> (Vec<usize>, Vec<usize>) {
    let radius = DIAMETER / CREST_TILE_STEP / 2.0;
    let (mut face, mut badge) = (Vec::new(), Vec::new());
    for row in 0..CREST_TILE {
        for column in 0..CREST_TILE {
            let centre = (CREST_TILE - 1) as f32 / 2.0;
            let x = (column as f32 - centre) / radius;
            let y = (row as f32 - centre) / radius;
            if x.hypot(y) >= 0.886 {
                continue;
            }
            if x > 0.17 && y > 0.11 {
                badge.push(row * CREST_TILE + column);
            } else if x.abs() >= 0.26 || y.abs() <= 0.77 {
                face.push(row * CREST_TILE + column);
            }
        }
    }
    (face, badge)
}

/// 平均を引いて長さを1にする。内積が正規化相関になる。一様なら全部0。
fn normalize(values: &mut [f32], channels: usize) {
    let pixels = values.len() / channels;
    for channel in 0..channels {
        let of_channel = values.iter().skip(channel).step_by(channels);
        let mean = of_channel.sum::<f32>() / pixels as f32;
        values
            .iter_mut()
            .skip(channel)
            .step_by(channels)
            .for_each(|value| *value -= mean);
    }
    let length = dot(values, values).sqrt();
    if length > 1e-6 {
        for value in values.iter_mut() {
            *value /= length;
        }
    } else {
        values.fill(0.0);
    }
}

/// 8本に分けて足すので、自動でベクトル化できる。
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0.0f32; 8];
    let (a_chunks, a_rest) = a.as_chunks::<8>();
    let (b_chunks, b_rest) = b.as_chunks::<8>();
    for (a, b) in a_chunks.iter().zip(b_chunks) {
        for i in 0..8 {
            lanes[i] += a[i] * b[i];
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    lanes.iter().sum::<f32>() + rest
}

/// `pixels` で指定した画素のRGB値を並べて正規化する。
fn unit(tile: &[f32], pixels: &[usize]) -> Vec<f32> {
    let mut values: Vec<f32> = pixels
        .iter()
        .flat_map(|&pixel| tile[pixel * 3..pixel * 3 + 3].iter().copied())
        .collect();
    normalize(&mut values, 3);
    values
}

/// 照合する見本1件。
struct Sample {
    card: CardId,
    face: Vec<f32>,
    badge: Vec<f32>,
}

/// 輪の見本の画素：位置と、中心から外向きの単位ベクトル。
struct RingPixel {
    x: usize,
    y: usize,
    out: (f32, f32),
}

/// 枠の中心と、縦横比が変わったときに枠を寄せる画面の端。
#[derive(Clone, Copy)]
struct SlotField {
    /// 1080pの画面での枠の中心。
    centre: (f32, f32),
    anchor_x: Anchor,
    anchor_y: Anchor,
}

/// 切り出した画像と画像内の枠の中心。
struct Patch {
    rgb: Image8Buf,
    gray: Image8Buf,
    centre: (f32, f32),
}

/// 枠の中身。数はまだ読んでいない。
#[derive(Clone, Copy)]
enum Verdict {
    Unknown,
    Empty,
    /// クレストか信仰がある。カードを特定できた場合は見本の番号と照合時の中心のずれを持つ。
    Present(Option<(usize, (f32, f32))>),
}

/// クレストと信仰の読み手。
pub struct CrestReader {
    samples: Vec<Sample>,
    face: Vec<usize>,
    badge: Vec<usize>,
    ring: Vec<RingPixel>,
    /// 空の輪、クレストの縁、信仰の縁の順。
    rings: [Vec<f32>; 3],
}

impl CrestReader {
    /// `digits` に含まれる輪と縁の見本と、カードの絵の見本から読み手を作る。輪や縁の見本の寸法が違えば `None`。
    pub fn new(digits: &Digits, samples: &[CrestSample]) -> Option<Self> {
        let (face, badge) = masks();
        let centre = RING as f32 / 2.0;
        let radius = DIAMETER / 2.0;
        let mut ring = Vec::new();
        for y in 0..RING {
            for x in 0..RING {
                let (dx, dy) = (x as f32 - centre, y as f32 - centre);
                let length = dx.hypot(dy);
                let (rx, ry) = (dx / radius, dy / radius);
                let inside = (0.84..1.3).contains(&rx.hypot(ry)) && !(rx > 0.17 && ry > 0.11);
                if inside {
                    ring.push(RingPixel {
                        x,
                        y,
                        out: (dx / length, dy / length),
                    });
                }
            }
        }
        let template = |kind| {
            let sample = digits.samples(kind).first()?;
            if (sample.width as usize, sample.height as usize) != (RING, RING) {
                return None;
            }
            let mut values: Vec<f32> = ring
                .iter()
                .map(|pixel| f32::from(sample.gray[pixel.y * RING + pixel.x]))
                .collect();
            normalize(&mut values, 1);
            Some(values)
        };
        let rings = [
            template(DigitKind::SlotEmpty)?,
            template(DigitKind::SlotCrest)?,
            template(DigitKind::SlotFaith)?,
        ];
        let samples = samples
            .iter()
            .map(|sample| {
                let pixels: Vec<f32> = sample.rgb.iter().map(|&value| f32::from(value)).collect();
                Sample {
                    card: sample.card,
                    face: unit(&pixels, &face),
                    badge: unit(&pixels, &badge),
                }
            })
            .collect();
        Some(Self {
            samples,
            face,
            badge,
            ring,
            rings,
        })
    }

    /// 対戦中の画面の両側の枠を読む。
    pub fn read(&self, frame: &RgbaImage, digits: &Digits) -> Crests {
        Crests {
            me: self.my_side(frame, digits),
            enemy: self
                .side(
                    frame,
                    ENEMY_CENTRES.map(|centre| SlotField {
                        centre,
                        anchor_x: Anchor::End,
                        anchor_y: Anchor::Start,
                    }),
                )
                .map(|(patch, verdict)| self.slot(patch, verdict, digits)),
        }
    }

    fn side(
        &self,
        frame: &RgbaImage,
        fields: [SlotField; CREST_SLOTS],
    ) -> [(Option<Patch>, Verdict); CREST_SLOTS] {
        fields.map(|field| match patch(frame, field) {
            Some(patch) => {
                let verdict = self.verdict(&patch);
                (Some(patch), verdict)
            }
            None => (None, Verdict::Unknown),
        })
    }

    /// 自分の5枠には同じ手札の位置を使う。両方の位置で判定できた枠がある場合は2枠以上の差を要する。
    /// 位置を決められなければ全枠を「分からない」とする。
    fn my_side(&self, frame: &RgbaImage, digits: &Digits) -> [CrestSlot; CREST_SLOTS] {
        let at = |shift: (f32, f32)| {
            self.side(
                frame,
                MY_CENTRES.map(|(x, y)| SlotField {
                    centre: (x + shift.0, y + shift.1),
                    anchor_x: Anchor::Start,
                    anchor_y: Anchor::End,
                }),
            )
        };
        let told = |side: &[(Option<Patch>, Verdict); CREST_SLOTS]| {
            side.iter()
                .filter(|(_, verdict)| !matches!(verdict, Verdict::Unknown))
                .count()
        };
        let raised = at((0.0, 0.0));
        let chosen = if told(&raised) >= RAISED_ENOUGH {
            Some(raised)
        } else {
            let lowered = at(LOWERED);
            let (up, down) = (told(&raised), told(&lowered));
            if up > 0 && (down == 0 || up >= down + 2) {
                Some(raised)
            } else if down > 0 && (up == 0 || down >= up + 2) {
                Some(lowered)
            } else {
                None
            }
        };
        match chosen {
            Some(side) => side.map(|(patch, verdict)| self.slot(patch, verdict, digits)),
            None => [CrestSlot::Unknown; CREST_SLOTS],
        }
    }

    fn slot(&self, patch: Option<Patch>, verdict: Verdict, digits: &Digits) -> CrestSlot {
        match (patch, verdict) {
            (_, Verdict::Empty) => CrestSlot::Empty,
            (Some(patch), Verdict::Present(known)) => CrestSlot::Present {
                card: known.map(|(sample, _)| self.samples[sample].card),
                count: self.count(&patch, known, digits),
            },
            _ => CrestSlot::Unknown,
        }
    }

    fn verdict(&self, patch: &Patch) -> Verdict {
        let [empty, crest, faith] = self.ring_scores(patch);
        let rim = crest.max(faith);
        let empty_ring = empty >= EMPTY_SCORE && empty >= rim + RING_MARGIN;
        let best = self.card(patch, !empty_ring);
        let stands_out = |low: f32| {
            best.as_ref()
                .filter(|best| best.score >= low && best.score - best.rival >= CARD_MARGIN)
        };
        if let Some(best) = stands_out(CARD_SCORE) {
            return Verdict::Present(Some((best.sample, best.shift)));
        }
        if rim >= RIM_SCORE && rim >= empty + RING_MARGIN {
            Verdict::Present(None)
        } else if empty_ring && stands_out(FAINT_SCORE).is_none() {
            Verdict::Empty
        } else {
            Verdict::Unknown
        }
    }

    /// 絵に最も合う見本。`nudge` のとき、1位が低めなら中心をずらしても照らす。
    fn card(&self, patch: &Patch, nudge: bool) -> Option<Best> {
        let mut best = self.best(patch, (0.0, 0.0))?;
        if nudge && NUDGE.contains(&best.score) {
            for dy in [-1.0, 0.0, 1.0] {
                for dx in [-1.0, 0.0, 1.0] {
                    if (dx, dy) == (0.0, 0.0) {
                        continue;
                    }
                    if let Some(next) = self.best(patch, (dx, dy))
                        && next.score > best.score
                    {
                        best = next;
                    }
                }
            }
        }
        Some(best)
    }

    /// 中心を `shift` ずらした絵に最も合う見本。
    fn best(&self, patch: &Patch, shift: (f32, f32)) -> Option<Best> {
        let screen = unit(&self.screen_tile(patch, shift), &self.face);
        let scores: Vec<f32> = self
            .samples
            .iter()
            .map(|sample| dot(&sample.face, &screen))
            .collect();
        let (sample, &score) = scores
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))?;
        let card = self.samples[sample].card;
        let rival = scores
            .iter()
            .zip(&self.samples)
            .filter(|(_, other)| other.card != card)
            .fold(0.0f32, |rival, (&score, _)| rival.max(score));
        Some(Best {
            sample,
            score,
            rival,
            shift,
        })
    }

    /// 画面の画像に倍率1、`sub = 2` で [`tile`] を適用するのと同じ計算。
    /// 2×2点の間隔が1画素なので、双線形補間と平均の重みを縦横それぞれ3画素分にまとめる。
    fn screen_tile(&self, patch: &Patch, shift: (f32, f32)) -> Vec<f32> {
        let half = CREST_TILE as f32 * CREST_TILE_STEP / 2.0;
        let taps = |centre: f32| {
            let first = centre - half + 0.5;
            let fraction = first - first.floor();
            (first.floor() as usize, [1.0 - fraction, 1.0, fraction])
        };
        let (left, columns) = taps(patch.centre.0 + shift.0);
        let (top, rows) = taps(patch.centre.1 + shift.1);
        let rgb = patch.rgb.data();
        let mut out = Vec::with_capacity(CREST_TILE * CREST_TILE * 3);
        for row in 0..CREST_TILE {
            for column in 0..CREST_TILE {
                let mut pixel = [0.0f32; 3];
                for (dy, down) in rows.iter().enumerate() {
                    let at = ((top + row * 2 + dy) * PATCH + left + column * 2) * 3;
                    for (value, across) in rgb[at..at + 9].as_chunks::<3>().0.iter().zip(columns) {
                        for (sum, &channel) in pixel.iter_mut().zip(value) {
                            *sum += f32::from(channel) * across * down;
                        }
                    }
                }
                out.extend(pixel.map(|sum| sum / 4.0));
            }
        }
        out
    }

    /// 空の輪、クレストの縁、信仰の縁の見本との相関。
    fn ring_scores(&self, patch: &Patch) -> [f32; 3] {
        let gray = patch.gray.data();
        // 輪の範囲は欄の端に届かないので、隣の画素を必ず読める。
        let start = (
            (patch.centre.0 - RING as f32 / 2.0).round() as usize,
            (patch.centre.1 - RING as f32 / 2.0).round() as usize,
        );
        let mut edges: Vec<f32> = self
            .ring
            .iter()
            .map(|pixel| {
                let (x, y) = (start.0 + pixel.x, start.1 + pixel.y);
                let p = |dx: usize, dy: usize| f32::from(gray[(y + dy - 1) * PATCH + x + dx - 1]);
                let gx = p(2, 0) - p(0, 0) + 2.0 * (p(2, 1) - p(0, 1)) + p(2, 2) - p(0, 2);
                let gy = p(0, 2) - p(0, 0) + 2.0 * (p(1, 2) - p(1, 0)) + p(2, 2) - p(2, 0);
                (gx * pixel.out.0 + gy * pixel.out.1).abs()
            })
            .collect();
        normalize(&mut edges, 1);
        std::array::from_fn(|i| dot(&edges, &self.rings[i]))
    }

    fn count(
        &self,
        patch: &Patch,
        known: Option<(usize, (f32, f32))>,
        digits: &Digits,
    ) -> CrestCount {
        let art = known.map(|(sample, shift)| {
            let screen = unit(&self.screen_tile(patch, shift), &self.badge);
            dot(&self.samples[sample].badge, &screen)
        });
        if art.is_some_and(|art| art >= BADGE_CLEAR) {
            return CrestCount::NoBadge;
        }
        match self.number(patch, digits) {
            Some(number) => CrestCount::Read(number),
            None if art.is_some_and(|art| art >= BADGE_ART) => CrestCount::NoBadge,
            None => CrestCount::Unreadable,
        }
    }

    /// 右下の札を信仰とクレストの両方の書体で読み、照合スコアが高い方の数を返す。
    fn number(&self, patch: &Patch, digits: &Digits) -> Option<u8> {
        let [x0, y0, x1, y1] = NUMBER_STRIP;
        let strip = strip(patch.gray.view(), x0, y0, x1, y1)?;
        [DigitKind::FaithCount, DigitKind::CrestCount]
            .into_iter()
            .filter_map(|kind| digits.number(strip.view(), kind, DIGIT_LOW, 2))
            .filter(placed)
            .max_by(|a, b| a.score.total_cmp(&b.score))
            .and_then(|number| u8::try_from(number.value).ok())
    }
}

/// 相関が最も高い見本と、他のカードの相関の最大値。
struct Best {
    sample: usize,
    score: f32,
    rival: f32,
    shift: (f32, f32),
}

/// 各桁の位置が右下の札の範囲に収まるか。
fn placed(number: &Number) -> bool {
    if number.first == number.last {
        number.value < 10 && ONE_DIGIT.contains(&number.first)
    } else {
        number.value >= 10
            && TENS_DIGIT.contains(&number.first)
            && UNITS_DIGIT.contains(&number.last)
    }
}

fn patch(frame: &RgbaImage, field: SlotField) -> Option<Patch> {
    let (x0, y0) = (field.centre.0.floor() - LEAD, field.centre.1.floor() - LEAD);
    let region = Region::anchored(
        x0 as u32,
        y0 as u32,
        x0 as u32 + PATCH as u32,
        y0 as u32 + PATCH as u32,
        field.anchor_x,
        field.anchor_y,
    );
    let rgb = layout::shrunk(frame, &region)?;
    if (rgb.width(), rgb.height()) != (PATCH, PATCH) {
        return None;
    }
    let gray = cardsim_cv::imgproc::rgb_to_gray(Image8::rgb(rgb.data(), PATCH, PATCH)?)?;
    Some(Patch {
        rgb,
        gray,
        centre: (field.centre.0 - x0, field.centre.1 - y0),
    })
}
