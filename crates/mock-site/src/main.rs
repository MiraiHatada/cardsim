//! `cargo run -p cardsim-mock-site -- [--data data] [--data-b out/next] [--port 8787]
//!   [--version <stamp>] [--fault <kind>] [--verbose]`
//!
//! 公式サイトの応答を再現するローカルのサーバー。
//! Ctrl+Cで停止する。
//! `data/fetched/` または `--version` で指定した `data/fetched/history/` のデータを読み込む。
//! 取得済みデータを変更せず、応答に含まれる公式データはGitで追跡しない。
//!
//! `--data-b` は次の版のデータを足す。`/__mock/switch?to=b` でそちらを返す。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the server entry point prints its address"
)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use clap::Parser;

use cardsim_mock_site::{Fault, MockSite, Options};

fn main() -> ExitCode {
    let options = Cli::parse().into_options();

    let data_dir = options.data_dir.clone();
    let data_dir_b = options.data_dir_b.clone();
    let site = match MockSite::start(options) {
        Ok(site) => site,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::from(2);
        }
    };

    let summary = site.summary();
    let number = |key: &str| {
        summary
            .get(key)
            .and_then(serde_json::value::Value::as_u64)
            .unwrap_or(0)
    };
    let url = site.url().to_string();
    println!("cardsim mock site (for tests)");
    println!("  URL:          {url}");
    println!(
        "  data:         {}/fetched (version: {})",
        data_dir.display(),
        site.version()
    );
    if let Some(dir) = &data_dir_b {
        println!(
            "  next (B):     {}/fetched (/__mock/switch?to=b switches)",
            dir.display()
        );
    }
    println!(
        "  contents:     cards {} (listed {}, rotation {}) / details {} / images {} / glossary {} / keywords {} / FAQ {}",
        number("cards"),
        number("listed"),
        number("rotation"),
        number("details"),
        number("images"),
        number("glossary"),
        number("keywords"),
        number("faq"),
    );
    println!();
    println!("  point the fetch commands at it:");
    println!(
        "    cargo run -p cardsim-fetch --example fetch-cards -- --base-url {url} --out <scratch dir> --delay 0"
    );
    println!(
        "    cargo run -p cardsim-fetch --example fetch-faq -- fetch --site-url {url} --microcms-base {url}/api/v1 --out <scratch dir>/faq.json --delay 0"
    );
    println!(
        "  probe only:    cargo run -p cardsim-fetch --example fetch-cards -- --probe --base-url {url}"
    );
    println!("  request counts: {url}/__mock/stats");
    if data_dir_b.is_some() {
        println!(
            "  switch:        {url}/__mock/switch?to=b (now) / __mock/switch?to=b&at=3 (from the 3rd request)"
        );
    }
    println!(
        "  faults:        {url}/__mock/fault?kind=slow&ms=1500 (kind=none clears; kinds: slow / error / busy / truncate / rename)"
    );
    println!("  stop:          Ctrl+C");
    println!();

    loop {
        thread::sleep(Duration::from_secs(3600));
    }
}

#[derive(Parser)]
#[command(
    name = "cardsim-mock-site",
    about = "Local mock of the official site (for tests). Stops with Ctrl+C"
)]
struct Cli {
    #[arg(
        long,
        value_name = "dir",
        help = "Data directory (default: data; reads data/fetched/)"
    )]
    data: Option<PathBuf>,
    #[arg(
        long,
        value_name = "dir",
        help = "Data of the next version (B); /__mock/switch?to=b serves it"
    )]
    data_b: Option<PathBuf>,
    #[arg(
        long,
        value_name = "number",
        help = "Port to listen on (default: 8787; 0 picks a free one)"
    )]
    port: Option<u16>,
    #[arg(
        long,
        value_name = "stamp",
        help = "Stamp prefix of an old data/fetched/history/ file (default: current)"
    )]
    version: Option<String>,
    #[arg(long, value_name = "kind", value_parser = Fault::parse, help = "Reproduce a failure (slow:1500 / error:500 / busy:1:429 / truncate:10 / rename:card_details:cardDetails)")]
    fault: Option<Fault>,
    #[arg(long, help = "Print every answer")]
    verbose: bool,
}

impl Cli {
    /// 指定のない欄は `Options::default` の既定値のままにする。
    fn into_options(self) -> Options {
        let mut options = Options::default();
        if let Some(data) = self.data {
            options.data_dir = data;
        }
        options.data_dir_b = self.data_b;
        if let Some(port) = self.port {
            options.port = port;
        }
        options.version = self.version;
        options.fault = self.fault;
        options.verbose = self.verbose;
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    /// clap の宣言の整合を確かめる（組み合わせごとには叩かない）。
    #[test]
    fn the_argument_declaration_is_consistent() {
        Cli::command().debug_assert();
    }
}
