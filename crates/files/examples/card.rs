//! 取得したカードデータを名前・スタイル名・文面・カードIDで検索する。
//!
//! ```text
//! cargo run -q -p cardsim-files --example card -- 10553310                  # カードIDで引く
//! cargo run -q -p cardsim-files --example card -- --text "攻撃していない"     # 文面から探す
//! ```
//!
//! クエリはカード名・スタイル名の部分一致で検索する。
//! `--text` は効果文も検索する。
//! `--exact` は名前の完全一致。
//! クレストは「クレスト：…」の名前で検索できる。
//! `--data PATH` で入力ファイルを指定する（既定は `data/fetched/cards.json`）。
//! `--class Forest` と `--rotation` で対象を絞る。
//! 絞り込みを指定した場合はクエリを省略して対象カードをすべて列挙できる。
//! 入力ファイルの隣に `cards_en.json` があれば、英語名とタイプの英語名も並べて出す。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its output"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::Parser;
use serde_json::Value;

use cardsim_core::CardId;
use cardsim_data::CardMeta;
use cardsim_raw::markup;

#[derive(Parser)]
#[command(
    name = "card",
    about = "Search the fetched card data by name, style name, effect text or card id"
)]
struct Cli {
    #[arg(value_name = "name|text|id", required_unless_present_any = ["class", "rotation"], help = "Card names, style names, effect texts or card ids to look up (all cards that match the filters when omitted)")]
    queries: Vec<String>,
    #[arg(long, help = "Search the effect texts too")]
    text: bool,
    #[arg(long, help = "Match the whole name")]
    exact: bool,
    #[arg(
        long,
        value_name = "PATH",
        help = "Input file (default: fetched/cards.json under the data root)"
    )]
    data: Option<PathBuf>,
    #[arg(
        long,
        value_name = "NAME",
        help = "Only the cards of this class (e.g. Forest)"
    )]
    class: Option<String>,
    #[arg(long, help = "Only the cards in the rotation format")]
    rotation: bool,
}

fn main() {
    let Cli {
        mut queries,
        text: in_text,
        exact,
        data,
        class,
        rotation,
    } = Cli::parse();
    if queries.is_empty() {
        queries.push(String::new());
    }
    let keep = |m: &CardMeta| {
        class
            .as_deref()
            .is_none_or(|c| format!("{:?}", m.def.class).eq_ignore_ascii_case(c))
            && (!rotation || m.rotation)
    };
    let data = data.unwrap_or_else(|| {
        cardsim_files::DataDirs::from_env(None)
            .unwrap_or_else(|error| {
                eprintln!("{error}");
                std::process::exit(2);
            })
            .cards_json(cardsim_data::DataLang::Ja)
    });
    let catalog = match cardsim_files::load_catalog(&data) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("cannot load {}: {e}", data.display());
            std::process::exit(1);
        }
    };
    let english = english_next_to(&data);

    for q in &queries {
        let hits: Vec<&CardMeta> = match q.parse::<u32>() {
            Ok(id) => catalog.get(CardId::new(id)).into_iter().collect(),
            Err(_) => catalog
                .iter()
                .filter(|m| matches(m, q, exact, in_text) && keep(m))
                .collect(),
        };
        if hits.is_empty() {
            println!("{q}: no match");
        }
        for m in hits {
            print_card(m, catalog.rarity(m.def.id), english.as_ref());
        }
    }
}

/// 英語版の一覧（入力ファイルの隣の `cards_en.json`）から読む、カードIDごとの英語名とタイプの英語名。
struct English {
    names: BTreeMap<u32, String>,
    tribes: BTreeMap<u32, Vec<String>>,
}

/// `data` の隣の `cards_en.json`。無いか読めなければ `None`（英語名は出さない）。
fn english_next_to(data: &Path) -> Option<English> {
    let path = data.parent()?.join("cards_en.json");
    if !path.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let tribe_names = value.get("tribe_names").and_then(Value::as_object);
    let details = value.get("card_details").and_then(Value::as_object)?;
    let mut names = BTreeMap::new();
    let mut tribes = BTreeMap::new();
    for (key, card) in details {
        let Ok(id) = key.parse::<u32>() else {
            continue;
        };
        let Some(common) = card.get("common") else {
            continue;
        };
        let name = common
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty());
        if let Some(name) = name {
            names.insert(id, name.to_string());
        }
        let tribe_list: Vec<String> = common
            .get("tribes")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_u64)
                    .filter(|tribe| *tribe != 0)
                    .filter_map(|tribe| {
                        tribe_names
                            .and_then(|names| names.get(&tribe.to_string()))
                            .and_then(Value::as_str)
                            .filter(|name| !name.trim().is_empty() && *name != "-")
                            .map(str::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !tribe_list.is_empty() {
            tribes.insert(id, tribe_list);
        }
    }
    Some(English { names, tribes })
}

fn matches(m: &CardMeta, q: &str, exact: bool, in_text: bool) -> bool {
    let name_hit = |name: &str| if exact { name == q } else { name.contains(q) };
    name_hit(&m.def.name)
        || m.styles.iter().any(|s| name_hit(&s.name))
        || (in_text
            && (markup(&m.text).contains(q)
                || m.evo_text.as_ref().is_some_and(|t| markup(t).contains(q))))
}

fn print_card(m: &CardMeta, rarity: Option<cardsim_core::Rarity>, english: Option<&English>) {
    let d = &m.def;
    let tribes = if m.tribes.is_empty() {
        "no tribes".to_string()
    } else {
        m.tribes.join(", ")
    };
    println!(
        "== {} [{:?} {:?}] cost {} {}/{} {} {} id={}{}{}",
        d.name,
        d.class,
        d.kind,
        d.cost,
        d.atk,
        d.life,
        tribes,
        rarity.map_or("rarity?".to_string(), |r| r.name().to_string()),
        d.id.raw(),
        if m.is_token { " token" } else { "" },
        if m.rotation { " rotation" } else { "" },
    );
    if let Some(name) = english.and_then(|english| english.names.get(&d.id.raw())) {
        match english.and_then(|english| english.tribes.get(&d.id.raw())) {
            Some(tribes) => println!("   en: {name} ({})", tribes.join(", ")),
            None => println!("   en: {name}"),
        }
    }
    for s in &m.styles {
        println!("   style: {}", s.name);
    }
    for line in markup(&m.text).lines() {
        println!("   {line}");
    }
    if let Some(faith) = &m.faith_text {
        for line in markup(faith).lines() {
            println!("   [faith] {line}");
        }
    }
    for f in &d.alt_forms {
        println!("   [other forms (accelerate, crystal)] id={f}");
    }
    if let Some(evo) = m.evo_text.as_ref().filter(|e| **e != m.text) {
        for line in markup(evo).lines() {
            println!("   [evo] {line}");
        }
    }
}
