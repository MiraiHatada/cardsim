//! 取得は、失敗した取得や短い取得でデータディレクトリのデータを置き換えてはならない。
//! 変わったものだけを取り、取り込んだ結果は同じ版を空のデータディレクトリへ全部取ったものと値で同じ。
//!
//! 各テストは自作の小さな見本から空きポートでモック（`cardsim-mock-site`）を起動し、`cardsim_fetch::update`・`site_faq` を間隔0（ローカルだけに許す）で向ける。
//! その後、結果と止まった理由の種類、出した行、残ったファイル、モックが数えた要求を確かめる。
//! 終了コードと報告の文は、example の単体テスト（`examples/fetch_cards.rs`・`fetch_faq.rs`）で確かめる。
//!
//! 話題ごとの `mod` に分ける。
//! `whole` は全部の取得と更新、`list_pages` は一覧のページをまたぐ食い違いと知らない欄、`list_failures` は一覧の失敗と手元のファイル。
//! `details` は詳細・参照・形、`faq` はFAQ、`probe` は様子見。
//! `connection` は間隔・再試行・名乗り、`language` は言語、`apply` は書き込みの順と取り込みの検査。
//!
//! 見本はページの境をまたぐテストだけを大きくする。
//! 既定は11枚（1ページ）と12件（1ページ）。
//! 2ページが要る一覧の版の変化は `TWO_PAGES`、3ページ目が要るテストは `LONG_LIST`・`LONG_FAQ` を使う。
//! ページをまたぐ食い違いのテストは、モックではなく2ページだけ返す小さなサーバーを使う。
//!
//! 要求の数は、取得の関数が返った後にモックからそのまま読む（モックは要求が届いた時点で数える）。
//! 実時間で待つのは `Retry-After: 1` の1回だけ。
//! FAQの本文を取っている間の書き換えは、小さなサーバーが本文の要求を止め、テストが解放するまで答えないゲートで順序を作る。

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use cardsim_fetch::endpoints::Site;
use cardsim_fetch::site::{Access, Connection, SiteError};
use cardsim_fetch::site_cards::{
    self, CardsOutcome, CardsRequest, DetailFailure, Format, ProbeReport, TermsChange, TermsFile,
};
use cardsim_fetch::site_faq::{self, FaqRequest};
use cardsim_fetch::update::{self, ApplyOutcome, UpdateCheck, UpdateRequest};
use cardsim_fetch::{DataLang, lang};
use cardsim_mock_site::{Fault, FaultRule, MockSite, Options, Side};
use serde_json::{Map, Value, json};

/// ページの境をまたがない見本の一覧のカード（11枚とトークン1枚）。
const LISTED: usize = 11;
/// 30枚のページが2つになる見本の一覧のカード（35枚とトークン1枚）。
const TWO_PAGES: usize = 35;
/// 一覧に出るトークン（`include_token=1`）。
const TOKEN: u64 = 90_000_010;
/// 主な見本のFAQ。100件のページが1つ（12件）。
const FAQ_ENTRIES: usize = 12;
/// ページの境を2つまたぐ一覧（30枚・30枚・6枚の3ページ。65枚とトークン1枚）。
const LONG_LIST: usize = 65;
/// ページの境を2つまたぐFAQ（100件・100件・1件の3ページ。201件）。
const LONG_FAQ: usize = 201;

/// 間隔も再試行の待ちも0。ローカルの取得先だけに許す。
fn fast() -> Access {
    Access {
        interval: Duration::ZERO,
        retry_wait: Duration::ZERO,
        proxy: None,
    }
}

/// `url`（モックや小さなサーバー）への接続。
fn connect_to(url: &str) -> Connection {
    Connection::open(Site::at(url), &fast()).unwrap_or_else(|err| panic!("{err}"))
}

fn connect(site: &MockSite) -> Connection {
    connect_to(site.url())
}

/// 見本の `raw/` の中身。詳細と画像は `card_details` から作る。
struct Raw {
    cards: Value,
    glossary: Value,
    keywords: Value,
    faq: Value,
}

/// モック用の小さな `data/`。
/// 一覧のカード（それぞれ詳細のファイルと画像つき）、一覧の3枚目が関連として指すトークン1枚、詳細の無い形2つ（公式の返事はresult_code 1000）、用語集、キーワード、FAQ。
/// 名前と文はすべて自作。
/// `cards.json` は取得の道具が書く形（`sort_card_id_list` にトークンを含まない）で、モックが `include_token=1` の一覧の後ろにトークンを足す。
struct Fixture {
    dir: PathBuf,
    listed: Vec<u64>,
    faq_entries: usize,
}

impl Fixture {
    fn new(name: &str, cards: usize, faq_entries: usize) -> Fixture {
        Fixture::build(name, cards, faq_entries, |_| {})
    }

    /// `edit` は書く前の中身を変える。詳細と画像は変えた後の `card_details` から作る。
    fn build(name: &str, cards: usize, faq_entries: usize, edit: impl Fn(&mut Raw)) -> Fixture {
        let dir = scratch_dir(name);
        let _ = fs::remove_dir_all(&dir);
        let raw = dir.join("fetched");
        fs::create_dir_all(raw.join("details")).expect("details dir");
        fs::create_dir_all(raw.join("images")).expect("images dir");

        // 最初の2枚は公式の形のid（形の親になる）。ほかは公式の形でないid。
        let listed: Vec<u64> = (0..cards as u64)
            .map(|index| match index {
                0 | 1 => 10_021_110 + index * 10,
                _ => 20_000_000 + index * 10,
            })
            .collect();
        // 形は最初の2つのidにぶら下がる（id + 2）。公式のサイトと同じ。
        let forms: Vec<u64> = listed.iter().take(2).map(|id| id + 2).collect();

        let mut details = Map::new();
        let mut infos = Map::new();
        for (index, id) in listed.iter().enumerate() {
            details.insert(
                id.to_string(),
                card_detail(*id, &format!("カード{index}"), index % 2 == 0),
            );
            let specific: Vec<Value> = forms
                .get(index)
                .map(|form| json!(form))
                .into_iter()
                .collect();
            let related: Vec<u64> = if index == 2 { vec![TOKEN] } else { Vec::new() };
            infos.insert(
                id.to_string(),
                json!({ "related_card_ids": related, "specific_effect_card_ids": specific }),
            );
        }
        if cards > 2 {
            let mut token = card_detail(TOKEN, "見本のトークン", false);
            token["common"]["is_token"] = json!(true);
            token["common"]["skill_text"] = json!("見本の能力1");
            details.insert(TOKEN.to_string(), token);
            // 本物のサイトと同じく、トークンの `cards` の項目は自分を指す。
            // 関連として出るページでは、そのページのカードに絞った一部になる。
            infos.insert(
                TOKEN.to_string(),
                json!({ "related_card_ids": [TOKEN], "specific_effect_card_ids": [] }),
            );
        }
        let mut specific = Map::new();
        for form in &forms {
            specific.insert(
                form.to_string(),
                json!({ "specific_effect_type": 1, "cost": 0, "skill_text": "【カウントダウン_1】" }),
            );
            infos.insert(
                form.to_string(),
                json!({ "related_card_ids": [], "specific_effect_card_ids": [] }),
            );
        }

        let mut raw_files = Raw {
            cards: json!({
                "fetched_at": "2026-01-01T00:00:00+00:00",
                "format": "all",
                "count": details.len(),
                "card_details": details,
                "sort_card_id_list": listed,
                "cards": infos,
                "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
                "skill_replace_text_names": {},
                "tribe_names": { "0": "-", "8": "土の印" },
                "card_set_names": { "10000": "テスト" },
                "specific_effect_card_info": specific,
            }),
            glossary: json!({
                "fetched_at": "2026-01-01T00:00:00+00:00",
                "glossary_list": [{ "title": "見本の語", "text": "見本の語の説明" }],
            }),
            keywords: json!({
                "fetched_at": "2026-01-01T00:00:00+00:00",
                "ability_key_word_list": [
                    { "title": "ファンファーレ", "text": "見本のキーワードの説明" }
                ],
            }),
            faq: faq_json(faq_entries),
        };
        edit(&mut raw_files);
        let cards_json = &raw_files.cards;
        // 詳細は自分と、関連として指すカードを含む（公式と同じ）。
        let card_details = cards_json["card_details"]
            .as_object()
            .expect("card_details");
        for (id, card) in card_details {
            let mut sub_details = Map::new();
            let mut sub_cards = Map::new();
            sub_details.insert(id.clone(), card.clone());
            sub_cards.insert(id.clone(), cards_json["cards"][id].clone());
            for related in cards_json["cards"][id]["related_card_ids"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let key = related.to_string();
                if let Some(card) = card_details.get(&key) {
                    sub_details.insert(key.clone(), card.clone());
                    sub_cards.insert(key.clone(), cards_json["cards"][&key].clone());
                }
            }
            write_json(
                &raw.join("details").join(format!("{id}.json")),
                &json!({
                    "cards": sub_cards,
                    "card_details": sub_details,
                    "specific_effect_card_info": [],
                    "tribe_names": { "0": "-", "8": "土の印" },
                    "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
                }),
            );
            let hash = card["common"]["card_image_hash"].as_str().expect("hash");
            fs::write(
                raw.join("images").join(format!("{hash}.png")),
                image_bytes(hash),
            )
            .expect("image");
        }
        write_json(&raw.join("cards.json"), &raw_files.cards);
        write_json(&raw.join("glossary.json"), &raw_files.glossary);
        write_json(&raw.join("keywords.json"), &raw_files.keywords);
        write_json(&raw.join("faq.json"), &raw_files.faq);
        Fixture {
            dir,
            listed,
            faq_entries: raw_files.faq["contents"].as_array().map_or(0, Vec::len),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn faq_entry(id: &str, index: usize, updated: &str) -> Value {
    json!({
        "id": id,
        "createdAt": "2026-01-01T00:00:00.000Z",
        "updatedAt": updated,
        "publishedAt": "2026-01-01T00:00:00.000Z",
        "revisedAt": updated,
        "question": format!("質問{index}"),
        "answer": format!("<p>回答{index}<br>次の行&amp;記号</p>"),
        "categories": ["faq"],
        "isChecking": false,
    })
}

fn faq_json(entries: usize) -> Value {
    let faq: Vec<Value> = (0..entries)
        .map(|index| faq_entry(&format!("faq{index}"), index, "2026-01-01T00:00:00.000Z"))
        .collect();
    json!({ "fetched_at": "2026-01-01T000000Z", "lang": "ja", "contents": faq })
}

fn card_detail(id: u64, name: &str, rotation: bool) -> Value {
    json!({
        "common": {
            "card_id": id,
            "name": name,
            "atk": id % 7,
            "life": id % 5 + 1,
            "cost": (id / 10) % 10,
            "type": 1,
            "class": 2,
            "tribes": [],
            "is_token": false,
            "is_include_rotation": rotation,
            "skill_text": "",
            "flavour_text": "",
            "card_image_hash": format!("hash{id}"),
            "card_set_id": 10000,
            "rarity": 1,
            "questions": [],
        },
        "evo": [],
        "style_card_list": [],
    })
}

/// 画像はハッシュごとに違うバイト列（取ったものと突き合わせる）。
fn image_bytes(hash: &str) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\nfixture ".to_vec();
    bytes.extend(hash.as_bytes());
    bytes
}

fn scratch_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("fetch-robust-{}-{name}", std::process::id()))
}

fn scratch_out(name: &str) -> PathBuf {
    let dir = scratch_dir(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn write_json(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec_pretty(value).expect("json"))
        .unwrap_or_else(|err| panic!("cannot write {}: {err}", path.display()));
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(
        &fs::read(path).unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display())),
    )
    .unwrap_or_else(|err| panic!("{} is not JSON: {err}", path.display()))
}

/// 取得の時刻を除いた中身。
fn without_time(path: &Path) -> Value {
    let mut value = read_json(path);
    value
        .as_object_mut()
        .expect("an object")
        .remove("fetched_at");
    value
}

fn start(fixture: &Fixture) -> MockSite {
    MockSite::start(Options {
        data_dir: fixture.dir.clone(),
        port: 0,
        ..Options::default()
    })
    .expect("the mock starts")
}

fn start_with_b(a: &Fixture, b: &Fixture) -> MockSite {
    MockSite::start(Options {
        data_dir: a.dir.clone(),
        data_dir_b: Some(b.dir.clone()),
        port: 0,
        ..Options::default()
    })
    .expect("the mock starts")
}

/// 取得の結果と、出した行をつないだもの。
struct Run<T> {
    result: T,
    text: String,
}

/// 確かめて取り込む。`request` の部分だけを問う。
fn update_with(
    site: &MockSite,
    out: &Path,
    request: &UpdateRequest,
) -> Run<Result<ApplyOutcome, SiteError>> {
    let mut text = String::new();
    let mut log = |line: &str| {
        text.push_str(line);
        text.push('\n');
    };
    let mut conn = connect(site);
    let result = update::check(&mut conn, out, request, &mut log)
        .and_then(|checked| checked.apply(&mut conn, &mut log));
    Run { result, text }
}

/// 確かめるだけ。
fn check_only(site: &MockSite, out: &Path, request: &UpdateRequest) -> UpdateCheck {
    update::check(&mut connect(site), out, request, &mut |_| {})
        .unwrap_or_else(|err| panic!("the check stopped: {err}"))
}

/// カードとキーワード・用語集を、コマンドと同じく確かめて取り込む。
fn fetch_cards(
    site: &MockSite,
    out: &Path,
    edit: impl FnOnce(&mut CardsRequest),
) -> Run<Result<CardsOutcome, SiteError>> {
    let mut request = CardsRequest::default();
    edit(&mut request);
    let run = update_with(
        site,
        out,
        &UpdateRequest {
            cards: Some(request),
            faq: None,
        },
    );
    Run {
        result: run
            .result
            .map(|outcome| outcome.cards.expect("the cards were asked for")),
        text: run.text,
    }
}

fn fetch_images(site: &MockSite, out: &Path) -> Run<Result<(), SiteError>> {
    let mut text = String::new();
    let result = site_cards::fetch_missing_images(
        &mut connect(site),
        out,
        DataLang::Ja,
        &mut |line: &str| {
            text.push_str(line);
            text.push('\n');
        },
    );
    Run { result, text }
}

fn probe(site: &MockSite, out: &Path, format: Format) -> Run<Result<ProbeReport, SiteError>> {
    let mut text = String::new();
    let result = site_cards::probe(
        &mut connect(site),
        format,
        DataLang::Ja,
        Some(out),
        &mut |line: &str| {
            text.push_str(line);
            text.push('\n');
        },
    );
    Run { result, text }
}

/// FAQを確かめて取り込む（`fetch-faq fetch` と同じ処理）。`Ok` は項目の数。
fn fetch_faq(site: &MockSite, out: &Path, allow_shrink: bool) -> Run<Result<usize, SiteError>> {
    let request = FaqRequest {
        allow_shrink,
        ..FaqRequest::default()
    };
    fetch_faq_with(site, out, &request)
}

/// 指定した言語など、`request` のとおりにFAQを確かめて取り込む。
fn fetch_faq_with(
    site: &MockSite,
    out: &Path,
    request: &FaqRequest,
) -> Run<Result<usize, SiteError>> {
    let mut text = String::new();
    let mut log = |line: &str| {
        text.push_str(line);
        text.push('\n');
    };
    let mut conn = connect(site);
    let result = site_faq::check(&mut conn, out, request, &mut log)
        .and_then(|checked| checked.apply(&mut conn, &mut log))
        .map(|outcome| outcome.entries);
    Run { result, text }
}

/// 止まったことと、その理由の種類を確かめ、説明を返す。
fn stopped<T: std::fmt::Debug>(
    run: &Run<Result<T, SiteError>>,
    kind: fn(&SiteError) -> bool,
) -> String {
    match &run.result {
        Err(err) if kind(err) => err.to_string(),
        Err(err) => panic!("stopped with another kind: {err:?}\n{}", run.text),
        Ok(value) => panic!("did not stop: {value:?}\n{}", run.text),
    }
}

fn completed<T: std::fmt::Debug>(run: &Run<Result<T, SiteError>>) -> &T {
    match &run.result {
        Ok(outcome) => outcome,
        Err(why) => panic!("stopped: {why}\n{}", run.text),
    }
}

fn is_request(err: &SiteError) -> bool {
    matches!(err, SiteError::Request(_))
}

fn is_shape(err: &SiteError) -> bool {
    matches!(err, SiteError::Shape(_))
}

fn is_version_changed(err: &SiteError) -> bool {
    matches!(err, SiteError::VersionChanged(_))
}

fn is_shrink(err: &SiteError) -> bool {
    matches!(err, SiteError::Shrink(_))
}

fn is_stored(err: &SiteError) -> bool {
    matches!(err, SiteError::Stored(_))
}

fn is_save(err: &SiteError) -> bool {
    matches!(err, SiteError::Save(_))
}

fn is_language(err: &SiteError) -> bool {
    matches!(err, SiteError::Language(_))
}

fn is_settings(err: &SiteError) -> bool {
    matches!(err, SiteError::Settings(_))
}

fn listed_ids(cards: &Value) -> usize {
    cards["sort_card_id_list"]
        .as_array()
        .expect("sort_card_id_list")
        .len()
}

fn history_files(dir: &Path, kind: &str) -> usize {
    fs::read_dir(dir.join("history"))
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| {
                    let name = entry.file_name().to_string_lossy().to_string();
                    name.starts_with(&format!("{kind}-"))
                        && Path::new(&name)
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                })
                .count()
        })
        .unwrap_or(0)
}

/// ディレクトリのファイルの名前。
fn file_names(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// 記録のうち `endpoint` の要求の問い合わせ文字列。
fn logged_queries(stats: &Value, endpoint: &str) -> Vec<String> {
    stats["log"]
        .as_array()
        .expect("log")
        .iter()
        .filter(|entry| entry["endpoint"] == endpoint)
        .filter_map(|entry| entry["query"].as_str().map(str::to_string))
        .collect()
}

fn everywhere(fault: Fault) -> Option<FaultRule> {
    Some(FaultRule::everywhere(fault))
}

fn only(
    fault: Fault,
    path: Option<&str>,
    query: Option<&str>,
    times: Option<usize>,
) -> Option<FaultRule> {
    Some(FaultRule {
        fault,
        path: path.map(str::to_string),
        query: query.map(str::to_string),
        times,
    })
}

/// 主な見本の `cards.json` を `edit` で変えたもの。版Bで、切り替えの後にモックが返す。詳細と画像は変えた後のもの。
fn next_version(name: &str, cards: usize, edit: impl Fn(&mut Value)) -> Fixture {
    Fixture::build(name, cards, FAQ_ENTRIES, |raw| edit(&mut raw.cards))
}

/// 1件の要求の頭を記録し、404で答える小さなサーバー。
fn recording_site() -> (String, Arc<Mutex<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    let seen = Arc::new(Mutex::new(String::new()));
    let record = Arc::clone(&seen);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buffer = [0u8; 4096];
            let mut head = Vec::new();
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => head.extend_from_slice(&buffer[..n]),
                }
            }
            record
                .lock()
                .expect("record")
                .push_str(&String::from_utf8_lossy(&head));
            let _ = stream.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });
    (url, seen)
}

/// 英語の一覧の見本。`listed` のカードはすべて英語名で、辞書は英語の印を持つ。
fn english_cards(listed: &[u64]) -> Value {
    let mut details = Map::new();
    let mut infos = Map::new();
    for (index, id) in listed.iter().enumerate() {
        details.insert(
            id.to_string(),
            card_detail(*id, &format!("English Card {index}"), true),
        );
        infos.insert(
            id.to_string(),
            json!({ "related_card_ids": [], "specific_effect_card_ids": [] }),
        );
    }
    json!({
        "fetched_at": "2026-01-01T00:00:00+00:00",
        "format": "all",
        "count": details.len(),
        "card_details": details,
        "sort_card_id_list": listed,
        "cards": infos,
        "skill_names": { "1": "Fanfare", "41": "Skybound Art", "42": "Super Skybound Art" },
        "skill_replace_text_names": {},
        "tribe_names": { "0": "-", "8": "Earth Sigil" },
        "card_set_names": { "10000": "Test Set" },
        "specific_effect_card_info": {},
    })
}

/// 英語のディレクトリ（`cards_en.json`・`details_en/`・`glossary_en.json`・`keywords_en.json`）を `fixture` の `data/fetched/` に書く。
/// モックは `Lang: en` の要求にこれで答える。
fn write_english(fixture: &Fixture, listed: &[u64]) {
    let raw = fixture.dir.join("fetched");
    let english = english_cards(listed);
    write_json(&raw.join("cards_en.json"), &english);
    fs::create_dir_all(raw.join("details_en")).expect("details_en dir");
    for id in listed {
        let key = id.to_string();
        let mut detail = json!({
            "cards": {},
            "card_details": {},
            "specific_effect_card_info": [],
            "tribe_names": { "0": "-", "8": "Earth Sigil" },
            "skill_names": { "1": "Fanfare" },
        });
        detail["cards"][key.as_str()] =
            json!({ "related_card_ids": [], "specific_effect_card_ids": [] });
        detail["card_details"][key.as_str()] = english["card_details"][key.as_str()].clone();
        write_json(&raw.join("details_en").join(format!("{id}.json")), &detail);
    }
    write_json(
        &raw.join("glossary_en.json"),
        &json!({
            "fetched_at": "2026-01-01T00:00:00+00:00",
            "glossary_list": [{ "title": "English term", "text": "An English explanation" }],
        }),
    );
    write_json(
        &raw.join("keywords_en.json"),
        &json!({
            "fetched_at": "2026-01-01T00:00:00+00:00",
            "ability_key_word_list": [{ "title": "Fanfare", "text": "An English keyword" }],
        }),
    );
}

/// 英語の辞書を持つ一覧の1ページ（言語の印の試験用）。
fn english_list_page(ids: &[u64]) -> String {
    let mut page = english_cards(ids);
    page["count"] = json!(ids.len());
    json!({ "data_headers": { "result_code": 1 }, "data": page }).to_string()
}

/// 一覧の `offset` で決めたページを返す小さなサーバー。
/// `/web/System/` は `{}`、他は404。
/// 同じページを何度でも返すので、確かめの後の1ページ目の問い直しも通る。
fn paged_site(pages: Vec<String>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    let pages = Arc::new(pages);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buffer = [0u8; 4096];
            let mut head = Vec::new();
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => head.extend_from_slice(&buffer[..n]),
                }
            }
            let head = String::from_utf8_lossy(&head).to_string();
            let target = head.split(' ').nth(1).unwrap_or("").to_string();
            let body = if target.starts_with("/web/System/") {
                Some("{}".to_string())
            } else if target.starts_with("/web/CardList/cardList") {
                let offset: usize = target
                    .split("offset=")
                    .nth(1)
                    .and_then(|rest| rest.split('&').next())
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0);
                pages.get(offset / 30).cloned()
            } else {
                None
            };
            let answer = match body {
                Some(body) => format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ),
                None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_string(),
            };
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    url
}

/// 決めた本文を200で返すサーバー。
/// パスの先頭で応答の列を選び、同じパスの2度目からは次の本文（最後の本文は繰り返す）。
/// モックが作れない応答（JSONでない本文、数の合わないFAQ）を作る。
fn canned_site(routes: Vec<(&'static str, Vec<String>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    let routes = Arc::new(Mutex::new(routes));
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buffer = [0u8; 4096];
            let mut head = Vec::new();
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => head.extend_from_slice(&buffer[..n]),
                }
            }
            let head = String::from_utf8_lossy(&head).to_string();
            let path = head.split(' ').nth(1).unwrap_or("").to_string();
            let body = {
                let mut routes = routes.lock().expect("routes");
                match routes
                    .iter_mut()
                    .find(|(prefix, _)| path.starts_with(*prefix))
                {
                    Some((_, bodies)) if bodies.len() > 1 => Some(bodies.remove(0)),
                    Some((_, bodies)) => bodies.first().cloned(),
                    None => None,
                }
            };
            let answer = match body {
                Some(body) => format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ),
                None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_string(),
            };
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    url
}

/// 公式の形の一覧の1ページ（`count` 枚、このページに載るのは `ids`）。
fn list_page(count: usize, ids: &[u64]) -> String {
    let details: Map<String, Value> = ids
        .iter()
        .map(|id| (id.to_string(), card_detail(*id, "見本", true)))
        .collect();
    json!({
        "data_headers": { "result_code": 1 },
        "data": {
            "count": count,
            "card_details": details,
            "sort_card_id_list": ids,
            "cards": {},
            "specific_effect_card_info": {},
            "skill_replace_text_names": {},
            "card_set_names": { "10000": "テスト" },
            "tribe_names": { "8": "土の印" },
            "skill_names": { "41": "奥義", "42": "解放奥義" },
        },
    })
    .to_string()
}

/// 版Aから版Bで変わるカード（一覧の11枚目。どの見本でも1ページ目）。
const CHANGED_CARD: u64 = 20_000_100;
/// 版Bの新しい弾のカード。
const NEW_SET: [u64; 3] = [40_000_000, 40_000_010, 40_000_020];

/// 版Aから版Bへの変化：新しい弾、既存のカードのコストと文面、トークンの文面、FAQの追加・改訂・削除、用語集。
fn next_raw(raw: &mut Raw) {
    let cards = &mut raw.cards;
    let mut listed = cards["sort_card_id_list"]
        .as_array()
        .cloned()
        .expect("list");
    for (index, id) in NEW_SET.iter().enumerate() {
        let mut card = card_detail(*id, &format!("新しい弾のカード{index}"), true);
        card["common"]["card_set_id"] = json!(10010);
        cards["card_details"][id.to_string()] = card;
        cards["cards"][id.to_string()] =
            json!({ "related_card_ids": [], "specific_effect_card_ids": [] });
        listed.push(json!(id));
    }
    cards["sort_card_id_list"] = json!(listed);
    cards["card_set_names"]["10010"] = json!("新しい弾");
    let common = &mut cards["card_details"][CHANGED_CARD.to_string()]["common"];
    common["cost"] = json!(common["cost"].as_u64().expect("cost") + 1);
    common["skill_text"] = json!("見本の能力2");
    cards["card_details"][TOKEN.to_string()]["common"]["skill_text"] = json!("見本の能力2");

    raw.glossary["glossary_list"]
        .as_array_mut()
        .expect("glossary")
        .push(json!({ "title": "新しい語", "text": "新しい語の説明" }));
    next_faq(&mut raw.faq);
}

/// 版Aから版BへのFAQの変化：2件の追加、1件の改訂、1件の削除。
fn next_faq(faq: &mut Value) {
    let contents = faq["contents"].as_array_mut().expect("contents");
    contents.retain(|entry| entry["id"] != "faq7");
    for entry in contents.iter_mut().filter(|entry| entry["id"] == "faq3") {
        entry["answer"] = json!("<p>回答3<br>追記した行</p>");
        entry["updatedAt"] = json!("2026-02-01T00:00:00.000Z");
        entry["revisedAt"] = json!("2026-02-01T00:00:00.000Z");
    }
    // microCMS の既定の並びは新しい項目が先。
    contents.insert(0, faq_entry("faqnew1", 1001, "2026-02-01T00:00:00.000Z"));
    contents.insert(0, faq_entry("faqnew0", 1000, "2026-02-01T00:00:00.000Z"));
}

/// `a` の raw を写し、FAQだけを次の版にした Fixture。カードと詳細は版Aと同じ。
fn with_next_faq(a: &Fixture, name: &str) -> Fixture {
    let dir = scratch_dir(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("fetched/details")).expect("details");
    for entry in fs::read_dir(a.dir.join("fetched/details")).expect("details") {
        let entry = entry.expect("a detail");
        fs::copy(
            entry.path(),
            dir.join("fetched/details").join(entry.file_name()),
        )
        .expect("copy a detail");
    }
    for file in ["cards.json", "glossary.json", "keywords.json"] {
        fs::copy(
            a.dir.join("fetched").join(file),
            dir.join("fetched").join(file),
        )
        .unwrap_or_else(|err| panic!("cannot copy {file}: {err}"));
    }
    let mut faq = read_json(&a.dir.join("fetched").join("faq.json"));
    next_faq(&mut faq);
    write_json(&dir.join("fetched").join("faq.json"), &faq);
    Fixture {
        dir,
        listed: a.listed.clone(),
        faq_entries: faq["contents"].as_array().map_or(0, Vec::len),
    }
}

/// カード（画像も）とFAQを取る。
fn everything() -> UpdateRequest {
    UpdateRequest {
        cards: Some(CardsRequest {
            images: true,
            ..CardsRequest::default()
        }),
        faq: Some(FaqRequest::default()),
    }
}

/// ディレクトリの下のすべてのファイルの中身。
fn snapshot(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(&next).expect("dir").flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.insert(path.clone(), fs::read(&path).expect("file"));
            }
        }
    }
    files
}

/// FAQの項目の一覧と本文を、決めた応答で返すサーバー。
fn faq_canned_site_pages(index: Vec<String>, bodies: Option<String>) -> String {
    let mut routes: Vec<(&'static str, Vec<String>)> = vec![
        (
            "/ja/usersupport/",
            vec![r#"<script src="/assets/js/chunks/microcms.test.js"></script>"#.to_string()],
        ),
        (
            "/assets/js/chunks/microcms.",
            vec![r#"x={serviceDomain:'"test"',apiKey:'"key1"'}"#.to_string()],
        ),
        ("/api/v1/faq_ja?limit=", index),
    ];
    if let Some(bodies) = bodies {
        routes.push(("/api/v1/faq_ja?ids=", vec![bodies]));
    }
    canned_site(routes)
}

fn faq_canned_site(index: &Value, bodies: &Value) -> String {
    faq_canned_site_pages(vec![index.to_string()], Some(bodies.to_string()))
}

/// FAQの項目の一覧と本文を返す小さなサーバー。
/// 本文（`ids=`）の要求が届くと `Receiver` に知らせ、`Sender` を受け取るまで答えない。
/// 項目は `faq` の `contents` から作る。
fn gated_faq_site(faq: &Value) -> (String, Receiver<()>, Sender<()>) {
    let contents = faq["contents"].as_array().expect("contents").clone();
    let index = json!({
        "contents": contents.iter().map(|entry| {
            json!({ "id": entry["id"], "updatedAt": entry["updatedAt"] })
        }).collect::<Vec<_>>(),
        "totalCount": contents.len(),
        "offset": 0,
        "limit": 100,
    })
    .to_string();
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    let (arrived, arrived_rx) = std::sync::mpsc::channel();
    let (release, release_rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buffer = [0u8; 4096];
            let mut head = Vec::new();
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => head.extend_from_slice(&buffer[..n]),
                }
            }
            let head = String::from_utf8_lossy(&head).to_string();
            let target = head.split(' ').nth(1).unwrap_or("").to_string();
            let body = if target.starts_with("/ja/usersupport/") {
                Some(r#"<script src="/assets/js/chunks/microcms.test.js"></script>"#.to_string())
            } else if target.starts_with("/assets/js/chunks/microcms.") {
                Some(r#"x={serviceDomain:'"test"',apiKey:'"key1"'}"#.to_string())
            } else if target.contains("ids=") {
                let ids = target
                    .split("ids=")
                    .nth(1)
                    .and_then(|rest| rest.split('&').next())
                    .unwrap_or("");
                let wanted: Vec<Value> = contents
                    .iter()
                    .filter(|entry| ids.split(',').any(|id| entry["id"] == id))
                    .cloned()
                    .collect();
                let page = json!({
                    "contents": wanted,
                    "totalCount": wanted.len(),
                    "offset": 0,
                    "limit": wanted.len(),
                });
                arrived.send(()).expect("the test is listening");
                release_rx.recv().expect("the test releases the body");
                Some(page.to_string())
            } else if target.starts_with("/api/v1/faq_ja?limit=") {
                Some(index.clone())
            } else {
                None
            };
            let answer = match body {
                Some(body) => format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ),
                None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_string(),
            };
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    (url, arrived_rx, release)
}

mod whole {
    use super::*;

    #[test]
    fn a_whole_fetch_writes_what_the_site_serves() {
        let fixture = Fixture::new("whole", LISTED, FAQ_ENTRIES);
        let site = start(&fixture);
        let out = scratch_out("whole-out");

        let run = fetch_cards(&site, &out, |request| request.images = true);
        let outcome = completed(&run);
        assert!(outcome.ok(), "{outcome:?}\n{}", run.text);
        assert!(outcome.written);
        assert!(
            run.text.contains("[OK] cards.json converts"),
            "{}",
            run.text
        );

        let served = read_json(&fixture.dir.join("fetched/cards.json"));
        let written = read_json(&out.join("cards.json"));
        for key in [
            "card_details",
            "cards",
            "skill_names",
            "tribe_names",
            "card_set_names",
            "specific_effect_card_info",
        ] {
            assert_eq!(written[key], served[key], "{key}");
        }
        // 一覧はトークンを含む。モックは一覧のカードの後ろにトークンを並べる。
        let mut listed: Vec<Value> = fixture.listed.iter().map(|id| json!(id)).collect();
        listed.push(json!(TOKEN));
        assert_eq!(written["sort_card_id_list"], json!(listed));
        assert_eq!(written["format"], "all");
        assert_eq!(written["count"], LISTED + 1);
        // 詳細は一覧のカードとトークン。形（クレスト）には公式に詳細が無いので取らない。
        let mut fetched: Vec<String> = outcome.fetched_details.clone();
        fetched.sort();
        let mut expected: Vec<String> = fixture.listed.iter().map(u64::to_string).collect();
        expected.push(TOKEN.to_string());
        expected.sort();
        assert_eq!(fetched, expected);
        for id in fixture.listed.iter().chain([&TOKEN]) {
            let hash = format!("hash{id}");
            assert_eq!(
                fs::read(out.join("images").join(format!("{hash}.png"))).expect("image"),
                image_bytes(&hash),
                "image of {id}"
            );
            assert_eq!(
                read_json(&out.join("details").join(format!("{id}.json"))),
                read_json(
                    &fixture
                        .dir
                        .join("fetched/details")
                        .join(format!("{id}.json"))
                )
            );
        }
        let keywords = read_json(&out.join("keywords.json"));
        assert_eq!(
            keywords["ability_key_word_list"][0]["text"],
            "見本のキーワードの説明"
        );
        assert!(
            keywords["fetched_at"]
                .as_str()
                .is_some_and(|at| at.ends_with("+00:00"))
        );

        let faq = fetch_faq(&site, &out.join("faq.json"), false);
        assert_eq!(faq.result, Ok(FAQ_ENTRIES), "{}", faq.text);
        let written = read_json(&out.join("faq.json"));
        assert_eq!(
            written["contents"],
            read_json(&fixture.dir.join("fetched/faq.json"))["contents"]
        );
        assert_eq!(written["lang"], "ja");
    }

    /// ローテーションの一覧はトークンを含む（ローテーションのカードの詳細が関連として指すもの）。
    /// 取得はそのトークンを一覧に入れ、詳細と画像も取る。
    #[test]
    fn a_rotation_fetch_takes_the_tokens_its_cards_refer_to() {
        let fixture = Fixture::new("rotation-token", 12, 5);
        let site = start(&fixture);
        let out = scratch_out("rotation-token-out");

        let run = fetch_cards(&site, &out, |request| {
            request.format = Format::Rotation;
            request.images = true;
        });
        let outcome = completed(&run);
        assert!(outcome.ok(), "{outcome:?}\n{}", run.text);

        // 一覧はローテーションの印を持つカード（見本では1枚おき）と、その詳細が指すトークン。
        let mut expected: Vec<Value> = fixture
            .listed
            .iter()
            .enumerate()
            .filter(|(index, _)| index % 2 == 0)
            .map(|(_, id)| json!(id))
            .collect();
        expected.push(json!(TOKEN));
        let written = read_json(&out.join("cards.json"));
        assert_eq!(written["sort_card_id_list"], json!(expected));
        assert_eq!(written["count"], expected.len());
        assert_eq!(written["format"], "rotation");
        assert_eq!(
            written["card_details"][TOKEN.to_string()]["common"]["is_token"],
            true
        );

        // トークンの詳細と画像も取る。
        assert!(
            outcome
                .fetched_details
                .iter()
                .any(|id| id == &TOKEN.to_string()),
            "the token's detail was not fetched: {:?}",
            outcome.fetched_details
        );
        assert_eq!(
            read_json(&out.join("details").join(format!("{TOKEN}.json"))),
            read_json(
                &fixture
                    .dir
                    .join("fetched/details")
                    .join(format!("{TOKEN}.json"))
            )
        );
        let hash = format!("hash{TOKEN}");
        assert_eq!(
            fs::read(out.join("images").join(format!("{hash}.png"))).expect("the token's image"),
            image_bytes(&hash)
        );
    }

    /// 初めての取得は、一覧の全部のカード（トークンと別の形を含む）と弾が「増えた」。
    #[test]
    fn a_first_fetch_reports_every_card_and_set_as_added() {
        let fixture = Fixture::new("first-fetch", 3, 1);
        let site = start(&fixture);
        let out = scratch_out("first-fetch-out");

        let checked = check_only(
            &site,
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: None,
            },
        );
        let report = checked.report();
        let cards = report.cards.as_ref().expect("cards");
        assert!(!cards.stored);
        assert_eq!(cards.stored_format, None);
        let mut expected: Vec<String> = fixture.listed.iter().map(u64::to_string).collect();
        expected.extend(fixture.listed.iter().take(2).map(|id| (id + 2).to_string()));
        expected.push(TOKEN.to_string());
        expected.sort();
        assert_eq!(cards.added, expected);
        assert!(cards.changed.is_empty() && cards.removed.is_empty());
        assert_eq!(
            cards.added_sets,
            vec![("10000".to_string(), "テスト".to_string())]
        );
        assert!(cards.removed_sets.is_empty() && cards.renamed_sets.is_empty());
        assert!(cards.other_changes.is_empty());
        assert_eq!(cards.shrink, None);
        assert!(cards.list_changed());
        assert!(!report.is_unchanged());

        // 取り込むと、データディレクトリが一覧で埋まる。
        let outcome = checked
            .apply(&mut connect(&site), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        assert!(outcome.cards.as_ref().expect("cards").written);
        assert_eq!(
            listed_ids(&read_json(&out.join("cards.json"))),
            fixture.listed.len() + 1
        );

        // 読めない `cards.json` は、比べる手元が無いのと同じで、一覧のカードがすべて「増えた」。
        let served = read_json(&fixture.dir.join("fetched/cards.json"));
        let mut expected = BTreeSet::new();
        for field in ["card_details", "cards", "specific_effect_card_info"] {
            expected.extend(served[field].as_object().expect("a dict").keys().cloned());
        }
        for (name, text) in [
            ("not-an-object", json!([]).to_string()),
            ("not-json", "not json".to_string()),
        ] {
            let out = scratch_out(&format!("broken-stored-{name}"));
            fs::write(out.join("cards.json"), &text).expect("cards.json");
            let checked = check_only(
                &site,
                &out,
                &UpdateRequest {
                    cards: Some(CardsRequest::default()),
                    faq: None,
                },
            );
            let report = checked.report();
            let cards = report.cards.as_ref().expect("cards");
            assert!(!cards.stored, "{name}");
            assert_eq!(cards.stored_format, None, "{name}");
            assert_eq!(
                cards.added.iter().cloned().collect::<BTreeSet<_>>(),
                expected,
                "{name}: {cards:?}"
            );
            assert!(
                cards.changed.is_empty() && cards.removed.is_empty(),
                "{name}"
            );
        }
    }

    /// 版Bで、同じidの `cards`・`specific_effect_card_info` の項目、カードごとでない欄、弾の改名と削除が報告に出る（一覧のカードは変えない）。
    #[test]
    fn a_next_version_reports_every_compared_field() {
        let a = Fixture::build("fields-a", 3, 1, |raw| {
            raw.cards["card_set_names"]["99999"] = json!("消える弾");
        });
        let form = a.listed[0] + 2;
        let b = Fixture::build("fields-b", 3, 1, |raw| {
            // 同じidの `cards` の項目（トークンの関連）。
            raw.cards["cards"][TOKEN.to_string()] =
                json!({ "related_card_ids": [TOKEN, a.listed[2]], "specific_effect_card_ids": [] });
            // 同じidの `specific_effect_card_info` の項目（クレストのコスト）。
            raw.cards["specific_effect_card_info"][form.to_string()]["cost"] = json!(1);
            // カードごとでもセットでもない欄。
            raw.cards["tribe_names"] = json!({ "0": "-", "1": "新しいタイプ" });
            // 弾の改名（10000）と削除（99999）。
            raw.cards["card_set_names"] = json!({ "10000": "テスト改" });
        });
        let site = start_with_b(&a, &b);
        let out = scratch_out("fields-out");
        completed(&fetch_cards(&site, &out, |_| {}));

        site.switch(Side::B, None, None, None).expect("switch");
        let checked = check_only(
            &site,
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: None,
            },
        );
        let report = checked.report();
        let cards = report.cards.as_ref().expect("cards");
        assert_eq!(
            cards.changed,
            vec![
                site_cards::CardChange {
                    id: form.to_string(),
                    fields: vec!["specific_effect_card_info.cost".to_string()],
                },
                site_cards::CardChange {
                    id: TOKEN.to_string(),
                    fields: vec!["cards.related_card_ids".to_string()],
                },
            ]
        );
        assert_eq!(cards.other_changes, vec!["tribe_names"]);
        assert_eq!(
            cards.renamed_sets,
            vec![("10000".to_string(), "テスト改".to_string())]
        );
        assert_eq!(
            cards.removed_sets,
            vec![("99999".to_string(), "消える弾".to_string())]
        );
        assert!(cards.added_sets.is_empty());
        assert!(cards.added.is_empty() && cards.removed.is_empty());
        assert!(!report.is_unchanged(), "{report:?}");
    }

    /// 頼まなかった側（`cards: None` / `faq: None`）は問い合わせない。
    #[test]
    fn a_part_that_was_not_asked_for_is_not_requested() {
        let fixture = Fixture::new("optional-request", 3, 3);
        let site = start(&fixture);
        let out = scratch_out("optional-request-out");

        let checked = check_only(
            &site,
            &out,
            &UpdateRequest {
                cards: None,
                faq: Some(FaqRequest::default()),
            },
        );
        assert!(checked.report().cards.is_none());
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["cardList"], Value::Null, "{stats}");
        assert_eq!(stats["by_endpoint"]["card"], Value::Null, "{stats}");

        site.reset_stats();
        let checked = check_only(
            &site,
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: None,
            },
        );
        assert!(checked.report().faq.is_none());
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["faqPage"], Value::Null, "{stats}");
        assert_eq!(stats["by_endpoint"]["faqJs"], Value::Null, "{stats}");
    }

    /// 変わっていないサイトからの取り込みは、詳細・FAQの本文・画像を1件も取らず、何も書かない。
    #[test]
    fn an_update_with_no_change_fetches_no_details_entries_or_images() {
        let fixture = Fixture::new("same", LISTED, FAQ_ENTRIES);
        let site = start(&fixture);
        let out = scratch_out("same-out");
        completed(&update_with(&site, &out, &everything()));
        let before = snapshot(&out);

        site.reset_stats();
        let checked = check_only(&site, &out, &everything());
        let report = checked.report();
        assert!(report.is_unchanged(), "{report:?}");
        assert_eq!(report.requests().total(), 0, "{report:?}");
        let outcome = checked
            .apply(&mut connect(&site), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        let cards = outcome.cards.as_ref().expect("cards");
        assert!(outcome.ok(), "{outcome:?}");
        assert!(!cards.written);
        assert!(cards.fetched_details.is_empty());
        assert!(!outcome.faq.as_ref().expect("faq").written);
        let terms = outcome.terms.expect("terms");
        assert_eq!(terms.keywords, TermsFile::Unchanged);
        assert_eq!(terms.glossary, TermsFile::Unchanged);
        assert_eq!(snapshot(&out), before, "something was written");

        // 確かめと取り込みの要求は6件：キーワード1・用語集1・一覧1ページ・FAQのページ1・JSのチャンク1・FAQの項目の一覧1ページ。
        let stats = site.stats();
        assert_eq!(stats["total"], 6, "{stats}");
        for (endpoint, count) in [
            ("keywords", 1),
            ("glossary", 1),
            ("cardList", 1),
            ("faqPage", 1),
            ("faqJs", 1),
            ("faq", 1),
        ] {
            assert_eq!(stats["by_endpoint"][endpoint], count, "{endpoint}: {stats}");
        }
        for endpoint in ["card", "image"] {
            assert_eq!(
                stats["by_endpoint"][endpoint],
                Value::Null,
                "{endpoint}: {stats}"
            );
        }
        assert!(
            logged_queries(&stats, "faq")
                .iter()
                .all(|query| query.contains("fields=id,updatedAt")),
            "{stats}"
        );
    }

    /// 版Aから版Bへの取り込みは、版Bを空のデータディレクトリへ全部取ったものと値で同じ。
    /// 詳細は変わった・増えたカードと、それを含む詳細（関連として指すカードの詳細はトークンを含む）だけを取る。
    /// トークンの文面の変化も見落とさない。
    #[test]
    fn an_update_to_the_next_version_matches_a_whole_fetch_of_it() {
        let a = Fixture::new("next-a", LISTED, FAQ_ENTRIES);
        let b = Fixture::build("next-b", LISTED, FAQ_ENTRIES, next_raw);
        let site = start_with_b(&a, &b);
        let updated = scratch_out("next-updated");
        completed(&update_with(&site, &updated, &everything()));

        site.switch(Side::B, None, None, None).expect("switch");
        site.reset_stats();
        let checked = check_only(&site, &updated, &everything());
        let report = checked.report();
        let cards = report.cards.as_ref().expect("cards");
        let ids = |list: &[u64]| list.iter().map(u64::to_string).collect::<Vec<_>>();
        assert_eq!(cards.added, ids(&NEW_SET));
        assert_eq!(
            cards.changed,
            vec![
                site_cards::CardChange {
                    id: CHANGED_CARD.to_string(),
                    fields: vec![
                        "card_details.common.cost".to_string(),
                        "card_details.common.skill_text".to_string(),
                    ],
                },
                site_cards::CardChange {
                    id: TOKEN.to_string(),
                    fields: vec!["card_details.common.skill_text".to_string()],
                },
            ]
        );
        assert!(cards.removed.is_empty());
        assert_eq!(
            cards.added_sets,
            vec![("10010".to_string(), "新しい弾".to_string())]
        );
        assert!(cards.removed_sets.is_empty() && cards.renamed_sets.is_empty());
        assert_eq!(cards.other_changes, vec!["count", "sort_card_id_list"]);
        assert_eq!(report.keywords, Some(TermsChange::Unchanged));
        assert_eq!(report.glossary, Some(TermsChange::Changed));
        let faq = report.faq.as_ref().expect("faq");
        assert_eq!(faq.added, vec!["faqnew0", "faqnew1"]);
        assert_eq!(faq.changed, vec!["faq3"]);
        assert_eq!(faq.removed, vec!["faq7"]);
        assert!(!faq.order_changed);
        assert!(!report.is_unchanged());
        // 詳細は増えた3枚・変わった1枚・トークンと、トークンを含む一覧の3枚目の詳細。画像は増えた3枚。
        let mut details = ids(&NEW_SET);
        details.extend([
            a.listed[2].to_string(),
            CHANGED_CARD.to_string(),
            TOKEN.to_string(),
        ]);
        details.sort();
        let requests = report.requests();
        assert_eq!(
            (
                requests.list_recheck,
                requests.details,
                requests.faq_bodies,
                requests.images
            ),
            (1, details.len(), 1, NEW_SET.len()),
            "{report:?}"
        );

        let outcome = checked
            .apply(&mut connect(&site), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        assert!(outcome.ok(), "{outcome:?}");
        let mut fetched = outcome
            .cards
            .as_ref()
            .expect("cards")
            .fetched_details
            .clone();
        fetched.sort();
        assert_eq!(fetched, details);
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["card"], details.len(), "{stats}");
        assert_eq!(stats["by_endpoint"]["image"], NEW_SET.len(), "{stats}");
        let bodies: Vec<String> = logged_queries(&stats, "faq")
            .into_iter()
            .filter(|query| query.contains("ids="))
            .collect();
        assert_eq!(bodies, vec!["ids=faqnew0,faqnew1,faq3&limit=3"], "{stats}");
        let token = &read_json(&updated.join("cards.json"))["card_details"][TOKEN.to_string()];
        assert_eq!(token["common"]["skill_text"], "見本の能力2");

        // 版Bを空のデータディレクトリへ全部取ったものと比べる。
        let whole = scratch_out("next-whole");
        completed(&update_with(&site, &whole, &everything()));
        for file in ["cards.json", "keywords.json", "glossary.json", "faq.json"] {
            assert_eq!(
                without_time(&updated.join(file)),
                without_time(&whole.join(file)),
                "{file}"
            );
        }
        assert_eq!(
            file_names(&updated.join("details")),
            file_names(&whole.join("details"))
        );
        for name in file_names(&whole.join("details")) {
            assert_eq!(
                read_json(&updated.join("details").join(&name)),
                read_json(&whole.join("details").join(&name)),
                "{name}"
            );
        }
        assert_eq!(
            file_names(&updated.join("images")),
            file_names(&whole.join("images"))
        );
        // 置き換えた前の版は history/ に残る。
        for kind in ["cards", "glossary", "faq"] {
            assert_eq!(history_files(&updated, kind), 1, "{kind}");
        }
        assert_eq!(history_files(&updated, "keywords"), 0);
    }
}

mod list_pages {
    use super::*;

    /// ページをまたいで同じキーの項目が同じ値なら通す（本物のサイトは関連トークンを複数のページに同じ値で出す）。
    #[test]
    fn the_same_dict_entry_on_two_pages_is_accepted_once() {
        let ids: Vec<u64> = (0..31).map(|index| 10_000 + index * 10).collect();
        let token = 900_000u64;
        let form = 202u64;
        let mut token_detail = card_detail(token, "見本のトークン", false);
        token_detail["common"]["is_token"] = json!(true);
        let token_info = json!({ "related_card_ids": [token], "specific_effect_card_ids": [] });
        let form_info = json!({ "specific_effect_type": 1, "cost": 0 });
        let page = |ids: &[u64]| {
            let mut details: Map<String, Value> = ids
                .iter()
                .map(|id| (id.to_string(), card_detail(*id, "見本", true)))
                .collect();
            details.insert(token.to_string(), token_detail.clone());
            json!({
                "data_headers": { "result_code": 1 },
                "data": {
                    "count": 31,
                    "card_details": details,
                    "sort_card_id_list": ids,
                    "cards": { token.to_string(): token_info.clone(), form.to_string(): form_info.clone() },
                    "specific_effect_card_info": { form.to_string(): form_info.clone() },
                    "skill_replace_text_names": {},
                    "card_set_names": { "10000": "テスト" },
                    "tribe_names": { "8": "土の印" },
                    "skill_names": { "41": "奥義", "42": "解放奥義" },
                },
            })
            .to_string()
        };
        let url = paged_site(vec![page(&ids[..30]), page(&ids[30..])]);
        let out = scratch_out("page-same-entry-out");
        let checked = update::check(
            &mut connect_to(&url),
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: None,
            },
            &mut |_| {},
        )
        .unwrap_or_else(|err| panic!("the same entry on two pages was refused: {err}"));
        let outcome = checked
            .apply(&mut connect_to(&url), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        assert!(outcome.cards.as_ref().expect("cards").written);

        let written = read_json(&out.join("cards.json"));
        assert!(
            written["card_details"].get(token.to_string()).is_some(),
            "the token detail is missing: {written}"
        );
        assert_eq!(
            written["card_details"].as_object().map(Map::len),
            Some(32),
            "the token detail is not there once"
        );
        assert_eq!(
            written["cards"][token.to_string()]["related_card_ids"],
            json!([token])
        );
        assert_eq!(
            written["specific_effect_card_info"][form.to_string()]["cost"],
            json!(0)
        );
    }

    /// 知らない object の欄は、ページをまたいでキーごとに合わせる。
    #[test]
    fn an_unknown_object_field_is_merged_across_pages() {
        let a = Fixture::build("unknown-merge-a", 35, 1, |raw| {
            raw.cards["new_site_field"] = json!({ "version": 1 });
        });
        let b = Fixture::build("unknown-merge-b", 35, 1, |raw| {
            raw.cards["new_site_field"] = json!({ "version": 1, "note": "page 2" });
        });
        let site = start_with_b(&a, &b);
        let out = scratch_out("unknown-merge-out");
        let request = UpdateRequest {
            cards: Some(CardsRequest::default()),
            faq: None,
        };
        let mut conn = connect(&site);
        site.switch(Side::B, Some(2), Some("/web/CardList/cardList"), None)
            .expect("switch armed");
        let checked = update::check(&mut conn, &out, &request, &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        // 取り込みの前の1ページ目の問い直しは、確かめたときと同じ版（A）で通す。
        site.switch(Side::A, None, None, None).expect("switch back");
        let outcome = checked
            .apply(&mut conn, &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        assert!(outcome.cards.expect("the cards were applied").ok());
        assert_eq!(
            read_json(&out.join("cards.json"))["new_site_field"],
            json!({ "version": 1, "note": "page 2" })
        );
    }

    /// `cards` の項目は、そのカードが並ぶページの完全な項目になる（並ぶページが前でも後でも同じ）。
    #[test]
    fn a_cards_entry_is_complete_whichever_page_lists_the_card() {
        const T: u64 = 900_000;
        let ids: Vec<u64> = (0..30).map(|index| 10_000 + index * 10).collect();
        let full = json!({ "related_card_ids": [ids[0], ids[1]], "specific_effect_card_ids": [] });
        let partial = json!({ "related_card_ids": [ids[0]], "specific_effect_card_ids": [] });
        let page = |sort: Vec<u64>, token: Value| {
            let details: Map<String, Value> = sort
                .iter()
                .map(|id| (id.to_string(), card_detail(*id, "見本", true)))
                .collect();
            json!({
                "data_headers": { "result_code": 1 },
                "data": {
                    "count": 31,
                    "card_details": details,
                    "sort_card_id_list": sort,
                    "cards": { T.to_string(): token },
                    "specific_effect_card_info": {},
                    "skill_replace_text_names": {},
                    "card_set_names": { "10000": "テスト" },
                    "tribe_names": { "8": "土の印" },
                    "skill_names": { "41": "奥義", "42": "解放奥義" },
                },
            })
            .to_string()
        };
        // (並ぶページが前, そのページ, もう1ページ)
        let listing_first = {
            let mut first = vec![T];
            first.extend(&ids[..29]);
            vec![
                page(first, full.clone()),
                page(vec![ids[29]], partial.clone()),
            ]
        };
        let listing_later = vec![
            page(ids[..30].to_vec(), partial.clone()),
            page(vec![T], full.clone()),
        ];
        for (name, pages) in [("first", listing_first), ("later", listing_later)] {
            let url = paged_site(pages);
            let out = scratch_out(&format!("cards-complete-{name}"));
            let checked = update::check(
                &mut connect_to(&url),
                &out,
                &UpdateRequest {
                    cards: Some(CardsRequest::default()),
                    faq: None,
                },
                &mut |_| {},
            )
            .unwrap_or_else(|err| panic!("{name}: {err}"));
            checked
                .apply(&mut connect_to(&url), &mut |_| {})
                .unwrap_or_else(|err| panic!("{name}: {err}"));
            assert_eq!(
                read_json(&out.join("cards.json"))["cards"][T.to_string()],
                full,
                "{name}: the partial entry won"
            );
        }
    }

    /// 一覧のページが公式の形でなければ、形の誤りとして書かない。
    #[test]
    fn a_page_that_does_not_match_the_site_shape_is_not_written() {
        let listed = json!([10_021_110]);
        let other = 10_021_120u64;
        let page = |details: Value, cards: Value| {
            json!({
                "data_headers": { "result_code": 1 },
                "data": {
                    "count": 1,
                    "card_details": details,
                    "sort_card_id_list": listed,
                    "cards": cards,
                    "specific_effect_card_info": {},
                    "skill_replace_text_names": {},
                    "card_set_names": { "10000": "テスト" },
                    "tribe_names": { "8": "土の印" },
                    "skill_names": { "41": "奥義", "42": "解放奥義" },
                },
            })
        };
        let mut missing_cards = page(
            json!({ "10000": card_detail(10_000, "見本", true) }),
            json!({}),
        );
        missing_cards["data"]
            .as_object_mut()
            .expect("data")
            .remove("cards");
        for (name, page, said) in [
            ("no-cards", missing_cards, "cards is missing"),
            (
                "no-card-details",
                page(json!([]), json!({})),
                "card_details has the wrong type (list, expected dict)",
            ),
            (
                "missing-card-entry",
                page(
                    json!({ other.to_string(): card_detail(other, "別のカード", true) }),
                    json!({}),
                ),
                "has no entry for it",
            ),
        ] {
            let url = canned_site(vec![
                ("/web/System/", vec!["{}".to_string()]),
                ("/web/CardList/cardList", vec![page.to_string()]),
            ]);
            let out = scratch_out(name);
            let result = update::check(
                &mut connect_to(&url),
                &out,
                &UpdateRequest {
                    cards: Some(CardsRequest::default()),
                    faq: None,
                },
                &mut |_| {},
            )
            .map(|checked| checked.report());
            let Err(SiteError::Shape(why)) = result else {
                panic!("{name}: a page that does not match the shape was accepted: {result:?}");
            };
            assert!(why.contains(said), "{name}: {why}");
            assert!(!out.join("cards.json").exists(), "{name}");
        }
    }

    /// 一覧の枚数が count と合わない（0枚を含む）ときは、形の誤りとして書かない。
    #[test]
    fn a_card_list_with_an_impossible_count_is_not_written() {
        for (name, page, said) in [
            ("empty", list_page(0, &[]), "the list count is 0"),
            (
                "size",
                list_page(2, &[10_000]),
                "the list size does not match",
            ),
        ] {
            let url = canned_site(vec![
                ("/web/System/", vec!["{}".to_string()]),
                ("/web/CardList/cardList", vec![page]),
            ]);
            let out = scratch_out(name);
            let result = update::check(
                &mut connect_to(&url),
                &out,
                &UpdateRequest {
                    cards: Some(CardsRequest::default()),
                    faq: None,
                },
                &mut |_| {},
            )
            .map(|checked| checked.report());
            let Err(SiteError::Shape(why)) = result else {
                panic!("{name}: a list with an impossible count was accepted: {result:?}");
            };
            assert!(why.contains(said), "{name}: {why}");
            assert!(!out.join("cards.json").exists(), "{name}");
        }
    }

    /// ページをまたいで同じキーの値が違えば、版の変化として書かない。値の同じ重複は正常。
    #[test]
    fn a_page_that_disagrees_with_an_earlier_page_stops_before_writing() {
        let ids: Vec<u64> = (0..31).map(|index| 10_000 + index * 10).collect();
        let details_page = |ids: &[u64], token_text: &str| {
            let mut details: Map<String, Value> = ids
                .iter()
                .map(|id| (id.to_string(), card_detail(*id, "見本", true)))
                .collect();
            let mut token = card_detail(TOKEN, "見本のトークン", false);
            token["common"]["is_token"] = json!(true);
            token["common"]["skill_text"] = json!(token_text);
            details.insert(TOKEN.to_string(), token);
            json!({
                "data_headers": { "result_code": 1 },
                "data": {
                    "count": 31,
                    "card_details": details,
                    "sort_card_id_list": ids,
                    "cards": {},
                    "specific_effect_card_info": {},
                    "skill_replace_text_names": {},
                    "card_set_names": { "10000": "テスト" },
                    "tribe_names": { "8": "土の印" },
                    "skill_names": { "41": "奥義", "42": "解放奥義" },
                },
            })
            .to_string()
        };
        let url = canned_site(vec![
            ("/web/System/", vec!["{}".to_string()]),
            (
                "/web/CardList/cardList",
                vec![
                    details_page(&ids[..30], "見本の能力1"),
                    details_page(&ids[30..], "見本の能力2"),
                ],
            ),
        ]);
        let out = scratch_out("page-details-differ-out");
        let result = update::check(
            &mut connect_to(&url),
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: None,
            },
            &mut |_| {},
        )
        .map(|checked| checked.report());
        let Err(SiteError::VersionChanged(why)) = result else {
            panic!("a card that differs between pages was accepted: {result:?}");
        };
        assert!(why.contains(&TOKEN.to_string()), "{why}");
        assert!(!out.join("cards.json").exists());

        let dict_page = |ids: &[u64], field: &str, value: Value| {
            let details: Map<String, Value> = ids
                .iter()
                .map(|id| (id.to_string(), card_detail(*id, "見本", true)))
                .collect();
            let mut data = json!({
                "count": 31,
                "card_details": details,
                "sort_card_id_list": ids,
                "cards": {},
                "specific_effect_card_info": {},
                "skill_replace_text_names": {},
                "card_set_names": { "10000": "テスト" },
                "tribe_names": { "8": "土の印" },
                "skill_names": { "41": "奥義", "42": "解放奥義" },
            });
            data[field] = value;
            json!({ "data_headers": { "result_code": 1 }, "data": data }).to_string()
        };
        for (field, first, second) in [
            (
                "cards",
                json!({ "1": { "related_card_ids": [1], "specific_effect_card_ids": [] } }),
                json!({ "1": { "related_card_ids": [1, 2], "specific_effect_card_ids": [] } }),
            ),
            (
                "specific_effect_card_info",
                json!({ "1": { "specific_effect_type": 1, "cost": 0 } }),
                json!({ "1": { "specific_effect_type": 1, "cost": 1 } }),
            ),
        ] {
            let url = canned_site(vec![
                ("/web/System/", vec!["{}".to_string()]),
                (
                    "/web/CardList/cardList",
                    vec![
                        dict_page(&ids[..30], field, first),
                        dict_page(&ids[30..], field, second),
                    ],
                ),
            ]);
            let out = scratch_out(&format!("page-dict-{field}"));
            let result = update::check(
                &mut connect_to(&url),
                &out,
                &UpdateRequest {
                    cards: Some(CardsRequest::default()),
                    faq: None,
                },
                &mut |_| {},
            )
            .map(|checked| checked.report());
            let Err(SiteError::VersionChanged(why)) = result else {
                panic!("a different {field} entry between pages was accepted: {result:?}");
            };
            assert!(why.contains(field), "{why}");
            assert!(!out.join("cards.json").exists());
        }
    }

    /// `cards` の一部が、カードが並ぶページの完全な項目に含まれなければ、版の変化として書かない。
    /// 並ぶページが前でも後でも同じ。
    #[test]
    fn a_partial_cards_entry_that_is_not_part_of_the_complete_one_stops() {
        const T: u64 = 900_000;
        let ids: Vec<u64> = (0..30).map(|index| 10_000 + index * 10).collect();
        let full = json!({ "related_card_ids": [ids[0]], "specific_effect_card_ids": [] });
        let more = json!({ "related_card_ids": [ids[0], ids[1]], "specific_effect_card_ids": [] });
        let page = |sort: Vec<u64>, token: Value| {
            let details: Map<String, Value> = sort
                .iter()
                .map(|id| (id.to_string(), card_detail(*id, "見本", true)))
                .collect();
            json!({
                "data_headers": { "result_code": 1 },
                "data": {
                    "count": 31,
                    "card_details": details,
                    "sort_card_id_list": sort,
                    "cards": { T.to_string(): token },
                    "specific_effect_card_info": {},
                    "skill_replace_text_names": {},
                    "card_set_names": { "10000": "テスト" },
                    "tribe_names": { "8": "土の印" },
                    "skill_names": { "41": "奥義", "42": "解放奥義" },
                },
            })
            .to_string()
        };
        let mut listed_first = vec![T];
        listed_first.extend(&ids[..29]);
        for (name, pages, said) in [
            (
                "listed-first",
                vec![
                    page(listed_first, full.clone()),
                    page(vec![ids[29]], more.clone()),
                ],
                "page 2",
            ),
            (
                "listed-later",
                vec![
                    page(ids[..30].to_vec(), more.clone()),
                    page(vec![T], full.clone()),
                ],
                "page 1",
            ),
        ] {
            let url = paged_site(pages);
            let out = scratch_out(&format!("cards-not-part-{name}"));
            let result = update::check(
                &mut connect_to(&url),
                &out,
                &UpdateRequest {
                    cards: Some(CardsRequest::default()),
                    faq: None,
                },
                &mut |_| {},
            )
            .map(|checked| checked.report());
            let Err(SiteError::VersionChanged(why)) = result else {
                panic!("{name}: a partial cards entry was accepted: {result:?}");
            };
            assert!(why.contains(&T.to_string()), "{name}: {why}");
            assert!(why.contains(said), "{name}: {why}");
            assert!(!out.join("cards.json").exists(), "{name}");
        }
    }

    /// 知らないトップレベルの欄も `cards.json` にそのまま残し、取得のログに1回出し、次の版との差に出す。
    #[test]
    fn an_unknown_top_level_field_is_kept_reported_and_compared() {
        let a = Fixture::build("unknown-field-a", 3, 1, |raw| {
            raw.cards["new_site_field"] = json!({ "version": 1, "note": "sample" });
        });
        let b = Fixture::build("unknown-field-b", 3, 1, |raw| {
            raw.cards["new_site_field"] = json!({ "version": 2 });
        });
        let site = start_with_b(&a, &b);
        let out = scratch_out("unknown-field-out");
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(outcome.ok(), "{outcome:?}\n{}", run.text);

        let written = read_json(&out.join("cards.json"));
        assert_eq!(
            written["new_site_field"],
            json!({ "version": 1, "note": "sample" })
        );
        assert!(
            written.get("stats_list").is_none(),
            "a page-only field was stored: {written}"
        );
        assert!(
            written.get("result_error_code").is_none(),
            "a page-only field was stored: {written}"
        );
        let warnings: Vec<&str> = run
            .text
            .lines()
            .filter(|line| line.starts_with("[WARN]") && line.contains("new_site_field"))
            .collect();
        assert_eq!(warnings.len(), 1, "{}", run.text);

        site.switch(Side::B, None, None, None).expect("switch");
        let checked = check_only(
            &site,
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: None,
            },
        );
        let report = checked.report();
        let cards = report.cards.as_ref().expect("the cards were checked");
        assert_eq!(cards.other_changes, vec!["new_site_field"]);
        assert!(cards.list_changed());
    }

    /// 知らない欄の値がページで違えば、版の変化として書かない。
    /// object はキーごとに比べ、object でない欄は前のページにあって後のページに無い・後のページで初めて出る場合も止める。
    #[test]
    fn an_unknown_field_that_differs_between_pages_stops_the_fetch() {
        for (case, first, second) in [
            ("scalar", Some(json!(1)), Some(json!(2))),
            (
                "object",
                Some(json!({ "version": 1 })),
                Some(json!({ "version": 2 })),
            ),
            ("missing", Some(json!(1)), None),
            ("late", None, Some(json!(1))),
        ] {
            let a = Fixture::build(&format!("unknown-pages-a-{case}"), 35, 1, |raw| {
                if let Some(value) = &first {
                    raw.cards["new_site_field"] = value.clone();
                }
            });
            let b = Fixture::build(&format!("unknown-pages-b-{case}"), 35, 1, |raw| {
                if let Some(value) = &second {
                    raw.cards["new_site_field"] = value.clone();
                }
            });
            let site = start_with_b(&a, &b);
            let out = scratch_out(&format!("unknown-pages-out-{case}"));
            site.switch(Side::B, Some(2), Some("/web/CardList/cardList"), None)
                .expect("switch armed");
            let result = update::check(
                &mut connect(&site),
                &out,
                &UpdateRequest {
                    cards: Some(CardsRequest::default()),
                    faq: None,
                },
                &mut |_| {},
            )
            .map(|_| ());
            let Err(SiteError::VersionChanged(why)) = result else {
                panic!(
                    "{case}: an unknown field that differs between pages was accepted: {result:?}"
                );
            };
            assert!(why.contains("new_site_field"), "{case}: {why}");
            assert!(why.contains("page 2"), "{case}: {why}");
            assert!(
                !out.join("cards.json").exists(),
                "{case}: a mixed list was written"
            );
        }
    }

    /// 一覧を読んでいる間にサイトの版が変われば、混ざった一覧を書かない。
    /// 新しいセットが来る場合と、合計も辞書も同じまま並びがずれて同じカードが2ページに出る場合。
    #[test]
    fn a_list_that_changes_during_the_fetch_stops_before_writing() {
        for case in ["new-set", "shifted"] {
            let a = Fixture::new(&format!("switch-{case}-a"), TWO_PAGES, FAQ_ENTRIES);
            let b = next_version(&format!("switch-{case}-b"), TWO_PAGES, |cards| match case {
                "new-set" => {
                    let mut listed: Vec<Value> = cards["sort_card_id_list"]
                        .as_array()
                        .cloned()
                        .expect("list");
                    for index in 0..30u64 {
                        let id = 40_000_000 + index * 10;
                        cards["card_details"][id.to_string()] =
                            card_detail(id, &format!("次の版のカード{index}"), false);
                        listed.push(json!(id));
                    }
                    cards["count"] = json!(listed.len());
                    cards["sort_card_id_list"] = json!(listed);
                    cards["card_set_names"]["10010"] = json!("新しい弾");
                }
                _ => {
                    // 先頭に1枚足して最後の1枚を落とす。2ページ目は1ページ目の最後のカードから始まる。
                    let mut listed: Vec<Value> = cards["sort_card_id_list"]
                        .as_array()
                        .cloned()
                        .expect("list");
                    let last = listed.pop().expect("a card");
                    cards["card_details"]
                        .as_object_mut()
                        .expect("details")
                        .remove(&last.to_string());
                    let id = 30_000_000u64;
                    cards["card_details"][id.to_string()] = card_detail(id, "次の版の先頭", false);
                    listed.insert(0, json!(id));
                    cards["sort_card_id_list"] = json!(listed);
                }
            });
            let site = start_with_b(&a, &b);
            let out = scratch_out(&format!("switch-{case}-out"));
            site.switch(Side::B, Some(2), Some("/web/CardList/cardList"), None)
                .expect("switch armed");
            let run = fetch_cards(&site, &out, |_| {});
            let why = stopped(&run, is_version_changed);
            let said: &[&str] = match case {
                "new-set" => &[
                    "the site version may have changed",
                    "page 2",
                    "count: 36 -> 66",
                    "card_set_names: 1 items -> 2 items",
                ],
                _ => &["the same card appeared twice", "page 2"],
            };
            for text in said {
                assert!(why.contains(text), "{case}: {why}");
            }
            assert!(
                !out.join("cards.json").exists(),
                "{case}: a mixed list was written"
            );
            assert_eq!(history_files(&out, "cards"), 0, "{case}");
            let stats = site.stats();
            assert_eq!(stats["by_endpoint"]["cardList"], 2, "{case}: {stats}");
        }
    }
}

mod list_failures {
    use super::*;

    /// `format` の無い・知らない `cards.json` は、取得の道具が書かない形。
    /// 黙って「全部が新しい」とも「形式が違う」とも言わず、確かめの段階で止める。
    #[test]
    fn a_stored_list_without_a_known_format_is_refused() {
        let fixture = Fixture::new("no-format", 3, 1);
        let site = start(&fixture);
        let out = scratch_out("no-format-out");
        let path = out.join("cards.json");
        let stored = read_json(&fixture.dir.join("fetched/cards.json"));
        for format in [None, Some(json!("unknown"))] {
            let mut cards = stored.clone();
            match format {
                None => {
                    cards.as_object_mut().expect("cards").remove("format");
                }
                Some(format) => cards["format"] = format,
            }
            write_json(&path, &cards);
            let before = fs::read(&path).expect("cards.json");
            let result = update::check(
                &mut connect(&site),
                &out,
                &UpdateRequest {
                    cards: Some(CardsRequest::default()),
                    faq: None,
                },
                &mut |_| {},
            )
            .map(|checked| checked.report());
            let Err(SiteError::Stored(why)) = result else {
                panic!("a stored list without a known format was accepted: {result:?}");
            };
            assert!(why.contains("has no format or an unknown format"), "{why}");
            assert_eq!(fs::read(&path).expect("cards.json"), before);
            // 一覧を取る前に止まる。
            assert_eq!(
                site.stats()["by_endpoint"]["cardList"],
                Value::Null,
                "{}",
                site.stats()
            );
        }
    }

    /// 手元の形式が要求と違うときは、カードも弾も比べない（利用者が形式を切り替えただけ）。
    /// 詳細は今の「手元の詳細が古いか」の判定に任せ、変わっていないカードの詳細は取らない。
    #[test]
    fn a_stored_list_in_another_format_is_not_compared() {
        let fixture = Fixture::new("format-other", LISTED, 1);
        let site = start(&fixture);
        let out = scratch_out("format-other-out");
        completed(&fetch_cards(&site, &out, |_| {}));

        let checked = check_only(
            &site,
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest {
                    format: Format::Rotation,
                    ..CardsRequest::default()
                }),
                faq: None,
            },
        );
        let report = checked.report();
        let cards = report.cards.as_ref().expect("cards");
        assert_eq!(cards.stored_format, Some(Format::All));
        assert!(!cards.stored);
        assert!(
            cards.added.is_empty() && cards.changed.is_empty() && cards.removed.is_empty(),
            "{cards:?}"
        );
        assert!(
            cards.added_sets.is_empty()
                && cards.removed_sets.is_empty()
                && cards.renamed_sets.is_empty(),
            "{cards:?}"
        );
        assert!(cards.other_changes.is_empty(), "{:?}", cards.other_changes);
        assert_eq!(cards.shrink, None);
        assert_eq!(cards.details, 0, "unchanged details were fetched again");
        assert!(cards.list_changed());
        assert!(!report.is_unchanged());

        // 取り込むと、手元の一覧はローテーションの形で置き換わる。
        let outcome = checked
            .apply(&mut connect(&site), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        assert!(outcome.cards.as_ref().expect("cards").written);
        let written = read_json(&out.join("cards.json"));
        assert_eq!(written["format"], "rotation");
        assert_eq!(listed_ids(&written), LISTED.div_ceil(2) + 1);
    }

    #[test]
    fn a_cut_off_answer_is_retried_and_a_hopeless_one_stops() {
        let fixture = Fixture::new("truncate", LISTED, FAQ_ENTRIES);
        let site = start(&fixture);
        let out = scratch_out("truncate-out");

        // 1度切れた返事の後、再試行は成功する。普通の取得になる。
        site.set_rule(only(
            Fault::Truncate { bytes: 10 },
            Some("/web/CardList/cardList"),
            None,
            Some(1),
        ));
        let run = fetch_cards(&site, &out, |_| {});
        completed(&run);
        assert!(
            run.text.contains("retrying (1/2)"),
            "did not retry: {}",
            run.text
        );
        assert_eq!(listed_ids(&read_json(&out.join("cards.json"))), LISTED + 1);
        let before = fs::read(out.join("cards.json")).expect("cards.json");
        assert_eq!(
            history_files(&out, "cards"),
            0,
            "history on the first fetch"
        );

        // すべての返事が切れる。3回試してから何も書かない。
        site.set_rule(everywhere(Fault::Truncate { bytes: 10 }));
        site.reset_stats();
        let run = fetch_cards(&site, &out, |_| {});
        stopped(&run, is_request);
        assert!(
            run.text.contains("request failed after 3 tries"),
            "{}",
            run.text
        );
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["cardList"], 3, "{stats}");
        assert_eq!(
            fs::read(out.join("cards.json")).expect("cards.json"),
            before,
            "rewrote cards.json after stopping"
        );
        assert_eq!(
            history_files(&out, "cards"),
            0,
            "copied to history after stopping"
        );

        // FAQも切れた本文を再試行する。1度だけなら取れ、毎回なら諦める。
        site.set_rule(only(
            Fault::Truncate { bytes: 10 },
            Some("/api/v1/faq_"),
            None,
            Some(1),
        ));
        let faq = fetch_faq(&site, &out.join("faq.json"), false);
        assert_eq!(faq.result, Ok(fixture.faq_entries), "{}", faq.text);
        assert!(faq.text.contains("retrying"), "{}", faq.text);
        let before = fs::read(out.join("faq.json")).expect("faq.json");

        site.set_rule(everywhere(Fault::Truncate { bytes: 10 }));
        let faq = fetch_faq(&site, &out.join("faq.json"), false);
        stopped(&faq, is_request);
        assert_eq!(
            fs::read(out.join("faq.json")).expect("faq.json"),
            before,
            "rewrote faq.json after stopping"
        );
        assert_eq!(history_files(&out, "faq"), 0);

        // FAQの本文（`ids=` の要求）が切れたときも再試行し、尽きたら手元の faq.json を残す。
        let a = Fixture::new("truncate-bodies-a", 3, FAQ_ENTRIES);
        let b = Fixture::build("truncate-bodies-b", 3, FAQ_ENTRIES, |raw| {
            next_faq(&mut raw.faq);
        });
        let bodies = start_with_b(&a, &b);

        // 1度だけ切れる。再試行して取り込む。
        let one = scratch_out("truncate-bodies-one");
        assert_eq!(
            fetch_faq(&bodies, &one.join("faq.json"), false).result,
            Ok(FAQ_ENTRIES)
        );
        bodies.switch(Side::B, None, None, None).expect("switch");
        bodies.set_rule(only(
            Fault::Truncate { bytes: 10 },
            Some("/api/v1/faq_"),
            Some("ids="),
            Some(1),
        ));
        let faq = fetch_faq(&bodies, &one.join("faq.json"), false);
        assert_eq!(
            faq.result,
            Ok(read_json(&b.dir.join("fetched/faq.json"))["contents"]
                .as_array()
                .map(Vec::len)
                .expect("contents")),
            "{}",
            faq.text
        );
        assert!(faq.text.contains("retrying"), "{}", faq.text);

        // 毎回切れる。3回試して諦め、手元の faq.json を残す。
        let two = scratch_out("truncate-bodies-two");
        bodies.set_rule(None);
        bodies.switch(Side::A, None, None, None).expect("switch");
        assert_eq!(
            fetch_faq(&bodies, &two.join("faq.json"), false).result,
            Ok(FAQ_ENTRIES)
        );
        let before = fs::read(two.join("faq.json")).expect("faq.json");
        bodies.switch(Side::B, None, None, None).expect("switch");
        bodies.set_rule(only(
            Fault::Truncate { bytes: 10 },
            Some("/api/v1/faq_"),
            Some("ids="),
            None,
        ));
        let faq = fetch_faq(&bodies, &two.join("faq.json"), false);
        stopped(&faq, is_request);
        assert!(
            faq.text.contains("request failed after 3 tries"),
            "{}",
            faq.text
        );
        assert_eq!(
            fs::read(two.join("faq.json")).expect("faq.json"),
            before,
            "rewrote faq.json after stopping"
        );
        assert_eq!(history_files(&two, "faq"), 0);
    }

    #[test]
    fn a_cut_off_image_is_not_saved() {
        let fixture = Fixture::new("truncate-image", 3, 1);
        let site = start(&fixture);
        let out = scratch_out("truncate-image-out");

        site.set_rule(only(
            Fault::Truncate { bytes: 5 },
            Some("/uploads/card_image/"),
            None,
            None,
        ));
        let run = fetch_cards(&site, &out, |request| request.images = true);
        completed(&run);
        for id in fixture.listed.iter().chain([&TOKEN]) {
            assert!(
                !out.join("images").join(format!("hash{id}.png")).exists(),
                "saved a cut-off image of {id}"
            );
        }
        site.set_rule(None);
        let run = fetch_images(&site, &out);
        assert!(run.result.is_ok(), "{:?}\n{}", run.result, run.text);
        for id in fixture.listed.iter().chain([&TOKEN]) {
            let hash = format!("hash{id}");
            assert_eq!(
                fs::read(out.join("images").join(format!("{hash}.png"))).expect("image"),
                image_bytes(&hash)
            );
        }
    }

    #[test]
    fn a_renamed_field_stops_instead_of_writing_an_empty_answer() {
        let fixture = Fixture::new("rename", LISTED, FAQ_ENTRIES);
        let site = start(&fixture);
        let out = scratch_out("rename-out");

        site.set_rule(everywhere(Fault::Rename {
            from: "card_details".to_string(),
            to: "cardDetails".to_string(),
        }));
        let run = fetch_cards(&site, &out, |_| {});
        let why = stopped(&run, is_shape);
        assert!(why.contains("the site shape may have changed"), "{why}");
        assert!(
            why.contains("card_details is missing"),
            "did not name the field: {why}"
        );
        assert!(why.contains("page 1"), "{why}");
        assert!(!out.join("cards.json").exists());
        assert_eq!(history_files(&out, "cards"), 0);

        site.set_rule(everywhere(Fault::Rename {
            from: "contents".to_string(),
            to: "contents_renamed".to_string(),
        }));
        let faq = fetch_faq(&site, &out.join("faq.json"), false);
        let why = stopped(&faq, is_shape);
        assert!(why.contains("the site shape may have changed"), "{why}");
        assert!(
            why.contains("contents is missing"),
            "did not name the field: {why}"
        );
        assert!(!out.join("faq.json").exists());
    }

    #[test]
    fn a_shorter_fetch_is_refused_unless_allowed() {
        let full = Fixture::new("shrink-full", LONG_LIST, LONG_FAQ);
        let small = Fixture::new("shrink-small", LISTED, 101);
        let out = scratch_out("shrink-out");

        let site = start(&full);
        completed(&fetch_cards(&site, &out, |_| {}));
        let before = fs::read(out.join("cards.json")).expect("cards.json");
        assert_eq!(
            fetch_faq(&site, &out.join("faq.json"), false).result,
            Ok(LONG_FAQ)
        );
        let before_faq = fs::read(out.join("faq.json")).expect("faq.json");
        drop(site);

        // サイトが返すカード・FAQが減った。断り、保存してあるファイルが勝つ。
        let site = start(&small);
        let run = fetch_cards(&site, &out, |_| {});
        let why = stopped(&run, is_shrink);
        // トークンを除くカードの枚数。
        assert!(why.contains(&format!("{LONG_LIST} -> {LISTED}")), "{why}");
        assert!(why.contains("--allow-shrink"), "no way out shown: {why}");
        assert_eq!(
            fs::read(out.join("cards.json")).expect("cards.json"),
            before
        );
        assert_eq!(history_files(&out, "cards"), 0);
        assert!(!out.join("history").exists(), "{}", run.text);
        // 確かめた一覧（1ページ）の後、取り込みは要求を出す前に断る。
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["cardList"], 1, "{stats}");
        assert_eq!(stats["by_endpoint"]["card"], Value::Null, "{stats}");

        let faq = fetch_faq(&site, &out.join("faq.json"), false);
        let why = stopped(&faq, is_shrink);
        assert!(why.contains(&format!("{LONG_FAQ} -> 101")), "{why}");
        assert_eq!(
            fs::read(out.join("faq.json")).expect("faq.json"),
            before_faq
        );
        assert_eq!(history_files(&out, "faq"), 0);

        // 許せば意図した縮小を通し、古いファイルをhistory/ に残す。
        completed(&fetch_cards(&site, &out, |request| {
            request.allow_shrink = true;
        }));
        assert_eq!(listed_ids(&read_json(&out.join("cards.json"))), LISTED + 1);
        assert_eq!(
            history_files(&out, "cards"),
            1,
            "did not keep the replaced version"
        );
        let kept = fs::read_dir(out.join("history"))
            .expect("history")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .find(|name| name.starts_with("cards-"))
            .expect("cards history");
        // 名前は前のファイルのfetched_atから `:` を落とし `+` を `_` にしたもの。
        let stamp = read_json(&out.join("history").join(&kept))["fetched_at"]
            .as_str()
            .expect("fetched_at")
            .replace(':', "")
            .replace('+', "_");
        assert_eq!(kept, format!("cards-{stamp}.json"));
        assert_eq!(
            fs::read(out.join("history").join(&kept)).expect("kept"),
            before
        );

        assert_eq!(
            fetch_faq(&site, &out.join("faq.json"), true).result,
            Ok(101)
        );
        assert_eq!(history_files(&out, "faq"), 1);
        let stamp = read_json(
            &out.join("history").join(
                fs::read_dir(out.join("history"))
                    .expect("history")
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().to_string())
                    .find(|name| name.starts_with("faq-"))
                    .expect("faq history"),
            ),
        )["fetched_at"]
            .as_str()
            .expect("fetched_at")
            .to_string();
        assert!(
            out.join("history")
                .join(format!("faq-{stamp}.json"))
                .exists()
        );
    }

    /// `--images-only` は保存してある `cards.json` から画像を探す。無ければ理由を出して止まり、要求を出さない。
    #[test]
    fn images_only_without_a_card_list_stops_with_the_reason() {
        let fixture = Fixture::new("images-only", 3, 1);
        let site = start(&fixture);
        let out = scratch_out("images-only-out");

        let run = fetch_images(&site, &out);
        let why = stopped(&run, is_stored);
        assert!(why.contains("cannot read"), "{why}");
        assert!(why.contains("cards.json"), "{why}");
        let stats = site.stats();
        assert_eq!(stats["total"], 0, "{stats}");
        assert!(!out.join("images").exists(), "made the images directory");

        // object でない cards.json（壊れた取得物）も、空の一覧として通さずに止める。
        fs::write(out.join("cards.json"), "[]").expect("cards.json");
        let run = fetch_images(&site, &out);
        let why = stopped(&run, is_stored);
        assert!(why.contains("not an object"), "{why}");
        assert!(!out.join("images").exists(), "made the images directory");
        let stats = site.stats();
        assert_eq!(stats["total"], 0, "{stats}");

        // カードの詳細の欄が object でないものも同じ。
        fs::write(out.join("cards.json"), r#"{"card_details": []}"#).expect("cards.json");
        let run = fetch_images(&site, &out);
        let why = stopped(&run, is_stored);
        assert!(why.contains("card_details is not an object"), "{why}");
        assert!(!out.join("images").exists(), "made the images directory");
    }

    /// Python の道具が書いた形（`sort_card_id_list` がトークンを含まない）でも、縮みはトークンを除いたカードの数で比べる。
    #[test]
    fn a_python_shaped_store_refuses_a_smaller_card_list() {
        let token = 900_000u64;
        let mut old_details = Map::new();
        let mut old_sort = Vec::new();
        for index in 0..5u64 {
            let id = 10_000 + index * 10;
            old_details.insert(id.to_string(), card_detail(id, "見本", true));
            old_sort.push(json!(id));
        }
        let mut old_token = card_detail(token, "トークン", false);
        old_token["common"]["is_token"] = json!(true);
        old_details.insert(token.to_string(), old_token);
        let old = json!({
            "fetched_at": "2026-01-01T00:00:00+00:00",
            "format": "all",
            "count": old_details.len(),
            "card_details": old_details,
            "sort_card_id_list": old_sort,
            "cards": {},
            "card_set_names": { "10000": "テスト" },
            "tribe_names": { "8": "土の印" },
            "skill_names": { "41": "奥義", "42": "解放奥義" },
        });
        let out = scratch_out("python-shaped-out");
        write_json(&out.join("cards.json"), &old);

        // サイトはカード4枚とトークン2枚（一覧は6枚）。カードは5枚から4枚に減っている。
        let mut new_details = Map::new();
        let mut new_sort = Vec::new();
        for index in 0..4u64 {
            let id = 20_000 + index * 10;
            new_details.insert(id.to_string(), card_detail(id, "見本", true));
            new_sort.push(json!(id));
        }
        for index in 0..2u64 {
            let id = token + index;
            let mut card = card_detail(id, "トークン", false);
            card["common"]["is_token"] = json!(true);
            new_details.insert(id.to_string(), card);
            new_sort.push(json!(id));
        }
        let pages: Vec<String> = new_sort
            .chunks(30)
            .map(|ids| {
                let details: Map<String, Value> = ids
                    .iter()
                    .map(|id| (id.to_string(), new_details[&id.to_string()].clone()))
                    .collect();
                json!({
                    "data_headers": { "result_code": 1 },
                    "data": {
                        "count": new_sort.len(),
                        "card_details": details,
                        "sort_card_id_list": ids,
                        "cards": {},
                        "specific_effect_card_info": {},
                        "skill_replace_text_names": {},
                        "card_set_names": { "10000": "テスト" },
                        "tribe_names": { "8": "土の印" },
                        "skill_names": { "41": "奥義", "42": "解放奥義" },
                    },
                })
                .to_string()
            })
            .collect();
        let url = canned_site(vec![
            ("/web/System/", vec!["{}".to_string()]),
            ("/web/CardList/cardList", pages),
        ]);
        let checked = update::check(
            &mut connect_to(&url),
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: None,
            },
            &mut |_| {},
        )
        .unwrap_or_else(|err| panic!("{err}"));
        let result = checked.apply(&mut connect_to(&url), &mut |_| {});
        let Err(SiteError::Shrink(why)) = result else {
            panic!("a smaller card list over a Python-shaped store was accepted: {result:?}");
        };
        assert!(why.contains("5 -> 4"), "{why}");
    }

    /// 一覧のページが失敗すれば、何も書かない。どのページで止まったかを出し、途中までの一覧も残さない。
    #[test]
    fn a_failed_list_page_leaves_everything_as_it_was() {
        let fixture = Fixture::new("failed-list", 3, FAQ_ENTRIES);
        let site = start(&fixture);
        let out = scratch_out("failed-list-out");
        site.set_rule(everywhere(Fault::Error { status: 500 }));
        let run = fetch_cards(&site, &out, |_| {});
        let why = stopped(&run, is_request);
        assert!(
            why.contains("page 1"),
            "which page stopped is not shown: {why}"
        );
        assert!(
            !out.join("cards.json").exists(),
            "wrote an empty cards.json"
        );
        assert!(
            !out.join("glossary.json").exists(),
            "wrote a glossary that was not fetched"
        );
        assert!(!out.join("keywords.json").exists());
        assert_eq!(history_files(&out, "cards"), 0);
        let faq = fetch_faq(&site, &out.join("faq.json"), false);
        let why = stopped(&faq, is_request);
        assert!(why.contains("could not fetch"), "{why}");
        assert!(
            !out.join("faq.json").exists(),
            "wrote an FAQ that was not fetched"
        );
        assert_eq!(history_files(&out, "faq"), 0);

        // 途中のページが失敗しても、それまでのページは書かない。FAQも同じ。
        let fixture = Fixture::new("middle-page", LONG_LIST, LONG_FAQ);
        let site = start(&fixture);
        let out = scratch_out("middle-page-out");
        site.set_rule(only(
            Fault::Error { status: 503 },
            None,
            Some("offset=60"),
            None,
        ));
        let run = fetch_cards(&site, &out, |_| {});
        let why = stopped(&run, is_request);
        assert!(why.contains("page 3"), "{why}");
        assert!(why.contains("offset=60"), "{why}");
        assert!(why.contains("partial list"), "{why}");
        assert!(!out.join("cards.json").exists(), "wrote a partial list");
        // 2ページは成功し、3ページ目で3回試す。
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["cardList"], 5, "{stats}");
        assert_eq!(stats["by_endpoint"]["card"], Value::Null);
        site.set_rule(only(
            Fault::Error { status: 503 },
            None,
            Some("offset=100"),
            None,
        ));
        let faq = fetch_faq(&site, &out.join("faq.json"), false);
        let why = stopped(&faq, is_request);
        assert!(why.contains("offset 100"), "{why}");
        assert!(!out.join("faq.json").exists());
    }

    /// `cards.json` が目録の境界の型へ変換できなければ、失敗として知らせる。
    /// ファイルは置き換えたまま。
    /// 一覧を書き換えなかった回も、手元の `cards.json` の変換を確かめる。
    #[test]
    fn a_cards_file_that_does_not_convert_is_reported() {
        let fixture = Fixture::build("no-convert", 3, 1, |raw| {
            let first = raw.cards["sort_card_id_list"][0].to_string();
            raw.cards["card_details"][&first]["common"]["class"] = json!(99);
        });
        let site = start(&fixture);
        let out = scratch_out("no-convert-out");
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        let why = outcome
            .check_failure
            .as_ref()
            .map(ToString::to_string)
            .expect("the check fails");
        assert!(why.contains("unknown class"), "{why}");
        assert!(!outcome.ok());
        assert!(outcome.written);
        assert_eq!(listed_ids(&read_json(&out.join("cards.json"))), 4);

        // 2度目は一覧が変わらない。それでも手元の cards.json の変換を確かめる。
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(!outcome.written, "{}", run.text);
        assert!(
            outcome.check_failure.is_some(),
            "the stored cards.json was not checked: {}",
            run.text
        );
    }

    /// `cards.json` を変換できても、再録の原書が無く目録を組めなければ失敗として扱う。
    #[test]
    fn a_cards_file_that_builds_no_catalog_is_reported() {
        let fixture = Fixture::build("no-catalog", 3, 1, |raw| {
            // 1・2枚目は形の親なので、形を持たない3枚目を使う。
            let third = raw.cards["sort_card_id_list"][2].to_string();
            raw.cards["card_details"][&third]["common"]["base_card_id"] = json!(12_345_678);
        });
        let site = start(&fixture);
        let out = scratch_out("no-catalog-out");
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        let written = fs::read(out.join("cards.json")).expect("cards.json");
        assert!(cardsim_raw::convert(&written).is_ok(), "{}", run.text);
        let why = outcome
            .check_failure
            .as_ref()
            .map(ToString::to_string)
            .expect("the check fails");
        assert!(why.contains("base_card_id 12345678"), "{why}");
        assert!(!outcome.ok());
    }
}

mod details {
    use super::*;

    #[test]
    fn failed_details_are_counted_and_the_list_is_still_written() {
        let fixture = Fixture::new("details", LISTED, FAQ_ENTRIES);
        let site = start(&fixture);
        let out = scratch_out("details-out");

        // 初めての取得は詳細をすべて取る：一覧のカードとトークン。2つの形には公式に詳細が無いので問わない。
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(outcome.failed_details.is_empty(), "{outcome:?}");
        let expected = fixture.listed.len() + 1;
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["card"], expected, "{stats}");

        // 全部の取り直しで、カード1枚の詳細が失敗する（3回試す）。数え、名前を出す。
        let failed = fixture.listed[3];
        site.set_rule(only(
            Fault::Error { status: 500 },
            Some("/web/CardList/card"),
            Some(&format!("card_id={failed}")),
            Some(3),
        ));
        let run = fetch_cards(&site, &out, |request| request.refetch_details = true);
        let outcome = completed(&run);
        assert!(!outcome.ok());
        assert!(!outcome.written);
        assert!(
            run.text.contains("cards.json was not rewritten"),
            "{}",
            run.text
        );
        assert_eq!(
            outcome.failed_details,
            vec![DetailFailure {
                card_id: failed.to_string(),
                reason: "HTTP 500".to_string()
            }],
            "{}",
            run.text
        );
        assert!(
            run.text.contains("could not fetch details for 1"),
            "{}",
            run.text
        );
        assert_eq!(
            listed_ids(&read_json(&out.join("cards.json"))),
            LISTED + 1,
            "a detail failure lost the list"
        );

        // 手元に無い詳細は、一覧が変わっていなくても取る。取れなければ数え、次の取得がその1枚だけを取る。
        fs::remove_file(out.join("details").join(format!("{failed}.json"))).expect("detail");
        site.set_rule(only(
            Fault::Error { status: 500 },
            Some("/web/CardList/card"),
            Some(&format!("card_id={failed}")),
            Some(3),
        ));
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert_eq!(outcome.failed_details.len(), 1, "{}", run.text);
        assert!(!outcome.written);
        assert!(
            run.text.contains("cards.json was not rewritten"),
            "{}",
            run.text
        );
        site.reset_stats();
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(outcome.ok(), "{outcome:?}");
        assert_eq!(outcome.fetched_details, vec![failed.to_string()]);
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["card"], 1, "{stats}");

        // 一覧が変わる回は、取れなかった詳細を手元から消して一覧を書き、次の取得がその1枚だけを取る。
        let a = Fixture::new("detail-write-a", LISTED, 1);
        let b = next_version("detail-write-b", LISTED, |cards| {
            let common = &mut cards["card_details"][CHANGED_CARD.to_string()]["common"];
            common["cost"] = json!(common["cost"].as_u64().expect("cost") + 1);
        });
        let site = start_with_b(&a, &b);
        let out = scratch_out("detail-write-out");
        completed(&fetch_cards(&site, &out, |_| {}));
        site.switch(Side::B, None, None, None).expect("switch");
        site.set_rule(only(
            Fault::Error { status: 500 },
            Some("/web/CardList/card"),
            Some(&format!("card_id={CHANGED_CARD}")),
            Some(3),
        ));
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(outcome.written, "{outcome:?}\n{}", run.text);
        assert_eq!(outcome.failed_details.len(), 1, "{}", run.text);
        assert!(run.text.contains("cards.json is written"), "{}", run.text);
        assert!(
            !run.text.contains("cards.json was not rewritten"),
            "{}",
            run.text
        );
        assert!(
            !out.join("details")
                .join(format!("{CHANGED_CARD}.json"))
                .exists(),
            "the failed detail stayed: {}",
            run.text
        );
        site.set_rule(None);
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert_eq!(outcome.fetched_details, vec![CHANGED_CARD.to_string()]);
    }

    /// 取れなかった詳細を消せないときは、一覧を書かずに止まる（消すのは一覧を書く前）。
    #[test]
    fn a_detail_that_cannot_be_removed_stops_before_the_list_is_written() {
        let a = Fixture::new("remove-before-a", 3, 1);
        let b = next_version("remove-before-b", LISTED, |cards| {
            cards["cards"][TOKEN.to_string()] =
                json!({ "related_card_ids": [TOKEN, 20_000_020], "specific_effect_card_ids": [] });
        });
        let site = start_with_b(&a, &b);
        let out = scratch_out("remove-before-out");
        completed(&fetch_cards(&site, &out, |_| {}));
        let before = fs::read(out.join("cards.json")).expect("cards.json");

        // 消せない詳細（同じ名前のディレクトリ）を作る。
        let path = out.join("details").join(format!("{TOKEN}.json"));
        fs::remove_file(&path).expect("detail");
        fs::create_dir(&path).expect("detail dir");
        site.switch(Side::B, None, None, None).expect("switch");
        site.set_rule(only(
            Fault::Error { status: 500 },
            Some("/web/CardList/card"),
            Some(&format!("card_id={TOKEN}")),
            Some(3),
        ));
        let run = fetch_cards(&site, &out, |_| {});
        let why = stopped(&run, is_save);
        assert!(why.contains(&TOKEN.to_string()), "{why}");
        assert_eq!(
            fs::read(out.join("cards.json")).expect("cards.json"),
            before,
            "wrote the list after failing to remove the detail"
        );
        assert_eq!(history_files(&out, "cards"), 0);
    }

    /// 先に取った詳細が参照する形を、後で取った詳細が定義していれば、失敗に数えない。
    #[test]
    fn a_form_defined_by_a_later_fetched_detail_is_not_a_failure() {
        let fixture = Fixture::new("later-form", 3, 1);
        let form = 888_888u64;
        let later = 500u64;
        let reference_path = fixture
            .dir
            .join("fetched/details")
            .join(format!("{}.json", fixture.listed[0]));
        let mut reference = read_json(&reference_path);
        reference["cards"][fixture.listed[0].to_string()]["related_card_ids"] = json!([form]);
        write_json(&reference_path, &reference);

        let token_path = fixture
            .dir
            .join("fetched/details")
            .join(format!("{TOKEN}.json"));
        let mut token = read_json(&token_path);
        token["cards"][TOKEN.to_string()]["related_card_ids"] = json!([TOKEN, later]);
        write_json(&token_path, &token);
        // 後で取る詳細が、先に要求される形を定義している。
        write_json(
            &fixture
                .dir
                .join("fetched/details")
                .join(format!("{later}.json")),
            &json!({
                "cards": { later.to_string(): { "related_card_ids": [later], "specific_effect_card_ids": [] } },
                "card_details": { later.to_string(): card_detail(later, "後で取るカード", false) },
                "specific_effect_card_info": {
                    form.to_string(): { "specific_effect_type": 1, "cost": 0, "skill_text": "" },
                },
                "tribe_names": { "0": "-", "8": "土の印" },
                "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
            }),
        );

        let site = start(&fixture);
        let out = scratch_out("later-form-out");
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(
            outcome.ok(),
            "the form became a failure: {:?}\n{}",
            outcome.failed_details,
            run.text
        );
        assert!(
            !outcome
                .failed_details
                .iter()
                .any(|failure| failure.card_id == form.to_string()),
            "the form defined later was counted as a failure: {:?}",
            outcome.failed_details
        );
    }

    /// 一覧に無いカードの古い詳細は、たどる起点にしない（関係の無い参照先を取りに行かない）。
    #[test]
    fn a_detail_that_is_no_longer_listed_does_not_pull_its_references() {
        let fixture = Fixture::new("stale-detail", 3, 1);
        let site = start(&fixture);
        let out = scratch_out("stale-detail-out");
        completed(&fetch_cards(&site, &out, |_| {}));

        // 一覧に無い999の古い詳細だけが、手元に無い555を参照している。
        write_json(
            &out.join("details").join("999.json"),
            &json!({
                "cards": { "999": { "related_card_ids": [555], "specific_effect_card_ids": [] } },
                "card_details": { "999": card_detail(999, "一覧に無いカード", false) },
                "specific_effect_card_info": {},
                "tribe_names": { "0": "-", "8": "土の印" },
                "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
            }),
        );
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(
            !outcome.fetched_details.iter().any(|id| id == "555"),
            "a reference of a detail that is no longer listed was fetched: {:?}",
            outcome.fetched_details
        );
        assert!(
            !outcome
                .failed_details
                .iter()
                .any(|failure| failure.card_id == "555"),
            "a reference of a detail that is no longer listed was requested: {:?}",
            outcome.failed_details
        );
    }

    /// 一覧のカードの詳細から2段たどった先が手元に無ければ、その詳細を取る。
    #[test]
    fn a_reference_two_details_away_is_fetched() {
        let fixture = Fixture::new("two-hop", 3, 1);
        let first = 300u64;
        let second = 400u64;
        let token_path = fixture
            .dir
            .join("fetched/details")
            .join(format!("{TOKEN}.json"));
        let mut detail = read_json(&token_path);
        detail["cards"][TOKEN.to_string()]["related_card_ids"] = json!([TOKEN, first]);
        write_json(&token_path, &detail);
        write_json(
            &fixture
                .dir
                .join("fetched/details")
                .join(format!("{first}.json")),
            &json!({
                "cards": { first.to_string(): { "related_card_ids": [second], "specific_effect_card_ids": [] } },
                "card_details": { first.to_string(): card_detail(first, "一つ目", false) },
                "specific_effect_card_info": {},
                "tribe_names": { "0": "-", "8": "土の印" },
                "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
            }),
        );
        write_json(
            &fixture
                .dir
                .join("fetched/details")
                .join(format!("{second}.json")),
            &json!({
                "cards": { second.to_string(): { "related_card_ids": [second], "specific_effect_card_ids": [] } },
                "card_details": { second.to_string(): card_detail(second, "二つ目", false) },
                "specific_effect_card_info": {},
                "tribe_names": { "0": "-", "8": "土の印" },
                "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
            }),
        );

        let site = start(&fixture);
        let out = scratch_out("two-hop-out");
        completed(&fetch_cards(&site, &out, |_| {}));
        // 2段目の詳細だけを消す。次の回に、TOKEN → 300 → 400とたどって取り直す。
        fs::remove_file(out.join("details").join(format!("{second}.json"))).expect("second detail");
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(
            outcome
                .fetched_details
                .iter()
                .any(|id| id == &second.to_string()),
            "the detail two hops away was not fetched: {:?}",
            outcome.fetched_details
        );
        assert!(
            !outcome
                .fetched_details
                .iter()
                .any(|id| id == &first.to_string()),
            "the cached detail in between was fetched again: {:?}",
            outcome.fetched_details
        );
    }

    /// 取った詳細の `cards` が指す一覧に無い id をたどる。
    /// 取れなければ数え、次の回に取り直す。
    /// 自分を含まない詳細も、取れなかった詳細として数える。
    #[test]
    fn a_reference_from_a_fetched_detail_is_followed_and_fetched_again() {
        const REFERENCE: u64 = 300;
        let fixture = Fixture::new("detail-reference", 3, 1);
        let token_path = fixture
            .dir
            .join("fetched/details")
            .join(format!("{TOKEN}.json"));
        let mut token = read_json(&token_path);
        token["cards"][TOKEN.to_string()]["related_card_ids"] = json!([TOKEN, REFERENCE]);
        write_json(&token_path, &token);

        let site = start(&fixture);
        let out = scratch_out("detail-reference-out");
        // 参照先の詳細がサイトに無い。参照はたどられ、取れなかった詳細として数える。
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(outcome.written, "the list was not written: {outcome:?}");
        assert!(
            outcome
                .failed_details
                .iter()
                .any(|failure| failure.card_id == REFERENCE.to_string()),
            "the reference from the detail was not followed: {:?}",
            outcome.failed_details
        );
        assert!(
            !out.join("details")
                .join(format!("{REFERENCE}.json"))
                .exists(),
            "the failed reference stayed"
        );

        // 参照先の詳細はあるが、取れない。次の回に、手元の詳細（TOKEN）の `cards` からたどって取り直す。
        write_json(
            &fixture
                .dir
                .join("fetched/details")
                .join(format!("{REFERENCE}.json")),
            &json!({
                "cards": { REFERENCE.to_string(): { "related_card_ids": [REFERENCE], "specific_effect_card_ids": [] } },
                "card_details": { REFERENCE.to_string(): card_detail(REFERENCE, "参照先", false) },
                "specific_effect_card_info": {},
                "tribe_names": { "0": "-", "8": "土の印" },
                "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
            }),
        );
        site.set_rule(only(
            Fault::Error { status: 500 },
            Some("/web/CardList/card"),
            Some(&format!("card_id={REFERENCE}")),
            Some(3),
        ));
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(
            outcome
                .failed_details
                .iter()
                .any(|failure| failure.card_id == REFERENCE.to_string()),
            "{:?}",
            outcome.failed_details
        );
        assert!(
            !out.join("details")
                .join(format!("{REFERENCE}.json"))
                .exists(),
            "the failed reference stayed"
        );
        site.set_rule(None);
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(
            outcome
                .fetched_details
                .iter()
                .any(|id| id == &REFERENCE.to_string()),
            "the failed reference was not fetched again: {:?}",
            outcome.fetched_details
        );

        // 参照先の詳細が自分を含まない（壊れた応答）なら、取れなかった詳細として数える。
        write_json(
            &fixture
                .dir
                .join("fetched/details")
                .join(format!("{REFERENCE}.json")),
            &json!({
                "cards": {},
                "card_details": {},
                "specific_effect_card_info": {},
                "tribe_names": { "0": "-", "8": "土の印" },
                "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
            }),
        );
        fs::remove_file(out.join("details").join(format!("{REFERENCE}.json")))
            .expect("the reference detail");
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert_eq!(
            outcome.failed_details,
            vec![DetailFailure {
                card_id: REFERENCE.to_string(),
                reason: "the detail does not include the card".to_string(),
            }],
            "{}",
            run.text
        );
    }

    /// `refetch_details` でなければ、一覧に無い参照先が手元の詳細にあっても取らない。
    #[test]
    fn a_cached_reference_is_not_fetched_without_refetch() {
        // 一覧の `cards` が参照する id。
        let fixture = Fixture::new("reference-cached", 3, 1);
        let reference = 200u64;
        let cards_path = fixture.dir.join("fetched/cards.json");
        let mut cards = read_json(&cards_path);
        cards["cards"][fixture.listed[0].to_string()]["related_card_ids"] = json!([reference]);
        write_json(&cards_path, &cards);
        write_json(
            &fixture
                .dir
                .join("fetched/details")
                .join(format!("{reference}.json")),
            &json!({
                "cards": { reference.to_string(): { "related_card_ids": [reference], "specific_effect_card_ids": [] } },
                "card_details": { reference.to_string(): card_detail(reference, "参照先", false) },
                "specific_effect_card_info": {},
                "tribe_names": { "0": "-", "8": "土の印" },
                "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
            }),
        );
        let site = start(&fixture);
        let out = scratch_out("reference-cached-out");
        completed(&fetch_cards(&site, &out, |_| {}));
        // 参照元の詳細を消して、2回目に取り直させる。参照先は手元にあるので取らない。
        fs::remove_file(
            out.join("details")
                .join(format!("{}.json", fixture.listed[0])),
        )
        .expect("the detail of the referencing card");
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert_eq!(
            outcome.fetched_details,
            vec![fixture.listed[0].to_string()],
            "a cached reference was fetched again: {:?}",
            outcome.fetched_details
        );

        // 取った詳細の `cards` が参照する id。
        let fixture = Fixture::new("detail-reference-cached", 3, 1);
        let reference = 300u64;
        let path = fixture
            .dir
            .join("fetched/details")
            .join(format!("{TOKEN}.json"));
        let mut detail = read_json(&path);
        detail["cards"][TOKEN.to_string()]["related_card_ids"] = json!([TOKEN, reference]);
        write_json(&path, &detail);
        let site = start(&fixture);
        let out = scratch_out("detail-reference-cached-out");
        fs::create_dir_all(out.join("details")).expect("details dir");
        let cached = json!({
            "cards": { reference.to_string(): { "related_card_ids": [reference], "specific_effect_card_ids": [] } },
            "card_details": { reference.to_string(): card_detail(reference, "参照先", false) },
            "specific_effect_card_info": {},
            "tribe_names": { "0": "-", "8": "土の印" },
            "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
        });
        write_json(
            &out.join("details").join(format!("{reference}.json")),
            &cached,
        );
        write_json(
            &fixture
                .dir
                .join("fetched/details")
                .join(format!("{reference}.json")),
            &cached,
        );
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(
            !outcome
                .fetched_details
                .iter()
                .any(|id| id == &reference.to_string()),
            "the cached reference from a detail was fetched: {:?}",
            outcome.fetched_details
        );
    }

    /// `refetch_details` なら、一覧に無い参照先も手元の詳細があっても取り直す。
    #[test]
    fn a_refetch_takes_a_cached_reference() {
        // 一覧の `cards` が参照する id。
        let fixture = Fixture::new("reference-refetch", 3, 1);
        let reference = 200u64;
        let cards_path = fixture.dir.join("fetched/cards.json");
        let mut cards = read_json(&cards_path);
        cards["cards"][fixture.listed[0].to_string()]["related_card_ids"] = json!([reference]);
        write_json(&cards_path, &cards);
        write_json(
            &fixture
                .dir
                .join("fetched/details")
                .join(format!("{reference}.json")),
            &json!({
                "cards": { reference.to_string(): { "related_card_ids": [reference], "specific_effect_card_ids": [] } },
                "card_details": { reference.to_string(): card_detail(reference, "参照先", false) },
                "specific_effect_card_info": {},
                "tribe_names": { "0": "-", "8": "土の印" },
                "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
            }),
        );
        let site = start(&fixture);
        let out = scratch_out("reference-refetch-out");
        completed(&fetch_cards(&site, &out, |_| {}));
        let run = fetch_cards(&site, &out, |request| request.refetch_details = true);
        let outcome = completed(&run);
        assert!(
            outcome
                .fetched_details
                .iter()
                .any(|id| id == &reference.to_string()),
            "the unlisted reference was not refetched: {:?}",
            outcome.fetched_details
        );

        // 取った詳細の `cards` が参照する id。
        let fixture = Fixture::new("detail-reference-refetch", 3, 1);
        let reference = 300u64;
        let path = fixture
            .dir
            .join("fetched/details")
            .join(format!("{TOKEN}.json"));
        let mut detail = read_json(&path);
        detail["cards"][TOKEN.to_string()]["related_card_ids"] = json!([TOKEN, reference]);
        write_json(&path, &detail);
        let reference_detail = json!({
            "cards": { reference.to_string(): { "related_card_ids": [reference], "specific_effect_card_ids": [] } },
            "card_details": { reference.to_string(): card_detail(reference, "参照先", false) },
            "specific_effect_card_info": {},
            "tribe_names": { "0": "-", "8": "土の印" },
            "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
        });
        write_json(
            &fixture
                .dir
                .join("fetched/details")
                .join(format!("{reference}.json")),
            &reference_detail,
        );
        let site = start(&fixture);
        let out = scratch_out("detail-reference-refetch-out");
        fs::create_dir_all(out.join("details")).expect("details dir");
        write_json(
            &out.join("details").join(format!("{reference}.json")),
            &reference_detail,
        );
        let run = fetch_cards(&site, &out, |request| request.refetch_details = true);
        let outcome = completed(&run);
        assert!(
            outcome
                .fetched_details
                .iter()
                .any(|id| id == &reference.to_string()),
            "the reference from the detail was not refetched: {:?}",
            outcome.fetched_details
        );
    }

    /// 一覧が変わっていなくても、手元の詳細が一覧と食い違えば、その詳細だけを取り直す。
    #[test]
    fn a_cached_detail_that_disagrees_with_the_list_is_fetched_again() {
        // カードの欄が食い違う。
        let fixture = Fixture::new("stale", LISTED, 1);
        let site = start(&fixture);
        let out = scratch_out("stale-out");
        completed(&fetch_cards(&site, &out, |_| {}));
        let id = fixture.listed[5].to_string();
        let path = out.join("details").join(format!("{id}.json"));
        let mut cached = read_json(&path);
        cached["card_details"][&id]["common"]["cost"] = json!(99);
        write_json(&path, &cached);
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(!outcome.written, "{}", run.text);
        assert_eq!(outcome.fetched_details, vec![id.clone()]);
        assert_eq!(
            read_json(&path),
            read_json(
                &fixture
                    .dir
                    .join("fetched/details")
                    .join(format!("{id}.json"))
            )
        );

        // 形の値が食い違う。
        let fixture = Fixture::new("form-stale", 3, 1);
        let form = fixture.listed[0] + 2;
        let site = start(&fixture);
        let out = scratch_out("form-stale-out");
        completed(&fetch_cards(&site, &out, |_| {}));
        // 一覧は変えず、手元の詳細の中の形の値だけを古くする。
        let path = out
            .join("details")
            .join(format!("{}.json", fixture.listed[0]));
        let mut cached = read_json(&path);
        let mut old_form =
            read_json(&fixture.dir.join("fetched/cards.json"))["specific_effect_card_info"]
                [form.to_string()]
            .clone();
        old_form["cost"] = json!(9);
        cached["specific_effect_card_info"] = json!({ form.to_string(): old_form });
        write_json(&path, &cached);
        let checked = check_only(
            &site,
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: None,
            },
        );
        let outcome = checked
            .apply(&mut connect(&site), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        let fetched = outcome.cards.expect("cards").fetched_details;
        assert!(
            fetched
                .iter()
                .any(|id| id == &fixture.listed[0].to_string()),
            "the parent detail was not refetched: {fetched:?}"
        );
    }

    /// 一覧にレコードがある形だけ詳細を要求する。手元や取得した詳細にも形があってよい。
    /// 取得前に見積もった件数と実際の要求数が一致する。
    #[test]
    fn only_a_form_with_a_record_has_its_detail_requested() {
        // 先頭のカードにはレコード付きの【結晶】を持たせ、次のカードのクレストにはレコードを足さない。
        let fixture = Fixture::build("form-record", LISTED, 1, |raw| {
            let form = 10_021_112_u64;
            raw.cards["specific_effect_card_info"][form.to_string()] =
                json!({ "specific_effect_type": 2, "cost": 1, "skill_text": "結晶の文面" });
            let mut record = card_detail(form, "結晶：カード0", true);
            let common = &mut record["common"];
            common["base_card_id"] = json!(form);
            common["type"] = json!(2);
            common["cost"] = json!(1);
            common["atk"] = json!(0);
            common["life"] = json!(0);
            common["is_token"] = json!(true);
            common["skill_text"] = json!("結晶の文面");
            raw.cards["card_details"][form.to_string()] = record;
        });
        let form = fixture.listed[0] + 2;
        let crest = fixture.listed[1] + 2;
        // 親の詳細でも形を `card_details` と `specific_effect_card_info` の両方に入れる。
        let raw = fixture.dir.join("fetched");
        let listed_cards = read_json(&raw.join("cards.json"));
        let parent = raw
            .join("details")
            .join(format!("{}.json", fixture.listed[0]));
        let mut detail = read_json(&parent);
        detail["card_details"][form.to_string()] =
            listed_cards["card_details"][form.to_string()].clone();
        detail["specific_effect_card_info"] = json!({
            form.to_string(): listed_cards["specific_effect_card_info"][form.to_string()],
        });
        write_json(&parent, &detail);

        let site = start(&fixture);
        let out = scratch_out("form-record-out");
        let request = UpdateRequest {
            cards: Some(CardsRequest::default()),
            faq: None,
        };
        // 一覧のカード・トークン・レコードを持つ形。
        let expected = fixture.listed.len() + 2;
        let checked = check_only(&site, &out, &request);
        assert_eq!(checked.report().requests().details, expected);
        let outcome = checked
            .apply(&mut connect(&site), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        assert!(outcome.ok(), "{outcome:?}");
        let fetched = outcome.cards.expect("cards").fetched_details;
        assert!(fetched.contains(&form.to_string()), "{fetched:?}");
        assert!(!fetched.contains(&crest.to_string()), "{fetched:?}");
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["card"], expected, "{stats}");

        // 手元に親の詳細だけがある場合も、形の詳細を要求し、取れなければ失敗に数える。
        fs::remove_file(out.join("details").join(format!("{form}.json"))).expect("remove");
        site.set_rule(only(
            Fault::Error { status: 500 },
            Some("/web/CardList/card"),
            Some(&format!("card_id={form}")),
            Some(3),
        ));
        let checked = check_only(&site, &out, &request);
        assert_eq!(checked.report().requests().details, 1);
        let outcome = checked
            .apply(&mut connect(&site), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        let failed = outcome.cards.expect("cards").failed_details;
        assert_eq!(
            failed,
            vec![DetailFailure {
                card_id: form.to_string(),
                reason: "HTTP 500".to_string()
            }]
        );
        let run = fetch_cards(&site, &out, |_| {});
        assert_eq!(completed(&run).fetched_details, vec![form.to_string()]);
    }

    /// 一覧にレコードが無い形は、取得した詳細や一覧の `cards` が指しても要求しない。
    /// 手元の詳細に形が残っていても、次の回に要求しない。
    #[test]
    fn a_form_referenced_from_a_detail_or_the_list_is_not_requested() {
        // 取った詳細の中の `cards` が形を参照する。
        const REFERENCE: u64 = 200;
        const FORM: u64 = 202;
        let fixture = Fixture::new("form-ref", 3, 1);
        let cards_path = fixture.dir.join("fetched/cards.json");
        let mut cards = read_json(&cards_path);
        cards["cards"][fixture.listed[0].to_string()]["related_card_ids"] = json!([REFERENCE]);
        write_json(&cards_path, &cards);
        write_json(
            &fixture
                .dir
                .join("fetched/details")
                .join(format!("{REFERENCE}.json")),
            &json!({
                "cards": {
                    REFERENCE.to_string(): {
                        "related_card_ids": [REFERENCE],
                        "specific_effect_card_ids": [FORM],
                    },
                },
                "card_details": {
                    REFERENCE.to_string(): card_detail(REFERENCE, "一覧に無い参照先", false),
                },
                "specific_effect_card_info": {
                    FORM.to_string(): {
                        "specific_effect_type": 1,
                        "cost": 0,
                        "skill_text": "【カウントダウン_1】",
                    },
                },
                "tribe_names": { "0": "-", "8": "土の印" },
                "skill_names": { "1": "ファンファーレ", "41": "奥義", "42": "解放奥義" },
            }),
        );
        let site = start(&fixture);
        let out = scratch_out("form-ref-out");
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(outcome.ok(), "{outcome:?}\n{}", run.text);
        assert!(
            outcome
                .fetched_details
                .iter()
                .any(|id| id == &REFERENCE.to_string()),
            "the referenced card was not fetched: {:?}",
            outcome.fetched_details
        );
        assert!(
            !outcome
                .fetched_details
                .iter()
                .any(|id| id == &FORM.to_string()),
            "the form was fetched although the site has no detail for it: {:?}",
            outcome.fetched_details
        );

        // 一覧の `cards` が形を参照する。手元の詳細に形が残っていても、次の回に要求しない。
        let fixture = Fixture::new("list-form", 3, 1);
        let form = fixture.listed[0] + 2;
        let path = fixture
            .dir
            .join("fetched/details")
            .join(format!("{}.json", fixture.listed[0]));
        let mut detail = read_json(&path);
        detail["cards"][fixture.listed[0].to_string()]["related_card_ids"] = json!([form]);
        write_json(&path, &detail);
        let site = start(&fixture);
        let out = scratch_out("list-form-out");
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(outcome.ok(), "{outcome:?}\n{}", run.text);
        assert!(
            !outcome
                .fetched_details
                .iter()
                .any(|id| id == &form.to_string()),
            "the list's form was fetched: {:?}",
            outcome.fetched_details
        );
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(outcome.ok(), "{outcome:?}\n{}", run.text);
        assert!(
            !outcome
                .fetched_details
                .iter()
                .any(|id| id == &form.to_string())
                && !outcome
                    .failed_details
                    .iter()
                    .any(|failure| failure.card_id == form.to_string()),
            "the form in the cached detail was requested: {:?} {:?}",
            outcome.fetched_details,
            outcome.failed_details
        );
    }

    /// 手元の詳細が定義している形は、どの詳細が定義していてもたどらない（読む順で変わらない）。
    #[test]
    fn a_form_defined_in_a_cached_detail_is_not_requested() {
        // トークンの詳細が形を参照し、その形を別の（後から読まれる）詳細が定義している。
        let fixture = Fixture::new("cached-form", 3, 1);
        let form = 777_777u64;
        let site = start(&fixture);
        let out = scratch_out("cached-form-out");
        completed(&fetch_cards(&site, &out, |_| {}));
        let token_path = out.join("details").join(format!("{TOKEN}.json"));
        let mut token = read_json(&token_path);
        token["cards"][TOKEN.to_string()]["related_card_ids"] = json!([TOKEN, form]);
        write_json(&token_path, &token);
        let parent_path = out
            .join("details")
            .join(format!("{}.json", fixture.listed[0]));
        let mut parent = read_json(&parent_path);
        parent["specific_effect_card_info"] = json!({
            form.to_string(): { "specific_effect_type": 1, "cost": 0, "skill_text": "" },
        });
        write_json(&parent_path, &parent);
        let run = fetch_cards(&site, &out, |_| {});
        let outcome = completed(&run);
        assert!(
            !outcome
                .fetched_details
                .iter()
                .any(|id| id == &form.to_string())
                && !outcome
                    .failed_details
                    .iter()
                    .any(|failure| failure.card_id == form.to_string()),
            "the form in another cached detail was requested: {:?} {:?}",
            outcome.fetched_details,
            outcome.failed_details
        );

        // 一覧の `cards` が参照する形が手元の詳細にだけあるときも、詳細として要求しない。
        let a = Fixture::new("list-form-cached-a", 3, 1);
        let form = 666_666u64;
        let b = Fixture::build("list-form-cached-b", 3, 1, |raw| {
            raw.cards["cards"][a.listed[0].to_string()]["related_card_ids"] = json!([form]);
        });
        let site = start_with_b(&a, &b);
        let out = scratch_out("list-form-cached-out");
        completed(&fetch_cards(&site, &out, |_| {}));
        // 手元の詳細にだけ、その形を定義しておく。
        let parent_path = out.join("details").join(format!("{}.json", a.listed[0]));
        let mut parent = read_json(&parent_path);
        parent["specific_effect_card_info"] = json!({
            form.to_string(): { "specific_effect_type": 1, "cost": 0, "skill_text": "" },
        });
        write_json(&parent_path, &parent);
        site.switch(Side::B, None, None, None).expect("switch");
        let checked = check_only(
            &site,
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: None,
            },
        );
        // 変わるのは親の詳細だけ。形は計画に入らない。
        let report = checked.report();
        assert_eq!(
            report.cards.as_ref().expect("cards").details,
            1,
            "{:?}",
            report.cards
        );
        let outcome = checked
            .apply(&mut connect(&site), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        let cards = outcome.cards.expect("cards");
        assert!(
            !cards
                .fetched_details
                .iter()
                .any(|id| id == &form.to_string())
                && !cards
                    .failed_details
                    .iter()
                    .any(|failure| failure.card_id == form.to_string()),
            "the form only in the cached detail was requested: {:?} {:?}",
            cards.fetched_details,
            cards.failed_details
        );
    }
}

mod faq {
    use super::*;

    /// 手元のFAQが別の言語なら、件数が減っても縮みとして断らない。前の版は `history/` に残る。
    #[test]
    fn another_language_is_not_counted_as_a_shrink() {
        let ja = Fixture::new("faq-lang-ja", LISTED, 12);
        let en = Fixture::new("faq-lang-en", LISTED, 6);
        let out = scratch_out("faq-lang-out");
        let faq = out.join("faq.json");

        let site = start(&ja);
        assert_eq!(fetch_faq(&site, &faq, false).result, Ok(12));
        let before = fs::read(&faq).expect("faq.json");
        drop(site);

        let site = start(&en);
        let run = fetch_faq_with(
            &site,
            &faq,
            &FaqRequest {
                lang: "en".to_string(),
                allow_shrink: false,
            },
        );
        assert_eq!(run.result, Ok(6), "{}", run.text);
        let written = read_json(&faq);
        assert_eq!(written["lang"], "en");
        assert_eq!(written["contents"].as_array().map(Vec::len), Some(6));
        assert_eq!(history_files(&out, "faq"), 1, "{}", run.text);
        let kept = fs::read_dir(out.join("history"))
            .expect("history")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .find(|name| name.starts_with("faq-"))
            .expect("faq history");
        assert_eq!(
            fs::read(out.join("history").join(&kept)).expect("kept"),
            before
        );
    }

    /// FAQの並びだけが変わったときも変化として扱い、本文を取らずに、全部の取得と同じ並びで書く。
    #[test]
    fn a_reordered_faq_is_written_in_the_site_order_without_body_requests() {
        let a = Fixture::new("faq-order-a", 3, 6);
        let b = Fixture::build("faq-order-b", 3, 6, |raw| {
            let mut contents = raw.faq["contents"].as_array().cloned().expect("contents");
            contents.reverse();
            raw.faq["contents"] = json!(contents);
        });
        let site = start_with_b(&a, &b);
        let out = scratch_out("faq-order-out");
        let faq = out.join("faq.json");
        assert_eq!(fetch_faq(&site, &faq, false).result, Ok(6));
        site.switch(Side::B, None, None, None).expect("switch");
        site.reset_stats();

        let checked = check_only(
            &site,
            &out,
            &UpdateRequest {
                cards: None,
                faq: Some(FaqRequest::default()),
            },
        );
        let report = checked.report();
        let faq_report = report.faq.as_ref().expect("faq");
        assert!(faq_report.order_changed, "{faq_report:?}");
        assert!(
            faq_report.added.is_empty()
                && faq_report.changed.is_empty()
                && faq_report.removed.is_empty(),
            "{faq_report:?}"
        );
        assert_eq!(faq_report.body_requests(), 0);
        assert!(!report.is_unchanged(), "{report:?}");

        let outcome = checked
            .apply(&mut connect(&site), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        assert!(outcome.faq.expect("faq").written);
        let stats = site.stats();
        let bodies: Vec<String> = logged_queries(&stats, "faq")
            .into_iter()
            .filter(|query| query.contains("ids="))
            .collect();
        assert!(bodies.is_empty(), "{bodies:?}");

        // 値と並びは、サイトが返したとおり（手で逆順にした版Bの `contents`）。
        let served = read_json(&b.dir.join("fetched/faq.json"));
        let written = read_json(&faq);
        assert_eq!(written["contents"], served["contents"]);
        let ids = |value: &Value| -> Vec<String> {
            value["contents"]
                .as_array()
                .expect("contents")
                .iter()
                .map(|entry| entry["id"].as_str().expect("id").to_string())
                .collect()
        };
        assert_eq!(ids(&written), ids(&served));
    }

    /// 集めた数が `totalCount` と合わないFAQは書かない。
    #[test]
    fn an_faq_whose_count_does_not_match_is_not_written() {
        // 集めた数が足りないページと、空の中身に負の `totalCount` を添えたページ（0に丸めると数が合ってしまう）。
        for (name, contents, total, said) in [
            (
                "faq-count-out",
                json!([
                    { "id": "a", "updatedAt": "2026-01-01T00:00:00.000Z" },
                    { "id": "b", "updatedAt": "2026-01-01T00:00:00.000Z" },
                ]),
                json!(3),
                "collected 2 entries, totalCount 3",
            ),
            (
                "faq-negative-out",
                json!([]),
                json!(-1),
                "collected 0 entries, totalCount -1",
            ),
        ] {
            let page = json!({
                "contents": contents,
                "totalCount": total,
                "offset": 0,
                "limit": 100,
            })
            .to_string();
            let url = canned_site(vec![
                (
                    "/ja/usersupport/",
                    vec![
                        r#"<script src="/assets/js/chunks/microcms.test.js"></script>"#.to_string(),
                    ],
                ),
                (
                    "/assets/js/chunks/microcms.",
                    vec![r#"x={serviceDomain:'"test"',apiKey:'"key1"'}"#.to_string()],
                ),
                ("/api/v1/faq_ja", vec![page]),
            ]);
            let out = scratch_out(name);
            let result = site_faq::check(
                &mut connect_to(&url),
                &out.join("faq.json"),
                &FaqRequest::default(),
                &mut |_| {},
            )
            .map(|checked| checked.report().clone());
            let Err(SiteError::Shape(why)) = result else {
                panic!(
                    "an FAQ whose count does not match was not refused as a shape problem: {result:?}"
                );
            };
            assert!(why.contains(said), "{why}");
            assert!(!out.join("faq.json").exists(), "{name}");
        }
    }

    /// 読めない・`contents` の無い `faq.json` は、比べる手元が無いのと同じ。全部が新しい。
    #[test]
    fn a_broken_stored_faq_counts_every_entry_as_new() {
        let fixture = Fixture::new("broken-stored-faq", 3, 12);
        let site = start(&fixture);
        for (name, text) in [
            ("not JSON", "not json".to_string()),
            ("without contents", json!({ "lang": "ja" }).to_string()),
        ] {
            let out = scratch_out(&format!("broken-stored-faq-{}", name.replace(' ', "-")));
            let file = out.join("faq.json");
            fs::write(&file, &text).expect("faq.json");
            let checked = check_only(
                &site,
                &out,
                &UpdateRequest {
                    cards: None,
                    faq: Some(FaqRequest::default()),
                },
            );
            let faq = checked.report().faq.expect("faq");
            assert!(!faq.stored, "{name}: {faq:?}");
            assert_eq!(faq.added.len(), 12, "{name}: {faq:?}");
            let outcome = checked
                .apply(&mut connect(&site), &mut |_| {})
                .unwrap_or_else(|err| panic!("{name}: {err}"));
            assert!(outcome.faq.expect("faq").written, "{name}");
            assert_eq!(
                read_json(&file)["contents"].as_array().map(Vec::len),
                Some(12),
                "{name}"
            );
        }
    }

    /// 変化なしと判定した後、取り込みの前に手元の `faq.json` が消えた・変わったら、成功にせず止まる。
    #[test]
    fn a_faq_that_changes_after_an_unchanged_check_is_not_written() {
        let fixture = Fixture::new("faq-after-check", 3, 3);
        let site = start(&fixture);
        let out = scratch_out("faq-after-check-out");
        let file = out.join("faq.json");
        assert_eq!(fetch_faq(&site, &file, false).result, Ok(3));
        let before = read_json(&file);

        // 確かめた後、取り込みの前に1件の `updatedAt` だけを変える（件数と id は同じ）。
        let checked = site_faq::check(
            &mut connect(&site),
            &file,
            &FaqRequest::default(),
            &mut |_| {},
        )
        .unwrap_or_else(|err| panic!("{err}"));
        let mut changed = before.clone();
        changed["contents"][0]["updatedAt"] = json!("2027-01-01T00:00:00.000Z");
        write_json(&file, &changed);
        let result = checked.apply(&mut connect(&site), &mut |_| {});
        let Err(SiteError::Stored(why)) = result else {
            panic!("a changed faq.json was accepted as unchanged: {result:?}");
        };
        assert!(why.contains("changed after the check"), "{why}");

        // 確かめた後、取り込みの前に1件を消す。
        write_json(&file, &before);
        let checked = site_faq::check(
            &mut connect(&site),
            &file,
            &FaqRequest::default(),
            &mut |_| {},
        )
        .unwrap_or_else(|err| panic!("{err}"));
        let mut removed = before.clone();
        removed["contents"].as_array_mut().expect("contents").pop();
        write_json(&file, &removed);
        let result = checked.apply(&mut connect(&site), &mut |_| {});
        let Err(SiteError::Stored(why)) = result else {
            panic!("a faq.json with fewer entries was accepted as unchanged: {result:?}");
        };
        assert!(why.contains("changed after the check"), "{why}");

        // 確かめた後、取り込みの前に消す。
        write_json(&file, &before);
        let checked = site_faq::check(
            &mut connect(&site),
            &file,
            &FaqRequest::default(),
            &mut |_| {},
        )
        .unwrap_or_else(|err| panic!("{err}"));
        fs::remove_file(&file).expect("faq.json");
        let result = checked.apply(&mut connect(&site), &mut |_| {});
        let Err(SiteError::Stored(why)) = result else {
            panic!("a missing faq.json was accepted as unchanged: {result:?}");
        };
        assert!(why.contains("changed after the check"), "{why}");
        assert!(!file.exists(), "faq.json was written");

        // 次の版を確かめた後に、変わっていない項目の updatedAt を変えても、確かめた内容を使わない。
        let a = Fixture::new("faq-stored-a", 3, FAQ_ENTRIES);
        let b = Fixture::build("faq-stored-b", 3, FAQ_ENTRIES, |raw| next_faq(&mut raw.faq));
        let out = scratch_out("faq-stored-out");
        let file = out.join("faq.json");
        assert_eq!(fetch_faq(&start(&a), &file, false).result, Ok(FAQ_ENTRIES));
        let site = start_with_b(&a, &b);
        site.switch(Side::B, None, None, None).expect("switch");
        let checked = check_only(
            &site,
            &out,
            &UpdateRequest {
                cards: None,
                faq: Some(FaqRequest::default()),
            },
        );
        let mut stored = read_json(&file);
        stored["contents"][0]["updatedAt"] = json!("2026-09-01T00:00:00.000Z");
        write_json(&file, &stored);
        let before = snapshot(&out);
        let result = checked.apply(&mut connect(&site), &mut |_| {});
        let Err(SiteError::Stored(why)) = result else {
            panic!("a stored FAQ that changed after the check was used: {result:?}");
        };
        assert!(why.contains("changed after the check"), "{why}");
        assert_eq!(snapshot(&out), before);
    }

    /// 合わせて取る更新でカードを書いた後・FAQを書く前に手元の `faq.json` が書き換われば、FAQを書かずに止まる（比べはFAQを書く直前）。
    #[test]
    fn a_faq_that_changes_while_the_cards_are_written_is_not_written() {
        let a = Fixture::new("faq-cards-a", 3, 3);
        let b = with_next_faq(&a, "faq-cards-b");
        let out = scratch_out("faq-cards-out");
        let file = out.join("faq.json");
        // 比べる手元の `faq.json`（版A）。
        assert_eq!(fetch_faq(&start(&a), &file, false).result, Ok(3));
        let before = read_json(&file);

        let site = start_with_b(&a, &b);
        site.switch(Side::B, None, None, None).expect("switch");
        let checked = check_only(
            &site,
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: Some(FaqRequest::default()),
            },
        );
        let mut changed = before.clone();
        changed["contents"][0]["answer"] = json!("<p>changed while the cards were written</p>");
        // カードを書いた後・FAQを書く前のログの行（`check_written`）で書き換える。時刻に頼らない。
        let mut rewritten = false;
        let result = checked.apply(&mut connect(&site), &mut |line| {
            if !rewritten && line.starts_with("[OK] cards.json converts") {
                write_json(&file, &changed);
                rewritten = true;
            }
        });
        assert!(rewritten, "the cards were not written before the FAQ");
        let Err(SiteError::Stored(why)) = result else {
            panic!("a faq.json changed while the cards were written was accepted: {result:?}");
        };
        assert!(why.contains("changed after the check"), "{why}");
        assert_eq!(
            read_json(&file),
            changed,
            "the changed file was overwritten"
        );
    }

    /// usersupport のページに microCMS のチャンクが無い、またはチャンクに接続の設定が無ければ、形の誤りとして書かない。
    #[test]
    fn a_support_page_without_the_microcms_settings_is_not_written() {
        let out = scratch_out("faq-page-shape-out");
        let file = out.join("faq.json");

        let no_chunk = canned_site(vec![(
            "/ja/usersupport/",
            vec!["<p>no script</p>".to_string()],
        )]);
        let result = site_faq::check(
            &mut connect_to(&no_chunk),
            &file,
            &FaqRequest::default(),
            &mut |_| {},
        )
        .map(|checked| checked.report().clone());
        let Err(SiteError::Shape(why)) = result else {
            panic!("a page without the micocms chunk was accepted: {result:?}");
        };
        assert!(why.contains("microcms chunk not found"), "{why}");

        let no_config = canned_site(vec![
            (
                "/ja/usersupport/",
                vec![r#"<script src="/assets/js/chunks/microcms.test.js"></script>"#.to_string()],
            ),
            ("/assets/js/chunks/microcms.", vec!["x={}".to_string()]),
        ]);
        let result = site_faq::check(
            &mut connect_to(&no_config),
            &file,
            &FaqRequest::default(),
            &mut |_| {},
        )
        .map(|checked| checked.report().clone());
        let Err(SiteError::Shape(why)) = result else {
            panic!("a chunk without the microcms settings was accepted: {result:?}");
        };
        assert!(why.contains("serviceDomain / apiKey not found"), "{why}");
        assert!(!file.exists());
    }

    /// FAQの本文の応答の欄が欠ければ、形の誤りとして何も書かない。
    #[test]
    fn an_faq_body_page_without_its_fields_is_not_written() {
        let index = json!({
            "contents": [{ "id": "faq0", "updatedAt": "2026-01-01T00:00:00.000Z" }],
            "totalCount": 1,
            "offset": 0,
            "limit": 100,
        });
        let bodies = json!({ "totalCount": 1 });
        let url = faq_canned_site(&index, &bodies);
        let out = scratch_out("faq-body-shape-out");
        let file = out.join("faq.json");
        let mut conn = connect_to(&url);
        let result = site_faq::check(&mut conn, &file, &FaqRequest::default(), &mut |_| {})
            .and_then(|checked| checked.apply(&mut conn, &mut |_| {}));
        let Err(SiteError::Shape(why)) = result else {
            panic!("an FAQ body page without contents was accepted: {result:?}");
        };
        assert!(why.contains("contents is missing"), "{why}");
        assert!(!file.exists());
    }

    /// FAQの本文の `updatedAt` が項目の一覧と食い違えば、取る間に変わったと見て書かない。
    #[test]
    fn an_faq_entry_that_changes_while_fetching_is_not_written() {
        let a = Fixture::new("faq-late-a", 3, FAQ_ENTRIES);
        let b = Fixture::build("faq-late-b", 3, FAQ_ENTRIES, |raw| next_faq(&mut raw.faq));
        let c = Fixture::build("faq-late-c", 3, FAQ_ENTRIES, |raw| {
            next_faq(&mut raw.faq);
            for entry in raw.faq["contents"].as_array_mut().expect("contents") {
                if entry["id"] == "faq3" {
                    entry["updatedAt"] = json!("2026-03-01T00:00:00.000Z");
                }
            }
        });
        let out = scratch_out("faq-late-out");
        let file = out.join("faq.json");
        assert_eq!(fetch_faq(&start(&a), &file, false).result, Ok(FAQ_ENTRIES));
        let before = snapshot(&out);

        // 項目の一覧はB、本文の要求からCを返す。
        let site = start_with_b(&b, &c);
        site.switch(Side::B, Some(1), Some("/api/v1/faq_"), Some("ids="))
            .expect("switch armed");
        let run = fetch_faq(&site, &file, false);
        let why = stopped(&run, is_version_changed);
        assert!(why.contains("faq3 changed while fetching"), "{why}");
        assert_eq!(snapshot(&out), before, "something was written");
    }

    /// FAQの検索は、質問か回答にすべての語を含む項目を返す。
    /// ファイルが無い・読めない・`contents` が無いときは Stored で止まる。
    #[test]
    fn the_faq_search_finds_entries_and_refuses_a_broken_file() {
        let fixture = Fixture::new("search", 3, 12);
        let path = fixture.dir.join("fetched/faq.json");
        let words = |list: &[&str]| {
            list.iter()
                .map(std::string::ToString::to_string)
                .collect::<Vec<_>>()
        };
        let found = site_faq::search_faq(&path, &words(&["質問1", "記号"])).expect("search");
        // 質問1・質問10・質問11。回答の `&amp;` は `&` に戻る。
        assert_eq!(found.hits.len(), 3);
        assert_eq!(found.total, 12);
        assert_eq!(found.fetched_at, "2026-01-01T000000Z");
        let hit = &found.hits[0];
        assert_eq!(hit.question, "質問1");
        assert_eq!(hit.id, "faq1");
        assert_eq!(hit.categories, vec!["faq".to_string()]);
        assert_eq!(hit.revised, "2026-01-01");
        assert_eq!(hit.answer, "回答1\n次の行&記号");
        assert!(
            site_faq::search_faq(&path, &words(&["質問1", "無い語"]))
                .expect("search")
                .hits
                .is_empty()
        );

        let out = scratch_out("faq-search-stored");
        let path = out.join("faq.json");
        let words = vec!["質問".to_string()];
        let missing = site_faq::search_faq(&path, &words).expect_err("a missing file was read");
        assert!(matches!(missing, SiteError::Stored(_)), "{missing:?}");
        fs::write(&path, "not json").expect("faq.json");
        let broken = site_faq::search_faq(&path, &words).expect_err("a broken file was read");
        assert!(matches!(broken, SiteError::Stored(_)), "{broken:?}");
        write_json(&path, &json!({ "lang": "ja" }));
        let no_contents =
            site_faq::search_faq(&path, &words).expect_err("a file without contents was read");
        assert!(
            matches!(no_contents, SiteError::Stored(_)),
            "{no_contents:?}"
        );
    }

    /// 手元の `faq.json` が取得の道具の書かない形（言語の欄も、項目の id も無い）なら、黙って上書きしない。
    #[test]
    fn a_stored_faq_of_an_unknown_shape_is_refused() {
        let fixture = Fixture::new("faq-unknown-shape", 3, 12);
        let site = start(&fixture);
        let entries = read_json(&fixture.dir.join("fetched/faq.json"))["contents"].clone();
        let mut no_id = entries.clone();
        no_id.as_array_mut().expect("contents")[1]
            .as_object_mut()
            .expect("an entry")
            .remove("id");
        for (name, stored, said) in [
            (
                "faq-no-lang",
                json!({ "fetched_at": "2026-01-01T000000Z", "contents": entries }),
                "has no lang",
            ),
            (
                "faq-entry-no-id",
                json!({ "fetched_at": "2026-01-01T000000Z", "lang": "ja", "contents": no_id }),
                "without an id",
            ),
        ] {
            let out = scratch_out(name);
            let faq = out.join("faq.json");
            write_json(&faq, &stored);
            let before = fs::read(&faq).expect("faq.json");
            let run = fetch_faq(&site, &faq, false);
            let why = stopped(&run, is_stored);
            assert!(why.contains(said), "{name}: {why}");
            assert_eq!(fs::read(&faq).expect("faq.json"), before, "{name}");
            assert_eq!(history_files(&out, "faq"), 0, "{name}: {}", run.text);
        }
    }

    /// FAQの support page・microCMS の JS・本文の要求が失敗すれば、何も書かない。
    #[test]
    fn an_faq_request_that_fails_is_not_written() {
        let out = scratch_out("faq-request-out");
        let file = out.join("faq.json");
        let no_page = canned_site(vec![]);
        let result = site_faq::check(
            &mut connect_to(&no_page),
            &file,
            &FaqRequest::default(),
            &mut |_| {},
        )
        .map(|_| ());
        let Err(SiteError::Request(why)) = result else {
            panic!("a missing support page was accepted: {result:?}");
        };
        assert!(
            why.contains("could not fetch the user-support page"),
            "{why}"
        );

        let no_js = canned_site(vec![(
            "/ja/usersupport/",
            vec![r#"<script src="/assets/js/chunks/microcms.test.js"></script>"#.to_string()],
        )]);
        let result = site_faq::check(
            &mut connect_to(&no_js),
            &file,
            &FaqRequest::default(),
            &mut |_| {},
        )
        .map(|_| ());
        let Err(SiteError::Request(why)) = result else {
            panic!("a missing microcms chunk was accepted: {result:?}");
        };
        assert!(why.contains("could not fetch the microcms JS"), "{why}");
        assert!(!file.exists());

        let index = json!({
            "contents": [{ "id": "faq0", "updatedAt": "2026-01-01T00:00:00.000Z" }],
            "totalCount": 1,
            "offset": 0,
            "limit": 100,
        });
        let url = faq_canned_site_pages(vec![index.to_string()], None);
        let mut conn = connect_to(&url);
        let result = site_faq::check(&mut conn, &file, &FaqRequest::default(), &mut |_| {})
            .and_then(|checked| checked.apply(&mut conn, &mut |_| {}));
        let Err(SiteError::Request(why)) = result else {
            panic!("a failed FAQ body request was accepted: {result:?}");
        };
        assert!(why.contains("could not fetch 1 FAQ entries"), "{why}");
        assert!(!file.exists());
    }

    /// FAQの本文の応答が、頼んだ項目に無いものを含む・頼んだ項目を返さない・`totalCount` が合わない・同じ id が2度出るときは、版の変化（または形の誤り）として書かない。
    #[test]
    fn an_faq_answer_that_does_not_match_the_request_is_not_written() {
        let updated = "2026-01-01T00:00:00.000Z";
        let one = json!({
            "contents": [{ "id": "faq0", "updatedAt": updated }],
            "totalCount": 1,
            "offset": 0,
            "limit": 100,
        });
        let two = json!({
            "contents": [
                { "id": "faq0", "updatedAt": updated },
                { "id": "faq1", "updatedAt": updated },
            ],
            "totalCount": 2,
            "offset": 0,
            "limit": 100,
        });
        for (name, index, bodies, kind, said) in [
            (
                "unasked",
                one.clone(),
                json!({
                    "contents": [{ "id": "faqX", "updatedAt": updated }],
                    "totalCount": 1, "offset": 0, "limit": 1,
                }),
                is_shape as fn(&SiteError) -> bool,
                "was not asked for",
            ),
            (
                "missing",
                two.clone(),
                json!({
                    "contents": [{ "id": "faq0", "updatedAt": updated }],
                    "totalCount": 1, "offset": 0, "limit": 2,
                }),
                is_version_changed,
                "has 1 entries and totalCount 1",
            ),
            (
                "wrong-count",
                two.clone(),
                json!({
                    "contents": [
                        { "id": "faq0", "updatedAt": updated },
                        { "id": "faq1", "updatedAt": updated },
                    ],
                    "totalCount": 3, "offset": 0, "limit": 2,
                }),
                is_version_changed,
                "totalCount 3",
            ),
            (
                "duplicate",
                two,
                json!({
                    "contents": [
                        { "id": "faq0", "updatedAt": updated },
                        { "id": "faq0", "updatedAt": updated },
                    ],
                    "totalCount": 2, "offset": 0, "limit": 2,
                }),
                is_version_changed,
                "twice",
            ),
        ] {
            let url = faq_canned_site(&index, &bodies);
            let out = scratch_out(&format!("faq-answer-{name}"));
            let file = out.join("faq.json");
            let mut conn = connect_to(&url);
            let result = site_faq::check(&mut conn, &file, &FaqRequest::default(), &mut |_| {})
                .and_then(|checked| checked.apply(&mut conn, &mut |_| {}));
            let Err(err) = result else {
                panic!("{name}: a mismatched FAQ answer was accepted: {result:?}");
            };
            assert!(kind(&err), "{name}: {err:?}");
            assert!(err.to_string().contains(said), "{name}: {err}");
            assert!(!file.exists(), "{name}: faq.json was written");
            assert_eq!(history_files(&out, "faq"), 0, "{name}");
        }
    }

    /// FAQの項目の一覧が、ページの間で `totalCount` を変える・同じ id を2度出すなら、版の変化として書かない。
    #[test]
    fn an_faq_index_that_changes_is_not_written() {
        let updated = "2026-01-01T00:00:00.000Z";
        let entries: Vec<Value> = (0..100)
            .map(|index| json!({ "id": format!("faq{index}"), "updatedAt": updated }))
            .collect();
        let changed = vec![
            json!({ "contents": entries, "totalCount": 101, "offset": 0, "limit": 100 }),
            json!({
                "contents": [{ "id": "faq100", "updatedAt": updated }],
                "totalCount": 102,
                "offset": 100,
                "limit": 100,
            }),
        ];
        let duplicate: Vec<Value> = (0..100)
            .map(|index| {
                let id = if index == 1 { 0 } else { index };
                json!({ "id": format!("faq{id}"), "updatedAt": updated })
            })
            .collect();
        for (name, pages, said) in [
            (
                "total-count",
                changed.into_iter().map(|page| page.to_string()).collect(),
                "totalCount 101 -> 102",
            ),
            (
                "duplicate",
                vec![
                    json!({
                        "contents": duplicate,
                        "totalCount": 100,
                        "offset": 0,
                        "limit": 100,
                    })
                    .to_string(),
                ],
                "appeared twice",
            ),
        ] {
            let url = faq_canned_site_pages(pages, None);
            let out = scratch_out(&format!("faq-index-{name}"));
            let file = out.join("faq.json");
            let result = site_faq::check(
                &mut connect_to(&url),
                &file,
                &FaqRequest::default(),
                &mut |_| {},
            )
            .map(|checked| checked.report().clone());
            let Err(SiteError::VersionChanged(why)) = result else {
                panic!("{name}: an FAQ index that changed was accepted: {result:?}");
            };
            assert!(why.contains(said), "{name}: {why}");
            assert!(!file.exists(), "{name}");
        }
    }

    /// FAQの項目の一覧の項目に id か `updatedAt` が無い・`totalCount` が数でないときは、形の誤りとして書かない。
    #[test]
    fn an_faq_index_with_a_bad_field_is_not_written() {
        for (name, index, said) in [
            (
                "without-id",
                json!({
                    "contents": [{ "updatedAt": "2026-01-01T00:00:00.000Z" }],
                    "totalCount": 1, "offset": 0, "limit": 100,
                }),
                "has no id or updatedAt",
            ),
            (
                "without-updated-at",
                json!({
                    "contents": [{ "id": "faq0" }],
                    "totalCount": 1, "offset": 0, "limit": 100,
                }),
                "has no id or updatedAt",
            ),
            (
                "total-count-type",
                json!({ "contents": [], "totalCount": "many" }),
                "totalCount has the wrong type",
            ),
        ] {
            let url = faq_canned_site_pages(vec![index.to_string()], None);
            let out = scratch_out(&format!("faq-index-field-{name}"));
            let file = out.join("faq.json");
            let result = site_faq::check(
                &mut connect_to(&url),
                &file,
                &FaqRequest::default(),
                &mut |_| {},
            )
            .map(|checked| checked.report().clone());
            let Err(SiteError::Shape(why)) = result else {
                panic!("{name}: an FAQ index with a bad field was accepted: {result:?}");
            };
            assert!(why.contains(said), "{name}: {why}");
            assert!(!file.exists(), "{name}");
        }
    }

    /// 本文を取っている間に手元の `faq.json` が書き換わっても、書かない（比べは本文の取得の後）。
    /// 本文の要求は、テストが解放するまでモックが答えないゲートで止める。
    #[test]
    fn a_faq_that_changes_while_the_bodies_are_fetched_is_not_written() {
        let fixture = Fixture::new("faq-body-mid", 3, 3);
        let out = scratch_out("faq-body-mid-out");
        let file = out.join("faq.json");
        let stored = read_json(&fixture.dir.join("fetched/faq.json"));
        write_json(&file, &stored);

        // サイトの版Bは、1件の updatedAt と本文を変える。項目の一覧の比べで本文の要求が要る。
        let mut changed_on_site = stored.clone();
        changed_on_site["contents"][0]["updatedAt"] = json!("2026-02-01T00:00:00.000Z");
        changed_on_site["contents"][0]["answer"] = json!("<p>changed on the site</p>");
        let (url, arrived, release) = gated_faq_site(&changed_on_site);
        let mut conn = connect_to(&url);
        let checked = site_faq::check(&mut conn, &file, &FaqRequest::default(), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));

        let before = read_json(&file);
        let mut changed = before.clone();
        changed["contents"][0]["answer"] = json!("<p>changed during the body fetch</p>");
        let path = file.clone();
        let worker = thread::spawn(move || {
            let mut conn = connect_to(&url);
            checked.apply(&mut conn, &mut |_| {})
        });
        arrived
            .recv_timeout(Duration::from_secs(10))
            .expect("the body request arrived");
        write_json(&path, &changed);
        release.send(()).expect("release the body request");

        let result = worker.join().expect("the fetch finished");
        let Err(SiteError::Stored(why)) = result else {
            panic!("a faq.json changed during the body fetch was accepted: {result:?}");
        };
        assert!(why.contains("changed after the check"), "{why}");
        assert_eq!(
            read_json(&path),
            changed,
            "the changed file was overwritten"
        );
    }
}

mod probe {
    use super::*;

    /// probeはサイトに1度だけ問い、何も書かず、合計とセットを報告する。
    #[test]
    fn a_probe_asks_once_and_writes_nothing() {
        let fixture = Fixture::new("probe", LISTED, FAQ_ENTRIES);
        let site = start(&fixture);
        let out = scratch_dir("probe-out");
        let _ = fs::remove_dir_all(&out);

        let run = probe(&site, &out, Format::All);
        assert_eq!(
            run.result,
            Ok(ProbeReport {
                format: Format::All,
                // 一覧の合計はトークンを含む。
                count: LISTED as i64 + 1,
                sets: vec![("10000".to_string(), "テスト".to_string())],
                stored: None,
            }),
            "{}",
            run.text
        );
        assert!(!out.exists(), "probe created {}", out.display());
        let stats = site.stats();
        assert_eq!(stats["total"], 1, "one request: {stats}");

        // ローテーションの数はもう1件の単独の要求から来る。
        // 見本は偶数番目がローテーション（11枚のうち6枚）で、その詳細が指すトークンが1枚増える（公式と同じく、ローテーションの一覧はトークンを含む）。
        let run = probe(&site, &out, Format::Rotation);
        let report = run.result.as_ref().unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(report.count, LISTED.div_ceil(2) as i64 + 1, "{}", run.text);
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["cardList"], 2, "{stats}");

        // 保存してある一覧と比べる。同じ版なので、数もセットも同じ。
        let stored = scratch_out("probe-stored");
        completed(&fetch_cards(&site, &stored, |_| {}));
        let run = probe(&site, &stored, Format::All);
        let report = run.result.as_ref().unwrap_or_else(|err| panic!("{err}"));
        let comparison = report
            .stored
            .as_ref()
            .expect("compared with the stored list");
        assert_eq!(comparison.count, Some(LISTED + 1));
        assert_eq!(comparison.format.as_deref(), Some("all"));
        assert!(comparison.added_sets.is_empty() && comparison.removed_sets.is_empty());
        assert!(comparison.renamed_sets.is_empty());

        // 失敗したprobeも何も書かない。
        site.set_rule(everywhere(Fault::Error { status: 503 }));
        let run = probe(&site, &out, Format::All);
        assert!(stopped(&run, is_request).contains("the probe request failed"));
        assert!(!out.exists(), "a failed probe wrote {}", out.display());
    }

    /// 様子見のページの欄が欠ければ、形の誤りとして何も書かない。
    #[test]
    fn a_probe_with_a_missing_field_stops() {
        let page = json!({
            "data_headers": { "result_code": 1 },
            "data": {
                "card_details": {},
                "sort_card_id_list": [],
                "cards": {},
                "specific_effect_card_info": {},
                "skill_replace_text_names": {},
            },
        })
        .to_string();
        let url = canned_site(vec![("/web/CardList/cardList", vec![page])]);
        let out = scratch_dir("probe-shape-out");
        let _ = fs::remove_dir_all(&out);
        let result = site_cards::probe(
            &mut connect_to(&url),
            Format::All,
            DataLang::Ja,
            Some(&out),
            &mut |_| {},
        );
        let Err(SiteError::Shape(why)) = result else {
            panic!("a probe page without count was accepted: {result:?}");
        };
        assert!(why.contains("count is missing"), "{why}");
        assert!(!out.exists(), "probe wrote {}", out.display());
    }

    /// 保存してある一覧が別の形式なら、probe は枚数と形式だけを返し、セットの差を取らない。
    #[test]
    fn a_probe_compares_only_with_a_list_of_the_same_format() {
        let fixture = Fixture::new("probe-format", LISTED, 1);
        let site = start(&fixture);
        let stored = scratch_out("probe-format-out");
        completed(&fetch_cards(&site, &stored, |request| {
            request.format = Format::Rotation;
        }));

        let run = probe(&site, &stored, Format::All);
        let report = run.result.as_ref().unwrap_or_else(|err| panic!("{err}"));
        let comparison = report.stored.as_ref().expect("the stored list is read");
        assert!(!comparison.same_format);
        assert_eq!(comparison.format.as_deref(), Some("rotation"));
        assert_eq!(comparison.count, Some(LISTED.div_ceil(2) + 1));
        assert!(comparison.added_sets.is_empty());
        assert!(comparison.removed_sets.is_empty());
        assert!(comparison.renamed_sets.is_empty());

        let run = probe(&site, &stored, Format::Rotation);
        let report = run.result.as_ref().unwrap_or_else(|err| panic!("{err}"));
        let comparison = report.stored.as_ref().expect("the stored list is read");
        assert!(comparison.same_format);
        assert_eq!(comparison.format.as_deref(), Some("rotation"));
        assert_eq!(comparison.count, Some(LISTED.div_ceil(2) + 1));
    }

    /// 保存してある一覧があれば、probe は `count` を比べる。
    /// Python の道具の形（トークンを含まない）でも同じ数え方を使い、`count` が無ければ比べず、0は0として比べる。
    /// 読めない一覧は比べない。
    #[test]
    fn a_probe_reports_the_count_of_a_stored_list() {
        let fixture = Fixture::new("probe-count", LISTED, 1);
        let site = start(&fixture);
        let out = scratch_out("probe-count-out");
        completed(&fetch_cards(&site, &out, |_| {}));
        let stored = read_json(&out.join("cards.json"));
        let cards_path = out.join("cards.json");

        // Python の道具の形。`sort_card_id_list` からトークンを落としても count は同じ。
        let mut python = stored.clone();
        python["sort_card_id_list"]
            .as_array_mut()
            .expect("sort_card_id_list")
            .retain(|id| id.as_u64() != Some(TOKEN));
        write_json(&cards_path, &python);
        let run = probe(&site, &out, Format::All);
        let report = completed(&run);
        let comparison = report
            .stored
            .as_ref()
            .expect("compared with the stored list");
        assert_eq!(comparison.count, Some(LISTED + 1));
        assert_eq!(report.count - comparison.count.expect("count") as i64, 0);

        // `count` が無ければ、枚数を比べずにそう出す。
        let mut without_count = stored.clone();
        without_count
            .as_object_mut()
            .expect("cards")
            .remove("count");
        write_json(&cards_path, &without_count);
        let run = probe(&site, &out, Format::All);
        let report = completed(&run);
        assert_eq!(
            report
                .stored
                .as_ref()
                .expect("the stored list is read")
                .count,
            None
        );

        // 0は「unknown」ではなく0として差を出す。
        let mut zero = stored.clone();
        zero["count"] = json!(0);
        write_json(&cards_path, &zero);
        let run = probe(&site, &out, Format::All);
        let report = completed(&run);
        assert_eq!(
            report
                .stored
                .as_ref()
                .expect("the stored list is read")
                .count,
            Some(0)
        );

        // 読めない一覧は、比べる手元が無いのと同じ。probe はサイトの1ページを報告する。
        fs::write(&cards_path, "not json").expect("cards.json");
        let run = probe(&site, &out, Format::All);
        let report = completed(&run);
        assert_eq!(report.count, LISTED as i64 + 1);
        assert!(report.stored.is_none(), "{report:?}");
    }
}

mod connection {
    use super::*;

    /// ループバックでないホストへの接続は、間隔の範囲（0.1〜5秒）の外では作れない。
    /// 接続が無ければ取得の関数は呼べないので、1件も送らない。
    #[test]
    fn a_non_local_site_cannot_use_an_interval_out_of_the_range() {
        let open = |site: Site, millis: u64| {
            Connection::open(
                site,
                &Access {
                    interval: Duration::from_millis(millis),
                    ..Access::default()
                },
            )
        };
        let refused = |result: Result<Connection, SiteError>| match result {
            Err(SiteError::Settings(why)) => why,
            Err(other) => panic!("refused as another kind: {other:?}"),
            Ok(_) => panic!("an interval out of the range was accepted"),
        };
        let remote = || Site::at("https://example.invalid");
        let why = refused(open(remote(), 99));
        assert!(why.contains("example.invalid"), "{why}");
        refused(open(remote(), 0));
        refused(open(remote(), 5_001));
        refused(open(Site::at("http://127.0.0.1:9"), 5_001));
        assert!(open(remote(), 100).is_ok());
        assert!(open(remote(), 5_000).is_ok());
        // 基点がローカルでも、microCMS のAPIが外なら外として扱う。
        refused(open(
            Site::at("http://127.0.0.1:9").with_microcms("https://example.invalid/api/v1"),
            0,
        ));
    }

    /// 混んでいると断られたら（HTTP 429・503）、`Retry-After` の秒数だけ待って試し直す。
    /// 待ちは記録に出す。
    /// 長すぎる待ちを言われたら、その要求を諦める。
    #[test]
    fn a_busy_site_is_retried_after_the_wait_it_asks_for() {
        let fixture = Fixture::new("busy", 3, 1);
        let site = start(&fixture);
        let out = scratch_dir("busy-out");

        // 429は `Retry-After` の1秒だけ実時間で待って試し直す。待ちは記録に出す。
        site.set_rule(only(
            Fault::Busy {
                status: 429,
                retry_after: 1,
            },
            Some("/web/CardList/cardList"),
            None,
            Some(1),
        ));
        let begin = Instant::now();
        let run = probe(&site, &out, Format::All);
        let waited = begin.elapsed();
        assert!(run.result.is_ok(), "{:?}\n{}", run.result, run.text);
        assert!(
            run.text
                .contains("[WAIT] HTTP 429: waiting 1s as the site asked (Retry-After)"),
            "{}",
            run.text
        );
        assert!(waited >= Duration::from_millis(900), "{waited:?}");
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["cardList"], 2, "{stats}");

        // 503も同じ待ちを使う（0秒なので実時間は待たない）。
        site.reset_stats();
        site.set_rule(only(
            Fault::Busy {
                status: 503,
                retry_after: 0,
            },
            Some("/web/CardList/cardList"),
            None,
            Some(1),
        ));
        let run = probe(&site, &out, Format::All);
        assert!(run.result.is_ok(), "{:?}\n{}", run.result, run.text);
        assert!(
            run.text
                .contains("[WAIT] HTTP 503: waiting 0s as the site asked (Retry-After)"),
            "{}",
            run.text
        );
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["cardList"], 2, "{stats}");

        // `Retry-After` の無い429は、ふつうの再試行の待ち（ここでは0）で3回試す。
        site.reset_stats();
        site.set_rule(everywhere(Fault::Error { status: 429 }));
        let run = probe(&site, &out, Format::All);
        stopped(&run, is_request);
        assert!(!run.text.contains("[WAIT]"), "{}", run.text);
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["cardList"], 3, "{stats}");

        // 長すぎる待ち（上限は300秒）は待たずに諦める。
        site.reset_stats();
        site.set_rule(everywhere(Fault::Busy {
            status: 429,
            retry_after: 301,
        }));
        let begin = Instant::now();
        let run = probe(&site, &out, Format::All);
        let why = stopped(&run, is_request);
        assert!(why.contains("longer than 300s"), "{why}");
        assert!(begin.elapsed() < Duration::from_secs(10));
        let stats = site.stats();
        assert_eq!(stats["by_endpoint"]["cardList"], 1, "{stats}");
    }

    #[test]
    fn the_lang_header_is_sent_and_the_user_agent_does_not_name_the_product() {
        let (url, seen) = recording_site();
        for lang in [DataLang::Ja, DataLang::En] {
            assert!(
                site_cards::probe(&mut connect_to(&url), Format::All, lang, None, &mut |_| {})
                    .is_err()
            );
        }
        let head = seen.lock().expect("record").to_ascii_lowercase();
        // user agent はライブラリの既定。
        assert!(head.contains("user-agent: ureq/"), "{head}");
        assert!(!head.contains("cardsim"), "{head}");
        for lang in [DataLang::Ja, DataLang::En] {
            assert!(
                head.contains(&format!("lang: {}\r\n", lang::code(lang))),
                "{head}"
            );
        }
        // 応答は gzip で受ける。
        assert!(head.contains("accept-encoding: gzip"), "{head}");
    }

    /// JSONでない本文（切れずに届いた壊れた本文）も再試行する。
    #[test]
    fn an_answer_that_is_not_json_is_retried() {
        let url = canned_site(vec![(
            "/web/CardList/cardList",
            vec!["<html>busy</html>".to_string(), list_page(1, &[10_021_110])],
        )]);
        let mut text = String::new();
        let result = site_cards::probe(
            &mut connect_to(&url),
            Format::All,
            DataLang::Ja,
            None,
            &mut |line: &str| {
                text.push_str(line);
                text.push('\n');
            },
        );
        assert!(result.is_ok(), "{result:?}\n{text}");
        assert!(text.contains("not JSON"), "{text}");
        assert!(text.contains("retrying (1/2)"), "{text}");
    }

    /// 同じ接続を続けて使っても、要求の間は接続が守る間隔を空ける（関数をまたいでも）。
    #[test]
    fn the_connection_keeps_the_interval_across_calls() {
        let fixture = Fixture::new("interval", 3, 1);
        let site = start(&fixture);
        let out = scratch_dir("interval-out");
        let interval = Duration::from_millis(100);
        let mut conn = Connection::open(
            Site::at(site.url()),
            &Access {
                interval,
                retry_wait: Duration::ZERO,
                proxy: None,
            },
        )
        .unwrap_or_else(|err| panic!("{err}"));
        for format in [Format::All, Format::Rotation, Format::Unlimited] {
            site_cards::probe(&mut conn, format, DataLang::Ja, Some(&out), &mut |_| {})
                .unwrap_or_else(|err| panic!("{err}"));
        }
        let stats = site.stats();
        let times: Vec<u64> = stats["log"]
            .as_array()
            .expect("log")
            .iter()
            .filter_map(|entry| entry["at_ms"].as_u64())
            .collect();
        assert_eq!(times.len(), 3, "{stats}");
        for pair in times.windows(2) {
            // 記録の時刻は要求を受けた時刻。
            // 前の応答の後から間隔を数えるので、差は間隔より短くならない（ミリ秒への切り捨てのぶんだけ余裕を見る）。
            assert!(
                pair[1] - pair[0] + 1 >= interval.as_millis() as u64,
                "{times:?}"
            );
        }
    }
}

mod language {
    use super::*;

    /// 英語版の取得は `*_en` だけを書き、日本語のディレクトリに触れない。IDの違いは `[WARN]` で出す。
    #[test]
    fn an_english_fetch_writes_only_the_english_files() {
        let fixture = Fixture::new("english-only", 3, 1);
        let english_listed = [10_101_110u64, 10_101_120, 10_101_130];
        write_english(&fixture, &english_listed);
        let site = start(&fixture);
        let out = scratch_out("english-only-out");

        // 先に日本語版を取って、ディレクトリの日本語のファイルを作っておく。
        completed(&fetch_cards(&site, &out, |_| {}));
        let japanese = (
            fs::read(out.join("cards.json")).expect("cards.json"),
            fs::read(out.join("glossary.json")).expect("glossary.json"),
            fs::read(out.join("keywords.json")).expect("keywords.json"),
            file_names(&out.join("details")),
        );

        let run = fetch_cards(&site, &out, |request| request.lang = DataLang::En);
        let outcome = completed(&run);
        assert!(outcome.ok(), "{outcome:?}\n{}", run.text);
        assert!(outcome.written);

        let written = read_json(&out.join("cards_en.json"));
        assert_eq!(written["sort_card_id_list"], json!(english_listed));
        assert_eq!(
            written["card_details"][english_listed[0].to_string()]["common"]["name"],
            "English Card 0"
        );
        for (index, id) in english_listed.iter().enumerate() {
            let detail = read_json(&out.join("details_en").join(format!("{id}.json")));
            assert_eq!(
                detail["card_details"][id.to_string()]["common"]["name"],
                format!("English Card {index}")
            );
        }
        assert_eq!(
            read_json(&out.join("glossary_en.json"))["glossary_list"][0]["text"],
            "An English explanation"
        );
        assert_eq!(
            read_json(&out.join("keywords_en.json"))["ability_key_word_list"][0]["text"],
            "An English keyword"
        );

        // 日本語のファイルは書き換えていない。
        assert_eq!(
            (
                fs::read(out.join("cards.json")).expect("cards.json"),
                fs::read(out.join("glossary.json")).expect("glossary.json"),
                fs::read(out.join("keywords.json")).expect("keywords.json"),
                file_names(&out.join("details")),
            ),
            japanese
        );
        assert!(
            !out.join("history").exists(),
            "the English fetch wrote the Japanese history"
        );

        // 英語のIDと日本語のIDの違いは `[WARN]` で出る（失敗にはしない）。
        let warnings: Vec<&str> = run
            .text
            .lines()
            .filter(|line| line.starts_with("[WARN]") && line.contains("card IDs"))
            .collect();
        assert_eq!(warnings.len(), 1, "{}", run.text);
        assert!(warnings[0].contains("3 English"), "{}", warnings[0]);
        assert!(warnings[0].contains("4 Japanese"), "{}", warnings[0]);
        assert!(
            warnings[0].contains(&english_listed[0].to_string()),
            "{}",
            warnings[0]
        );
    }

    /// 英語の前の版は `history_en/` に残す。日本語の `history/` には触れない。
    #[test]
    fn an_english_update_keeps_the_previous_files_in_history_en() {
        let a = Fixture::new("english-history-a", 3, 1);
        let b = Fixture::new("english-history-b", 3, 1);
        let listed = [10_101_110u64, 10_101_120];
        write_english(&a, &listed);
        write_english(&b, &listed);
        // 版Bの英語のディレクトリのカード名と用語集を変える。
        let raw = b.dir.join("fetched");
        let mut cards = read_json(&raw.join("cards_en.json"));
        cards["card_details"][listed[0].to_string()]["common"]["name"] = json!("Renamed Card");
        write_json(&raw.join("cards_en.json"), &cards);
        let path = raw.join("details_en").join(format!("{}.json", listed[0]));
        let mut detail = read_json(&path);
        detail["card_details"][listed[0].to_string()]["common"]["name"] = json!("Renamed Card");
        write_json(&path, &detail);
        let mut glossary = read_json(&raw.join("glossary_en.json"));
        glossary["glossary_list"][0]["text"] = json!("A new explanation");
        write_json(&raw.join("glossary_en.json"), &glossary);

        let site = start_with_b(&a, &b);
        let out = scratch_out("english-history-out");
        completed(&fetch_cards(&site, &out, |request| {
            request.lang = DataLang::En;
        }));
        let before_cards = fs::read(out.join("cards_en.json")).expect("cards_en.json");
        let before_glossary = fs::read(out.join("glossary_en.json")).expect("glossary_en.json");

        site.switch(Side::B, None, None, None).expect("switch");
        let run = fetch_cards(&site, &out, |request| request.lang = DataLang::En);
        let outcome = completed(&run);
        assert!(outcome.ok(), "{outcome:?}\n{}", run.text);

        let archived: Vec<PathBuf> = fs::read_dir(out.join("history_en"))
            .expect("history_en")
            .flatten()
            .map(|entry| entry.path())
            .collect();
        let find = |prefix: &str| {
            let path = archived
                .iter()
                .find(|path| {
                    path.file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with(prefix))
                })
                .unwrap_or_else(|| panic!("no {prefix} in {archived:?}"));
            fs::read(path).expect("the archived file")
        };
        assert_eq!(find("cards_en-"), before_cards);
        assert_eq!(find("glossary_en-"), before_glossary);
        assert!(
            !out.join("history").exists(),
            "the English update wrote the Japanese history"
        );
        assert_eq!(
            read_json(&out.join("cards_en.json"))["card_details"][listed[0].to_string()]["common"]
                ["name"],
            "Renamed Card"
        );
    }

    /// 英語の縮みの説明は、英語の一覧の名前を出す（日本語の `cards.json` を名指ししない）。
    #[test]
    fn an_english_shrink_names_the_english_list() {
        let a = Fixture::new("english-shrink-a", 3, 1);
        let b = Fixture::new("english-shrink-b", 2, 1);
        let listed = [10_101_110u64, 10_101_120, 10_101_130];
        write_english(&a, &listed);
        write_english(&b, &listed[..2]);
        let site = start_with_b(&a, &b);
        let out = scratch_out("english-shrink-out");
        completed(&fetch_cards(&site, &out, |request| {
            request.lang = DataLang::En;
        }));

        site.switch(Side::B, None, None, None).expect("switch");
        let run = fetch_cards(&site, &out, |request| request.lang = DataLang::En);
        let why = stopped(&run, is_shrink);
        assert!(why.contains("fewer cards than cards_en.json"), "{why}");
        assert!(!why.contains("than cards.json"), "{why}");
    }

    /// `cards.json` が無ければ、英語のIDを比べずに1行の `[WARN]` を出す。
    #[test]
    fn an_english_fetch_without_a_japanese_list_warns_once() {
        let fixture = Fixture::new("english-no-japanese", 3, 1);
        write_english(&fixture, &[10_101_110]);
        let site = start(&fixture);
        let out = scratch_out("english-no-japanese-out");
        let run = fetch_cards(&site, &out, |request| request.lang = DataLang::En);
        completed(&run);
        let warnings: Vec<&str> = run
            .text
            .lines()
            .filter(|line| line.starts_with("[WARN]") && line.contains("no cards.json"))
            .collect();
        assert_eq!(warnings.len(), 1, "{}", run.text);
    }

    /// 英語版の画像は取らない。要求は書く前に断る。
    #[test]
    fn an_english_fetch_does_not_take_the_images() {
        let fixture = Fixture::new("english-images", 3, 1);
        write_english(&fixture, &[10_101_110]);
        let site = start(&fixture);
        let out = scratch_out("english-images-out");
        let run = fetch_cards(&site, &out, |request| {
            request.lang = DataLang::En;
            request.images = true;
        });
        let why = stopped(&run, is_settings);
        assert!(why.contains("does not take the card images"), "{why}");
        assert!(!out.join("images").exists());
        assert!(!out.join("cards_en.json").exists());
    }

    /// 応答が要求した言語でなければ、何も書かずに止まる。
    /// 英語を頼んで日本語で答えるサイト、日本語を頼んで英語で答えるサイト、英語の一覧に日本語の詳細が混ざるサイト。
    #[test]
    fn a_fetch_stops_when_the_answer_is_not_in_the_requested_language() {
        let fixture = Fixture::new("english-japanese-answer", 3, 1);
        let site = start(&fixture);
        let out = scratch_out("english-japanese-answer-out");
        let run = fetch_cards(&site, &out, |request| request.lang = DataLang::En);
        let why = stopped(&run, is_language);
        assert!(why.contains("not in English"), "{why}");
        assert!(why.contains("skill_names"), "{why}");
        assert!(!out.join("cards_en.json").exists());
        assert!(!out.join("details_en").exists());
        assert!(!out.join("cards.json").exists());

        let page = english_list_page(&[10_101_110]);
        let url = canned_site(vec![
            ("/web/System/", vec!["{}".to_string()]),
            ("/web/CardList/cardList", vec![page]),
        ]);
        let out = scratch_out("japanese-english-answer-out");
        let result = update::check(
            &mut connect_to(&url),
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: None,
            },
            &mut |_| {},
        )
        .map(|checked| checked.report());
        let Err(SiteError::Language(why)) = result else {
            panic!("an English answer was accepted as Japanese: {result:?}");
        };
        assert!(why.contains("not in Japanese"), "{why}");
        assert!(why.contains("Skybound Art"), "{why}");
        assert!(!out.join("cards.json").exists());

        let fixture = Fixture::new("english-detail-language", 3, 1);
        let listed = [10_101_110u64];
        write_english(&fixture, &listed);
        let path = fixture
            .dir
            .join("fetched/details_en")
            .join(format!("{}.json", listed[0]));
        let mut detail = read_json(&path);
        detail["tribe_names"]["8"] = json!("土の印");
        write_json(&path, &detail);
        let site = start(&fixture);
        let out = scratch_out("english-detail-language-out");
        let run = fetch_cards(&site, &out, |request| request.lang = DataLang::En);
        let why = stopped(&run, is_language);
        assert!(why.contains("not in English"), "{why}");
        assert!(why.contains("Earth Sigil"), "{why}");
        assert!(!out.join("cards_en.json").exists());
        assert!(!out.join("details_en").exists());
    }
}

mod apply {
    use super::*;

    /// 画像を取る段が失敗しても、先に書いた `faq.json` は残る（画像は最後に取る）。
    #[test]
    fn an_image_failure_keeps_the_faq_that_was_already_written() {
        let fixture = Fixture::new("image-last", 3, 3);
        let site = start(&fixture);
        let out = scratch_out("image-last-out");
        // 画像のディレクトリを作れないようにする（画像の段で失敗させる）。
        fs::write(out.join("images"), "not a directory").expect("images");

        let run = update_with(&site, &out, &everything());
        let why = stopped(&run, is_save);
        assert!(why.contains("images"), "{why}");
        assert!(
            out.join("faq.json").exists(),
            "faq.json was thrown away: {}",
            run.text
        );
        assert_eq!(
            read_json(&out.join("faq.json"))["contents"]
                .as_array()
                .map(Vec::len),
            Some(3)
        );
    }

    /// 一覧が取れなければ確かめは止まり、キーワードと用語集も書かない。
    /// キーワード・用語集はそれぞれ独立していて、取れなかったものは前の版のまま、取れたものは変わっていれば置き換える。
    /// どれをどうしたかは取り込みの結果で分かる。
    #[test]
    fn a_keyword_file_that_cannot_be_fetched_is_kept_and_the_rest_is_applied() {
        let fixture = Fixture::new("terms", 3, 1);
        let site = start(&fixture);
        let out = scratch_out("terms-out");
        let cards_only = UpdateRequest {
            cards: Some(CardsRequest::default()),
            faq: None,
        };

        // 一覧だけが失敗する。確かめが止まり、何も書かない。
        site.set_rule(only(
            Fault::Error { status: 500 },
            Some("/web/CardList/cardList"),
            None,
            None,
        ));
        let run = update_with(&site, &out, &cards_only);
        stopped(&run, is_request);
        assert!(file_names(&out).is_empty(), "{:?}", file_names(&out));

        // 前の版のキーワードを置いておく。
        let previous_keywords = json!({
            "fetched_at": "2026-01-01T00:00:00+00:00",
            "ability_key_word_list": [{ "title": "前のキーワード", "text": "前の説明" }],
        });
        write_json(&out.join("keywords.json"), &previous_keywords);

        // キーワードだけが取れない。キーワードは書かず、用語集と一覧は書く。
        site.set_rule(only(
            Fault::Error { status: 500 },
            Some("/web/System/abilityKeywordList"),
            None,
            None,
        ));
        let checked = check_only(&site, &out, &cards_only);
        let report = checked.report();
        assert_eq!(
            report.keywords,
            Some(TermsChange::NotFetched("HTTP 500".to_string()))
        );
        assert_eq!(report.glossary, Some(TermsChange::New));
        assert!(!report.is_unchanged());
        let outcome = checked
            .apply(&mut connect(&site), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        let terms = outcome.terms.expect("terms");
        assert_eq!(terms.keywords, TermsFile::Kept("HTTP 500".to_string()));
        assert_eq!(terms.glossary, TermsFile::Replaced);
        // 前の版のキーワードが、中身ごとそのまま残る。
        assert_eq!(read_json(&out.join("keywords.json")), previous_keywords);
        assert!(out.join("glossary.json").exists());
        assert!(out.join("cards.json").exists());
        assert_eq!(history_files(&out, "keywords"), 0);

        // 次はキーワードが取れる。用語集は変わっていないので書かない（history/ に増えない）。
        site.set_rule(None);
        let checked = check_only(&site, &out, &cards_only);
        assert_eq!(checked.report().keywords, Some(TermsChange::Changed));
        assert_eq!(checked.report().glossary, Some(TermsChange::Unchanged));
        let outcome = checked
            .apply(&mut connect(&site), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        let terms = outcome.terms.expect("terms");
        assert_eq!(terms.keywords, TermsFile::Replaced);
        assert_eq!(terms.glossary, TermsFile::Unchanged);
        assert_eq!(history_files(&out, "glossary"), 0);
        assert_eq!(history_files(&out, "keywords"), 1);

        // 応答が object でないときも、取れなかったものとして前の版を残す。
        let page = json!({
            "data_headers": { "result_code": 1 },
            "data": {
                "count": 1,
                "card_details": { "10000": card_detail(10_000, "見本", true) },
                "sort_card_id_list": [10_000],
                "cards": {},
                "specific_effect_card_info": {},
                "skill_replace_text_names": {},
                "card_set_names": { "10000": "テスト" },
                "tribe_names": { "8": "土の印" },
                "skill_names": { "41": "奥義", "42": "解放奥義" },
            },
        })
        .to_string();
        let url = canned_site(vec![
            (
                "/web/System/",
                vec![
                    json!({
                        "data_headers": { "result_code": 1 },
                        "data": [],
                    })
                    .to_string(),
                ],
            ),
            ("/web/CardList/cardList", vec![page]),
        ]);
        let out = scratch_out("terms-shape-out");
        let previous_keywords = json!({
            "fetched_at": "2026-01-01T00:00:00+00:00",
            "ability_key_word_list": [{ "title": "前のキーワード", "text": "前の説明" }],
        });
        let previous_glossary = json!({
            "fetched_at": "2026-01-01T00:00:00+00:00",
            "glossary_list": [{ "title": "前の語", "text": "前の説明" }],
        });
        write_json(&out.join("keywords.json"), &previous_keywords);
        write_json(&out.join("glossary.json"), &previous_glossary);
        let checked = update::check(
            &mut connect_to(&url),
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: None,
            },
            &mut |_| {},
        )
        .unwrap_or_else(|err| panic!("{err}"));
        let report = checked.report();
        let reason = "the data is not an object".to_string();
        assert_eq!(
            report.keywords,
            Some(TermsChange::NotFetched(reason.clone()))
        );
        assert_eq!(
            report.glossary,
            Some(TermsChange::NotFetched(reason.clone()))
        );
        let outcome = checked
            .apply(&mut connect_to(&url), &mut |_| {})
            .unwrap_or_else(|err| panic!("{err}"));
        let terms = outcome.terms.expect("terms");
        assert_eq!(terms.keywords, TermsFile::Kept(reason.clone()));
        assert_eq!(terms.glossary, TermsFile::Kept(reason));
        // 前の版が、中身ごとそのまま残る。
        assert_eq!(read_json(&out.join("keywords.json")), previous_keywords);
        assert_eq!(read_json(&out.join("glossary.json")), previous_glossary);
        assert_eq!(history_files(&out, "keywords"), 0);
        assert_eq!(history_files(&out, "glossary"), 0);
    }

    /// 読めない・object でない `keywords.json` は、変化したものとして取り直す。
    #[test]
    fn a_broken_keyword_file_is_replaced() {
        let fixture = Fixture::new("broken-keywords", 3, 1);
        let site = start(&fixture);
        for (name, text) in [
            ("not an object", json!([]).to_string()),
            ("not JSON", "not json".to_string()),
        ] {
            let out = scratch_out(&format!("broken-keywords-{}", name.replace(' ', "-")));
            fs::write(out.join("keywords.json"), &text).expect("keywords.json");
            let run = update_with(
                &site,
                &out,
                &UpdateRequest {
                    cards: Some(CardsRequest::default()),
                    faq: None,
                },
            );
            let outcome = completed(&run);
            assert_eq!(
                outcome.terms.as_ref().expect("terms").keywords,
                TermsFile::Replaced,
                "{name}"
            );
            assert_eq!(
                read_json(&out.join("keywords.json"))["ability_key_word_list"],
                read_json(&fixture.dir.join("fetched/keywords.json"))["ability_key_word_list"],
                "{name}"
            );
        }
    }

    /// 確かめた後、取り込みの前にサイトが変われば、何も書かない。
    #[test]
    fn a_site_that_changes_after_the_check_is_not_written() {
        let a = Fixture::new("late-a", LISTED, FAQ_ENTRIES);
        let b = Fixture::build("late-b", LISTED, FAQ_ENTRIES, next_raw);
        let site = start_with_b(&a, &b);
        let out = scratch_out("late-out");
        completed(&update_with(&site, &out, &everything()));
        let before = snapshot(&out);

        site.switch(Side::B, None, None, None).expect("switch");
        let checked = check_only(&site, &out, &everything());
        assert!(!checked.report().is_unchanged());
        // 取り込みの前にサイトがまた変わった。
        site.switch(Side::A, None, None, None).expect("switch");
        let result = checked.apply(&mut connect(&site), &mut |_| {});
        match result {
            Err(SiteError::VersionChanged(why)) => {
                assert!(why.contains("between the check and the apply"), "{why}");
            }
            other => panic!("not refused as a version change: {other:?}"),
        }
        assert_eq!(snapshot(&out), before, "something was written");
    }

    /// 書き換える前の1ページ目の問い直しが失敗すれば、何も書かない。
    #[test]
    fn a_failed_page_one_recheck_is_not_written() {
        let a = Fixture::new("recheck-a", 3, 1);
        let b = next_version("recheck-b", LISTED, |cards| {
            let common = &mut cards["card_details"]["10021110"]["common"];
            common["cost"] = json!(common["cost"].as_u64().expect("cost") + 1);
        });
        let site = start_with_b(&a, &b);
        let out = scratch_out("recheck-out");
        completed(&fetch_cards(&site, &out, |_| {}));
        site.switch(Side::B, None, None, None).expect("switch");
        let checked = check_only(
            &site,
            &out,
            &UpdateRequest {
                cards: Some(CardsRequest::default()),
                faq: None,
            },
        );
        site.set_rule(only(
            Fault::Error { status: 500 },
            Some("/web/CardList/cardList"),
            Some("offset=0"),
            Some(3),
        ));
        let before = snapshot(&out);
        let result = checked.apply(&mut connect(&site), &mut |_| {});
        let Err(SiteError::Request(why)) = result else {
            panic!("a failed page 1 recheck was accepted: {result:?}");
        };
        assert!(
            why.contains("could not fetch page 1 of the list again"),
            "{why}"
        );
        // 取り込みの前と後で、手元のファイルが変わっていない。
        assert_eq!(snapshot(&out), before);
    }

    /// 取り込みで取った詳細が確かめた一覧と食い違えば、版が変わったと見て何も書かない。
    #[test]
    fn a_detail_that_disagrees_with_the_list_is_not_written() {
        // カードの欄。
        let a = Fixture::new("disagree-a", LISTED, 1);
        let b = Fixture::build("disagree-b", LISTED, 1, next_raw);
        let c = Fixture::build("disagree-c", LISTED, 1, |raw| {
            next_raw(raw);
            let common = &mut raw.cards["card_details"][CHANGED_CARD.to_string()]["common"];
            common["cost"] = json!(common["cost"].as_u64().expect("cost") + 1);
        });
        let out = scratch_out("disagree-out");
        completed(&update_with(&start(&a), &out, &everything()));
        let before = snapshot(&out);
        // 一覧はBのまま、詳細の要求からCを返す。
        let site = start_with_b(&b, &c);
        let checked = check_only(&site, &out, &everything());
        site.switch(Side::B, Some(1), None, Some("card_id="))
            .expect("switch armed");
        let result = checked.apply(&mut connect(&site), &mut |_| {});
        match result {
            Err(SiteError::VersionChanged(why)) => assert!(
                why.contains(&format!("disagrees with the list on card {CHANGED_CARD}")),
                "{why}"
            ),
            other => panic!("not refused as a version change: {other:?}"),
        }
        assert_eq!(snapshot(&out), before, "something was written");

        // 形の欄。
        let a = Fixture::new("form-disagree-a", 3, 1);
        let form = a.listed[0] + 2;
        let b = Fixture::build("form-disagree-b", 3, 1, |raw| {
            raw.cards["specific_effect_card_info"][form.to_string()]["cost"] = json!(1);
        });
        // 版Bの詳細は、形が変わる前のもの（一覧と食い違う）。
        let path = b
            .dir
            .join("fetched/details")
            .join(format!("{}.json", b.listed[0]));
        let mut detail = read_json(&path);
        detail["specific_effect_card_info"] = json!({
            form.to_string(): { "specific_effect_type": 1, "cost": 0, "skill_text": "【カウントダウン_1】" },
        });
        write_json(&path, &detail);
        let site = start_with_b(&a, &b);
        let out = scratch_out("form-disagree-out");
        completed(&fetch_cards(&site, &out, |_| {}));
        let before = snapshot(&out);
        site.switch(Side::B, None, None, None).expect("switch");
        let run = fetch_cards(&site, &out, |request| request.refetch_details = true);
        let why = stopped(&run, is_version_changed);
        assert!(why.contains(&format!("form {form}")), "{why}");
        assert_eq!(snapshot(&out), before, "{}", run.text);
    }
}
