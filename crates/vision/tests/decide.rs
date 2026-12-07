//! 枠のカードIDの判断（索引のマージンと相関の判定）の検査。

use cardsim_vision::board::{
    ART_AREA, BoardIndex, BoardTemplate, FEAT_H, FEAT_W, Look, LookSpec, Mapping, Mask,
    OFFICIAL_ART, Rect, slot_feature,
};
use cardsim_vision::decide::{CardDecision, CardOutcome, decide_card};
use cardsim_vision::ncc::{
    ArtLook, DEFAULT_NCC_DIFF, DEFAULT_NCC_GATE, NccJudge, NccSpec, art_luma,
};
use image::{Rgba, RgbaImage};
use std::collections::HashSet;

fn official_image() -> RgbaImage {
    let mut image = RgbaImage::new(530, 687);
    for y in 0..687u32 {
        for x in 0..530u32 {
            let u = x as f32 / 529.0;
            let v = y as f32 / 686.0;
            let dx = u - 0.30;
            let dy = v - 0.45;
            let blob = (-(dx * dx + dy * dy) / 0.02).exp();
            let r = 40.0 + 160.0 * u + 60.0 * blob;
            let g = 30.0 + 120.0 * v + 100.0 * blob;
            let b = 80.0 + 90.0 * (1.0 - u) + 70.0 * blob;
            image.put_pixel(
                x,
                y,
                Rgba([
                    r.clamp(0.0, 255.0) as u8,
                    g.clamp(0.0, 255.0) as u8,
                    b.clamp(0.0, 255.0) as u8,
                    255,
                ]),
            );
        }
    }
    image
}

/// 正解の絵とは別の、粗い縞の絵。
fn stripe_image() -> RgbaImage {
    let mut image = RgbaImage::new(530, 687);
    for y in 0..687u32 {
        for x in 0..530u32 {
            let s = ((x / 61 + y / 53) % 2) as f32;
            let gray = 15.0 + 225.0 * s;
            image.put_pixel(x, y, Rgba([gray as u8, gray as u8, gray as u8, 255]));
        }
    }
    image
}

/// どの絵とも似ない格子状の絵。
fn noise_image() -> RgbaImage {
    let mut image = RgbaImage::new(530, 687);
    for y in 0..687u32 {
        for x in 0..530u32 {
            let value = (((x / 24) * 7 + (y / 24) * 13) % 6) as f32 / 5.0;
            let gray = 20.0 + 210.0 * value;
            image.put_pixel(x, y, Rgba([gray as u8, gray as u8, gray as u8, 255]));
        }
    }
    image
}

fn blend(a: &RgbaImage, b: &RgbaImage, t: f32) -> RgbaImage {
    let mut image = RgbaImage::new(a.width(), a.height());
    for y in 0..a.height() {
        for x in 0..a.width() {
            let (pa, pb) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
            let mut out = [255u8; 4];
            for c in 0..3 {
                out[c] = (f32::from(pa[c]) * (1.0 - t) + f32::from(pb[c]) * t) as u8;
            }
            image.put_pixel(x, y, Rgba(out));
        }
    }
    image
}

fn rect() -> Rect {
    Rect {
        x0: 100.0,
        y0: 90.0,
        x1: 265.0,
        y1: 325.0,
    }
}

/// 合成画像を切り出し位置 `(0.55, 0.45, 0.40)` で見せた盤面の枠。
fn render_slot(official: &RgbaImage) -> RgbaImage {
    let spec = NccSpec {
        scale: 0.55,
        center: (0.45, 0.40),
    };
    let rect = rect();
    let mut frame = RgbaImage::from_pixel(400, 400, Rgba([30, 30, 30, 255]));
    let (ow, oh) = official.dimensions();
    let raw = official.as_raw();
    for py in rect.y0 as u32..rect.y1 as u32 {
        for px in rect.x0 as u32..rect.x1 as u32 {
            let u = (px as f32 - rect.x0) / rect.width();
            let v = (py as f32 - rect.y0) / rect.height();
            if !(ART_AREA.x0..=ART_AREA.x1).contains(&u)
                || !(ART_AREA.y0..=ART_AREA.y1).contains(&v)
            {
                continue;
            }
            let fu = (u - ART_AREA.x0) / ART_AREA.width();
            let fv = (v - ART_AREA.y0) / ART_AREA.height();
            let nx = spec.center.0 + (fu - 0.5) * spec.scale;
            let ny = spec.center.1 + (fv - 0.5) * spec.scale;
            let ox = (OFFICIAL_ART.x0 + nx * OFFICIAL_ART.width()) * ow as f32;
            let oy = (OFFICIAL_ART.y0 + ny * OFFICIAL_ART.height()) * oh as f32;
            let (r, g, b) = cardsim_vision::art::sample_bilinear(raw, ow, oh, ox, oy);
            frame.put_pixel(
                px,
                py,
                Rgba([(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8, 255]),
            );
        }
    }
    frame
}

fn art_of(image: &RgbaImage, card_id: u32) -> ArtLook {
    ArtLook {
        card_id,
        look: Look::Normal,
        hash: format!("test-{card_id}"),
        candidate: true,
        luma: art_luma(image),
    }
}

/// カード1・2・3の画像が「正解の絵・縞・その混ぜ物」の順に並ぶ判定器。
fn judge() -> NccJudge {
    let a = official_image();
    let b = stripe_image();
    let c = blend(&a, &b, 0.6);
    NccJudge {
        art: vec![art_of(&a, 1), art_of(&b, 2), art_of(&c, 3)],
        gate: DEFAULT_NCC_GATE,
        diff: DEFAULT_NCC_DIFF,
        candidates: 3,
    }
}

fn spec() -> LookSpec {
    LookSpec {
        mapping: Mapping::Art,
        scale: 0.5,
        center: (0.5, 0.35),
    }
}

/// 枠の特徴 `feat` の1要素を `shift` だけずらしたテンプレート。二乗距離は `shift * shift` になる。
fn template(card_id: u32, feat: &[f32], shift: f32) -> BoardTemplate {
    let mut feat = feat.to_vec();
    feat[0] += shift;
    BoardTemplate {
        card_id,
        look: Look::Normal,
        spec: spec(),
        feat,
    }
}

fn index(templates: Vec<BoardTemplate>) -> BoardIndex {
    BoardIndex {
        fetched_at: "test".to_string(),
        specs: vec![spec()],
        templates,
        mask: Mask::Rect(0.12),
    }
}

/// 枠の特徴との二乗距離が、カード2は0、カード1は16、カード3は64の索引。
/// 索引の最良はカード2、マージンは16。
fn ranked_index(frame: &RgbaImage) -> BoardIndex {
    let feat = slot_feature(frame, &rect(), Mask::Rect(0.12));
    assert_eq!(feat.len(), FEAT_W * FEAT_H * 3);
    index(vec![
        template(2, &feat, 0.0),
        template(1, &feat, 4.0),
        template(3, &feat, 8.0),
    ])
}

fn decide(
    frame: &RgbaImage,
    index: &BoardIndex,
    allowed: Option<&HashSet<u32>>,
    gate: f32,
    judge: Option<&NccJudge>,
) -> CardDecision {
    decide_card(frame, &rect(), index, allowed, gate, judge)
}

#[test]
fn no_candidates_gives_no_card_and_zero_margin() {
    let frame = render_slot(&official_image());
    let indexed = ranked_index(&frame);
    let none = HashSet::new();
    let judge = judge();
    for (index, allowed) in [
        (&indexed, Some(&none)),
        (&index(Vec::new()), None),
        (&index(Vec::new()), Some(&none)),
    ] {
        let d = decide(&frame, index, allowed, 0.0, Some(&judge));
        assert_eq!(d.outcome, CardOutcome::NoCandidates);
        assert_eq!(d.card_id, None);
        assert_eq!(d.best, None);
        assert_eq!(d.margin, 0.0);
        assert!(d.ncc.is_none());
    }
}

#[test]
fn a_margin_exactly_at_the_gate_is_decided_by_the_index() {
    let frame = render_slot(&official_image());
    let indexed = ranked_index(&frame);
    // 下限0ならマージンは必ず足りる。ここで索引の実際のマージンを得る。
    let margin = decide(&frame, &indexed, None, 0.0, None).margin;
    assert!((margin - 16.0).abs() < 1e-3, "margin: {margin}");

    let at = decide(&frame, &indexed, None, margin, None);
    assert_eq!(at.outcome, CardOutcome::Index);
    assert_eq!(at.card_id, Some(2));

    let above = f32::from_bits(margin.to_bits() + 1);
    let past = decide(&frame, &indexed, None, above, None);
    assert_eq!(past.outcome, CardOutcome::LowMargin);
    assert_eq!(past.card_id, None);
}

#[test]
fn a_single_candidate_always_passes_the_gate() {
    let frame = render_slot(&official_image());
    let feat = slot_feature(&frame, &rect(), Mask::Rect(0.12));
    let indexed = index(vec![template(5, &feat, 4.0)]);
    let d = decide(&frame, &indexed, None, 1.0e9, None);
    assert_eq!(d.outcome, CardOutcome::Index);
    assert_eq!(d.card_id, Some(5));
    assert_eq!(d.margin, f32::INFINITY);
}

#[test]
fn a_low_margin_without_a_judge_keeps_the_index_best_but_gives_no_card() {
    let frame = render_slot(&official_image());
    let indexed = ranked_index(&frame);
    let d = decide(&frame, &indexed, None, 100.0, None);
    assert_eq!(d.outcome, CardOutcome::LowMargin);
    assert_eq!(d.card_id, None);
    assert_eq!(d.best, Some(2));
    assert!((d.margin - 16.0).abs() < 1e-3, "margin: {}", d.margin);
    assert!(d.ncc.is_none());
}

#[test]
fn a_refusing_judge_leaves_the_index_best_and_no_card() {
    let frame = render_slot(&noise_image());
    let indexed = ranked_index(&frame);
    let d = decide(&frame, &indexed, None, 100.0, Some(&judge()));
    assert_eq!(d.outcome, CardOutcome::NccRefused);
    assert_eq!(d.card_id, None);
    assert_eq!(d.best, Some(2));
    assert!((d.margin - 16.0).abs() < 1e-3, "margin: {}", d.margin);
    assert!(d.ncc.is_none());
}

#[test]
fn an_accepting_judge_overrides_the_index_best_and_records_its_evidence() {
    let frame = render_slot(&official_image());
    let indexed = ranked_index(&frame);
    let d = decide(&frame, &indexed, None, 100.0, Some(&judge()));
    // 索引の最良はカード2。絵が一致するのはカード1。
    assert_eq!(d.outcome, CardOutcome::Ncc);
    assert_eq!(d.card_id, Some(1));
    assert_eq!(d.best, Some(1));
    assert!((d.margin - 16.0).abs() < 1e-3, "margin: {}", d.margin);
    let evidence = d.ncc.expect("the judge's evidence");
    assert!(evidence.ncc > 0.9, "ncc: {}", evidence.ncc);
    assert!(evidence.diff >= DEFAULT_NCC_DIFF, "diff: {}", evidence.diff);
    assert!(matches!(evidence.second, Some(2 | 3)), "{evidence:?}");
    assert_eq!(evidence.hash, "test-1");
    assert!((evidence.spec[0] - 0.55).abs() < 0.1, "{:?}", evidence.spec);
}

#[test]
fn a_sufficient_margin_does_not_run_the_judge() {
    let frame = render_slot(&official_image());
    let indexed = ranked_index(&frame);
    // 判定器を使えばカード1になる枠でも、マージンが足りれば索引の最良のまま。
    let d = decide(&frame, &indexed, None, 10.0, Some(&judge()));
    assert_eq!(d.outcome, CardOutcome::Index);
    assert_eq!(d.card_id, Some(2));
    assert_eq!(d.best, Some(2));
    assert!(d.ncc.is_none());
}

#[test]
fn the_judge_sees_only_the_allowed_candidates_in_index_order() {
    let frame = render_slot(&official_image());
    let indexed = ranked_index(&frame);
    // カード1を許可から外すと、判定の候補はカード2と3だけになる。
    let allowed: HashSet<u32> = [2, 3].into_iter().collect();
    let d = decide(&frame, &indexed, Some(&allowed), 100.0, Some(&judge()));
    assert_ne!(d.card_id, Some(1));
    assert_ne!(d.best, Some(1));
}

#[test]
fn outcome_names_are_the_json_words() {
    let names: Vec<&str> = [
        CardOutcome::Index,
        CardOutcome::Ncc,
        CardOutcome::NoCandidates,
        CardOutcome::LowMargin,
        CardOutcome::NccRefused,
    ]
    .iter()
    .map(CardOutcome::name)
    .collect();
    assert_eq!(
        names,
        ["index", "ncc", "no_candidates", "low_margin", "ncc_refused"]
    );
}
