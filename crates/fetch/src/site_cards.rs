//! 公式のカードデータベースから、カードの一覧・詳細・画像・用語集・キーワードを取る。
//!
//! 公式APIには版の印もキャッシュの目印も無いので、一覧（トークンを含む全部のページ）そのものを手元の `cards.json` と値で比べて変化を決める（[`crate::update`]）。
//! 確かめる段は何も書かず、取り込む段は変わったものだけを取って書く。
//!
//! 失敗した取得でディスクにあるデータを失ってはならない。
//! 取得できない一覧のページ、または `cards.json` を作る欄が無くなったページがあれば、何も書く前に止める。
//! `cards.json` と `history/` はそのまま。
//! 途中で止まった本文は他のネットワークの失敗と同じく再試行する。
//! 保存してある一覧より短い一覧は、`allow_shrink` が意図した縮小と示すまで断る。
//! 取得できなかったカードの詳細は数え、呼び出し元が失敗として扱う。
//!
//! ページを読んでいる間にサイトが版を変えた場合（新しいセットが来た場合）を見つける。
//! ページは合計と辞書（カードセット、タイプ、キーワードの名前）が一致し、`sort_card_id_list` に同じカードが2度出てはならない。
//! `card_details`・`specific_effect_card_info` などの辞書は、同じキーが同じ値なら通り、値が違えば版の変化として止める。
//! `cards` の項目は、カードが並ぶページで完全、関連として出るページで一部になるので、並ぶページの完全な項目を書き、一部はそこに含まれるときだけ通す（なぜ `cards` だけ違うかは `CardsMerge` に書く）。
//! 知っている欄以外のトップレベルの欄も、取ったものをそのまま `cards.json` に残す。
//! object はキーごとに合わせ、それ以外はどのページでも同じ値でなければならない。
//! 取得のログに欄の名前を `[WARN]` で1回出す（目録への変換は知っている欄だけを読む）。
//! 確かめた後に版が変わったことも、取り込みの前に1ページ目を問い直して見つけ、取り込みで取った詳細が一覧と食い違えば見つける。
//! どちらも混ざった `cards.json` は書かない。
//!
//! [`probe`] はサイトに1回だけ問い、何も書かない。
//!
//! 言語は [`crate::DataLang`] で選ぶ。
//! 要求には言語によらず `Lang: ja|en` を付け、一覧と詳細の辞書の印（`list_markers`・`detail_marker`）を照らす。
//! 印の合わない応答は [`SiteError::Language`] にして何も書かない（違う言語の `cards.json` を書かない）。
//! 英語版は日本語版と同じ流れを `*_en` のディレクトリ（`cards_en.json`・`details_en/`・`history_en/`）に対して回し、画像は取らない。
//! 取り込みの後に、英語の一覧のカードIDと日本語の `cards.json` のIDの違いを `[WARN]` で出す（失敗にはしない）。

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde_json::{Map, Value, json};

use cardsim_data::CardCatalog;
use cardsim_raw::{cards_file, details_dir, history_dir, terms_file};

use crate::DataLang;
use crate::FetchError;
use crate::clock::Instant;
use crate::lang::{code, detail_marker, list_markers, name};
use crate::site::{self, Attempt, Connection, Log, SiteError, save_error};

/// 一覧の1ページのカードの数。
const PAGE_SIZE: usize = 30;

/// `cards.json` を作るcardListのページの欄とその型。
/// 1つ欠けるか名前が変わると空の `cards.json` を書かず、取得を止める。
const PAGE_FIELDS: [(&str, FieldType); 9] = [
    ("card_details", FieldType::Dict),
    ("cards", FieldType::Dict),
    ("specific_effect_card_info", FieldType::Dict),
    ("skill_replace_text_names", FieldType::Dict),
    ("card_set_names", FieldType::Dict),
    ("tribe_names", FieldType::Dict),
    ("skill_names", FieldType::Dict),
    ("count", FieldType::Integer),
    ("sort_card_id_list", FieldType::Array),
];

/// 一覧の全ページで一致する欄。更新中のサイト（新しいセット）はページの間でこれを変える。
const VERSION_FIELDS: [&str; 4] = ["count", "card_set_names", "tribe_names", "skill_names"];

/// 一覧のページから合わせる辞書の欄（`cards` は項目の意味が違うので [`CardsMerge`] が合わせる）。
const DICT_FIELDS: [&str; 5] = [
    "skill_names",
    "skill_replace_text_names",
    "tribe_names",
    "card_set_names",
    "specific_effect_card_info",
];

/// カードIDをキーにする欄。カードごとの変化はこの3つの、同じidの項目を比べて決める。
const CARD_FIELDS: [&str; 3] = ["card_details", "cards", "specific_effect_card_info"];

/// `cards.json` の欄のうち比べないもの（取得の時刻）。
const UNCOMPARED_FIELDS: [&str; 1] = ["fetched_at"];

/// 一覧のページにあっても `cards.json` に写さない欄。
/// `stats_list` は全カードの数値から作り直せ、`result_error_code` はページごとの結果なので保存しない。
/// `format` と `fetched_at` は取得の道具が書く欄。
const UNSTORED_FIELDS: [&str; 4] = ["stats_list", "result_error_code", "format", "fetched_at"];

#[derive(Clone, Copy)]
enum FieldType {
    /// object。空の配列 `[]` を通してよい欄は [`empty_list_is_allowed`] が決める。
    Dict,
    Integer,
    Array,
}

impl FieldType {
    fn matches(self, value: &Value) -> bool {
        match self {
            // boolは数ではない。`count: true` を通さない。
            FieldType::Integer => value.is_i64() || value.is_u64(),
            FieldType::Dict => value.is_object(),
            FieldType::Array => value.is_array(),
        }
    }

    fn name(self) -> &'static str {
        match self {
            FieldType::Dict => "dict",
            FieldType::Integer => "int",
            FieldType::Array => "list",
        }
    }
}

/// 対戦形式の絞り込み。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    All,
    Rotation,
    Unlimited,
}

impl Format {
    /// `cards.json` の `format` の欄に書く名前。
    pub fn name(self) -> &'static str {
        match self {
            Format::All => "all",
            Format::Rotation => "rotation",
            Format::Unlimited => "unlimited",
        }
    }
}

impl FromStr for Format {
    type Err = String;

    fn from_str(text: &str) -> Result<Format, String> {
        match text {
            "all" => Ok(Format::All),
            "rotation" => Ok(Format::Rotation),
            "unlimited" => Ok(Format::Unlimited),
            other => Err(format!(
                "the format must be all, rotation or unlimited: {other}"
            )),
        }
    }
}

/// カードの取得で何を取るか。取得先と間隔は [`Connection`]、ディレクトリは引数で渡す。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardsRequest {
    pub format: Format,
    /// 取得する言語。英語版は `*_en` のディレクトリに書く。
    pub lang: DataLang,
    /// 足りない画像も取る。英語版の画像は取らない。
    pub images: bool,
    /// 保存してある一覧より短い一覧で置き換えてよい（ローテーションの変更などの意図した縮小）。
    pub allow_shrink: bool,
    /// 変わっていないカードの詳細も取り直す。
    pub refetch_details: bool,
}

/// 取れなかった詳細。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailFailure {
    pub card_id: String,
    pub reason: String,
}

/// 変わったカードと、変わった欄。欄は `card_details.common.cost` のように、カードIDの下を `.` でつないだパス。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardChange {
    pub id: String,
    pub fields: Vec<String>,
}

/// カードの一覧を手元の `cards.json` と比べたもの。idはどれも文字列の順。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardsReport {
    pub format: Format,
    /// 手元の `cards.json` の形式。ファイルが無いか読めなければ `None`。
    pub stored_format: Option<Format>,
    /// 比べる `cards.json` があったか（形式が違えば無いのと同じ）。
    pub stored: bool,
    /// `CARD_FIELDS` のどれかに増えたid（一覧のカード・トークン・クレストなどの形）。
    pub added: Vec<String>,
    pub changed: Vec<CardChange>,
    pub removed: Vec<String>,
    /// カードセットの（id、名前）。
    pub added_sets: Vec<(String, String)>,
    pub removed_sets: Vec<(String, String)>,
    /// 名前の変わったセットの（id、新しい名前）。
    pub renamed_sets: Vec<(String, String)>,
    /// カードごとでもセットでもない欄のうち変わったもの（`sort_card_id_list`・`tribe_names`・`count` など）。
    /// サイトが返した知らないトップレベルの欄も、増えた・消えた・変わったときにここに出る。
    pub other_changes: Vec<String>,
    /// 保存してある一覧より短い：（前、後）の枚数。同じ形式のときだけ比べる。
    pub shrink: Option<(usize, usize)>,
    /// 取り込みで取る詳細の数。たどった先の詳細は、取るまで分からないので含まない。
    pub details: usize,
    /// 取り込みで取る画像の数（頼んだときだけ）。
    pub images: usize,
}

impl CardsReport {
    /// `cards.json` を書き換えるか。比べる手元が無い（初めての取得か、形式が違う）なら書く。
    pub fn list_changed(&self) -> bool {
        !self.stored
            || !self.added.is_empty()
            || !self.changed.is_empty()
            || !self.removed.is_empty()
            || !self.added_sets.is_empty()
            || !self.removed_sets.is_empty()
            || !self.renamed_sets.is_empty()
            || !self.other_changes.is_empty()
    }

    /// 書くものも取るものも無い。
    pub fn is_unchanged(&self) -> bool {
        !self.list_changed() && self.details == 0 && self.images == 0
    }

    /// 取り込みで一覧の1ページ目を問い直す数（書き換えるときだけ1）。
    pub fn list_recheck(&self) -> usize {
        usize::from(self.list_changed())
    }
}

/// 取り込みの後に知らせること。`failed_details` か `check_failure` があれば、呼び出し元は失敗として終える。
#[derive(Debug, Default)]
pub struct CardsOutcome {
    /// `cards.json` を書き換えたか。
    pub written: bool,
    /// 取って書いた詳細のid（取った順）。
    pub fetched_details: Vec<String>,
    /// 取れなかった詳細。
    /// 数えるのは一覧を書いたかどうかによらず、`cards.json` を書き換えるのは一覧が変わったときだけ。
    pub failed_details: Vec<DetailFailure>,
    /// `cards.json` の変換か、変換したデータから目録を組む段で失敗した理由。
    /// 一覧を書き換えなかった回も手元の `cards.json` を検査する。
    /// 検査に失敗してもファイルはそのまま。
    pub check_failure: Option<FetchError>,
}

impl CardsOutcome {
    pub fn ok(&self) -> bool {
        self.failed_details.is_empty() && self.check_failure.is_none()
    }
}

/// 公式APIの応答の `data`。サイトが無いと言うなら `Missing`。
enum Fetched {
    Ok(Value),
    Missing(String),
    Failed(String),
}

impl Fetched {
    fn detail(&self) -> &str {
        match self {
            Fetched::Ok(_) => "",
            Fetched::Missing(why) | Fetched::Failed(why) => why,
        }
    }
}

/// 公式APIの応答を取る。
/// 404と、`data_headers.result_code` が1でない応答は、サイトに渡すものが無いことを表す（詳細の無いカード）。
/// 再試行しない。
fn fetch_json(conn: &mut Connection, url: &str, lang: DataLang, log: Log) -> Fetched {
    match conn.attempt(url, &[("Lang", code(lang))], true, log, |body| {
        site::parse_json(&body)
    }) {
        Attempt::NotFound => Fetched::Missing("HTTP 404".to_string()),
        Attempt::Failed(why) => Fetched::Failed(why),
        Attempt::Ok(payload) => answer_of(url, payload, log),
    }
}

fn answer_of(url: &str, payload: Value, log: Log) -> Fetched {
    let Value::Object(mut payload) = payload else {
        return Fetched::Failed("the top-level JSON is not an object".to_string());
    };
    let code = payload
        .get("data_headers")
        .and_then(|headers| headers.get("result_code"))
        .and_then(Value::as_i64);
    let shown = code.map_or("None".to_string(), |code| code.to_string());
    if let Some(code) = code
        && code != 1
    {
        log(&format!("[{code}] The site reports a failure ({url})"));
        return Fetched::Missing(format!("result_code {code}"));
    }
    match payload.remove("data") {
        None | Some(Value::Null) => {
            log(&format!("[{shown}] No data in the answer: {url}"));
            Fetched::Missing(format!("no data (result_code {shown})"))
        }
        Some(data) => Fetched::Ok(data),
    }
}

/// 一覧の辞書が `lang` の言語でない点。辞書の印（`skill_names`）を照らす。
fn list_language_problems(data: &Value, lang: DataLang) -> Vec<String> {
    let Some(data) = data.as_object() else {
        return vec!["data is not an object".to_string()];
    };
    let names = data.get("skill_names").and_then(Value::as_object);
    let mut problems = Vec::new();
    for (key, expected) in list_markers(lang) {
        let got = names
            .and_then(|names| names.get(key))
            .and_then(Value::as_str);
        if got != Some(expected) {
            let shown = got.map_or("None".to_string(), |text| format!("{text:?}"));
            problems.push(format!(
                "data.skill_names[\"{key}\"] is {shown}, not {expected:?}"
            ));
        }
    }
    problems
}

/// 詳細の辞書が `lang` の言語でない点。辞書の印（`tribe_names`）を照らす。
fn detail_language_problems(data: &Value, lang: DataLang) -> Vec<String> {
    let (key, expected) = detail_marker(lang);
    let got = data
        .get("tribe_names")
        .and_then(Value::as_object)
        .and_then(|names| names.get(key))
        .and_then(Value::as_str);
    if got == Some(expected) {
        return Vec::new();
    }
    let shown = got.map_or("None".to_string(), |text| format!("{text:?}"));
    vec![format!(
        "data.tribe_names[\"{key}\"] is {shown}, not {expected:?} (the detail language is unconfirmed)"
    )]
}

/// 応答が要求した言語でない。何も書かずに止める。
fn language_error(what: &str, lang: DataLang, url: &str, problems: &[String]) -> SiteError {
    SiteError::Language(format!(
        "the {what} is not in {} ({url}): {}. Nothing is written; the site may be ignoring `Lang: {}`",
        name(lang),
        problems.join("; "),
        code(lang)
    ))
}

/// ページの版を表す欄の1行の要約。取得中の版の変化の診断に使う。
fn short_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "None".to_string(),
        Some(Value::Bool(true)) => "true".to_string(),
        Some(Value::Bool(false)) => "false".to_string(),
        Some(Value::Object(map)) => format!("{} items", map.len()),
        Some(Value::Array(list)) => format!("{} items", list.len()),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

/// 最初のページと違う点（取得中にサイトの版が変わった場合）。
fn page_disagreements(first: &Map<String, Value>, page: &Map<String, Value>) -> Vec<String> {
    VERSION_FIELDS
        .iter()
        .filter(|name| first.get(**name) != page.get(**name))
        .map(|name| {
            format!(
                "{name}: {} -> {}",
                short_value(first.get(*name)),
                short_value(page.get(*name))
            )
        })
        .collect()
}

/// cardListのページの欄と型の問題。
fn page_problems(page: &Value, page_index: usize, offset: usize) -> Vec<String> {
    let Value::Object(page) = page else {
        return vec![format!(
            "page {page_index} (offset={offset}): data is not an object"
        )];
    };
    let mut problems = Vec::new();
    for (name, want) in PAGE_FIELDS {
        match page.get(name) {
            None => problems.push(format!("{name} is missing")),
            Some(value) if !want.matches(value) => {
                if !empty_list_is_allowed(name, page, value) {
                    problems.push(format!(
                        "{name} has the wrong type ({}, expected {})",
                        json_type(value),
                        want.name()
                    ));
                }
            }
            Some(_) => {}
        }
    }
    problems
}

/// 辞書の欄に空の配列 `[]` を書いてよいか。
/// `card_details` と `cards` は空のページ（並びが空）だけ、`specific_effect_card_info` と `skill_replace_text_names` はどのページでもよい（公式の形）。
fn empty_list_is_allowed(name: &str, page: &Map<String, Value>, value: &Value) -> bool {
    if !value.as_array().is_some_and(Vec::is_empty) {
        return false;
    }
    match name {
        "card_details" | "cards" => page
            .get("sort_card_id_list")
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty),
        "specific_effect_card_info" | "skill_replace_text_names" => true,
        _ => false,
    }
}

fn json_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

fn read_json(path: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|err| err.to_string())?;
    serde_json::from_slice(&bytes).map_err(|err| err.to_string())
}

/// 辞書の欄の項目。object でなければ（空のページの `[]` を含む）空。
fn entries(value: Option<&Value>) -> impl Iterator<Item = (&String, &Value)> {
    value.and_then(Value::as_object).into_iter().flatten()
}

fn non_blank(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// カードの詳細とそのスタイルが指す画像のハッシュ。
fn image_hashes(card_detail: &Value) -> BTreeSet<String> {
    let mut hashes = BTreeSet::new();
    let mut check = |entry: &Value| {
        if !entry.is_object() {
            return;
        }
        // カードのスタイル（エクスチェンジ）は絵を "hash" / "evo_hash" と名付ける。
        for key in ["card_image_hash", "hash", "evo_hash"] {
            if let Some(hash) = non_blank(entry.get(key)) {
                hashes.insert(hash);
            }
        }
        for key in ["common", "evo"] {
            let parts: Vec<&Value> = match entry.get(key) {
                Some(Value::Array(list)) => list.iter().collect(),
                Some(other) => vec![other],
                None => Vec::new(),
            };
            for part in parts {
                if let Some(hash) = non_blank(part.get("card_image_hash")) {
                    hashes.insert(hash);
                }
            }
        }
    };
    check(card_detail);
    if let Some(Value::Array(styles)) = card_detail.get("style_card_list") {
        for style in styles {
            check(style);
        }
    }
    hashes
}

/// `cards` の辞書（card_id -> 関連情報）からトークンと関連カードのidを集める。
fn referenced_ids(cards: Option<&Value>) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for (_, info) in entries(cards) {
        for key in ["related_card_ids", "specific_effect_card_ids"] {
            if let Some(Value::Array(refs)) = info.get(key) {
                for reference in refs {
                    if let Some(id) = id_text(reference) {
                        ids.insert(id);
                    }
                }
            }
        }
    }
    ids
}

/// 参照のidを文字列にする。空・0・nullは数えない（偽の値は参照ではない）。
fn id_text(value: &Value) -> Option<String> {
    match value {
        Value::Number(n) if n.as_f64() != Some(0.0) => Some(n.to_string()),
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Bool(true) => Some("True".to_string()),
        _ => None,
    }
}

/// [`probe`] が見たもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeReport {
    pub format: Format,
    /// その形式の一覧の合計（トークンを含む）。`format` が `All` なら全体、`Rotation` ならローテーションの数。
    pub count: i64,
    /// カードセットの（id、名前）。idの順。
    pub sets: Vec<(String, String)>,
    /// ディレクトリの `cards.json` と比べたもの。ディレクトリを渡さないか、読めなければ `None`。
    pub stored: Option<StoredComparison>,
}

/// 保存してある一覧と、サイトの今の一覧の違い。
/// セットの差は、保存してある一覧が今の形式と同じ（`same_format`）ときだけ取る。
/// 違えば枚数と形式だけを持ち、差は空。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredComparison {
    /// 保存してある `cards.json` の `count`（トークンを含む総数）。無ければ `None`。
    pub count: Option<usize>,
    /// 保存してある一覧の形式（`format` の欄）。
    pub format: Option<String>,
    /// 保存してある一覧の形式が今問うた形式と同じか。違えば数もセットも比べられない。
    pub same_format: bool,
    pub added_sets: Vec<(String, String)>,
    pub removed_sets: Vec<(String, String)>,
    pub renamed_sets: Vec<(String, String)>,
}

fn sets_of(value: Option<&Value>) -> Vec<(String, String)> {
    let mut sets: Vec<(String, String)> = entries(value)
        .map(|(key, value)| (key.clone(), plain_value(value)))
        .collect();
    sets.sort();
    sets
}

/// セットの（増えた、消えた、名前の変わった）。
type SetChanges = (
    Vec<(String, String)>,
    Vec<(String, String)>,
    Vec<(String, String)>,
);

fn set_changes(old: &[(String, String)], new: &[(String, String)]) -> SetChanges {
    let name_in = |list: &[(String, String)], key: &str| {
        list.iter()
            .find(|(id, _)| id == key)
            .map(|(_, name)| name.clone())
    };
    let added = new
        .iter()
        .filter(|(id, _)| name_in(old, id).is_none())
        .cloned()
        .collect();
    let removed = old
        .iter()
        .filter(|(id, _)| name_in(new, id).is_none())
        .cloned()
        .collect();
    let renamed = new
        .iter()
        .filter(|(id, name)| name_in(old, id).is_some_and(|old| old != *name))
        .cloned()
        .collect();
    (added, removed, renamed)
}

/// 一覧のカードの数（トークンを除く）。
/// Python の道具の `sort_card_id_list` はトークンを含まず、Rust の取得は含むので、どちらの形でも同じ数え方にする。
fn non_token_count(payload: &Map<String, Value>) -> usize {
    let details = payload.get("card_details").and_then(Value::as_object);
    payload
        .get("sort_card_id_list")
        .and_then(Value::as_array)
        .map_or(0, |ids| {
            ids.iter()
                .filter(|id| {
                    let key = id.to_string();
                    !details
                        .and_then(|details| details.get(&key))
                        .and_then(|card| card.get("common"))
                        .and_then(|common| common.get("is_token"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                })
                .count()
        })
}

/// サイトに1回だけ問い、何も書かない。
/// サイトが更新されたかを見るのに使う。
/// `stored` は比べるデータディレクトリ（`cards.json` のあるディレクトリ）。
pub fn probe(
    conn: &mut Connection,
    format: Format,
    lang: DataLang,
    stored: Option<&Path>,
    log: Log,
) -> Result<ProbeReport, SiteError> {
    let url = conn.site().card_list(0, format);
    log(&format!("request: 1 ({url})"));
    let data = match fetch_json(conn, &url, lang, log) {
        Fetched::Ok(data @ Value::Object(_)) => data,
        other => {
            return Err(SiteError::Request(format!(
                "the probe request failed (nothing written): {}",
                other.detail()
            )));
        }
    };
    let problems = page_problems(&data, 1, 0);
    if !problems.is_empty() {
        return Err(SiteError::Shape(format!(
            "the site shape may have changed: {} (check crates/raw/src/raw.rs; nothing written)",
            problems.join(", ")
        )));
    }
    let language = list_language_problems(&data, lang);
    if !language.is_empty() {
        return Err(language_error("list", lang, &url, &language));
    }
    let sets = sets_of(data.get("card_set_names"));
    let mut comparison = None;
    if let Some(dir) = stored {
        let path = dir.join(cards_file(lang));
        if path.exists() {
            match read_json(&path) {
                Ok(old) => {
                    let old_format = old.get("format").and_then(Value::as_str);
                    let same_format = old_format == Some(format.name());
                    // 形式の違う一覧とは差を取らない（ローテーションの一覧に無いセットは消えたのではない）。
                    let old_sets = if same_format {
                        sets_of(old.get("card_set_names"))
                    } else {
                        sets.clone()
                    };
                    let (added_sets, removed_sets, renamed_sets) = set_changes(&old_sets, &sets);
                    comparison = Some(StoredComparison {
                        count: old
                            .get("count")
                            .and_then(Value::as_u64)
                            .map(|count| count as usize),
                        format: old_format.map(str::to_string),
                        same_format,
                        added_sets,
                        removed_sets,
                        renamed_sets,
                    });
                }
                Err(err) => log(&format!(
                    "[WARN] cannot read {}; not comparing with the stored list: {err}",
                    path.display()
                )),
            }
        }
    }
    Ok(ProbeReport {
        format,
        count: data["count"].as_i64().unwrap_or(0),
        sets,
        stored: comparison,
    })
}

fn plain_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// historyのファイルの取得の時刻。`:` を落とし、`+` を `_` にする。
fn stamp_of(fetched_at: &str) -> String {
    fetched_at.replace(':', "").replace('+', "_")
}

/// ファイルの `fetched_at`。記録が無ければファイルの更新日時。
fn fetched_at_of(path: &Path, data: Option<&Value>) -> std::io::Result<String> {
    if let Some(value) = data.and_then(|data| data.get("fetched_at"))
        && is_truthy(value)
    {
        return Ok(plain_value(value));
    }
    let modified = std::fs::metadata(path)?.modified()?;
    Ok(Instant::of(modified).iso())
}

fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(list) => !list.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// 置き換える前に、前の `<kind>.json` を `history/<kind>-<fetched_at>.json` として残す。
///
/// サイトは今の状態しか返さない。
/// この記録は、後から過去の版を作り直す元になる（弱体化・強化・エラッタ・書き直された用語）。
/// ファイルの時刻（古いファイルの取得の時刻）を保つ。
/// `history` は言語ごとの前の版のディレクトリ。
fn archive_previous(path: &Path, history: &Path) -> std::io::Result<Option<PathBuf>> {
    if !path.exists() {
        return Ok(None);
    }
    let data = read_json(path).ok();
    let fetched_at = fetched_at_of(path, data.as_ref())?;
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let dest = history.join(format!("{stem}-{}.json", stamp_of(&fetched_at)));
    if !dest.exists() {
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::copy(path, &dest)?;
        let modified = std::fs::metadata(path)?.modified()?;
        std::fs::File::options()
            .write(true)
            .open(&dest)?
            .set_modified(modified)?;
    }
    Ok(Some(dest))
}

/// 古いファイルを残し、新しいものを書く。
fn replace_with_history(
    path: &Path,
    history: &Path,
    data: &Value,
    log: Log,
) -> Result<(), SiteError> {
    let archived = archive_previous(path, history).map_err(|err| save_error(path, &err))?;
    site::atomic_write(path, &site::json_bytes(data, 2)).map_err(|err| save_error(path, &err))?;
    match archived {
        Some(dest) => log(&format!(
            "wrote {} (the previous one is kept as {})",
            path.display(),
            dest.display()
        )),
        None => log(&format!("wrote {} (no previous version)", path.display())),
    }
    Ok(())
}

/// `data` の前に取得の時刻を足したもの。
fn stamped(data: &Map<String, Value>) -> Value {
    let mut out = Map::new();
    out.insert("fetched_at".to_string(), json!(Instant::now().iso()));
    for (key, value) in data {
        out.insert(key.clone(), value.clone());
    }
    Value::Object(out)
}

/// 保存してある `cards.json`（`dir` の中）が指す画像のうち、無いものを取る。
/// 一覧は取らない。
/// 英語版の画像は取らない。
pub fn fetch_missing_images(
    conn: &mut Connection,
    dir: &Path,
    lang: DataLang,
    log: Log,
) -> Result<(), SiteError> {
    if lang == DataLang::En {
        return Err(SiteError::Settings(
            "the English fetch does not take the card images (only the Japanese fetch does)"
                .to_string(),
        ));
    }
    let path = dir.join(cards_file(lang));
    let existing = read_json(&path)
        .map_err(|err| SiteError::Stored(format!("cannot read {}: {err}", path.display())))?;
    // 壊れた取得物を空の一覧として黙って通さない。
    if !existing.is_object() {
        return Err(SiteError::Stored(format!(
            "cannot read {}: the top-level JSON is not an object",
            path.display()
        )));
    }
    // 欄が無ければ空の一覧として扱う。あって object でなければ壊れた取得物。
    let details = match existing.get("card_details") {
        None => Value::Object(Map::new()),
        Some(details) if details.is_object() => details.clone(),
        Some(_) => {
            return Err(SiteError::Stored(format!(
                "cannot read {}: card_details is not an object",
                path.display()
            )));
        }
    };
    download_images(conn, dir, &details, log)
}

/// 用語集かキーワードを手元と比べた結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TermsChange {
    /// 手元に無い。
    New,
    Changed,
    Unchanged,
    /// 取れなかった。理由。
    NotFetched(String),
}

/// キーワードか用語集の、1回の取り込みの結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TermsFile {
    /// 変わっていたので置き換えた（前の版があれば `history/` に残した）。
    Replaced,
    /// 変わっていないので書いていない。
    Unchanged,
    /// 取れなかったので書き換えていない。理由。
    Kept(String),
}

/// 取り込みでそれぞれのファイルをどうしたか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TermsOutcome {
    /// `keywords.json`。
    pub keywords: TermsFile,
    /// `glossary.json`。
    pub glossary: TermsFile,
}

/// 取ったキーワードか用語集。
struct TermsFetch {
    /// 書くファイル。
    path: PathBuf,
    /// 取った `data`（取得の時刻を除く）。取れなければ `None`。
    data: Option<Map<String, Value>>,
    change: TermsChange,
}

/// キーワードと用語集を取って手元と比べたもの。2つは独立していて、取れなかったものは書き換えない。
pub(crate) struct TermsCheck {
    keywords: TermsFetch,
    glossary: TermsFetch,
    /// 前の版を残すディレクトリ（言語ごと）。
    history: PathBuf,
}

/// キーワードと用語集を取り、`dir` の手元と値で比べる。
/// 何も書かない。
/// 取れなかったものは [`TermsChange::NotFetched`] にして続ける（一覧とは独立している）。
pub(crate) fn check_terms(
    conn: &mut Connection,
    dir: &Path,
    lang: DataLang,
    log: Log,
) -> TermsCheck {
    let site = conn.site().clone();
    log("fetching keywords and glossary...");
    let mut fetch_one = |kind: &'static str, title: &str, url: String| {
        let data = match fetch_json(conn, &url, lang, log) {
            Fetched::Ok(Value::Object(data)) => data,
            other => {
                let detail = match &other {
                    Fetched::Ok(_) => "the data is not an object",
                    _ => other.detail(),
                };
                log(&format!(
                    "[WARN] could not fetch {title}; not rewriting it (the file stays as it is): {detail}"
                ));
                return TermsFetch {
                    path: dir.join(terms_file(kind, lang)),
                    data: None,
                    change: TermsChange::NotFetched(detail.to_string()),
                };
            }
        };
        let path = dir.join(terms_file(kind, lang));
        let change = if !path.exists() {
            TermsChange::New
        } else {
            match read_json(&path) {
                Ok(Value::Object(mut old)) => {
                    for field in UNCOMPARED_FIELDS {
                        old.remove(field);
                    }
                    if old == data {
                        TermsChange::Unchanged
                    } else {
                        TermsChange::Changed
                    }
                }
                _ => TermsChange::Changed,
            }
        };
        TermsFetch {
            path,
            data: Some(data),
            change,
        }
    };
    let keywords = fetch_one("keywords", "keyword descriptions", site.keywords());
    let glossary = fetch_one("glossary", "glossary", site.glossary());
    TermsCheck {
        keywords,
        glossary,
        history: dir.join(history_dir(lang)),
    }
}

impl TermsCheck {
    /// （キーワード、用語集）の変化。
    pub(crate) fn changes(&self) -> (TermsChange, TermsChange) {
        (self.keywords.change.clone(), self.glossary.change.clone())
    }

    /// 変わったものだけを置き換える。`Err` は書けなかったとき（[`SiteError::Save`]）だけ。
    pub(crate) fn write(self, log: Log) -> Result<TermsOutcome, SiteError> {
        let history = self.history;
        let mut write_one = |fetch: TermsFetch| -> Result<TermsFile, SiteError> {
            match (fetch.change, fetch.data) {
                (TermsChange::NotFetched(why), _) => Ok(TermsFile::Kept(why)),
                (TermsChange::Unchanged, _) => Ok(TermsFile::Unchanged),
                (_, Some(data)) => {
                    replace_with_history(&fetch.path, &history, &stamped(&data), log)?;
                    Ok(TermsFile::Replaced)
                }
                (_, None) => unreachable!("a fetched file always has its data"),
            }
        };
        let keywords = write_one(self.keywords)?;
        let glossary = write_one(self.glossary)?;
        Ok(TermsOutcome { keywords, glossary })
    }
}

/// 一覧を全ページ取って合わせたもの。
struct ListPages {
    /// 1ページ目の `data`。取り込みの前に問い直して、版が変わっていないかを比べる。
    first_page: Value,
    /// 書く `cards.json` の中身（取得の時刻を除く）。
    payload: Map<String, Value>,
}

/// ページをまたいでキーごとに合わせる欄を `into` に足す。
/// 同じキーの値が同じなら通し、違えば読んでいる間にサイトが変わったと見て止める（`cards` だけ [`CardsMerge`] の決まりで合わせる）。
fn merge_entries(
    field: &str,
    into: &mut Map<String, Value>,
    page: Option<&Value>,
    page_index: usize,
    offset: usize,
    file: &str,
) -> Result<(), SiteError> {
    for (key, value) in entries(page) {
        if let Some(seen) = into.get(key)
            && seen != value
        {
            return Err(SiteError::VersionChanged(format!(
                "the entry {key} of {field} has different values on page {page_index} (offset={offset}) \
                 than on an earlier page; the site may have changed during the list fetch. \
                 A mixed {file} is not written. Wait and fetch again (probe to look)"
            )));
        }
        into.insert(key.clone(), value.clone());
    }
    Ok(())
}

/// 一覧のページの知らないトップレベルの欄。
/// 取ったものをそのまま持ち、ページをまたいで値を合わせる。
/// object は [`merge_entries`] と同じくキーごとに足し、それ以外はどのページでも同じ値でなければならない。
/// object でない欄が前のページにあって後のページに無い場合と、後のページで初めて出る場合も、版の変化として止める。
#[derive(Default)]
struct UnknownFields {
    values: Map<String, Value>,
}

impl UnknownFields {
    /// 1ページ分を足す。知っている欄と写さない欄（[`UNSTORED_FIELDS`]）は飛ばす。
    fn merge(
        &mut self,
        page: &Map<String, Value>,
        page_index: usize,
        offset: usize,
        file: &str,
    ) -> Result<(), SiteError> {
        // object でない欄は、値の同じページだけに現れてはならない。
        // ページごとに値を作り直す欄（キーの立つページだけ辞書を持つなど）とは違う。
        for (name, value) in &self.values {
            if value.is_object() || page.contains_key(name) {
                continue;
            }
            return Err(unknown_field_missing(name, page_index, offset, file));
        }
        for (name, value) in page {
            if PAGE_FIELDS.iter().any(|(known, _)| known == name)
                || UNSTORED_FIELDS.contains(&name.as_str())
            {
                continue;
            }
            match self.values.get_mut(name) {
                None => {
                    if !value.is_object() && page_index > 1 {
                        return Err(unknown_field_appears_late(name, page_index, offset, file));
                    }
                    self.values.insert(name.clone(), value.clone());
                }
                Some(seen) if seen.is_object() && value.is_object() => {
                    let into = seen.as_object_mut().expect("checked above");
                    merge_entries(name, into, Some(value), page_index, offset, file)?;
                }
                Some(seen) if seen != value => {
                    return Err(SiteError::VersionChanged(format!(
                        "the top-level field {name} has different values on page {page_index} (offset={offset}) \
                         than on an earlier page; the site may have changed during the list fetch. \
                         A mixed {file} is not written. Wait and fetch again (probe to look)"
                    )));
                }
                Some(_) => {}
            }
        }
        Ok(())
    }
}

/// 前のページにあった object でない欄が、このページに無い。
fn unknown_field_missing(name: &str, page_index: usize, offset: usize, file: &str) -> SiteError {
    SiteError::VersionChanged(format!(
        "the top-level field {name} is on an earlier page but not on page {page_index} (offset={offset}); \
         the site may have changed during the list fetch. A mixed {file} is not written. \
         Wait and fetch again (probe to look)"
    ))
}

/// object でない欄が、後のページで初めて出た。
fn unknown_field_appears_late(
    name: &str,
    page_index: usize,
    offset: usize,
    file: &str,
) -> SiteError {
    SiteError::VersionChanged(format!(
        "the top-level field {name} first appears on page {page_index} (offset={offset}) and not on \
         page 1; the site may have changed during the list fetch. A mixed {file} is not written. \
         Wait and fetch again (probe to look)"
    ))
}

/// 一覧のページの `cards` を合わせる。
/// `cards` だけ決まりが違う。
/// あるカードの項目は、そのカードが `sort_card_id_list` に並ぶページで完全（`related_card_ids` などがそのカードの全部）になる。
/// 関連として出てくるページではその一部（そのページの関連に絞ったもの）になる。
/// 並ぶページの項目を書き、ほかのページの項目は欄ごとに部分集合なら通す。
/// どのページにも並ばない id の項目は、値が違えば止める。
#[derive(Default)]
struct CardsMerge {
    /// 並ぶページで見た項目（と、どのページにも並ばない id の最初の項目）。
    values: Map<String, Value>,
    /// 並ぶページで見た id。
    listed: HashSet<String>,
    /// 並ぶページ以外で見た項目（並ぶページが後でも同じ結果にするため、最後に突き合わせる）。
    partial: Vec<(String, usize, usize, Value)>,
}

impl CardsMerge {
    /// 1ページ分の `cards` を合わせる。`page_ids` はそのページの `sort_card_id_list`。
    fn merge(
        &mut self,
        cards: Option<&Value>,
        page_ids: &HashSet<String>,
        page_index: usize,
        offset: usize,
        file: &str,
    ) -> Result<(), SiteError> {
        for (id, value) in entries(cards) {
            if page_ids.contains(id) {
                self.values.insert(id.clone(), value.clone());
                self.listed.insert(id.clone());
            } else if self.listed.contains(id) {
                // 並ぶページを先に読んでいれば、その場で比べられる。
                if !entry_is_part_of(&self.values[id], value) {
                    return Err(cards_part_disagrees(id, page_index, offset, file));
                }
            } else {
                self.partial
                    .push((id.clone(), page_index, offset, value.clone()));
            }
        }
        Ok(())
    }

    /// 読み終えた後に、並ぶページより先に出た一部の項目を突き合わせる。
    fn finish(mut self, file: &str) -> Result<Map<String, Value>, SiteError> {
        for (id, page_index, offset, value) in self.partial {
            if self.listed.contains(&id) {
                if !entry_is_part_of(&self.values[&id], &value) {
                    return Err(cards_part_disagrees(&id, page_index, offset, file));
                }
            } else {
                match self.values.get(&id) {
                    Some(seen) if seen != &value => {
                        return Err(cards_differ(&id, page_index, offset, file));
                    }
                    Some(_) => {}
                    None => {
                        self.values.insert(id, value);
                    }
                }
            }
        }
        Ok(self.values)
    }
}

/// `partial` が `full` に含まれるか。
/// id の並びの欄は部分集合なら含まれるとし、それ以外の欄は同じ値でなければ含まれない。
fn entry_is_part_of(full: &Value, partial: &Value) -> bool {
    let (Some(full), Some(partial)) = (full.as_object(), partial.as_object()) else {
        return full == partial;
    };
    partial
        .iter()
        .all(|(key, value)| match (full.get(key), value) {
            (Some(Value::Array(full_ids)), Value::Array(ids)) => {
                ids.iter().all(|id| full_ids.contains(id))
            }
            (Some(full_value), value) => full_value == value,
            (None, _) => false,
        })
}

fn cards_part_disagrees(id: &str, page_index: usize, offset: usize, file: &str) -> SiteError {
    SiteError::VersionChanged(format!(
        "the cards entry of {id} on page {page_index} (offset={offset}) is not part of the complete \
         entry on the page where the card is listed; the site may have changed during the list fetch. \
         A mixed {file} is not written. Wait and fetch again (probe to look)"
    ))
}

fn cards_differ(id: &str, page_index: usize, offset: usize, file: &str) -> SiteError {
    SiteError::VersionChanged(format!(
        "the cards entry of {id} has different values on page {page_index} (offset={offset}) than on \
         an earlier page, and the card is not listed on any page; the site may have changed during the \
         list fetch. A mixed {file} is not written. Wait and fetch again (probe to look)"
    ))
}

/// 一覧（トークンを含む）の全ページを取り、そのまま合わせる。何も書かない。
fn fetch_list(
    conn: &mut Connection,
    format: Format,
    lang: DataLang,
    log: Log,
) -> Result<ListPages, SiteError> {
    let site = conn.site().clone();
    let file = cards_file(lang);
    let mut offset = 0usize;
    let mut total_count: Option<usize> = None;
    let mut card_details = Map::new();
    let mut sort_card_id_list: Vec<Value> = Vec::new();
    let mut listed_seen: HashSet<String> = HashSet::new();
    let mut cards_merge = CardsMerge::default();
    let mut unknown = UnknownFields::default();
    let mut merged: Vec<(&str, Map<String, Value>)> =
        DICT_FIELDS.iter().map(|key| (*key, Map::new())).collect();
    let mut page_index = 1usize;
    let mut first_page: Option<Map<String, Value>> = None;
    loop {
        let url = site.card_list(offset, format);
        let data = match fetch_json(conn, &url, lang, log) {
            Fetched::Ok(data) => data,
            other => {
                return Err(SiteError::Request(format!(
                    "could not fetch page {page_index} of the list (offset={offset}): {}. \
                     {file} is not written from a partial list",
                    other.detail()
                )));
            }
        };
        let problems = page_problems(&data, page_index, offset);
        if !problems.is_empty() {
            return Err(SiteError::Shape(format!(
                "the site shape may have changed (page {page_index}, offset={offset}): {}. \
                 Check crates/raw/src/raw.rs",
                problems.join(", ")
            )));
        }
        let language = list_language_problems(&data, lang);
        if !language.is_empty() {
            return Err(language_error("list", lang, &url, &language));
        }
        let Value::Object(data) = data else {
            unreachable!("page_problems accepts only an object");
        };
        // 一覧のページはサイトの同じ版。
        // 食い違えば、ページを読んでいる間にサイトが更新された（新しいセット）。
        // 何も書かない。
        match &first_page {
            None => first_page = Some(data.clone()),
            Some(first) => {
                let disagreements = page_disagreements(first, &data);
                if !disagreements.is_empty() {
                    return Err(SiteError::VersionChanged(format!(
                        "the site version may have changed during the list fetch \
                         (page 1 and page {page_index}, offset={offset}): {}. \
                         A mixed {file} is not written. Wait and fetch again (probe to look)",
                        disagreements.join(", ")
                    )));
                }
            }
        }

        let total = match total_count {
            Some(total) => total,
            None => {
                let count = data["count"].as_i64().unwrap_or(0);
                if count <= 0 {
                    return Err(SiteError::Shape(format!(
                        "the list count is {count} cards ({file} is not written from an empty list)"
                    )));
                }
                total_count = Some(count as usize);
                count as usize
            }
        };
        let total_pages = total.div_ceil(PAGE_SIZE).max(1);
        log(&format!("page {page_index}/{total_pages}"));

        let page_details = data.get("card_details").and_then(Value::as_object);
        // ページをまたいで同じidが出るのは正常（関連トークンなど）。値が違えば版の変化。
        merge_entries(
            "card_details",
            &mut card_details,
            data.get("card_details"),
            page_index,
            offset,
            &file,
        )?;
        if let Some(Value::Array(ids)) = data.get("sort_card_id_list") {
            for id in ids {
                let key = id.to_string();
                // 並べたカードの詳細が無いページは、欄の消失として書かない。
                if !page_details.is_some_and(|details| details.contains_key(&key)) {
                    return Err(SiteError::Shape(format!(
                        "page {page_index} (offset={offset}) lists card {key} but its card_details has no entry for it \
                         ({file} is not written from a page with a missing card)"
                    )));
                }
                sort_card_id_list.push(id.clone());
                if !listed_seen.insert(key) {
                    return Err(SiteError::VersionChanged(format!(
                        "the same card appeared twice during the list fetch (page {page_index}, offset={offset}). \
                         The site version may have changed and shifted the order; a mixed {file} is not written"
                    )));
                }
            }
        }
        let page_ids: HashSet<String> = data
            .get("sort_card_id_list")
            .and_then(Value::as_array)
            .map(|ids| ids.iter().filter_map(id_text).collect())
            .unwrap_or_default();
        cards_merge.merge(data.get("cards"), &page_ids, page_index, offset, &file)?;
        unknown.merge(&data, page_index, offset, &file)?;
        for (key, into) in &mut merged {
            merge_entries(key, into, data.get(*key), page_index, offset, &file)?;
        }

        offset += PAGE_SIZE;
        page_index += 1;
        if offset >= total {
            break;
        }
    }
    let total = total_count.unwrap_or(0);
    if sort_card_id_list.len() != total {
        return Err(SiteError::Shape(format!(
            "the list size does not match: collected {} cards, page 1 count {total}",
            sort_card_id_list.len()
        )));
    }

    let mut payload = Map::new();
    payload.insert("format".to_string(), json!(format.name()));
    payload.insert("count".to_string(), json!(total));
    payload.insert("card_details".to_string(), Value::Object(card_details));
    payload.insert(
        "sort_card_id_list".to_string(),
        Value::Array(sort_card_id_list),
    );
    payload.insert(
        "cards".to_string(),
        Value::Object(cards_merge.finish(&file)?),
    );
    for (key, value) in merged {
        payload.insert(key.to_string(), Value::Object(value));
    }
    if !unknown.values.is_empty() {
        let names: Vec<&str> = unknown.values.keys().map(String::as_str).collect();
        log(&format!(
            "[WARN] the list has top-level fields this tool does not know; they are kept as they are: {}",
            names.join(", ")
        ));
        for (name, value) in unknown.values {
            payload.insert(name, value);
        }
    }
    Ok(ListPages {
        first_page: Value::Object(first_page.unwrap_or_default()),
        payload,
    })
}

/// 2つの値の違うパスを `out` に足す。object はキーごとに降り、それ以外（並びを含む）は丸ごと比べる。
fn changed_paths(prefix: &str, old: Option<&Value>, new: Option<&Value>, out: &mut Vec<String>) {
    match (old, new) {
        (Some(Value::Object(old)), Some(Value::Object(new))) => {
            let keys: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
            for key in keys {
                changed_paths(&format!("{prefix}.{key}"), old.get(key), new.get(key), out);
            }
        }
        (old, new) if old != new => out.push(prefix.to_string()),
        _ => {}
    }
}

/// 手元の一覧とサイトの一覧のカードごとの違い：（増えた、変わった、消えた）。
fn card_changes(old: &Map<String, Value>, new: &Map<String, Value>) -> CardDiff {
    let ids_of = |cards: &Map<String, Value>| -> BTreeSet<String> {
        CARD_FIELDS
            .iter()
            .flat_map(|field| entries(cards.get(*field)).map(|(id, _)| id.clone()))
            .collect()
    };
    let old_ids = ids_of(old);
    let new_ids = ids_of(new);
    let mut diff = CardDiff::default();
    for id in new_ids.union(&old_ids) {
        match (old_ids.contains(id), new_ids.contains(id)) {
            (false, true) => diff.added.push(id.clone()),
            (true, false) => diff.removed.push(id.clone()),
            _ => {
                let mut fields = Vec::new();
                for field in CARD_FIELDS {
                    changed_paths(
                        field,
                        old.get(field).and_then(|map| map.get(id)),
                        new.get(field).and_then(|map| map.get(id)),
                        &mut fields,
                    );
                }
                if !fields.is_empty() {
                    diff.changed.push(CardChange {
                        id: id.clone(),
                        fields,
                    });
                }
            }
        }
    }
    diff
}

#[derive(Default)]
struct CardDiff {
    added: Vec<String>,
    changed: Vec<CardChange>,
    removed: Vec<String>,
}

/// カードごとでもセットでもない欄のうち、値の違うもの（取得の時刻を除く）。
/// 知らないトップレベルの欄も、増えた・消えた・変わったときにここに出る。
fn other_changes(old: &Map<String, Value>, new: &Map<String, Value>) -> Vec<String> {
    let keys: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    keys.into_iter()
        .filter(|key| {
            !CARD_FIELDS.contains(&key.as_str())
                && !UNCOMPARED_FIELDS.contains(&key.as_str())
                && key.as_str() != "card_set_names"
        })
        .filter(|key| old.get(*key) != new.get(*key))
        .cloned()
        .collect()
}

/// `details/<id>.json`。
fn detail_path(details_dir: &Path, id: &str) -> PathBuf {
    details_dir.join(format!("{id}.json"))
}

/// 手元の詳細を取り直すか。
/// 詳細は自分のほかに関連するカード（トークンなど）と、そのカードの形（`specific_effect_card_info`）を含むので、含む項目のどれかが一覧と違うか、変わったカード（`touched`）を含めば古い。
fn cached_detail_is_stale(
    id: &str,
    cached: &Value,
    listed: &Map<String, Value>,
    forms: &Map<String, Value>,
    touched: &BTreeSet<String>,
) -> bool {
    let Some(cached_details) = cached.get("card_details").and_then(Value::as_object) else {
        return true;
    };
    if !cached_details.contains_key(id) {
        return true;
    }
    cached_details.iter().any(|(key, value)| {
        touched.contains(key) || listed.get(key).is_some_and(|listed| listed != value)
    }) || entries(cached.get("cards")).any(|(key, _)| touched.contains(key))
        || entries(cached.get("specific_effect_card_info")).any(|(key, value)| {
            touched.contains(key) || forms.get(key).is_some_and(|form| form != value)
        })
}

/// 取り込みで取る詳細：一覧のカードのうち、変わった・増えたもの、手元に無いもの、手元のものが古いもの（`refetch` ならすべて）と、一覧に無い参照先のうち手元に無いもの。
/// `specific_effect_card_info` の形のうち、一覧の `card_details` にレコードがある形だけ詳細を取る。
/// 並びは一覧の順。
fn detail_plan(
    payload: &Map<String, Value>,
    touched: &BTreeSet<String>,
    details_dir: &Path,
    refetch: bool,
) -> Vec<String> {
    let empty = Map::new();
    let listed = payload
        .get("card_details")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let form_values = payload
        .get("specific_effect_card_info")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let forms: HashSet<&String> = entries(payload.get("specific_effect_card_info"))
        .map(|(id, _)| id)
        .collect();
    let mut order: Vec<String> = payload
        .get("sort_card_id_list")
        .and_then(Value::as_array)
        .map(|ids| ids.iter().filter_map(id_text).collect())
        .unwrap_or_default();
    let mut ordered: HashSet<String> = order.iter().cloned().collect();
    for id in listed.keys() {
        if ordered.insert(id.clone()) {
            order.push(id.clone());
        }
    }
    let mut plan = Vec::new();
    let mut planned = HashSet::new();
    for id in order.into_iter().filter(|id| listed.contains_key(id)) {
        let wanted = refetch
            || touched.contains(&id)
            || match read_json(&detail_path(details_dir, &id)) {
                Ok(cached) => cached_detail_is_stale(&id, &cached, listed, form_values, touched),
                Err(_) => true,
            };
        if wanted && planned.insert(id.clone()) {
            plan.push(id);
        }
    }
    // 手元の詳細が持つ形（クレストなど）は、参照をたどる前に全部集める（読む順で変わらない）。
    // たどるのは今の一覧から届く詳細だけだが、除く形は手元の全ファイルから集めたものを使う。
    let mut cached_forms: HashSet<String> = HashSet::new();
    let mut paths: Vec<PathBuf> = std::fs::read_dir(details_dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    for path in paths {
        let Ok(detail) = read_json(&path) else {
            continue;
        };
        cached_forms
            .extend(entries(detail.get("specific_effect_card_info")).map(|(key, _)| key.clone()));
    }
    for reference in referenced_ids(payload.get("cards")) {
        if !listed.contains_key(&reference)
            && !forms.contains(&reference)
            && !cached_forms.contains(&reference)
            && (refetch || !detail_path(details_dir, &reference).exists())
            && planned.insert(reference.clone())
        {
            plan.push(reference);
        }
    }
    // 取った詳細の中で初めて見つけた参照先は、一覧の `cards` に無い。
    // その回に取れなかった参照先を次の回に取り直せるよう、今の一覧のカードと一覧の `cards` の参照先から始めて、手元の詳細の `related_card_ids` を推移的にたどる。
    // 一覧から外れた古い詳細や別形式の詳細は起点にしない（縮みや形式の切り替えの後に、関係の無い参照先を取りに行かない）。
    // 一覧の `card_details` に無い形には詳細が無いので、参照をたどる対象から除く。
    let mut pending: Vec<String> = listed.keys().cloned().collect();
    pending.extend(referenced_ids(payload.get("cards")));
    let mut visited: HashSet<String> = HashSet::new();
    while let Some(id) = pending.pop() {
        if !visited.insert(id.clone()) {
            continue;
        }
        let Ok(detail) = read_json(&detail_path(details_dir, &id)) else {
            continue;
        };
        for reference in related_ids(detail.get("cards")) {
            if listed.contains_key(&reference)
                || forms.contains(&reference)
                || cached_forms.contains(&reference)
            {
                continue;
            }
            if (refetch || !detail_path(details_dir, &reference).exists())
                && planned.insert(reference.clone())
            {
                plan.push(reference.clone());
            }
            pending.push(reference);
        }
    }
    plan
}

/// `cards` の `related_card_ids` が指す id。
/// `specific_effect_card_ids` が指す形には詳細が無いものもあるので、ここでは集めない。
fn related_ids(cards: Option<&Value>) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for (_, info) in entries(cards) {
        if let Some(Value::Array(refs)) = info.get("related_card_ids") {
            for reference in refs {
                if let Some(id) = id_text(reference) {
                    ids.insert(id);
                }
            }
        }
    }
    ids
}

/// 取り込みで取る画像のハッシュ（手元に無いもの）。
fn missing_images(card_details: Option<&Value>, images_dir: &Path) -> BTreeSet<String> {
    entries(card_details)
        .filter(|(_, detail)| detail.is_object())
        .flat_map(|(_, detail)| image_hashes(detail))
        .filter(|hash| !images_dir.join(format!("{hash}.png")).exists())
        .collect()
}

/// サイトの一覧を取り、`dir` の `cards.json` と比べたもの。取り込み（[`CardsCheck::prepare`]）が使う。
pub(crate) struct CardsCheck {
    request: CardsRequest,
    list: ListPages,
    report: CardsReport,
    plan: Vec<String>,
}

/// サイトの一覧を全ページ取り、`dir` の `cards.json` と詳細のキャッシュと比べる。何も書かない。
pub(crate) fn check_cards(
    conn: &mut Connection,
    dir: &Path,
    request: &CardsRequest,
    log: Log,
) -> Result<CardsCheck, SiteError> {
    // 英語版の画像は取らない（英語の絵は日本語と別の中身。目は日本語の画面を読む）。
    if request.lang == DataLang::En && request.images {
        return Err(SiteError::Settings(
            "the English fetch does not take the card images (only the Japanese fetch does)"
                .to_string(),
        ));
    }
    let file = cards_file(request.lang);
    let path = dir.join(&file);
    let stored: Option<Map<String, Value>> = if path.exists() {
        match read_json(&path) {
            Ok(Value::Object(old)) => Some(old),
            Ok(_) => {
                log(&format!(
                    "[WARN] {} is not an object; every card counts as new",
                    path.display()
                ));
                None
            }
            Err(err) => {
                log(&format!(
                    "[WARN] cannot read {}; every card counts as new: {err}",
                    path.display()
                ));
                None
            }
        }
    } else {
        None
    };
    let stored_format = stored
        .as_ref()
        .and_then(|old| old.get("format").and_then(Value::as_str))
        .and_then(|name| name.parse::<Format>().ok());
    if stored.is_some() && stored_format.is_none() {
        return Err(SiteError::Stored(format!(
            "{} has no format or an unknown format (the fetching tools write all, rotation or unlimited); \
             the store is not of a known shape ({file} was not rewritten)",
            path.display()
        )));
    }
    let list = fetch_list(conn, request.format, request.lang, log)?;
    // 手元の形式が要求と違うのは、サイトがカードを消したのではなく利用者が形式を切り替えたこと。
    // カードも弾も比べず、縮みも出さない（FAQの言語が違うときと同じ扱い）。
    let comparable = stored
        .as_ref()
        .filter(|_| stored_format == Some(request.format));
    if stored.is_some() && comparable.is_none() {
        log(&format!(
            "{file}: format differs ({} -> {}); not comparing the cards, the sets or the size",
            stored_format.map_or("unknown", Format::name),
            request.format.name()
        ));
    }
    let empty = Map::new();
    let new_count = non_token_count(&list.payload);
    let (diff, (added_sets, removed_sets, renamed_sets), other, shrink) =
        if let Some(old) = comparable {
            let old_count = non_token_count(old);
            (
                card_changes(old, &list.payload),
                set_changes(
                    &sets_of(old.get("card_set_names")),
                    &sets_of(list.payload.get("card_set_names")),
                ),
                other_changes(old, &list.payload),
                (new_count < old_count).then_some((old_count, new_count)),
            )
        } else if stored.is_none() {
            // 初めての取得。比べる手元が無いので、一覧の全部のカードと弾が「増えた」。
            (
                card_changes(&empty, &list.payload),
                set_changes(&[], &sets_of(list.payload.get("card_set_names"))),
                Vec::new(),
                None,
            )
        } else {
            // 手元の形式が違う。利用者が形式を切り替えただけなので、何も比べない。
            (CardDiff::default(), Default::default(), Vec::new(), None)
        };
    let touched: BTreeSet<String> = diff
        .added
        .iter()
        .chain(diff.removed.iter())
        .cloned()
        .chain(diff.changed.iter().map(|change| change.id.clone()))
        .collect();
    let plan = detail_plan(
        &list.payload,
        &touched,
        &dir.join(details_dir(request.lang)),
        request.refetch_details,
    );
    let images = if request.images {
        missing_images(list.payload.get("card_details"), &dir.join("images")).len()
    } else {
        0
    };
    let report = CardsReport {
        format: request.format,
        stored_format,
        stored: comparable.is_some(),
        added: diff.added,
        changed: diff.changed,
        removed: diff.removed,
        added_sets,
        removed_sets,
        renamed_sets,
        other_changes: other,
        shrink,
        details: plan.len(),
        images,
    };
    Ok(CardsCheck {
        request: request.clone(),
        list,
        report,
        plan,
    })
}

impl CardsCheck {
    pub(crate) fn report(&self) -> &CardsReport {
        &self.report
    }

    /// 許していない縮み。取り込みは要求を出す前にこれで止まる。
    pub(crate) fn shrink_error(&self) -> Option<SiteError> {
        let (old, new) = self.report.shrink?;
        if self.request.allow_shrink {
            return None;
        }
        let file = cards_file(self.request.lang);
        Some(SiteError::Shrink(format!(
            "the new list has fewer cards than {file}: {old} -> {new}. \
             The site may be unhealthy, or the format may be wrong (allow the shrink, --allow-shrink, if it is intended)"
        )))
    }

    /// 書く前に要るものを取る：一覧の1ページ目の問い直し（書き換えるときだけ）と詳細。
    /// 何も書かない。
    /// 確かめた後に版が変わったと分かれば [`SiteError::VersionChanged`]。
    pub(crate) fn prepare(
        self,
        conn: &mut Connection,
        dir: &Path,
        log: Log,
    ) -> Result<CardsPrepared, SiteError> {
        if let Some((old, new)) = self.report.shrink {
            log(&format!(
                "[shrink] {}: {old} -> {new} cards (replacing as the shrink is allowed)",
                cards_file(self.request.lang)
            ));
        }
        let write_list = self.report.list_changed();
        if write_list {
            // 確かめと取り込みの間にサイトが変わっていれば、確かめた一覧は古い。1ページ目で見る。
            let url = conn.site().card_list(0, self.request.format);
            match fetch_json(conn, &url, self.request.lang, log) {
                Fetched::Ok(page) if page == self.list.first_page => {}
                Fetched::Ok(_) => {
                    return Err(SiteError::VersionChanged(
                        "the site changed between the check and the apply (page 1 of the list differs). \
                         Nothing is written; check again"
                            .to_string(),
                    ));
                }
                other => {
                    return Err(SiteError::Request(format!(
                        "could not fetch page 1 of the list again before writing: {}. Nothing is written",
                        other.detail()
                    )));
                }
            }
        }
        let (details, failures) = fetch_details(
            conn,
            &self.plan,
            &self.list.payload,
            &dir.join(details_dir(self.request.lang)),
            self.request.lang,
            self.request.refetch_details,
            log,
        )?;
        Ok(CardsPrepared {
            request: self.request,
            payload: self.list.payload,
            write_list,
            details,
            failures,
        })
    }
}

/// 取った詳細の（id、`data`）と、取れなかった詳細。
type FetchedDetails = (Vec<(String, Value)>, Vec<DetailFailure>);

/// 詳細を取る。
/// たどった先の、一覧に無いidも取る。
/// 詳細が含むカードが一覧と食い違えば、確かめた後に版が変わったと見て止める。
/// 取った詳細はまだ書かない。
fn fetch_details(
    conn: &mut Connection,
    plan: &[String],
    payload: &Map<String, Value>,
    details_dir: &Path,
    lang: DataLang,
    refetch: bool,
    log: Log,
) -> Result<FetchedDetails, SiteError> {
    let site = conn.site().clone();
    let empty = Map::new();
    let listed = payload
        .get("card_details")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let mut queue: Vec<String> = plan.to_vec();
    let mut seen: HashSet<String> = queue.iter().cloned().collect();
    seen.extend(listed.keys().cloned());
    // 一覧・手元の詳細・取得した詳細から、要求しない形を集める。
    // 一覧の `card_details` にレコードがある形は、詳細を取るので除く。
    let recordless = |forms: Option<&Value>| -> Vec<String> {
        entries(forms)
            .map(|(id, _)| id.clone())
            .filter(|id| !listed.contains_key(id))
            .collect()
    };
    let mut known_forms: HashSet<String> = recordless(payload.get("specific_effect_card_info"))
        .into_iter()
        .collect();
    if let Ok(dir_entries) = std::fs::read_dir(details_dir) {
        for entry in dir_entries.flatten() {
            let Ok(detail) = read_json(&entry.path()) else {
                continue;
            };
            known_forms.extend(recordless(detail.get("specific_effect_card_info")));
        }
    }
    seen.extend(known_forms.iter().cloned());
    let mut fetched = Vec::new();
    let mut failures = Vec::new();
    let mut index = 0usize;
    while index < queue.len() {
        let id = queue[index].clone();
        index += 1;
        // 取得を待つ間に詳細が無い形と分かったIDは要求しない。すでに要求した分は最後に数え直す。
        if known_forms.contains(&id) {
            continue;
        }
        log(&format!("detail {index}/{}", queue.len()));
        let url = site.card_detail(&id);
        let data = match fetch_json(conn, &url, lang, log) {
            Fetched::Ok(data) => data,
            other => {
                failures.push(DetailFailure {
                    card_id: id,
                    reason: other.detail().to_string(),
                });
                continue;
            }
        };
        let language = detail_language_problems(&data, lang);
        if !language.is_empty() {
            return Err(language_error("card detail", lang, &url, &language));
        }
        let sub_details = data.get("card_details");
        // 要求したカードの項目が無いのは、一覧のカードでも一覧に無い参照先でも壊れた応答。
        if !entries(sub_details).any(|(key, _)| *key == id) {
            failures.push(DetailFailure {
                card_id: id,
                reason: "the detail does not include the card".to_string(),
            });
            continue;
        }
        // 詳細の `cards` は一覧と食い違ってよい（手元にもトークンの関連の項目で違うものがある）。
        // 版の変化は書き換える前の1ページ目の問い直しで見るので、ここは `card_details` の項目だけを比べる。
        for (key, value) in entries(sub_details) {
            if listed.get(key).is_some_and(|listed| listed != value) {
                return Err(SiteError::VersionChanged(format!(
                    "the detail of {id} disagrees with the list on card {key}: \
                     the site changed between the list and the details. Nothing is written; check again"
                )));
            }
        }
        // 形（`specific_effect_card_info`）も一覧と同じく、取った詳細と一覧で違えば版の変化。
        let listed_forms = payload
            .get("specific_effect_card_info")
            .and_then(Value::as_object);
        for (key, value) in entries(data.get("specific_effect_card_info")) {
            if listed_forms
                .and_then(|forms| forms.get(key))
                .is_some_and(|form| form != value)
            {
                return Err(SiteError::VersionChanged(format!(
                    "the detail of {id} disagrees with the list on form {key}: \
                     the site changed between the list and the details. Nothing is written; check again"
                )));
            }
        }
        // 取得した詳細から新たに分かった形も、一覧にレコードが無ければ要求しない。
        for form in recordless(data.get("specific_effect_card_info")) {
            seen.insert(form.clone());
            known_forms.insert(form);
        }
        let mut next: BTreeSet<String> = entries(sub_details).map(|(key, _)| key.clone()).collect();
        next.extend(referenced_ids(data.get("cards")));
        for new_id in next {
            if seen.insert(new_id.clone())
                && (refetch || !detail_path(details_dir, &new_id).exists())
            {
                queue.push(new_id);
            }
        }
        fetched.push((id, data));
    }
    // 取得中に詳細が無い形と分かったIDは失敗に数えない。
    failures.retain(|failure| !known_forms.contains(&failure.card_id));
    Ok((fetched, failures))
}

/// 取り込みで書くもの。取るものは取り終えている（画像を除く）。
pub(crate) struct CardsPrepared {
    request: CardsRequest,
    payload: Map<String, Value>,
    write_list: bool,
    details: Vec<(String, Value)>,
    failures: Vec<DetailFailure>,
}

/// 書いた一覧の詳細。画像は書く段で唯一ネットワークに出るので、最後にこれを取る。
pub(crate) struct CardsImages {
    card_details: Value,
}

impl CardsPrepared {
    /// 詳細を書き、一覧に差があれば `cards.json` を書き換える。差が無くても `cards.json` から目録を組んで検査する。
    /// 画像は取らない。
    /// 画像を頼まれていれば、そのための [`CardsImages`] を返す（書いた後に取る）。
    pub(crate) fn write(
        self,
        dir: &Path,
        log: Log,
    ) -> Result<(CardsOutcome, Option<CardsImages>), SiteError> {
        let details_dir = dir.join(details_dir(self.request.lang));
        let mut fetched_details = Vec::new();
        for (id, data) in self.details {
            let path = detail_path(&details_dir, &id);
            site::atomic_write(&path, &site::json_bytes(&data, 2))
                .map_err(|err| save_error(&path, &err))?;
            fetched_details.push(id);
        }
        let cards_path = dir.join(cards_file(self.request.lang));
        let failed_details = self.failures;
        if self.write_list {
            // 取れなかった詳細を手元に残すと、次の回は一覧に差が無いので「手元にある」と見られて取り直されない。
            // 一覧を書く前に消す。
            // 消せなければ一覧も書かずに止める。
            // 次の回は一覧の差で取り直す。
            // 消した後に一覧を書けずに止まっても、同じく次の回に取り直す。
            for failure in &failed_details {
                let path = detail_path(&details_dir, &failure.card_id);
                match std::fs::remove_file(&path) {
                    Ok(()) => log(&format!("removed the stale detail {}", path.display())),
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                    Err(err) => return Err(save_error(&path, &err)),
                }
            }
        }
        if self.write_list {
            let history = dir.join(history_dir(self.request.lang));
            replace_with_history(&cards_path, &history, &stamped(&self.payload), log)?;
        } else {
            log(&format!(
                "{}: no change (not rewritten)",
                cards_file(self.request.lang)
            ));
        }
        if !failed_details.is_empty() {
            let file = cards_file(self.request.lang);
            let list = if self.write_list {
                format!("{file} is written")
            } else {
                format!("{file} was not rewritten")
            };
            log(&"!".repeat(78));
            log(&format!(
                "!! could not fetch details for {} cards ({list}; the next fetch fills them in)",
                failed_details.len()
            ));
            for (shown, failure) in failed_details.iter().take(10).enumerate() {
                log(&format!(
                    "!!   {}. {}: {}",
                    shown + 1,
                    failure.card_id,
                    failure.reason
                ));
            }
            if failed_details.len() > 10 {
                log(&format!("!!   ... and {} more", failed_details.len() - 10));
            }
            log(&"!".repeat(78));
        }

        // 英語版は、日本語版の一覧とのカードIDの違いを知らせる（失敗にはしない）。
        if self.request.lang == DataLang::En {
            warn_english_ids(dir, &self.payload, log);
        }

        // サイトのデータ構造が変わった場合も、`cards.json` から目録を組めるか検査して異常を検出する。
        let check_failure = check_written(&cards_path, self.write_list, log);
        let images = self.request.images.then(|| CardsImages {
            card_details: self
                .payload
                .get("card_details")
                .cloned()
                .unwrap_or_else(|| Value::Object(Map::new())),
        });
        Ok((
            CardsOutcome {
                written: self.write_list,
                fetched_details,
                failed_details,
                check_failure,
            },
            images,
        ))
    }
}

impl CardsImages {
    /// 足りない画像を取る。取れなかった画像は飛ばす（次の実行が取り直す）。
    pub(crate) fn fetch(
        self,
        conn: &mut Connection,
        dir: &Path,
        log: Log,
    ) -> Result<(), SiteError> {
        download_images(conn, dir, &self.card_details, log)
    }
}

/// `cards.json` を変換して目録を組み、失敗した理由を返す。一覧を書き換えたかを示す `written` はログにだけ使う。
fn check_written(cards_path: &Path, written: bool, log: Log) -> Option<FetchError> {
    let name = cards_path
        .file_name()
        .map_or("cards.json", |name| name.to_str().unwrap_or("cards.json"))
        .to_string();
    log(&format!("checking the data shape (converting {name})..."));
    let bytes = match std::fs::read(cards_path) {
        Ok(bytes) => bytes,
        Err(err) => return Some(FetchError::Io(err)),
    };
    let failure: FetchError = match cardsim_raw::convert(bytes.as_slice()) {
        Ok((imported, report)) => {
            if !report.unknown_markup.is_empty() {
                let shown: Vec<String> = report
                    .unknown_markup
                    .iter()
                    .take(10)
                    .map(|(id, tag)| format!("{} {tag}", id.raw()))
                    .collect();
                log(&format!(
                    "[WARN] {} unknown text tags (the cards still convert; check crates/raw/src/text.rs): {}",
                    report.unknown_markup.len(),
                    shown.join(", ")
                ));
            }
            let count = imported.cards.len();
            // 変換では検出できないIDの重複なども検査する。
            match CardCatalog::from_import(imported) {
                Ok(_) => {
                    log(&format!("[OK] {name} converts ({count} cards)"));
                    return None;
                }
                Err(err) => err.into(),
            }
        }
        Err(err) => err.into(),
    };
    let which = if written { "written" } else { "stored" };
    log(&format!(
        "[FAIL] the {which} {name} does not convert: {failure} (the file is left as it is)"
    ));
    Some(failure)
}

/// 一覧のカードID（`sort_card_id_list`）。
fn listed_id_set(payload: &Map<String, Value>) -> BTreeSet<String> {
    payload
        .get("sort_card_id_list")
        .and_then(Value::as_array)
        .map(|ids| ids.iter().filter_map(id_text).collect())
        .unwrap_or_default()
}

/// 並びの先頭5件と、残りの数。
fn few(ids: &BTreeSet<String>) -> String {
    let mut text = ids.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
    if ids.len() > 5 {
        text.push_str(&format!(" … and {} more", ids.len() - 5));
    }
    text
}

/// 英語版の一覧のカードIDと、日本語版の `cards.json` のIDの違いを `[WARN]` で出す。
/// 失敗にはしない（日本語版が古いだけでもありうる）。
fn warn_english_ids(dir: &Path, payload: &Map<String, Value>, log: Log) {
    let english = listed_id_set(payload);
    let path = dir.join(cards_file(DataLang::Ja));
    if !path.exists() {
        log(&format!(
            "[WARN] no {} to compare the {} English card IDs with",
            cards_file(DataLang::Ja),
            english.len()
        ));
        return;
    }
    let japanese = match read_json(&path) {
        Ok(Value::Object(old)) => listed_id_set(&old),
        Ok(_) => {
            log(&format!(
                "[WARN] cannot compare the card IDs: {} is not an object",
                path.display()
            ));
            return;
        }
        Err(err) => {
            log(&format!(
                "[WARN] cannot read {}; not comparing the card IDs: {err}",
                path.display()
            ));
            return;
        }
    };
    if english == japanese {
        log(&format!(
            "[OK] the English list and {} have the same {} card IDs",
            cards_file(DataLang::Ja),
            english.len()
        ));
        return;
    }
    let name = cards_file(DataLang::Ja);
    let only_english: BTreeSet<String> = english.difference(&japanese).cloned().collect();
    let only_japanese: BTreeSet<String> = japanese.difference(&english).cloned().collect();
    let mut differences = Vec::new();
    if !only_english.is_empty() {
        differences.push(format!(
            "{} only in the English list ({})",
            only_english.len(),
            few(&only_english)
        ));
    }
    if !only_japanese.is_empty() {
        differences.push(format!(
            "{} only in {name} ({})",
            only_japanese.len(),
            few(&only_japanese)
        ));
    }
    log(&format!(
        "[WARN] the card IDs of the English list and {name} differ: {} English, {} Japanese; {}",
        english.len(),
        japanese.len(),
        differences.join(", ")
    ));
}

/// 足りない画像を取る。取れなかった画像は飛ばす（次の実行が取り直す）。
fn download_images(
    conn: &mut Connection,
    dir: &Path,
    card_details: &Value,
    log: Log,
) -> Result<(), SiteError> {
    let images_dir = dir.join("images");
    std::fs::create_dir_all(&images_dir).map_err(|err| save_error(&images_dir, &err))?;
    let all = missing_images(Some(card_details), &images_dir);
    let total = all.len();
    for (index, hash) in all.iter().enumerate() {
        log(&format!("image {}/{total}", index + 1));
        let target = images_dir.join(format!("{hash}.png"));
        let url = conn.site().card_image(hash);
        if let Attempt::Ok(bytes) = conn.attempt(&url, &[("Lang", "ja")], true, log, Ok) {
            site::atomic_write(&target, &bytes).map_err(|err| save_error(&target, &err))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(cost: u64) -> Value {
        json!({ "common": { "cost": cost } })
    }

    /// 一覧のページの必須の欄（`data` の中身）。足りない欄の試験にはこれを崩して使う。
    fn page_fields() -> Map<String, Value> {
        json!({
            "card_details": {},
            "cards": {},
            "specific_effect_card_info": [],
            "skill_replace_text_names": {},
            "card_set_names": {},
            "tribe_names": {},
            "skill_names": {},
            "count": 0,
            "sort_card_id_list": [],
        })
        .as_object()
        .expect("an object")
        .clone()
    }

    #[test]
    fn a_page_with_a_missing_or_mistyped_field_is_rejected() {
        let good = Value::Object(page_fields());
        assert!(page_problems(&good, 1, 0).is_empty());
        let without = |name: &str| {
            let mut page = page_fields();
            page.remove(name);
            Value::Object(page)
        };
        let with = |name: &str, value: Value| {
            let mut page = page_fields();
            page.insert(name.to_string(), value);
            Value::Object(page)
        };
        let expect = |page: Value, said: &str| {
            assert_eq!(page_problems(&page, 1, 0), vec![said.to_string()]);
        };
        for name in [
            "card_details",
            "cards",
            "specific_effect_card_info",
            "skill_replace_text_names",
            "card_set_names",
            "tribe_names",
            "skill_names",
            "count",
            "sort_card_id_list",
        ] {
            expect(without(name), &format!("{name} is missing"));
        }
        expect(
            with("count", json!("0")),
            "count has the wrong type (str, expected int)",
        );
        expect(
            with("sort_card_id_list", json!({})),
            "sort_card_id_list has the wrong type (dict, expected list)",
        );
        expect(
            with("skill_replace_text_names", json!([1])),
            "skill_replace_text_names has the wrong type (list, expected dict)",
        );
        expect(json!([]), "page 1 (offset=0): data is not an object");
    }

    #[test]
    fn pages_that_disagree_on_a_version_field_are_reported() {
        let first = page_for_version();
        for (field, value) in [
            ("count", json!(2)),
            ("card_set_names", json!({ "10000": "別の弾" })),
            ("tribe_names", json!({ "0": "-", "1": "新しいタイプ" })),
            ("skill_names", json!({ "1": "別のキーワード" })),
        ] {
            let mut page = first.clone();
            page.insert(field.to_string(), value);
            let disagreements = page_disagreements(&first, &page);
            assert_eq!(disagreements.len(), 1, "{field}: {disagreements:?}");
            assert!(
                disagreements[0].starts_with(&format!("{field}: ")),
                "{field}: {disagreements:?}"
            );
        }
        assert!(page_disagreements(&first, &first).is_empty());
    }

    fn page_for_version() -> Map<String, Value> {
        json!({
            "count": 1,
            "card_set_names": { "10000": "テスト" },
            "tribe_names": { "0": "-" },
            "skill_names": { "1": "ファンファーレ" },
        })
        .as_object()
        .expect("an object")
        .clone()
    }

    #[test]
    fn an_empty_page_may_send_its_card_details_as_an_empty_list() {
        let page = |details: Value| {
            let mut fields = page_fields();
            fields.insert("card_details".to_string(), details);
            Value::Object(fields)
        };
        assert!(page_problems(&page(json!([])), 1, 0).is_empty());
        assert!(page_problems(&page(json!({})), 1, 0).is_empty());
        assert_eq!(
            page_problems(&page(json!([1])), 1, 0),
            vec!["card_details has the wrong type (list, expected dict)".to_string()]
        );
        // カードを並べているページの `[]` は、詳細の欄が消えたということ。空のページだけの例外。
        let mut listed = page_fields();
        listed.insert("card_details".to_string(), json!([]));
        listed.insert("cards".to_string(), json!([]));
        listed.insert("count".to_string(), json!(1));
        listed.insert("sort_card_id_list".to_string(), json!([1]));
        assert_eq!(
            page_problems(&Value::Object(listed), 1, 0),
            vec![
                "card_details has the wrong type (list, expected dict)".to_string(),
                "cards has the wrong type (list, expected dict)".to_string()
            ]
        );
        // `specific_effect_card_info` と `skill_replace_text_names` の `[]` は、どのページでもよい。
        let mut empty_forms = page_fields();
        empty_forms.insert("count".to_string(), json!(1));
        empty_forms.insert("sort_card_id_list".to_string(), json!([1]));
        empty_forms.insert(
            "card_details".to_string(),
            json!({ "1": { "common": { "cost": 0 } } }),
        );
        assert!(page_problems(&Value::Object(empty_forms), 1, 0).is_empty());
        // 版の欄（`card_set_names` など）の `[]` は、どのページでも通さない。
        for name in ["card_set_names", "tribe_names", "skill_names"] {
            let mut page = page_fields();
            page.insert(name.to_string(), json!([]));
            assert_eq!(
                page_problems(&Value::Object(page), 1, 0),
                vec![format!("{name} has the wrong type (list, expected dict)")]
            );
        }
    }

    #[test]
    fn a_cached_detail_is_stale_when_a_card_in_it_differs_from_the_list_or_changed() {
        let listed: Map<String, Value> = [("1".to_string(), card(1)), ("9".to_string(), card(9))]
            .into_iter()
            .collect();
        let nothing = BTreeSet::new();
        let no_forms = Map::new();
        let cached = |own: u64, related: u64| {
            json!({
                "card_details": { "1": card(own), "9": card(related) },
                "cards": { "1": { "related_card_ids": [9] }, "5": { "related_card_ids": [] } },
            })
        };
        assert!(!cached_detail_is_stale(
            "1",
            &cached(1, 9),
            &listed,
            &no_forms,
            &nothing
        ));
        // 自分か、含む関連カードが一覧と違う。
        assert!(cached_detail_is_stale(
            "1",
            &cached(2, 9),
            &listed,
            &no_forms,
            &nothing
        ));
        assert!(cached_detail_is_stale(
            "1",
            &cached(1, 8),
            &listed,
            &no_forms,
            &nothing
        ));
        // `card_details` に無く `cards` にだけ出るカードが変わった。
        let touched: BTreeSet<String> = ["5".to_string()].into_iter().collect();
        assert!(cached_detail_is_stale(
            "1",
            &cached(1, 9),
            &listed,
            &no_forms,
            &touched
        ));
        // 自分を含まない詳細は使わない。
        assert!(cached_detail_is_stale(
            "2",
            &cached(1, 9),
            &listed,
            &no_forms,
            &nothing
        ));
        // 詳細の `card_details` にだけある id（一覧から消えた含むカード）は、値の比較では分からず、touched でだけ古いと分かる。
        let with_gone = |gone: u64| {
            json!({
                "card_details": { "1": card(1), "9": card(9), "10": card(gone) },
                "cards": {},
            })
        };
        assert!(!cached_detail_is_stale(
            "1",
            &with_gone(5),
            &listed,
            &no_forms,
            &nothing
        ));
        let touched_gone: BTreeSet<String> = ["10".to_string()].into_iter().collect();
        assert!(cached_detail_is_stale(
            "1",
            &with_gone(5),
            &listed,
            &no_forms,
            &touched_gone
        ));
        // object でない・`card_details` を持たない詳細は使わない。
        assert!(cached_detail_is_stale(
            "1",
            &json!([]),
            &listed,
            &no_forms,
            &nothing
        ));
        assert!(cached_detail_is_stale(
            "1",
            &json!({ "cards": {} }),
            &listed,
            &no_forms,
            &nothing
        ));
        // 詳細の中の形が一覧と違う、または変わった形を含む。
        let forms: Map<String, Value> = [("7".to_string(), card(1))].into_iter().collect();
        let with_form = |form: Value| {
            json!({
                "card_details": { "1": card(1) },
                "cards": {},
                "specific_effect_card_info": { "7": form },
            })
        };
        assert!(!cached_detail_is_stale(
            "1",
            &with_form(card(1)),
            &listed,
            &forms,
            &nothing
        ));
        assert!(cached_detail_is_stale(
            "1",
            &with_form(card(2)),
            &listed,
            &forms,
            &nothing
        ));
        let touched_form: BTreeSet<String> = ["7".to_string()].into_iter().collect();
        assert!(cached_detail_is_stale(
            "1",
            &with_form(card(1)),
            &listed,
            &forms,
            &touched_form
        ));
    }
}
