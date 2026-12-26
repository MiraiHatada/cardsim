//! 手札の配置と絵が変わらない位置では、最後に照合したときの同定結果を再利用する。
//!
//! 手札の並びの形・枚数・左からの番号で位置を区別し、位置ごとに切り出した画像とバッジの位置、同定結果を保存する。
//! 直前のフレームと比べ続けると、少しずつ絵が変わっても古い同定結果が残る。
//! そのため、同定結果を再利用したときは比較用の画像を更新しない。
//! 絵の一部だけの変化を見落とさないように、画像全体の平均ではなく区画ごとの差の最大値で判定する。

use cardsim_nerve::HandLayout;
use image::RgbaImage;

use crate::hand::{CostBadge, Identity};
use crate::layout::Place;

/// 最後の照合から許容するバッジの中心と切り出し矩形の各辺のずれ（1080pでの画素数）。
const MAX_MOVE: f32 = 1.5;
/// 区画の一辺の上限（1080pでの画素数）。
const BLOCK_SIDE: f32 = 8.0;
/// 絵に変化がないとみなす区画ごとの差の上限。各画素のRGB各成分について絶対差を取り、区画内で平均する。
const MAX_BLOCK_DIFF: f32 = 24.0;

/// 手札の位置ごとに最後に照合した画像と同定結果を保持する。同じ見本で連続したフレームを読む間だけ使う。
#[derive(Debug, Default)]
pub struct HandMemory {
    slots: Vec<Slot>,
}

/// 手札の位置を表す並びの形・枚数・左からの番号。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SlotKey {
    pub(crate) layout: HandLayout,
    pub(crate) count: usize,
    pub(crate) index: usize,
}

/// 現在のフレームと、比較・照合に使うバッジと矩形。
pub(crate) struct Sight<'a> {
    pub(crate) frame: &'a RgbaImage,
    pub(crate) badge: CostBadge,
    /// 照合に使う矩形 `[x0, y0, x1, y1]`。
    pub(crate) area: [u32; 4],
}

#[derive(Debug)]
struct Slot {
    key: SlotKey,
    size: (u32, u32),
    badge: CostBadge,
    area: [u32; 4],
    /// `area` 内の画素のRGB値（行優先）。
    pixels: Vec<u8>,
    identity: Identity,
}

impl HandMemory {
    /// 最後の照合でカードIDが得られ、そのときから配置と絵が変わっていなければ同定結果を返す。
    pub(crate) fn recall(&self, key: SlotKey, sight: &Sight) -> Option<Identity> {
        let slot = self.slots.iter().find(|slot| slot.key == key)?;
        let frame = sight.frame;
        let screen = Place::new(frame.width(), frame.height()).scale;
        let limit = MAX_MOVE * screen;
        let near = |a: f32, b: f32| (a - b).abs() <= limit;
        let unmoved = slot.size == frame.dimensions()
            && near(slot.badge.cx, sight.badge.cx)
            && near(slot.badge.cy, sight.badge.cy)
            && slot
                .area
                .iter()
                .zip(sight.area)
                .all(|(&old, new)| near(old as f32, new as f32));
        (unmoved && unchanged(frame, slot.area, &slot.pixels, screen)).then_some(slot.identity)
    }

    /// 照合した画像と同定結果を保存する。カードIDが得られなければ、その位置の記録を削除する。
    pub(crate) fn remember(&mut self, key: SlotKey, sight: &Sight, identity: Identity) {
        self.slots.retain(|slot| slot.key != key);
        if identity.card.is_err() {
            return;
        }
        let Some(pixels) = pixels_of(sight.frame, sight.area) else {
            return;
        };
        self.slots.push(Slot {
            key,
            size: sight.frame.dimensions(),
            badge: sight.badge,
            area: sight.area,
            pixels,
            identity,
        });
    }
}

/// `area` の行ごとのRGBA。画面からはみ出すか空なら `None`。
fn rows(frame: &RgbaImage, area: [u32; 4]) -> Option<impl Iterator<Item = &[u8]>> {
    let [x0, y0, x1, y1] = area;
    if x0 >= x1 || y0 >= y1 || x1 > frame.width() || y1 > frame.height() {
        return None;
    }
    let stride = 4 * frame.width() as usize;
    let (from, to) = (4 * x0 as usize, 4 * x1 as usize);
    let raw: &[u8] = frame.as_raw();
    Some((y0 as usize..y1 as usize).map(move |y| &raw[y * stride + from..y * stride + to]))
}

fn pixels_of(frame: &RgbaImage, area: [u32; 4]) -> Option<Vec<u8>> {
    Some(
        rows(frame, area)?
            .flat_map(|row| row.as_chunks::<4>().0.iter().flat_map(|pixel| &pixel[..3]))
            .copied()
            .collect(),
    )
}

/// 照合時と同じ `area` を `pixels` と比較し、すべての区画で差が [`MAX_BLOCK_DIFF`] 以下なら変化なしと判定する。
fn unchanged(frame: &RgbaImage, area: [u32; 4], pixels: &[u8], screen: f32) -> bool {
    let Some(now) = rows(frame, area) else {
        return false;
    };
    let now: Vec<&[u8]> = now.collect();
    let [x0, y0, x1, y1] = area;
    let (width, height) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let side = (BLOCK_SIDE * screen).round().max(1.0) as usize;
    let (columns, lines) = (width.div_ceil(side), height.div_ceil(side));
    for line in 0..lines {
        let (top, bottom) = (line * height / lines, (line + 1) * height / lines);
        for column in 0..columns {
            let (left, right) = (column * width / columns, (column + 1) * width / columns);
            let mut sum = 0u64;
            for y in top..bottom {
                let old = &pixels[3 * (y * width + left)..3 * (y * width + right)];
                let new = &now[y][4 * left..4 * right];
                for (old, new) in old.as_chunks::<3>().0.iter().zip(new.as_chunks::<4>().0) {
                    sum += old
                        .iter()
                        .zip(new)
                        .map(|(&a, &b)| u64::from(a.abs_diff(b)))
                        .sum::<u64>();
                }
            }
            let values = (bottom - top) * (right - left) * 3;
            if sum as f64 > f64::from(MAX_BLOCK_DIFF) * values as f64 {
                return false;
            }
        }
    }
    true
}
