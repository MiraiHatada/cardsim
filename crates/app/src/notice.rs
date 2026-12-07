//! 画面のステータスバーに出す通知。
//!
//! [`Session`](crate::Session) は文ではなく通知の種類と値を持つ。
//! 画面が [`Labels`](crate::Labels) で文にする。
//! 入出力のエラーの中身（OSのメッセージとパス）は英語のまま値として持つ。

use crate::RecordId;
use cardsim_deckcheck::DeckProblem;

/// 画面に出す通知。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// 記録を開いた。`problem` は再生で見つかった不一致。
    RecordOpened {
        problem: Option<RecordProblem>,
        /// 目録で照らした生成の注釈の食い違いの数。照らさないときは0。
        annotations: usize,
        /// 読み込み元のラベル（パスなど）。
        source: String,
    },
    /// 記録の途中から再開した。
    RecordResumed {
        /// 再開した手数。
        step: usize,
        /// 再開した盤面までに再生で見つかった不一致。
        problem: Option<RecordProblem>,
        /// 目録で照らした生成の注釈の食い違いの数。照らさないときは0。
        annotations: usize,
        source: String,
    },
    /// 表示している盤面から、新しい乱数で続けた。
    Reseeded {
        /// 乱数を作り直した盤面の手数。
        step: usize,
    },
    /// 記録を保存した。
    RecordSaved {
        /// 利用者のDBの記録のID。
        id: RecordId,
    },
    /// 記録を保存できなかった。`error` は記録にできない理由やDBのエラー。
    RecordSaveFailed { error: String },
    /// 対局を始められない（デッキの読み込みや開始のエラー）。
    SetupFailed { error: String },
    /// 対局を始めるデッキが2つに足りない。
    NoDecks,
    /// 対局を始めるデッキが環境の規則に合わない [rule:deck.size] [rule:deck.rotation]。
    DeckRejected { problems: Vec<DeckRejection> },
    /// 設定を保存できなかった。
    SettingsSaveFailed { error: String },
    /// バージョン情報。
    About { version: String },
}

/// デッキの検査で見つかった問題。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckRejection {
    /// デッキの名前（利用者が付けたラベル）。
    pub deck: String,
    /// 同名の枚数の問題のカード名（目録から引く）。ほかの問題では `None`。
    pub card_name: Option<String>,
    pub problem: DeckProblem,
}

/// 記録の再生で見つかった不一致。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordProblem {
    /// 開始時の盤面がこのビルドと違う。
    StartDiffers,
    /// 値の行が候補に無い・種類が違う・足りない・余る、引いたかの語が合わない。
    ValueDiffers {
        /// 止まった手（1から数える）。
        step: usize,
        /// 記録の手数。
        steps: usize,
    },
    /// 行動がここでは合法でない。
    Illegal {
        /// 止まった手（1から数える）。
        step: usize,
        /// 記録の手数。
        steps: usize,
    },
    /// 行の `id` がその時点の盤面のカードと違う。
    CardDiffers {
        /// 違った手（1から数える）。
        step: usize,
    },
    /// 盤面のハッシュが記録と違う。
    HashDiffers {
        /// 違った手（1から数える）。
        step: usize,
    },
    /// 行の席の印が、その指し手を判断した席と違う。
    MarkDiffers {
        /// 違った手（1から数える）。
        step: usize,
    },
    /// 再生した結果が記録の見出しと違う。
    ResultDiffers,
}
