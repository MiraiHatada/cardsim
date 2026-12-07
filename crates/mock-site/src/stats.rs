//! `GET /__mock/stats` が返す要求件数とアクセスログ。

use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;

use serde_json::{Value, json};

use crate::fault::FaultRule;

/// stats の応答が報告する要求1件。
/// 時刻は `since` からのミリ秒（サーバーの開始か最後の reset）。
/// テストが取得の間隔を確かめられる。
pub(crate) struct Recorded {
    pub endpoint: &'static str,
    pub path: String,
    pub query: String,
    pub status: u16,
    pub bytes: usize,
    pub elapsed_ms: u64,
    pub truncated: bool,
}

struct LogEntry {
    /// リセットをまたいで一意な通し番号。完了を当てるキー。
    seq: u64,
    /// リセットからの要求の番号（`/__mock/stats` が出す `n`）。
    n: u64,
    at_ms: u64,
    recorded: Recorded,
}

impl LogEntry {
    fn to_json(&self) -> Value {
        json!({
            "n": self.n,
            "at_ms": self.at_ms,
            "endpoint": self.recorded.endpoint,
            "path": self.recorded.path,
            "query": self.recorded.query,
            "status": self.recorded.status,
            "bytes": self.recorded.bytes,
            "elapsed_ms": self.recorded.elapsed_ms,
            "truncated": self.recorded.truncated,
        })
    }
}

pub(crate) struct Stats {
    since: Instant,
    total: u64,
    by_endpoint: BTreeMap<&'static str, u64>,
    log: VecDeque<LogEntry>,
    dropped: u64,
    log_limit: usize,
    /// 記録した要求の、リセットで戻らない通し番号。
    next_seq: u64,
}

impl Stats {
    pub(crate) fn new(log_limit: usize) -> Stats {
        Stats {
            since: Instant::now(),
            total: 0,
            by_endpoint: BTreeMap::new(),
            log: VecDeque::new(),
            dropped: 0,
            log_limit: log_limit.max(1),
            next_seq: 0,
        }
    }

    /// 要求を1件足し、その項目の通し番号を返す。
    /// 要求が届いた時点で数え、応答を書いた後でしか分からない値を [`Stats::complete`] で書き足す。
    /// 通し番号はリセットで戻らないので、リセット前の要求の完了がリセット後の記録を書き換えない。
    pub(crate) fn record(&mut self, recorded: Recorded) -> u64 {
        self.total += 1;
        self.next_seq += 1;
        *self.by_endpoint.entry(recorded.endpoint).or_insert(0) += 1;
        let n = self.total;
        let seq = self.next_seq;
        self.log.push_back(LogEntry {
            seq,
            n,
            at_ms: self.since.elapsed().as_millis() as u64,
            recorded,
        });
        while self.log.len() > self.log_limit {
            self.log.pop_front();
            self.dropped += 1;
        }
        seq
    }

    /// 通し番号 `seq` の項目に、応答を書いた後で分かった値（状態・送ったバイト数・時間・切ったか）を書き足す。
    /// ログから落ちていれば何もしない。
    pub(crate) fn complete(
        &mut self,
        seq: u64,
        status: u16,
        bytes: usize,
        elapsed_ms: u64,
        truncated: bool,
    ) {
        if let Some(entry) = self.log.iter_mut().find(|entry| entry.seq == seq) {
            entry.recorded.status = status;
            entry.recorded.bytes = bytes;
            entry.recorded.elapsed_ms = elapsed_ms;
            entry.recorded.truncated = truncated;
        }
    }

    pub(crate) fn reset(&mut self) {
        self.since = Instant::now();
        self.total = 0;
        self.by_endpoint.clear();
        self.log.clear();
        self.dropped = 0;
    }

    pub(crate) fn to_json(
        &self,
        data: &Value,
        version: &str,
        sources: &BTreeMap<String, String>,
        fallbacks: &[String],
        fault: Option<&FaultRule>,
    ) -> Value {
        let log: Vec<Value> = self.log.iter().map(LogEntry::to_json).collect();
        json!({
            "version": version,
            "sources": sources,
            "fallbacks": fallbacks,
            "data": data,
            "uptime_ms": self.since.elapsed().as_millis() as u64,
            "total": self.total,
            "by_endpoint": self.by_endpoint,
            "log_limit": self.log_limit,
            "log_dropped": self.dropped,
            "log": log,
            "fault": fault.map(FaultRule::to_json),
        })
    }
}
