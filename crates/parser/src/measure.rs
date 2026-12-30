//! `measure` モード：全文を読めたかと、スクリプトとの一致を集計する。

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use cardsim_core::CardId;
use cardsim_data::{CardCatalog, CardMeta};

use crate::allowlist;
use crate::check::{
    AbilityCountNumbers, CardResult, Row, check_one, faith_text_unread, ids_line,
    print_tally_problems, tally_problems, tally_rows, tally_scopes,
};
use crate::compare::{self, Verdict};
use crate::names::Names;
use crate::parse;
use crate::selection::{Scope, Selection, TargetCard, load, scope_line, selected};

pub fn measure(data: &str, selection: &Selection) -> i32 {
    let (catalog, names, targets) = load(data);
    let allow = match allowlist::Allowlist::load() {
        Ok(allow) => allow,
        Err(reason) => {
            eprintln!("{}: {reason}", allowlist::FILE);
            return 2;
        }
    };
    let cards = selected(&targets, &catalog, selection);
    let without_script = cards_without_script(&catalog, &targets, selection);
    println!("== probe measure ==");
    println!(
        "scope: {}",
        scope_line(
            selection,
            &cards,
            &targets,
            without_script.as_ref().map(Vec::len)
        )
    );

    let start = Instant::now();
    let results: Vec<(&TargetCard, CardResult)> = cards
        .iter()
        .map(|card| (*card, check_one(card, &names)))
        .collect();
    let elapsed = start.elapsed();

    // 範囲は対象を分ける：データがローテーションの印を付けたカードは、クレストか別の形（それ自身の記録）でなければ「ローテーション」に入る。
    // `--rotation-only` はデータの印をそのまま使うので、ローテーションのカードのクレストと別の形も含む。
    println!("\n-- by scope --");
    println!(
        "  {:<12} {:>5} {:>6} {:>10} {:>5} {:>8} {:>11} {:>6} {:>10}",
        "scope",
        "cards",
        "exact",
        "exact&read",
        "read",
        "partial",
        "unsupported",
        "wrong",
        "abilities"
    );
    let mut rows: Vec<Row> = Vec::with_capacity(results.len());
    let mut unread_exact: Vec<CardId> = Vec::new();
    for (card, (check, failures, _)) in &results {
        let read = failures.is_empty();
        rows.push(Row::new(card, check, read, &allow));
        if !read && check.verdict == Verdict::Exact {
            unread_exact.push(card.meta.def.id);
        }
    }
    let per_scope = tally_scopes(&rows);
    let total = tally_rows(&rows);
    for scope in Scope::ALL {
        let Some(n) = per_scope.get(&scope) else {
            continue;
        };
        println!(
            "  {:<12} {:>5} {:>6} {:>10} {:>5} {:>8} {:>11} {:>6} {:>10}",
            scope.name(),
            n.cards,
            n.exact,
            n.exact_read,
            n.read,
            n.partial,
            n.unsupported,
            n.wrong,
            n.abilities
        );
    }
    println!(
        "  {:<12} {:>5} {:>6} {:>10} {:>5} {:>8} {:>11} {:>6} {:>10}",
        "total",
        total.cards,
        total.exact,
        total.exact_read,
        total.read,
        total.partial,
        total.unsupported,
        total.wrong,
        total.abilities
    );

    // 比較する欄が一致すること（`exact`）と、文面を最後まで読めたこと（`read`）は別。全文解析の完全一致を読むときは `exact & read` を使う。
    println!("\n-- the whole text and the comparison --");
    println!("  cards: {}", total.cards);
    println!(
        "  read completely: {}  (with an unread part left {})",
        total.read,
        total.cards - total.read
    );
    println!(
        "  exact (the compared fields agree): {} ({:.1}%)",
        total.exact,
        percent(total.exact, total.cards)
    );
    println!("    exact and read completely: {}", total.exact_read);
    println!(
        "    exact with an unread part left (not a full match): {}{}",
        total.exact_unread,
        ids_suffix(&unread_exact)
    );
    println!(
        "  {}: {} entries (used {}, the cards on the allowlist that differ)",
        allowlist::FILE,
        allow.iter().count(),
        total.allowlisted
    );
    println!(
        "  read completely, differs from the script, not in the allowlist: {}",
        total.unapproved
    );
    let problems = tally_problems(&per_scope, &total);
    print_tally_problems(&total, &problems);

    println!("\n-- verdicts --");
    println!(
        "  exact: {} ({:.1}%)",
        total.exact,
        percent(total.exact, total.cards)
    );
    println!("  partial: {}", total.partial);
    println!("  unsupported: {}", total.unsupported);
    println!(
        "  wrong: {} (of which read completely {})",
        total.wrong, total.wrong_read
    );
    if !problems.is_empty() {
        return 2;
    }

    // 両側の能力の数（同じトリガーの統合の前）。すべて読めていれば違い、未読の区切りが残っていれば未対応の部分がそう見える。
    // その区切りは能力を作らないので、2つを別に数える。
    println!("\n-- ability counts (script / parsed, before the same-trigger merge) --");
    let mut counts = AbilityCountNumbers::default();
    let mut count_ids: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for (card, (check, failures, _)) in &results {
        let id = card.meta.def.id.to_string();
        if !check.counts.differ() {
            counts.same += 1;
            continue;
        }
        let key = if failures.is_empty() {
            counts.read_differ += 1;
            "read completely (differences)"
        } else {
            counts.unsupported_differ += 1;
            "with an unread part left (not a difference)"
        };
        count_ids.entry(key).or_default().push(id);
    }
    println!("  same count: {}", counts.same);
    println!(
        "  differ, read completely (differences): {}",
        counts.read_differ
    );
    println!(
        "  differ, with an unread part left (not a difference): {}",
        counts.unsupported_differ
    );
    for (key, ids) in &count_ids {
        println!("  {key}: {}", ids.join(" "));
    }

    println!("\n-- per field (cards whose field equals the script) --");
    let mut fields = [0usize; 8];
    for (_, (check, _, _)) in &results {
        for (i, equal) in check.fields.as_array().iter().enumerate() {
            if *equal {
                fields[i] += 1;
            }
        }
    }
    for (i, name) in compare::Fields::NAMES.iter().enumerate() {
        println!(
            "  {name}: {}/{} ({:.1}%)",
            fields[i],
            results.len(),
            percent(fields[i], results.len())
        );
    }

    println!("\n-- per trigger (target abilities matched by the parsed one at the same index) --");
    let mut triggers: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (_, (check, _, _)) in &results {
        for (name, equal) in &check.ability_matches {
            let entry = triggers.entry(name.clone()).or_default();
            entry.0 += 1;
            entry.1 += usize::from(*equal);
        }
    }
    let mut triggers: Vec<_> = triggers.into_iter().collect();
    triggers.sort_by_key(|(_, (total, _))| std::cmp::Reverse(*total));
    for (name, (total, matched)) in triggers {
        println!("  {matched:4}/{total:4} {name}");
    }

    println!("\n-- unsupported wording types (top 30) --");
    let mut unsupported: BTreeMap<String, (usize, u32)> = BTreeMap::new();
    for (card, (_, failures, _)) in &results {
        for reason in failures {
            let entry = unsupported
                .entry(reason.clone())
                .or_insert((0, card.meta.def.id.raw()));
            entry.0 += 1;
        }
    }
    let mut unsupported: Vec<_> = unsupported.into_iter().collect();
    unsupported.sort_by_key(|(_, (n, _))| std::cmp::Reverse(*n));
    for (reason, (n, id)) in unsupported.iter().take(30) {
        println!("  {n:4} {reason} (e.g. {id})");
    }

    println!("\n-- wrong (a produced tree or field that differs) --");
    let mut wrongs: BTreeMap<String, (usize, u32)> = BTreeMap::new();
    let mut wrong_complete: Vec<CardId> = Vec::new();
    let mut wrong_incomplete: Vec<CardId> = Vec::new();
    for (card, (check, failures, _)) in &results {
        if check.verdict != Verdict::Wrong {
            continue;
        }
        if failures.is_empty() {
            wrong_complete.push(card.meta.def.id);
        } else {
            wrong_incomplete.push(card.meta.def.id);
        }
        for category in &check.wrong {
            let entry = wrongs
                .entry(category.clone())
                .or_insert((0, card.meta.def.id.raw()));
            entry.0 += 1;
        }
    }
    let mut wrongs: Vec<_> = wrongs.into_iter().collect();
    wrongs.sort_by_key(|(_, (n, _))| std::cmp::Reverse(*n));
    for (category, (n, id)) in wrongs.iter().take(30) {
        println!("  {n:4} {category} (e.g. {id})");
    }
    // `check` は能力の違いを完全に読めたカードだけで報告する。未読の文は失敗として記録され、能力の違いを作る。
    println!(
        "  wrong cards: {} (read completely {}, with an unsupported part {})",
        wrong_complete.len() + wrong_incomplete.len(),
        wrong_complete.len(),
        wrong_incomplete.len()
    );
    let ids = |ids: &[CardId]| {
        ids.iter()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    };
    println!("  ids (read completely): {}", ids(&wrong_complete));
    println!(
        "  ids (with an unsupported part): {}",
        ids(&wrong_incomplete)
    );

    println!("\n-- rules n → cards exact --");
    let total_rules = parse::rule_count();
    for n in 0..=total_rules {
        parse::set_rule_limit(n);
        let exact = cards
            .iter()
            .filter(|card| {
                let (check, _, _) = check_one(card, &names);
                check.verdict == Verdict::Exact
            })
            .count();
        println!("  {n:2} {exact:4}");
    }
    parse::set_rule_limit(usize::MAX);
    parse::reset_rule_uses();
    for card in &cards {
        let _ = parse::parse_card(&card.meta, &names);
    }

    println!("\n-- rule uses (sentences matched with all rules on) --");
    for (i, (name, uses)) in parse::rule_uses().iter().enumerate() {
        println!("  {:2} {:28} {uses}", i + 1, name);
    }

    if let Some(without_script) = &without_script {
        print!("{}", cards_without_script_section(without_script, &names));
    }

    println!("\n-- time (full parse, release, 3 runs) --");
    let mut times = Vec::new();
    for _ in 0..3 {
        let start = Instant::now();
        for card in &cards {
            let _ = parse::parse_card(&card.meta, &names);
        }
        times.push(start.elapsed());
    }
    times.sort();
    println!("  median: {:?} (first measured run {elapsed:?})", times[1]);
    0
}

/// データのカードのうち、スクリプトが無く、選択に適合するもの（`draft` と同じ選び方）。
/// 読むのは `--set` のときだけで、ほかは `None`。スクリプトのあるカードが0枚の弾でも、その弾の文面を数えられる。
fn cards_without_script<'a>(
    catalog: &'a CardCatalog,
    targets: &[TargetCard],
    selection: &Selection,
) -> Option<Vec<&'a CardMeta>> {
    if selection.sets.is_empty() {
        return None;
    }
    let scripted: BTreeSet<CardId> = targets.iter().map(|card| card.meta.def.id).collect();
    Some(
        catalog
            .iter()
            .filter(|meta| selection.matches(catalog, meta) && !scripted.contains(&meta.def.id))
            .collect(),
    )
}

/// スクリプトの無いカードを `parse_card` に通し、スクリプトとは比べずに集計した節。
/// 未対応の型と、【信仰】の文面が読めないカードを出す。
fn cards_without_script_section(cards: &[&CardMeta], names: &Names) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    // `String` への書き込みは失敗しない。
    let _ = writeln!(text, "\n-- cards without a script (parse only) --");
    let _ = writeln!(text, "  cards: {}", cards.len());
    if cards.is_empty() {
        return text;
    }
    let mut read = 0usize;
    let mut unsupported: BTreeMap<String, (usize, u32)> = BTreeMap::new();
    let mut faith_unread: Vec<CardId> = Vec::new();
    for meta in cards {
        let outcome = parse::parse_card(meta, names);
        if outcome.failures.is_empty() {
            read += 1;
        }
        for failure in &outcome.failures {
            let entry = unsupported
                .entry(failure.reason.clone())
                .or_insert((0, meta.def.id.raw()));
            entry.0 += 1;
        }
        if faith_text_unread(meta, &outcome) {
            faith_unread.push(meta.def.id);
        }
    }
    let _ = writeln!(
        text,
        "  read completely: {} ({:.1}%)",
        read,
        percent(read, cards.len())
    );
    let _ = writeln!(text, "  unsupported wording types (top 30):");
    let mut unsupported: Vec<_> = unsupported.into_iter().collect();
    unsupported.sort_by_key(|(_, (n, _))| std::cmp::Reverse(*n));
    for (reason, (n, id)) in unsupported.iter().take(30) {
        let _ = writeln!(text, "  {n:4} {reason} (e.g. {id})");
    }
    let _ = writeln!(
        text,
        "  faith texts that do not read: {}{}",
        faith_unread.len(),
        ids_suffix(&faith_unread)
    );
    text
}

/// 割合（0除算を避ける）。
fn percent(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.0
    } else {
        100.0 * part as f64 / whole as f64
    }
}
/// 括弧の後ろに足す id の並び。空なら何も足さない。
fn ids_suffix(ids: &[CardId]) -> String {
    if ids.is_empty() {
        String::new()
    } else {
        format!(" ({})", ids_line(ids))
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    /// 作り物のカタログの弾。データに無い番号。
    const SET: u32 = 10011;

    /// 文法が対応する文だけを持ち、全文を読めるフォロワー。
    const READ_WHOLE: u32 = 5550110;

    /// 未対応の文を1つ持つアミュレット。
    const UNSUPPORTED: u32 = 5550210;

    /// 文面は読めるが、【信仰】の文面を読めないスペル。
    /// 信仰の紐づけはカタログの形では公式の形の8桁の id が要るので、読み込んだ後のカードに文面を足す（`faith_text_of`）。
    const FAITH_UNREAD: u32 = 5550310;

    /// スクリプトの無いカード3枚を持つカタログ。
    /// `READ_WHOLE`・`UNSUPPORTED`・`FAITH_UNREAD` はどれもこの弾のカードで、`cardsim_cards::scripted()` には無い。
    fn catalog_json() -> String {
        format!(
            r#"{{
        "card_details": {{
            "{READ_WHOLE}": {{
                "common": {{
                    "card_id": {READ_WHOLE},
                    "name": "読める文のフォロワー",
                    "class": 2,
                    "type": 1,
                    "cost": 2,
                    "atk": 2,
                    "life": 2,
                    "is_token": false,
                    "is_include_rotation": true,
                    "skill_text": "【ファンファーレ】自分のデッキから9枚を引く。",
                    "card_set_id": {SET}
                }}
            }},
            "{UNSUPPORTED}": {{
                "common": {{
                    "card_id": {UNSUPPORTED},
                    "name": "未対応の文のアミュレット",
                    "class": 2,
                    "type": 2,
                    "cost": 1,
                    "atk": 0,
                    "life": 0,
                    "is_token": false,
                    "is_include_rotation": true,
                    "skill_text": "このカードは未対応の言い回しをする。",
                    "card_set_id": {SET}
                }}
            }},
            "{FAITH_UNREAD}": {{
                "common": {{
                    "card_id": {FAITH_UNREAD},
                    "name": "信仰を読めないスペル",
                    "class": 2,
                    "type": 4,
                    "cost": 1,
                    "atk": 0,
                    "life": 0,
                    "is_token": false,
                    "is_include_rotation": true,
                    "skill_text": "自分のデッキから1枚を引く。",
                    "card_set_id": {SET}
                }}
            }}
        }},
        "tribe_names": {{}},
        "specific_effect_card_info": {{}}
    }}"#
        )
    }

    /// `FAITH_UNREAD` に、文法が読めない【信仰】の文面を足す。
    fn faith_text_of(meta: &CardMeta) -> CardMeta {
        let mut meta = meta.clone();
        if meta.def.id == CardId::new(FAITH_UNREAD) {
            meta.faith_text = Some(
                cardsim_raw::card_text("知らない信仰の文面。").expect("the sample has a card text"),
            );
        }
        meta
    }

    /// テスト用のカタログを書き込む前に、同名のディレクトリが残っていれば削除する。
    fn catalog_file(tag: &str) -> (PathBuf, String) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join("probe-measure-unscripted")
            .join(format!("{tag}-{}", std::process::id()));
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("cannot remove {}: {error}", dir.display()),
        }
        std::fs::create_dir_all(&dir).expect("target/tmp");
        let catalog = dir.join("cards.json");
        std::fs::write(&catalog, catalog_json()).expect("write the test catalog");
        let data = catalog.to_str().expect("utf-8 path").to_string();
        (dir, data)
    }

    /// `--set` のときは、データにあってスクリプトの無いカードも `parse_card` に通し、節に、読めた枚数・未対応の型・【信仰】の未読を出す。
    /// 範囲の行にもスクリプトの無いカードの数が出る。
    #[test]
    fn measure_set_reads_the_cards_without_a_script() {
        let (dir, data) = catalog_file("set");
        let (catalog, names, targets) = load(&data);
        let _ = std::fs::remove_dir_all(&dir);
        let selection = Selection {
            sets: vec![SET],
            rotation_only: false,
        };
        let cards = selected(&targets, &catalog, &selection);
        let without = cards_without_script(&catalog, &targets, &selection).expect("with --set");
        // 選んだ弾のスクリプトのあるカードは0枚（作り物のデータにスクリプトのあるカードは無い）。
        assert_eq!(
            scope_line(&selection, &cards, &targets, Some(without.len())),
            "set 10011 (0 of 0 scripted cards, 3 without a script)"
        );
        let with_faith: Vec<CardMeta> = without.iter().map(|meta| faith_text_of(meta)).collect();
        let with_faith: Vec<&CardMeta> = with_faith.iter().collect();
        let section = cards_without_script_section(&with_faith, &names);
        // 3枚のうち、本文を読めたのは文法が対応する文を持つ2枚（READ_WHOLE と FAITH_UNREAD）。
        assert!(section.contains("  cards: 3\n"), "{section}");
        assert!(
            section.contains("  read completely: 2 (66.7%)\n"),
            "{section}"
        );
        // 未対応の文は `UNSUPPORTED` の1つだけ。
        assert!(
            section.contains("  unsupported wording types (top 30):\n"),
            "{section}"
        );
        let table = section
            .lines()
            .find(|line| line.contains(&format!("(e.g. {UNSUPPORTED})")))
            .unwrap_or_else(|| {
                panic!("the unsupported type of {UNSUPPORTED} is not listed:\n{section}")
            });
        assert!(table.trim_start().starts_with("1 "), "{table}");
        // 【信仰】の文面があるのに読めないのは FAITH_UNREAD の1枚。
        assert!(
            section.contains(&format!(
                "  faith texts that do not read: 1 ({FAITH_UNREAD})"
            )),
            "{section}"
        );
        // スクリプトのあるカードが0枚でも、割合の欄に壊れた数を出さない。割合はどれも `percent` で出す。
        assert_eq!(percent(0, 0), 0.0);
        assert!(!section.contains("NaN"), "{section}");
    }

    /// `--set` が無ければ、スクリプトの無いカードは選ばれず、節も出ない。
    #[test]
    fn measure_without_a_set_leaves_the_old_output() {
        let (dir, data) = catalog_file("all");
        let (catalog, _names, targets) = load(&data);
        let _ = std::fs::remove_dir_all(&dir);
        let selection = Selection::default();
        let cards = selected(&targets, &catalog, &selection);
        let without = cards_without_script(&catalog, &targets, &selection);
        assert!(without.is_none());
        assert_eq!(
            scope_line(&selection, &cards, &targets, without.as_ref().map(Vec::len)),
            "all scripted cards (0)"
        );
    }
}
