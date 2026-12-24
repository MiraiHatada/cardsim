//! 効果文からカードの能力と印刷された性質を読み取る。
//!
//! 文の規則は `RULES` の順に試す。一致した規則は文を消費し、不一致ならカーソルを維持する。
//! 試す規則数を変えた際の読取率は、文法の拡張効果の測定に使う。

use std::sync::atomic::{AtomicUsize, Ordering};

use cardsim_core::effect::{Event, FaithDef, FaithGain, Target};
use cardsim_core::{
    Ability, AbilityHome, Actor, AtTrigger, CardFilter, CardId, CardKind, ChoiceFilter, ChoiceSpec,
    Class, Cond, Effect, FusionFilter, Gift, Keywords, Rewrite, Tribes, Trigger, TurnSide, Until,
    Value, Watch, Zone,
};
use cardsim_data::CardMeta;

use crate::markup::{Markup, Segment};
use crate::names::{Names, keyword_of};

mod parts;
mod rules;

mod body;
mod cursor;
mod noun;
mod printed;
mod pronoun;
mod segment;

use parts::{
    AMULET, CARD, DE, DESTROYED, FOLLOWER, GA, HAS, IN_HAND, ONCE_PER_TURN, OWN, PLAYS, SELF,
    SPELLBOOST_HAS, WO, take_parts,
};
use rules::{
    Applied, PayHeader, RULES, is_replacement_only, np_card_filter, scan_x, take_cond_header,
    take_cond_prefix, take_elided_cond_prefix, take_fusion_material, take_named_cond_prefix,
    take_pay_header, take_trigger_sentence, try_instead,
};

use body::{Body, LastRef, Vars, parse_body};
pub(crate) use cursor::Cur;
pub(crate) use printed::own_faith_text;
use printed::{faith, static_fields};
use segment::{
    Modification, ability_chunks, apply_play_mode_modification, parse_segment, play_mode_heading,
    trigger_subject,
};

/// 有効な文の規則の数（`usize::MAX` はすべて）。「規則n → 一致したカード」の曲線に使う。
static RULE_LIMIT: AtomicUsize = AtomicUsize::new(usize::MAX);

pub(crate) fn set_rule_limit(n: usize) {
    RULE_LIMIT.store(n, Ordering::Relaxed);
}

pub(crate) fn rule_count() -> usize {
    rules::RULES.len()
}

/// （規則の名前、一致した文の数）。`RULES` の順。
pub(crate) fn rule_uses() -> Vec<(&'static str, usize)> {
    rules::rule_uses()
}

pub(crate) fn reset_rule_uses() {
    rules::reset_rule_uses();
}

pub(crate) struct Ctx<'a> {
    pub names: &'a Names,
    pub kind: CardKind,
    /// 読んでいるカード。クレスト自身の段がIDを持つ（`Effect::AddCrestCountdown`）。
    pub card: Option<CardId>,
    /// 「それは「…」を持つ。」「自分の信仰は「…」を持つ。」：
    /// 「」の中の文は同じカードの能力（`Effect::GrantText`・`Effect::GrantFaith` はカードの能力の並びの添え字で名指す）。
    /// 規則はその場でパースしてここに記録し、`parse_card` が文面の順に読んだ能力の後に記録した能力を足す。
    /// そのため添え字はそのとき分かる（規則は `GRANT_TEXT_PLACEHOLDER + k` を書き、`parse_card` が直す）。
    granted: std::cell::RefCell<Vec<Ability>>,
}

/// 規則が記録したばかりの与える文に書く番号の基数。
pub(crate) const GRANT_TEXT_PLACEHOLDER: u8 = 200;

/// 【融合】は素材の枚数に印刷された上限が無い（「枚数の指定がない場合は一度に素材を何枚でも融合できる」）。
/// スクリプトは手札全体を上限として渡す（`MAX_FUSION_MATERIALS` = 8）。
const MAX_FUSION_MATERIALS: i32 = 8;

impl<'a> Ctx<'a> {
    pub(crate) fn new(names: &'a Names, kind: CardKind) -> Self {
        Ctx {
            names,
            kind,
            card: None,
            granted: std::cell::RefCell::new(Vec::new()),
        }
    }

    /// 「」の中の文をこのカードの能力としてパースし、`parse_card` の最後の書き換えのために番号を振る。
    /// 文法が知らない言い回しなら `None` （その文は未読のまま。中途半端な木構造にはしない）。
    fn remember_granted(&self, text: &str) -> Option<u8> {
        let ability = granted_ability(text, self)?;
        self.remember_appended(ability)
    }

    /// 「自分の信仰は「…」を持つ。」の「…」をこのカードの【信仰】の能力としてパースし、`GrantFaith` の段に仮の番号を振る。
    /// 引用の中に読めない文があれば `None`（能力を足さず、その文を未読にする）。
    fn remember_faith(&self, text: &str) -> Option<u8> {
        let ability = faith_ability(text, self)?;
        self.remember_appended(ability)
    }

    /// 引用した能力を、カードの能力の後ろに足す並びに記録する。
    fn remember_appended(&self, ability: Ability) -> Option<u8> {
        let mut granted = self.granted.borrow_mut();
        let index = u8::try_from(granted.len()).ok()?;
        granted.push(ability);
        index.checked_add(GRANT_TEXT_PLACEHOLDER)
    }

    fn granted_len(&self) -> usize {
        self.granted.borrow().len()
    }

    /// パースに失敗した部分の中で記録した文を捨てる。
    fn truncate_granted(&self, mark: usize) {
        self.granted.borrow_mut().truncate(mark);
    }

    fn take_granted(&self) -> Vec<Ability> {
        std::mem::take(&mut *self.granted.borrow_mut())
    }
}

/// 引用された文から、他のカードに与える【ラストワード】かターン終了時の能力を読む。
/// 「自分」と「相手」は能力を受け取ったカードを基準に読む [rule:text.works-as-holder]。
fn granted_ability(text: &str, ctx: &Ctx) -> Option<Ability> {
    let mut cur = Cur::new(text);
    cur.skip_ws();
    let mut probe = cur;
    let trigger = if let Some(token) = probe.take_tag() {
        if token != "ラストワード" {
            return None;
        }
        Trigger::last_words()
    } else if probe.eat("自分のターン終了時、") {
        Trigger::On(
            Watch::on(Event::TurnEnd(TurnSide::Own))
                .by(Actor::Nobody)
                .at(Zone::FIELD),
        )
    } else if probe.eat("相手のターン終了時、") {
        Trigger::On(
            Watch::on(Event::TurnEnd(TurnSide::Opponent))
                .by(Actor::Nobody)
                .at(Zone::FIELD),
        )
    } else if probe.eat("ターン終了時、") {
        Trigger::On(
            Watch::on(Event::TurnEnd(TurnSide::Either))
                .by(Actor::Nobody)
                .at(Zone::FIELD),
        )
    } else {
        return None;
    };
    let mut body = Body::new(Vars::default());
    parse_body(&mut probe, ctx, &mut body).ok()?;
    if !probe.done() || !body.choices.is_empty() {
        return None;
    }
    Some(Ability {
        trigger,
        choices: Vec::new(),
        effect: body.assemble(),
        home: AbilityHome::Granted,
    })
}

/// 「自分の信仰は「…」を持つ。」の「…」：【信仰】からだけ働く能力（`AbilityHome::Faith`）。トリガーは「…とき、」の文から読み、残りを効果にする。
/// カード自身の能力ではないので、文面の順に読んだ能力の後ろに足す。
fn faith_ability(text: &str, ctx: &Ctx) -> Option<Ability> {
    let mut cur = Cur::new(text);
    cur.skip_ws();
    let trigger = take_trigger_sentence(&mut cur, false, ctx)?;
    // Xの定義の文を読むのは `parse_segment` だけ。
    if trigger
        == Trigger::On(
            Watch::on(Event::Played)
                .by(Actor::Ally)
                .at(Zone::FIELD)
                .at_trigger(AtTrigger::AllyCardPlayedSameCostOnBoard),
        )
    {
        return None;
    }
    let mut body = Body::new(Vars::default());
    body.set_last(trigger_subject(trigger));
    parse_body(&mut cur, ctx, &mut body).ok()?;
    if !cur.done() || !body.choices.is_empty() {
        return None;
    }
    Some(Ability {
        trigger,
        choices: Vec::new(),
        effect: body.assemble(),
        home: AbilityHome::Faith,
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedCard {
    pub abilities: Vec<Ability>,
    pub enhance: Vec<u8>,
    pub keywords: Keywords,
    pub rewrites: Vec<Rewrite>,
    pub countdown: Option<u8>,
    pub has_spellboost: bool,
    pub faith: Option<FaithDef>,
    /// データの【信仰】の文面を読んだ値。別のカードの信仰に紐づくカードは、その文面の値。
    pub faith_text: Option<FaithDef>,
}

/// カードの一部が読めなかった理由：止まった印（`measure` が数える型。`opening:other` など）とそこに残った未読のテキスト（下書きの `// TODO（未対応）` 用）。
#[derive(Clone, Debug)]
pub struct Failure {
    pub segment: usize,
    pub reason: String,
    /// 未読の部分（文の位置で止まったのではないときは空）。
    pub text: String,
}

/// 区切りの中の停止：印と、残った未読のテキスト。
#[derive(Clone, Debug)]
pub(crate) struct Unread {
    pub reason: String,
    pub rest: String,
}

impl From<String> for Unread {
    fn from(reason: String) -> Self {
        Unread {
            reason,
            rest: String::new(),
        }
    }
}

impl From<&str> for Unread {
    fn from(reason: &str) -> Self {
        Unread {
            reason: reason.to_string(),
            rest: String::new(),
        }
    }
}

/// 1つの `<hr>` の区切りが何になったか。
enum SegmentParse {
    Ability {
        ability: Ability,
        /// 同じ区切りの次の文の「それ」が指すもの（超進化だけの行が前の能力を続けることがある）。
        last: LastRef,
    },
    /// 静的なキーワードかXの定義だけ。
    None,
    /// 「【ファンファーレ】と同じ能力が働く。」：前の能力をコピーする。
    /// 参照の前の文があれば、それはこの能力自身の段（【アクト】でこれを破壊してから【ファンファーレ】をコピーする、など）。
    SameAbility {
        source: TokenTrigger,
        own: Option<Trigger>,
        prefix: Vec<Effect>,
        prefix_choices: Vec<ChoiceSpec>,
    },
}

/// 「…と同じ能力が働く」の文が名指すトリガー。
enum TokenTrigger {
    Trigger(Trigger),
    /// 文法がトークンから名指せないトリガー（コスト付きの【アクト】など）。
    Other(&'static str),
}

/// 【ファンファーレ】の `Seq` 直下にある【エンハンス】条件つきの段を除く。
/// 【進化時】が【ファンファーレ】を参照しても【エンハンス】の効果は働かない 《カードQ&A:11103110》。
fn without_enhanced_steps(effect: Effect) -> Effect {
    let Effect::Seq(mut steps) = effect else {
        return effect;
    };
    steps.retain(|step| !matches!(step, Effect::If(Cond::Enhanced(_), _)));
    match steps.len() {
        1 => steps.remove(0),
        _ => Effect::Seq(steps),
    }
}

fn trigger_of_token(token: &str) -> TokenTrigger {
    match token {
        "ファンファーレ" => TokenTrigger::Trigger(Trigger::Fanfare),
        "ラストワード" => TokenTrigger::Trigger(Trigger::last_words()),
        "進化時" => TokenTrigger::Trigger(Trigger::Evolve),
        "超進化時" => TokenTrigger::Trigger(Trigger::SuperEvolve),
        "攻撃時" => TokenTrigger::Trigger(Trigger::strike()),
        "交戦時" => TokenTrigger::Trigger(Trigger::clash()),
        "スペルブースト時" => TokenTrigger::Trigger(Trigger::spellboosted()),
        _ => TokenTrigger::Other("と同じ能力が働く: unknown trigger"),
    }
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub card: ParsedCard,
    pub failures: Vec<Failure>,
}

/// 直前に読んだ能力。次の【超進化時】・【エンハンス_n】の行をこの能力に当てるか決めるときに使う。
#[derive(Clone, Copy)]
struct PreviousAbility {
    /// `card.abilities` の添え字。
    slot: usize,
    /// 能力の終わりの「それ」が指す先。
    last: LastRef,
}

pub(crate) fn parse_card(meta: &CardMeta, names: &Names) -> Outcome {
    let text = cardsim_raw::markup(&meta.text);
    let markup = Markup::parse(&text);
    let mut ctx = Ctx::new(names, meta.def.kind);
    ctx.card = Some(meta.def.id);
    let mut card = ParsedCard::default();
    let mut failures = Vec::new();

    let own_faith = own_faith_text(meta);
    static_fields(&markup, own_faith.as_deref(), &mut card);
    card.faith = own_faith.as_deref().and_then(|t| faith(t, names));
    card.faith_text = meta
        .faith_text
        .as_ref()
        .map(cardsim_raw::markup)
        .as_deref()
        .and_then(|t| faith(t, names));

    // Xの定義はカード全体：「Xは2から始まる。」が別の区切りにあり、その使用が別の区切りにあることもある。
    let vars = scan_x(&text, &ctx);
    for (index, segment) in markup.segments.iter().enumerate() {
        // 1つの区切りが複数の能力を持つことがある（進化だけの行と、超進化だけの行の間に `<hr>` が無い）。
        let mut previous: Option<PreviousAbility> = None;
        for chunk in ability_chunks(segment, &ctx) {
            // このかたまりの中で記録した「与える文」は、かたまりがパースできなければ一緒に消える（中途半端な木構造は未読より悪い）。
            let grant_mark = ctx.granted_len();
            // 【超進化時】・【エンハンス_n】の見出しが行の頭にあるとき、その行が前の文の置き換えだけなら前の能力に当てる（「1枚ではなく2枚。」は前の文の枚数）。
            // 選択の「すべて」への置き換えは、置き換えた効果が新しい能力になる（「…1枚を選ぶのではなくすべて。」）。
            // （`Line::sev` はここでは使えない：`<sev>` は改行の前に閉じるので、行の終わりではフラグがすでに偽。）
            if let Some(previous_ability) = previous
                && let Some(heading) = play_mode_heading(&chunk)
            {
                match apply_play_mode_modification(
                    &chunk,
                    heading,
                    &mut card.abilities[previous_ability.slot],
                    previous_ability.last,
                    &ctx,
                    vars.clone(),
                ) {
                    Ok(Modification::Folded) => continue,
                    Ok(Modification::Split(effect)) => {
                        let ability =
                            heading.ability(effect, card.abilities[previous_ability.slot].trigger);
                        previous = Some(PreviousAbility {
                            slot: card.abilities.len(),
                            last: previous_ability.last,
                        });
                        card.abilities.push(ability);
                        continue;
                    }
                    // 前の【進化時】が加えたカードを「それ」で指す【超進化時】は、前の能力に畳み込まず、超進化だけの能力になる。
                    Ok(Modification::Separate { effect, last }) => {
                        let ability =
                            heading.ability(effect, card.abilities[previous_ability.slot].trigger);
                        previous = Some(PreviousAbility {
                            slot: card.abilities.len(),
                            last,
                        });
                        card.abilities.push(ability);
                        continue;
                    }
                    Ok(Modification::NotApplicable) => {}
                    Err(unread) => {
                        ctx.truncate_granted(grant_mark);
                        failures.push(failure(index, &chunk, unread));
                        continue;
                    }
                }
            }
            match parse_segment(&chunk, &ctx, vars.clone()) {
                Ok(SegmentParse::Ability { ability, last }) => {
                    previous = Some(PreviousAbility {
                        slot: card.abilities.len(),
                        last,
                    });
                    card.abilities.push(ability);
                }
                Ok(SegmentParse::None) => {}
                Ok(SegmentParse::SameAbility {
                    source,
                    own,
                    prefix,
                    prefix_choices,
                }) => {
                    previous = None;
                    let source_trigger = match source {
                        TokenTrigger::Trigger(t) => t,
                        TokenTrigger::Other(reason) => {
                            ctx.truncate_granted(grant_mark);
                            failures.push(Failure {
                                segment: index,
                                reason: reason.into(),
                                text: chunk.text().trim().to_string(),
                            });
                            continue;
                        }
                    };
                    let Some(referenced) = card
                        .abilities
                        .iter()
                        .find(|a| a.trigger == source_trigger)
                        .cloned()
                    else {
                        ctx.truncate_granted(grant_mark);
                        failures.push(Failure {
                            segment: index,
                            reason: "と同じ能力が働く: no earlier ability with that trigger".into(),
                            text: chunk.text().trim().to_string(),
                        });
                        continue;
                    };
                    let trigger = own.unwrap_or(source_trigger);
                    // 参照した能力の選択は `Chosen(0)`…。参照より前にした選択は番号を振り直す必要がある。
                    if !prefix_choices.is_empty() {
                        ctx.truncate_granted(grant_mark);
                        failures.push(Failure {
                            segment: index,
                            reason: "a choice before a 「と同じ能力が働く」 reference".into(),
                            text: chunk.text().trim().to_string(),
                        });
                        continue;
                    }
                    let copied =
                        if source_trigger == Trigger::Fanfare && trigger != Trigger::Fanfare {
                            without_enhanced_steps(referenced.effect)
                        } else {
                            referenced.effect
                        };
                    let effect = if prefix.is_empty() {
                        copied
                    } else {
                        // 参照の前の段は文面の位置に残し、参照した効果をその後に置く。
                        let mut steps = prefix;
                        steps.push(copied);
                        Effect::Seq(steps)
                    };
                    card.abilities.push(Ability {
                        trigger,
                        choices: referenced.choices,
                        effect,
                        home: AbilityHome::Card,
                    });
                }
                Err(unread) => {
                    previous = None;
                    ctx.truncate_granted(grant_mark);
                    failures.push(failure(index, &chunk, unread));
                }
            }
        }
    }
    // 他のカードに与える文（「それは「…」を持つ。」）はこのカードの能力：文面の順に読んだ能力の後に置き、仮の番号で名指した `GrantText` の段に本当の添え字を入れる。
    let granted = ctx.take_granted();
    append_granted_abilities(&mut card, granted);
    card.enhance.sort_unstable();
    card.enhance.dedup();
    // パーサー自身の形を、スクリプトが使う最も素直な木構造に書き換える：入れ子の `Seq` と空の `Seq` の段は消し、入れ子の `If` の条件が外側の条件を含意するなら、内側の `If` は次の段にする。
    // この書き換えはパーサーの出力にだけ掛ける：平らなままのスクリプトは `check` が示す違いとして残らなければならない。
    crate::morph::best_shape_abilities(&mut card.abilities);
    Outcome { card, failures }
}

/// 1つのかたまりの失敗：止まった位置が分かれば未読の部分（文の位置）、分からなければ入力全体。
fn failure(segment: usize, chunk: &Segment, unread: Unread) -> Failure {
    let text = if unread.rest.trim().is_empty() {
        chunk.text()
    } else {
        unread.rest
    };
    Failure {
        segment,
        reason: unread.reason,
        text: text.trim().to_string(),
    }
}

/// 他のカードの文として書かれた能力を足し、`GrantText` の段をそれに向ける（文面の順に読んだ能力の後に置く）。
fn append_granted_abilities(card: &mut ParsedCard, granted: Vec<Ability>) {
    if granted.is_empty() {
        return;
    }
    let first = u8::try_from(card.abilities.len()).unwrap_or(u8::MAX);
    card.abilities.extend(granted);
    for ability in &mut card.abilities {
        let effect = std::mem::replace(&mut ability.effect, Effect::Seq(Vec::new()));
        ability.effect = resolve_granted_indices(effect, first);
    }
}

/// `GrantText`・`GrantFaith` の段の仮の番号を、与える能力の添え字に置き換える（文面の順に読んだ能力の後に置くので、最初のものは `first` にある）。
fn resolve_granted_indices(effect: Effect, first: u8) -> Effect {
    let effect =
        crate::morph::map_children(effect, &mut |inner| resolve_granted_indices(inner, first));
    match effect {
        Effect::GrantText(target, index) if index >= GRANT_TEXT_PLACEHOLDER => {
            Effect::GrantText(target, first.saturating_add(index - GRANT_TEXT_PLACEHOLDER))
        }
        Effect::GrantFaith(index) if index >= GRANT_TEXT_PLACEHOLDER => {
            Effect::GrantFaith(first.saturating_add(index - GRANT_TEXT_PLACEHOLDER))
        }
        other => other,
    }
}

#[cfg(test)]
mod test_support {
    //! パースのテストが共有する補助。

    use super::*;

    use crate::parse::parts::*;

    /// カードの文面の区切りが作る能力（Xの定義は `parse_card` と同じく先に文面全体から読む）。
    pub(super) fn abilities(text: &str, names: &Names, kind: CardKind) -> Vec<Ability> {
        let markup = Markup::parse(text);
        let ctx = Ctx::new(names, kind);
        let vars = scan_x(text, &ctx);
        let mut out = Vec::new();
        for segment in &markup.segments {
            for chunk in ability_chunks(segment, &ctx) {
                if let Ok(SegmentParse::Ability { ability, .. }) =
                    parse_segment(&chunk, &ctx, vars.clone())
                {
                    out.push(ability);
                }
            }
        }
        out
    }

    /// 1つの文の効果。トリガーは無い（`parse_body` だけ）。
    pub(super) fn sentence(text: &str, names: &Names, kind: CardKind) -> Effect {
        let ctx = Ctx::new(names, kind);
        let mut cur = Cur::new(text);
        let mut body = Body::new(Vars::default());
        parse_body(&mut cur, &ctx, &mut body).expect("the sentence is read");
        assert!(cur.done(), "rest={:?}", cur.rest());
        body.assemble()
    }

    /// `parse_card` が作る形の文面の能力（与える文を足し、`GrantText` の添え字を解決したもの）。静的な欄は無い。
    pub(super) fn card_abilities(text: &str, names: &Names, kind: CardKind) -> Vec<Ability> {
        let markup = Markup::parse(text);
        let ctx = Ctx::new(names, kind);
        let vars = scan_x(text, &ctx);
        let mut card = ParsedCard::default();
        for segment in &markup.segments {
            for chunk in ability_chunks(segment, &ctx) {
                if let Ok(SegmentParse::Ability { ability, .. }) =
                    parse_segment(&chunk, &ctx, vars.clone())
                {
                    card.abilities.push(ability);
                }
            }
        }
        append_granted_abilities(&mut card, ctx.take_granted());
        card.abilities
    }

    /// 1つの文が読まれないこと（似ているが別の意味の文を、読んだことにしない）。
    pub(super) fn unread(text: &str, names: &Names, kind: CardKind) {
        let ctx = Ctx::new(names, kind);
        let mut cur = Cur::new(text);
        let mut body = Body::new(Vars::default());
        assert!(
            parse_body(&mut cur, &ctx, &mut body).is_err() || !cur.done(),
            "read: {text}"
        );
    }

    /// 「自分のデッキからn枚を引く。」（文法の部品を意味の切れ目でつなぐ）。
    pub(super) fn draw(n: &str) -> String {
        [OWN, FROM_DECK, n, "枚", WO, DRAWS, "。"].concat()
    }

    /// 自分の場に進化後のフォロワーがある条件（文法の部品を意味の切れ目でつなぐ）。
    pub(super) fn evolved_condition() -> String {
        [OWN, INTO_FIELD, EVOLVED, NO, FOLLOWER, GA, EXISTS, IF].concat()
    }

    /// 自分の場に超進化後のフォロワーがある条件。
    pub(super) fn super_evolved_condition() -> String {
        [OWN, INTO_FIELD, SUPER_EVOLVED, NO, FOLLOWER, GA, EXISTS, IF].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use cardsim_core::{EvolutionKind, EvolutionMethod, SigilKind};
    use std::collections::HashMap;

    /// 「自分の手札すべてを捨てる。」（文法の部品を意味の切れ目でつなぐ）。
    fn discard_hand() -> String {
        [OWN, HAND, ALL, WO, DISCARDS, "。"].concat()
    }

    /// 相手のデッキからランダムにコピーを手札へ加える句（文法の部品を意味の切れ目でつなぐ）。
    fn enemy_deck_copy(n: &str) -> String {
        [
            ENEMY_DECK_RANDOM,
            n,
            CARD_COPIES,
            ONE_CARD_EACH,
            WO,
            FACE_DOWN,
            OWN,
            INTO_HAND,
            ADDS,
            "。",
        ]
        .concat()
    }

    /// 「このバトル中に破壊された自分の…からランダムn枚と同名のカード1枚を自分の手札に加える。」の、
    /// 対象（`pool`）から始まる後半（文法の部品を意味の切れ目でつなぐ）。
    fn destroyed_copies(pool: &str, n: &str) -> String {
        [
            pool,
            FROM,
            RANDOM,
            n,
            "枚",
            SAME_NAME_ONE,
            WO,
            OWN,
            INTO_HAND,
            ADDS,
            "。",
        ]
        .concat()
    }

    /// 試験用のカード（引用した能力をカードの後ろに足す処理まで通す）。
    fn card(kind: CardKind, text: &str) -> CardMeta {
        CardMeta {
            def: cardsim_core::CardDef {
                id: CardId::new(5550009),
                name: "試験用のカード".to_string(),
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
            faith_text: None,
        }
    }

    #[test]
    fn a_super_evolve_reference_to_the_cards_the_evolve_added() {
        // 【進化時】が手札に加えたカードを、【超進化時】の「それ」が指す[rule:referent.evolve-and-super]。
        // 能力をまたぐ参照なので、同じ能力の中の `Added` でなく `AddedThisActivation` を読み、超進化だけの能力になる。
        let text = format!(
            "<ev>【進化時】{}{}</ev>\n<sev>【超進化時】それのコストを-2する。</sev>",
            discard_hand(),
            enemy_deck_copy("7")
        );
        let outcome = parse_card(&card(CardKind::Follower, &text), &Names::default());
        assert!(
            outcome.failures.is_empty(),
            "failures={:?}",
            outcome.failures
        );
        assert_eq!(
            outcome.card.abilities,
            vec![
                Ability::new(
                    Trigger::Evolve,
                    Effect::Seq(vec![Effect::DiscardHand, Effect::CopyEnemyDeck(7)]),
                ),
                Ability::new(
                    Trigger::SuperEvolve,
                    Effect::ModifyCost(Target::AddedThisActivation, -2),
                ),
            ]
        );
    }

    #[test]
    fn a_super_evolve_reference_without_an_antecedent_is_not_read() {
        // 【進化時】が何も生まないカードの「それ」は、指す先が無いので読まない。
        // 誤って前の能力の `Added` や `AddedThisActivation` にはしない。
        let outcome = parse_card(
            &card(
                CardKind::Follower,
                "【進化時】相手のリーダーに1ダメージ。\n<sev>【超進化時】それのコストを-1する。</sev>",
            ),
            &Names::default(),
        );
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::Evolve,
                Effect::Damage(Target::EnemyLeader, 1.into()),
            )]
        );
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
        assert_eq!(outcome.failures[0].reason, "ref:\"None\"");
    }

    #[test]
    fn a_super_evolve_reference_to_more_than_one_added_group_is_not_read() {
        // 【進化時】が2つの段で手札に加えた（引いた）カードは、文面の「それ」がどの段を指すか決められない。
        // 能力をまたぐ `AddedThisActivation` は前の能力が加えた・引いたカードすべてなので文面より広い。未読で残す。
        let names = Names {
            cards: HashMap::from([("試験用のカード".to_string(), CardId::new(5550002))]),
            ..Default::default()
        };
        let outcome = parse_card(
            &card(
                CardKind::Follower,
                "<ev>【進化時】自分のデッキから1枚を引く。『試験用のカード』1枚を自分の手札に加える。</ev>\n<sev>【超進化時】それのコストを-1する。</sev>",
            ),
            &names,
        );
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::Evolve,
                Effect::Seq(vec![
                    Effect::Draw(Value::Const(1)),
                    Effect::AddToHand(CardId::new(5550002), Value::Const(1)),
                ]),
            )]
        );
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
    }

    #[test]
    fn a_super_evolve_reference_to_cards_added_inside_a_paid_ability_is_not_read() {
        // 払う能力（【土の秘術】など）の中に「引く」段がある形は、前の【進化時】の最後の段が手札に加える段でなく、前の段も手札に触れる引く段なので読まない。
        let outcome = parse_card(
            &card(
                CardKind::Follower,
                "<ev>【進化時】自分のデッキから9枚を引く。【土の秘術_3】自分のデッキから9枚を引く。</ev>\n<sev>【超進化時】それのコストを-2する。</sev>",
            ),
            &Names::default(),
        );
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::Evolve,
                Effect::Seq(vec![
                    Effect::Draw(Value::Const(9)),
                    Effect::EarthRite {
                        cost: 3,
                        then: Box::new(Effect::Draw(Value::Const(9))),
                    },
                ]),
            )]
        );
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
    }

    #[test]
    fn a_super_evolve_reference_to_cards_added_inside_a_repeat_is_not_read() {
        // 繰り返す引用の中に「引く」段がある形は、最後の段が `Repeat` で、手札に加える段が最後の1つだと分からないので読まない。
        let outcome = parse_card(
            &card(
                CardKind::Follower,
                "<ev>【進化時】自分のデッキから1枚を引く。「自分のデッキから1枚を引く。」を2回行う。</ev>\n<sev>【超進化時】それのコストを-1する。</sev>",
            ),
            &Names::default(),
        );
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::Evolve,
                Effect::Seq(vec![
                    Effect::Draw(Value::Const(1)),
                    Effect::Repeat(2, Box::new(Effect::Draw(Value::Const(1)))),
                ]),
            )]
        );
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
    }

    #[test]
    fn a_super_evolve_reference_to_cards_added_inside_a_discard_is_not_read() {
        // 捨てた後の続き（`then`）の中に「引く」段がある形は、最後の段が `DiscardRandomHandMatching` で、手札に加える段が最後の1つだと分からないので読まない。
        let names = Names {
            tribes: vec![("試験用の人形".to_string(), Tribes::PUPPETRY)],
            ..Default::default()
        };
        let discard = [
            OWN,
            INTO_HAND,
            "試験用の人形",
            "・",
            AMULET,
            GA,
            EXISTS,
            IF,
            "その中のランダム1枚を捨てる。",
        ]
        .concat();
        let text = format!(
            "<ev>【進化時】{}{}{}</ev>\n<sev>【超進化時】それのコストを-2する。</sev>",
            draw("9"),
            discard,
            draw("9")
        );
        let outcome = parse_card(&card(CardKind::Follower, &text), &names);
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::Evolve,
                Effect::Seq(vec![
                    Effect::Draw(Value::Const(9)),
                    Effect::DiscardRandomHandMatching {
                        filter: CardFilter {
                            kind: Some(CardKind::Amulet),
                            tribe: Tribes::PUPPETRY,
                            ..CardFilter::ANY
                        },
                        then: Box::new(Effect::Draw(Value::Const(9))),
                    },
                ]),
            )]
        );
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
    }

    #[test]
    fn a_super_evolve_reference_to_cards_added_inside_a_consumed_sigil_is_not_read() {
        // 印を消費した後の続きの中に「引く」段がある形は、最後の段が `ConsumeSigil` で、手札に加える段が最後の1つだと分からないので読まない。
        let outcome = parse_card(
            &card(
                CardKind::Follower,
                "<ev>【進化時】自分のデッキから9枚を引く。自分の場の土の印を-2して、自分のデッキから9枚を引く。</ev>\n<sev>【超進化時】それのコストを-2する。</sev>",
            ),
            &Names::default(),
        );
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::Evolve,
                Effect::Seq(vec![
                    Effect::Draw(Value::Const(9)),
                    Effect::ConsumeSigil {
                        kind: SigilKind::EarthSigil,
                        count: 2,
                        then: Some(Box::new(Effect::Draw(Value::Const(9)))),
                    },
                ]),
            )]
        );
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
    }

    #[test]
    fn a_super_evolve_reference_after_a_hand_copy_and_a_draw_is_not_read() {
        // 手札の左からのコピーの後に引く形は、最後の段が引く段で、手札に加える段が最後の1つだと分からないので読まない。
        let copy = [
            OWN,
            HAND_LEFT,
            "3",
            CARD_COPIES,
            ONE_CARD_EACH,
            WO,
            FACE_DOWN,
            OWN,
            INTO_HAND,
            ADDS,
            "。",
        ]
        .concat();
        let text = format!(
            "<ev>【進化時】{}{}</ev>\n<sev>【超進化時】それのコストを-2する。</sev>",
            copy,
            draw("9")
        );
        let outcome = parse_card(&card(CardKind::Follower, &text), &Names::default());
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::Evolve,
                Effect::Seq(vec![Effect::CopyHandLeft(3), Effect::Draw(Value::Const(9)),]),
            )]
        );
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
    }

    #[test]
    fn a_super_evolve_reference_after_destroyed_copies_and_a_draw_is_not_read() {
        // 破壊されたカードのコピーを加えた後に引く形は、最後の段が引く段で、手札に加える段が最後の1つだと分からないので読まない。
        let text = format!(
            "<ev>【進化時】{}{}{}</ev>\n<sev>【超進化時】それのコストを-1する。</sev>",
            DESTROYED_THIS_BATTLE,
            destroyed_copies(FOLLOWER, "1"),
            draw("1")
        );
        let outcome = parse_card(&card(CardKind::Follower, &text), &Names::default());
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::Evolve,
                Effect::Seq(vec![
                    Effect::AddDestroyedCopies {
                        tribe: Tribes::NONE,
                        count: 1,
                        distinct: false,
                    },
                    Effect::Draw(Value::Const(1)),
                ]),
            )]
        );
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
    }

    #[test]
    fn a_super_evolve_reference_after_a_draw_and_an_enemy_deck_copy_is_not_read() {
        // 引く段の後に相手のデッキのコピーを加える形は、最後の段が手札に加える段でも読まない。
        // 文面の「それ」が前の段で引いた1枚も指すか決まらない。
        let text = format!(
            "<ev>【進化時】{}{}</ev>\n<sev>【超進化時】それのコストを-1する。</sev>",
            draw("1"),
            enemy_deck_copy("6")
        );
        let outcome = parse_card(&card(CardKind::Follower, &text), &Names::default());
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::Evolve,
                Effect::Seq(vec![
                    Effect::Draw(Value::Const(1)),
                    Effect::CopyEnemyDeck(6),
                ]),
            )]
        );
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
    }

    #[test]
    fn a_super_evolve_reference_to_added_cards_after_an_unknown_step_is_not_read() {
        // 前の段が「手札に触れない」と分かる一覧に無い効果（ここではダメージ）なら、最後の段が手札に加える段でも読まない。
        // 一覧を広げるのは、理由を書けるときだけ。
        let damage = [ENEMY, LEADER, TO, "1", "ダメージ", "。"].concat();
        let text = format!(
            "<ev>【進化時】{}{}</ev>\n<sev>【超進化時】それのコストを-1する。</sev>",
            damage,
            enemy_deck_copy("6")
        );
        let outcome = parse_card(&card(CardKind::Follower, &text), &Names::default());
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::Evolve,
                Effect::Seq(vec![
                    Effect::Damage(Target::EnemyLeader, 1.into()),
                    Effect::CopyEnemyDeck(6),
                ]),
            )]
        );
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
    }

    #[test]
    fn a_super_evolve_reference_to_a_single_added_group() {
        // 効果が「相手のデッキのコピーを手札に加える」1段だけなら、その段が最後で、ほかに手札に触れる段が無いと分かるので読む。
        let text = format!(
            "<ev>【進化時】{}</ev>\n<sev>【超進化時】それのコストを-1する。</sev>",
            enemy_deck_copy("6")
        );
        let outcome = parse_card(&card(CardKind::Follower, &text), &Names::default());
        assert!(
            outcome.failures.is_empty(),
            "failures={:?}",
            outcome.failures
        );
        assert_eq!(
            outcome.card.abilities,
            vec![
                Ability::new(Trigger::Evolve, Effect::CopyEnemyDeck(6)),
                Ability::new(
                    Trigger::SuperEvolve,
                    Effect::ModifyCost(Target::AddedThisActivation, -1),
                ),
            ]
        );
    }

    #[test]
    fn a_super_evolve_trigger_sentence_keeps_the_reference_in_the_previous_ability() {
        // 「これが超進化したとき、それの…」は、スクリプトでは前の能力に `If(SuperEvolving, …)` として書く。新しい規則は掛けず、前の能力に畳み込む。
        let outcome = parse_card(
            &card(
                CardKind::Follower,
                "【進化時】自分のデッキから1枚を引く。\n<sev>これが超進化したとき、それのコストを-1する。</sev>",
            ),
            &Names::default(),
        );
        assert!(
            outcome.failures.is_empty(),
            "failures={:?}",
            outcome.failures
        );
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::Evolve,
                Effect::Seq(vec![
                    Effect::Draw(Value::Const(1)),
                    Effect::If(
                        Cond::SuperEvolving,
                        Box::new(Effect::ModifyCost(Target::Added, -1)),
                    ),
                ]),
            )]
        );
    }

    #[test]
    fn a_super_evolve_continuation_is_not_folded_into_a_non_evolution_ability() {
        // 前の能力のうち超進化で誘発するのは、【進化時】と「これが進化したとき」だけ。
        // 【ファンファーレ】の後ろの「それは…」は、その能力に畳み込まず未読で残す。
        let outcome = parse_card(
            &card(
                CardKind::Follower,
                "【ファンファーレ】自分のデッキから9枚を引く。\n<sev>【超進化時】それは【守護】を持つ。</sev>",
            ),
            &Names::default(),
        );
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::Fanfare,
                Effect::Draw(Value::Const(9)),
            )]
        );
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
    }

    #[test]
    fn a_granted_text_is_an_ability_of_its_own() {
        // 「それは「…」を持つ。」：「」の中の文は同じカードの能力で、`GrantText` はその添え字で名指す。
        let text = [
            OWN,
            FIELD_OF,
            FOLLOWER,
            ONE_CARD,
            WO,
            "選ぶ。",
            "それは「自分のターン終了時、",
            "これを破壊。",
            "」を持つ。",
        ]
        .concat();
        let card = card_abilities(&text, &Names::default(), CardKind::Spell);
        assert_eq!(card.len(), 2, "{card:?}");
        assert_eq!(card[0].trigger, Trigger::Spell);
        assert_eq!(card[0].effect, Effect::GrantText(Target::Chosen(0), 1));
        assert_eq!(
            card[1].trigger,
            Trigger::On(
                Watch::on(Event::TurnEnd(TurnSide::Own))
                    .by(Actor::Nobody)
                    .at(Zone::FIELD)
            )
        );
        assert_eq!(card[1].home, AbilityHome::Granted);
        assert_eq!(card[1].effect, Effect::Destroy(Target::This));
        // 文の中の「【ラストワード】」は与えられたラストワードのトリガーで、その前のキーワードは `Grant` のまま。
        let text = [
            OWN,
            FIELD_OF,
            FOLLOWER,
            ALL,
            "は【守護】と「【ラストワード】",
            ENEMY,
            LEADER,
            TO,
            "2ダメージ。」を持つ。",
        ]
        .concat();
        let mixed = card_abilities(&text, &Names::default(), CardKind::Spell);
        assert_eq!(mixed.len(), 2, "{mixed:?}");
        assert_eq!(mixed[1].trigger, Trigger::last_words());
        assert_eq!(mixed[1].home, AbilityHome::Granted);
        assert!(matches!(
            &mixed[0].effect,
            Effect::Seq(steps)
                if steps == &vec![
                    Effect::Grant(Target::AllyFollowers, Keywords::WARD.into()),
                    Effect::GrantText(Target::AllyFollowers, 1),
                ]
        ));
    }

    #[test]
    fn a_linked_faith_text_is_not_the_cards_own_faith() {
        // 信仰に紐づくだけのカードは、データが付ける信仰の文面を自分の信仰として読まない[rule:faith.linked]。
        // 自分の信仰を持つカードは、その文面から信仰を読む。
        let mut meta = card(
            CardKind::Follower,
            "【ファンファーレ】自分のデッキから9枚を引く。",
        );
        meta.faith_text = Some(
            cardsim_raw::card_text(
                &[
                    "信仰値は3から始まる。\n<hr>",
                    OWN,
                    FOLLOWER,
                    GA,
                    "進化した",
                    "とき、信仰値を+1する。",
                ]
                .concat(),
            )
            .expect("the faith text has a card text"),
        );
        meta.def.faith_link = Some(CardId::new(5_550_010));
        let outcome = parse_card(&meta, &Names::default());
        assert!(outcome.card.faith.is_none(), "{:?}", outcome.card.faith);
        meta.def.faith_link = Some(meta.def.id);
        let outcome = parse_card(&meta, &Names::default());
        assert_eq!(
            outcome.card.faith,
            Some(FaithDef {
                start: 3,
                gain: FaithGain::AllyEvolved,
            })
        );
    }

    #[test]
    fn a_granted_faith_ability_comes_last_and_is_numbered() {
        // 「自分の信仰は「…」を持つ。」：
        // 引用した能力はカード自身から働かない雛形（`AbilityHome::Faith`）として文面の順に読んだ能力の後ろに足し、`GrantFaith` はその添え字を指す。
        // 帰属は能力の場所で表し、条件では代用しない。
        let evolved = [OWN, FOLLOWER, GA, "進化した", WHEN].concat();
        let text = [
            "【ファンファーレ】信仰値を-9して、",
            OWN,
            FROM_DECK,
            "9枚",
            WO,
            DRAWS,
            "。自分の信仰は「",
            &evolved,
            ENEMY,
            LEADER,
            TO,
            "3ダメージ。」を持つ。",
        ]
        .concat();
        let outcome = parse_card(&card(CardKind::Follower, &text), &Names::default());
        assert!(
            outcome.failures.is_empty(),
            "failures={:?}",
            outcome.failures
        );
        assert_eq!(
            outcome.card.abilities,
            vec![
                Ability::new(
                    Trigger::Fanfare,
                    Effect::PayFaith {
                        cost: 9,
                        then: Box::new(Effect::Seq(vec![
                            Effect::Draw(Value::Const(9)),
                            Effect::GrantFaith(1),
                        ])),
                    },
                ),
                Ability::faith(
                    Trigger::On(
                        Watch::on(Event::Evolved {
                            kind: EvolutionKind::Either,
                            method: EvolutionMethod::Either
                        })
                        .by(Actor::Ally)
                        .at(Zone::FIELD)
                        .kind(CardKind::Follower)
                    ),
                    Effect::Damage(Target::EnemyLeader, Value::Const(3)),
                ),
            ]
        );
    }

    #[test]
    fn a_faith_quote_that_does_not_read_leaves_the_sentence_unread() {
        // 引用の中の文が読めない（トリガーの文で始まらない）なら、`GrantFaith` を作らずに未読にする。読めたように見せない。
        let outcome = parse_card(
            &card(
                CardKind::Follower,
                "【ファンファーレ】自分のデッキから9枚を引く。\n<hr>自分の信仰は「これは【守護】を持つ。」を持つ。",
            ),
            &Names::default(),
        );
        assert_eq!(outcome.card.abilities.len(), 1);
        assert_eq!(outcome.card.abilities[0].trigger, Trigger::Fanfare);
        assert_eq!(outcome.failures.len(), 1);
        assert!(
            !outcome
                .card
                .abilities
                .iter()
                .any(|a| a.home == AbilityHome::Faith)
        );
    }

    #[test]
    fn a_faith_quote_after_another_ability_keeps_the_numbering() {
        // 引用した能力は文面の順に読んだ能力の後ろ（最後）に足す。
        // そのため `GrantFaith` の番号は後ろの区切りの能力も数えた添え字になる（(card:10624120)はファンファーレと進化時の後の2番）。
        let evolved = [OWN, FOLLOWER, GA, "進化した", WHEN].concat();
        let text = [
            "【ファンファーレ】",
            OWN,
            FROM_DECK,
            "9枚",
            WO,
            DRAWS,
            "。\n<hr>【進化時】自分の信仰は「",
            &evolved,
            OWN,
            LEADER,
            WO,
            "2回復。」を持つ。",
        ]
        .concat();
        let outcome = parse_card(&card(CardKind::Follower, &text), &Names::default());
        assert!(
            outcome.failures.is_empty(),
            "failures={:?}",
            outcome.failures
        );
        assert_eq!(outcome.card.abilities.len(), 3);
        assert_eq!(outcome.card.abilities[1].trigger, Trigger::Evolve);
        assert_eq!(outcome.card.abilities[1].effect, Effect::GrantFaith(2));
        assert_eq!(outcome.card.abilities[2].home, AbilityHome::Faith);
        assert_eq!(
            outcome.card.abilities[2].trigger,
            Trigger::On(
                Watch::on(Event::Evolved {
                    kind: EvolutionKind::Either,
                    method: EvolutionMethod::Either
                })
                .by(Actor::Ally)
                .at(Zone::FIELD)
                .kind(CardKind::Follower)
            )
        );
    }

    #[test]
    fn a_granted_last_word_summons_a_card_of_the_same_name() {
        // 付与された【ラストワード】の中で、これと同じ名前のカードを場に出す。
        let text = [
            OWN,
            FIELD_OF,
            FOLLOWER,
            "2枚",
            WO,
            "選ぶ。",
            "それは「【ラストワード】",
            "これ",
            SAME_NAME_TO_FIELD,
            "。」を持つ。",
        ]
        .concat();
        let card = card_abilities(&text, &Names::default(), CardKind::Spell);
        assert_eq!(card.len(), 2, "{card:?}");
        assert_eq!(card[0].effect, Effect::GrantText(Target::Chosen(0), 1));
        assert_eq!(card[1].trigger, Trigger::last_words());
        assert_eq!(card[1].home, AbilityHome::Granted);
        assert_eq!(card[1].effect, Effect::SummonDeadCard);
        // 似ているが「これ」ではなく「それ」の与える文は読まない（指すものが無い）。
        assert!(
            card_abilities(
                &[
                    OWN,
                    FIELD_OF,
                    FOLLOWER,
                    "2枚",
                    WO,
                    "選ぶ。",
                    "それは「【ラストワード】",
                    THAT_ONE,
                    SAME_NAME_TO_FIELD,
                    "。」を持つ。",
                ]
                .concat(),
                &Names::default(),
                CardKind::Spell,
            )
            .is_empty()
        );
    }

    #[test]
    fn an_unread_sentence_in_an_ability_chunk_leaves_that_chunk_out() {
        // 能力のかたまりに読めない文が1つでもあれば、そのかたまりの能力を作らない。
        // 読めた文だけの木構造はスクリプトと違う木構造になり、未対応より悪い。
        let text = format!(
            "【ファンファーレ】{}このカードは未対応の言い回しをする。",
            draw("1")
        );
        let outcome = parse_card(&card(CardKind::Follower, &text), &Names::default());
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
        assert!(
            outcome.card.abilities.is_empty(),
            "{:?}",
            outcome.card.abilities
        );
    }

    #[test]
    fn a_faith_mode_count_is_a_linked_faith_rewrite_grant() {
        let names = Names::default();
        let text = [
            "【ファンファーレ】信仰値を-10して、",
            OWN,
            "信仰は「自分が選ぶ",
            "【モード】の数を+1する。」を持つ。",
        ]
        .concat();
        let card = card_abilities(&text, &names, CardKind::Follower);
        assert_eq!(
            card,
            vec![Ability::new(
                Trigger::Fanfare,
                Effect::PayFaith {
                    cost: 10,
                    then: Box::new(Effect::Grant(
                        Target::LinkedFaith,
                        Rewrite::ModeCountPlus(1).into(),
                    )),
                },
            )]
        );
        // 似ているが「+2」は読まない。
        assert!(
            card_abilities(
                &[
                    "【ファンファーレ】信仰値を-10して、",
                    OWN,
                    "信仰は「自分が選ぶ",
                    "【モード】の数を+2する。」を持つ。",
                ]
                .concat(),
                &names,
                CardKind::Follower,
            )
            .is_empty()
        );
    }

    #[test]
    fn printed_static_rewrites_are_read_into_rewrites() {
        let text = "【守護】\n1ターンに2回攻撃できる。\nプレイできない。";
        let outcome = parse_card(&card(CardKind::Amulet, text), &Names::default());
        assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
        assert_eq!(outcome.card.keywords, Keywords::WARD);
        assert_eq!(
            outcome.card.rewrites,
            vec![Rewrite::AttacksPerTurn(2), Rewrite::Unplayable]
        );
        assert!(outcome.card.abilities.is_empty());
    }

    #[test]
    fn a_printed_mode_count_rewrite_line_is_not_read() {
        let text = "自分が選ぶ【モード】の数を+1する。";
        let outcome = parse_card(&card(CardKind::Follower, text), &Names::default());
        assert!(
            outcome.card.rewrites.is_empty(),
            "{:?}",
            outcome.card.rewrites
        );
        assert_eq!(outcome.failures.len(), 1, "{:?}", outcome.failures);
    }

    #[test]
    fn the_crest_suppression_is_a_printed_rewrite() {
        let text = [
            "自分のフォロワーの",
            "【ファンファーレ】や",
            "【エンハンス】は",
            "働かない。",
        ]
        .concat();
        let outcome = parse_card(&card(CardKind::Crest, &text), &Names::default());
        assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
        assert_eq!(
            outcome.card.rewrites,
            vec![Rewrite::SuppressFollowerFanfare]
        );
        assert!(outcome.card.abilities.is_empty());
    }

    #[test]
    fn a_quoted_super_evolve_attack_count_is_not_a_printed_rewrite() {
        let text = [
            "【超進化時】これは「",
            "1ターンに3回攻撃できる。",
            "」を持つ。",
        ]
        .concat();
        let outcome = parse_card(&card(CardKind::Follower, &text), &Names::default());
        assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
        assert!(outcome.card.rewrites.is_empty());
        assert_eq!(
            outcome.card.abilities,
            vec![Ability::new(
                Trigger::SuperEvolve,
                Effect::Grant(Target::This, Rewrite::AttacksPerTurn(3).into()),
            )]
        );
    }

    #[test]
    fn printed_banish_on_leave_is_a_rewrite() {
        let text = "場を離れる場合、これを消滅。";
        let outcome = parse_card(&card(CardKind::Follower, text), &Names::default());
        assert!(outcome.failures.is_empty(), "{:?}", outcome.failures);
        assert_eq!(outcome.card.rewrites, vec![Rewrite::BanishOnLeave]);
    }
}
