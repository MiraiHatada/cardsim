//! グリフの分割と数字の分類。
//!
//! 領域の切り出しを [`Ink`] の規則で二値化し、8連結の成分に分け、妥当な大きさの成分を固定長の形状特徴を持つ [`Glyph`] にする。
//! グリフは [`Digits`] への最近傍で分類する。
//! `Digits` は撮影から学んだ正解付き見本の集合。
//! 数字0〜9のほかに [`JUNK`] のクラス（アイコン、"／"、"×"、…）を持ち、数字でない形を形状だけで拒否できる。

use image::RgbaImage;
use std::path::Path;

/// 特徴グリッドの高さ。
pub const FEAT_H: usize = 20;
/// 特徴グリッドの幅。
pub const FEAT_W: usize = 16;
/// グリフの特徴ベクトルの長さ。
pub const FEAT_LEN: usize = FEAT_H * FEAT_W;
/// 数字でない形のクラスID。
pub const JUNK: u8 = 10;

/// 領域でどの画素をインク（グリフの前景）とみなすか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// HUDの帯。暗い帯の上の白・黄・赤の数字とクリーム色のアイコン。
    Hud,
    /// 「PP a /b」：白い数字。緑の「PP」の文字は除く。
    Pp,
    /// 進化のバッジ。灰色のバッジの上の白い数字（金／紫の光は除く）。
    EvolveBadge,
    /// ライフの盾。暗い赤の盾の上のクリーム色の数字、または薄い赤の輪郭の赤い数字。
    Life,
    /// 追加PPボタンの小さな薄い灰色の文字。
    Small,
}

impl Ink {
    #[inline]
    pub fn is_ink(self, r: u8, g: u8, b: u8) -> bool {
        let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        match self {
            Ink::Hud => r >= 160,
            Ink::Pp => r >= 140,
            Ink::EvolveBadge => mn >= 180 && mx - mn <= 60,
            Ink::Life => {
                let is_shield = (120..=195).contains(&r) && g <= 92 && b <= 88 && (r - g >= 65);
                !is_shield
                    && ((g >= 96 && b >= 88)
                        || (r >= 190 && g >= 130)
                        || (r >= 170 && g >= 95 && b >= 95))
            }
            Ink::Small => mn >= 80 && mx - mn <= 40,
        }
    }
}

/// 二値画像。
#[derive(Clone, Debug)]
pub struct Mask {
    pub w: u32,
    pub h: u32,
    pub data: Vec<bool>,
}

impl Mask {
    #[inline]
    pub fn get(&self, x: u32, y: u32) -> bool {
        self.data[(y * self.w + x) as usize]
    }
}

/// `img` を `ink` で二値化する。
pub fn binarize(img: &RgbaImage, ink: Ink) -> Mask {
    let data = img.pixels().map(|p| ink.is_ink(p[0], p[1], p[2])).collect();
    Mask {
        w: img.width(),
        h: img.height(),
        data,
    }
}

/// 二値画像 [`Mask`] の連結成分。外接矩形は `x0..x1`、`y0..y1`。
#[derive(Clone, Debug)]
pub struct Component {
    pub label: u32,
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
    pub area: u32,
    /// 成分の画素の平均の色。
    pub mean_rgb: [f32; 3],
}

impl Component {
    pub fn width(&self) -> u32 {
        self.x1 - self.x0
    }
    pub fn height(&self) -> u32 {
        self.y1 - self.y0
    }
}

/// 8連結の成分。ラベルの画像を返す（0 = 背景、`i + 1` = `comps[i]`）。
pub fn components(mask: &Mask, img: &RgbaImage) -> (Vec<u32>, Vec<Component>) {
    let (w, h) = (mask.w as i32, mask.h as i32);
    let mut labels = vec![0u32; mask.data.len()];
    let mut comps = Vec::new();
    let mut stack: Vec<(i32, i32)> = Vec::new();
    for sy in 0..h {
        for sx in 0..w {
            let si = (sy * w + sx) as usize;
            if !mask.data[si] || labels[si] != 0 {
                continue;
            }
            let label = comps.len() as u32 + 1;
            let mut c = Component {
                label,
                x0: sx as u32,
                y0: sy as u32,
                x1: sx as u32 + 1,
                y1: sy as u32 + 1,
                area: 0,
                mean_rgb: [0.0; 3],
            };
            let mut sum = [0u64; 3];
            labels[si] = label;
            stack.push((sx, sy));
            while let Some((x, y)) = stack.pop() {
                c.area += 1;
                c.x0 = c.x0.min(x as u32);
                c.y0 = c.y0.min(y as u32);
                c.x1 = c.x1.max(x as u32 + 1);
                c.y1 = c.y1.max(y as u32 + 1);
                let p = img.get_pixel(x as u32, y as u32);
                for k in 0..3 {
                    sum[k] += u64::from(p[k]);
                }
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx < 0 || ny < 0 || nx >= w || ny >= h {
                            continue;
                        }
                        let ni = (ny * w + nx) as usize;
                        if mask.data[ni] && labels[ni] == 0 {
                            labels[ni] = label;
                            stack.push((nx, ny));
                        }
                    }
                }
            }
            for (k, s) in sum.iter().enumerate() {
                c.mean_rgb[k] = *s as f32 / c.area as f32;
            }
            comps.push(c);
        }
    }
    (labels, comps)
}

/// 分割したグリフの候補（座標は切り出しの画素）。
#[derive(Clone, Debug)]
pub struct Glyph {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
    pub area: u32,
    pub mean_rgb: [f32; 3],
    pub feat: Vec<f32>,
}

impl Glyph {
    pub fn width(&self) -> u32 {
        self.x1 - self.x0
    }
    pub fn height(&self) -> u32 {
        self.y1 - self.y0
    }
}

/// 連結成分 `comp` を固定サイズの形状特徴に変換する。
/// 高さを `FEAT_H` に合わせ、幅が `FEAT_W` に収まる場合は縦横比を保って中央へ配置する。
/// 幅が超える場合は縮め、セルごとに4×4点をサンプリングする。
pub fn shape_feature(labels: &[u32], stride: u32, comp: &Component) -> Vec<f32> {
    let (cw, ch) = (comp.width() as f32, comp.height() as f32);
    let mut scale = FEAT_H as f32 / ch;
    if cw * scale > FEAT_W as f32 {
        scale = FEAT_W as f32 / cw;
    }
    let out_w = cw * scale;
    let out_h = ch * scale;
    let off_x = (FEAT_W as f32 - out_w) / 2.0;
    let off_y = (FEAT_H as f32 - out_h) / 2.0;
    const SUB: usize = 4;
    let mut feat = vec![0.0f32; FEAT_LEN];
    for oy in 0..FEAT_H {
        for ox in 0..FEAT_W {
            let mut hits = 0u32;
            for sy in 0..SUB {
                let fy = oy as f32 + (sy as f32 + 0.5) / SUB as f32;
                let py = (fy - off_y) / scale;
                if py < 0.0 || py >= ch {
                    continue;
                }
                let y = comp.y0 + py as u32;
                for sx in 0..SUB {
                    let fx = ox as f32 + (sx as f32 + 0.5) / SUB as f32;
                    let px = (fx - off_x) / scale;
                    if px < 0.0 || px >= cw {
                        continue;
                    }
                    let x = comp.x0 + px as u32;
                    if labels[(y * stride + x) as usize] == comp.label {
                        hits += 1;
                    }
                }
            }
            feat[oy * FEAT_W + ox] = hits as f32 / (SUB * SUB) as f32;
        }
    }
    feat
}

/// グリフの候補の大きさの限界。フレームの高さに対する割合。
#[derive(Clone, Copy, Debug)]
pub struct SizeRule {
    pub h_min: f32,
    pub h_max: f32,
    /// 幅／高さの比の上限。
    pub max_aspect: f32,
}

/// `crop`（高さ `frame_h` 画素のフレームの領域）をグリフの候補に分ける。左から右へ。
pub fn segment(crop: &RgbaImage, frame_h: u32, ink: Ink, size: SizeRule) -> Vec<Glyph> {
    segment_counting(crop, frame_h, ink, size).0
}

/// [`segment`] と同じだが、大きさの規則が落とした成分の数も返す。
/// グリフは [`segment`] と同一。
pub fn segment_counting(
    crop: &RgbaImage,
    frame_h: u32,
    ink: Ink,
    size: SizeRule,
) -> (Vec<Glyph>, usize) {
    let mask = binarize(crop, ink);
    let (labels, comps) = components(&mask, crop);
    let h_min = size.h_min * frame_h as f32;
    let h_max = size.h_max * frame_h as f32;
    let mut dropped = 0usize;
    let mut glyphs: Vec<Glyph> = Vec::new();
    for c in &comps {
        let h = c.height() as f32;
        if h < h_min || h > h_max || c.width() as f32 > size.max_aspect * h {
            dropped += 1;
            continue;
        }
        glyphs.push(Glyph {
            x0: c.x0,
            y0: c.y0,
            x1: c.x1,
            y1: c.y1,
            area: c.area,
            mean_rgb: c.mean_rgb,
            feat: shape_feature(&labels, mask.w, c),
        });
    }
    glyphs.sort_by_key(|g| g.x0);
    (glyphs, dropped)
}

/// テンプレートのフォントの族。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Font {
    /// セリフのHUDのフォント：カウンタ、PP、コンボ、墓場、進化のバッジ。
    Serif = 0,
    /// ライフの盾の装飾のフォント。
    Life = 1,
    /// 追加PPのボタンの小さなゴシックの文字。
    Small = 2,
}

impl Font {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Font::Serif),
            1 => Some(Font::Life),
            2 => Some(Font::Small),
            _ => None,
        }
    }
}

/// 正解付きのグリフ。
#[derive(Clone, Debug)]
pub struct Sample {
    pub font: Font,
    /// 0〜9か [`JUNK`]。
    pub class: u8,
    pub feat: Vec<f32>,
}

/// グリフの分類結果。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Match {
    pub class: u8,
    /// 最も近い見本への重みつき二乗距離。
    pub dist: f32,
}

/// 拒否の判定をしないグリフ1つのスコア（較正だけ）。
/// 最も近い見本と、別のクラスの最も近い見本。
/// 受け入れの規則は変えない。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Explanation {
    pub class: u8,
    /// 最も近い見本への重みつき二乗距離。
    pub dist: f32,
    /// 別のクラスの最も近い見本への重みつき二乗距離（テンプレートの集合に別のクラスの見本が無ければ `f32::INFINITY`）。
    pub other_dist: f32,
}

/// 正解付きのグリフの見本（最近傍のテンプレート）。
#[derive(Clone, Debug, Default)]
pub struct Digits {
    pub samples: Vec<Sample>,
}

const MAGIC: &[u8; 8] = b"CSEYDG01";

impl Digits {
    /// 指定したフォントのテンプレートから最近傍を求める。
    /// フォントごとの重みを距離へ掛け、代替フォントの候補にペナルティを与える。
    pub fn classify(&self, feat: &[f32], fonts: &[(Font, f32)]) -> Option<Match> {
        self.classify_with_rejection(feat, fonts, f32::MAX, 0.0, 1.0)
    }

    /// 拒否の規則つきの最近傍の分類：
    /// - `max_dist`：最良の距離が `max_dist` 以下。
    /// - `min_margin`：他のクラスの最も近い見本への距離が `best.dist + min_margin` 以上。
    /// - `min_ratio`：他のクラスの最も近い見本への距離が `best.dist * min_ratio` 以上。
    pub fn classify_with_rejection(
        &self,
        feat: &[f32],
        fonts: &[(Font, f32)],
        max_dist: f32,
        min_margin: f32,
        min_ratio: f32,
    ) -> Option<Match> {
        let mut best: Option<(u8, f32)> = None;
        let mut second_best_other_class: Option<f32> = None;

        for s in &self.samples {
            let Some(&(_, weight)) = fonts.iter().find(|(f, _)| *f == s.font) else {
                continue;
            };
            let d: f32 = s
                .feat
                .iter()
                .zip(feat)
                .map(|(a, b)| (a - b) * (a - b))
                .sum::<f32>()
                * weight;

            match best {
                None => {
                    best = Some((s.class, d));
                }
                Some((bc, bd)) if s.class == bc => {
                    if d < bd {
                        best = Some((bc, d));
                    }
                }
                Some((_bc, bd)) => {
                    if d < bd {
                        second_best_other_class = Some(match second_best_other_class {
                            Some(prev) => prev.min(bd),
                            None => bd,
                        });
                        best = Some((s.class, d));
                    } else {
                        second_best_other_class = Some(match second_best_other_class {
                            Some(prev) => prev.min(d),
                            None => d,
                        });
                    }
                }
            }
        }

        let (best_class, best_dist) = best?;
        if best_dist > max_dist {
            return None;
        }

        if let Some(other_d) = second_best_other_class
            && (other_d - best_dist < min_margin || other_d < best_dist * min_ratio)
        {
            return None;
        }

        Some(Match {
            class: best_class,
            dist: best_dist,
        })
    }

    /// 判定をしない `feat` のスコア：最も近いクラスと、別のクラスの最も近い見本。
    /// 同点なら最初の見本のクラス。
    /// [`Self::classify_with_rejection`] と同じ。
    /// 較正だけ。
    /// 受け入れの規則は `classify_with_rejection` に残す。
    pub fn explain(&self, feat: &[f32], fonts: &[(Font, f32)]) -> Option<Explanation> {
        let mut per_class = [f32::INFINITY; 11];
        let mut best: Option<(u8, f32)> = None;
        for s in &self.samples {
            let Some(&(_, weight)) = fonts.iter().find(|(f, _)| *f == s.font) else {
                continue;
            };
            let d: f32 = s
                .feat
                .iter()
                .zip(feat)
                .map(|(a, b)| (a - b) * (a - b))
                .sum::<f32>()
                * weight;
            if d < per_class[s.class as usize] {
                per_class[s.class as usize] = d;
            }
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((s.class, d));
            }
        }
        let (class, dist) = best?;
        let other_dist = per_class
            .iter()
            .enumerate()
            .filter(|(c, _)| *c != class as usize)
            .map(|(_, d)| *d)
            .fold(f32::INFINITY, f32::min);
        Some(Explanation {
            class,
            dist,
            other_dist,
        })
    }

    /// フォントとクラスごとの見本の数（`[font][class]`）。
    pub fn counts(&self) -> [[usize; 11]; 3] {
        let mut out = [[0usize; 11]; 3];
        for s in &self.samples {
            out[s.font as usize][s.class as usize] += 1;
        }
        out
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(16 + self.samples.len() * (2 + FEAT_LEN));
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(FEAT_W as u16).to_le_bytes());
        out.extend_from_slice(&(FEAT_H as u16).to_le_bytes());
        out.extend_from_slice(&(self.samples.len() as u32).to_le_bytes());
        for s in &self.samples {
            out.push(s.font as u8);
            out.push(s.class);
            // 特徴は1/16刻みの被覆の割合。バイトとして保存する。
            out.extend(
                s.feat
                    .iter()
                    .map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8),
            );
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let header = 8 + 2 + 2 + 4;
        if bytes.len() < header || &bytes[..8] != MAGIC {
            return Err("not a digits file (bad magic)".to_string());
        }
        let fw = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
        let fh = u16::from_le_bytes([bytes[10], bytes[11]]) as usize;
        if fw != FEAT_W || fh != FEAT_H {
            return Err(format!(
                "digits file has {fw}x{fh} features, expected {FEAT_W}x{FEAT_H}"
            ));
        }
        let n = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
        let rec = 2 + FEAT_LEN;
        if bytes.len() != header + n * rec {
            return Err("digits file is truncated or has trailing data".to_string());
        }
        let mut samples = Vec::with_capacity(n);
        for i in 0..n {
            let r = &bytes[header + i * rec..header + (i + 1) * rec];
            let font = Font::from_u8(r[0]).ok_or_else(|| format!("bad font id {}", r[0]))?;
            if r[1] > JUNK {
                return Err(format!("bad class id {}", r[1]));
            }
            samples.push(Sample {
                font,
                class: r[1],
                feat: r[2..].iter().map(|&v| f32::from(v) / 255.0).collect(),
            });
        }
        Ok(Self { samples })
    }
}

/// 配る数字の見本のファイル（`assets/recognition/digits.bin`）。
/// lib のテストはこれを実行時に読み、テストのバイナリに埋め込まない。
#[cfg(test)]
const DIGITS_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/recognition/digits.bin"
);

/// 配る数字の見本。lib を使う実行ファイルに埋め込む（lib のテストのバイナリには入れない）。
#[cfg(not(test))]
const DIGITS: &[u8] = include_bytes!("../../../assets/recognition/digits.bin");

/// 埋め込んだ数字の見本。`load_digits` の既定。
#[cfg(not(test))]
fn embedded_digits() -> Result<Vec<u8>, String> {
    Ok(DIGITS.to_vec())
}

/// lib のテストは追跡するファイルを実行時に読む。
#[cfg(test)]
fn embedded_digits() -> Result<Vec<u8>, String> {
    std::fs::read(DIGITS_PATH)
        .map_err(|e| format!("failed to read digits file '{DIGITS_PATH}': {e}"))
}

/// 数字の見本を読む。`explicit` があればそのファイル、無ければ埋め込んだ見本を使う。
pub fn load_digits(explicit: Option<&Path>) -> Result<Digits, String> {
    let bytes = match explicit {
        Some(path) => std::fs::read(path)
            .map_err(|e| format!("failed to read digits file '{}': {e}", path.display()))?,
        None => embedded_digits()?,
    };
    Digits::from_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(font: Font, class: u8, v: f32) -> Sample {
        Sample {
            font,
            class,
            feat: vec![v; FEAT_LEN],
        }
    }

    #[test]
    fn explain_returns_the_nearest_and_its_runner_up() {
        let digits = Digits {
            samples: vec![
                sample(Font::Serif, 3, 0.0),
                sample(Font::Serif, 8, 1.0),
                // 3つ目のクラスのライフの見本は数えない。フォントはセリフだけを求める。
                sample(Font::Life, 5, 0.0),
            ],
        };
        let e = digits
            .explain(&[0.0; FEAT_LEN], &[(Font::Serif, 1.0)])
            .unwrap();
        assert_eq!(e.class, 3);
        assert_eq!(e.dist, 0.0);
        assert!((e.other_dist - FEAT_LEN as f32).abs() < 1e-3, "{e:?}");

        // 勝ったクラスは classify_with_rejection と同じで、判定も一致する。
        let m = digits
            .classify_with_rejection(&[0.0; FEAT_LEN], &[(Font::Serif, 1.0)], 25.0, 6.0, 1.15)
            .unwrap();
        assert_eq!(m.class, e.class);
        assert_eq!(m.dist, e.dist);

        // 空のテンプレートの集合は何も説明しない。
        assert!(
            Digits::default()
                .explain(&[0.0; FEAT_LEN], &[(Font::Serif, 1.0)])
                .is_none()
        );
    }

    #[test]
    fn segment_counting_keeps_the_same_glyphs_as_segment() {
        let mut img = RgbaImage::new(60, 60);
        for (x, y) in [(10u32, 10u32), (11, 10), (10, 11), (30, 30)] {
            img.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
        }
        let size = SizeRule {
            h_min: 0.0,
            h_max: 1.0,
            max_aspect: 10.0,
        };
        let glyphs = segment(&img, 100, Ink::Hud, size);
        let (counted, dropped) = segment_counting(&img, 100, Ink::Hud, size);
        assert_eq!(glyphs.len(), 2);
        assert_eq!(glyphs.len(), counted.len());
        assert_eq!(dropped, 0);
        for (a, b) in glyphs.iter().zip(&counted) {
            assert_eq!((a.x0, a.y0, a.x1, a.y1), (b.x0, b.y0, b.x1, b.y1));
        }

        // 何も残さない大きさの規則は、落とした成分を報告する。
        let tall = SizeRule {
            h_min: 0.5,
            h_max: 1.0,
            max_aspect: 10.0,
        };
        let (counted, dropped) = segment_counting(&img, 100, Ink::Hud, tall);
        assert!(counted.is_empty());
        assert_eq!(dropped, 2);
    }

    /// テストでは追跡する `assets/recognition/digits.bin` を実行時に読む。
    #[test]
    fn the_tracked_digits_are_read() {
        let digits = load_digits(None).expect("the tracked digits");
        assert!(!digits.samples.is_empty());
    }

    /// lib のテストのバイナリに `digits.bin` の中身が入っていない（埋め込むのは実行ファイルだけ）。
    #[test]
    fn the_test_binary_does_not_carry_the_tracked_digits() {
        let bytes = std::fs::read(DIGITS_PATH).expect("the tracked digits");
        let prefix = &bytes[..32];
        let executable = std::fs::read(std::env::current_exe().expect("the test binary"))
            .expect("the test binary");
        assert!(
            !executable
                .windows(prefix.len())
                .any(|window| window == prefix),
            "the test binary carries the first {} bytes of {DIGITS_PATH}",
            prefix.len()
        );
    }

    /// `explicit` のファイルがあれば、埋め込んだ見本ではなくそれを読む。
    #[test]
    fn an_explicit_digits_file_is_read_instead() {
        let dir =
            std::env::temp_dir().join(format!("cardsim-vision-digits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        let path = dir.join("digits.bin");
        let written = Digits {
            samples: vec![Sample {
                font: Font::Serif,
                class: 4,
                feat: vec![0.0; FEAT_LEN],
            }],
        };
        std::fs::write(&path, written.to_bytes()).expect("write the digits");
        let loaded = load_digits(Some(&path)).expect("the explicit digits");
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(loaded.samples.len(), 1);
        assert_eq!(loaded.samples[0].class, 4);
    }

    /// 壊れた数字の見本はエラーになる。
    #[test]
    fn a_broken_digits_file_is_an_error() {
        let dir =
            std::env::temp_dir().join(format!("cardsim-vision-broken-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        let path = dir.join("digits.bin");
        std::fs::write(&path, b"not a digits file").expect("write");
        let error = load_digits(Some(&path)).expect_err("a broken file");
        std::fs::remove_dir_all(&dir).ok();
        assert!(error.contains("bad magic"), "{error}");
    }

    /// `explicit` のファイルが無ければ、そのパスを示すエラーになる。
    #[test]
    fn an_explicit_digits_file_that_is_missing_is_an_error() {
        let dir =
            std::env::temp_dir().join(format!("cardsim-vision-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        let path = dir.join("missing.bin");
        let error = load_digits(Some(&path)).expect_err("the file is missing");
        std::fs::remove_dir_all(&dir).ok();
        assert!(error.contains(&path.display().to_string()), "{error}");
    }
}
