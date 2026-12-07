//! `cargo run -p cardsim-fetch --example fetch-cards -- [--out data/fetched] [--lang ja|en] [--check] [--images] …`
//!
//! 公式のカードデータベースからカードの一覧・詳細・画像・用語集・キーワードを取る。
//! 中身は `cardsim_fetch::update`（確かめて、変わったものだけを取り込む）。
//! 引数を接続（`site::Connection`）と取るもの（`CardsRequest`）に写す。
//! `--lang en` は日本語版と同じ流れを `*_en` のディレクトリに対して回す（画像は取らない）。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;

use cardsim_fetch::abort;
use cardsim_fetch::endpoints::Site;
use cardsim_fetch::site::{self, Access, Connection, SiteError};
use cardsim_fetch::site_cards::{
    self, CardsOutcome, CardsReport, CardsRequest, Format, ProbeReport, StoredComparison,
    TermsChange, TermsFile, TermsOutcome,
};
use cardsim_fetch::update::{self, ApplyOutcome, UpdateReport, UpdateRequest};
use cardsim_fetch::{DataLang, lang};
use cardsim_raw::{cards_file, terms_file};

/// 何をするか。
#[derive(Clone, Copy)]
enum Mode {
    /// 確かめて取り込む。
    Fetch,
    /// 確かめるだけ。
    Check,
    Probe,
    ImagesOnly,
}

#[derive(Debug, Parser)]
#[command(
    name = "fetch-cards",
    about = "Polite fetcher for the official card database of Shadowverse: Worlds Beyond",
    long_about = "Polite fetcher for the official card database of Shadowverse: Worlds Beyond.\n\nIt reads the whole card list (tokens included), compares it with the stored files and fetches only what changed. With --lang en it runs the same flow for the English store (cards_en.json, details_en/, and so on); the card images are Japanese only. The fetched data is copyrighted by Cygames, Inc.: keep it in an ignored local directory and never redistribute it."
)]
struct Cli {
    #[arg(
        long,
        value_name = "dir",
        help = "Output directory (default: fetched/ under the data root)"
    )]
    out: Option<PathBuf>,
    #[arg(long, value_name = "url", help = format!("Site to fetch from (default: {}; CARDSIM_SITE_URL also sets it)", Site::official().base()))]
    base_url: Option<String>,
    #[arg(
        long,
        value_name = "f",
        default_value = "all",
        help = "Battle format filter: all, rotation or unlimited"
    )]
    format: Format,
    #[arg(
        long,
        value_name = "lang",
        default_value = "ja",
        value_parser = parse_lang,
        help = "Language of the data: ja, or en for the English store (*_en)"
    )]
    lang: DataLang,
    #[arg(
        long,
        conflicts_with = "images_only",
        overrides_with = "probe",
        help = "Compare the site with the stored files, report the changes and write nothing"
    )]
    check: bool,
    #[arg(
        long,
        help = "Refetch every card detail (by default only the details of changed cards)"
    )]
    refresh_details: bool,
    #[arg(long, help = "Download card image PNGs")]
    images: bool,
    #[arg(
        long,
        help = "Skip the card list; download missing images of the stored card list"
    )]
    images_only: bool,
    #[arg(long, value_name = "seconds", value_parser = seconds, help = format!("Wait between requests: {}-{} (default: {}; a local site may go down to 0)", site::INTERVAL_MIN.as_secs_f64(), site::INTERVAL_MAX.as_secs_f64(), site::INTERVAL_DEFAULT.as_secs_f64()))]
    delay: Option<Duration>,
    #[arg(long, value_name = "s", value_parser = seconds, help = format!("Wait before a retry, doubled each time (default: {}); HTTP 429/503 follow Retry-After", site::RETRY_WAIT_DEFAULT.as_secs_f64()))]
    retry_wait: Option<Duration>,
    #[arg(
        long,
        help = "Replace the stored card list even when the new list is shorter"
    )]
    allow_shrink: bool,
    #[arg(
        long,
        value_name = "url",
        help = "Proxy for the requests (default: HTTPS_PROXY; never for a local site)"
    )]
    proxy: Option<String>,
    #[arg(
        long,
        conflicts_with = "images_only",
        overrides_with = "check",
        help = "Ask the site once and write nothing (the total and the set names)"
    )]
    probe: bool,
}

struct Args {
    out: PathBuf,
    site: Site,
    access: Access,
    request: CardsRequest,
    lang: DataLang,
    mode: Mode,
}

impl Cli {
    fn into_args(self) -> Result<Args, String> {
        let base = self.base_url.or_else(|| {
            std::env::var("CARDSIM_SITE_URL")
                .ok()
                .filter(|url| !url.is_empty())
        });
        let mut access = Access::default();
        if let Some(interval) = self.delay {
            access.interval = interval;
        }
        if let Some(wait) = self.retry_wait {
            access.retry_wait = wait;
        }
        access.proxy = site::proxy_setting(self.proxy);
        // `--check` と `--probe` が両方あれば、後ろに書いたほうが勝つ（`overrides_with`）。
        let mode = if self.images_only {
            Mode::ImagesOnly
        } else if self.probe {
            Mode::Probe
        } else if self.check {
            Mode::Check
        } else {
            Mode::Fetch
        };
        let out = match self.out {
            Some(out) => out,
            None => default_out()?,
        };
        Ok(Args {
            out,
            site: base.map_or_else(Site::official, |base| Site::from_base(&base)),
            access,
            request: CardsRequest {
                format: self.format,
                lang: self.lang,
                images: self.images,
                allow_shrink: self.allow_shrink,
                refetch_details: self.refresh_details,
            },
            lang: self.lang,
            mode,
        })
    }
}

/// `--out` が無ければ、データのルートの `fetched/`。
fn default_out() -> Result<PathBuf, String> {
    let dirs = cardsim_files::DataDirs::from_env(None)?;
    Ok(dirs.fetched().to_path_buf())
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => error.exit(),
    };
    ExitCode::from(run(cli, &mut std::io::stdout(), &mut std::io::stderr()))
}

/// 引数を読んで実行し、終了コードを返す。0は成功、1は取得の失敗、2は引数の誤り。
fn run(cli: Cli, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let args = match cli.into_args() {
        Ok(args) => args,
        Err(message) => return usage_error(&format!("error: {message}"), err),
    };
    // 英語版の画像は取らない（英語の絵は日本語と別の中身。目は日本語の画面を読む）。
    if english_images_refused(&args) {
        return usage_error(
            "the English fetch does not take the card images (drop --images/--images-only)",
            err,
        );
    }
    let mut conn = match Connection::open(args.site, &args.access) {
        Ok(conn) => conn,
        Err(error) => return usage_error(&error.to_string(), err),
    };
    match args.mode {
        Mode::Probe => {
            // 見るだけ。要求1回、ディレクトリもファイルも作らない。
            let report = {
                let mut log = |line: &str| write_line(out, line);
                site_cards::probe(
                    &mut conn,
                    args.request.format,
                    args.lang,
                    Some(&args.out),
                    &mut log,
                )
            };
            match report {
                Ok(report) => {
                    write_lines(out, &probe_lines(&report, args.lang));
                    0
                }
                Err(error) => {
                    write_line(out, &format!("! {error}"));
                    1
                }
            }
        }
        Mode::ImagesOnly => {
            let result = {
                let mut log = |line: &str| write_line(out, line);
                site_cards::fetch_missing_images(&mut conn, &args.out, args.lang, &mut log)
            };
            match result {
                Ok(()) => 0,
                Err(error) => aborted(&error, args.lang, out),
            }
        }
        Mode::Check | Mode::Fetch => {
            let request = UpdateRequest {
                cards: Some(args.request),
                faq: None,
            };
            let checked = {
                let mut log = |line: &str| write_line(out, line);
                update::check(&mut conn, &args.out, &request, &mut log)
            };
            let checked = match checked {
                Ok(checked) => checked,
                Err(error) => return aborted(&error, args.lang, out),
            };
            write_lines(
                out,
                &update_report_lines(
                    &checked.report(),
                    args.lang,
                    matches!(args.mode, Mode::Check),
                ),
            );
            if matches!(args.mode, Mode::Check) {
                return 0;
            }
            let outcome = {
                let mut log = |line: &str| write_line(out, line);
                checked.apply(&mut conn, &mut log)
            };
            match outcome {
                Ok(outcome) => {
                    write_lines(out, &applied_lines(&outcome, &args.out, args.lang));
                    exit_code(&outcome)
                }
                Err(error) => aborted(&error, args.lang, out),
            }
        }
    }
}

/// 英語版の取得が画像を頼んでいるか。
fn english_images_refused(args: &Args) -> bool {
    args.lang == DataLang::En && (args.request.images || matches!(args.mode, Mode::ImagesOnly))
}

/// 取り込みの結果から終了コードを選ぶ。取れなかった詳細か、変換できなかった一覧があれば1。
fn exit_code(outcome: &ApplyOutcome) -> u8 {
    u8::from(!outcome.ok())
}

fn aborted(err: &SiteError, lang: DataLang, out: &mut dyn Write) -> u8 {
    write_str(out, &abort::message(err, lang));
    1
}

/// 並びの先頭10件と、残りの数。
fn shown(items: &[String]) -> String {
    let mut text = items
        .iter()
        .take(10)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if items.len() > 10 {
        text.push_str(&format!(" … and {} more", items.len() - 10));
    }
    text
}

fn sets_text(sets: &[(String, String)]) -> String {
    sets.iter()
        .map(|(id, name)| format!("{id} {name}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// カードの一覧の報告。
fn cards_report_lines(cards: &CardsReport) -> Vec<String> {
    let mut lines = Vec::new();
    let stored = if cards.stored {
        ""
    } else if cards.stored_format.is_some() {
        " (the stored list is in another format: not compared)"
    } else {
        " (no stored list: everything is new)"
    };
    lines.push(format!(
        "cards ({}): {} added, {} changed, {} removed{stored}",
        cards.format.name(),
        cards.added.len(),
        cards.changed.len(),
        cards.removed.len()
    ));
    if let Some(format) = cards.stored_format.filter(|format| *format != cards.format) {
        lines.push(format!(
            "  stored list format: {} (not compared; the list will be replaced)",
            format.name()
        ));
    }
    if !cards.added.is_empty() {
        lines.push(format!("  added: {}", shown(&cards.added)));
    }
    if !cards.changed.is_empty() {
        let changed: Vec<String> = cards
            .changed
            .iter()
            .map(|change| format!("{} ({})", change.id, change.fields.join(", ")))
            .collect();
        lines.push(format!("  changed: {}", shown(&changed)));
    }
    if !cards.removed.is_empty() {
        lines.push(format!("  removed: {}", shown(&cards.removed)));
    }
    for (label, sets) in [
        ("new sets", &cards.added_sets),
        ("removed sets", &cards.removed_sets),
        ("renamed sets", &cards.renamed_sets),
    ] {
        if !sets.is_empty() {
            lines.push(format!("  {label}: {}", sets_text(sets)));
        }
    }
    if !cards.other_changes.is_empty() {
        lines.push(format!(
            "  other changes: {}",
            cards.other_changes.join(", ")
        ));
    }
    if let Some((old, new)) = cards.shrink {
        lines.push(format!(
            "  shorter than the stored list: {old} -> {new} cards"
        ));
    }
    lines
}

fn terms_text(change: &TermsChange) -> String {
    match change {
        TermsChange::New => "new".to_string(),
        TermsChange::Changed => "changed".to_string(),
        TermsChange::Unchanged => "unchanged".to_string(),
        TermsChange::NotFetched(why) => format!("not fetched ({why})"),
    }
}

/// 確かめた結果の報告。`check_only` なら「書いていない」も出す。
fn update_report_lines(report: &UpdateReport, lang: DataLang, check_only: bool) -> Vec<String> {
    let mut lines = Vec::new();
    if lang == DataLang::En {
        lines.push("language: en".to_string());
    }
    if let Some(cards) = &report.cards {
        lines.extend(cards_report_lines(cards));
    }
    for (kind, change) in [
        ("keywords", &report.keywords),
        ("glossary", &report.glossary),
    ] {
        if let Some(change) = change {
            lines.push(format!(
                "{}: {}",
                terms_file(kind, lang),
                terms_text(change)
            ));
        }
    }
    let requests = report.requests();
    lines.push(format!(
        "requests to apply: {} list page, {} details, {} images ({} in all)",
        requests.list_recheck,
        requests.details,
        requests.images,
        requests.total()
    ));
    if report.is_unchanged() {
        lines.push("no change".to_string());
    }
    if check_only {
        lines.push("nothing written (--check)".to_string());
    }
    lines
}

/// 取り込んだ後の報告。残したキーワード・用語集と、変換できなかった一覧。
fn applied_lines(outcome: &ApplyOutcome, dir: &Path, lang: DataLang) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(terms) = &outcome.terms {
        lines.extend(terms_lines(terms, dir, lang));
    }
    if let Some(cards) = &outcome.cards
        && let Some(error) = cards.check_failure.as_ref()
    {
        lines.extend(shape_notice(cards, error, lang));
    }
    lines
}

/// 取れなかったキーワード・用語集を、前の版のままにしたか、前の版が無いか。
fn terms_lines(terms: &TermsOutcome, dir: &Path, lang: DataLang) -> Vec<String> {
    let mut lines = Vec::new();
    for (kind, file) in [("keywords", &terms.keywords), ("glossary", &terms.glossary)] {
        if let TermsFile::Kept(why) = file {
            let name = terms_file(kind, lang);
            // 初めての取得では残す前の版が無い。
            if dir.join(&name).exists() {
                lines.push(format!("{name}: kept the previous version ({why})"));
            } else {
                lines.push(format!(
                    "{name}: not fetched, and there is no previous version ({why})"
                ));
            }
        }
    }
    lines
}

/// `cards.json` が目録の境界の型に変換できないという知らせ。
/// 書いたのか手元のままかで、名指すファイルの言い方が変わる。
fn shape_notice(
    cards: &CardsOutcome,
    error: &cardsim_fetch::FetchError,
    lang: DataLang,
) -> Vec<String> {
    let which = if cards.written { "written" } else { "stored" };
    let cards_file = cards_file(lang);
    vec![
        "!".repeat(78),
        format!(
            "!! the data shape may have changed: the {which} {cards_file} does not convert: {error}"
        ),
        "!! even without a diff, the site may store the data differently; check crates/raw/src/raw.rs and text.rs".to_string(),
        "!".repeat(78),
    ]
}

/// 保存してある一覧の `count` の表示。無ければそう言う。
fn stored_count(stored: &StoredComparison) -> String {
    stored.count.map_or("count unknown".to_string(), |count| {
        format!("{count} cards")
    })
}

/// 様子見の結果の報告。
fn probe_lines(report: &ProbeReport, lang: DataLang) -> Vec<String> {
    let mut lines = Vec::new();
    if lang == DataLang::En {
        lines.push("language: en".to_string());
    }
    if report.format == Format::Rotation {
        lines.push(format!("rotation count: {} cards", report.count));
        // 保存してある一覧がローテーションで取ったものなら、その枚数が比べる数になる。
        let stored = match &report.stored {
            Some(stored) => format!(
                "; stored list: {} ({})",
                stored_count(stored),
                stored.format.as_deref().unwrap_or("format unknown")
            ),
            None => String::new(),
        };
        lines.push(format!(
            "total: not known from this request (another probe with --format all{stored})"
        ));
    } else {
        // 差は、保存してある一覧が同じ形式のときだけ。違えば枚数と形式だけを並べる。
        let delta = match &report.stored {
            Some(stored) if stored.same_format => match stored.count {
                Some(count) => format!(
                    " (stored list {count} cards, {:+})",
                    report.count - count as i64
                ),
                None => " (stored count unknown; not compared)".to_string(),
            },
            Some(stored) => {
                format!(
                    " (stored list: {}; format {}; not compared)",
                    stored_count(stored),
                    stored.format.as_deref().unwrap_or("unknown")
                )
            }
            _ => String::new(),
        };
        lines.push(format!(
            "total ({}): {} cards{delta}",
            report.format.name(),
            report.count
        ));
        lines.push(
            "rotation count: not known from this request (another probe with --format rotation)"
                .to_string(),
        );
    }
    let names: Vec<String> = report
        .sets
        .iter()
        .map(|(id, name)| format!("{id} {name}"))
        .collect();
    if names.is_empty() {
        lines.push("set names: 0 sets".to_string());
    } else {
        lines.push(format!(
            "set names: {} sets ({})",
            names.len(),
            names.join(", ")
        ));
    }
    if let Some(stored) = report.stored.as_ref().filter(|stored| stored.same_format) {
        let list = |sets: &[(String, String)]| {
            sets.iter()
                .map(|(id, name)| format!("{id} {name}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        if !stored.added_sets.is_empty() {
            lines.push(format!("  new sets: {}", list(&stored.added_sets)));
        }
        if !stored.removed_sets.is_empty() {
            lines.push(format!("  removed sets: {}", list(&stored.removed_sets)));
        }
        if !stored.renamed_sets.is_empty() {
            lines.push(format!("  renamed sets: {}", list(&stored.renamed_sets)));
        }
        if stored.added_sets.is_empty()
            && stored.removed_sets.is_empty()
            && stored.renamed_sets.is_empty()
        {
            lines.push(
                "  the set list matches the stored one (no update in this request's scope)"
                    .to_string(),
            );
        }
    }
    lines.push("nothing written (--probe)".to_string());
    lines
}

/// `--lang` の綴りから取得物の言語を読む。知らない綴りは断る。
fn parse_lang(raw: &str) -> Result<DataLang, String> {
    lang::parse(raw).ok_or_else(|| format!("the language must be ja or en: {raw}"))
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

fn write_str(out: &mut dyn Write, text: &str) {
    let _ = out.write_all(text.as_bytes());
}

/// 引数の誤りを伝えて2を返す。
fn usage_error(message: &str, err: &mut dyn Write) -> u8 {
    write_line(err, message);
    2
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use clap::CommandFactory;
    use clap::error::ErrorKind;

    use super::*;
    use cardsim_fetch::FetchError;
    use cardsim_fetch::site_cards::DetailFailure;
    use cardsim_mock_site::{MockSite, Options};

    /// モックが読む最小のデータと、取得の書き出し先。テストの終わりに消す。
    struct Scratch {
        base: PathBuf,
        data: PathBuf,
        out: PathBuf,
    }

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let base = std::env::temp_dir()
                .join(format!("fetch-cards-example-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            let data = base.join("data");
            let fetched = data.join("fetched");
            fs::create_dir_all(fetched.join("details")).expect("the fixture directory");
            let write = |path: &Path, value: &serde_json::Value| {
                fs::write(path, serde_json::to_vec(value).expect("json"))
                    .unwrap_or_else(|error| panic!("cannot write {}: {error}", path.display()));
            };
            // 空の一覧は書かない（縮みの拒否）ので、カードを1枚置く。
            let card = serde_json::json!({
                "common": {
                    "card_id": 10000,
                    "name": "見本",
                    "atk": 1,
                    "life": 1,
                    "cost": 1,
                    "type": 1,
                    "class": 2,
                    "tribes": [],
                    "is_token": false,
                    "is_include_rotation": true,
                    "skill_text": "",
                    "flavour_text": "",
                    "card_image_hash": "hash10000",
                    "card_set_id": 10000,
                    "rarity": 1,
                    "questions": [],
                },
                "evo": [],
                "style_card_list": [],
            });
            write(
                &fetched.join("cards.json"),
                &serde_json::json!({
                    "card_details": { "10000": card },
                    "sort_card_id_list": [10000],
                    "skill_names": { "41": "奥義", "42": "解放奥義" },
                    "tribe_names": { "0": "-", "8": "土の印" },
                    "card_set_names": { "10000": "テスト" },
                }),
            );
            write(
                &fetched.join("details").join("10000.json"),
                &serde_json::json!({
                    "cards": { "10000": { "related_card_ids": [], "specific_effect_card_ids": [] } },
                    "card_details": { "10000": card },
                    "specific_effect_card_info": [],
                    "tribe_names": { "0": "-", "8": "土の印" },
                    "skill_names": { "41": "奥義", "42": "解放奥義" },
                }),
            );
            write(
                &fetched.join("glossary.json"),
                &serde_json::json!({ "glossary_list": [] }),
            );
            write(
                &fetched.join("keywords.json"),
                &serde_json::json!({ "ability_key_word_list": [] }),
            );
            write(
                &fetched.join("faq.json"),
                &serde_json::json!({ "contents": [] }),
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

        fn cli(&self, site: &MockSite, extra: &[&str]) -> Cli {
            let mut args = vec![
                "fetch-cards".to_string(),
                "--base-url".to_string(),
                site.url().to_string(),
                "--out".to_string(),
                self.out.display().to_string(),
                "--delay".to_string(),
                "0".to_string(),
                "--retry-wait".to_string(),
                "0".to_string(),
            ];
            args.extend(extra.iter().map(std::string::ToString::to_string));
            Cli::try_parse_from(args).expect("the arguments parse")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    fn report_with_cards(cards: Option<CardsReport>) -> UpdateReport {
        UpdateReport {
            cards,
            keywords: Some(TermsChange::Unchanged),
            glossary: Some(TermsChange::Unchanged),
            faq: None,
        }
    }

    fn unchanged_cards() -> CardsReport {
        CardsReport {
            format: Format::All,
            stored_format: Some(Format::All),
            stored: true,
            added: Vec::new(),
            changed: Vec::new(),
            removed: Vec::new(),
            added_sets: Vec::new(),
            removed_sets: Vec::new(),
            renamed_sets: Vec::new(),
            other_changes: Vec::new(),
            shrink: None,
            details: 0,
            images: 0,
        }
    }

    fn outcome_with(cards: CardsOutcome) -> ApplyOutcome {
        ApplyOutcome {
            cards: Some(cards),
            terms: None,
            faq: None,
        }
    }

    fn outcome_with_failed_detail() -> ApplyOutcome {
        outcome_with(CardsOutcome {
            written: false,
            fetched_details: Vec::new(),
            failed_details: vec![DetailFailure {
                card_id: "10000".to_string(),
                reason: "HTTP 500".to_string(),
            }],
            check_failure: None,
        })
    }

    fn outcome_with_check_failure(written: bool) -> ApplyOutcome {
        outcome_with(CardsOutcome {
            written,
            fetched_details: Vec::new(),
            failed_details: Vec::new(),
            check_failure: Some(FetchError::Convert(cardsim_raw::ConvertError::Invalid(
                "unknown class".to_string(),
            ))),
        })
    }

    /// clap の宣言の整合を確かめる（組み合わせごとには叩かない）。
    #[test]
    fn the_argument_declaration_is_consistent() {
        Cli::command().debug_assert();
    }

    /// 英語版は画像を取らない。`run` は接続を作る前に引数の誤りとして2で終わる。
    #[test]
    fn the_english_fetch_refuses_the_images() {
        let args = |extra: &[&str]| {
            let mut argv = vec!["fetch-cards", "--out", "unused"];
            argv.extend(extra);
            Cli::try_parse_from(argv)
                .expect("the arguments parse")
                .into_args()
                .expect("the arguments make sense")
        };
        assert!(english_images_refused(&args(&["--lang", "en", "--images"])));
        assert!(english_images_refused(&args(&[
            "--lang",
            "en",
            "--images-only"
        ])));
        assert!(!english_images_refused(&args(&[
            "--lang", "ja", "--images"
        ])));

        for extra in [
            &["--lang", "en", "--images"][..],
            &["--lang", "en", "--images-only"],
        ] {
            let mut argv = vec!["fetch-cards", "--out", "unused"];
            argv.extend(extra);
            let cli = Cli::try_parse_from(argv).expect("the arguments parse");
            let mut out = Vec::new();
            let mut err = Vec::new();
            assert_eq!(run(cli, &mut out, &mut err), 2, "{extra:?}");
            let text = String::from_utf8(err).expect("utf-8");
            assert!(text.contains("does not take the card images"), "{text}");
        }
    }

    /// `--images-only` は保存した一覧が無ければ1で止まり、理由を出す。
    #[test]
    fn images_only_without_a_stored_list_ends_with_one() {
        let scratch = Scratch::new("images-only");
        let site = scratch.site();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run(scratch.cli(&site, &["--images-only"]), &mut out, &mut err);
        assert_eq!(code, 1, "{}", String::from_utf8_lossy(&err));
        let text = String::from_utf8(out).expect("utf-8");
        assert!(text.contains("cannot read"), "{text}");
        assert!(text.contains("cards.json"), "{text}");
        assert!(
            !scratch.out.join("images").exists(),
            "made the images directory"
        );
    }

    /// `--delay`・`--retry-wait` は負でない秒（手で書いた値の解析）。読めない値と負の数は断る。
    #[test]
    fn seconds_that_are_not_nonnegative_numbers_are_refused() {
        for args in [
            vec!["fetch-cards", "--delay", "soon"],
            vec!["fetch-cards", "--delay=-1"],
            vec!["fetch-cards", "--retry-wait", "soon"],
            vec!["fetch-cards", "--retry-wait=-1"],
        ] {
            let error = Cli::try_parse_from(args).expect_err("not a number of seconds");
            assert_eq!(error.kind(), ErrorKind::ValueValidation);
            assert_eq!(error.exit_code(), 2);
        }
    }

    /// 範囲の外の間隔は接続を作らず、引数の誤りとして2で終わる。
    #[test]
    fn an_interval_out_of_the_range_is_a_usage_error() {
        let cli = Cli::try_parse_from([
            "fetch-cards",
            "--delay",
            "5.1",
            "--base-url",
            "https://example.invalid",
            "--out",
            "unused",
        ])
        .expect("the arguments parse")
        .into_args()
        .expect("the arguments make sense");
        let Err(error) = Connection::open(cli.site, &cli.access) else {
            panic!("an interval out of the range was accepted");
        };
        let mut err = Vec::new();
        assert_eq!(usage_error(&error.to_string(), &mut err), 2);
        let text = String::from_utf8(err).expect("utf-8");
        assert!(text.contains("the interval"), "{text}");
    }

    /// `--check` の報告は、変わった物が無ければそう言い、書いていないことを添える。
    #[test]
    fn a_check_report_lists_the_changes_and_what_it_requests() {
        let report = report_with_cards(Some(unchanged_cards()));
        let text = update_report_lines(&report, DataLang::Ja, true).join("\n");
        for line in [
            "cards (all): 0 added, 0 changed, 0 removed",
            "keywords.json: unchanged",
            "glossary.json: unchanged",
            "requests to apply: 0 list page, 0 details, 0 images (0 in all)",
            "no change",
            "nothing written (--check)",
        ] {
            assert!(text.contains(line), "{line}: {text}");
        }
        let text = update_report_lines(&report, DataLang::Ja, false).join("\n");
        assert!(!text.contains("nothing written"), "{text}");
    }

    /// 保存してある一覧との比べ方の報告。
    /// 枚数が分かる・分からない・0のとき、形式が違うとき、ローテーションで問うときを見る。
    #[test]
    fn a_probe_reports_the_stored_count_and_the_format() {
        let report = |format: Format, count: i64, stored: Option<StoredComparison>| ProbeReport {
            format,
            count,
            sets: vec![("10000".to_string(), "テスト".to_string())],
            stored,
        };
        let stored = |count: Option<usize>, format: &str, same_format: bool| StoredComparison {
            count,
            format: Some(format.to_string()),
            same_format,
            added_sets: Vec::new(),
            removed_sets: Vec::new(),
            renamed_sets: Vec::new(),
        };
        let text = probe_lines(
            &report(Format::All, 4, Some(stored(Some(4), "all", true))),
            DataLang::Ja,
        )
        .join("\n");
        assert!(
            text.contains("total (all): 4 cards (stored list 4 cards, +0)"),
            "{text}"
        );
        assert!(text.contains("set names: 1 sets (10000 テスト)"), "{text}");
        assert!(
            text.contains("the set list matches the stored one"),
            "{text}"
        );
        assert!(text.contains("nothing written (--probe)"), "{text}");

        let text = probe_lines(
            &report(Format::All, 4, Some(stored(None, "all", true))),
            DataLang::Ja,
        )
        .join("\n");
        assert!(
            text.contains("(stored count unknown; not compared)"),
            "{text}"
        );

        let text = probe_lines(
            &report(Format::All, 96, Some(stored(Some(0), "all", true))),
            DataLang::Ja,
        )
        .join("\n");
        assert!(text.contains("(stored list 0 cards, +96)"), "{text}");

        let text = probe_lines(
            &report(Format::All, 100, Some(stored(Some(49), "rotation", false))),
            DataLang::Ja,
        )
        .join("\n");
        assert!(
            text.contains(
                "total (all): 100 cards (stored list: 49 cards; format rotation; not compared)"
            ),
            "{text}"
        );
        assert!(!text.contains("the set list matches"), "{text}");

        let text = probe_lines(
            &report(Format::Rotation, 49, Some(stored(Some(4), "all", false))),
            DataLang::Ja,
        )
        .join("\n");
        assert!(text.contains("rotation count: 49 cards"), "{text}");
        assert!(
            text.contains(
                "total: not known from this request (another probe with --format all; stored list: 4 cards (all))"
            ),
            "{text}"
        );
    }

    /// 変換できなかった一覧の知らせは、書いたのか手元のままかでファイルの言い方が変わる。
    #[test]
    fn the_shape_notice_names_the_stored_or_written_list() {
        let stored = outcome_with_check_failure(false);
        let text = applied_lines(&stored, Path::new("fetched"), DataLang::Ja).join("\n");
        assert!(
            text.contains("the stored cards.json does not convert"),
            "{text}"
        );
        assert!(
            !text.contains("the written cards.json does not convert"),
            "{text}"
        );
        assert!(text.contains("unknown class"), "{text}");

        let written = outcome_with_check_failure(true);
        let text = applied_lines(&written, Path::new("fetched"), DataLang::Ja).join("\n");
        assert!(
            text.contains("the written cards.json does not convert"),
            "{text}"
        );
    }

    /// 取り込みで取れなかった詳細か、変換できなかった一覧があれば1、無ければ0。
    #[test]
    fn an_outcome_that_is_not_ok_ends_with_one() {
        assert_eq!(
            exit_code(&ApplyOutcome {
                cards: None,
                terms: None,
                faq: None,
            }),
            0
        );
        assert_eq!(exit_code(&outcome_with_failed_detail()), 1);
        assert_eq!(exit_code(&outcome_with_check_failure(false)), 1);
    }

    /// 止まったときは `abort::message` の文を書いて1で終わる。
    #[test]
    fn an_aborted_fetch_prints_the_reason_and_ends_with_one() {
        let error = SiteError::Stored("cannot read fetched/cards.json: gone".to_string());
        let mut out = Vec::new();
        assert_eq!(aborted(&error, DataLang::En, &mut out), 1);
        let text = String::from_utf8(out).expect("utf-8");
        assert!(text.contains("fetch aborted"), "{text}");
        assert!(
            text.contains("cannot read fetched/cards.json: gone"),
            "{text}"
        );
        assert!(text.contains("cards_en.json and history_en/"), "{text}");
    }

    /// 引数の誤りは、理由を書いて2で終わる。
    #[test]
    fn a_usage_error_prints_the_reason_and_ends_with_two() {
        let mut err = Vec::new();
        assert_eq!(usage_error("the site is gone", &mut err), 2);
        assert_eq!(String::from_utf8(err).expect("utf-8"), "the site is gone\n");
    }

    /// 取得・`--check`・`--probe` の成功は0で終わる。
    /// `--probe`・`--check` が書かないことを、取得が書いた `cards.json` のバイト列が変わらないことで見る。
    #[test]
    fn successful_fetches_checks_and_probes_end_with_zero() {
        let scratch = Scratch::new("success");
        let site = scratch.site();
        let run_with = |extra: &[&str]| {
            let mut out = Vec::new();
            let mut err = Vec::new();
            let code = run(scratch.cli(&site, extra), &mut out, &mut err);
            (
                code,
                String::from_utf8(out).expect("utf-8"),
                String::from_utf8(err).expect("utf-8"),
            )
        };

        let (code, text, err) = run_with(&[]);
        assert_eq!(code, 0, "{err}{text}");
        let cards = scratch.out.join("cards.json");
        let fetched = fs::read(&cards).expect("the fetch wrote cards.json");

        // 取った後に回し、保存した一覧を読んで比べることを見る。
        let (code, text, err) = run_with(&["--probe"]);
        assert_eq!(code, 0, "{err}{text}");
        assert!(
            text.contains("total (all): 1 cards (stored list 1 cards, +0)"),
            "{text}"
        );
        assert!(
            text.contains("the set list matches the stored one"),
            "{text}"
        );
        assert!(text.contains("nothing written (--probe)"), "{text}");

        let (code, text, err) = run_with(&["--check"]);
        assert_eq!(code, 0, "{err}{text}");
        assert!(text.contains("no change"), "{text}");
        assert!(text.contains("nothing written (--check)"), "{text}");
        assert_eq!(
            fs::read(&cards).expect("cards.json"),
            fetched,
            "--probe or --check rewrote cards.json"
        );
    }
}
