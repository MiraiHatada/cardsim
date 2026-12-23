//! 目印を照合し、場面・ターンの持ち主・覆いを判定する。
//!
//! 場所・寄せ先・しきい値はこのモジュールの表が持つ。
//! 1枚だけから決め、前のフレームでは補わない。

use cardsim_nerve::{Overlay, Scene, SceneState, Side, TurnClue};

use cardsim_cv::Image8Buf;

use crate::layout::{Anchor, PixelRect, Place, Region, TURN};
use crate::marks::{MARK_IDS, MarkId, Marks, edge_query_rgba, match_mark};
use crate::serve::Frame;

/// 目印の場所・寄せ先・しきい値。
#[derive(Clone, Copy, Debug)]
pub struct MarkSite {
    pub id: MarkId,
    pub region: Region,
    pub threshold: f32,
}

/// 目印の表。名前の順は [`MARK_IDS`] と同じ。
pub const MARK_SITES: &[MarkSite] = &[
    MarkSite {
        id: MarkId::MyPp,
        region: Region::anchored(1610, 605, 1905, 680, Anchor::End, Anchor::Centre),
        threshold: 0.45,
    },
    MarkSite {
        id: MarkId::EnemyPp,
        region: Region::anchored(1610, 262, 1905, 358, Anchor::End, Anchor::Centre),
        threshold: 0.45,
    },
    MarkSite {
        id: MarkId::TurnButton,
        region: Region::anchored(1630, 370, 1860, 590, Anchor::End, Anchor::Centre),
        threshold: 0.45,
    },
    // 帯は表示中に字間も含めて広がるため、最大時の幅に領域を合わせる。
    // 盤面が透けると照合スコアが下がる。しきい値は勝利画面などの帯がない画面のスコアより高くする。
    MarkSite {
        id: MarkId::TurnBannerMe,
        region: Region::anchored(400, 430, 1520, 560, Anchor::Centre, Anchor::Centre),
        threshold: 0.40,
    },
    MarkSite {
        id: MarkId::TurnBannerEnemy,
        region: Region::anchored(400, 430, 1520, 560, Anchor::Centre, Anchor::Centre),
        threshold: 0.40,
    },
    MarkSite {
        id: MarkId::EvolveBand,
        region: Region::anchored(420, 450, 1500, 620, Anchor::Centre, Anchor::Centre),
        threshold: 0.55,
    },
    MarkSite {
        id: MarkId::SuperEvolveBand,
        region: Region::anchored(420, 450, 1500, 620, Anchor::Centre, Anchor::Centre),
        threshold: 0.36,
    },
    // 左端のタブか窓の見出しが見えればバトルログと判定する。片方をカーソルが隠しても検出できる。
    MarkSite {
        id: MarkId::BattleLog,
        region: Region::anchored(45, 495, 135, 585, Anchor::Start, Anchor::Centre),
        threshold: 0.55,
    },
    // 窓は画面の左上を基準に配置される。
    MarkSite {
        id: MarkId::BattleLogTitle,
        region: Region::anchored(440, 50, 645, 94, Anchor::Start, Anchor::Start),
        threshold: 0.55,
    },
    MarkSite {
        id: MarkId::Fuse,
        region: Region::anchored(700, 130, 1330, 205, Anchor::Centre, Anchor::Centre),
        threshold: 0.55,
    },
    // 見出しの「モードを」だけを照合し、背景や選択数の違いの影響を抑える。
    MarkSite {
        id: MarkId::Mode,
        region: Region::anchored(705, 150, 875, 190, Anchor::Centre, Anchor::Centre),
        threshold: 0.65,
    },
    MarkSite {
        id: MarkId::Dialog,
        region: Region::anchored(540, 170, 1360, 290, Anchor::Centre, Anchor::Centre),
        threshold: 0.47,
    },
    MarkSite {
        id: MarkId::DescCornerLeft,
        region: Region::anchored(20, 480, 110, 535, Anchor::Start, Anchor::Centre),
        threshold: 0.55,
    },
    MarkSite {
        id: MarkId::DescCornerRight,
        region: Region::anchored(345, 480, 435, 535, Anchor::Start, Anchor::Centre),
        threshold: 0.55,
    },
    MarkSite {
        id: MarkId::Mulligan,
        region: Region::anchored(1584, 840, 1872, 1018, Anchor::End, Anchor::End),
        threshold: 0.60,
    },
    // `cpu-varied-aspect` に結果画面が無く寄せ先を確認できないため、両軸とも中央に置く。
    MarkSite {
        id: MarkId::Result,
        region: Region::anchored(960, 905, 1890, 1000, Anchor::Centre, Anchor::Centre),
        threshold: 0.65,
    },
];

/// 目印の表を引く。表に無ければパニックする（不変条件）。
pub fn mark_site(id: MarkId) -> &'static MarkSite {
    MARK_SITES
        .iter()
        .find(|site| site.id == id)
        .expect("every mark has a site")
}

/// フレーム内の目印の照合スコア。`MARK_IDS` の順に並べる。
#[derive(Clone, Debug)]
pub struct MarkScores {
    pub values: Vec<Option<f32>>,
}

impl MarkScores {
    /// 目印が見えたか。
    pub fn seen(&self, id: MarkId) -> bool {
        let index = MARK_IDS
            .iter()
            .position(|candidate| *candidate == id)
            .expect("every mark id is in MARK_IDS");
        let threshold = mark_site(id).threshold;
        self.values[index].is_some_and(|score| score >= threshold)
    }

    /// 照合スコア。照合できなければ `None`。
    pub fn value(&self, id: MarkId) -> Option<f32> {
        let index = MARK_IDS
            .iter()
            .position(|candidate| *candidate == id)
            .expect("every mark id is in MARK_IDS");
        self.values[index]
    }
}

/// フレーム内の全目印の照合スコアを求める。
///
/// 同じ領域と縮尺が続くときは探索画像を使い回す。
pub fn score_marks(frame: &Frame, marks: &Marks) -> MarkScores {
    let place = Place::new(frame.width, frame.height);
    let mut last: Option<(Region, u32, Option<Image8Buf>)> = None;
    let values = MARK_SITES
        .iter()
        .map(|site| {
            let mark = marks.mark(site.id);
            let same = last.as_ref().is_some_and(|(region, width, _)| {
                *region == site.region && *width == mark.region_width
            });
            if !same {
                let query = edge_query_rgba(
                    &frame.rgba,
                    frame.width,
                    frame.height,
                    &place,
                    &site.region,
                    mark.region_width,
                );
                last = Some((site.region, mark.region_width, query));
            }
            last.as_ref()
                .and_then(|(_, _, query)| query.as_ref())
                .and_then(|query| match_mark(query.view(), mark))
        })
        .collect();
    MarkScores { values }
}

/// フレームから場面・ターンの持ち主・覆いを判定する。
///
/// 場面の目印が見えなければ `unseen`。マリガンと結果を対戦中より優先する。
pub fn read_scene(frame: &Frame, marks: &Marks) -> SceneState {
    let scores = score_marks(frame, marks);
    let place = Place::new(frame.width, frame.height);
    scene_from_scores(frame, &place, &scores)
}

/// 目印の照合スコアとターンの帯・ターン終了ボタンの色から判定する。
pub fn scene_from_scores(frame: &Frame, place: &Place, scores: &MarkScores) -> SceneState {
    let mulligan = scores.seen(MarkId::Mulligan);
    let result = scores.seen(MarkId::Result);
    let battle = scores.seen(MarkId::MyPp)
        || scores.seen(MarkId::EnemyPp)
        || scores.seen(MarkId::TurnButton);
    let scene = if mulligan {
        Scene::Mulligan
    } else if result {
        Scene::Result
    } else if battle {
        Scene::Battle
    } else {
        Scene::Unseen
    };

    // 対戦中の画面以外では同じ場所に別の絵が出るため、ボタンの色は参照しない。
    let button = if scene == Scene::Battle {
        button_side(frame, place)
    } else {
        None
    };
    let banner_me = scores.seen(MarkId::TurnBannerMe);
    let banner_enemy = scores.seen(MarkId::TurnBannerEnemy);
    let (turn, turn_clue) = if banner_me || banner_enemy {
        // 薄い帯では自分と相手の見本の照合スコアに差がつきにくいため、色を優先する。
        let side = banner_side(frame, place).unwrap_or_else(|| {
            let score_me = scores
                .value(MarkId::TurnBannerMe)
                .unwrap_or(f32::NEG_INFINITY);
            let score_enemy = scores
                .value(MarkId::TurnBannerEnemy)
                .unwrap_or(f32::NEG_INFINITY);
            if banner_me && (!banner_enemy || score_me >= score_enemy) {
                Side::Me
            } else {
                Side::Enemy
            }
        });
        (Some(side), Some(TurnClue::Banner))
    } else {
        (button, button.map(|_| TurnClue::Button))
    };

    let mut overlays = Vec::new();
    let battle = scene == Scene::Battle;
    // 対戦中にしか出ない覆いは、ほかの場面にある同じ図柄を誤認しないようにする。
    // ダイアログは結果画面にも出る。進化の演出中は場面が `unseen` でも帯が出る。
    let fuse = battle && scores.seen(MarkId::Fuse);
    let corners = scores.seen(MarkId::DescCornerLeft) && scores.seen(MarkId::DescCornerRight);
    let target_select = battle && corners && !fuse && button != Some(Side::Enemy);
    if battle && (scores.seen(MarkId::BattleLog) || scores.seen(MarkId::BattleLogTitle)) {
        overlays.push(Overlay::BattleLog);
    }
    if fuse {
        overlays.push(Overlay::Fuse);
    }
    if battle && scores.seen(MarkId::Mode) {
        overlays.push(Overlay::Mode);
    }
    if scores.seen(MarkId::Dialog) {
        overlays.push(Overlay::Dialog);
    }
    if target_select {
        overlays.push(Overlay::TargetSelect);
    }
    if scores.seen(MarkId::EvolveBand) {
        overlays.push(Overlay::Evolve);
    }
    if scores.seen(MarkId::SuperEvolveBand) {
        overlays.push(Overlay::SuperEvolve);
    }

    SceneState {
        scene,
        turn,
        turn_clue,
        overlays,
    }
}

/// ターンの帯の文字と光の線が通る範囲。
const BANNER_TEXT: Region = Region::anchored(560, 440, 1360, 545, Anchor::Centre, Anchor::Centre);

/// ターンの帯の色から手番を読む。自分の帯は青、相手の帯は赤。
fn banner_side(frame: &Frame, place: &Place) -> Option<Side> {
    let rect = place.rect(&BANNER_TEXT)?;
    side_by_colour(frame, rect, 20, |_, _| true)
}

/// ターン終了ボタンの円の中の色から手番を読む。
pub fn button_side(frame: &Frame, place: &Place) -> Option<Side> {
    let rect = place.rect(&TURN)?;
    let w = rect.width() as f32;
    let h = rect.height() as f32;
    let cx = f32::midpoint(rect.x0 as f32, rect.x1 as f32);
    let cy = f32::midpoint(rect.y0 as f32, rect.y1 as f32);
    let radius = (w.min(h) * 0.33).max(1.0);
    side_by_colour(frame, rect, 40, |x, y| {
        let dx = x as f32 + 0.5 - cx;
        let dy = y as f32 + 0.5 - cy;
        dx * dx + dy * dy <= radius * radius
    })
}

/// `rect` 内で `inside` を満たす画素の赤と青の中央値を比べる。
/// 差が `margin` を超えれば青が大きいときは自分、赤が大きいときは相手を返す。それ以外は `None`。
fn side_by_colour(
    frame: &Frame,
    rect: PixelRect,
    margin: i32,
    inside: impl Fn(u32, u32) -> bool,
) -> Option<Side> {
    let mut red = Vec::new();
    let mut blue = Vec::new();
    let stride = frame.width as usize * 4;
    for y in rect.y0..rect.y1 {
        for x in rect.x0..rect.x1 {
            if !inside(x, y) {
                continue;
            }
            let index = y as usize * stride + x as usize * 4;
            if index + 2 >= frame.rgba.len() {
                continue;
            }
            red.push(frame.rgba[index]);
            blue.push(frame.rgba[index + 2]);
        }
    }
    if red.is_empty() {
        return None;
    }
    red.sort_unstable();
    blue.sort_unstable();
    let r = i32::from(red[red.len() / 2]);
    let b = i32::from(blue[blue.len() / 2]);
    if b - r > margin {
        Some(Side::Me)
    } else if r - b > margin {
        Some(Side::Enemy)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_nerve::Scene;

    fn frame() -> Frame {
        Frame {
            width: 1920,
            height: 1080,
            rgba: vec![0; 1920 * 1080 * 4],
            time_ms: 0,
        }
    }

    fn empty_scores() -> MarkScores {
        MarkScores {
            values: vec![None; MARK_IDS.len()],
        }
    }

    fn set(scores: &mut MarkScores, id: MarkId, value: f32) {
        let index = MARK_IDS
            .iter()
            .position(|candidate| *candidate == id)
            .expect("the id");
        scores.values[index] = Some(value);
    }

    /// マリガンと結果は、対戦中の目印より先に取る。
    #[test]
    fn mulligan_and_result_take_priority_over_battle() {
        let frame = frame();
        let place = Place::new(frame.width, frame.height);
        let mut scores = empty_scores();
        set(&mut scores, MarkId::MyPp, 0.9);
        assert_eq!(
            scene_from_scores(&frame, &place, &scores).scene,
            Scene::Battle
        );
        set(&mut scores, MarkId::Result, 0.95);
        assert_eq!(
            scene_from_scores(&frame, &place, &scores).scene,
            Scene::Result
        );
        set(&mut scores, MarkId::Mulligan, 0.95);
        assert_eq!(
            scene_from_scores(&frame, &place, &scores).scene,
            Scene::Mulligan
        );
    }

    /// ボタンの円を赤か青で塗る。
    fn paint_button(frame: &mut Frame, red: bool) {
        let (bx0, by0, bx1, by1) = TURN.box_1080();
        let centre_x = f32::midpoint(bx0, bx1);
        let centre_y = f32::midpoint(by0, by1);
        let radius = 60.0;
        for y in (centre_y - radius) as u32..(centre_y + radius) as u32 {
            for x in (centre_x - radius) as u32..(centre_x + radius) as u32 {
                let dx = x as f32 + 0.5 - centre_x;
                let dy = y as f32 + 0.5 - centre_y;
                if dx * dx + dy * dy > radius * radius {
                    continue;
                }
                let index = (y as usize * 1920 + x as usize) * 4;
                if red {
                    frame.rgba[index] = 220;
                    frame.rgba[index + 1] = 30;
                    frame.rgba[index + 2] = 30;
                } else {
                    frame.rgba[index] = 30;
                    frame.rgba[index + 1] = 30;
                    frame.rgba[index + 2] = 220;
                }
                frame.rgba[index + 3] = 255;
            }
        }
    }

    /// 帯が見えれば帯を先に使い、無ければボタンの色を使う。
    #[test]
    fn the_banner_comes_before_the_button() {
        let mut frame = frame();
        let place = Place::new(frame.width, frame.height);
        paint_button(&mut frame, true);
        let mut scores = empty_scores();
        set(&mut scores, MarkId::TurnButton, 0.9);
        let state = scene_from_scores(&frame, &place, &scores);
        assert_eq!(state.turn, Some(Side::Enemy));
        assert_eq!(state.turn_clue, Some(TurnClue::Button));

        set(&mut scores, MarkId::TurnBannerMe, 0.9);
        let state = scene_from_scores(&frame, &place, &scores);
        assert_eq!(state.turn, Some(Side::Me));
        assert_eq!(state.turn_clue, Some(TurnClue::Banner));
    }

    /// 帯から手番を判定するときは色を優先し、色で判定できなければ照合スコアを使う。
    #[test]
    fn the_banner_colour_decides_the_side() {
        let place = Place::new(1920, 1080);
        let mut scores = empty_scores();
        set(&mut scores, MarkId::TurnBannerMe, 0.6);
        set(&mut scores, MarkId::TurnBannerEnemy, 0.56);
        let rect = place.rect(&BANNER_TEXT).expect("the banner area");
        let paint = |colour: [u8; 4]| {
            let mut frame = frame();
            for y in rect.y0..rect.y1 {
                for x in rect.x0..rect.x1 {
                    let index = (y as usize * 1920 + x as usize) * 4;
                    frame.rgba[index..index + 4].copy_from_slice(&colour);
                }
            }
            scene_from_scores(&frame, &place, &scores).turn
        };
        assert_eq!(paint([180, 40, 50, 255]), Some(Side::Enemy));
        assert_eq!(paint([50, 40, 180, 255]), Some(Side::Me));
        assert_eq!(paint([90, 90, 90, 255]), Some(Side::Me));
    }

    /// 対戦中の目印が見えなくても帯は使うが、ボタンの色は使わない。
    #[test]
    fn the_button_colour_is_not_a_turn_outside_the_battle() {
        let mut frame = frame();
        let place = Place::new(frame.width, frame.height);
        paint_button(&mut frame, true);
        let mut scores = empty_scores();
        let state = scene_from_scores(&frame, &place, &scores);
        assert_eq!(
            (state.scene, state.turn, state.turn_clue),
            (Scene::Unseen, None, None)
        );
        set(&mut scores, MarkId::Mulligan, 0.9);
        let state = scene_from_scores(&frame, &place, &scores);
        assert_eq!(
            (state.scene, state.turn, state.turn_clue),
            (Scene::Mulligan, None, None)
        );
        set(&mut scores, MarkId::Mulligan, 0.0);
        set(&mut scores, MarkId::TurnBannerMe, 0.9);
        let state = scene_from_scores(&frame, &place, &scores);
        assert_eq!(
            (state.scene, state.turn, state.turn_clue),
            (Scene::Unseen, Some(Side::Me), Some(TurnClue::Banner))
        );
    }

    /// 照合スコアは見本の並びで参照するため、場所の表も同じ順に並べる。
    #[test]
    fn the_mark_sites_follow_the_order_of_the_samples() {
        let sites: Vec<MarkId> = MARK_SITES.iter().map(|site| site.id).collect();
        assert_eq!(sites, MARK_IDS);
    }

    /// 対象を選ぶ画面は、説明枠の両角が見えても融合の見出しや赤いボタンがあれば判定しない。
    #[test]
    fn the_target_select_screen_disappears_with_the_fuse_header_or_a_red_button() {
        let frame = frame();
        let place = Place::new(frame.width, frame.height);
        let mut scores = empty_scores();
        set(&mut scores, MarkId::MyPp, 0.9);
        set(&mut scores, MarkId::DescCornerLeft, 0.9);
        set(&mut scores, MarkId::DescCornerRight, 0.9);
        assert!(
            scene_from_scores(&frame, &place, &scores)
                .overlays
                .contains(&Overlay::TargetSelect)
        );
        set(&mut scores, MarkId::Fuse, 0.9);
        assert!(
            !scene_from_scores(&frame, &place, &scores)
                .overlays
                .contains(&Overlay::TargetSelect)
        );
        set(&mut scores, MarkId::Fuse, 0.0);
        // ボタンが赤い絵にする。
        let mut red = frame.clone();
        paint_button(&mut red, true);
        assert!(
            !scene_from_scores(&red, &place, &scores)
                .overlays
                .contains(&Overlay::TargetSelect)
        );
    }

    /// 対戦の画面にだけ乗る覆いは、ほかの画面では出さない。ダイアログは結果でも出す。
    #[test]
    fn battle_overlays_stay_out_of_other_scenes_but_dialog_does_not() {
        let frame = frame();
        let place = Place::new(frame.width, frame.height);
        let mut scores = empty_scores();
        set(&mut scores, MarkId::Fuse, 0.9);
        set(&mut scores, MarkId::BattleLog, 0.9);
        set(&mut scores, MarkId::Mode, 0.9);
        set(&mut scores, MarkId::DescCornerLeft, 0.9);
        set(&mut scores, MarkId::DescCornerRight, 0.9);
        let state = scene_from_scores(&frame, &place, &scores);
        assert_eq!(state.scene, Scene::Unseen);
        assert!(state.overlays.is_empty());
        set(&mut scores, MarkId::Dialog, 0.9);
        let state = scene_from_scores(&frame, &place, &scores);
        assert_eq!(state.overlays, vec![Overlay::Dialog]);
        set(&mut scores, MarkId::Mulligan, 0.9);
        let state = scene_from_scores(&frame, &place, &scores);
        assert_eq!(state.scene, Scene::Mulligan);
        assert_eq!(state.overlays, vec![Overlay::Dialog]);
        set(&mut scores, MarkId::Mulligan, 0.0);
        set(&mut scores, MarkId::MyPp, 0.9);
        let state = scene_from_scores(&frame, &place, &scores);
        assert_eq!(state.scene, Scene::Battle);
        assert_eq!(
            state.overlays,
            vec![
                Overlay::BattleLog,
                Overlay::Fuse,
                Overlay::Mode,
                Overlay::Dialog
            ]
        );
    }

    /// 対戦中にタブか見出しのどちらかを検出したらバトルログの覆いを返す。
    #[test]
    fn either_mark_of_the_battle_log_is_enough_but_only_in_battle() {
        let frame = frame();
        let place = Place::new(frame.width, frame.height);
        for id in [MarkId::BattleLog, MarkId::BattleLogTitle] {
            let mut scores = empty_scores();
            set(&mut scores, id, 0.9);
            let state = scene_from_scores(&frame, &place, &scores);
            assert!(
                !state.overlays.contains(&Overlay::BattleLog),
                "{}",
                id.name()
            );
            set(&mut scores, MarkId::MyPp, 0.9);
            let state = scene_from_scores(&frame, &place, &scores);
            assert_eq!(state.overlays, vec![Overlay::BattleLog], "{}", id.name());
        }
    }

    /// 対戦中の画面では、対戦の覆いと演出の帯を出す。
    #[test]
    fn battle_overlays_are_reported_in_battle() {
        let frame = frame();
        let place = Place::new(frame.width, frame.height);
        let mut scores = empty_scores();
        set(&mut scores, MarkId::MyPp, 0.9);
        set(&mut scores, MarkId::Fuse, 0.9);
        set(&mut scores, MarkId::EvolveBand, 0.9);
        let state = scene_from_scores(&frame, &place, &scores);
        assert_eq!(state.scene, Scene::Battle);
        assert!(state.overlays.contains(&Overlay::Fuse));
        assert!(state.overlays.contains(&Overlay::Evolve));
    }
}
