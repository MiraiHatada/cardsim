//! 取得物（`fetched/`）の形を知る crate。
//! 取得した `cards.json` の欄と効果文の記法を読み、目録の境界の型（[`ImportedCatalog`]）に写す。
//!
//! ファイルは読まない（バイト列を受ける）。
//! 取る形（エンドポイントの応答と辞書の印）は `cardsim-fetch` が知り、`fetched/` の中の言語ごとに変わる名前はこの crate が持つ。
//! 変換は [`convert`]、`.bin` の同一性のキーは [`CONVERT_VERSION`] と [`source_key`]。

#![no_std]

extern crate alloc;

mod paths;
mod raw;
mod text;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use cardsim_core::{CardId, Rarity};
use cardsim_data::{ImportedCard, ImportedCatalog, ImportedStyle};

pub use paths::{FAQ_FILE, IMAGES_DIR, cards_file, details_dir, history_dir, terms_file};
pub use text::{card_text, fingerprint, markup, strip_color_tags, strip_tags, unknown_tags};

/// 変換の版。
/// 同じ取得物から作る `ImportedCatalog` が変わる変更（欄の読み方・文面の変換・検査）で上げる。
/// `.bin` の同一性のキーに混ぜるので、上げれば古い `.bin` は作り直す。
pub const CONVERT_VERSION: u32 = 1;

/// `.bin` の同一性のキー：変換の版 `convert_version` と取得物のバイト列のフィンガープリント。
pub fn source_key(convert_version: u32, cards_json: &[u8]) -> u64 {
    cardsim_data::checksum_parts(&[&convert_version.to_le_bytes(), cards_json])
}

/// 変換の報告：目録を止めずに知らせること。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConvertReport {
    /// 未知の文面のタグと使用カード。
    /// カードID順で、カードごとのタグは文面の出現順。
    /// タグは表示の記法なので変換を続ける（カードの処理はスクリプトが定義する）。
    /// 取得済みデータに未知のタグが無いことはテストが確かめる。
    pub unknown_markup: Vec<(CardId, String)>,
}

/// 取得した `cards.json` を目録の境界の型に変換する。
pub fn convert(cards_json: &[u8]) -> Result<(ImportedCatalog, ConvertReport), ConvertError> {
    let (fetched_at, records) = raw::parse(cards_json)?;
    let mut report = ConvertReport::default();
    let mut cards = Vec::with_capacity(records.len());
    for r in records {
        // 欄の無いカード（小さな見本）は rarity を持たない。
        // 知らない番号は変換を止め、そのカードを示す。
        let rarity = match r.rarity {
            None => None,
            Some(n) => Some(Rarity::from_number(n).ok_or_else(|| {
                ConvertError::Invalid(format!(
                    "card {}: unknown rarity {n} (want 1-4: bronze, silver, gold, legend)",
                    r.id
                ))
            })?),
        };
        // 原書の行が見せる文面すべて（本体・進化後・【信仰】）のタグ。
        // 落とさずに報告する。
        // 再録の文面は原書との一致を目録が確かめる。
        if r.base_card_id == r.id {
            let mut tags: Vec<String> = Vec::new();
            for markup in [
                Some(r.skill_text.as_str()),
                r.evo_skill_text.as_deref(),
                r.faith_text.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                for tag in text::unknown_tags(markup) {
                    if !tags.contains(&tag) {
                        tags.push(tag);
                    }
                }
            }
            let id = CardId::new(r.id);
            report
                .unknown_markup
                .extend(tags.into_iter().map(|tag| (id, tag)));
        }
        let text_fingerprint = card_text_fingerprint(&r);
        let id = r.id;
        // 効果文は目録の型に、フレーバーは記法の無い文にする。型が表せない形はそのカードを示して止める。
        let text_of = |markup: &str| {
            text::card_text(markup)
                .map_err(|why| ConvertError::Invalid(format!("card {id}: {why}")))
        };
        let plain_of = |markup: &str| text_of(markup).map(|text| text.display());
        cards.push(ImportedCard {
            id: r.id,
            base_card_id: r.base_card_id,
            name: r.name,
            class: r.class,
            kind: r.kind,
            cost: r.cost,
            atk: r.atk,
            life: r.life,
            rarity,
            tribes: r.tribes,
            is_token: r.is_token,
            rotation: r.rotation,
            card_set_id: r.card_set_id,
            text: text_of(&r.skill_text)?,
            evo_text: r.evo_skill_text.as_deref().map(text_of).transpose()?,
            flavour_text: plain_of(&r.flavour_text)?,
            evo_flavour_text: r.evo_flavour_text.as_deref().map(plain_of).transpose()?,
            image_hash: r.image_hash,
            evo_image_hash: r.evo_image_hash,
            styles: r
                .styles
                .into_iter()
                .map(|(name, image_hash, evo_image_hash, flavour)| {
                    Ok(ImportedStyle {
                        name,
                        image_hash,
                        evo_image_hash,
                        flavour_text: plain_of(&flavour)?,
                    })
                })
                .collect::<Result<_, ConvertError>>()?,
            faith_text: r.faith_text.as_deref().map(text_of).transpose()?,
            faith_link: r.faith_link,
            alt_forms: r.alt_forms,
            text_fingerprint,
        });
    }
    // JSONのマップの順に依らず報告できるよう、カードID順に並べる（同じカードの中の順は保つ）。
    report.unknown_markup.sort_by_key(|(id, _)| *id);
    Ok((ImportedCatalog { fetched_at, cards }, report))
}

/// 文面（本体・進化後・【信仰】）のフィンガープリント。記法つきの文面から作る。
fn card_text_fingerprint(record: &raw::CardRecord) -> u64 {
    let mut both = record.skill_text.clone();
    if let Some(evo) = &record.evo_skill_text {
        both.push_str(evo);
    }
    if let Some(faith) = &record.faith_text {
        both.push_str(faith);
    }
    fingerprint(&both)
}

/// 取得物の変換のエラー。I/Oの場合を持たない。
#[derive(Debug)]
pub enum ConvertError {
    /// `cards.json` をJSONとして読めない。
    Json(serde_json::Error),
    /// 取得物の中身が変換の前提に合わない。
    Invalid(String),
}

impl core::fmt::Display for ConvertError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Json(err) => write!(f, "JSON error: {err}"),
            Self::Invalid(msg) => write!(f, "invalid card data: {msg}"),
        }
    }
}

impl core::error::Error for ConvertError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Json(err) => Some(err),
            Self::Invalid(_) => None,
        }
    }
}

impl From<serde_json::Error> for ConvertError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}
