//! 目録の `.bin`：取り込んだ目録を外部の依存なしの独自のバイナリのバイト列にし、バイト列から読む。
//! ファイルの読み書きは呼び手がする。
//!
//! 形：印（8バイト）・形式の版（`u32`）・元の取得物のフィンガープリント（`u64`）・本体の長さ（`u64`）・本体のチェックサム（`u64`）・本体。
//! 整数はリトルエンディアン、文字列は長さ（`u32`）つきのUTF-8、`Option` は1バイトの有無の後に値、並びは個数（`u32`）の後に要素。
//! 読みは、印・版・長さ・チェックサムのどれかが合わなければ明示のエラーにする。
//! 黙って空や既定の値にしない。

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_core::{CardKind, Class, Rarity};

use crate::import::{ImportedCard, ImportedCatalog, ImportedStyle};
use crate::text::{CardText, TextLine, TextScope, TextSection};

/// ファイルの先頭の印。
const MAGIC: [u8; 8] = *b"CSCATLG\0";

/// 形式の版。並び・欄・符号を変えたら上げる。
pub const CATALOG_FORMAT_VERSION: u32 = 2;

/// 印・版・フィンガープリント・長さ・チェックサムの長さ。
const HEADER_LEN: usize = 8 + 4 + 8 + 8 + 8;

/// 読んだ `.bin`：元の取得物のフィンガープリントと目録。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredCatalog {
    /// 書いたときの元の取得物のフィンガープリント。呼び手が今の取得物と比べる。
    pub source_fingerprint: u64,
    pub catalog: ImportedCatalog,
}

/// `.bin` を読めない理由と、書けない理由（`TooLong`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogFileError {
    /// 先頭の印が違う（目録の `.bin` ではない）。
    NotACatalog,
    /// 形式の版が違う。
    Version { found: u32, want: u32 },
    /// 途中で切れている。
    Truncated { len: usize, want: usize },
    /// 中身が壊れている（チェックサムの不一致・余りのバイト・読めない値）。
    Corrupt(String),
    /// 並びの個数が `u32` に収まらない。
    TooLong { len: usize },
}

impl core::fmt::Display for CatalogFileError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotACatalog => write!(f, "not a card catalog file"),
            Self::Version { found, want } => {
                write!(f, "card catalog format version {found}, want {want}")
            }
            Self::Truncated { len, want } => {
                write!(
                    f,
                    "card catalog file is truncated: {len} bytes, want {want}"
                )
            }
            Self::Corrupt(why) => write!(f, "card catalog file is corrupt: {why}"),
            Self::TooLong { len } => {
                write!(
                    f,
                    "card catalog list has {len} entries, which do not fit in u32"
                )
            }
        }
    }
}

impl core::error::Error for CatalogFileError {}

/// `catalog` を `.bin` のバイト列にする。`source_fingerprint` は元の取得物のフィンガープリント。
pub fn encode_catalog(
    source_fingerprint: u64,
    catalog: &ImportedCatalog,
) -> Result<Vec<u8>, CatalogFileError> {
    let mut body = Vec::new();
    put_option_str(&mut body, catalog.fetched_at.as_deref());
    put_len(&mut body, catalog.cards.len())?;
    for card in &catalog.cards {
        put_card(&mut body, card)?;
    }
    let mut out = Vec::with_capacity(HEADER_LEN + body.len());
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&CATALOG_FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&source_fingerprint.to_le_bytes());
    out.extend_from_slice(&(body.len() as u64).to_le_bytes());
    out.extend_from_slice(&checksum(&body).to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// `.bin` のバイト列を読む。
pub fn read_catalog(bytes: &[u8]) -> Result<StoredCatalog, CatalogFileError> {
    // 版の違いを切れより先に報告できるよう、印と版は欄ごとに確かめる。
    if bytes.len() < MAGIC.len() {
        return Err(CatalogFileError::Truncated {
            len: bytes.len(),
            want: HEADER_LEN,
        });
    }
    if bytes[..MAGIC.len()] != MAGIC {
        return Err(CatalogFileError::NotACatalog);
    }
    if bytes.len() < MAGIC.len() + 4 {
        return Err(CatalogFileError::Truncated {
            len: bytes.len(),
            want: HEADER_LEN,
        });
    }
    let version = u32::from_le_bytes(bytes[8..12].try_into().expect("4 bytes"));
    if version != CATALOG_FORMAT_VERSION {
        return Err(CatalogFileError::Version {
            found: version,
            want: CATALOG_FORMAT_VERSION,
        });
    }
    if bytes.len() < HEADER_LEN {
        return Err(CatalogFileError::Truncated {
            len: bytes.len(),
            want: HEADER_LEN,
        });
    }
    let source_fingerprint = u64::from_le_bytes(bytes[12..20].try_into().expect("8 bytes"));
    let body_len = u64::from_le_bytes(bytes[20..28].try_into().expect("8 bytes"));
    let sum = u64::from_le_bytes(bytes[28..36].try_into().expect("8 bytes"));
    let body = &bytes[HEADER_LEN..];
    let want = usize::try_from(body_len)
        .ok()
        .and_then(|len| len.checked_add(HEADER_LEN))
        .ok_or_else(|| CatalogFileError::Corrupt(format!("body length {body_len}")))?;
    if bytes.len() < want {
        return Err(CatalogFileError::Truncated {
            len: bytes.len(),
            want,
        });
    }
    if bytes.len() > want {
        return Err(CatalogFileError::Corrupt(format!(
            "{} bytes after the body",
            bytes.len() - want
        )));
    }
    if checksum(body) != sum {
        return Err(CatalogFileError::Corrupt("checksum mismatch".to_string()));
    }
    let mut reader = Reader { rest: body };
    let fetched_at = reader.option_str()?;
    let count = reader.len()?;
    let mut cards = Vec::with_capacity(count.min(body.len()));
    for _ in 0..count {
        cards.push(reader.card()?);
    }
    if !reader.rest.is_empty() {
        return Err(CatalogFileError::Corrupt(format!(
            "{} bytes after the last card",
            reader.rest.len()
        )));
    }
    Ok(StoredCatalog {
        source_fingerprint,
        catalog: ImportedCatalog { fetched_at, cards },
    })
}

/// バイト列の64ビット FNV-1a。`.bin` の本体の壊れを見る。
pub fn checksum(bytes: &[u8]) -> u64 {
    checksum_parts(&[bytes])
}

/// 続けて並べたバイト列の64ビット FNV-1a。元の取得物の同一性のキー（変換の版と取得物）に使う。
pub fn checksum_parts(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in parts.iter().flat_map(|part| part.iter()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn put_card(out: &mut Vec<u8>, card: &ImportedCard) -> Result<(), CatalogFileError> {
    out.extend_from_slice(&card.id.to_le_bytes());
    out.extend_from_slice(&card.base_card_id.to_le_bytes());
    put_str(out, &card.name);
    out.push(class_tag(card.class));
    out.push(kind_tag(card.kind));
    out.push(card.cost);
    out.extend_from_slice(&card.atk.to_le_bytes());
    out.extend_from_slice(&card.life.to_le_bytes());
    out.push(card.rarity.map_or(0, rarity_tag));
    put_len(out, card.tribes.len())?;
    for (id, name) in &card.tribes {
        out.extend_from_slice(&id.to_le_bytes());
        put_str(out, name);
    }
    out.push(u8::from(card.is_token));
    out.push(u8::from(card.rotation));
    out.extend_from_slice(&card.card_set_id.to_le_bytes());
    put_text(out, &card.text)?;
    put_option_text(out, card.evo_text.as_ref())?;
    put_str(out, &card.flavour_text);
    put_option_str(out, card.evo_flavour_text.as_deref());
    put_str(out, &card.image_hash);
    put_option_str(out, card.evo_image_hash.as_deref());
    put_len(out, card.styles.len())?;
    for style in &card.styles {
        put_str(out, &style.name);
        put_str(out, &style.image_hash);
        put_option_str(out, style.evo_image_hash.as_deref());
        put_str(out, &style.flavour_text);
    }
    put_option_text(out, card.faith_text.as_ref())?;
    match card.faith_link {
        Some(id) => {
            out.push(1);
            out.extend_from_slice(&id.to_le_bytes());
        }
        None => out.push(0),
    }
    put_len(out, card.alt_forms.len())?;
    for id in &card.alt_forms {
        out.extend_from_slice(&id.to_le_bytes());
    }
    out.extend_from_slice(&card.text_fingerprint.to_le_bytes());
    Ok(())
}

/// 文面：段の数、段ごとに行の数、行ごとに文・働く形・選択肢の番号。
fn put_text(out: &mut Vec<u8>, text: &CardText) -> Result<(), CatalogFileError> {
    put_len(out, text.sections.len())?;
    for section in &text.sections {
        put_len(out, section.lines.len())?;
        for line in &section.lines {
            put_str(out, &line.text);
            out.push(scope_tag(line.scope));
            match line.option {
                Some(n) => {
                    out.push(1);
                    out.push(n);
                }
                None => out.push(0),
            }
        }
    }
    Ok(())
}

fn put_option_text(out: &mut Vec<u8>, text: Option<&CardText>) -> Result<(), CatalogFileError> {
    match text {
        Some(text) => {
            out.push(1);
            put_text(out, text)
        }
        None => {
            out.push(0);
            Ok(())
        }
    }
}

fn put_len(out: &mut Vec<u8>, len: usize) -> Result<(), CatalogFileError> {
    let len = u32::try_from(len).map_err(|_| CatalogFileError::TooLong { len })?;
    out.extend_from_slice(&len.to_le_bytes());
    Ok(())
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    // 文字列はどれも `u32` の長さに収まる（カードの文面・名前・絵のキー）。
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn put_option_str(out: &mut Vec<u8>, s: Option<&str>) {
    match s {
        Some(s) => {
            out.push(1);
            put_str(out, s);
        }
        None => out.push(0),
    }
}

// 列挙の符号はこの形式のもの。サイトの番号とは別に決め、変えたら版を上げる。

fn class_tag(class: Class) -> u8 {
    match class {
        Class::Neutral => 0,
        Class::Forest => 1,
        Class::Sword => 2,
        Class::Rune => 3,
        Class::Dragon => 4,
        Class::Abyss => 5,
        Class::Haven => 6,
        Class::Portal => 7,
    }
}

fn class_of(tag: u8) -> Option<Class> {
    Some(match tag {
        0 => Class::Neutral,
        1 => Class::Forest,
        2 => Class::Sword,
        3 => Class::Rune,
        4 => Class::Dragon,
        5 => Class::Abyss,
        6 => Class::Haven,
        7 => Class::Portal,
        _ => return None,
    })
}

fn kind_tag(kind: CardKind) -> u8 {
    match kind {
        CardKind::Follower => 0,
        CardKind::Spell => 1,
        CardKind::Amulet => 2,
        CardKind::Crest => 3,
    }
}

fn kind_of(tag: u8) -> Option<CardKind> {
    Some(match tag {
        0 => CardKind::Follower,
        1 => CardKind::Spell,
        2 => CardKind::Amulet,
        3 => CardKind::Crest,
        _ => return None,
    })
}

fn scope_tag(scope: TextScope) -> u8 {
    match scope {
        TextScope::Always => 0,
        TextScope::Evolved => 1,
        TextScope::SuperEvolved => 2,
    }
}

fn scope_of(tag: u8) -> Option<TextScope> {
    Some(match tag {
        0 => TextScope::Always,
        1 => TextScope::Evolved,
        2 => TextScope::SuperEvolved,
        _ => return None,
    })
}

/// 0は「無し」に使う。
fn rarity_tag(rarity: Rarity) -> u8 {
    match rarity {
        Rarity::Bronze => 1,
        Rarity::Silver => 2,
        Rarity::Gold => 3,
        Rarity::Legend => 4,
    }
}

fn rarity_of(tag: u8) -> Option<Option<Rarity>> {
    Some(match tag {
        0 => None,
        1 => Some(Rarity::Bronze),
        2 => Some(Rarity::Silver),
        3 => Some(Rarity::Gold),
        4 => Some(Rarity::Legend),
        _ => return None,
    })
}

/// 本体を前から読む。チェックサムが合った後でも、値の範囲は確かめる。
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], CatalogFileError> {
        if self.rest.len() < n {
            return Err(CatalogFileError::Corrupt(format!(
                "a field needs {n} bytes, {} left",
                self.rest.len()
            )));
        }
        let (head, rest) = self.rest.split_at(n);
        self.rest = rest;
        Ok(head)
    }

    fn u8(&mut self) -> Result<u8, CatalogFileError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, CatalogFileError> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }

    fn i32(&mut self) -> Result<i32, CatalogFileError> {
        Ok(i32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }

    fn u64(&mut self) -> Result<u64, CatalogFileError> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }

    fn bool(&mut self) -> Result<bool, CatalogFileError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(CatalogFileError::Corrupt(format!("bool byte {other}"))),
        }
    }

    fn len(&mut self) -> Result<usize, CatalogFileError> {
        Ok(self.u32()? as usize)
    }

    fn str(&mut self) -> Result<String, CatalogFileError> {
        let len = self.len()?;
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec())
            .map_err(|e| CatalogFileError::Corrupt(format!("string is not UTF-8: {e}")))
    }

    fn option_str(&mut self) -> Result<Option<String>, CatalogFileError> {
        Ok(if self.bool()? {
            Some(self.str()?)
        } else {
            None
        })
    }

    fn text(&mut self) -> Result<CardText, CatalogFileError> {
        let section_count = self.len()?;
        let mut sections = Vec::with_capacity(section_count.min(self.rest.len()));
        for _ in 0..section_count {
            let line_count = self.len()?;
            let mut lines = Vec::with_capacity(line_count.min(self.rest.len()));
            for _ in 0..line_count {
                let text = self.str()?;
                let scope_byte = self.u8()?;
                let scope = scope_of(scope_byte)
                    .ok_or_else(|| CatalogFileError::Corrupt(format!("text scope {scope_byte}")))?;
                let option = if self.bool()? { Some(self.u8()?) } else { None };
                lines.push(TextLine {
                    text,
                    scope,
                    option,
                });
            }
            sections.push(TextSection { lines });
        }
        Ok(CardText { sections })
    }

    fn option_text(&mut self) -> Result<Option<CardText>, CatalogFileError> {
        Ok(if self.bool()? {
            Some(self.text()?)
        } else {
            None
        })
    }

    fn card(&mut self) -> Result<ImportedCard, CatalogFileError> {
        let id = self.u32()?;
        let base_card_id = self.u32()?;
        let name = self.str()?;
        let class_byte = self.u8()?;
        let class = class_of(class_byte)
            .ok_or_else(|| CatalogFileError::Corrupt(format!("card {id}: class {class_byte}")))?;
        let kind_byte = self.u8()?;
        let kind = kind_of(kind_byte)
            .ok_or_else(|| CatalogFileError::Corrupt(format!("card {id}: kind {kind_byte}")))?;
        let cost = self.u8()?;
        let atk = self.i32()?;
        let life = self.i32()?;
        let rarity_byte = self.u8()?;
        let rarity = rarity_of(rarity_byte)
            .ok_or_else(|| CatalogFileError::Corrupt(format!("card {id}: rarity {rarity_byte}")))?;
        let tribe_count = self.len()?;
        let mut tribes = Vec::with_capacity(tribe_count.min(self.rest.len()));
        for _ in 0..tribe_count {
            let tribe = self.u32()?;
            tribes.push((tribe, self.str()?));
        }
        let is_token = self.bool()?;
        let rotation = self.bool()?;
        let card_set_id = self.u32()?;
        let text = self.text()?;
        let evo_text = self.option_text()?;
        let flavour_text = self.str()?;
        let evo_flavour_text = self.option_str()?;
        let image_hash = self.str()?;
        let evo_image_hash = self.option_str()?;
        let style_count = self.len()?;
        let mut styles = Vec::with_capacity(style_count.min(self.rest.len()));
        for _ in 0..style_count {
            styles.push(ImportedStyle {
                name: self.str()?,
                image_hash: self.str()?,
                evo_image_hash: self.option_str()?,
                flavour_text: self.str()?,
            });
        }
        let faith_text = self.option_text()?;
        let faith_link = if self.bool()? {
            Some(self.u32()?)
        } else {
            None
        };
        let form_count = self.len()?;
        let mut alt_forms = Vec::with_capacity(form_count.min(self.rest.len()));
        for _ in 0..form_count {
            alt_forms.push(self.u32()?);
        }
        let text_fingerprint = self.u64()?;
        Ok(ImportedCard {
            id,
            base_card_id,
            name,
            class,
            kind,
            cost,
            atk,
            life,
            rarity,
            tribes,
            is_token,
            rotation,
            card_set_id,
            text,
            evo_text,
            flavour_text,
            evo_flavour_text,
            image_hash,
            evo_image_hash,
            styles,
            faith_text,
            faith_link,
            alt_forms,
            text_fingerprint,
        })
    }
}
