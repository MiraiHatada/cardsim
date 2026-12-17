//! 要素ごとの変化の判定。
//!
//! 要素ごとに画像を切り出し、`INTER_AREA` で幅96（盤面は144）に縮めてから比べる。
//! 切り出せない要素があっても、ほかの要素の変化は判定する。

use cardsim_cv::Image8Buf;
use cardsim_cv::imgproc::{self, Interpolation, rgb_to_gray};

use crate::layout::{Anchor, PixelRect, Place, Region};
use crate::marks::crop_rgba_rgb;
use crate::serve::Frame;

/// 画面内で変化を判定する要素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    MyPp,
    EnemyPp,
    MyCount,
    EnemyCount,
    MyLife,
    EnemyLife,
    TurnButton,
    Board,
    Hand,
    Left,
}

/// 要素の矩形・縮小後の幅・しきい値。しきい値は8ビットの画素値の平均絶対差で表す。
#[derive(Clone, Copy, Debug)]
pub struct ElementSite {
    pub id: Element,
    pub region: Region,
    pub width: u32,
    pub threshold: f32,
}

impl ElementSite {
    const fn new(id: Element, region: Region, width: u32, threshold: f32) -> Self {
        Self {
            id,
            region,
            width,
            threshold,
        }
    }
}

/// 要素の表。しきい値は年表のある撮影で決めた。
pub const ELEMENT_SITES: &[ElementSite] = &[
    ElementSite::new(
        Element::MyPp,
        Region::anchored(1610, 605, 1905, 680, Anchor::End, Anchor::Centre),
        96,
        4.0,
    ),
    ElementSite::new(
        Element::EnemyPp,
        Region::anchored(1610, 262, 1905, 358, Anchor::End, Anchor::Centre),
        96,
        4.0,
    ),
    ElementSite::new(
        Element::MyCount,
        Region::anchored(30, 990, 340, 1052, Anchor::Start, Anchor::End),
        96,
        4.0,
    ),
    ElementSite::new(
        Element::EnemyCount,
        Region::anchored(1610, 40, 1890, 100, Anchor::End, Anchor::Start),
        96,
        4.0,
    ),
    ElementSite::new(
        Element::MyLife,
        Region::anchored(1125, 745, 1215, 845, Anchor::Centre, Anchor::End),
        96,
        4.0,
    ),
    ElementSite::new(
        Element::EnemyLife,
        Region::anchored(1090, 45, 1175, 140, Anchor::Centre, Anchor::Start),
        96,
        4.0,
    ),
    ElementSite::new(
        Element::TurnButton,
        Region::anchored(1630, 370, 1860, 590, Anchor::End, Anchor::Centre),
        96,
        6.0,
    ),
    ElementSite::new(
        Element::Board,
        Region::anchored(380, 250, 1540, 730, Anchor::Centre, Anchor::Centre),
        144,
        4.0,
    ),
    ElementSite::new(
        Element::Hand,
        Region::anchored(380, 880, 1600, 1080, Anchor::Centre, Anchor::End),
        96,
        4.0,
    ),
    ElementSite::new(
        Element::Left,
        Region::anchored(40, 480, 470, 900, Anchor::Start, Anchor::Centre),
        96,
        4.0,
    ),
];

/// 要素の縮めた絵を作る。切り取れないか縮められなければ `None`。
pub fn element_image(frame: &Frame, place: &Place, site: ElementSite) -> Option<Vec<u8>> {
    let rect = place.rect(&site.region)?;
    let (width, height) = shrunk_size(rect, site.width);
    shrink_rgba(&frame.rgba, frame.width, frame.height, rect, width, height)
        .map(|image| image.data().to_vec())
}

/// 縮小後の幅と高さ。高さは幅と矩形の縦横比から求め、最低8画素とする。
pub fn shrunk_size(rect: PixelRect, width: u32) -> (usize, usize) {
    let w = width as usize;
    let h = ((width as f32 * rect.height() as f32 / rect.width().max(1) as f32).round() as usize)
        .max(8);
    (w, h)
}

/// RGBAの絵の矩形を灰色にして、指定の大きさへ `INTER_AREA` で縮める。
fn shrink_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    rect: PixelRect,
    out_width: usize,
    out_height: usize,
) -> Option<Image8Buf> {
    let expected = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if rgba.len() != expected || rect.x1 > width || rect.y1 > height {
        return None;
    }
    let crop_width = rect.width() as usize;
    let crop_height = rect.height() as usize;
    if crop_width == 0 || crop_height == 0 {
        return None;
    }
    let rgb = crop_rgba_rgb(rgba, width, height, rect)?;
    let gray = rgb_to_gray(rgb.view())?;
    imgproc::resize(gray.view(), out_width, out_height, Interpolation::Area)
}

/// 画素値の平均絶対差（0..=255）。空または長さの異なる画像は無限大を返す。
pub fn mean_abs_diff(a: &[u8], b: &[u8]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return f32::INFINITY;
    }
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| u64::from(x.abs_diff(y)))
        .sum();
    sum as f32 / a.len() as f32
}

/// フレームを保存した理由。`index.jsonl` の `reason` 欄に書く語を持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveReason {
    /// 最初のフレーム、または要素が落ち着いた。
    Stable,
    /// 前の `Stable` か `Gap` の保存から `max_gap_ms` 以上たっても保存していない。
    Gap,
    /// 場面の行を出したフレーム。
    Scene,
}

impl SaveReason {
    pub fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Gap => "gap",
            Self::Scene => "scene",
        }
    }
}

/// 1回の変化の判定の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeOutcome {
    /// どれかの要素が落ち着いた。
    pub settled: bool,
    /// 間隔で残すフレーム。
    pub gap: bool,
}

struct ElementState {
    site: ElementSite,
    prev: Option<Vec<u8>>,
    settled: Option<Vec<u8>>,
    saved: Option<Vec<u8>>,
    steady_run: u32,
}

/// 要素ごとに落ち着いたかを判定し、間隔による保存が必要かも判定する。
pub struct ChangeDetector {
    pub stable_frames: u32,
    pub max_gap_ms: u64,
    elements: Vec<ElementState>,
    last_save_ms: Option<u64>,
}

impl ChangeDetector {
    /// 静止の判定に必要な枚数と、間隔による保存までの時間を指定する。
    pub fn new(stable_frames: u32, max_gap_ms: u64) -> Self {
        Self {
            stable_frames: stable_frames.max(1),
            max_gap_ms,
            elements: ELEMENT_SITES
                .iter()
                .map(|site| ElementState {
                    site: *site,
                    prev: None,
                    settled: None,
                    saved: None,
                    steady_run: 0,
                })
                .collect(),
            last_save_ms: None,
        }
    }

    /// 落ち着いた要素があるか、間隔による保存の条件を満たすかを返す。
    pub fn push(&mut self, frame: &Frame, now_ms: u64) -> ChangeOutcome {
        self.push_rgba(&frame.rgba, frame.width, frame.height, now_ms)
    }

    /// RGBAの画素と大きさを直接渡して1枚を判定する。
    pub fn push_rgba(
        &mut self,
        rgba: &[u8],
        width: u32,
        height: u32,
        now_ms: u64,
    ) -> ChangeOutcome {
        let place = Place::new(width, height);
        let mut settled = false;
        let mut gap_changed = false;
        let mut current: Vec<Option<Vec<u8>>> = Vec::with_capacity(self.elements.len());

        for state in &mut self.elements {
            let Some(rect) = place.rect(&state.site.region) else {
                current.push(None);
                continue;
            };
            let (out_width, out_height) = shrunk_size(rect, state.site.width);
            let Some(image) = shrink_rgba(rgba, width, height, rect, out_width, out_height) else {
                current.push(None);
                continue;
            };
            let current_image = image.data().to_vec();
            if let Some(saved) = &state.saved {
                if mean_abs_diff(saved, &current_image) > state.site.threshold {
                    gap_changed = true;
                }
            } else {
                gap_changed = true;
            }

            match &state.prev {
                None => {
                    state.prev = Some(current_image.clone());
                    state.settled = Some(current_image.clone());
                    state.steady_run = 0;
                    settled = true;
                }
                Some(prev) => {
                    let moved = mean_abs_diff(prev, &current_image) > state.site.threshold;
                    if moved {
                        state.steady_run = 0;
                    } else {
                        state.steady_run = state.steady_run.saturating_add(1);
                    }
                    let same_as_prev = !moved;
                    let different_from_settled = state.settled.as_ref().is_none_or(|last| {
                        mean_abs_diff(last, &current_image) > state.site.threshold
                    });
                    if same_as_prev
                        && state.steady_run >= self.stable_frames
                        && different_from_settled
                    {
                        state.settled = Some(current_image.clone());
                        state.steady_run = 0;
                        settled = true;
                    }
                    state.prev = Some(current_image.clone());
                }
            }
            current.push(Some(current_image));
        }

        let gap = !settled && gap_changed && self.gap_due(now_ms);
        if settled || gap {
            for (state, image) in self.elements.iter_mut().zip(current) {
                state.saved = image;
            }
            self.last_save_ms = Some(now_ms);
        }
        ChangeOutcome { settled, gap }
    }

    /// 前の保存から `max_gap_ms` 以上たったか。`max_gap_ms` が0なら常に偽。
    fn gap_due(&self, now_ms: u64) -> bool {
        if self.max_gap_ms == 0 {
            return false;
        }
        self.last_save_ms
            .is_none_or(|last| now_ms.saturating_sub(last) >= self.max_gap_ms)
    }
}
