//! ビルドが持つカードIDテーブル：ゲームの数値・クラス・種類・タイプと、印刷の弾。
//!
//! カード定義は `card_id_table.txt` に1行に1枚、印刷は `card_printings.txt` に1行に1件。
//! どちらも空白1つで区切った10進の数の列で、見出しを持たない。
//! 表は取得したデータから作り直す（`crates/cards/tests/fetched_card_id_table.rs`）。
//!
//! ゲームが使う値はこの表だけから読む。
//! 取得したデータは名前・文面・画像にだけ使う。
//! 壊れた行は行番号つきで拒む。
//! 表はビルドに埋め込むので、壊れていればテストで必ず落ちる。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use cardsim_core::{CardDb, CardDef, CardId, CardKind, Class, Tribes};

/// カードIDテーブルの列（`alt_forms` を除く）。
const CARD_COLUMNS: usize = 9;
/// 印刷の表の列。
const PRINTING_COLUMNS: usize = 3;

const CARD_ID_TABLE: &str = include_str!("../card_id_table.txt");
const CARD_PRINTINGS: &str = include_str!("../card_printings.txt");

/// カード定義1枚の表の行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableCard {
    /// 名前は空。呼び手が取得したデータの名前で上書きする。
    pub def: CardDef,
    /// トークンか（表の `token` 列）。
    pub is_token: bool,
}

/// 印刷の表の1行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TablePrinting {
    /// 印刷のID。原書の印刷はカード定義のIDと同じ。
    pub id: u32,
    /// 指すカード定義。
    pub card: CardId,
    /// 収録した弾。
    pub card_set_id: u32,
}

/// ビルドが持つカードの数値・クラス・種類・タイプと、印刷の弾。
#[derive(Clone, Debug, Default)]
pub struct CardIdTable {
    /// カード定義。IDの昇順。
    cards: BTreeMap<CardId, TableCard>,
    /// 印刷。印刷IDの昇順。
    printings: BTreeMap<u32, TablePrinting>,
    /// カード定義の印刷ID。印刷IDの昇順。
    printings_by_card: BTreeMap<CardId, Vec<u32>>,
}

/// 埋め込んだカードIDテーブル。壊れた行は行番号つきでパニックする。
pub fn card_id_table() -> CardIdTable {
    CardIdTable::parse(CARD_ID_TABLE, CARD_PRINTINGS).unwrap_or_else(|error| panic!("{error}"))
}

/// カードIDテーブルとスクリプトから作る `CardDb`。
/// 名前は `card-<id>`。
/// 呼び手が取得したデータの名前を上書きできる。
pub fn card_db() -> CardDb {
    card_id_table().to_card_db()
}

impl CardIdTable {
    /// 2つの表の文字列を読む。壊れた行はファイル名と行番号つきのエラーにする。
    pub fn parse(card_text: &str, printing_text: &str) -> Result<Self, String> {
        let mut cards = BTreeMap::new();
        let mut last_id = None;
        for (index, line) in card_text.lines().enumerate() {
            let line_number = index + 1;
            let fields: Vec<&str> = line.split_ascii_whitespace().collect();
            if fields.len() < CARD_COLUMNS {
                return Err(format!(
                    "card_id_table.txt line {line_number}: a card needs at least {CARD_COLUMNS} columns, found {}",
                    fields.len()
                ));
            }
            let id = parse_u32(&fields, 0, "id", "card_id_table.txt", line_number)?;
            let card_id = CardId::new(id);
            if last_id == Some(id) {
                return Err(format!(
                    "card_id_table.txt line {line_number}: card {id} appears twice"
                ));
            }
            if let Some(previous) = last_id
                && id < previous
            {
                return Err(format!(
                    "card_id_table.txt line {line_number}: card {id} comes after card {previous}; the ids must be ascending"
                ));
            }
            last_id = Some(id);
            let token = parse_u32(&fields, 1, "token", "card_id_table.txt", line_number)?;
            let is_token = match token {
                0 => false,
                1 => true,
                other => {
                    return Err(format!(
                        "card_id_table.txt line {line_number}: token is {other}, not 0 or 1"
                    ));
                }
            };
            let class_number = parse_u8(&fields, 2, "class", "card_id_table.txt", line_number)?;
            let class = class_from_number(class_number).ok_or_else(|| {
                format!("card_id_table.txt line {line_number}: unknown class {class_number}")
            })?;
            let kind_number = parse_u8(&fields, 3, "kind", "card_id_table.txt", line_number)?;
            let kind = kind_from_number(kind_number).ok_or_else(|| {
                format!("card_id_table.txt line {line_number}: unknown kind {kind_number}")
            })?;
            let cost = parse_u8(&fields, 4, "cost", "card_id_table.txt", line_number)?;
            let atk = parse_i32(&fields, 5, "atk", "card_id_table.txt", line_number)?;
            let life = parse_i32(&fields, 6, "life", "card_id_table.txt", line_number)?;
            let tribe_bits = parse_u64(&fields, 7, "tribes", "card_id_table.txt", line_number)?;
            let tribes = u32::try_from(tribe_bits).map_err(|_| {
                format!(
                    "card_id_table.txt line {line_number}: tribes has a bit above 31 ({tribe_bits}); \
                     only the official type ids 0..=31 are known"
                )
            })?;
            let faith_link = parse_u32(&fields, 8, "faith_link", "card_id_table.txt", line_number)?;
            let faith_link = (faith_link != 0).then_some(CardId::new(faith_link));
            let alt_forms = fields[CARD_COLUMNS..]
                .iter()
                .map(|field| {
                    field.parse::<u32>().map(CardId::new).map_err(|_| {
                        format!(
                            "card_id_table.txt line {line_number}: alt_forms entry {field:?} is not a card id"
                        )
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            let def = CardDef {
                id: card_id,
                class,
                kind,
                cost,
                atk,
                life,
                tribes: tribes_from_bits(tribes),
                alt_forms,
                faith_link,
                ..CardDef::default()
            };
            cards.insert(card_id, TableCard { def, is_token });
        }
        if !card_text.ends_with('\n') {
            return Err(String::from(
                "card_id_table.txt: the last line must end with a newline",
            ));
        }

        let mut printings = BTreeMap::new();
        let mut printings_by_card: BTreeMap<CardId, Vec<u32>> = BTreeMap::new();
        let mut last_printing = None;
        for (index, line) in printing_text.lines().enumerate() {
            let line_number = index + 1;
            let fields: Vec<&str> = line.split_ascii_whitespace().collect();
            if fields.len() != PRINTING_COLUMNS {
                return Err(format!(
                    "card_printings.txt line {line_number}: a printing needs {PRINTING_COLUMNS} columns, found {}",
                    fields.len()
                ));
            }
            let id = parse_u32(&fields, 0, "printing_id", "card_printings.txt", line_number)?;
            if last_printing == Some(id) {
                return Err(format!(
                    "card_printings.txt line {line_number}: printing {id} appears twice"
                ));
            }
            if let Some(previous) = last_printing
                && id < previous
            {
                return Err(format!(
                    "card_printings.txt line {line_number}: printing {id} comes after printing {previous}; the ids must be ascending"
                ));
            }
            last_printing = Some(id);
            let card = parse_u32(&fields, 1, "card_id", "card_printings.txt", line_number)?;
            let card_id = CardId::new(card);
            if !cards.contains_key(&card_id) {
                return Err(format!(
                    "card_printings.txt line {line_number}: card {card} is not in card_id_table.txt"
                ));
            }
            let card_set_id =
                parse_u32(&fields, 2, "card_set_id", "card_printings.txt", line_number)?;
            if printings
                .insert(
                    id,
                    TablePrinting {
                        id,
                        card: card_id,
                        card_set_id,
                    },
                )
                .is_some()
            {
                return Err(format!(
                    "card_printings.txt line {line_number}: printing {id} appears twice"
                ));
            }
            printings_by_card.entry(card_id).or_default().push(id);
        }
        if !printing_text.ends_with('\n') {
            return Err(String::from(
                "card_printings.txt: the last line must end with a newline",
            ));
        }
        for card in cards.keys() {
            if !printings_by_card.contains_key(card) {
                return Err(format!("card {card}: no printing in card_printings.txt"));
            }
        }

        Ok(Self {
            cards,
            printings,
            printings_by_card,
        })
    }

    /// 表の行から作る。テストが小さな表を作るときに使う。
    pub fn from_parts(
        cards: impl IntoIterator<Item = TableCard>,
        printings: impl IntoIterator<Item = TablePrinting>,
    ) -> Result<Self, String> {
        let mut table = Self::default();
        for card in cards {
            let id = card.def.id;
            if table.cards.insert(id, card).is_some() {
                return Err(format!("card {id}: defined twice"));
            }
        }
        for printing in printings {
            if table.printings.insert(printing.id, printing).is_some() {
                return Err(format!("printing {}: defined twice", printing.id));
            }
            if !table.cards.contains_key(&printing.card) {
                return Err(format!(
                    "printing {}: card {} is not in the table",
                    printing.id, printing.card
                ));
            }
            table
                .printings_by_card
                .entry(printing.card)
                .or_default()
                .push(printing.id);
        }
        for ids in table.printings_by_card.values_mut() {
            ids.sort_unstable();
        }
        Ok(table)
    }

    pub fn get(&self, id: CardId) -> Option<&CardDef> {
        self.cards.get(&id).map(|card| &card.def)
    }

    pub fn contains(&self, id: CardId) -> bool {
        self.cards.contains_key(&id)
    }

    /// トークンか。表に無ければ `None`。
    pub fn is_token(&self, id: CardId) -> Option<bool> {
        self.cards.get(&id).map(|card| card.is_token)
    }

    /// カード定義の行。IDの昇順。
    pub fn iter(&self) -> impl Iterator<Item = &TableCard> {
        self.cards.values()
    }

    /// 印刷の行。印刷IDの昇順。
    pub fn printings(&self) -> impl Iterator<Item = &TablePrinting> {
        self.printings.values()
    }

    /// 印刷IDで印刷を引く。
    pub fn printing(&self, id: u32) -> Option<&TablePrinting> {
        self.printings.get(&id)
    }

    /// カード定義の印刷ID。印刷IDの昇順。
    pub fn printings_of(&self, card: CardId) -> &[u32] {
        self.printings_by_card
            .get(&card)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// 印刷IDが指すカード定義。定義のIDはそのまま返す。
    pub fn card_of(&self, printing: u32) -> Option<CardId> {
        self.printings.get(&printing).map(|printing| printing.card)
    }

    /// 弾 `n` に属するデッキ用のカードID。トークンは除く。弾の番号は `card_set_id` の下2桁。
    pub fn card_set(&self, n: u8) -> BTreeSet<CardId> {
        self.cards
            .iter()
            .filter(|(_, card)| !card.is_token)
            .filter(|(id, _)| {
                self.printings_of(**id).iter().any(|&printing| {
                    self.printing(printing)
                        .is_some_and(|printing| (printing.card_set_id % 100) as u8 == n)
                })
            })
            .map(|(&id, _)| id)
            .collect()
    }

    /// `card_sets` の弾のカードIDの和集合 [rule:deck.rotation]。
    pub fn card_sets(&self, card_sets: &[u8]) -> BTreeSet<CardId> {
        card_sets.iter().flat_map(|&n| self.card_set(n)).collect()
    }

    /// 表が知る最大の弾の番号。トークンでないカードの印刷から求める。
    pub fn latest_card_set(&self) -> u8 {
        self.cards
            .iter()
            .filter(|(_, card)| !card.is_token)
            .flat_map(|(id, _)| self.printings_of(*id))
            .filter_map(|&printing| self.printing(printing))
            .map(|printing| (printing.card_set_id % 100) as u8)
            .max()
            .unwrap_or(0)
    }

    /// カードIDテーブルとスクリプトから `CardDb` を作る。名前は `card-<id>`。
    pub fn to_card_db(&self) -> CardDb {
        let mut db = CardDb::new();
        for (&id, card) in &self.cards {
            let mut def = card.def.clone();
            def.name = format!("card-{}", id.raw());
            db.insert(def);
        }
        crate::install(&mut db);
        db
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
}

/// 表の `class` 列の数。
pub const fn class_number(class: Class) -> u8 {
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

/// 表の `class` 列の数からクラスを求める。知らない数は `None`。
pub fn class_from_number(number: u8) -> Option<Class> {
    match number {
        0 => Some(Class::Neutral),
        1 => Some(Class::Forest),
        2 => Some(Class::Sword),
        3 => Some(Class::Rune),
        4 => Some(Class::Dragon),
        5 => Some(Class::Abyss),
        6 => Some(Class::Haven),
        7 => Some(Class::Portal),
        _ => None,
    }
}

/// 表の `kind` 列の数。
pub const fn kind_number(kind: CardKind) -> u8 {
    match kind {
        CardKind::Follower => 0,
        CardKind::Spell => 1,
        CardKind::Amulet => 2,
        CardKind::Crest => 3,
    }
}

/// 表の `kind` 列の数からカードの種類を求める。知らない数は `None`。
pub fn kind_from_number(number: u8) -> Option<CardKind> {
    match number {
        0 => Some(CardKind::Follower),
        1 => Some(CardKind::Spell),
        2 => Some(CardKind::Amulet),
        3 => Some(CardKind::Crest),
        _ => None,
    }
}

/// `Tribes` のビットの和。ビット(n)は公式のタイプID n。
pub fn tribe_bits(tribes: Tribes) -> u32 {
    let mut bits = 0;
    for id in 0..32 {
        if tribes.matches(Tribes::from_id(id)) {
            bits |= 1 << id;
        }
    }
    bits
}

/// 公式のタイプIDのビットの和から `Tribes` を作る。
pub fn tribes_from_bits(bits: u32) -> Tribes {
    let mut tribes = Tribes::NONE;
    for id in 0..32 {
        if bits & (1 << id) != 0 {
            tribes = tribes.union(Tribes::from_id(id));
        }
    }
    tribes
}

fn parse_field<'a>(
    fields: &[&'a str],
    index: usize,
    name: &str,
    file: &str,
    line: usize,
) -> Result<&'a str, String> {
    fields
        .get(index)
        .copied()
        .ok_or_else(|| format!("{file} line {line}: no {name} column"))
}

fn parse_u8(
    fields: &[&str],
    index: usize,
    name: &str,
    file: &str,
    line: usize,
) -> Result<u8, String> {
    let field = parse_field(fields, index, name, file, line)?;
    field
        .parse()
        .map_err(|_| format!("{file} line {line}: {name} {field:?} is not a number"))
}

fn parse_u32(
    fields: &[&str],
    index: usize,
    name: &str,
    file: &str,
    line: usize,
) -> Result<u32, String> {
    let field = parse_field(fields, index, name, file, line)?;
    field
        .parse()
        .map_err(|_| format!("{file} line {line}: {name} {field:?} is not a number"))
}

fn parse_u64(
    fields: &[&str],
    index: usize,
    name: &str,
    file: &str,
    line: usize,
) -> Result<u64, String> {
    let field = parse_field(fields, index, name, file, line)?;
    field
        .parse()
        .map_err(|_| format!("{file} line {line}: {name} {field:?} is not a number"))
}

fn parse_i32(
    fields: &[&str],
    index: usize,
    name: &str,
    file: &str,
    line: usize,
) -> Result<i32, String> {
    let field = parse_field(fields, index, name, file, line)?;
    field
        .parse()
        .map_err(|_| format!("{file} line {line}: {name} {field:?} is not a number"))
}
