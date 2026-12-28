//! 弾ごとのスクリプトの下書きを生成する。
//!
//! パース結果を `crates/cards` と同じ形式のRustソースに変換する。
//! 未対応の文はTODOコメントとして残す。読み取れなかった効果は推測しない。
//! 下書きは実装の参考資料とし、公式の文面・Q&Aと照合してからスクリプトを書く。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use cardsim_core::effect::{Event, FaithDef, FaithGain};
use cardsim_core::{
    Ability, AbilityHome, Actor, AllyFilter, AtTrigger, AttackTargetKind, CardDef, CardFilter,
    CardId, CardKind, ChoiceFilter, Class, Cond, DeckBanish, Effect, EvolutionKind,
    EvolutionMethod, FusionFilter, Gift, Keywords, Rewrite, SubjectKind, Tribes, Trigger, TurnSide,
    Until, Value, Watch, Zone,
};
use cardsim_data::CardMeta;

use crate::markup::Markup;
use crate::parse::{Outcome, ParsedCard};
use crate::selection::{Selection, load};

use crate::allowlist;
use crate::check::{Difference, DifferenceKind, compare_parsed, print_difference};
use crate::compare::Verdict;
use crate::parse;

/// 下書きの1行に許容する文字数。
const WIDTH: usize = 100;

/// 下書きの生成に使うカードデータとパース結果。
#[derive(Clone, Copy)]
pub(crate) struct Item<'a> {
    pub meta: &'a CardMeta,
    pub outcome: &'a Outcome,
}

/// 出力するクラスのモジュール名と見出し。
fn class_file(class: Class) -> (&'static str, &'static str) {
    match class {
        Class::Neutral => ("neutral", "ニュートラル (Neutral)"),
        Class::Forest => ("forest", "エルフ (Forest)"),
        Class::Sword => ("sword", "ロイヤル (Sword)"),
        Class::Rune => ("rune", "ウィッチ (Rune)"),
        Class::Dragon => ("dragon", "ドラゴン (Dragon)"),
        Class::Abyss => ("abyss", "ナイトメア (Abyss)"),
        Class::Haven => ("haven", "ビショップ (Haven)"),
        Class::Portal => ("portal", "ネメシス (Portal)"),
    }
}

/// 生成したファイルのパスと内容。
pub(crate) struct DraftFile {
    pub path: PathBuf,
    pub text: String,
    /// このファイルが持つカードの枚数。
    pub cards: usize,
}

/// 指定した弾の下書きをクラスごとのファイルにまとめる。トークンも所属クラスのファイルに含める。
pub(crate) fn draft_set(dir: &Path, set: u32, items: &[Item<'_>]) -> Vec<DraftFile> {
    let mut by_module: BTreeMap<&'static str, (&'static str, Vec<&Item<'_>>)> = BTreeMap::new();
    for item in items {
        let (module, title) = class_file(item.meta.def.class);
        by_module
            .entry(module)
            .or_insert_with(|| (title, Vec::new()))
            .1
            .push(item);
    }
    let mut files = Vec::new();
    for (module, (title, mut cards)) in by_module {
        cards.sort_by_key(|item| (kind_order(item.meta.def.kind), item.meta.def.id));
        let mut text = file_header(set, title);
        for (index, card) in cards.iter().enumerate() {
            if index > 0 {
                text.push('\n');
            }
            text.push_str(&card_block(card.meta, card.outcome));
        }
        text.push_str("}\n");
        files.push(DraftFile {
            path: dir.join(format!("{module}.rs")),
            text,
            cards: cards.len(),
        });
    }
    files
}

fn kind_order(kind: CardKind) -> u8 {
    match kind {
        CardKind::Follower => 0,
        CardKind::Amulet => 1,
        CardKind::Spell => 2,
        CardKind::Crest => 3,
    }
}

fn file_header(set: u32, title: &str) -> String {
    format!(
        "//! 弾 {set} の下書き（{title}）。
//!
//! `cargo run -p cardsim-parser --example probe -- draft --set {set}` が公式の文面から作った。読み切れた能力は
//! `crates/cards` と同じ書き方の式にし、読み切れなかった文は
//! `// TODO（未対応）: <文> [<止まった型>]` に残した。**そのまま写さない**
//! （パーサーは正ではない。正はスクリプト）。TODO は公式の文面とカード Q&A を確かめて人が書く。
//! 使っていない import があると警告が出る（下書きなので構わない）。
//! 選択肢の結果の見え方（`OptionReveal`）は効果文から読めないので仮に `Owner` で出す。
//! 実機で確かめて `Both` か `Owner` を選ぶ [rule:visible.random-option] [rule:visible.random-option-hidden]。

use cardsim_core::effect::{{Event, FaithGain, Target::*}};
use cardsim_core::{{
    Ability, AllyFilter, AtTrigger, AttackTargetKind, CardFilter, CardId, CardKind,
    ChoiceFilter::*, Class, Cond, CostChange, Effect::*, EvolutionMethod, EvolutionKind, FusionFilter,
    Keywords, OptionReveal, Rewrite, SubjectKind, Tribes, Trigger, Trigger::*, TurnSide, Until, Watch,
    Actor, Zone, Value,
}};

use crate::Registry;

pub(crate) fn register(r: &mut impl Registry) {{
"
    )
}

/// カード1枚：コメント（名前・スタッツ・公式の文面）、パーサーが読み切れなかった文のTODO、`crates/cards` の形のスクリプト。
fn card_block(meta: &CardMeta, outcome: &Outcome) -> String {
    let def = &meta.def;
    let mut out = String::new();
    let _ = writeln!(out, "    // {}（{}）", def.name, stat_line(meta));
    for line in text_lines(&cardsim_raw::markup(&meta.text)) {
        let _ = writeln!(out, "    {line}");
    }
    if let Some(faith) = &meta.faith_text {
        for line in faith_lines(&cardsim_raw::markup(faith)) {
            let _ = writeln!(out, "    {line}");
        }
    }
    // TODO: パーサーが読み切れなかったものと、定数にできなかった印刷された性質（未知のキーワードのビット）。
    let props = Props::of(&outcome.card);
    for failure in &outcome.failures {
        let _ = writeln!(
            out,
            "    // TODO（未対応）: {}  [{}]",
            one_line(&failure.text),
            failure.reason
        );
    }
    for todo in props.todos() {
        let _ = writeln!(out, "    // TODO（未対応）: {todo}");
    }
    out.push_str(&script_statement(
        def.id.raw(),
        &props,
        &outcome.card.abilities,
        &outcome.card.enhance,
        1,
    ));
    out
}

/// 「名前（フォロワー2コスト2/2）」は、スクリプトのコメントが持つ数値。
fn stat_line(meta: &CardMeta) -> String {
    let def = &meta.def;
    match def.kind {
        CardKind::Follower => format!("フォロワー {}コスト {}/{}", def.cost, def.atk, def.life),
        CardKind::Spell => format!("スペル {}コスト", def.cost),
        CardKind::Amulet => format!("アミュレット {}コスト", def.cost),
        CardKind::Crest => "クレスト".to_string(),
    }
}

/// 公式の文面をコメントの行にする。`<hr>` の区切りごとに並べる。
fn text_lines(text: &str) -> Vec<String> {
    let markup = Markup::parse(text);
    let mut lines = Vec::new();
    for (index, segment) in markup.segments.iter().enumerate() {
        if index > 0 {
            lines.push("//".to_string());
        }
        for line in &segment.lines {
            let line = line.text.trim();
            if !line.is_empty() {
                lines.push(format!("// {line}"));
            }
        }
    }
    lines
}

fn faith_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for (index, segment) in text.split("<hr>").enumerate() {
        let segment = segment.trim();
        if segment.is_empty() {
            continue;
        }
        if index == 0 {
            lines.push("// 【信仰】".to_string());
        }
        lines.push(format!("// {segment}"));
    }
    lines
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 下書きで `Props` に書き込む印刷された性質。
struct Props {
    keywords: Keywords,
    countdown: Option<u8>,
    rewrites: Vec<Rewrite>,
    has_spellboost: bool,
    faith: Option<FaithDef>,
    /// 定数として下書きに書けない性質の値（TODOとして残す）。
    todos: Vec<String>,
}

impl Props {
    fn of(card: &ParsedCard) -> Self {
        let mut todos = Vec::new();
        if keywords_expr(card.keywords).is_none() {
            todos.push(format!("キーワード（未知のビット: {:?}）", card.keywords));
        }
        if let Some(faith) = card.faith
            && faith_gain_expr(faith.gain).is_none()
        {
            todos.push(format!("信仰（未知の上げ方: {:?}）", faith.gain));
        }
        Props {
            keywords: card.keywords,
            countdown: card.countdown,
            rewrites: card.rewrites.clone(),
            has_spellboost: card.has_spellboost,
            faith: card.faith,
            todos,
        }
    }

    fn is_empty(&self) -> bool {
        self.keywords == Keywords::NONE
            && self.countdown.is_none()
            && self.rewrites.is_empty()
            && !self.has_spellboost
            && self.faith.is_none()
    }

    /// `keywords(...)` などの本体。書けない値は `todos` に回す。
    fn methods(&self) -> Vec<String> {
        let mut methods = Vec::new();
        if self.keywords != Keywords::NONE
            && let Some(keywords) = keywords_expr(self.keywords)
        {
            methods.push(format!("keywords({keywords})"));
        }
        if let Some(count) = self.countdown {
            methods.push(format!("countdown({count})"));
        }
        for rewrite in &self.rewrites {
            methods.push(format!("rewrite({})", rewrite_expr(*rewrite)));
        }
        if self.has_spellboost {
            methods.push("spellboost()".to_string());
        }
        if let Some(faith) = self.faith
            && let Some(gain) = faith_gain_expr(faith.gain)
        {
            methods.push(format!("faith({}, {gain})", faith.start));
        }
        methods
    }

    fn todos(&self) -> &[String] {
        &self.todos
    }
}

fn faith_gain_expr(gain: FaithGain) -> Option<String> {
    Some(match gain {
        FaithGain::ModePlay => "FaithGain::ModePlay".to_string(),
        FaithGain::AllyEvolved => "FaithGain::AllyEvolved".to_string(),
        FaithGain::EnhancedPlay => "FaithGain::EnhancedPlay".to_string(),
        FaithGain::CardEntered(id) => format!("FaithGain::CardEntered({})", card_id(id)),
        FaithGain::AmuletDestroyed => "FaithGain::AmuletDestroyed".to_string(),
    })
}

/// `r.script(id, &[…], vec![…]).keywords(…);`。印刷された性質だけのカードは `r.card(id)…`、何も無いカードは `r.vanilla(id);`。
fn script_statement(
    id: u32,
    props: &Props,
    abilities: &[Ability],
    enhance: &[u8],
    level: usize,
) -> String {
    let indent = ind(level);
    if abilities.is_empty() && props.is_empty() {
        return format!("{indent}r.vanilla({id});\n");
    }
    let (base, methods) = if abilities.is_empty() {
        (format!("r.card({id})"), props.methods())
    } else {
        let enhance = if enhance.is_empty() {
            "&[]".to_string()
        } else {
            format!(
                "&[{}]",
                enhance
                    .iter()
                    .map(u8::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let list = vec_list(
            &abilities
                .iter()
                .map(|ability| ability_expr(ability, level + 2))
                .collect::<Vec<_>>(),
            level + 1,
        );
        let base = call("r.script", &[id.to_string(), enhance, list], level);
        (base, props.methods())
    };
    let mut statement = indent.clone();
    statement.push_str(&chain(base, &methods, level + 1));
    statement.push_str(";\n");
    statement
}

// ------------------------------------------------------------- 式 ----

fn ind(level: usize) -> String {
    "    ".repeat(level)
}

/// 指定の字下げで式が1行の文字数上限に収まるか。
fn fits(text: &str, level: usize) -> bool {
    !text.contains('\n') && ind(level).chars().count() + text.chars().count() <= WIDTH
}

/// 関数呼び出しを整形する。1行に収まらなければ引数ごとに改行する。
fn call(name: &str, args: &[String], level: usize) -> String {
    let one = format!("{name}({})", args.join(", "));
    if args.is_empty() || fits(&one, level) {
        return one;
    }
    let mut out = String::from(name);
    out.push_str("(\n");
    for arg in args {
        let _ = writeln!(out, "{}{},", ind(level + 1), arg);
    }
    out.push_str(&ind(level));
    out.push(')');
    out
}

/// `vec![…]`：`level` は `vec!` 自体の字下げ。
fn vec_list(items: &[String], level: usize) -> String {
    let one = format!("vec![{}]", items.join(", "));
    if fits(&one, level) {
        return one;
    }
    let mut out = String::from("vec![\n");
    for item in items {
        let _ = writeln!(out, "{}{},", ind(level + 1), item);
    }
    out.push_str(&ind(level));
    out.push(']');
    out
}

/// `base.method(…).method(…)`。1行の形が長すぎるときはメソッドごとに1行。
fn chain(base: String, methods: &[String], level: usize) -> String {
    if methods.is_empty() {
        return base;
    }
    let chained = methods.iter().fold(String::new(), |mut chained, method| {
        let _ = write!(chained, ".{method}");
        chained
    });
    let one = format!("{base}{chained}");
    if fits(&one, level) {
        return one;
    }
    let mut out = base;
    for method in methods {
        out.push('\n');
        out.push_str(&ind(level));
        out.push('.');
        out.push_str(method);
    }
    out
}

/// `Name { field: value, … }`（すべての欄。スクリプトはすべて並べる）。
fn struct_lit(name: &str, fields: &[(&str, String)], level: usize) -> String {
    let one = format!(
        "{name} {{ {} }}",
        fields
            .iter()
            .map(|(field, value)| format!("{field}: {value}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    if fits(&one, level) {
        return one;
    }
    let mut out = format!("{name} {{\n");
    for (field, value) in fields {
        let _ = writeln!(out, "{}{field}: {value},", ind(level + 1));
    }
    out.push_str(&ind(level));
    out.push('}');
    out
}

/// `Default` を持つ型の `Name { field: value, … }`。既定でない欄だけを書き、`..Default::default()` を付ける（スクリプトと同じ書き方）。
fn struct_lit_default(name: &str, fields: &[(&str, String)], level: usize) -> String {
    let listed = fields
        .iter()
        .map(|(field, value)| format!("{field}: {value}"))
        .collect::<Vec<_>>();
    let one = if listed.is_empty() {
        format!("{name} {{ ..Default::default() }}")
    } else {
        format!("{name} {{ {}, ..Default::default() }}", listed.join(", "))
    };
    if fits(&one, level) {
        return one;
    }
    let mut out = format!("{name} {{\n");
    for (field, value) in fields {
        let _ = writeln!(out, "{}{field}: {value},", ind(level + 1));
    }
    let _ = writeln!(out, "{}..Default::default()", ind(level + 1));
    out.push_str(&ind(level));
    out.push('}');
    out
}

fn ability_expr(ability: &Ability, level: usize) -> String {
    let constructor = match ability.home {
        AbilityHome::Card => "Ability::new",
        AbilityHome::Faith => "Ability::faith",
        AbilityHome::Granted => "Ability::granted",
    };
    let base = call(
        constructor,
        &[
            trigger_expr(ability.trigger),
            effect_expr(&ability.effect, level + 1),
        ],
        level,
    );
    let methods = ability
        .choices
        .iter()
        .map(|choice| {
            call(
                "choose",
                &[
                    choice_filter_expr(&choice.filter, level + 1),
                    count_arg(&choice.count, level + 1),
                ],
                level,
            )
        })
        .collect::<Vec<_>>();
    chain(base, &methods, level)
}

fn effect_expr(effect: &Effect, level: usize) -> String {
    use Effect::*;
    match effect {
        Seq(steps) => {
            let flat = flatten_seq(steps);
            match flat.len() {
                1 => effect_expr(flat[0], level),
                _ => {
                    let items: Vec<String> = flat
                        .into_iter()
                        .map(|step| effect_expr(step, level + 1))
                        .collect();
                    // `Seq(` と閉じ括弧も式の長さに含める。
                    let one = format!("Seq({})", vec_list(&items, level));
                    if fits(&one, level) {
                        one
                    } else {
                        format!("Seq({})", vec_list(&items, level + 1))
                    }
                }
            }
        }
        If(cond, inner) => call(
            "If",
            &[cond_expr(cond, level + 1), boxed_effect(inner, level + 1)],
            level,
        ),
        IfElse(cond, then, otherwise) => call(
            "IfElse",
            &[
                cond_expr(cond, level + 1),
                boxed_effect(then, level + 1),
                boxed_effect(otherwise, level + 1),
            ],
            level,
        ),
        Afterwards(inner) => call("Afterwards", &[boxed_effect(inner, level + 1)], level),
        Damage(target, value) => call(
            "Damage",
            &[target_expr(target, level + 1), value_arg(value, level + 1)],
            level,
        ),
        SplitDamage(target, value) => call(
            "SplitDamage",
            &[target_expr(target, level + 1), value_arg(value, level + 1)],
            level,
        ),
        Buff(target, atk, life) => {
            format!("Buff({}, {atk}, {life})", target_expr(target, level + 1))
        }
        SwapStats(target) => format!("SwapStats({})", target_expr(target, level + 1)),
        BuffX(target, atk, life) => call(
            "BuffX",
            &[
                target_expr(target, level + 1),
                value_arg(atk, level + 1),
                value_arg(life, level + 1),
            ],
            level,
        ),
        Grant(to, gift) => call(
            "Grant",
            &[target_expr(to, level + 1), gift_expr(gift, level + 1)],
            level,
        ),
        Heal(target, value) => call(
            "Heal",
            &[target_expr(target, level + 1), value_arg(value, level + 1)],
            level,
        ),
        HealToFull(target) => call("HealToFull", &[target_expr(target, level + 1)], level),
        Summon(card, count) => call(
            "Summon",
            &[card_id(*card), value_arg(count, level + 1)],
            level,
        ),
        SummonForOpponent(card, count) => call(
            "SummonForOpponent",
            &[card_id(*card), value_arg(count, level + 1)],
            level,
        ),
        AddToHand(card, count) => call(
            "AddToHand",
            &[card_id(*card), value_arg(count, level + 1)],
            level,
        ),
        Draw(count) => call("Draw", &[value_arg(count, level + 1)], level),
        DrawFiltered(filter, count) => call(
            "DrawFiltered",
            &[card_filter_expr(filter, level + 1), count.to_string()],
            level,
        ),
        DrawFilteredDistinct(filter, count) => call(
            "DrawFilteredDistinct",
            &[card_filter_expr(filter, level + 1), count.to_string()],
            level,
        ),
        RaiseMaxPp(count) => format!("RaiseMaxPp({count})"),
        RecoverPp(count) => call("RecoverPp", &[value_arg(count, level + 1)], level),
        EvolveTargets(target, kind) => format!(
            "EvolveTargets({}, EvolveKind::{kind:?})",
            target_expr(target, level + 1)
        ),
        Destroy(target) => call("Destroy", &[target_expr(target, level + 1)], level),
        Banish(target) => call("Banish", &[target_expr(target, level + 1)], level),
        // 「1回行う」は1回すること（比較も同じに正規化する）。
        Repeat(1, inner) => effect_expr(inner, level),
        Repeat(times, inner) => call(
            "Repeat",
            &[times.to_string(), boxed_effect(inner, level + 1)],
            level,
        ),
        RepeatX(times, inner) => match times {
            Value::Const(1) => effect_expr(inner, level),
            _ => call(
                "RepeatX",
                &[value_arg(times, level + 1), boxed_effect(inner, level + 1)],
                level,
            ),
        },
        Modes(steps) => format!("Modes({})", vec_list(&effects(steps, level + 1), level)),
        InTurn(steps) => format!("InTurn({})", vec_list(&effects(steps, level + 1), level)),
        NextUnusedOption(steps) => format!(
            "NextUnusedOption({})",
            vec_list(&effects(steps, level + 1), level)
        ),
        RandomOptions(reveal, count, steps) => call(
            "RandomOptions",
            &[
                format!("OptionReveal::{reveal:?}"),
                count.to_string(),
                vec_list(&effects(steps, level + 1), level),
            ],
            level,
        ),
        RandomUnusedOption(steps) => call(
            "RandomUnusedOption",
            &[vec_list(&effects(steps, level + 1), level)],
            level,
        ),
        Discard(slot) => format!("Discard({slot})"),
        DiscardHand => "DiscardHand".to_string(),
        DiscardHandMatching(filter) => call(
            "DiscardHandMatching",
            &[card_filter_expr(filter, level + 1)],
            level,
        ),
        DiscardRandomHandMatching { filter, then } => struct_lit(
            "DiscardRandomHandMatching",
            &[
                ("filter", card_filter_expr(filter, level + 1)),
                ("then", boxed_effect(then, level + 1)),
            ],
            level,
        ),
        ReturnToHand(target) => call("ReturnToHand", &[target_expr(target, level + 1)], level),
        PutFromHand(slot) => format!("PutFromHand({slot})"),
        PutOnBoard(target, filter) => call(
            "PutOnBoard",
            &[
                target_expr(target, level + 1),
                card_filter_expr(filter, level + 1),
            ],
            level,
        ),
        HandToDeck(slot) => format!("HandToDeck({slot})"),
        CopyChosenToBoard(slot) => format!("CopyChosenToBoard({slot})"),
        AddChosenCardToHand(slot) => format!("AddChosenCardToHand({slot})"),
        CopyHandLeft(count) => format!("CopyHandLeft({count})"),
        CopyEnemyHand(count) => format!("CopyEnemyHand({count})"),
        CopyEnemyDeck(count) => format!("CopyEnemyDeck({count})"),
        SummonFromDeck {
            filter,
            count,
            distinct,
        } => struct_lit(
            "SummonFromDeck",
            &[
                ("filter", card_filter_expr(filter, level + 1)),
                ("count", count.to_string()),
                ("distinct", distinct.to_string()),
            ],
            level,
        ),
        BuffUntilEndOfTurn(target, atk) => format!(
            "BuffUntilEndOfTurn({}, {atk})",
            target_expr(target, level + 1)
        ),
        Lose(target, keywords) => call(
            "Lose",
            &[target_expr(target, level + 1), keywords_arg(*keywords)],
            level,
        ),
        LoseAbilities(target) => call("LoseAbilities", &[target_expr(target, level + 1)], level),
        LoseLastWords(target) => call("LoseLastWords", &[target_expr(target, level + 1)], level),
        Transform(target, card) => format!(
            "Transform({}, {})",
            target_expr(target, level + 1),
            card_id(*card)
        ),
        TransformThis(card) => format!("TransformThis({})", card_id(*card)),
        LowerEnemyLeaderMaxLife(n) => format!("LowerEnemyLeaderMaxLife({n})"),
        HalveEnemyLeaderMaxLife => "HalveEnemyLeaderMaxLife".to_string(),
        SetOwnLeaderMaxLife(life) => format!("SetOwnLeaderMaxLife({life})"),
        AddCountdown(delta) => format!("AddCountdown({})", value_arg(delta, level + 1)),
        AddCountdownTo(target, delta) => format!(
            "AddCountdownTo({}, {delta})",
            target_expr(target, level + 1)
        ),
        SetCost(target, cost) => format!("SetCost({}, {cost})", target_expr(target, level + 1)),
        ModifyCost(target, delta) => {
            format!("ModifyCost({}, {delta})", target_expr(target, level + 1))
        }
        ModifyCostUntilEndOfTurn(target, delta) => format!(
            "ModifyCostUntilEndOfTurn({}, {delta})",
            target_expr(target, level + 1)
        ),
        SetCostUntilEndOfTurn(target, cost) => format!(
            "SetCostUntilEndOfTurn({}, {cost})",
            target_expr(target, level + 1)
        ),
        HalveDeckCosts => "HalveDeckCosts".to_string(),
        GrantText(target, slot) => {
            format!("GrantText({}, {slot})", target_expr(target, level + 1))
        }
        GainCrest { crest, enemy } => struct_lit(
            "GainCrest",
            &[("crest", card_id(*crest)), ("enemy", enemy.to_string())],
            level,
        ),
        AddCrestCountdown(crest, delta) => {
            format!("AddCrestCountdown({}, {delta})", card_id(*crest))
        }
        BanishAllCrests => "BanishAllCrests".to_string(),
        BanishCheapestHandCard => "BanishCheapestHandCard".to_string(),
        CopyBanishedToBoard => "CopyBanishedToBoard".to_string(),
        DestroyOwnCrest(crest) => format!("DestroyOwnCrest({})", card_id(*crest)),
        OncePerTurn(inner) => call("OncePerTurn", &[boxed_effect(inner, level + 1)], level),
        AddCombo(count) => format!("AddCombo({count})"),
        AddGaugeToHand(count) => format!("AddGaugeToHand({count})"),
        PayFaith { cost, then } => struct_lit(
            "PayFaith",
            &[
                ("cost", cost.to_string()),
                ("then", boxed_effect(then, level + 1)),
            ],
            level,
        ),
        GrantFaith(slot) => format!("GrantFaith({slot})"),
        AddDestroyedCopies {
            tribe,
            count,
            distinct,
        } => struct_lit(
            "AddDestroyedCopies",
            &[
                ("tribe", tribes_expr(*tribe)),
                ("count", count.to_string()),
                ("distinct", distinct.to_string()),
            ],
            level,
        ),
        Remember(target) => call("Remember", &[target_expr(target, level + 1)], level),
        RandomHandToDeck(count) => format!("RandomHandToDeck({count})"),
        HandAllToDeck => "HandAllToDeck".to_string(),
        AddToDeck(card, count) => format!("AddToDeck({}, {count})", card_id(*card)),
        SummonOneOf { cards, enemy } => struct_lit(
            "SummonOneOf",
            &[
                (
                    "cards",
                    format!("[{}, {}]", card_id(cards[0]), card_id(cards[1])),
                ),
                ("enemy", enemy.to_string()),
            ],
            level,
        ),
        SummonDestroyedAmulets {
            max_cost,
            last_words,
            count,
            distinct,
            highest_cost,
        } => struct_lit(
            "SummonDestroyedAmulets",
            &[
                ("max_cost", max_cost.to_string()),
                ("last_words", last_words.to_string()),
                ("count", count.to_string()),
                ("distinct", distinct.to_string()),
                ("highest_cost", highest_cost.to_string()),
            ],
            level,
        ),
        Necromancy { cost, then } => struct_lit(
            "Necromancy",
            &[
                ("cost", cost.to_string()),
                ("then", boxed_effect(then, level + 1)),
            ],
            level,
        ),
        EarthRite { cost, then } => struct_lit(
            "EarthRite",
            &[
                ("cost", cost.to_string()),
                ("then", boxed_effect(then, level + 1)),
            ],
            level,
        ),
        PayPp { cost, then } => struct_lit(
            "PayPp",
            &[
                ("cost", cost.to_string()),
                ("then", boxed_effect(then, level + 1)),
            ],
            level,
        ),
        Reanimate(count) => format!("Reanimate({count})"),
        AddCemetery(count) => format!("AddCemetery({count})"),
        RecoverEp(count) => format!("RecoverEp({count})"),
        StealCopy(target) => call("StealCopy", &[target_expr(target, level + 1)], level),
        SummonDeadCard => "SummonDeadCard".to_string(),
        RaiseX(n) => format!("RaiseX({n})"),
        Spellboost(target, count) => call(
            "Spellboost",
            &[target_expr(target, level + 1), value_arg(count, level + 1)],
            level,
        ),
        AddEarthSigils { token, count } => struct_lit(
            "AddEarthSigils",
            &[("token", card_id(*token)), ("count", count.to_string())],
            level,
        ),
        ConsumeSigil { kind, count, then } => struct_lit(
            "ConsumeSigil",
            &[
                ("kind", format!("SigilKind::{kind:?}")),
                ("count", count.to_string()),
                (
                    "then",
                    match then {
                        Some(inner) => format!("Some(Box::new({}))", effect_expr(inner, level + 1)),
                        None => "None".to_string(),
                    },
                ),
            ],
            level,
        ),
        DrawForOpponent(count) => format!("DrawForOpponent({count})"),
        DoubleStats(target) => call("DoubleStats", &[target_expr(target, level + 1)], level),
        TransformAllToDeckFollower => "TransformAllToDeckFollower".to_string(),
        SplitFaith => "SplitFaith".to_string(),
        DestroyRandomEnemyFollowers(value) => call(
            "DestroyRandomEnemyFollowers",
            &[value_arg(value, level + 1)],
            level,
        ),
        BuffDeckFollowers(atk, life) => format!("BuffDeckFollowers({atk}, {life})"),
        // 相手のターン終了までコストを変える。
        ModifyCostUntilOpponentTurnEnd(target, delta) => format!(
            "ModifyCostUntilOpponentTurnEnd({}, {delta})",
            target_expr(target, level + 1)
        ),
        AddAllCrestCountdown(value) => call(
            "AddAllCrestCountdown",
            &[value_arg(value, level + 1)],
            level,
        ),
        SetStats { target, atk, life } => struct_lit(
            "SetStats",
            &[
                ("target", target_expr(target, level + 1)),
                ("atk", option_arg(atk.as_ref(), value_arg, level + 1)),
                ("life", option_arg(life.as_ref(), value_arg, level + 1)),
            ],
            level,
        ),
        CopyToBoard(target, count) => call(
            "CopyToBoard",
            &[target_expr(target, level + 1), value_arg(count, level + 1)],
            level,
        ),
        // リーダーのライフと、デッキのコスト・重複を変える効果。
        SetEnemyLeaderMaxLife(life) => format!("SetEnemyLeaderMaxLife({life})"),
        ModifyDeckCosts { filter, change } => struct_lit(
            "ModifyDeckCosts",
            &[
                ("filter", card_filter_expr(filter, level + 1)),
                ("change", format!("CostChange::{change:?}")),
            ],
            level,
        ),
        DedupeDeck => "DedupeDeck".to_string(),
        DrawHighestCost(filter) => call(
            "DrawHighestCost",
            &[card_filter_expr(filter, level + 1)],
            level,
        ),
        AddToOpponentHand(card, value) => call(
            "AddToOpponentHand",
            &[card_id(*card), value_arg(value, level + 1)],
            level,
        ),
        GrantTribes(target, tribes) => call(
            "GrantTribes",
            &[target_expr(target, level + 1), tribes_expr(*tribes)],
            level,
        ),
        DirectSummon => "DirectSummon".to_string(),
        DamageRandom { pool, amount } => {
            format!("DamageRandom {{ pool: RandomDamagePool::{pool:?}, amount: {amount} }}")
        }
        RecoverSep(n) => format!("RecoverSep({n})"),
        BanishDeck(DeckBanish::Costs(costs)) => format!("BanishDeck(DeckBanish::Costs({costs}))"),
        BanishDeck(DeckBanish::OriginalCostAtMost(n)) => {
            format!("BanishDeck(DeckBanish::OriginalCostAtMost({n}))")
        }
        BanishDeck(DeckBanish::Card(card)) => {
            format!("BanishDeck(DeckBanish::Card(CardId({card})))")
        }
        SummonDestroyedFollowers { count, distinct } => {
            format!("SummonDestroyedFollowers {{ count: {count}, distinct: {distinct} }}")
        }
        AddDestroyedHighestCostToDeck => "AddDestroyedHighestCostToDeck".to_string(),
        TransformHandAndDeck { from, into } => {
            format!("TransformHandAndDeck {{ from: CardId({from}), into: CardId({into}) }}")
        }
        TransformChosenToEnemyDeckCopy(slot) => format!("TransformChosenToEnemyDeckCopy({slot})"),
        ActivateOwnFanfare => "ActivateOwnFanfare".to_string(),
        ReplaceDeck(cards) => format!("ReplaceDeck({cards:?})"),
        TransformDeckBottomToVictory => "TransformDeckBottomToVictory".to_string(),
        DiscardHandExcept(card) => format!("DiscardHandExcept(CardId({card}))"),
    }
}

/// `&Option` の `Some(…)`／`None`。素の引数と同じ整形。
fn option_arg<T>(value: Option<&T>, format: fn(&T, usize) -> String, level: usize) -> String {
    match value {
        Some(value) => format!("Some({})", format(value, level)),
        None => "None".to_string(),
    }
}

fn effects(steps: &[Effect], level: usize) -> Vec<String> {
    steps.iter().map(|step| effect_expr(step, level)).collect()
}

/// 入れ子の `Seq` を統合し、段の順序を保った並びにする。
fn flatten_seq(steps: &[Effect]) -> Vec<&Effect> {
    let mut flat = Vec::new();
    for step in steps {
        match step {
            Effect::Seq(inner) => flat.extend(flatten_seq(inner)),
            other => flat.push(other),
        }
    }
    flat
}

fn boxed_effect(effect: &Effect, level: usize) -> String {
    format!("Box::new({})", effect_expr(effect, level))
}

/// 引数の型が `Value` の場合の式。定数は `5.into()` の形式にする。
fn value_arg(value: &Value, level: usize) -> String {
    match value {
        // `-1.into()` は `-(1.into())` と読まれる。
        Value::Const(n) if *n < 0 => value_expr(value, level),
        Value::Const(n) => format!("{n}.into()"),
        other => value_expr(other, level),
    }
}

/// 引数が `impl Into<Value>` の場合の式。選択数の指定に使う。
fn count_arg(value: &Value, level: usize) -> String {
    match value {
        Value::Const(n) => n.to_string(),
        other => value_expr(other, level),
    }
}

fn boxed_value(value: &Value, level: usize) -> String {
    format!("Box::new({})", value_expr(value, level))
}

fn value_expr(value: &Value, level: usize) -> String {
    use Value::*;
    match value {
        Const(n) => format!("Value::Const({n})"),
        DiscardedCost => "Value::DiscardedCost".to_string(),
        ThisCost => "Value::ThisCost".to_string(),
        AllyFollowerCount => "Value::AllyFollowerCount".to_string(),
        AllFollowerCount => "Value::AllFollowerCount".to_string(),
        AddedCost => "Value::AddedCost".to_string(),
        LastHealed => "Value::LastHealed".to_string(),
        Combo => "Value::Combo".to_string(),
        ThisAtk => "Value::ThisAtk".to_string(),
        ThisLife => "Value::ThisLife".to_string(),
        OtherAllyFollowerCount => "Value::OtherAllyFollowerCount".to_string(),
        ArtifactKinds => "Value::ArtifactKinds".to_string(),
        FusedCost => "Value::FusedCost".to_string(),
        FusedKinds => "Value::FusedKinds".to_string(),
        AllyWardFollowerCount => "Value::AllyWardFollowerCount".to_string(),
        HandAmuletCount => "Value::HandAmuletCount".to_string(),
        ReturnedCount => "Value::ReturnedCount".to_string(),
        XFrom(n) => format!("Value::XFrom({n})"),
        AllySigils(kind) => format!("Value::AllySigils(SigilKind::{kind:?})"),
        EnteredThisBattleNamed(card) => {
            format!("Value::EnteredThisBattleNamed({})", card_id(*card))
        }
        FaithSplit(slot) => format!("Value::FaithSplit({slot})"),
        EnemyMinusAllyFollowerCount => "Value::EnemyMinusAllyFollowerCount".to_string(),
        ChosenAttack(slot) => format!("Value::ChosenAttack({slot})"),
        AllyFollowersOfOriginalCostAtLeast(n) => {
            format!("Value::AllyFollowersOfOriginalCostAtLeast({n})")
        }
        Neg(inner) => call("Value::Neg", &[boxed_value(inner, level + 1)], level),
        // 手札の枚数を読む値。
        HandCount(filter) => format!("Value::HandCount({})", card_filter_expr(filter, level + 1)),
        AllyFollowerCountOfTribe(tribe) => {
            format!("Value::AllyFollowerCountOfTribe({})", tribes_expr(*tribe))
        }
        OtherAllyCardCount => "Value::OtherAllyCardCount".to_string(),
        CrestCount => "Value::CrestCount".to_string(),
        DestroyedCount => "Value::DestroyedCount".to_string(),
        ChosenLife(slot) => format!("Value::ChosenLife({slot})"),
        DestroyedTribeAtkThisTurn(tribe) => {
            format!("Value::DestroyedTribeAtkThisTurn({})", tribes_expr(*tribe))
        }
        DestroyedTribeLifeThisTurn(tribe) => {
            format!("Value::DestroyedTribeLifeThisTurn({})", tribes_expr(*tribe))
        }
        DeckBanishedCount => "Value::DeckBanishedCount".to_string(),
        DiscardedCount => "Value::DiscardedCount".to_string(),
        EnemyLeaderMissingLife => "Value::EnemyLeaderMissingLife".to_string(),
        ThisCountdown => "Value::ThisCountdown".to_string(),
        If(cond, then, otherwise) => match (&**then, &**otherwise) {
            (Const(a), Const(b)) => call(
                "Value::when",
                &[cond_expr(cond, level + 1), a.to_string(), b.to_string()],
                level,
            ),
            _ => call(
                "Value::If",
                &[
                    boxed_cond(cond, level + 1),
                    boxed_value(then, level + 1),
                    boxed_value(otherwise, level + 1),
                ],
                level,
            ),
        },
    }
}

fn boxed_cond(cond: &Cond, level: usize) -> String {
    format!("Box::new({})", cond_expr(cond, level))
}

fn cond_expr(cond: &Cond, level: usize) -> String {
    use Cond::*;
    match cond {
        Enhanced(n) => format!("Cond::Enhanced({n})"),
        Overflow => "Cond::Overflow".to_string(),
        SuperEvolving => "Cond::SuperEvolving".to_string(),
        MaxPpAtLeast(n) => format!("Cond::MaxPpAtLeast({n})"),
        OwnLeaderLifeAtMost(n) => format!("Cond::OwnLeaderLifeAtMost({n})"),
        SuperEvolveTurn => "Cond::SuperEvolveTurn".to_string(),
        HandSpellsAtLeast(n) => format!("Cond::HandSpellsAtLeast({n})"),
        OwnBoardAtLeast(n) => format!("Cond::OwnBoardAtLeast({n})"),
        OwnSuperEvolvedFollower => "Cond::OwnSuperEvolvedFollower".to_string(),
        OwnEvolvedFollower => "Cond::OwnEvolvedFollower".to_string(),
        ThisEvolved => "Cond::ThisEvolved".to_string(),
        DiscardedKind(kind) => format!("Cond::DiscardedKind({})", kind_expr(*kind)),
        ThisCostIs(n) => format!("Cond::ThisCostIs({n})"),
        ThisCostAtMost(n) => format!("Cond::ThisCostAtMost({n})"),
        OwnLeaderDamagedThisTurn => "Cond::OwnLeaderDamagedThisTurn".to_string(),
        OwnLifeBelowEnemy => "Cond::OwnLifeBelowEnemy".to_string(),
        HandAndDeckAtLeast(filter, n) => call(
            "Cond::HandAndDeckAtLeast",
            &[card_filter_expr(filter, level + 1), n.to_string()],
            level,
        ),
        AttackingFollower => "Cond::AttackingFollower".to_string(),
        EngagedDamaged => "Cond::EngagedDamaged".to_string(),

        HandTopOriginalCostsExceed(n) => format!("Cond::HandTopOriginalCostsExceed({n})"),
        AttackedLeaderLastTurn => "Cond::AttackedLeaderLastTurn".to_string(),
        RallyAtLeast(n) => format!("Cond::RallyAtLeast({n})"),
        OwnTurn => "Cond::OwnTurn".to_string(),
        GaugeAtLeast(n) => format!("Cond::GaugeAtLeast({n})"),
        ComboAtLeast(n) => format!("Cond::ComboAtLeast({n})"),
        ArtifactKindsAtLeast(n) => format!("Cond::ArtifactKindsAtLeast({n})"),
        OwnFollowerOriginalCostAtLeast(n) => {
            format!("Cond::OwnFollowerOriginalCostAtLeast({n})")
        }
        FusedCostAtLeast(n) => format!("Cond::FusedCostAtLeast({n})"),
        FusedKindsAtLeast(n) => format!("Cond::FusedKindsAtLeast({n})"),
        DeckHighlander => "Cond::DeckHighlander".to_string(),
        OwnAmuletsAtLeast(n) => format!("Cond::OwnAmuletsAtLeast({n})"),
        OwnCardOriginalCostAtLeast(n) => format!("Cond::OwnCardOriginalCostAtLeast({n})"),
        Chose(slot) => format!("Cond::Chose({slot})"),
        ChoseAlly(slot, kind) => format!("Cond::ChoseAlly({slot}, CardKind::{kind:?})"),
        DeckHighlanderAtPlay => "Cond::DeckHighlanderAtPlay".to_string(),
        HandSameCostAtLeast(n) => format!("Cond::HandSameCostAtLeast({n})"),
        OwnLifeAboveEnemy => "Cond::OwnLifeAboveEnemy".to_string(),
        OwnLastWordsCard => "Cond::OwnLastWordsCard".to_string(),
        XRaisedAtLeast(n) => format!("Cond::XRaisedAtLeast({n})"),
        EnteredThisBattleNamedAtLeast(card, n) => format!(
            "Cond::EnteredThisBattleNamedAtLeast({}, {n})",
            card_id(*card)
        ),
        // 自分の場の同名のカード。
        OwnNamedOnBoard(card) => format!("Cond::OwnNamedOnBoard({})", card_id(*card)),
        BothMaxPpAtLeast(n) => format!("Cond::BothMaxPpAtLeast({n})"),
        NoAllyFollowerAttackedThisTurn => "Cond::NoAllyFollowerAttackedThisTurn".to_string(),
        ThisLifeAtMost(n) => format!("Cond::ThisLifeAtMost({n})"),
        ThisAtkLessThanLife => "Cond::ThisAtkLessThanLife".to_string(),
        ThisAtkGreaterThanLife => "Cond::ThisAtkGreaterThanLife".to_string(),
        ActedAmuletThisTurn(tribe) => {
            format!("Cond::ActedAmuletThisTurn({})", tribes_expr(*tribe))
        }
        HandCountAtLeast(n) => format!("Cond::HandCountAtLeast({n})"),
        // これが超進化している。
        ThisSuperEvolved => "Cond::ThisSuperEvolved".to_string(),
        BattleEvolvesAtLeast(n) => format!("Cond::BattleEvolvesAtLeast({n})"),
        PlayedOriginalCostsInclude(costs) => format!("Cond::PlayedOriginalCostsInclude({costs})"),
        OtherCardOfOriginalCostOnBoard(cost) => {
            format!("Cond::OtherCardOfOriginalCostOnBoard({cost})")
        }
        OwnCardsOfOriginalCostAtLeast { cost, count, other } => struct_lit(
            "Cond::OwnCardsOfOriginalCostAtLeast",
            &[
                ("cost", cost.to_string()),
                ("count", count.to_string()),
                ("other", other.to_string()),
            ],
            level,
        ),
        Not(inner) => call("Cond::Not", &[boxed_cond(inner, level + 1)], level),
    }
}

fn target_expr(target: &cardsim_core::effect::Target, level: usize) -> String {
    use cardsim_core::effect::Target::*;
    match target {
        Chosen(slot) => format!("Chosen({slot})"),
        AllChosen => "AllChosen".to_string(),
        This => "This".to_string(),
        Summoned => "Summoned".to_string(),
        Added => "Added".to_string(),
        AddedThisActivation => "AddedThisActivation".to_string(),
        LinkedFaith => "LinkedFaith".to_string(),
        Entering => "Entering".to_string(),
        Engaged => "Engaged".to_string(),
        Remembered => "Remembered".to_string(),
        EnemyFollowers => "EnemyFollowers".to_string(),
        RandomEnemyFollowers(n) => format!("RandomEnemyFollowers({n})"),
        RandomEnemyFollowersNotChosen(slot, n) => {
            format!("RandomEnemyFollowersNotChosen({slot}, {n})")
        }
        RandomEnemyMaxAtk(n) => format!("RandomEnemyMaxAtk({n})"),
        RandomMaxAtkFollowers(n) => format!("RandomMaxAtkFollowers({n})"),
        RandomEnemyFollowersWith(keywords, n) => {
            format!("RandomEnemyFollowersWith({}, {n})", keywords_arg(*keywords))
        }
        RandomOtherFollowers(n) => format!("RandomOtherFollowers({n})"),
        RandomAllyFollowers(n) => format!("RandomAllyFollowers({n})"),
        RandomAllySuperEvolved(n) => format!("RandomAllySuperEvolved({n})"),
        RandomAllyWithLastWords(n) => format!("RandomAllyWithLastWords({n})"),
        RandomAllyNamed(card, n) => format!("RandomAllyNamed({}, {n})", card_id(*card)),
        RandomAllyWhere(filter, n) => call(
            "RandomAllyWhere",
            &[ally_filter_expr(filter, level + 1), n.to_string()],
            level,
        ),
        AllyFollowers => "AllyFollowers".to_string(),
        OtherAllyFollowers => "OtherAllyFollowers".to_string(),
        AllyUnevolvedFollowers => "AllyUnevolvedFollowers".to_string(),
        OtherAllyFollowersOfClass(class) => {
            format!("OtherAllyFollowersOfClass({})", class_expr(*class))
        }
        AllyFollowersOfTribe(tribe) => format!("AllyFollowersOfTribe({})", tribes_expr(*tribe)),
        AllyNamed(card) => format!("AllyNamed({})", card_id(*card)),
        AllFollowers => "AllFollowers".to_string(),
        AllFollowersNotOfTribe(tribe) => {
            format!("AllFollowersNotOfTribe({})", tribes_expr(*tribe))
        }
        OtherFollowers => "OtherFollowers".to_string(),
        AllAmulets => "AllAmulets".to_string(),
        AllyAmulets => "AllyAmulets".to_string(),
        AllyAmuletsOfTribe(tribe) => format!("AllyAmuletsOfTribe(Tribes::{tribe:?})"),
        MaxLifeFollowers => "MaxLifeFollowers".to_string(),
        MaxLifeLeaders => "MaxLifeLeaders".to_string(),
        EnemyHandFollowers => "EnemyHandFollowers".to_string(),
        AllyHandFollowers => "AllyHandFollowers".to_string(),
        EnemyFollowersWithLife(life) => format!("EnemyFollowersWithLife({life})"),
        EnemyDamagedFollowers => "EnemyDamagedFollowers".to_string(),
        EnemyFollowersLifeAtMost(life) => format!("EnemyFollowersLifeAtMost({life})"),
        AllyHandCardsOfClass(class) => format!("AllyHandCardsOfClass({})", class_expr(*class)),
        AllyHandSpellsOfTribe(tribe) => {
            format!("AllyHandSpellsOfTribe({})", tribes_expr(*tribe))
        }
        AllyHandCards => "AllyHandCards".to_string(),
        EnemyLeader => "EnemyLeader".to_string(),
        OwnLeader => "OwnLeader".to_string(),
        AllLeaders => "AllLeaders".to_string(),
        MinLifeLeaders => "MinLifeLeaders".to_string(),
        // 他の味方のカードと相手の手札。
        OtherAllyCards => "OtherAllyCards".to_string(),
        EnemyHandCards => "EnemyHandCards".to_string(),
        RandomEnemyFollowersExceptEngaged(n) => {
            format!("RandomEnemyFollowersExceptEngaged({n})")
        }
        RandomEnemyFollowersAtkAtMost(atk, count) => format!(
            "RandomEnemyFollowersAtkAtMost({atk}, {})",
            value_arg(count, level + 1)
        ),
        AllyHandFollowersOfTribe(tribe) => {
            format!("AllyHandFollowersOfTribe({})", tribes_expr(*tribe))
        }
        EnemySameNameAsChosen => "EnemySameNameAsChosen".to_string(),
        // 相手のフォロワーとリーダー。
        EnemyFollowersAndLeader => "EnemyFollowersAndLeader".to_string(),
        // フォロワーすべてとリーダーを1段で。
        EnemyFollowersAndAllLeaders => "EnemyFollowersAndAllLeaders".to_string(),
        AllyFollowersAndLeader => "AllyFollowersAndLeader".to_string(),
        AllyHandCardsMatching(filter) => call(
            "AllyHandCardsMatching",
            &[card_filter_expr(filter, level + 1)],
            level,
        ),
        RandomAllyHandCardsMatching(filter, n) => call(
            "RandomAllyHandCardsMatching",
            &[card_filter_expr(filter, level + 1), n.to_string()],
            level,
        ),
        LeftmostAllyFollowerOfClass(class) => {
            format!("LeftmostAllyFollowerOfClass(Class::{class:?})")
        }
        LeftmostAllyFollowers(n) => format!("LeftmostAllyFollowers({n})"),
    }
}

fn choice_filter_expr(filter: &ChoiceFilter, level: usize) -> String {
    use ChoiceFilter::*;
    match filter {
        EnemyFollower => "EnemyFollower".to_string(),
        EnemyFollowerOrLeader => "EnemyFollowerOrLeader".to_string(),
        EnemyFollowerLifeAtMost(life) => format!("EnemyFollowerLifeAtMost({life})"),
        EnemyDamagedFollower => "EnemyDamagedFollower".to_string(),
        OtherAllyFollower => "OtherAllyFollower".to_string(),
        OtherAllyUnevolvedFollower => "OtherAllyUnevolvedFollower".to_string(),
        OtherFollower => "OtherFollower".to_string(),
        AllyFollower => "AllyFollower".to_string(),
        AllyCard => "AllyCard".to_string(),
        BoardCard => "BoardCard".to_string(),
        AllyHandFollower => "AllyHandFollower".to_string(),
        AllyHandCard => "AllyHandCard".to_string(),
        AllyHandSpell => "AllyHandSpell".to_string(),
        AllyHandSpellboost => "AllyHandSpellboost".to_string(),
        AllyFollowerNamed(card) => format!("AllyFollowerNamed({})", card_id(*card)),
        AllyFollowerOfTribe(tribe) => format!("AllyFollowerOfTribe({})", tribes_expr(*tribe)),
        AllyFollowerOfOriginalCostAtLeast(n) => {
            format!("AllyFollowerOfOriginalCostAtLeast({n})")
        }
        AllyHandFollowerOfTribe { tribe, max_cost } => struct_lit(
            "AllyHandFollowerOfTribe",
            &[
                ("tribe", tribes_expr(*tribe)),
                (
                    "max_cost",
                    match max_cost {
                        Some(cost) => format!("Some({cost})"),
                        None => "None".to_string(),
                    },
                ),
            ],
            level,
        ),
        FusionMaterial(filter) => call(
            "FusionMaterial",
            &[fusion_filter_expr(filter, level + 1)],
            level,
        ),
        Mode(n) => format!("Mode({n})"),
        // 手札のアミュレットと相手の盤面のカード。
        AllyHandAmulet => "AllyHandAmulet".to_string(),
        EnemyBoardCard => "EnemyBoardCard".to_string(),
        BoardFollower => "BoardFollower".to_string(),
        EnemySuperEvolvedFollower => "EnemySuperEvolvedFollower".to_string(),
        EnemyFollowerAtkAtMost(atk) => format!("EnemyFollowerAtkAtMost({atk})"),
        AllyFollowerWithKeyword(keywords) => {
            format!("AllyFollowerWithKeyword({})", keywords_arg(*keywords))
        }
    }
}

fn fusion_filter_expr(filter: &FusionFilter, level: usize) -> String {
    match filter {
        FusionFilter::Kind { kind, class, tribe } => struct_lit(
            "FusionFilter::Kind",
            &[
                ("kind", option_str(*kind, kind_expr)),
                ("class", option_str(*class, class_expr)),
                ("tribe", tribes_expr(*tribe)),
            ],
            level,
        ),
        FusionFilter::Names(first, second) => format!(
            "FusionFilter::Names({}, {})",
            card_id(*first),
            card_id(*second)
        ),
    }
}

fn option_str<T>(value: Option<T>, format: fn(T) -> String) -> String {
    match value {
        Some(value) => format!("Some({})", format(value)),
        None => "None".to_string(),
    }
}

fn ally_filter_expr(filter: &AllyFilter, level: usize) -> String {
    let mut fields: Vec<(&str, String)> = Vec::new();
    if filter.tribe != Tribes::NONE {
        fields.push(("tribe", tribes_expr(filter.tribe)));
    }
    if filter.other {
        fields.push(("other", "true".to_string()));
    }
    if filter.unevolved {
        fields.push(("unevolved", "true".to_string()));
    }
    if filter.not_attacked {
        fields.push(("not_attacked", "true".to_string()));
    }
    if filter.keywords != Keywords::NONE {
        fields.push(("keywords", keywords_arg(filter.keywords)));
    }
    if let Some(cost) = filter.min_original_cost {
        fields.push(("min_original_cost", format!("Some({cost})")));
    }
    struct_lit_default("AllyFilter", &fields, level)
}

fn card_filter_expr(filter: &CardFilter, level: usize) -> String {
    let mut fields: Vec<(&str, String)> = Vec::new();
    if let Some(kind) = filter.kind {
        fields.push(("kind", format!("Some({})", kind_expr(kind))));
    }
    if let Some(class) = filter.class {
        fields.push(("class", format!("Some({})", class_expr(class))));
    }
    if filter.tribe != Tribes::NONE {
        fields.push(("tribe", tribes_expr(filter.tribe)));
    }
    if let Some(cost) = filter.min_cost {
        fields.push(("min_cost", format!("Some({cost})")));
    }
    if let Some(cost) = filter.max_cost {
        fields.push(("max_cost", format!("Some({cost})")));
    }
    // 「コストXの…」（Xは値）と「体力nの…」。
    if let Some(cost) = &filter.cost {
        fields.push((
            "cost",
            format!("Some(Box::new({}))", value_arg(cost, level + 1)),
        ));
    }
    if let Some(life) = filter.life {
        fields.push(("life", format!("Some({life})")));
    }
    if let Some(card) = filter.card {
        fields.push(("card", format!("Some({})", card_id(card))));
    }
    if filter.keywords != Keywords::NONE {
        fields.push(("keywords", keywords_arg(filter.keywords)));
    }
    if filter.fusion {
        fields.push(("fusion", "true".to_string()));
    }
    if let Some(cost) = filter.min_original_cost {
        fields.push(("min_original_cost", format!("Some({cost})")));
    }
    struct_lit_default("CardFilter", &fields, level)
}

fn trigger_expr(trigger: Trigger) -> String {
    match trigger {
        Trigger::Fanfare => "Fanfare".to_string(),
        Trigger::Spell => "Spell".to_string(),
        Trigger::Evolve => "Evolve".to_string(),
        Trigger::SuperEvolve => "SuperEvolve".to_string(),
        Trigger::Engage(cost) => format!("Engage({cost})"),
        Trigger::Fused => "Fused".to_string(),
        Trigger::On(watch) => watch_expr(watch),
    }
}

fn watch_expr(watch: Watch) -> String {
    for (trigger, name) in [
        (Trigger::last_words(), "Trigger::last_words()"),
        (Trigger::strike(), "Trigger::strike()"),
        (Trigger::clash(), "Trigger::clash()"),
        (Trigger::spellboosted(), "Trigger::spellboosted()"),
    ] {
        if trigger.watch() == Some(watch) {
            return name.to_string();
        }
    }
    let mut out = format!("Watch::on({})", event_expr(watch.event));
    let default_actor = if watch.event.has_actor() {
        Actor::This
    } else {
        Actor::Nobody
    };
    if watch.actor != default_actor {
        out.push_str(&format!(".by({})", actor_expr(watch.actor)));
    }
    if watch.zone != Zone::FIELD {
        out.push_str(&format!(".at({})", zone_expr(watch.zone)));
    }
    let filter = watch.filter;
    match filter.kind {
        SubjectKind::Any => {}
        SubjectKind::Card(kind) => {
            out.push_str(&format!(".kind({})", kind_expr(kind)));
        }
        SubjectKind::FollowerOrAmulet => {
            out.push_str(".kinds(SubjectKind::FollowerOrAmulet)");
        }
    }
    if filter.tribe != Tribes::NONE {
        out.push_str(&format!(".tribe({})", tribes_expr(filter.tribe)));
    }
    if filter.keyword != Keywords::NONE {
        out.push_str(&format!(".keyword({})", keywords_arg(filter.keyword)));
    }
    if let Some(card) = filter.card {
        out.push_str(&format!(".card({})", card_id(card)));
    }
    if let Some(class) = filter.class {
        out.push_str(&format!(".class({})", class_expr(class)));
    }
    if let Some(cost) = filter.min_original_cost {
        out.push_str(&format!(".min_original_cost({cost})"));
    }
    if let Some(cost) = filter.original_cost {
        out.push_str(&format!(".original_cost({cost})"));
    }
    if let Some(bits) = filter.cost_in {
        out.push_str(&format!(".cost_in({})", cost_bits(bits)));
    }
    if filter.super_evolved {
        out.push_str(".super_evolved()");
    }
    if filter.cost_changed {
        out.push_str(".cost_changed()");
    }
    if filter.enhanced {
        out.push_str(".enhanced()");
    }
    if filter.loot {
        out.push_str(".loot()");
    }
    if filter.amulet_material {
        out.push_str(".amulet_material()");
    }
    match watch.at_trigger {
        AtTrigger::None => {}
        AtTrigger::AllyCardPlayedSameCostOnBoard => {
            out.push_str(".at_trigger(AtTrigger::AllyCardPlayedSameCostOnBoard)");
        }
    }
    out
}

fn event_expr(event: Event) -> String {
    match event {
        Event::Entered => "Event::Entered".to_string(),
        Event::DirectSummoned => "Event::DirectSummoned".to_string(),
        Event::Played => "Event::Played".to_string(),
        Event::PlayedOrFused => "Event::PlayedOrFused".to_string(),
        Event::Fused => "Event::Fused".to_string(),
        Event::Evolved { kind, method } => format!(
            "Event::Evolved {{ kind: EvolutionKind::{}, method: EvolutionMethod::{} }}",
            match kind {
                EvolutionKind::Evolved => "Evolved",
                EvolutionKind::SuperEvolved => "SuperEvolved",
                EvolutionKind::Either => "Either",
            },
            match method {
                EvolutionMethod::Points => "Points",
                EvolutionMethod::Effect => "Effect",
                EvolutionMethod::Either => "Either",
            }
        ),
        Event::Attacked { target } => format!(
            "Event::Attacked {{ target: AttackTargetKind::{} }}",
            match target {
                AttackTargetKind::Follower => "Follower",
                AttackTargetKind::Leader => "Leader",
                AttackTargetKind::Either => "Either",
            }
        ),
        Event::Clashed => "Event::Clashed".to_string(),
        Event::Destroyed => "Event::Destroyed".to_string(),
        Event::Left => "Event::Left".to_string(),
        Event::Banished => "Event::Banished".to_string(),
        Event::SurvivedDamage => "Event::SurvivedDamage".to_string(),
        Event::LifeLowered => "Event::LifeLowered".to_string(),
        Event::StatRaised => "Event::StatRaised".to_string(),
        Event::LeaderHealed => "Event::LeaderHealed".to_string(),
        Event::LeaderDamaged => "Event::LeaderDamaged".to_string(),
        Event::Drawn => "Event::Drawn".to_string(),
        Event::Discarded => "Event::Discarded".to_string(),
        Event::Spellboosted => "Event::Spellboosted".to_string(),
        Event::EarthRite => "Event::EarthRite".to_string(),
        Event::Engaged => "Event::Engaged".to_string(),
        Event::CrestGained => "Event::CrestGained".to_string(),
        Event::TurnStart(side) => {
            format!("Event::TurnStart(TurnSide::{})", turn_side_name(side))
        }
        Event::TurnEnd(side) => {
            format!("Event::TurnEnd(TurnSide::{})", turn_side_name(side))
        }
    }
}

fn turn_side_name(side: TurnSide) -> &'static str {
    match side {
        TurnSide::Own => "Own",
        TurnSide::Opponent => "Opponent",
        TurnSide::Either => "Either",
    }
}

fn actor_expr(actor: Actor) -> String {
    format!(
        "Actor::{}",
        match actor {
            Actor::This => "This",
            Actor::Ally => "Ally",
            Actor::OtherAlly => "OtherAlly",
            Actor::Enemy => "Enemy",
            Actor::Either => "Either",
            Actor::Nobody => "Nobody",
        }
    )
}

fn zone_expr(zone: Zone) -> String {
    if zone == Zone::FIELD {
        "Zone::FIELD".to_string()
    } else if zone == Zone::HAND {
        "Zone::HAND".to_string()
    } else if zone == Zone::DECK {
        "Zone::DECK".to_string()
    } else if zone == Zone::FIELD.union(Zone::HAND) {
        "Zone::FIELD.union(Zone::HAND)".to_string()
    } else if zone == Zone::FIELD.union(Zone::DECK) {
        "Zone::FIELD.union(Zone::DECK)".to_string()
    } else if zone == Zone::HAND.union(Zone::DECK) {
        "Zone::HAND.union(Zone::DECK)".to_string()
    } else {
        "Zone::FIELD.union(Zone::HAND).union(Zone::DECK)".to_string()
    }
}

fn card_id(card: CardId) -> String {
    format!("CardId({card})")
}

fn kind_expr(kind: CardKind) -> String {
    match kind {
        CardKind::Follower => "CardKind::Follower".to_string(),
        CardKind::Spell => "CardKind::Spell".to_string(),
        CardKind::Amulet => "CardKind::Amulet".to_string(),
        CardKind::Crest => "CardKind::Crest".to_string(),
    }
}

fn class_expr(class: Class) -> String {
    match class {
        Class::Neutral => "Class::Neutral".to_string(),
        Class::Forest => "Class::Forest".to_string(),
        Class::Sword => "Class::Sword".to_string(),
        Class::Rune => "Class::Rune".to_string(),
        Class::Dragon => "Class::Dragon".to_string(),
        Class::Abyss => "Class::Abyss".to_string(),
        Class::Haven => "Class::Haven".to_string(),
        Class::Portal => "Class::Portal".to_string(),
    }
}

/// 見張りが照合するコストのビット集合を、スクリプトに書く2進表記にする。
fn cost_bits(bits: u16) -> String {
    if bits == 0 {
        return "0".to_string();
    }
    let mut digits = format!("{bits:b}");
    while digits.len() % 4 != 0 {
        digits.insert(0, '0');
    }
    let mut out = String::from("0b");
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && index % 4 == 0 {
            out.push('_');
        }
        out.push(digit);
    }
    out
}

/// キーワードを定数名に写す表。並びは `Keywords::ALL` と同じビットの順。
const KEYWORD_NAMES: [(Keywords, &str); Keywords::COUNT] = [
    (Keywords::WARD, "WARD"),
    (Keywords::STORM, "STORM"),
    (Keywords::RUSH, "RUSH"),
    (Keywords::BANE, "BANE"),
    (Keywords::DRAIN, "DRAIN"),
    (Keywords::AMBUSH, "AMBUSH"),
    (Keywords::INTIMIDATE, "INTIMIDATE"),
    (Keywords::AURA, "AURA"),
    (Keywords::BARRIER, "BARRIER"),
    (Keywords::DOUBLE_ATTACK, "DOUBLE_ATTACK"),
    (Keywords::CANNOT_ATTACK, "CANNOT_ATTACK"),
    (Keywords::INDESTRUCTIBLE, "INDESTRUCTIBLE"),
    (Keywords::TRIPLE_ATTACK, "TRIPLE_ATTACK"),
    (Keywords::IGNORE_WARD, "IGNORE_WARD"),
    (Keywords::BANISH_ON_LEAVE, "BANISH_ON_LEAVE"),
    (Keywords::DAMAGE_CAP_3, "DAMAGE_CAP_3"),
    (Keywords::CHOICE_LOCK, "CHOICE_LOCK"),
    (
        Keywords::CANNOT_ATTACK_WITHOUT_OVERFLOW,
        "CANNOT_ATTACK_WITHOUT_OVERFLOW",
    ),
];

/// `Keywords::A | Keywords::B`。定数が覆わないビットは `None`（下書きは推測せずTODOを残す）。
fn keywords_expr(keywords: Keywords) -> Option<String> {
    if keywords == Keywords::NONE {
        return Some("Keywords::NONE".to_string());
    }
    let mut parts = Vec::new();
    let mut covered = Keywords::NONE;
    for (bit, name) in KEYWORD_NAMES {
        if keywords.contains(bit) {
            parts.push(format!("Keywords::{name}"));
            covered = covered.union(bit);
        }
    }
    if covered != keywords {
        return None;
    }
    Some(parts.join(" | "))
}

fn keywords_arg(keywords: Keywords) -> String {
    keywords_expr(keywords).unwrap_or_else(|| "Keywords::NONE".to_string())
}

/// `Rewrite` をRustの式として出力する。
fn rewrite_expr(rewrite: Rewrite) -> String {
    match rewrite {
        Rewrite::AttacksPerTurn(n) => format!("Rewrite::AttacksPerTurn({n})"),
        Rewrite::CannotAttack => "Rewrite::CannotAttack".to_string(),
        Rewrite::CannotAttackWithoutOverflow => "Rewrite::CannotAttackWithoutOverflow".to_string(),
        Rewrite::IgnoreWard => "Rewrite::IgnoreWard".to_string(),
        Rewrite::IndestructibleByAbilities => "Rewrite::IndestructibleByAbilities".to_string(),
        Rewrite::DamageCap { at_least, to } => {
            format!("Rewrite::DamageCap {{ at_least: {at_least}, to: {to} }}")
        }
        Rewrite::DamageTakenPlus(n) => format!("Rewrite::DamageTakenPlus({n})"),
        Rewrite::ChoiceLock => "Rewrite::ChoiceLock".to_string(),
        Rewrite::BanishOnLeave => "Rewrite::BanishOnLeave".to_string(),
        Rewrite::Unplayable => "Rewrite::Unplayable".to_string(),
        Rewrite::SuppressFollowerFanfare => "Rewrite::SuppressFollowerFanfare".to_string(),
        Rewrite::ModeCountPlus(n) => format!("Rewrite::ModeCountPlus({n})"),
    }
}

/// キーワードか書き換えを起点に `Gift` の式を組み立てる。永続なら `.until(…)` は付けない。
fn gift_expr(gift: &Gift, level: usize) -> String {
    let mut methods: Vec<String> = Vec::new();
    let base = if gift.keywords != Keywords::NONE {
        methods.extend(
            gift.rewrites
                .iter()
                .map(|r| format!("and({})", rewrite_expr(*r))),
        );
        keywords_arg(gift.keywords)
    } else if let Some((first, rest)) = gift.rewrites.split_first() {
        methods.extend(rest.iter().map(|r| format!("and({})", rewrite_expr(*r))));
        rewrite_expr(*first)
    } else {
        "Keywords::NONE".to_string()
    };
    let base = if base.contains(" | ") {
        format!("({base})")
    } else {
        base
    };
    if gift.until != Until::Permanent {
        methods.push(format!("until(Until::{:?})", gift.until));
    }
    if methods.is_empty() {
        format!("{base}.into()")
    } else {
        chain(base, &methods, level)
    }
}

/// タイプのビット集合を定数名の和として出力する。定数がないビットは `Tribes::from_id` で表す。
fn tribes_expr(tribes: Tribes) -> String {
    if tribes == Tribes::NONE {
        return "Tribes::NONE".to_string();
    }
    const NAMES: [(u32, &str); 12] = [
        (2, "OFFICER"),
        (3, "LUMINOUS"),
        (4, "LEVIN"),
        (5, "PIXIE"),
        (6, "DEPARTED"),
        (8, "EARTH_SIGIL"),
        (14, "ARTIFACT"),
        (15, "PUPPETRY"),
        (17, "MARINE"),
        (18, "LOOT"),
        (19, "ENCROACHER"),
        (21, "CLUE"),
    ];
    let mut parts = Vec::new();
    for id in 0..32u32 {
        if tribes.matches(Tribes::from_id(id)) {
            parts.push(match NAMES.iter().find(|(bit, _)| *bit == id) {
                Some((_, name)) => format!("Tribes::{name}"),
                None => format!("Tribes::from_id({id})"),
            });
        }
    }
    parts.join(" | ")
}

/// 指定した弾のスクリプトの下書きを生成する。
/// クラスごとにファイルを保存し、未読部分はTODOコメントとして残す。
/// 既存スクリプトのあるカードでは照合結果も報告するが、不一致だけでは失敗にしない。
/// `--set` 未指定か許可リストの異常は終了コード2、保存の失敗は1、それ以外は0。
pub fn draft_mode(data: &str, selection: &Selection, out: Option<&String>) -> i32 {
    if selection.sets.is_empty() {
        eprintln!("draft: --set <set> is required (the number of the new set, e.g. --set 10010)");
        return 2;
    }
    let (catalog, names, targets) = load(data);
    let allow = match allowlist::Allowlist::load() {
        Ok(allow) => allow,
        Err(reason) => {
            eprintln!("{}: {reason}", allowlist::FILE);
            return 2;
        }
    };
    let scripts: BTreeMap<CardId, &CardDef> = targets
        .iter()
        .map(|card| (card.meta.def.id, &card.def))
        .collect();
    let cards: Vec<&CardMeta> = catalog
        .iter()
        .filter(|meta| selection.matches(&catalog, meta))
        .collect();
    let outcomes: Vec<parse::Outcome> = cards
        .iter()
        .map(|meta| parse::parse_card(meta, &names))
        .collect();
    let base = draft_base(out);

    println!("== probe draft ==");
    println!(
        "selection: {} ({} data cards)",
        selection.label(),
        cards.len()
    );
    println!("output: {}", base.display());
    for set in &selection.sets {
        let items: Vec<Item> = cards
            .iter()
            .zip(&outcomes)
            .filter(|(meta, _)| catalog.is_printed_in(meta.def.id, *set))
            .map(|(meta, outcome)| Item { meta, outcome })
            .collect();
        let dir = base.join(format!("set-{set}"));
        let files = draft_set(&dir, *set, &items);
        println!(
            "\n-- set {set}: {} cards, {} files --",
            items.len(),
            files.len()
        );
        if files.is_empty() {
            println!("  (no card of this set in the data: nothing written)");
        }
        for file in &files {
            if let Some(parent) = file.path.parent()
                && let Err(error) = std::fs::create_dir_all(parent)
            {
                eprintln!("{}: {error}", parent.display());
                return 1;
            }
            if let Err(error) = std::fs::write(&file.path, &file.text) {
                eprintln!("{}: {error}", file.path.display());
                return 1;
            }
            println!("  {}  {} cards", file.path.display(), file.cards);
        }
    }

    // 生成に使ったパース結果を既存スクリプトと照合する。
    let mut read = 0usize;
    let mut parts = 0usize;
    let mut cards_with_parts = 0usize;
    let mut scripted = 0usize;
    let mut new_cards = 0usize;
    let mut compared = 0usize;
    let mut equal = 0usize;
    let mut known = 0usize;
    let mut known_abilities = 0usize;
    let mut differences: Vec<Difference> = Vec::new();
    let mut read_scripted = 0usize;
    for (meta, outcome) in cards.iter().zip(&outcomes) {
        let script = scripts.get(&meta.def.id);
        if outcome.failures.is_empty() {
            read += 1;
            if script.is_some() {
                read_scripted += 1;
            }
        } else {
            cards_with_parts += 1;
            parts += outcome.failures.len();
        }
        let Some(script) = script else {
            new_cards += 1;
            continue;
        };
        scripted += 1;
        if !outcome.failures.is_empty() {
            continue;
        }
        let source_faith = meta
            .def
            .faith_link
            .and_then(|owner| scripts.get(&owner))
            .and_then(|owner| owner.faith);
        let check = compare_parsed(meta, script, source_faith, outcome);
        compared += check.ability_matches.len();
        let matched_here = check
            .ability_matches
            .iter()
            .filter(|(_, equal)| *equal)
            .count();
        equal += matched_here;
        if check.verdict == Verdict::Exact {
            continue;
        }
        if allow.get(meta.def.id).is_some() {
            known += 1;
            known_abilities += check.ability_matches.len() - matched_here;
            continue;
        }
        differences.push(Difference {
            id: meta.def.id,
            name: meta.def.name.clone(),
            script: (*script).clone(),
            parsed: (*outcome).clone(),
            check,
        });
    }
    let percent = |n: usize| {
        if cards.is_empty() {
            0.0
        } else {
            100.0 * n as f64 / cards.len() as f64
        }
    };
    println!("\n-- what the draft read --");
    println!(
        "  cards: {} (with a script {}, new {})",
        cards.len(),
        scripted,
        new_cards
    );
    println!("  read completely: {} ({:.1}%)", read, percent(read));
    if scripted > 0 && scripted < cards.len() {
        println!(
            "  of the scripted: {read_scripted} / {scripted} ({:.1}%)",
            100.0 * read_scripted as f64 / scripted as f64
        );
    }
    println!("  unsupported parts: {parts} (in {cards_with_parts} cards)");
    println!("\n-- the draft against the scripts (only cards read completely) --");
    println!(
        "  abilities compared: {compared} (equal {equal}, differing {}; of which the allowlist's {known_abilities})",
        compared - equal
    );
    println!(
        "  cards whose tree differs although read completely: {} (known differences in the allowlist: {known})",
        differences.len()
    );
    for difference in &differences {
        print_difference(difference, DifferenceKind::All);
    }
    0
}

/// 出力先の基点。明示した `--out` はそのまま使い、相対パスは実行するディレクトリを基準にOSが読む。
fn draft_base(out: Option<&String>) -> PathBuf {
    match out {
        Some(dir) => PathBuf::from(dir),
        None => default_draft_base(),
    }
}

/// `--out` 未指定時の出力先の基点。この道具が属する checkout（ワークスペースのルート）の `out/parser/draft`。
/// 入力ファイルの位置でも、実行するディレクトリでも変わらない。
fn default_draft_base() -> PathBuf {
    workspace_root().join("out").join("parser").join("draft")
}

/// この道具が属する checkout のルート。ビルドした `crates/parser` の2つ上。
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the manifest is in crates/parser")
        .to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::Names;
    use crate::selection::selected;
    use cardsim_core::{CardDef, CostChange};
    use cardsim_data::{CardCatalog, CardMeta};

    fn meta(id: u32, class: Class, kind: CardKind, text: &str, faith: Option<&str>) -> CardMeta {
        CardMeta {
            def: CardDef {
                id: CardId::new(id),
                name: "試験用のカード".to_string(),
                class,
                kind,
                cost: 2,
                atk: 1,
                life: 2,
                ..Default::default()
            },
            tribes: Vec::new(),
            is_token: false,
            rotation: true,
            text: cardsim_raw::card_text(text).expect("the sample has a card text"),
            evo_text: None,
            image_hash: String::new(),
            evo_image_hash: None,
            text_fingerprint: 0,
            styles: Vec::new(),
            faith_text: faith
                .map(|text| cardsim_raw::card_text(text).expect("the sample has a card text")),
        }
    }

    fn parsed(meta: &CardMeta) -> Outcome {
        // このテストの文面はタイプ名もクラス名も使わない。『…』の参照は架空のカード1枚だけなので、その名前だけを登録する。
        let mut names = crate::names::Names::default();
        names
            .cards
            .insert("試験用の灯".to_string(), CardId::new(5550100));
        crate::parse::parse_card(meta, &names)
    }

    #[test]
    fn a_spell_with_a_known_sentence_becomes_a_script() {
        let meta = meta(
            5000001,
            Class::Sword,
            CardKind::Spell,
            "自分のデッキから1枚を引く。",
            None,
        );
        let outcome = parsed(&meta);
        let block = card_block(&meta, &outcome);
        assert!(
            block.contains("r.script(5000001, &[], vec![Ability::new(Spell, Draw(1.into()))]);"),
            "{block}"
        );
        assert!(!block.contains("TODO"), "{block}");
    }

    #[test]
    fn an_ability_copying_the_fanfare_leaves_out_its_enhance_step() {
        let text = [
            "【ファンファーレ】",
            "自分のリーダーを1回復。",
            "\n【エンハンス_5】",
            "自分のデッキから1枚を引く。",
            "\n<hr><ev>【進化時】",
            "【ファンファーレ】",
            "と同じ能力が働く。</ev>",
        ]
        .concat();
        let meta = meta(5000007, Class::Sword, CardKind::Follower, &text, None);
        let outcome = parsed(&meta);
        assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
        let evolve = &outcome.card.abilities[1];
        assert_eq!(evolve.trigger, Trigger::Evolve);
        assert_eq!(
            evolve.effect,
            Effect::Heal(cardsim_core::effect::Target::OwnLeader, 1.into())
        );
    }

    #[test]
    fn an_unknown_keyword_and_an_unknown_sentence_are_left_as_todos() {
        let meta = meta(
            5000002,
            Class::Forest,
            CardKind::Follower,
            "【とんでもないキーワード】\nこのカードは未対応の言い回しをする。",
            None,
        );
        let outcome = parsed(&meta);
        assert!(!outcome.failures.is_empty());
        let block = card_block(&meta, &outcome);
        assert!(block.contains("// TODO（未対応）: "), "{block}");
        assert!(
            block.contains("このカードは未対応の言い回しをする"),
            "{block}"
        );
        // 何も推測しない：能力の無いスクリプトはそのまま書く。
        assert!(block.contains("r.vanilla(5000002);"), "{block}");
    }

    #[test]
    fn a_faith_and_countdown_become_the_printed_properties() {
        let meta = meta(
            5000003,
            Class::Haven,
            CardKind::Amulet,
            "【カウントダウン_3】\n【ファンファーレ】自分のデッキから9枚を引く。",
            Some(
                &[
                    "信仰値は2から始まる。\n<hr>",
                    "自分が",
                    "カードを【エンハンス】でプレイした",
                    "とき、信仰値を+1する。",
                ]
                .concat(),
            ),
        );
        let outcome = parsed(&meta);
        let block = card_block(&meta, &outcome);
        assert!(block.contains(".countdown(3)"), "{block}");
        assert!(
            block.contains("faith(2, FaithGain::EnhancedPlay)"),
            "{block}"
        );
    }

    #[test]
    fn printed_rewrites_become_rewrite_methods() {
        let follower = meta(
            5000005,
            Class::Forest,
            CardKind::Follower,
            "【守護】\n1ターンに2回攻撃できる。",
            None,
        );
        let block = card_block(&follower, &parsed(&follower));
        assert!(block.contains(".keywords(Keywords::WARD)"), "{block}");
        assert!(
            block.contains(".rewrite(Rewrite::AttacksPerTurn(2))"),
            "{block}"
        );
        assert!(!block.contains("Keywords::DOUBLE_ATTACK"), "{block}");

        let amulet = meta(
            5000006,
            Class::Portal,
            CardKind::Amulet,
            "プレイできない。",
            None,
        );
        let block = card_block(&amulet, &parsed(&amulet));
        assert!(block.contains(".rewrite(Rewrite::Unplayable)"), "{block}");
    }

    #[test]
    fn long_abilities_wrap_like_the_scripts() {
        let meta = meta(
            5000004,
            Class::Dragon,
            CardKind::Follower,
            "【ファンファーレ】自分の場の『試験用の灯』1枚を選ぶ。それに7ダメージ。\
             自分のリーダーを8回復。自分のPPを4回復。",
            None,
        );
        let outcome = parsed(&meta);
        let block = card_block(&meta, &outcome);
        // 式の各行はスクリプトが使う幅に収まる。
        for line in block.lines() {
            assert!(line.chars().count() <= WIDTH, "{line}");
        }
    }

    #[test]
    fn a_card_filter_becomes_a_default_expression() {
        assert_eq!(
            card_filter_expr(&CardFilter::default(), 0),
            "CardFilter { ..Default::default() }"
        );
        let filter = CardFilter {
            kind: Some(CardKind::Follower),
            max_cost: Some(3),
            ..Default::default()
        };
        let text = card_filter_expr(&filter, 0);
        assert!(text.contains("kind: Some(CardKind::Follower)"), "{text}");
        assert!(text.contains("max_cost: Some(3)"), "{text}");
        assert!(text.contains("..Default::default()"), "{text}");
    }

    #[test]
    fn a_discard_filter_keeps_its_tribe_in_the_draft() {
        let filter = CardFilter {
            kind: Some(CardKind::Amulet),
            tribe: Tribes::CLUE,
            ..Default::default()
        };
        let discard_all = Effect::DiscardHandMatching(filter.clone());
        let text = effect_expr(&discard_all, 0);
        assert!(text.contains("tribe: Tribes::CLUE"), "{text}");

        let discard_one = Effect::DiscardRandomHandMatching {
            filter,
            then: Box::new(Effect::Seq(Vec::new())),
        };
        let text = effect_expr(&discard_one, 0);
        assert!(text.contains("tribe: Tribes::CLUE"), "{text}");
    }

    #[test]
    fn keywords_and_tribes_are_written_as_the_scripts_write_them() {
        assert_eq!(
            keywords_expr(Keywords::STORM.union(Keywords::WARD)).as_deref(),
            Some("Keywords::WARD | Keywords::STORM")
        );
        assert_eq!(
            keywords_expr(Keywords::NONE).as_deref(),
            Some("Keywords::NONE")
        );
        assert_eq!(
            keywords_expr(Keywords::CHOICE_LOCK).as_deref(),
            Some("Keywords::CHOICE_LOCK")
        );
        assert_eq!(tribes_expr(Tribes::NONE), "Tribes::NONE");
        assert_eq!(tribes_expr(Tribes::PIXIE), "Tribes::PIXIE");
        // 名前の無いタイプIDにも書き方がある。
        assert_eq!(tribes_expr(Tribes::CLUE), "Tribes::CLUE");
        assert_eq!(tribes_expr(Tribes::from_id(22)), "Tribes::from_id(22)");
    }

    /// キーワードの名前の表が `Keywords::ALL` の各キーワードを1回ずつ、ビットの順に持つ。
    #[test]
    fn every_keyword_has_its_name_in_bit_order() {
        for (index, (keyword, _)) in KEYWORD_NAMES.iter().enumerate() {
            assert_eq!(*keyword, Keywords::ALL[index], "the name at {index}");
        }
    }

    #[test]
    fn a_drafted_deck_cost_change_uses_an_imported_name() {
        let change = Effect::ModifyDeckCosts {
            filter: CardFilter::ANY,
            change: CostChange::Set(5),
        };
        assert!(effect_expr(&change, 0).contains("CostChange::Set(5)"));
        let header = file_header(11, "test");
        let imports = header.split("use crate::Registry").next().unwrap();
        assert!(imports.contains(" CostChange,"), "{imports}");
    }

    #[test]
    fn a_grant_is_drafted_with_the_grant_effect() {
        use cardsim_core::effect::Target;

        let keyword = Effect::Grant(Target::Chosen(0), Keywords::RUSH.into());
        assert_eq!(
            effect_expr(&keyword, 0),
            "Grant(Chosen(0), Keywords::RUSH.into())"
        );
        let rewrite = Effect::Grant(
            Target::OwnLeader,
            Rewrite::CannotAttack.until(Until::OpponentTurnEnd),
        );
        assert_eq!(
            effect_expr(&rewrite, 0),
            "Grant(OwnLeader, Rewrite::CannotAttack.until(Until::OpponentTurnEnd))"
        );
        let both = Effect::Grant(
            Target::Chosen(0),
            Keywords::WARD.and(Rewrite::IndestructibleByAbilities),
        );
        assert_eq!(
            effect_expr(&both, 0),
            "Grant(Chosen(0), Keywords::WARD.and(Rewrite::IndestructibleByAbilities))"
        );
        let union = Effect::Grant(Target::Chosen(0), (Keywords::RUSH | Keywords::BANE).into());
        assert_eq!(
            effect_expr(&union, 0),
            "Grant(Chosen(0), (Keywords::RUSH | Keywords::BANE).into())"
        );
        let both_timed = Effect::Grant(
            Target::Chosen(0),
            Keywords::WARD
                .and(Rewrite::IndestructibleByAbilities)
                .until(Until::EndOfTurn),
        );
        assert_eq!(
            effect_expr(&both_timed, 0),
            "Grant(Chosen(0), Keywords::WARD.and(Rewrite::IndestructibleByAbilities).until(Until::EndOfTurn))"
        );
        let faith = Effect::Grant(Target::LinkedFaith, Rewrite::ModeCountPlus(1).into());
        assert_eq!(
            effect_expr(&faith, 0),
            "Grant(LinkedFaith, Rewrite::ModeCountPlus(1).into())"
        );
    }

    #[test]
    fn a_cost_bit_set_is_written_in_binary() {
        assert_eq!(cost_bits(0), "0");
        assert_eq!(cost_bits(0b0010_1010), "0b0010_1010");
        assert_eq!(cost_bits(0b1), "0b0001");
        assert_eq!(cost_bits(0b1_0000_0000), "0b0001_0000_0000");
    }

    #[test]
    fn the_trigger_shortcuts_round_trip() {
        assert_eq!(trigger_expr(Trigger::last_words()), "Trigger::last_words()");
        assert_eq!(trigger_expr(Trigger::strike()), "Trigger::strike()");
        assert_eq!(trigger_expr(Trigger::clash()), "Trigger::clash()");
        assert_eq!(
            trigger_expr(Trigger::spellboosted()),
            "Trigger::spellboosted()"
        );
    }

    /// データに無い弾の2枚のカードを持つカタログ。
    /// 1枚は文法が知る文、もう1枚は未知のキーワードの印（照合ツールが見たことのない `<color=Keyword>` の語）と未知の文。
    /// IDと弾の番号は7桁なので、ガードがカードIDと取り違えない。
    const CATALOG: &str = r#"{
        "card_details": {
            "5550001": {
                "common": {
                    "card_id": 5550001,
                    "name": "試験用のフォロワー",
                    "class": 2,
                    "type": 1,
                    "cost": 2,
                    "atk": 2,
                    "life": 2,
                    "is_token": false,
                    "is_include_rotation": true,
                    "skill_text": "<color=Keyword>【とんでもないキーワード】</color>\n<hr>【ファンファーレ】自分のデッキから9枚を引く。\n<hr>このカードは未対応の言い回しをする。",
                    "card_set_id": 77777
                }
            },
            "5550002": {
                "common": {
                    "card_id": 5550002,
                    "name": "試験用のスペル",
                    "class": 2,
                    "type": 4,
                    "cost": 1,
                    "atk": 0,
                    "life": 0,
                    "is_token": false,
                    "is_include_rotation": true,
                    "skill_text": "自分のデッキから1枚を引く。",
                    "card_set_id": 77777
                }
            }
        },
        "tribe_names": {},
        "specific_effect_card_info": {}
    }"#;

    /// テストが書いてよい場所：`target/tmp`（ビルドの出力の隣）。
    fn temp_dir(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(name);
        std::fs::create_dir_all(&dir).expect("target/tmp");
        dir
    }

    /// 並列のテストでファイルを共有しないよう、呼び出しごとに別のパスを作る。
    fn write_catalog() -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            temp_dir("text-parse-tests").join(format!("cards-{}-{n}.json", std::process::id()));
        std::fs::write(&path, CATALOG).expect("write the test catalog");
        path
    }

    fn selection(sets: &[u32]) -> Selection {
        Selection {
            sets: sets.to_vec(),
            rotation_only: false,
        }
    }

    fn items(catalog: &CardCatalog) -> (Names, Vec<DraftFile>) {
        let (names, _) = crate::selection::prepare(catalog);
        let cards: Vec<&CardMeta> = catalog.iter().collect();
        let outcomes: Vec<crate::parse::Outcome> = cards
            .iter()
            .map(|meta| crate::parse::parse_card(meta, &names))
            .collect();
        let items: Vec<Item> = cards
            .iter()
            .zip(&outcomes)
            .map(|(meta, outcome)| Item { meta, outcome })
            .collect();
        let files = draft_set(&temp_dir("text-parse-draft-out"), 77777, &items);
        (names, files)
    }

    #[test]
    fn a_set_the_data_does_not_have_has_no_cards() {
        let path = write_catalog();
        let path = path.to_str().expect("utf-8 path");
        let (catalog, _, targets) = load(path);
        let unknown = selection(&[12345]);
        assert!(!catalog.is_empty());
        assert!(selected(&targets, &catalog, &unknown).is_empty());
        // どちらのモードもパニックしない：カードを数えず、何も書かない。
        // `check` は、この作り物のデータにスクリプトのあるカードが1枚も無いことを不足として報告するので1を返す。
        assert_eq!(crate::check::check(path, &unknown), 1);
        let out = temp_dir("text-parse-unknown");
        assert_eq!(
            draft_mode(path, &unknown, Some(&out.display().to_string())),
            0
        );
        assert!(!out.join("set-12345").exists());
    }

    #[test]
    fn draft_needs_a_set() {
        // `--set` が無ければデータを読む前に断るので、パスは存在しなくてよい。
        let missing = temp_dir("text-parse-draft-missing").join("cards.json");
        assert_eq!(
            draft_mode(&missing.to_string_lossy(), &Selection::default(), None),
            2
        );
    }

    #[test]
    fn a_new_set_is_drafted_with_todos_for_the_unknown_parts() {
        let path = write_catalog();
        let path = path.to_str().expect("utf-8 path");
        let (catalog, _names, _targets) = load(path);
        let (_, files) = items(&catalog);
        assert_eq!(files.len(), 1, "one class file (Sword)");
        let text = &files[0].text;
        assert_eq!(files[0].cards, 2);
        // 文法が知る文は能力になる。
        assert!(
            text.contains("Ability::new(Fanfare, Draw(9.into()))"),
            "the fanfare is written as an expression:\n{text}"
        );
        // 未知のキーワードの印と未知の文はTODOとして残る。
        assert!(text.contains("// TODO（未対応）: "), "{text}");
        assert!(text.contains("とんでもないキーワード"), "{text}");
        assert!(
            text.contains("このカードは未対応の言い回しをする"),
            "{text}"
        );
        // 何もスクリプトに推測しない。
        assert!(
            text.contains("r.script(5550002, &[], vec![Ability::new(Spell, Draw(1.into()))]);"),
            "{text}"
        );
    }

    #[test]
    fn a_card_of_the_data_with_no_script_is_a_new_card() {
        let path = write_catalog();
        let path = path.to_str().expect("utf-8 path");
        let out = temp_dir("text-parse-new");
        let set = selection(&[77777]);
        assert_eq!(draft_mode(path, &set, Some(&out.display().to_string())), 0);
        let file = out.join("set-77777").join("sword.rs");
        assert!(file.exists(), "{}", file.display());
        let text = std::fs::read_to_string(&file).expect("read the draft");
        assert!(
            text.contains("pub(crate) fn register(r: &mut impl Registry)"),
            "{text}"
        );
        assert!(text.contains("r.script(5550001,"), "{text}");
    }

    #[test]
    fn the_default_draft_output_is_the_checkout_out_directory() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("the manifest is in crates/parser");
        assert_eq!(
            default_draft_base(),
            root.join("out").join("parser").join("draft")
        );
        assert_eq!(workspace_root(), root);
        // 入力と実行場所を受け取らないので、どちらでも変わらない。
        assert!(default_draft_base().is_absolute());
    }

    /// 明示した `--out` はそのまま使う。相対パスは実行するディレクトリを基準にOSが読む。
    #[test]
    fn an_explicit_out_is_still_taken_as_given() {
        let relative = "drafts/here".to_string();
        assert_eq!(draft_base(Some(&relative)), PathBuf::from("drafts/here"));
        assert_eq!(draft_base(None), default_draft_base());
    }

    /// 書くのはその弾のディレクトリだけで、出力先の直下と別の弾のディレクトリのファイルは変えない。
    #[test]
    fn a_draft_leaves_the_other_files_in_its_output_alone() {
        let path = write_catalog();
        let path = path.to_str().expect("utf-8 path");
        let out = temp_dir(&format!("text-parse-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let kept = [
            (out.join("keep.txt"), "an existing file in the draft root\n"),
            (
                out.join("set-77778").join("keep.txt"),
                "an existing file in another set\n",
            ),
        ];
        for (file, text) in &kept {
            std::fs::create_dir_all(file.parent().expect("a parent")).expect("mkdir");
            std::fs::write(file, text).expect("write");
        }
        let code = draft_mode(path, &selection(&[77777]), Some(&out.display().to_string()));
        let written = out.join("set-77777").join("sword.rs").exists();
        let unchanged = kept
            .iter()
            .all(|(file, text)| std::fs::read_to_string(file).is_ok_and(|read| read == *text));
        let _ = std::fs::remove_dir_all(&out);
        assert_eq!(code, 0);
        assert!(written);
        assert!(unchanged, "the draft changed a file outside its set");
    }
}
