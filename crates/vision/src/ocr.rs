//! Windows標準の `Windows.Media.Ocr` による文字認識。
//!
//! [`Ocr::new`] でエンジンを初期化し、切り出しと拡大を済ませたRGBA画像を渡す。
//! Windows以外では [`Ocr::new`] が `None` を返し、OCRを利用できない。

/// 認識した語と、入力画像の画素での矩形。
#[derive(Clone, Debug, PartialEq)]
pub struct OcrWord {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// 認識した行と、その行内の順序で並べた単語。
#[derive(Clone, Debug, PartialEq)]
pub struct OcrLine {
    pub words: Vec<OcrWord>,
}

impl OcrLine {
    /// 区切りなしでつないだ語（日本語の文字に空白は無い）。
    pub fn text(&self) -> String {
        self.words.iter().map(|w| w.text.as_str()).collect()
    }

    /// すべての語の外接矩形 `(x0, y0, x1, y1)`。
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for w in &self.words {
            b.0 = b.0.min(w.x);
            b.1 = b.1.min(w.y);
            b.2 = b.2.max(w.x + w.w);
            b.3 = b.3.max(w.y + w.h);
        }
        b
    }
}

#[cfg(windows)]
mod imp {
    use super::{OcrLine, OcrWord};
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::core::HSTRING;

    pub(super) struct Ocr {
        engine: OcrEngine,
        max_dim: u32,
    }

    impl Ocr {
        pub(super) fn new(lang: &str) -> Option<Self> {
            let language = Language::CreateLanguage(&HSTRING::from(lang)).ok()?;
            if !OcrEngine::IsLanguageSupported(&language).unwrap_or(false) {
                return None;
            }
            let engine = OcrEngine::TryCreateFromLanguage(&language).ok()?;
            let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600);
            Some(Self { engine, max_dim })
        }

        pub(super) fn max_dim(&self) -> u32 {
            self.max_dim
        }

        pub(super) fn recognize(&self, rgba: &[u8], width: u32, height: u32) -> Vec<OcrLine> {
            self.try_recognize(rgba, width, height).unwrap_or_default()
        }

        fn try_recognize(
            &self,
            rgba: &[u8],
            width: u32,
            height: u32,
        ) -> windows::core::Result<Vec<OcrLine>> {
            if width == 0 || height == 0 || width > self.max_dim || height > self.max_dim {
                return Ok(Vec::new());
            }
            let mut bgra = rgba.to_vec();
            for px in bgra.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
            }
            let writer = DataWriter::new()?;
            writer.WriteBytes(&bgra)?;
            let buffer = writer.DetachBuffer()?;
            let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
                &buffer,
                BitmapPixelFormat::Bgra8,
                width as i32,
                height as i32,
            )?;
            let result = self.engine.RecognizeAsync(&bitmap)?.join()?;
            let mut lines = Vec::new();
            for line in result.Lines()? {
                let mut words = Vec::new();
                for word in line.Words()? {
                    let r = word.BoundingRect()?;
                    words.push(OcrWord {
                        text: word.Text()?.to_string_lossy(),
                        x: r.X,
                        y: r.Y,
                        w: r.Width,
                        h: r.Height,
                    });
                }
                if !words.is_empty() {
                    lines.push(OcrLine { words });
                }
            }
            Ok(lines)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::OcrLine;

    pub struct Ocr;

    impl Ocr {
        pub fn new(_lang: &str) -> Option<Self> {
            None
        }

        pub fn max_dim(&self) -> u32 {
            0
        }

        pub fn recognize(&self, _rgba: &[u8], _width: u32, _height: u32) -> Vec<OcrLine> {
            Vec::new()
        }
    }
}

/// 指定言語のOCRエンジン。初期化後は複数のフレームで再利用する。
pub struct Ocr(imp::Ocr);

impl Ocr {
    /// `"ja"` のような BCP-47の言語のタグのエンジンを作る。
    /// 環境か言語のパックが無ければ `None`。
    pub fn new(lang: &str) -> Option<Self> {
        imp::Ocr::new(lang).map(Self)
    }

    /// 入力画像の幅・高さの上限。単位はピクセル。
    pub fn max_dim(&self) -> u32 {
        self.0.max_dim()
    }

    /// RGBA の画像の文字を認識する（`rgba.len() == width * height * 4`）。
    /// 失敗したとき、または画像が [`Ocr::max_dim`] より大きいときは何も返さない。
    pub fn recognize(&self, rgba: &[u8], width: u32, height: u32) -> Vec<OcrLine> {
        debug_assert_eq!(rgba.len(), (width * height * 4) as usize);
        self.0.recognize(rgba, width, height)
    }
}
