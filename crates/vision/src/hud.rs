//! HUDの数値とPP+1ボタンの状態を読む。
//!
//! 欄を1080pの大きさにそろえ、決まった場所に数字の見本を当てる。
//! 1枚だけから決め、前のフレームでは補わない。読めない値は `None` にする。
//! 桁の一部だけが見えているときは、残りの桁で答えない。

use cardsim_cv::imgproc::rgb_to_gray;
use cardsim_cv::{Image8, Image8Buf};
use cardsim_nerve::{ExtraPpState, Hud, Side};
use image::RgbaImage;

use crate::digits::{DigitKind, Digits, Number, strip};
use crate::layout::{self, Region, crop};

/// 枚数・PP・進化の解禁・PP+1の再使用までのターン数に使う照合スコアの下限。
const LOW: f32 = 0.72;
/// 減った体力の点の下限。
const LIFE_LOW: f32 = 0.76;
/// 金色の体力の点の下限。
const GOLD_LOW: f32 = 0.85;
/// 体力の盾の中心（欄内のx座標）と、字の並びの中心に許すずれ。ずれが大きければ桁の欠けとみなす。
const SHIELD_CENTRE: f32 = 51.0;
const SHIELD_CENTRE_TOLERANCE: f32 = 7.0;
/// 読めた数字の外に、これ以上の数の画素が残っていれば、記号か桁が欠けている。
const BLOB_MIN: usize = 40;
/// 字の残りとみなす画素と背景との明るさの差の下限。
const BLOB_CONTRAST: u8 = 25;
/// 点の上の縁の内側の溝は、これより暗い。
const GROOVE_DARK: u8 = 105;
/// 解禁の数字と進化の点の中点に許す横方向のずれ。ずれが大きければ重なった別の数字とみなす。
const BADGE_CENTRE_TOLERANCE: usize = 4;
/// ボタンの「PP+1」の字の点の下限。
const WORD_LOW: f32 = 0.5;
/// ボタンの中で「PP+1」の字を探す範囲（左・上・右・下）。
const WORD_WINDOW: (usize, usize, usize, usize) = (75, 1, 175, 65);

/// 手札の上限 [rule:zones.hand-limit]。超える値は、HUDでない画面の字などの読み違い。
const HAND_LIMIT: u8 = 9;
/// PPの最大値の上限 [rule:zones.pp]。
const PP_MAX_LIMIT: u8 = 10;
/// 今のPPの上限。エクストラPPで最大値の上限を1超えうる [rule:extra-pp.rights]。
const PP_LIMIT: u8 = PP_MAX_LIMIT + 1;

/// 枚数を表示する範囲と左詰めの判定基準。
#[derive(Clone, Copy)]
struct Slot {
    /// 欄の中の矩形（左・上・右・下）。
    rect: (usize, usize, usize, usize),
    /// 左詰めの数字の1文字目が、これより右なら左の桁が隠れている。
    limit: usize,
}

const fn slot(rect: (usize, usize, usize, usize), limit: usize) -> Slot {
    Slot { rect, limit }
}

const MY_HAND: Slot = slot((48, 10, 104, 66), 23);
const MY_DECK: Slot = slot((136, 10, 198, 66), 19);
const MY_GRAVE: Slot = slot((232, 10, 315, 66), 23);
const ENEMY_HAND: Slot = slot((36, 4, 92, 66), 21);
const ENEMY_DECK: Slot = slot((126, 4, 190, 66), 15);
const ENEMY_GRAVE: Slot = slot((222, 4, 295, 66), 19);
/// 相手の墓場が専用パネルに移ると、手札とデッキの欄は右へ1枠ずれる。
const ENEMY_HAND_SHIFTED: Slot = slot((126, 4, 182, 66), 21);
const ENEMY_DECK_SHIFTED: Slot = slot((216, 4, 286, 66), 15);
/// 専用パネルの数字が始まるxの上限。パネルの見出しの長さが中身で違うので、数字の位置も違う。
#[derive(Clone, Copy)]
struct PanelLimits {
    grave: usize,
    combo: usize,
}

const MY_PANEL_LIMITS: PanelLimits = PanelLimits {
    grave: 20,
    combo: 44,
};
const ENEMY_PANEL_LIMITS: PanelLimits = PanelLimits {
    grave: 34,
    combo: 57,
};

/// 専用パネルの中身。色で見分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Grave(u8),
    Combo(u8),
}

/// 欄の絵。
struct Field {
    rgb: Image8Buf,
    gray: Image8Buf,
}

impl Field {
    fn cut(frame: &RgbaImage, region: &Region) -> Option<Self> {
        let rgb = layout::normalized(frame, region)?;
        let gray = rgb_to_gray(rgb.view())?;
        Some(Self { rgb, gray })
    }

    fn strip(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> Option<Image8Buf> {
        strip(self.gray.view(), x0, y0, x1, y1)
    }

    /// 矩形の画素の色の、チャンネルごとの中央値（RGB）。
    fn median(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> Option<[f32; 3]> {
        median_colour(self.rgb.view(), x0, y0, x1, y1)
    }
}

fn median_colour(rgb: Image8<'_>, x0: usize, y0: usize, x1: usize, y1: usize) -> Option<[f32; 3]> {
    if x1 > rgb.width() || y1 > rgb.height() || x0 >= x1 || y0 >= y1 {
        return None;
    }
    let mut channels = [Vec::new(), Vec::new(), Vec::new()];
    for y in y0..y1 {
        for x in x0..x1 {
            let at = (y * rgb.width() + x) * 3;
            for (channel, values) in channels.iter_mut().enumerate() {
                values.push(rgb.data()[at + channel]);
            }
        }
    }
    Some(channels.map(|mut values| {
        values.sort_unstable();
        f32::from(values[values.len() / 2])
    }))
}

/// 色相（0〜360）と彩度・明度（0〜1）。
fn hsv([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta <= 0.0 {
        0.0
    } else if max == r {
        (60.0 * (g - b) / delta).rem_euclid(360.0)
    } else if max == g {
        60.0 * (b - r) / delta + 120.0
    } else {
        60.0 * (r - g) / delta + 240.0
    };
    let saturation = if max <= 0.0 { 0.0 } else { delta / max };
    (hue, saturation, max / 255.0)
}

/// 数字の外の画素を「字の残り」と数える明るさ。地（帯の中央値）と読めた字の中間にする。
/// 暗くした画面や光の演出でも同じ基準になる。
fn leftover_threshold(
    strip: Image8<'_>,
    number: Number,
    width: usize,
    rows: std::ops::Range<usize>,
) -> Option<u8> {
    let mut all = strip.data().to_vec();
    all.sort_unstable();
    let ground = *all.get(all.len() / 2)?;
    let mut ink: Vec<u8> = rows
        .filter(|&y| y < strip.height())
        .flat_map(|y| {
            (number.first..(number.last + width).min(strip.width()))
                .map(move |x| strip.data()[y * strip.width() + x])
        })
        .collect();
    ink.sort_unstable();
    let bright = *ink.get(ink.len() * 9 / 10)?;
    let half = bright.saturating_sub(ground) / 2;
    Some(ground.saturating_add(half.max(BLOB_CONTRAST)))
}

/// `columns`・`rows` の範囲に、字の残りらしい明るい塊があるか。
fn has_leftover(
    strip: Image8<'_>,
    columns: std::ops::Range<usize>,
    rows: std::ops::Range<usize>,
    threshold: u8,
) -> bool {
    let columns = columns.start..columns.end.min(strip.width());
    rows.filter(|&y| y < strip.height())
        .flat_map(|y| {
            columns
                .clone()
                .map(move |x| strip.data()[y * strip.width() + x])
        })
        .filter(|&value| value > threshold)
        .count()
        >= BLOB_MIN
}

/// 欄の `slot` の数。左詰めの位置に無ければ、左の桁が隠れているので `None`。
fn count(digits: &Digits, field: &Field, slot: Slot, most: usize) -> Option<u8> {
    let (x0, y0, x1, y1) = slot.rect;
    let strip = field.strip(x0, y0, x1, y1)?;
    let number = digits.number(strip.view(), DigitKind::Count, LOW, most)?;
    if number.first > slot.limit {
        return None;
    }
    let width = digits.width(DigitKind::Count);
    let threshold = leftover_threshold(strip.view(), number, width, 12..46)?;
    // 欄のアイコンや背景を拾わないよう、読み取った数字の両脇だけで欠けた桁を探す。
    let left = number.first.saturating_sub(8)..number.first;
    let right = number.last + width..number.last + width + 8;
    if [left, right]
        .into_iter()
        .any(|columns| has_leftover(strip.view(), columns, 12..46, threshold))
    {
        return None;
    }
    u8::try_from(number.value).ok()
}

/// 専用パネルの数字と中身。臙脂の地は墓場、緑の地はコンボ数。
fn panel(
    digits: &Digits,
    frame: &RgbaImage,
    region: &Region,
    limits: PanelLimits,
) -> Option<Panel> {
    let field = Field::cut(frame, region)?;
    let [r, g, _] = field.median(5, 50, 60, 55)?;
    let (limit, kind): (usize, fn(u8) -> Panel) = if r > 1.8 * g {
        (limits.grave, Panel::Grave)
    } else if g > 1.4 * r {
        (limits.combo, Panel::Combo)
    } else {
        return None;
    };
    let whole = slot((0, 0, field.gray.width(), field.gray.height()), limit);
    count(digits, &field, whole, 3).map(kind)
}

fn read_my_counts(digits: &Digits, frame: &RgbaImage, hud: &mut Hud) {
    let panel = panel(digits, frame, &layout::MY_PANEL, MY_PANEL_LIMITS);
    let counts = Field::cut(frame, &layout::MY_COUNTS);
    if let Some(counts) = &counts {
        hud.my_hand = count(digits, counts, MY_HAND, 2).filter(|&n| n <= HAND_LIMIT);
        hud.my_deck = count(digits, counts, MY_DECK, 2);
    }
    match panel {
        Some(Panel::Grave(value)) => hud.my_grave = Some(value),
        other => {
            hud.my_grave = counts
                .as_ref()
                .and_then(|counts| count(digits, counts, MY_GRAVE, 3));
            if let Some(Panel::Combo(value)) = other {
                hud.my_combo = Some(value);
            }
        }
    }
}

fn read_enemy_counts(digits: &Digits, frame: &RgbaImage, hud: &mut Hud) {
    let panel = panel(digits, frame, &layout::ENEMY_PANEL, ENEMY_PANEL_LIMITS);
    let counts = Field::cut(frame, &layout::ENEMY_COUNTS);
    if let Some(Panel::Grave(value)) = panel {
        hud.enemy_grave = Some(value);
        if let Some(counts) = &counts {
            hud.enemy_hand =
                count(digits, counts, ENEMY_HAND_SHIFTED, 2).filter(|&n| n <= HAND_LIMIT);
            hud.enemy_deck = count(digits, counts, ENEMY_DECK_SHIFTED, 2);
        }
        return;
    }
    if let Some(Panel::Combo(value)) = panel {
        hud.enemy_combo = Some(value);
    }
    let Some(counts) = &counts else {
        return;
    };
    // 1枠目が読めないときは、墓場がパネルへ移った並びかもしれないので、残りの枠も答えない。
    let Some(hand) = count(digits, counts, ENEMY_HAND, 2).filter(|&n| n <= HAND_LIMIT) else {
        return;
    };
    hud.enemy_hand = Some(hand);
    hud.enemy_deck = count(digits, counts, ENEMY_DECK, 2);
    hud.enemy_grave = count(digits, counts, ENEMY_GRAVE, 3);
}

/// PPの欄の橙の「+1」の左右の端（x）。見えなければ `None`。
fn plus_one(field: &Field) -> Option<(usize, usize)> {
    let rgb = field.rgb.view();
    let width = rgb.width();
    let mut columns = vec![0usize; width];
    for y in 14..80.min(rgb.height()) {
        for x in 100..225.min(width) {
            let at = (y * width + x) * 3;
            let [r, g, b] = [rgb.data()[at], rgb.data()[at + 1], rgb.data()[at + 2]];
            if r > 200 && g > 90 && g < 190 && b < 110 {
                columns[x] += 1;
            }
        }
    }
    if columns.iter().sum::<usize>() < 120 {
        return None;
    }
    let first = columns.iter().position(|&n| n >= 2)?;
    let last = columns.iter().rposition(|&n| n >= 2)?;
    (20..=70).contains(&(last - first)).then_some((first, last))
}

/// PPの欄の「+1」の見え方。橙の絵が欄を覆うこともあるので、左右の数字まで読めたかを分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlusSign {
    Absent,
    Read,
    Unread,
}

/// PPの欄の現在値と最大値。どちらも読めたときだけ返す。
fn pp(digits: &Digits, frame: &RgbaImage, region: &Region) -> (Option<(u8, u8)>, PlusSign) {
    let Some(field) = Field::cut(frame, region) else {
        return (None, PlusSign::Absent);
    };
    let plus = plus_one(&field);
    let (current, max) = match plus {
        // 「8+1/10」の形では、「+1」の左が今のPP、右が最大値。「+1」は今のPPに足さない。
        Some((first, last)) => (
            field.strip(first.saturating_sub(62), 14, first + 1, 80),
            field.strip(last + 2, 20, (last + 90).min(field.gray.width()), 80),
        ),
        None => (field.strip(104, 14, 176, 80), field.strip(176, 20, 236, 80)),
    };
    let read = |strip: Option<Image8Buf>, kind| {
        let number = digits.number(strip?.view(), kind, LOW, 2)?;
        u8::try_from(number.value).ok()
    };
    let both = match (read(current, DigitKind::Pp), read(max, DigitKind::PpMax)) {
        (Some(current), Some(max)) if current <= PP_LIMIT && max <= PP_MAX_LIMIT => {
            Some((current, max))
        }
        _ => None,
    };
    let sign = match (plus, both) {
        (None, _) => PlusSign::Absent,
        (Some(_), Some(_)) => PlusSign::Read,
        (Some(_), None) => PlusSign::Unread,
    };
    (both, sign)
}

/// 盾の画像から体力と照合スコアを返す。
fn shield_life(digits: &Digits, field: &Field) -> Option<(i16, f32)> {
    // 下の位置の盾が数画素ずれても字が切れないよう、上下に余白を取る。
    let strip = field.strip(14, 20, 90, 88)?;
    let mut best: Option<(i16, f32)> = None;
    for (kind, low) in [(DigitKind::Life, LIFE_LOW), (DigitKind::LifeFull, GOLD_LOW)] {
        let Some(number) = digits.number(strip.view(), kind, low, 2) else {
            continue;
        };
        let minus = (kind == DigitKind::Life)
            .then(|| minus_sign(digits, strip.view(), number.first))
            .flatten();
        let width = digits.width(kind) as f32;
        let left = minus.unwrap_or(number.first) as f32;
        let centre = (left + number.last as f32 + width) / 2.0 + 14.0;
        if (centre - SHIELD_CENTRE).abs() > SHIELD_CENTRE_TOLERANCE {
            continue;
        }
        // 盾の縁を避けるため、左右の端と下の丸みは見ない。
        let digit = digits.width(kind);
        let threshold = leftover_threshold(strip.view(), number, digit, 18..42)?;
        let inner = 14..strip.width() - 14;
        let left = number.first.saturating_sub(20).max(inner.start)..number.first;
        let right = number.last + digit..(number.last + digit + 20).min(inner.end);
        if (minus.is_none() && has_leftover(strip.view(), left, 18..42, threshold))
            || has_leftover(strip.view(), right, 18..42, threshold)
        {
            continue;
        }
        let Ok(value) = i16::try_from(number.value) else {
            continue;
        };
        let value = if minus.is_some() { -value } else { value };
        if best.is_none_or(|(_, score)| number.score > score) {
            best = Some((value, number.score));
        }
    }
    best
}

/// 1文字目の左にあるマイナスの記号の位置。
fn minus_sign(digits: &Digits, strip: Image8<'_>, first: usize) -> Option<usize> {
    let from = first.saturating_sub(30);
    let region = crate::digits::strip(
        strip,
        from,
        0,
        (first + 2).min(strip.width()),
        strip.height(),
    )?;
    digits
        .find(region.view(), DigitKind::Minus, LIFE_LOW)
        .first()
        .map(|found| from + found.x)
}

/// このスコア以上で体力が読めれば、残りの位置は照合しない。
const LIFE_SURE: f32 = 0.9;

/// 盾の候補位置から体力を読む。早期終了しなければ照合スコアが最も高い値を返す。
fn life(digits: &Digits, frame: &RgbaImage, regions: &[Region]) -> Option<i16> {
    let mut best: Option<(i16, f32)> = None;
    for region in regions {
        let Some(found) = Field::cut(frame, region).and_then(|field| shield_life(digits, &field))
        else {
            continue;
        };
        if best.is_none_or(|(_, score)| found.1 > score) {
            best = Some(found);
        }
        if found.1 >= LIFE_SURE {
            break;
        }
    }
    best.map(|(value, _)| value)
}

/// 進化の丸の下の2つの点の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Diamond {
    /// まだ使っていない。
    Left,
    /// 解禁の前の淡い色。まだ使っていない。
    Pale,
    Used,
}

/// 進化の丸の形。点の中心は欄の中の座標。
#[derive(Clone, Copy)]
struct Badge {
    points: [(usize, usize); 2],
    /// 超進化（紫）か、進化（橙）か。
    super_evolve: bool,
    kind: DigitKind,
}

const ENEMY_EP_BADGE: Badge = Badge {
    points: [(26, 70), (58, 70)],
    super_evolve: false,
    kind: DigitKind::BadgeEnemy,
};
const ENEMY_SEP_BADGE: Badge = Badge {
    points: [(32, 70), (64, 70)],
    super_evolve: true,
    kind: DigitKind::BadgeEnemy,
};
const MY_EP_BADGE: Badge = Badge {
    points: [(31, 85), (63, 85)],
    super_evolve: false,
    kind: DigitKind::BadgeMy,
};
const MY_SEP_BADGE: Badge = Badge {
    points: [(32, 85), (64, 85)],
    super_evolve: true,
    kind: DigitKind::BadgeMy,
};

/// (x, y) を中心にした3×3の明るさの平均。はみ出すなら `None`。
fn mean3(gray: Image8<'_>, x: usize, y: usize) -> Option<f32> {
    if x == 0 || y == 0 || x + 1 >= gray.width() || y + 1 >= gray.height() {
        return None;
    }
    let sum: u32 = (y - 1..=y + 1)
        .flat_map(|y| (x - 1..=x + 1).map(move |x| u32::from(gray.data()[y * gray.width() + x])))
        .sum();
    Some(sum as f32 / 9.0)
}

/// 点の色を分ける。中が暗く縁が明るければ使用済み、橙か紫の鮮やかな色か解禁前の淡い色なら残っている。
/// 点が見えていないときは `None`。
fn diamond(field: &Field, (x, y): (usize, usize), super_evolve: bool) -> Option<Diamond> {
    let centre = field.median(x.checked_sub(2)?, y.checked_sub(2)?, x + 3, y + 3)?;
    let gray = field.gray.view();
    let brightest = |x: usize, y: usize| -> Option<u8> {
        if x == 0 || y == 0 || x + 1 >= gray.width() || y + 1 >= gray.height() {
            return None;
        }
        (y - 1..=y + 1)
            .flat_map(|y| (x - 1..=x + 1).map(move |x| gray.data()[y * gray.width() + x]))
            .max()
    };
    // 点の縁の4か所。1か所が隠れても、残りの3か所が明るければ点とみなす。
    let mut rim = [
        brightest(x, y.checked_sub(15)?)?,
        brightest(x.checked_sub(12)?, y)?,
        brightest(x + 12, y)?,
        brightest(x, y + 14)?,
    ];
    rim.sort_unstable();
    let rim = f32::from(rim[1]);
    let mut middle = field.strip(x - 2, y - 2, x + 3, y + 3)?.data().to_vec();
    middle.sort_unstable();
    let middle = f32::from(middle[middle.len() / 2]);
    let (hue, saturation, value) = hsv(centre);
    // 点の上の縁の内側には暗い溝がある。無ければ、画面の揺れなどで丸がずれて地を見ている。
    let groove = strip(gray, x.checked_sub(3)?, y.checked_sub(18)?, x + 4, y - 10)?;
    if groove.data().iter().all(|&value| value >= GROOVE_DARK) {
        return None;
    }
    // 鮮やかな色は解禁の後の点、淡い色は解禁の前の点。
    let (vivid, pale) = if super_evolve {
        (
            (245.0..=285.0).contains(&hue) && saturation >= 0.4 && value >= 0.7,
            (235.0..=300.0).contains(&hue) && (0.05..0.4).contains(&saturation) && value >= 0.45,
        )
    } else {
        (
            (20.0..=45.0).contains(&hue) && saturation >= 0.75 && value >= 0.7,
            (30.0..=50.0).contains(&hue) && (0.25..0.65).contains(&saturation) && value >= 0.45,
        )
    };
    let bright = rim >= 140.0 && rim >= 1.05 * middle;
    // 淡い色は白や薄紫の絵にも揃う。点の外の斜め4か所が、縁より暗いことも確かめる。
    let framed = || -> Option<bool> {
        let mut outside = [
            mean3(gray, x.checked_sub(10)?, y.checked_sub(11)?)?,
            mean3(gray, x + 10, y.checked_sub(11)?)?,
            mean3(gray, x.checked_sub(10)?, y + 11)?,
            mean3(gray, x + 10, y + 11)?,
        ];
        outside.sort_by(f32::total_cmp);
        Some(rim > outside[2] + 3.0)
    };
    if bright && vivid {
        return Some(Diamond::Left);
    }
    if bright && pale && framed()? {
        return Some(Diamond::Pale);
    }
    let dark =
        (200.0..=260.0).contains(&hue) && saturation <= 0.45 && (0.15..=0.4).contains(&value);
    (dark && rim >= 90.0 && rim >= 2.0 * middle).then_some(Diamond::Used)
}

/// 進化の丸1つ分。解禁までのターン数と、残りの回数。
#[derive(Clone, Copy, Debug, Default)]
struct BadgeRead {
    unlock: Option<u8>,
    left: Option<u8>,
}

/// 進化の丸の候補位置から解禁までのターン数と残りの回数を読む。
fn badge(digits: &Digits, frame: &RgbaImage, regions: &[Region], badge: Badge) -> BadgeRead {
    let mut best: Option<(f32, BadgeRead)> = None;
    for region in regions {
        let Some(field) = Field::cut(frame, region) else {
            continue;
        };
        let diamonds = badge
            .points
            .map(|point| diamond(&field, point, badge.super_evolve));
        // 点が定位置にあるのに数字が中央からずれていれば、重なった別の数字とみなす。
        // 画面が揺れると丸全体がずれるため、点も定位置から外れる。
        let middle = usize::midpoint(badge.points[0].0, badge.points[1].0);
        let aligned = diamonds.iter().all(Option::is_some);
        let number = field
            .strip(0, 8, field.gray.width(), 78)
            .and_then(|strip| digits.number(strip.view(), badge.kind, LOW, 1))
            .filter(|number| {
                let centre = number.first + digits.width(badge.kind) / 2;
                !aligned || centre.abs_diff(middle) <= BADGE_CENTRE_TOLERANCE
            });
        // 2つとも点と分かるときだけ数える。
        // 淡い点は解禁の前にだけ出るので、解禁のターン数が読めないときは、点と同じ色の別の絵とみなす。
        let left = match diamonds {
            [Some(a), Some(b)] if number.is_some() || ![a, b].contains(&Diamond::Pale) => {
                Some(u8::from(a != Diamond::Used) + u8::from(b != Diamond::Used))
            }
            _ => None,
        };
        let score = match (number, left) {
            (Some(number), _) => number.score,
            (None, Some(_)) => 0.5,
            (None, None) => continue,
        };
        let read = BadgeRead {
            unlock: number.and_then(|number| u8::try_from(number.value).ok()),
            left,
        };
        if best.is_none_or(|(other, _)| score > other) {
            best = Some((score, read));
        }
        // 丸は1か所にしか無い。点が定位置に揃えば、下の位置は見ない。
        if aligned {
            break;
        }
    }
    best.map(|(_, read)| read).unwrap_or_default()
}

/// PP+1のボタンの色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Orange,
    Gray,
}

/// PP+1ボタンの色を返す。暗い背景でも帯の色の条件を満たすことがある。
/// 再使用までのターン数 `turns` か「PP+1」の文字が読めた帯だけをボタンとみなす。
fn button(
    digits: &Digits,
    frame: &RgbaImage,
    region: &Region,
    turns: Option<u8>,
) -> Option<Button> {
    let field = Field::cut(frame, region)?;
    let colour = band(&field)?;
    (turns.is_some() || has_word(digits, &field)?).then_some(colour)
}

/// 再使用までのターン数の表示有無で「PP+1」の高さが変わるため、両方の高さを含む範囲を照合する。
fn has_word(digits: &Digits, field: &Field) -> Option<bool> {
    let (x0, y0, x1, y1) = WORD_WINDOW;
    let strip = field.strip(x0, y0, x1, y1)?;
    Some(
        !digits
            .find(strip.view(), DigitKind::ButtonWord, WORD_LOW)
            .is_empty(),
    )
}

/// ボタンの帯の色。左右が揃っていて中央も大きく違わなければ、一様な帯とみなす。
fn band(field: &Field) -> Option<Button> {
    let left = field.median(20, 2, 60, 8)?;
    let middle = field.median(110, 2, 150, 8)?;
    let right = field.median(170, 2, 210, 8)?;
    let side: [f32; 3] = std::array::from_fn(|i| f32::midpoint(left[i], right[i]));
    let uneven = (0..3).any(|i| (left[i] - right[i]).abs() > 12.0)
        || (0..3).any(|i| (middle[i] - side[i]).abs() > 30.0);
    if uneven {
        return None;
    }
    let [r, g, b] = side;
    if r > 2.2 * b && r > 1.5 * g && r > 60.0 && b < 70.0 {
        return Some(Button::Orange);
    }
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    (max - min < 22.0 && max > 45.0 && max < 235.0).then_some(Button::Gray)
}

/// 「Nターン後に再使用可」の先頭の数字。
fn cooldown(digits: &Digits, frame: &RgbaImage, region: &Region) -> Option<u8> {
    let field = Field::cut(frame, region)?;
    let number = digits.number(field.gray.view(), DigitKind::Cooldown, LOW, 1)?;
    u8::try_from(number.value).ok()
}

/// PP+1の持ち主を選ぶ。PP欄に「+1」が出ている側 `armed` を優先する。
/// それ以外はボタンか再使用までのターン数が読めた側を候補にする。暗い画面では数字だけが読めることがある。
/// 両側が候補なら、数字を片側だけで読めたときに限り、その側を返す。
fn extra_pp_side(
    armed: Option<Side>,
    top: (Option<Button>, Option<u8>),
    bottom: (Option<Button>, Option<u8>),
) -> Option<Side> {
    if armed.is_some() {
        return armed;
    }
    let seen =
        |(button, cooldown): (Option<Button>, Option<u8>)| button.is_some() || cooldown.is_some();
    match (seen(top), seen(bottom)) {
        (true, false) => Some(Side::Enemy),
        (false, true) => Some(Side::Me),
        (true, true) => match (top.1, bottom.1) {
            (Some(_), None) => Some(Side::Enemy),
            (None, Some(_)) => Some(Side::Me),
            _ => None,
        },
        (false, false) => None,
    }
}

/// PP+1の持ち主・状態・残り。`my_plus`・`enemy_plus` はPPの欄の「+1」の見え方。
fn read_extra_pp(
    digits: &Digits,
    frame: &RgbaImage,
    my_plus: PlusSign,
    enemy_plus: PlusSign,
    hud: &mut Hud,
) {
    // 「+1」を片側だけで読めたとき、その側を有効とする。
    let armed = match (my_plus == PlusSign::Read, enemy_plus == PlusSign::Read) {
        (true, false) => Some(Side::Me),
        (false, true) => Some(Side::Enemy),
        _ => None,
    };
    let [top, bottom] = [
        (&layout::TOP_BUTTON, &layout::TOP_COOLDOWN),
        (&layout::BOTTOM_BUTTON, &layout::BOTTOM_COOLDOWN),
    ]
    .map(|(button_region, turns_region)| {
        let turns = cooldown(digits, frame, turns_region);
        (button(digits, frame, button_region, turns), turns)
    });
    let Some(side) = extra_pp_side(armed, top, bottom) else {
        return;
    };
    let ((color, turns), plus) = match side {
        Side::Enemy => (top, enemy_plus),
        Side::Me => (bottom, my_plus),
    };
    hud.extra_pp_side = Some(side);
    hud.extra_pp_state = match color {
        _ if armed.is_some() => Some(ExtraPpState::Armed),
        // 「+1」らしい橙があるのに数字が読めないときは、ボタンの色だけでは決めない。
        _ if plus == PlusSign::Unread => None,
        Some(Button::Orange) => Some(ExtraPpState::Ready),
        Some(Button::Gray) => Some(ExtraPpState::Used),
        None => None,
    };
    hud.extra_pp_cooldown = turns;
}

/// HUDの全部の欄を読む。
pub fn read_hud(frame: &RgbaImage, digits: &Digits) -> Hud {
    let mut hud = Hud::default();
    read_my_counts(digits, frame, &mut hud);
    read_enemy_counts(digits, frame, &mut hud);

    let (my_pp, my_plus) = pp(digits, frame, &layout::MY_PP);
    let (enemy_pp, enemy_plus) = pp(digits, frame, &layout::ENEMY_PP);
    if let Some((current, max)) = my_pp {
        hud.my_pp = Some(current);
        hud.my_pp_max = Some(max);
    }
    if let Some((current, max)) = enemy_pp {
        hud.enemy_pp = Some(current);
        hud.enemy_pp_max = Some(max);
    }

    hud.enemy_life = life(digits, frame, &[layout::ENEMY_SHIELD]);
    hud.my_life = life(digits, frame, &[layout::MY_SHIELD, layout::MY_SHIELD_LOW]);

    let enemy_ep = badge(digits, frame, &[layout::ENEMY_EP], ENEMY_EP_BADGE);
    let enemy_sep = badge(digits, frame, &[layout::ENEMY_SEP], ENEMY_SEP_BADGE);
    let my_ep = badge(
        digits,
        frame,
        &[layout::MY_EP, layout::MY_EP_LOW],
        MY_EP_BADGE,
    );
    let my_sep = badge(
        digits,
        frame,
        &[layout::MY_SEP, layout::MY_SEP_LOW],
        MY_SEP_BADGE,
    );
    (hud.enemy_ep, hud.enemy_ep_unlock) = (enemy_ep.left, enemy_ep.unlock);
    (hud.enemy_sep, hud.enemy_sep_unlock) = (enemy_sep.left, enemy_sep.unlock);
    (hud.my_ep, hud.my_ep_unlock) = (my_ep.left, my_ep.unlock);
    (hud.my_sep, hud.my_sep_unlock) = (my_sep.left, my_sep.unlock);

    read_extra_pp(digits, frame, my_plus, enemy_plus, &mut hud);
    hud
}

/// 対戦中の画面とみなせるだけの値が読めているか。
///
/// デッキ編成などの画面ではHUDの値がすべて `None` になる。
/// 盤面の枠が1つも無いときに `board` を出すかどうかの判定に使う。
/// 欄を足したときに見落とさないよう、全欄を分解して見る。
pub fn has_battle_info(hud: &Hud) -> bool {
    let Hud {
        enemy_hand,
        enemy_deck,
        enemy_grave,
        enemy_pp,
        enemy_pp_max,
        my_pp,
        my_pp_max,
        my_combo,
        enemy_combo,
        my_hand,
        my_deck,
        my_grave,
        enemy_life,
        my_life,
        enemy_ep,
        enemy_sep,
        my_ep,
        my_sep,
        enemy_ep_unlock,
        enemy_sep_unlock,
        my_ep_unlock,
        my_sep_unlock,
        extra_pp_cooldown,
        extra_pp_side,
        extra_pp_state,
    } = hud;
    [
        enemy_hand,
        enemy_deck,
        enemy_grave,
        enemy_pp,
        enemy_pp_max,
        my_pp,
        my_pp_max,
        my_combo,
        enemy_combo,
        my_hand,
        my_deck,
        my_grave,
        enemy_ep,
        enemy_sep,
        my_ep,
        my_sep,
        enemy_ep_unlock,
        enemy_sep_unlock,
        my_ep_unlock,
        my_sep_unlock,
        extra_pp_cooldown,
    ]
    .iter()
    .any(|value| value.is_some())
        || enemy_life.is_some()
        || my_life.is_some()
        || extra_pp_side.is_some()
        || extra_pp_state.is_some()
}

/// ターンのボタンの輪。
///
/// 丸いターンのボタンの周りの緑の輪は、プレイヤーに合法手が無いことを表す（シムの `legal_actions` が「ターンを終える」だけのとき）。
/// 撮影で測ると、緑の輪は領域の短い辺の中心から0.48〜0.55にあり（ボタンの円盤は約0.37で終わる）、一周すべて鮮やかな緑（割合0.95〜1.00）。
/// 素のボタンには輪が無い（0.00）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TurnRing {
    /// 最良の円の鮮やかな緑の画素の割合（0..1）。
    pub green: f32,
}

/// 緑の輪の割合がこれ以上なら「合法手が無い」。
pub const GREEN_RING_MIN: f32 = 0.5;

/// ターン終了ボタンの周囲を走査し、緑の輪を検出する。
///
/// ボタン自身の円盤の外の半径（領域の短い辺の0.40〜0.58）だけを走査する。
/// ボタン本体は手番によって青または赤になるため、走査範囲から除く。
pub fn read_turn_ring(frame: &RgbaImage) -> TurnRing {
    let crop = crop(frame, &layout::TURN);
    let (w, h) = (crop.width(), crop.height());
    if w == 0 || h == 0 {
        return TurnRing::default();
    }
    let cx = w as f32 / 2.0;
    let cy = h as f32 / 2.0;
    let m = w.min(h) as f32;
    let r0 = (m * 0.40) as i32;
    let r1 = (m * 0.58) as i32;
    let mut ring = TurnRing::default();
    for r in r0..=r1 {
        let (mut green, mut n) = (0u32, 0u32);
        for k in 0..180 {
            let a = std::f32::consts::TAU * k as f32 / 180.0;
            let x = (cx + r as f32 * a.cos()).round() as i32;
            let y = (cy + r as f32 * a.sin()).round() as i32;
            if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                continue;
            }
            n += 1;
            let p = crop.get_pixel(x as u32, y as u32);
            let (r_, g_, b_) = (
                f32::from(p[0]) / 255.0,
                f32::from(p[1]) / 255.0,
                f32::from(p[2]) / 255.0,
            );
            let mx = r_.max(g_).max(b_);
            let mn = r_.min(g_).min(b_);
            if mx < 0.40 || mx <= 1e-6 || (mx - mn) / mx < 0.45 {
                continue;
            }
            let d = mx - mn;
            let hue = if mx == r_ {
                (60.0 * (g_ - b_) / d).rem_euclid(360.0)
            } else if mx == g_ {
                60.0 * (b_ - r_) / d + 120.0
            } else {
                60.0 * (r_ - g_) / d + 240.0
            };
            if (90.0..170.0).contains(&hue) {
                green += 1;
            }
        }
        if n == 0 {
            continue;
        }
        let g = green as f32 / n as f32;
        ring.green = ring.green.max(g);
    }
    ring
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;
    use crate::digits::{DIGIT_KINDS, DigitSample};

    #[test]
    fn a_screen_without_hud_values_is_not_a_battle() {
        // デッキ編成などの画面は、HUDのどの値も読めない。
        let mut hud = Hud::default();
        assert!(!has_battle_info(&hud));
        hud.my_life = Some(20);
        assert!(has_battle_info(&hud));
        hud.my_life = None;
        // 墓場だけが読める場合も対戦中とする。
        hud.my_grave = Some(3);
        assert!(has_battle_info(&hud));
    }

    /// 0〜9の5×7の字形。合成の見本と絵に使う。
    const FONT: [[u8; 7]; 10] = [
        [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
        [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
        [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f],
        [0x1f, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0e],
        [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
        [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e],
        [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e],
        [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
        [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c],
    ];
    const INK: u8 = 230;
    const PAPER: u8 = 30;
    /// 字の幅と高さ、マイナスの記号の幅、ボタンの字の幅と高さ。
    const GLYPH: (u32, u32) = (20, 28);
    const MINUS: u32 = 14;
    const WORD: (u32, u32) = (80, 32);
    /// 上と下のPP+1ボタンの左上のy。
    const BUTTONS: [u32; 2] = [168, 733];

    /// 合成のボタンの字。縦の棒と横の棒。
    fn word_inked(x: u32, y: u32) -> bool {
        x % 20 < 6 || (12..18).contains(&y)
    }

    fn inked(digit: u8, x: u32, y: u32) -> bool {
        FONT[usize::from(digit)][(y / 4) as usize] >> (4 - x / 4) & 1 == 1
    }

    fn synthetic_digits() -> Digits {
        let mut samples = Vec::new();
        for kind in DIGIT_KINDS {
            if kind == DigitKind::Minus {
                let gray = (0..MINUS * GLYPH.1)
                    .map(|i| {
                        if (12..16).contains(&(i / MINUS)) {
                            INK
                        } else {
                            PAPER
                        }
                    })
                    .collect();
                let sample = DigitSample {
                    digit: 0,
                    width: MINUS,
                    height: GLYPH.1,
                    gray,
                };
                samples.push((kind, sample));
                continue;
            }
            if kind == DigitKind::ButtonWord {
                let gray = (0..WORD.0 * WORD.1)
                    .map(|i| {
                        if word_inked(i % WORD.0, i / WORD.0) {
                            INK
                        } else {
                            PAPER
                        }
                    })
                    .collect();
                let sample = DigitSample {
                    digit: 0,
                    width: WORD.0,
                    height: WORD.1,
                    gray,
                };
                samples.push((kind, sample));
                continue;
            }
            // 数字を区別しない種類では、数字が0の見本だけが有効。
            let digits = if kind.single_shape() { 1 } else { 10 };
            for digit in 0..digits {
                let gray = (0..GLYPH.0 * GLYPH.1)
                    .map(|i| {
                        if inked(digit, i % GLYPH.0, i / GLYPH.0) {
                            INK
                        } else {
                            PAPER
                        }
                    })
                    .collect();
                let sample = DigitSample {
                    digit,
                    width: GLYPH.0,
                    height: GLYPH.1,
                    gray,
                };
                samples.push((kind, sample));
            }
        }
        Digits::new(samples).expect("the synthetic samples")
    }

    /// 1920×1080の合成の画面。欄の矩形は1080pの座標がそのまま画素になる。
    struct Screen(RgbaImage);

    impl Screen {
        fn new() -> Self {
            Self(RgbaImage::from_pixel(
                1920,
                1080,
                Rgba([PAPER, PAPER, PAPER, 255]),
            ))
        }

        fn fill(&mut self, x: u32, y: u32, width: u32, height: u32, [r, g, b]: [u8; 3]) {
            for y in y..y + height {
                for x in x..x + width {
                    self.0.put_pixel(x, y, Rgba([r, g, b, 255]));
                }
            }
        }

        /// 欄の中の (x, y) に数を描く。
        fn number(&mut self, region: &Region, (x, y): (u32, u32), text: &str) {
            let place = layout::Place::new(1920, 1080);
            let rect = place.rect(region).expect("inside the screen");
            let mut left = rect.x0 + x;
            for ch in text.chars() {
                let width = if ch == '-' { MINUS } else { GLYPH.0 };
                for dy in 0..GLYPH.1 {
                    for dx in 0..width {
                        let ink = match ch.to_digit(10) {
                            Some(digit) => inked(digit as u8, dx, dy),
                            None => (12..16).contains(&dy),
                        };
                        if ink {
                            self.fill(left + dx, rect.y0 + y + dy, 1, 1, [INK; 3]);
                        }
                    }
                }
                left += if ch == '-' { 18 } else { 22 };
            }
        }

        /// 上端が `y` のPP+1ボタンの帯を塗る。
        fn band(&mut self, y: u32, colour: [u8; 3]) {
            self.fill(1625, y, 235, 82, colour);
        }

        /// 上端が `y` のPP+1ボタンの帯に字を描く。
        fn word(&mut self, y: u32) {
            for dy in 0..WORD.1 {
                for dx in 0..WORD.0 {
                    if word_inked(dx, dy) {
                        self.fill(1625 + 85 + dx, y + 25 + dy, 1, 1, [INK; 3]);
                    }
                }
            }
        }

        fn read(&self) -> Hud {
            read_hud(&self.0, &synthetic_digits())
        }
    }

    /// 左詰めの枚数で、左の桁が隠れたら、残りの右の桁では答えない。
    #[test]
    fn a_count_with_a_hidden_left_digit_has_no_answer() {
        let mut screen = Screen::new();
        screen.number(&layout::MY_COUNTS, (144, 24), "12");
        assert_eq!(screen.read().my_deck, Some(12));
        screen.fill(30 + 144, 985 + 24, GLYPH.0, GLYPH.1, [PAPER; 3]);
        assert_eq!(screen.read().my_deck, None);
    }

    /// 右の桁が覆われたら、左詰めの位置にある左の桁だけでは答えない。
    #[test]
    fn a_count_with_a_covered_right_digit_has_no_answer() {
        let mut screen = Screen::new();
        screen.number(&layout::MY_COUNTS, (144, 24), "12");
        screen.fill(30 + 166, 985 + 24, GLYPH.0, GLYPH.1, [INK; 3]);
        assert_eq!(screen.read().my_deck, None);
    }

    /// 隣の桁が下限に届かなくても字の形が残っていれば、残りの桁では答えない。
    #[test]
    fn a_number_beside_a_faint_digit_has_no_answer() {
        let mut screen = Screen::new();
        screen.number(&layout::MY_COUNTS, (56, 24), "12");
        // 右の「2」の下の棒と1ますを消し、下限には届かないが字に似た形にする。
        screen.fill(30 + 78, 985 + 24 + 24, GLYPH.0, 4, [PAPER; 3]);
        screen.fill(30 + 78, 985 + 24 + 4, 4, 4, [PAPER; 3]);
        let digits = synthetic_digits();
        let field = Field::cut(&screen.0, &layout::MY_COUNTS).expect("inside the screen");
        let strip = field.strip(48, 10, 104, 66).expect("inside the field");
        let strong = digits.find(strip.view(), DigitKind::Count, LOW);
        assert_eq!(strong.iter().map(|f| f.digit).collect::<Vec<_>>(), [1]);
        assert_eq!(digits.number(strip.view(), DigitKind::Count, LOW, 2), None);
    }

    /// 体力の字は盾の真ん中に並ぶ。中央からずれた字は、片側の桁が欠けている。
    #[test]
    fn a_life_off_the_centre_of_the_shield_has_no_answer() {
        let mut screen = Screen::new();
        screen.number(&layout::ENEMY_SHIELD, (30, 30), "20");
        assert_eq!(screen.read().enemy_life, Some(20));
        screen.fill(1080 + 52, 40 + 30, GLYPH.0, GLYPH.1, [PAPER; 3]);
        assert_eq!(screen.read().enemy_life, None);
    }

    /// 自分の体力の盾は、下がった位置も読む。
    #[test]
    fn my_life_is_read_at_the_lower_shield() {
        let mut screen = Screen::new();
        screen.number(&layout::MY_SHIELD_LOW, (41, 40), "7");
        assert_eq!(screen.read().my_life, Some(7));
    }

    /// 負けた瞬間の体力は負になる。
    #[test]
    fn a_negative_life_is_read_with_its_sign() {
        let mut screen = Screen::new();
        screen.number(&layout::ENEMY_SHIELD, (32, 30), "-1");
        assert_eq!(screen.read().enemy_life, Some(-1));
    }

    /// PPは現在値と最大値の両方が読めたときだけ答える。
    #[test]
    fn pp_is_answered_only_with_both_numbers() {
        let mut screen = Screen::new();
        screen.number(&layout::MY_PP, (130, 30), "8");
        screen.number(&layout::MY_PP, (186, 30), "10");
        let hud = screen.read();
        assert_eq!((hud.my_pp, hud.my_pp_max), (Some(8), Some(10)));
        screen.fill(1610 + 186, 605 + 30, 42, GLYPH.1, [PAPER; 3]);
        let hud = screen.read();
        assert_eq!((hud.my_pp, hud.my_pp_max), (None, None));
    }

    /// ルールの上限を超える手札やPPは、対戦の画面でない字の読み違いなので答えない。
    #[test]
    fn values_beyond_the_limits_of_the_game_have_no_answer() {
        let mut screen = Screen::new();
        screen.number(&layout::MY_COUNTS, (56, 24), "70");
        screen.number(&layout::MY_PP, (130, 30), "34");
        screen.number(&layout::MY_PP, (186, 30), "7");
        let hud = screen.read();
        assert_eq!((hud.my_hand, hud.my_pp, hud.my_pp_max), (None, None, None));
    }

    /// 「8+1/10」の形は、「+1」の左が今のPP、右が最大値。
    #[test]
    fn the_numbers_around_the_plus_are_current_and_maximum() {
        let mut screen = Screen::new();
        screen.number(&layout::MY_PP, (125, 30), "8");
        screen.fill(1610 + 150, 605 + 30, 25, 30, [240, 140, 40]);
        screen.number(&layout::MY_PP, (182, 30), "10");
        let hud = screen.read();
        assert_eq!((hud.my_pp, hud.my_pp_max), (Some(8), Some(10)));
        assert_eq!(hud.extra_pp_side, Some(Side::Me));
        assert_eq!(hud.extra_pp_state, Some(ExtraPpState::Armed));
    }

    const ORANGE: [u8; 3] = [200, 100, 20];
    const GRAY: [u8; 3] = [120; 3];

    /// ボタンと同じ色の一様な帯だけでは、上も下もボタンと見ない。
    #[test]
    fn a_flat_band_of_the_button_colour_is_not_a_button() {
        for y in BUTTONS {
            for colour in [ORANGE, GRAY] {
                let mut screen = Screen::new();
                screen.band(y, colour);
                let hud = screen.read();
                assert_eq!(
                    (hud.extra_pp_side, hud.extra_pp_state),
                    (None, None),
                    "{y} {colour:?}"
                );
            }
        }
    }

    /// 帯に「PP+1」の字があれば、その側のボタン。色が状態を決める。
    #[test]
    fn a_band_with_the_word_is_the_button_of_its_side() {
        for (y, side) in BUTTONS.into_iter().zip([Side::Enemy, Side::Me]) {
            for (colour, state) in [(ORANGE, ExtraPpState::Ready), (GRAY, ExtraPpState::Used)] {
                let mut screen = Screen::new();
                screen.band(y, colour);
                screen.word(y);
                let hud = screen.read();
                assert_eq!(
                    (hud.extra_pp_side, hud.extra_pp_state),
                    (Some(side), Some(state)),
                    "{y} {colour:?}"
                );
            }
        }
    }

    /// 残りのターンの数字が読めれば、字が隠れていてもボタンと見る。
    #[test]
    fn a_band_with_a_cooldown_number_is_a_button_without_the_word() {
        let mut screen = Screen::new();
        screen.band(BUTTONS[1], GRAY);
        screen.number(&layout::BOTTOM_COOLDOWN, (10, 10), "3");
        let hud = screen.read();
        assert_eq!(
            (hud.extra_pp_side, hud.extra_pp_state, hud.extra_pp_cooldown),
            (Some(Side::Me), Some(ExtraPpState::Used), Some(3))
        );
    }

    /// 欄を覆う橙の絵を「+1」と見ても、PPの数字が読めなければ `armed` にもボタンの色の状態にもしない。
    #[test]
    fn an_orange_cover_without_pp_numbers_gives_no_extra_pp_state() {
        let mut screen = Screen::new();
        // 下のボタンは橙。
        screen.band(BUTTONS[1], ORANGE);
        screen.word(BUTTONS[1]);
        assert_eq!(screen.read().extra_pp_state, Some(ExtraPpState::Ready));
        screen.fill(1610 + 150, 605 + 30, 25, 30, [240, 140, 40]);
        let hud = screen.read();
        assert_eq!(hud.extra_pp_side, Some(Side::Me));
        assert_eq!(hud.extra_pp_state, None);
    }

    /// 墓場が専用パネルに移ると、相手の手札とデッキの欄は右へ1枠ずれる。
    #[test]
    fn enemy_counts_move_right_when_the_grave_is_in_the_panel() {
        let mut screen = Screen::new();
        screen.number(&layout::ENEMY_COUNTS, (44, 14), "4");
        screen.number(&layout::ENEMY_COUNTS, (134, 14), "30");
        screen.number(&layout::ENEMY_COUNTS, (236, 14), "7");
        let hud = screen.read();
        assert_eq!(
            (hud.enemy_hand, hud.enemy_deck, hud.enemy_grave),
            (Some(4), Some(30), Some(7))
        );

        let mut screen = Screen::new();
        // 臙脂の地の専用パネル。
        screen.fill(1780, 95, 100, 65, [90, 20, 30]);
        screen.number(&layout::ENEMY_PANEL, (20, 10), "12");
        screen.number(&layout::ENEMY_COUNTS, (134, 14), "4");
        screen.number(&layout::ENEMY_COUNTS, (224, 14), "30");
        let hud = screen.read();
        assert_eq!(
            (hud.enemy_hand, hud.enemy_deck, hud.enemy_grave),
            (Some(4), Some(30), Some(12))
        );
    }

    /// 相手の進化の丸に、解禁の前の淡い点を2つ描く。
    fn pale_points() -> Screen {
        let mut screen = Screen::new();
        for x in [26, 58] {
            let (x, y) = (790 + x, 115 + 70);
            screen.fill(x - 3, y - 3, 7, 7, [204, 173, 112]);
            for (rx, ry) in [(x, y - 15), (x - 12, y), (x + 12, y), (x, y + 14)] {
                screen.fill(rx - 1, ry - 1, 3, 3, [250, 250, 250]);
            }
        }
        screen
    }

    /// 点が定位置にあるのに真ん中からずれた数字は、上に重なった別の字。
    #[test]
    fn a_digit_off_the_middle_of_the_points_is_not_the_unlock_count() {
        let mut screen = pale_points();
        screen.number(&layout::ENEMY_EP, (10, 14), "4");
        assert_eq!(screen.read().enemy_ep_unlock, None);
    }

    /// 点の上の縁の内側の溝が無ければ、丸がずれて地を見ている。
    #[test]
    fn points_without_the_groove_are_not_counted() {
        let mut screen = pale_points();
        screen.number(&layout::ENEMY_EP, (32, 14), "6");
        assert_eq!(screen.read().enemy_ep, Some(2));
        for x in [26, 58] {
            screen.fill(790 + x - 3, 115 + 70 - 18, 7, 8, [200; 3]);
        }
        assert_eq!(screen.read().enemy_ep, None);
    }

    /// 解禁の前の淡い点は、解禁のターン数が読めるときだけ数える。
    #[test]
    fn pale_points_count_only_with_the_unlock_digit() {
        let mut screen = pale_points();
        assert_eq!(screen.read().enemy_ep, None);
        screen.number(&layout::ENEMY_EP, (34, 14), "6");
        let hud = screen.read();
        assert_eq!((hud.enemy_ep, hud.enemy_ep_unlock), (Some(2), Some(6)));
    }
}
