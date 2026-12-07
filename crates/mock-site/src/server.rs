//! 経路の振り分け、`/__mock/*` の操作、再現する失敗。

use std::fs;
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::data::{FaqQuery, MockData, comma_list, parse_category_filter};
use crate::fault::{Fault, FaultRule};
use crate::http::{self, Request, Response};
use crate::sides::{Side, Sides};
use crate::stats::{Recorded, Stats};

pub(crate) struct AppState {
    /// 2つの版と、どちらを返しているか。
    pub sides: Mutex<Sides>,
    pub fault: Mutex<Option<FaultRule>>,
    pub stats: Mutex<Stats>,
    pub verbose: bool,
}

/// 接続ごとにHTTP要求1件を処理して応答を返す。`Connection: close` のみ対応する。
pub(crate) fn handle(
    mut stream: TcpStream,
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the state is moved into the connection thread"
    )]
    state: Arc<AppState>,
) {
    let _ = stream.set_nodelay(true);
    let begin = Instant::now();
    let Ok(Some(request)) = http::read_request(&mut stream) else {
        return;
    };
    let (path, query_raw) = split_target(&request.target);
    let query = Query::parse(query_raw);
    let is_site = !path.starts_with("/__mock/");
    // `Lang: en` なら英語のディレクトリで答える。英語のディレクトリが無ければ `MockData` が日本語で答える。
    let english = request
        .header("Lang")
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("en"));
    let fault = if is_site {
        take_fault(&state, path, query_raw)
    } else {
        None
    };
    // この要求に返すデータの版を決める。
    // 「n件目から」の切り替えは応答を作る前に判定する。
    // 応答を作る前なので、数えた要求自身が新しい側になる。
    let data = match state.sides.lock() {
        Ok(mut sides) => {
            if is_site {
                sides.observe(path, query_raw);
            }
            sides.current()
        }
        Err(_) => return,
    };

    // 数えるのはサイトへの要求だけ。
    // `/__mock/*` はモック自身の管理で、stats の確認を数に混ぜると取得が何回呼んだか分からなくなる。
    // 要求が届いた時点で数える。
    // 応答を書いた後に数えると、取得が応答を読んだ直後の stats に要求が出ないことがあり、遅い失敗の sleep の間も「要求が来た」ことがテストから見えない。
    // 応答を書いた後でしか分からない状態・送ったバイト数・時間・切ったかは後に足す。
    let recorded = if is_site {
        state.stats.lock().ok().map(|mut stats| {
            stats.record(Recorded {
                endpoint: endpoint_label(path),
                path: path.to_string(),
                query: query_raw.to_string(),
                status: 0,
                bytes: 0,
                elapsed_ms: 0,
                truncated: false,
            })
        })
    } else {
        None
    };

    if let Some(Fault::Slow { ms }) = &fault {
        thread::sleep(Duration::from_millis(*ms));
    }

    let (mut status, mut content_type, mut body) = if request.method == "GET" {
        route(&state, &data, &request, path, &query, english)
    } else {
        (405, ct_text(), "GET only".as_bytes().to_vec())
    };

    let mut truncate_to = None;
    let mut retry_after = None;
    if is_site {
        match &fault {
            Some(Fault::Error {
                status: error_status,
            }) => {
                status = *error_status;
                content_type = ct_json();
                body = to_json_bytes(&json!({
                    "error": "mock fault reproduction (error)",
                    "kind": "error",
                    "status": status,
                }));
            }
            Some(Fault::Busy {
                status: busy_status,
                retry_after: seconds,
            }) => {
                status = *busy_status;
                content_type = ct_json();
                body = to_json_bytes(&json!({
                    "error": "mock fault reproduction (busy)",
                    "kind": "busy",
                    "status": status,
                    "retry_after": seconds,
                }));
                retry_after = Some(*seconds);
            }
            Some(Fault::Rename { from, to }) => rename_field(&mut body, &content_type, from, to),
            Some(Fault::Truncate { bytes }) => truncate_to = Some(*bytes),
            _ => {}
        }
    }

    let response = Response {
        status,
        content_type,
        body,
        truncate_to,
        retry_after,
    };
    let written = http::write_response(&mut stream, &response).unwrap_or(0);
    let elapsed_ms = begin.elapsed().as_millis() as u64;
    if let Some(n) = recorded
        && let Ok(mut stats) = state.stats.lock()
    {
        stats.complete(
            n,
            response.status,
            written,
            elapsed_ms,
            response.truncate_to.is_some(),
        );
    }
    if state.verbose {
        println!(
            "{:>3} {} {} ({} bytes, {} ms)",
            response.status, request.method, request.target, written, elapsed_ms
        );
    }
}

fn route(
    state: &AppState,
    data: &MockData,
    request: &Request,
    path: &str,
    query: &Query,
    english: bool,
) -> (u16, String, Vec<u8>) {
    match path {
        "/__mock/stats" => json_answer(&stats_json(state)),
        "/__mock/fault" => control_fault(state, query),
        "/__mock/switch" => control_switch(state, query),
        "/__mock/reset" => {
            if let Ok(mut stats) = state.stats.lock() {
                stats.reset();
            }
            if let Ok(mut sides) = state.sides.lock() {
                sides.clear_pending();
            }
            json_answer(&json!({ "ok": true }))
        }
        "/web/CardList/cardList" => json_answer(&data.card_list(
            query.usize("offset").unwrap_or(0),
            query.u64("battle_format"),
            query.get("include_token") == Some("1"),
            english,
        )),
        "/web/CardList/card" => match query.get("card_id") {
            Some(card_id) => match data.card_detail(card_id, english) {
                Ok(answer) => json_answer(&answer),
                Err(message) => server_error(&message),
            },
            None => (400, ct_text(), "card_id is missing".as_bytes().to_vec()),
        },
        "/web/System/glossaryList" => json_answer(&data.glossary_answer(english)),
        "/web/System/abilityKeywordList" => json_answer(&data.keywords_answer(english)),
        "/ja/usersupport/" | "/ja/usersupport" => (200, ct_html(), data.faq_html().into_bytes()),
        #[expect(
            clippy::case_sensitive_file_extension_comparisons,
            reason = "the mock matches URL paths, not file names"
        )]
        p if p.starts_with("/assets/js/chunks/microcms.") && p.ends_with(".js") => {
            (200, ct_js(), data.faq_js().into_bytes())
        }
        p if p.starts_with("/uploads/card_image/jpn/card/") => image_answer(data, p),
        p if p.starts_with("/api/v1/faq_") => faq_answer(data, request, query),
        _ => not_found_text(path),
    }
}

fn image_answer(data: &MockData, path: &str) -> (u16, String, Vec<u8>) {
    let name = path
        .strip_prefix("/uploads/card_image/jpn/card/")
        .unwrap_or_default();
    let Some(hash) = name.strip_suffix(".png") else {
        return not_found_text(path);
    };
    if hash.is_empty()
        || hash.len() > 128
        || !hash
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return not_found_text(path);
    }
    match fs::read(data.images_dir.join(format!("{hash}.png"))) {
        Ok(bytes) => (200, "image/png".to_string(), bytes),
        Err(_) => not_found_text(path),
    }
}

fn faq_answer(data: &MockData, request: &Request, query: &Query) -> (u16, String, Vec<u8>) {
    let key_ok = request
        .header("X-MICROCMS-API-KEY")
        .is_some_and(|key| key == data.faq_key());
    if !key_ok {
        return (
            401,
            ct_json(),
            to_json_bytes(&json!({
                "message": "X-MICROCMS-API-KEY is missing or wrong (the mock key is in /assets/js/chunks/microcms.mock.js)"
            })),
        );
    }
    let limit = query.usize("limit").unwrap_or(10).clamp(1, 100);
    let offset = query.usize("offset").unwrap_or(0);
    let faq_query = FaqQuery {
        category: query
            .get("filters")
            .and_then(parse_category_filter)
            .map(str::to_string),
        ids: query.get("ids").map(comma_list),
        fields: query.get("fields").map(comma_list),
    };
    json_answer(&data.faq_page(limit, offset, &faq_query))
}

/// `/__mock/switch?to=a|b[&at=N][&path=…][&query=…]`：次のサイトへの要求からBを返す（`at=1` か `at` 無し）、または一致するN件目から。
/// `to` が無ければ側だけを報告する。
fn control_switch(state: &AppState, query: &Query) -> (u16, String, Vec<u8>) {
    let sides = match state.sides.lock() {
        Ok(mut sides) => {
            let outcome = set_switch_from_query(&mut sides, query);
            let current = sides.to_json();
            (outcome, current)
        }
        Err(_) => (
            Err("failed to lock the version switch".to_string()),
            Value::Null,
        ),
    };
    let (outcome, sides) = sides;
    match outcome {
        Ok(()) => json_answer(&json!({ "ok": true, "sides": sides })),
        Err(message) => (
            400,
            ct_json(),
            to_json_bytes(&json!({ "ok": false, "error": message, "sides": sides })),
        ),
    }
}

fn set_switch_from_query(sides: &mut Sides, query: &Query) -> Result<(), String> {
    let Some(to) = query.get("to") else {
        // 変更の要求は無い。応答は側を報告する。
        return Ok(());
    };
    let Some(to) = Side::parse(to) else {
        return Err(format!("to must be a or b (got: {to})"));
    };
    let at = match query.get("at") {
        None => None,
        Some(raw) => Some(
            raw.parse::<u64>()
                .map_err(|_| format!("cannot read at: {raw} (1 or more)"))?,
        ),
    };
    sides.switch(
        to,
        at,
        query.get("path").map(str::to_string),
        query.get("query").map(str::to_string),
    )
}

fn control_fault(state: &AppState, query: &Query) -> (u16, String, Vec<u8>) {
    let outcome = set_fault_from_query(state, query);
    let fault = current_rule(state).map(|rule| rule.to_json());
    match outcome {
        Ok(()) => json_answer(&json!({ "ok": true, "fault": fault })),
        Err(message) => (
            400,
            ct_json(),
            to_json_bytes(&json!({ "ok": false, "error": message, "fault": fault })),
        ),
    }
}

/// `/__mock/fault?kind=…[&path=…][&query=…][&times=N]`：規則を設定する。`kind=none` で解除する。
fn set_fault_from_query(state: &AppState, query: &Query) -> Result<(), String> {
    let Some(kind) = query.get("kind") else {
        return Ok(());
    };
    let fault = match kind {
        "none" | "clear" | "off" => {
            set_rule(state, None);
            return Ok(());
        }
        "slow" => Fault::Slow {
            ms: query.u64("ms").unwrap_or(2000),
        },
        "error" => Fault::Error {
            status: query.u64("status").unwrap_or(500) as u16,
        },
        "busy" => Fault::Busy {
            status: query.u64("status").unwrap_or(429) as u16,
            retry_after: query.u64("seconds").unwrap_or(1),
        },
        "truncate" => Fault::Truncate {
            bytes: query.usize("bytes").unwrap_or(10),
        },
        "rename" => match (query.get("from"), query.get("to")) {
            (Some(from), Some(to)) if !from.is_empty() && !to.is_empty() => Fault::Rename {
                from: from.to_string(),
                to: to.to_string(),
            },
            _ => return Err("rename needs from and to".to_string()),
        },
        other => return Err(format!("unknown kind: {other}")),
    };
    let times = match query.get("times") {
        None => None,
        Some(raw) => Some(
            raw.parse()
                .map_err(|_| format!("cannot read times: {raw}"))?,
        ),
    };
    let rule = FaultRule {
        fault,
        path: query.get("path").map(str::to_string),
        query: query.get("query").map(str::to_string),
        times,
    };
    set_rule(state, Some(rule));
    Ok(())
}

pub(crate) fn stats_json(state: &AppState) -> Value {
    let fault = current_rule(state);
    let Ok(stats) = state.stats.lock() else {
        return json!({ "error": "failed to lock the request counters" });
    };
    let Ok(sides) = state.sides.lock() else {
        return json!({ "error": "failed to lock the version" });
    };
    let data = sides.current();
    let mut answer = stats.to_json(
        &data.summary(),
        &data.version,
        &data.sources,
        &data.fallbacks,
        fault.as_ref(),
    );
    // 応答に使うデータの版と、切り替えが適用された要求番号を記録する。
    answer["sides"] = sides.to_json();
    answer
}

fn set_rule(state: &AppState, rule: Option<FaultRule>) {
    if let Ok(mut guard) = state.fault.lock() {
        *guard = rule;
    }
}

fn current_rule(state: &AppState) -> Option<FaultRule> {
    state.fault.lock().ok().and_then(|guard| guard.clone())
}

/// この要求に働く失敗（規則が対象にしている場合）。
/// `times` のある規則は一致するたびに減り、使い切ると捨てられる。
/// `times=1` はちょうど1件だけ失敗する。
fn take_fault(state: &AppState, path: &str, query: &str) -> Option<Fault> {
    let mut guard = state.fault.lock().ok()?;
    let current = guard.clone()?;
    if !current.matches(path, query) {
        return None;
    }
    let next = current.after_one();
    *guard = (!next.is_used_up()).then_some(next);
    Some(current.fault)
}

/// JSONの応答の `data.<from>`（または最上位の `<from>`）の名前を変える。
/// 取得ツールが参照するフィールド名の変更を再現する。
/// JSON以外の応答は変更しない。
fn rename_field(body: &mut Vec<u8>, content_type: &str, from: &str, to: &str) {
    if !content_type.starts_with("application/json") {
        return;
    }
    let Ok(mut value) = serde_json::from_slice::<Value>(body) else {
        return;
    };
    let mut changed = false;
    let mut moved = None;
    if let Some(data) = value.get_mut("data").and_then(Value::as_object_mut) {
        moved = data.remove(from);
    }
    if let Some(moved) = moved
        && let Some(data) = value.get_mut("data").and_then(Value::as_object_mut)
    {
        data.insert(to.to_string(), moved);
        changed = true;
    }
    if !changed
        && let Some(object) = value.as_object_mut()
        && let Some(moved) = object.remove(from)
    {
        object.insert(to.to_string(), moved);
        changed = true;
    }
    if changed && let Ok(bytes) = serde_json::to_vec(&value) {
        *body = bytes;
    }
}

fn json_answer(value: &Value) -> (u16, String, Vec<u8>) {
    (200, ct_json(), to_json_bytes(value))
}

fn to_json_bytes(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value)
        .unwrap_or_else(|err| format!("{{\"error\":\"cannot make JSON: {err}\"}}").into_bytes())
}

fn server_error(message: &str) -> (u16, String, Vec<u8>) {
    (500, ct_json(), to_json_bytes(&json!({ "error": message })))
}

fn not_found_text(path: &str) -> (u16, String, Vec<u8>) {
    (
        404,
        ct_text(),
        format!("unknown path on the mock: {path}").into_bytes(),
    )
}

fn ct_json() -> String {
    "application/json; charset=utf-8".to_string()
}

fn ct_text() -> String {
    "text/plain; charset=utf-8".to_string()
}

fn ct_html() -> String {
    "text/html; charset=utf-8".to_string()
}

fn ct_js() -> String {
    "application/javascript; charset=utf-8".to_string()
}

pub(crate) fn endpoint_label(path: &str) -> &'static str {
    match path {
        "/web/CardList/cardList" => "cardList",
        "/web/CardList/card" => "card",
        "/web/System/glossaryList" => "glossary",
        "/web/System/abilityKeywordList" => "keywords",
        "/__mock/stats" => "stats",
        "/__mock/fault" => "fault",
        "/__mock/reset" => "reset",
        p if p.starts_with("/uploads/card_image/") => "image",
        p if p.starts_with("/ja/usersupport") => "faqPage",
        p if p.starts_with("/assets/js/chunks/microcms.") => "faqJs",
        p if p.starts_with("/api/v1/faq_") => "faq",
        _ => "other",
    }
}

fn split_target(target: &str) -> (&str, &str) {
    match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target, ""),
    }
}

/// クエリ文字列をキーと値に分割する。
pub(crate) struct Query {
    pairs: Vec<(String, String)>,
}

impl Query {
    pub(crate) fn parse(raw: &str) -> Query {
        let pairs = raw
            .split('&')
            .filter(|part| !part.is_empty())
            .map(|part| match part.split_once('=') {
                Some((key, value)) => (percent_decode(key), percent_decode(value)),
                None => (percent_decode(part), String::new()),
            })
            .collect();
        Query { pairs }
    }

    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn u64(&self, name: &str) -> Option<u64> {
        self.get(name).and_then(|value| value.parse().ok())
    }

    pub(crate) fn usize(&self, name: &str) -> Option<usize> {
        self.get(name).and_then(|value| value.parse().ok())
    }
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                match (hex_digit(bytes[index + 1]), hex_digit(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        out.push(high * 16 + low);
                        index += 3;
                    }
                    _ => {
                        out.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
