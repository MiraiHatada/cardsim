//! 自分の手札のカードIDを認識する。
//!
//! 手札の並びとコストバッジの位置は [`crate::hand_layout`] が求める。
//! バッジの右側の名前をOCRで認識してカタログと照合し、画像照合の結果と組み合わせる。
//! 名前の帯は次のカードのコストバッジの手前で切る。
//! 位置と寸法をバッジの直径に対する比率で表し、大きい並びと小さい並びの両方に対応する。

use crate::hand_layout::{self, Position};
use crate::names::NameMatcher;
use crate::ocr::Ocr;
use cardsim_nerve::HandLayout;
use image::RgbaImage;

/// 手札の位置ごとのカード識別結果。
#[derive(Clone, Debug, PartialEq)]
pub struct HandCard {
    /// 手札の左からの位置（0オリジン）。コストのバッジが見えない位置も1枚として数える。
    pub index: usize,
    /// コストのバッジが見えたか（[`crate::hand_layout::Position::seen`]）。偽の位置は同定しない。
    pub seen: bool,
    /// 同定したカードID（スタイル名は親カード）。同定できなければ `None`。
    pub card_id: Option<u32>,
    /// 一致した名前。表示どおり（カタログ名かスタイル名）。
    pub name: Option<String>,
    /// 名前の帯の見える部分の生のOCRテキスト。
    pub ocr: String,
    /// コストバッジの中心のx座標。フレーム幅に対する割合。
    pub cost_badge_x: f32,
    /// 画像照合によるカードID。マージンが `ART_MIN_MARGIN` 以上の場合に採用する。
    pub art_id: Option<u32>,
    /// 画像照合のマージン。他のカードの最良距離から、最良候補の距離を引いた値。
    pub art_conf: f32,
    /// OCRテキスト1文字あたりの名前照合コスト。
    /// 採用条件は0.42以下。
    /// 不採用の場合も記録し、採用条件との差を調べられるようにする。
    pub name_rate: Option<f32>,
    /// 一致した名前の、別カードの最良候補に対するマージン（大きいほどよい）。
    /// 受入閾値は0.9。
    /// `name_rate` と一緒に記録する。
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

/// 画像から認識した自分の手札。カードは左から右の順で、件数が手札の枚数。
#[derive(Clone, Debug, PartialEq)]
pub struct Hand {
    pub layout: HandLayout,
    pub cards: Vec<HandCard>,
}

/// カードのコストのバッジ。名前と絵はここを基準に切り出す。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CostBadge {
    pub cx: f32,
    pub cy: f32,
    /// 直径（画素）。
    pub d: f32,
}

/// 名前の帯の範囲。
/// コストバッジの中心を原点に、コストバッジの直径を単位とした座標（右向きのu、下向きのv）。
const BAR_U0: f32 = 0.50;
const BAR_U_END: f32 = 4.15;
const BAR_NEXT_MARGIN: f32 = 0.50;
const BAR_V0: f32 = -0.38;
const BAR_V1: f32 = 0.38;
/// OCR画像のコストバッジ直径あたりの出力画素（文字の高さは約0.3 d）。
const OCR_PX_PER_D: f32 = 135.0;

/// OCRに渡すカード名の画像。RGBAのピクセルと、末尾が他のカードに隠れている可能性を保持する。
pub struct Bar {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub truncated: bool,
}

/// `badge` の右側からカード名の画像を切り出し、OCR用に拡大する。
/// 次の位置 `next` があれば、そのバッジの手前で切る。
pub fn sample_bar(frame: &RgbaImage, badge: &CostBadge, next: Option<&CostBadge>) -> Bar {
    let b = *badge;
    let d = b.d;
    let mut u1 = BAR_U_END * d;
    let mut truncated = false;
    if let Some(n) = next {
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

/// バッジが見えた位置の名前の帯を左から順に切り出す。
/// 次のカードの名前が混ざらないよう、そのバッジが見えない場合も推定位置の手前で切る。
fn name_bars(frame: &RgbaImage, positions: &[Position]) -> Vec<Bar> {
    positions
        .iter()
        .enumerate()
        .filter(|(_, position)| position.seen)
        .map(|(i, position)| {
            let next = positions.get(i + 1).map(|next| &next.badge);
            sample_bar(frame, &position.badge, next)
        })
        .collect()
}

/// 手札の認識結果を左から順に作る。カードと名前の欄はバッジが見えた位置に限り `identify` で書き込む。
fn cards_at(
    positions: &[Position],
    frame_width: f32,
    mut identify: impl FnMut(&Position, &mut HandCard),
) -> Vec<HandCard> {
    positions
        .iter()
        .enumerate()
        .map(|(index, position)| {
            let mut card = HandCard {
                index,
                seen: position.seen,
                card_id: None,
                name: None,
                ocr: String::new(),
                cost_badge_x: position.badge.cx / frame_width,
                art_id: None,
                art_conf: 0.0,
                name_rate: None,
                name_margin: None,
            };
            if position.seen {
                identify(position, &mut card);
            }
            card
        })
        .collect()
}

/// 手札の並びを選び、見えた位置の名前をまとめてOCR処理してカタログと照合する。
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

    pub fn names(&self) -> &NameMatcher {
        &self.names
    }

    /// 手札を認識する。並びを言い切れなければ `None`。
    /// 名前を認識できない場合やカタログと照合できない場合は `card_id: None`。
    /// `timing` があれば計測結果も書き込む。
    pub fn read(&self, frame: &RgbaImage, timing: Option<&mut dyn std::io::Write>) -> Option<Hand> {
        let allowed = self.allowed.as_ref();
        let t0 = std::time::Instant::now();
        let arrangement = hand_layout::find(frame);
        let t_layout = t0.elapsed();
        let Some(arrangement) = arrangement else {
            if let Some(out) = timing {
                let _ = writeln!(
                    out,
                    "TIMING: layout {:.2}ms, no hand",
                    t_layout.as_secs_f64() * 1000.0
                );
            }
            return None;
        };
        let t1 = std::time::Instant::now();
        let positions = &arrangement.positions;
        let mut bars = name_bars(frame, positions);
        let t_sample = t1.elapsed();
        let t2 = std::time::Instant::now();
        let texts = self.recognize_bars(&mut bars);
        let t_ocr = t2.elapsed();

        let t3 = std::time::Instant::now();

        let mut read = bars.iter().zip(texts);
        let cards = cards_at(positions, frame.width() as f32, |position, card| {
            let (bar, ocr) = read.next().expect("a bar for every visible position");
            // 採用・不採用にかかわらずスコアを記録し、閾値との差を後から調べられるようにする。
            let ranked = self.names.rank(&ocr, bar.truncated);
            let m = ranked
                .as_ref()
                .filter(|(nm, _)| nm.accepted(&ocr))
                .map(|(nm, _)| nm.clone());
            (card.name_rate, card.name_margin) = ranked.as_ref().map_or((None, None), |(nm, _)| {
                (Some(nm.rate(&ocr)), Some(nm.margin()))
            });

            (card.art_id, card.art_conf) = if let Some(art) = &self.art {
                let (accepted, margin, _) = art.classify(frame, &position.badge, allowed);
                (accepted, margin)
            } else {
                (None, 0.0)
            };

            card.card_id = fuse(&m, card.art_id, &self.names, allowed.is_some());
            card.name = m
                .map(|m| m.name)
                .or_else(|| card.card_id.and_then(|id| self.names.name_of_id(id)));
            card.ocr = ocr;
        });
        let t_match = t3.elapsed();
        if let Some(out) = timing {
            let _ = writeln!(
                out,
                "TIMING: layout {:.2}ms, sample {:.2}ms, ocr {:.2}ms, match {:.2}ms, total {:.2}ms",
                t_layout.as_secs_f64() * 1000.0,
                t_sample.as_secs_f64() * 1000.0,
                t_ocr.as_secs_f64() * 1000.0,
                t_match.as_secs_f64() * 1000.0,
                t0.elapsed().as_secs_f64() * 1000.0,
            );
        }
        Some(Hand {
            layout: arrangement.layout,
            cards,
        })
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

/// カタログから手札の認識器を作る。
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
) -> Result<Option<HandReader>, HandBuildError> {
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

    let reader = HandReader::new(ocr, names)
        .with_art(art)
        .with_allowed(allowed);
    Ok(Some(reader))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 中心のx座標とバッジが見えたかどうかを指定する。直径は48画素。
    fn positions_of(items: &[(f32, bool)]) -> Vec<Position> {
        items
            .iter()
            .map(|&(cx, seen)| Position {
                badge: CostBadge {
                    cx,
                    cy: 100.0,
                    d: 48.0,
                },
                seen,
            })
            .collect()
    }

    #[test]
    fn a_position_without_a_visible_badge_has_no_card_and_no_name() {
        let positions = positions_of(&[(100.0, true), (250.0, false), (400.0, true)]);
        let cards = cards_at(&positions, 1000.0, |_, card| {
            card.card_id = Some(1);
            card.name = Some("name".to_string());
            card.ocr = "name".to_string();
            card.art_id = Some(1);
            card.art_conf = 2.0;
            card.name_rate = Some(0.1);
            card.name_margin = Some(3.0);
        });
        assert_eq!(cards.len(), 3);
        assert_eq!(
            cards[1],
            HandCard {
                index: 1,
                seen: false,
                card_id: None,
                name: None,
                ocr: String::new(),
                cost_badge_x: 0.25,
                art_id: None,
                art_conf: 0.0,
                name_rate: None,
                name_margin: None,
            }
        );
        assert_eq!((cards[0].card_id, cards[2].card_id), (Some(1), Some(1)));
    }

    /// 帯は中心の右24画素（直径の半分）から始まり、直径あたり135画素に拡大する。
    /// 次の位置が150画素先にあれば、その24画素手前で切る。拡大後の幅は `(126 - 24) * 135 / 48` を丸めた287画素。
    /// 次の位置が無ければ、直径の4.15倍の199.2画素先まで取る。拡大後の幅は `(199.2 - 24) * 135 / 48` を丸めた493画素。
    #[test]
    fn a_name_bar_stops_before_the_next_position_even_if_its_badge_is_not_seen() {
        let positions = positions_of(&[(100.0, true), (250.0, false), (400.0, true)]);
        let bars = name_bars(&RgbaImage::new(1000, 200), &positions);
        let widths: Vec<(u32, bool)> = bars.iter().map(|bar| (bar.w, bar.truncated)).collect();
        assert_eq!(widths, [(287, true), (493, false)]);
    }
}
