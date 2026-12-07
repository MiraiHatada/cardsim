//! 枠の絵と公式の絵の正規化相互相関（NCC）。
//!
//! 枠のイラスト領域と、公式の絵のイラスト領域の一部を同じ格子で比べる。
//! 倍率と中心を動かして最も相関する範囲を探す。
//! 値は-1..=1で、明るさとコントラストの一次変換では変わらない。

use crate::art::sample_bilinear;
use crate::board::{
    ART_AREA, DEFAULT_LOOK_SCALES, Look, Mask, OFFICIAL_ART, Rect, card_looks, look_specs,
};
use cardsim_data::CardCatalog;
use image::RgbaImage;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// NCCを測る格子の幅（セル数）。
pub const NCC_W: usize = 16;
/// NCCを測る格子の高さ（セル数）。
pub const NCC_H: usize = 16;

/// 公式の絵のイラスト領域を保持する格子の一辺（セル数）。
pub const ART_RES: usize = 192;

/// セルの値を、セルの内側の何×何点の平均で作るか。
/// 点で標本すると細かい模様で位置がわずかにずれただけで相関が落ちるため、セルの範囲で平均する。
const SUB: usize = 2;

/// 粗い探索で使う倍率。盤面のイラストの切り出しは0.20〜0.96に散らばるため、その範囲を覆う。
pub const COARSE_SCALES: [f32; 11] = [
    0.20, 0.28, 0.36, 0.44, 0.52, 0.60, 0.68, 0.76, 0.84, 0.92, 0.96,
];
/// 粗い探索で使う中心の範囲と間隔。
const COARSE_CENTER_MIN: f32 = 0.125;
const COARSE_CENTER_MAX: f32 = 0.875;
const COARSE_CENTER_STEP: f32 = 0.125;
/// 判定で索引の距離から絞る候補の数。
pub const JUDGE_CANDIDATES: usize = 64;

/// 公式の絵の見た目1つと、そのイラスト領域の輝度の格子。
#[derive(Clone, Debug)]
pub struct ArtLook {
    pub card_id: u32,
    pub look: Look,
    pub hash: String,
    /// 読み手の候補（ローテーション対象かトークン）か。
    pub candidate: bool,
    /// `ART_RES * ART_RES` の輝度。行優先で、[`OFFICIAL_ART`] を覆う。
    pub luma: Vec<f32>,
}

/// 枠のイラスト領域の輝度の格子。マスクで除いたセルは持たない。
#[derive(Clone, Debug)]
pub struct SlotGrid {
    cells: Vec<SlotCell>,
    norm: f32,
}

#[derive(Clone, Copy, Debug)]
struct SlotCell {
    /// セルの中心の、イラスト領域に対する相対座標。0..1。
    fu: f32,
    fv: f32,
    /// セルの幅と高さ（イラスト領域に対する相対値）。
    du: f32,
    dv: f32,
    /// 平均を引いた輝度。
    centered: f32,
}

/// 公式の絵の切り出し位置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NccSpec {
    /// 公式のイラスト領域に対する切り出し範囲の比率。
    pub scale: f32,
    /// 切り出し範囲の中心。公式のイラスト領域に対する相対座標。
    pub center: (f32, f32),
}

/// NCCとそのときの切り出し位置。
#[derive(Clone, Copy, Debug)]
pub struct NccHit {
    pub ncc: f32,
    pub spec: NccSpec,
}

/// 公式の絵のイラスト領域を、`ART_RES` の格子に縮小する。
pub fn art_luma(img: &RgbaImage) -> Vec<f32> {
    let (w, h) = img.dimensions();
    let raw = img.as_raw();
    let mut out = vec![0.0f32; ART_RES * ART_RES];
    for y in 0..ART_RES {
        let v = (y as f32 + 0.5) / ART_RES as f32;
        let oy = (OFFICIAL_ART.y0 + v * OFFICIAL_ART.height()) * h as f32;
        for x in 0..ART_RES {
            let u = (x as f32 + 0.5) / ART_RES as f32;
            let ox = (OFFICIAL_ART.x0 + u * OFFICIAL_ART.width()) * w as f32;
            // セルの内側の4点を平均し、縮小の折り返しを減らす。
            let mut sum = 0.0f32;
            for sy in 0..2 {
                for sx in 0..2 {
                    let dx = (sx as f32 - 0.5)
                        * 0.5
                        * (OFFICIAL_ART.width() * w as f32 / ART_RES as f32);
                    let dy = (sy as f32 - 0.5)
                        * 0.5
                        * (OFFICIAL_ART.height() * h as f32 / ART_RES as f32);
                    let (r, g, b) = sample_bilinear(raw, w, h, ox + dx, oy + dy);
                    sum += luma(r, g, b);
                }
            }
            out[y * ART_RES + x] = sum * 0.25;
        }
    }
    out
}

fn luma(r: f32, g: f32, b: f32) -> f32 {
    0.299 * r + 0.587 * g + 0.114 * b
}

/// 格子の実数座標から輝度を双線形で取る。格子の外は端の値を使う。
fn sample_grid(grid: &[f32], x: f32, y: f32) -> f32 {
    let x = x.clamp(0.0, (ART_RES - 1) as f32);
    let y = y.clamp(0.0, (ART_RES - 1) as f32);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(ART_RES - 1);
    let y1 = (y0 + 1).min(ART_RES - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let at = |xx: usize, yy: usize| grid[yy * ART_RES + xx];
    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
    let bot = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
    top * (1.0 - fy) + bot * fy
}

/// 盤面の枠からNCC用の格子を作る。`rect` はカードの表示領域、`mask` は外周の除去。
pub fn slot_grid(frame: &RgbaImage, rect: &Rect, mask: Mask) -> SlotGrid {
    slot_grid_with(frame, rect, mask, NCC_W, NCC_H)
}

/// [`slot_grid`] の格子の大きさを指定する版。粗い探索では小さい格子を使う。
pub fn slot_grid_with(frame: &RgbaImage, rect: &Rect, mask: Mask, w: usize, h: usize) -> SlotGrid {
    let (fw, fh) = frame.dimensions();
    let raw = frame.as_raw();
    let mut cells = Vec::with_capacity(w * h);
    for ty in 0..h {
        for tx in 0..w {
            let u = (tx as f32 + 0.5) / w as f32;
            let v = (ty as f32 + 0.5) / h as f32;
            if !mask.used(u, v) {
                continue;
            }
            // `u`・`v` はイラスト領域（[`ART_AREA`]）に対する相対座標。
            let du = 1.0 / w as f32;
            let dv = 1.0 / h as f32;
            let mut sum = 0.0f32;
            for sy in 0..SUB {
                for sx in 0..SUB {
                    let su = u + ((sx as f32 + 0.5) / SUB as f32 - 0.5) * du;
                    let sv = v + ((sy as f32 + 0.5) / SUB as f32 - 0.5) * dv;
                    let px = rect.x0 + (ART_AREA.x0 + su * ART_AREA.width()) * rect.width();
                    let py = rect.y0 + (ART_AREA.y0 + sv * ART_AREA.height()) * rect.height();
                    let (r, g, b) = sample_bilinear(raw, fw, fh, px, py);
                    sum += luma(r, g, b);
                }
            }
            cells.push(SlotCell {
                fu: u,
                fv: v,
                du,
                dv,
                centered: sum / (SUB * SUB) as f32,
            });
        }
    }
    let mean = cells.iter().map(|c| c.centered).sum::<f32>() / cells.len().max(1) as f32;
    let mut sq = 0.0;
    for c in &mut cells {
        c.centered -= mean;
        sq += c.centered * c.centered;
    }
    SlotGrid {
        cells,
        norm: sq.sqrt(),
    }
}

/// 公式の絵と枠の格子のNCC。どちらかの分散がほぼ0なら0。
pub fn ncc_at(art: &ArtLook, slot: &SlotGrid, spec: NccSpec) -> f32 {
    if slot.cells.is_empty() || slot.norm <= 1e-4 {
        return 0.0;
    }
    let n = slot.cells.len() as f32;
    let k = (ART_RES - 1) as f32;
    let (mut sum, mut sum2, mut dot) = (0.0f32, 0.0f32, 0.0f32);
    for c in &slot.cells {
        let mut t_sum = 0.0f32;
        for sy in 0..SUB {
            for sx in 0..SUB {
                let fu = c.fu + ((sx as f32 + 0.5) / SUB as f32 - 0.5) * c.du;
                let fv = c.fv + ((sy as f32 + 0.5) / SUB as f32 - 0.5) * c.dv;
                let x = (spec.center.0 + (fu - 0.5) * spec.scale) * k;
                let y = (spec.center.1 + (fv - 0.5) * spec.scale) * k;
                t_sum += sample_grid(&art.luma, x, y);
            }
        }
        let t = t_sum / (SUB * SUB) as f32;
        sum += t;
        sum2 += t * t;
        dot += c.centered * t;
    }
    let var = sum2 - sum * sum / n;
    if var <= 1e-6 {
        return 0.0;
    }
    (dot / (slot.norm * var.sqrt())).clamp(-1.0, 1.0)
}

fn hit(art: &ArtLook, slot: &SlotGrid, spec: NccSpec) -> NccHit {
    NccHit {
        ncc: ncc_at(art, slot, spec),
        spec,
    }
}

/// 粗い格子（8x8のセル）で、倍率11通り×中心7x7の最良のNCCを探す。
pub fn coarse_ncc(art: &ArtLook, slot: &SlotGrid) -> NccHit {
    coarse_ncc_top(art, slot, 1)
        .into_iter()
        .next()
        .expect("the coarse grid is not empty")
}

/// 粗い格子で上位 `n` 通りの切り出し位置を返す。
///
/// 細かく探すときの起点を複数持つため。
/// 粗い格子の最良がまぐれの位置でも、別の起点から本当の一致に届くことがある。
pub fn coarse_ncc_top(art: &ArtLook, slot: &SlotGrid, n: usize) -> Vec<NccHit> {
    let mut top: Vec<NccHit> = Vec::with_capacity(n + 1);
    let mut cy = COARSE_CENTER_MIN;
    while cy <= COARSE_CENTER_MAX + 1e-6 {
        let mut cx = COARSE_CENTER_MIN;
        while cx <= COARSE_CENTER_MAX + 1e-6 {
            for &scale in &COARSE_SCALES {
                let h = hit(
                    art,
                    slot,
                    NccSpec {
                        scale,
                        center: (cx, cy),
                    },
                );
                if top.len() < n || h.ncc > top[n - 1].ncc {
                    let at = top.iter().position(|e| h.ncc > e.ncc).unwrap_or(top.len());
                    top.insert(at, h);
                    top.truncate(n);
                }
            }
            cx += COARSE_CENTER_STEP;
        }
        cy += COARSE_CENTER_STEP;
    }
    top
}

/// 粗い格子の最良の周りを3段の局所格子で細かく探す。
///
/// 1段目は倍率±0.05・中心±0.10、2段目は±0.0125・±0.025、3段目は±0.006・±0.012の範囲を、それぞれ5×5×5の格子で見る。
pub fn refine_ncc(art: &ArtLook, slot: &SlotGrid, start: NccSpec) -> NccHit {
    let mut best = hit(art, slot, start);
    for (scale_step, center_step) in [(0.025, 0.05), (0.00625, 0.0125), (0.003, 0.006)] {
        let origin = best.spec;
        for iy in -2..=2 {
            for ix in -2..=2 {
                for is in -2..=2 {
                    let spec = NccSpec {
                        scale: (origin.scale + is as f32 * scale_step).clamp(0.20, 0.96),
                        center: (
                            (origin.center.0 + ix as f32 * center_step).clamp(0.0, 1.0),
                            (origin.center.1 + iy as f32 * center_step).clamp(0.0, 1.0),
                        ),
                    };
                    let h = hit(art, slot, spec);
                    if h.ncc > best.ncc {
                        best = h;
                    }
                }
            }
        }
    }
    best
}

/// カードの公式画像を、見た目ごとに読み込む。
///
/// `include_all` が false なら読み手の候補（ローテーション対象とトークン）だけを読む。
///
/// 画像の読み込みは枚数が多いので、利用できるプロセッサで手分けする。
pub fn build_art_looks(
    catalog: &CardCatalog,
    images_dir: &Path,
    include_all: bool,
) -> Vec<ArtLook> {
    let mut jobs: Vec<(u32, Look, String, bool)> = Vec::new();
    for meta in catalog.iter() {
        let candidate = meta.rotation || meta.is_token;
        if !include_all && !candidate {
            continue;
        }
        for (look, hash) in card_looks(catalog, meta) {
            jobs.push((meta.def.id.raw(), look, hash, candidate));
        }
    }
    let threads = std::thread::available_parallelism()
        .map(std::num::NonZero::get)
        .unwrap_or(1)
        .min(8)
        .min(jobs.len().max(1));
    if jobs.is_empty() {
        return Vec::new();
    }
    if threads <= 1 {
        return jobs
            .into_iter()
            .filter_map(|(card_id, look, hash, candidate)| {
                load_look(images_dir, card_id, look, hash, candidate)
            })
            .collect();
    }
    let chunk = jobs.len().div_ceil(threads);
    let mut out = Vec::with_capacity(jobs.len());
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for part in jobs.chunks(chunk) {
            handles.push(scope.spawn(move || {
                part.iter()
                    .filter_map(|(card_id, look, hash, candidate)| {
                        load_look(images_dir, *card_id, *look, hash.clone(), *candidate)
                    })
                    .collect::<Vec<ArtLook>>()
            }));
        }
        for handle in handles {
            out.extend(handle.join().expect("the art loader thread panicked"));
        }
    });
    out
}

fn load_look(
    images_dir: &Path,
    card_id: u32,
    look: Look,
    hash: String,
    candidate: bool,
) -> Option<ArtLook> {
    let path = images_dir.join(format!("{hash}.png"));
    let img = image::open(&path).ok()?;
    Some(ArtLook {
        card_id,
        look,
        hash,
        candidate,
        luma: art_luma(&img.into_rgba8()),
    })
}

/// 枠ごとに、カードごとの最良のNCCと、正解・2番手の関係。
#[derive(Clone, Debug)]
pub struct SlotNcc {
    pub correct: NccHit,
    pub correct_coarse: NccHit,
    /// 正解のカードが読み手の候補に入っているか。
    pub expected_in_candidates: bool,
    /// 正解のカードの粗い格子での順位（1が最良）。候補のカードだけを数える。
    pub correct_coarse_rank: usize,
    pub second: Option<(u32, NccHit)>,
    pub second_coarse: Option<(u32, NccHit)>,
    pub diff: f32,
}

/// 見た目ごとに、粗い格子の上位 `starts` 通りから細かく探した結果。
#[derive(Clone, Copy, Debug)]
pub struct LookSearch {
    pub coarse: NccHit,
    pub best: NccHit,
}

/// 見た目ごとに、粗い格子の上位 `starts` 通りを起点に細かく探す。
pub fn search_look(
    art: &ArtLook,
    coarse_slot: &SlotGrid,
    fine_slot: &SlotGrid,
    starts: usize,
) -> LookSearch {
    let top = coarse_ncc_top(art, coarse_slot, starts);
    let coarse = top[0];
    // 粗い格子のNCCは細かい格子の値と比べられないので、最良は細かく探した値だけから選ぶ。
    let mut best = refine_ncc(art, fine_slot, coarse.spec);
    for h in &top[1..] {
        let r = refine_ncc(art, fine_slot, h.spec);
        if r.ncc > best.ncc {
            best = r;
        }
    }
    LookSearch { coarse, best }
}

/// 全カード・全見た目を細かく探し、正解と2番手の関係を返す。正解の絵が無ければ `None`。
///
/// `starts` は見た目ごとに細かく探す起点の数。測定では1を使う。
pub fn judge_slot_full(
    art: &[ArtLook],
    frame: &RgbaImage,
    rect: &Rect,
    mask: Mask,
    expected: u32,
    starts: usize,
) -> Option<SlotNcc> {
    let slot_coarse = slot_grid_with(frame, rect, mask, 8, 8);
    let slot_fine = slot_grid(frame, rect, mask);
    let mut coarse: HashMap<u32, NccHit> = HashMap::new();
    let mut best: HashMap<u32, NccHit> = HashMap::new();
    let mut candidate_ids: Vec<u32> = Vec::new();
    for look in art {
        let s = search_look(look, &slot_coarse, &slot_fine, starts);
        coarse
            .entry(look.card_id)
            .and_modify(|e| {
                if s.coarse.ncc > e.ncc {
                    *e = s.coarse;
                }
            })
            .or_insert(s.coarse);
        best.entry(look.card_id)
            .and_modify(|e| {
                if s.best.ncc > e.ncc {
                    *e = s.best;
                }
            })
            .or_insert(s.best);
        if look.candidate && !candidate_ids.contains(&look.card_id) {
            candidate_ids.push(look.card_id);
        }
    }
    summarize(&best, &coarse, &candidate_ids, expected)
}

/// 枠の測定結果を、正解・2番手・順位にまとめる。
fn summarize(
    best: &HashMap<u32, NccHit>,
    coarse: &HashMap<u32, NccHit>,
    candidate_ids: &[u32],
    expected: u32,
) -> Option<SlotNcc> {
    let correct = *best.get(&expected)?;
    let correct_coarse = *coarse.get(&expected)?;
    let expected_in_candidates = candidate_ids.contains(&expected);
    let mut ranked: Vec<(u32, NccHit)> =
        candidate_ids.iter().map(|&id| (id, coarse[&id])).collect();
    ranked.sort_by(|a, b| b.1.ncc.total_cmp(&a.1.ncc).then(a.0.cmp(&b.0)));
    let correct_coarse_rank = ranked
        .iter()
        .position(|(id, _)| *id == expected)
        .map_or(ranked.len() + 1, |i| i + 1);
    let mut second: Option<(u32, NccHit)> = None;
    let mut second_coarse: Option<(u32, NccHit)> = None;
    let mut ids: Vec<u32> = best.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        if id == expected || !candidate_ids.contains(&id) {
            continue;
        }
        let h = best[&id];
        if second.is_none_or(|(_, b)| h.ncc > b.ncc) {
            second = Some((id, h));
        }
        let h = coarse[&id];
        if second_coarse.is_none_or(|(_, b)| h.ncc > b.ncc) {
            second_coarse = Some((id, h));
        }
    }
    let diff = second.map_or(1.0, |(_, s)| correct.ncc - s.ncc);
    Some(SlotNcc {
        correct,
        correct_coarse,
        expected_in_candidates,
        correct_coarse_rank,
        second,
        second_coarse,
        diff,
    })
}

/// 候補のカードだけを細かく探した結果。
#[derive(Clone, Debug)]
pub struct CandidateGuess {
    pub best: (u32, NccHit),
    /// 最良の見た目の画像のハッシュ。
    pub best_hash: String,
    pub second: Option<(u32, NccHit)>,
    pub diff: f32,
}

/// 索引の上位K枚だけをNCCで細かく探し、最良と2番手を返す。
///
/// 判定はこの結果を下限と比べる。`candidates` は索引の距離順。
pub fn judge_candidates(
    art: &[ArtLook],
    frame: &RgbaImage,
    rect: &Rect,
    mask: Mask,
    candidates: &[u32],
) -> Option<CandidateGuess> {
    if candidates.is_empty() {
        return None;
    }
    let slot_coarse = slot_grid_with(frame, rect, mask, 8, 8);
    let slot_fine = slot_grid(frame, rect, mask);
    let wanted: HashSet<u32> = candidates.iter().copied().collect();
    let mut best: HashMap<u32, NccHit> = HashMap::new();
    let mut best_hash: HashMap<u32, String> = HashMap::new();
    for look in art {
        if !wanted.contains(&look.card_id) {
            continue;
        }
        let s = search_look(look, &slot_coarse, &slot_fine, 1);
        let entry = best.entry(look.card_id).or_insert(s.best);
        if s.best.ncc > entry.ncc {
            *entry = s.best;
            best_hash.insert(look.card_id, look.hash.clone());
        } else {
            best_hash
                .entry(look.card_id)
                .or_insert_with(|| look.hash.clone());
        }
    }
    // 絵の無い候補があると、正解を比べずに別のカードを出しうる。2番手が無ければ差も測れない。
    if best.len() < wanted.len() || best.len() < 2 {
        return None;
    }
    let mut ranked: Vec<(u32, NccHit)> = best.into_iter().collect();
    ranked.sort_by(|a, b| b.1.ncc.total_cmp(&a.1.ncc).then(a.0.cmp(&b.0)));
    let best = ranked[0];
    let second = Some(ranked[1]);
    let diff = best.1.ncc - ranked[1].1.ncc;
    Some(CandidateGuess {
        best,
        best_hash: best_hash.get(&best.0).cloned().unwrap_or_default(),
        second,
        diff,
    })
}

/// 判定で使う最良のNCCの下限。読み手がnullを返すラベル付きの19枠で、誤りの最大0.759と正解の最小0.805の間。
pub const DEFAULT_NCC_GATE: f32 = 0.80;
/// 判定で使う、2番手との差の下限。同じ19枠で、誤りの最大0.045と正解の最小0.118の間。
pub const DEFAULT_NCC_DIFF: f32 = 0.08;

/// 索引の候補をNCCで並べ直す判定器。公式の絵は起動時に一度だけ読む。
#[derive(Clone, Debug)]
pub struct NccJudge {
    pub art: Vec<ArtLook>,
    pub gate: f32,
    pub diff: f32,
    pub candidates: usize,
}

impl NccJudge {
    /// 読み手の候補（ローテーション対象とトークン）の公式画像を読む。
    /// 読み込みの報告は `out` に書き、出し方は呼んだ側が決める。
    pub fn load(catalog: &CardCatalog, images_dir: &Path, out: &mut dyn std::io::Write) -> Self {
        let t0 = std::time::Instant::now();
        let art = build_art_looks(catalog, images_dir, false);
        let _ = writeln!(
            out,
            "loaded {} official looks for the NCC judgement in {:.1}s",
            art.len(),
            t0.elapsed().as_secs_f64()
        );
        NccJudge {
            art,
            gate: DEFAULT_NCC_GATE,
            diff: DEFAULT_NCC_DIFF,
            candidates: JUDGE_CANDIDATES,
        }
    }

    /// `candidates`（索引の距離順）をNCCで探し、下限を満たす最良のカードを返す。
    pub fn judge(
        &self,
        frame: &RgbaImage,
        rect: &Rect,
        candidates: &[u32],
    ) -> Option<CandidateGuess> {
        let guess = judge_candidates(&self.art, frame, rect, Mask::Rect(0.12), candidates)?;
        (guess.best.1.ncc >= self.gate && guess.diff >= self.diff).then_some(guess)
    }
}

/// 既定の索引と同じ倍率・中心の組を返す。測定の再現に使う。
pub fn default_specs() -> Vec<crate::board::LookSpec> {
    look_specs(&DEFAULT_LOOK_SCALES, &crate::board::DEFAULT_LOOK_CENTERS)
}
