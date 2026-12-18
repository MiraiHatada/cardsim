//! 条件の文。

use crate::parse::cursor::Cur;
use crate::parse::noun::take_num_before;
use crate::parse::parts::{
    AMULET, ATTACK, CARD, DAMAGED, DUPLICATE, ENEMY, ENTERS_FIELD, EVOLVED, EXISTS, FOLLOWER, GA,
    HAND_OF, IF, INTO_DECK, INTO_FIELD, KINDS, LEADER, LIFE, NO, NOT_EXISTS, ORIGINAL_COST, OWN,
    PLAYS, SELF, SUPER_EVOLVED, THIS, THIS_BATTLE, THIS_OF, THIS_TURN, TURN, WO, take_parts,
};
use crate::parse::{CardKind, Cond, Ctx, Tribes};

pub(in crate::parse) fn take_cond_header(cur: &mut Cur<'_>) -> Option<Cond> {
    let mut probe = *cur;
    let token = probe.take_tag()?;
    let cond = if token == "覚醒" {
        Cond::Overflow
    } else if token == "奥義" {
        Cond::GaugeAtLeast(10)
    } else if token == "解放奥義" {
        Cond::GaugeAtLeast(15)
    } else if token == "超進化時" {
        // 同じ `<hr>` の区切りの本体の後の【超進化時】の行（「【進化時】…。【超進化時】それは…。」）はその能力を変える。
        Cond::SuperEvolving
    } else if let Some(rest) = token.strip_prefix("エンハンス_") {
        Cond::Enhanced(rest.parse().ok()?)
    } else if let Some(rest) = token.strip_prefix("コンボ_") {
        Cond::ComboAtLeast(rest.parse().ok()?)
    } else {
        let rest = token.strip_prefix("連携_")?;
        Cond::RallyAtLeast(rest.parse().ok()?)
    };
    *cur = probe;
    Some(cond)
}

/// 『…』でカードを名指す条件：「自分の場に『X』があるなら、」 → `Cond::OwnNamedOnBoard`。
pub(in crate::parse) fn take_named_cond_prefix(cur: &mut Cur<'_>, ctx: &Ctx) -> Option<Cond> {
    let mut probe = *cur;
    if probe.eat("自分の場に")
        && let Some(id) = ctx.names.take_card(&mut probe)
        && probe.eat("があるなら、")
    {
        *cur = probe;
        return Some(Cond::OwnNamedOnBoard(id));
    }
    // 「このバトル中に場に出た自分の他の『X』の枚数がn以上なら、」：その名前のカードがこのバトルで何枚場に出たか。
    let mut probe = *cur;
    if probe.eat("このバトル中に場に出た自分の他の")
        && let Some(id) = ctx.names.take_card(&mut probe)
        && probe.eat("の枚数が")
        && let Some(n) = probe.take_u8()
        && probe.eat("以上なら、")
    {
        *cur = probe;
        return Some(Cond::EnteredThisBattleNamedAtLeast(id, n));
    }
    None
}

pub(in crate::parse) fn take_cond_prefix(cur: &mut Cur<'_>, prev: Option<&Cond>) -> Option<Cond> {
    let mut probe = *cur;
    // 「【覚醒】なら、」 etc.
    if let Some(cond) = take_cond_header(&mut probe)
        && probe.eat("なら、")
    {
        *cur = probe;
        return Some(cond);
    }
    if probe.eat("相手のターンなら、") {
        *cur = probe;
        return Some(Cond::Not(Box::new(Cond::OwnTurn)));
    }
    if probe.eat("これが進化前なら、") {
        *cur = probe;
        return Some(Cond::Not(Box::new(Cond::ThisEvolved)));
    }
    // 「これの」を省いた比較は、直前の条件の節がこれの攻撃力と体力を比べているときだけ、同じ主語の続きとして読む（(card:11024110)）。
    if prev.is_some_and(|prev| {
        matches!(
            prev,
            Cond::ThisAtkLessThanLife | Cond::ThisAtkGreaterThanLife
        )
    }) && take_parts(&mut probe, &[ATTACK, GA, LIFE, "より", "大きい", IF])
    {
        *cur = probe;
        return Some(Cond::ThisAtkGreaterThanLife);
    }
    // 条件の文も、主語（誰の・誰が）と述語（どうであるか）の部品に分けて持つ。
    const PHRASES: &[(&[&str], Cond)] = &[
        (&[OWN, TURN, IF], Cond::OwnTurn),
        (&["超進化可能", "ターン", IF], Cond::SuperEvolveTurn),
        (&[THIS, "進化後", IF], Cond::ThisEvolved),
        // 進化前と進化後の場合を並べる文：能力自身のカードの主語。
        // 「これが進化後なら、」と同じ。
        (&["進化後", IF], Cond::ThisEvolved),
        (&[THIS, "超進化後", IF], Cond::ThisSuperEvolved),
        (&[FOLLOWER, "への攻撃", IF], Cond::AttackingFollower),
        (&[DAMAGED, FOLLOWER, "への攻撃", IF], Cond::EngagedDamaged),
        (
            &[OWN, INTO_FIELD, SUPER_EVOLVED, NO, FOLLOWER, GA, EXISTS, IF],
            Cond::OwnSuperEvolvedFollower,
        ),
        (
            &[OWN, INTO_FIELD, EVOLVED, NO, FOLLOWER, GA, EXISTS, IF],
            Cond::OwnEvolvedFollower,
        ),
        (
            &[
                OWN,
                LEADER,
                NO,
                "体力",
                GA,
                ENEMY,
                LEADER,
                NO,
                "体力より",
                "大きい",
                IF,
            ],
            Cond::OwnLifeAboveEnemy,
        ),
        (
            &[OWN, INTO_DECK, DUPLICATE, CARD, GA, NOT_EXISTS, IF],
            Cond::DeckHighlander,
        ),
        (
            &[
                OWN,
                INTO_FIELD,
                "【ラストワード】",
                WO,
                "持つ",
                CARD,
                GA,
                "ある",
                IF,
            ],
            Cond::OwnLastWordsCard,
        ),
        (
            &[OWN, INTO_FIELD, AMULET, GA, "ある", IF],
            Cond::OwnAmuletsAtLeast(1),
        ),
        (
            &[
                "直前の",
                OWN,
                "ターンに",
                OWN,
                FOLLOWER,
                GA,
                LEADER,
                WO,
                "攻撃していた",
                IF,
            ],
            Cond::AttackedLeaderLastTurn,
        ),
        (
            &[OWN, AMULET, WO, "選んだ", IF],
            Cond::ChoseAlly(0, CardKind::Amulet),
        ),
        // このターン中に自分のフォロワーがまだ攻撃していない、という条件。
        // 条件は1つのユニットではなくターン全体を見る。
        (
            &[THIS_TURN, OWN, FOLLOWER, GA, "攻撃していない", IF],
            Cond::NoAllyFollowerAttackedThisTurn,
        ),
        (
            &[
                THIS_TURN,
                SELF,
                "証拠・アミュレット",
                WO,
                "【アクト】",
                "していた",
                IF,
            ],
            Cond::ActedAmuletThisTurn(Tribes::CLUE),
        ),
        // アクトしたアミュレットのタイプを絞らない条件。
        (
            &[THIS_TURN, SELF, AMULET, WO, "【アクト】", "していた", IF],
            Cond::ActedAmuletThisTurn(Tribes::NONE),
        ),
        // これの攻撃力と体力の比較（(card:11024110)）。2文目は「これの」が無い。
        (
            &[THIS_OF, ATTACK, GA, LIFE, "より", "小さい", IF],
            Cond::ThisAtkLessThanLife,
        ),
        // 「スペルを選んだなら、」：能力が捨てたカードがスペル。
        // 「選んだ」は能力がすでにした選択。
        (
            &["スペル", WO, "選んだ", IF],
            Cond::DiscardedKind(CardKind::Spell),
        ),
        // 「これに【融合】していたなら、…」：少なくとも1つの素材が融合されている。
        (
            &["これに", "【融合】", "していた", IF],
            Cond::FusedKindsAtLeast(1),
        ),
        (&["選んだ", IF], Cond::Chose(0)),
    ];
    for (phrase, cond) in PHRASES {
        if take_parts(&mut probe, phrase) {
            *cur = probe;
            return Some(cond.clone());
        }
    }
    if let Some(n) = take_num_before(&mut probe, "自分の最大PPが", "以上なら、") {
        *cur = probe;
        return Some(Cond::MaxPpAtLeast(n));
    }
    // 「自分と相手のPP最大値が10なら、」：両方のプレイヤーの最大PPがn以上（最大値は10で止まる）。
    if let Some(n) = take_num_before(&mut probe, "自分と相手のPP最大値が", "なら、") {
        *cur = probe;
        return Some(Cond::BothMaxPpAtLeast(n));
    }
    if let Some(n) = take_num_before(&mut probe, "自分のPP最大値が", "なら、") {
        *cur = probe;
        return Some(Cond::MaxPpAtLeast(n));
    }
    if let Some(n) = take_num_before(&mut probe, "自分のリーダーの体力が", "以下なら、")
    {
        *cur = probe;
        return Some(Cond::OwnLeaderLifeAtMost(i32::from(n)));
    }
    if let Some(n) = take_num_before(&mut probe, "自分の手札のスペルの枚数が", "以上なら、")
    {
        *cur = probe;
        return Some(Cond::HandSpellsAtLeast(n));
    }
    if let Some(n) = take_num_before(&mut probe, "自分の場のカードの枚数が", "以上なら、")
    {
        *cur = probe;
        return Some(Cond::OwnBoardAtLeast(n));
    }
    if let Some(n) = take_num_before(&mut probe, "自分の場のアミュレットの枚数が", "以上なら、")
    {
        *cur = probe;
        return Some(Cond::OwnAmuletsAtLeast(n));
    }
    // 「自分の手札の枚数が5以下なら、」：手札の枚数の条件は「n以上」だけを持つので、「n以下」は「n+1以上でない」にする（スクリプトも `Not(HandCountAtLeast(6))`）。
    if let Some(n) = take_num_before(&mut probe, "自分の手札の枚数が", "以下なら、") {
        let over = n.checked_add(1)?;
        *cur = probe;
        return Some(Cond::Not(Box::new(Cond::HandCountAtLeast(over))));
    }
    if let Some(n) = take_num_before(&mut probe, "自分の手札の枚数が", "以上なら、") {
        *cur = probe;
        return Some(Cond::HandCountAtLeast(n));
    }
    if let Some(n) = take_num_before(&mut probe, "自分の手札に", "枚以上同じコストがあるなら、")
    {
        *cur = probe;
        return Some(Cond::HandSameCostAtLeast(n));
    }
    if let Some(n) = take_num_before(
        &mut probe,
        &[OWN, INTO_FIELD, ORIGINAL_COST].concat(),
        "以上のフォロワーがあるなら、",
    ) {
        *cur = probe;
        return Some(Cond::OwnFollowerOriginalCostAtLeast(n));
    }
    if let Some(n) = take_num_before(&mut probe, "場に他の元のコスト", "のカードがあるなら、")
    {
        *cur = probe;
        return Some(Cond::OtherCardOfOriginalCostOnBoard(n));
    }
    // 「自分の場の（他の）元のコストnのカードの枚数がm以上なら」：フォロワーとアミュレットを数える（(card:11011110) ほか）。
    {
        let mut c = probe;
        let other = c.eat("自分の場の他の");
        if (other || c.eat("自分の場の"))
            && c.eat("元のコスト")
            && let Some(cost) = c.take_u8()
            && c.eat("のカードの枚数が")
            && let Some(count) = c.take_u8()
            && c.eat("以上なら、")
        {
            *cur = c;
            return Some(Cond::OwnCardsOfOriginalCostAtLeast { cost, count, other });
        }
    }
    let mut evolved_count = probe;
    if take_parts(
        &mut evolved_count,
        &[THIS_BATTLE, OWN, FOLLOWER, GA, "進化した回数が"],
    ) && let Some(n) = evolved_count.take_u8()
        && evolved_count.eat("以上なら、")
    {
        *cur = evolved_count;
        return Some(Cond::BattleEvolvesAtLeast(u16::from(n)));
    }
    let mut played = probe;
    if take_parts(
        &mut played,
        &[THIS_BATTLE, SELF, PLAYS, CARD, NO, "元のコストに"],
    ) && let Some(low) = played.take_u8()
        && played.eat("～")
        && let Some(high) = played.take_u8()
        && played.eat("すべてが含まれているなら、")
        && low <= high
        && high < 16
    {
        *cur = played;
        let bits = (low..=high).fold(0u16, |bits, n| bits | (1 << n));
        return Some(Cond::PlayedOriginalCostsInclude(bits));
    }
    if let Some(n) = take_num_before(&mut probe, "Xが", "以上なら、") {
        *cur = probe;
        return Some(Cond::SpellboostsAtLeast(n));
    }
    if let Some(n) = take_num_before(&mut probe, "これのコストが", "でないなら、") {
        *cur = probe;
        return Some(Cond::Not(Box::new(Cond::ThisCostIs(n))));
    }
    if let Some(n) = take_num_before(&mut probe, "これのコストが", "なら、") {
        *cur = probe;
        return Some(Cond::ThisCostIs(n));
    }
    if let Some(n) = take_num_before(&mut probe, "これの体力が", "以下なら、") {
        *cur = probe;
        return Some(Cond::ThisLifeAtMost(i32::from(n)));
    }
    if let Some(n) = take_num_before(
        &mut probe,
        "自分の場に元のコスト",
        "以上のカードがあるなら、",
    ) {
        *cur = probe;
        return Some(Cond::OwnCardOriginalCostAtLeast(n));
    }
    // 「これに【融合】した種類が2なら、」：この融合で素材にした名前の種類（(card:90073110)）。
    if let Some(n) = take_num_before(&mut probe, "これに【融合】した種類が", "なら、")
    {
        *cur = probe;
        return Some(Cond::FusedKindsAtLeast(n));
    }
    let mut artifact = probe;
    if take_parts(
        &mut artifact,
        &[
            THIS_BATTLE,
            ENTERS_FIELD,
            OWN,
            "アーティファクト・フォロワーの",
            KINDS,
            GA,
        ],
    ) && let Some(n) = artifact.take_u8()
        && artifact.eat("以上なら、")
    {
        *cur = artifact;
        return Some(Cond::ArtifactKindsAtLeast(n));
    }
    let mut hand_top = probe;
    if take_parts(&mut hand_top, &[OWN, HAND_OF, "元のコストの", "大きい順に"])
        && let Some(n) = hand_top.take_u8()
        && take_parts(
            &mut hand_top,
            &["枚の合計が", ENEMY, HAND_OF, "元のコストの", "大きい順に"],
        )
        // 2つ目のnは文面の同じ回数。
        && hand_top.take_u8() == Some(n)
        && hand_top.eat("枚の合計より大きいなら、")
    {
        *cur = hand_top;
        return Some(Cond::HandTopOriginalCostsExceed(n));
    }
    None
}

/// 「5なら、」「20以上なら、」「15以下なら、」：
/// 直前の条件の数を繰り返すだけの条件の節で、主語は文面が省く（「これのコストが7なら、…。5なら、…。」はこのカードのコスト、「Xが10以上なら、…。20以上なら、…。」はスペルブーストの回数）。
/// 述語は同じ能力の前の条件から取る。数の形がその述語に合わない節は読まない。
pub(in crate::parse) fn take_elided_cond_prefix(cur: &mut Cur<'_>, prev: &Cond) -> Option<Cond> {
    let mut probe = *cur;
    let n = probe.take_u8()?;
    let cond = if probe.eat("以上なら、") {
        cond_with_at_least(prev, n)
    } else if probe.eat("以下なら、") {
        cond_with_at_most(prev, n)
    } else if probe.eat("なら、") {
        cond_with_exact(prev, n)
    } else {
        None
    }?;
    *cur = probe;
    Some(cond)
}

/// `cond` と同じ述語で「n以上」（「…が5以上なら、」）。
fn cond_with_at_least(cond: &Cond, n: u8) -> Option<Cond> {
    // 「…が5以下なら、…。6以上なら、…。」：直前の条件が否定でも、述語は同じ（「6以上」は「5以下でない」の境界）。否定は数え直す数に掛からない。
    if let Cond::Not(inner) = cond {
        return cond_with_at_least(inner, n);
    }
    Some(match cond {
        Cond::Enhanced(_) => Cond::Enhanced(n),
        Cond::MaxPpAtLeast(_) => Cond::MaxPpAtLeast(n),
        Cond::HandSpellsAtLeast(_) => Cond::HandSpellsAtLeast(n),
        Cond::OwnBoardAtLeast(_) => Cond::OwnBoardAtLeast(n),
        Cond::OwnAmuletsAtLeast(_) => Cond::OwnAmuletsAtLeast(n),
        Cond::OwnFollowerOriginalCostAtLeast(_) => Cond::OwnFollowerOriginalCostAtLeast(n),
        Cond::OwnCardOriginalCostAtLeast(_) => Cond::OwnCardOriginalCostAtLeast(n),
        Cond::ArtifactKindsAtLeast(_) => Cond::ArtifactKindsAtLeast(n),
        Cond::ComboAtLeast(_) => Cond::ComboAtLeast(n),
        Cond::RallyAtLeast(_) => Cond::RallyAtLeast(n),
        Cond::GaugeAtLeast(_) => Cond::GaugeAtLeast(n),
        Cond::SpellboostsAtLeast(_) => Cond::SpellboostsAtLeast(n),
        Cond::FusedCostAtLeast(_) => Cond::FusedCostAtLeast(n),
        Cond::FusedKindsAtLeast(_) => Cond::FusedKindsAtLeast(n),
        Cond::HandCountAtLeast(_) => Cond::HandCountAtLeast(n),
        Cond::HandSameCostAtLeast(_) => Cond::HandSameCostAtLeast(n),
        Cond::BothMaxPpAtLeast(_) => Cond::BothMaxPpAtLeast(n),
        Cond::EnteredThisBattleNamedAtLeast(id, _) => Cond::EnteredThisBattleNamedAtLeast(*id, n),
        _ => return None,
    })
}

/// `cond` と同じ述語で「n以下」（「…が3以下なら、」）。
fn cond_with_at_most(cond: &Cond, n: u8) -> Option<Cond> {
    Some(match cond {
        Cond::ThisLifeAtMost(_) => Cond::ThisLifeAtMost(i32::from(n)),
        Cond::OwnLeaderLifeAtMost(_) => Cond::OwnLeaderLifeAtMost(i32::from(n)),
        _ => return None,
    })
}

/// `cond` と同じ述語で「nなら、」（ちょうどの数：「これのコストが7なら」）。
fn cond_with_exact(cond: &Cond, n: u8) -> Option<Cond> {
    Some(match cond {
        Cond::ThisCostIs(_) => Cond::ThisCostIs(n),
        Cond::SubjectOriginalCostIs(_) => Cond::SubjectOriginalCostIs(n),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use cardsim_core::effect::Event;
    use cardsim_core::{Actor, TurnSide, Watch, Zone};
    use std::collections::HashMap;

    #[test]
    fn the_this_conditions_and_the_hand_followers_of_a_class() {
        // 「これの体力が5以下なら」「これのコストが7でないなら」。
        let names = Names {
            classes: vec![("ビショップ".to_string(), Class::Haven)],
            ..Default::default()
        };
        let hand_buff = abilities(
            "自分のターン終了時、これの体力が5以下なら、自分の手札のビショップ・フォロワーすべては+3/+2する。",
            &names,
            CardKind::Follower,
        );
        assert_eq!(hand_buff.len(), 1);
        assert_eq!(
            hand_buff[0].trigger,
            Trigger::On(
                Watch::on(Event::TurnEnd(TurnSide::Own))
                    .by(Actor::Nobody)
                    .at(Zone::FIELD)
            )
        );
        assert_eq!(
            hand_buff[0].effect,
            Effect::If(
                Cond::ThisLifeAtMost(5),
                Box::new(Effect::Buff(
                    Target::AllyHandCardsMatching(CardFilter {
                        kind: Some(CardKind::Follower),
                        class: Some(Class::Haven),
                        ..CardFilter::ANY
                    }),
                    3,
                    2,
                )),
            )
        );
        let cost_guard = abilities(
            "【ファンファーレ】これのコストが7でないなら、自分のリーダーを2回復。",
            &Names::default(),
            CardKind::Follower,
        );
        assert_eq!(
            cost_guard[0].effect,
            Effect::If(
                Cond::Not(Box::new(Cond::ThisCostIs(7))),
                Box::new(Effect::Heal(Target::OwnLeader, 2.into())),
            )
        );
    }

    #[test]
    fn the_elided_attack_life_comparison_continues_the_same_subject() {
        // 「これの攻撃力が体力より小さいなら、…。攻撃力が体力より大きいなら、…。」：2つ目の条件は1つ目と同じ主語（これ）の比較。
        let effect = sentence(
            &format!(
                "これのコピー2枚を自分の場に出す。{}それは【必殺】を持つ。{}それは【守護】を持つ。",
                this_attack_less_than_life(),
                attack_greater_than_life()
            ),
            &Names::default(),
            CardKind::Follower,
        );
        assert_eq!(
            effect,
            Effect::Seq(vec![
                Effect::CopyToBoard(Target::This, Value::Const(2)),
                Effect::If(
                    Cond::ThisAtkLessThanLife,
                    Box::new(Effect::Grant(Target::Summoned, Keywords::BANE.into())),
                ),
                Effect::If(
                    Cond::ThisAtkGreaterThanLife,
                    Box::new(Effect::Grant(Target::Summoned, Keywords::WARD.into())),
                ),
            ])
        );
        // 直前の条件がこれの値の比較でなければ、「これの」の無い比較は読まない。
        unread(
            &format!(
                "{}自分のリーダーを1回復。{}自分のリーダーを2回復。",
                evolved_condition(),
                attack_greater_than_life()
            ),
            &Names::default(),
            CardKind::Follower,
        );
    }

    #[test]
    fn a_condition_that_only_repeats_its_number() {
        // 「これのコストが7なら、…。5なら、…。」：2つ目の節は1つ目の主語を新しい数で繰り返す（「Xが10以上なら、…。20以上なら、…。」も同じ）。
        let names = Names::default();
        let effect = sentence(
            "これのコストが7なら、自分のリーダーを1回復。5なら、自分のリーダーを2回復。",
            &names,
            CardKind::Spell,
        );
        assert_eq!(
            effect,
            Effect::Seq(vec![
                Effect::If(
                    Cond::ThisCostIs(7),
                    Box::new(Effect::Heal(Target::OwnLeader, Value::Const(1)))
                ),
                Effect::If(
                    Cond::ThisCostIs(5),
                    Box::new(Effect::Heal(Target::OwnLeader, Value::Const(2)))
                ),
            ])
        );
        // 前の述語に合わない数は条件ではない。
        let ctx = Ctx::new(&names, CardKind::Spell);
        let mut cur = Cur::new("5なら、自分のリーダーを1回復。");
        let mut body = Body::new(Vars::default());
        assert!(parse_body(&mut cur, &ctx, &mut body).is_err());
    }

    #[test]
    fn a_hand_size_at_most_is_the_negation_of_at_least() {
        // 手札の枚数の上限の条件と下限の条件は2つの独立した条件で、どちらも押した時点で決まる。
        // 2つ目は述語を前の条件から借り、否定は数え直す数に掛からない（`Not(HandCountAtLeast(4))` の次の「4以上」は `HandCountAtLeast(4)`）。
        let abilities = abilities(
            "自分のターン終了時、自分の手札の枚数が3以下なら、自分のデッキから9枚を引く。4以上なら、自分のリーダーを2回復。",
            &Names::default(),
            CardKind::Crest,
        );
        assert_eq!(abilities.len(), 1);
        assert_eq!(
            abilities[0].effect,
            Effect::Seq(vec![
                Effect::If(
                    Cond::Not(Box::new(Cond::HandCountAtLeast(4))),
                    Box::new(Effect::Draw(Value::Const(9))),
                ),
                Effect::If(
                    Cond::HandCountAtLeast(4),
                    Box::new(Effect::Heal(Target::OwnLeader, Value::Const(2))),
                ),
            ])
        );
    }

    /// 「これの攻撃力が体力より小さいなら、」。
    fn this_attack_less_than_life() -> String {
        [THIS_OF, ATTACK, GA, LIFE, "より", "小さい", IF].concat()
    }

    /// 「攻撃力が体力より大きいなら、」。
    fn attack_greater_than_life() -> String {
        [ATTACK, GA, LIFE, "より", "大きい", IF].concat()
    }

    #[test]
    fn the_other_card_of_an_original_cost_is_a_condition() {
        let names = Names {
            cards: HashMap::from([("試験用のα".to_string(), CardId::new(5550021))]),
            ..Default::default()
        };
        // 場に他のカードがある条件。
        assert_eq!(
            abilities(
                &[
                    "【ファンファーレ】",
                    INTO_FIELD,
                    OTHER,
                    ORIGINAL_COST,
                    "1",
                    "のカードがあるなら、",
                    "これは+1/+1する。",
                ]
                .concat(),
                &names,
                CardKind::Follower,
            )[0]
            .effect,
            Effect::If(
                Cond::OtherCardOfOriginalCostOnBoard(1),
                Box::new(Effect::Buff(Target::This, 1, 1))
            )
        );
        assert!(
            abilities(
                &[
                    "【ファンファーレ】",
                    INTO_FIELD,
                    OTHER,
                    ORIGINAL_COST,
                    "1",
                    "のカードがないなら、",
                    "これは+1/+1する。",
                ]
                .concat(),
                &names,
                CardKind::Follower,
            )
            .is_empty()
        );
    }
}
