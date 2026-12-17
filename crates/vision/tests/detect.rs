use cardsim_vision::detect::SaveReason;
use cardsim_vision::detect::{
    ChangeDetector, ELEMENT_SITES, Element, ElementSite, element_image, mean_abs_diff,
};
use cardsim_vision::layout::{Anchor, Place, Region};
use cardsim_vision::serve::Frame;

/// 1920×1080の一色のフレーム。
fn frame_value(value: u8) -> Frame {
    Frame {
        width: 1920,
        height: 1080,
        rgba: vec![value; 1920 * 1080 * 4],
        time_ms: 0,
    }
}

/// 矩形内のRGBをすべて `value` にして塗りつぶす。
fn paint(frame: &mut Frame, box_1080: (u32, u32, u32, u32), value: u8) {
    let (x0, y0, x1, y1) = box_1080;
    for y in y0..y1 {
        for x in x0..x1 {
            let index = (y as usize * 1920 + x as usize) * 4;
            frame.rgba[index] = value;
            frame.rgba[index + 1] = value;
            frame.rgba[index + 2] = value;
            frame.rgba[index + 3] = 255;
        }
    }
}

#[test]
fn mean_abs_diff_is_zero_for_equal_and_counts_all_channels() {
    assert_eq!(mean_abs_diff(&[0, 10, 20], &[0, 10, 20]), 0.0);
    assert!((mean_abs_diff(&[0, 10, 20], &[10, 20, 40]) - 40.0 / 3.0).abs() < 1e-5);
    assert!(mean_abs_diff(&[], &[]).is_infinite());
    assert!(mean_abs_diff(&[1], &[1, 2]).is_infinite());
}

/// 要素が前の画像と同じで、最後に落ち着いたときの画像とは違えば、落ち着いたと判定する。
#[test]
fn an_element_settles_when_it_stays_same_and_differs_from_the_last_settled_picture() {
    let mut det = ChangeDetector::new(1, 0);
    let mut a = frame_value(20);
    paint(&mut a, (1610, 605, 1905, 680), 80);
    // 1枚目は落ち着いたとして読む。
    let first = det.push(&a, 0);
    assert!(first.settled, "{first:?}");
    // 同じ絵はもう落ち着かない。
    assert!(!det.push(&a, 250).settled);
    // 自分のPPだけが変わったフレームでは、まだ落ち着かない。
    let mut b = a.clone();
    paint(&mut b, (1610, 605, 1905, 680), 220);
    assert!(!det.push(&b, 500).settled);
    // 同じ絵が続いたので落ち着く。
    assert!(det.push(&b, 750).settled);
    // 落ち着いた後の同じ絵は落ち着かない。
    assert!(!det.push(&b, 1000).settled);
    // 前の絵へ戻すと、また動いてから落ち着く（最後に落ち着いた絵が更新される）。
    assert!(!det.push(&a, 1250).settled);
    assert!(det.push(&a, 1500).settled);
}

/// 要素が動き続ける間は、保存間隔を過ぎるたびに保存する。
#[test]
fn the_gap_save_fires_once_per_interval_while_an_element_keeps_moving() {
    let mut det = ChangeDetector::new(1, 1000);
    let mut saves: Vec<(u64, SaveReason)> = Vec::new();
    for step in 0..=12u64 {
        let now_ms = step * 250;
        let mut frame = frame_value(20);
        let value = ((step * 13) % 200 + 30) as u8;
        paint(&mut frame, (1610, 605, 1905, 680), value);
        let outcome = det.push(&frame, now_ms);
        if outcome.settled {
            saves.push((now_ms, SaveReason::Stable));
        } else if outcome.gap {
            saves.push((now_ms, SaveReason::Gap));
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

/// 止まった画面は、間隔が満了しても保存しない。
#[test]
fn a_stopped_screen_is_not_saved_when_the_gap_expires() {
    let mut det = ChangeDetector::new(1, 1000);
    let frame = frame_value(20);
    assert!(det.push(&frame, 0).settled);
    for now_ms in [250, 1000, 2000, 10_000] {
        let outcome = det.push(&frame, now_ms);
        assert!(!outcome.settled && !outcome.gap, "{now_ms}");
    }
}

/// 間隔が0なら、間隔の保存は起こさない。
#[test]
fn max_gap_zero_disables_the_gap_save() {
    let mut det = ChangeDetector::new(1, 0);
    let mut a = frame_value(20);
    let mut b = frame_value(200);
    paint(&mut a, (1610, 605, 1905, 680), 50);
    paint(&mut b, (1610, 605, 1905, 680), 220);
    assert!(det.push(&a, 0).settled);
    let moved = det.push(&b, 60_000);
    assert!(!moved.settled && !moved.gap, "{moved:?}");
    assert!(det.push(&b, 60_250).settled);
}

/// 架空の範囲外の要素は切り出せないが、表にある盤面は切り出せる。
#[test]
fn one_unavailable_element_does_not_hide_the_others() {
    let frame = frame_value(20);
    let place = Place::new(frame.width, frame.height);
    let outside = ElementSite {
        id: Element::Board,
        region: Region::anchored(2000, 2000, 2100, 2100, Anchor::Start, Anchor::Start),
        width: 96,
        threshold: 4.0,
    };
    assert_eq!(element_image(&frame, &place, outside), None);
    let board = ELEMENT_SITES
        .iter()
        .copied()
        .find(|site| site.id == Element::Board)
        .expect("the board is in the table");
    assert!(element_image(&frame, &place, board).is_some());
}

/// 2×2のフレームではパニックせず、どの要素も落ち着いたとは判定しない。
#[test]
fn a_tiny_frame_does_not_panic() {
    let frame = Frame {
        width: 2,
        height: 2,
        rgba: vec![10; 16],
        time_ms: 0,
    };
    let mut det = ChangeDetector::new(1, 0);
    let outcome = det.push(&frame, 0);
    assert!(!outcome.settled && !outcome.gap);
    let outcome = det.push(&frame, 250);
    assert!(!outcome.settled && !outcome.gap);
}

/// 保存の理由の語。
#[test]
fn save_reasons_name_the_index_words() {
    assert_eq!(SaveReason::Stable.name(), "stable");
    assert_eq!(SaveReason::Gap.name(), "gap");
    assert_eq!(SaveReason::Scene.name(), "scene");
}
