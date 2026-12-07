//! `cargo run -p cardsim-fetch --example fetch-faq -- fetch [--out data/fetched/faq.json] …`
//! `cargo run -p cardsim-fetch --example fetch-faq -- search <語>…`
//!
//! 公式のユーザーサポートのFAQを取り、探す。
//! 中身は `cardsim_fetch::site_faq`。
//! 項目の一覧で確かめて、増えた・変わった本文だけを取り込む（`--check` は確かめるだけ）。
//! 引数を接続（`site::Connection`）と取るもの（`FaqRequest`）に写す。

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Args, Parser, Subcommand};

use cardsim_fetch::endpoints::Site;
use cardsim_fetch::site::{self, Access, Connection, SiteError};
use cardsim_fetch::site_faq::{self, FaqReport, FaqRequest, SearchResult};

#[derive(Debug, Parser)]
#[command(
    name = "fetch-faq",
    about = "Fetch and search the official user-support FAQ",
    long_about = "Fetch and search the official user-support FAQ.\n\nThe FAQ texts are copyrighted by Cygames, Inc.: keep them in an ignored local directory and never redistribute them."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(
        about = "Read the list of entries (id and updatedAt), compare it with faq.json and fetch only the new and updated entries"
    )]
    Fetch(FetchArgs),
    #[command(about = "Print the entries whose question or answer contains every word")]
    Search(SearchArgs),
}

#[derive(Args, Debug)]
struct FetchArgs {
    #[arg(long, value_name = "lang", default_value = "ja", help = "FAQ language")]
    lang: String,
    #[arg(long, value_name = "url", help = format!("Site to read the microCMS config from (default: {}; CARDSIM_SITE_URL also sets it)", Site::official().base()))]
    site_url: Option<String>,
    #[arg(
        long,
        value_name = "url",
        help = "microCMS API base (default: the service the site names, or <site>/api/v1 for a site other than the official one, as the mock serves it; CARDSIM_MICROCMS_URL also sets it)"
    )]
    microcms_base: Option<String>,
    #[arg(
        long,
        value_name = "file",
        help = "Output file (default: fetched/faq.json under the data root)"
    )]
    out: Option<PathBuf>,
    #[arg(long, value_name = "seconds", value_parser = seconds, help = format!("Wait between requests: {}-{} (default: {}; a local site may go down to 0)", site::INTERVAL_MIN.as_secs_f64(), site::INTERVAL_MAX.as_secs_f64(), site::INTERVAL_DEFAULT.as_secs_f64()))]
    delay: Option<Duration>,
    #[arg(long, value_name = "s", value_parser = seconds, help = format!("Wait before a retry, doubled each time (default: {}); HTTP 429/503 follow Retry-After", site::RETRY_WAIT_DEFAULT.as_secs_f64()))]
    retry_wait: Option<Duration>,
    #[arg(
        long,
        help = "Compare the list of entries with faq.json, report the changes and write nothing"
    )]
    check: bool,
    #[arg(long, help = "Replace faq.json even when the new FAQ is shorter")]
    allow_shrink: bool,
    #[arg(
        long,
        value_name = "url",
        help = "Proxy for the requests (default: HTTPS_PROXY; never for a local site)"
    )]
    proxy: Option<String>,
}

#[derive(Args, Debug)]
struct SearchArgs {
    #[arg(
        value_name = "word",
        required = true,
        help = "Words the question or answer must all contain"
    )]
    words: Vec<String>,
    #[arg(
        long,
        value_name = "file",
        help = "The file to search (default: fetched/faq.json under the data root)"
    )]
    out: Option<PathBuf>,
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => error.exit(),
    };
    ExitCode::from(run(cli, &mut std::io::stdout(), &mut std::io::stderr()))
}

/// 引数を読んで実行し、終了コードを返す。0は成功、1は取得か検索の失敗、2は引数の誤り。
fn run(cli: Cli, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    match cli.command {
        Command::Fetch(args) => fetch(args, out, err),
        Command::Search(args) => search(args, out, err),
    }
}

/// `--out` が無ければ、データのルートの `fetched/faq.json`。
fn default_faq() -> Result<PathBuf, String> {
    let dirs = cardsim_files::DataDirs::from_env(None)?;
    Ok(dirs.faq())
}

fn env_url(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|url| !url.is_empty())
}

fn fetch(args: FetchArgs, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let request = FaqRequest {
        allow_shrink: args.allow_shrink,
        lang: args.lang,
    };
    let path = match args.out {
        Some(out) => out,
        None => match default_faq() {
            Ok(path) => path,
            Err(message) => return usage_error(&format!("error: {message}"), err),
        },
    };
    let site_url = args.site_url.or_else(|| env_url("CARDSIM_SITE_URL"));
    let microcms = args
        .microcms_base
        .or_else(|| env_url("CARDSIM_MICROCMS_URL"));
    let mut access = Access::default();
    if let Some(interval) = args.delay {
        access.interval = interval;
    }
    if let Some(wait) = args.retry_wait {
        access.retry_wait = wait;
    }
    let check_only = args.check;
    access.proxy = site::proxy_setting(args.proxy);
    let mut site = site_url.map_or_else(Site::official, |url| Site::from_base(&url));
    if let Some(api) = microcms {
        site = site.with_microcms(&api);
    }
    let mut conn = match Connection::open(site, &access) {
        Ok(conn) => conn,
        Err(error) => return usage_error(&error.to_string(), err),
    };
    let checked = {
        let mut log = |line: &str| write_line(out, line);
        site_faq::check(&mut conn, &path, &request, &mut log)
    };
    let checked = match checked {
        Ok(checked) => checked,
        Err(error) => return failed(&error, err),
    };
    write_lines(out, &fetch_report_lines(checked.report(), check_only));
    if check_only {
        return 0;
    }
    match checked.apply(&mut conn, &mut |line: &str| write_line(out, line)) {
        Ok(_) => 0,
        Err(error) => failed(&error, err),
    }
}

/// 確かめた結果の報告。`check_only` なら「書いていない」も出す。
fn fetch_report_lines(report: &FaqReport, check_only: bool) -> Vec<String> {
    let stored = if report.stored {
        ""
    } else {
        " (no stored FAQ in this language: everything is new)"
    };
    let mut lines = vec![format!(
        "faq: {} added, {} changed, {} removed{stored}",
        report.added.len(),
        report.changed.len(),
        report.removed.len()
    )];
    for (label, ids) in [
        ("added", &report.added),
        ("changed", &report.changed),
        ("removed", &report.removed),
    ] {
        if !ids.is_empty() {
            let mut text = ids.iter().take(10).cloned().collect::<Vec<_>>().join(", ");
            if ids.len() > 10 {
                text.push_str(&format!(" … and {} more", ids.len() - 10));
            }
            lines.push(format!("  {label}: {text}"));
        }
    }
    if report.order_changed {
        lines.push("  the order of the entries changed".to_string());
    }
    if let Some((old, new)) = report.shrink {
        lines.push(format!(
            "  shorter than the stored FAQ: {old} -> {new} entries"
        ));
    }
    lines.push(format!(
        "requests to apply: {} FAQ requests",
        report.body_requests()
    ));
    if report.is_unchanged() {
        lines.push("no change".to_string());
    }
    if check_only {
        lines.push("nothing written (--check)".to_string());
    }
    lines
}

fn search(args: SearchArgs, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let SearchArgs { words, out: path } = args;
    let path = match path {
        Some(path) => path,
        None => match default_faq() {
            Ok(path) => path,
            Err(message) => return usage_error(&format!("error: {message}"), err),
        },
    };
    match site_faq::search_faq(&path, &words) {
        Ok(result) => {
            write_lines(out, &search_lines(&result));
            0
        }
        Err(error) => failed(&error, err),
    }
}

/// 探した結果の報告。当たった項目の質問・カテゴリ・ID・改訂の日付と回答を並べ、最後に数と取得の時刻。
fn search_lines(result: &SearchResult) -> Vec<String> {
    let mut lines = Vec::new();
    for hit in &result.hits {
        lines.push(format!(
            "### {}  [{} {} {}]",
            hit.question,
            hit.categories.join(","),
            hit.id,
            hit.revised
        ));
        lines.push(hit.answer.clone());
        lines.push(String::new());
    }
    lines.push(format!(
        "{} hit(s) of {} (fetched {})",
        result.hits.len(),
        result.total,
        result.fetched_at
    ));
    lines
}

/// 秒（小数可）を `Duration` に。負・数でないものは断る。
fn seconds(raw: &str) -> Result<Duration, String> {
    raw.parse::<f64>()
        .ok()
        .and_then(|value| Duration::try_from_secs_f64(value).ok())
        .ok_or_else(|| format!("not a nonnegative number of seconds: {raw}"))
}

fn write_line(out: &mut dyn Write, line: &str) {
    let _ = writeln!(out, "{line}");
}

fn write_lines(out: &mut dyn Write, lines: &[String]) {
    for line in lines {
        write_line(out, line);
    }
}

/// 引数の誤りを伝えて2を返す。
fn usage_error(message: &str, err: &mut dyn Write) -> u8 {
    write_line(err, message);
    2
}

/// 取得か検索の失敗を伝えて1を返す。
fn failed(error: &SiteError, err: &mut dyn Write) -> u8 {
    write_line(err, &error.to_string());
    1
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use clap::CommandFactory;
    use clap::error::ErrorKind;

    use super::*;
    use cardsim_fetch::site_faq::FaqHit;
    use cardsim_mock_site::{MockSite, Options};

    /// モックが読む最小のデータと、FAQの書き出し先。テストの終わりに消す。
    struct Scratch {
        base: PathBuf,
        data: PathBuf,
        out: PathBuf,
    }

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let base = std::env::temp_dir()
                .join(format!("fetch-faq-example-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            let data = base.join("data");
            let fetched = data.join("fetched");
            fs::create_dir_all(&fetched).expect("the fixture directory");
            let write = |name: &str, value: &serde_json::Value| {
                fs::write(fetched.join(name), serde_json::to_vec(value).expect("json"))
                    .unwrap_or_else(|error| panic!("cannot write {name}: {error}"));
            };
            // モックは4つのファイルをすべて読む（カードとFAQの両方のエンドポイントを持つ）。
            write(
                "cards.json",
                &serde_json::json!({ "card_details": {}, "sort_card_id_list": [] }),
            );
            write("glossary.json", &serde_json::json!({ "glossary_list": [] }));
            write(
                "keywords.json",
                &serde_json::json!({ "ability_key_word_list": [] }),
            );
            write(
                "faq.json",
                &serde_json::json!({
                    "fetched_at": "2026-01-01T000000Z",
                    "lang": "ja",
                    "contents": [{
                        "id": "faq1",
                        "createdAt": "2026-01-01T00:00:00.000Z",
                        "updatedAt": "2026-01-01T00:00:00.000Z",
                        "publishedAt": "2026-01-01T00:00:00.000Z",
                        "revisedAt": "2026-01-01T00:00:00.000Z",
                        "question": "質問1",
                        "answer": "<p>回答1</p>",
                        "categories": ["faq"],
                        "isChecking": false
                    }]
                }),
            );
            let out = base.join("out");
            fs::create_dir_all(&out).expect("the output directory");
            Scratch { base, data, out }
        }

        fn site(&self) -> MockSite {
            MockSite::start(Options {
                data_dir: self.data.clone(),
                port: 0,
                ..Options::default()
            })
            .expect("the mock starts")
        }

        fn faq(&self) -> PathBuf {
            self.out.join("faq.json")
        }

        fn fetch_cli(&self, site: &MockSite, check: bool) -> Cli {
            let mut args = vec![
                "fetch-faq".to_string(),
                "fetch".to_string(),
                "--site-url".to_string(),
                site.url().to_string(),
                "--microcms-base".to_string(),
                format!("{}/api/v1", site.url()),
                "--out".to_string(),
                self.faq().display().to_string(),
                "--delay".to_string(),
                "0".to_string(),
                "--retry-wait".to_string(),
                "0".to_string(),
            ];
            if check {
                args.push("--check".to_string());
            }
            Cli::try_parse_from(args).expect("the arguments parse")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    /// clap の宣言の整合を確かめる（組み合わせごとには叩かない）。
    #[test]
    fn the_argument_declaration_is_consistent() {
        Cli::command().debug_assert();
    }

    /// `--delay`・`--retry-wait` は負でない秒（手で書いた値の解析）。読めない値と負の数は断る。
    #[test]
    fn seconds_that_are_not_nonnegative_numbers_are_refused() {
        for args in [
            vec!["fetch-faq", "fetch", "--delay", "soon"],
            vec!["fetch-faq", "fetch", "--delay=-1"],
            vec!["fetch-faq", "fetch", "--retry-wait", "soon"],
            vec!["fetch-faq", "fetch", "--retry-wait=-1"],
        ] {
            let error = Cli::try_parse_from(args).expect_err("not a number of seconds");
            assert_eq!(error.kind(), ErrorKind::ValueValidation);
            assert_eq!(error.exit_code(), 2);
        }
    }

    /// `--check` の報告は、変わった物が無ければそう言い、書いていないことを添える。
    #[test]
    fn a_check_report_lists_the_changes_and_what_it_requests() {
        let report = FaqReport {
            stored: true,
            added: Vec::new(),
            changed: Vec::new(),
            removed: Vec::new(),
            order_changed: false,
            shrink: None,
        };
        let text = fetch_report_lines(&report, true).join("\n");
        for line in [
            "faq: 0 added, 0 changed, 0 removed",
            "requests to apply: 0 FAQ requests",
            "no change",
            "nothing written (--check)",
        ] {
            assert!(text.contains(line), "{line}: {text}");
        }
        let text = fetch_report_lines(&report, false).join("\n");
        assert!(!text.contains("nothing written"), "{text}");
    }

    /// 探した結果は、当たった項目と数、取得の時刻を出す。
    #[test]
    fn a_search_report_lists_the_hits_and_their_count() {
        let result = SearchResult {
            hits: vec![FaqHit {
                id: "faq2".to_string(),
                question: "質問2".to_string(),
                answer: "回答2".to_string(),
                categories: vec!["faq".to_string()],
                revised: "2026-01-01".to_string(),
            }],
            total: 3,
            fetched_at: "2026-01-01T000000Z".to_string(),
        };
        let text = search_lines(&result).join("\n");
        assert!(
            text.contains("1 hit(s) of 3 (fetched 2026-01-01T000000Z)"),
            "{text}"
        );
        assert!(text.contains("### 質問2  [faq faq2 2026-01-01]"), "{text}");
        assert!(text.contains("回答2"), "{text}");
    }

    /// 取得の失敗は1、引数の誤りは2。
    #[test]
    fn a_failed_fetch_ends_with_one_and_a_usage_error_with_two() {
        let mut err = Vec::new();
        assert_eq!(
            failed(
                &SiteError::Request("the site is gone".to_string()),
                &mut err
            ),
            1
        );
        assert_eq!(String::from_utf8(err).expect("utf-8"), "the site is gone\n");
        let mut err = Vec::new();
        assert_eq!(usage_error("bad arguments", &mut err), 2);
        assert_eq!(String::from_utf8(err).expect("utf-8"), "bad arguments\n");
    }

    /// `fetch` と `--check` の成功は0で終わる。`--check` は書かず、`fetch` は書く。
    #[test]
    fn a_successful_fetch_and_check_end_with_zero() {
        let scratch = Scratch::new("success");
        let site = scratch.site();

        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run(scratch.fetch_cli(&site, false), &mut out, &mut err);
        assert_eq!(
            code,
            0,
            "{}{}",
            String::from_utf8_lossy(&err),
            String::from_utf8_lossy(&out)
        );
        let fetched = fs::read(scratch.faq()).expect("the fetch wrote faq.json");

        // 取った後に回し、`--out` に保存した `faq.json` と比べることを見る。
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run(scratch.fetch_cli(&site, true), &mut out, &mut err);
        let text = String::from_utf8_lossy(&out);
        assert_eq!(code, 0, "{}{text}", String::from_utf8_lossy(&err));
        assert!(
            text.contains("faq: 0 added, 0 changed, 0 removed"),
            "{text}"
        );
        assert!(text.contains("nothing written (--check)"), "{text}");
        assert_eq!(
            fs::read(scratch.faq()).expect("faq.json"),
            fetched,
            "--check rewrote faq.json"
        );
    }

    /// `search` の成功は0で終わり、当たった項目と数を出す。
    #[test]
    fn a_successful_search_ends_with_zero() {
        let scratch = Scratch::new("search");
        let path = scratch.data.join("fetched").join("faq.json");
        let cli = Cli::try_parse_from([
            "fetch-faq",
            "search",
            "質問1",
            "--out",
            &path.display().to_string(),
        ])
        .expect("the arguments parse");
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run(cli, &mut out, &mut err);
        assert_eq!(
            code,
            0,
            "{}{}",
            String::from_utf8_lossy(&err),
            String::from_utf8_lossy(&out)
        );
        let text = String::from_utf8(out).expect("utf-8");
        assert!(text.contains("1 hit(s) of 1"), "{text}");
        assert!(text.contains("### 質問1"), "{text}");
    }
}
