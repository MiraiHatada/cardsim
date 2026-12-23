//! 取得したカードJSONを正規化したレコードに変換する。
//!
//! 公式サイトの欄名と数値の符号はこのモジュールで解釈する。
//! 効果文の記法は `text.rs` で解釈する。

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_core::{CardId, CardKind, Class, Tribes};
use serde::Deserialize;

use crate::ConvertError;

/// サイトのJSON構造から読んだカードのレコード。
/// 文面は記法つきのまま、レアリティはサイトの番号のまま。
/// 境界の型（`ImportedCard`）への変換は `convert` がする。
pub(crate) struct CardRecord {
    pub id: u32,
    /// この印刷が指すカード定義のID（`base_card_id`）。
    /// 自身の印刷なら `id`。
    /// 別の印刷を指す場合は、その印刷の元の定義を指す（2段にはならない）。
    pub base_card_id: u32,
    pub name: String,
    pub class: Class,
    pub kind: CardKind,
    pub cost: u8,
    pub atk: i32,
    pub life: i32,
    /// `common.rarity` のサイトの番号（1＝ブロンズ … 4＝レジェンド）。
    /// eye は枠の色からこの段を読み、番号とレアリティの対応は `Rarity` が持つ。
    /// `rarity` の欄が無ければ `None`。
    /// 手で書いたテストのデータやモックサイトの古い形も読めるよう、必須にはしない。
    pub rarity: Option<u32>,
    /// `(type_id, type_name)` の並び。タイプID0（タイプなし）は含めない。
    pub tribes: Vec<(u32, String)>,
    pub is_token: bool,
    /// 公式データのローテーションの印（`is_include_rotation`）。
    /// 弾の番号から計算せず、この印で決める [rule:deck.rotation]。
    /// 再録も同じ印を持ち、読み込みの検査が一致を確かめる。
    pub rotation: bool,
    pub card_set_id: u32,
    pub skill_text: String,
    pub evo_skill_text: Option<String>,
    /// `common.flavour_text`：その印刷のカードに印刷されたフレーバー。
    pub flavour_text: String,
    /// 進化後のフレーバー（`evo.flavour_text`）。
    pub evo_flavour_text: Option<String>,
    pub image_hash: String,
    pub evo_image_hash: Option<String>,
    /// スタイルの `(name, image_hash, evolved_image_hash, flavour_text)` の並び。
    pub styles: Vec<(String, String, Option<String>, String)>,
    /// カードの【信仰】の文面（`specific_effect_card_info` の type 4。クレストと同じキー）。
    pub faith_text: Option<String>,
    /// このカードに紐づく【信仰】を持つカードのID（データの `specific_effect_card_ids`）。
    pub faith_link: Option<u32>,
    /// カードの【アクセラレート】のスペルと【結晶】のアミュレットのID（それぞれ別のレコード）。
    pub alt_forms: Vec<u32>,
}

/// 取得したJSONを読み、取得の時刻（`fetched_at`）とレコードを返す。
pub(crate) fn parse(cards_json: &[u8]) -> Result<(Option<String>, Vec<CardRecord>), ConvertError> {
    let mut root: RawRoot = serde_json::from_slice(cards_json)?;
    let mut out = Vec::with_capacity(root.card_details.len());
    // 【信仰】: `specific_effect_type` が4の項目。
    // キーはクレストと同じく親のカードIDの末尾を替えたもの（10624120 → 10624122）。
    // どのカードがその信仰に紐づくかは、カードごとの `cards.<id>.specific_effect_card_ids` がこの項目を指すことで決まる。
    // 例えば(card:90034330) は(card:10634120) の信仰。
    // 文面は、紐づくカードそれぞれに付ける。
    let mut faith_entries: BTreeMap<u32, FaithEntry> = BTreeMap::new();
    for (key, s) in &root.specific_effect_card_info {
        if s.specific_effect_type != FAITH_TYPE {
            continue;
        }
        if root.card_details.contains_key(key) {
            return Err(unexpected_record(key, "faith"));
        }
        let id: u32 = key
            .parse()
            .map_err(|_| ConvertError::Invalid(format!("faith id {key} is not a number")))?;
        faith_entries.insert(
            id,
            FaithEntry {
                owner: parent_of(key, id)?,
                text: s.skill_text.clone(),
            },
        );
    }
    // カードが指す信仰の項目。1枚が2つの信仰に紐づくことはない。
    let mut faith_ids: BTreeMap<u32, u32> = BTreeMap::new();
    for (key, entry) in &root.cards {
        let card: u32 = key
            .parse()
            .map_err(|_| ConvertError::Invalid(format!("cards: {key} is not a card id")))?;
        let mut found: Option<u32> = None;
        for id in &entry.specific_effect_card_ids {
            let Some(info) = root.specific_effect_card_info.get(&id.to_string()) else {
                return Err(ConvertError::Invalid(format!(
                    "cards[{card}]: specific_effect_card_ids has {id}, which is not in \
                     specific_effect_card_info"
                )));
            };
            // 信仰以外の項目（クレスト・【結晶】・【アクセラレート】）はここでは見ない。
            if info.specific_effect_type != FAITH_TYPE {
                continue;
            }
            if found.replace(*id).is_some() {
                return Err(ConvertError::Invalid(format!(
                    "cards[{card}]: specific_effect_card_ids has more than one faith"
                )));
            }
        }
        if let Some(id) = found {
            faith_ids.insert(card, id);
        }
    }
    // 紐づけの先の信仰を持つカード。再録は原書の定義に寄せる。
    let mut faiths: BTreeMap<u32, FaithLink> = BTreeMap::new();
    for (&card, &entry) in &faith_ids {
        let faith = &faith_entries[&entry];
        let owner = definition_of(&root.card_details, faith.owner).ok_or_else(|| {
            ConvertError::Invalid(format!(
                "specific_effect_card_info[{entry}]: faith parent card {} is not in the data",
                faith.owner.raw()
            ))
        })?;
        faiths.insert(
            card,
            FaithLink {
                entry,
                owner,
                text: faith.text.clone(),
            },
        );
    }
    // 信仰を持つカード自身がその信仰に紐づく。末尾から読む親とデータの紐づけが食い違えば止める。
    for (&entry, faith) in &faith_entries {
        let owner = definition_of(&root.card_details, faith.owner).ok_or_else(|| {
            ConvertError::Invalid(format!(
                "specific_effect_card_info[{entry}]: faith parent card {} is not in the data",
                faith.owner.raw()
            ))
        })?;
        if !faiths
            .get(&owner.raw())
            .is_some_and(|link| link.entry == entry)
        {
            return Err(ConvertError::Invalid(format!(
                "specific_effect_card_info[{entry}]: faith parent card {} does not list its \
                 own faith in specific_effect_card_ids",
                owner.raw()
            )));
        }
    }
    // クレスト・【結晶】のアミュレット・【アクセラレート】のスペルは `specific_effect_card_info` の項目で、`specific_effect_type` は1・2・3。
    // キーは親のカードIDの末尾を替えたもの（10144110 → 10144112）。
    // クレストはコストを持たず、他の形は自分のコストを持ち、親の名前を冠したレコードになる（「結晶：…」「アクセラレート：…」）。
    // 【結晶】と【アクセラレート】の形が `card_details` にもあれば、同じIDのレコードを1件にまとめる。
    let mut alt_forms: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut specific: Vec<(&String, &RawSpecific)> =
        root.specific_effect_card_info.iter().collect();
    // キーの順に並べる。カードの形がどの読み込みでも同じ順に並ぶように。
    specific.sort_by(|a, b| a.0.cmp(b.0));
    for (key, s) in specific {
        let (kind, prefix) = match s.specific_effect_type {
            CREST_TYPE => (CardKind::Crest, "クレスト"),
            CRYSTAL_TYPE => (CardKind::Amulet, "結晶"),
            ACCELERATE_TYPE => (CardKind::Spell, "アクセラレート"),
            // 【信仰】: 上で集め、紐づくカードに付ける。
            FAITH_TYPE => continue,
            // 未対応の形を無視すると別形態が読み落とされるため、読み込みを止めて該当項目を報告する。
            other => {
                let name = root
                    .specific_effect_type_names
                    .get(&other.to_string())
                    .map(|name| format!("「{name}」"))
                    .unwrap_or_default();
                return Err(ConvertError::Invalid(format!(
                    "specific_effect_card_info[{key}]: unknown specific_effect_type {other}{name} \
                     (skill_text: {})",
                    head(&s.skill_text)
                )));
            }
        };
        let id: u32 = key
            .parse()
            .map_err(|_| ConvertError::Invalid(format!("crest id {key} is not a number")))?;
        let parent_id = parent_of(key, id)?;
        // マージするレコードは `card_details` から除き、後で重ねて読み込まない。
        let detail = root.card_details.remove(key);
        if kind == CardKind::Crest && detail.is_some() {
            return Err(unexpected_record(key, "crest"));
        }
        let Some(parent) = root.card_details.get(&parent_id.to_string()) else {
            return Err(ConvertError::Invalid(format!(
                "specific_effect_card_info[{key}]: parent card {} is not in the data",
                parent_id.raw()
            )));
        };
        let p = &parent.common;
        // 派生の形の親が再録の場合、どの id に寄せるかが決まらない。原書を指すまで止める。
        if let Some(base) = p.base_card_id.filter(|&base| base != p.card_id) {
            return Err(ConvertError::Invalid(format!(
                "specific_effect_card_info[{key}]: parent card {} is a reprint of card {}; \
                 point the derived form at the original",
                p.card_id, base
            )));
        }
        if kind != CardKind::Crest {
            alt_forms.entry(p.card_id).or_default().push(id);
        }
        let cost = if kind == CardKind::Crest {
            0
        } else {
            u8::try_from(s.cost).map_err(|_| {
                ConvertError::Invalid(format!("card {id}: cost {} exceeds u8", s.cost))
            })?
        };
        let mut form = CardRecord {
            id,
            // クレスト・【アクセラレート】・【結晶】は印刷ではなく別のカード定義。
            base_card_id: id,
            name: format!("{prefix}：{}", p.name),
            class: parse_class(p.card_id, p.class)?,
            kind,
            cost,
            atk: 0,
            life: 0,
            // 別形態のカード枠のレアリティは親カードの値を引き継ぐ。
            rarity: p.rarity,
            tribes: Vec::new(),
            is_token: true,
            rotation: p.is_include_rotation,
            card_set_id: p.card_set_id,
            skill_text: s.skill_text.clone(),
            evo_skill_text: None,
            // 形に進化後は無い。絵とフレーバーは `card_details` にレコードがある場合だけ取り込む。
            flavour_text: String::new(),
            evo_flavour_text: None,
            image_hash: String::new(),
            evo_image_hash: None,
            styles: Vec::new(),
            faith_text: faiths.get(&id).map(|faith| faith.text.clone()),
            faith_link: faiths.get(&id).map(|faith| faith.owner.raw()),
            alt_forms: Vec::new(),
        };
        if let Some(detail) = detail {
            merge_detail(
                &mut form,
                detail_record(detail, &root.tribe_names)?,
                &p.name,
            )?;
        }
        out.push(form);
    }
    for (_key, entry) in root.card_details {
        let mut record = detail_record(entry, &root.tribe_names)?;
        let id = record.id;
        // ここに残った親から作るカードには形の項目が無く、種類を決められない [fact:card-id.unread]。
        if CardId::new(id).parent().is_some() {
            return Err(ConvertError::Invalid(format!(
                "card {id}: a derived card has a card_details record but no specific_effect_card_info \
                 entry, so its form is unknown"
            )));
        }
        record.faith_text = faiths.get(&id).map(|faith| faith.text.clone());
        record.faith_link = faiths.get(&id).map(|faith| faith.owner.raw());
        record.alt_forms = alt_forms.remove(&id).unwrap_or_default();
        out.push(record);
    }
    Ok((root.fetched_at, out))
}

/// `card_details` の1項目をレコードに変換する。【信仰】と別の形への紐づけは呼び出し側で書き込む。
fn detail_record(
    entry: RawCardEntry,
    tribe_names: &BTreeMap<String, String>,
) -> Result<CardRecord, ConvertError> {
    let c = entry.common;
    let cost = u8::try_from(c.cost).map_err(|_| {
        ConvertError::Invalid(format!("card {}: cost {} exceeds u8", c.card_id, c.cost))
    })?;
    let mut tribes = Vec::new();
    for t in c.tribes.into_iter().filter(|&t| t != 0) {
        let name = tribe_names.get(&t.to_string()).ok_or_else(|| {
            ConvertError::Invalid(format!("card {}: unknown tribe id {t}", c.card_id))
        })?;
        // `Tribes` は `u32` のビット集合。
        // `ビット(n) = 公式のタイプID(n)`。
        // 表現できないタイプIDを読み落とさないようにエラーで停止する。
        if Tribes::from_id(t) == Tribes::NONE {
            return Err(ConvertError::Invalid(format!(
                "card {}: tribe id {t}「{name}」 is out of range for `Tribes` \
                 (ids 0-31; widen it in crates/core/src/card.rs)",
                c.card_id
            )));
        }
        tribes.push((t, name.clone()));
    }
    let (evo_skill_text, evo_image_hash, evo_flavour_text) = match entry.evo {
        Some(RawEvo::Object(e)) => (
            Some(e.skill_text),
            Some(e.card_image_hash),
            Some(e.flavour_text),
        ),
        _ => (None, None, None),
    };
    Ok(CardRecord {
        id: c.card_id,
        base_card_id: c.base_card_id.unwrap_or(c.card_id),
        name: c.name,
        class: parse_class(c.card_id, c.class)?,
        kind: parse_kind(c.card_id, c.card_type)?,
        cost,
        atk: c.atk,
        life: c.life,
        rarity: c.rarity,
        tribes,
        is_token: c.is_token,
        rotation: c.is_include_rotation,
        card_set_id: c.card_set_id,
        skill_text: c.skill_text,
        evo_skill_text,
        flavour_text: c.flavour_text,
        evo_flavour_text,
        image_hash: c.card_image_hash,
        evo_image_hash,
        styles: entry
            .style_card_list
            .into_iter()
            .map(|s| {
                (
                    s.name,
                    s.hash,
                    Some(s.evo_hash).filter(|h| !h.is_empty()),
                    s.flavour_text,
                )
            })
            .collect(),
        faith_text: None,
        faith_link: None,
        alt_forms: Vec::new(),
    })
}

/// `card_details` のレコードを、`specific_effect_card_info` と親から作った形にマージする。
/// 絵・フレーバー・スタイルは `detail` から取り込む。重複する欄に食い違いがあれば止める。
/// 英語版の一覧では形の種類を名前の先頭に付けないので、`detail` の名前には親と同じ名前も認める。
fn merge_detail(
    form: &mut CardRecord,
    detail: CardRecord,
    parent_name: &str,
) -> Result<(), ConvertError> {
    // 欄を追加したときに扱いを決め忘れないよう、すべての欄を明記する。
    let CardRecord {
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
        skill_text,
        evo_skill_text,
        flavour_text,
        evo_flavour_text: _,
        image_hash,
        evo_image_hash: _,
        styles,
        faith_text: _,
        faith_link: _,
        alt_forms: _,
    } = detail;
    // エラーには取得したレコードの欄名を出す。
    let fields = [
        ("card_id", id == form.id),
        ("base_card_id", base_card_id == form.base_card_id),
        ("name", name == form.name || name == parent_name),
        ("class", class == form.class),
        ("type", kind == form.kind),
        ("cost", cost == form.cost),
        ("atk", atk == form.atk),
        ("life", life == form.life),
        ("rarity", rarity == form.rarity),
        ("tribes", tribes == form.tribes),
        ("is_token", is_token == form.is_token),
        ("is_include_rotation", rotation == form.rotation),
        ("card_set_id", card_set_id == form.card_set_id),
        ("skill_text", skill_text == form.skill_text),
        ("evo", evo_skill_text == form.evo_skill_text),
    ];
    if let Some((field, _)) = fields.iter().find(|(_, same)| !same) {
        return Err(ConvertError::Invalid(format!(
            "card {}: {field} in card_details differs from specific_effect_card_info and its parent card",
            form.id
        )));
    }
    form.image_hash = image_hash;
    form.flavour_text = flavour_text;
    form.styles = styles;
    Ok(())
}

fn unexpected_record(key: &str, form: &str) -> ConvertError {
    ConvertError::Invalid(format!(
        "specific_effect_card_info[{key}]: the {form} has a card_details record, \
         which `common.type` cannot express"
    ))
}

/// データで紐づいた【信仰】：`specific_effect_card_info` の項目と、その項目が指す親。
struct FaithEntry {
    /// 信仰を持つカードの印刷ID（`specific_effect_card_info` のキーの末尾を替える前）。
    owner: CardId,
    /// 信仰の文面。
    text: String,
}

/// カードが読む【信仰】：紐づけの先の項目と、信仰を持つカードの定義。
struct FaithLink {
    /// `specific_effect_card_info` のキーのID。
    entry: u32,
    /// 信仰を持つカードの定義（再録は原書）。
    owner: CardId,
    /// 信仰の文面。
    text: String,
}

/// 印刷IDが指すカード定義のID。データに無ければ `None`。
fn definition_of(details: &BTreeMap<String, RawCardEntry>, id: CardId) -> Option<CardId> {
    let common = &details.get(&id.raw().to_string())?.common;
    Some(CardId::new(common.base_card_id.unwrap_or(common.card_id)))
}

/// 別形態のキーから親のIDを読む。親を持たない形はエラーにする。
fn parent_of(key: &str, id: u32) -> Result<CardId, ConvertError> {
    CardId::new(id).parent().ok_or_else(|| {
        ConvertError::Invalid(format!(
            "specific_effect_card_info[{key}]: {id} is not a derived card id"
        ))
    })
}

fn parse_class(id: u32, raw: u32) -> Result<Class, ConvertError> {
    Ok(match raw {
        0 => Class::Neutral,
        1 => Class::Forest,
        2 => Class::Sword,
        3 => Class::Rune,
        4 => Class::Dragon,
        5 => Class::Abyss,
        6 => Class::Haven,
        7 => Class::Portal,
        _ => {
            return Err(ConvertError::Invalid(format!(
                "card {id}: unknown class {raw}"
            )));
        }
    })
}

fn parse_kind(id: u32, raw: u32) -> Result<CardKind, ConvertError> {
    Ok(match raw {
        1 => CardKind::Follower,
        2 | 3 => CardKind::Amulet,
        4 => CardKind::Spell,
        _ => {
            return Err(ConvertError::Invalid(format!(
                "card {id}: unknown card type {raw}"
            )));
        }
    })
}

/// クレストの `specific_effect_type`。
const CREST_TYPE: u32 = 1;
/// 【結晶】のアミュレットの `specific_effect_type`（アミュレットの形のコストと文面）。
const CRYSTAL_TYPE: u32 = 2;
/// 【アクセラレート】のスペルの `specific_effect_type`（スペルの形のコストと文面）。
const ACCELERATE_TYPE: u32 = 3;
/// 【信仰】の `specific_effect_type`。
const FAITH_TYPE: u32 = 4;

/// エラーメッセージ用に文面の先頭を改行無しで返す。省略した末尾は `…`。
fn head(text: &str) -> String {
    const MAX: usize = 40;
    let flat = text.replace('\n', " ");
    let flat = flat.trim();
    let mut head: String = flat.chars().take(MAX).collect();
    if flat.chars().count() > MAX {
        head.push('…');
    }
    head
}

#[derive(Deserialize)]
struct RawRoot {
    /// 取得した時刻。取得の道具が書く。無ければ None。
    #[serde(default)]
    fetched_at: Option<String>,
    card_details: BTreeMap<String, RawCardEntry>,
    /// カードごとの、そのカードが参照する別のカード（`cards`）。
    /// `specific_effect_card_ids` が `specific_effect_card_info` の【信仰】の項目を指すと、そのカードが信仰に紐づく。
    #[serde(default)]
    cards: BTreeMap<String, RawCardLinks>,
    #[serde(default)]
    tribe_names: BTreeMap<String, String>,
    #[serde(default)]
    specific_effect_card_info: BTreeMap<String, RawSpecific>,
    /// `{"1": "クレスト", …}`: `specific_effect_type` の値の名前。
    /// カード詳細の応答にだけ入り、まとめた `cards.json` には入らない。
    /// 無ければ上のエラーは型を番号で示す。
    #[serde(default)]
    specific_effect_type_names: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct RawCardLinks {
    #[serde(default)]
    specific_effect_card_ids: Vec<u32>,
}

#[derive(Deserialize)]
struct RawSpecific {
    specific_effect_type: u32,
    #[serde(default)]
    cost: u32,
    #[serde(default)]
    skill_text: String,
}

#[derive(Deserialize)]
struct RawCardEntry {
    common: RawCommon,
    #[serde(default)]
    evo: Option<RawEvo>,
    #[serde(default)]
    style_card_list: Vec<RawStyle>,
}

#[derive(Deserialize)]
struct RawStyle {
    name: String,
    #[serde(default)]
    hash: String,
    #[serde(default)]
    evo_hash: String,
    #[serde(default)]
    flavour_text: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawEvo {
    Object(RawEvoDetails),
    Empty(serde::de::IgnoredAny),
}

#[derive(Deserialize)]
struct RawEvoDetails {
    skill_text: String,
    card_image_hash: String,
    #[serde(default)]
    flavour_text: String,
}

#[derive(Deserialize)]
struct RawCommon {
    card_id: u32,
    name: String,
    class: u32,
    #[serde(rename = "type")]
    card_type: u32,
    cost: u32,
    atk: i32,
    life: i32,
    #[serde(default)]
    tribes: Vec<u32>,
    is_token: bool,
    is_include_rotation: bool,
    /// `base_card_id`：この印刷が指すカード定義のID。
    /// 欄の無い小さな見本は自身を指すとみなす。
    /// 自身以外を指す印刷（再録）は、読み込みで原書の定義へ寄せる。
    #[serde(default)]
    base_card_id: Option<u32>,
    #[serde(default)]
    skill_text: String,
    /// その印刷のカードに印刷されたフレーバー。
    #[serde(default)]
    flavour_text: String,
    #[serde(default)]
    card_image_hash: String,
    card_set_id: u32,
    /// `1`＝ブロンズ、`2`＝シルバー、`3`＝ゴールド、`4`＝レジェンド（eye が読む枠）。
    /// 任意の欄で、小さな手書きの見本は持たなくてよい。
    /// 知らない番号なら読み込みを止める。
    #[serde(default)]
    rarity: Option<u32>,
}
