//! HUDから手番・数値・ボタンの状態を認識する。

use crate::glyph::{Digits, Font, Glyph, Ink, JUNK, SizeRule, segment, segment_counting};
use crate::layout::{self, Region, crop};
use crate::trace::{ExtraPpTrace, GlyphDiag, RegionNote, RegionTrace, Reject, Trace, TurnTrace};
use image::RgbaImage;
use serde::{Deserialize, Serialize};

/// ターン終了ボタンの色から判定した手番。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Turn {
    Me,
    Enemy,
}

/// エクストラPPボタンを使用するプレイヤー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Me,
    Enemy,
}

/// 画像から認識したHUDの数値とボタンの状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hud {
    pub enemy_hand: Option<u8>,
    pub enemy_deck: Option<u8>,
    pub enemy_grave: Option<u8>,
    pub enemy_pp: Option<u8>,
    pub enemy_pp_max: Option<u8>,
    pub turn: Option<Turn>,
    pub my_pp: Option<u8>,
    pub my_pp_max: Option<u8>,
    pub combo: Option<u8>,
    pub my_hand: Option<u8>,
    pub my_deck: Option<u8>,
    pub my_grave: Option<u8>,
    pub enemy_life: Option<u8>,
    pub my_life: Option<u8>,
    pub enemy_ep: Option<u8>,
    pub enemy_sep: Option<u8>,
    pub my_ep: Option<u8>,
    pub my_sep: Option<u8>,
    pub extra_pp_cooldown: Option<u8>,
    pub extra_pp_side: Option<Side>,
}

impl Hud {
    /// 対戦中の画面とみなせるだけの値が読めているか。
    ///
    /// デッキ編成などの画面ではHUDの値がすべて `null` になる。
    /// 盤面の枠が1つも無いときに `board` を出すかどうかの判定に使う。
    /// 欄を足したときに見落とさないよう、全欄を分解して見る。
    pub fn has_battle_info(&self) -> bool {
        let Hud {
            enemy_hand,
            enemy_deck,
            enemy_grave,
            enemy_pp,
            enemy_pp_max,
            turn,
            my_pp,
            my_pp_max,
            combo,
            my_hand,
            my_deck,
            my_grave,
            enemy_life,
            my_life,
            enemy_ep,
            enemy_sep,
            my_ep,
            my_sep,
            extra_pp_cooldown,
            extra_pp_side,
        } = self;
        enemy_hand.is_some()
            || enemy_deck.is_some()
            || enemy_grave.is_some()
            || enemy_pp.is_some()
            || enemy_pp_max.is_some()
            || turn.is_some()
            || my_pp.is_some()
            || my_pp_max.is_some()
            || combo.is_some()
            || my_hand.is_some()
            || my_deck.is_some()
            || my_grave.is_some()
            || enemy_life.is_some()
            || my_life.is_some()
            || enemy_ep.is_some()
            || enemy_sep.is_some()
            || my_ep.is_some()
            || my_sep.is_some()
            || extra_pp_cooldown.is_some()
            || extra_pp_side.is_some()
    }
}

/// 横の隙間で隣り合う数字を数にまとめる。
/// 各まとまりは `digits` の索引を持つ。
/// `digits` は `x0` の順に並んでいることを前提とする。
pub fn join_groups(digits: &[(u32, u32, u8)], max_gap: u32) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut last_x1: Option<u32> = None;
    for (i, &(x0, x1, _)) in digits.iter().enumerate() {
        match last_x1 {
            Some(prev) if x0 <= prev + max_gap => groups
                .last_mut()
                .expect("a group exists when a last x1 does")
                .push(i),
            _ => groups.push(vec![i]),
        }
        last_x1 = Some(x1);
    }
    groups
}

/// `group` が作る数の値。数字を順につなぎ、255で頭打ちにする。
fn group_value(digits: &[(u32, u32, u8)], group: &[usize]) -> u8 {
    let mut val: u32 = 0;
    for &i in group {
        val = val * 10 + u32::from(digits[i].2);
    }
    val.min(255) as u8
}

/// 隣り合う分類済みの数字を横の隙間で複数桁の数につなぐ。
/// `digits` は `x0` で並んでいること。
pub fn join_numbers(digits: &[(u32, u32, u8)], max_gap: u32) -> Vec<u8> {
    join_groups(digits, max_gap)
        .iter()
        .map(|g| group_value(digits, g))
        .collect()
}

/// 領域内で分類した数字、結合した数値、グリフごとの診断記録。
struct DigitRun {
    /// 受け入れた数字。左から右：(x0, x1, class)。
    hits: Vec<(u32, u32, u8)>,
    /// つないだ数。
    numbers: Vec<u8>,
    /// 分類器に届いたすべてのグリフの診断。同じ順。
    diags: Vec<GlyphDiag>,
}

/// 1つの領域のグリフを分類する。
///
/// `margin` が `None` なら距離の上限とJUNKクラスで判定する。
/// `Some((min_margin, min_ratio))` なら `Digits::classify_with_rejection` のマージンと比の条件も使う。
fn digit_run(
    glyphs: &[Glyph],
    digits: &Digits,
    fonts: &[(Font, f32)],
    max_dist: f32,
    margin: Option<(f32, f32)>,
    max_gap: u32,
) -> DigitRun {
    let (min_margin, min_ratio) = margin.unwrap_or((0.0, 1.0));
    let mut hits = Vec::new();
    let mut hit_diags = Vec::new();
    let mut diags = Vec::with_capacity(glyphs.len());
    for g in glyphs {
        let ex = digits.explain(&g.feat, fonts);
        let mut d = GlyphDiag {
            x0: g.x0,
            x1: g.x1,
            class: ex.map_or(255, |e| e.class),
            dist: ex.map_or(f32::INFINITY, |e| e.dist),
            other: ex.map_or(f32::INFINITY, |e| e.other_dist),
            used: false,
            number: None,
            reject: None,
        };
        match digits.classify_with_rejection(&g.feat, fonts, max_dist, min_margin, min_ratio) {
            Some(m) if m.class != JUNK => {
                d.class = m.class;
                d.dist = m.dist;
                d.used = true;
                hit_diags.push(diags.len());
                hits.push((g.x0, g.x1, m.class));
            }
            Some(_) => d.reject = Some(Reject::Junk),
            None => {
                d.reject = Some(if !d.dist.is_finite() {
                    Reject::NoTemplate
                } else if d.dist > max_dist {
                    Reject::MaxDist
                } else {
                    Reject::Margin
                });
            }
        }
        diags.push(d);
    }
    let groups = join_groups(&hits, max_gap);
    let numbers = groups.iter().map(|g| group_value(&hits, g)).collect();
    for (gi, group) in groups.iter().enumerate() {
        for &hi in group {
            diags[hit_diags[hi]].number = Some(gi);
        }
    }
    DigitRun {
        hits,
        numbers,
        diags,
    }
}

/// `glyphs` のうち領域の形の規則が残したグリフの数（呼び出し側を見る）。
fn shape_kept(glyphs: &[Glyph], keep: impl Fn(&Glyph) -> bool) -> (Vec<Glyph>, usize) {
    let kept: Vec<Glyph> = glyphs.iter().filter(|g| keep(g)).cloned().collect();
    let dropped = glyphs.len() - kept.len();
    (kept, dropped)
}

/// ターンのボタンの輪。
///
/// 丸いターンのボタンの周りの緑の輪は、プレイヤーに合法手が無いことを表す（シムの `legal_actions` が「ターンを終える」だけのとき）。
/// 撮影で測ると、緑の輪は領域の短い辺の中心から0.48〜0.55にあり（ボタンの円盤は約0.37で終わる）、一周すべて鮮やかな緑（割合0.95〜1.00）。
/// 素のボタンには輪が無い（0.00）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TurnRing {
    /// 最良の円の鮮やかな緑の画素の割合（0..1）。
    pub green: f32,
}

/// 緑の輪の割合がこれ以上なら「合法手が無い」。
pub const GREEN_RING_MIN: f32 = 0.5;

/// ターン終了ボタンの周囲を走査し、緑の輪を検出する。
///
/// ボタン自身の円盤の外の半径（領域の短い辺の0.40〜0.58）だけを走査する。
/// ボタン本体は手番によって青または赤になるため、走査範囲から除く。
pub fn read_turn_ring(frame: &RgbaImage) -> TurnRing {
    let crop = crop(frame, &layout::TURN);
    let (w, h) = (crop.width(), crop.height());
    if w == 0 || h == 0 {
        return TurnRing::default();
    }
    let cx = w as f32 / 2.0;
    let cy = h as f32 / 2.0;
    let m = w.min(h) as f32;
    let r0 = (m * 0.40) as i32;
    let r1 = (m * 0.58) as i32;
    let mut ring = TurnRing::default();
    for r in r0..=r1 {
        let (mut green, mut n) = (0u32, 0u32);
        for k in 0..180 {
            let a = std::f32::consts::TAU * k as f32 / 180.0;
            let x = (cx + r as f32 * a.cos()).round() as i32;
            let y = (cy + r as f32 * a.sin()).round() as i32;
            if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                continue;
            }
            n += 1;
            let p = crop.get_pixel(x as u32, y as u32);
            let (r_, g_, b_) = (
                f32::from(p[0]) / 255.0,
                f32::from(p[1]) / 255.0,
                f32::from(p[2]) / 255.0,
            );
            let mx = r_.max(g_).max(b_);
            let mn = r_.min(g_).min(b_);
            if mx < 0.40 || mx <= 1e-6 || (mx - mn) / mx < 0.45 {
                continue;
            }
            let d = mx - mn;
            let hue = if mx == r_ {
                (60.0 * (g_ - b_) / d).rem_euclid(360.0)
            } else if mx == g_ {
                60.0 * (b_ - r_) / d + 120.0
            } else {
                60.0 * (r_ - g_) / d + 240.0
            };
            if (90.0..170.0).contains(&hue) {
                green += 1;
            }
        }
        if n == 0 {
            continue;
        }
        let g = green as f32 / n as f32;
        ring.green = ring.green.max(g);
    }
    ring
}
/// ターンのボタンの領域から手番を検出する。
pub fn extract_turn(frame: &RgbaImage) -> Option<Turn> {
    extract_turn_traced(frame, None)
}

fn extract_turn_traced(frame: &RgbaImage, mut trace: Option<&mut Trace>) -> Option<Turn> {
    let crop = crop(frame, &layout::TURN);
    let (w, h) = (crop.width(), crop.height());
    if w == 0 || h == 0 {
        if let Some(t) = trace.as_deref_mut() {
            t.turn = Some(TurnTrace {
                value: None,
                blue: 0,
                red: 0,
            });
        }
        return None;
    }
    let cx = w as f32 / 2.0;
    let cy = h as f32 / 2.0;
    let r_max = (w.min(h) as f32) * 0.35;
    let r_min = (w.min(h) as f32) * 0.05;

    let mut red_sum: u64 = 0;
    let mut blue_sum: u64 = 0;
    let mut count: u64 = 0;

    for y in 0..h {
        let dy = y as f32 - cy;
        for x in 0..w {
            let dx = x as f32 - cx;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist >= r_min && dist <= r_max {
                let p = crop.get_pixel(x, y);
                red_sum += u64::from(p[0]);
                blue_sum += u64::from(p[2]);
                count += 1;
            }
        }
    }

    if count == 0 {
        if let Some(t) = trace.as_deref_mut() {
            t.turn = Some(TurnTrace {
                value: None,
                blue: 0,
                red: 0,
            });
        }
        return None;
    }

    let avg_r = red_sum / count;
    let avg_b = blue_sum / count;

    let value = if avg_b > (avg_r * 12) / 10 && avg_b >= 80 {
        Some(Turn::Me)
    } else if avg_r > (avg_b * 12) / 10 && avg_r >= 80 {
        Some(Turn::Enemy)
    } else {
        None
    };
    if let Some(t) = trace {
        t.turn = Some(TurnTrace {
            value,
            blue: avg_b as u32,
            red: avg_r as u32,
        });
    }
    value
}

/// `digits` の最近傍分類で、`frame` 内のHUDの数値を認識する。
pub fn read_hud(frame: &RgbaImage, digits: &Digits) -> Hud {
    read_hud_traced(frame, digits, None)
}

/// 手札・デッキ・墓場の数の帯で、数字とみなすグリフの最小の幅（フレームの高さに対する割合）。
///
/// 帯の右端の縁は細い縦の断片になり、形が「1」に似る。
/// 幅に対する規則が無いと、照合の距離が遠くても（誤読した3枚で約19〜20）「1」と分類され、隣の数に結合するか数をもう1つ作る。
/// 撮影では縁の断片の幅はフレームの高さの0.0083以下、本物の数字の「1」は0.0111以上。
const COUNTS_MIN_WIDTH: f32 = 0.0095;

/// 数の帯のグリフが数字として扱える幅か。縁の細い断片を除く。
fn counts_glyph_wide_enough(g: &Glyph, frame_h: u32) -> bool {
    g.width() as f32 >= COUNTS_MIN_WIDTH * frame_h as f32
}

/// HUDの値を認識し、`trace` があれば画像分割・分類・拒否理由を記録する。
/// 診断記録の有無で認識結果は変わらない。
pub fn read_hud_traced(frame: &RgbaImage, digits: &Digits, mut trace: Option<&mut Trace>) -> Hud {
    let fh = frame.height();
    let serif_fonts = [(Font::Serif, 1.0)];
    let life_fonts = [(Font::Life, 1.0), (Font::Serif, 1.05)];
    let small_fonts = [(Font::Small, 1.0), (Font::Serif, 1.2)];
    let hud_size = SizeRule {
        h_min: 0.020,
        h_max: 0.035,
        max_aspect: 1.0,
    };
    let pp_size = SizeRule {
        h_min: 0.018,
        h_max: 0.040,
        max_aspect: 1.0,
    };
    let max_gap = (0.015 * fh as f32).round() as u32;

    let mut hud = Hud {
        turn: extract_turn_traced(frame, trace.as_deref_mut()),
        ..Default::default()
    };

    // 2. 自分の数：手札、デッキ、墓場
    {
        let crop = crop(frame, &layout::MY_COUNTS);
        let (glyphs, size_dropped) = segment_counting(&crop, fh, Ink::Hud, hud_size);
        let (glyphs, narrow_dropped) = shape_kept(&glyphs, |g| counts_glyph_wide_enough(g, fh));
        let run = digit_run(&glyphs, digits, &serif_fonts, 25.0, None, max_gap);
        if run.numbers.len() == 3 {
            hud.my_hand = Some(run.numbers[0]);
            hud.my_deck = Some(run.numbers[1]);
            hud.my_grave = Some(run.numbers[2]);
        }
        if let Some(t) = trace.as_deref_mut() {
            t.region(RegionTrace {
                region: "my_counts",
                fields: vec!["my_hand", "my_deck", "my_grave"],
                numbers: run.numbers.iter().map(|&n| u32::from(n)).collect(),
                value: None,
                glyphs: run.diags,
                shape_dropped: size_dropped + narrow_dropped,
                thresholds: (25.0, 0.0, 1.0),
                note: RegionNote::None,
            });
        }
    }

    // 3. 相手の数：手札、デッキ、[墓場]
    {
        let crop = crop(frame, &layout::ENEMY_COUNTS);
        let (glyphs, size_dropped) = segment_counting(&crop, fh, Ink::Hud, hud_size);
        let (glyphs, narrow_dropped) = shape_kept(&glyphs, |g| counts_glyph_wide_enough(g, fh));
        let run = digit_run(&glyphs, digits, &serif_fonts, 25.0, None, max_gap);
        let mut bar_run: Option<DigitRun> = None;
        let mut bar_size_dropped = 0usize;
        if run.numbers.len() == 3 {
            hud.enemy_hand = Some(run.numbers[0]);
            hud.enemy_deck = Some(run.numbers[1]);
            hud.enemy_grave = Some(run.numbers[2]);
        } else if run.numbers.len() == 2 {
            hud.enemy_hand = Some(run.numbers[0]);
            hud.enemy_deck = Some(run.numbers[1]);
            // 墓場の数は下の墓場の帯にある。
            let gbar = layout::crop(frame, &layout::ENEMY_GRAVE_BAR);
            let (g_glyphs, bar_dropped) = segment_counting(&gbar, fh, Ink::Hud, hud_size);
            let (g_glyphs, bar_narrow_dropped) =
                shape_kept(&g_glyphs, |g| counts_glyph_wide_enough(g, fh));
            bar_size_dropped = bar_dropped + bar_narrow_dropped;
            let g = digit_run(&g_glyphs, digits, &serif_fonts, 25.0, None, max_gap);
            if !g.numbers.is_empty() {
                hud.enemy_grave = Some(g.numbers[0]);
            }
            bar_run = Some(g);
        }
        if let Some(t) = trace.as_deref_mut() {
            t.region(RegionTrace {
                region: "enemy_counts",
                fields: vec!["enemy_hand", "enemy_deck", "enemy_grave"],
                numbers: run.numbers.iter().map(|&n| u32::from(n)).collect(),
                value: None,
                glyphs: run.diags,
                shape_dropped: size_dropped + narrow_dropped,
                thresholds: (25.0, 0.0, 1.0),
                note: RegionNote::None,
            });
            if let Some(g) = bar_run {
                t.region(RegionTrace {
                    region: "enemy_grave_bar",
                    fields: vec!["enemy_grave"],
                    numbers: g.numbers.iter().map(|&n| u32::from(n)).collect(),
                    value: None,
                    glyphs: g.diags,
                    shape_dropped: bar_size_dropped,
                    thresholds: (25.0, 0.0, 1.0),
                    note: RegionNote::None,
                });
            }
        }
    }

    // 4. 相手のPP
    {
        let crop = crop(frame, &layout::ENEMY_PP);
        let (glyphs, size_dropped) = segment_counting(&crop, fh, Ink::Pp, pp_size);
        let min_x = (crop.width() as f32 * 0.34) as u32;
        let max_x = (crop.width() as f32 * 0.88) as u32;
        let (right_glyphs, shape_dropped) = shape_kept(&glyphs, |g| g.x0 >= min_x && g.x1 <= max_x);
        let run = digit_run(&right_glyphs, digits, &serif_fonts, 25.0, None, max_gap);
        if run.numbers.len() == 2 {
            hud.enemy_pp = Some(run.numbers[0]);
            hud.enemy_pp_max = Some(run.numbers[1]);
        }
        if let Some(t) = trace.as_deref_mut() {
            t.region(RegionTrace {
                region: "enemy_pp",
                fields: vec!["enemy_pp", "enemy_pp_max"],
                numbers: run.numbers.iter().map(|&n| u32::from(n)).collect(),
                value: None,
                glyphs: run.diags,
                shape_dropped: size_dropped + shape_dropped,
                thresholds: (25.0, 0.0, 1.0),
                note: RegionNote::None,
            });
        }
    }

    // 5. 自分のPP
    {
        let crop = crop(frame, &layout::MY_PP);
        let (glyphs, size_dropped) = segment_counting(&crop, fh, Ink::Pp, pp_size);
        let min_x = (crop.width() as f32 * 0.34) as u32;
        let max_x = (crop.width() as f32 * 0.88) as u32;
        let (right_glyphs, shape_dropped) = shape_kept(&glyphs, |g| g.x0 >= min_x && g.x1 <= max_x);
        let run = digit_run(&right_glyphs, digits, &serif_fonts, 25.0, None, max_gap);
        if run.numbers.len() == 2 {
            hud.my_pp = Some(run.numbers[0]);
            hud.my_pp_max = Some(run.numbers[1]);
        }
        if let Some(t) = trace.as_deref_mut() {
            t.region(RegionTrace {
                region: "my_pp",
                fields: vec!["my_pp", "my_pp_max"],
                numbers: run.numbers.iter().map(|&n| u32::from(n)).collect(),
                value: None,
                glyphs: run.diags,
                shape_dropped: size_dropped + shape_dropped,
                thresholds: (25.0, 0.0, 1.0),
                note: RegionNote::None,
            });
        }
    }

    // 6. コンボ
    {
        let crop = crop(frame, &layout::COMBO);
        let (glyphs, size_dropped) = segment_counting(&crop, fh, Ink::Hud, hud_size);
        let run = digit_run(&glyphs, digits, &serif_fonts, 25.0, None, max_gap);
        if !run.numbers.is_empty() {
            hud.combo = Some(run.numbers[0]);
        }
        if let Some(t) = trace.as_deref_mut() {
            t.region(RegionTrace {
                region: "combo",
                fields: vec!["combo"],
                numbers: run.numbers.iter().map(|&n| u32::from(n)).collect(),
                value: None,
                glyphs: run.diags,
                shape_dropped: size_dropped,
                thresholds: (25.0, 0.0, 1.0),
                note: RegionNote::None,
            });
        }
    }

    // 7. 追加PPのボタン（位置、クールダウン、側）
    let (extra_side, extra_cd) =
        extract_extra_pp_traced(frame, digits, &small_fonts, trace.as_deref_mut());
    hud.extra_pp_side = extra_side;
    hud.extra_pp_cooldown = extra_cd;

    // 8. 相手のライフ
    hud.enemy_life = extract_shield_life_traced(
        frame,
        &layout::ENEMY_LIFE_SEARCH,
        digits,
        &life_fonts,
        max_gap,
        "enemy_life",
        trace.as_deref_mut(),
    );

    // 9. 自分のライフ
    hud.my_life = extract_shield_life_traced(
        frame,
        &layout::MY_LIFE_SEARCH,
        digits,
        &life_fonts,
        max_gap,
        "my_life",
        trace.as_deref_mut(),
    );

    // 10. 進化のバッジ：enemy_ep、enemy_sep、my_ep、my_sep
    hud.enemy_ep = extract_evolve_badge_digit_traced(
        frame,
        &layout::ENEMY_EP,
        digits,
        "enemy_ep",
        trace.as_deref_mut(),
        max_gap,
    );
    hud.enemy_sep = extract_evolve_badge_digit_traced(
        frame,
        &layout::ENEMY_SEP,
        digits,
        "enemy_sep",
        trace.as_deref_mut(),
        max_gap,
    );
    hud.my_ep = extract_evolve_badge_digit_traced(
        frame,
        &layout::MY_EP,
        digits,
        "my_ep",
        trace.as_deref_mut(),
        max_gap,
    );
    hud.my_sep =
        extract_evolve_badge_digit_traced(frame, &layout::MY_SEP, digits, "my_sep", trace, max_gap);

    hud
}

/// 検索の切り出しの中でリーダーのライフの盾を探す。(inner_x, inner_y, inner_w, inner_h) を返す。
pub fn find_shield(crop: &RgbaImage, fh: u32) -> Option<(u32, u32, u32, u32)> {
    let (cw, ch) = (crop.width(), crop.height());
    let sw = (72.0 * fh as f32 / 1080.0).round() as u32;
    let sh = (84.0 * fh as f32 / 1080.0).round() as u32;
    if cw < sw || ch < sh {
        return None;
    }

    let mut best_score = -999999i32;
    let mut best_pos = (0u32, 0u32);

    for y in 0..=(ch - sh) {
        for x in 0..=(cw - sw) {
            let mut score = 0i32;
            let cx = x + sw / 2;
            let cy = y + sh / 2;
            let p_c = crop.get_pixel(cx, cy);
            let (r, g, b) = (i32::from(p_c[0]), i32::from(p_c[1]), i32::from(p_c[2]));
            let is_red = (130..=225).contains(&r) && g <= 90 && b <= 95 && r - g >= 55;
            let is_cream = r >= 190 && g >= 150;
            if is_red || is_cream {
                score += 10;
            }

            let p_top = crop.get_pixel(cx, y + sh * 20 / 100);
            let (tr, tg, tb) = (
                i32::from(p_top[0]),
                i32::from(p_top[1]),
                i32::from(p_top[2]),
            );
            if (135..=185).contains(&tr)
                && (45..=75).contains(&tg)
                && (45..=85).contains(&tb)
                && tr - tg >= 65
            {
                score += 30;
            }

            let p_tl = crop.get_pixel(x + sw * 15 / 100, y + sh * 20 / 100);
            let (tlr, tlg, tlb) = (i32::from(p_tl[0]), i32::from(p_tl[1]), i32::from(p_tl[2]));
            if tlr >= 170 && tlg >= 140 && tlb <= 160 && tlr >= tlg && tlg - tlb >= 20 {
                score += 15;
            }

            let p_tr = crop.get_pixel(x + sw * 85 / 100, y + sh * 20 / 100);
            let (trr, trg, trb) = (i32::from(p_tr[0]), i32::from(p_tr[1]), i32::from(p_tr[2]));
            if trr >= 170 && trg >= 140 && trb <= 160 && trr >= trg && trg - trb >= 20 {
                score += 15;
            }

            if score > best_score {
                best_score = score;
                best_pos = (x, y);
            }
        }
    }

    if best_score >= 65 {
        let inner_w = sw * 64 / 100;
        let inner_x = best_pos.0 + (sw - inner_w) / 2;
        let inner_y = best_pos.1 + sh * 24 / 100;
        let inner_h = sh * 52 / 100;
        Some((inner_x, inner_y, inner_w, inner_h))
    } else {
        None
    }
}

/// リーダーのライフ認識に使う距離上限・最小マージン・最小距離比。
const LIFE_THRESHOLDS: (f32, f32, f32) = (42.0, 6.0, 1.15);
/// PP+1のクールダウン読取に使う距離上限。
/// 数字の断片を誤採用しないよう、読取件数だけを目的に上限を緩めない。
const COOLDOWN_THRESHOLDS: (f32, f32, f32) = (34.0, 5.0, 1.15);
/// 大きさの規則と縦横比の絞り込みが受け入れる最大のリーダーのライフのグリフ（幅／高さ）。
/// 赤い輪郭の「7」や「9」は幅が約0.97なので、0.95では分類器に届く前に落ちていた。
const LIFE_MAX_ASPECT: f32 = 1.05;

/// 検索の領域からリーダーのライフの数字を取り出す。
pub fn extract_shield_life(
    frame: &RgbaImage,
    search_region: &Region,
    digits: &Digits,
    life_fonts: &[(Font, f32)],
    max_gap: u32,
) -> Option<u8> {
    extract_shield_life_traced(
        frame,
        search_region,
        digits,
        life_fonts,
        max_gap,
        "life",
        None,
    )
}

/// リーダーのライフの数字を取り出し、`field` の下に記録する。
fn extract_shield_life_traced(
    frame: &RgbaImage,
    search_region: &Region,
    digits: &Digits,
    life_fonts: &[(Font, f32)],
    max_gap: u32,
    field: &'static str,
    trace: Option<&mut Trace>,
) -> Option<u8> {
    let crop_img = crop(frame, search_region);
    let fh = frame.height();
    let Some((inner_x, inner_y, inner_w, inner_h)) = find_shield(&crop_img, fh) else {
        if let Some(t) = trace {
            t.region(RegionTrace {
                region: field,
                fields: vec![field],
                numbers: Vec::new(),
                value: None,
                glyphs: Vec::new(),
                shape_dropped: 0,
                thresholds: LIFE_THRESHOLDS,
                note: RegionNote::Life { shield: false },
            });
        }
        return None;
    };
    let shield_crop =
        image::imageops::crop_imm(&crop_img, inner_x, inner_y, inner_w, inner_h).to_image();

    let life_size = SizeRule {
        h_min: 0.020,
        h_max: 0.048,
        max_aspect: LIFE_MAX_ASPECT,
    };
    let (glyphs, size_dropped) = segment_counting(&shield_crop, fh, Ink::Life, life_size);
    let (valid_glyphs, shape_dropped) = shape_kept(&glyphs, |g| {
        let aspect = g.width() as f32 / g.height() as f32;
        (0.22..=LIFE_MAX_ASPECT).contains(&aspect)
    });

    let (max_dist, min_margin, min_ratio) = LIFE_THRESHOLDS;
    let run = digit_run(
        &valid_glyphs,
        digits,
        life_fonts,
        max_dist,
        Some((min_margin, min_ratio)),
        max_gap,
    );
    // 桁の一部だけを読んだ値を返さない。分割した全グリフを採用でき、数が1つにまとまることを要する。
    let value = if run.diags.iter().all(|d| d.used) && run.numbers.len() == 1 {
        let n = run.numbers[0];
        if (1..=30).contains(&n) { Some(n) } else { None }
    } else {
        None
    };
    if let Some(t) = trace {
        t.region(RegionTrace {
            region: field,
            fields: vec![field],
            numbers: run.numbers.iter().map(|&n| u32::from(n)).collect(),
            value: value.map(u32::from),
            glyphs: run.diags,
            shape_dropped: size_dropped + shape_dropped,
            thresholds: LIFE_THRESHOLDS,
            note: RegionNote::Life { shield: true },
        });
    }
    value
}

/// PP+1のボタンの一致の情報。
#[derive(Clone, Copy, Debug)]
pub struct PpButtonMatch {
    pub score: i32,
    pub best_y: u32,
    pub btn_w: u32,
    pub btn_h: u32,
}

/// PP+1ボタンの所有側と、相手側・自分側の検出スコア。
/// 検出できなかった場合も両スコアを保持し、原因の分析に使う。
#[derive(Clone, Copy, Debug)]
pub(crate) struct ButtonFound {
    pub side: Option<Side>,
    pub scores: (i32, i32),
}

pub fn locate_pp_button(crop: &RgbaImage, fh: u32) -> Option<PpButtonMatch> {
    let (w, h) = (crop.width(), crop.height());
    let btn_h = (72.0 * fh as f32 / 1080.0).round() as u32;
    let btn_w = (280.0 * fh as f32 / 1080.0).round() as u32;
    if h < btn_h || w < btn_w {
        return None;
    }

    let mut best_score = -999i32;
    let mut best_y = 0;

    for y in 0..=(h - btn_h) {
        let cy = y + btn_h * 28 / 100;
        let mut min_r = 255;
        let mut max_r = 0;
        let mut fill_matches = 0;
        for fx in [0.35, 0.45, 0.55, 0.65, 0.75] {
            let px = (fx * btn_w as f32).round() as u32;
            let p = crop.get_pixel(px, cy);
            min_r = min_r.min(p[0]);
            max_r = max_r.max(p[0]);
            let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
            let is_orange = r >= 140 && g >= 60 && b <= 110 && r > g;
            let is_dark_orange =
                (60..=145).contains(&r) && (25..=85).contains(&g) && b <= 50 && r > g;
            // 使ったボタンは灰色（薄い灰色の塗り、約125〜160）にもなる。
            // オレンジや濃いオレンジだけではない。
            // この状態ではボタンが見つからないことがある。
            let is_grey = (40..=175).contains(&r) && (r - g).abs() <= 20 && (g - b).abs() <= 20;
            if is_orange || is_dark_orange || is_grey {
                fill_matches += 1;
            }
        }

        let mut score = 0;
        if fill_matches >= 4 && (max_r - min_r) <= 28 {
            score += 30;
        } else if fill_matches >= 3 && (max_r - min_r) <= 35 {
            score += 15;
        }

        if score > 0 {
            // 球を確かめる。
            let orb_x = (0.075 * btn_w as f32).round() as u32;
            let orb_cy = y + btn_h / 2;
            let p_orb = crop.get_pixel(orb_x, orb_cy);
            let (or, og, ob) = (
                i32::from(p_orb[0]),
                i32::from(p_orb[1]),
                i32::from(p_orb[2]),
            );
            let orb_orange = or >= 130 && og >= 65 && or > og;
            let orb_grey =
                (35..=160).contains(&or) && (or - og).abs() <= 25 && (og - ob).abs() <= 25;
            if orb_orange || orb_grey {
                score += 20;
            }

            // 下の文字（クールダウンの行）を確かめる。
            let line_y = y + (btn_h as f32 * 0.45).round() as u32;
            let line_h_sz = (btn_h as f32 * 0.48).round() as u32;
            let line_x = (btn_w as f32 * 0.18).round() as u32;
            let line_w_sz = (btn_w as f32 * 0.78).round() as u32;
            let line_sub =
                image::imageops::crop_imm(crop, line_x, line_y, line_w_sz, line_h_sz).to_image();
            let small_size = SizeRule {
                h_min: 0.010,
                h_max: 0.025,
                max_aspect: 1.3,
            };
            let glyphs = segment(&line_sub, fh, Ink::Small, small_size);
            let g_len = glyphs.len();
            if g_len >= 4 {
                score += 40 + (g_len.min(10) as i32 * 3);
            } else if g_len >= 1 {
                score += 10;
            }

            // 上の文字（「PP+1」の行）を確かめる。
            let top_line_y = y + (btn_h as f32 * 0.12).round() as u32;
            let top_line_h = (btn_h as f32 * 0.38).round() as u32;
            let top_sub =
                image::imageops::crop_imm(crop, line_x, top_line_y, line_w_sz, top_line_h)
                    .to_image();
            let top_glyphs = segment(&top_sub, fh, Ink::Small, small_size);
            if (2..=6).contains(&top_glyphs.len()) {
                score += 20;
            }

            if score > best_score {
                best_score = score;
                best_y = y;
            }
        }
    }

    if best_score >= 40 {
        Some(PpButtonMatch {
            score: best_score,
            best_y,
            btn_w,
            btn_h,
        })
    } else {
        None
    }
}

pub fn pp_button_line_crop(crop: &RgbaImage, btn: &PpButtonMatch) -> (RgbaImage, u32) {
    let line_y = btn.best_y + (btn.btn_h as f32 * 0.45).round() as u32;
    let line_h = (btn.btn_h as f32 * 0.48).round() as u32;
    let line_x = (btn.btn_w as f32 * 0.18).round() as u32;
    let line_w = (btn.btn_w as f32 * 0.78).round() as u32;
    (
        image::imageops::crop_imm(crop, line_x, line_y, line_w, line_h).to_image(),
        line_w,
    )
}

/// クールダウンの先頭数字として許容する位置・寸法・縦横比か。
/// 細い縁や横に広い断片を除く。
/// 認識処理と診断テストで同じ判定を使う。
fn cooldown_lead_ok(x0: u32, w: u32, h: u32, fh: u32, line_w: u32) -> bool {
    let aspect = w as f32 / h as f32;
    let w_min = (3.0 * fh as f32 / 1080.0).round() as u32;
    let h_min = (7.0 * fh as f32 / 1080.0).round() as u32;
    (0.20..=0.88).contains(&aspect)
        && w >= w_min
        && h >= h_min
        && (x0 as f32) < 0.22 * line_w as f32
}

/// クールダウンの数値を認識し、診断記録先があればグリフと形状の判定結果を記録する。
fn read_pp_cooldown_traced(
    crop: &RgbaImage,
    btn: &PpButtonMatch,
    fh: u32,
    digits: &Digits,
    small_fonts: &[(Font, f32)],
    found: ButtonFound,
    trace: Option<&mut Trace>,
) -> Option<u8> {
    let (line_crop, line_w) = pp_button_line_crop(crop, btn);
    let small_size = SizeRule {
        h_min: 0.010,
        h_max: 0.025,
        max_aspect: 1.3,
    };
    let (glyphs, size_dropped) = segment_counting(&line_crop, fh, Ink::Small, small_size);
    let line_h = btn.btn_h as f32 * 0.48;
    let (text_glyphs, shape_dropped) = shape_kept(&glyphs, |g| {
        !(g.x0 == 0 && (g.y0 <= 3 || g.height() as f32 > line_h * 0.70))
    });

    let (max_dist, min_margin, min_ratio) = COOLDOWN_THRESHOLDS;
    let lead_aspect = text_glyphs
        .first()
        .map_or(0.0, |g| g.width() as f32 / g.height() as f32);
    let mut note = RegionNote::Cooldown {
        side: found.side,
        line_glyphs: text_glyphs.len(),
        lead_ok: false,
        lead_aspect,
        button_scores: found.scores,
    };
    let mut run = DigitRun {
        hits: Vec::new(),
        numbers: Vec::new(),
        diags: Vec::new(),
    };
    let mut value = None;

    // 「Nターン後に再使用可」の行には少なくとも4つの文字のグリフが要る。
    if text_glyphs.len() >= 4 {
        let first = &text_glyphs[0];
        let lead_ok = cooldown_lead_ok(first.x0, first.width(), first.height(), fh, line_w);
        note = RegionNote::Cooldown {
            side: found.side,
            line_glyphs: text_glyphs.len(),
            lead_ok,
            lead_aspect,
            button_scores: found.scores,
        };
        if lead_ok {
            run = digit_run(
                std::slice::from_ref(first),
                digits,
                small_fonts,
                max_dist,
                Some((min_margin, min_ratio)),
                0,
            );
            // 数字によって縦横比が異なるため、分類後に形状条件を追加しない。
            // 断片の拒否は分類器の距離とマージンで判定する。
            if let Some(&(_, _, class)) = run.hits.first()
                && (1..=9).contains(&class)
            {
                value = Some(class);
            }
        }
    }

    if let Some(t) = trace {
        t.region(RegionTrace {
            region: "extra_pp_cooldown",
            fields: vec!["extra_pp_cooldown"],
            numbers: run.numbers.iter().map(|&n| u32::from(n)).collect(),
            value: value.map(u32::from),
            glyphs: run.diags,
            shape_dropped: size_dropped + shape_dropped,
            thresholds: COOLDOWN_THRESHOLDS,
            note,
        });
    }
    value
}

/// 追加PPのボタン（持ち主の側とクールダウン）を検出する。
fn extract_extra_pp_traced(
    frame: &RgbaImage,
    digits: &Digits,
    small_fonts: &[(Font, f32)],
    mut trace: Option<&mut Trace>,
) -> (Option<Side>, Option<u8>) {
    let fh = frame.height();
    let c_top = crop(frame, &layout::EXTRA_PP_TOP_SEARCH);
    let c_bot = crop(frame, &layout::EXTRA_PP_BOT_SEARCH);

    let m_top = locate_pp_button(&c_top, fh);
    let m_bot = locate_pp_button(&c_bot, fh);

    let s_top = m_top.as_ref().map_or(-999, |m| m.score);
    let s_bot = m_bot.as_ref().map_or(-999, |m| m.score);
    let scores = (s_top, s_bot);

    let (side, cd) = if s_top >= 40 && s_top > s_bot {
        let cd = m_top.and_then(|btn| {
            read_pp_cooldown_traced(
                &c_top,
                &btn,
                fh,
                digits,
                small_fonts,
                ButtonFound {
                    side: Some(Side::Enemy),
                    scores,
                },
                trace.as_deref_mut(),
            )
        });
        (Some(Side::Enemy), cd)
    } else if s_bot >= 40 && s_bot > s_top {
        let cd = m_bot.and_then(|btn| {
            read_pp_cooldown_traced(
                &c_bot,
                &btn,
                fh,
                digits,
                small_fonts,
                ButtonFound {
                    side: Some(Side::Me),
                    scores,
                },
                trace.as_deref_mut(),
            )
        });
        (Some(Side::Me), cd)
    } else {
        (None, None)
    };

    if let Some(t) = trace {
        t.extra_pp = Some(ExtraPpTrace {
            value: side,
            top: s_top,
            bottom: s_bot,
        });
        if side.is_none() {
            // 使えるボタンが無い。クールダウンはまったく読めない。
            t.region(RegionTrace {
                region: "extra_pp_cooldown",
                fields: vec!["extra_pp_cooldown"],
                numbers: Vec::new(),
                value: None,
                glyphs: Vec::new(),
                shape_dropped: 0,
                thresholds: COOLDOWN_THRESHOLDS,
                note: RegionNote::Cooldown {
                    side: None,
                    line_glyphs: 0,
                    lead_ok: false,
                    lead_aspect: 0.0,
                    button_scores: scores,
                },
            });
        }
    }
    (side, cd)
}

fn extract_evolve_badge_digit_traced(
    frame: &RgbaImage,
    region: &Region,
    digits: &Digits,
    field: &'static str,
    trace: Option<&mut Trace>,
    max_gap: u32,
) -> Option<u8> {
    let crop = crop(frame, region);
    let fh = frame.height();
    let evolve_badge_size = SizeRule {
        h_min: 0.018,
        h_max: 0.042,
        max_aspect: 1.0,
    };
    let (cw, ch) = (crop.width() as f32, crop.height() as f32);
    let (glyphs, size_dropped) = segment_counting(&crop, fh, Ink::EvolveBadge, evolve_badge_size);
    // 進化のバッジの中央の数字：y0は0.10..0.60、xは0.20..0.80
    let (center_glyphs, shape_dropped) = shape_kept(&glyphs, |g| {
        let cy = g.y0 as f32 + g.height() as f32 / 2.0;
        let cx = g.x0 as f32 + g.width() as f32 / 2.0;
        cy >= 0.15 * ch && cy <= 0.65 * ch && cx >= 0.20 * cw && cx <= 0.80 * cw
    });
    let serif_fonts = [(Font::Serif, 1.0)];
    let run = digit_run(&center_glyphs, digits, &serif_fonts, 25.0, None, max_gap);
    let value = if run.hits.len() == 1 {
        Some(run.hits[0].2)
    } else {
        None
    };
    if let Some(t) = trace {
        t.region(RegionTrace {
            region: field,
            fields: vec![field],
            numbers: run.numbers.iter().map(|&n| u32::from(n)).collect(),
            value: value.map(u32::from),
            glyphs: run.diags,
            shape_dropped: size_dropped + shape_dropped,
            thresholds: (25.0, 0.0, 1.0),
            note: RegionNote::None,
        });
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_without_hud_values_is_not_a_battle() {
        // デッキ編成などの画面は、HUDのどの値も読めない。
        let mut hud = Hud::default();
        assert!(!hud.has_battle_info());
        hud.my_life = Some(20);
        assert!(hud.has_battle_info());
        hud.my_life = None;
        hud.turn = Some(Turn::Enemy);
        assert!(hud.has_battle_info());
        hud.turn = None;
        // 墓場だけが読める場合も対戦中とする。
        hud.my_grave = Some(3);
        assert!(hud.has_battle_info());
    }

    /// PP+1ボタンのクールダウン表示を分割し、各グリフの寸法と形状条件の判定結果を出力する。
    /// 数字が複数の連結成分に分断され、寸法条件で除外される場合の調査に使う。
    ///
    /// `$env:CARDSIM_EYE_FRAME='data/dev/eye/cases/counters/d1080_0192.png'; cargo test -p cardsim-vision --lib dump_pp_cooldown_line -- --ignored --nocapture`
    ///
    /// `CARDSIM_EYE_MASK=1` を設定すると二値化した行（高さ35 px）も表示する。
    #[test]
    #[ignore = "needs CARDSIM_EYE_FRAME and a frame that shows the PP+1 button"]
    fn dump_pp_cooldown_line() {
        let Ok(path) = std::env::var("CARDSIM_EYE_FRAME") else {
            eprintln!("set CARDSIM_EYE_FRAME to a frame path");
            return;
        };
        let frame = image::open(&path).expect("frame").into_rgba8();
        let fh = frame.height();
        for (name, search) in [
            ("top", &layout::EXTRA_PP_TOP_SEARCH),
            ("bottom", &layout::EXTRA_PP_BOT_SEARCH),
        ] {
            let c = crop(&frame, search);
            let Some(btn) = locate_pp_button(&c, fh) else {
                println!("{name}: no button");
                continue;
            };
            let (line_crop, line_w) = pp_button_line_crop(&c, &btn);
            let size = SizeRule {
                h_min: 0.010,
                h_max: 0.025,
                max_aspect: 1.3,
            };
            let (glyphs, dropped) = segment_counting(&line_crop, fh, Ink::Small, size);
            let line_h = btn.btn_h as f32 * 0.48;
            println!(
                "{name}: score={} y={} line_w={line_w} line_h={line_h:.0} glyphs={} size-dropped={dropped}",
                btn.score,
                btn.best_y,
                glyphs.len()
            );
            for (i, g) in glyphs.iter().enumerate() {
                let aspect = g.width() as f32 / g.height() as f32;
                let edge = g.x0 == 0 && (g.y0 <= 3 || g.height() as f32 > line_h * 0.70);
                let lead_ok = cooldown_lead_ok(g.x0, g.width(), g.height(), fh, line_w);
                println!(
                    "  #{i} x={:3} y={:2} w={:3} h={:3} aspect={aspect:.2} {} {}",
                    g.x0,
                    g.y0,
                    g.width(),
                    g.height(),
                    if edge { "EDGE" } else { "    " },
                    if lead_ok { "LEAD-OK" } else { "" }
                );
            }
            // 行のすべての成分。大きさの規則が落とすものも含む。
            let mask = crate::glyph::binarize(&line_crop, Ink::Small);
            let (_, comps) = crate::glyph::components(&mask, &line_crop);
            let h_min_f = size.h_min * fh as f32;
            let h_max_f = size.h_max * fh as f32;
            for comp in &comps {
                let (w, h) = (comp.width(), comp.height());
                let aspect = w as f32 / h as f32;
                let size_ok =
                    (h as f32) >= h_min_f && (h as f32) <= h_max_f && w as f32 <= 1.3 * h as f32;
                let lead_ok = cooldown_lead_ok(comp.x0, w, h, fh, line_w);
                println!(
                    "  comp x={:3} y={:2} w={w:3} h={h:3} aspect={aspect:.2} area={:4} size_ok={size_ok} lead_ok={lead_ok}",
                    comp.x0, comp.y0, comp.area
                );
            }
            if std::env::var_os("CARDSIM_EYE_MASK").is_some() {
                for y in 0..mask.h {
                    let row: String = (0..mask.w)
                        .map(|x| if mask.get(x, y) { '#' } else { '.' })
                        .collect();
                    println!("{y:2} {row}");
                }
            }
        }
    }
}
