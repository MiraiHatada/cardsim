//! 手札のカードの絵の特徴の抽出・索引の構築・照合。

use cardsim_cards::CardIdTable;
use cardsim_core::Class;
use cardsim_data::CardCatalog;
use image::RgbaImage;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::board::{Rect, crystal_forms};

/// 公式のカード画像の幅（画素）。
pub const OFFICIAL_WIDTH: f32 = 530.0;
/// 公式のカード画像の高さ（画素）。
pub const OFFICIAL_HEIGHT: f32 = 687.0;

/// 公式のカード座標でのコストバッジの中心x。
pub const COST_BADGE_CX: f32 = 63.5;
/// 公式のカード座標でのコストバッジの中心y。
pub const COST_BADGE_CY: f32 = 109.0;
/// 公式のカード座標でのコストバッジの直径。
pub const COST_BADGE_D: f32 = 87.5;

/// 絵の帯の水平方向の範囲（カードの幅に対する割合。x: 0.18..0.38）。
pub const ART_X0: f32 = 0.18;
pub const ART_X1: f32 = 0.38;

/// 絵の帯の垂直方向の範囲（カードの高さに対する割合。y: 0.22..0.70）。
pub const ART_Y0: f32 = 0.22;
pub const ART_Y1: f32 = 0.70;

/// 絵の特徴を作るときのサムネイルの幅（セル数）。
pub const ART_THUMB_W: usize = 12;
/// 絵の特徴を作るときのサムネイルの高さ（セル数）。
pub const ART_THUMB_H: usize = 24;

/// 分類を受け入れる最小のマージン（別のカードまでの最短距離 − 最短距離）。
/// ラベル付きの手札85枚では、誤った2枚のマージンが90〜120、正解は主に120以上だった。
/// この測定では閾値120で両方の候補集合の誤認識が0になり、OCRとの統合結果も最良だった。
pub const ART_MIN_MARGIN: f32 = 120.0;

/// 絵の索引のバイナリ形式のマジックバイト（`b"SVART"`）。
const INDEX_MAGIC: &[u8; 5] = b"SVART";
/// 絵の索引のバイナリ形式の版。
const INDEX_VERSION: u32 = 1;

/// sRGB（0..1）をOKLab（L, a, b）に変換する。
#[expect(
    clippy::excessive_precision,
    reason = "the constants are the values of the published OKLab formula"
)]
pub fn srgb_to_oklab(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let to_linear = |c: f32| -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let lr = to_linear(r.clamp(0.0, 1.0));
    let lg = to_linear(g.clamp(0.0, 1.0));
    let lb = to_linear(b.clamp(0.0, 1.0));

    let l = 0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb;
    let m = 0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb;
    let s = 0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb;

    let l_ = l.cbrt();
    let m_ = m.cbrt();
    let s_ = s.cbrt();

    let lab_l = 0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_;
    let lab_a = 1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_;
    let lab_b = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_;

    (lab_l, lab_a, lab_b)
}

/// RGBAの生のバイト列からRGBを双線形補間で取る。
pub fn sample_bilinear(raw: &[u8], w: u32, h: u32, x: f32, y: f32) -> (f32, f32, f32) {
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;

    let at = |xx: u32, yy: u32, c: usize| -> f32 {
        f32::from(raw[((yy * w + xx) * 4) as usize + c]) / 255.0
    };

    let mut rgb = [0.0f32; 3];
    for (c, out) in rgb.iter_mut().enumerate() {
        let top = at(x0, y0, c) * (1.0 - fx) + at(x1, y0, c) * fx;
        let bot = at(x0, y1, c) * (1.0 - fx) + at(x1, y1, c) * fx;
        *out = top * (1.0 - fy) + bot * fy;
    }
    (rgb[0], rgb[1], rgb[2])
}

/// `rect` の範囲から、次元 `tw * th * 3` の正規化したOKLabのサムネイルの特徴を抽出する。
pub fn extract_feature(img: &RgbaImage, rect: Rect, tw: usize, th: usize) -> Vec<f32> {
    extract_masked_feature(img, rect, tw, th, |_, _| true)
}

/// [`extract_feature`] と同じ正規化したOKLabのサムネイルを作る。
/// `mask` が中心座標を受け入れるセルだけを使う。
/// 座標は領域に対する割合で渡し、正規化も対象のセルだけで行う。
/// マスクの外のセルは0のままなので、同じマスクで作った2つの特徴は正しく比べられる。
pub fn extract_masked_feature(
    img: &RgbaImage,
    rect: Rect,
    tw: usize,
    th: usize,
    mask: impl Fn(f32, f32) -> bool,
) -> Vec<f32> {
    let (iw, ih) = img.dimensions();
    let raw = img.as_raw();
    let mut feat = vec![0.0f32; tw * th * 3];
    let mut used = vec![false; tw * th];

    let cell_w = rect.width() / tw as f32;
    let cell_h = rect.height() / th as f32;

    for ty in 0..th {
        let cy0 = rect.y0 + ty as f32 * cell_h;
        for tx in 0..tw {
            let cx0 = rect.x0 + tx as f32 * cell_w;
            let (mu, mv) = ((tx as f32 + 0.5) / tw as f32, (ty as f32 + 0.5) / th as f32);
            if !mask(mu, mv) {
                continue;
            }
            used[ty * tw + tx] = true;

            // 各セルの中で2x2のサブピクセルを標本にする
            let mut sum_l = 0.0f32;
            let mut sum_a = 0.0f32;
            let mut sum_b = 0.0f32;

            for sy_step in 0..2 {
                let sy = cy0 + f32::midpoint(sy_step as f32, 0.5) * cell_h;
                for sx_step in 0..2 {
                    let sx = cx0 + f32::midpoint(sx_step as f32, 0.5) * cell_w;
                    let (r, g, b) = sample_bilinear(raw, iw, ih, sx, sy);
                    let (l, a, b_ok) = srgb_to_oklab(r, g, b);
                    sum_l += l;
                    sum_a += a;
                    sum_b += b_ok;
                }
            }

            let idx = (ty * tw + tx) * 3;
            feat[idx] = sum_l * 0.25;
            feat[idx + 1] = sum_a * 0.25;
            feat[idx + 2] = sum_b * 0.25;
        }
    }

    normalize_used(&mut feat, &used);
    feat
}

/// 使ったセル（`used[cell]`）で各OKLabのチャンネルを平均0・標準偏差1に正規化する。
pub fn normalize_used(feat: &mut [f32], used: &[bool]) {
    let n = used.iter().filter(|u| **u).count() as f32;
    if n == 0.0 {
        return;
    }
    for c in 0..3 {
        let mut sum = 0.0f32;
        let mut sum_sq = 0.0f32;
        for (i, &u) in used.iter().enumerate() {
            if u {
                let v = feat[i * 3 + c];
                sum += v;
                sum_sq += v * v;
            }
        }
        let mean = sum / n;
        let var = (sum_sq / n - mean * mean).max(1e-6);
        let std = var.sqrt();
        for (i, &u) in used.iter().enumerate() {
            if u {
                feat[i * 3 + c] = (feat[i * 3 + c] - mean) / std;
            }
        }
    }
}

/// 2つの特徴スライスのユークリッド距離の二乗。
pub fn distance_sq(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(&x, &y)| {
            let d = x - y;
            d * d
        })
        .sum()
}

/// 正規名からクラスを取得する。正規化するのは大文字と小文字、前後の空白だけで、ほかの綴りはエラーにする。
pub fn parse_class(s: &str) -> Result<Class, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "neutral" => Ok(Class::Neutral),
        "forest" => Ok(Class::Forest),
        "sword" => Ok(Class::Sword),
        "rune" => Ok(Class::Rune),
        "dragon" => Ok(Class::Dragon),
        "abyss" => Ok(Class::Abyss),
        "haven" => Ok(Class::Haven),
        "portal" => Ok(Class::Portal),
        _ => Err(format!(
            "unknown class '{s}' (canonical: neutral, forest, sword, rune, dragon, abyss, haven, portal)"
        )),
    }
}

/// 指定クラスまたはニュートラルに属し、ローテーション対象かトークンであるカードのID集合。
pub fn class_candidate_ids(catalog: &CardCatalog, class: Class) -> HashSet<u32> {
    catalog
        .iter()
        .filter(|meta| {
            (meta.def.class == class || meta.def.class == Class::Neutral)
                && (meta.rotation || meta.is_token)
        })
        .map(|meta| meta.def.id.raw())
        .collect()
}

/// デッキの候補のカードID：デッキのカードとトークン。
pub fn deck_candidate_ids(catalog: &CardCatalog, deck_ids: &HashSet<u32>) -> HashSet<u32> {
    catalog
        .iter()
        .filter(|meta| deck_ids.contains(&meta.def.id.raw()) || meta.is_token)
        .map(|meta| meta.def.id.raw())
        .collect()
}

/// カード画像の見た目に対応する索引のエントリ。
#[derive(Clone, Debug, PartialEq)]
pub struct ArtEntry {
    pub card_id: u32,
    pub feat: Vec<f32>,
}

/// カード画像の見た目ごとの特徴を保持するバイナリ索引。
#[derive(Clone, Debug, PartialEq)]
pub struct ArtIndex {
    pub fetched_at: String,
    pub used: u32,
    pub missing: u32,
    pub entries: Vec<ArtEntry>,
}

struct LookTask {
    card_id: u32,
    path: PathBuf,
}

impl ArtIndex {
    /// カタログと画像のディレクトリから絵の索引を作る。
    /// 出力を決定的にするためカードIDの昇順でたどる。
    /// 画像は通常・進化後・各スタイルの通常と進化後の順。
    /// 目録の `fetched_at`（無ければ空）を引き継ぐ。
    /// `cards` で【結晶】の形と判定したカードは索引に入れない。本体と絵が同じため、照合時に本体と僅差になる。
    /// 読めた絵が1枚も無ければエラーにする。
    pub fn build(
        catalog: &CardCatalog,
        cards: &CardIdTable,
        images_dir: &Path,
    ) -> Result<Self, String> {
        let fetched_at = catalog.fetched_at().unwrap_or_default().to_string();
        Self::build_with_fetched_at(catalog, cards, images_dir, fetched_at)
    }

    /// 明示した `fetched_at` で絵の索引を作る。
    /// 読めた絵が1枚も無ければエラーにする。
    pub fn build_with_fetched_at(
        catalog: &CardCatalog,
        cards: &CardIdTable,
        images_dir: &Path,
        fetched_at: String,
    ) -> Result<Self, String> {
        let mut tasks = Vec::new();
        let mut missing = 0u32;
        let forms = crystal_forms(cards);

        for meta in catalog.iter().filter(|meta| !forms.contains(&meta.def.id)) {
            let card_id = meta.def.id.raw();
            let mut add_hash = |hash: &str| {
                if hash.is_empty() {
                    return;
                }
                let p = images_dir.join(format!("{hash}.png"));
                if p.exists() {
                    tasks.push(LookTask { card_id, path: p });
                } else {
                    missing += 1;
                }
            };
            add_hash(&meta.image_hash);
            if let Some(h) = &meta.evo_image_hash {
                add_hash(h);
            }
            for s in &meta.styles {
                add_hash(&s.image_hash);
                if let Some(h) = &s.evo_image_hash {
                    add_hash(h);
                }
            }
            // 再録の絵も同じカード定義の見た目として集める。原書の絵は上で足した。
            for &print in catalog.printings_of(meta.def.id) {
                let Some(printing) = catalog.printing(print) else {
                    continue;
                };
                if print.0 == meta.def.id.raw() {
                    continue;
                }
                add_hash(&printing.image_hash);
                if let Some(h) = &printing.evo_image_hash {
                    add_hash(h);
                }
            }
        }

        if tasks.is_empty() {
            // 空の索引は読み手が「絵が無い」と区別できない。索引を作らずに理由を返し、欠けた成果物として扱えるようにする。
            return Err(format!(
                "no card images found under '{}'; the art index would have no entries",
                images_dir.display()
            ));
        }

        let num_threads = std::thread::available_parallelism()
            .map(std::num::NonZero::get)
            .unwrap_or(1)
            .min(tasks.len().max(1));

        let chunk_size = tasks.len().div_ceil(num_threads);
        let chunks: Vec<&[LookTask]> = tasks.chunks(chunk_size).collect();

        let mut thread_results: Vec<Vec<Option<ArtEntry>>> = Vec::new();

        std::thread::scope(|s| {
            let mut handles = Vec::new();
            for chunk in chunks {
                let handle = s.spawn(move || {
                    let mut results = Vec::with_capacity(chunk.len());
                    for task in chunk {
                        if let Ok(img) = image::open(&task.path) {
                            let rgba = img.into_rgba8();
                            let (iw, ih) = (rgba.width() as f32, rgba.height() as f32);
                            let art = Rect {
                                x0: ART_X0 * iw,
                                y0: ART_Y0 * ih,
                                x1: ART_X1 * iw,
                                y1: ART_Y1 * ih,
                            };
                            let feat = extract_feature(&rgba, art, ART_THUMB_W, ART_THUMB_H);
                            results.push(Some(ArtEntry {
                                card_id: task.card_id,
                                feat,
                            }));
                        } else {
                            results.push(None);
                        }
                    }
                    results
                });
                handles.push(handle);
            }
            for h in handles {
                thread_results.push(h.join().unwrap());
            }
        });

        let mut entries = Vec::with_capacity(tasks.len());
        for chunk_result in thread_results {
            for res in chunk_result {
                match res {
                    Some(entry) => entries.push(entry),
                    None => missing += 1,
                }
            }
        }
        if entries.is_empty() {
            return Err(format!(
                "no card images could be read under '{}'; all {} images failed to open",
                images_dir.display(),
                tasks.len()
            ));
        }
        let used = entries.len() as u32;

        Ok(ArtIndex {
            fetched_at,
            used,
            missing,
            entries,
        })
    }

    /// 索引をバイナリ形式で保存する。
    pub fn save(&self, path: &Path) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let file = std::fs::File::create(path)?;
        let mut w = std::io::BufWriter::new(file);
        use std::io::Write;

        w.write_all(INDEX_MAGIC)?;
        w.write_all(&INDEX_VERSION.to_le_bytes())?;

        let fetched_bytes = self.fetched_at.as_bytes();
        w.write_all(&(fetched_bytes.len() as u32).to_le_bytes())?;
        w.write_all(fetched_bytes)?;

        w.write_all(&self.used.to_le_bytes())?;
        w.write_all(&self.missing.to_le_bytes())?;
        w.write_all(&(ART_THUMB_W as u32).to_le_bytes())?;
        w.write_all(&(ART_THUMB_H as u32).to_le_bytes())?;
        w.write_all(&(self.entries.len() as u32).to_le_bytes())?;

        for entry in &self.entries {
            w.write_all(&entry.card_id.to_le_bytes())?;
            for &f in &entry.feat {
                w.write_all(&f.to_le_bytes())?;
            }
        }
        w.flush()?;
        Ok(())
    }

    /// 索引をバイナリ形式から読む。
    pub fn load(path: &Path) -> Result<Self, String> {
        let file = std::fs::File::open(path)
            .map_err(|e| format!("failed to open '{}': {e}", path.display()))?;
        let mut r = std::io::BufReader::new(file);
        use std::io::Read;

        let mut magic = [0u8; 5];
        r.read_exact(&mut magic)
            .map_err(|e| format!("failed to read magic from '{}': {e}", path.display()))?;
        if &magic != INDEX_MAGIC {
            return Err(format!(
                "invalid magic in '{}': expected 'SVART'",
                path.display()
            ));
        }

        let mut u32_buf = [0u8; 4];
        r.read_exact(&mut u32_buf).map_err(|e| {
            format!(
                "failed to read format version from '{}': {e}",
                path.display()
            )
        })?;
        let version = u32::from_le_bytes(u32_buf);
        if version != INDEX_VERSION {
            return Err(format!(
                "unsupported format version {version} in '{}' (expected {INDEX_VERSION})",
                path.display()
            ));
        }

        r.read_exact(&mut u32_buf).map_err(|e| {
            format!(
                "failed to read fetched_at length from '{}': {e}",
                path.display()
            )
        })?;
        let fetched_len = u32::from_le_bytes(u32_buf) as usize;
        let mut fetched_buf = vec![0u8; fetched_len];
        r.read_exact(&mut fetched_buf)
            .map_err(|e| format!("failed to read fetched_at from '{}': {e}", path.display()))?;
        let fetched_at = String::from_utf8(fetched_buf)
            .map_err(|e| format!("invalid UTF-8 in fetched_at: {e}"))?;

        r.read_exact(&mut u32_buf)
            .map_err(|e| format!("failed to read used count: {e}"))?;
        let used = u32::from_le_bytes(u32_buf);

        r.read_exact(&mut u32_buf)
            .map_err(|e| format!("failed to read missing count: {e}"))?;
        let missing = u32::from_le_bytes(u32_buf);

        r.read_exact(&mut u32_buf)
            .map_err(|e| format!("failed to read thumbnail width: {e}"))?;
        let tw = u32::from_le_bytes(u32_buf);

        r.read_exact(&mut u32_buf)
            .map_err(|e| format!("failed to read thumbnail height: {e}"))?;
        let th = u32::from_le_bytes(u32_buf);

        if tw as usize != ART_THUMB_W || th as usize != ART_THUMB_H {
            return Err(format!(
                "thumbnail dimension mismatch in '{}': index has {}x{}, expected {}x{}",
                path.display(),
                tw,
                th,
                ART_THUMB_W,
                ART_THUMB_H
            ));
        }

        r.read_exact(&mut u32_buf)
            .map_err(|e| format!("failed to read entry count: {e}"))?;
        let entry_count = u32::from_le_bytes(u32_buf) as usize;

        let feat_dim = (tw * th * 3) as usize;
        let mut entries = Vec::with_capacity(entry_count);
        for _ in 0..entry_count {
            r.read_exact(&mut u32_buf)
                .map_err(|e| format!("failed to read card_id: {e}"))?;
            let card_id = u32::from_le_bytes(u32_buf);
            let mut feat = vec![0.0f32; feat_dim];
            for f in &mut feat {
                r.read_exact(&mut u32_buf)
                    .map_err(|e| format!("failed to read feature: {e}"))?;
                *f = f32::from_le_bytes(u32_buf);
            }
            entries.push(ArtEntry { card_id, feat });
        }

        Ok(ArtIndex {
            fetched_at,
            used,
            missing,
            entries,
        })
    }

    /// `frame` の中のカードのコストバッジの絵を分類する。
    /// `(accepted_id, margin, best_id)` を返す。
    /// `accepted_id` は `margin >= ART_MIN_MARGIN` のときだけ `Some(best_id)`。
    pub fn classify(
        &self,
        frame: &RgbaImage,
        cost_badge: &crate::hand::CostBadge,
        allowed: Option<&HashSet<u32>>,
    ) -> (Option<u32>, f32, Option<u32>) {
        if self.entries.is_empty() {
            return (None, 0.0, None);
        }

        let card_w = cost_badge.d * (OFFICIAL_WIDTH / COST_BADGE_D);
        let card_h = card_w * (OFFICIAL_HEIGHT / OFFICIAL_WIDTH);
        let card_x0 = cost_badge.cx - (COST_BADGE_CX / COST_BADGE_D) * cost_badge.d;
        let card_y0 = cost_badge.cy - (COST_BADGE_CY / COST_BADGE_D) * cost_badge.d;

        let art = Rect {
            x0: card_x0 + ART_X0 * card_w,
            y0: card_y0 + ART_Y0 * card_h,
            x1: card_x0 + ART_X1 * card_w,
            y1: card_y0 + ART_Y1 * card_h,
        };

        let q = extract_feature(frame, art, ART_THUMB_W, ART_THUMB_H);

        let mut dists = Vec::with_capacity(self.entries.len());
        let mut best_dist = f32::INFINITY;
        let mut best_id = None;

        for entry in &self.entries {
            if allowed.is_some_and(|a| !a.contains(&entry.card_id)) {
                dists.push(f32::INFINITY);
                continue;
            }
            let d = distance_sq(&q, &entry.feat);
            dists.push(d);
            if d < best_dist {
                best_dist = d;
                best_id = Some(entry.card_id);
            }
        }

        let Some(best_id_val) = best_id else {
            return (None, 0.0, None);
        };

        let mut second_dist = f32::INFINITY;
        for (entry, &d) in self.entries.iter().zip(&dists) {
            if entry.card_id == best_id_val {
                continue;
            }
            if d < second_dist {
                second_dist = d;
            }
        }

        let margin = if second_dist.is_finite() {
            second_dist - best_dist
        } else {
            999.0
        };

        let accepted_id = if margin >= ART_MIN_MARGIN {
            Some(best_id_val)
        } else {
            None
        };

        (accepted_id, margin, Some(best_id_val))
    }
}

/// 手札の絵の索引のうち読むファイルを選ぶ。`explicit` は明示された索引（example `eye` の `--index`）。
///
/// 明示された索引が無ければエラーにする（黙って索引なしにしない）。
/// 既定の索引は、無ければ索引なしで手札を読む。
pub fn choose_index(explicit: Option<&Path>, default: &Path) -> Result<Option<PathBuf>, String> {
    match explicit {
        Some(path) if !path.is_file() => Err(format!("art index '{}' not found", path.display())),
        Some(path) => Ok(Some(path.to_path_buf())),
        None if default.is_file() => Ok(Some(default.to_path_buf())),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// 画像を1枚だけ指す目録。
    fn catalog_with_one_image(image_hash: &str) -> CardCatalog {
        CardCatalog::from_import(cardsim_data::ImportedCatalog {
            fetched_at: None,
            cards: vec![cardsim_data::ImportedCard {
                id: 1001,
                base_card_id: 1001,
                image_hash: image_hash.to_string(),
                ..Default::default()
            }],
        })
        .expect("the test catalog is valid")
    }

    #[test]
    fn synthetic_feature_and_index_round_trip() {
        // 合成のグラデーション画像を作る
        let mut img = RgbaImage::new(100, 100);
        for y in 0..100 {
            for x in 0..100 {
                let r = (x * 255 / 100) as u8;
                let g = (y * 255 / 100) as u8;
                let b = ((x + y) * 255 / 200) as u8;
                img.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }

        let feat = extract_feature(
            &img,
            Rect {
                x0: 10.0,
                y0: 20.0,
                x1: 50.0,
                y1: 80.0,
            },
            ART_THUMB_W,
            ART_THUMB_H,
        );
        assert_eq!(feat.len(), ART_THUMB_W * ART_THUMB_H * 3);

        // チャンネルごとの正規化（平均 ~ 0、標準偏差 ~ 1）を確かめる
        let n = (ART_THUMB_W * ART_THUMB_H) as f32;
        for c in 0..3 {
            let mut sum = 0.0f32;
            let mut sum_sq = 0.0f32;
            for i in 0..(ART_THUMB_W * ART_THUMB_H) {
                let v = feat[i * 3 + c];
                sum += v;
                sum_sq += v * v;
            }
            let mean = sum / n;
            let var = sum_sq / n - mean * mean;
            assert!(mean.abs() < 1e-4, "mean={mean}");
            assert!((var - 1.0).abs() < 1e-3, "var={var}");
        }

        // ArtIndex の保存と読み込みの往復を確かめる
        let index = ArtIndex {
            fetched_at: "2026-10-18T00:00:00Z".to_string(),
            used: 2,
            missing: 1,
            entries: vec![
                ArtEntry {
                    card_id: 1001,
                    feat: feat.clone(),
                },
                ArtEntry {
                    card_id: 1002,
                    feat: vec![0.5; feat.len()],
                },
            ],
        };

        // 単体テストには `CARGO_TARGET_TMPDIR` が無い（結合テストだけに設定される）ので、ワークスペースの `target/tmp` を使い、無ければ作る。
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/tmp"));
        std::fs::create_dir_all(dir).expect("create target/tmp");
        let path = dir.join(format!("test_art_index_{}.bin", std::process::id()));
        index.save(&path).expect("save should succeed");
        let loaded = ArtIndex::load(&path).expect("load should succeed");
        let _ = std::fs::remove_file(&path);

        assert_eq!(index, loaded);

        // 合成のコストバッジで classify を確かめる
        let cost_badge = crate::hand::CostBadge {
            cx: 50.0,
            cy: 50.0,
            d: 30.0,
        };
        let (accepted, margin, best_id) = index.classify(&img, &cost_badge, None);
        assert!(best_id.is_some());
        assert!(margin.is_finite());
        let _ = accepted;
    }

    /// 絵が1枚も無い目録からは、絵の索引を作らずに理由を返す。
    #[test]
    fn a_catalog_without_images_has_no_art_index() {
        let catalog = catalog_with_one_image("missing-image");
        let error = ArtIndex::build(
            &catalog,
            &CardIdTable::default(),
            std::path::Path::new("missing-images"),
        )
        .expect_err("an index without art is an error");
        assert!(error.contains("no card images"), "{error}");
    }

    /// 絵はあるが読めない目録からも、絵の索引を作らずに理由を返す。
    #[test]
    fn a_catalog_with_only_unreadable_images_has_no_art_index() {
        let dir = std::env::temp_dir().join(format!(
            "cardsim-vision-unreadable-images-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the temporary directory");
        std::fs::write(dir.join("broken-image.png"), b"not a PNG").expect("the broken image");
        let catalog = catalog_with_one_image("broken-image");
        let error = ArtIndex::build(&catalog, &CardIdTable::default(), &dir)
            .expect_err("an unreadable image is an error");
        assert!(error.contains("no card images could be read"), "{error}");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// 明示された索引のファイルが無ければエラーにし、既定の索引だけを「無ければ索引なし」にする。
    #[test]
    fn an_explicit_missing_index_is_an_error() {
        let dir = std::env::temp_dir().join(format!("cardsim-vision-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        let default = dir.join("default.bin");
        let missing = dir.join("missing.bin");
        let error =
            choose_index(Some(&missing), &default).expect_err("the explicit index is missing");
        assert!(error.contains(&missing.display().to_string()), "{error}");
        // 既定の索引が無ければ、索引なしで読む。
        assert_eq!(choose_index(None, &default).expect("no index"), None);
        std::fs::write(&default, b"x").expect("write the default index");
        assert_eq!(
            choose_index(None, &default).expect("the default index"),
            Some(default.clone())
        );
        // 明示のファイルは既定より優先する。
        let explicit = dir.join("explicit.bin");
        std::fs::write(&explicit, b"x").expect("write the explicit index");
        assert_eq!(
            choose_index(Some(&explicit), &default).expect("the explicit index"),
            Some(explicit.clone())
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
