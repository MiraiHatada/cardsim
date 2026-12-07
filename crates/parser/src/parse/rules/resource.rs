//! PP・EP・SEP・【コンボ】・【スペルブースト】・印・クレスト・墓場・カウントの規則。

use super::fin;
use super::readers::take_signed;
use super::readers::take_value;
use crate::parse::body::{Body, parse_body};
use crate::parse::cursor::Cur;
use crate::parse::noun::take_np;
use crate::parse::parts::SPELLBOOSTS;
use crate::parse::pronoun::take_target;
use crate::parse::{CardKind, Ctx};
use cardsim_core::effect::Target;
use cardsim_core::{Effect, SigilKind, Value};

pub(super) fn rule_recover_sep(cur: &mut Cur<'_>, _body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    cur.eat("自分のSEPを").then_some(())?;
    let n = cur.take_u8()?;
    cur.eat("回復").then_some(())?;
    fin(cur).then_some(Effect::RecoverSep(n))
}

pub(super) fn rule_gain_crest(cur: &mut Cur<'_>, _body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    if cur.eat("自分と相手は") {
        let id = ctx.names.take_card(cur)?;
        cur.eat("を持つ").then_some(())?;
        fin(cur).then_some(())?;
        return Some(Effect::Seq(vec![
            Effect::GainCrest {
                crest: id,
                enemy: false,
            },
            Effect::GainCrest {
                crest: id,
                enemy: true,
            },
        ]));
    }
    let enemy = if cur.eat("相手は") {
        true
    } else if cur.eat("自分は") {
        false
    } else {
        return None;
    };
    let id = ctx.names.take_card(cur)?;
    cur.eat("を持つ").then_some(())?;
    fin(cur).then_some(())?;
    Some(Effect::GainCrest { crest: id, enemy })
}

pub(super) fn rule_add_countdown(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    if cur.eat("自分の『クレスト：") {
        // カード名の終端の閉じ括弧までを読み取る。
        let rest = cur.rest();
        let end = rest.find('』')?;
        let name = format!("クレスト：{}", &rest[..end]);
        let id = *ctx.names.cards.get(&name)?;
        cur.eat(&rest[..end + '』'.len_utf8()]);
        cur.eat("のカウントを").then_some(())?;
        let delta = take_signed(cur)? as i8;
        cur.eat("する").then_some(())?;
        return fin(cur).then_some(Effect::AddCrestCountdown(id, delta));
    }
    if cur.eat("これのカウントを") {
        // 「これのカウントを-Xする」（Xは自分のクレストの数）：回数は `Value` で、エンジンが符号を反転する（`Value::Neg`）。
        // ここでは定数に畳まず符号を残す。
        let negative = cur.eat("-") || cur.eat("−");
        let _ = cur.eat("+");
        let value = match (take_value(cur, body)?, negative) {
            (Value::Const(n), true) => Value::Const(-n),
            (other, false) => other,
            (other, true) => Value::Neg(Box::new(other)),
        };
        cur.eat("する").then_some(())?;
        fin(cur).then_some(())?;
        // クレスト自身のカウントは場のカードのカウントと別の段。
        if ctx.kind == CardKind::Crest {
            let Value::Const(n) = value else {
                return None;
            };
            return Some(Effect::AddCrestCountdown(ctx.card?, i8::try_from(n).ok()?));
        }
        return Some(Effect::AddCountdown(value));
    }
    if cur.eat("それのカウントを") {
        let delta = take_signed(cur)? as i8;
        cur.eat("する").then_some(())?;
        fin(cur).then_some(())?;
        return Some(Effect::AddCountdownTo(body.last_target()?, delta));
    }
    // 自分の場の名指ししたカードのカウントを変える文：名詞句が指すのは、そのカードからランダムに選んだ1枚（`Np::to_target` の `RandomAllyNamed`）。
    if cur.peek("自分の場の『") {
        let mut probe = *cur;
        if let Some(np) = take_np(&mut probe, ctx)
            && probe.eat("のカウントを")
        {
            let delta = take_signed(&mut probe)? as i8;
            probe.eat("する").then_some(())?;
            if fin(&mut probe) {
                *cur = probe;
                return Some(Effect::AddCountdownTo(np.to_target()?, delta));
            }
        }
    }
    // 自分のクレストすべてのカウントを変える形。
    if cur.eat("自分のクレストすべてのカウントを") {
        let negative = cur.eat("-") || cur.eat("−");
        let _ = cur.eat("+");
        let value = match (take_value(cur, body)?, negative) {
            (Value::Const(n), true) => Value::Const(-n),
            (other, false) => other,
            (other, true) => Value::Neg(Box::new(other)),
        };
        cur.eat("する").then_some(())?;
        fin(cur).then_some(())?;
        return Some(Effect::AddAllCrestCountdown(value));
    }
    None
}

pub(super) fn rule_add_cemetery(cur: &mut Cur<'_>, _body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    cur.eat("自分の墓場を+").then_some(())?;
    let n = cur.take_u8()?;
    cur.eat("する").then_some(())?;
    fin(cur).then_some(Effect::AddCemetery(n))
}

pub(super) fn rule_add_combo(cur: &mut Cur<'_>, _body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    cur.eat("自分の【コンボ】を").then_some(())?;
    let n = u8::try_from(take_signed(cur)?).ok()?;
    cur.eat("する").then_some(())?;
    fin(cur).then_some(Effect::AddCombo(n))
}

pub(super) fn rule_recover_pp(cur: &mut Cur<'_>, body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    cur.eat("自分のPPを").then_some(())?;
    // 「上限まで回復」は10（最大値は10で止まる。スクリプトは10と書く）。
    if cur.eat("上限まで回復") {
        return fin(cur).then_some(Effect::RecoverPp(10.into()));
    }
    // 「X回復」：`RecoverPp` は `Value` を取るので、回数は1段（`RecoverPp(X)`。スクリプトがそう書く）。
    if let Some(n) = cur.take_u8() {
        cur.eat("回復").then_some(())?;
        return fin(cur).then_some(Effect::RecoverPp(Value::Const(i32::from(n))));
    }
    let value = take_value(cur, body)?;
    cur.eat("回復").then_some(())?;
    fin(cur).then_some(Effect::RecoverPp(value))
}

pub(super) fn rule_raise_max_pp(cur: &mut Cur<'_>, _body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    if !cur.eat("自分のPP最大値を") && !cur.eat("自分の最大PPを") {
        return None;
    }
    let n = u8::try_from(take_signed(cur)?).ok()?;
    cur.eat("する").then_some(())?;
    fin(cur).then_some(Effect::RaiseMaxPp(n))
}

pub(super) fn rule_spellboost(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let target = take_target(cur, body, ctx)?;
    cur.eat("は").then_some(())?;
    let value = take_value(cur, body)?;
    cur.eat(SPELLBOOSTS).then_some(())?;
    fin(cur).then_some(Effect::Spellboost(target, value))
}

pub(super) fn rule_add_sigils(cur: &mut Cur<'_>, _body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    cur.eat("自分の場の土の印を+").then_some(())?;
    let n = cur.take_u8()?;
    cur.eat("する").then_some(())?;
    fin(cur).then_some(())?;
    let token = ctx.names.sigil_token?;
    Some(Effect::AddEarthSigils { token, count: n })
}

/// 「（印の名前）を-nする」の印の名前 → 印の種類。
fn take_sigil_kind(cur: &mut Cur<'_>) -> Option<SigilKind> {
    const NAMES: &[(&str, SigilKind)] =
        &[("証拠", SigilKind::Clue), ("土の印", SigilKind::EarthSigil)];
    for (name, kind) in NAMES {
        if cur.eat(name) {
            return Some(*kind);
        }
    }
    None
}

/// 「自分の場の（印の名前）を-nする」：0になったら破壊される [rule:evidence.subtract] [rule:earth-sigil.untargetable]。
pub(super) fn rule_consume_sigil(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("自分の場の").then_some(())?;
    let kind = take_sigil_kind(cur)?;
    cur.eat("を-").then_some(())?;
    let n = cur.take_u8()?;
    cur.eat("する").then_some(())?;
    fin(cur).then_some(())?;
    Some(Effect::ConsumeSigil {
        kind,
        count: n,
        then: None,
    })
}

/// 「自分の場の（印の名前）を-nして、…」：nを減らし、続く文を働かせる（(card:11073310)）。
pub(super) fn rule_consume_sigil_then(
    cur: &mut Cur<'_>,
    body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    let mut probe = *cur;
    probe.eat("自分の場の").then_some(())?;
    let kind = take_sigil_kind(&mut probe)?;
    probe.eat("を-").then_some(())?;
    let n = probe.take_u8()?;
    probe.eat("して、").then_some(())?;
    let mut inner = body.child();
    parse_body(&mut probe, ctx, &mut inner).ok()?;
    if !inner.choices.is_empty() {
        return None;
    }
    *cur = probe;
    Some(Effect::ConsumeSigil {
        kind,
        count: n,
        then: Some(Box::new(inner.assemble())),
    })
}

pub(super) fn rule_spellboost_x(cur: &mut Cur<'_>, _body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    let _ = cur.eat("【スペルブースト時】");
    cur.eat("これのXを+").then_some(())?;
    let _n = cur.take_u8()?;
    cur.eat("する").then_some(())?;
    fin(cur).then_some(Effect::Seq(Vec::new()))
}

pub(super) fn rule_recover_ep(cur: &mut Cur<'_>, _body: &mut Body, _ctx: &Ctx) -> Option<Effect> {
    cur.eat("自分のEPを").then_some(())?;
    let n = cur.take_u8()?;
    cur.eat("回復").then_some(())?;
    fin(cur).then_some(Effect::RecoverEp(n))
}

pub(super) fn rule_add_countdown_named(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("自分の場の").then_some(())?;
    let id = ctx.names.take_card(cur)?;
    cur.eat("すべてのカウントを").then_some(())?;
    let delta = take_signed(cur)? as i8;
    cur.eat("する").then_some(())?;
    fin(cur).then_some(Effect::AddCountdownTo(Target::AllyNamed(id), delta))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;

    #[test]
    fn a_crest_counts_itself_down_and_a_board_card_does_not() {
        let names = Names::default();
        let read = |kind| {
            let mut ctx = Ctx::new(&names, kind);
            ctx.card = Some(CardId::new(5550022));
            let mut cur = Cur::new("これのカウントを-1する。");
            let mut body = Body::new(Vars::default());
            parse_body(&mut cur, &ctx, &mut body).expect("the sentence is read");
            body.assemble()
        };
        assert_eq!(
            read(CardKind::Crest),
            Effect::AddCrestCountdown(CardId::new(5550022), -1)
        );
        assert_eq!(
            read(CardKind::Amulet),
            Effect::AddCountdown(Value::Const(-1))
        );
    }

    #[test]
    fn an_x_pp_recovery_keeps_the_x_amount() {
        // PP回復でも条件付きの回復量を保持する。
        let text = [
            "【ファンファーレ】",
            OWN,
            "PPをX回復。",
            "Xは",
            OWN,
            FIELD_OF,
            OTHER,
            FOLLOWER,
            "の枚数である。",
        ]
        .concat();
        let x_pp = abilities(&text, &Names::default(), CardKind::Follower);
        assert_eq!(
            x_pp[0].effect,
            Effect::RecoverPp(Value::OtherAllyFollowerCount)
        );
    }

    #[test]
    fn the_sep_is_recovered() {
        let names = Names::default();
        let spell = CardKind::Spell;
        assert_eq!(
            sentence("自分のSEPを2回復。", &names, spell),
            Effect::RecoverSep(2)
        );
        unread("自分のSEPを回復。", &names, spell);
        unread("相手のSEPを2回復。", &names, spell);
    }
}
