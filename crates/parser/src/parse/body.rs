//! 能力の本文（効果の並び・条件・「それ」・X/Y/Z）を読む。

use super::noun::take_np;
use super::pronoun::take_pronoun;
use super::segment::{ModeBlock, mode_choice_count, push_guarded, take_mode_block};
use super::{
    ChoiceFilter, ChoiceSpec, Cond, Ctx, Cur, Effect, ONCE_PER_TURN, Ordering, PayHeader,
    RULE_LIMIT, RULES, Target, Trigger, Unread, Value, rules, take_cond_header, take_cond_prefix,
    take_elided_cond_prefix, take_named_cond_prefix, take_pay_header, try_instead,
};

#[derive(Clone, Copy, Debug, Default)]
pub(super) enum LastRef {
    #[default]
    None,
    Chosen(usize),
    /// 「AとBを選ぶ。」の「それ」：すべての枠。
    AllChosen,
    Summoned,
    Added,
    /// 同じ発動の前の能力が加えた・引いたカード。同じ能力の中の「それ」（`Added`）と違って、能力をまたいで指す [rule:referent.evolve-and-super]。
    AddedThisActivation,
    /// 出た・攻撃したユニットを主語にするトリガーの「それ」。
    Entering,
    /// 能力の前の方で `Effect::Remember` が覚えたもの。
    Remembered,
}

pub(super) struct Body {
    pub(super) steps: Vec<Effect>,
    pub(super) choices: Vec<ChoiceSpec>,
    pub(super) last: LastRef,
    /// 「それ」の指す先を書いた。同じ値を書き直しても、指すカードが別かもしれないので書いたと数える。条件の節の後で「それ」を忘れるかの判定に使う。
    last_written: bool,
    pub(super) vars: Vars,
    /// 能力のトリガー。規則が消滅の見張りなどを確かめる。
    pub(super) trigger: Option<Trigger>,
    /// カードをプレイしたときに働く能力（【ファンファーレ】とスペル）。重複の条件の時点を決める。
    pub(super) at_play: bool,
    /// 「AとBを選ぶ。」を読んだ。`Target::AllChosen` は全部の枠を指すので、ほかの選択を読まない。
    pub(super) two_slots: bool,
    /// 「元のコストX」のトリガーの定義の文。トリガーの能力で `Some`、文を読むと `Some(true)`。
    pub(super) played_cost: Option<bool>,
    /// 誘発能力：条件は契機の時点で決まる [rule:resolve.condition-at-event]。
    /// 「その後、」に続く条件は能力が働く時点で判定する [rule:resolve.afterwards]。
    pub(super) settles: bool,
    /// 「その後、」の位置（空でない段の数）。後ろの段が条件を持つときだけ `Effect::Afterwards` に包む（スクリプトも条件のときに包む）。
    pub(super) afterwards: Option<usize>,
}

/// 「Xは…である。」「X/Yは…である。」「X/Y/Zは…」が定義する値。定義は区切りの外にもある（`scan_x`）ので、能力の本体の外から渡す。
#[derive(Clone, Debug, Default)]
pub(super) struct Vars {
    pub(super) x: Option<Value>,
    /// 「X/Yは…」「X/Y/Zは…」の2つ目の値（Y）。Xと同じ文が定義する。
    pub(super) y: Option<Value>,
    /// 「X/Y/Zは…」の3つ目の値（Z）。
    pub(super) z: Option<Value>,
    pub(super) x_base: Option<u8>,
}

impl Body {
    pub(super) fn new(vars: Vars) -> Self {
        Body {
            steps: Vec::new(),
            choices: Vec::new(),
            last: LastRef::None,
            last_written: false,
            vars,
            trigger: None,
            at_play: false,
            two_slots: false,
            played_cost: None,
            settles: false,
            afterwards: None,
        }
    }

    /// 同じ能力の入れ子の本体。X・Y・Zと「それ」、条件を決める時期を受け継ぐ。
    /// 「それ」を書いた印は下ろす（節の中身が書いたかだけを見る）。
    pub(super) fn child(&self) -> Body {
        let mut child = Body::new(self.vars.clone());
        child.last = self.last;
        child.trigger = self.trigger;
        child.settles = self.settles;
        child.played_cost = self.played_cost;
        child.at_play = self.at_play;
        child.two_slots = self.two_slots;
        child
    }

    /// 「それ」の指す先を書く。同じ値の書き直しも「書いた」と数える。
    pub(super) fn set_last(&mut self, last: LastRef) {
        self.last = last;
        self.last_written = true;
    }

    pub(super) fn assemble(self) -> Effect {
        let mut steps: Vec<Effect> = self
            .steps
            .into_iter()
            .filter(|e| !matches!(e, Effect::Seq(v) if v.is_empty()))
            .collect();
        // 「その後、」に続く条件は契機の時点や能力の働き始めには判定しない [rule:resolve.afterwards]。
        // 手札の枠が黄色に光るかの判定にも使わないので、プレイ時の能力でも区別する [fact:screen.card-frames]。
        if let Some(at) = self.afterwards {
            let at = at.min(steps.len());
            let judges_conditions = self.settles
                || self.at_play
                || matches!(self.trigger, Some(Trigger::Evolve | Trigger::SuperEvolve));
            // 「その後、」に続く支払いは能力の開始時に判定しないよう、契機を問わず包む [rule:resolve.payment-at-start]。
            // PPの支払いや手札を捨てる効果は、手札の枠の色を判定するためだけに包む。
            let conditional = |e: &Effect| {
                (judges_conditions && !e.settled_conds().is_empty())
                    || !e.payment_steps().is_empty()
                    || (self.at_play && holds_payment(e))
            };
            if steps.iter().skip(at).any(conditional) {
                let tail = steps.split_off(at);
                let tail = match tail.len() {
                    1 => tail.into_iter().next().expect("one"),
                    _ => Effect::Seq(tail),
                };
                steps.push(Effect::Afterwards(Box::new(tail)));
            }
        }
        match steps.len() {
            0 => Effect::Seq(Vec::new()),
            1 => steps.remove(0),
            _ => Effect::Seq(steps),
        }
    }

    pub(super) fn last_target(&self) -> Option<Target> {
        match self.last {
            LastRef::None => None,
            LastRef::Chosen(slot) => Some(Target::Chosen(slot)),
            LastRef::AllChosen => Some(Target::AllChosen),
            LastRef::Summoned => Some(Target::Summoned),
            LastRef::Added => Some(Target::Added),
            LastRef::AddedThisActivation => Some(Target::AddedThisActivation),
            LastRef::Entering => Some(Target::Entering),
            LastRef::Remembered => Some(Target::Remembered),
        }
    }

    pub(super) fn value_of_x(&self) -> Option<Value> {
        if let Some(v) = &self.vars.x {
            return Some(match v {
                // 「Xは選んだフォロワーの攻撃力である」：枠は最後の選択。
                Value::ChosenAttack(_) => Value::ChosenAttack(match self.last {
                    LastRef::Chosen(slot) => slot,
                    _ => 0,
                }),
                // 「Xは選んだフォロワーの体力である」も同じく最後の選択の枠。
                Value::ChosenLife(_) => Value::ChosenLife(match self.last {
                    LastRef::Chosen(slot) => slot,
                    _ => 0,
                }),
                other => other.clone(),
            });
        }
        self.vars.x_base.map(|n| Value::XFrom(i32::from(n)))
    }

    /// 「Y」：Xと同じ文が定義する2つ目の値（「X/Yは…元の攻撃力/体力の合計である」）。
    pub(super) fn value_of_y(&self) -> Option<Value> {
        self.vars.y.clone()
    }

    /// 「Z」：「X/Y/Zは合計が信仰値になるように…」の3つ目の値。
    pub(super) fn value_of_z(&self) -> Option<Value> {
        self.vars.z.clone()
    }
}

pub(super) type Rule = fn(&mut Cur<'_>, &mut Body, &Ctx) -> Option<Effect>;

/// 文が始まる条件：
/// カードを名指すもの（「自分の場に『X』があるなら、」）、素のもの（「自分のターンなら、」）、
/// 本体の途中のヘッダー（【エンハンス_n】）、前の条件の数を繰り返すだけのもの（「5なら、」「20以上なら、」）。
fn take_condition(cur: &mut Cur<'_>, ctx: &Ctx, prev: Option<&Cond>) -> Option<Cond> {
    if let Some(cond) = take_named_cond_prefix(cur, ctx) {
        return Some(cond);
    }
    if let Some(cond) = take_cond_prefix(cur, prev) {
        return Some(cond);
    }
    if let Some(cond) = take_cond_header(cur) {
        return Some(cond);
    }
    prev.and_then(|prev| take_elided_cond_prefix(cur, prev))
}

/// 条件の節：「…なら、」「【エンハンス_n】」はその後の文を、同じ能力の次の条件の節まで覆う。
/// 2つ目の条件から、1つ目と並列の支流を始める（`Seq([If(a, A), If(b, B)])`）。スクリプトが「…なら、A。Bなら、B。」に対して書く形。
/// その前に「…ではなく…」の文が能力のすでにある段を変え（枚数とダメージを1文ずつ変える、など）、その変更の後の文にも条件が掛かる。
fn condition_arm(
    cond: Cond,
    cur: &mut Cur<'_>,
    ctx: &Ctx,
    body: &mut Body,
) -> Result<Option<Cond>, Unread> {
    // 支流の文は次の条件の節（か終わり）まで続く：次の条件の文は兄弟の支流で、この下の別の段ではない。
    // その次の支流の条件を返し、その「…ではなく…」はこの支流の最後の段にすでに適用している。
    // 条件の部分の「それは…」は、前の部分が作ったものを指す（`child` が受け継ぐ）。
    let mut inner = body.child();
    let next = parse_body_until(cur, ctx, &mut inner, Some(&cond), true)?;
    let changed_last = inner.last_written;
    let inner_choices = std::mem::take(&mut inner.choices);
    let inner_effect = inner.assemble();
    if inner_choices.is_empty()
        && matches!(inner_effect, Effect::Seq(ref steps) if steps.is_empty())
    {
        // 「Aなら、Bなら、C。」：2つの条件の間に何も無い。
        return Ok(next);
    }
    push_guarded(body, cond, inner_choices, inner_effect, changed_last)?;
    Ok(next)
}

pub(super) fn parse_body(cur: &mut Cur<'_>, ctx: &Ctx, body: &mut Body) -> Result<(), Unread> {
    parse_body_until(cur, ctx, body, None, false).map(|_| ())
}

/// `prev`：この本体が属する支流の条件（数を繰り返すだけの節のため）。
/// `stop_at_cond`：次の条件の節で（その条件とともに）戻り、呼び出し側が閉じたばかりの支流の隣に次の支流を置けるようにする。
/// その条件の後の「…ではなく…」の文は、戻る前に支流の最後の段へ適用する（`try_instead`）。
fn parse_body_until(
    cur: &mut Cur<'_>,
    ctx: &Ctx,
    body: &mut Body,
    prev: Option<&Cond>,
    stop_at_cond: bool,
) -> Result<Option<Cond>, Unread> {
    let mut last_cond: Option<Cond> = prev.cloned();
    loop {
        cur.skip_ws();
        if cur.done() {
            return Ok(None);
        }
        // 「【土の秘術_n】…」：コストを払って残りを働かせる。区切りの先頭より【モード】の選択肢の先頭にあることが多い。
        if let Some(header) = take_pay_header(cur) {
            // 「【リアニメイト_n】を行う。それは進化する。」：リアニメイトが出したユニットを「それ」が指す。
            if matches!(&header, PayHeader::Reanimate(_)) {
                body.set_last(LastRef::Summoned);
            }
            let mut inner = body.child();
            parse_body(cur, ctx, &mut inner)?;
            if !inner.choices.is_empty() {
                return Err("a choice inside a paid ability".into());
            }
            let inner = inner.assemble();
            body.steps.push(match header {
                PayHeader::Sigil(cost) => Effect::EarthRite {
                    cost,
                    then: Box::new(inner),
                },
                PayHeader::Necromancy(cost) => Effect::Necromancy {
                    cost,
                    then: Box::new(inner),
                },
                PayHeader::Reanimate(items) => {
                    // 【リアニメイト】を「と」で並べた文：文面の順にリアニメイトごとに1段。
                    let mut steps = Vec::new();
                    for (n, times) in items {
                        let reanimate = Effect::Reanimate(n);
                        steps.push(match times {
                            Some(times) => Effect::Repeat(times, Box::new(reanimate)),
                            None => reanimate,
                        });
                    }
                    steps.push(inner);
                    Effect::Seq(steps)
                }
            });
            return Ok(None);
        }
        // 「信仰値を-nして、…」：このカードの【信仰】から払って本体の残りを働かせる（信仰値の消費の条件）。
        // スクリプトは能力の残りを `PayFaith { cost, then }` で囲む。
        if let Some(cost) = take_faith_cost(cur) {
            let mut inner = body.child();
            parse_body(cur, ctx, &mut inner)?;
            if !inner.choices.is_empty() {
                return Err("a choice inside a faith payment".into());
            }
            body.steps.push(Effect::PayFaith {
                cost,
                then: Box::new(inner.assemble()),
            });
            return Ok(None);
        }
        // 「自分のPPをn消費して、…」：使えるPPを払って本体の残りを働かせる。
        if let Some(cost) = take_pp_cost(cur) {
            let mut inner = body.child();
            parse_body(cur, ctx, &mut inner)?;
            if !inner.choices.is_empty() {
                return Err("a choice inside a PP payment".into());
            }
            body.steps.push(Effect::PayPp {
                cost,
                then: Box::new(inner.assemble()),
            });
            return Ok(None);
        }
        // 本体の途中の「自分のターンごとに1回、…」：残りは1ターンに最大1回働く。
        if cur.eat(ONCE_PER_TURN) {
            let mut inner = body.child();
            parse_body(cur, ctx, &mut inner)?;
            if !inner.choices.is_empty() {
                return Err("a choice in an once-per-turn part".into());
            }
            body.steps
                .push(Effect::OncePerTurn(Box::new(inner.assemble())));
            return Ok(None);
        }
        // 「…なら、」と書いた条件（「【覚醒】なら、…」を本体の残りを覆う条件のヘッダーと取り違えない）、
        // 本体の途中の条件のヘッダー、前の条件の数を繰り返すだけの節（「これのコストが7なら、…。5なら、…。」）。
        if let Some(mut cond) = take_condition(cur, ctx, last_cond.as_ref()) {
            // 「Xがn以上なら、」のXは定義の文で決まる。定義が無ければ【スペルブースト時】の能力で増えた数。
            if matches!(cond, Cond::XRaisedAtLeast(_)) && body.played_cost.is_some() {
                return Err("a threshold of the X of the played card".into());
            }
            if let (Cond::XRaisedAtLeast(n), Some(x)) = (&cond, &body.vars.x) {
                let Value::EnteredThisBattleNamed(id) = x else {
                    return Err("a threshold of X that has no condition".into());
                };
                cond = Cond::EnteredThisBattleNamedAtLeast(*id, *n);
            }
            // 文面の数は初期値を含み、条件は増加分だけを数える [rule:spellboost.x-raised]。
            if let (Cond::XRaisedAtLeast(n), Some(start)) = (&cond, body.vars.x_base) {
                cond = Cond::XRaisedAtLeast(n.saturating_sub(start));
            }
            // 「その後、」の無い重複の条件はプレイした時点で判定する [rule:cond.highlander-at-play]。
            // 前の段が無ければ時点は同じ。
            if cond == Cond::DeckHighlander
                && body.at_play
                && !body.steps.is_empty()
                && body.afterwards.is_none()
            {
                cond = Cond::DeckHighlanderAtPlay;
            }
            while try_instead(cur, body, &cond).is_some() {
                cur.skip_ws();
            }
            if stop_at_cond {
                // この本体が属する支流は次の条件で終わる：呼び出し側が、閉じた支流の隣に続く支流を始める。
                return Ok(Some(cond));
            }
            if cur.done() {
                return Ok(None);
            }
            // 支流は次の条件の節まで続き、その節が隣の次の支流を始める（「Aなら、B。Cなら、D。」は2つの `If` の段。スクリプトがそう書く）。
            while let Some(next) = condition_arm(cond.clone(), cur, ctx, body)? {
                cond = next;
            }
            last_cond = Some(cond);
            continue;
        }
        // 本体の途中の「【モード】1つを選んでその能力が働く。」（「【アクト】これを破壊。【モード】…」）。
        // モードのかたまりはかたまりの残りで、選んだ選択肢がその文の位置で働き、それまでに読んだ段はその前に残る。
        if let Some(block) = take_mode_block(
            cur,
            ctx,
            body.vars.clone(),
            body.last,
            body.trigger,
            body.settles,
            body.at_play,
        )? {
            let ModeBlock {
                count,
                all_cond,
                effects: modes,
                extra,
            } = block;
            let options = modes.len() as u8;
            body.choices.push(ChoiceSpec {
                filter: ChoiceFilter::Mode(options),
                count: mode_choice_count(all_cond, count, options),
            });
            body.steps.push(Effect::Modes(modes));
            // 「その能力が働く」の文と選択肢の間の文は、選んだ選択肢の後に続く。
            let extra_effect = extra.assemble();
            if !matches!(extra_effect, Effect::Seq(ref v) if v.is_empty()) {
                body.steps.push(extra_effect);
            }
            body.set_last(LastRef::None);
            return Ok(None);
        }
        let mut matched = false;
        let limit = RULE_LIMIT.load(Ordering::Relaxed);
        for (index, (_, rule)) in RULES.iter().take(limit).enumerate() {
            let mut probe = *cur;
            if let Some(effect) = rule(&mut probe, body, ctx) {
                *cur = probe;
                rules::record_use(index);
                if !matches!(effect, Effect::Seq(ref v) if v.is_empty()) {
                    body.steps.push(effect);
                }
                matched = true;
                break;
            }
        }
        if !matched {
            return Err(Unread {
                reason: failure_reason(cur, ctx, body),
                rest: cur.rest().trim_start().to_string(),
            });
        }
    }
}

/// 「自分のPPをn消費して、」 → 払う量。本体の残りが `then`。
fn take_pp_cost(cur: &mut Cur<'_>) -> Option<u8> {
    let mut probe = *cur;
    probe.eat("自分のPPを").then_some(())?;
    let n = probe.take_u8()?;
    probe.eat("消費して、").then_some(())?;
    *cur = probe;
    Some(n)
}

/// 「信仰値を-nして、」 → 払う量。本体の残りが `then`。
fn take_faith_cost(cur: &mut Cur<'_>) -> Option<u8> {
    let mut probe = *cur;
    probe.eat("信仰値を-").then_some(())?;
    let n = probe.take_u8()?;
    probe.eat("して、").then_some(())?;
    *cur = probe;
    Some(n)
}

fn failure_reason(rest: &Cur<'_>, ctx: &Ctx, body: &Body) -> String {
    // `PROBE_DEBUG_TEXT=1` はパースしていないテキストを足す（手元のデバッグ用）。
    let snippet = |s: &str| -> String {
        if std::env::var_os("PROBE_DEBUG_TEXT").is_some() {
            let first: String = s.chars().take(30).collect();
            format!(" rest={first:?}")
        } else {
            String::new()
        }
    };
    let mut cur = *rest;
    if let Some(np) = take_np(&mut cur, ctx) {
        return format!("np:{}{}", np.label(), snippet(rest.rest()));
    }
    let mut cur = *rest;
    if let Some(t) = take_pronoun(&mut cur, body) {
        return format!("ref:{t:?}{}", snippet(rest.rest()));
    }
    let s = rest.rest();
    let opening = if s.starts_with("【") {
        "header"
    } else if s.starts_with("「") {
        "quoted"
    } else if s.starts_with("自分") {
        "own"
    } else if s.starts_with("相手") {
        "enemy"
    } else if s.starts_with("これ") || s.starts_with("それ") {
        "pronoun"
    } else if s.starts_with('『') {
        "card_name"
    } else if s.starts_with('（') {
        "option"
    } else {
        "other"
    };
    format!("opening:{opening}{}", snippet(s))
}

/// 払えるときだけ働く部分を含むか。
fn holds_payment(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Necromancy { .. }
            | Effect::EarthRite { .. }
            | Effect::PayFaith { .. }
            | Effect::PayPp { .. }
            | Effect::DiscardRandomHandMatching { .. }
    ) || effect.nested().into_iter().any(holds_payment)
}

#[cfg(test)]
mod tests {
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;

    /// デッキに重複するカードがないなら、PPをn回復する文（文法の部品を意味の切れ目でつなぐ）。
    fn highlander(n: &str) -> String {
        [
            OWN,
            INTO_DECK,
            DUPLICATE,
            CARD,
            GA,
            NOT_EXISTS,
            IF,
            OWN,
            "PPを",
            n,
            "回復。",
        ]
        .concat()
    }

    /// 「自分の場に元のコストn以上のフォロワーがあるなら、」。
    fn original_cost_condition(n: &str) -> String {
        [
            OWN,
            INTO_FIELD,
            ORIGINAL_COST,
            n,
            "以上の",
            FOLLOWER,
            GA,
            EXISTS,
            IF,
        ]
        .concat()
    }

    #[test]
    fn a_faith_payment_wraps_the_rest_of_the_ability() {
        // 「信仰値を-10して、…」。カードはテストが使う7桁のIDの試験用のカードで、データのカードではない。
        let names = Names {
            cards: HashMap::from([("試作の書".to_string(), CardId::new(7000001))]),
            ..Default::default()
        };
        let effect = sentence(
            "信仰値を-10して、『試作の書』1枚を自分の手札に加える。",
            &names,
            CardKind::Follower,
        );
        assert_eq!(
            effect,
            Effect::PayFaith {
                cost: 10,
                then: Box::new(Effect::AddToHand(CardId::new(7000001), Value::Const(1))),
            }
        );
    }

    #[test]
    fn two_conditions_are_two_arms() {
        // 「Aなら、…。Bなら、…。」：2つ目の条件は1つ目の隣の段で、1つ目の中の段ではない（`Seq([If(a, …), If(b, …)])`）。
        let effect = sentence(
            &format!(
                "自分のターンなら、自分のリーダーを3回復。{}自分のリーダーを4回復。",
                original_cost_condition("7")
            ),
            &Names::default(),
            CardKind::Follower,
        );
        assert_eq!(
            effect,
            Effect::Seq(vec![
                Effect::If(
                    Cond::OwnTurn,
                    Box::new(Effect::Heal(Target::OwnLeader, Value::Const(3)))
                ),
                Effect::If(
                    Cond::OwnFollowerOriginalCostAtLeast(7),
                    Box::new(Effect::Heal(Target::OwnLeader, Value::Const(4)))
                ),
            ])
        );
    }

    #[test]
    fn a_condition_that_does_not_change_the_reference_keeps_it() {
        // 条件の節の中身が「それ」を変えないなら、節の外の「それ」は節の前のものを指したまま（(card:11024110) の2つの支流）。
        let effect = sentence(
            &format!(
                "これのコピー2枚を自分の場に出す。{}それは【必殺】を持つ。{}それは【守護】を持つ。",
                evolved_condition(),
                super_evolved_condition()
            ),
            &Names::default(),
            CardKind::Follower,
        );
        assert_eq!(
            effect,
            Effect::Seq(vec![
                Effect::CopyToBoard(Target::This, Value::Const(2)),
                Effect::If(
                    Cond::OwnEvolvedFollower,
                    Box::new(Effect::Grant(Target::Summoned, Keywords::BANE.into())),
                ),
                Effect::If(
                    Cond::OwnSuperEvolvedFollower,
                    Box::new(Effect::Grant(Target::Summoned, Keywords::WARD.into())),
                ),
            ])
        );
    }

    #[test]
    fn a_condition_that_changes_the_reference_forgets_it() {
        // 条件の節の中身が「それ」を新しいカードに変えたら、節の外の「それ」はそのカードを指さない（推測で前のものを指させない）。
        let names = Names {
            cards: HashMap::from([("試験用のα".to_string(), CardId::new(5550021))]),
            ..Default::default()
        };
        unread(
            &format!(
                "{}『試験用のα』1枚を自分の場に出す。{}それは【守護】を持つ。",
                evolved_condition(),
                super_evolved_condition()
            ),
            &names,
            CardKind::Follower,
        );
    }

    #[test]
    fn a_condition_that_writes_the_same_reference_still_forgets_it() {
        // 節の前と節の中で同じ種類の「それ」を書いても、指すカードは別。値が同じでも節の外の「それ」はそのカードを指さない。
        let names = Names {
            cards: HashMap::from([
                ("試験用のα".to_string(), CardId::new(5550021)),
                ("試験用のβ".to_string(), CardId::new(5550022)),
            ]),
            ..Default::default()
        };
        unread(
            &format!(
                "『試験用のα』1枚を自分の場に出す。{}『試験用のβ』2枚を自分の場に出す。{}それは【守護】を持つ。",
                evolved_condition(),
                super_evolved_condition()
            ),
            &names,
            CardKind::Follower,
        );
    }

    #[test]
    fn a_turn_end_condition_after_afterwards_is_judged_again() {
        // 「…。その後、…なら、…。」：ターン終了時の能力の条件は押した時点で決まるが、「その後、」の後ろの条件はその時点で判定し直す [rule:resolve.afterwards]。
        let abilities = abilities(
            "自分のターン終了時、自分のデッキから9枚を引く。その後、自分の手札に6枚以上同じコストがあるなら、自分のリーダーを2回復。",
            &Names::default(),
            CardKind::Crest,
        );
        assert_eq!(abilities.len(), 1);
        assert_eq!(
            abilities[0].effect,
            Effect::Seq(vec![
                Effect::Draw(Value::Const(9)),
                Effect::Afterwards(Box::new(Effect::If(
                    Cond::HandSameCostAtLeast(6),
                    Box::new(Effect::Heal(Target::OwnLeader, Value::Const(2))),
                ))),
            ])
        );
    }

    #[test]
    fn a_bare_condition_after_afterwards_in_a_triggered_ability_is_a_difference() {
        // ターン終了時以外の誘発能力でも、「その後、」に続く条件を `Effect::Afterwards` で包まないと契機の時点で判定してしまう [rule:resolve.condition-at-event]。
        let parsed = abilities(
            "自分がスペルをプレイしたとき、自分のデッキから9枚を引く。その後、自分のPP最大値が12なら、自分のリーダーを2回復。",
            &Names::default(),
            CardKind::Follower,
        );
        let condition = Effect::If(
            Cond::MaxPpAtLeast(12),
            Box::new(Effect::Heal(Target::OwnLeader, Value::Const(2))),
        );
        let with_condition = |condition| {
            let mut ability = parsed[0].clone();
            ability.effect = Effect::Seq(vec![Effect::Draw(Value::Const(9)), condition]);
            [ability]
        };
        let differs = |script: &[Ability]| {
            let check = crate::compare::compare(
                crate::compare::Target {
                    id: CardId::new(5550031),
                    abilities: script,
                    enhance: &[],
                    keywords: Keywords::NONE,
                    countdown: None,
                    rewrites: &[],
                    has_spellboost: false,
                    faith: None,
                    faith_link: None,
                },
                crate::compare::Parsed {
                    abilities: &parsed,
                    enhance: &[],
                    keywords: Keywords::NONE,
                    countdown: None,
                    rewrites: &[],
                    has_spellboost: false,
                    faith: None,
                    faith_text_unread: false,
                    incomplete: false,
                },
            );
            !check.fields.abilities
        };
        assert!(differs(&with_condition(condition.clone())));
        assert!(!differs(&with_condition(Effect::Afterwards(Box::new(
            condition
        )))));
    }

    #[test]
    fn a_condition_after_afterwards_in_a_spell_is_kept_apart() {
        // 手札の枠が黄色に光るかの判定から「その後、」に続く条件を除くため、スペルでも区別する [fact:screen.card-frames]。
        let spell = abilities(
            "自分のPP最大値を+2する。その後、自分のPP最大値が12なら、自分のデッキから9枚を引く。",
            &Names::default(),
            CardKind::Spell,
        );
        assert_eq!(
            spell[0].effect,
            Effect::Seq(vec![
                Effect::RaiseMaxPp(2),
                Effect::Afterwards(Box::new(Effect::If(
                    Cond::MaxPpAtLeast(12),
                    Box::new(Effect::Draw(Value::Const(9))),
                ))),
            ])
        );
    }

    #[test]
    fn a_payment_after_afterwards_in_a_spell_is_kept_apart() {
        // 払えるかも手札の枠の条件なので、支払いだけが続くときも区別する [fact:screen.card-frames]。
        let spell = abilities(
            "自分のPP最大値を+2する。その後、【土の秘術_1】自分のデッキから9枚を引く。",
            &Names::default(),
            CardKind::Spell,
        );
        assert_eq!(
            spell[0].effect,
            Effect::Seq(vec![
                Effect::RaiseMaxPp(2),
                Effect::Afterwards(Box::new(Effect::EarthRite {
                    cost: 1,
                    then: Box::new(Effect::Draw(Value::Const(9))),
                })),
            ])
        );
    }

    #[test]
    fn a_condition_after_afterwards_in_an_evolve_ability_is_kept_apart() {
        // 【進化時】【超進化時】でも「その後、」に続く条件は直前の処理が終わってから判定する [rule:resolve.afterwards]。
        for header in ["【進化時】", "【超進化時】"] {
            let evolving = abilities(
                &format!(
                    "{header}自分のPP最大値を+2する。その後、自分のPP最大値が12なら、自分のデッキから9枚を引く。"
                ),
                &Names::default(),
                CardKind::Follower,
            );
            assert_eq!(
                evolving[0].effect,
                Effect::Seq(vec![
                    Effect::RaiseMaxPp(2),
                    Effect::Afterwards(Box::new(Effect::If(
                        Cond::MaxPpAtLeast(12),
                        Box::new(Effect::Draw(Value::Const(9))),
                    ))),
                ]),
                "{header}"
            );
        }
    }

    #[test]
    fn a_payment_after_afterwards_is_kept_apart_under_any_trigger() {
        // 「その後、」に続く支払いは契機を問わず `Effect::Afterwards` で包む [rule:resolve.payment-at-start]。
        for header in ["【進化時】", "【アクト】", "【ラストワード】"] {
            let ability = abilities(
                &format!(
                    "{header}自分のPP最大値を+2する。その後、【土の秘術_1】自分のデッキから9枚を引く。"
                ),
                &Names::default(),
                CardKind::Follower,
            );
            assert_eq!(
                ability[0].effect,
                Effect::Seq(vec![
                    Effect::RaiseMaxPp(2),
                    Effect::Afterwards(Box::new(Effect::EarthRite {
                        cost: 1,
                        then: Box::new(Effect::Draw(Value::Const(9))),
                    })),
                ]),
                "{header}"
            );
        }
    }

    #[test]
    fn afterwards_is_not_placed_without_a_condition() {
        // ターン終了時でも「その後、」に続く処理に条件も支払いも無ければ包まない。
        let no_names = Names::default();
        let abilities = abilities(
            "自分のターン終了時、自分のデッキから9枚を引く。その後、自分のリーダーを3回復。",
            &no_names,
            CardKind::Crest,
        );
        assert_eq!(
            abilities[0].effect,
            Effect::Seq(vec![
                Effect::Draw(Value::Const(9)),
                Effect::Heal(Target::OwnLeader, Value::Const(3)),
            ])
        );
    }

    #[test]
    fn a_condition_about_the_choice_stays_after_the_step_that_removes_it() {
        let text = [
            FIELD_OF,
            CARD,
            ONE_CARD,
            WO,
            "選ぶ。",
            "それを破壊。",
            OWN,
            AMULET,
            WO,
            "選んだなら、",
            OWN,
            "PPを",
            "2",
            "回復。",
        ]
        .concat();
        let card = card_abilities(&text, &Names::default(), CardKind::Spell);
        assert_eq!(
            card[0].effect,
            Effect::Seq(vec![
                Effect::Destroy(Target::Chosen(0)),
                Effect::If(
                    Cond::ChoseAlly(0, CardKind::Amulet),
                    Box::new(Effect::RecoverPp(2.into())),
                ),
            ])
        );
    }

    #[test]
    fn the_highlander_condition_after_a_step_is_decided_at_play() {
        let names = Names::default();
        let spell = CardKind::Spell;
        let at_play = Cond::DeckHighlanderAtPlay;
        // 前の段があり「その後、」が無い：プレイした時点。
        assert_eq!(
            card_abilities(&format!("{}{}", draw("3"), highlander("3")), &names, spell)[0].effect,
            Effect::Seq(vec![
                Effect::Draw(3.into()),
                Effect::If(at_play, Box::new(Effect::RecoverPp(3.into()))),
            ])
        );
        // 前の段が無い：時点は同じなので素の条件。
        assert_eq!(
            sentence(&highlander("3"), &names, spell),
            Effect::If(Cond::DeckHighlander, Box::new(Effect::RecoverPp(3.into())))
        );
        // 【モード】の選択肢の中も、能力がプレイなら同じ。
        let inner = format!("{}{}", draw("1"), highlander("3"));
        let card = card_abilities(
            &format!("【モード】1つを選んでその能力が働く。\n（1）{inner}\n（2）自分のPPを1回復。"),
            &names,
            spell,
        );
        assert!(
            format!("{:?}", card[0].effect).contains("DeckHighlanderAtPlay"),
            "{card:?}"
        );
        let inner = format!("{}{}", draw("1"), highlander("3"));
        let card = card_abilities(
            &format!(
                "【進化時】{}{inner}\n（2）自分のPPを1回復。",
                "【モード】1つを選んでその能力が働く。\n（1）"
            ),
            &names,
            CardKind::Follower,
        );
        assert!(
            !format!("{:?}", card[0].effect).contains("DeckHighlanderAtPlay"),
            "{card:?}"
        );
        // プレイ以外の能力に「プレイした時点」は無い。
        for text in [
            format!("【ラストワード】{}{}", draw("1"), highlander("3")),
            format!("自分のターン終了時、{}{}", draw("1"), highlander("3")),
            format!("【進化時】{}{}", draw("1"), highlander("3")),
        ] {
            let card = card_abilities(&text, &names, CardKind::Follower);
            let read = format!("{:?}", card[0].effect);
            assert!(
                read.contains("DeckHighlander") && !read.contains("DeckHighlanderAtPlay"),
                "{read}"
            );
        }
        // 「その後、」の後ろ：解決した時点。
        let read = format!(
            "{:?}",
            card_abilities(
                &format!("{}その後、{}", draw("1"), highlander("3")),
                &names,
                spell,
            )[0]
            .effect
        );
        assert!(
            read.contains("DeckHighlander") && !read.contains("DeckHighlanderAtPlay"),
            "{read}"
        );
    }
}
