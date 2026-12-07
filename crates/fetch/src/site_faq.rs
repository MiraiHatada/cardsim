//! 公式のユーザーサポートのFAQを取り、探す。
//!
//! ページはSPAで、中身はmicroCMS（エンドポイント `faq_<lang>`）から来る。
//! サービスのドメインと読み取りだけのAPIキーはページ自身のJavaScriptのチャンクが持つ。
//! 保存せず、実行のたびにチャンクから読む。
//!
//! 失敗した取得でディスクにあるデータを失ってはならない。
//! 要求とJSONの本文はカードの取得と同じく再試行する。
//! `contents`・`totalCount` の無いページ、`totalCount` と合わない数、保存してあるものより短いFAQ（`allow_shrink` が無い限り）は、`faq.json` を書かずに止める。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::clock::Instant;
use crate::endpoints::FAQ_CHUNK_PREFIX;
use crate::site::{self, Attempt, Connection, Log, SiteError, save_error};

/// 1ページの項目の数。
const PAGE_LIMIT: usize = 100;

/// FAQの取得で何を取るか。取得先と間隔は [`Connection`]、書くファイルは引数で渡す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaqRequest {
    /// FAQの言語（`faq_<lang>`）。
    pub lang: String,
    /// 保存してあるものより短いFAQで置き換えてよい。
    pub allow_shrink: bool,
}

impl Default for FaqRequest {
    fn default() -> Self {
        FaqRequest {
            lang: "ja".to_string(),
            allow_shrink: false,
        }
    }
}

/// microCMSのページの欄の問題。
fn page_problems(page: &Value, offset: usize) -> Vec<String> {
    let Value::Object(page) = page else {
        return vec![format!("the answer from offset {offset} is not an object")];
    };
    let mut problems = Vec::new();
    match page.get("contents") {
        None => problems.push("contents is missing".to_string()),
        Some(Value::Array(_)) => {}
        Some(other) => problems.push(format!(
            "contents has the wrong type ({}, expected list)",
            type_name(other)
        )),
    }
    match page.get("totalCount") {
        None => problems.push("totalCount is missing".to_string()),
        // boolは数ではない。`totalCount: true` を通さない。
        Some(value) if value.is_u64() || value.is_i64() => {}
        Some(other) => problems.push(format!(
            "totalCount has the wrong type ({}, expected int)",
            type_name(other)
        )),
    }
    problems
}

fn type_name(value: &Value) -> &'static str {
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

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn require_text(
    conn: &mut Connection,
    what: &str,
    url: &str,
    log: Log,
) -> Result<String, SiteError> {
    match conn.attempt(url, &[], false, log, |body| {
        Ok(String::from_utf8_lossy(&body).into_owned())
    }) {
        Attempt::Ok(text) => Ok(text),
        _ => Err(SiteError::Request(format!(
            "could not fetch {what} (faq.json was not rewritten): {url}"
        ))),
    }
}

/// `/assets/js/chunks/microcms.<…>.js` の参照。引用符までの間の最後の `.js` で切る。
fn chunk_path(page: &str) -> Option<&str> {
    let mut from = 0;
    while let Some(found) = page[from..].find(FAQ_CHUNK_PREFIX) {
        let start = from + found;
        let rest = &page[start + FAQ_CHUNK_PREFIX.len()..];
        let span_end = rest.find(['"', '\'']).unwrap_or(rest.len());
        let span = &rest[..span_end];
        // `.js` の前に1文字以上要る。
        if let Some(js) = span.rfind(".js")
            && js >= 1
        {
            return Some(&page[start..start + FAQ_CHUNK_PREFIX.len() + js + 3]);
        }
        from = start + FAQ_CHUNK_PREFIX.len();
    }
    None
}

/// `<name>:'"?<value>"?'` の値。`allowed` の文字だけからなる。
fn config_value<'a>(js: &'a str, name: &str, allowed: fn(char) -> bool) -> Option<&'a str> {
    let marker = format!("{name}:'");
    let mut from = 0;
    while let Some(found) = js[from..].find(&marker) {
        let start = from + found + marker.len();
        let rest = &js[start..];
        let inner = rest.strip_prefix('"').unwrap_or(rest);
        let length = inner.find(|c: char| !allowed(c)).unwrap_or(inner.len());
        if length > 0 {
            let after = &inner[length..];
            let after = after.strip_prefix('"').unwrap_or(after);
            if after.starts_with('\'') {
                return Some(&inner[..length]);
            }
        }
        from = start;
    }
    None
}

/// ページが読み込むJavaScriptのチャンクから、microCMSのサービスのドメインとAPIキーを読む。
fn microcms_config(conn: &mut Connection, log: Log) -> Result<(String, String), SiteError> {
    let site = conn.site().clone();
    let page = require_text(conn, "the user-support page", &site.support_page(), log)?;
    let chunk = chunk_path(&page).ok_or_else(|| {
        SiteError::Shape("microcms chunk not found in the page (site layout changed?)".to_string())
    })?;
    let js = require_text(conn, "the microcms JS", &site.faq_chunk(chunk), log)?;
    let domain = config_value(&js, "serviceDomain", |c| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'
    });
    let key = config_value(&js, "apiKey", |c| c.is_ascii_alphanumeric());
    match (domain, key) {
        (Some(domain), Some(key)) => Ok((domain.to_string(), key.to_string())),
        _ => Err(SiteError::Shape(
            "serviceDomain / apiKey not found in the microcms chunk".to_string(),
        )),
    }
}

/// FAQの項目を手元の `faq.json` と比べたもの。idは項目の一覧の順（消えたものは手元の順）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaqReport {
    /// 比べる `faq.json` があったか（言語が違えば無いのと同じ）。無ければすべてが「増えた」。
    pub stored: bool,
    pub added: Vec<String>,
    /// `updatedAt` の変わった項目。
    pub changed: Vec<String>,
    pub removed: Vec<String>,
    /// 残った項目の並びが変わった。
    pub order_changed: bool,
    /// 保存してあるものより短い：（前、後）の件数。
    pub shrink: Option<(usize, usize)>,
}

impl FaqReport {
    /// 書くものも取るものも無い。
    pub fn is_unchanged(&self) -> bool {
        self.stored
            && self.added.is_empty()
            && self.changed.is_empty()
            && self.removed.is_empty()
            && !self.order_changed
    }

    /// 取り込みで本文を取る要求の数。
    pub fn body_requests(&self) -> usize {
        (self.added.len() + self.changed.len()).div_ceil(PAGE_LIMIT)
    }
}

/// 項目の一覧を取って手元と比べたもの。[`FaqCheck::apply`] で取り込む。
pub struct FaqCheck {
    request: FaqRequest,
    domain: String,
    key: String,
    /// 確かめた `faq.json`。取り込みはここへ書く。
    file: PathBuf,
    /// サイトの項目の（id、`updatedAt`）。サイトの並び。
    index: Vec<(String, String)>,
    /// 確かめたときの `faq.json` のバイト列。書く直前に読み直したものと違えば止める。
    snapshot: Option<Vec<u8>>,
    report: FaqReport,
}

/// 取り込みの結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaqOutcome {
    /// `faq.json` を書き換えたか。
    pub written: bool,
    /// サイトの項目の数。
    pub entries: usize,
}

/// 保存してある `faq.json`。確かめたときのバイト列をそのまま持ち、取り込みの前に比べる。
struct StoredFaq {
    /// ファイルの中身。
    bytes: Vec<u8>,
    /// 読めた中身（言語、項目）。
    /// JSONとして読めないか `contents` が無ければ `None`（すべて「増えた」として扱う）。
    parsed: Option<(String, Vec<Value>)>,
}

/// 保存してある `faq.json`。
/// 無いか読めなければ `None`。
/// 言語の欄が無いものは、取得の道具（Python も Rust も）が書かない形なので、保存してあるデータの形の誤りとして止める。
fn read_stored(file: &Path, log: Log) -> Result<Option<StoredFaq>, SiteError> {
    if !file.exists() {
        return Ok(None);
    }
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(err) => {
            log(&format!(
                "[WARN] cannot read {}; every entry counts as new: {err}",
                file.display()
            ));
            return Ok(None);
        }
    };
    let stored = match serde_json::from_slice::<Value>(&bytes) {
        Ok(stored) => stored,
        Err(err) => {
            log(&format!(
                "[WARN] cannot read {}; every entry counts as new: {err}",
                file.display()
            ));
            return Ok(Some(StoredFaq {
                bytes,
                parsed: None,
            }));
        }
    };
    let Some(contents) = stored.get("contents").and_then(Value::as_array) else {
        log(&format!(
            "[WARN] {} has no contents; every entry counts as new",
            file.display()
        ));
        return Ok(Some(StoredFaq {
            bytes,
            parsed: None,
        }));
    };
    let Some(lang) = stored.get("lang").and_then(Value::as_str) else {
        return Err(SiteError::Stored(format!(
            "{} has no lang (the fetching tools write it); the store is not of a known shape \
             (faq.json was not rewritten)",
            file.display()
        )));
    };
    // `id` の無い項目は、黙って除かずに保存してあるデータの形の誤りとして止める。
    for (index, entry) in contents.iter().enumerate() {
        if text_field(entry, "id").is_none() {
            return Err(SiteError::Stored(format!(
                "{} has an entry without an id (entry {index}); the store is not of a known shape \
                 (faq.json was not rewritten)",
                file.display()
            )));
        }
    }
    Ok(Some(StoredFaq {
        bytes,
        parsed: Some((lang.to_string(), contents.clone())),
    }))
}

fn text_field<'a>(entry: &'a Value, key: &str) -> Option<&'a str> {
    entry.get(key).and_then(Value::as_str)
}

/// 手元の `faq.json` を読み直し、確かめたときのバイト列（`snapshot`）と同じかを確かめる。
/// 違えば `Stored`。
/// 本文だけの書き換えも、バイト列の違いで見つける。
fn ensure_unchanged(
    snapshot: Option<&Vec<u8>>,
    file: &Path,
    log: Log,
) -> Result<Option<StoredFaq>, SiteError> {
    let stored = read_stored(file, log)?;
    let unchanged = match (snapshot, &stored) {
        (None, None) => true,
        (Some(before), Some(now)) => before == &now.bytes,
        _ => false,
    };
    if !unchanged {
        return Err(SiteError::Stored(format!(
            "{} changed after the check (it is not as checked). \
             faq.json was not rewritten; check again",
            file.display()
        )));
    }
    Ok(stored)
}

/// 項目の一覧（id と `updatedAt` だけ）を全ページ取る。
/// 並べ替えの引数は付けない（全部の本文を取るときと同じ並び）。
fn fetch_index(
    conn: &mut Connection,
    domain: &str,
    key: &str,
    lang: &str,
    log: Log,
) -> Result<Vec<(String, String)>, SiteError> {
    let mut index: Vec<(String, String)> = Vec::new();
    let mut seen = HashSet::new();
    let mut offset = 0usize;
    // 負の数も検査を通る型なので、丸めずにそのまま比べる（集めた数と合わなければ止める）。
    let mut total: i128 = 1;
    let mut first_total: Option<i128> = None;
    while (offset as i128) < total {
        let url = conn.site().faq_index(domain, lang, PAGE_LIMIT, offset);
        let Attempt::Ok(page) =
            conn.attempt(&url, &[("X-MICROCMS-API-KEY", key)], false, log, |body| {
                site::parse_json(&body)
            })
        else {
            return Err(SiteError::Request(format!(
                "could not fetch the FAQ page from offset {offset} (faq.json was not rewritten)"
            )));
        };
        let problems = page_problems(&page, offset);
        if !problems.is_empty() {
            return Err(SiteError::Shape(format!(
                "the site shape may have changed (the page from offset {offset}): {}. \
                 Check the readers in crates/fetch (faq.json was not rewritten)",
                problems.join(", ")
            )));
        }
        total = match &page["totalCount"] {
            Value::Number(n) => n
                .as_i64()
                .map(i128::from)
                .or_else(|| n.as_u64().map(i128::from))
                .unwrap_or(0),
            _ => 0,
        };
        match first_total {
            None => first_total = Some(total),
            Some(first) if first != total => {
                return Err(SiteError::VersionChanged(format!(
                    "the FAQ changed while reading the list of entries (totalCount {first} -> {total}). \
                     faq.json was not rewritten; fetch again"
                )));
            }
            Some(_) => {}
        }
        for entry in page["contents"].as_array().into_iter().flatten() {
            let (Some(id), Some(updated)) =
                (text_field(entry, "id"), text_field(entry, "updatedAt"))
            else {
                return Err(SiteError::Shape(format!(
                    "the site shape may have changed: an FAQ entry from offset {offset} has no id or updatedAt \
                     (faq.json was not rewritten)"
                )));
            };
            if !seen.insert(id.to_string()) {
                return Err(SiteError::VersionChanged(format!(
                    "the FAQ entry {id} appeared twice while reading the list of entries; the FAQ may have changed. \
                     faq.json was not rewritten; fetch again"
                )));
            }
            index.push((id.to_string(), updated.to_string()));
        }
        offset += PAGE_LIMIT;
    }
    if index.len() as i128 != total {
        return Err(SiteError::Shape(format!(
            "the FAQ count does not match: collected {} entries, totalCount {total} \
             (faq.json was not rewritten)",
            index.len()
        )));
    }
    Ok(index)
}

/// サイトの項目の一覧を取り、`file` と比べる。何も書かない。
pub fn check(
    conn: &mut Connection,
    file: &Path,
    request: &FaqRequest,
    log: Log,
) -> Result<FaqCheck, SiteError> {
    let (domain, key) = microcms_config(conn, log)?;
    let index = fetch_index(conn, &domain, &key, &request.lang, log)?;
    let stored = read_stored(file, log)?;
    let snapshot = stored.as_ref().map(|stored| stored.bytes.clone());
    // 言語の違う手元とは項目を比べない。
    // 別の言語を取ったのは前の版の縮みではないので、縮みも出さない（前のファイルは取り込みのときに `history/` へ残る）。
    let comparable: Option<Vec<(String, String)>> = stored
        .and_then(|stored| stored.parsed)
        .filter(|(stored_lang, _)| stored_lang == &request.lang)
        .map(|(_, contents)| {
            contents
                .iter()
                .filter_map(|entry| {
                    Some((
                        text_field(entry, "id")?.to_string(),
                        text_field(entry, "updatedAt").unwrap_or("").to_string(),
                    ))
                })
                .collect()
        });
    let shrink = comparable
        .as_ref()
        .and_then(|old| (index.len() < old.len()).then_some((old.len(), index.len())));
    let old = comparable.clone().unwrap_or_default();
    let updated_in = |list: &[(String, String)], id: &str| {
        list.iter()
            .find(|(key, _)| key == id)
            .map(|(_, updated)| updated.clone())
    };
    let mut added = Vec::new();
    let mut changed = Vec::new();
    for (id, updated) in &index {
        match updated_in(&old, id) {
            None => added.push(id.clone()),
            Some(before) if before != *updated => changed.push(id.clone()),
            Some(_) => {}
        }
    }
    let removed: Vec<String> = old
        .iter()
        .filter(|(id, _)| updated_in(&index, id).is_none())
        .map(|(id, _)| id.clone())
        .collect();
    let kept_old: Vec<&String> = old
        .iter()
        .map(|(id, _)| id)
        .filter(|id| updated_in(&index, id).is_some())
        .collect();
    let kept_new: Vec<&String> = index
        .iter()
        .map(|(id, _)| id)
        .filter(|id| updated_in(&old, id).is_some())
        .collect();
    let report = FaqReport {
        stored: comparable.is_some(),
        added,
        changed,
        removed,
        order_changed: kept_old != kept_new,
        shrink,
    };
    Ok(FaqCheck {
        request: request.clone(),
        domain,
        key,
        file: file.to_path_buf(),
        index,
        snapshot,
        report,
    })
}

impl FaqCheck {
    pub fn report(&self) -> &FaqReport {
        &self.report
    }

    /// 増えた・変わった項目の本文だけを取り、確かめた `faq.json` を書く（変わっていなければ書かない）。
    /// `Err` は止めた理由で、`faq.json` も `history/` もそのまま（[`SiteError::Save`] を除く）。
    pub fn apply(self, conn: &mut Connection, log: Log) -> Result<FaqOutcome, SiteError> {
        if let Some(err) = self.shrink_error() {
            return Err(err);
        }
        let file = self.file.clone();
        self.prepare(conn, &file, log)?.write(&file, log)
    }

    /// 許していない縮み。取り込みは要求を出す前にこれで止まる。
    pub(crate) fn shrink_error(&self) -> Option<SiteError> {
        let (old, new) = self.report.shrink?;
        if self.request.allow_shrink {
            return None;
        }
        Some(SiteError::Shrink(format!(
            "the new FAQ has fewer entries than faq.json: {old} -> {new} \
             (allow the shrink, --allow-shrink, if it is intended) (faq.json was not rewritten)"
        )))
    }

    /// 増えた・変わった項目の本文を取り、書く中身を組む。
    /// 何も書かない。
    /// 本文の `updatedAt` が項目の一覧と食い違えば、取る間にFAQが変わったと見て止める。
    /// 手元の `faq.json` が確かめたときと同じかは、実際に書く直前に [`FaqPrepared::write`] が確かめる（用語・カードを書いている間の変化も見る）。
    pub(crate) fn prepare(
        self,
        conn: &mut Connection,
        file: &Path,
        log: Log,
    ) -> Result<FaqPrepared, SiteError> {
        let entries = self.index.len();
        let snapshot = self.snapshot.clone();
        if self.report.is_unchanged() {
            // 何も書かない回も、書く直前に手元が確かめたときと同じかを見る（[`FaqPrepared::write`]）。
            return Ok(FaqPrepared {
                lang: self.request.lang,
                contents: None,
                entries,
                snapshot,
            });
        }
        if let Some((old, new)) = self.report.shrink {
            log(&format!(
                "[shrink] faq.json: {old} -> {new} entries (replacing as the shrink is allowed)"
            ));
        }
        let wanted: Vec<&str> = self
            .index
            .iter()
            .map(|(id, _)| id.as_str())
            .filter(|id| {
                self.report.added.iter().any(|added| added == id)
                    || self.report.changed.iter().any(|changed| changed == id)
            })
            .collect();
        let mut bodies: HashMap<String, Value> = HashMap::new();
        for chunk in wanted.chunks(PAGE_LIMIT) {
            let url = conn
                .site()
                .faq_bodies(&self.domain, &self.request.lang, chunk);
            let Attempt::Ok(page) = conn.attempt(
                &url,
                &[("X-MICROCMS-API-KEY", self.key.as_str())],
                false,
                log,
                |body| site::parse_json(&body),
            ) else {
                return Err(SiteError::Request(format!(
                    "could not fetch {} FAQ entries (faq.json was not rewritten)",
                    chunk.len()
                )));
            };
            let problems = page_problems(&page, 0);
            if !problems.is_empty() {
                return Err(SiteError::Shape(format!(
                    "the site shape may have changed (the FAQ entries): {}. \
                     Check the readers in crates/fetch (faq.json was not rewritten)",
                    problems.join(", ")
                )));
            }
            // 本文の応答は、頼んだ件数と `totalCount` と `contents` の件数がすべて同じでなければ、取っている間にFAQが変わった（または応答が壊れた）と見て止める。
            let got = page["contents"].as_array().map_or(0, Vec::len);
            let total = page["totalCount"].as_u64().unwrap_or(0) as usize;
            if total != chunk.len() || got != chunk.len() {
                return Err(SiteError::VersionChanged(format!(
                    "the FAQ entries answer for {} entries has {got} entries and totalCount {total}. \
                     faq.json was not rewritten; fetch again",
                    chunk.len()
                )));
            }
            for entry in page["contents"].as_array().into_iter().flatten() {
                let id = text_field(entry, "id").unwrap_or_default();
                if !chunk.contains(&id) {
                    return Err(SiteError::Shape(format!(
                        "the site sent an FAQ entry that was not asked for: {id:?} (faq.json was not rewritten)"
                    )));
                }
                if bodies.insert(id.to_string(), entry.clone()).is_some() {
                    return Err(SiteError::VersionChanged(format!(
                        "the site sent the FAQ entry {id} twice while fetching. \
                         faq.json was not rewritten; fetch again"
                    )));
                }
            }
        }
        // 書く中身は、同じ時点に全部を取ったときと同じ並びと値。
        // 変わっていない項目は手元のものを使う。
        // 手元が確かめたときと同じかは、実際に書く直前に確かめる（[`FaqPrepared::write`]）。
        let stored: HashMap<String, Value> = read_stored(file, log)?
            .and_then(|stored| stored.parsed)
            .filter(|(stored_lang, _)| stored_lang == &self.request.lang)
            .map(|(_, contents)| {
                contents
                    .into_iter()
                    .filter_map(|entry| Some((text_field(&entry, "id")?.to_string(), entry)))
                    .collect()
            })
            .unwrap_or_default();
        let mut contents = Vec::with_capacity(entries);
        for (id, updated) in &self.index {
            let entry = match bodies.remove(id) {
                Some(body) => {
                    let got = text_field(&body, "updatedAt").unwrap_or_default();
                    if got != updated {
                        return Err(SiteError::VersionChanged(format!(
                            "the FAQ entry {id} changed while fetching (updatedAt {updated} in the list, {got} in the entry). \
                             faq.json was not rewritten; fetch again"
                        )));
                    }
                    body
                }
                None if wanted.contains(&id.as_str()) => {
                    return Err(SiteError::VersionChanged(format!(
                        "the FAQ entry {id} disappeared while fetching. faq.json was not rewritten; fetch again"
                    )));
                }
                None => match stored.get(id) {
                    Some(entry) if text_field(entry, "updatedAt") == Some(updated.as_str()) => {
                        entry.clone()
                    }
                    _ => {
                        return Err(SiteError::Stored(format!(
                            "{} changed after the check (the entry {id} is not as checked). \
                             faq.json was not rewritten; check again",
                            file.display()
                        )));
                    }
                },
            };
            contents.push(entry);
        }
        Ok(FaqPrepared {
            lang: self.request.lang,
            contents: Some(contents),
            entries,
            snapshot,
        })
    }
}

/// 取り込みで書く `faq.json` の中身。`None` なら変わっていないので書かない。
pub(crate) struct FaqPrepared {
    lang: String,
    contents: Option<Vec<Value>>,
    entries: usize,
    /// 確かめたときの `faq.json` のバイト列。書く直前に読み直したものと違えば書かない。
    snapshot: Option<Vec<u8>>,
}

impl FaqPrepared {
    /// 前の版を `history/` に残して書く。書く直前に手元を読み直し、確かめたときと違えば `Stored`。
    pub(crate) fn write(self, file: &Path, log: Log) -> Result<FaqOutcome, SiteError> {
        // 確かめてから書くまでの間に用語・カードを書いていることがある（[`crate::update::apply`]）。
        // 手元が変わっていれば、確かめた内容で上書きしない。
        ensure_unchanged(self.snapshot.as_ref(), file, log)?;
        let Some(contents) = self.contents else {
            log(&format!("{}: no change (not rewritten)", file_name(file)));
            return Ok(FaqOutcome {
                written: false,
                entries: self.entries,
            });
        };
        let fetched_at = Instant::now().compact();
        if file.exists() {
            let old = std::fs::read(file).map_err(|err| save_error(file, &err))?;
            let stamp = serde_json::from_slice::<Value>(&old)
                .ok()
                .and_then(|old| old.get("fetched_at").cloned())
                .map_or("unknown".to_string(), |value| match value {
                    Value::String(text) => text,
                    Value::Null => "None".to_string(),
                    other => other.to_string(),
                });
            let dest = file
                .parent()
                .unwrap_or(Path::new("."))
                .join("history")
                .join(format!("faq-{stamp}.json"));
            if let Some(dir) = dest.parent() {
                std::fs::create_dir_all(dir).map_err(|err| save_error(dir, &err))?;
            }
            if !dest.exists() {
                std::fs::write(&dest, &old).map_err(|err| save_error(&dest, &err))?;
            }
            log(&format!("previous version kept in {}", dest.display()));
        }
        let mut payload = Map::new();
        payload.insert("fetched_at".to_string(), json!(fetched_at));
        payload.insert("lang".to_string(), json!(self.lang));
        let count = contents.len();
        payload.insert("contents".to_string(), Value::Array(contents));
        site::atomic_write(file, &site::json_bytes(&Value::Object(payload), 1))
            .map_err(|err| save_error(file, &err))?;
        log(&format!("{count} entries -> {}", file.display()));
        Ok(FaqOutcome {
            written: true,
            entries: count,
        })
    }
}

/// 回答のHTMLを文にする。改行のタグを改行にし、ほかのタグを落として文字参照を戻す。
pub fn plain(answer: &str) -> String {
    let text = line_breaks(answer);
    let text = unescape(&strip_tags(&text));
    collapse_blank_lines(&text).trim().to_string()
}

/// `<br>`・`<br/>`・`<br />`（空白は何個でも）と `</p>` を改行に。
fn line_breaks(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let tag = &rest[at..];
        if let Some(after) = tag.strip_prefix("</p>") {
            out.push('\n');
            rest = after;
            continue;
        }
        if let Some(after) = tag.strip_prefix("<br") {
            let inner = after.trim_start_matches(char::is_whitespace);
            let inner = inner.strip_prefix('/').unwrap_or(inner);
            if let Some(after) = inner.strip_prefix('>') {
                out.push('\n');
                rest = after;
                continue;
            }
        }
        out.push('<');
        rest = &tag[1..];
    }
    out.push_str(rest);
    out
}

/// `<…>`（中が1文字以上）を落とす。
fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let tag = &rest[at + 1..];
        match tag.find('>') {
            Some(end) if end > 0 => rest = &tag[end + 1..],
            _ => {
                out.push('<');
                rest = tag;
            }
        }
    }
    out.push_str(rest);
    out
}

/// 文字参照を戻す。名前の参照はFAQの回答に出るものだけを知る（知らないものはそのまま残す）。
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        let end = tail.find(';').filter(|end| *end <= 32);
        let decoded = end.and_then(|end| decode_entity(&tail[..end]).map(|c| (c, end)));
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "yen" => '¥',
        "times" => '×',
        "hellip" => '…',
        "rarr" => '→',
        _ => return None,
    })
}

/// 3つ以上続く改行を2つにする。
fn collapse_blank_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = 0;
    for c in text.chars() {
        if c == '\n' {
            run += 1;
            if run <= 2 {
                out.push(c);
            }
        } else {
            run = 0;
            out.push(c);
        }
    }
    out
}

/// 探して当たった項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaqHit {
    pub id: String,
    pub question: String,
    /// 回答を文にしたもの（[`plain`]）。
    pub answer: String,
    pub categories: Vec<String>,
    /// 改訂の日付（`revisedAt` の日付の部分）。
    pub revised: String,
}

/// 探した結果：当たった項目、全体の数、取得の時刻。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub hits: Vec<FaqHit>,
    pub total: usize,
    pub fetched_at: String,
}

/// 保存した `faq.json` から、すべての語を質問か回答に含む項目を探す。
pub fn search_faq(file: &Path, words: &[String]) -> Result<SearchResult, SiteError> {
    if !file.exists() {
        return Err(SiteError::Stored(format!(
            "{} not found: fetch the FAQ first",
            file.display()
        )));
    }
    let data = read_json(file)
        .map_err(|err| SiteError::Stored(format!("cannot read {}: {err}", file.display())))?;
    let contents = data
        .get("contents")
        .and_then(Value::as_array)
        .ok_or_else(|| SiteError::Stored(format!("{} has no contents", file.display())))?;
    let text_of = |entry: &Value, key: &str| {
        entry
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let mut hits = Vec::new();
    for entry in contents {
        let question = text_of(entry, "question");
        let answer = plain(&text_of(entry, "answer"));
        let haystack = format!("{question}{answer}");
        if !words.iter().all(|word| haystack.contains(word.as_str())) {
            continue;
        }
        let categories: Vec<String> = entry
            .get("categories")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .map(|c| c.as_str().map_or(c.to_string(), str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        hits.push(FaqHit {
            id: text_of(entry, "id"),
            question,
            answer,
            categories,
            revised: text_of(entry, "revisedAt").chars().take(10).collect(),
        });
    }
    Ok(SearchResult {
        hits,
        total: contents.len(),
        fetched_at: data
            .get("fetched_at")
            .map(|value| value.as_str().map_or(value.to_string(), str::to_string))
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chunk_and_the_config_are_read_from_the_page() {
        let page = r#"<script src="/assets/js/chunks/microcms.ab-12.js"></script>"#;
        assert_eq!(
            chunk_path(page),
            Some("/assets/js/chunks/microcms.ab-12.js")
        );
        assert_eq!(chunk_path("<p>nothing</p>"), None);
        let js = r#"const c={serviceDomain:'"svc-1"',apiKey:'"Key123"'};"#;
        let lower = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        assert_eq!(config_value(js, "serviceDomain", lower), Some("svc-1"));
        assert_eq!(
            config_value(js, "apiKey", |c| c.is_ascii_alphanumeric()),
            Some("Key123")
        );
        assert_eq!(
            config_value("serviceDomain:'A'", "serviceDomain", lower),
            None
        );
    }

    #[test]
    fn an_answer_becomes_plain_text() {
        assert_eq!(
            plain("<p>一行目<br>二行目<br />三</p><p></p><p></p><p>&amp;&#x41;&#66;</p>"),
            "一行目\n二行目\n三\n\n&AB"
        );
        assert_eq!(plain("<b>x</b> &lt; y &unknown;"), "x < y &unknown;");
    }
}
