//! 目録を開く所。
//!
//! `.bin` は今の形式の版で、同一性のキーが今の変換の版と元の `cards.json` のバイト列に適合するときだけ使う。
//! それ以外は `cards.json` から作り直し、`.bin` を書き直す。

use std::io::Write;
use std::path::{Path, PathBuf};

use cardsim_data::{CardCatalog, CatalogError, CatalogFileError, ImportedCatalog};

/// `cache_dir` の中の目録の `.bin` の名前。
pub const CATALOG_FILE: &str = "catalog.bin";

/// `cards_json` を変換して目録を作る。`.bin` を使わない（テストと開発の道具用）。
pub fn load_catalog(cards_json: &Path) -> Result<CardCatalog, FilesError> {
    let bytes = std::fs::read(cards_json)?;
    let (imported, _) = cardsim_raw::convert(bytes.as_slice())?;
    Ok(CardCatalog::from_import(imported)?)
}

/// 開いた目録と、`.bin` をどう扱ったか。
#[derive(Debug)]
pub struct OpenedCatalog {
    pub catalog: CardCatalog,
    /// `.bin` を使わずに `cards.json` から作り直したなら、その理由。`.bin` を読んだなら `None`。
    pub rebuilt: Option<RebuildReason>,
    /// 作り直した目録を `.bin` に書けなかったときの警告。目録は使える。
    pub cache_warning: Option<String>,
}

/// `.bin` を使わずに作り直した理由。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebuildReason {
    /// `.bin` が無い。
    Missing,
    /// `.bin` を開けない（ファイルの読みの失敗）。
    Unreadable(String),
    /// `.bin` を読めない（版の違い・切れ・壊れ）。
    File(CatalogFileError),
    /// `.bin` を書いた後に `cards.json` か変換の版が変わった。
    SourceChanged,
}

impl std::fmt::Display for RebuildReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => write!(f, "no cached card catalog"),
            Self::Unreadable(error) => write!(f, "cannot read the cached card catalog: {error}"),
            Self::File(error) => write!(f, "{error}"),
            Self::SourceChanged => write!(
                f,
                "the card data or its conversion changed since it was cached"
            ),
        }
    }
}

/// 目録を開く。
/// `cache_dir` の `.bin` が今の形式の版で、同一性のキー（`cardsim_raw::source_key`）が今の変換の版と `cards_json` のバイト列のものと一致すれば、それを読む。
/// それ以外は `cards_json` から作り直し、`.bin` を書き直す。
/// 読めない `.bin` は使わない。
pub fn open_catalog(cards_json: &Path, cache_dir: &Path) -> Result<OpenedCatalog, FilesError> {
    let source = std::fs::read(cards_json)?;
    let source_fingerprint = cardsim_raw::source_key(cardsim_raw::CONVERT_VERSION, &source);
    let bin_path = cache_dir.join(CATALOG_FILE);
    let reason = match std::fs::read(&bin_path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => RebuildReason::Missing,
        Err(error) => RebuildReason::Unreadable(error.to_string()),
        Ok(bytes) => match cardsim_data::read_catalog(&bytes) {
            Err(error) => RebuildReason::File(error),
            Ok(stored) if stored.source_fingerprint != source_fingerprint => {
                RebuildReason::SourceChanged
            }
            Ok(stored) => match CardCatalog::from_import(stored.catalog) {
                Ok(catalog) => {
                    return Ok(OpenedCatalog {
                        catalog,
                        rebuilt: None,
                        cache_warning: None,
                    });
                }
                // 書いたときは通った中身なので、通らなければ `.bin` が壊れている。
                Err(error) => RebuildReason::File(CatalogFileError::Corrupt(error.to_string())),
            },
        },
    };
    let (imported, _) = cardsim_raw::convert(source.as_slice())?;
    let catalog = CardCatalog::from_import(imported.clone())?;
    let cache_warning = write_cache(&bin_path, source_fingerprint, &imported)
        .err()
        .map(|error| {
            format!(
                "could not write the card catalog cache {}: {error}",
                bin_path.display()
            )
        });
    Ok(OpenedCatalog {
        catalog,
        rebuilt: Some(reason),
        cache_warning,
    })
}

/// `.bin` を書く。並べて走る読み手が書きかけを読まないよう、隣の一時ファイルに書いてから置き換える。
fn write_cache(
    bin_path: &Path,
    source_fingerprint: u64,
    imported: &ImportedCatalog,
) -> std::io::Result<()> {
    if let Some(dir) = bin_path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut temp = PathBuf::from(bin_path);
    temp.set_extension(format!("bin.{}.tmp", std::process::id()));
    let result = (|| {
        let bytes = cardsim_data::encode_catalog(source_fingerprint, imported)
            .map_err(std::io::Error::other)?;
        let mut file = std::io::BufWriter::new(std::fs::File::create(&temp)?);
        file.write_all(&bytes)?;
        file.flush()?;
        drop(file);
        std::fs::rename(&temp, bin_path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// 取得物の変換と目録を開くときのエラー。
#[derive(Debug)]
pub enum FilesError {
    Io(std::io::Error),
    Convert(cardsim_raw::ConvertError),
    Invalid(String),
}

impl std::fmt::Display for FilesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "I/O error: {err}"),
            Self::Convert(err) => write!(f, "{err}"),
            Self::Invalid(msg) => write!(f, "invalid card data: {msg}"),
        }
    }
}

impl std::error::Error for FilesError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Convert(err) => err.source(),
            Self::Invalid(_) => None,
        }
    }
}

impl From<std::io::Error> for FilesError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<cardsim_raw::ConvertError> for FilesError {
    fn from(err: cardsim_raw::ConvertError) -> Self {
        Self::Convert(err)
    }
}

impl From<CatalogError> for FilesError {
    fn from(err: CatalogError) -> Self {
        match err {
            CatalogError::Invalid(msg) => Self::Invalid(msg),
        }
    }
}
