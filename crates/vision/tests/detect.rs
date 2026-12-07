use cardsim_vision::detect::{ChangeDetector, SaveReason, THUMB_H, THUMB_W, diff, thumb};

fn make_uniform_rgba(w: u32, h: u32, r: u8, g: u8, b: u8) -> Vec<u8> {
    let mut buf = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        buf.extend_from_slice(&[r, g, b, 255]);
    }
    buf
}

#[test]
fn thumb_of_uniform_image_is_uniform() {
    let rgba = make_uniform_rgba(640, 360, 42, 128, 200);
    let t = thumb(&rgba, 640, 360);
    assert_eq!(t.len(), (THUMB_W * THUMB_H) as usize);
    let first = t[0];
    assert!(t.iter().all(|&px| px == first));

    // 160x90のような倍数でない大きさでも確かめる。
    let rgba_odd = make_uniform_rgba(333, 197, 90, 90, 90);
    let t_odd = thumb(&rgba_odd, 333, 197);
    assert_eq!(t_odd.len(), (THUMB_W * THUMB_H) as usize);
    assert!(t_odd.iter().all(|&px| px == 90));
}

#[test]
fn diff_identical_is_zero_and_black_vs_white_is_one() {
    let black_rgba = make_uniform_rgba(320, 180, 0, 0, 0);
    let white_rgba = make_uniform_rgba(320, 180, 255, 255, 255);
    let black = thumb(&black_rgba, 320, 180);
    let white = thumb(&white_rgba, 320, 180);

    assert_eq!(diff(&black, &black), 0.0);
    assert_eq!(diff(&white, &white), 0.0);
    assert!((diff(&black, &white) - 1.0).abs() < 1e-6);
    assert!((diff(&white, &black) - 1.0).abs() < 1e-6);
}

/// 全画素が同じ値のサムネイル。
fn flat(value: u8) -> Vec<u8> {
    vec![value; (THUMB_W * THUMB_H) as usize]
}

#[test]
fn change_detector_behavior() {
    let stable_frames = 3;
    let mut det = ChangeDetector::new(0.02, 0.004, stable_frames, 0);

    let screen_a = flat(20);
    let screen_b = flat(200);

    // 1. 最初のフレームは保存する。
    assert_eq!(det.push(screen_a.clone(), 0), Some(SaveReason::Stable));

    // 2. 静的な画面はもう保存しない。
    for _ in 0..10 {
        assert_eq!(det.push(screen_a.clone(), 0), None);
    }

    // 3. 絶えず変わる（動画の）列は保存しない。
    for step in 1..=20u8 {
        let anim_val = 20u8.wrapping_add(step.wrapping_mul(10));
        assert_eq!(det.push(flat(anim_val), 0), None);
    }

    // 4. 変化の後に `stable_frames` 枚の安定したフレームが来たら、ちょうど1度保存する。
    // screen_b への移行（このフレームは最後の動画のフレームと違う）。
    assert_eq!(det.push(screen_b.clone(), 0), None);
    // ここで screen_b の `stable_frames` 枚の安定したフレームを入れる。1..(stable_frames - 1) 枚目はまだ保存しない。
    for _ in 0..(stable_frames - 1) {
        assert_eq!(det.push(screen_b.clone(), 0), None);
    }
    // `stable_frames` 枚目の安定したフレームが保存を起こす。
    assert_eq!(det.push(screen_b.clone(), 0), Some(SaveReason::Stable));
    // その後の screen_b の安定したフレームはもう保存しない。
    for _ in 0..5 {
        assert_eq!(det.push(screen_b.clone(), 0), None);
    }

    // 5. 保存の後は基準が動く。古い画面に戻って落ち着くとまた保存する。
    assert_eq!(det.push(screen_a.clone(), 0), None);
    for _ in 0..(stable_frames - 1) {
        assert_eq!(det.push(screen_a.clone(), 0), None);
    }
    assert_eq!(det.push(screen_a.clone(), 0), Some(SaveReason::Stable));
    assert_eq!(det.push(screen_a, 0), None);
}

#[test]
fn the_gap_save_fires_once_per_interval_while_the_screen_keeps_changing() {
    let mut det = ChangeDetector::new(0.02, 0.004, 3, 1000);
    let mut saves: Vec<(u64, SaveReason)> = Vec::new();
    for step in 0..=12u16 {
        let now_ms = u64::from(step) * 250;
        if let Some(reason) = det.push(flat((20 + step * 10) as u8), now_ms) {
            saves.push((now_ms, reason));
        }
    }
    assert_eq!(
        saves,
        vec![
            (0, SaveReason::Stable),
            (1000, SaveReason::Gap),
            (2000, SaveReason::Gap),
            (3000, SaveReason::Gap),
        ]
    );
}

#[test]
fn a_stopped_screen_is_not_saved_when_the_gap_expires() {
    let mut det = ChangeDetector::new(0.02, 0.004, 3, 1000);
    let screen = flat(20);
    assert_eq!(det.push(screen.clone(), 0), Some(SaveReason::Stable));
    for now_ms in [250, 1000, 2000, 10_000] {
        assert_eq!(det.push(screen.clone(), now_ms), None, "{now_ms}");
    }
}

#[test]
fn the_gap_save_fires_on_the_first_changed_frame_after_the_interval() {
    let mut det = ChangeDetector::new(0.02, 0.004, 3, 1000);
    let old = flat(20);
    assert_eq!(det.push(old.clone(), 0), Some(SaveReason::Stable));
    // 止まった画面のままでは、間隔が満了しても保存しない。
    assert_eq!(det.push(old.clone(), 1500), None);
    // 変化した最初のフレームで保存する。間隔は最後の保存から数える。
    assert_eq!(det.push(flat(200), 1750), Some(SaveReason::Gap));
}

#[test]
fn max_gap_zero_disables_the_gap_save() {
    let mut det = ChangeDetector::new(0.02, 0.004, 3, 0);
    let old = flat(20);
    let new = flat(200);
    assert_eq!(det.push(old, 0), Some(SaveReason::Stable));
    // 間隔が満了していても、間隔の保存は起こさない。
    assert_eq!(det.push(new.clone(), 60_000), None);
    // 落ち着いたときの保存は残る。
    assert_eq!(det.push(new.clone(), 60_250), None);
    assert_eq!(det.push(new.clone(), 60_500), None);
    assert_eq!(det.push(new, 60_750), Some(SaveReason::Stable));
}

#[test]
fn a_settled_save_is_stable_even_when_the_gap_has_expired() {
    let mut det = ChangeDetector::new(0.02, 0.004, 3, 1000);
    let old = flat(20);
    let new = flat(200);
    assert_eq!(det.push(old, 0), Some(SaveReason::Stable));
    assert_eq!(det.push(new.clone(), 250), None);
    assert_eq!(det.push(new.clone(), 500), None);
    assert_eq!(det.push(new.clone(), 750), None);
    // 4枚目で落ち着き、間隔も満了している。落ち着いた保存として返す。
    assert_eq!(det.push(new, 1000), Some(SaveReason::Stable));
}

#[test]
fn save_reasons_name_the_index_words() {
    assert_eq!(SaveReason::Stable.name(), "stable");
    assert_eq!(SaveReason::Gap.name(), "gap");
}
