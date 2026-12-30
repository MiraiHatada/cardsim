//! 手札のカードの同定を、合成した模様の画像で確かめる。

use std::sync::OnceLock;

use cardsim_core::CardId;
use cardsim_nerve::{HandLayout, Unidentified};
use cardsim_vision::gallery::{Gallery, Look, Source};
use cardsim_vision::hand::{
    CostBadge, Identity, identify_position, read, read_arrangement, read_arrangement_remembering,
    read_remembering,
};
use cardsim_vision::hand_layout::{Arrangement, Position};
use cardsim_vision::hand_memory::HandMemory;
use cardsim_vision::identify::ANSWER_INLIERS;
use image::{DynamicImage, RgbImage, Rgba, RgbaImage};

#[path = "common/art.rs"]
mod art;
use art::{OFFICIAL, pattern};

/// (card:10001110)と、模様の見本に使うほかのカードID。
const FIGHTER: u32 = 10_001_110;
const OTHERS: [u32; 2] = [10_001_120, 10_001_130];

/// 1080pの大きい並びでのコストバッジ。
const BADGE: CostBadge = CostBadge {
    cx: 700.0,
    cy: 900.0,
    d: 48.0,
};

fn gallery() -> &'static Gallery {
    static GALLERY: OnceLock<Gallery> = OnceLock::new();
    GALLERY.get_or_init(|| {
        let source = |card, seed| Source {
            card: CardId::new(card),
            look: Look::Normal,
            image: pattern_of(seed).clone(),
        };
        Gallery::from_sources(&[
            source(FIGHTER, 1),
            source(OTHERS[0], 2),
            source(OTHERS[1], 3),
        ])
    })
}

/// `seed` の模様を1回だけ作り、テストどうしで共有する。
fn pattern_of(seed: u64) -> &'static RgbImage {
    static PATTERNS: OnceLock<[RgbImage; 4]> = OnceLock::new();
    let patterns = PATTERNS.get_or_init(|| std::array::from_fn(|i| pattern(i as u64 + 1)));
    &patterns[(seed - 1) as usize]
}

/// `seed` で決まる模様を `scale` 倍に縮め、バッジの中心 `(63.5, 109)` が `badge` に重なるように貼った1080pの画面。
fn screen(seed: u64, badge: (f32, f32), scale: f32) -> RgbaImage {
    frame_of((1920, 1080), seed, badge, scale)
}

/// [`screen`] と同じ貼り方で、`size` の画面を作る。
fn frame_of(size: (u32, u32), seed: u64, badge: (f32, f32), scale: f32) -> RgbaImage {
    let small = image::imageops::resize(
        pattern_of(seed),
        (OFFICIAL.0 as f32 * scale).round() as u32,
        (OFFICIAL.1 as f32 * scale).round() as u32,
        image::imageops::FilterType::Triangle,
    );
    let mut frame = RgbaImage::from_pixel(size.0, size.1, Rgba([40, 40, 40, 255]));
    image::imageops::overlay(
        &mut frame,
        &DynamicImage::ImageRgb8(small).to_rgba8(),
        (badge.0 - 63.5 * scale).round() as i64,
        (badge.1 - 109.0 * scale).round() as i64,
    );
    frame
}

/// 模様1のカードのコストバッジを `BADGE` の位置に合わせた1080pの画面。
fn fighter_frame() -> &'static RgbaImage {
    static FRAME: OnceLock<RgbaImage> = OnceLock::new();
    FRAME.get_or_init(|| screen(1, (BADGE.cx, BADGE.cy), 0.5))
}

/// 模様1のカードを `fighter_frame` の位置からカード幅の約30%だけ左にずらした1080pの画面。
fn neighbour_frame() -> &'static RgbaImage {
    static FRAME: OnceLock<RgbaImage> = OnceLock::new();
    FRAME.get_or_init(|| screen(1, (BADGE.cx - 80.0, BADGE.cy), 0.5))
}

fn raised(positions: &[(CostBadge, bool)]) -> Arrangement {
    Arrangement {
        layout: HandLayout::Raised,
        positions: positions
            .iter()
            .map(|&(badge, seen)| Position { badge, seen })
            .collect(),
    }
}

#[test]
fn a_card_whose_official_badge_lands_on_the_seen_badge_is_answered() {
    let frame = fighter_frame();
    let (identity, matched) = identify_position(frame, &raised(&[(BADGE, true)]), 0, gallery());
    assert_eq!(identity.card, Ok(CardId::new(FIGHTER)), "{matched:?}");
    assert!(identity.inliers >= ANSWER_INLIERS, "{identity:?}");
}

/// バッジがカードの幅の約30%だけ左にずれていれば、点が足りても隣のカードの絵とみなす。
#[test]
fn the_art_of_a_neighbouring_card_is_not_answered() {
    let frame = neighbour_frame();
    let (identity, matched) = identify_position(frame, &raised(&[(BADGE, true)]), 0, gallery());
    assert!(identity.inliers >= ANSWER_INLIERS, "{identity:?}");
    assert_eq!(identity.card, Err(Unidentified::Unclear), "{matched:?}");
}

/// つかんだカードは公式の絵の0.61倍に拡大する。
#[test]
fn a_card_held_at_a_larger_scale_is_not_answered() {
    let frame = screen(1, (BADGE.cx, BADGE.cy), 0.61);
    let (identity, matched) = identify_position(&frame, &raised(&[(BADGE, true)]), 0, gallery());
    assert!(identity.inliers >= ANSWER_INLIERS, "{identity:?}");
    assert_eq!(identity.card, Err(Unidentified::Unclear), "{matched:?}");
}

/// 1080pより大きい画面では、公式画像を `0.5 * 画面の倍率` 倍で貼り、切り出した絵を縮めて照合する。
/// 画面の倍率は `幅 / 1920` と `高さ / 1080` の小さい方なので、16:9のほか、横に長い画面と縦に長い画面で確かめる。
/// バッジがカードの幅の約30%だけ左にずれていれば、点が足りてもIDを返さない。
#[test]
fn a_card_on_a_larger_screen_of_any_shape_is_answered_only_where_its_badge_lands() {
    // 画面の大きさ、倍率、バッジの中心、隣のカードまでの横方向のずれ。
    let screens = [
        ((2560, 1440), 4.0 / 3.0, (933.0, 1200.0), -107.0),
        ((2560, 1098), 1098.0 / 1080.0, (933.0, 900.0), -81.0),
        ((2134, 1600), 2134.0 / 1920.0, (777.0, 1380.0), -89.0),
    ];
    let gallery = gallery();
    for (size, scale, (cx, cy), neighbour) in screens {
        let badge = CostBadge {
            cx,
            cy,
            d: 48.0 * scale,
        };
        for (shift, expected) in [
            (0.0, Ok(CardId::new(FIGHTER))),
            (neighbour, Err(Unidentified::Unclear)),
        ] {
            let frame = frame_of(size, 1, (cx + shift, cy), 0.5 * scale);
            let (identity, matched) =
                identify_position(&frame, &raised(&[(badge, true)]), 0, gallery);
            assert!(identity.inliers >= ANSWER_INLIERS, "{size:?} {identity:?}");
            assert_eq!(identity.card, expected, "{size:?} {matched:?}");
        }
    }
}

/// 進化後の絵と一致した場合も同じカードIDを返す。
#[test]
fn a_card_that_matches_the_evolved_art_is_answered_by_its_id() {
    let gallery = Gallery::from_sources(&[
        Source {
            card: CardId::new(FIGHTER),
            look: Look::Evolved,
            image: pattern_of(1).clone(),
        },
        Source {
            card: CardId::new(OTHERS[0]),
            look: Look::Normal,
            image: pattern_of(2).clone(),
        },
    ]);
    let frame = fighter_frame();
    let (identity, matched) = identify_position(frame, &raised(&[(BADGE, true)]), 0, &gallery);
    assert_eq!(matched.map(|m| m.look), Some(Look::Evolved), "{matched:?}");
    assert_eq!(identity.card, Ok(CardId::new(FIGHTER)), "{identity:?}");
}

#[test]
fn only_a_seen_position_with_a_gallery_is_identified() {
    let frame = fighter_frame();
    let hidden = CostBadge { cx: 960.0, ..BADGE };
    let arrangement = raised(&[(BADGE, true), (hidden, false)]);

    let hand = read_arrangement(frame, &arrangement, Some(gallery()));
    assert_eq!(hand.layout, HandLayout::Raised);
    assert_eq!(hand.cards.len(), 2);
    assert!(hand.cards[0].identity.is_some(), "{hand:?}");
    assert_eq!(hand.cards[1].identity, None, "{hand:?}");
    assert_eq!((hand.cards[1].index, hand.cards[1].seen), (1, false));
    assert!((hand.cards[1].cost_badge_x - 0.5).abs() < 1e-6, "{hand:?}");

    let without = read_arrangement(frame, &arrangement, None);
    assert!(
        without.cards.iter().all(|card| card.identity.is_none()),
        "{without:?}"
    );
}

#[test]
fn small_frames_are_read_without_a_match() {
    let gallery = gallery();
    for (width, height) in [(1, 1), (16, 9), (320, 40), (40, 320)] {
        let frame = RgbaImage::from_pixel(width, height, Rgba([100, 200, 40, 255]));
        assert_eq!(read(&frame, Some(gallery), None), None, "{width}x{height}");
        let (identity, matched) = identify_position(&frame, &raised(&[(BADGE, true)]), 0, gallery);
        assert_eq!(
            identity.card,
            Err(Unidentified::NoMatch),
            "{width}x{height}"
        );
        assert_eq!((identity.inliers, matched), (0, None), "{width}x{height}");
    }
}

/// バッジが見えた一番左のカードの同定結果と、同定結果を再利用した位置の数を返す。
fn remembering(
    frame: &RgbaImage,
    arrangement: &Arrangement,
    gallery: &Gallery,
    memory: &mut HandMemory,
) -> (Identity, usize) {
    let (hand, recalled) = read_arrangement_remembering(frame, arrangement, Some(gallery), memory);
    let identity = hand
        .cards
        .iter()
        .find_map(|card| card.identity)
        .expect("a seen position");
    (identity, recalled)
}

/// `BADGE` に対応する切り出し矩形内で、一辺 `side` 画素の正方形を濃度 `level` の灰色で塗る。
fn painted(frame: &RgbaImage, side: u32, level: u8) -> RgbaImage {
    let mut frame = frame.clone();
    for y in 980..980 + side {
        for x in 760..760 + side {
            frame.put_pixel(x, y, Rgba([level, level, level, 255]));
        }
    }
    frame
}

fn one_card() -> Arrangement {
    raised(&[(BADGE, true)])
}

/// 右隣にカードを加えても切り出し矩形の右端が変わらないように、隣のバッジの位置を決める。
const NEXT: CostBadge = CostBadge {
    cx: 957.25,
    ..BADGE
};

#[test]
fn an_unchanged_art_is_not_identified_again_and_keeps_its_points() {
    let gallery = gallery();
    let mut memory = HandMemory::default();
    let frame = fighter_frame();

    let (first, recalled) = remembering(frame, &one_card(), gallery, &mut memory);
    assert_eq!((first.card, recalled), (Ok(CardId::new(FIGHTER)), 0));
    let (second, recalled) = remembering(frame, &one_card(), gallery, &mut memory);
    assert_eq!((second, recalled), (first, 1));
}

#[test]
fn a_changed_art_is_identified_again_and_answered_anew() {
    let gallery = gallery();
    let mut memory = HandMemory::default();
    let fighter = fighter_frame();
    let other = screen(2, (BADGE.cx, BADGE.cy), 0.5);

    remembering(fighter, &one_card(), gallery, &mut memory);
    let (changed, recalled) = remembering(&other, &one_card(), gallery, &mut memory);
    assert_eq!((changed.card, recalled), (Ok(CardId::new(OTHERS[0])), 0));
    let (again, recalled) = remembering(&other, &one_card(), gallery, &mut memory);
    assert_eq!((again, recalled), (changed, 1));
}

/// 灰色の部分を毎回10ずつ明るくすると、最後の照合からの差がしきい値24を超える3回ごとに再照合する。
/// 直前のフレームと比べると差は常に10なので再照合しない。
#[test]
fn a_slowly_changing_art_is_compared_with_the_art_it_was_identified_from() {
    let gallery = gallery();
    let mut memory = HandMemory::default();
    let frame = fighter_frame();

    let recalled: Vec<usize> = (0..8)
        .map(|step| {
            let frame = painted(frame, 24, 100 + 10 * step);
            remembering(&frame, &one_card(), gallery, &mut memory).1
        })
        .collect();
    assert_eq!(recalled, [0, 1, 1, 0, 1, 1, 0, 1]);
}

/// 一部の区画だけが変わっても再照合する。画像全体で平均すると差はしきい値の半分にも届かない。
#[test]
fn a_change_of_a_small_part_of_the_art_identifies_again() {
    let gallery = gallery();
    let mut memory = HandMemory::default();
    let frame = painted(fighter_frame(), 16, 20);

    remembering(&frame, &one_card(), gallery, &mut memory);
    let changed = painted(&frame, 16, 220);
    let (_, recalled) = remembering(&changed, &one_card(), gallery, &mut memory);
    assert_eq!(recalled, 0);
}

#[test]
fn a_position_without_a_card_id_is_identified_every_time() {
    let gallery = gallery();
    // 見本に無い模様と、隣のカードの位置に出た絵。
    let missing = screen(4, (BADGE.cx, BADGE.cy), 0.5);
    let neighbour = neighbour_frame();
    for (frame, reason) in [
        (&missing, Unidentified::NoMatch),
        (neighbour, Unidentified::Unclear),
    ] {
        let mut memory = HandMemory::default();
        for _ in 0..2 {
            let (identity, recalled) = remembering(frame, &one_card(), gallery, &mut memory);
            assert_eq!((identity.card, recalled), (Err(reason), 0));
        }
    }
}

/// 同じ絵でも、手札の枚数・位置の番号・並びの形が違えば照らし直す。
#[test]
fn another_count_index_or_layout_is_identified_again() {
    let gallery = gallery();
    let frame = fighter_frame();
    let hidden = CostBadge { cx: 500.0, ..BADGE };
    let base = raised(&[(BADGE, true), (NEXT, false)]);
    let mut lowered = base.clone();
    lowered.layout = HandLayout::Lowered;
    let mut memory = HandMemory::default();
    remembering(frame, &base, gallery, &mut memory);
    for (name, other) in [
        ("count", raised(&[(BADGE, true)])),
        ("index", raised(&[(hidden, false), (BADGE, true)])),
        ("layout", lowered),
    ] {
        assert_eq!(
            remembering(frame, &other, gallery, &mut memory).1,
            0,
            "{name}"
        );
    }
}

/// 1080pでは、バッジと切り出し矩形のずれが1画素なら同定結果を再利用し、3画素なら再照合する。
/// 画面の大きさが違えば照らし直す。
#[test]
fn a_moved_badge_or_another_screen_size_is_identified_again() {
    let gallery = gallery();
    let frame = fighter_frame();
    let shifted = |dx: f32| {
        raised(&[(
            CostBadge {
                cx: BADGE.cx + dx,
                ..BADGE
            },
            true,
        )])
    };
    let mut wider = RgbaImage::from_pixel(1921, 1080, Rgba([40, 40, 40, 255]));
    image::imageops::overlay(&mut wider, frame, 0, 0);

    let mut memory = HandMemory::default();
    remembering(frame, &one_card(), gallery, &mut memory);
    assert_eq!(remembering(frame, &shifted(1.0), gallery, &mut memory).1, 1);
    assert_eq!(remembering(frame, &shifted(3.0), gallery, &mut memory).1, 0);
    remembering(frame, &one_card(), gallery, &mut memory);
    assert_eq!(remembering(&wider, &one_card(), gallery, &mut memory).1, 0);
}

#[test]
fn an_unseen_hand_keeps_the_memory() {
    let gallery = gallery();
    let mut memory = HandMemory::default();
    let frame = fighter_frame();
    let blank = RgbaImage::from_pixel(1920, 1080, Rgba([40, 40, 40, 255]));

    remembering(frame, &one_card(), gallery, &mut memory);
    assert_eq!(
        read_remembering(&blank, Some(gallery), &mut memory, None),
        None
    );
    assert_eq!(remembering(frame, &one_card(), gallery, &mut memory).1, 1);
}
