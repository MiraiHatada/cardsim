//! 乱数で作った模様を画面に描き、クレストと信仰の認識結果を確かめる。
//!
//! 枠の中心には実装の定数ではなく、撮影から求めた1080pの座標を使う。

use cardsim_cards::CrestCrop;
use cardsim_core::CardId;
use cardsim_nerve::{CrestCount, CrestSlot, Crests};
use cardsim_vision::crests::{CREST_TILE, CrestReader, CrestSample};
use cardsim_vision::digits::Digits;
use image::{Rgb, RgbImage, Rgba, RgbaImage};

const DIGITS: &[u8] = include_bytes!("../../../assets/recognition/digits.bin");

/// 相手の枠の中心。クレストが付いた順。
const ENEMY: [(f32, f32); 5] = [
    (1535.0, 71.2),
    (1430.5, 71.2),
    (1326.5, 71.2),
    (1482.5, 155.8),
    (1378.5, 155.3),
];
/// 手札を上げた形の自分の枠の中心。
const RAISED: [(f32, f32); 5] = [
    (79.0, 869.3),
    (182.3, 868.8),
    (288.0, 869.3),
    (131.0, 785.3),
    (235.3, 785.3),
];
/// 手札を下げた形の自分の枠の中心。
const LOWERED: [(f32, f32); 5] = [
    (79.0, 935.05),
    (182.3, 934.55),
    (288.0, 935.05),
    (131.0, 851.05),
    (235.3, 851.05),
];
/// 丸の縁の内径の半分。
const RADIUS: f32 = 35.0;
/// 模様の切り方。
const CROP_X: u32 = 500;
const CROP_Y: u32 = 400;
const CROP_DIAMETER: u32 = 400;

/// 種で決まる擬似乱数。
fn noise(seed: u64, x: u32, y: u32) -> u8 {
    let mut value = seed
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(u64::from(x) << 32 | u64::from(y));
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (value >> 56) as u8
}

/// 30画素間隔の格子点の色を補間し、カードの絵と同じ大きさの模様を作る。
fn art(seed: u64) -> RgbImage {
    const CELL: u32 = 30;
    RgbImage::from_fn(530, 687, |x, y| {
        let (gx, gy) = (x / CELL, y / CELL);
        let (fx, fy) = (
            (x % CELL) as f32 / CELL as f32,
            (y % CELL) as f32 / CELL as f32,
        );
        Rgb(std::array::from_fn(|channel| {
            let at = |dx, dy| f32::from(noise(seed * 3 + channel as u64, gx + dx, gy + dy));
            let top = at(0, 0) + (at(1, 0) - at(0, 0)) * fx;
            let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * fx;
            (top + (bottom - top) * fy).round() as u8
        }))
    })
}

/// `share` の割合で `other` を混ぜた絵。
fn blend(base: &RgbImage, other: &RgbImage, share: f32) -> RgbImage {
    RgbImage::from_fn(base.width(), base.height(), |x, y| {
        let (a, b) = (base.get_pixel(x, y).0, other.get_pixel(x, y).0);
        Rgb(std::array::from_fn(|i| {
            (f32::from(a[i]) * (1.0 - share) + f32::from(b[i]) * share).round() as u8
        }))
    })
}

/// 絵の見本。`id` の末尾を0にした値が付与元のカードIDになる [fact:card-id.parent]。
fn sample(id: u32, art: &RgbImage) -> CrestSample {
    let crop = CrestCrop {
        crest: CardId::new(id),
        evolved: false,
        x: CROP_X,
        y: CROP_Y,
        diameter: CROP_DIAMETER,
    };
    CrestSample::from_art(art, &crop)
}

fn digits() -> Digits {
    Digits::from_bytes(DIGITS).expect("the embedded digit samples")
}

fn reader(samples: &[CrestSample]) -> CrestReader {
    CrestReader::new(&digits(), samples).expect("the ring samples are in the digit samples")
}

/// 枠の輪が無く、わずかに明るさが異なる背景。
fn background() -> RgbaImage {
    RgbaImage::from_fn(1920, 1080, |x, y| {
        let value = 40 + noise(7, x, y) % 6;
        Rgba([value, value, value, 255])
    })
}

/// 空の枠の輪。撮影の枠と同じく、半径35と38の辺りに細い明るい線を2本引く。
fn ring(frame: &mut RgbaImage, (cx, cy): (f32, f32)) {
    for y in (cy - 41.0) as u32..=(cy + 41.0) as u32 {
        for x in (cx - 41.0) as u32..=(cx + 41.0) as u32 {
            let distance = (x as f32 - cx).hypot(y as f32 - cy);
            if (34.5..36.0).contains(&distance) || (37.5..39.0).contains(&distance) {
                frame.put_pixel(x, y, Rgba([150, 140, 120, 255]));
            }
        }
    }
}

/// 空の輪を覆う縁とその内側の絵を描く。画面の1画素には4×4点の平均を使う。
fn circle(frame: &mut RgbaImage, (cx, cy): (f32, f32), art: &RgbImage) {
    for y in (cy - 42.0) as u32..=(cy + 42.0) as u32 {
        for x in (cx - 42.0) as u32..=(cx + 42.0) as u32 {
            if (x as f32 - cx).hypot(y as f32 - cy) <= 41.0 {
                frame.put_pixel(x, y, Rgba([200, 170, 90, 255]));
            }
        }
    }
    let scale = CROP_DIAMETER as f32 / 1000.0 * art.width() as f32 / (2.0 * RADIUS);
    let centre = (
        CROP_X as f32 / 1000.0 * art.width() as f32,
        CROP_Y as f32 / 1000.0 * art.height() as f32,
    );
    for y in (cy - RADIUS).floor() as u32..=(cy + RADIUS).ceil() as u32 {
        for x in (cx - RADIUS).floor() as u32..=(cx + RADIUS).ceil() as u32 {
            if (x as f32 - cx).hypot(y as f32 - cy) > RADIUS {
                continue;
            }
            let mut sum = [0u32; 3];
            for i in 0..16u32 {
                let dx = x as f32 - cx + ((i % 4) as f32 + 0.5) / 4.0 - 0.5;
                let dy = y as f32 - cy + ((i / 4) as f32 + 0.5) / 4.0 - 0.5;
                let pixel = art.get_pixel(
                    (centre.0 + dx * scale).round() as u32,
                    (centre.1 + dy * scale).round() as u32,
                );
                for (sum, value) in sum.iter_mut().zip(pixel.0) {
                    *sum += u32::from(value);
                }
            }
            let [r, g, b] = sum.map(|sum| (sum / 16) as u8);
            frame.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
}

/// 両側の10枠すべてに輪を描いた画面。自分の側は `mine` の位置。
fn empty_board(mine: [(f32, f32); 5]) -> RgbaImage {
    let mut frame = background();
    for centre in ENEMY.into_iter().chain(mine) {
        ring(&mut frame, centre);
    }
    frame
}

fn read(frame: &RgbaImage, samples: &[CrestSample]) -> Crests {
    reader(samples).read(frame, &digits())
}

fn present(card: u32) -> CrestSlot {
    CrestSlot::Present {
        card: Some(CardId::new(card)),
        count: CrestCount::NoBadge,
    }
}

/// カードを答えず、空とも言わない。
fn assert_no_card(slot: CrestSlot) {
    assert!(
        matches!(
            slot,
            CrestSlot::Unknown | CrestSlot::Present { card: None, .. }
        ),
        "{slot:?}"
    );
}

#[test]
fn empty_rings_are_answered_as_empty() {
    let crests = read(&empty_board(RAISED), &[sample(90_000_011, &art(1))]);
    assert_eq!(crests.me, [CrestSlot::Empty; 5]);
    assert_eq!(crests.enemy, [CrestSlot::Empty; 5]);
}

#[test]
fn a_placed_circle_is_named_in_its_slot() {
    let (first, second) = (art(1), art(2));
    let mut frame = empty_board(RAISED);
    circle(&mut frame, RAISED[3], &first);
    circle(&mut frame, ENEMY[1], &second);
    let samples = [sample(90_000_011, &first), sample(90_000_021, &second)];
    let crests = read(&frame, &samples);
    let mut me = [CrestSlot::Empty; 5];
    me[3] = present(90_000_010);
    let mut enemy = [CrestSlot::Empty; 5];
    enemy[1] = present(90_000_020);
    assert_eq!(crests.me, me);
    assert_eq!(crests.enemy, enemy);
}

/// 丸の中心を通る縦軸と横軸に対して対称な絵なら、切り出した見本も左右対称かつ上下対称になる。
#[test]
fn a_sample_is_centred_on_the_pixel_of_the_table() {
    // 横500は265番の画素の中心、縦500は343番と344番の画素の境目。
    let art = RgbImage::from_fn(530, 687, |x, y| {
        let across = x.abs_diff(265);
        let down = (2 * y).abs_diff(687) / 2;
        Rgb([(across * 2 % 256) as u8, (down * 2 % 256) as u8, 0])
    });
    let crop = CrestCrop {
        crest: CardId::new(90_000_011),
        evolved: false,
        x: 500,
        y: 500,
        diameter: 200,
    };
    let sample = CrestSample::from_art(&art, &crop);
    let at = |row: usize, column: usize| &sample.rgb[(row * CREST_TILE + column) * 3..][..3];
    for row in 0..CREST_TILE {
        for column in 0..CREST_TILE {
            let far = CREST_TILE - 1;
            assert_eq!(at(row, column), at(row, far - column), "{row} {column}");
            assert_eq!(at(row, column), at(far - row, column), "{row} {column}");
        }
    }
}

#[test]
fn the_lowered_hand_moves_my_slots_down() {
    let first = art(1);
    let mut frame = empty_board(LOWERED);
    circle(&mut frame, LOWERED[0], &first);
    let crests = read(&frame, &[sample(90_000_011, &first)]);
    let mut me = [CrestSlot::Empty; 5];
    me[0] = present(90_000_010);
    assert_eq!(crests.me, me);
    assert_eq!(crests.enemy, [CrestSlot::Empty; 5]);
}

#[test]
fn a_circle_that_two_cards_nearly_share_names_neither() {
    let first = art(1);
    let near = blend(&first, &art(2), 0.2);
    let mut frame = empty_board(RAISED);
    circle(&mut frame, RAISED[0], &first);
    let samples = [sample(90_000_011, &first), sample(90_000_021, &near)];
    assert_no_card(read(&frame, &samples).me[0]);
}

#[test]
fn a_circle_only_similar_to_a_sample_is_not_named() {
    let first = art(1);
    let mut frame = empty_board(RAISED);
    circle(&mut frame, RAISED[0], &blend(&first, &art(2), 0.45));
    assert_no_card(read(&frame, &[sample(90_000_011, &first)]).me[0]);
}

#[test]
fn a_filled_slot_of_an_unknown_art_is_not_called_empty() {
    let mut frame = empty_board(RAISED);
    circle(&mut frame, RAISED[0], &art(5));
    circle(&mut frame, ENEMY[0], &art(6));
    let crests = read(&frame, &[sample(90_000_011, &art(1))]);
    assert_no_card(crests.me[0]);
    assert_no_card(crests.enemy[0]);
    assert_eq!(crests.me[1..], [CrestSlot::Empty; 4]);
}

#[test]
fn a_painted_over_slot_is_unknown() {
    let mut frame = empty_board(RAISED);
    let (cx, cy) = ENEMY[2];
    for y in cy as u32 - 46..=cy as u32 + 46 {
        for x in cx as u32 - 46..=cx as u32 + 46 {
            frame.put_pixel(x, y, Rgba([90, 90, 90, 255]));
        }
    }
    let crests = read(&frame, &[sample(90_000_011, &art(1))]);
    let mut enemy = [CrestSlot::Empty; 5];
    enemy[2] = CrestSlot::Unknown;
    assert_eq!(crests.enemy, enemy);
}

#[test]
fn a_screen_without_rings_tells_nothing() {
    let crests = read(&background(), &[sample(90_000_011, &art(1))]);
    assert_eq!(crests.me, [CrestSlot::Unknown; 5]);
    assert_eq!(crests.enemy, [CrestSlot::Unknown; 5]);
}

#[test]
fn a_badge_over_the_lower_right_does_not_hide_the_card() {
    let first = art(1);
    let mut frame = empty_board(RAISED);
    circle(&mut frame, RAISED[0], &first);
    let (cx, cy) = RAISED[0];
    for y in cy as u32 + 5..cy as u32 + 36 {
        for x in cx as u32 + 7..cx as u32 + 36 {
            let value = if noise(9, x / 6, y / 6) < 128 {
                20
            } else {
                235
            };
            frame.put_pixel(x, y, Rgba([value, value, value, 255]));
        }
    }
    assert_eq!(
        read(&frame, &[sample(90_000_011, &first)]).me[0],
        CrestSlot::Present {
            card: Some(CardId::new(90_000_010)),
            count: CrestCount::Unreadable,
        }
    );
}
