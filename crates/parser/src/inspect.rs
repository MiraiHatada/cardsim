//! カードを一覧・集計・1枚ずつ見るモード（`list`・`stats`・`dump`）。

use std::collections::BTreeMap;

use cardsim_core::CardId;

use crate::allowlist;
use crate::check::{
    Row, Tally, check_one, print_tally_problems, tally_problems, tally_rows, tally_scopes,
};
use crate::selection::{Selection, load, scope_line, selected};

/// カード1枚につき1行と、最後に `measure`・`check` と同じ数え方の集計。
/// 行は同じ `Row` から作るので、集計は `measure` の全体・`check` の1行と同じ数になる。
pub fn list(data: &str, selection: &Selection) -> i32 {
    let (catalog, names, targets) = load(data);
    let allow = match allowlist::Allowlist::load() {
        Ok(allow) => allow,
        Err(reason) => {
            eprintln!("{}: {reason}", allowlist::FILE);
            return 2;
        }
    };
    let cards = selected(&targets, &catalog, selection);
    let triggers = |abilities: &[cardsim_core::Ability]| {
        abilities
            .iter()
            .map(|a| format!("{:?}", a.trigger))
            .collect::<Vec<_>>()
            .join(",")
    };
    println!(
        "{} cards ({})",
        cards.len(),
        scope_line(selection, &cards, &targets, None)
    );
    let mut rows: Vec<Row> = Vec::with_capacity(cards.len());
    for card in &cards {
        let (check, failures, outcome) = check_one(card, &names);
        let read = failures.is_empty();
        rows.push(Row::new(card, &check, read, &allow));
        // 判定の後ろの欄は「全文を読めたか」。`Exact` でも未読が残れば `unread`。
        println!(
            "{:?} {:<12} {:?} {:<6} script=[{}] parsed=[{}] {}",
            card.meta.def.id,
            card.scope.name(),
            check.verdict,
            if read { "read" } else { "unread" },
            triggers(&card.def.abilities),
            triggers(&outcome.card.abilities),
            failures.join(" | ")
        );
    }
    let total = tally_rows(&rows);
    let scopes = tally_scopes(&rows);
    let problems = tally_problems(&scopes, &total);
    print_list_summary(&total);
    print_tally_problems(&total, &problems);
    if problems.is_empty() { 0 } else { 2 }
}

/// `list` の集計（`measure` の全体と同じ欄）。
fn print_list_summary(total: &Tally) {
    println!(
        "\ncards: {}  read: {}  exact: {}  exact&read: {}  partial: {}  unsupported: {}  \
         wrong: {}  allowlist: {}  not in the allowlist: {}",
        total.cards,
        total.read,
        total.exact,
        total.exact_read,
        total.partial,
        total.unsupported,
        total.wrong,
        total.allowlisted,
        total.unapproved
    );
}

pub fn stats(data: &str, selection: &Selection) {
    let (catalog, _, targets) = load(data);
    let cards = selected(&targets, &catalog, selection);
    println!("scope: {}", scope_line(selection, &cards, &targets, None));
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut classes: BTreeMap<String, usize> = BTreeMap::new();
    let mut abilities_hist: BTreeMap<usize, usize> = BTreeMap::new();
    let mut triggers: BTreeMap<String, usize> = BTreeMap::new();
    let mut roots: BTreeMap<String, usize> = BTreeMap::new();
    let mut conds: BTreeMap<String, usize> = BTreeMap::new();
    let mut filters: BTreeMap<String, usize> = BTreeMap::new();
    let mut static_only = 0;
    for card in &cards {
        let (meta, def) = (&card.meta, &card.def);
        *kinds.entry(format!("{:?}", meta.def.kind)).or_default() += 1;
        *classes.entry(format!("{:?}", meta.def.class)).or_default() += 1;
        *abilities_hist.entry(def.abilities.len()).or_default() += 1;
        if def.abilities.is_empty() {
            static_only += 1;
        }
        for ability in &def.abilities {
            *triggers
                .entry(format!("{:?}", ability.trigger))
                .or_default() += 1;
            for shape in shape_of(&ability.effect) {
                *roots.entry(shape).or_default() += 1;
            }
            for cond in root_conds(&ability.effect) {
                *conds.entry(cond).or_default() += 1;
            }
            for choice in &ability.choices {
                let f = format!("{:?}", choice.filter);
                let f = f.split(['(', '{']).next().unwrap_or(&f).to_string();
                *filters.entry(f).or_default() += 1;
            }
        }
    }
    println!("by class: {classes:?}");
    println!("by kind: {kinds:?}");
    println!("ability count histogram: {abilities_hist:?}");
    println!("cards with no abilities (static only): {static_only}");
    print_sorted("triggers", &triggers, 60);
    print_sorted("root effect shapes", &roots, 40);
    print_sorted("root conditions", &conds, 30);
    print_sorted("choice filters", &filters, 25);
}

fn print_sorted(title: &str, map: &BTreeMap<String, usize>, take: usize) {
    let mut v: Vec<_> = map.iter().collect();
    v.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
    println!("{title}:");
    for (name, n) in v.into_iter().take(take) {
        println!("  {n:4} {name}");
    }
}

pub fn dump(data: &str, id: CardId) {
    let (_, names, targets) = load(data);
    let Some(card) = targets.iter().find(|card| card.meta.def.id == id) else {
        println!("{id:?} is not a scripted card with data");
        return;
    };
    let (meta, def) = (&card.meta, &card.def);
    println!(
        "=== {:?} {} {:?} cost {} scope {}",
        meta.def.id,
        meta.def.name,
        meta.def.kind,
        meta.def.cost,
        card.scope.name()
    );
    println!(
        "text:\n{}",
        cardsim_raw::markup(&meta.text).replace("<hr>", "\n---\n")
    );
    if let Some(faith) = &meta.faith_text {
        println!(
            "faith text:\n{}",
            cardsim_raw::markup(faith).replace("<hr>", "\n---\n")
        );
    }
    println!(
        "script: keywords={:?} countdown={:?} unplayable={} spellboost={} faith={:?} enhance={:?}",
        def.keywords, def.countdown, def.unplayable, def.has_spellboost, def.faith, def.enhance
    );
    println!("script abilities ({}):", def.abilities.len());
    for (i, ability) in def.abilities.iter().enumerate() {
        println!("  [{i}] {ability:?}");
    }
    let (check, _failures, outcome) = check_one(card, &names);
    println!(
        "parse: keywords={:?} countdown={:?} unplayable={} spellboost={} faith={:?} enhance={:?}",
        outcome.card.keywords,
        outcome.card.countdown,
        outcome.card.unplayable,
        outcome.card.has_spellboost,
        outcome.card.faith,
        outcome.card.enhance
    );
    println!("parse abilities ({}):", outcome.card.abilities.len());
    for (i, ability) in outcome.card.abilities.iter().enumerate() {
        println!("  [{i}] {ability:?}");
    }
    for failure in &outcome.failures {
        println!("failure (segment {}): {}", failure.segment, failure.reason);
    }
    println!("verdict: {:?}", check.verdict);
    println!("fields: {:?}", check.fields);
    println!("wrong: {:?}", check.wrong);
}

fn shape_of(effect: &cardsim_core::effect::Effect) -> Vec<String> {
    use cardsim_core::effect::Effect;
    let name = |s: &str| s.split(['(', ' ', '{']).next().unwrap_or(s).to_string();
    match effect {
        Effect::Seq(steps) => steps.iter().map(|s| name(&format!("{s:?}"))).collect(),
        other => vec![name(&format!("{other:?}"))],
    }
}

fn root_conds(effect: &cardsim_core::effect::Effect) -> Vec<String> {
    use cardsim_core::effect::Effect;
    let name = |c: &cardsim_core::effect::Cond| {
        let d = format!("{c:?}");
        d.split(['(', ' ', '{']).next().unwrap_or(&d).to_string()
    };
    match effect {
        Effect::If(c, _) => vec![name(c)],
        Effect::Seq(steps) => steps
            .iter()
            .filter_map(|s| match s {
                Effect::If(c, _) => Some(name(c)),
                _ => None,
            })
            .collect(),
        _ => vec![],
    }
}
