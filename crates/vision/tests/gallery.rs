//! 公式の絵の見本との照合を、合成した模様の画像で確かめる。

use std::sync::OnceLock;

use cardsim_core::CardId;
use cardsim_nerve::{BoardKind, Unidentified};
use cardsim_vision::board::{Rect, identify_card};
use cardsim_vision::crests::{CREST_TILE, CrestSample};
use cardsim_vision::gallery::{Gallery, Look, REBUILD_COMMAND, Source};
use cardsim_vision::identify::{ANSWER_INLIERS, NO_MATCH_INLIERS};
use image::{RgbImage, Rgba, RgbaImage};

#[path = "common/art.rs"]
mod art;
use art::{OFFICIAL, pattern};

/// 模様を貼る縮尺。
const SCALE: f32 = 0.6;
/// 1080pの画面に貼る模様の左上座標。
const ORIGIN: (i64, i64) = (700, 400);
/// (card:10001110)（フォロワー）と、模様の見本に使うほかのカードID。
const FIGHTER: u32 = 10_001_110;
const OTHERS: [u32; 2] = [10_001_120, 10_001_130];

fn pattern_of(seed: u64) -> &'static RgbImage {
    static PATTERNS: OnceLock<Vec<(u64, RgbImage)>> = OnceLock::new();
    let patterns = PATTERNS.get_or_init(|| {
        [1, 2, 3, 9, 11, 12]
            .into_iter()
            .map(|seed| (seed, pattern(seed)))
            .collect()
    });
    &patterns
        .iter()
        .find(|(known, _)| *known == seed)
        .expect("a shared pattern seed")
        .1
}

fn source(card: u32, seed: u64) -> Source {
    Source {
        card: CardId::new(card),
        look: Look::Normal,
        image: pattern_of(seed).clone(),
    }
}

fn gallery() -> &'static Gallery {
    static GALLERY: OnceLock<Gallery> = OnceLock::new();
    GALLERY.get_or_init(|| {
        Gallery::from_sources(&[
            source(FIGHTER, 1),
            source(OTHERS[0], 2),
            source(OTHERS[1], 3),
        ])
    })
}

/// 模様を縮めて `degrees` だけ回し、`ORIGIN` に貼った画面。回転の中心は貼った模様の中心。
fn screen(seed: u64, degrees: f32) -> RgbaImage {
    pasted(pattern_of(seed), SCALE, degrees)
}

/// 模様1を回転させずに貼った1080pの画面。
fn upright_frame() -> &'static RgbaImage {
    static FRAME: OnceLock<RgbaImage> = OnceLock::new();
    FRAME.get_or_init(|| screen(1, 0.0))
}

/// 指定した絵を `scale` 倍して回転し、`ORIGIN` に貼った画面。
fn pasted(official: &RgbImage, scale: f32, degrees: f32) -> RgbaImage {
    let size = (
        (OFFICIAL.0 as f32 * scale) as u32,
        (OFFICIAL.1 as f32 * scale) as u32,
    );
    let small = image::imageops::resize(
        official,
        size.0,
        size.1,
        image::imageops::FilterType::Triangle,
    );
    let (sin, cos) = degrees.to_radians().sin_cos();
    let centre = (size.0 as f32 / 2.0, size.1 as f32 / 2.0);
    RgbaImage::from_fn(1920, 1080, |x, y| {
        let dx = x as f32 - ORIGIN.0 as f32 - centre.0;
        let dy = y as f32 - ORIGIN.1 as f32 - centre.1;
        let u = cos * dx + sin * dy + centre.0;
        let v = -sin * dx + cos * dy + centre.1;
        if u >= 0.0 && v >= 0.0 && u < size.0 as f32 && v < size.1 as f32 {
            let pixel = small.get_pixel(u as u32, v as u32);
            Rgba([pixel[0], pixel[1], pixel[2], 255])
        } else {
            Rgba([40, 40, 40, 255])
        }
    })
}

/// 貼った模様のうち、盤面のカードとして扱う領域。
fn card_rect() -> Rect {
    let x0 = ORIGIN.0 as f32 + 70.0;
    let y0 = ORIGIN.1 as f32 + 100.0;
    Rect {
        x0,
        y0,
        x1: x0 + 165.0,
        y1: y0 + 235.0,
    }
}

fn area() -> [u32; 4] {
    let rect = card_rect();
    [
        rect.x0 as u32,
        rect.y0 as u32,
        rect.x1 as u32,
        rect.y1 as u32,
    ]
}

/// 内側に `art`、外側に `frame` の模様を使う。枠だけが違う画像を作るため。
fn framed(art: u64, frame: u64) -> RgbImage {
    let inner = pattern_of(art);
    let mut image = pattern_of(frame).clone();
    let (width, height) = OFFICIAL;
    for y in height * 21 / 100..height * 76 / 100 {
        for x in width * 14 / 100..width * 86 / 100 {
            image.put_pixel(x, y, *inner.get_pixel(x, y));
        }
    }
    image
}

/// 見本にどの画像が入るかを確かめる。
mod build {
    use super::*;
    use cardsim_cards::{CardIdTable, TableCard};
    use cardsim_core::{CardDef, CardKind};
    use cardsim_data::{CardCatalog, ImportedCard, ImportedCatalog, ImportedStyle};
    use std::path::PathBuf;

    /// 枠違いと絵違いのスタイルを持つカード、同じ絵の別のカード、【結晶】を持つカードとその形。
    const STYLED: u32 = 1000;
    const TWIN: u32 = 1001;
    const PARENT: u32 = 1002;
    const FORM: u32 = 1003;

    /// 名前、絵の模様、枠の模様。
    const IMAGES: [(&str, u64, u64); 8] = [
        ("styled", 1, 11),
        ("styled-evo", 1, 11),
        ("reframed", 1, 12),
        ("reframed-evo", 1, 12),
        ("redrawn", 2, 11),
        ("twin", 1, 11),
        ("parent", 3, 11),
        ("form", 3, 12),
    ];

    fn card(id: u32, kind: CardKind, image: &str) -> ImportedCard {
        ImportedCard {
            id,
            base_card_id: id,
            kind,
            image_hash: image.to_string(),
            ..Default::default()
        }
    }

    fn catalog() -> CardCatalog {
        let style = |image: &str, evo: Option<&str>| ImportedStyle {
            image_hash: image.to_string(),
            evo_image_hash: evo.map(str::to_string),
            ..Default::default()
        };
        CardCatalog::from_import(ImportedCatalog {
            fetched_at: None,
            cards: vec![
                ImportedCard {
                    evo_image_hash: Some("styled-evo".to_string()),
                    styles: vec![
                        style("reframed", Some("reframed-evo")),
                        style("redrawn", None),
                    ],
                    ..card(STYLED, CardKind::Follower, "styled")
                },
                card(TWIN, CardKind::Follower, "twin"),
                ImportedCard {
                    alt_forms: vec![FORM],
                    ..card(PARENT, CardKind::Follower, "parent")
                },
                card(FORM, CardKind::Amulet, "form"),
            ],
        })
        .expect("the test catalog is valid")
    }

    fn table() -> CardIdTable {
        let card = |id, kind, alt_forms: &[u32]| TableCard {
            def: CardDef {
                id: CardId::new(id),
                kind,
                alt_forms: alt_forms.iter().map(|&form| CardId::new(form)).collect(),
                ..Default::default()
            },
            is_token: false,
        };
        CardIdTable::from_parts(
            [
                card(STYLED, CardKind::Follower, &[]),
                card(TWIN, CardKind::Follower, &[]),
                card(PARENT, CardKind::Follower, &[FORM]),
                card(FORM, CardKind::Amulet, &[]),
            ],
            [],
        )
        .expect("the test table is valid")
    }

    /// `name` ごとの作業ディレクトリに [`IMAGES`] を置く。
    fn images(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        std::fs::create_dir_all(&dir).expect("the image directory");
        for (hash, art, frame) in IMAGES {
            framed(art, frame)
                .save(dir.join(format!("{hash}.png")))
                .expect("the card image");
        }
        dir
    }

    #[test]
    fn the_same_art_of_a_card_is_kept_once_and_other_looks_stay() {
        let dir = images("gallery-build");
        let built =
            Gallery::build(&catalog(), &table(), |_| true, &dir).expect("the images are read");
        assert_eq!((built.missing, built.same_art), (0, 2));
        // 同じカード・同じ進化段階で絵が同じなら先頭だけを残す。
        // 絵の違うスタイル、進化後の絵、別のカードの同じ絵は残す。【結晶】の形は除く。
        let kept = |card, look, art, frame| Source {
            card: CardId::new(card),
            look,
            image: framed(art, frame),
        };
        let expected = Gallery::from_sources(&[
            kept(STYLED, Look::Normal, 1, 11),
            kept(STYLED, Look::Evolved, 1, 11),
            kept(STYLED, Look::Normal, 2, 11),
            kept(TWIN, Look::Normal, 1, 11),
            kept(PARENT, Look::Normal, 3, 11),
        ]);
        assert_eq!(built.gallery.len(), expected.len());
        assert!(built.gallery.to_bytes() == expected.to_bytes());
    }
}

#[test]
fn a_shrunk_piece_of_a_gallery_image_is_found_with_its_placement() {
    let matched = gallery()
        .identify(upright_frame(), area())
        .expect("the pattern is in the gallery");
    assert_eq!((matched.card, matched.sample), (CardId::new(FIGHTER), 0));
    assert!(matched.inliers >= ANSWER_INLIERS, "{matched:?}");
    assert!((matched.scale - SCALE).abs() < 0.02, "{matched:?}");
    assert!(matched.rotation.abs() < 1.0, "{matched:?}");
    // 公式画像での絵の中心 `(265, 340)` を縮小して画面上の座標に換算する。
    let expected = [
        ORIGIN.0 as f32 + 265.0 * SCALE,
        ORIGIN.1 as f32 + 340.0 * SCALE,
    ];
    for (found, expected) in matched.center.iter().zip(expected) {
        assert!((found - expected).abs() < 3.0, "{matched:?}");
    }
}

/// 淡い模様の上にコントラストの高い小さな点を並べた絵。
/// 点の中央を明るく周囲を暗くして、縮小すると明暗がほぼ打ち消し合うようにする。
/// 点の応答は模様の角より強いので、応答の強さだけで投票用の特徴を選ぶと点に偏る。
fn speckled(seed: u64) -> RgbImage {
    let mut image = pattern_of(seed).clone();
    for value in image.iter_mut() {
        *value = (128 + (i16::from(*value) - 128) / 4) as u8;
    }
    for top in (8..OFFICIAL.1 - 8).step_by(DOT_PITCH) {
        for left in (8..OFFICIAL.0 - 8).step_by(DOT_PITCH) {
            for (dx, dy) in (0..5).flat_map(|y| (0..5).map(move |x| (x, y))) {
                let centre = (1..4).contains(&dx) && (1..4).contains(&dy);
                let change = if centre { 127 } else { -72 };
                for value in &mut image.get_pixel_mut(left + dx, top + dy).0 {
                    *value = (i16::from(*value) + change).clamp(0, 255) as u8;
                }
            }
        }
    }
    image
}

/// [`speckled`] の点の間隔。
const DOT_PITCH: usize = 17;

#[test]
fn a_shrunk_side_of_a_finely_detailed_image_still_gets_votes() {
    // 手札の絵は公式の絵の3分の1ほどに縮み、隣のカードに隠れて左の帯だけが見える。
    const HAND_SCALE: f32 = 0.35;
    let gallery = Gallery::from_sources(&[
        Source {
            card: CardId::new(FIGHTER),
            look: Look::Normal,
            image: speckled(1),
        },
        source(OTHERS[0], 2),
        source(OTHERS[1], 3),
    ]);
    let at = |x: f32, y: f32| {
        [
            (ORIGIN.0 as f32 + x * OFFICIAL.0 as f32 * HAND_SCALE) as u32,
            (ORIGIN.1 as f32 + y * OFFICIAL.1 as f32 * HAND_SCALE) as u32,
        ]
    };
    let ([x0, y0], [x1, y1]) = (at(0.07, 0.18), at(0.5, 0.81));
    let matched = gallery
        .identify(&pasted(&speckled(1), HAND_SCALE, 0.0), [x0, y0, x1, y1])
        .expect("the image has a vote");
    assert_eq!(matched.sample, 0, "{matched:?}");
    assert!(matched.inliers >= ANSWER_INLIERS, "{matched:?}");
}

#[test]
fn an_image_that_is_not_in_the_gallery_is_not_matched() {
    let matched = gallery().identify(&screen(9, 0.0), area());
    assert!(
        matched.is_none_or(|matched| matched.inliers <= NO_MATCH_INLIERS),
        "{matched:?}"
    );
}

#[test]
fn a_card_is_answered_only_when_its_art_is_upright() {
    let table = cardsim_cards::card_id_table();
    let gallery = gallery();
    let identify = |frame: &RgbaImage| {
        identify_card(
            frame,
            &card_rect(),
            Some(BoardKind::Follower),
            false,
            gallery,
            &table,
        )
    };
    let upright = identify(upright_frame());
    assert_eq!(
        upright.card.map(|answered| answered.id),
        Ok(CardId::new(FIGHTER)),
        "{upright:?}"
    );
    let turned_frame = screen(1, 12.0);
    let turned = identify(&turned_frame);
    assert!(turned.inliers >= ANSWER_INLIERS, "{turned:?}");
    assert_eq!(turned.card, Err(Unidentified::Unclear), "{turned:?}");
}

#[test]
fn a_small_or_empty_area_is_not_matched() {
    let frame = upright_frame();
    let gallery = gallery();
    for area in [
        [700, 400, 703, 403],
        [700, 400, 700, 500],
        [1919, 1079, 1920, 1080],
        [3000, 3000, 3100, 3100],
    ] {
        assert_eq!(gallery.identify(frame, area), None, "{area:?}");
    }
}

#[test]
fn a_saved_gallery_reads_back_the_same() {
    let crest = CrestSample {
        card: CardId::new(10_000_010),
        rgb: (0..CREST_TILE * CREST_TILE * 3)
            .map(|i| (i % 251) as u8)
            .collect(),
    };
    // 読み戻した見本どうしを比べても読み込みの誤りは出ないので、先に作ったままの見本と比べる。
    let original = gallery();
    let base = Gallery::from_bytes(&original.to_bytes()).expect("the gallery bytes are a gallery");
    let frame = upright_frame();
    assert_eq!(base.to_bytes(), original.to_bytes());
    assert_eq!(
        base.identify(frame, area()),
        original.identify(frame, area())
    );

    let made = base.with_crests(vec![crest.clone()]);
    let bytes = made.to_bytes();
    let read = Gallery::from_bytes(&bytes).expect("the bytes are a gallery");
    assert_eq!(read.len(), 3);
    assert_eq!(read.crests(), [crest]);
    assert_eq!(read.to_bytes(), bytes);
    assert_eq!(read.identify(frame, area()), made.identify(frame, area()));
}

#[test]
fn a_gallery_of_another_version_or_other_settings_is_an_error() {
    let bytes = gallery().to_bytes();
    let error = |bytes: &[u8]| {
        Gallery::from_bytes(bytes)
            .err()
            .expect("the gallery is rejected")
    };
    // 版、投票用の特徴数の上限、丸の見本の一辺、コントラスト閾値、投票用の特徴の大きさの下限、丸の見本の刻みを個別に壊す。
    for offset in [8, 12, 24, 28, 56, 60] {
        let mut changed = bytes.clone();
        changed[offset] ^= 1;
        let message = error(&changed);
        assert!(
            message.contains("other SIFT settings"),
            "{offset}: {message}"
        );
    }
    let mut other = bytes.clone();
    other[0] ^= 1;
    assert!(error(&other).contains("magic"));
    assert!(error(&bytes[..bytes.len() - 1]).contains("cut short"));
    // 見出しの直後（見本の数の次）にある特徴の合計を、ファイルに入りきらない数にする。
    let mut huge = bytes[..72].to_vec();
    huge[68..72].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(error(&huge).contains("wrong total"));
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(error(&longer).contains("trailing"));

    let path = std::env::temp_dir().join(format!("cardsim-gallery-{}.bin", std::process::id()));
    std::fs::write(&path, &other).expect("the broken gallery");
    let message = Gallery::load(&path).err().expect("the file is rejected");
    std::fs::remove_file(&path).expect("the file is removed");
    assert!(message.contains(REBUILD_COMMAND), "{message}");
}
