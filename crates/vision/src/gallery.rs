//! 公式の絵から作るSIFT特徴の見本。
//!
//! 利用者の手元で公式画像から生成し、ファイルに保存する。照合時には元の画像を読まない。
//! 記述子の各成分は0〜255の整数なので1バイトで保存する。
//! 投票用の索引には特徴を絞って登録し、得票上位の見本だけをより多くの特徴で照合する。

use std::io::Read as _;
use std::path::Path;

use cardsim_cards::{CardIdTable, CrestIdTable};
use cardsim_core::CardId;
use cardsim_cv::features::DESCRIPTOR_DIM;
use cardsim_cv::flann::{DescriptorIndex, IndexConfig};
use image::{RgbImage, RgbaImage};

use crate::board::crystal_forms;
use crate::crests::{CREST_TILE, CREST_TILE_STEP, CrestSample};

/// 公式カード画像内の絵の領域（画像全体に対する相対座標）。名前やコストの帯を除く。
const OFFICIAL_ART: [f32; 4] = [0.07, 0.18, 0.93, 0.81];
/// 相似変換で画面上の位置を求めるための絵の中心。
pub(crate) const ART_CENTER: [f32; 2] = [0.5, 0.495];
/// 投票用の索引に入れる特徴数の上限。見本ごとに応答の強い順に選ぶ。
/// 大きさが [`VOTE_MIN_SIZE`] 以上の特徴が上限に満たなくても、細かい特徴で補わない。
const VOTE_FEATURES: usize = 300;
/// 投票用の特徴の大きさの下限（公式画像の画素数）。
/// 手札の絵は公式の絵の3分の1ほどに縮んで写るので、細かい特徴は画面に残らない。
/// 応答の強さだけで選ぶと細かい特徴に偏り、一部しか見えない絵に票が入らなくなる。
const VOTE_MIN_SIZE: f32 = 4.0;
/// 置き方を確かめるために見本と切り出しのそれぞれから抽出する特徴数の目安。
/// SIFTは境目と同じ応答の特徴をすべて残すので、実際の数は設定値を超えることがある。
pub(crate) const MATCH_FEATURES: usize = 1200;
const OCTAVE_LAYERS: usize = 3;
const CONTRAST_THRESHOLD: f32 = 0.01;
const EDGE_THRESHOLD: f32 = 12.0;
const SIGMA: f32 = 1.6;
const INDEX_SEED: u64 = 0x5eed_5eed_5eed_5eed;

/// 絵の比較範囲（画像全体に対する相対座標）。枠・名前・数値の欄を避ける。
const SAME_ART_AREA: [f32; 4] = [0.15, 0.22, 0.85, 0.75];
/// 比べる前に縮める一辺の画素数。縦横比は保たず、正方形にする。
const SAME_ART_SIDE: u32 = 32;
/// 縮小した絵の相関がこの値以上なら同じ絵とみなす。
/// 枠だけが違う絵の相関は0.999を超え、異なる絵では0.8未満だったため、間の値を使う。
const SAME_ART_CORRELATION: f32 = 0.9;

const MAGIC: &[u8; 8] = b"SVGALLRY";
const VERSION: u32 = 3;
/// 見本を作り直すコマンド。読めない見本のエラーに添える。
pub const REBUILD_COMMAND: &str = "cargo run -p cardsim-vision --release --example eye -- gallery";

/// カード画像が通常版か進化後か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Normal,
    Evolved,
}

impl Look {
    pub fn name(self) -> &'static str {
        match self {
            Look::Normal => "normal",
            Look::Evolved => "evolved",
        }
    }

    fn code(self) -> u8 {
        match self {
            Look::Normal => 0,
            Look::Evolved => 1,
        }
    }

    fn from_code(code: u8) -> Option<Look> {
        match code {
            0 => Some(Look::Normal),
            1 => Some(Look::Evolved),
            _ => None,
        }
    }
}

/// 通常・進化後・スタイル・再録の公式画像をハッシュで列挙する。
///
/// 同じカード定義でも画像のハッシュが異なれば別の見本にする。
pub fn card_looks(
    catalog: &cardsim_data::CardCatalog,
    meta: &cardsim_data::CardMeta,
) -> Vec<(Look, String)> {
    let mut looks: Vec<(Look, String)> = Vec::new();
    let mut push = |look, hash: &str| {
        if !hash.is_empty() && !looks.iter().any(|(_, known)| known == hash) {
            looks.push((look, hash.to_string()));
        }
    };
    push(Look::Normal, &meta.image_hash);
    push(Look::Evolved, meta.evo_image_hash.as_deref().unwrap_or(""));
    for style in &meta.styles {
        push(Look::Normal, &style.image_hash);
        push(Look::Evolved, style.evo_image_hash.as_deref().unwrap_or(""));
    }
    // 再録の絵も原書のカードIDに紐づく。
    for &print in catalog.printings_of(meta.def.id) {
        let Some(printing) = catalog.printing(print) else {
            continue;
        };
        push(Look::Normal, &printing.image_hash);
        push(
            Look::Evolved,
            printing.evo_image_hash.as_deref().unwrap_or(""),
        );
    }
    looks
}

/// 見本にする1枚の画像。
pub struct Source {
    pub card: CardId,
    pub look: Look,
    pub image: RgbImage,
}

/// 見本1枚の特徴。
pub(crate) struct Entry {
    pub(crate) card: CardId,
    pub(crate) look: Look,
    /// 絵の中心を公式画像の画素座標で求めるための画像サイズ。
    pub(crate) size: [u16; 2],
    /// 置き方を確かめる特徴の位置（公式画像の座標）と記述子。
    pub(crate) points: Vec<[f32; 2]>,
    pub(crate) descriptors: Vec<u8>,
}

/// 公式の絵の見本と、票を集める索引。
pub struct Gallery {
    pub(crate) entries: Vec<Entry>,
    /// `index` の行の区切り。見本 `i` の票を集める特徴は `offsets[i]..offsets[i + 1]`。
    pub(crate) offsets: Vec<usize>,
    /// 票を集める索引。特徴は索引だけが持つ。
    pub(crate) index: Option<DescriptorIndex>,
    /// クレストと信仰の丸の見本。
    crests: Vec<CrestSample>,
}

/// [`Gallery::build`] の結果。
pub struct Built {
    pub gallery: Gallery,
    /// 元の画像が無く、見本を作れなかった件数。
    pub missing: usize,
    /// 同じカード・同じ進化段階の絵がすでにあり、見本から除いた画像の数。
    pub same_art: usize,
    /// 元の画像が無く、丸の見本を作れなかった表の行の数。
    pub crests_missing: usize,
}

/// 絵の特徴を取る。`features` は残す数で、境目と応答が同じ特徴は全部残る。
pub(crate) fn features_of(
    gray: cardsim_cv::Image8<'_>,
    features: usize,
) -> Option<cardsim_cv::features::Features> {
    cardsim_cv::features::extract(
        gray,
        cardsim_cv::features::Config {
            features,
            octave_layers: OCTAVE_LAYERS,
            contrast_threshold: CONTRAST_THRESHOLD,
            edge_threshold: EDGE_THRESHOLD,
            sigma: SIGMA,
        },
    )
}

/// 特徴の値は0〜255の整数。
fn quantized(descriptors: &[f32]) -> Vec<u8> {
    descriptors.iter().map(|&value| value as u8).collect()
}

/// 相対座標で指定した領域を切り出し、左上の画素座標とともに返す。
fn crop(image: &RgbImage, [x0, y0, x1, y1]: [f32; 4]) -> ([u32; 2], RgbImage) {
    let (width, height) = image.dimensions();
    let x = (x0 * width as f32).round() as u32;
    let y = (y0 * height as f32).round() as u32;
    let right = ((x1 * width as f32).round() as u32).min(width);
    let bottom = ((y1 * height as f32).round() as u32).min(height);
    let part = image::imageops::crop_imm(
        image,
        x,
        y,
        right.saturating_sub(x),
        bottom.saturating_sub(y),
    )
    .to_image();
    ([x, y], part)
}

/// 絵の内側を縮小し、色成分ごとに平均を引いて正規化する。得られたベクトル同士の内積が相関になる。
fn art_signature(image: &RgbImage) -> Vec<f32> {
    let (_, art) = crop(image, SAME_ART_AREA);
    let small = image::imageops::thumbnail(&art, SAME_ART_SIDE, SAME_ART_SIDE);
    let mut values: Vec<f32> = small.as_raw().iter().map(|&v| f32::from(v)).collect();
    for channel in 0..3 {
        let of_channel = || values.iter().skip(channel).step_by(3);
        let mean = of_channel().sum::<f32>() / of_channel().count() as f32;
        values
            .iter_mut()
            .skip(channel)
            .step_by(3)
            .for_each(|v| *v -= mean);
    }
    let length = values.iter().map(|v| v * v).sum::<f32>().sqrt();
    if length > 0.0 {
        for v in &mut values {
            *v /= length;
        }
    }
    values
}

/// [`art_signature`] どうしを比べる。
fn same_art(a: &[f32], b: &[f32]) -> bool {
    a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>() >= SAME_ART_CORRELATION
}

/// 投票用の索引に入れる記述子。`found` の特徴は応答の強い順に並んでいる。
fn vote_descriptors(found: &cardsim_cv::features::Features) -> Vec<u8> {
    found
        .keypoints
        .iter()
        .zip(found.descriptors.as_chunks::<DESCRIPTOR_DIM>().0)
        .filter(|(key, _)| key.size >= VOTE_MIN_SIZE)
        .take(VOTE_FEATURES)
        .flat_map(|(_, descriptor)| quantized(descriptor))
        .collect()
}

/// 見本1枚の特徴と、票を集める索引の特徴。
fn entry(source: &Source) -> (Entry, Vec<u8>) {
    let (width, height) = source.image.dimensions();
    let ([x, y], art) = crop(&source.image, OFFICIAL_ART);
    let gray = cardsim_cv::Image8::rgb(art.as_raw(), art.width() as usize, art.height() as usize)
        .and_then(cardsim_cv::imgproc::rgb_to_gray);
    let extract = |features| {
        gray.as_ref()
            .and_then(|gray| features_of(gray.view(), features))
    };
    // 大きさで絞る前に候補を落とさないよう、特徴数に上限を設けない（0）。
    let votes = extract(0)
        .map(|found| vote_descriptors(&found))
        .unwrap_or_default();
    let (points, descriptors) = extract(MATCH_FEATURES)
        .map(|found| {
            let points = found
                .points()
                .iter()
                .map(|p| [p[0] + x as f32, p[1] + y as f32])
                .collect();
            (points, quantized(&found.descriptors))
        })
        .unwrap_or_default();
    let entry = Entry {
        card: source.card,
        look: source.look,
        size: [
            u16::try_from(width).unwrap_or(u16::MAX),
            u16::try_from(height).unwrap_or(u16::MAX),
        ],
        points,
        descriptors,
    };
    (entry, votes)
}

impl Gallery {
    /// 渡された順に画像から見本を作る。
    pub fn from_sources(sources: &[Source]) -> Gallery {
        Self::from_entries(sources.iter().map(entry).collect())
    }

    fn from_entries(made: Vec<(Entry, Vec<u8>)>) -> Gallery {
        let mut offsets = vec![0];
        let mut votes: Vec<f32> =
            Vec::with_capacity(made.iter().map(|(_, votes)| votes.len()).sum());
        let mut entries = Vec::with_capacity(made.len());
        for (entry, found) in made {
            votes.extend(found.iter().map(|&v| f32::from(v)));
            offsets.push(votes.len() / DESCRIPTOR_DIM);
            entries.push(entry);
        }
        Self::with_index(entries, offsets, votes)
    }

    /// 目録の画像から見本を作る。`listed` が偽のカードと、`cards` で【結晶】の形と判定したカードは除く。
    /// 同じカード・同じ進化段階で絵が同じなら、並びの先頭だけを残す。
    /// ハッシュでなく絵の内側を比べるため、枠だけが違う画像もまとめる。
    /// 同じ絵を重ねて入れると近い特徴が1位と2位に並び、比の検定で票が落ちる。
    /// 別のカードの絵は、どちらのカードかを決め打ちしないよう、同じ絵でも両方残す。
    /// 画像は `images_dir` の `<ハッシュ>.png`。無い画像は数えて飛ばし、壊れた画像はエラーにする。
    /// 見本は目録順に並べる。スレッド数にはよらない。
    pub fn build(
        catalog: &cardsim_data::CardCatalog,
        cards: &CardIdTable,
        listed: impl Fn(CardId) -> bool,
        images_dir: &Path,
    ) -> Result<Built, String> {
        let forms = crystal_forms(cards);
        let looks: Vec<(CardId, Look, String)> = catalog
            .iter()
            .filter(|meta| listed(meta.def.id) && !forms.contains(&meta.def.id))
            .flat_map(|meta| {
                card_looks(catalog, meta)
                    .into_iter()
                    .map(|(look, hash)| (meta.def.id, look, hash))
            })
            .collect();
        let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let chunk = looks.len().div_ceil(threads).max(1);
        type Made = Result<Option<(Entry, Vec<u8>, Vec<f32>)>, String>;
        let one = |(card, look, hash): &(CardId, Look, String)| -> Made {
            let path = images_dir.join(format!("{hash}.png"));
            if !path.exists() {
                return Ok(None);
            }
            let image = image::open(&path)
                .map_err(|e| format!("failed to read card image '{}': {e}", path.display()))?
                .into_rgb8();
            let signature = art_signature(&image);
            let (entry, votes) = entry(&Source {
                card: *card,
                look: *look,
                image,
            });
            Ok(Some((entry, votes, signature)))
        };
        let parts: Vec<Vec<Made>> = std::thread::scope(|scope| {
            let workers: Vec<_> = looks
                .chunks(chunk)
                .map(|part| scope.spawn(move || part.iter().map(one).collect()))
                .collect();
            workers
                .into_iter()
                .map(|worker| {
                    worker
                        .join()
                        .unwrap_or_else(|_| vec![Err("a gallery worker panicked".to_string())])
                })
                .collect()
        });
        let mut entries = Vec::with_capacity(looks.len());
        let mut missing = 0;
        let mut same = 0;
        // 同じカードの画像は目録順で連続するため、そのカードの採用済みの絵だけを保持する。
        let mut kept: Vec<(CardId, Look, Vec<f32>)> = Vec::new();
        for found in parts.into_iter().flatten() {
            let Some((entry, votes, signature)) = found? else {
                missing += 1;
                continue;
            };
            kept.retain(|&(card, ..)| card == entry.card);
            if kept
                .iter()
                .any(|(_, look, other)| *look == entry.look && same_art(other, &signature))
            {
                same += 1;
                continue;
            }
            kept.push((entry.card, entry.look, signature));
            entries.push((entry, votes));
        }
        if entries.is_empty() {
            return Err(format!(
                "no card images found in '{}'",
                images_dir.display()
            ));
        }
        let (crests, crests_missing) = crest_samples(
            catalog,
            &cardsim_cards::crest_id_table(),
            &listed,
            images_dir,
        )?;
        Ok(Built {
            gallery: Self::from_entries(entries).with_crests(crests),
            missing,
            same_art: same,
            crests_missing,
        })
    }

    /// クレストと信仰の丸の見本を持たせる。
    #[must_use]
    pub fn with_crests(mut self, crests: Vec<CrestSample>) -> Gallery {
        self.crests = crests;
        self
    }

    /// クレストと信仰の丸の見本。
    pub fn crests(&self) -> &[CrestSample] {
        &self.crests
    }

    fn with_index(entries: Vec<Entry>, offsets: Vec<usize>, votes: Vec<f32>) -> Gallery {
        let index = DescriptorIndex::build(
            votes,
            IndexConfig {
                trees: 5,
                checks: 64,
                seed: INDEX_SEED,
            },
        );
        Gallery {
            entries,
            offsets,
            index,
            crests: Vec::new(),
        }
    }

    /// 見本の数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// ファイルに置くバイト列。同じ見本は同じバイト列になる。
    pub fn to_bytes(&self) -> Vec<u8> {
        let votes = self
            .index
            .as_ref()
            .map_or(&[][..], DescriptorIndex::descriptors);
        let mut out = header();
        put_u32(&mut out, self.entries.len());
        put_u32(&mut out, votes.len() / DESCRIPTOR_DIM);
        for (i, entry) in self.entries.iter().enumerate() {
            out.extend_from_slice(&entry.card.raw().to_le_bytes());
            out.push(entry.look.code());
            for side in entry.size {
                out.extend_from_slice(&side.to_le_bytes());
            }
            let (from, to) = (self.offsets[i], self.offsets[i + 1]);
            put_u32(&mut out, to - from);
            put_u32(&mut out, entry.points.len());
            out.extend(quantized(
                &votes[from * DESCRIPTOR_DIM..to * DESCRIPTOR_DIM],
            ));
            for point in &entry.points {
                for value in point {
                    out.extend_from_slice(&value.to_le_bytes());
                }
            }
            out.extend_from_slice(&entry.descriptors);
        }
        put_u32(&mut out, self.crests.len());
        for sample in &self.crests {
            out.extend_from_slice(&sample.card.raw().to_le_bytes());
            out.extend_from_slice(&sample.rgb);
        }
        out
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let failed = |e: std::io::Error| format!("failed to save '{}': {e}", path.display());
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        std::fs::write(path, self.to_bytes()).map_err(failed)
    }

    /// ファイルを順に読む。ファイル全体をいったんメモリに置かない。
    pub fn load(path: &Path) -> Result<Gallery, String> {
        let failed = |reason: String| {
            format!(
                "card gallery '{}' {reason}; rebuild it with `{REBUILD_COMMAND}`",
                path.display()
            )
        };
        let file =
            std::fs::File::open(path).map_err(|e| failed(format!("cannot be opened ({e})")))?;
        let length = file
            .metadata()
            .map_err(|e| failed(format!("cannot be opened ({e})")))?
            .len();
        Self::from_reader(std::io::BufReader::new(file), length).map_err(failed)
    }

    /// [`Gallery::to_bytes`] の出力から復元する。形式の版か特徴の設定が違えばエラー。
    pub fn from_bytes(bytes: &[u8]) -> Result<Gallery, String> {
        Self::from_reader(bytes, bytes.len() as u64)
    }

    /// `length` は `source` 全体のバイト数。
    fn from_reader(source: impl std::io::Read, length: u64) -> Result<Gallery, String> {
        let expected = header();
        let mut reader = Reader { source };
        let found = reader.bytes(MAGIC.len())?;
        if found != MAGIC {
            return Err("is not a card gallery (bad magic)".to_string());
        }
        if reader.bytes(expected.len() - MAGIC.len())? != expected[MAGIC.len()..] {
            return Err("was built with another format version or other SIFT settings".to_string());
        }
        let count = reader.u32()?;
        let total = reader.u32()?;
        let mut entries = Vec::new();
        let mut offsets = vec![0];
        // 見出しの数が壊れていても、ファイルに入りきらない大きさは確保しない。
        if (total as u64).saturating_mul(DESCRIPTOR_DIM as u64) > length {
            return Err("has a wrong total".to_string());
        }
        let mut votes = Vec::with_capacity(total * DESCRIPTOR_DIM);
        for _ in 0..count {
            let card = CardId::new(reader.u32()? as u32);
            let look = Look::from_code(reader.array::<1>()?[0])
                .ok_or_else(|| "has an unknown look".to_string())?;
            let size = [
                u16::from_le_bytes(reader.array()?),
                u16::from_le_bytes(reader.array()?),
            ];
            let vote_count = reader.u32()?;
            let point_count = reader.u32()?;
            votes.extend(reader.descriptors(vote_count)?.into_iter().map(f32::from));
            offsets.push(votes.len() / DESCRIPTOR_DIM);
            let mut points = Vec::new();
            for _ in 0..point_count {
                points.push([
                    f32::from_le_bytes(reader.array()?),
                    f32::from_le_bytes(reader.array()?),
                ]);
            }
            let descriptors = reader.descriptors(point_count)?;
            entries.push(Entry {
                card,
                look,
                size,
                points,
                descriptors,
            });
        }
        if offsets.last() != Some(&total) {
            return Err("has a wrong total".to_string());
        }
        let mut crests = Vec::new();
        for _ in 0..reader.u32()? {
            crests.push(CrestSample {
                card: CardId::new(reader.u32()? as u32),
                rgb: reader.bytes(CREST_TILE * CREST_TILE * 3)?,
            });
        }
        if reader.source.read(&mut [0]).map_err(|e| e.to_string())? != 0 {
            return Err("has trailing bytes".to_string());
        }
        Ok(Self::with_index(entries, offsets, votes).with_crests(crests))
    }
}

/// 表の全行の丸の見本。`listed` が偽の付与元は除き、画像が手元に無い行は数えて飛ばす。
pub fn crest_samples(
    catalog: &cardsim_data::CardCatalog,
    table: &CrestIdTable,
    listed: &impl Fn(CardId) -> bool,
    images_dir: &Path,
) -> Result<(Vec<CrestSample>, usize), String> {
    let mut samples = Vec::new();
    let mut missing = 0;
    for crop in table.iter() {
        let parent = crop.parent();
        if !listed(parent) {
            continue;
        }
        let hash = catalog.get(parent).and_then(|meta| {
            if crop.evolved {
                meta.evo_image_hash.as_deref()
            } else {
                Some(meta.image_hash.as_str())
            }
        });
        let path = hash.map(|hash| images_dir.join(format!("{hash}.png")));
        let Some(path) = path.filter(|path| path.exists()) else {
            missing += 1;
            continue;
        };
        let art = image::open(&path)
            .map_err(|e| format!("failed to read card image '{}': {e}", path.display()))?
            .into_rgb8();
        samples.push(CrestSample::from_art(&art, crop));
    }
    Ok((samples, missing))
}

/// 形式の版と、特徴の値が決まる設定。どれかが違う見本は読まない。
fn header() -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&VERSION.to_le_bytes());
    for value in [VOTE_FEATURES, MATCH_FEATURES, OCTAVE_LAYERS, CREST_TILE] {
        put_u32(&mut out, value);
    }
    for value in [CONTRAST_THRESHOLD, EDGE_THRESHOLD, SIGMA]
        .into_iter()
        .chain(OFFICIAL_ART)
        .chain([VOTE_MIN_SIZE, CREST_TILE_STEP])
    {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn put_u32(out: &mut Vec<u8>, value: usize) {
    let value = u32::try_from(value).unwrap_or(u32::MAX);
    out.extend_from_slice(&value.to_le_bytes());
}

struct Reader<R> {
    source: R,
}

impl<R: std::io::Read> Reader<R> {
    fn bytes(&mut self, length: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let read = std::io::Read::by_ref(&mut self.source)
            .take(length as u64)
            .read_to_end(&mut out)
            .map_err(|e| format!("cannot be read ({e})"))?;
        if read != length {
            return Err("is cut short".to_string());
        }
        Ok(out)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let mut out = [0; N];
        self.source
            .read_exact(&mut out)
            .map_err(|_| "is cut short".to_string())?;
        Ok(out)
    }

    fn u32(&mut self) -> Result<usize, String> {
        Ok(u32::from_le_bytes(self.array()?) as usize)
    }

    /// 特徴 `count` 個分の記述子。
    fn descriptors(&mut self, count: usize) -> Result<Vec<u8>, String> {
        let length = count
            .checked_mul(DESCRIPTOR_DIM)
            .ok_or_else(|| "is cut short".to_string())?;
        self.bytes(length)
    }
}

/// `frame` と指定の矩形（画素）が重なる領域をグレースケールに変換する。重ならなければ `None`。
pub(crate) fn gray_crop(frame: &RgbaImage, area: [u32; 4]) -> Option<cardsim_cv::Image8Buf> {
    let [x0, y0, x1, y1] = area;
    let (width, height) = (
        x1.min(frame.width()).saturating_sub(x0),
        y1.min(frame.height()).saturating_sub(y0),
    );
    if width == 0 || height == 0 {
        return None;
    }
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for y in y0..y0 + height {
        for x in x0..x0 + width {
            rgb.extend_from_slice(&frame.get_pixel(x, y).0[..3]);
        }
    }
    cardsim_cv::imgproc::rgb_to_gray(cardsim_cv::Image8::rgb(
        &rgb,
        width as usize,
        height as usize,
    )?)
}
