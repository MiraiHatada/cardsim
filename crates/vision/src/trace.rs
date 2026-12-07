//! HUDの認識過程を記録する診断データ。
//!
//! 領域ごとの分割結果、グリフの分類スコア、拒否理由を保持し、較正と失敗原因の分析に使う。
//! `hud::read_hud` と `hud::read_hud_traced` は診断記録先の有無だけが異なる。
//! 両方の実行で認識結果は一致する。

use crate::hud::{Side, Turn};

/// 候補グリフを認識値の生成に使わなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    /// 最も近い見本が欄の距離の上限より遠かった。
    MaxDist,
    /// 最良候補と他クラスの候補の距離差または距離比が、採用条件を満たさなかった。
    Margin,
    /// 最も近い見本が JUNK のクラス。
    Junk,
    /// 分類の前に形／大きさの規則（縦横比、x の範囲、棒の縁）で落とした。
    Shape,
    /// テンプレート集合に欄のフォントの見本が無かった。
    NoTemplate,
}

impl Reject {
    /// この拒否理由に対応する処理段階。
    pub fn stage(self) -> Stage {
        match self {
            Reject::MaxDist => Stage::Distance,
            Reject::Margin => Stage::Margin,
            Reject::Junk => Stage::Junk,
            Reject::Shape => Stage::Shape,
            Reject::NoTemplate => Stage::NoTemplate,
        }
    }
}

/// 分類器に届いたグリフ候補のスコア。
///
/// 距離は16×20の形状特徴の二乗ユークリッド距離にフォントの重みを掛けた値。
/// `dist` は最良候補までの距離、`other` は別クラスの最良候補までの距離（JUNKを含む）。
/// マージンは `other - dist`。
#[derive(Clone, Debug)]
pub struct GlyphDiag {
    /// 切り出しの画素での成分の左端。
    pub x0: u32,
    /// 右端（含まない）。
    pub x1: u32,
    /// 距離が最小のクラス（0〜9または [`crate::glyph::JUNK`]）。該当フォントの見本が無ければ255。
    pub class: u8,
    /// 最良候補のテンプレートまでの距離。
    pub dist: f32,
    /// 別クラスの最近傍見本への距離（無ければ `f32::INFINITY`）。
    pub other: f32,
    /// このグリフを認識値の生成に使ったか。
    pub used: bool,
    /// グリフを含む数の索引（拒否されたか、つながらなければ `None`）。
    pub number: Option<usize>,
    pub reject: Option<Reject>,
}

impl GlyphDiag {
    /// 最良候補と他クラスの最良候補との距離差（大きいほど候補を区別しやすい）。
    pub fn margin(&self) -> f32 {
        self.other - self.dist
    }
}

/// 認識値を取得できなかった処理段階。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// 値を認識できた。
    Read,
    /// 領域の基準（ライフの盾、PP+1のボタン）が見つからなかった。
    Region,
    /// グリフの数か数のまとまりが期待する数と合わなかった。
    Segment,
    /// グリフが距離の上限で拒否された。
    Distance,
    /// グリフがマージン／比の規則で拒否された。
    Margin,
    /// グリフが JUNK と分類された。
    Junk,
    /// グリフが形／大きさの規則で落とされた。
    Shape,
    /// 欄のフォントに合うテンプレートが無かった。
    NoTemplate,
    /// 認識した数値が、その項目の許容範囲または形式を満たさなかった。
    Range,
}

impl Stage {
    /// 欄が複数の理由で失敗したときの主な段の順位：領域、分類器の拒否、形の規則、数の組み立ての順。
    pub fn rank(self) -> u8 {
        match self {
            Stage::Read => 0,
            Stage::Region => 1,
            Stage::Distance => 2,
            Stage::Margin => 3,
            Stage::Junk => 4,
            Stage::NoTemplate => 5,
            Stage::Shape => 6,
            Stage::Segment => 7,
            Stage::Range => 8,
        }
    }

    /// 表のための短い名前。
    pub fn label(self) -> &'static str {
        match self {
            Stage::Read => "read",
            Stage::Region => "region",
            Stage::Segment => "segment",
            Stage::Distance => "distance",
            Stage::Margin => "margin",
            Stage::Junk => "junk",
            Stage::Shape => "shape",
            Stage::NoTemplate => "no-template",
            Stage::Range => "range",
        }
    }
}

/// 失敗原因の分析に使う、認識領域の補足情報。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RegionNote {
    None,
    /// ライフの探索領域で盾を検出できたか。
    Life {
        shield: bool,
    },
    /// クールダウンの認識に使ったボタン、文字分割の結果、先頭グリフの形状と採用状況。
    Cooldown {
        side: Option<Side>,
        line_glyphs: usize,
        lead_ok: bool,
        lead_aspect: f32,
        /// 相手側・自分側の探索領域でのボタン検出スコア。
        button_scores: (i32, i32),
    },
}

/// 画像内の認識領域ごとの診断記録。
#[derive(Clone, Debug)]
pub struct RegionTrace {
    pub region: &'static str,
    /// この領域から認識値を取得する項目名。
    pub fields: Vec<&'static str>,
    /// 分類できたグリフを左から結合した数値。拒否したグリフがある場合は一部だけになる。
    pub numbers: Vec<u32>,
    /// 単一の数値を認識する領域での候補値。最終的な採用条件を適用する前の値で、確定値はHUDが保持する。
    pub value: Option<u32>,
    /// 分類器に届いたすべてのグリフ。x の順。
    pub glyphs: Vec<GlyphDiag>,
    /// 領域の形／大きさの規則が分類の前に落としたグリフ。
    pub shape_dropped: usize,
    /// 有効な閾値：距離の上限、最小マージン、最小比。
    pub thresholds: (f32, f32, f32),
    pub note: RegionNote,
}

/// ボタンの色から手番を判定した結果と、判定に使った色の値。
#[derive(Clone, Debug)]
pub struct TurnTrace {
    pub value: Option<Turn>,
    /// ボタン内側の青・赤チャネルの平均値。手番の判定と同じ方法で整数に丸める。
    pub blue: u32,
    pub red: u32,
}

/// 相手側・自分側のスコアから判定したPP+1ボタンの所有側。
#[derive(Clone, Debug)]
pub struct ExtraPpTrace {
    pub value: Option<Side>,
    /// 相手側・自分側で `locate_pp_button` が計算したスコア。
    pub top: i32,
    pub bottom: i32,
}

/// 画像内の全認識領域とボタン判定の診断記録。
#[derive(Clone, Debug, Default)]
pub struct Trace {
    pub regions: Vec<RegionTrace>,
    pub turn: Option<TurnTrace>,
    pub extra_pp: Option<ExtraPpTrace>,
}

impl Trace {
    pub fn region(&mut self, trace: RegionTrace) {
        self.regions.push(trace);
    }

    /// `region` に対応する診断記録。記録されていなければ `None`。
    pub fn region_of(&self, region: &str) -> Option<&RegionTrace> {
        self.regions.iter().find(|r| r.region == region)
    }
}
