//! モックが返せる2つの版（A = `--data`、B = `--data-b`）と、その切り替え。
//! n件目の対象要求から版を切り替え、取得処理の途中でサイトが更新される状況を再現する。
//!
//! 切り替えは `GET /__mock/switch?to=b[&at=N][&path=…][&query=…]` で設定する。
//! - `at` が無ければ次のサイトへの要求がすぐ B になる。
//! - `at=N` なら一致する要求を1から数え、N件目からBになる（`path` / `query` は数える要求を絞る。失敗の規則と同じ）。
//!
//! `/__mock/stats` は有効な側と、それがいつ働いたかを報告する。
//! `/__mock/reset` は待っている切り替えも捨てる（「この取得を最初からやり直す」）。

use std::sync::Arc;
use std::time::Instant;

use serde_json::{Value, json};

use crate::data::MockData;
use crate::fault::matches_filter;

/// 2つの版のどちらを返すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    A,
    B,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Side::A => "a",
            Side::B => "b",
        }
    }

    /// `a` / `b`（`1` / `2` も受け付ける。大文字小文字は問わない）。
    pub fn parse(raw: &str) -> Option<Side> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "a" | "1" => Some(Side::A),
            "b" | "2" => Some(Side::B),
            _ => None,
        }
    }
}

/// 後の要求のために設定した切り替え。
pub(crate) struct Pending {
    pub to: Side,
    /// 一致する `at` 件目の要求から `to` を返す（1オリジン）。
    pub at: u64,
    pub counted: u64,
    pub path: Option<String>,
    pub query: Option<String>,
}

/// 働いた切り替え。`/__mock/stats` が使う。
pub(crate) struct SwitchLog {
    pub to: Side,
    pub at_ms: u64,
    pub unix: u64,
    /// 「一致するn件目の要求から」として設定されたなら `Some(n)`。
    pub after_requests: Option<u64>,
    pub path: Option<String>,
    pub query: Option<String>,
}

pub(crate) struct Sides {
    a: Arc<MockData>,
    b: Option<Arc<MockData>>,
    active: Side,
    started: Instant,
    /// 開始時の Unix 秒（報告の壁時計に使う）。
    start_unix: u64,
    active_since_ms: u64,
    active_since_unix: u64,
    pending: Option<Pending>,
    switches: Vec<SwitchLog>,
}

impl Sides {
    pub(crate) fn new(a: Arc<MockData>, b: Option<Arc<MockData>>) -> Sides {
        let unix = now_unix();
        Sides {
            a,
            b,
            active: Side::A,
            started: Instant::now(),
            start_unix: unix,
            active_since_ms: 0,
            active_since_unix: unix,
            pending: None,
            switches: Vec::new(),
        }
    }

    /// この要求の応答に使うデータの版。
    pub(crate) fn current(&self) -> Arc<MockData> {
        match self.active {
            Side::A => Arc::clone(&self.a),
            Side::B => self
                .b
                .as_ref()
                .map(Arc::clone)
                .unwrap_or_else(|| Arc::clone(&self.a)),
        }
    }

    /// サイトへの要求を1つ数え、その番号が来たら待っている切り替えを適用する。
    pub(crate) fn observe(&mut self, path: &str, query: &str) {
        let Some(pending) = self.pending.as_mut() else {
            return;
        };
        if !matches_filter(
            path,
            query,
            pending.path.as_deref(),
            pending.query.as_deref(),
        ) {
            return;
        }
        pending.counted += 1;
        if pending.counted < pending.at {
            return;
        }
        let pending = self.pending.take().expect("a pending switch was counted");
        self.apply(pending.to, Some(pending.at), pending.path, pending.query);
    }

    /// `to` への切り替えを設定する（`at` が無ければすぐに切り替える）。
    pub(crate) fn switch(
        &mut self,
        to: Side,
        at: Option<u64>,
        path: Option<String>,
        query: Option<String>,
    ) -> Result<(), String> {
        if to == Side::B && self.b.is_none() {
            return Err("B is not loaded (start the mock with --data-b)".to_string());
        }
        match at {
            None => {
                self.apply(to, None, path, query);
                Ok(())
            }
            Some(at) if at >= 1 => {
                self.pending = Some(Pending {
                    to,
                    at,
                    counted: 0,
                    path,
                    query,
                });
                Ok(())
            }
            Some(_) => Err("at must be 1 or more (1 = B from the next request)".to_string()),
        }
    }

    /// 待っている切り替えを捨てる（取得を最初からやり直すとき）。有効な側はそのまま。
    pub(crate) fn clear_pending(&mut self) {
        self.pending = None;
    }

    fn apply(
        &mut self,
        to: Side,
        after_requests: Option<u64>,
        path: Option<String>,
        query: Option<String>,
    ) {
        let at_ms = self.started.elapsed().as_millis() as u64;
        let unix = now_unix();
        self.active = to;
        self.active_since_ms = at_ms;
        self.active_since_unix = unix;
        self.switches.push(SwitchLog {
            to,
            at_ms,
            unix,
            after_requests,
            path,
            query,
        });
    }

    /// `/__mock/stats` と `/__mock/switch` の `sides` のオブジェクト。
    pub(crate) fn to_json(&self) -> Value {
        let versions = {
            let mut versions = json!({ "a": side_summary(&self.a) });
            if let Some(b) = &self.b {
                versions["b"] = side_summary(b);
            }
            versions
        };
        let switches: Vec<Value> = self
            .switches
            .iter()
            .map(|entry| {
                let mut value = json!({
                    "to": entry.to.as_str(),
                    "at_ms": entry.at_ms,
                    "unix": entry.unix,
                });
                if let Some(after) = entry.after_requests {
                    value["after_requests"] = json!(after);
                }
                if let Some(path) = &entry.path {
                    value["path"] = json!(path);
                }
                if let Some(query) = &entry.query {
                    value["query"] = json!(query);
                }
                value
            })
            .collect();
        let pending = self.pending.as_ref().map(|pending| {
            let mut value = json!({
                "to": pending.to.as_str(),
                "at": pending.at,
                "counted": pending.counted,
            });
            if let Some(path) = &pending.path {
                value["path"] = json!(path);
            }
            if let Some(query) = &pending.query {
                value["query"] = json!(query);
            }
            value
        });
        json!({
            "active": self.active.as_str(),
            "active_version": self.current().version,
            "since_ms": self.active_since_ms,
            "since_unix": self.active_since_unix,
            "start_unix": self.start_unix,
            "available": if self.b.is_some() { json!(["a", "b"]) } else { json!(["a"]) },
            "pending": pending,
            "switches": switches,
            "versions": versions,
        })
    }
}

fn side_summary(data: &MockData) -> Value {
    let mut summary = data.summary();
    summary["version"] = json!(data.version);
    summary
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}
