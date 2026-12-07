//! 食い違いの型と、向き・全体の答えの読み方。

use alloc::vec::Vec;

use cardsim_core::{CardId, CardKind, Class, Tribes};
use cardsim_loadout::Environment;

/// カード定義の欄。カードIDテーブルの列と同じ順。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CardField {
    Token,
    Class,
    Kind,
    Cost,
    Atk,
    Life,
    Tribes,
    FaithLink,
    AltForms,
}

/// 欄の値。欄ごとに型が違うので、食い違いを並べるために共通の型にする。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldValue {
    Token(bool),
    Class(Class),
    Kind(CardKind),
    Cost(u8),
    Atk(i32),
    Life(i32),
    Tribes(Tribes),
    FaithLink(Option<CardId>),
    AltForms(Vec<CardId>),
}

/// 食い違いの向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriftDirection {
    /// データが古いと判定した。
    Stale,
    /// データが新しいと判定した。
    Newer,
}

/// 目録とカードIDテーブルを比べた全体の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriftAnswer {
    /// 食い違いが無い。
    Agree,
    /// データが古いカードだけ。
    Stale,
    /// データが新しいカードだけ。
    Newer,
    /// データが古いカードと新しいカードが混在する。
    Mixed,
}

/// カード定義の欄の食い違い。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldDrift {
    pub field: CardField,
    /// カードIDテーブルの値。
    pub table: FieldValue,
    /// 取得したデータの値。
    pub data: FieldValue,
    /// データの値が「変更前」と一致するパッチ（データが古い根拠）。古い順。
    pub before: Vec<Environment>,
}

impl FieldDrift {
    /// データが古い（「変更前」と一致するパッチがある）か。無ければデータが新しい。
    pub fn direction(&self) -> DriftDirection {
        if self.before.is_empty() {
            DriftDirection::Newer
        } else {
            DriftDirection::Stale
        }
    }
}

/// 文面の食い違い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextDrift {
    /// ビルドが埋め込んだ文面のフィンガープリントの表のハッシュ。
    pub table: u64,
    /// 取得したデータの文面のフィンガープリント。
    pub data: u64,
    /// 向き。このカードに「能力を変えた」変更があればデータが古く、無ければデータが新しい。
    pub direction: DriftDirection,
}

/// 印刷の食い違いの中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintingDifference {
    /// カードIDテーブルにだけある。
    OnlyInTable,
    /// 取得したデータにだけある。
    OnlyInData,
    /// 指すカード定義が違う。
    Card { table: CardId, data: CardId },
    /// 収録した弾が違う。
    CardSet { table: u32, data: u32 },
}

impl PrintingDifference {
    /// 食い違いの向き。表にだけある印刷はデータが古いと判定する。
    pub fn direction(&self) -> DriftDirection {
        match self {
            Self::OnlyInTable => DriftDirection::Stale,
            Self::OnlyInData | Self::Card { .. } | Self::CardSet { .. } => DriftDirection::Newer,
        }
    }
}

/// 印刷の食い違い。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrintingDrift {
    /// 印刷のID。
    pub printing: u32,
    /// 印刷が指すカード定義。
    pub card: CardId,
    pub difference: PrintingDifference,
}

impl PrintingDrift {
    pub fn direction(&self) -> DriftDirection {
        self.difference.direction()
    }
}

/// カード1枚の食い違い。食い違いの無いカードは入らない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardDrift {
    pub id: CardId,
    /// このカードの向き。欄・文面・印刷で向きが割れたら「データが新しい」を採る。
    pub direction: DriftDirection,
    /// ビルドのカードIDテーブルにこのカードがあるか。
    pub in_table: bool,
    /// 取得したデータにこのカードがあるか。
    pub in_data: bool,
    /// 食い違った欄。カードIDテーブルの列の順。
    pub fields: Vec<FieldDrift>,
    /// 文面の食い違い。文面のフィンガープリントの表に無いカードは比べない。
    pub text: Option<TextDrift>,
    /// 食い違った印刷。印刷IDの昇順。
    pub printings: Vec<PrintingDrift>,
}

/// 目録とカードIDテーブルの食い違い。食い違ったカードだけをカードIDの昇順で持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataDrift {
    pub(crate) cards: Vec<CardDrift>,
}

impl DataDrift {
    /// 全体の答え。
    pub fn answer(&self) -> DriftAnswer {
        let stale = self.stale().next().is_some();
        let newer = self.newer().next().is_some();
        match (stale, newer) {
            (false, false) => DriftAnswer::Agree,
            (true, false) => DriftAnswer::Stale,
            (false, true) => DriftAnswer::Newer,
            (true, true) => DriftAnswer::Mixed,
        }
    }

    /// 食い違ったカード。カードIDの昇順。
    pub fn cards(&self) -> &[CardDrift] {
        &self.cards
    }

    /// データが古いカード。
    pub fn stale(&self) -> impl Iterator<Item = &CardDrift> {
        self.cards
            .iter()
            .filter(|card| card.direction == DriftDirection::Stale)
    }

    /// データが新しいカード。
    pub fn newer(&self) -> impl Iterator<Item = &CardDrift> {
        self.cards
            .iter()
            .filter(|card| card.direction == DriftDirection::Newer)
    }

    /// `direction` の向きのカードの数。
    pub fn count(&self, direction: DriftDirection) -> usize {
        self.cards
            .iter()
            .filter(|card| card.direction == direction)
            .count()
    }
}
