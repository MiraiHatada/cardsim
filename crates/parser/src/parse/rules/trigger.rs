//! トリガーの文。

use super::readers::take_cost_list;
use crate::parse::cursor::Cur;
use crate::parse::noun::take_num_before;
use crate::parse::parts::{
    AMULET, ATTACKING_WHEN, ATTACKS, ATTACKS_WHEN, CARD, CLUE_AMULET, DE, DESTROYED, ENEMY,
    ENTERS_FIELD, FOLLOWER, FOLLOWER_ENTERS, FOLLOWER_SUPER_EVOLVES, GA, HAS_FOLLOWER_DESTROYED,
    HAS_FOLLOWER_ENTERS, IF, LEADER, NO, NOT_DESTROYED, ON_FIELD, OR, OTHER, OWN, PLAYS, SELF,
    TAKES_DAMAGE, THIS, THIS_OF, WHEN, WO, take_parts,
};
use crate::parse::{Cond, Ctx, Keywords, Tribes, Trigger, keyword_of};

pub(in crate::parse) fn take_trigger_sentence(
    cur: &mut Cur<'_>,
    in_hand: bool,
    ctx: &Ctx,
    conds: &mut Vec<Cond>,
) -> Option<Trigger> {
    let mut probe = *cur;
    // 「自分の『X』が場に出たとき、」：手札では名指しのカードを見張り、場では対象をXと名指ししたフォロワーの登場を見張る。
    if probe.eat("自分の『") {
        let rest = probe.rest();
        let end = rest.find('』')?;
        let name = &rest[..end];
        let id = *ctx.names.cards.get(name)?;
        let mut after = probe;
        after.eat(&rest[..end + '』'.len_utf8()]);
        if after.eat("が場に出たとき、") {
            *cur = after;
            if in_hand {
                return Some(Trigger::InHandAllyCardEnters(id));
            }
            conds.push(Cond::SubjectNamed(id));
            return Some(Trigger::AllyFollowerEnters(Tribes::NONE));
        }
        // 「自分の『X』が攻撃するとき、」：攻撃したのが名指しのカード（(card:10634112)）。
        if !in_hand && after.eat(ATTACKS_WHEN) {
            *cur = after;
            conds.push(Cond::SubjectNamed(id));
            return Some(Trigger::AllyFollowerAttacks(Tribes::NONE));
        }
        return None;
    }
    // 「『X』が破壊されたとき、」：どちらかの側でその名前のフォロワーが破壊されたとき[rule:transform.named-token-trigger]。
    let mut named_only = probe;
    if named_only.peek("『")
        && let Some(id) = ctx.names.take_card(&mut named_only)
        && named_only.eat("が破壊されたとき、")
    {
        *cur = named_only;
        return Some(Trigger::CardDestroyed(id));
    }
    // 「自分の（tribe）・フォロワーが…」.
    let mut own = probe;
    if own.eat("自分の") {
        let mut after = own;
        if let Some(tribe) = ctx.names.take_tribe(&mut after)
            && take_parts(&mut after, &[FOLLOWER, GA])
        {
            if take_parts(&mut after, &[ENTERS_FIELD, WHEN]) {
                *cur = after;
                return Some(Trigger::AllyFollowerEnters(tribe));
            }
            if after.eat(ATTACKING_WHEN) {
                *cur = after;
                return Some(Trigger::AllyFollowerAttacks(tribe));
            }
            if take_parts(&mut after, &[FOLLOWER, WO, ATTACKS, WHEN]) {
                *cur = after;
                return Some(Trigger::AllyFollowerAttacksFollower(tribe));
            }
        }
        if let Some(n) = take_num_before(&mut after, "元のコスト", "以上の")
            && after.eat(FOLLOWER_ENTERS)
        {
            *cur = after;
            return Some(if in_hand {
                Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(n)
            } else {
                Trigger::AllyFollowerEntersOriginalCostAtLeast(n)
            });
        }
        // 超進化後の自分のフォロワーがフォロワーを攻撃するとき：「超進化後」は状態で、出来事ではない（`Cond::SubjectSuperEvolved`）。
        let mut evolved = own;
        if take_parts(
            &mut evolved,
            &["超進化後の", FOLLOWER, GA, FOLLOWER, WO, ATTACKS, WHEN],
        ) {
            *cur = evolved;
            conds.push(Cond::SubjectSuperEvolved);
            return Some(Trigger::AllyFollowerAttacksFollower(Tribes::NONE));
        }
        // 「自分の元のコストnのフォロワーが場に出たとき、」: exactly cost n.
        let mut after = own;
        if let Some(n) = take_num_before(&mut after, "元のコスト", "の")
            && after.eat(FOLLOWER_ENTERS)
        {
            *cur = after;
            conds.push(Cond::SubjectOriginalCostIs(n));
            return Some(Trigger::AllyFollowerEnters(Tribes::NONE));
        }
    }
    // 自分が、並べたコストのどれかのカードを引いたとき：引いたカードのコストは主語の条件。
    let mut drew = probe;
    if !in_hand
        && drew.eat("自分がコスト")
        && let Some(bits) = take_cost_list(&mut drew)
        && drew.eat("のカードを引いたとき、")
    {
        *cur = drew;
        conds.push(Cond::SubjectCostIn(bits));
        return Some(Trigger::AllyDrew);
    }
    // 「自分が（tribe）・スペルをプレイしたとき、」.
    let mut played = probe;
    if played.eat("自分が") {
        let mut after = played;
        if let Some(tribe) = ctx.names.take_tribe(&mut after)
            && after.eat("スペルをプレイしたとき、")
        {
            *cur = after;
            return Some(Trigger::SpellPlayedOfTribe(tribe));
        }
    }
    // 「自分の他のフォロワーが場に出たとき、」：出たカードが見張る側自身になることはないので、「他の」は `AllyFollowerEnters` に何も足さない。
    let mut other = probe;
    if other.eat(OWN) && other.eat(OTHER) {
        if other.eat(FOLLOWER_ENTERS) {
            *cur = other;
            return Some(Trigger::AllyFollowerEnters(Tribes::NONE));
        }
        let mut after = other;
        if let Some(n) = take_num_before(&mut after, "元のコスト", "以上の")
            && after.eat(FOLLOWER_ENTERS)
        {
            *cur = after;
            return Some(Trigger::AllyFollowerEntersOriginalCostAtLeast(n));
        }
        // 「自分の他の（クラス）・フォロワーが場に出たとき、」：出たフォロワーのクラスはトリガーではなく主語の条件（`Cond::SubjectClass`）で読む（(card:10754110)）。
        let mut class = other;
        if let Some(c) = ctx.names.take_class(&mut class)
            && class.eat("・")
            && class.eat(FOLLOWER_ENTERS)
        {
            *cur = class;
            conds.push(Cond::SubjectClass(c));
            return Some(Trigger::AllyFollowerEnters(Tribes::NONE));
        }
        // 「自分の他のフォロワーが超進化したとき、」：超進化したのは他のフォロワー（(card:10252110)）。
        if other.eat(FOLLOWER_SUPER_EVOLVES) {
            *cur = other;
            return Some(Trigger::OtherAllyFollowerSuperEvolved);
        }
    }
    // 「自分の【…】を持つフォロワーが場に出たとき、」「自分の【…】を持つフォロワーが破壊されたとき、」。
    // フォロワーのキーワードは主語の条件（`Cond::SubjectHasKeyword`）で読む（(card:10264122)）。
    let mut keyword = probe;
    if keyword.eat("自分の")
        && keyword.peek("【")
        && let Some(token) = keyword.take_tag()
        && let Some(kw) = keyword_of(token)
    {
        let mut enters = keyword;
        if enters.eat(HAS_FOLLOWER_ENTERS) {
            *cur = enters;
            conds.push(Cond::SubjectHasKeyword(kw));
            return Some(Trigger::AllyFollowerEnters(Tribes::NONE));
        }
        if keyword.eat(HAS_FOLLOWER_DESTROYED) {
            *cur = keyword;
            return Some(Trigger::AllyFollowerDestroyedWithKeyword(kw));
        }
    }
    // 相手のキーワード持ちのフォロワーがリーダーを攻撃するとき。
    let mut enemy_keyword = probe;
    if enemy_keyword.eat("相手の")
        && enemy_keyword.peek("【")
        && let Some(token) = enemy_keyword.take_tag()
        && let Some(kw) = keyword_of(token)
        && take_parts(
            &mut enemy_keyword,
            &[WO, "持つ", FOLLOWER, GA, LEADER, WO, ATTACKS, WHEN],
        )
    {
        *cur = enemy_keyword;
        return Some(Trigger::EnemyFollowerAttacksLeaderWith(kw));
    }
    // 自分のフォロワーの【ファンファーレ】と【エンハンス】を封じる文：効果の無い文（スクリプトでは `Seq([])`）。
    let mut no_fanfare = probe;
    if take_parts(&mut no_fanfare, &[OWN, FOLLOWER, NO])
        && no_fanfare.take_tag() == Some("ファンファーレ")
        && no_fanfare.eat("や")
        && no_fanfare.take_tag() == Some("エンハンス")
        && no_fanfare.eat("は働かない。")
    {
        *cur = no_fanfare;
        return Some(Trigger::NoFollowerFanfare);
    }
    // 証拠・アミュレットを自分が【アクト】したとき：タイプを絞った手札の版だけがある。
    // 「手札で働く。」の印が無ければ場の版を作れないので、読まない（タイプを落として別のトリガーにしない）。
    let mut engaged_clue = probe;
    if take_parts(&mut engaged_clue, &[SELF, CLUE_AMULET, WO])
        && engaged_clue.take_tag() == Some("アクト")
        && engaged_clue.eat("したとき、")
    {
        if !in_hand {
            return None;
        }
        *cur = engaged_clue;
        return Some(Trigger::InHandAllyAmuletEngaged(Tribes::CLUE));
    }
    // トリガーの文は、主語（誰の・誰が）と出来事（何が起きたか）の部品に分けて持つ。
    const PHRASES: &[(&[&str], Trigger)] = &[
        (
            &[OWN, FOLLOWER, GA, TAKES_DAMAGE, NOT_DESTROYED, WHEN],
            Trigger::AllyFollowerSurvivedDamage,
        ),
        (
            &[OWN, FOLLOWER, GA, "場を離れた", WHEN],
            Trigger::AllyFollowerLeft,
        ),
        (
            &[ENEMY, FOLLOWER, NO, "体力", GA, ON_FIELD, "-された", WHEN],
            Trigger::EnemyFollowerLifeLowered,
        ),
        (&[OWN, "ターン終了時、"], Trigger::OwnTurnEnd),
        (&[ENEMY, "ターン終了時、"], Trigger::OpponentTurnEnd),
        (&[OWN, "ターン開始時、"], Trigger::OwnTurnStart),
        (&[THIS, "進化した", WHEN], Trigger::AnyEvolution),
        (&[THIS, ENTERS_FIELD, WHEN], Trigger::ThisEnters),
        // 「これが場で消滅したとき、」：消滅で場を離れたときだけ働く[rule:leave.banished-trigger]。
        (
            &[THIS, ON_FIELD, "消滅した", WHEN],
            Trigger::BanishedFromField,
        ),
        // 「自分のカードが場で消滅したとき、」「相手のフォロワーが場で消滅したとき、」：
        // 場で消滅したことを見張る能力（(card:11052110)・(card:11064120)）[rule:leave.banished-watchers]。
        (
            &[OWN, CARD, GA, ON_FIELD, "消滅した", WHEN],
            Trigger::AllyCardBanishedFromField,
        ),
        (
            &[ENEMY, FOLLOWER, GA, ON_FIELD, "消滅した", WHEN],
            Trigger::EnemyFollowerBanishedFromField,
        ),
        (
            &[THIS, TAKES_DAMAGE, NOT_DESTROYED, WHEN],
            Trigger::SurvivedDamage,
        ),
        (&[THIS, "捨てられた", WHEN], Trigger::Discarded),
        (
            &[OWN, LEADER, GA, "回復した", WHEN],
            Trigger::OwnLeaderHealed,
        ),
        (&[SELF, "スペル", WO, PLAYS, WHEN], Trigger::SpellPlayed),
        (&[SELF, CARD, WO, "引いた", WHEN], Trigger::AllyDrew),
        (
            &[SELF, CARD, WO, "【エンハンス】", DE, PLAYS, WHEN],
            Trigger::EnhancedPlay,
        ),
        (
            &[SELF, "【モード】", WO, "選んだ", WHEN],
            Trigger::SpellPlayed,
        ),
        (
            &[OWN, AMULET, GA, DESTROYED, WHEN],
            Trigger::AllyAmuletDestroyed,
        ),
        (
            &[SELF, AMULET, WO, "【アクト】", "した", WHEN],
            Trigger::AllyAmuletEngaged,
        ),
        (
            &[OWN, FOLLOWER, GA, "超進化した", WHEN],
            Trigger::InHandAllySuperEvolved,
        ),
        (
            &[OWN, FOLLOWER, GA, "進化した", WHEN],
            Trigger::AllyFollowerEvolved,
        ),
        (
            &[OWN, FOLLOWER, GA, ENTERS_FIELD, WHEN],
            Trigger::AllyFollowerEnters(Tribes::NONE),
        ),
        (
            &[OWN, FOLLOWER, GA, FOLLOWER, WO, ATTACKS, WHEN],
            Trigger::AllyFollowerAttacksFollower(Tribes::NONE),
        ),
        (
            &[OWN, FOLLOWER, GA, ATTACKS, WHEN],
            Trigger::AllyFollowerAttacks(Tribes::NONE),
        ),
        (
            &[ENEMY, FOLLOWER, GA, ENTERS_FIELD, WHEN],
            Trigger::EnemyFollowerEnters,
        ),
        (
            &[ENEMY, FOLLOWER, GA, LEADER, WO, ATTACKS, WHEN],
            Trigger::EnemyFollowerAttacksLeaderWith(Keywords::STORM),
        ),
        (&[SELF, CARD, WO, PLAYS, WHEN], Trigger::InHandCardPlayed),
        (
            &[SELF, FOLLOWER, WO, PLAYS, WHEN],
            Trigger::AllyFollowerPlayed,
        ),
        (&["これを", "引いた", WHEN], Trigger::Drawn),
        // 「自分が【融合】したとき」。操作者のクレストと場のカードが、手札のカードへの融合を見張る（`Trigger::AllyFused`）。
        (&[SELF, "【融合】", "した", WHEN], Trigger::AllyFused),
        // 「自分がアミュレットを【融合】したとき」：素材にアミュレットがあるときだけ（`Trigger::AllyFusedAmulet`）。
        (
            &[SELF, AMULET, WO, "【融合】", "した", WHEN],
            Trigger::AllyFusedAmulet,
        ),
        (
            &[THIS_OF, "攻撃力", OR, "体力", GA, ON_FIELD, "+された", WHEN],
            Trigger::StatRaised,
        ),
        (
            &[SELF, "【土の秘術】", "した", WHEN],
            Trigger::InHandEarthRite,
        ),
        // コストが変化したフォロワーのプレイ（(card:10332210)）と、財宝・カードのプレイまたは【融合】（(card:10323110)）。
        (
            &[SELF, "コストが変化している", FOLLOWER, WO, PLAYS, WHEN],
            Trigger::AllyFollowerPlayedCostChanged,
        ),
        (
            &[
                SELF,
                "財宝・カード",
                WO,
                PLAYS,
                WHEN,
                "または、",
                SELF,
                "財宝・カード",
                WO,
                "【融合】",
                "した",
                WHEN,
            ],
            Trigger::LootPlayedOrFused,
        ),
        (
            &[THIS, "【直接召喚】", "された", WHEN],
            Trigger::DirectSummoned,
        ),
        (&["これを", "持った", WHEN], Trigger::CrestGained),
        // 「元のコストX」のXは次の定義の文で、同じカードを出したことを言う。
        (
            &[
                SELF,
                OTHER,
                CARD,
                WO,
                PLAYS,
                WHEN,
                "場に",
                "それ以外の",
                "元のコストXの",
                CARD,
                GA,
                "ある",
                IF,
            ],
            Trigger::AllyCardPlayedSameCostOnBoard,
        ),
    ];
    for (phrase, trigger) in PHRASES {
        if take_parts(&mut probe, phrase) {
            let trigger = if in_hand {
                match trigger {
                    Trigger::OwnTurnEnd => Trigger::InHandOwnTurnEnd,
                    Trigger::AllyFollowerEvolved => Trigger::InHandAllyEvolved,
                    Trigger::AllyAmuletEngaged => Trigger::InHandAllyAmuletEngaged(Tribes::NONE),
                    other => *other,
                }
            } else {
                *trigger
            };
            *cur = probe;
            return Some(trigger);
        }
    }
    // 手札の「自分のフォロワーが進化したとき、」には独自のトリガーがある。
    if in_hand && probe.eat("自分のフォロワーが進化したとき、") {
        *cur = probe;
        return Some(Trigger::InHandAllyEvolved);
    }
    // 手札で働くトリガーのうち、相手のフォロワーが超進化したときと、自分の元のコストnのフォロワーが超進化したとき。
    // 2つ目の条件は進化したフォロワーの元のコストで判定する（`Cond::SubjectOriginalCostIs`）。「場に出たとき」の形と同じ。
    if in_hand {
        if probe.eat("相手のフォロワーが超進化したとき、") {
            *cur = probe;
            return Some(Trigger::InHandEnemySuperEvolved);
        }
        let mut after = probe;
        if let Some(n) = take_num_before(&mut after, "自分の元のコスト", "の")
            && after.eat("フォロワーが超進化したとき、")
        {
            *cur = after;
            conds.push(Cond::SubjectOriginalCostIs(n));
            return Some(Trigger::InHandAllySuperEvolved);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;

    #[test]
    fn the_survived_damage_and_discard_triggers_are_read() {
        // ダメージを受けて破壊されなかったときと、捨てられたときのトリガー。
        let trigger = [THIS, TAKES_DAMAGE, NOT_DESTROYED, WHEN].concat();
        let text = format!("{trigger}自分のターンなら、相手のリーダーに3ダメージ。");
        let survived = abilities(&text, &Names::default(), CardKind::Follower);
        assert_eq!(survived.len(), 1);
        assert_eq!(survived[0].trigger, Trigger::SurvivedDamage);
        assert_eq!(
            survived[0].effect,
            Effect::If(
                Cond::OwnTurn,
                Box::new(Effect::Damage(Target::EnemyLeader, 3.into())),
            )
        );
        let names = Names {
            cards: HashMap::from([("試験用のカード".to_string(), CardId::new(5550002))]),
            ..Default::default()
        };
        let abilities = abilities(
            "これが捨てられたとき、『試験用のカード』1枚を自分の場に出す。",
            &names,
            CardKind::Follower,
        );
        assert_eq!(abilities.len(), 1);
        assert_eq!(abilities[0].trigger, Trigger::Discarded);
        assert_eq!(
            abilities[0].effect,
            Effect::Summon(CardId::new(5550002), 1.into())
        );
    }

    #[test]
    fn the_other_enters_and_keyword_destroyed_triggers_are_read() {
        // 「他の」の付いた、場に出たときのトリガー。「他の」は `AllyFollowerEnters` に何も足さない。
        let text = [OWN, OTHER, FOLLOWER_ENTERS, "それは【突進】を持つ。"].concat();
        let other = abilities(&text, &Names::default(), CardKind::Follower);
        assert_eq!(other[0].trigger, Trigger::AllyFollowerEnters(Tribes::NONE));
        assert_eq!(
            other[0].effect,
            Effect::Grant(Target::Entering, Keywords::RUSH)
        );
        // 【守護】を持つ自分のフォロワーが破壊されたときのトリガー。
        let text = [OWN, "【守護】", HAS_FOLLOWER_DESTROYED, "これは+3/+2する。"].concat();
        let keyword = abilities(&text, &Names::default(), CardKind::Follower);
        assert_eq!(
            keyword[0].trigger,
            Trigger::AllyFollowerDestroyedWithKeyword(Keywords::WARD)
        );
        // 【ファンファーレ】とエンハンスを働かなくする文は、効果の無いトリガー能力になる。
        let text = [
            OWN,
            FOLLOWER,
            NO,
            "【ファンファーレ】",
            "や",
            "【エンハンス】",
            "は働かない。",
        ]
        .concat();
        let no_fanfare = abilities(&text, &Names::default(), CardKind::Crest);
        assert_eq!(no_fanfare[0].trigger, Trigger::NoFollowerFanfare);
        assert_eq!(no_fanfare[0].effect, Effect::Seq(Vec::new()));
    }

    #[test]
    fn a_trigger_needs_the_whole_enters_field_phrase() {
        // 「場に出た」の後に「とき、」が続かなければ、読みかけの位置から「攻撃するとき、」を読まない
        // （タイプ付きフォロワーの「場に出たとき、」は1つの句として読む）。
        let names = Names {
            tribes: vec![("試験用のタイプ".to_string(), Tribes::PUPPETRY)],
            ..Default::default()
        };
        assert!(
            abilities(
                &[
                    OWN,
                    "試験用のタイプ",
                    "・",
                    FOLLOWER,
                    GA,
                    "場に出た",
                    "攻撃するとき、",
                    "それは【必殺】を持つ。",
                ]
                .concat(),
                &names,
                CardKind::Follower,
            )
            .is_empty()
        );
    }

    #[test]
    fn the_class_keyword_and_named_card_triggers_are_read() {
        let names = Names {
            cards: HashMap::from([("試験用の指輪".to_string(), CardId::new(5550001))]),
            classes: vec![("ビショップ".to_string(), Class::Haven)],
            ..Default::default()
        };
        // クラスの付いたフォロワーが場に出たときのトリガーは、クラスを主語の条件にする。
        let text = [
            OWN,
            OTHER,
            "ビショップ",
            "・",
            FOLLOWER_ENTERS,
            "それは【突進】を持つ。",
        ]
        .concat();
        let card = abilities(&text, &names, CardKind::Follower);
        assert_eq!(card.len(), 1, "{card:?}");
        assert_eq!(card[0].trigger, Trigger::AllyFollowerEnters(Tribes::NONE));
        assert_eq!(
            card[0].effect,
            Effect::If(
                Cond::SubjectClass(Class::Haven),
                Box::new(Effect::Grant(Target::Entering, Keywords::RUSH)),
            )
        );
        // キーワードはトリガーで絞らず、出たカードを判定する条件にする。
        let text = [OWN, "【守護】", HAS_FOLLOWER_ENTERS, "それは+3/+2する。"].concat();
        let card = abilities(&text, &names, CardKind::Follower);
        assert_eq!(
            card[0].effect,
            Effect::If(
                Cond::SubjectHasKeyword(Keywords::WARD),
                Box::new(Effect::Buff(Target::Entering, 3, 2)),
            )
        );
        // 「自分の他のフォロワーが超進化したとき」：超進化したのは他のフォロワー。
        // 「それとこれは」は文面の順に2段（`BuffX` ではない）。
        let text = [
            OWN,
            OTHER,
            FOLLOWER_SUPER_EVOLVES,
            "それとこれは+3/+1する。",
        ]
        .concat();
        let card = abilities(&text, &names, CardKind::Follower);
        assert_eq!(card[0].trigger, Trigger::OtherAllyFollowerSuperEvolved);
        assert_eq!(
            card[0].effect,
            Effect::Seq(vec![
                Effect::Buff(Target::Entering, 3, 1),
                Effect::Buff(Target::This, 3, 1),
            ])
        );
        // 「自分の『X』が攻撃するとき」：攻撃したのが名指しのカード。
        let text = [OWN, "『試験用の指輪』", ATTACKS_WHEN, "それは+2/+1する。"].concat();
        let card = abilities(&text, &names, CardKind::Follower);
        assert_eq!(card[0].trigger, Trigger::AllyFollowerAttacks(Tribes::NONE));
        assert_eq!(
            card[0].effect,
            Effect::If(
                Cond::SubjectNamed(CardId::new(5550001)),
                Box::new(Effect::Buff(Target::Entering, 2, 1)),
            )
        );
        // 似ているがクラスの指定が無い形にはクラス条件を足さない。
        let text = [OWN, OTHER, FOLLOWER_ENTERS, "それは【突進】を持つ。"].concat();
        let card = abilities(&text, &names, CardKind::Follower);
        assert_eq!(
            card[0].effect,
            Effect::Grant(Target::Entering, Keywords::RUSH)
        );
        // 似ているが、クラスの付いた「スペル」はこのトリガーの形ではない。
        assert!(
            abilities(
                &[
                    OWN,
                    OTHER,
                    "ビショップ",
                    "・",
                    "スペルが場に出たとき、",
                    "それは【必殺】を持つ。",
                ]
                .concat(),
                &names,
                CardKind::Follower,
            )
            .is_empty()
        );
        // 似ているが、キーワードを持つ「カード」はこのトリガーの形ではない。
        assert!(
            abilities(
                &[
                    OWN,
                    "【守護】",
                    HAS,
                    CARD,
                    "が場に出たとき、",
                    "それは+3/+2する。"
                ]
                .concat(),
                &names,
                CardKind::Follower,
            )
            .is_empty()
        );
        // 似ているが、枚数を指定した対象（ランダムでもすべてでもない）と「これは」の組は読まない。
        unread(
            &[OWN, FIELD_OF, FOLLOWER, "3枚", "とこれは+2/+1する。"].concat(),
            &names,
            CardKind::Follower,
        );
    }

    #[test]
    fn the_evidence_act_trigger_is_built_from_the_hand_marker() {
        // 「手札で働く。」の印があるときだけ、タイプを絞った手札の版を作る。
        let names = Names::default();
        let trigger = [
            SELF,
            CLUE_AMULET,
            WO,
            "【アクト】",
            "したとき、",
            THIS_OF,
            ATTACK,
            "と",
            LIFE,
            WO,
            "入れ替える。",
        ]
        .concat();
        let text = format!("{IN_HAND}{trigger}");
        let card = abilities(&text, &names, CardKind::Follower);
        assert_eq!(
            card[0].trigger,
            Trigger::InHandAllyAmuletEngaged(Tribes::CLUE)
        );
        // 印が無ければ、タイプを絞らない場の版しか無い。タイプを落として読まない。
        assert!(
            abilities(
                &[
                    SELF,
                    CLUE_AMULET,
                    WO,
                    "【アクト】",
                    "したとき、",
                    THIS_OF,
                    ATTACK,
                    "と",
                    LIFE,
                    WO,
                    "入れ替える。",
                ]
                .concat(),
                &names,
                CardKind::Follower,
            )
            .is_empty()
        );
        // タイプを絞らない文は、印があれば手札の版、無ければ場の版。
        let trigger = [
            SELF,
            AMULET,
            WO,
            "【アクト】",
            "した",
            WHEN,
            THIS_OF,
            ATTACK,
            "と",
            LIFE,
            WO,
            "入れ替える。",
        ]
        .concat();
        let text = format!("{IN_HAND}{trigger}");
        let card = abilities(&text, &names, CardKind::Follower);
        assert_eq!(
            card[0].trigger,
            Trigger::InHandAllyAmuletEngaged(Tribes::NONE)
        );
        let trigger = [
            SELF,
            AMULET,
            WO,
            "【アクト】",
            "した",
            WHEN,
            THIS_OF,
            ATTACK,
            "と",
            LIFE,
            WO,
            "入れ替える。",
        ]
        .concat();
        let card = abilities(&trigger, &names, CardKind::Follower);
        assert_eq!(card[0].trigger, Trigger::AllyAmuletEngaged);
    }

    #[test]
    fn the_ally_fused_trigger_is_read() {
        // 「自分が【融合】したとき、」.
        let fused = abilities(
            "自分が【融合】したとき、相手のリーダーに3ダメージ。",
            &Names::default(),
            CardKind::Amulet,
        );
        assert_eq!(fused[0].trigger, Trigger::AllyFused);
    }

    #[test]
    fn the_deck_and_direct_summon_triggers_are_read() {
        let names = Names {
            cards: HashMap::from([("試験用のα".to_string(), CardId::new(5550021))]),
            ..Default::default()
        };
        // デッキで働く能力はターンの区切りのトリガーだけ。
        let text = [
            "デッキで働く。",
            "自分のターン開始時、",
            THIS_BATTLE,
            OWN,
            FOLLOWER,
            GA,
            "進化した回数が",
            "6",
            "以上なら、",
            "これを【直接召喚】する。",
        ]
        .concat();
        let card = abilities(&text, &names, CardKind::Follower);
        assert_eq!(card[0].trigger, Trigger::DeckOwnTurnStart);
        assert_eq!(
            card[0].effect,
            Effect::If(
                Cond::BattleEvolvesAtLeast(6),
                Box::new(Effect::DirectSummon)
            )
        );
        let text = [
            "デッキで働く。",
            "自分のターン終了時、",
            THIS_BATTLE,
            "自分がプレイしたカードの元のコストに",
            "1～8",
            "すべてが含まれているなら、",
            "これを【直接召喚】する。",
        ]
        .concat();
        let card = abilities(&text, &names, CardKind::Follower);
        assert_eq!(card[0].trigger, Trigger::DeckOwnTurnEnd);
        assert_eq!(
            card[0].effect,
            Effect::If(
                Cond::PlayedOriginalCostsInclude(0b1_1111_1110),
                Box::new(Effect::DirectSummon)
            )
        );
        assert!(
            abilities(
                "デッキで働く。これが進化したとき、これを【直接召喚】する。",
                &names,
                CardKind::Follower,
            )
            .is_empty()
        );
        assert_eq!(
            abilities(
                "これが【直接召喚】されたとき、これを手札に戻す。",
                &names,
                CardKind::Follower,
            )[0]
            .trigger,
            Trigger::DirectSummoned
        );
        assert_eq!(
            abilities(
                &[
                    "これを持ったとき、",
                    OWN,
                    DECK_OF,
                    DECK_BOTTOM,
                    REAPER_CARD,
                    WO,
                    WIN_CARD,
                    TO,
                    TRANSFORMS_TO,
                    "。",
                ]
                .concat(),
                &names,
                CardKind::Crest,
            )[0]
            .trigger,
            Trigger::CrestGained
        );
    }

    #[test]
    fn the_played_card_triggers_are_read() {
        let names = Names {
            cards: HashMap::from([("試験用のα".to_string(), CardId::new(5550021))]),
            ..Default::default()
        };
        // 引いたカードのコストは主語の条件。
        let text = format!(
            "{}{}",
            [
                SELF,
                "コスト",
                "1、3、5",
                "のカードを引いたとき、",
                OWN,
                "ターンなら、"
            ]
            .concat(),
            draw("1")
        );
        let card = abilities(&text, &names, CardKind::Crest);
        assert_eq!(card[0].trigger, Trigger::AllyDrew);
        assert!(
            format!("{:?}", card[0].effect)
                .contains(&format!("{:?}", Cond::SubjectCostIn(0b10_1010))),
            "{card:?}"
        );
        // プレイしたカードと同じ元のコストのカードの有無は、トリガーが表す。
        let text = format!(
            "{}{}{}。",
            same_cost_played(),
            "これのカウントを-1する。",
            X_PLAYED_COST
        );
        let card = abilities(&text, &names, CardKind::Amulet);
        assert_eq!(card[0].trigger, Trigger::AllyCardPlayedSameCostOnBoard);
        assert_eq!(card[0].effect, Effect::AddCountdown(Value::Const(-1)));
        // このXを条件で読む文と、定義の文の重なりは読まない。
        assert!(
            abilities(
                &format!(
                    "{}{}{}{}。",
                    same_cost_played(),
                    "Xが5以上なら、",
                    "これのカウントを-1する。",
                    X_PLAYED_COST
                ),
                &names,
                CardKind::Amulet,
            )
            .is_empty()
        );
        assert!(
            abilities(
                &format!(
                    "{}{}{}。{}。",
                    same_cost_played(),
                    "これのカウントを-1する。",
                    X_PLAYED_COST,
                    X_PLAYED_COST
                ),
                &names,
                CardKind::Amulet,
            )
            .is_empty()
        );
        assert!(
            abilities(
                &format!(
                    "{}{}{}{}。",
                    same_cost_played(),
                    [ENEMY, LEADER, TO].concat(),
                    "Xダメージ。",
                    X_PLAYED_COST
                ),
                &names,
                CardKind::Amulet,
            )
            .is_empty()
        );
        // 定義の文の無いトリガーと、別のトリガーの定義の文は読まない。
        assert!(
            abilities(
                &format!("{}これのカウントを-1する。", same_cost_played()),
                &names,
                CardKind::Amulet,
            )
            .is_empty()
        );
        assert!(
            abilities(
                &format!(
                    "{}{}{}。",
                    "自分のターン開始時、", "これのカウントを-1する。", X_PLAYED_COST
                ),
                &names,
                CardKind::Amulet,
            )
            .is_empty()
        );
        assert!(
            abilities(
                &format!("{}これのカウントを-1する。", same_cost_played_y()),
                &names,
                CardKind::Amulet,
            )
            .is_empty()
        );
    }

    /// 他のカードをプレイしたとき、場に同じ元のコストのカードがある条件。
    fn same_cost_played() -> String {
        [
            SELF,
            OTHER,
            CARD,
            WO,
            "プレイしたとき、",
            INTO_FIELD,
            "それ以外の",
            ORIGINAL_COST,
            "X",
            "のカードがあるなら、",
        ]
        .concat()
    }

    /// 同じ条件の、元のコストYの版。
    fn same_cost_played_y() -> String {
        [
            SELF,
            OTHER,
            CARD,
            WO,
            "プレイしたとき、",
            INTO_FIELD,
            "それ以外の",
            ORIGINAL_COST,
            "Y",
            "のカードがあるなら、",
        ]
        .concat()
    }
}
