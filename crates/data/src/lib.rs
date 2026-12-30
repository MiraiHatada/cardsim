//! カードの目録：取り込んだレコードから `CardCatalog` を作り、目録からカードを検索し、バイト列の `.bin` にし、そこから読む。
//!
//! サイトの形（JSONの欄と効果文の記法）は知らない。
//! 取得の crate が取得物を [`ImportedCatalog`] に変換し、[`CardCatalog::from_import`] が目録にする。
//!
//! カードの数値・クラス・種類・タイプ・文面は取得データから読む。
//! ゲームが使う値はビルドのカードIDテーブル（`cardsim-cards`）から読み、目録は名前・文面・画像と、表との突き合わせに使う。
//! 取り込む `id` は印刷（カード定義をある弾に収録したもの）を指す。
//! 印刷は `base_card_id` が指すカード定義へ寄せ、再録と原書の食い違いは取り込みで止める。
//! 能力と、カードに書かれた性質（キーワードなど）はスクリプトで定義する。
//! 文面から性質を読む照合は開発側に置く。

#![no_std]

extern crate alloc;

mod bin;
mod import;
mod lang;
mod search;
mod text;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::{CardDb, CardDef, CardId, Rarity, Tribes};

pub use bin::{
    CATALOG_FORMAT_VERSION, CatalogFileError, StoredCatalog, checksum, checksum_parts,
    encode_catalog, read_catalog,
};
pub use import::{ImportedCard, ImportedCatalog, ImportedStyle};
pub use lang::DataLang;
pub use search::{CardQuery, contains_ignoring_ascii_case};
pub use text::{CardText, TextLine, TextScope, TextSection};

/// 印刷のID（取り込む `ImportedCard::id`）。
/// 原書の印刷IDはカード定義のID（[`CardId`]）と同じ値で、再録の印刷IDは別の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PrintId(pub u32);

/// 印刷：カード定義をある弾に収録したもの。
/// 弾と絵を持つ。
/// 再録は、原書と同じカード定義を指す別の印刷。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Printing {
    pub id: PrintId,
    /// 指すカード定義（`base_card_id`）。
    pub card: CardId,
    /// 収録した弾。
    pub card_set_id: u32,
    /// この印刷の絵。
    pub image_hash: String,
    pub evo_image_hash: Option<String>,
}

/// カード定義のメタデータ。数値・文面は取得データから、絵は原書の印刷から取る。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardMeta {
    pub def: CardDef,
    pub tribes: Vec<String>,
    pub is_token: bool,
    pub rotation: bool,
    pub text: CardText,
    pub evo_text: Option<CardText>,
    /// 原書の印刷の絵。再録の絵は [`Printing`] が持つ。
    pub image_hash: String,
    pub evo_image_hash: Option<String>,
    /// 本体・進化後・【信仰】の記法つきの文面のフィンガープリント。取得の側が作る。文面の変更を見つけるため。
    pub text_fingerprint: u64,
    /// 同じカードの別の見た目（エクスチェンジ・コラボのスタイル）。名前も別。
    pub styles: Vec<CardStyle>,
    /// カードの【信仰】の文面。
    /// 信仰を持つカードは自分の信仰のもの、信仰に紐づくだけのカードは紐づいた信仰のもの。
    /// `def.faith` はカードのスクリプトが持ち、紐づけは `def.faith_link` が持つ。
    pub faith_text: Option<CardText>,
}

/// カードの別の見た目。ゲームでは独自の名前と絵で表示する。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardStyle {
    pub name: String,
    pub image_hash: String,
    pub evo_image_hash: Option<String>,
}

/// 印刷のフレーバー（カードに印刷された物語の文）。
///
/// 効果文とは別の欄。`CardMeta` の構造体リテラルに指定を必須にしないため、別のマップに持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlavourTexts {
    /// 本体のフレーバー（記法の無い文）。
    pub text: String,
    /// 進化後のフレーバー。
    pub evo_text: Option<String>,
    /// スタイルのフレーバー。その印刷のスタイルと同じ並び。
    pub styles: Vec<String>,
}

/// [`CardId`] で引く、読み込んだカードのカタログ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardCatalog {
    /// カード定義ごとに1つ。再録の印刷は含まない。
    cards: BTreeMap<CardId, CardMeta>,
    /// 印刷IDで引く印刷（原書の印刷と再録の両方）。
    printings: BTreeMap<PrintId, Printing>,
    /// カード定義の印刷のID。`PrintId` の昇順。
    printings_by_card: BTreeMap<CardId, Vec<PrintId>>,
    /// カードごとのレアリティ。
    /// `CardMeta` の構造体リテラルにレアリティの指定を必須にしないため、別のマップに保持する。
    rarities: BTreeMap<CardId, Rarity>,
    /// 印刷ごとのフレーバー。
    flavours: BTreeMap<PrintId, FlavourTexts>,
    /// 取得した時刻（取得物の記録のまま）。
    fetched_at: Option<String>,
}

impl CardMeta {
    /// 【モード】の選択肢「（1）…」「（2）…」の文面。詳細は [`CardText::mode_options`]。
    pub fn mode_options(&self, evolving: bool) -> Vec<String> {
        self.text.mode_options(evolving)
    }
}

impl CardCatalog {
    /// 取り込んだレコードから目録を作る。
    /// 印刷IDの重なり、再録が原書を1段で指さないこと、再録と原書の食い違いはエラーにする。
    pub fn from_import(imported: ImportedCatalog) -> Result<Self, CatalogError> {
        let mut by_id: BTreeMap<u32, ImportedCard> = BTreeMap::new();
        for record in imported.cards {
            let id = record.id;
            if by_id.insert(id, record).is_some() {
                return Err(CatalogError::Invalid(format!(
                    "card {id} appears twice in the data"
                )));
            }
        }
        // 再録は原書を1段だけ指す。数値・文面などが食い違えば、黙って片方を採らずに止める。
        for record in by_id.values() {
            if record.base_card_id == record.id {
                continue;
            }
            let Some(original) = by_id.get(&record.base_card_id) else {
                return Err(CatalogError::Invalid(format!(
                    "card {}: base_card_id {} is not in the data",
                    record.id, record.base_card_id
                )));
            };
            if original.base_card_id != original.id {
                return Err(CatalogError::Invalid(format!(
                    "card {}: base_card_id {} is a reprint of card {}; point at the original",
                    record.id, original.id, original.base_card_id
                )));
            }
            check_printing(record, original)?;
        }

        let mut cards = BTreeMap::new();
        let mut printings = BTreeMap::new();
        let mut printings_by_card: BTreeMap<CardId, Vec<PrintId>> = BTreeMap::new();
        let mut rarities = BTreeMap::new();
        let mut flavours = BTreeMap::new();
        for r in by_id.into_values() {
            let id = CardId::new(r.id);
            let card = CardId::new(r.base_card_id);
            printings.insert(
                PrintId(r.id),
                Printing {
                    id: PrintId(r.id),
                    card,
                    card_set_id: r.card_set_id,
                    image_hash: r.image_hash.clone(),
                    evo_image_hash: r.evo_image_hash.clone(),
                },
            );
            // フレーバーは印刷の欄（同じカード定義でも再録は別の文面を持つ）。
            flavours.insert(
                PrintId(r.id),
                FlavourTexts {
                    text: r.flavour_text.clone(),
                    evo_text: r.evo_flavour_text.clone(),
                    styles: r
                        .styles
                        .iter()
                        .map(|style| style.flavour_text.clone())
                        .collect(),
                },
            );
            printings_by_card
                .entry(card)
                .or_default()
                .push(PrintId(r.id));
            // カード定義は原書の行から1つだけ作る。再録の行は印刷としてだけ残す。
            if r.base_card_id != r.id {
                continue;
            }
            // 欄の無いカード（小さな見本）は rarity を持たない。
            if let Some(rarity) = r.rarity {
                rarities.insert(id, rarity);
            }
            let tribe_bits = r
                .tribes
                .iter()
                .fold(Tribes::NONE, |acc, &(t, _)| acc.union(Tribes::from_id(t)));
            let def = CardDef {
                id,
                name: r.name,
                class: r.class,
                kind: r.kind,
                cost: r.cost,
                atk: r.atk,
                life: r.life,
                tribes: tribe_bits,
                alt_forms: r.alt_forms.iter().map(|&f| CardId::new(f)).collect(),
                faith_link: r.faith_link.map(CardId::new),
                ..Default::default()
            };
            let meta = CardMeta {
                def,
                tribes: r.tribes.into_iter().map(|(_, name)| name).collect(),
                is_token: r.is_token,
                rotation: r.rotation,
                text: r.text,
                evo_text: r.evo_text,
                image_hash: r.image_hash,
                evo_image_hash: r.evo_image_hash,
                text_fingerprint: r.text_fingerprint,
                styles: r
                    .styles
                    .into_iter()
                    .map(|style| CardStyle {
                        name: style.name,
                        image_hash: style.image_hash,
                        evo_image_hash: style.evo_image_hash,
                    })
                    .collect(),
                faith_text: r.faith_text,
            };
            cards.insert(id, meta);
        }
        Ok(Self {
            cards,
            printings,
            printings_by_card,
            rarities,
            flavours,
            fetched_at: imported.fetched_at,
        })
    }

    /// 取得データを経由しないカタログ。
    /// どのカードも印刷を1つ、`card_set_id` の弾に持つ。
    /// 再録・レアリティ・フレーバーは持たない。
    /// カードIDが重なればエラーにする。
    pub fn from_metas(
        card_set_id: u32,
        metas: impl IntoIterator<Item = CardMeta>,
    ) -> Result<Self, CatalogError> {
        let mut catalog = Self::default();
        for meta in metas {
            let card = meta.def.id;
            let print = PrintId(card.raw());
            catalog.printings.insert(
                print,
                Printing {
                    id: print,
                    card,
                    card_set_id,
                    image_hash: meta.image_hash.clone(),
                    evo_image_hash: meta.evo_image_hash.clone(),
                },
            );
            catalog.printings_by_card.insert(card, vec![print]);
            if catalog.cards.insert(card, meta).is_some() {
                return Err(CatalogError::Invalid(format!(
                    "card {} appears twice in the data",
                    card.raw()
                )));
            }
        }
        Ok(catalog)
    }

    pub fn get(&self, id: CardId) -> Option<&CardMeta> {
        self.cards.get(&id)
    }

    /// 目録の名前を `db` のカードに上書きし、カードIDテーブルに無い自作のカードを足す。
    ///
    /// 名前だけを目録から入れる。
    /// 目録に無いカードの名前は `card-<id>` のまま。
    /// 公式の8桁のIDはカードIDテーブルだけが正で、目録にしか無いカードは入れない。
    /// 公式の形でないID（自作のカードなど）が `db` に無ければ、目録の値で入れる。
    pub fn overlay(&self, db: &mut CardDb) {
        for meta in self.iter() {
            match db.get_mut(meta.def.id) {
                Some(def) => def.name.clone_from(&meta.def.name),
                None if meta.def.id.code().is_none() => db.insert(meta.def.clone()),
                None => {}
            }
        }
    }

    /// 印刷のフレーバー（本体・進化後・スタイル）。データに無ければ `None`。
    ///
    /// 同じカード定義でも印刷ごとにフレーバーが違うので、印刷のIDで引く。
    pub fn flavour_texts(&self, printing: PrintId) -> Option<&FlavourTexts> {
        self.flavours.get(&printing)
    }

    /// カードのレアリティ。データに無ければ `None`。
    pub fn rarity(&self, id: CardId) -> Option<Rarity> {
        self.rarities.get(&id).copied()
    }

    /// rarity を持つカードすべてと、その rarity。カードIDの順。eye は枠の色で候補を絞る。
    pub fn iter_with_rarity(&self) -> impl Iterator<Item = (&CardMeta, Rarity)> {
        self.cards
            .values()
            .filter_map(|m| self.rarities.get(&m.def.id).map(|&r| (m, r)))
    }

    /// 取得した時刻（取得物の記録のまま）。記録の見出しと目の索引に使う。無ければ None。
    pub fn fetched_at(&self) -> Option<&str> {
        self.fetched_at.as_deref()
    }

    pub fn find_by_name(&self, name: &str) -> Vec<&CardMeta> {
        self.cards.values().filter(|m| m.def.name == name).collect()
    }

    /// 印刷IDで印刷を引く。
    pub fn printing(&self, id: PrintId) -> Option<&Printing> {
        self.printings.get(&id)
    }

    /// カード定義の印刷のID（自身の印刷を含む）。`PrintId` の昇順。
    pub fn printings_of(&self, card: CardId) -> &[PrintId] {
        self.printings_by_card
            .get(&card)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// 印刷IDが指すカード定義のID。外から来る印刷IDを変換するときに使う。
    pub fn card_of(&self, id: PrintId) -> Option<CardId> {
        self.printings.get(&id).map(|printing| printing.card)
    }

    /// `card` のいずれかの印刷が `card_set_id` の弾に属するか。
    pub fn is_printed_in(&self, card: CardId, card_set_id: u32) -> bool {
        self.printings_of(card).iter().any(|&id| {
            self.printing(id)
                .is_some_and(|printing| printing.card_set_id == card_set_id)
        })
    }

    /// 外から来たカードIDをカード定義のIDに直す。
    ///
    /// カード定義のIDはそのまま返す。印刷IDは原書の定義を示すエラーにする（黙って寄せない）。
    pub fn card_definition(&self, id: u32) -> Result<CardId, String> {
        let card = CardId::new(id);
        if self.cards.contains_key(&card) {
            return Ok(card);
        }
        match self.card_of(PrintId(id)) {
            Some(original) => Err(format!(
                "card {id} is a printing of card {}; use the card definition id",
                original.raw()
            )),
            None => Err(format!("card {id} is not in the card data")),
        }
    }

    /// 弾 `n` に属するデッキ用のカードID。0はベーシック。
    ///
    /// トークンとクレストは除く。
    /// 弾の番号は `card_set_id` の下2桁。
    /// いずれかの印刷がその弾に属するカード定義を1回だけ数える。
    pub fn card_set(&self, n: u8) -> BTreeSet<CardId> {
        self.cards
            .values()
            .filter(|meta| {
                !meta.is_token
                    && self.printings_of(meta.def.id).iter().any(|&id| {
                        self.printing(id)
                            .is_some_and(|printing| (printing.card_set_id % 100) as u8 == n)
                    })
            })
            .map(|meta| meta.def.id)
            .collect()
    }

    /// `card_sets` で指定した弾のカードIDの和集合 [rule:deck.rotation]。
    pub fn card_sets(&self, card_sets: &[u8]) -> BTreeSet<CardId> {
        card_sets.iter().flat_map(|&n| self.card_set(n)).collect()
    }

    /// 読み込んだデータの最大の弾の番号。対象カードが無ければ0。
    pub fn latest_card_set(&self) -> u8 {
        self.cards
            .values()
            .filter(|meta| !meta.is_token)
            .flat_map(|meta| self.printings_of(meta.def.id))
            .filter_map(|&id| self.printing(id))
            .map(|printing| (printing.card_set_id % 100) as u8)
            .max()
            .unwrap_or(0)
    }

    pub fn iter(&self) -> impl Iterator<Item = &CardMeta> {
        self.cards.values()
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
}

impl<'a> IntoIterator for &'a CardCatalog {
    type Item = &'a CardMeta;
    type IntoIter = alloc::collections::btree_map::Values<'a, CardId, CardMeta>;

    fn into_iter(self) -> Self::IntoIter {
        self.cards.values()
    }
}

/// 再録と原書の数値・クラス・カードの種類・タイプ・レアリティ・ローテーションの印・文面が一致するか。
/// カード定義を1つに保つため、食い違いは黙って片方を採らずに止める。
fn check_printing(reprint: &ImportedCard, original: &ImportedCard) -> Result<(), CatalogError> {
    let id = reprint.id;
    let base = original.id;
    let mismatch = |field: &str, found: String, want: String| {
        CatalogError::Invalid(format!(
            "card {id}: {field} {found} differs from its original card {base} ({want})"
        ))
    };
    if reprint.cost != original.cost {
        return Err(mismatch(
            "cost",
            reprint.cost.to_string(),
            original.cost.to_string(),
        ));
    }
    if reprint.atk != original.atk {
        return Err(mismatch(
            "attack",
            reprint.atk.to_string(),
            original.atk.to_string(),
        ));
    }
    if reprint.life != original.life {
        return Err(mismatch(
            "life",
            reprint.life.to_string(),
            original.life.to_string(),
        ));
    }
    if reprint.class != original.class {
        return Err(mismatch(
            "class",
            format!("{:?}", reprint.class),
            format!("{:?}", original.class),
        ));
    }
    if reprint.kind != original.kind {
        return Err(mismatch(
            "card kind",
            format!("{:?}", reprint.kind),
            format!("{:?}", original.kind),
        ));
    }
    if reprint.tribes != original.tribes {
        return Err(mismatch(
            "tribes",
            format!("{:?}", reprint.tribes),
            format!("{:?}", original.tribes),
        ));
    }
    if reprint.rarity != original.rarity {
        return Err(mismatch(
            "rarity",
            format!("{:?}", reprint.rarity),
            format!("{:?}", original.rarity),
        ));
    }
    if reprint.rotation != original.rotation {
        return Err(mismatch(
            "rotation",
            reprint.rotation.to_string(),
            original.rotation.to_string(),
        ));
    }
    let found = reprint.text_fingerprint;
    let want = original.text_fingerprint;
    if found != want {
        return Err(mismatch(
            "text fingerprint",
            format!("{found:016x}"),
            format!("{want:016x}"),
        ));
    }
    Ok(())
}

/// 取り込んだレコードが目録にならない理由。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogError {
    Invalid(String),
}

impl core::fmt::Display for CatalogError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Invalid(msg) => write!(f, "invalid card data: {msg}"),
        }
    }
}

impl core::error::Error for CatalogError {}
