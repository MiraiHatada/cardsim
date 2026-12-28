//! 読み手（カードの見本・数字の見本・盤面の重み・【守護】と【バリア】の重み・目印の見本）の組み立て。
//!
//! 入口は成果物のパスと数字の見本の中身を [`ReaderConfig`] に詰めて渡し、[`ReaderConfig::build`] がデータディレクトリの既定を解いて [`Reader`] を組む。
//! 撮った1枚を読むのは [`Reader::read`] で、欠けた成果物は [`Reader::missing_artifacts`] が返す。
//! 数字の見本のファイルを開くのは入口で、この lib は中身のバイト列を受け取るだけ。
//! 警告と計測は標準出力・標準エラーに直に書かず、入口が渡す [`Write`] に出す。

use std::borrow::Cow;
use std::io::Write;
use std::path::PathBuf;

use cardsim_nerve::{Artifact, BoardKind, Overlay, Scene, SceneState, TurnClue};

use crate::board_read::{self, BoardModel};
use crate::covers::CoverModel;
use crate::crests::CrestReader;
use crate::digits::Digits;
use crate::gallery::Gallery;
use crate::hand_memory::HandMemory;
use crate::layout::Place;
use crate::marks::Marks;
use crate::serve::{Frame, Reader};
use crate::{DataDirs, board, hand, hud, overlay, reading, scene};

/// 読み手を組むための成果物のパスと設定。
/// 成果物のパスの `None` はデータディレクトリの既定。
/// 数字の見本はパスではなく中身で渡す（入口が実行ファイルに埋め込んだ見本か、`--digits` のファイル）。
#[derive(Clone, Debug, Default)]
pub struct ReaderConfig {
    pub gallery: Option<PathBuf>,
    /// 数字の見本の中身。`None` なら数字を読まない。
    pub digits: Option<Cow<'static, [u8]>>,
    /// 盤面の並びの重みの中身。`None` なら盤面を読まない。
    pub board_model: Option<Cow<'static, [u8]>>,
    /// 【守護】と【バリア】の重みのバイト列。`None` なら盤面のカードの【守護】と【バリア】を読まない。
    pub covers: Option<Cow<'static, [u8]>>,
    /// 目印の見本のバイト列。`None` なら成果物の不足を通知する。
    pub marks: Option<Cow<'static, [u8]>>,
    pub no_hand: bool,
    pub no_board: bool,
    pub no_crests: bool,
    /// 最後の照合から配置と絵が変わらない手札の位置で、同定結果を再利用する。
    /// 個別の画像の同定結果が読み込み順に左右されないよう、連続撮影したフレームを読むときだけ有効にする。
    pub remember_hand: bool,
    /// 手札の読みの計測の行を `log` に出す。
    pub timing: bool,
    /// 盤面のカードの帯の生の測定値を `log` に出す（開発の調整）。
    pub overlay: bool,
}

/// 組み立てた読み手と、成果物の読み込みで最初に起きたエラー。
/// 1枚だけ読む呼び手は、誤りがあれば [`Reader::read`] を呼ばずに終える。
/// 欠けた成果物は読み手の [`Reader::missing_artifacts`] が返す。
pub struct BuiltReader {
    pub reader: Box<dyn Reader>,
    pub error: Option<String>,
}

/// 1枚を読むもの。`serve` の読みのスレッドと、`read` が使う。
struct EyeReader {
    digits: Option<Digits>,
    /// 手札と盤面は場面が対戦中だと分かるときだけ読む。
    marks: Option<Marks>,
    board_model: Option<BoardModel>,
    covers: Option<CoverModel>,
    /// 手札と盤面のカードを照合する公式の絵の見本。
    gallery: Option<Gallery>,
    /// クレストと信仰の読み手。読み取りを無効にした場合や数字・輪・縁の見本が使えない場合は `None`。
    crests: Option<CrestReader>,
    /// 同定したカードの種類と形を引くカードIDテーブル。
    cards: cardsim_cards::CardIdTable,
    missing: Vec<Artifact>,
    skip_hand: bool,
    skip_board: bool,
    /// 手札の位置ごとに最後に照合した画像と同定結果。[`ReaderConfig::remember_hand`] が偽なら `None`。
    hand_memory: Option<HandMemory>,
    timing: bool,
    overlay: bool,
    /// 警告と計測の書き出し先。入口が標準エラーを渡す。
    log: Box<dyn Write>,
}

/// 欠けた成果物と、1枚だけ読む呼び手が終える誤り。
#[derive(Default)]
struct ArtifactReport {
    missing: Vec<Artifact>,
    /// 成果物の読み込みで最初に起きたエラー。`read` はエラーで終了し、`serve` は読み続ける。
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
            gallery,
            digits,
            board_model,
            covers,
            marks,
            no_hand,
            no_board,
            no_crests,
            remember_hand,
            timing,
            overlay,
        } = self;
        let gallery_path = gallery.unwrap_or_else(|| dirs.eye_gallery());
        let mut artifacts = ArtifactReport::default();

        // 数字の見本は入口が中身を渡す。渡されなければ成果物の不足に数え、数字を読まずに読みを続ける。
        // 中身の形が合わないのは誤り。
        let digits = match digits {
            Some(bytes) => match Digits::from_bytes(&bytes) {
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

        // 盤面は場面の判定にも目印の見本を使う。撮影スレッドは別に読み込む。
        let marks = match marks {
            Some(bytes) => match Marks::from_bytes(&bytes) {
                Ok(marks) => Some(marks),
                Err(error) => {
                    let _ = writeln!(log, "warning: {error}");
                    artifacts.note(Artifact::Marks);
                    None
                }
            },
            None => {
                let _ = writeln!(log, "warning: no mark samples given, the scene is unseen");
                artifacts.note(Artifact::Marks);
                None
            }
        };

        let board_model = match board_model {
            _ if no_board => None,
            Some(bytes) => match BoardModel::from_bytes(&bytes) {
                Ok(model) => Some(model),
                Err(error) => {
                    artifacts.fail(error, Some(Artifact::Board), &mut *log);
                    None
                }
            },
            None => {
                let _ = writeln!(log, "warning: no board model given, skipping the board");
                artifacts.note(Artifact::Board);
                None
            }
        };
        // 盤面を読まないときは使わないので、不足に数えない。
        let covers = match covers {
            _ if board_model.is_none() => None,
            Some(bytes) => match CoverModel::from_bytes(&bytes) {
                Ok(model) => Some(model),
                Err(error) => {
                    artifacts.fail(error, Some(Artifact::Covers), &mut *log);
                    None
                }
            },
            None => {
                let _ = writeln!(
                    log,
                    "warning: no covers model given, skipping ward and barrier"
                );
                artifacts.note(Artifact::Covers);
                None
            }
        };
        // 見本が無ければ、手札は並びと枚数だけ、盤面は枠と数字だけ、クレストは有無と数だけを読む。
        let gallery = if no_hand && no_board && no_crests {
            None
        } else if gallery_path.exists() {
            match Gallery::load(&gallery_path) {
                Ok(gallery) => Some(gallery),
                Err(error) => {
                    artifacts.fail(error, Some(Artifact::Index), &mut *log);
                    None
                }
            }
        } else {
            let _ = writeln!(
                log,
                "warning: card gallery '{}' not found, skipping the card ids; build it with `{}`",
                gallery_path.display(),
                crate::gallery::REBUILD_COMMAND
            );
            artifacts.note(Artifact::Index);
            None
        };

        let crests = match (&digits, no_crests) {
            (Some(digits), false) => {
                let samples = gallery.as_ref().map(Gallery::crests).unwrap_or_default();
                CrestReader::new(digits, samples)
            }
            _ => None,
        };

        BuiltReader {
            reader: Box::new(EyeReader {
                crests,
                digits,
                marks,
                board_model,
                covers,
                gallery,
                cards: cardsim_cards::card_id_table(),
                missing: artifacts.missing,
                skip_hand: no_hand,
                skip_board: no_board,
                hand_memory: remember_hand.then(HandMemory::default),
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
            marks,
            board_model,
            covers,
            gallery,
            crests,
            cards,
            skip_hand,
            skip_board,
            hand_memory,
            timing,
            overlay: print_overlay,
            log,
            ..
        } = self;
        let image = frame.image()?;
        let started = std::time::Instant::now();
        let hud = digits
            .as_ref()
            .map(|digits| hud::read_hud(&image, digits))
            .unwrap_or_default();
        if *timing {
            // 計測の行は出せなくても読みを止めない。
            let _ = writeln!(
                log,
                "hud: {:.2} ms",
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        // 目印の見本が無ければ場面が分からないので、手札も盤面も読まない。
        let state = marks.as_ref().map(|marks| scene::read_scene(frame, marks));
        let hand = if *skip_hand || !state.as_ref().is_some_and(hand_visible) {
            None
        } else {
            // 計測を指定したときだけ結果を `log` に出す。
            let timing_log: Option<&mut dyn Write> = if *timing { Some(&mut **log) } else { None };
            match hand_memory {
                Some(memory) => {
                    hand::read_remembering(&image, gallery.as_ref(), memory, timing_log)
                }
                None => hand::read(&image, gallery.as_ref(), timing_log),
            }
        };
        let board = match board_model {
            _ if *skip_board => None,
            Some(model) if state.as_ref().is_some_and(board_visible) => {
                let layout = board_read::read_layout(&image, model, digits.as_ref());
                let turn = scene::button_side(frame, &Place::new(frame.width, frame.height));
                let mut covers_time = std::time::Duration::ZERO;
                let seen_cards = layout
                    .cards
                    .into_iter()
                    .map(|seen| {
                        let identity = gallery.as_ref().map(|gallery| {
                            board::identify_card(
                                &image,
                                &seen.rect,
                                seen.kind,
                                seen.super_evolved,
                                gallery,
                                cards,
                            )
                        });
                        // フレームと光は、超進化とアミュレットでは読まない。
                        let framed = !seen.super_evolved && seen.kind != Some(BoardKind::Amulet);
                        let overlay = framed.then(|| {
                            // 帯の測定値は開発用の設定が有効なときだけ `log` に出す。
                            let debug = print_overlay.then(|| &mut **log as &mut dyn Write);
                            overlay::read_overlay(
                                &image,
                                &board::overlay_rect(&seen.rect, seen.side),
                                seen.side,
                                turn,
                                debug,
                            )
                        });
                        let (kind, _) =
                            board::kind_and_evolved(identity, seen.kind, seen.super_evolved);
                        let covers = covers
                            .as_ref()
                            .filter(|_| kind == Some(BoardKind::Follower))
                            .map(|model| {
                                let started = std::time::Instant::now();
                                let read =
                                    model.read(&image, &seen.rect, seen.side, seen.super_evolved);
                                covers_time += started.elapsed();
                                read
                            });
                        reading::SeenBoardCard {
                            seen,
                            identity,
                            overlay,
                            covers,
                        }
                    })
                    .collect();
                if *timing {
                    let _ = writeln!(log, "covers: {:.2} ms", covers_time.as_secs_f64() * 1000.0);
                }
                Some(reading::SeenBoard {
                    my_count: layout.my_count,
                    enemy_count: layout.enemy_count,
                    cards: seen_cards,
                })
            }
            _ => None,
        };
        // 覆いがあっても見える枠を読むため、クレストと信仰は枠ごとに判定する。
        let crests = match (crests, digits.as_ref()) {
            (Some(reader), Some(digits))
                if state
                    .as_ref()
                    .is_some_and(|state| state.scene == Scene::Battle) =>
            {
                let started = std::time::Instant::now();
                let read = reader.read(&image, digits);
                if *timing {
                    let _ = writeln!(
                        log,
                        "crests: {:.2} ms",
                        started.elapsed().as_secs_f64() * 1000.0
                    );
                }
                Some(read)
            }
            _ => None,
        };
        let ring = hud::read_turn_ring(&image);
        Ok(reading::SeenFrame {
            hud,
            hand,
            board,
            crests,
            ring,
        }
        .to_reading())
    }
}

/// 場面から手札の認識を試みてよいかを判定する。
/// 融合画面やダイアログでは手札の位置が変わるか覆われるので試みない。
/// バトルログ・モード・対象選択では通常の位置に手札が出ることがあるので試みる。
fn hand_visible(state: &SceneState) -> bool {
    state.scene == Scene::Battle
        && !state
            .overlays
            .iter()
            .any(|overlay| matches!(overlay, Overlay::Fuse | Overlay::Dialog))
}

/// 対戦中で盤面を読めるか。盤面に重なる覆いがあるときは読まない。
/// ターンの帯も盤面を隠すため、検出したら読まない。
/// 対象選択中も、手札の選択肢と場のカードを区別できないので読まない。
fn board_visible(state: &SceneState) -> bool {
    state.scene == Scene::Battle
        && state.turn_clue != Some(TurnClue::Banner)
        && state.overlays.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 手札は融合の画面とダイアログの下では読まず、バトルログ・モード・対象選択の間は読む。
    #[test]
    fn the_hand_is_read_only_on_a_battle_screen_without_a_dialog_or_a_fusion() {
        let state = |scene, overlays| SceneState {
            scene,
            overlays,
            ..SceneState::default()
        };
        for overlays in [
            Vec::new(),
            vec![Overlay::BattleLog],
            vec![Overlay::Mode],
            vec![Overlay::TargetSelect],
            vec![Overlay::Evolve],
        ] {
            assert!(hand_visible(&state(Scene::Battle, overlays)));
        }
        for overlay in [Overlay::Fuse, Overlay::Dialog] {
            assert!(!hand_visible(&state(Scene::Battle, vec![overlay])));
        }
        for scene in [Scene::Mulligan, Scene::Result, Scene::Unseen] {
            assert!(!hand_visible(&state(scene, Vec::new())));
        }
    }

    /// 盤面を隠す覆い（進化・超進化の帯を含む）が出ている間や対象選択中は盤面を読まない。
    #[test]
    fn the_board_is_read_only_on_a_battle_screen_without_an_overlay_over_it() {
        let state = |scene, overlays| SceneState {
            scene,
            overlays,
            ..SceneState::default()
        };
        assert!(board_visible(&state(Scene::Battle, Vec::new())));
        for overlay in [
            Overlay::Evolve,
            Overlay::SuperEvolve,
            Overlay::BattleLog,
            Overlay::Fuse,
            Overlay::Mode,
            Overlay::Dialog,
            Overlay::TargetSelect,
        ] {
            assert!(!board_visible(&state(Scene::Battle, vec![overlay])));
        }
        for scene in [Scene::Mulligan, Scene::Result, Scene::Unseen] {
            assert!(!board_visible(&state(scene, Vec::new())));
        }
    }

    /// 覆いがなくてもターンの帯を検出したら盤面を読まない。手番の手がかりがボタンなら読む。
    #[test]
    fn the_board_is_not_read_under_the_turn_banner() {
        let state = |turn_clue| SceneState {
            scene: Scene::Battle,
            turn: Some(cardsim_nerve::Side::Me),
            turn_clue: Some(turn_clue),
            ..SceneState::default()
        };
        assert!(!board_visible(&state(TurnClue::Banner)));
        assert!(board_visible(&state(TurnClue::Button)));
    }
}
