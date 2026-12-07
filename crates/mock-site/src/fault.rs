//! モックが再現できる失敗（サイトの変更、遅い応答、エラー、途中で切れる本文）。
//!
//! 失敗は1度設定すると、解除するまで（`kind=none`）後のサイトへの要求すべてに働く。
//! モック自身の `/__mock/*` の操作は影響を受けない。
//!
//! [`FaultRule`] で失敗させる要求を絞り、取得ツールのエラー処理を検査できる。
//! ページ（`query=offset=60`）やカード詳細（`query=card_id=…`）で対象を指定する。
//! `times` は対象要求の失敗回数。
//! `times=1` なら最初の要求だけ失敗させ、再試行は通常どおり処理する。

use serde_json::{Value, json};

/// 再現する失敗。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// 応答を指定ミリ秒だけ遅延させる。
    Slow { ms: u64 },
    /// 通常の応答を指定したHTTPステータスのエラーへ置き換える。
    Error { status: u16 },
    /// 混んでいると断る（既定は429）。`Retry-After` に待つ秒数を付ける。
    Busy { status: u16, retry_after: u64 },
    /// Content-Lengthは本文全体の長さとし、指定バイト数を送信したところで切断する。
    Truncate { bytes: usize },
    /// JSON応答のフィールド名を変更し、サイトのデータ形式の変更を再現する。
    Rename { from: String, to: String },
}

impl Fault {
    /// `slow:<ms>`、`error[:<status>]`、`busy[:<seconds>[:<status>]]`、`truncate[:<bytes>]`、`rename:<from>:<to>`。
    pub fn parse(spec: &str) -> Result<Fault, String> {
        let (kind, rest) = match spec.split_once(':') {
            Some((kind, rest)) => (kind, rest),
            None => (spec, ""),
        };
        match kind {
            "slow" => Ok(Fault::Slow {
                ms: parse_or(rest, 2000, "slow:<milliseconds>")?,
            }),
            "error" => Ok(Fault::Error {
                status: parse_or(rest, 500, "error[:<HTTP status>]")?,
            }),
            "busy" => {
                let (seconds, status) = rest.split_once(':').unwrap_or((rest, ""));
                Ok(Fault::Busy {
                    retry_after: parse_or(seconds, 1, "busy[:<seconds>[:<HTTP status>]]")?,
                    status: parse_or(status, 429, "busy[:<seconds>[:<HTTP status>]]")?,
                })
            }
            "truncate" => Ok(Fault::Truncate {
                bytes: parse_or(rest, 10, "truncate[:<bytes>]")?,
            }),
            "rename" => {
                let (from, to) = rest
                    .split_once(':')
                    .ok_or("rename must be rename:<from>:<to>")?;
                if from.is_empty() || to.is_empty() {
                    return Err("rename has an empty field name".to_string());
                }
                Ok(Fault::Rename {
                    from: from.to_string(),
                    to: to.to_string(),
                })
            }
            other => Err(format!(
                "unknown fault kind {other} (slow / error / busy / truncate / rename)"
            )),
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Fault::Slow { ms } => json!({ "kind": "slow", "ms": ms }),
            Fault::Error { status } => json!({ "kind": "error", "status": status }),
            Fault::Busy {
                status,
                retry_after,
            } => json!({ "kind": "busy", "status": status, "retry_after": retry_after }),
            Fault::Truncate { bytes } => json!({ "kind": "truncate", "bytes": bytes }),
            Fault::Rename { from, to } => {
                json!({ "kind": "rename", "from": from, "to": to })
            }
        }
    }
}

/// 失敗と、それがどこに何回働くか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaultRule {
    /// 再現するもの。
    pub fault: Fault,
    /// パスがこれを含む要求だけ（`/web/CardList/cardList`）。
    pub path: Option<String>,
    /// 生のクエリがこれを含む要求だけ（`offset=60`、`card_id=10461210`）。
    pub query: Option<String>,
    /// 一致する要求が後いくつ失敗するか。`None` はすべて。一致ごとに数える。
    pub times: Option<usize>,
}

impl FaultRule {
    /// 解除するまで、サイトへの要求すべて。
    pub fn everywhere(fault: Fault) -> FaultRule {
        FaultRule {
            fault,
            path: None,
            query: None,
            times: None,
        }
    }

    /// この要求が規則の対象か。
    pub fn matches(&self, path: &str, query: &str) -> bool {
        matches_filter(path, query, self.path.as_deref(), self.query.as_deref())
    }

    /// 一致する要求1つの後の規則。`times` を1つ減らす。0は使い切ったことを表す。
    #[must_use]
    pub fn after_one(&self) -> FaultRule {
        let mut next = self.clone();
        if let Some(times) = next.times.as_mut() {
            *times = times.saturating_sub(1);
        }
        next
    }

    pub fn is_used_up(&self) -> bool {
        self.times == Some(0)
    }

    /// `{"kind": …, …}` と、設定されていれば `path` / `query` / `times`（`/__mock/fault` の応答と `/__mock/stats` の `fault`）。
    pub fn to_json(&self) -> Value {
        let mut value = self.fault.to_json();
        if let Some(object) = value.as_object_mut() {
            for (key, text) in [("path", &self.path), ("query", &self.query)] {
                if let Some(text) = text {
                    object.insert(key.to_string(), json!(text));
                }
            }
            if let Some(times) = self.times {
                object.insert("times".to_string(), json!(times));
            }
        }
        value
    }
}

fn parse_or<T>(raw: &str, default: T, form: &str) -> Result<T, String>
where
    T: std::str::FromStr,
{
    if raw.is_empty() {
        return Ok(default);
    }
    raw.parse()
        .map_err(|_| format!("cannot read the value of {form}: {raw}"))
}

/// 要求がフィルターの指すものか。
/// `want_path` / `want_query` は部分文字列で、`None` はすべてに一致する。
/// 失敗と版の切り替えはどちらもこの形で規則を絞る。
pub(crate) fn matches_filter(
    path: &str,
    query: &str,
    want_path: Option<&str>,
    want_query: Option<&str>,
) -> bool {
    want_path.is_none_or(|wanted| path.contains(wanted))
        && want_query.is_none_or(|wanted| query.contains(wanted))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Fault, FaultRule};

    #[test]
    fn parses_each_kind() {
        assert_eq!(Fault::parse("slow:250").unwrap(), Fault::Slow { ms: 250 });
        assert_eq!(Fault::parse("slow").unwrap(), Fault::Slow { ms: 2000 });
        assert_eq!(Fault::parse("error").unwrap(), Fault::Error { status: 500 });
        assert_eq!(
            Fault::parse("error:503").unwrap(),
            Fault::Error { status: 503 }
        );
        assert_eq!(
            Fault::parse("truncate:7").unwrap(),
            Fault::Truncate { bytes: 7 }
        );
        assert_eq!(
            Fault::parse("rename:card_details:cardDetails").unwrap(),
            Fault::Rename {
                from: "card_details".to_string(),
                to: "cardDetails".to_string()
            }
        );
        assert!(Fault::parse("explode").is_err());
        assert!(Fault::parse("rename:only_one").is_err());
    }

    #[test]
    fn a_rule_matches_only_the_requests_it_names() {
        let rule = FaultRule {
            fault: Fault::Truncate { bytes: 10 },
            path: Some("/web/CardList/cardList".to_string()),
            query: Some("offset=60".to_string()),
            times: Some(1),
        };
        assert!(rule.matches("/web/CardList/cardList", "offset=60"));
        assert!(!rule.matches("/web/CardList/cardList", "offset=0"));
        assert!(!rule.matches("/web/CardList/card", "offset=60&card_id=1"));
        assert_eq!(rule.after_one().times, Some(0));
        assert!(rule.after_one().is_used_up());
        assert!(!rule.is_used_up());
        let everywhere = FaultRule::everywhere(Fault::Error { status: 500 });
        assert!(everywhere.matches("/anything", ""));
        assert!(!everywhere.is_used_up(), "an unlimited rule never runs out");
    }

    #[test]
    fn the_rule_json_keeps_the_fault_fields_and_adds_the_filters() {
        let plain = FaultRule::everywhere(Fault::Slow { ms: 250 }).to_json();
        assert_eq!(plain, json!({ "kind": "slow", "ms": 250 }));
        let narrow = FaultRule {
            fault: Fault::Error { status: 503 },
            path: Some("/api/v1/faq_".to_string()),
            query: None,
            times: Some(2),
        }
        .to_json();
        assert_eq!(narrow["kind"], "error");
        assert_eq!(narrow["status"], 503);
        assert_eq!(narrow["path"], "/api/v1/faq_");
        assert_eq!(narrow["times"], 2);
        assert!(narrow.get("query").is_none());
    }
}
