//! カード画像。ファイルの読み込み・展開・切り抜き・縮小を描画から切り離し、キーと段ごとに状態を持つ。
//!
//! 描画は [`ArtStore::drawn`] を見るだけでファイルを読まない。
//! 読み込みを頼むのは画面で、描く前に要るキーをまとめて渡す。
//! 読み終わると自分の変化として知らせるので、絵を使う画面は `Entity<ArtStore>` を `observe` して描き直す。
//!
//! 場と手札の絵は公式の画像（530×687）のイラスト領域だけを切り抜いて使う。
//! 領域の長方形は元の画像に対する割合で持ち、大きさの違う画像でも同じ割合で切る。
//! カードごとの例外は持たない。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cardsim_app::{Evolution, FaceView};
use gpui_kit::{Context, RenderImage, Rgba};

/// 公式のカード画像の大きさ（画素）。
const SOURCE_W: f32 = 530.;
const SOURCE_H: f32 = 687.;

/// イラスト領域の長方形（元の画像に対するx・y・幅・高さの割合）。x68〜465、y145〜498。
const CARD_WINDOW: (f32, f32, f32, f32) = (
    68. / SOURCE_W,
    145. / SOURCE_H,
    397. / SOURCE_W,
    353. / SOURCE_H,
);

/// 超進化の横長の領域。x68〜465、y145〜367。
const WIDE_WINDOW: (f32, f32, f32, f32) = (
    68. / SOURCE_W,
    145. / SOURCE_H,
    397. / SOURCE_W,
    222. / SOURCE_H,
);

/// 行の帯の領域。x68〜465、y205〜284。
const BAND_WINDOW: (f32, f32, f32, f32) = (
    68. / SOURCE_W,
    205. / SOURCE_H,
    397. / SOURCE_W,
    79. / SOURCE_H,
);

/// カード画像の段。読み込みのときに切り抜いて縮小する大きさが違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ArtSize {
    /// 場と手札。イラスト領域を切り抜いて216×192（表示108×96の2倍）にする。
    Card,
    /// 超進化の場のカード。横長の領域を切り抜いて344×192（表示172×96の2倍）にする。
    Wide,
    /// カードの行に敷く細い帯。300×60（表示150×30の2倍）にし、左右の端を透かす。
    Band,
    /// カード情報の欄。切り抜かず、幅520（表示260の2倍）にする。
    Detail,
    /// クレストか【信仰】の丸。付与元のカードごとに違う所を正方形に切り、72×72（表示34の2倍強）にする。
    /// 丸くするのは描くとき。
    Face {
        /// 中心のx座標と直径は絵の幅を1000、y座標は高さを1000とした値。
        x: u32,
        y: u32,
        diameter: u32,
    },
}

impl From<&FaceView> for ArtSize {
    fn from(face: &FaceView) -> Self {
        ArtSize::Face {
            x: face.x,
            y: face.y,
            diameter: face.diameter,
        }
    }
}

impl ArtSize {
    /// 縮小したあとの大きさ（画素）。`Detail` の高さは元の画像の縦横比で決める。
    pub fn target(self, source: (u32, u32)) -> (u32, u32) {
        match self {
            ArtSize::Card => (216, 192),
            ArtSize::Wide => (344, 192),
            ArtSize::Band => (300, 60),
            ArtSize::Face { .. } => (72, 72),
            ArtSize::Detail => {
                let height = (520. * source.1 as f32 / source.0.max(1) as f32)
                    .round()
                    .max(1.);
                (520, height as u32)
            }
        }
    }

    /// 切り抜く長方形（元の画像の画素。x・y・幅・高さ）。切り抜かない段は `None`。
    fn window(self, source: (u32, u32)) -> Option<(u32, u32, u32, u32)> {
        let (x, y, width, height) = match self {
            ArtSize::Card => CARD_WINDOW,
            ArtSize::Wide => WIDE_WINDOW,
            ArtSize::Band => BAND_WINDOW,
            ArtSize::Detail => return None,
            ArtSize::Face { x, y, diameter } => {
                let (source_w, source_h) = (source.0 as f32, source.1 as f32);
                let side = (diameter as f32 / 1000. * source_w).round();
                // 端に近い顔は、丸の中が欠けないように内側へずらす。
                let left = (x as f32 / 1000. * source_w - side / 2.).round();
                let top = (y as f32 / 1000. * source_h - side / 2.).round();
                return Some((
                    left.min(source_w - side).max(0.) as u32,
                    top.min(source_h - side).max(0.) as u32,
                    side as u32,
                    side as u32,
                ));
            }
        };
        let (source_w, source_h) = (source.0 as f32, source.1 as f32);
        let x = (x * source_w).round().clamp(0., source_w) as u32;
        let y = (y * source_h).round().clamp(0., source_h) as u32;
        let width = (width * source_w).round().clamp(0., source_w - x as f32) as u32;
        let height = (height * source_h).round().clamp(0., source_h - y as f32) as u32;
        Some((x, y, width, height))
    }
}

/// 帯の不透明度。`x` は左端を0、右端を1とする横位置。
/// 左端は名前の下、右端は枚数の手前で地に溶け込む。
fn band_opacity(x: f32) -> f32 {
    const FULL: f32 = 0.8;
    const IN: f32 = 0.6;
    const OUT: f32 = 0.88;
    FULL * (x / IN).min((1. - x) / (1. - OUT)).clamp(0., 1.)
}

/// 場のカードの絵の段。超進化だけ横長の領域を使う。
pub fn card_art_size(evolution: Evolution) -> ArtSize {
    match evolution {
        Evolution::SuperEvolved => ArtSize::Wide,
        Evolution::None | Evolution::Evolved => ArtSize::Card,
    }
}

/// キーと段の絵の状態。
#[derive(Clone)]
pub enum ArtState {
    /// 読み込み中。
    Loading,
    /// 読めた。
    Ready(Arc<RenderImage>),
    /// 読み込みに失敗した。再試行しない。
    Failed,
}

/// 画像を使う部品に渡す描画状態。
#[derive(Clone, Debug)]
pub enum Drawn {
    /// 絵。
    Picture(Arc<RenderImage>),
    /// 画像を使わないか読み込めなかった。札はクラス色と種類の記号を表示する。
    Emblem,
    /// 色だけ。読み込み前か読み込み中。
    Blank,
}

/// カード画像を受け持つ。画面の間で1つを共有し、描画は状態を読むだけ。
pub struct ArtStore {
    /// カード画像のディレクトリ。`None` なら絵を使わない。
    images_dir: Option<PathBuf>,
    /// キーと段（[`ArtSize`]）ごとの状態。キーは `image_key` だけ。
    states: HashMap<String, Vec<(ArtSize, ArtState)>>,
}

impl ArtStore {
    pub fn new(images_dir: Option<PathBuf>) -> Self {
        Self {
            images_dir,
            states: HashMap::new(),
        }
    }

    /// 絵を使うか。ディレクトリが無ければ使わない。
    pub fn has_images(&self) -> bool {
        self.images_dir.is_some()
    }

    /// まだ頼んでいないキーと段の読み込みを始める。
    /// 頼み済みなら何もしない。
    /// `images_dir` が無ければ何もしない。
    /// 読み終わったら状態を書き込み、`cx.notify()` する。
    pub fn request(&mut self, wanted: &[(String, ArtSize)], cx: &mut Context<Self>) {
        let Some(dir) = self.images_dir.clone() else {
            return;
        };
        for (key, size) in wanted {
            let size = *size;
            if self.state(key, size).is_some() {
                continue;
            }
            self.states
                .entry(key.clone())
                .or_default()
                .push((size, ArtState::Loading));
            let path = dir.join(format!("{key}.png"));
            let key = key.clone();
            cx.spawn(async move |this, cx| {
                let image = cx
                    .background_executor()
                    .spawn(async move { read(&path, size) })
                    .await;
                this.update(cx, |this, cx| {
                    this.loaded(&key, size, image);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    /// 読み込み中の数。
    pub fn pending(&self) -> usize {
        self.states
            .values()
            .flatten()
            .filter(|state| matches!(state, (_, ArtState::Loading)))
            .count()
    }

    /// キーと段の状態。まだ頼んでいなければ `None`。
    pub fn state(&self, key: &str, size: ArtSize) -> Option<&ArtState> {
        self.states
            .get(key)?
            .iter()
            .find_map(|(known, state)| (*known == size).then_some(state))
    }

    /// 描画状態を返す。画像を使わないか読み込めなければ `Emblem`、読み込み前と読み込み中は `Blank`。
    pub fn drawn(&self, key: Option<&str>, size: ArtSize) -> Drawn {
        let Some(key) = key.filter(|_| self.has_images()) else {
            return Drawn::Emblem;
        };
        if let Some(ArtState::Ready(image)) = self.state(key, size) {
            return Drawn::Picture(image.clone());
        }
        match self.state(key, size) {
            Some(ArtState::Failed) => Drawn::Emblem,
            _ => Drawn::Blank,
        }
    }

    /// 読み込みの結果を書き込む。
    fn loaded(&mut self, key: &str, size: ArtSize, image: Option<Arc<RenderImage>>) {
        let state = image.map_or(ArtState::Failed, ArtState::Ready);
        let states = self.states.entry(key.to_string()).or_default();
        match states.iter_mut().find(|(known, _)| *known == size) {
            Some((_, slot)) => *slot = state,
            None => states.push((size, state)),
        }
    }
}

/// ファイルを読み、段の長方形で切り抜いて縮小し、BGRAに並べ替える。読めなければ `None`。
pub fn read(path: &Path, size: ArtSize) -> Option<Arc<RenderImage>> {
    let decoded = image::open(path).ok()?.into_rgba8();
    let source = decoded.dimensions();
    let cropped = match size.window(source) {
        Some((x, y, width, height)) => {
            image::imageops::crop_imm(&decoded, x, y, width, height).to_image()
        }
        None => decoded,
    };
    let (width, height) = size.target(source);
    let mut buffer = image::imageops::resize(
        &cropped,
        width,
        height,
        image::imageops::FilterType::Triangle,
    );
    for pixel in buffer.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    // 選択やホバーで地の色が変わるので、帯に地の色を焼き込まず透過させる。
    if size == ArtSize::Band {
        for (x, _, pixel) in buffer.enumerate_pixels_mut() {
            let opacity = band_opacity(x as f32 / (width - 1) as f32);
            pixel.0[3] = (f32::from(pixel.0[3]) * opacity).round() as u8;
        }
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// 画素ごとに `color` で決めた絵。作るたびに別の絵として扱われるので、呼び出し側が使い回す。
pub fn painted(width: u32, height: u32, color: impl Fn(u32, u32) -> Rgba) -> Arc<RenderImage> {
    let buffer = image::RgbaImage::from_fn(width, height, |x, y| {
        let Rgba { r, g, b, a } = color(x, y);
        image::Rgba([b, g, r, a].map(|part| (part * 255.).round() as u8))
    });
    Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 切り抜く領域は公式の画像の長方形のとおり。仕様の数から書く。
    #[test]
    fn the_windows_are_the_rectangles_of_the_official_picture() {
        let official = (530, 687);
        assert_eq!(ArtSize::Card.window(official), Some((68, 145, 397, 353)));
        assert_eq!(ArtSize::Wide.window(official), Some((68, 145, 397, 222)));
        assert_eq!(ArtSize::Band.window(official), Some((68, 205, 397, 79)));
        assert_eq!(ArtSize::Detail.window(official), None);
    }

    /// 丸の中心と直径は絵に対する割合で指定する。直径195は幅530画素の画像で103画素。
    #[test]
    fn a_face_is_a_square_around_its_centre() {
        let face = |x, y| ArtSize::Face {
            x,
            y,
            diameter: 195,
        };
        // 中心は `(265, 240.45)`。各座標から半径51.5を引いて四捨五入すると左上の座標になる。
        assert_eq!(
            face(500, 350).window((530, 687)),
            Some((214, 189, 103, 103))
        );
        // 右下の端では、画像の中に収まるまで内側へずらす。
        assert_eq!(
            face(990, 990).window((530, 687)),
            Some((427, 584, 103, 103))
        );
    }

    /// 大きさの違う画像は、同じ割合で切る。
    #[test]
    fn a_picture_of_another_size_is_cropped_at_the_same_ratio() {
        assert_eq!(
            ArtSize::Card.window((1060, 1374)),
            Some((136, 290, 794, 706))
        );
    }
}
