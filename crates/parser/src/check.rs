//! カード1枚の照合、モードをまたぐ行と数え方、`check` モード。

use std::collections::BTreeMap;
use std::fmt::Write as _;

use cardsim_core::effect::FaithDef;
use cardsim_core::{CardDef, CardId};
use cardsim_data::CardMeta;

use crate::allowlist;
use crate::compare::{self, Check, Parsed, Target, Verdict};
use crate::names::Names;
use crate::parse;
use crate::selection::{Scope, Selection, TargetCard, load, missing_scripts, scope_line, selected};

/// カードごとのパース結果、照合結果、未読部分。
pub(crate) type CardResult = (Check, Vec<String>, parse::Outcome);

pub fn check_one(card: &TargetCard, names: &Names) -> CardResult {
    let outcome = parse::parse_card(&card.meta, names);
    let check = compare_parsed(&card.meta, &card.def, card.faith, &outcome);
    let failures = outcome
        .failures
        .iter()
        .map(|f| f.reason.clone())
        .collect::<Vec<_>>();
    (check, failures, outcome)
}

/// データに【信仰】の文面があるのに、パーサーが自分の信仰として読めなかったか。
/// 自分の信仰として読む文面があるかは `own_faith_text` の選び方に合わせる。
pub(crate) fn faith_text_unread(meta: &CardMeta, outcome: &parse::Outcome) -> bool {
    parse::own_faith_text(meta).is_some() && outcome.card.faith.is_none()
}

/// 既存のパース結果をスクリプトと照合する。下書きの検査でも同じ結果を使う。
pub(crate) fn compare_parsed(
    meta: &CardMeta,
    def: &CardDef,
    source_faith: Option<FaithDef>,
    outcome: &parse::Outcome,
) -> Check {
    // 別のカードの信仰に紐づくカードは、そのカードの信仰と、リンク先の信仰の文面を比べる[rule:faith.linked]。
    // 自分の信仰を持つカードは自分の信仰を使う。
    let linked = meta
        .def
        .faith_link
        .is_some_and(|owner| owner != meta.def.id);
    let (faith, parsed_faith) = if linked {
        (source_faith, outcome.card.faith_text)
    } else {
        (def.faith, outcome.card.faith)
    };
    let parsed = Parsed {
        abilities: &outcome.card.abilities,
        enhance: &outcome.card.enhance,
        keywords: outcome.card.keywords,
        countdown: outcome.card.countdown,
        unplayable: outcome.card.unplayable,
        has_spellboost: outcome.card.has_spellboost,
        faith: parsed_faith,
        faith_text_unread: faith_text_unread(meta, outcome),
        incomplete: !outcome.failures.is_empty(),
    };
    let target = Target {
        id: def.id,
        abilities: &def.abilities,
        enhance: &def.enhance,
        keywords: def.keywords,
        countdown: def.countdown,
        unplayable: def.unplayable,
        has_spellboost: def.has_spellboost,
        faith,
        faith_link: def.faith_link,
    };
    compare::compare(target, parsed)
}

/// `check` が報告するカード1枚。
/// 印刷された性質の違いは全文を読めたか・許可リストにあるかによらず、能力の木構造の違いは全文を読めて許可リストにないカードだけを入れる。
#[derive(Clone)]
pub(crate) struct Difference {
    pub(crate) id: CardId,
    pub(crate) name: String,
    pub(crate) script: CardDef,
    pub(crate) parsed: parse::Outcome,
    pub(crate) check: Check,
}

/// カード1枚の、モードをまたいで同じ意味の結果。`measure`・`check`・`list` はどれもこの行を作り、同じ `Tally` で数える。
/// 母数（選んだカード）・全文を読めたか・許可リストにあるかは、行を作る `Row::new` の1か所で決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    scope: Scope,
    verdict: Verdict,
    /// `abilities` の欄が一致する。
    abilities: bool,
    /// 文面を最後まで読めた。
    read: bool,
    /// 全文を読めたがスクリプトと違い、許可リストにある。
    allowlisted: bool,
}

impl Row {
    pub(crate) fn new(
        card: &TargetCard,
        check: &Check,
        read: bool,
        allow: &allowlist::Allowlist,
    ) -> Row {
        Row {
            scope: card.scope,
            verdict: check.verdict,
            abilities: check.fields.abilities,
            read,
            allowlisted: read
                && check.verdict != Verdict::Exact
                && allow.get(card.meta.def.id).is_some(),
        }
    }
}

/// カードごとの結果の数え方。`measure`・`check`・`list` はどれもこの型を通す。
/// 母数（対象のカード）と条件（全文を読めたか、許可リストにあるか）を1か所で決めるので、モードをまたいで同じ数を出す。
///
/// `exact` は「比較する欄が一致する」で、全文を読めたことを意味しない。未読の部分が残っていても、その区切りが能力を作らないだけで欄は一致しうる。
/// 全文解析の完全一致は `exact_read` のほうを読む。
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tally {
    pub(crate) cards: usize,
    /// パーサーが文面を最後まで読めた（未読の部分が無い）。
    pub(crate) read: usize,
    pub(crate) exact: usize,
    /// `exact` のうち、全文を読めた。
    pub(crate) exact_read: usize,
    /// `exact` のうち、未読の部分が残る。
    pub(crate) exact_unread: usize,
    pub(crate) partial: usize,
    pub(crate) unsupported: usize,
    pub(crate) wrong: usize,
    /// `wrong` のうち、全文を読めた。
    pub(crate) wrong_read: usize,
    /// 全文を読めたがスクリプトと違い、許可リストにある。
    pub(crate) allowlisted: usize,
    /// 全文を読めたがスクリプトと違い、許可リストにない（`check` が出力する差）。
    pub(crate) unapproved: usize,
    /// `abilities` の欄が一致するカード。
    pub(crate) abilities: usize,
}

impl Tally {
    /// 1枚を数える。
    fn add(&mut self, row: &Row) {
        self.cards += 1;
        if row.read {
            self.read += 1;
        }
        match row.verdict {
            Verdict::Exact => {
                self.exact += 1;
                if row.read {
                    self.exact_read += 1;
                } else {
                    self.exact_unread += 1;
                }
            }
            Verdict::Partial => self.partial += 1,
            Verdict::Unsupported => self.unsupported += 1,
            Verdict::Wrong => {
                self.wrong += 1;
                if row.read {
                    self.wrong_read += 1;
                    if row.allowlisted {
                        self.allowlisted += 1;
                    } else {
                        self.unapproved += 1;
                    }
                }
            }
        }
        if row.abilities {
            self.abilities += 1;
        }
    }

    fn merge(&mut self, other: &Tally) {
        self.cards += other.cards;
        self.read += other.read;
        self.exact += other.exact;
        self.exact_read += other.exact_read;
        self.exact_unread += other.exact_unread;
        self.partial += other.partial;
        self.unsupported += other.unsupported;
        self.wrong += other.wrong;
        self.wrong_read += other.wrong_read;
        self.allowlisted += other.allowlisted;
        self.unapproved += other.unapproved;
        self.abilities += other.abilities;
    }

    /// この数え方の中の恒等式（判定の和・`exact` の内訳・許可リストと差の内訳）。
    fn inconsistencies(&self) -> Vec<String> {
        let mut out = Vec::new();
        let verdicts = self.exact + self.partial + self.unsupported + self.wrong;
        if self.cards != verdicts {
            out.push(format!("cards {} != verdicts {}", self.cards, verdicts));
        }
        if self.exact != self.exact_read + self.exact_unread {
            out.push(format!(
                "exact {} != read {} + unread {}",
                self.exact, self.exact_read, self.exact_unread
            ));
        }
        if self.wrong_read != self.allowlisted + self.unapproved {
            out.push(format!(
                "wrong read {} != allowlisted {} + unapproved {}",
                self.wrong_read, self.allowlisted, self.unapproved
            ));
        }
        if self.wrong_read > self.wrong {
            out.push(format!(
                "wrong read {} > wrong {}",
                self.wrong_read, self.wrong
            ));
        }
        if self.read > self.cards {
            out.push(format!("read {} > cards {}", self.read, self.cards));
        }
        out
    }
}

/// 全体を1枚ずつ数えた数。
pub(crate) fn tally_rows(rows: &[Row]) -> Tally {
    let mut total = Tally::default();
    for row in rows {
        total.add(row);
    }
    total
}

/// 区分ごとに数えた数。
pub(crate) fn tally_scopes(rows: &[Row]) -> BTreeMap<Scope, Tally> {
    let mut scopes: BTreeMap<Scope, Tally> = BTreeMap::new();
    for row in rows {
        scopes.entry(row.scope).or_default().add(row);
    }
    scopes
}

/// 区分ごとの数の和と全体を別に数えた数を欄ごとに突き合わせる。
/// 空なら整合している（どちらも同じ行から数えるが、数え方を2通りに分けて確かめる）。
fn cross_check(scopes: &BTreeMap<Scope, Tally>, total: &Tally) -> Vec<String> {
    /// 欄を取り出す。
    type Field = fn(&Tally) -> usize;
    let mut summed = Tally::default();
    for tally in scopes.values() {
        summed.merge(tally);
    }
    let mut out = Vec::new();
    let fields: [(&str, Field); 12] = [
        ("cards", |t| t.cards),
        ("read", |t| t.read),
        ("exact", |t| t.exact),
        ("exact_read", |t| t.exact_read),
        ("exact_unread", |t| t.exact_unread),
        ("partial", |t| t.partial),
        ("unsupported", |t| t.unsupported),
        ("wrong", |t| t.wrong),
        ("wrong_read", |t| t.wrong_read),
        ("allowlisted", |t| t.allowlisted),
        ("unapproved", |t| t.unapproved),
        ("abilities", |t| t.abilities),
    ];
    for (name, field) in fields {
        if field(&summed) != field(total) {
            out.push(format!(
                "{name}: the scopes sum to {} but the rows count {}",
                field(&summed),
                field(total)
            ));
        }
    }
    out
}

/// 数え方が噛み合わない所（恒等式と、区分ごとと全体の突き合わせ）。
pub(crate) fn tally_problems(scopes: &BTreeMap<Scope, Tally>, total: &Tally) -> Vec<String> {
    let mut problems = total.inconsistencies();
    problems.extend(cross_check(scopes, total));
    problems
}

/// 能力数の不一致件数。完全に読めた場合と未読部分がある場合を分けて集計する。
#[derive(Default, Clone, Copy)]
pub(crate) struct AbilityCountNumbers {
    pub(crate) same: usize,
    pub(crate) read_differ: usize,
    pub(crate) unsupported_differ: usize,
}

/// 同じトリガーの統合の前に能力の数が違う。
fn counts_differ(check: &Check) -> bool {
    check.counts.differ()
}

/// `check` が1枚ごとに集めた結果。
struct Collected {
    rows: Vec<Row>,
    /// 印刷された性質の違い。全文を読めたか・許可リストによらず出す。
    property_differences: Vec<Difference>,
    /// 能力（と【エンハンス】）の違い。全文を読めて許可リストにないカードだけ。
    ability_differences: Vec<Difference>,
    /// 違いを出したカードの数（両方に出すカードは1）。
    reported: usize,
    /// 許可リストにある、全文を読めて違いのあるカード。
    allowlisted: Vec<CardId>,
    /// 全文を読めなかったが、比べる欄が一致したカード。
    unread_exact: Vec<CardId>,
    /// 能力の数の比較。
    counted: AbilityCountNumbers,
}

/// 選んだカードを1枚ずつ照合し、出す違いを性質と能力に分ける。
fn evaluate(cards: &[&TargetCard], names: &Names, allow: &allowlist::Allowlist) -> Collected {
    let mut collected = Collected {
        rows: Vec::with_capacity(cards.len()),
        property_differences: Vec::new(),
        ability_differences: Vec::new(),
        reported: 0,
        allowlisted: Vec::new(),
        unread_exact: Vec::new(),
        counted: AbilityCountNumbers::default(),
    };
    for card in cards {
        let (check, failures, outcome) = check_one(card, names);
        let read = failures.is_empty();
        let row = Row::new(card, &check, read, allow);
        collected.rows.push(row);
        // 能力の数も比べる（同じトリガーの統合の前）。未読の部分が残っていれば数の違いは想定内（その区切りは能力を作らない）。
        // すべて読んだ後の同じ違いは `check` が示す違い。
        if counts_differ(&check) {
            if read {
                collected.counted.read_differ += 1;
            } else {
                collected.counted.unsupported_differ += 1;
            }
        } else {
            collected.counted.same += 1;
        }
        if !read && check.verdict == Verdict::Exact {
            collected.unread_exact.push(card.meta.def.id);
        }
        // 印刷された性質は、能力の文を読めたかによらず比べる。許可リストは能力の書き方の違いのためのものなので、性質の違いは黙らせない。
        let properties_differ = !check.fields.properties_agree();
        let ability_fields_differ =
            !check.fields.abilities || !check.fields.enhance || check.counts.differ();
        let report_abilities =
            read && !row.allowlisted && check.verdict != Verdict::Exact && ability_fields_differ;
        if properties_differ || report_abilities {
            collected.reported += 1;
            let difference = Difference {
                id: card.meta.def.id,
                name: card.meta.def.name.clone(),
                script: card.def.clone(),
                parsed: outcome,
                check,
            };
            if properties_differ {
                collected.property_differences.push(difference.clone());
            }
            if report_abilities {
                collected.ability_differences.push(difference);
            }
        }
        if row.allowlisted {
            collected.allowlisted.push(card.meta.def.id);
        }
    }
    collected
}

/// パーサーが最後まで読めても、構造がスクリプトと一致しないカードを検査する。未対応の部分があるカードは `measure` の担当。
/// 既知の言い回しの違いは許可リスト（`allowlist::FILE`）にある。
/// 印刷された性質は、全文を読めたか・許可リストにあるかによらず、選んだカードで比べる。
/// 違いかデータに無いスクリプトがあれば終了コード1、無ければ0。
/// 許可リストが読めない・数え方が噛み合わないときは2。
pub fn check(data: &str, selection: &Selection) -> i32 {
    let (catalog, names, targets) = load(data);
    let allow = match allowlist::Allowlist::load() {
        Ok(allow) => allow,
        Err(reason) => {
            eprintln!("{}: {reason}", allowlist::FILE);
            return 2;
        }
    };
    let cards = selected(&targets, &catalog, selection);
    let checked = evaluate(&cards, &names, &allow);
    let total = tally_rows(&checked.rows);
    let scopes = tally_scopes(&checked.rows);
    let missing = missing_scripts(&catalog);

    println!("== probe check ==");
    println!("scope: {}", scope_line(selection, &cards, &targets, None));
    println!("cards: {}", total.cards);
    println!("read completely: {}", total.read);
    println!(
        "exact (the compared fields agree): {} (read completely {}, with an unread part left {})",
        total.exact, total.exact_read, total.exact_unread
    );
    println!(
        "{}: {} entries (used {}, the cards on the allowlist that differ)",
        allowlist::FILE,
        allow.iter().count(),
        total.allowlisted
    );
    println!("differences: {}", checked.reported);
    println!(
        "  property differences: {} (compared for every selected card; the allowlist does not \
         silence them)",
        checked.property_differences.len()
    );
    println!(
        "  ability differences: {} (read completely, not allowlisted)",
        checked.ability_differences.len()
    );
    println!(
        "ability counts (script / parsed, before the same-trigger merge): {} same, {} differ \
         read completely (a difference unless allowlisted), {} differ with an unread part left \
         (measure's business)",
        checked.counted.same, checked.counted.read_differ, checked.counted.unsupported_differ
    );
    if !checked.unread_exact.is_empty() {
        println!(
            "exact with an unread part left (not a full match): {} {}",
            checked.unread_exact.len(),
            ids_line(&checked.unread_exact)
        );
    }
    for scope in Scope::ALL {
        let Some(tally) = scopes.get(&scope) else {
            continue;
        };
        println!(
            "  {:<12} cards {:>3}  read {:>3}  exact {:>3}  exact&read {:>3}  known {:>2}  \
             unapproved {}",
            scope.name(),
            tally.cards,
            tally.read,
            tally.exact,
            tally.exact_read,
            tally.allowlisted,
            tally.unapproved
        );
    }
    let problems = tally_problems(&scopes, &total);
    print_tally_problems(&total, &problems);
    print!("{}", format_sections(&checked));
    for entry in allow.iter() {
        if checked.allowlisted.contains(&entry.id) {
            continue;
        }
        match targets.iter().find(|card| card.meta.def.id == entry.id) {
            None => println!(
                "  ! {}: {:?} is not a scripted card with data: {}",
                allowlist::FILE,
                entry.id,
                entry.reason
            ),
            Some(card) if !selection.matches(&catalog, &card.meta) => {}
            Some(_) => println!(
                "  ! {}: {:?} is not needed any more (the card matches or is not read \
                 completely): {}",
                allowlist::FILE,
                entry.id,
                entry.reason
            ),
        }
    }
    if !missing.is_empty() {
        println!(
            "\n  ! the data has no record of {} scripted cards: {}",
            missing.len(),
            ids_line(&missing)
        );
    }
    check_exit(checked.reported, missing.len(), &problems)
}

/// `check` の終了コード。数え方が噛み合わなければ2、違いかデータに無いスクリプトがあれば1。
fn check_exit(reported: usize, missing: usize, problems: &[String]) -> i32 {
    if !problems.is_empty() {
        2
    } else {
        i32::from(reported > 0 || missing > 0)
    }
}

/// 出力する違いの種類。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DifferenceKind {
    /// 性質の節。性質の欄だけを出す。
    Property,
    /// 能力の節。能力の木構造と能力の側の欄を出す。
    Ability,
    /// `draft` の照合。1枚のまとまりに両方を出す。
    All,
}

/// `check` の違いの節。性質の節は性質の欄だけ、能力の節は能力の違いだけを出す。
fn format_sections(checked: &Collected) -> String {
    let mut out = String::new();
    format_section(
        &mut out,
        "property differences (every selected card; the allowlist does not silence them)",
        &checked.property_differences,
        DifferenceKind::Property,
    );
    format_section(
        &mut out,
        "ability differences (read completely and not allowlisted)",
        &checked.ability_differences,
        DifferenceKind::Ability,
    );
    out
}

/// 違いの節を書く。カードが無ければ何も出さない。
fn format_section(out: &mut String, title: &str, differences: &[Difference], kind: DifferenceKind) {
    if differences.is_empty() {
        return;
    }
    let _ = writeln!(out, "\n-- {title} --");
    for difference in differences {
        out.push_str(&format_difference(difference, kind));
    }
}

/// 1枚の違いを文字にする。`check` はこれを出力し、性質の節に能力の違いが混ざらないことをテストで確かめる。
fn format_difference(difference: &Difference, kind: DifferenceKind) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "\n{:?} 《{}》", difference.id, difference.name);
    if !difference.parsed.failures.is_empty() {
        let _ = writeln!(
            out,
            "  the text did not read completely ({} parts)",
            difference.parsed.failures.len()
        );
    }
    if kind != DifferenceKind::Property {
        format_abilities(difference, &mut out);
    }
    if kind != DifferenceKind::Ability {
        format_properties(difference, &mut out);
    }
    out
}

/// 能力の木構造と、能力の側の欄（【エンハンス】）の違い。
fn format_abilities(difference: &Difference, out: &mut String) {
    let script = compare::normalize_script(&difference.script.abilities);
    let parsed = compare::normalize_parsed(&difference.parsed.card.abilities);
    let counts = difference.check.counts;
    if counts.differ() {
        // 数はそれ自体が違い。統合した木構造が等しくても、パーサーがスクリプトの2つの能力を1つにしたとき。
        let _ = writeln!(
            out,
            "  abilities: script {} / parsed {} before the same-trigger merge ({} / {} after it)",
            counts.script, counts.parsed, counts.merged_script, counts.merged_parsed
        );
    }
    if script == parsed {
        if !counts.differ() {
            let _ = writeln!(out, "  abilities: equal");
        }
    } else if script.len() == parsed.len() {
        for (index, (script, parsed)) in script.iter().zip(&parsed).enumerate() {
            if script == parsed {
                continue;
            }
            let _ = writeln!(out, "  ability {index} ({:?})", script.trigger);
            let _ = writeln!(out, "    script: {script:?}");
            let _ = writeln!(out, "    parsed: {parsed:?}");
        }
    } else {
        let _ = writeln!(
            out,
            "  abilities: script {} / parsed {}",
            script.len(),
            parsed.len()
        );
        for (index, ability) in script.iter().enumerate() {
            let _ = writeln!(out, "    script [{index}] {ability:?}");
        }
        for (index, ability) in parsed.iter().enumerate() {
            let _ = writeln!(out, "    parsed [{index}] {ability:?}");
        }
    }
    if !difference.check.fields.enhance {
        let _ = writeln!(
            out,
            "  field enhance: script {:?} / parsed {:?}",
            difference.script.enhance, difference.parsed.card.enhance
        );
    }
}

/// 印刷された性質の欄の違い。
fn format_properties(difference: &Difference, out: &mut String) {
    let fields = difference.check.fields;
    let parsed = &difference.parsed.card;
    let differences = [
        (
            "keywords",
            fields.keywords,
            format!("{:?}", difference.script.keywords),
            format!("{:?}", parsed.keywords),
        ),
        (
            "countdown",
            fields.countdown,
            format!("{:?}", difference.script.countdown),
            format!("{:?}", parsed.countdown),
        ),
        (
            "unplayable",
            fields.unplayable,
            format!("{:?}", difference.script.unplayable),
            format!("{:?}", parsed.unplayable),
        ),
        (
            "has_spellboost",
            fields.has_spellboost,
            format!("{:?}", difference.script.has_spellboost),
            format!("{:?}", parsed.has_spellboost),
        ),
    ];
    for (name, equal, script, parsed) in differences {
        if !equal {
            let _ = writeln!(out, "  field {name}: script {script} / parsed {parsed}");
        }
    }
    if difference.check.faith_text_unread {
        let _ = writeln!(out, "  field faith: the text is not understood");
    } else if !fields.faith {
        let _ = writeln!(
            out,
            "  field faith: script {:?} / parsed {:?}",
            difference.check.faith, difference.check.parsed_faith
        );
    }
    if !fields.faith_link {
        let _ = writeln!(
            out,
            "  field faith_link: the data links the card to {:?} / the script uses faith: {}",
            difference.script.faith_link,
            compare::uses_faith(&difference.script.abilities),
        );
    }
}

pub(crate) fn print_difference(difference: &Difference, kind: DifferenceKind) {
    print!("{}", format_difference(difference, kind));
}
/// id の並び（`measure` と `check` の同じ形）。
pub(crate) fn ids_line(ids: &[CardId]) -> String {
    ids.iter()
        .map(std::string::ToString::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}
/// 数え方が噛み合わない所を出力する。整合していれば「add up」の1行だけ。
pub(crate) fn print_tally_problems(total: &Tally, problems: &[String]) {
    if problems.is_empty() {
        println!(
            "  the counts add up: cards {} = exact {} + partial {} + unsupported {} + wrong {}, \
             exact {} = read {} + unread {}",
            total.cards,
            total.exact,
            total.partial,
            total.unsupported,
            total.wrong,
            total.exact,
            total.exact_read,
            total.exact_unread
        );
    } else {
        for problem in problems {
            println!("  ! the counts do not add up: {problem}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_core::effect::FaithGain;
    use cardsim_core::{CardKind, Keywords};
    use cardsim_data::{CardCatalog, CardText, TextLine, TextSection};

    /// 判定の種類ごとに1枚を持つ行。`Tally` の不変条件と、区分ごとと全体の突き合わせを確かめる（大半を `rotation`、あとを別の区分に入れる）。
    fn rows_with_every_verdict() -> Vec<Row> {
        // 同じ区分に置く行と、別の区分に置く行。
        let row = |verdict, read, allowlisted| Row {
            scope: Scope::Rotation,
            verdict,
            abilities: true,
            read,
            allowlisted,
        };
        let other = |verdict, read, allowlisted| Row {
            scope: Scope::Token,
            verdict,
            abilities: true,
            read,
            allowlisted,
        };
        vec![
            // exact の2枚: 全文を読めた1枚と、未読の部分が残る1枚。
            row(Verdict::Exact, true, true),
            row(Verdict::Exact, false, false),
            // 読めなかった1枚（未対応）と、未読の部分が残る部分一致。
            row(Verdict::Unsupported, false, false),
            row(Verdict::Partial, false, false),
            // 全文を読んだ違いの2枚: 許可リストの1枚と、そうでない1枚。
            row(Verdict::Wrong, true, true),
            other(Verdict::Wrong, true, false),
        ]
    }

    #[test]
    fn the_tally_counts_a_full_match_and_a_partial_one_apart() {
        let rows = rows_with_every_verdict();
        let tally = tally_rows(&rows);
        assert_eq!(tally.cards, 6);
        assert_eq!(tally.read, 3);
        assert_eq!(tally.exact, 2);
        assert_eq!(tally.exact_read, 1);
        assert_eq!(tally.exact_unread, 1);
        assert_eq!(tally.partial, 1);
        assert_eq!(tally.unsupported, 1);
        assert_eq!(tally.wrong, 2);
        assert_eq!(tally.wrong_read, 2);
        assert_eq!(tally.allowlisted, 1);
        assert_eq!(tally.unapproved, 1);
        assert!(tally.inconsistencies().is_empty(), "{tally:?}");
        let scopes = tally_scopes(&rows);
        assert!(cross_check(&scopes, &tally).is_empty());
        let problems = tally_problems(&scopes, &tally);
        assert!(problems.is_empty(), "{problems:?}");
        print_tally_problems(&tally, &problems);
    }

    #[test]
    fn a_tally_that_does_not_add_up_is_reported() {
        // `exact` を1枚多く数えた数え方。判定の和にも、`exact_read` と `exact_unread` の和にも合わない。
        let mut tally = tally_rows(&rows_with_every_verdict());
        tally.exact += 1;
        let problems = tally.inconsistencies();
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(
            problems.iter().any(|p| p.starts_with("cards")),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.starts_with("exact")),
            "{problems:?}"
        );
        // 未承認の差の数は、読めた違いの数から許可リストの分を引いたもの。
        let mut tally = tally_rows(&rows_with_every_verdict());
        tally.unapproved += 1;
        let problems = tally.inconsistencies();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("unapproved"), "{problems:?}");
    }

    #[test]
    fn a_scope_sum_that_differs_from_the_whole_is_reported() {
        // 区分ごとの数と、全体を別に数えた数が食い違う（どちらも内部の恒等式は満たす）。
        let rows = rows_with_every_verdict();
        let mut scopes = tally_scopes(&rows);
        let total = tally_rows(&rows);
        assert!(cross_check(&scopes, &total).is_empty());
        // 1つの区分の行を1枚落とす。全体の数え方はそのまま。
        let rotation = scopes.get_mut(&Scope::Rotation).expect("rotation");
        rotation.cards -= 1;
        rotation.wrong -= 1;
        rotation.wrong_read -= 1;
        rotation.allowlisted -= 1;
        assert!(rotation.inconsistencies().is_empty(), "{rotation:?}");
        let problems = cross_check(&scopes, &total);
        assert_eq!(problems.len(), 4, "{problems:?}");
        assert!(
            problems.iter().any(|p| p.starts_with("cards:")),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.starts_with("allowlisted:")),
            "{problems:?}"
        );
        // 全体が食い違えば、`tally_problems` は `check` が非ゼロで終わる材料を返す。
        assert!(!tally_problems(&scopes, &total).is_empty());
    }

    #[test]
    fn the_scopes_sum_to_the_whole() {
        let rows = rows_with_every_verdict();
        let scopes = tally_scopes(&rows);
        let total = tally_rows(&rows);
        let mut summed = Tally::default();
        for tally in scopes.values() {
            summed.merge(tally);
        }
        assert_eq!(summed, total);
        assert_eq!(total.cards, 6);
        assert!(total.inconsistencies().is_empty(), "{total:?}");
    }

    /// 1段の文面。
    fn section(text: &str) -> TextSection {
        TextSection {
            lines: vec![TextLine {
                text: text.into(),
                ..TextLine::default()
            }],
        }
    }

    /// 文面とスクリプトの定義だけを決めた作り物のカード。データは要らない。
    fn card_with_text(id: u32, sections: Vec<TextSection>) -> TargetCard {
        let def = CardDef {
            id: CardId::new(id),
            name: "試験用のフォロワー".into(),
            kind: CardKind::Follower,
            ..CardDef::default()
        };
        let meta = CardMeta {
            def: def.clone(),
            tribes: Vec::new(),
            is_token: false,
            rotation: true,
            text: CardText { sections },
            evo_text: None,
            image_hash: String::new(),
            evo_image_hash: None,
            text_fingerprint: 0,
            styles: Vec::new(),
            faith_text: None,
        };
        TargetCard {
            meta,
            def,
            faith: None,
            scope: Scope::Rotation,
        }
    }

    /// 未読の部分と【守護】を持ち、スクリプトとキーワードが違う作り物のカード。
    /// `read` が真なら未読の部分を置かない。
    fn made_up_card(read: bool, id: u32) -> TargetCard {
        let mut sections = vec![section("【守護】")];
        if !read {
            sections.push(section("このカードは未対応の言い回しをする。"));
        }
        card_with_text(id, sections)
    }

    /// 未読の部分を持ち、能力も性質もスクリプトと違う作り物のカード。
    fn made_up_card_with_ability_and_property_differences() -> TargetCard {
        card_with_text(
            50_000_103,
            vec![
                section("【ファンファーレ】自分のデッキから9枚を引く。"),
                section("【守護】"),
                section("このカードは未対応の言い回しをする。"),
            ],
        )
    }

    #[test]
    fn a_property_difference_is_a_difference_even_when_the_text_is_not_read() {
        let card = made_up_card(false, 50_000_101);
        let names = Names::build(&CardCatalog::default());
        let allow = allowlist::parse("").expect("an empty allowlist");
        let checked = evaluate(&[&card], &names, &allow);
        assert!(!checked.rows[0].read, "the made-up text has an unread part");
        assert_eq!(checked.property_differences.len(), 1);
        assert!(checked.ability_differences.is_empty());
        assert_eq!(checked.reported, 1);
        assert_eq!(check_exit(checked.reported, 0, &[]), 1);
        let difference = &checked.property_differences[0];
        assert!(!difference.check.fields.keywords);
        assert_eq!(difference.parsed.card.keywords, Keywords::WARD);
        assert_eq!(difference.script.keywords, Keywords::NONE);
        assert_eq!(difference.check.verdict, Verdict::Wrong);
    }

    #[test]
    fn the_allowlist_does_not_silence_a_property_difference() {
        let card = made_up_card(true, 50_000_102);
        let id = card.meta.def.id;
        let names = Names::build(&CardCatalog::default());
        let allow = allowlist::parse(&format!(
            "{} the abilities are written differently",
            id.raw()
        ))
        .expect("a one-entry allowlist");
        let checked = evaluate(&[&card], &names, &allow);
        assert!(checked.rows[0].read);
        assert!(checked.rows[0].allowlisted);
        assert_eq!(checked.property_differences.len(), 1);
        assert!(checked.ability_differences.is_empty());
        assert_eq!(checked.allowlisted, [id]);
    }

    #[test]
    fn the_property_section_does_not_show_ability_differences() {
        let card = made_up_card_with_ability_and_property_differences();
        let names = Names::build(&CardCatalog::default());
        let allow = allowlist::parse("").expect("an empty allowlist");
        let checked = evaluate(&[&card], &names, &allow);
        assert!(!checked.rows[0].read, "the made-up text has an unread part");
        assert_eq!(checked.property_differences.len(), 1);
        assert!(checked.ability_differences.is_empty());
        let difference = &checked.property_differences[0];
        // 能力も性質もスクリプトと違う。
        assert!(!difference.check.fields.abilities);
        assert!(!difference.check.fields.keywords);
        // 未読なので能力の節は無く、性質の節だけが出る。
        let sections = format_sections(&checked);
        assert!(sections.contains("-- property differences"), "{sections}");
        assert!(sections.contains("field keywords:"), "{sections}");
        assert!(!sections.contains("-- ability differences"), "{sections}");
        // 小文字にして、能力の型名を含む出力も検査する。
        let lowered = sections.to_lowercase();
        assert!(!lowered.contains("ability"), "{sections}");
        assert!(!lowered.contains("enhance"), "{sections}");
        // 能力の節なら能力の違いだけを出す。
        let abilities = format_difference(difference, DifferenceKind::Ability);
        assert!(abilities.contains("abilities:"), "{abilities}");
        assert!(abilities.contains("Ability {"), "{abilities}");
        assert!(!abilities.contains("field keywords:"), "{abilities}");
    }

    #[test]
    fn a_faith_text_that_does_not_read_is_a_property_difference() {
        // 文面に【信仰】があるのに読めず、スクリプトも信仰を書いていない。両方 None でも読めなかったことを違いにする。
        let mut card = card_with_text(50_000_104, Vec::new());
        card.meta.faith_text = Some(CardText::plain_lines("知らない信仰の文面。"));
        let names = Names::build(&CardCatalog::default());
        let allow = allowlist::parse("").expect("an empty allowlist");
        let checked = evaluate(&[&card], &names, &allow);
        assert_eq!(checked.property_differences.len(), 1);
        assert!(checked.ability_differences.is_empty());
        let difference = &checked.property_differences[0];
        assert!(difference.script.faith.is_none());
        assert!(difference.check.faith_text_unread);
        assert!(!difference.check.fields.faith);
        let properties = format_difference(difference, DifferenceKind::Property);
        assert!(
            properties.contains("field faith: the text is not understood"),
            "{properties}"
        );
    }

    #[test]
    fn a_linked_card_compares_the_faith_of_the_card_it_links_to() {
        // 文面は0から始まるが、紐づく先のスクリプトの信仰は7から始まる。
        let owner = CardId::new(50_000_110);
        let faith_text = CardText {
            sections: vec![
                section("信仰値は0から始まる。"),
                section(&["自分のフォロワーが進化した", "とき、信仰値を+1する。"].concat()),
            ],
        };
        let mut card = card_with_text(50_000_111, Vec::new());
        card.meta.faith_text = Some(faith_text);
        card.meta.def.faith_link = Some(owner);
        card.def.faith_link = Some(owner);
        // 自分の信仰は持たず、信仰を使う効果だけを持つ。
        card.def.abilities = vec![cardsim_core::Ability::new(
            cardsim_core::Trigger::Spell,
            cardsim_core::Effect::SplitFaith,
        )];
        card.faith = Some(FaithDef {
            start: 7,
            gain: FaithGain::AllyEvolved,
        });
        let names = Names::build(&CardCatalog::default());
        let allow = allowlist::parse("").expect("an empty allowlist");
        let checked = evaluate(&[&card], &names, &allow);
        assert_eq!(checked.property_differences.len(), 1);
        let difference = &checked.property_differences[0];
        assert!(!difference.check.fields.faith);
        assert!(difference.check.fields.faith_link);
        assert_eq!(
            difference.parsed.card.faith_text,
            Some(FaithDef {
                start: 0,
                gain: FaithGain::AllyEvolved,
            })
        );
        assert_eq!(difference.check.faith, card.faith);
        let properties = format_difference(difference, DifferenceKind::Property);
        assert!(
            properties.contains("field faith: script Some(FaithDef"),
            "{properties}"
        );
        assert!(properties.contains("parsed Some(FaithDef"), "{properties}");
    }

    #[test]
    fn a_scripted_card_missing_from_the_data_fails_the_check() {
        let missing = crate::selection::missing_scripts(&CardCatalog::default());
        assert_eq!(missing.len(), cardsim_cards::scripted().len());
        assert_eq!(check_exit(0, missing.len(), &[]), 1);
        assert_eq!(check_exit(0, 0, &[]), 0);
        assert_eq!(check_exit(1, 0, &[]), 1);
        assert_eq!(check_exit(0, 0, &["cards".to_string()]), 2);
    }
}
