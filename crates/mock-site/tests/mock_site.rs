//! モックの返事（公式の形）、数、再現する失敗。

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use cardsim_mock_site::{Fault, FaultRule, MockSite, Options};
use serde_json::{Map, Value, json};

const LISTED: u64 = 35;
const TOKENS: [u64; 3] = [900_000, 900_001, 900_002];

/// 一時ディレクトリの小さな `data/`。
/// 一覧のカード35枚（1枚おきにローテーション）、トークン3つ、代替の形2つ（親 + 2）、画像1枚、用語集、キーワード、FAQ 5件。
struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        // `std::env::temp_dir()` はハーネスが起動するプロセスには書き込めない。
        // cargo は統合テストにワークスペース内の CARGO_TARGET_TMPDIR を渡す。
        let dir = scratch_dir(name);
        let _ = fs::remove_dir_all(&dir);
        let raw = dir.join("fetched");
        for path in [
            &dir,
            &raw,
            &raw.join("details"),
            &raw.join("images"),
            &raw.join("history"),
        ] {
            fs::create_dir_all(path)
                .unwrap_or_else(|err| panic!("cannot create {}: {err}", path.display()));
        }

        let listed: Vec<u64> = (0..LISTED).map(|index| 10_000 + index * 10).collect();
        let mut details = Map::new();
        let mut infos = Map::new();
        for (index, id) in listed.iter().enumerate() {
            let token = TOKENS.get(index).copied();
            let mut related = vec![json!(id)];
            if let Some(token) = token {
                related.push(json!(token));
            }
            infos.insert(
                id.to_string(),
                json!({ "related_card_ids": related, "specific_effect_card_ids": [] }),
            );
            let detail = card_detail(*id, &format!("カード{index}"), index % 2 == 0, false);
            details.insert(id.to_string(), detail);
        }
        for token in TOKENS {
            let detail = card_detail(token, &format!("トークン{token}"), false, true);
            details.insert(token.to_string(), detail);
            infos.insert(
                token.to_string(),
                json!({ "related_card_ids": [token], "specific_effect_card_ids": [] }),
            );
        }
        let mut specific = Map::new();
        for id in [listed[0], listed[1]] {
            let form = id + 2;
            specific.insert(
                form.to_string(),
                json!({ "specific_effect_type": 1, "cost": 0, "skill_text": "【カウントダウン_1】" }),
            );
            infos.insert(
                form.to_string(),
                json!({ "related_card_ids": [], "specific_effect_card_ids": [] }),
            );
        }
        // 詳細は自分と、関連として指すカード（トークン）を含む（公式と同じ）。
        for (id, card) in &details {
            write_detail(&raw, id, card, &details, &infos);
        }

        let cards = json!({
            "fetched_at": "2026-01-01T00:00:00+00:00",
            "format": "all",
            "count": details.len(),
            "card_details": details,
            "sort_card_id_list": listed,
            "cards": infos,
            "skill_names": { "1": "ファンファーレ" },
            "skill_replace_text_names": {},
            "tribe_names": { "0": "-" },
            "card_set_names": { "10000": "テスト" },
            "specific_effect_card_info": specific,
        });
        write_json(&raw.join("cards.json"), &cards);
        write_json(
            &raw.join("glossary.json"),
            &json!({
                "fetched_at": "2026-01-01T00:00:00+00:00",
                "glossary_list": [
                    { "title": "現在の語", "text": "今の説明" },
                    { "title": "フォロワー", "text": "見本の説明" },
                ],
            }),
        );
        write_json(
            &raw.join("keywords.json"),
            &json!({
                "fetched_at": "2026-01-01T00:00:00+00:00",
                "ability_key_word_list": [
                    { "title": "ファンファーレ", "text": "見本のキーワードの説明" },
                ],
            }),
        );
        write_json(
            &raw.join("faq.json"),
            &json!({
                "fetched_at": "2026-01-01T000000Z",
                "lang": "ja",
                "contents": faq_entries(),
            }),
        );
        write_json(
            &raw.join("history")
                .join("glossary-2026-01-01T000000.000000_0000.json"),
            &json!({ "glossary_list": [{ "title": "古い語", "text": "昔の説明" }] }),
        );

        let png = b"\x89PNG\r\n\x1a\ncardsim mock".to_vec();
        fs::write(raw.join("images").join("abc123.png"), &png).expect("image");
        fs::write(raw.join("images").join("tokenhash.png"), &png).expect("image");

        Fixture { dir }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn card_detail(id: u64, name: &str, rotation: bool, token: bool) -> Value {
    json!({
        "common": {
            "card_id": id,
            "name": name,
            "name_ruby": name,
            "base_card_id": id,
            "card_resource_id": id * 10,
            "atk": id % 7,
            "life": id % 5,
            "flavour_text": "",
            "skill_text": "",
            "card_set_id": 10000,
            "type": 1,
            "class": 2,
            "tribes": [0],
            "cost": (id / 10) % 10,
            "rarity": 1,
            "cv": "",
            "illustrator": "",
            "questions": [],
            "is_token": token,
            "is_include_rotation": rotation,
            "deck_enabled_num": 3,
            "card_image_hash": "abc123",
            "card_banner_image_hash": "abc123",
            "original_card_id": null,
            "is_starter_ability_changed": false
        },
        "evo": [],
        "style_card_list": []
    })
}

fn faq_entries() -> Vec<Value> {
    let mut entries = Vec::new();
    for index in 0..5 {
        let category = if index < 3 { "faq" } else { "about_gameplay" };
        entries.push(json!({
            "id": format!("faq{index}"),
            "createdAt": "2026-01-01T00:00:00.000Z",
            "updatedAt": "2026-01-01T00:00:00.000Z",
            "publishedAt": "2026-01-01T00:00:00.000Z",
            "revisedAt": "2026-01-01T00:00:00.000Z",
            "question": format!("質問{index}"),
            "answer": format!("<p>回答{index}</p>"),
            "categories": [category],
            "isChecking": false,
        }));
    }
    entries
}

fn scratch_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mock-site-{}-{name}", std::process::id()))
}

fn write_json(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec_pretty(value).expect("json"))
        .unwrap_or_else(|err| panic!("cannot write {}: {err}", path.display()));
}

/// `details/<id>.json` は詳細の返事の `data`（cards、card_details、…）で、カードだけではない。
/// 詳細は関連として指すカード（トークン）の項目も含む。
fn write_detail(
    raw: &Path,
    id: &str,
    card: &Value,
    details: &Map<String, Value>,
    infos: &Map<String, Value>,
) {
    let mut sub_details = Map::new();
    let mut sub_cards = Map::new();
    sub_details.insert(id.to_string(), card.clone());
    sub_cards.insert(id.to_string(), infos[id].clone());
    for related in infos[id]["related_card_ids"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let key = related.to_string();
        if key == id {
            continue;
        }
        if let Some(card) = details.get(&key) {
            sub_details.insert(key.clone(), card.clone());
            sub_cards.insert(key.clone(), infos[&key].clone());
        }
    }
    write_json(
        &raw.join("details").join(format!("{id}.json")),
        &json!({
            "cards": sub_cards,
            "card_details": sub_details,
            "specific_effect_card_info": {},
            "specific_effect_type_names": {
                "1": "クレスト", "2": "結晶", "3": "アクセラレート", "4": "信仰"
            },
            "use_red_ether": null,
            "get_red_ether": null,
            "tribe_names": { "0": "-" },
        }),
    );
}

fn start(fixture: &Fixture) -> MockSite {
    MockSite::start(Options {
        data_dir: fixture.dir.clone(),
        port: 0,
        ..Options::default()
    })
    .expect("the mock starts")
}

/// `fixture` のデータのコピーに `extra` 枚の一覧のカードと新しいセットの名前を足したもの。
/// 見本に新しいセットのカードを足した次の版。
fn second_version(fixture: &Fixture, name: &str, extra: usize) -> Fixture {
    let dir = scratch_dir(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("fetched").join("details"))
        .unwrap_or_else(|err| panic!("cannot create {}: {err}", dir.display()));
    // ローテーションのカードの詳細は版を持たないので、版Aのものをそのまま使う。
    for entry in fs::read_dir(fixture.dir.join("fetched").join("details")).expect("details") {
        let entry = entry.expect("a detail");
        fs::copy(
            entry.path(),
            dir.join("fetched").join("details").join(entry.file_name()),
        )
        .expect("copy a detail");
    }
    for file in ["glossary.json", "keywords.json", "faq.json"] {
        fs::copy(
            fixture.dir.join("fetched").join(file),
            dir.join("fetched").join(file),
        )
        .unwrap_or_else(|err| panic!("cannot copy to {file}: {err}"));
    }
    let mut cards: Value = serde_json::from_slice(
        &fs::read(fixture.dir.join("fetched").join("cards.json")).expect("cards.json"),
    )
    .expect("cards.json");
    let mut listed: Vec<u64> = cards["sort_card_id_list"]
        .as_array()
        .expect("sort_card_id_list")
        .iter()
        .filter_map(Value::as_u64)
        .collect();
    for index in 0..extra {
        let id = 20_000 + index as u64 * 10;
        let detail = card_detail(id, &format!("次の版のカード{index}"), false, false);
        cards["card_details"][id.to_string()] = detail;
        listed.push(id);
    }
    cards["sort_card_id_list"] = json!(listed);
    cards["count"] = json!(listed.len());
    cards["card_set_names"]["10010"] = json!("新しい弾");
    write_json(&dir.join("fetched").join("cards.json"), &cards);
    Fixture { dir }
}

#[test]
fn the_synthetic_next_version_can_be_switched_in() {
    let fixture = Fixture::new("sides-a");
    let next = second_version(&fixture, "sides-b", 10);
    let mut site = MockSite::start(Options {
        data_dir: fixture.dir.clone(),
        data_dir_b: Some(next.dir.clone()),
        port: 0,
        ..Options::default()
    })
    .expect("the mock starts");
    let port = site.addr().port();
    assert!(site.has_b());

    // Aを先に返す。新しいセットを含まない見本の一覧。
    let a = get(port, "/web/CardList/cardList?offset=0").json();
    assert_eq!(a["data"]["count"], LISTED);
    assert!(a["data"]["card_set_names"].get("10010").is_none());
    assert_eq!(site.stats()["sides"]["active"], "a");

    // `at` を省くと次のサイトへの要求から版Bを返す。
    let switched = get(port, "/__mock/switch?to=b").json();
    assert_eq!(switched["ok"], true);
    assert_eq!(switched["sides"]["active"], "b");
    let b = get(port, "/web/CardList/cardList?offset=0").json();
    assert_eq!(b["data"]["count"], LISTED + 10);
    assert_eq!(b["data"]["card_set_names"]["10010"], "新しい弾");
    let stats = get(port, "/__mock/stats").json();
    assert_eq!(stats["sides"]["active"], "b");
    assert_eq!(stats["sides"]["available"], json!(["a", "b"]));
    assert_eq!(stats["sides"]["switches"][0]["to"], "b");
    assert!(stats["sides"]["since_ms"].as_u64().is_some());
    assert_eq!(stats["sides"]["versions"]["a"]["listed"], LISTED);
    assert_eq!(
        stats["sides"]["versions"]["b"]["listed"],
        LISTED + 10,
        "each version's counts are reported"
    );

    // 「n件目の要求から」。
    // 一覧だけを対象にしたので、2つの元の要求（キーワード、用語集）は数えない。
    get(port, "/__mock/switch?to=a");
    let armed = get(port, "/__mock/switch?to=b&at=2&path=/web/CardList/cardList").json();
    assert_eq!(armed["sides"]["pending"]["at"], 2);
    assert_eq!(armed["sides"]["pending"]["counted"], 0);
    get(port, "/web/System/glossaryList");
    let first = get(port, "/web/CardList/cardList?offset=0").json();
    assert_eq!(
        first["data"]["count"], LISTED,
        "the 1st matching request is A"
    );
    let second = get(port, "/web/CardList/cardList?offset=0").json();
    assert_eq!(
        second["data"]["count"],
        LISTED + 10,
        "from the 2nd matching request it is B"
    );
    let stats = get(port, "/__mock/stats").json();
    assert!(stats["sides"]["pending"].is_null(), "{stats}");
    let last = stats["sides"]["switches"]
        .as_array()
        .expect("switches")
        .last()
        .cloned()
        .expect("a switch");
    assert_eq!(last["to"], "b");
    assert_eq!(last["after_requests"], 2);
    assert_eq!(last["path"], "/web/CardList/cardList");

    // /__mock/reset は待っている切り替えを捨てる（数は最初から）。
    get(port, "/__mock/switch?to=a");
    get(port, "/__mock/switch?to=b&at=5");
    get(port, "/__mock/reset");
    assert_eq!(
        get(port, "/__mock/stats").json()["sides"]["pending"],
        Value::Null
    );
    let after_reset = get(port, "/web/CardList/cardList?offset=0").json();
    assert_eq!(after_reset["data"]["count"], LISTED);

    // `--data-b` なしで版Bを要求すると、モックの起動方法を案内する。
    site.stop();
    let mut site = start(&fixture);
    let port = site.addr().port();
    assert!(!site.has_b());
    let refused = get(port, "/__mock/switch?to=b");
    assert_eq!(refused.status, 400);
    assert!(
        refused.text().contains("--data-b"),
        "直し方を出す: {}",
        refused.text()
    );
    assert_eq!(get(port, "/__mock/switch?to=c").status, 400);
    site.stop();
}

#[test]
fn a_form_with_a_record_is_in_its_parents_page_and_detail_but_not_listed() {
    let fixture = Fixture::new("form-record");
    let raw = fixture.dir.join("fetched");
    // 一覧の先頭にあるローテーションのカードに、レコードを持つ形を足す。
    let form = 10_002_u64;
    let record = card_detail(form, "レコードを持つ形", true, true);
    let mut cards: Value =
        serde_json::from_slice(&fs::read(raw.join("cards.json")).expect("cards.json"))
            .expect("cards.json");
    cards["card_details"][form.to_string()] = record.clone();
    write_json(&raw.join("cards.json"), &cards);
    // 親の詳細にも形のレコードを足し、形の詳細ファイルも用意する。
    let parent = raw.join("details").join("10000.json");
    let mut detail: Value =
        serde_json::from_slice(&fs::read(&parent).expect("the detail")).expect("the detail");
    detail["card_details"][form.to_string()] = record.clone();
    write_json(&parent, &detail);
    write_json(
        &raw.join("details").join(format!("{form}.json")),
        &json!({ "card_details": { form.to_string(): record }, "cards": {} }),
    );
    let mut site = start(&fixture);
    let port = site.addr().port();

    let page = get(port, "/web/CardList/cardList?offset=0").json();
    assert_eq!(
        page["data"]["card_details"][form.to_string()]["common"]["name"],
        "レコードを持つ形"
    );
    for query in [
        "offset=0",
        "offset=30",
        "offset=0&include_token=1",
        "offset=30&include_token=1",
        "offset=0&include_token=1&battle_format=1",
    ] {
        let data = get(port, &format!("/web/CardList/cardList?{query}")).json();
        let listed = data["data"]["sort_card_id_list"]
            .as_array()
            .expect("sort_card_id_list");
        assert!(!listed.contains(&json!(form)), "{query}: {listed:?}");
    }
    let answer = get(port, &format!("/web/CardList/card?card_id={form}")).json();
    assert_eq!(answer["data_headers"]["result_code"], 1);
    site.stop();
}

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|err| {
            panic!(
                "JSON でない応答 ({:?}): {err}\n{}",
                self.header("Content-Type"),
                String::from_utf8_lossy(&self.body)
            )
        })
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

fn get(port: u16, target: &str) -> Answer {
    request(port, target, &[])
}

fn get_with_key(port: u16, target: &str, key: &str) -> Answer {
    request(port, target, &[("X-MICROCMS-API-KEY", key)])
}

fn request(port: u16, target: &str, headers: &[(&str, &str)]) -> Answer {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .expect("read timeout");
    let mut head = format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).expect("send");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("receive");
    parse_answer(&raw)
}

fn parse_answer(raw: &[u8]) -> Answer {
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("end of headers");
    let head = std::str::from_utf8(&raw[..split]).expect("UTF-8 headers");
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .expect("status");
    let headers = lines
        .filter_map(|line| {
            line.split_once(':')
                .map(|(name, value)| (name.trim().to_string(), value.trim().to_string()))
        })
        .collect();
    Answer {
        status,
        headers,
        body: raw[split + 4..].to_vec(),
    }
}

fn content_length(answer: &Answer) -> usize {
    answer
        .header("Content-Length")
        .and_then(|value| value.parse().ok())
        .expect("Content-Length")
}

#[test]
fn card_list_pages_and_rotation() {
    let fixture = Fixture::new("card-list");
    let mut site = start(&fixture);
    let port = site.addr().port();

    let answer = get(port, "/web/CardList/cardList?offset=0");
    assert_eq!(answer.status, 200);
    assert_eq!(
        answer.header("Content-Type"),
        Some("application/json; charset=utf-8")
    );
    let body = answer.json();
    assert_eq!(body["data_headers"]["result_code"], 1);
    let data = &body["data"];
    assert_eq!(data["count"], LISTED);
    assert_eq!(data["sort_card_id_list"].as_array().unwrap().len(), 30);
    assert_eq!(data["sort_card_id_list"][0], 10_000);
    assert_eq!(data["card_details"].as_object().unwrap().len(), 30);
    // 一覧のカード30枚 + 最初の2つの代替の形（親 + 2）+ 関連として出るトークン3枚（一部）。
    assert_eq!(data["cards"].as_object().unwrap().len(), 35);
    assert_eq!(
        data["specific_effect_card_info"].as_object().unwrap().len(),
        2
    );
    assert_eq!(data["stats_list"]["atk"]["min"], 0);
    assert_eq!(data["stats_list"]["cost"]["max"], 9);
    assert_eq!(data["tribe_names"]["0"], "-");
    assert_eq!(data["card_set_names"]["10000"], "テスト");
    assert_eq!(data["skill_names"]["1"], "ファンファーレ");
    assert!(data["result_error_code"].is_null());

    let second = get(port, "/web/CardList/cardList?offset=30").json();
    assert_eq!(
        second["data"]["sort_card_id_list"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    // 形（`specific_effect_card_info`）の無いページは、公式と同じく `[]`。
    assert_eq!(second["data"]["specific_effect_card_info"], json!([]));

    let rotation = get(port, "/web/CardList/cardList?offset=0&battle_format=1").json();
    assert_eq!(rotation["data"]["count"], LISTED.div_ceil(2));
    assert_eq!(rotation["data"]["sort_card_id_list"][0], 10_000);
    assert_eq!(rotation["data"]["sort_card_id_list"][1], 10_020);

    let unlimited = get(port, "/web/CardList/cardList?offset=0&battle_format=2").json();
    assert_eq!(unlimited["data"]["count"], LISTED);

    // 空のページの `card_details` は公式と同じく `{}` でなく `[]`。
    let past_end = get(port, "/web/CardList/cardList?offset=999").json();
    assert_eq!(past_end["data"]["count"], LISTED);
    assert!(
        past_end["data"]["sort_card_id_list"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(past_end["data"]["card_details"], json!([]));

    site.stop();
}

/// `include_token=1` の一覧はトークンも並べる。並びは一覧のカードの後ろにidの順。
#[test]
fn the_list_with_tokens_appends_the_tokens() {
    let fixture = Fixture::new("card-list-tokens");
    let mut site = start(&fixture);
    let port = site.addr().port();

    let total = LISTED + TOKENS.len() as u64;
    let last = get(port, "/web/CardList/cardList?offset=30&include_token=1").json();
    assert_eq!(last["data"]["count"], total);
    let ids: Vec<u64> = last["data"]["sort_card_id_list"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_u64)
        .collect();
    let mut expected: Vec<u64> = (30..LISTED).map(|index| 10_000 + index * 10).collect();
    expected.extend(TOKENS);
    assert_eq!(ids, expected);
    for token in TOKENS {
        assert_eq!(
            last["data"]["card_details"][token.to_string()]["common"]["is_token"],
            true
        );
    }
    // ローテーションの一覧は、ローテーションのカードの詳細が関連として含むトークンだけを足す（トークンは `is_include_rotation` を持たない）。
    // 一覧の1枚目と3枚目が指すトークン。
    let rotation = get(
        port,
        "/web/CardList/cardList?offset=0&battle_format=1&include_token=1",
    )
    .json();
    assert_eq!(
        rotation["data"]["count"],
        LISTED.div_ceil(2) + 2,
        "{}",
        rotation["data"]
    );
    for token in [TOKENS[0], TOKENS[2]] {
        assert_eq!(
            rotation["data"]["card_details"][token.to_string()]["common"]["is_token"],
            true
        );
    }
    assert!(
        rotation["data"]["card_details"]
            .get(TOKENS[1].to_string())
            .is_none(),
        "a token only a non-rotation card refers to is not in the rotation list"
    );
    // 付けない一覧はトークンを数えない。
    let plain = get(port, "/web/CardList/cardList?offset=0").json();
    assert_eq!(plain["data"]["count"], LISTED);
    assert_eq!(site.summary()["with_tokens"], total);

    site.stop();
}

/// 関連として出るトークンの `cards` の項目は、そのページの関連に絞った一部になる（並ぶページでは完全）。
#[test]
fn a_related_token_has_a_partial_cards_entry_away_from_its_page() {
    let fixture = Fixture::new("card-list-partial");
    let mut site = start(&fixture);
    let port = site.addr().port();

    // 1ページ目のカードが指すトークンは、このページには並ばないので一部（このページの関連は無し）。
    // `include_token` を付けない一覧でも、本物と同じく関連として出す。
    for path in [
        "/web/CardList/cardList?offset=0",
        "/web/CardList/cardList?offset=0&include_token=1",
    ] {
        let first = get(port, path).json();
        assert_eq!(
            first["data"]["cards"][TOKENS[0].to_string()],
            json!({ "related_card_ids": [], "specific_effect_card_ids": [] }),
            "{path}"
        );
    }
    // トークンが並ぶページでは完全な項目（見本は自分を指す）。
    let last = get(port, "/web/CardList/cardList?offset=30&include_token=1").json();
    assert_eq!(
        last["data"]["cards"][TOKENS[0].to_string()],
        json!({ "related_card_ids": [TOKENS[0]], "specific_effect_card_ids": [] })
    );

    site.stop();
}

/// 一覧に並ばない形（親の `id + 2`）の `cards` の項目は、どのページでも同じ完全な値を返す。
#[test]
fn a_form_has_the_same_cards_entry_on_every_page() {
    let fixture = Fixture::new("form-cards-entry");
    let path = fixture.dir.join("fetched/cards.json");
    let mut cards: Value =
        serde_json::from_slice(&fs::read(&path).expect("cards.json")).expect("cards.json");
    cards["cards"]["10002"] =
        json!({ "related_card_ids": [10_010], "specific_effect_card_ids": [] });
    cards["cards"]["10310"]["specific_effect_card_ids"] = json!([10_002]);
    write_json(&path, &cards);

    let mut site = start(&fixture);
    let port = site.addr().port();

    // 10002は10000の形。
    // 10000のページでは完全な項目、10002を参照する10310のページでも同じ値でなければならない。
    let entry = json!({ "related_card_ids": [10_010], "specific_effect_card_ids": [] });
    let first = get(port, "/web/CardList/cardList?offset=0&include_token=1").json();
    assert_eq!(first["data"]["cards"]["10002"], entry);
    let second = get(port, "/web/CardList/cardList?offset=30&include_token=1").json();
    assert_eq!(
        second["data"]["cards"]["10002"], entry,
        "a page that refers to the form returned a partial entry: {}",
        second["data"]["cards"]
    );

    site.stop();
}

#[test]
fn card_detail_and_the_official_not_found_answer() {
    let fixture = Fixture::new("card-detail");
    let mut site = start(&fixture);
    let port = site.addr().port();

    let found = get(port, "/web/CardList/card?card_id=10000").json();
    assert_eq!(found["data_headers"]["result_code"], 1);
    assert_eq!(
        found["data"]["card_details"]["10000"]["common"]["name"],
        "カード0"
    );
    assert_eq!(
        found["data"]["card_details"]["10000"]["common"]["is_include_rotation"],
        true
    );

    let form = get(port, "/web/CardList/card?card_id=10002").json();
    assert_eq!(form["responseCode"], 1);
    assert_eq!(form["data_headers"]["result_code"], 1000);
    assert!(form.get("data").is_none());

    let unknown = get(port, "/web/CardList/card?card_id=777").json();
    assert_eq!(unknown["data_headers"]["result_code"], 1000);

    let text_id = get(port, "/web/CardList/card?card_id=abc").json();
    assert_eq!(text_id["data_headers"]["result_code"], 1000);

    let missing_query = get(port, "/web/CardList/card");
    assert_eq!(missing_query.status, 400);

    site.stop();
}

#[test]
fn glossary_keywords_and_the_faq_sources() {
    let fixture = Fixture::new("faq");
    let mut site = start(&fixture);
    let port = site.addr().port();

    let glossary = get(port, "/web/System/glossaryList").json();
    assert_eq!(glossary["data_headers"]["result_code"], 1);
    assert_eq!(glossary["data"]["glossary_list"][0]["title"], "現在の語");

    let keywords = get(port, "/web/System/abilityKeywordList").json();
    assert_eq!(
        keywords["data"]["ability_key_word_list"][0]["title"],
        "ファンファーレ"
    );

    let page = get(port, "/ja/usersupport/");
    assert_eq!(page.status, 200);
    assert!(page.text().contains("/assets/js/chunks/microcms."));
    assert_eq!(
        get(port, "/ja/usersupport").status,
        200,
        "スラッシュなしでも返す"
    );

    let js = get(port, "/assets/js/chunks/microcms.mock.js");
    assert_eq!(js.status, 200);
    let js_text = js.text();
    assert!(
        js_text.contains("serviceDomain:'\"mock-cardsim\"'"),
        "{js_text}"
    );
    let key = js_text
        .split_once("apiKey:'\"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(key, _)| key.to_string())
        .expect("key");

    let unauthorized = get(port, "/api/v1/faq_ja?limit=2");
    assert_eq!(unauthorized.status, 401);

    let first = get_with_key(port, "/api/v1/faq_ja?limit=2&offset=0", &key);
    assert_eq!(first.status, 200);
    let body = first.json();
    assert_eq!(body["totalCount"], 5);
    assert_eq!(body["offset"], 0);
    assert_eq!(body["limit"], 2);
    assert_eq!(body["contents"].as_array().unwrap().len(), 2);
    assert_eq!(body["contents"][0]["question"], "質問0");
    assert!(body["contents"][0]["categories"].is_array());
    assert_eq!(body["contents"][0]["isChecking"], false);

    let rest = get_with_key(port, "/api/v1/faq_ja?limit=100&offset=4", &key).json();
    assert_eq!(rest["contents"].as_array().unwrap().len(), 1);

    let filtered = get_with_key(
        port,
        "/api/v1/faq_ja?limit=100&offset=0&filters=categories[contains]about_gameplay",
        &key,
    )
    .json();
    assert_eq!(filtered["totalCount"], 2);

    // `fields` は欄を絞る。
    let index = get_with_key(
        port,
        "/api/v1/faq_ja?limit=100&offset=0&fields=id,updatedAt",
        &key,
    )
    .json();
    assert_eq!(index["totalCount"], 5);
    assert_eq!(
        index["contents"][1],
        json!({ "id": "faq1", "updatedAt": "2026-01-01T00:00:00.000Z" })
    );
    // `ids` は項目を絞る。並びは保存した順のまま。
    let bodies = get_with_key(port, "/api/v1/faq_ja?ids=faq4,faq1&limit=100", &key).json();
    assert_eq!(bodies["totalCount"], 2);
    let ids: Vec<&str> = bodies["contents"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| entry["id"].as_str())
        .collect();
    assert_eq!(ids, ["faq1", "faq4"]);
    assert_eq!(bodies["contents"][0]["question"], "質問1");

    site.stop();
}

#[test]
fn image_answer_and_paths_outside_the_images() {
    let fixture = Fixture::new("image");
    let mut site = start(&fixture);
    let port = site.addr().port();

    let image = get(port, "/uploads/card_image/jpn/card/abc123.png");
    assert_eq!(image.status, 200);
    assert_eq!(image.header("Content-Type"), Some("image/png"));
    assert!(image.body.starts_with(b"\x89PNG"));

    assert_eq!(
        get(port, "/uploads/card_image/jpn/card/nope.png").status,
        404
    );
    assert_eq!(
        get(port, "/uploads/card_image/jpn/card/../cards.png").status,
        404
    );
    assert_eq!(get(port, "/nothing/here").status, 404);

    site.stop();
}

#[test]
fn stats_count_each_endpoint_and_can_be_reset() {
    let fixture = Fixture::new("stats");
    let mut site = start(&fixture);
    let port = site.addr().port();

    get(port, "/web/CardList/cardList?offset=0");
    get(port, "/web/CardList/card?card_id=10000");
    get(port, "/uploads/card_image/jpn/card/abc123.png");
    get(port, "/web/System/glossaryList");
    get(port, "/web/System/abilityKeywordList");
    get(port, "/ja/usersupport/");
    get(port, "/assets/js/chunks/microcms.mock.js");
    get_with_key(port, "/api/v1/faq_ja?limit=1", "cardsimmockkey");

    let stats = site.stats();
    assert_eq!(stats["total"], 8);
    assert_eq!(stats["by_endpoint"]["cardList"], 1);
    assert_eq!(stats["by_endpoint"]["card"], 1);
    assert_eq!(stats["by_endpoint"]["image"], 1);
    assert_eq!(stats["by_endpoint"]["glossary"], 1);
    assert_eq!(stats["by_endpoint"]["keywords"], 1);
    assert_eq!(stats["by_endpoint"]["faqPage"], 1);
    assert_eq!(stats["by_endpoint"]["faqJs"], 1);
    assert_eq!(stats["by_endpoint"]["faq"], 1);
    assert_eq!(stats["version"], "current");
    assert_eq!(stats["fallbacks"], json!([]));
    assert_eq!(stats["data"]["listed"], LISTED);
    assert_eq!(stats["data"]["details"], LISTED + TOKENS.len() as u64);
    let log = stats["log"].as_array().unwrap();
    assert_eq!(log.len(), 8);
    assert_eq!(log[0]["endpoint"], "cardList");
    assert_eq!(log[0]["query"], "offset=0");
    let first_at = log[0]["at_ms"].as_u64().unwrap();
    let last_at = log[7]["at_ms"].as_u64().unwrap();
    assert!(last_at >= first_at, "the recorded time goes backwards");

    site.reset_stats();
    assert_eq!(site.stats()["total"], 0);
    // stats の確認はモック自身の管理で、サイトへのアクセスではない。数えない。
    let http_stats = get(port, "/__mock/stats").json();
    assert_eq!(http_stats["total"], 0);
    assert_eq!(site.stats()["total"], 0);
    assert!(site.stats()["by_endpoint"].get("stats").is_none());

    site.stop();
}

/// リセット前の遅い要求の完了が、リセット後に同じ番号で記録された要求を書き換えない。
#[test]
fn a_slow_request_completed_after_a_reset_does_not_touch_the_new_log() {
    let fixture = Fixture::new("reset-slow");
    let mut site = start(&fixture);
    let port = site.addr().port();

    get(
        port,
        "/__mock/fault?kind=slow&ms=800&path=/web/System/glossaryList",
    );
    let worker = thread::spawn(move || get(port, "/web/System/glossaryList"));
    // 記録は要求が届いた時点なので、ログに現れるまで待つ。
    let deadline = Instant::now() + Duration::from_secs(10);
    while site.stats()["total"].as_u64().unwrap_or(0) == 0 {
        assert!(
            Instant::now() < deadline,
            "the slow request was not recorded"
        );
        thread::sleep(Duration::from_millis(5));
    }
    get(port, "/__mock/fault?kind=none");
    get(port, "/__mock/reset");
    assert_eq!(get(port, "/web/System/glossaryList").status, 200);
    let _ = worker.join().expect("the slow request finished");

    let stats = site.stats();
    assert_eq!(stats["total"], 1, "{stats}");
    let log = stats["log"].as_array().expect("log");
    assert_eq!(log.len(), 1, "{stats}");
    assert_eq!(log[0]["n"], 1);
    assert!(
        log[0]["elapsed_ms"].as_u64().unwrap_or(u64::MAX) < 400,
        "the completed slow request overwrote the new record: {}",
        log[0]
    );
    site.stop();
}

#[test]
fn faults_are_reproduced_on_site_endpoints_only() {
    let fixture = Fixture::new("faults");
    let mut site = start(&fixture);
    let port = site.addr().port();

    // 500。
    let set = get(port, "/__mock/fault?kind=error&status=503").json();
    assert_eq!(set["ok"], true);
    assert_eq!(set["fault"]["status"], 503);
    assert_eq!(get(port, "/web/System/glossaryList").status, 503);
    assert_eq!(get(port, "/web/CardList/cardList?offset=0").status, 503);
    assert_eq!(
        get(port, "/__mock/stats").status,
        200,
        "制御の口は失敗の再現の対象外"
    );
    get(port, "/__mock/fault?kind=none");
    assert_eq!(get(port, "/web/System/glossaryList").status, 200);

    // 混んでいるという断り（429）と、待つ秒数。
    let set = get(port, "/__mock/fault?kind=busy&seconds=7").json();
    assert_eq!(set["fault"]["status"], 429);
    assert_eq!(set["fault"]["retry_after"], 7);
    let busy = get(port, "/web/CardList/cardList?offset=0");
    assert_eq!(busy.status, 429);
    assert!(
        busy.headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("Retry-After") && value == "7"),
        "{:?}",
        busy.headers
    );
    get(port, "/__mock/fault?kind=busy&seconds=2&status=503");
    assert_eq!(get(port, "/web/System/glossaryList").status, 503);
    get(port, "/__mock/fault?kind=none");
    assert_eq!(get(port, "/web/System/glossaryList").status, 200);
    assert_eq!(
        cardsim_mock_site::Fault::parse("busy:3:503"),
        Ok(cardsim_mock_site::Fault::Busy {
            status: 503,
            retry_after: 3
        })
    );

    // Content-Length より短い本文。
    get(port, "/__mock/fault?kind=truncate&bytes=5");
    let cut = get(port, "/web/System/glossaryList");
    assert_eq!(cut.status, 200);
    assert!(
        cut.body.len() < content_length(&cut),
        "{} バイトの本文に {} バイトと宣言",
        cut.body.len(),
        content_length(&cut)
    );
    get(port, "/__mock/fault?kind=none");

    // 名前の変わった欄。
    let set = get(
        port,
        "/__mock/fault?kind=rename&from=count&to=count_renamed",
    )
    .json();
    assert_eq!(set["fault"]["from"], "count");
    let body = get(port, "/web/CardList/cardList?offset=0").json();
    assert!(body["data"].get("count").is_none());
    assert!(body["data"].get("count_renamed").is_some());
    get(port, "/__mock/fault?kind=none");
    assert!(get(port, "/web/CardList/cardList?offset=0").json()["data"]["count"].is_number());

    // 遅い返事。遅延としきい値の差を大きくし、混んでいる機械でも落ちないようにする。
    get(port, "/__mock/fault?kind=slow&ms=1000");
    let started = Instant::now();
    let slow = get(port, "/web/System/glossaryList");
    assert_eq!(slow.status, 200);
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_millis(900),
        "answered without waiting 1000 ms: {waited:?}"
    );
    get(port, "/__mock/fault?kind=none");
    // 失敗が消えていれば、5回とも遅延より十分に短く答える（残っていれば全部が1000ms以上になる）。
    for round in 1..=5 {
        let started = Instant::now();
        assert_eq!(get(port, "/web/System/glossaryList").status, 200);
        let took = started.elapsed();
        assert!(
            took < Duration::from_millis(500),
            "round {round} still waited: {took:?}"
        );
    }

    // 知らない失敗は、今の失敗を変えずに拒否する。
    let bad = get(port, "/__mock/fault?kind=explode");
    assert_eq!(bad.status, 400);
    assert_eq!(site.fault(), None);

    // ライブラリからも失敗を設定できる。
    site.set_fault(Some(Fault::Error { status: 500 }));
    assert_eq!(site.fault(), Some(Fault::Error { status: 500 }));
    assert_eq!(get(port, "/web/System/glossaryList").status, 500);
    site.set_fault(None);
    assert_eq!(get(port, "/web/System/glossaryList").status, 200);

    site.stop();
}

#[test]
fn a_fault_can_be_limited_to_one_path_or_a_few_requests() {
    let fixture = Fixture::new("fault-filters");
    let mut site = start(&fixture);
    let port = site.addr().port();

    // offset=30のページだけ失敗する（「1ページが失敗した」場合）。
    let set = get(port, "/__mock/fault?kind=error&status=503&query=offset=30").json();
    assert_eq!(set["fault"]["query"], "offset=30");
    assert!(set["fault"].get("times").is_none(), "unlimited unless set");
    assert_eq!(get(port, "/web/CardList/cardList?offset=0").status, 200);
    assert_eq!(get(port, "/web/CardList/cardList?offset=30").status, 503);
    assert_eq!(get(port, "/web/CardList/cardList?offset=60").status, 200);
    assert_eq!(get(port, "/web/CardList/cardList?offset=30").status, 503);

    // times=1：次の一致する返事だけ。その後、規則は消える。
    get(
        port,
        "/__mock/fault?kind=truncate&bytes=5&path=/web/System/glossaryList&times=1",
    );
    let cut = get(port, "/web/System/glossaryList");
    assert_eq!(cut.status, 200);
    assert!(cut.body.len() < content_length(&cut));
    assert_eq!(site.rule(), None, "a rule used once is removed");
    let whole = get(port, "/web/System/glossaryList");
    assert_eq!(whole.body.len(), content_length(&whole));

    // times は一致する要求ごとに減り、まとめてではない。
    get(
        port,
        "/__mock/fault?kind=error&status=503&path=/web/CardList/card&times=2",
    );
    assert_eq!(get(port, "/web/CardList/card?card_id=10000").status, 503);
    assert_eq!(get(port, "/web/CardList/card?card_id=10000").status, 503);
    assert_eq!(get(port, "/web/CardList/card?card_id=10000").status, 200);
    assert_eq!(
        get(port, "/web/CardList/cardList?offset=0").status,
        200,
        "path が違う取得は当たらない"
    );

    // ライブラリからも絞った規則を設定できる。
    site.set_rule(Some(FaultRule {
        fault: Fault::Error { status: 500 },
        path: Some("/web/System/abilityKeywordList".to_string()),
        query: None,
        times: None,
    }));
    assert_eq!(get(port, "/web/System/abilityKeywordList").status, 500);
    assert_eq!(get(port, "/web/System/glossaryList").status, 200);
    site.set_rule(None);
    assert_eq!(get(port, "/web/System/abilityKeywordList").status, 200);

    site.stop();
}

#[test]
fn a_version_reads_the_history_and_reports_fallbacks() {
    let fixture = Fixture::new("version");
    let mut site = MockSite::start(Options {
        data_dir: fixture.dir.clone(),
        port: 0,
        version: Some("2026-01-01".to_string()),
        ..Options::default()
    })
    .expect("starts with a version");
    let port = site.addr().port();

    let glossary = get(port, "/web/System/glossaryList").json();
    assert_eq!(glossary["data"]["glossary_list"][0]["title"], "古い語");

    let stats = site.stats();
    assert_eq!(stats["version"], "2026-01-01");
    assert_eq!(stats["fallbacks"], json!(["cards", "keywords", "faq"]));
    assert!(
        stats["sources"]["glossary"]
            .as_str()
            .unwrap()
            .contains("history")
    );

    site.stop();
}

/// ローテーションのカードの詳細が無ければ、どのトークンを出すか決められないので起動しない。
#[test]
fn a_missing_rotation_detail_stops_the_mock() {
    let fixture = Fixture::new("missing-rotation-detail");
    fs::remove_file(fixture.dir.join("fetched/details/10000.json")).expect("detail");
    let error = match MockSite::start(Options {
        data_dir: fixture.dir.clone(),
        port: 0,
        ..Options::default()
    }) {
        Ok(mut site) => {
            site.stop();
            panic!("started without the detail of a rotation card");
        }
        Err(error) => error,
    };
    assert!(format!("{error}").contains("10000"), "{error}");
}

/// ローテーションのカードの詳細がJSONとして読めなければ、起動しない。
#[test]
fn an_unreadable_rotation_detail_stops_the_mock() {
    let fixture = Fixture::new("unreadable-rotation-detail");
    fs::write(
        fixture.dir.join("fetched/details/10000.json"),
        b"{ not json",
    )
    .expect("detail");
    let error = match MockSite::start(Options {
        data_dir: fixture.dir.clone(),
        port: 0,
        ..Options::default()
    }) {
        Ok(mut site) => {
            site.stop();
            panic!("started with an unreadable rotation detail");
        }
        Err(error) => error,
    };
    let text = format!("{error}");
    assert!(text.contains("10000"), "{text}");
    assert!(text.contains("as JSON"), "{text}");
}

/// ローテーションのカードの詳細が `card_details` を持たなければ、起動しない。
#[test]
fn a_rotation_detail_without_card_details_stops_the_mock() {
    let fixture = Fixture::new("rotation-detail-without-card-details");
    write_json(
        &fixture.dir.join("fetched/details/10000.json"),
        &json!({ "cards": {} }),
    );
    let error = match MockSite::start(Options {
        data_dir: fixture.dir.clone(),
        port: 0,
        ..Options::default()
    }) {
        Ok(mut site) => {
            site.stop();
            panic!("started with a rotation detail without card_details");
        }
        Err(error) => error,
    };
    let text = format!("{error}");
    assert!(text.contains("10000"), "{text}");
    assert!(text.contains("has no card_details"), "{text}");
}

#[test]
fn a_missing_data_directory_is_an_error() {
    let dir = scratch_dir("missing");
    let _ = fs::remove_dir_all(&dir);
    let error = match MockSite::start(Options {
        data_dir: dir,
        port: 0,
        ..Options::default()
    }) {
        Ok(mut site) => {
            site.stop();
            panic!("started with missing data");
        }
        Err(error) => error,
    };
    assert!(format!("{error}").contains("data"), "{error}");
}
