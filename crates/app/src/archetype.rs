//! デッキのアーキタイプの一覧と、記録の席のアーキタイプをどう選び、どれを採るか。
//!
//! 利用者のDBの行と組み込みの一覧 `BuiltinArchetypes` を合わせてアーキタイプの一覧を作る。
//! アーキタイプはDBの行のIDか、まだ行の無い組み込みのキーで指す。
//! 組み込みのアーキタイプの行は、初めて使うか手を入れたときに作る。

use std::collections::BTreeMap;
use std::path::Path;

use cardsim_core::Class;
use cardsim_loadout::{CoreSlots, DeckList, Format};
use cardsim_store::{
    ArchetypeId, DeckArchetype, DeckId, DeckVersionId, DeckVersionLink, SeatArchetype, StoreRead,
    StoreWrite, StoredArchetype, UserStore, VariantId,
};

use crate::{RecordEntry, Seat};

pub use cardsim_loadout::{BuiltinArchetype, BuiltinArchetypes};

/// 製品の組み込みのアーキタイプの一覧を渡す唯一の入口。
pub fn builtin_archetypes() -> BuiltinArchetypes {
    cardsim_loadout::archetypes()
}

/// 組み込みの確定枠の表を返す。
pub fn builtin_core_slots() -> CoreSlots {
    cardsim_loadout::core_slots()
}

/// DBの行のIDか、まだ行の無い組み込みのキー。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArchetypeRef {
    Id(ArchetypeId),
    Builtin(String),
}

/// アーキタイプの属性とその由来（組み込みの一覧か利用者の追加か）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchetypeAttribute {
    pub name: String,
    pub builtin: bool,
}

/// アーキタイプの細分。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchetypeVariant {
    pub id: VariantId,
    pub name: String,
}

/// 一覧に出すアーキタイプ。DBに行が無い組み込みのアーキタイプは `id` が `None`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchetypeInfo {
    pub id: Option<ArchetypeId>,
    pub key: Option<String>,
    pub class: Class,
    pub name: String,
    pub attributes: Vec<ArchetypeAttribute>,
    /// 説明。組み込みの一覧に無い型は `None`。
    pub description: Option<String>,
    pub variants: Vec<ArchetypeVariant>,
    pub builtin: bool,
}

impl ArchetypeInfo {
    /// このアーキタイプを指す値。
    pub fn reference(&self) -> ArchetypeRef {
        match self.id {
            Some(id) => ArchetypeRef::Id(id),
            None => ArchetypeRef::Builtin(self.key.clone().unwrap_or_default()),
        }
    }
}

/// 記録の席に付けるアーキタイプの選び方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeatArchetypeEdit {
    /// 未確認へ戻す。結んだ版にアーキタイプがあれば版のアーキタイプを使う。
    Unconfirmed,
    /// 人が見ても分からなかった。
    Unknown,
    /// 人がアーキタイプを選んだ。細分を添えられる。
    Chosen {
        archetype: ArchetypeChoice,
        variant: Option<VariantChoice>,
    },
}

/// アーキタイプの選び方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArchetypeChoice {
    /// 一覧のアーキタイプ（IDか組み込みのキー）。
    Known(ArchetypeRef),
    /// 書いた名前。
    Named(String),
}

/// 細分の選び方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VariantChoice {
    /// 一覧の細分。
    Known(VariantId),
    /// 書いた名前。
    Named(String),
}

/// アーキタイプを付けるデッキの版の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeckArchetypeScope {
    /// デッキの全部の版。
    All(DeckId),
    /// 指定の版と、それより後の版。
    From(DeckVersionId),
}

/// デッキの版のアーキタイプの変更。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeckArchetypeEdit {
    /// アーキタイプを外す。
    Clear,
    /// アーキタイプと細分を付ける。
    Chosen {
        archetype: ArchetypeChoice,
        variant: Option<VariantChoice>,
    },
}

/// 席のアーキタイプがどれで決まったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatArchetypeSource {
    /// 人が選んだ。
    Human,
    /// 結んだデッキの版から決まった。
    Deck,
    /// 自動の分類から決まった。
    Auto,
    /// 未確認。
    Unconfirmed,
}

/// 席に付いたアーキタイプの表示情報。名前と属性は一覧の現在の値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchetypeTag {
    pub id: ArchetypeId,
    pub name: String,
    pub class: Class,
    pub attributes: Vec<ArchetypeAttribute>,
    pub builtin: bool,
}

/// 記録の席のアーキタイプ。アーキタイプが無ければ `archetype` と `variant` は空。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatArchetypeView {
    pub source: SeatArchetypeSource,
    pub archetype: Option<ArchetypeTag>,
    pub variant: Option<ArchetypeVariant>,
}

impl SeatArchetypeView {
    /// アーキタイプも細分も無い席。
    pub fn unconfirmed() -> Self {
        Self {
            source: SeatArchetypeSource::Unconfirmed,
            archetype: None,
            variant: None,
        }
    }
}

/// 型の候補。型の表示情報と確定枠との一致枚数・合計枚数を持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckArchetypeCandidate {
    pub info: ArchetypeInfo,
    /// カードごとに `min(デッキの枚数, 確定枠の枚数)` を足した枚数。
    pub matched: u64,
    /// 確定枠の枚数の合計。
    pub total: u64,
}

/// デッキと同じクラスの型を、確定枠を満たす割合の高い順に返す。
/// 名前は利用者による変更を反映する。利用者が作った型は候補に含めず、DBには書き込まない。
pub fn deck_archetype_candidates(
    store: &UserStore,
    builtins: &BuiltinArchetypes,
    slots: &CoreSlots,
    deck: &DeckList,
    format: Format,
) -> Result<Vec<DeckArchetypeCandidate>, String> {
    let read = store.read()?;
    let infos = list_archetypes_read(&read, builtins)?;
    let mut out = Vec::new();
    for candidate in slots.candidates(builtins, deck, format.kind.word(), format.environment) {
        let info = infos
            .iter()
            .find(|info| info.key.as_deref() == Some(candidate.key.as_str()))
            .ok_or_else(|| {
                format!(
                    "built-in archetype `{}` is missing from the archetype list",
                    candidate.key
                )
            })?
            .clone();
        out.push(DeckArchetypeCandidate {
            info,
            matched: candidate.matched,
            total: candidate.total,
        });
    }
    Ok(out)
}

/// アーキタイプの一覧を、組み込みの一覧とDBの行から作る。
pub fn list_archetypes(
    store: &UserStore,
    builtins: &BuiltinArchetypes,
) -> Result<Vec<ArchetypeInfo>, String> {
    let read = store.read()?;
    list_archetypes_read(&read, builtins)
}

/// 同じ読み取りトランザクションで取得したDBの行と組み込みの定義を合わせる。
pub(crate) fn list_archetypes_read(
    read: &StoreRead<'_>,
    builtins: &BuiltinArchetypes,
) -> Result<Vec<ArchetypeInfo>, String> {
    let rows = read.archetypes()?;
    Ok(combine_infos(builtins, &rows))
}

/// 組み込みのアーキタイプを一覧の記述順に並べる。利用者のアーキタイプと一覧に無いキーのアーキタイプはDBの行の順で後ろに並べる。
pub(crate) fn combine_infos(
    builtins: &BuiltinArchetypes,
    rows: &[StoredArchetype],
) -> Vec<ArchetypeInfo> {
    let mut out = Vec::new();
    let mut used = Vec::new();
    for builtin in builtins.entries() {
        let row = rows
            .iter()
            .find(|row| row.builtin.as_deref() == Some(&builtin.key));
        if let Some(row) = row {
            used.push(row.id);
        }
        let mut attributes: BTreeMap<String, ArchetypeAttribute> = BTreeMap::new();
        for name in &builtin.attributes {
            attributes.insert(
                name.clone(),
                ArchetypeAttribute {
                    name: name.clone(),
                    builtin: true,
                },
            );
        }
        if let Some(row) = row {
            for name in &row.attributes {
                attributes
                    .entry(name.clone())
                    .or_insert_with(|| ArchetypeAttribute {
                        name: name.clone(),
                        builtin: false,
                    });
            }
        }
        out.push(ArchetypeInfo {
            id: row.map(|row| row.id),
            key: Some(builtin.key.clone()),
            class: row.map_or(builtin.class, |row| row.class),
            name: row
                .and_then(|row| row.name.clone())
                .unwrap_or_else(|| builtin.name.clone()),
            attributes: attributes.into_values().collect(),
            description: builtin.description.clone(),
            variants: row.map(variants_of).unwrap_or_default(),
            builtin: true,
        });
    }
    for row in rows {
        if used.contains(&row.id) {
            continue;
        }
        if let Some(key) = &row.builtin {
            out.push(ArchetypeInfo {
                id: Some(row.id),
                key: Some(key.clone()),
                class: row.class,
                name: row.name.clone().unwrap_or_else(|| key.clone()),
                attributes: user_attributes(&row.attributes),
                description: None,
                variants: variants_of(row),
                builtin: true,
            });
        } else {
            out.push(ArchetypeInfo {
                id: Some(row.id),
                key: None,
                class: row.class,
                name: row.name.clone().unwrap_or_default(),
                attributes: user_attributes(&row.attributes),
                description: None,
                variants: variants_of(row),
                builtin: false,
            });
        }
    }
    out
}

fn variants_of(row: &StoredArchetype) -> Vec<ArchetypeVariant> {
    row.variants
        .iter()
        .map(|variant| ArchetypeVariant {
            id: variant.id,
            name: variant.name.clone(),
        })
        .collect()
}

fn user_attributes(attributes: &[String]) -> Vec<ArchetypeAttribute> {
    let mut sorted: Vec<String> = attributes.to_vec();
    sorted.sort();
    sorted
        .into_iter()
        .map(|name| ArchetypeAttribute {
            name,
            builtin: false,
        })
        .collect()
}

/// 席のアーキタイプは次の優先順で決める。
///
/// 1. 人が選んでいればそのアーキタイプ（空なら「分からない」）。
/// 2. 結んだデッキの版にアーキタイプがあればそれ。
/// 3. 自動の分類があればそれ。
/// 4. どれでもなければ未確認。
pub(crate) fn resolve_seat_archetype(
    state: SeatArchetype,
    link: Option<&DeckVersionLink>,
    infos: &BTreeMap<ArchetypeId, ArchetypeInfo>,
) -> Result<SeatArchetypeView, String> {
    match state {
        SeatArchetype::User { chosen } => match chosen {
            Some(DeckArchetype { archetype, variant }) => Ok(SeatArchetypeView {
                source: SeatArchetypeSource::Human,
                archetype: Some(tag(archetype, infos)?),
                variant: variant
                    .map(|variant| variant_of(archetype, variant, infos))
                    .transpose()?,
            }),
            None => Ok(SeatArchetypeView {
                source: SeatArchetypeSource::Human,
                archetype: None,
                variant: None,
            }),
        },
        _ => {
            if let Some(DeckArchetype { archetype, variant }) = link.and_then(|link| link.archetype)
            {
                return Ok(SeatArchetypeView {
                    source: SeatArchetypeSource::Deck,
                    archetype: Some(tag(archetype, infos)?),
                    variant: variant
                        .map(|variant| variant_of(archetype, variant, infos))
                        .transpose()?,
                });
            }
            match state {
                SeatArchetype::Auto { archetype, variant } => Ok(SeatArchetypeView {
                    source: SeatArchetypeSource::Auto,
                    archetype: Some(tag(archetype, infos)?),
                    variant: variant
                        .map(|variant| variant_of(archetype, variant, infos))
                        .transpose()?,
                }),
                _ => Ok(SeatArchetypeView::unconfirmed()),
            }
        }
    }
}

/// デッキの版に付けたアーキタイプの表示情報。
pub(crate) fn deck_archetype_view(
    DeckArchetype { archetype, variant }: DeckArchetype,
    infos: &BTreeMap<ArchetypeId, ArchetypeInfo>,
) -> Result<(ArchetypeTag, Option<ArchetypeVariant>), String> {
    Ok((
        tag(archetype, infos)?,
        variant
            .map(|variant| variant_of(archetype, variant, infos))
            .transpose()?,
    ))
}

fn tag(
    id: ArchetypeId,
    infos: &BTreeMap<ArchetypeId, ArchetypeInfo>,
) -> Result<ArchetypeTag, String> {
    let info = infos
        .get(&id)
        .ok_or_else(|| format!("archetype {id} is not in the store"))?;
    Ok(ArchetypeTag {
        id,
        name: info.name.clone(),
        class: info.class,
        attributes: info.attributes.clone(),
        builtin: info.builtin,
    })
}

fn variant_of(
    archetype: ArchetypeId,
    variant: VariantId,
    infos: &BTreeMap<ArchetypeId, ArchetypeInfo>,
) -> Result<ArchetypeVariant, String> {
    let info = infos
        .get(&archetype)
        .ok_or_else(|| format!("archetype {archetype} is not in the store"))?;
    info.variants
        .iter()
        .find(|current| current.id == variant)
        .cloned()
        .ok_or_else(|| format!("variant {variant} is not in archetype {archetype}"))
}

/// アーキタイプの一覧にIDで引ける索引を作る。
pub(crate) fn infos_by_id(infos: &[ArchetypeInfo]) -> BTreeMap<ArchetypeId, ArchetypeInfo> {
    infos
        .iter()
        .filter_map(|info| info.id.map(|id| (id, info.clone())))
        .collect()
}

/// IDかキーでアーキタイプを引く。組み込みのアーキタイプとDBのアーキタイプを合わせた一覧を渡す。
fn info_of<'a>(
    infos: &'a [ArchetypeInfo],
    target: &ArchetypeRef,
) -> Result<&'a ArchetypeInfo, String> {
    match target {
        ArchetypeRef::Id(id) => infos
            .iter()
            .find(|info| info.id == Some(*id))
            .ok_or_else(|| format!("no archetype {id}")),
        ArchetypeRef::Builtin(key) => infos
            .iter()
            .find(|info| info.key.as_deref() == Some(key.as_str()))
            .ok_or_else(|| format!("no built-in archetype `{key}`")),
    }
}

/// アーキタイプの行のID。行の無い組み込みのアーキタイプなら、ここで作る。
fn row_of(write: &mut StoreWrite<'_>, info: &ArchetypeInfo) -> Result<ArchetypeId, String> {
    match (info.id, &info.key) {
        (Some(id), _) => Ok(id),
        (None, Some(key)) => write.ensure_builtin_archetype(key, info.class),
        (None, None) => Err(format!(
            "archetype \"{}\" has neither a row nor a key",
            info.name
        )),
    }
}

/// 同じクラスに、今の名前が `name` のアーキタイプがあれば断る。`except` は比べない。
fn refuse_taken_name(
    infos: &[ArchetypeInfo],
    class: Class,
    name: &str,
    except: Option<&ArchetypeInfo>,
) -> Result<(), String> {
    let taken = infos
        .iter()
        .any(|info| info.class == class && info.name == name && Some(info) != except);
    if taken {
        return Err(format!(
            "an archetype named \"{name}\" already exists for {}",
            cardsim_kamo::class_name(class)
        ));
    }
    Ok(())
}

fn open_existing(db: &Path) -> Result<UserStore, String> {
    if !db.is_file() {
        return Err(format!("{}: no user store", db.display()));
    }
    UserStore::open(db)
}

/// 利用者のアーキタイプを足す。同じクラスの今の名前（組み込みも）と重なれば断る。
pub fn insert_archetype(
    db: &Path,
    builtins: &BuiltinArchetypes,
    class: Class,
    name: &str,
) -> Result<ArchetypeId, String> {
    let mut store = open_existing(db)?;
    let infos = list_archetypes(&store, builtins)?;
    refuse_taken_name(&infos, class, name.trim(), None)?;
    let mut write = store.write()?;
    let id = write.insert_archetype(class, name)?;
    write.commit()?;
    Ok(id)
}

/// デッキの版にアーキタイプを付ける、または外す。対象は全部の版か、指定の版から後。
/// 書いた名前はデッキのクラスのアーキタイプと照らす。新しい版は作らない。
pub fn set_deck_archetype(
    db: &Path,
    builtins: &BuiltinArchetypes,
    scope: DeckArchetypeScope,
    edit: &DeckArchetypeEdit,
) -> Result<(), String> {
    let mut store = open_existing(db)?;
    let (class, versions, infos) = {
        let read = store.read()?;
        let (deck_id, start_number) = match scope {
            DeckArchetypeScope::All(deck) => (deck, 0),
            DeckArchetypeScope::From(version) => {
                let Some(version) = read.deck_version(version)? else {
                    return Err(format!("no deck version {version}"));
                };
                (version.deck_id, version.number)
            }
        };
        let Some(deck) = read.deck(deck_id)? else {
            return Err(format!("no deck {deck_id}"));
        };
        let class = deck.file.class();
        let versions: Vec<DeckVersionId> = read
            .deck_versions(deck_id)?
            .into_iter()
            .filter(|version| version.number >= start_number)
            .map(|version| version.id)
            .collect();
        let infos = list_archetypes_read(&read, builtins)?;
        (class, versions, infos)
    };
    let mut write = store.write()?;
    match edit {
        DeckArchetypeEdit::Clear => {
            write.set_deck_versions_archetype(&versions, None)?;
        }
        DeckArchetypeEdit::Chosen { archetype, variant } => {
            let chosen =
                resolve_choice(&mut write, &infos, Some(class), archetype, variant.as_ref())?;
            write.set_deck_versions_archetype(&versions, Some(chosen))?;
        }
    }
    write.commit()
}

/// アーキタイプの名前を変える。組み込みのアーキタイプは空にして一覧の名前へ戻せる。利用者のアーキタイプは空にできない。
pub fn set_archetype_name(
    db: &Path,
    builtins: &BuiltinArchetypes,
    target: &ArchetypeRef,
    name: &str,
) -> Result<(), String> {
    let mut store = open_existing(db)?;
    let infos = list_archetypes(&store, builtins)?;
    let info = info_of(&infos, target)?;
    let listed = info
        .key
        .as_deref()
        .and_then(|key| builtins.get(key))
        .map(|builtin| builtin.name.as_str());
    // 一覧と同じ名前は付け替えとして残さない。残すと、一覧が直した名前が届かなくなる。
    let name = match name.trim() {
        name if listed == Some(name) => "",
        name => name,
    };
    let shown = if name.is_empty() {
        listed.or(info.key.as_deref()).unwrap_or_default()
    } else {
        name
    };
    refuse_taken_name(&infos, info.class, shown, Some(info))?;
    if name.is_empty() && info.id.is_none() {
        return Ok(());
    }
    let mut write = store.write()?;
    let id = row_of(&mut write, info)?;
    write.set_archetype_name(id, name)?;
    write.commit()
}

/// 利用者が足した属性をまとめて置き換える。組み込みの一覧の属性は消せない。
pub fn set_archetype_attributes(
    db: &Path,
    builtins: &BuiltinArchetypes,
    target: &ArchetypeRef,
    attributes: &[String],
) -> Result<(), String> {
    let mut store = open_existing(db)?;
    let infos = list_archetypes(&store, builtins)?;
    let info = info_of(&infos, target)?;
    let mut write = store.write()?;
    let id = row_of(&mut write, info)?;
    write.set_archetype_attributes(id, attributes)?;
    write.commit()
}

/// アーキタイプに細分を足す。
pub fn insert_archetype_variant(
    db: &Path,
    builtins: &BuiltinArchetypes,
    target: &ArchetypeRef,
    name: &str,
) -> Result<VariantId, String> {
    let mut store = open_existing(db)?;
    let infos = list_archetypes(&store, builtins)?;
    let info = info_of(&infos, target)?;
    let mut write = store.write()?;
    let id = row_of(&mut write, info)?;
    let variant = write.insert_archetype_variant(id, name)?;
    write.commit()?;
    Ok(variant)
}

/// 細分の名前を変える。
pub fn rename_archetype_variant(db: &Path, id: VariantId, name: &str) -> Result<(), String> {
    let mut store = open_existing(db)?;
    let mut write = store.write()?;
    write.rename_archetype_variant(id, name)?;
    write.commit()
}

/// 削除や統合元の指定に使う行のID。組み込みのアーキタイプは断る。
fn user_row(info: &ArchetypeInfo) -> Result<ArchetypeId, String> {
    info.id
        .filter(|_| !info.builtin)
        .ok_or_else(|| format!("the built-in archetype \"{}\" cannot be removed", info.name))
}

/// 利用者のアーキタイプを消す。組み込みのアーキタイプと、記録・デッキの版が指しているアーキタイプは消せない。
pub fn delete_archetype(
    db: &Path,
    builtins: &BuiltinArchetypes,
    target: &ArchetypeRef,
) -> Result<(), String> {
    let mut store = open_existing(db)?;
    let infos = list_archetypes(&store, builtins)?;
    let id = user_row(info_of(&infos, target)?)?;
    let mut write = store.write()?;
    write.delete_archetype(id)?;
    write.commit()
}

/// 細分を消す。記録・デッキの版が指している細分は消せない。
pub fn delete_archetype_variant(db: &Path, id: VariantId) -> Result<(), String> {
    let mut store = open_existing(db)?;
    let mut write = store.write()?;
    write.delete_archetype_variant(id)?;
    write.commit()
}

/// アーキタイプ `from` を `into` へまとめる。`from` は利用者のアーキタイプで、同じクラスでなければならない。
/// `into` はまだ行の無い組み込みのアーキタイプでよい。
pub fn merge_archetypes(
    db: &Path,
    builtins: &BuiltinArchetypes,
    from: &ArchetypeRef,
    into: &ArchetypeRef,
) -> Result<(), String> {
    let mut store = open_existing(db)?;
    let infos = list_archetypes(&store, builtins)?;
    let from_id = user_row(info_of(&infos, from)?)?;
    let into = info_of(&infos, into)?;
    let mut write = store.write()?;
    let into_id = row_of(&mut write, into)?;
    write.merge_archetypes(from_id, into_id)?;
    write.commit()
}

/// 同じアーキタイプの細分 `from` を `into` へまとめる。
pub fn merge_archetype_variants(db: &Path, from: VariantId, into: VariantId) -> Result<(), String> {
    let mut store = open_existing(db)?;
    let mut write = store.write()?;
    write.merge_archetype_variants(from, into)?;
    write.commit()
}

/// 原文で席のクラスが分からなければ、結んだデッキのクラスを使う。
pub(crate) fn seat_class(
    read: &StoreRead<'_>,
    entry: &RecordEntry,
    seat: Seat,
) -> Result<Option<Class>, String> {
    if let cardsim_kamo::SeatClass::Class(class) = entry.seats[seat.index()].class {
        return Ok(Some(class));
    }
    let Some(version) = entry.deck_version_ids[seat.index()] else {
        return Ok(None);
    };
    let Some(version) = read.deck_version(version)? else {
        return Ok(None);
    };
    let Some(deck) = read.deck(version.deck_id)? else {
        return Ok(None);
    };
    Ok(Some(deck.file.class()))
}

/// アーキタイプと細分の選び方を、DBの行を指す値にする。まだ無い行はここで作る。
///
/// 書いた名前は一覧の今の名前と照らす。1つ合えばそれ、無ければ作り、2つ以上合えば断る。
/// 選んだアーキタイプのクラスが席やデッキに合うかは、書くときに `cardsim-store` が確かめる。
fn resolve_choice(
    write: &mut StoreWrite<'_>,
    infos: &[ArchetypeInfo],
    class: Option<Class>,
    choice: &ArchetypeChoice,
    variant: Option<&VariantChoice>,
) -> Result<DeckArchetype, String> {
    let (archetype, known) = match choice {
        ArchetypeChoice::Known(target) => {
            let info = info_of(infos, target)?;
            (row_of(write, info)?, Some(info))
        }
        ArchetypeChoice::Named(name) => {
            let name = name.trim();
            let class = class.ok_or_else(|| {
                format!(
                    "the seat has no class, so the written archetype name \"{name}\" cannot be resolved"
                )
            })?;
            match named_info(infos, class, name)? {
                Some(info) => (row_of(write, info)?, Some(info)),
                None => (write.insert_archetype(class, name)?, None),
            }
        }
    };
    let variants = known.map_or(&[][..], |info| &info.variants);
    let variant = match variant {
        None => None,
        Some(VariantChoice::Known(id)) => {
            if !variants.iter().any(|current| current.id == *id) {
                return Err(format!(
                    "variant {id} does not belong to archetype {archetype}"
                ));
            }
            Some(*id)
        }
        Some(VariantChoice::Named(name)) => {
            let existing = variants.iter().find(|current| current.name == name.trim());
            Some(match existing {
                Some(current) => current.id,
                None => write.insert_archetype_variant(archetype, name)?,
            })
        }
    };
    Ok(DeckArchetype { archetype, variant })
}

/// クラスと入力名が一致するアーキタイプ。該当なしは `None`、複数あればエラー。
fn named_info<'a>(
    infos: &'a [ArchetypeInfo],
    class: Class,
    name: &str,
) -> Result<Option<&'a ArchetypeInfo>, String> {
    let mut matches = infos
        .iter()
        .filter(|info| info.class == class && info.name == name);
    let first = matches.next();
    if matches.next().is_some() {
        return Err(format!(
            "more than one archetype named \"{name}\" exists for {}; choose one from the list",
            cardsim_kamo::class_name(class)
        ));
    }
    Ok(first)
}

/// 席のアーキタイプの指定をDBに書き込む状態に変換する。
pub(crate) fn resolve_seat_edit(
    write: &mut StoreWrite<'_>,
    infos: &[ArchetypeInfo],
    class: Option<Class>,
    edit: &SeatArchetypeEdit,
) -> Result<SeatArchetype, String> {
    match edit {
        SeatArchetypeEdit::Unconfirmed => Ok(SeatArchetype::None),
        SeatArchetypeEdit::Unknown => Ok(SeatArchetype::User { chosen: None }),
        SeatArchetypeEdit::Chosen { archetype, variant } => {
            let chosen = resolve_choice(write, infos, class, archetype, variant.as_ref())?;
            Ok(SeatArchetype::User {
                chosen: Some(chosen),
            })
        }
    }
}
