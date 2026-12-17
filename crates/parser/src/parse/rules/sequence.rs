//! 文の並び・選択・繰り返し・進化と、自分の能力を働かせる規則。

use super::fin;
use super::readers::UNREAD_OPTION_REVEAL;
use super::readers::is_random_pick;
use super::readers::take_value;
use crate::parse::Ctx;
use crate::parse::body::{Body, LastRef, parse_body};
use crate::parse::cursor::Cur;
use crate::parse::noun::{Zone, take_np};
use crate::parse::parts::take_parts;
use crate::parse::pronoun::take_target;
use crate::parse::segment::parse_options;
use cardsim_core::effect::Target;
use cardsim_core::{ChoiceFilter, ChoiceSpec, Effect, EvolveKind, Value};

pub(super) fn rule_activate_own_fanfare(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("これの【ファンファーレ】を働かせる")
        .then_some(())?;
    fin(cur).then_some(Effect::ActivateOwnFanfare)
}

pub(super) fn rule_choose(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    if body.two_slots {
        return None;
    }
    let np = take_np(cur, ctx)?;
    let count = np.count.unwrap_or(1);
    // 「AとBを選ぶ。」：1文で2つの枠。「それ」は両方を指す。
    let mut both = *cur;
    if body.choices.is_empty()
        && np.zone != Zone::Hand
        && np.zone != Zone::Deck
        && both.eat("と")
        && let Some(second) = take_np(&mut both, ctx)
        && second.zone != Zone::Hand
        && second.zone != Zone::Deck
        && both.eat("を選ぶ")
        && fin(&mut both)
    {
        let first = np.to_choice(ctx.kind)?;
        let second_count = second.count.unwrap_or(1);
        let second = second.to_choice(ctx.kind)?;
        *cur = both;
        body.choices.push(ChoiceSpec {
            filter: first,
            count: Value::Const(i32::from(count)),
        });
        body.choices.push(ChoiceSpec {
            filter: second,
            count: Value::Const(i32::from(second_count)),
        });
        body.set_last(LastRef::AllChosen);
        body.two_slots = true;
        return Some(Effect::Seq(Vec::new()));
    }
    let filter = if cur.eat("か") {
        cur.eat("相手のリーダーを選ぶ").then_some(())?;
        ChoiceFilter::EnemyFollowerOrLeader
    } else {
        cur.eat("を選ぶ").then_some(())?;
        np.to_choice(ctx.kind)?
    };
    fin(cur).then_some(())?;
    let slot = body.choices.len();
    body.choices.push(ChoiceSpec {
        filter,
        count: Value::Const(i32::from(count)),
    });
    body.set_last(LastRef::Chosen(slot));
    Some(Effect::Seq(Vec::new()))
}

pub(super) fn rule_evolve(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    // 「これは進化する」：これ（`Target::This`）が進化する。スクリプトが書くのと同じ形（`EvolveTargets(This, EvolveKind::…)`）。
    if cur.eat("これは超進化する") {
        return fin(cur).then_some(Effect::EvolveTargets(Target::This, EvolveKind::SuperEvolve));
    }
    if cur.eat("これは進化する") {
        return fin(cur).then_some(Effect::EvolveTargets(Target::This, EvolveKind::Evolve));
    }
    // 「それとこれは進化する。」：1つの文に複数の対象。
    let mut targets = vec![take_target(cur, body, ctx)?];
    while cur.eat("と") {
        targets.push(take_target(cur, body, ctx)?);
    }
    let kind = if cur.eat("は超進化する") {
        EvolveKind::SuperEvolve
    } else if cur.eat("は進化する") {
        EvolveKind::Evolve
    } else {
        return None;
    };
    fin(cur).then_some(())?;
    // 自分の場の他の、条件を並べた進化前のフォロワーからランダムな1枚を進化させる文：選択が次の文でも使われるので、先に覚える（`Remember` と `Target::Remembered`）。
    // 1回だけ使う選択はそのまま。
    let mut remembered = false;
    let steps = targets
        .into_iter()
        .map(|t| {
            if !remembered && cur.rest().trim_start().starts_with("それは") && is_random_pick(&t)
            {
                remembered = true;
                body.set_last(LastRef::Remembered);
                return Effect::Seq(vec![
                    Effect::Remember(t),
                    Effect::EvolveTargets(Target::Remembered, kind),
                ]);
            }
            Effect::EvolveTargets(t, kind)
        })
        .collect::<Vec<_>>();
    Some(if steps.len() == 1 {
        steps.into_iter().next().expect("one")
    } else {
        Effect::Seq(steps)
    })
}

pub(super) fn rule_repeat(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let inner_text = cur.take_quoted()?;
    cur.eat("を").then_some(())?;
    let times = take_value(cur, body)?;
    let count = match times {
        Value::Const(n) if (0..=255).contains(&n) => Some(n as u8),
        _ => None,
    };
    cur.eat("回行う").then_some(())?;
    fin(cur).then_some(())?;
    let mut inner_cur = Cur::new(inner_text);
    let mut inner = body.child();
    parse_body(&mut inner_cur, ctx, &mut inner).ok()?;
    if !inner.choices.is_empty() {
        return None;
    }
    let effect = inner.assemble();
    Some(match count {
        Some(n) => Effect::Repeat(n, Box::new(effect)),
        None => Effect::RepeatX(times, Box::new(effect)),
    })
}

pub(super) fn rule_afterwards(cur: &mut Cur<'_>, body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    cur.eat("その後、").then_some(())?;
    // 後ろの段の条件は、その時点で判定し直す [rule:resolve.afterwards]。
    // ターン終了時の能力は押した時点で条件を決めるので、後ろを `Effect::Afterwards` に包む（`Body::assemble`）。最初の「その後、」から包む。
    let at = body
        .steps
        .iter()
        .filter(|e| !matches!(e, Effect::Seq(v) if v.is_empty()))
        .count();
    body.afterwards.get_or_insert(at);
    Some(Effect::Seq(Vec::new()))
}

/// 選び方を指定する文と、それに続く選択肢を読む。順次選択とランダム選択を区別し、未使用に限るかも読み分ける。
pub(super) fn rule_below_options(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let mut probe = *cur;
    enum Kind {
        InTurn,
        NextUnused,
        Random(u8),
        Unused,
    }
    let mut words = probe;
    let kind = if words.eat("下記の能力から") {
        if take_parts(&mut words, &["順に1つの", "能力が働く。"]) {
            Kind::InTurn
        } else if take_parts(&mut words, &["順に1つの", "働いていない", "能力が働く。"])
        {
            // 未使用の選択肢のうち、最初のものを働かせる [rule:crest.sequential]。
            Kind::NextUnused
        } else if take_parts(
            &mut words,
            &["働いていない", "ランダム1つの", "能力が働く。"],
        ) {
            Kind::Unused
        } else if words.eat("ランダム") {
            let n = words.take_u8()?;
            words.eat("つの能力が働く。").then_some(())?;
            Kind::Random(n)
        } else {
            return None;
        }
    } else {
        return None;
    };
    probe = words;
    let effects = parse_options(
        probe.rest(),
        ctx,
        &body.vars,
        body.trigger,
        body.settles,
        body.at_play,
    )
    .ok()?;
    probe.consume_all();
    *cur = probe;
    Some(match kind {
        Kind::InTurn => Effect::InTurn(effects),
        Kind::NextUnused => Effect::NextUnusedOption(effects),
        Kind::Random(n) => Effect::RandomOptions(UNREAD_OPTION_REVEAL, n, effects),
        Kind::Unused => Effect::RandomUnusedOption(effects),
    })
}

#[cfg(test)]
mod tests {
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;

    #[test]
    fn two_choices_in_one_sentence_are_one_step_on_both() {
        let names = Names::default();
        let two = [
            OWN,
            FIELD_OF,
            FOLLOWER,
            ONE_CARD,
            "と",
            ENEMY,
            FIELD_OF,
            FOLLOWER,
            ONE_CARD,
            WO,
            "選ぶ。",
            "それを破壊。",
        ]
        .concat();
        let card = card_abilities(&two, &names, CardKind::Spell);
        assert_eq!(card[0].choices[0].filter, ChoiceFilter::AllyFollower);
        assert_eq!(card[0].choices[1].filter, ChoiceFilter::EnemyFollower);
        assert_eq!(card[0].effect, Effect::Destroy(Target::AllChosen));
        // 片方の修飾が表せないなら、文全体を読まない。
        unread(
            &[
                OWN,
                FIELD_OF,
                FOLLOWER,
                ONE_CARD,
                "と",
                ENEMY,
                FIELD_OF,
                "【守護】",
                HAS,
                FOLLOWER,
                ONE_CARD,
                WO,
                "選ぶ。",
            ]
            .concat(),
            &names,
            CardKind::Spell,
        );
        // 場の選択でないものと、前に別の選択がある文は読まない（`AllChosen` は全部の枠を指す）。
        unread(
            &[
                OWN,
                HAND,
                ONE_CARD,
                "と",
                ENEMY,
                FIELD_OF,
                FOLLOWER,
                ONE_CARD,
                WO,
                "選ぶ。",
            ]
            .concat(),
            &names,
            CardKind::Spell,
        );
        assert!(
            card_abilities(
                &format!(
                    "{}{}",
                    [ENEMY, FIELD_OF, FOLLOWER, ONE_CARD, WO, "選ぶ。"].concat(),
                    two
                ),
                &names,
                CardKind::Spell,
            )
            .is_empty()
        );
        // 2枠の後に別の選択がある文も読まない。
        assert!(
            card_abilities(
                &format!(
                    "{}{}",
                    two,
                    [ENEMY, FIELD_OF, FOLLOWER, ONE_CARD, WO, "選ぶ。"].concat()
                ),
                &names,
                CardKind::Spell,
            )
            .is_empty()
        );
        // 「と」の後ろが選択でない文は読まない。
        unread(
            &[
                OWN,
                FIELD_OF,
                FOLLOWER,
                ONE_CARD,
                "と",
                ENEMY,
                LEADER,
                TO,
                "1ダメージ。",
            ]
            .concat(),
            &names,
            CardKind::Spell,
        );
    }

    #[test]
    fn sequential_and_next_unused_options_are_different_effects() {
        let names = Names::default();
        let options = "\n（1）自分のリーダーを1回復。\n（2）相手のリーダーに1ダメージ。";
        let sequential = sentence(
            &format!("下記の能力から順に1つの能力が働く。{options}"),
            &names,
            CardKind::Crest,
        );
        assert!(
            matches!(sequential, Effect::InTurn(ref steps) if steps.len() == 2),
            "{sequential:?}"
        );
        let next_unused = sentence(
            &format!(
                "{}{}{options}",
                "下記の能力から順に1つの", "働いていない能力が働く。"
            ),
            &names,
            CardKind::Crest,
        );
        assert!(
            matches!(next_unused, Effect::NextUnusedOption(ref steps) if steps.len() == 2),
            "{next_unused:?}"
        );
    }

    #[test]
    fn the_own_fanfare_is_activated() {
        let names = Names {
            cards: HashMap::from([
                ("試験用のα".to_string(), CardId::new(5550021)),
                ("試験用のβ".to_string(), CardId::new(5550023)),
            ]),
            classes: vec![("ロイヤル".to_string(), Class::Sword)],
            ..Default::default()
        };
        let spell = CardKind::Spell;
        assert_eq!(
            sentence("これの【ファンファーレ】を働かせる。", &names, spell),
            Effect::ActivateOwnFanfare
        );
        unread("相手の【ファンファーレ】を働かせる。", &names, spell);
    }
}
