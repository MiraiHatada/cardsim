//! フレームごとに判定する場面・ターンの持ち主・覆い。

use alloc::format;
use alloc::vec::Vec;

use crate::line::{Field, LineError, Parsed, Scalar, Writer};
use crate::reading::Side;

/// 目がフレームごとに判定する場面。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scene {
    /// 対戦中の画面。
    Battle,
    /// マリガンの画面。
    Mulligan,
    /// 結果の画面。
    Result,
    /// 場面を判定する目印が見えない画面。
    #[default]
    Unseen,
}

impl Scene {
    pub fn name(self) -> &'static str {
        match self {
            Scene::Battle => "battle",
            Scene::Mulligan => "mulligan",
            Scene::Result => "result",
            Scene::Unseen => "unseen",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "battle" => Some(Scene::Battle),
            "mulligan" => Some(Scene::Mulligan),
            "result" => Some(Scene::Result),
            "unseen" => Some(Scene::Unseen),
            _ => None,
        }
    }
}

/// ターンの持ち主を判定した手がかり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnClue {
    /// 中央の帯。
    Banner,
    /// ターン終了ボタンの色。
    Button,
}

impl TurnClue {
    pub fn name(self) -> &'static str {
        match self {
            TurnClue::Banner => "banner",
            TurnClue::Button => "button",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "banner" => Some(TurnClue::Banner),
            "button" => Some(TurnClue::Button),
            _ => None,
        }
    }
}

/// 画面に重なるウィンドウや演出。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Overlay {
    /// バトルログのタブ。
    BattleLog,
    /// 融合の見出し。
    Fuse,
    /// モードの見出し。
    Mode,
    /// ダイアログの枠。
    Dialog,
    /// 対象を選ぶ画面。
    TargetSelect,
    /// 進化可能の帯。
    Evolve,
    /// 超進化可能の帯。
    SuperEvolve,
}

impl Overlay {
    pub fn name(self) -> &'static str {
        match self {
            Overlay::BattleLog => "battle_log",
            Overlay::Fuse => "fuse",
            Overlay::Mode => "mode",
            Overlay::Dialog => "dialog",
            Overlay::TargetSelect => "target_select",
            Overlay::Evolve => "evolve",
            Overlay::SuperEvolve => "super_evolve",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "battle_log" => Some(Overlay::BattleLog),
            "fuse" => Some(Overlay::Fuse),
            "mode" => Some(Overlay::Mode),
            "dialog" => Some(Overlay::Dialog),
            "target_select" => Some(Overlay::TargetSelect),
            "evolve" => Some(Overlay::Evolve),
            "super_evolve" => Some(Overlay::SuperEvolve),
            _ => None,
        }
    }
}

/// フレームごとの判定結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SceneState {
    pub scene: Scene,
    /// ターンの持ち主。帯からもボタンからも読めなければ `None`。
    pub turn: Option<Side>,
    /// ターンの持ち主を判定した手がかり。`turn` と対になる。
    pub turn_clue: Option<TurnClue>,
    /// 見つかった覆いを `Overlay` の宣言順に並べる。
    pub overlays: Vec<Overlay>,
}

impl SceneState {
    /// 場面の行を書く。`writer` は封筒と種別を書いた後のもの。
    pub(crate) fn write(&self, writer: &mut Writer) {
        writer.word("scene", self.scene.name());
        if let Some(turn) = self.turn {
            writer.word("turn", turn.name());
        }
        if let Some(clue) = self.turn_clue {
            writer.word("turn_clue", clue.name());
        }
        if !self.overlays.is_empty() {
            let names: Vec<&str> = self.overlays.iter().map(|overlay| overlay.name()).collect();
            writer.list("overlays", &names);
        }
    }

    /// 行の欄から組み立てる。知らない欄は読み飛ばす。
    pub(crate) fn read(parsed: &Parsed<'_>) -> Result<Self, LineError> {
        let scene = required_enum(parsed, "scene", Scene::parse, "scene")?;
        let turn = optional_enum(parsed, "turn", Side::parse, "side")?;
        let turn_clue = optional_enum(parsed, "turn_clue", TurnClue::parse, "turn clue")?;
        if turn.is_some() != turn_clue.is_some() {
            return Err(parsed.bad("the fields 'turn' and 'turn_clue' must appear together"));
        }
        let overlays = match parsed.field("overlays") {
            Some(field) => parse_overlays(parsed, field)?,
            None => Vec::new(),
        };
        Ok(Self {
            scene,
            turn,
            turn_clue,
            overlays,
        })
    }
}

fn parse_overlays(parsed: &Parsed<'_>, field: &Field<'_>) -> Result<Vec<Overlay>, LineError> {
    let mut overlays = Vec::new();
    for value in field.values() {
        let Scalar::Word(word) = value else {
            return Err(LineError::new(
                "the field 'overlays' wants unquoted words",
                field.at(),
            ));
        };
        let overlay = Overlay::parse(word)
            .ok_or_else(|| LineError::new(format!("unknown overlay '{word}'"), field.at()))?;
        if overlays.contains(&overlay) {
            return Err(LineError::new(
                format!("the overlay '{word}' appears twice"),
                field.at(),
            ));
        }
        overlays.push(overlay);
    }
    if overlays.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(parsed.bad("the overlays are not in the fixed order"));
    }
    Ok(overlays)
}

fn required_enum<T>(
    parsed: &Parsed<'_>,
    name: &str,
    parse: impl Fn(&str) -> Option<T>,
    what: &str,
) -> Result<T, LineError> {
    let field = parsed.field(name).ok_or_else(|| parsed.missing(name))?;
    let word = field.word()?;
    parse(word).ok_or_else(|| LineError::new(format!("unknown {what} '{word}'"), field.at()))
}

fn optional_enum<T>(
    parsed: &Parsed<'_>,
    name: &str,
    parse: impl Fn(&str) -> Option<T>,
    what: &str,
) -> Result<Option<T>, LineError> {
    let Some(field) = parsed.field(name) else {
        return Ok(None);
    };
    let word = field.word()?;
    parse(word)
        .map(Some)
        .ok_or_else(|| LineError::new(format!("unknown {what} '{word}'"), field.at()))
}
