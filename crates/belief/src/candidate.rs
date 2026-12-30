//! 作った候補と、作るときに推測した所の記録。

use alloc::vec::Vec;

use cardsim_core::Game;

use crate::Hypothesis;

/// 候補を作るときの近似の種類。知識だけで決まる所には付けない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ApproxKind {
    /// 手札のカードのコピーとして場に出たユニットに、手札での変化を引き継がせなかった。
    HandCopyState,
    /// 非公開で加えたカードの種類を、後で要る札から決めたか、相手のデッキのカードから選んだ。
    GeneratedKind,
    /// 乱数で選ぶ数が分からないので1枚にした。
    PickCount,
    /// コピーが続くとき、すでに選んだコピー元を候補に残して重みを下げた。
    CopySource,
    /// 非公開の変身先を、後で必要な札か相手のデッキリストから選んだ。
    Transform,
    /// 同じ段で加えたカードのまとまりを、直前に加えた個体とした。
    GatheredGuess,
    /// 条件のコストの式を判定せずに引いた。
    DrawRelaxed,
    /// 消滅したカードの不足分をデッキリストから補った。ゲームの処理は消滅したカードの種類を参照しない。
    BanishedFilled,
    /// 融合の素材の種類を、直前に消滅に加わった手札のカードの種類とした。
    FuseMaterials,
}

/// 推測した所と、知識の出来事の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Approximation {
    pub kind: ApproxKind,
    pub at: usize,
}

/// 作った候補。
#[derive(Clone, Debug)]
pub struct Candidate {
    /// 完全な `Game`（封をしない）。
    pub game: Game,
    /// 相手のデッキのリストと、隠れた個体ごとのカードの種類を含む仮説。
    pub hypothesis: Hypothesis,
    /// 推測した所。
    pub approximations: Vec<Approximation>,
    /// 経歴を進め直した回数。
    pub restarts: usize,
}
