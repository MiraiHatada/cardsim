//! 読み手（WindowsのOCR・カードの目録・索引）の組み立て。
//!
//! 入口は成果物のパスと数字の見本の中身を [`ReaderConfig`] に詰めて渡し、[`ReaderConfig::build`] がデータディレクトリの既定を解いて [`Reader`] を組む。
//! 撮った1枚を読むのは [`Reader::read`] で、欠けた成果物は [`Reader::missing_artifacts`] が返す。
//! 数字の見本のファイルを開くのは入口で、この lib は中身のバイト列を受け取るだけ。
//! 警告と計測は標準出力・標準エラーに直に書かず、入口が渡す [`Write`] に出す。

use std::borrow::Cow;
use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;

use cardsim_core::Class;
use cardsim_nerve::Artifact;

use crate::marks::Marks;
use crate::serve::{Frame, Reader};
use crate::{DataDirs, art, board, glyph, hand, hud, ncc, reading};

/// 目録を `.bin` のディレクトリから開く（無いか古ければ `cards_path` から作り直す）。
/// 作り直したことと、`.bin` を書けなかったことは `log` に出す。
pub fn open_catalog(
    cards_path: &std::path::Path,
    cache_dir: &std::path::Path,
    log: &mut dyn Write,
) -> Result<cardsim_data::CardCatalog, String> {
    let opened = cardsim_files::open_catalog(cards_path, cache_dir)
        .map_err(|e| format!("failed to load catalog '{}': {e}", cards_path.display()))?;
    if let Some(reason) = &opened.rebuilt {
        let _ = writeln!(
            log,
            "rebuilt the card catalog from {} ({reason})",
            cards_path.display()
        );
    }
    if let Some(warning) = &opened.cache_warning {
        let _ = writeln!(log, "warning: {warning}");
    }
    Ok(opened.catalog)
}

/// 読み手を組むための成果物のパスと設定。
/// 成果物のパスの `None` はデータディレクトリの既定。
/// 数字の見本はパスではなく中身で渡す（入口が実行ファイルに埋め込んだ見本か、`--digits` のファイル）。
#[derive(Clone, Debug, Default)]
pub struct ReaderConfig {
    pub cards: Option<PathBuf>,
    pub images: Option<PathBuf>,
    pub index: Option<PathBuf>,
    pub board_index: Option<PathBuf>,
    /// 数字の見本の中身。`None` なら数字を読まない。
    pub digits: Option<Cow<'static, [u8]>>,
    /// 目印の見本のバイト列。`None` なら成果物の不足を通知する。
    pub marks: Option<Cow<'static, [u8]>>,
    pub board_gate: Option<f32>,
    pub deck: Option<PathBuf>,
    pub class: Option<Class>,
    pub no_hand: bool,
    pub no_board: bool,
    pub no_ncc: bool,
    /// 手札の読みの計測の行を `log` に出す。
    pub timing: bool,
    /// 盤面の枠の生の測定値を `log` に出す（開発の調整）。
    pub overlay: bool,
}

/// 組み立てた読み手と、成果物またはデッキを読めなかった最初の誤り。
/// 1枚だけ読む呼び手は、誤りがあれば [`Reader::read`] を呼ばずに終える。
/// 欠けた成果物は読み手の [`Reader::missing_artifacts`] が返す。
pub struct BuiltReader {
    pub reader: Box<dyn Reader>,
    pub error: Option<String>,
}

/// 1枚を読むもの。`serve` の読みのスレッドと、`read` が使う。
struct EyeReader {
    digits: Option<glyph::Digits>,
    hand: Option<hand::HandReader>,
    board: Option<board::BoardIndex>,
    ncc: Option<ncc::NccJudge>,
    board_allowed: Option<HashSet<u32>>,
    board_gate: f32,
    missing: Vec<Artifact>,
    skip_hand: bool,
    skip_board: bool,
    timing: bool,
    overlay: bool,
    /// 警告と計測の書き出し先。入口が標準エラーを渡す。
    log: Box<dyn Write>,
}

/// 欠けた成果物と、1枚だけ読む呼び手が終える誤り。
#[derive(Default)]
struct ArtifactReport {
    missing: Vec<Artifact>,
    /// 成果物またはデッキを読めなかった最初の誤り。1枚だけ読む呼び手が終えるために使う。`serve` は読みを続ける。
    read_error: Option<String>,
}

impl ArtifactReport {
    /// 欠けた成果物を1つ覚える（同じものは1回）。
    fn note(&mut self, artifact: Artifact) {
        if !self.missing.contains(&artifact) {
            self.missing.push(artifact);
        }
    }

    /// 警告を `log` に出し、1枚だけ読む呼び手が終える誤りとして最初のものを覚える。
    /// `artifact` は、この誤りで読めなくなる成果物。
    fn fail(&mut self, message: String, artifact: Option<Artifact>, log: &mut dyn Write) {
        let _ = writeln!(log, "warning: {message}");
        if let Some(artifact) = artifact {
            self.note(artifact);
        }
        if self.read_error.is_none() {
            self.read_error = Some(message);
        }
    }
}

impl ReaderConfig {
    /// データディレクトリの既定を解いて読み手を組む。警告と計測は `log` に出す。
    pub fn build(self, dirs: &DataDirs, mut log: Box<dyn Write>) -> BuiltReader {
        let Self {
            cards,
            images,
            index,
            board_index,
            digits,
            marks,
            board_gate,
            deck,
            class,
            no_hand,
            no_board,
            no_ncc,
            timing,
            overlay,
        } = self;
        let cards_path = cards.unwrap_or_else(|| dirs.cards_json(cardsim_data::DataLang::Ja));
        let images_path = images.unwrap_or_else(|| dirs.images());
        let board_index_path = board_index.unwrap_or_else(|| dirs.eye_board());
        let mut artifacts = ArtifactReport::default();

        // 有るのに開けないのは誤り。無いのは成果物の不足で、手札を飛ばして読みを続ける。
        let catalog_missing = !cards_path.exists();
        let catalog = if catalog_missing {
            let _ = writeln!(
                log,
                "warning: card catalog '{}' not found, skipping the hand",
                cards_path.display()
            );
            artifacts.note(Artifact::Catalog);
            None
        } else {
            match open_catalog(&cards_path, dirs.catalog_dir(), &mut *log) {
                Ok(catalog) => Some(catalog),
                Err(error) => {
                    artifacts.fail(error, Some(Artifact::Catalog), &mut *log);
                    None
                }
            }
        };

        // 数字の見本は入口が中身を渡す。渡されなければ成果物の不足に数え、数字を読まずに読みを続ける。
        // 中身の形が合わないのは誤り。
        let digits = match digits {
            Some(bytes) => match glyph::Digits::from_bytes(&bytes) {
                Ok(digits) => Some(digits),
                Err(error) => {
                    artifacts.fail(error, Some(Artifact::Digits), &mut *log);
                    None
                }
            },
            None => {
                let _ = writeln!(log, "warning: no digit samples given, skipping the digits");
                artifacts.note(Artifact::Digits);
                None
            }
        };

        // 見本を使うのは撮影スレッド。ここでは成果物の不足を通知するために形式だけを確かめる。
        match marks {
            Some(bytes) => {
                if let Err(error) = Marks::from_bytes(&bytes) {
                    let _ = writeln!(log, "warning: {error}");
                    artifacts.note(Artifact::Marks);
                }
            }
            None => {
                let _ = writeln!(log, "warning: no mark samples given, the scene is unseen");
                artifacts.note(Artifact::Marks);
            }
        }

        let index_path = match art::choose_index(index.as_deref(), &dirs.eye_index()) {
            Ok(Some(path)) => Some(path),
            Ok(None) => {
                let _ = writeln!(
                    log,
                    "warning: art index not found, skipping the art matching"
                );
                artifacts.note(Artifact::Index);
                None
            }
            Err(error) => {
                artifacts.fail(error, Some(Artifact::Index), &mut *log);
                None
            }
        };

        let board = if no_board {
            None
        } else if board_index_path.exists() {
            match board::BoardIndex::load(&board_index_path) {
                Ok(board) if board_gate.is_some() => Some(board),
                Ok(board) => match board.check_default_gate() {
                    Ok(()) => Some(board),
                    Err(error) => {
                        artifacts.fail(error, Some(Artifact::Index), &mut *log);
                        None
                    }
                },
                Err(error) => {
                    artifacts.fail(error, Some(Artifact::Index), &mut *log);
                    None
                }
            }
        } else {
            let _ = writeln!(
                log,
                "warning: board index '{}' not found, skipping the board",
                board_index_path.display()
            );
            artifacts.note(Artifact::Index);
            None
        };
        let board_gate = board_gate.unwrap_or(board::DEFAULT_CARD_GATE);

        let hand = if no_hand {
            None
        } else if let Some(catalog) = &catalog {
            let mut warnings = Vec::new();
            let hand = match hand::build_hand_reader(
                catalog,
                deck.as_deref(),
                class,
                index_path.as_deref(),
                &mut warnings,
            ) {
                Ok(Some((reader, _))) => Some(reader),
                Ok(None) => None,
                Err(error) => {
                    // 壊れた索引は成果物の不足。デッキは利用者の入力なので、成果物には数えない。
                    let artifact = match &error {
                        hand::HandBuildError::Index(_) => Some(Artifact::Index),
                        hand::HandBuildError::Deck(_) => None,
                    };
                    artifacts.fail(error.message().to_string(), artifact, &mut *log);
                    None
                }
            };
            for warning in warnings {
                let _ = writeln!(log, "{warning}");
            }
            hand
        } else {
            None
        };

        let board_allowed = match (class, &catalog) {
            (Some(class), Some(catalog)) => Some(art::class_candidate_ids(catalog, class)),
            _ => None,
        };
        let ncc = if no_ncc {
            None
        } else if let (Some(catalog), Some(_)) = (&catalog, &board) {
            Some(ncc::NccJudge::load(catalog, &images_path, &mut *log))
        } else {
            None
        };
        // 盤面のカードIDを絞る・相関の判定をするには目録が要る。
        // 目録のファイルが無いとき `read` はこの場面でもエラーにする（開けなかったときは、上の目録の誤りで終えている）。
        if catalog_missing && board.is_some() && (class.is_some() || !no_ncc) {
            artifacts.fail(
                format!("card catalog '{}' not found", cards_path.display()),
                Some(Artifact::Catalog),
                &mut *log,
            );
        }

        BuiltReader {
            reader: Box::new(EyeReader {
                digits,
                hand,
                board,
                ncc,
                board_allowed,
                board_gate,
                missing: artifacts.missing,
                skip_hand: no_hand,
                skip_board: no_board,
                timing,
                overlay,
                log,
            }),
            error: artifacts.read_error,
        }
    }
}

impl Reader for EyeReader {
    fn missing_artifacts(&self) -> Vec<Artifact> {
        self.missing.clone()
    }

    fn read(&mut self, frame: &Frame) -> Result<cardsim_nerve::Reading, String> {
        let Self {
            digits,
            hand,
            board,
            ncc,
            board_allowed,
            board_gate,
            skip_hand,
            skip_board,
            timing,
            overlay,
            log,
            ..
        } = self;
        let image = frame.image()?;
        let hud = digits
            .as_ref()
            .map(|digits| hud::read_hud(&image, digits))
            .unwrap_or_default();
        let hand = if *skip_hand {
            None
        } else {
            hand.as_ref().map(|reader| {
                // 計測は入口が頼んだときだけ `log` に出す。
                if *timing {
                    reader.read_with_timing(&image, Some(&mut **log))
                } else {
                    reader.read(&image)
                }
            })
        };
        let board = if *skip_board {
            None
        } else if let Some(index) = board {
            let scan = board::scan_board(&image);
            // 枠の生の測定値は、入口が開発の調整を頼んだときだけ `log` に出す。
            let debug = if *overlay {
                Some(&mut **log as &mut dyn Write)
            } else {
                None
            };
            let slots = board::read_board(
                &image,
                &scan.slots,
                index,
                board_allowed.as_ref(),
                *board_gate,
                hud.turn,
                ncc.as_ref(),
                debug,
            );
            // デッキ編成などの画面ではHUDの値が読めず、盤面の枠も無い。
            // 対戦中の画面とみなせないときは `board` を出さない。
            if slots.is_empty() && scan.amulets.is_empty() && !hud.has_battle_info() {
                None
            } else {
                Some(reading::SeenBoard {
                    slots,
                    amulets: scan.amulets,
                    gate: *board_gate,
                })
            }
        } else {
            None
        };
        let ring = hud::read_turn_ring(&image);
        Ok(reading::SeenFrame {
            hud,
            hand,
            board,
            ring,
        }
        .to_reading())
    }
}
