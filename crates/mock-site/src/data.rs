//! 取得済みのデータを読み込み、公式APIと同じ形式の応答を組み立てる。
//!
//! 保存してあるファイルは取得ツールがまとめた出力で、生のページではない。
//! `cards.json` はツールが知るすべてのカード（一覧と詳細）を持ち、`sort_card_id_list` がカード一覧の並び。
//! モックは並びをページに分け、各ページの小さな辞書（`cards`、`specific_effect_card_info`）を作り直す。
//! 公式のサーバーが `card_details` に足すページごとのトークンの項目は `data/fetched/` から復元できないので出さない（取得ツールは詳細のエンドポイントから取る）。
//!
//! 公式の一覧の `cards` は、そのカードが `sort_card_id_list` に並ぶページでは完全な項目で、関連として出てくるページではそのページの関連に絞った一部になる（完全な項目の `related_card_ids` が全部）。
//! モックは、一覧に並ぶカードが関連として指すカードの項目も、そのページの関連に絞って返す（公式の33ページで確かめた形。並ぶページの項目が、ほかのページの項目を含む）。
//! ただし別の形（親のidに2を足したクレスト・【結晶】・【アクセラレート】・【信仰】）は一覧に並ばないので、どのページでも同じ完全な項目を返す（親のページと参照のページで値が変わらない）。
//!
//! 保存してある `cards.json` に、公式の一覧の欄でもモックが作り直す欄でもないトップレベルの欄があれば、モックはそれを各ページにそのまま足す（サイトが欄を足したときの取得の試験用）。
//!
//! `include_token=1` の一覧には、`is_token` が真のカードも並べる。ただし親から作る形は除く。
//! 並びは保存してある `sort_card_id_list` の順で、そこに無いトークンはidの順に後ろへ足す（公式の並びは `data/fetched/` に無い）。
//! 【結晶】などの形のレコードは一覧の並びに入れず、親のページの `card_details` に含める。
//! ローテーション（`battle_format=1`）のときは、ローテーションのカードの詳細が関連として含むトークンだけを足す（トークンは `is_include_rotation` を持たず、印では選べない）。
//! 付けない一覧はトークンを落とす（トークンを含む `cards.json` からも公式と同じ一覧を返す）。
//!
//! 英語のディレクトリ（`cards_en.json`・`details_en/`・`glossary_en.json`・`keywords_en.json`）があれば、`Lang: en` の要求にはそこから答える。
//! 無い経路は日本語のデータで答える。
//! 英語のディレクトリは今のファイルだけを読み、`--version` の版の切り替えは日本語のデータにだけ働く。

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

/// cardList の1ページのカード数（公式のAPIのページの大きさ）。
pub(crate) const PAGE_SIZE: usize = 30;

/// 保存してある `cards.json` の欄のうち、一覧の応答に作り直す欄。
/// これ以外のトップレベルの欄はモックがそのまま各ページに足す（サイトが足した欄を取得が残すことの試験用）。
const RESPONSE_FIELDS: [&str; 13] = [
    "fetched_at",
    "format",
    "count",
    "card_details",
    "sort_card_id_list",
    "cards",
    "skill_names",
    "skill_replace_text_names",
    "tribe_names",
    "card_set_names",
    "specific_effect_card_info",
    "stats_list",
    "result_error_code",
];

/// モックのJavaScriptに埋め込み、FAQ要求の認証ヘッダーで照合するmicroCMSのAPIキー。
pub(crate) const FAQ_KEY: &str = "cardsimmockkey";

pub(crate) struct MockData {
    pub cards: Cards,
    pub glossary: Vec<Value>,
    pub keywords: Vec<Value>,
    pub faq: Vec<Value>,
    pub version: String,
    pub sources: BTreeMap<String, String>,
    pub fallbacks: Vec<String>,
    pub details_dir: PathBuf,
    pub images_dir: PathBuf,
    pub details_files: usize,
    pub images_files: usize,
    /// 英語のディレクトリ（`cards_en.json`・`details_en/`）。無ければ `Lang: en` にも日本語で答える。
    pub cards_en: Option<Cards>,
    pub glossary_en: Option<Vec<Value>>,
    pub keywords_en: Option<Vec<Value>>,
    pub details_en_dir: PathBuf,
}

pub(crate) struct Cards {
    fetched_at: Option<Value>,
    details: Map<String, Value>,
    /// トークンを除いた一覧の並び。
    order: Vec<u64>,
    rotation: Vec<u64>,
    /// トークンを含む一覧の並び（`include_token=1`）。
    with_tokens: Vec<u64>,
    with_tokens_rotation: Vec<u64>,
    cards: Map<String, Value>,
    skill_names: Map<String, Value>,
    skill_replace_text_names: Map<String, Value>,
    tribe_names: Map<String, Value>,
    card_set_names: Map<String, Value>,
    specific: Map<String, Value>,
    stats_list: Value,
    /// 保存してある `cards.json` のうち、一覧の応答に作り直さないトップレベルの欄。
    /// 各ページにそのまま足す。
    extra: Map<String, Value>,
}

impl MockData {
    /// `data/fetched/` からデータを読み込む。`version` が取得時刻の接頭辞なら `history/` の対応ファイルを使う。
    pub(crate) fn load(data_root: &Path, version: Option<&str>) -> Result<MockData, String> {
        let raw = data_root.join("fetched");
        let mut sources = BTreeMap::new();
        let mut fallbacks = Vec::new();

        let mut path_for = |kind: &str| -> Result<PathBuf, String> {
            let (path, fell_back) = resolve(&raw, kind, version)?;
            if fell_back {
                fallbacks.push(kind.to_string());
            }
            sources.insert(kind.to_string(), display_path(&path));
            Ok(path)
        };

        let cards_value = read_json(&path_for("cards")?)?;
        let glossary_value = read_json(&path_for("glossary")?)?;
        let keywords_value = read_json(&path_for("keywords")?)?;
        let faq_value = read_json(&path_for("faq")?)?;

        let details_dir = raw.join("details");
        let cards = Cards::from_json(&cards_value, &details_dir)?;
        let glossary = list_of(&glossary_value, "glossary_list")?;
        let keywords = list_of(&keywords_value, "ability_key_word_list")?;
        let faq = list_of(&faq_value, "contents")?;

        // 英語のディレクトリは今のファイルだけを読む（版の切り替えは日本語のデータのため）。
        let details_en_dir = raw.join("details_en");
        let cards_en = read_optional_json(&raw.join("cards_en.json"))?
            .map(|value| Cards::from_json(&value, &details_en_dir))
            .transpose()?;
        let glossary_en = read_optional_json(&raw.join("glossary_en.json"))?
            .map(|value| list_of(&value, "glossary_list"))
            .transpose()?;
        let keywords_en = read_optional_json(&raw.join("keywords_en.json"))?
            .map(|value| list_of(&value, "ability_key_word_list"))
            .transpose()?;
        if cards_en.is_some() {
            sources.insert(
                "cards_en".to_string(),
                display_path(&raw.join("cards_en.json")),
            );
            sources.insert("details_en".to_string(), display_path(&details_en_dir));
        }

        let images_dir = raw.join("images");
        let details_files = count_files(&details_dir, "json");
        let images_files = count_files(&images_dir, "png");
        sources.insert("details".to_string(), display_path(&details_dir));
        sources.insert("images".to_string(), display_path(&images_dir));

        Ok(MockData {
            cards,
            glossary,
            keywords,
            faq,
            version: version.unwrap_or("current").to_string(),
            sources,
            fallbacks,
            details_dir,
            images_dir,
            details_files,
            images_files,
            cards_en,
            glossary_en,
            keywords_en,
            details_en_dir,
        })
    }

    /// この要求の言語のカード。英語のディレクトリが無ければ日本語。
    fn cards_for(&self, english: bool) -> &Cards {
        match (english, &self.cards_en) {
            (true, Some(cards)) => cards,
            _ => &self.cards,
        }
    }

    /// `/__mock/stats` が `data` の下に報告する数。
    pub(crate) fn summary(&self) -> Value {
        json!({
            "cards": self.cards.details.len(),
            "listed": self.cards.order.len(),
            "rotation": self.cards.rotation.len(),
            "with_tokens": self.cards.with_tokens.len(),
            "details": self.details_files,
            "images": self.images_files,
            "glossary": self.glossary.len(),
            "keywords": self.keywords.len(),
            "faq": self.faq.len(),
            "cards_fetched_at": self.cards.fetched_at,
        })
    }

    /// `GET /web/CardList/cardList?offset=N[&battle_format=1|2][&include_token=1]`。
    /// `english` なら英語のディレクトリ（無ければ日本語）で答える。
    pub(crate) fn card_list(
        &self,
        offset: usize,
        battle_format: Option<u64>,
        include_token: bool,
        english: bool,
    ) -> Value {
        let stored = self.cards_for(english);
        // battle_format 1 = ローテーション（その印を持つカード）、2か指定なし = すべて。
        // 公式のサイトに合わせる。
        let order = match (battle_format, include_token) {
            (Some(1), false) => &stored.rotation,
            (_, false) => &stored.order,
            (Some(1), true) => &stored.with_tokens_rotation,
            (_, true) => &stored.with_tokens,
        };
        let page: Vec<u64> = order.iter().skip(offset).take(PAGE_SIZE).copied().collect();
        let page_ids: HashSet<u64> = page.iter().copied().collect();
        let mut details = Map::new();
        let mut cards = Map::new();
        let mut specific = Map::new();
        for id in &page {
            let key = id.to_string();
            if let Some(detail) = stored.details.get(&key) {
                details.insert(key.clone(), detail.clone());
            }
            if let Some(info) = stored.cards.get(&key) {
                cards.insert(key.clone(), info.clone());
            }
            // カードの他の形（クレスト／【結晶】／【アクセラレート】／【信仰】）は親の `id + 2` にぶら下がる。
            // 一覧のページは親がそのページにあるものだけを返す。
            let form = id.saturating_add(2).to_string();
            if let Some(info) = stored.specific.get(&form) {
                specific.insert(form.clone(), info.clone());
                // 形のレコードは並びに含まれないので、親のページで返す。
                if let Some(detail) = stored.details.get(&form) {
                    details.insert(form.clone(), detail.clone());
                }
                if let Some(related) = stored.cards.get(&form) {
                    cards.insert(form, related.clone());
                }
            }
        }
        // このページのカードが関連として指すカードの `cards` の項目は、そのページの関連に絞った一部にする（そのカードが並ぶページでは、上のループが完全な項目を入れる）。
        for id in &page {
            let key = id.to_string();
            let Some(info) = stored.cards.get(&key) else {
                continue;
            };
            for field in ["related_card_ids", "specific_effect_card_ids"] {
                let Some(Value::Array(references)) = info.get(field) else {
                    continue;
                };
                for reference in references {
                    let Some(related) = reference.as_u64() else {
                        continue;
                    };
                    let related_key = related.to_string();
                    if page_ids.contains(&related) || cards.contains_key(&related_key) {
                        continue;
                    }
                    if let Some(own) = stored.cards.get(&related_key) {
                        // 別の形（クレスト・【結晶】・【アクセラレート】・【信仰】）は一覧に並ばない。
                        // どのページでも同じ完全な値を返す。
                        // 親のページで完全な項目、別のカードが参照するページでも同じ値である。
                        // ページの関連に絞ると、親のページと参照のページで値が変わり、取得が版の変化と見て止まる。
                        let entry = if stored.specific.contains_key(&related_key) {
                            own.clone()
                        } else {
                            limited_cards_entry(own, &page_ids)
                        };
                        cards.insert(related_key, entry);
                    }
                }
            }
        }
        // 公式は空のページの `card_details` を `{}` でなく `[]` で返す。
        // `specific_effect_card_info` も、そのページに形が無ければ `[]` で返す。
        let details = if page.is_empty() {
            json!([])
        } else {
            Value::Object(details)
        };
        let specific = if specific.is_empty() {
            json!([])
        } else {
            Value::Object(specific)
        };
        let mut data = json!({
            "cards": cards,
            "card_details": details,
            "specific_effect_card_info": specific,
            "tribe_names": stored.tribe_names,
            "card_set_names": stored.card_set_names,
            "skill_names": stored.skill_names,
            "skill_replace_text_names": stored.skill_replace_text_names,
            "count": order.len(),
            "sort_card_id_list": page,
            "stats_list": stored.stats_list,
            "result_error_code": null,
        });
        if let Value::Object(data) = &mut data {
            for (name, value) in &stored.extra {
                data.insert(name.clone(), value.clone());
            }
        }
        json!({
            "data_headers": { "result_code": 1 },
            "data": data,
        })
    }

    /// `GET /web/CardList/card?card_id=<id>`。
    /// 【結晶】などの形も、詳細ファイルがあれば返す。
    /// 詳細ファイルが無ければ、公式と同じく `result_code` 1000を返す。
    /// `english` なら英語のディレクトリ（無ければ日本語）の詳細。
    pub(crate) fn card_detail(&self, card_id: &str, english: bool) -> Result<Value, String> {
        if card_id.is_empty() || !card_id.chars().all(|c| c.is_ascii_digit()) {
            return Ok(not_found());
        }
        let details_dir = match (english, &self.cards_en) {
            (true, Some(_)) => &self.details_en_dir,
            _ => &self.details_dir,
        };
        let path = details_dir.join(format!("{card_id}.json"));
        match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(data) => Ok(json!({ "data_headers": { "result_code": 1 }, "data": data })),
                Err(err) => Err(format!("cannot read JSON {}: {err}", path.display())),
            },
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(not_found()),
            Err(err) => Err(format!("cannot read {}: {err}", path.display())),
        }
    }

    /// `GET /web/System/glossaryList`。
    pub(crate) fn glossary_answer(&self, english: bool) -> Value {
        let glossary = match (english, &self.glossary_en) {
            (true, Some(glossary)) => glossary,
            _ => &self.glossary,
        };
        json!({
            "data_headers": { "result_code": 1 },
            "data": { "glossary_list": glossary },
        })
    }

    /// `GET /web/System/abilityKeywordList`。
    pub(crate) fn keywords_answer(&self, english: bool) -> Value {
        let keywords = match (english, &self.keywords_en) {
            (true, Some(keywords)) => keywords,
            _ => &self.keywords,
        };
        json!({
            "data_headers": { "result_code": 1 },
            "data": { "ability_key_word_list": keywords },
        })
    }

    /// microCMS `GET /api/v1/faq_<lang>?limit=&offset=[&filters=categories[contains]<名前>][&ids=<id>,…][&fields=<欄>,…]`.
    /// `ids` は項目を絞り（並びは `faq.json` の順のまま）、`fields` は項目の欄を絞る。
    pub(crate) fn faq_page(&self, limit: usize, offset: usize, query: &FaqQuery) -> Value {
        let filtered: Vec<&Value> = self
            .faq
            .iter()
            .filter(|entry| match query.category.as_deref() {
                Some(wanted) => entry
                    .get("categories")
                    .and_then(Value::as_array)
                    .is_some_and(|list| list.iter().any(|c| c.as_str() == Some(wanted))),
                None => true,
            })
            .filter(|entry| match &query.ids {
                Some(ids) => entry
                    .get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| ids.iter().any(|wanted| wanted == id)),
                None => true,
            })
            .collect();
        let total = filtered.len();
        let page: Vec<Value> = filtered
            .iter()
            .skip(offset)
            .take(limit)
            .map(|entry| match (&query.fields, entry) {
                (Some(fields), Value::Object(entry)) => Value::Object(
                    entry
                        .iter()
                        .filter(|(key, _)| fields.iter().any(|field| field == *key))
                        .map(|(key, value)| (key.clone(), value.clone()))
                        .collect(),
                ),
                _ => (*entry).clone(),
            })
            .collect();
        json!({ "contents": page, "totalCount": total, "offset": offset, "limit": limit })
    }

    /// usersupport のページ。FAQのツールがたどるチャンクへの参照だけが要る。
    pub(crate) fn faq_html(&self) -> String {
        concat!(
            "<!DOCTYPE html>\n<html lang=\"ja\">\n<head>\n<meta charset=\"utf-8\">\n",
            "<title>cardsim モック（テスト用）</title>\n",
            "<script type=\"module\" src=\"/assets/js/chunks/microcms.mock.js\"></script>\n",
            "</head>\n<body>\n<h1>cardsim モック（テスト用）</h1>\n",
            "<p>ユーザーサポート（FAQ）のモック。FAQ は data/fetched/faq.json から返す。</p>\n",
            "</body>\n</html>\n",
        )
        .to_string()
    }

    /// FAQ取得ツールがJavaScriptから抽出するmicroCMSの接続設定を返す。
    /// `serviceDomain` と `apiKey` の表記を公式サイトに合わせる。
    /// 実際の接続先は取得の `--microcms-base <モック>/api/v1` で指定する。
    pub(crate) fn faq_js(&self) -> String {
        let mut js = String::from(
            "// cardsim mock site: the usersupport page's microCMS config.\n\
             // Same field form as the official chunk; the key is the mock's own.\n\
             const cardsimMockCms = { serviceDomain:'\"mock-cardsim\"',apiKey:'\"",
        );
        js.push_str(FAQ_KEY);
        js.push_str("\"' };\n");
        js
    }

    pub(crate) fn faq_key(&self) -> &'static str {
        FAQ_KEY
    }
}

/// FAQのページの絞り込み。
#[derive(Default)]
pub(crate) struct FaqQuery {
    /// `filters=categories[contains]<名前>`。
    pub category: Option<String>,
    /// `ids=<id>,<id>`。
    pub ids: Option<Vec<String>>,
    /// `fields=<欄>,<欄>`。
    pub fields: Option<Vec<String>>,
}

/// `filters=categories[contains]<名前>`（usersupport のページがタブごとに送るもの）。
pub(crate) fn parse_category_filter(raw: &str) -> Option<&str> {
    raw.strip_prefix("categories[contains]")
}

/// `a,b,c` を並びにする。空の要素は落とす。
pub(crate) fn comma_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn resolve(raw: &Path, kind: &str, version: Option<&str>) -> Result<(PathBuf, bool), String> {
    let current = raw.join(format!("{kind}.json"));
    let Some(version) = version else {
        return Ok((current, false));
    };
    if version == "current" {
        return Ok((current, false));
    }
    let prefix = format!("{kind}-");
    let mut hits: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(raw.join("history")) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(rest) = name.strip_prefix(&prefix) else {
                continue;
            };
            let Some(stamp) = rest.strip_suffix(".json") else {
                continue;
            };
            if stamp.starts_with(version) {
                hits.push(entry.path());
            }
        }
    }
    hits.sort();
    match hits.len() {
        1 => Ok((hits.remove(0), false)),
        0 => Ok((current, true)),
        count => Err(format!(
            "version {version} has {count} {kind} history files (use a longer prefix): {}",
            hits.iter()
                .map(|p| p
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text =
        fs::read_to_string(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    serde_json::from_str(&text).map_err(|err| format!("cannot read JSON {}: {err}", path.display()))
}

/// `path` のJSON。無ければ `None`。読めない・JSONでないものはエラー。
fn read_optional_json(path: &Path) -> Result<Option<Value>, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|err| format!("cannot read JSON {}: {err}", path.display())),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("cannot read {}: {err}", path.display())),
    }
}

fn list_of(value: &Value, key: &str) -> Result<Vec<Value>, String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| format!("{key} is not an array"))
}

fn display_path(path: &Path) -> String {
    path.display().to_string()
}

fn count_files(dir: &Path, extension: &str) -> usize {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == extension))
                .count()
        })
        .unwrap_or(0)
}

/// `{"responseCode":1,"data_headers":{"result_code":1000,"csrf_token":""}}`。
/// 詳細の無いカード id（クレスト、誰も知らない id）への公式の応答。
/// `data` の欄は無い。
fn not_found() -> Value {
    json!({
        "responseCode": 1,
        "data_headers": { "result_code": 1000, "csrf_token": "" },
    })
}

impl Cards {
    fn from_json(value: &Value, details_dir: &Path) -> Result<Cards, String> {
        let object = value.as_object().ok_or("cards.json is not an object")?;
        let details = object
            .get("card_details")
            .and_then(Value::as_object)
            .cloned()
            .ok_or("cards.json has no card_details")?;
        let mut stored: Vec<u64> = Vec::new();
        for (index, id) in object
            .get("sort_card_id_list")
            .and_then(Value::as_array)
            .ok_or("cards.json has no sort_card_id_list")?
            .iter()
            .enumerate()
        {
            let id = id
                .as_u64()
                .ok_or_else(|| format!("sort_card_id_list[{index}] is not a number"))?;
            stored.push(id);
        }
        let common_flag = |id: &u64, flag: &str| {
            details
                .get(&id.to_string())
                .and_then(|card| card.get("common"))
                .and_then(|common| common.get(flag))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        };
        let order: Vec<u64> = stored
            .iter()
            .copied()
            .filter(|id| !common_flag(id, "is_token"))
            .collect();
        let specific = object_map(object, "specific_effect_card_info");
        let mut extra_tokens: Vec<u64> = details
            .keys()
            .filter(|key| !specific.contains_key(*key))
            .filter_map(|key| key.parse::<u64>().ok())
            .filter(|id| common_flag(id, "is_token") && !stored.contains(id))
            .collect();
        extra_tokens.sort_unstable();
        let mut with_tokens = stored;
        with_tokens.extend(extra_tokens);
        let rotation: Vec<u64> = order
            .iter()
            .copied()
            .filter(|id| common_flag(id, "is_include_rotation"))
            .collect();
        let with_tokens_rotation = rotation_tokens(&rotation, details_dir, &specific)?;
        let stats_list = stats_list(&details);
        Ok(Cards {
            fetched_at: object.get("fetched_at").cloned(),
            order,
            rotation,
            with_tokens,
            with_tokens_rotation,
            details,
            cards: object_map(object, "cards"),
            skill_names: object_map(object, "skill_names"),
            skill_replace_text_names: object_map(object, "skill_replace_text_names"),
            tribe_names: object_map(object, "tribe_names"),
            card_set_names: object_map(object, "card_set_names"),
            specific,
            stats_list,
            extra: object
                .iter()
                .filter(|(name, _)| !RESPONSE_FIELDS.contains(&name.as_str()))
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
        })
    }
}

/// ローテーションの一覧に出す並び。
/// ローテーションのカードの後ろに、それらの詳細が関連として含むトークンをidの順に足す（公式の一覧は途中に混ぜるが、保存したデータから並びは決められない）。
/// トークンは `is_include_rotation` を持たないので、印では選べない。
/// `forms` にある形は一覧に並べない。
/// 詳細が無い・読めないときは、どのトークンを出すかを決められないので起動を止める。
fn rotation_tokens(
    rotation: &[u64],
    details_dir: &Path,
    forms: &Map<String, Value>,
) -> Result<Vec<u64>, String> {
    let mut tokens = std::collections::BTreeSet::new();
    for id in rotation {
        let path = details_dir.join(format!("{id}.json"));
        let bytes = fs::read(&path).map_err(|err| {
            format!(
                "cannot read the detail of the rotation card {id} ({}): {err}",
                path.display()
            )
        })?;
        let data = serde_json::from_slice::<Value>(&bytes).map_err(|err| {
            format!(
                "cannot read the detail of the rotation card {id} as JSON ({}): {err}",
                path.display()
            )
        })?;
        let Some(card_details) = data.get("card_details").and_then(Value::as_object) else {
            return Err(format!(
                "the detail of the rotation card {id} ({}) has no card_details",
                path.display()
            ));
        };
        for (key, card) in card_details {
            let is_token = card
                .get("common")
                .and_then(|common| common.get("is_token"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if is_token
                && !forms.contains_key(key)
                && let Ok(id) = key.parse::<u64>()
            {
                tokens.insert(id);
            }
        }
    }
    let mut order: Vec<u64> = rotation.to_vec();
    order.extend(tokens.into_iter().filter(|id| !rotation.contains(id)));
    Ok(order)
}

/// 関連として出てくるカードの `cards` の項目を、そのページのカード（`page_ids`）に絞る。
/// 公式は関連として出るページでは、そのページの関連だけを持つ一部の項目を返す。
fn limited_cards_entry(info: &Value, page_ids: &HashSet<u64>) -> Value {
    let mut out = Map::new();
    if let Some(object) = info.as_object() {
        for (key, value) in object {
            match value {
                Value::Array(ids) => {
                    let kept: Vec<Value> = ids
                        .iter()
                        .filter(|id| id.as_u64().is_some_and(|id| page_ids.contains(&id)))
                        .cloned()
                        .collect();
                    out.insert(key.clone(), Value::Array(kept));
                }
                other => {
                    out.insert(key.clone(), other.clone());
                }
            }
        }
    }
    Value::Object(out)
}

fn object_map(object: &Map<String, Value>, key: &str) -> Map<String, Value> {
    object
        .get(key)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// 知っているすべてのカードの `{"atk":{"min","max"},"life":…,"cost":…}`（すべての形式。公式の応答はローテーションでも無制限でも同じ）。
fn stats_list(details: &Map<String, Value>) -> Value {
    let mut out = Map::new();
    for field in ["atk", "life", "cost"] {
        let mut min: Option<i64> = None;
        let mut max: Option<i64> = None;
        for card in details.values() {
            let Some(value) = card
                .get("common")
                .and_then(|common| common.get(field))
                .and_then(Value::as_i64)
            else {
                continue;
            };
            min = Some(min.map_or(value, |current| current.min(value)));
            max = Some(max.map_or(value, |current| current.max(value)));
        }
        if let (Some(min), Some(max)) = (min, max) {
            out.insert(field.to_string(), json!({ "min": min, "max": max }));
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::parse_category_filter;

    #[test]
    fn category_filter_form() {
        assert_eq!(
            parse_category_filter("categories[contains]faq"),
            Some("faq")
        );
        assert_eq!(parse_category_filter("title[equals]x"), None);
    }
}
