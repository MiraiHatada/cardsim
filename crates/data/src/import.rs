//! 取り込むカードのレコード。取得の側が作り、目録が受け取る境界の型。
//!
//! サイトの形（JSONの欄・番号の符号・効果文の記法）を持たない。
//! 文面は [`CardText`]、フレーバーは記法の無い文。
//! 取得先が替わっても、この型へ変換すれば目録から先は変わらない。

use alloc::string::String;
use alloc::vec::Vec;

use cardsim_core::{CardKind, Class, Rarity};

use crate::text::CardText;

/// 取り込む目録の全体。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportedCatalog {
    /// 取得した時刻（取得物の記録のまま）。記録の見出しと目の索引に引き継ぐ。無ければ `None`。
    pub fetched_at: Option<String>,
    /// 印刷と、クレストなどの別形態のカード定義。並びに意味は無い（目録がIDで並べる）。
    pub cards: Vec<ImportedCard>,
}

/// 取り込む1枚：ある弾の印刷、またはクレスト・【結晶】・【アクセラレート】の形。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportedCard {
    /// 印刷のID。
    pub id: u32,
    /// この印刷が指すカード定義のID。
    /// 原書の印刷と別形態は自身の `id`。
    /// 再録は原書を指す（2段にはならない）。
    pub base_card_id: u32,
    pub name: String,
    pub class: Class,
    pub kind: CardKind,
    pub cost: u8,
    pub atk: i32,
    pub life: i32,
    /// レアリティ。欄の無い小さな見本は `None`。
    pub rarity: Option<Rarity>,
    /// `(タイプID, タイプの名前)` の並び。タイプなしは含めない。
    pub tribes: Vec<(u32, String)>,
    pub is_token: bool,
    /// ローテーションの印 [rule:deck.rotation]。弾の番号から計算しない。
    pub rotation: bool,
    /// 収録した弾。
    pub card_set_id: u32,
    /// 本体の文面。
    pub text: CardText,
    /// 進化後の文面。
    pub evo_text: Option<CardText>,
    /// その印刷のフレーバー。
    pub flavour_text: String,
    pub evo_flavour_text: Option<String>,
    pub image_hash: String,
    pub evo_image_hash: Option<String>,
    /// 別の見た目（エクスチェンジ・コラボのスタイル）。
    pub styles: Vec<ImportedStyle>,
    /// 紐づいた【信仰】の文面。
    pub faith_text: Option<CardText>,
    /// 紐づいた【信仰】を持つカード定義のID。
    pub faith_link: Option<u32>,
    /// 【アクセラレート】のスペルと【結晶】のアミュレットのID。
    pub alt_forms: Vec<u32>,
    /// 本体・進化後・【信仰】の文面のフィンガープリント。
    /// 取得の側が記法つきの文面から作る。
    /// 再録と原書の文面の一致と、公式の文面の変更を見る。
    pub text_fingerprint: u64,
}

/// 取り込むスタイル。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportedStyle {
    pub name: String,
    pub image_hash: String,
    pub evo_image_hash: Option<String>,
    /// スタイルのフレーバー。
    pub flavour_text: String,
}
