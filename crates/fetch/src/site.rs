//! 取得先への接続：取得先、要求の間隔、再試行の待ち、プロキシを [`Connection`] 1つにまとめる。
//!
//! 要求は1件ずつ、前の要求から `interval` を空けて送る。
//! 一時的な失敗は3回まで試し、待ちは `retry_wait` から倍にする。
//! 一時的な失敗は、接続の失敗・切れた本文・HTTPの誤り・JSONでない応答。
//! HTTP 429と503は、`Retry-After`（秒）があればその分を待ってから試し直す。
//! 名乗り（User-Agent）は ureq の既定のまま。

use std::path::Path;
use std::time::Duration;

use crate::endpoints::Site;

/// 要求の間隔の下限。ループバックのホスト（テストのモック）だけはこれより短くできる（0も可）。
pub const INTERVAL_MIN: Duration = Duration::from_millis(100);
/// 要求の間隔の上限。
pub const INTERVAL_MAX: Duration = Duration::from_secs(5);
/// 要求の間隔の既定。
pub const INTERVAL_DEFAULT: Duration = Duration::from_millis(500);
/// 再試行までの待ちの既定。毎回2倍（2秒、次に4秒）。
pub const RETRY_WAIT_DEFAULT: Duration = Duration::from_secs(2);
/// 再試行までの待ちの上限（0〜この値。0はテストのモックに向ける）。
pub const RETRY_WAIT_MAX: Duration = Duration::from_secs(60);

/// 要求を試す回数。
const TRIES: u32 = 3;
/// `Retry-After` に従う待ちの上限。これより長く待てと言われたら、その要求を諦める。
const RETRY_AFTER_MAX: Duration = Duration::from_secs(300);
/// 応答の本文の上限。一覧のページ・詳細・画像・FAQのどれもこれより十分小さい。
const BODY_LIMIT: u64 = 64 * 1024 * 1024;
/// 要求の時間の上限。
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// 進み具合と警告の1行を受け取るもの。コマンドは標準出力へ、画面は自分の欄へ流す。
pub type Log<'a> = &'a mut dyn FnMut(&str);

/// 取得が止まった理由。
/// [`SiteError::Save`] 以外では、止めた関数は何も書いていない。
/// 取り込み `update::UpdateCheck::apply` は、一覧・詳細・FAQの本文を取り終えてから書き、画像は最後に取る。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SiteError {
    /// 接続の設定が使えない（間隔の範囲、プロキシの形）。要求を1件も出していない。
    Settings(String),
    /// 要求が通らなかった（試し尽くした、サイトが無いと答えた、待てと言われた時間が長すぎる）。
    Request(String),
    /// 応答が読める形でない（欄の欠け・型の違い・JSのチャンクが無い・数の矛盾）。サイトの形が変わったかもしれない。
    Shape(String),
    /// 読んでいる間にサイトの版が変わった。
    /// 待って確かめ直す。
    /// 見つけ方は、ページの間の食い違い、ページをまたいで同じキーの欄（`card_details`・`specific_effect_card_info` など）の値が違うこと、`cards` の項目が並ぶページの完全な項目に含まれないこと。
    /// 同じカードの2度目、確かめた後の1ページ目の違い、一覧と食い違う詳細、項目の一覧と食い違うFAQの本文も見つける。
    VersionChanged(String),
    /// 応答が要求した言語でない（辞書の印が合わない）。何も書いていない。
    Language(String),
    /// 保存してあるものより短い（縮みを許していない）。
    Shrink(String),
    /// データディレクトリの取得物が読めないか、確かめた後に変わった（確かめと違う `faq.json`）。
    /// 読めないものは、画像だけを取るときの `cards.json`、検索の `faq.json`、`format` の無い `cards.json`、`lang` の無い `faq.json`。
    Stored(String),
    /// データディレクトリに書けなかった。
    Save(String),
}

impl SiteError {
    /// 種類を除いた説明。
    pub fn message(&self) -> &str {
        match self {
            SiteError::Settings(text)
            | SiteError::Request(text)
            | SiteError::Shape(text)
            | SiteError::VersionChanged(text)
            | SiteError::Language(text)
            | SiteError::Shrink(text)
            | SiteError::Stored(text)
            | SiteError::Save(text) => text,
        }
    }
}

impl std::fmt::Display for SiteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for SiteError {}

/// 保存の失敗を [`SiteError::Save`] にする。
pub(crate) fn save_error(path: &Path, err: &std::io::Error) -> SiteError {
    SiteError::Save(format!("cannot write {}: {err}", path.display()))
}

/// 間隔・再試行の待ち・プロキシ。既定は [`INTERVAL_DEFAULT`]・[`RETRY_WAIT_DEFAULT`]・プロキシ無し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Access {
    pub interval: Duration,
    pub retry_wait: Duration,
    /// `http://host:port` などの形。ループバックのホストへは通さない。
    pub proxy: Option<String>,
}

impl Default for Access {
    fn default() -> Self {
        Access {
            interval: INTERVAL_DEFAULT,
            retry_wait: RETRY_WAIT_DEFAULT,
            proxy: None,
        }
    }
}

/// 取得先への接続。
/// 作るときに設定を確かめる。
/// 要求の間隔は接続が守る（最後の要求からの時間）。
/// 取得の関数は `&mut Connection` を受けるので、同じ接続で並べて取ることはできない（並べると待ちが重なって間隔が崩れる）。
pub struct Connection {
    site: Site,
    interval: Duration,
    retry_wait: Duration,
    /// 最後の要求を終えた時刻。
    last_request: Option<std::time::Instant>,
    direct: ureq::Agent,
    proxied: Option<ureq::Agent>,
}

impl Connection {
    /// 間隔は [`INTERVAL_MIN`]〜[`INTERVAL_MAX`]。
    /// 取得先がすべてループバックなら下限より短くてよい。
    /// 再試行の待ちは0〜[`RETRY_WAIT_MAX`]。
    pub fn open(site: Site, access: &Access) -> Result<Connection, SiteError> {
        if access.retry_wait > RETRY_WAIT_MAX {
            return Err(SiteError::Settings(format!(
                "the retry wait {:?} is longer than {:?}",
                access.retry_wait, RETRY_WAIT_MAX
            )));
        }
        if access.interval > INTERVAL_MAX {
            return Err(SiteError::Settings(format!(
                "the interval {:?} is longer than {:?}",
                access.interval, INTERVAL_MAX
            )));
        }
        if access.interval < INTERVAL_MIN
            && let Some(host) = site.hosts().iter().find(|url| !is_loopback_url(url))
        {
            return Err(SiteError::Settings(format!(
                "the interval {:?} is shorter than {:?}, which only a local site may use ({})",
                access.interval,
                INTERVAL_MIN,
                host_of(host)
            )));
        }
        let proxied = match &access.proxy {
            Some(uri) => {
                Some(agent(Some(ureq::Proxy::new(uri).map_err(|err| {
                    SiteError::Settings(format!("bad proxy {uri}: {err}"))
                })?)))
            }
            None => None,
        };
        Ok(Connection {
            site,
            interval: access.interval,
            retry_wait: access.retry_wait,
            last_request: None,
            direct: agent(None),
            proxied,
        })
    }

    pub fn site(&self) -> &Site {
        &self.site
    }

    /// `url` への要求をプロキシに通すか。プロキシがあり、ループバックでないホストのときだけ。
    pub fn uses_proxy(&self, url: &str) -> bool {
        self.proxied.is_some() && !is_loopback_url(url)
    }

    fn once(&self, url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>, Failure> {
        let agent = match &self.proxied {
            Some(proxied) if self.uses_proxy(url) => proxied,
            _ => &self.direct,
        };
        let mut request = agent.get(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut response = request
            .call()
            .map_err(|err| Failure::Transport(err.to_string()))?;
        let status = response.status().as_u16();
        if status >= 400 {
            let retry_after = response
                .headers()
                .get("retry-after")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.trim().parse::<u64>().ok())
                .map(Duration::from_secs);
            return Err(Failure::Status {
                code: status,
                retry_after,
            });
        }
        response
            .body_mut()
            .with_config()
            .limit(BODY_LIMIT)
            .read_to_vec()
            .map_err(|err| Failure::Transport(format!("the body was cut off or unreadable: {err}")))
    }

    /// `url` を取り、`parse` に通す。
    /// `parse` の誤り（JSONでない本文など）も再試行する。
    /// `stop_on_404` なら404は再試行せずに [`Attempt::NotFound`]。
    pub(crate) fn attempt<T>(
        &mut self,
        url: &str,
        headers: &[(&str, &str)],
        stop_on_404: bool,
        log: Log,
        parse: impl Fn(Vec<u8>) -> Result<T, String>,
    ) -> Attempt<T> {
        let mut problem = String::new();
        for attempt in 1..=TRIES {
            if let Some(last) = self.last_request {
                std::thread::sleep(self.interval.saturating_sub(last.elapsed()));
            }
            let answer = self.once(url, headers);
            self.last_request = Some(std::time::Instant::now());
            let mut asked_wait = None;
            match answer {
                Err(Failure::Status { code: 404, .. }) if stop_on_404 => {
                    log(&format!("[404] Not found: {url}"));
                    return Attempt::NotFound;
                }
                Err(Failure::Status { code, retry_after }) => {
                    problem = format!("HTTP {code}");
                    if matches!(code, 429 | 503) {
                        asked_wait = retry_after;
                    }
                }
                Err(Failure::Transport(why)) => problem = why,
                Ok(body) => match parse(body) {
                    Ok(value) => return Attempt::Ok(value),
                    Err(why) => problem = why,
                },
            }
            if attempt == TRIES {
                break;
            }
            let wait = match asked_wait {
                Some(wait) if wait > RETRY_AFTER_MAX => {
                    problem = format!(
                        "{problem} (the site asked to wait {}s, longer than {}s)",
                        wait.as_secs(),
                        RETRY_AFTER_MAX.as_secs()
                    );
                    break;
                }
                Some(wait) => {
                    log(&format!(
                        "[WAIT] {problem}: waiting {}s as the site asked (Retry-After): {url}",
                        wait.as_secs()
                    ));
                    wait
                }
                None => self
                    .retry_wait
                    .saturating_mul(2u32.saturating_pow(attempt - 1)),
            };
            log(&format!(
                "[ERR] {problem}: retrying ({attempt}/{}): {url}",
                TRIES - 1
            ));
            std::thread::sleep(wait);
        }
        log(&format!(
            "[ERR] {problem}: request failed after {TRIES} tries: {url}"
        ));
        Attempt::Failed(problem)
    }
}

/// 要求の結果。
#[derive(Debug)]
pub(crate) enum Attempt<T> {
    Ok(T),
    /// HTTP 404（`stop_on_404` のときだけ）。再試行しない。
    NotFound,
    /// 試し尽くした（または待てと言われた時間が長すぎる）。最後の問題の説明。
    Failed(String),
}

enum Failure {
    Status {
        code: u16,
        retry_after: Option<Duration>,
    },
    Transport(String),
}

/// 本文をJSONとして読む。読めなければ再試行の理由の文。
pub(crate) fn parse_json(body: &[u8]) -> Result<serde_json::Value, String> {
    serde_json::from_slice(body).map_err(|err| format!("not JSON ({err})"))
}

fn agent(proxy: Option<ureq::Proxy>) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        // user agent はライブラリの規定値
        .http_status_as_error(false)
        .timeout_global(Some(REQUEST_TIMEOUT))
        .proxy(proxy)
        .build()
        .into()
}

/// 取得を通すプロキシ。
/// 指定（`--proxy`）が先で、無ければ環境変数 `HTTPS_PROXY`（か `https_proxy`）。
/// 空の値は無いのと同じ。
/// `env` は環境変数を読む関数（テストは固定の表を渡す）。
pub fn choose_proxy(given: Option<String>, env: impl Fn(&str) -> Option<String>) -> Option<String> {
    given
        .into_iter()
        .chain(
            ["HTTPS_PROXY", "https_proxy"]
                .iter()
                .filter_map(|name| env(name)),
        )
        .find(|value| !value.is_empty())
}

/// [`choose_proxy`] をこのプロセスの環境変数で。
pub fn proxy_setting(given: Option<String>) -> Option<String> {
    choose_proxy(given, |name| std::env::var(name).ok())
}

/// URLのホスト。`[::1]` の角括弧は外す。読めなければ空。
fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    if let Some(inner) = host_port.strip_prefix('[') {
        return inner.split(']').next().unwrap_or("");
    }
    host_port.split(':').next().unwrap_or("")
}

/// ループバックのホスト（`localhost`・`127.0.0.1`・`::1`）へのURLか。
fn is_loopback_url(url: &str) -> bool {
    matches!(
        host_of(url).to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1"
    )
}

/// 一時ファイルに書いてから置き換える。
pub(crate) fn atomic_write(target: &Path, content: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let temp = target.with_file_name(name);
    std::fs::write(&temp, content)?;
    std::fs::rename(&temp, target)
}

/// JSONを字下げ `indent` 個の空白で書く。キーは名前の順に並べる（serde_jsonの機能の選び方に依らない）。
pub(crate) fn json_bytes(value: &serde_json::Value, indent: usize) -> Vec<u8> {
    use serde::Serialize;
    let sorted = sorted_keys(value);
    let spaces = vec![b' '; indent];
    let formatter = serde_json::ser::PrettyFormatter::with_indent(&spaces);
    let mut out = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    sorted
        .serialize(&mut serializer)
        .expect("a JSON value always serializes");
    out
}

fn sorted_keys(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut out = serde_json::Map::new();
            for key in keys {
                out.insert(key.clone(), sorted_keys(&map[key]));
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(sorted_keys).collect())
        }
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn access(interval: Duration) -> Access {
        Access {
            interval,
            retry_wait: Duration::ZERO,
            proxy: None,
        }
    }

    #[test]
    fn the_host_is_read_from_the_url() {
        assert_eq!(host_of("http://127.0.0.1:8787/web"), "127.0.0.1");
        assert_eq!(host_of("http://[::1]:80/"), "::1");
        assert_eq!(host_of("https://user@example.com"), "example.com");
        assert_eq!(host_of("https://shadowverse-wb.com"), "shadowverse-wb.com");
    }

    #[test]
    fn the_proxy_given_wins_over_the_environment_and_empty_values_are_none() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.to_string())
            }
        };
        let both = env(&[
            ("HTTPS_PROXY", "http://env:1"),
            ("https_proxy", "http://lower:1"),
        ]);
        assert_eq!(
            choose_proxy(Some("http://flag:1".to_string()), both),
            Some("http://flag:1".to_string())
        );
        assert_eq!(choose_proxy(None, both), Some("http://env:1".to_string()));
        assert_eq!(
            choose_proxy(None, env(&[("https_proxy", "http://lower:1")])),
            Some("http://lower:1".to_string())
        );
        assert_eq!(
            choose_proxy(Some(String::new()), env(&[("HTTPS_PROXY", "")])),
            None
        );
        assert_eq!(choose_proxy(None, env(&[])), None);
    }

    #[test]
    fn a_loopback_host_never_goes_through_the_proxy() {
        let proxied = Connection::open(
            Site::official(),
            &Access {
                proxy: Some("http://127.0.0.1:9".to_string()),
                ..Access::default()
            },
        )
        .unwrap_or_else(|err| panic!("{err}"));
        assert!(proxied.uses_proxy("https://shadowverse-wb.com/web"));
        for local in [
            "http://127.0.0.1:8787/web",
            "http://localhost:8787/",
            "http://[::1]:8787/",
        ] {
            assert!(!proxied.uses_proxy(local), "{local}");
        }
        let direct = Connection::open(Site::official(), &Access::default())
            .unwrap_or_else(|err| panic!("{err}"));
        assert!(!direct.uses_proxy("https://shadowverse-wb.com/web"));
        let bad = Connection::open(
            Site::official(),
            &Access {
                proxy: Some("not a proxy".to_string()),
                ..Access::default()
            },
        );
        assert!(matches!(bad, Err(SiteError::Settings(_))));
    }

    #[test]
    fn the_interval_must_be_in_range_and_only_a_local_site_may_go_below_it() {
        let local = Site::at("http://127.0.0.1:1");
        assert!(Connection::open(local.clone(), &access(Duration::ZERO)).is_ok());
        assert!(Connection::open(Site::at("http://localhost:1"), &access(Duration::ZERO)).is_ok());
        assert!(Connection::open(Site::at("http://[::1]:1"), &access(Duration::ZERO)).is_ok());
        // 範囲の両端は通る。
        for ok in [INTERVAL_MIN, INTERVAL_DEFAULT, INTERVAL_MAX] {
            assert!(
                Connection::open(Site::official(), &access(ok)).is_ok(),
                "{ok:?}"
            );
        }
        for (site, interval) in [
            (
                Site::official(),
                INTERVAL_MIN.checked_sub(Duration::from_millis(1)).unwrap(),
            ),
            (Site::official(), Duration::ZERO),
            (Site::official(), INTERVAL_MAX + Duration::from_millis(1)),
            (local.clone(), INTERVAL_MAX + Duration::from_millis(1)),
            // 基点がローカルでも、microCMS のAPIが外なら外として扱う。
            (
                local
                    .clone()
                    .with_microcms("https://example.invalid/api/v1"),
                Duration::ZERO,
            ),
        ] {
            assert!(
                matches!(
                    Connection::open(site.clone(), &access(interval)),
                    Err(SiteError::Settings(_))
                ),
                "{site:?} {interval:?}"
            );
        }
    }

    #[test]
    fn the_retry_wait_must_be_in_range() {
        let with_wait = |site: Site, retry_wait: Duration| {
            Connection::open(
                site,
                &Access {
                    retry_wait,
                    ..Access::default()
                },
            )
        };
        for ok in [Duration::ZERO, RETRY_WAIT_DEFAULT, RETRY_WAIT_MAX] {
            assert!(with_wait(Site::official(), ok).is_ok(), "{ok:?}");
        }
        for site in [Site::official(), Site::at("http://127.0.0.1:1")] {
            assert!(
                matches!(
                    with_wait(site.clone(), RETRY_WAIT_MAX + Duration::from_millis(1)),
                    Err(SiteError::Settings(_))
                ),
                "{site:?}"
            );
        }
    }
}
