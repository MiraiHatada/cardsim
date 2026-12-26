//! HUDの字の見本と、帯画像への照合。
//!
//! 見本は `assets/recognition/digits.bin` に置き、実行ファイルに埋め込んで渡す。
//! 持つのは字の種類・数字・大きさ・8ビットの灰色の絵だけで、すべて1080pの大きさでそろえてある。
//! マイナスの記号・ボタンの字・クレストの枠の見本は数字を持たないので、数字を0にする。

use cardsim_cv::imgproc::match_template;
use cardsim_cv::{Image8, Image8Buf};

/// 見本ファイルのマジックナンバー。
const MAGIC: &[u8; 4] = b"CDIG";
/// 見本の形式の版。
const VERSION: u32 = 3;

/// 2番目に近い数字との点の差がこれより小さければ答えない。
const MIN_MARGIN: f32 = 0.05;
/// 読めた数の隣にこの点以上の形があれば、下限に届かなくても欠けた桁とみなす。
/// 暗くした画面や光の演出では、片方の桁だけが下限を割る。
const NEIGHBOUR_LOW: f32 = 0.65;
/// 帯から取り出す字の候補数の上限。
const MAX_FOUND: usize = 6;

/// 字の種類。大きさや飾りが違うので、種類ごとに見本を持つ。
/// 数字でない記号と字も、同じ形式の見本にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigitKind {
    /// 手札・デッキ・墓場の枚数と、専用パネルの数字。
    Count,
    /// PPの現在値。
    Pp,
    /// PPの最大値。
    PpMax,
    /// 減った体力。
    Life,
    /// 減っていない体力（金色）。
    LifeFull,
    /// 相手の進化の丸の数字。
    BadgeEnemy,
    /// 自分の進化の丸の数字。
    BadgeMy,
    /// PP+1の残りターン。
    Cooldown,
    /// 体力のマイナスの記号。数字は0。
    Minus,
    /// PP+1のボタンの「PP+1」の字。数字は0。
    ButtonWord,
    /// 盤面のカードの塗りの字。字ごとに大きさが違う。
    BoardFill,
    /// 盤面のカードのダメージを受けた字（ふちが明るい）。字ごとに大きさが違う。
    BoardDamaged,
    /// 盤面のアミュレットのカウントダウンの大きい字。字ごとに大きさが違う。
    BoardCountdown,
    /// 信仰の丸の右下の数。星の上の字。
    FaithCount,
    /// クレストの丸の右下のカウントダウン。
    CrestCount,
    /// 空の枠の輪。勾配の半径方向の成分の絶対値を正規化して平均したもの。数字は0。
    SlotEmpty,
    /// クレストの縁。`SlotEmpty` と同じ作り。
    SlotCrest,
    /// 信仰の縁。`SlotEmpty` と同じ作り。
    SlotFaith,
}

/// 見本のファイルに書く順。
pub const DIGIT_KINDS: [DigitKind; 18] = [
    DigitKind::Count,
    DigitKind::Pp,
    DigitKind::PpMax,
    DigitKind::Life,
    DigitKind::LifeFull,
    DigitKind::BadgeEnemy,
    DigitKind::BadgeMy,
    DigitKind::Cooldown,
    DigitKind::Minus,
    DigitKind::ButtonWord,
    DigitKind::BoardFill,
    DigitKind::BoardDamaged,
    DigitKind::BoardCountdown,
    DigitKind::FaithCount,
    DigitKind::CrestCount,
    DigitKind::SlotEmpty,
    DigitKind::SlotCrest,
    DigitKind::SlotFaith,
];

impl DigitKind {
    /// 見本のファイルに書く名前。
    pub fn name(self) -> &'static str {
        match self {
            DigitKind::Count => "count",
            DigitKind::Pp => "pp",
            DigitKind::PpMax => "pp_max",
            DigitKind::Life => "life",
            DigitKind::LifeFull => "life_full",
            DigitKind::BadgeEnemy => "badge_enemy",
            DigitKind::BadgeMy => "badge_my",
            DigitKind::Cooldown => "cooldown",
            DigitKind::Minus => "minus",
            DigitKind::ButtonWord => "button_word",
            DigitKind::BoardFill => "board_fill",
            DigitKind::BoardDamaged => "board_damaged",
            DigitKind::BoardCountdown => "board_countdown",
            DigitKind::FaithCount => "faith_count",
            DigitKind::CrestCount => "crest_count",
            DigitKind::SlotEmpty => "slot_empty",
            DigitKind::SlotCrest => "slot_crest",
            DigitKind::SlotFaith => "slot_faith",
        }
    }

    /// 同じ種類の見本が同じ大きさか。盤面の字は字ごとの大きさで当てる。
    fn one_size(self) -> bool {
        !matches!(
            self,
            DigitKind::BoardFill | DigitKind::BoardDamaged | DigitKind::BoardCountdown
        )
    }

    /// 数字を区別せず、単一の形を照合する種類。見本の数字は0に限る。
    pub(crate) fn single_shape(self) -> bool {
        matches!(
            self,
            Self::Minus | Self::ButtonWord | Self::SlotEmpty | Self::SlotCrest | Self::SlotFaith
        )
    }

    fn index(self) -> usize {
        DIGIT_KINDS
            .iter()
            .position(|kind| *kind == self)
            .expect("every kind is in DIGIT_KINDS")
    }
}

/// 字の見本を表す灰色画像。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DigitSample {
    pub digit: u8,
    pub width: u32,
    pub height: u32,
    pub gray: Vec<u8>,
}

impl DigitSample {
    fn image(&self) -> Option<Image8<'_>> {
        Image8::gray(&self.gray, self.width as usize, self.height as usize)
    }
}

/// 帯から検出した字。`x` は見本を重ねた位置の左端。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub x: usize,
    pub digit: u8,
    pub score: f32,
    /// 2番目に近い数字との点の差。
    pub margin: f32,
    /// `x` そのものの点。`score` は前後の数画素の最良なので、隣の字の点を含むことがある。
    pub peak: f32,
}

/// 帯から読めた数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Number {
    pub value: u32,
    /// 左端の字を置いた場所。
    pub first: usize,
    /// 右端の字を置いた場所。
    pub last: usize,
    /// 字のうち最も低い点。
    pub score: f32,
}

/// 見本の集まり。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Digits {
    kinds: [Vec<DigitSample>; DIGIT_KINDS.len()],
}

impl Digits {
    /// 種類ごとの見本から組む。形が合わなければ理由を返す。
    pub fn new(samples: Vec<(DigitKind, DigitSample)>) -> Result<Self, String> {
        let mut kinds: [Vec<DigitSample>; DIGIT_KINDS.len()] = Default::default();
        for (kind, sample) in samples {
            let name = kind.name();
            let (width, height) = (sample.width as usize, sample.height as usize);
            if sample.digit > 9 || (kind.single_shape() && sample.digit != 0) {
                return Err(format!("sample '{name}' has a bad digit {}", sample.digit));
            }
            if width == 0 || height == 0 {
                return Err(format!("sample '{name}' has a zero dimension"));
            }
            if sample.gray.len() != width * height {
                return Err(format!("sample '{name}' has the wrong number of pixels"));
            }
            // 無地の見本では正規化相互相関を計算できない。
            if sample.gray.iter().all(|value| *value == sample.gray[0]) {
                return Err(format!("sample '{name}' {} is uniform", sample.digit));
            }
            let list = &mut kinds[kind.index()];
            if kind.one_size()
                && let Some(other) = list.first()
                && (other.width != sample.width || other.height != sample.height)
            {
                return Err(format!("samples of '{name}' differ in size"));
            }
            if list.iter().any(|other| other.digit == sample.digit) {
                return Err(format!("sample '{name}' {} appears twice", sample.digit));
            }
            list.push(sample);
        }
        for kind in DIGIT_KINDS {
            if kinds[kind.index()].is_empty() {
                return Err(format!("no sample of kind '{}'", kind.name()));
            }
            kinds[kind.index()].sort_by_key(|sample| sample.digit);
        }
        Ok(Self { kinds })
    }

    /// バイト列から見本を読み込む。形式が合わなければ理由を返す。
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let mut reader = Reader { bytes, pos: 0 };
        if reader.take(4)? != MAGIC {
            return Err("bad magic".to_string());
        }
        let version = reader.u32()?;
        if version != VERSION {
            return Err(format!("bad version {version}, expected {VERSION}"));
        }
        let count = reader.u32()? as usize;
        let mut samples = Vec::new();
        for position in 0..count {
            let name_len = reader.u8()? as usize;
            let name = std::str::from_utf8(reader.take(name_len)?)
                .map_err(|_| format!("the kind of sample {position} is not UTF-8"))?;
            let kind = DIGIT_KINDS
                .into_iter()
                .find(|kind| kind.name() == name)
                .ok_or_else(|| format!("unknown kind '{name}'"))?;
            let digit = reader.u8()?;
            let width = u32::from(reader.u16()?);
            let height = u32::from(reader.u16()?);
            let len = (width as usize)
                .checked_mul(height as usize)
                .ok_or_else(|| format!("sample '{name}' is too large"))?;
            let gray = reader.take(len)?.to_vec();
            samples.push((
                kind,
                DigitSample {
                    digit,
                    width,
                    height,
                    gray,
                },
            ));
        }
        if reader.pos != bytes.len() {
            return Err(format!(
                "{} extra byte(s) after the samples",
                bytes.len() - reader.pos
            ));
        }
        Self::new(samples)
    }

    /// 見本をファイル形式のバイト列にする。`from_bytes` で読み戻せる。
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        let count: usize = self.kinds.iter().map(Vec::len).sum();
        out.extend_from_slice(&(count as u32).to_le_bytes());
        for kind in DIGIT_KINDS {
            for sample in &self.kinds[kind.index()] {
                let name = kind.name().as_bytes();
                out.push(name.len() as u8);
                out.extend_from_slice(name);
                out.push(sample.digit);
                out.extend_from_slice(&(sample.width as u16).to_le_bytes());
                out.extend_from_slice(&(sample.height as u16).to_le_bytes());
                out.extend_from_slice(&sample.gray);
            }
        }
        out
    }

    /// 種類の見本。数字の順に並ぶ。
    pub fn samples(&self, kind: DigitKind) -> &[DigitSample] {
        &self.kinds[kind.index()]
    }

    /// 種類の見本の幅。
    pub fn width(&self, kind: DigitKind) -> usize {
        self.kinds[kind.index()][0].width as usize
    }

    /// 帯に種類の見本を当て、点が `low` 以上の字を左から並べて返す。
    /// 帯が見本より小さければ空。
    pub fn find(&self, strip: Image8<'_>, kind: DigitKind, low: f32) -> Vec<Found> {
        let samples = self.samples(kind);
        // 見本ごとに、左端xでの照合スコアを縦方向の最大値にまとめる。
        let mut columns: Vec<(u8, Vec<f32>)> = Vec::with_capacity(samples.len());
        for sample in samples {
            let Some(template) = sample.image() else {
                return Vec::new();
            };
            if strip.width() < template.width() || strip.height() < template.height() {
                return Vec::new();
            }
            let Some(scores) = match_template(strip, template) else {
                return Vec::new();
            };
            let width = scores.width();
            let mut best = vec![f32::NEG_INFINITY; width];
            for row in scores.data().chunks_exact(width) {
                for (best, &score) in best.iter_mut().zip(row) {
                    // NaN（無地の帯など）は点にしない。
                    if score > *best {
                        *best = score;
                    }
                }
            }
            columns.push((sample.digit, best));
        }
        let Some(length) = columns.first().map(|(_, column)| column.len()) else {
            return Vec::new();
        };
        let mut best: Vec<f32> = (0..length)
            .map(|x| {
                columns
                    .iter()
                    .fold(f32::NEG_INFINITY, |value, (_, column)| value.max(column[x]))
            })
            .collect();
        // 見本の幅の3/4以内にある候補は、同じ字の重複検出として除く。
        let suppress = self.width(kind) * 3 / 4;
        let mut found = Vec::new();
        while found.len() < MAX_FOUND {
            let mut x = 0;
            for (index, &value) in best.iter().enumerate() {
                if value > best[x] {
                    x = index;
                }
            }
            if best[x] < low {
                break;
            }
            let from = x.saturating_sub(3);
            let to = (x + 4).min(length);
            let mut first = (0u8, f32::NEG_INFINITY);
            let mut second = -1.0f32;
            for (digit, column) in &columns {
                let near = column[from..to]
                    .iter()
                    .fold(f32::NEG_INFINITY, |value, &score| value.max(score));
                if near > first.1 {
                    second = second.max(first.1);
                    first = (*digit, near);
                } else {
                    second = second.max(near);
                }
            }
            found.push(Found {
                x,
                digit: first.0,
                score: first.1,
                margin: first.1 - second,
                peak: best[x],
            });
            let start = x.saturating_sub(suppress);
            let end = (x + suppress + 1).min(length);
            best[start..end].fill(-1.0);
        }
        found.sort_by_key(|found| found.x);
        found
    }

    /// 帯から `most` 桁までの数を読む。候補が無いか上限の桁数を超えたら `None`。
    /// 次点の字との差が小さい桁、桁の間の広い空白、隣接する読み切れない字があっても `None`。
    pub fn number(
        &self,
        strip: Image8<'_>,
        kind: DigitKind,
        low: f32,
        most: usize,
    ) -> Option<Number> {
        let (found, weak): (Vec<Found>, Vec<Found>) = self
            .find(strip, kind, NEIGHBOUR_LOW.min(low))
            .into_iter()
            .partition(|found| found.peak >= low);
        let (first, last) = (found.first()?, found.last()?);
        if found.len() > most || found.iter().any(|found| found.margin < MIN_MARGIN) {
            return None;
        }
        let pitch = self.width(kind) * 3 / 2;
        if found.windows(2).any(|pair| pair[1].x - pair[0].x > pitch) {
            return None;
        }
        let beside =
            |x: usize| (x < first.x && first.x - x <= pitch) || (x > last.x && x - last.x <= pitch);
        if weak.iter().any(|weak| beside(weak.x)) {
            return None;
        }
        Some(Number {
            value: found
                .iter()
                .fold(0, |value, found| value * 10 + u32::from(found.digit)),
            first: first.x,
            last: last.x,
            score: found
                .iter()
                .fold(f32::INFINITY, |score, found| score.min(found.score)),
        })
    }
}

/// 欄の灰色の絵から帯（`x0`・`y0` 以上、`x1`・`y1` 未満）を切り出す。欄の外に出る帯は `None`。
pub(crate) fn strip(
    gray: Image8<'_>,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
) -> Option<Image8Buf> {
    if x1 > gray.width() || y1 > gray.height() || x0 >= x1 || y0 >= y1 {
        return None;
    }
    let width = gray.width();
    let mut out = Vec::with_capacity((x1 - x0) * (y1 - y0));
    for y in y0..y1 {
        out.extend_from_slice(&gray.data()[y * width + x0..y * width + x1]);
    }
    Image8Buf::from_vec(out, x1 - x0, y1 - y0, cardsim_cv::Channels::One)
}

pub(crate) struct Reader<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) pos: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn take(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| "the file is too long".to_string())?;
        if end > self.bytes.len() {
            return Err("the file is cut".to_string());
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, String> {
        let bytes: [u8; 2] = self.take(2)?.try_into().expect("two bytes");
        Ok(u16::from_le_bytes(bytes))
    }

    pub(crate) fn u32(&mut self) -> Result<u32, String> {
        let bytes: [u8; 4] = self.take(4)?.try_into().expect("four bytes");
        Ok(u32::from_le_bytes(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(digit: u8, width: u32, height: u32, seed: u8) -> DigitSample {
        let gray = (0..width * height)
            .map(|i| (i as u8).wrapping_mul(7).wrapping_add(seed))
            .collect();
        DigitSample {
            digit,
            width,
            height,
            gray,
        }
    }

    fn all_kinds() -> Vec<(DigitKind, DigitSample)> {
        DIGIT_KINDS
            .into_iter()
            .map(|kind| (kind, sample(0, 3, 4, kind.index() as u8)))
            .collect()
    }

    /// 見本は書いて読むと同じ値に戻る。
    #[test]
    fn digits_round_trip_through_the_file_format() {
        let mut samples = all_kinds();
        samples.push((DigitKind::Count, sample(7, 3, 4, 100)));
        let digits = Digits::new(samples).expect("the samples");
        assert_eq!(Digits::from_bytes(&digits.to_bytes()), Ok(digits));
    }

    /// 印・版・長さが違うファイルは誤り。
    #[test]
    fn a_broken_digit_file_is_an_error() {
        let bytes = Digits::new(all_kinds()).expect("the samples").to_bytes();
        let error = |bytes: &[u8]| Digits::from_bytes(bytes).expect_err("broken");
        assert!(error(b"nope").contains("bad magic"));
        let mut wrong_version = bytes.clone();
        wrong_version[4] = VERSION as u8 + 1;
        assert!(error(&wrong_version).contains("bad version"));
        assert!(error(&bytes[..bytes.len() - 1]).contains("cut"));
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(error(&extra).contains("extra"));
        let mut unknown = bytes.clone();
        unknown[13] = b'x';
        assert!(error(&unknown).contains("unknown kind"));
    }

    /// 大きさの違い・無地・重なり・足りない種類・範囲の外の数字は誤り。
    #[test]
    fn samples_with_a_broken_shape_are_errors() {
        let error = |extra: (DigitKind, DigitSample)| {
            let mut samples = all_kinds();
            samples.push(extra);
            Digits::new(samples).expect_err("broken")
        };
        assert!(error((DigitKind::Pp, sample(1, 3, 5, 9))).contains("differ in size"));
        let mut uniform = sample(1, 3, 4, 0);
        uniform.gray = vec![5; 12];
        assert!(error((DigitKind::Pp, uniform)).contains("uniform"));
        assert!(error((DigitKind::Pp, sample(0, 3, 4, 9))).contains("twice"));
        assert!(error((DigitKind::Pp, sample(10, 3, 4, 9))).contains("bad digit"));
        assert!(error((DigitKind::Minus, sample(1, 3, 4, 9))).contains("bad digit"));
        assert!(error((DigitKind::Pp, sample(1, 0, 4, 9))).contains("zero"));
        let mut short = sample(1, 3, 4, 9);
        short.gray.pop();
        assert!(error((DigitKind::Pp, short)).contains("pixels"));
        let mut missing = all_kinds();
        missing.pop();
        assert!(
            Digits::new(missing)
                .expect_err("missing")
                .contains("no sample")
        );
    }
}
