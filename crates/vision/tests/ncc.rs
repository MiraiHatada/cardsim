//! 正規化相互相関（NCC）の格子と探索の検査。

use cardsim_vision::board::{ART_AREA, Look, Mask, OFFICIAL_ART, Rect};
use cardsim_vision::ncc::{
    ArtLook, DEFAULT_NCC_DIFF, DEFAULT_NCC_GATE, NccJudge, NccSpec, art_luma, ncc_at, refine_ncc,
    slot_grid,
};
use image::{Rgba, RgbaImage};

fn official_image(invert: bool) -> RgbaImage {
    let mut image = RgbaImage::new(530, 687);
    for y in 0..687u32 {
        for x in 0..530u32 {
            let u = x as f32 / 529.0;
            let v = y as f32 / 686.0;
            // 位置が決まるよう、非周期的なグラデーションと明るい塊を置く。
            let dx = u - 0.30;
            let dy = v - 0.45;
            let blob = (-(dx * dx + dy * dy) / 0.02).exp();
            let r = 40.0 + 160.0 * u + 60.0 * blob;
            let g = 30.0 + 120.0 * v + 100.0 * blob;
            let b = 80.0 + 90.0 * (1.0 - u) + 70.0 * blob;
            let (r, g, b) = if invert {
                (255.0 - r, 255.0 - g, 255.0 - b)
            } else {
                (r, g, b)
            };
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

/// 公式画像を `spec` の位置で切り出したものを、盤面の枠として描く。
fn render_slot(official: &RgbaImage, rect: &Rect, spec: &NccSpec) -> RgbaImage {
    let (w, h) = (400, 400);
    let mut frame = RgbaImage::from_pixel(w, h, Rgba([30, 30, 30, 255]));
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

fn art(image: &RgbaImage) -> ArtLook {
    ArtLook {
        card_id: 1,
        look: Look::Normal,
        hash: "test".to_string(),
        candidate: true,
        luma: art_luma(image),
    }
}

#[test]
fn the_ncc_peaks_at_the_spec_that_rendered_the_slot() {
    let official = official_image(false);
    let spec = NccSpec {
        scale: 0.55,
        center: (0.45, 0.40),
    };
    let rect = Rect {
        x0: 100.0,
        y0: 90.0,
        x1: 265.0,
        y1: 325.0,
    };
    let frame = render_slot(&official, &rect, &spec);
    let slot = slot_grid(&frame, &rect, Mask::Rect(0.12));
    let art = art(&official);
    let ncc = ncc_at(&art, &slot, spec);
    assert!(ncc > 0.97, "ncc at the true spec: {ncc}");

    // 粗い格子の最良から細かく探しても、元の位置に戻る。
    let coarse = cardsim_vision::ncc::coarse_ncc(&art, &slot);
    let refined = refine_ncc(&art, &slot, coarse.spec);
    assert!(refined.ncc > 0.95, "refined ncc: {}", refined.ncc);
    assert!(
        (refined.spec.scale - spec.scale).abs() < 0.08,
        "{:?}",
        refined.spec
    );
    assert!(
        (refined.spec.center.0 - spec.center.0).abs() < 0.1,
        "{:?}",
        refined.spec
    );
    assert!(
        (refined.spec.center.1 - spec.center.1).abs() < 0.1,
        "{:?}",
        refined.spec
    );
}

#[test]
fn another_cards_art_scores_lower() {
    let official = official_image(false);
    let spec = NccSpec {
        scale: 0.55,
        center: (0.45, 0.40),
    };
    let rect = Rect {
        x0: 100.0,
        y0: 90.0,
        x1: 265.0,
        y1: 325.0,
    };
    let frame = render_slot(&official, &rect, &spec);
    let slot = slot_grid(&frame, &rect, Mask::Rect(0.12));
    let ncc = ncc_at(&art(&official_image(true)), &slot, spec);
    assert!(ncc < 0.7, "ncc for another art: {ncc}");
}

#[test]
fn a_flat_slot_has_no_correlation() {
    let frame = RgbaImage::from_pixel(400, 400, Rgba([120, 120, 120, 255]));
    let rect = Rect {
        x0: 100.0,
        y0: 90.0,
        x1: 265.0,
        y1: 325.0,
    };
    let slot = slot_grid(&frame, &rect, Mask::Rect(0.12));
    let ncc = ncc_at(
        &art(&official_image(false)),
        &slot,
        NccSpec {
            scale: 0.5,
            center: (0.5, 0.5),
        },
    );
    assert_eq!(ncc, 0.0);
}

#[test]
fn the_default_gate_sits_between_the_measured_wrong_and_correct_scores() {
    // 判定は、ラベルのうち読み手がnullを返す19枠で測った。誤りの最大NCCは0.759、正解の最小は0.805。
    const _: () = assert!(DEFAULT_NCC_GATE > 0.759);
    const _: () = assert!(DEFAULT_NCC_GATE <= 0.805);
    // 2番手との差も同じ19枠で、誤りの最大0.045、正解の最小0.118。
    const _: () = assert!(DEFAULT_NCC_DIFF > 0.045);
    const _: () = assert!(DEFAULT_NCC_DIFF <= 0.118);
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

/// 元の絵にごく弱い横方向の明るさの傾きを足した、ほとんど同じ絵。
fn tweak(image: &RgbaImage) -> RgbaImage {
    let mut out = image.clone();
    for y in 0..out.height() {
        for x in 0..out.width() {
            let add = 10.0 * x as f32 / (out.width() - 1) as f32;
            let p = out.get_pixel(x, y).0;
            out.put_pixel(
                x,
                y,
                Rgba([
                    (f32::from(p[0]) + add).min(255.0) as u8,
                    (f32::from(p[1]) + add).min(255.0) as u8,
                    (f32::from(p[2]) + add).min(255.0) as u8,
                    255,
                ]),
            );
        }
    }
    out
}

/// どの候補とも似ていない、粗い升目の絵。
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

fn judge_with(art: Vec<ArtLook>) -> NccJudge {
    NccJudge {
        art,
        gate: DEFAULT_NCC_GATE,
        diff: DEFAULT_NCC_DIFF,
        candidates: 3,
    }
}

fn judge_rect() -> Rect {
    Rect {
        x0: 100.0,
        y0: 90.0,
        x1: 265.0,
        y1: 325.0,
    }
}

fn judge_spec() -> NccSpec {
    NccSpec {
        scale: 0.55,
        center: (0.45, 0.40),
    }
}

/// 正解の絵・別の絵・その混ぜ物の3枚で、最良と2番手を確かめる。
fn three_art() -> (RgbaImage, Vec<ArtLook>) {
    let a = official_image(false);
    let b = stripe_image();
    let c = blend(&a, &b, 0.6);
    let art = vec![art_of(&a, 1), art_of(&b, 2), art_of(&c, 3)];
    (a, art)
}

#[test]
fn the_judge_returns_the_best_candidate_and_the_runner_up() {
    let (a, art) = three_art();
    let frame = render_slot(&a, &judge_rect(), &judge_spec());
    let guess = judge_with(art)
        .judge(&frame, &judge_rect(), &[1, 2, 3])
        .expect("the strong match is accepted");
    assert_eq!(guess.best.0, 1, "best card");
    let (second, hit) = guess.second.expect("a runner-up");
    assert_ne!(second, 1, "the runner-up is another card");
    assert_eq!(
        guess.diff,
        guess.best.1.ncc - hit.ncc,
        "diff to the runner-up"
    );
    assert!(guess.best.1.ncc > 0.9, "ncc: {}", guess.best.1.ncc);
    assert!(guess.diff > DEFAULT_NCC_DIFF, "diff: {}", guess.diff);
}

#[test]
fn the_judge_rejects_a_weak_match() {
    let (_, art) = three_art();
    let frame = render_slot(&noise_image(), &judge_rect(), &judge_spec());
    let guess = cardsim_vision::ncc::judge_candidates(
        &art,
        &frame,
        &judge_rect(),
        Mask::Rect(0.12),
        &[1, 2, 3],
    )
    .expect("the candidates are all present");
    assert!(
        guess.best.1.ncc < DEFAULT_NCC_GATE,
        "ncc: {}",
        guess.best.1.ncc
    );
    assert!(
        judge_with(art)
            .judge(&frame, &judge_rect(), &[1, 2, 3])
            .is_none(),
        "a weak best match is not accepted"
    );
}

#[test]
fn the_judge_says_nothing_when_a_candidate_has_no_art() {
    let (a, art) = three_art();
    let frame = render_slot(&a, &judge_rect(), &judge_spec());
    // 9は絵が無い。正解と比べていないかもしれないので出さない。
    let rect = judge_rect();
    let judge =
        |c: &[u32]| cardsim_vision::ncc::judge_candidates(&art, &frame, &rect, Mask::Rect(0.12), c);
    assert!(judge(&[1, 2, 3]).is_some(), "all art present");
    assert!(judge(&[1, 2, 9]).is_none(), "a candidate without art");
    assert!(judge(&[1]).is_none(), "no runner-up");
}

#[test]
fn the_judge_rejects_a_close_runner_up() {
    let a = official_image(false);
    let a2 = tweak(&a);
    let art = vec![art_of(&a, 1), art_of(&a2, 3)];
    let frame = render_slot(&a, &judge_rect(), &judge_spec());
    let guess = cardsim_vision::ncc::judge_candidates(
        &art,
        &frame,
        &judge_rect(),
        Mask::Rect(0.12),
        &[1, 3],
    )
    .expect("the candidates are all present");
    assert!(
        guess.best.1.ncc > DEFAULT_NCC_GATE,
        "ncc: {}",
        guess.best.1.ncc
    );
    assert!(guess.diff < DEFAULT_NCC_DIFF, "diff: {}", guess.diff);
    assert!(
        judge_with(art)
            .judge(&frame, &judge_rect(), &[1, 3])
            .is_none(),
        "a close runner-up is not accepted"
    );
}

#[test]
fn the_judge_compares_each_gate_at_its_boundary() {
    let (a, art) = three_art();
    let frame = render_slot(&a, &judge_rect(), &judge_spec());
    let guess = cardsim_vision::ncc::judge_candidates(
        &art,
        &frame,
        &judge_rect(),
        Mask::Rect(0.12),
        &[1, 2, 3],
    )
    .expect("the candidates are all present");
    let ncc = guess.best.1.ncc;
    let diff = guess.diff;

    let mut judge = judge_with(art);
    judge.gate = ncc + 0.001;
    judge.diff = 0.0;
    assert!(judge.judge(&frame, &judge_rect(), &[1, 2, 3]).is_none());
    judge.gate = ncc - 0.001;
    assert!(judge.judge(&frame, &judge_rect(), &[1, 2, 3]).is_some());

    judge.gate = 0.0;
    judge.diff = diff + 0.001;
    assert!(judge.judge(&frame, &judge_rect(), &[1, 2, 3]).is_none());
    judge.diff = diff - 0.001;
    assert!(judge.judge(&frame, &judge_rect(), &[1, 2, 3]).is_some());
}
