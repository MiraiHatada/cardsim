//! 自分の手札のカードIDを認識する。
//!
//! 手札の並びとコストバッジの位置は [`crate::hand_layout`] が求める。
//! バッジが見えたカードは、名前の帯の下から画面の下端までを切り出して [`crate::gallery`] の見本と照合する。
//! 横はバッジの少し左から次のバッジの手前まで。最後のカードは絵の右端まで。
//! 点数、倍率、傾き、バッジの位置が基準を満たせばカードIDを返す。
//! デッキ・クラス・対戦形式で候補を絞らない。
//! [`crate::hand_memory::HandMemory`] を渡した場合だけ、最後に照合したときの同定結果を再利用する。

use cardsim_core::CardId;
use cardsim_cv::Image8;
use cardsim_cv::imgproc::{self, Interpolation};
use cardsim_nerve::{HandLayout, Unidentified};
use image::RgbaImage;

use crate::gallery::Gallery;
use crate::hand_layout::{self, Arrangement};
use crate::hand_memory::{HandMemory, Sight, SlotKey};
use crate::identify::{ANSWER_INLIERS, Matched, NO_MATCH_INLIERS};
use crate::layout::Place;

/// 公式のカード画像の幅と高さ（画素）。
const OFFICIAL_SIZE: [f32; 2] = [530.0, 687.0];
/// 公式のカード画像でのコストバッジの中心（画素）。
const COST_BADGE: [f32; 2] = [63.5, 109.0];

/// バッジの中心から切り出しの左端までの距離（直径に対する比）。
const CROP_LEFT: f32 = 0.1;
/// バッジの中心から名前の帯の下端までの距離（直径に対する比）。ここを切り出しの上端にする。
const CROP_TOP: f32 = 0.475;
/// 次のバッジの中心から切り出しの右端まで左に戻る距離（直径に対する比）。次のカードの絵を混ぜない。
const CROP_NEXT: f32 = 0.5;

/// 1080pの画面での公式画像に対する倍率。順に大きい並びと小さい並び。
const RAISED_SCALE: f32 = 0.50;
const LOWERED_SCALE: f32 = 0.33;
/// 倍率が並びの値から外れてよい割合。つかんで拡大したカードは0.61になる。
const SCALE_TOLERANCE: f32 = 0.15;
/// バッジの中心のずれの上限。カードの幅に対する比。
const MAX_BADGE_OFFSET: f32 = 0.10;
/// 傾きの上限（度）。大きい並びは弧を描き、端のカードほど傾く。
/// 撮影で測った傾きは大きい並びで最大5.4度、小さい並びで最大3.7度。
const RAISED_MAX_ROTATION: f32 = 8.0;
const LOWERED_MAX_ROTATION: f32 = 6.0;

/// 絵を切り出す基準になるコストバッジ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CostBadge {
    pub cx: f32,
    pub cy: f32,
    /// 直径（画素）。
    pub d: f32,
}

/// 手札の位置ごとのカードの認識結果。
#[derive(Clone, Debug, PartialEq)]
pub struct HandCard {
    /// 手札の左からの位置（0オリジン）。コストのバッジが見えない位置も1枚として数える。
    pub index: usize,
    /// コストのバッジが見えたか（[`crate::hand_layout::Position::seen`]）。偽の位置は同定しない。
    pub seen: bool,
    /// コストバッジの中心のx座標。フレーム幅に対する割合。
    pub cost_badge_x: f32,
    /// 同定結果。バッジが見えない場合や見本が無い場合は `None`。
    pub identity: Option<Identity>,
}

/// 手札のカードの同定結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    /// 答えたカードID、または同定できなかった理由。
    pub card: Result<CardId, Unidentified>,
    /// 相似変換で対応した特徴の数。対応する見本がなければ0。
    pub inliers: u32,
}

/// 画像から認識した自分の手札。カードは左から右の順で、件数が手札の枚数。
#[derive(Clone, Debug, PartialEq)]
pub struct Hand {
    pub layout: HandLayout,
    pub cards: Vec<HandCard>,
}

fn expected_scale(layout: HandLayout) -> f32 {
    match layout {
        HandLayout::Raised => RAISED_SCALE,
        HandLayout::Lowered => LOWERED_SCALE,
    }
}

fn max_rotation(layout: HandLayout) -> f32 {
    match layout {
        HandLayout::Raised => RAISED_MAX_ROTATION,
        HandLayout::Lowered => LOWERED_MAX_ROTATION,
    }
}

/// 位置 `index` のカードの照合に使う矩形 `[x0, y0, x1, y1]`（画素座標）。
/// 次の位置があれば、そのバッジが見えなくても手前で切る。最後の位置は公式の絵の右端が来る所まで。
pub fn crop_area(frame: &RgbaImage, arrangement: &Arrangement, index: usize) -> [u32; 4] {
    let positions = &arrangement.positions;
    let badge = positions[index].badge;
    let screen = Place::new(frame.width(), frame.height()).scale;
    let right = match positions.get(index + 1) {
        Some(next) => next.badge.cx - CROP_NEXT * next.badge.d,
        None => {
            badge.cx
                + (OFFICIAL_SIZE[0] - COST_BADGE[0]) * expected_scale(arrangement.layout) * screen
        }
    };
    let pixel = |value: f32| value.round().max(0.0) as u32;
    [
        pixel(badge.cx - CROP_LEFT * badge.d),
        pixel(badge.cy + CROP_TOP * badge.d),
        pixel(right).min(frame.width()),
        frame.height(),
    ]
}

/// 公式画像から画面に写したバッジの中心と、画面で検出した中心との距離。画面上のカードの幅に対する比。
#[must_use]
pub fn badge_offset(matched: &Matched, badge: &CostBadge) -> f32 {
    let [x, y] = matched.screen_of([
        COST_BADGE[0] / OFFICIAL_SIZE[0] * matched.size[0],
        COST_BADGE[1] / OFFICIAL_SIZE[1] * matched.size[1],
    ]);
    (x - badge.cx).hypot(y - badge.cy) / (matched.scale * matched.size[0])
}

/// 絵の倍率、傾き、バッジの位置が手札の並びに合うか。`screen` は1080pに対する画面の倍率。
fn placed(matched: &Matched, badge: &CostBadge, layout: HandLayout, screen: f32) -> bool {
    let scale = matched.scale / screen / expected_scale(layout);
    (scale - 1.0).abs() <= SCALE_TOLERANCE
        && matched.rotation.abs() <= max_rotation(layout)
        && badge_offset(matched, badge) <= MAX_BADGE_OFFSET
}

/// 照合結果からカードIDを判定する。
///
/// バッジからカードの位置は分かっているので、点が低ければ該当する見本が無いと判定する。
/// 隣のカードやつかんだカードの絵と一致することがあるため、点が高くても絵の位置や倍率、傾きが合わなければIDを返さない。
fn judge(
    matched: Option<&Matched>,
    badge: &CostBadge,
    layout: HandLayout,
    screen: f32,
) -> Identity {
    let inliers = matched.map_or(0, |m| m.inliers);
    let card = match matched {
        Some(m) if inliers >= ANSWER_INLIERS && placed(m, badge, layout, screen) => Ok(m.card),
        _ if inliers <= NO_MATCH_INLIERS => Err(Unidentified::NoMatch),
        _ => Err(Unidentified::Unclear),
    };
    Identity { card, inliers }
}

/// 画面の `area` を照合する。1080pより大きい画面では照合時間を短くするため、切り出した絵を1080p相当に縮める。
/// 縮めると、隣のカードに隠れて細い帯しか見えないカードは点が下がり、同定できなくなることがある。
/// 照合後、絵の中心座標と倍率を元の画面に合わせて戻す。
fn identify_at_1080p(
    frame: &RgbaImage,
    area: [u32; 4],
    screen: f32,
    gallery: &Gallery,
) -> Option<Matched> {
    if screen <= 1.0 {
        return gallery.identify(frame, area);
    }
    let [x0, y0, x1, y1] = area;
    let width = x1.min(frame.width()).checked_sub(x0)?;
    let height = y1.min(frame.height()).checked_sub(y0)?;
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for y in y0..y0 + height {
        for x in x0..x0 + width {
            rgb.extend_from_slice(&frame.get_pixel(x, y).0[..3]);
        }
    }
    let shrunk = |length: u32| (length as f32 / screen).round().max(1.0) as u32;
    let (small_width, small_height) = (shrunk(width), shrunk(height));
    let resized = imgproc::resize(
        Image8::rgb(&rgb, width as usize, height as usize)?,
        small_width as usize,
        small_height as usize,
        Interpolation::Area,
    )?;
    let small = RgbaImage::from_fn(small_width, small_height, |x, y| {
        let at = 3 * (y * small_width + x) as usize;
        let data = resized.data();
        image::Rgba([data[at], data[at + 1], data[at + 2], 255])
    });
    let found = gallery.identify(&small, [0, 0, small_width, small_height])?;
    let factor = [
        width as f32 / small_width as f32,
        height as f32 / small_height as f32,
    ];
    Some(Matched {
        scale: found.scale * (factor[0] + factor[1]) / 2.0,
        center: [
            x0 as f32 + found.center[0] * factor[0],
            y0 as f32 + found.center[1] * factor[1],
        ],
        ..found
    })
}

/// 位置 `index` の絵を照合し、同定結果と最高点の見本の照合結果を返す。
pub fn identify_position(
    frame: &RgbaImage,
    arrangement: &Arrangement,
    index: usize,
    gallery: &Gallery,
) -> (Identity, Option<Matched>) {
    let screen = Place::new(frame.width(), frame.height()).scale;
    let matched = identify_at_1080p(frame, crop_area(frame, arrangement, index), screen, gallery);
    let badge = arrangement.positions[index].badge;
    let identity = judge(matched.as_ref(), &badge, arrangement.layout, screen);
    (identity, matched)
}

/// 並びの位置を左から順に読む。見本が無ければ同定しない。
pub fn read_arrangement(
    frame: &RgbaImage,
    arrangement: &Arrangement,
    gallery: Option<&Gallery>,
) -> Hand {
    hand_of(frame, arrangement, |index| {
        gallery.map(|gallery| identify_position(frame, arrangement, index, gallery).0)
    })
}

/// [`read_arrangement`] と違い、配置と絵が変わらない位置では `memory` の同定結果を再利用する。
/// 照合した位置の `memory` を更新し、手札と、同定結果を再利用した位置の数を返す。
pub fn read_arrangement_remembering(
    frame: &RgbaImage,
    arrangement: &Arrangement,
    gallery: Option<&Gallery>,
    memory: &mut HandMemory,
) -> (Hand, usize) {
    recall_or_identify(frame, arrangement, memory, |index| {
        gallery.map(|gallery| identify_position(frame, arrangement, index, gallery).0)
    })
}

/// `memory` の同定結果を使えない位置だけに `identify` を適用する。
fn recall_or_identify(
    frame: &RgbaImage,
    arrangement: &Arrangement,
    memory: &mut HandMemory,
    mut identify: impl FnMut(usize) -> Option<Identity>,
) -> (Hand, usize) {
    let mut recalled = 0;
    let hand = hand_of(frame, arrangement, |index| {
        let key = SlotKey {
            layout: arrangement.layout,
            count: arrangement.positions.len(),
            index,
        };
        let sight = Sight {
            frame,
            badge: arrangement.positions[index].badge,
            area: crop_area(frame, arrangement, index),
        };
        if let Some(identity) = memory.recall(key, &sight) {
            recalled += 1;
            return Some(identity);
        }
        let identity = identify(index)?;
        memory.remember(key, &sight, identity);
        Some(identity)
    });
    (hand, recalled)
}

/// バッジが見えた位置だけに `identify` を適用し、見えなかった位置も含めて手札を返す。
fn hand_of(
    frame: &RgbaImage,
    arrangement: &Arrangement,
    mut identify: impl FnMut(usize) -> Option<Identity>,
) -> Hand {
    let cards = arrangement
        .positions
        .iter()
        .enumerate()
        .map(|(index, position)| HandCard {
            index,
            seen: position.seen,
            cost_badge_x: position.badge.cx / frame.width() as f32,
            identity: position.seen.then(|| identify(index)).flatten(),
        })
        .collect();
    Hand {
        layout: arrangement.layout,
        cards,
    }
}

/// 手札を認識する。並びを判定できなければ `None`。
/// `timing` があれば計測結果も書き込む。
pub fn read(
    frame: &RgbaImage,
    gallery: Option<&Gallery>,
    timing: Option<&mut dyn std::io::Write>,
) -> Option<Hand> {
    read_with(frame, gallery, None, timing)
}

/// [`read`] と違い、配置と絵が変わらない位置では `memory` の同定結果を再利用する。
/// 手札が見えないフレームでは `memory` を更新しない。
pub fn read_remembering(
    frame: &RgbaImage,
    gallery: Option<&Gallery>,
    memory: &mut HandMemory,
    timing: Option<&mut dyn std::io::Write>,
) -> Option<Hand> {
    read_with(frame, gallery, Some(memory), timing)
}

fn read_with(
    frame: &RgbaImage,
    gallery: Option<&Gallery>,
    memory: Option<&mut HandMemory>,
    timing: Option<&mut dyn std::io::Write>,
) -> Option<Hand> {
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
    let (hand, recalled) = match memory {
        Some(memory) => {
            let (hand, recalled) =
                read_arrangement_remembering(frame, &arrangement, gallery, memory);
            (hand, Some(recalled))
        }
        None => (read_arrangement(frame, &arrangement, gallery), None),
    };
    if let Some(out) = timing {
        let recalled = recalled.map_or_else(String::new, |n| format!(", recalled {n}"));
        let _ = writeln!(
            out,
            "TIMING: layout {:.2}ms, identify {:.2}ms, total {:.2}ms{recalled}",
            t_layout.as_secs_f64() * 1000.0,
            t1.elapsed().as_secs_f64() * 1000.0,
            t0.elapsed().as_secs_f64() * 1000.0,
        );
    }
    Some(hand)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gallery::Look;
    use crate::hand_layout::Position;

    /// 1080pの大きい並びでバッジの中心を `(500, 800)` に置く。
    /// 絵の中心はバッジの中心から公式画像で `(201.5, 231.065)`、画面ではその0.5倍だけ右下にある。
    fn matched(inliers: u32) -> Matched {
        Matched {
            sample: 0,
            card: CardId::new(10_001_110),
            look: Look::Normal,
            inliers,
            scale: 0.5,
            rotation: 0.0,
            center: [600.75, 915.5325],
            size: OFFICIAL_SIZE,
        }
    }

    const BADGE: CostBadge = CostBadge {
        cx: 500.0,
        cy: 800.0,
        d: 48.0,
    };

    /// 直径48画素のバッジなら、切り出しは中心の左4.8画素と下22.8画素から。
    /// 次の位置があれば、そのバッジが見えなくても24画素手前で切る。
    /// 最後の位置は公式の絵の右端まで。バッジからの距離は1080pの大きい並びで `466.5 * 0.5 = 233.25` 画素。
    /// 1440pの小さい並びでは `466.5 * 0.33 * 4 / 3 = 205.26` 画素。
    #[test]
    fn the_crop_stops_before_the_next_badge_even_if_it_is_not_seen() {
        let arrangement = |layout, badges: &[(f32, f32, f32, bool)]| Arrangement {
            layout,
            positions: badges
                .iter()
                .map(|&(cx, cy, d, seen)| Position {
                    badge: CostBadge { cx, cy, d },
                    seen,
                })
                .collect(),
        };
        let raised = arrangement(
            HandLayout::Raised,
            &[(500.0, 900.0, 48.0, true), (700.0, 900.0, 48.0, false)],
        );
        let frame = RgbaImage::new(1920, 1080);
        assert_eq!(crop_area(&frame, &raised, 0), [495, 923, 676, 1080]);
        assert_eq!(crop_area(&frame, &raised, 1), [695, 923, 933, 1080]);

        let lowered = arrangement(HandLayout::Lowered, &[(1000.0, 1200.0, 41.0, true)]);
        let large = RgbaImage::new(2560, 1440);
        assert_eq!(crop_area(&large, &lowered, 0), [996, 1219, 1205, 1440]);
        // 画面の右端を超える位置は右端で切る。
        let edge = arrangement(HandLayout::Raised, &[(1800.0, 900.0, 48.0, true)]);
        assert_eq!(crop_area(&frame, &edge, 0), [1795, 923, 1920, 1080]);
    }

    fn answer(matched: Option<Matched>) -> Result<u32, Unidentified> {
        judge(matched.as_ref(), &BADGE, HandLayout::Raised, 1.0)
            .card
            .map(CardId::raw)
    }

    /// 再利用した位置の数は、照合の結果を捨てても増える。照合にかかる時間を省けたかは、照合した回数で確かめる。
    #[test]
    fn a_position_whose_art_did_not_change_is_not_matched_again() {
        let arrangement = Arrangement {
            layout: HandLayout::Raised,
            positions: vec![Position {
                badge: BADGE,
                seen: true,
            }],
        };
        let mut memory = HandMemory::default();
        let mut matched_times = 0;
        let mut read = |level: u8| {
            let frame = RgbaImage::from_pixel(1920, 1080, image::Rgba([level, level, level, 255]));
            recall_or_identify(&frame, &arrangement, &mut memory, |_| {
                matched_times += 1;
                Some(judge(Some(&matched(100)), &BADGE, HandLayout::Raised, 1.0))
            });
            matched_times
        };
        assert_eq!([read(50), read(50), read(200), read(200)], [1, 1, 2, 2]);
    }

    #[test]
    fn the_score_decides_between_an_answer_no_match_and_unclear() {
        assert_eq!(answer(Some(matched(20))), Ok(10_001_110));
        for inliers in [19, 11] {
            assert_eq!(
                answer(Some(matched(inliers))),
                Err(Unidentified::Unclear),
                "{inliers}"
            );
        }
        assert_eq!(answer(Some(matched(10))), Err(Unidentified::NoMatch));
        assert_eq!(answer(None), Err(Unidentified::NoMatch));
    }

    /// カードの幅が265画素なら、バッジの中心が26.5画素を超えてずれた場合はIDを返さない。
    #[test]
    fn a_badge_that_lands_away_from_the_seen_badge_is_unclear() {
        let shifted = |dx: f32, dy: f32| {
            let mut m = matched(100);
            m.center = [600.75 + dx, 915.5325 + dy];
            answer(Some(m))
        };
        assert_eq!(shifted(26.0, 0.0), Ok(10_001_110));
        assert_eq!(shifted(0.0, -26.0), Ok(10_001_110));
        assert_eq!(shifted(27.0, 0.0), Err(Unidentified::Unclear));
        assert_eq!(shifted(0.0, -27.0), Err(Unidentified::Unclear));
    }

    #[test]
    fn a_scale_away_from_the_layout_is_unclear() {
        // 倍率を変えてもバッジの中心は `(500, 800)` に固定する。
        let scaled = |scale: f32| {
            let mut m = matched(100);
            m.scale = scale;
            m.center = [500.0 + 201.5 * scale, 800.0 + 231.065 * scale];
            answer(Some(m))
        };
        assert_eq!(scaled(0.43), Ok(10_001_110));
        assert_eq!(scaled(0.57), Ok(10_001_110));
        assert_eq!(scaled(0.42), Err(Unidentified::Unclear));
        assert_eq!(scaled(0.61), Err(Unidentified::Unclear));
    }

    #[test]
    fn a_tilt_that_the_layout_cannot_have_is_unclear() {
        // バッジの中心から絵の中心へのベクトル `(201.5, 231.065)` に並びごとの倍率を掛けて回転する。
        let turned = |layout: HandLayout, degrees: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            let mut m = matched(100);
            m.scale = expected_scale(layout);
            let [x, y] = [201.5 * m.scale, 231.065 * m.scale];
            m.rotation = degrees;
            m.center = [500.0 + cos * x - sin * y, 800.0 + sin * x + cos * y];
            judge(Some(&m), &BADGE, layout, 1.0).card.map(CardId::raw)
        };
        assert_eq!(turned(HandLayout::Raised, 7.0), Ok(10_001_110));
        assert_eq!(turned(HandLayout::Raised, -7.0), Ok(10_001_110));
        assert_eq!(turned(HandLayout::Raised, 9.0), Err(Unidentified::Unclear));
        assert_eq!(turned(HandLayout::Lowered, 5.0), Ok(10_001_110));
        assert_eq!(turned(HandLayout::Lowered, 7.0), Err(Unidentified::Unclear));
    }
}
