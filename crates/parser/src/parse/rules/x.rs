//! X・Y・Zの値の定義（トリガーの「元のコストX」を含む）。

use super::fin;
use crate::parse::body::{Body, Vars};
use crate::parse::cursor::Cur;
use crate::parse::noun::take_num_before;
use crate::parse::parts::{
    COUNT, DESTROYED, ENEMY, ENTERS_FIELD, FIELD_OF, FOLLOWER, FROM, KINDS, LEADER, NO, OWN,
    SPLIT_FAITH_HEAD, SPLIT_FAITH_MID, SPLIT_FAITH_TAIL, THIS_BATTLE, THIS_TURN, WO, X_PLAYED_COST,
    starts_with_parts, take_parts,
};
use crate::parse::{CardKind, Ctx};
use cardsim_core::{CardFilter, Effect, SigilKind, Tribes, Value};

/// 「自分の手札の（クラス）・カードの枚数である」：手札のそのクラスのカードの `Value::HandCount`。
fn take_x_hand_class(cur: &mut Cur<'_>, ctx: &Ctx) -> Option<Value> {
    let mut probe = *cur;
    probe.eat("自分の手札の").then_some(())?;
    let class = ctx.names.take_class(&mut probe)?;
    probe.eat("・カードの枚数である").then_some(())?;
    *cur = probe;
    Some(Value::HandCount(CardFilter {
        class: Some(class),
        ..CardFilter::ANY
    }))
}

pub(super) fn rule_define_x(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    // 信仰値をX・Y・Zにランダムに分ける定義の文。
    // 値の定義は文の段ではないが、X・Y・Zは解決の始めに決まるので、分割を能力の先頭の1段にする（`Effect::SplitFaith`。スクリプトもそう書く）。
    let mut faith = *cur;
    if faith.eat(SPLIT_FAITH_HEAD) && take_parts(&mut faith, &[SPLIT_FAITH_MID, SPLIT_FAITH_TAIL]) {
        fin(&mut faith).then_some(())?;
        *cur = faith;
        body.vars.x = Some(Value::FaithSplit(0));
        body.vars.y = Some(Value::FaithSplit(1));
        body.vars.z = Some(Value::FaithSplit(2));
        body.steps.insert(0, Effect::SplitFaith);
        return Some(Effect::Seq(Vec::new()));
    }
    // 「X/Yはこれの攻撃力/体力である。」（(card:11023110)）：XとYを同じ文が定義する。
    let mut pair = *cur;
    if pair.eat("X/Yは") && pair.eat("これの攻撃力/体力である") {
        fin(&mut pair).then_some(())?;
        *cur = pair;
        body.vars.x = Some(Value::ThisAtk);
        body.vars.y = Some(Value::ThisLife);
        return Some(Effect::Seq(Vec::new()));
    }
    // 「X/Yは…元の攻撃力/体力の合計である。」：XとYを同じ文が定義する。
    let mut totalled = *cur;
    if totalled.eat("X/Yは")
        && let Some((atk, life)) = take_x_destroyed_tribe_totals(&mut totalled, ctx)
    {
        fin(&mut totalled).then_some(())?;
        *cur = totalled;
        body.vars.x = Some(atk);
        body.vars.y = Some(life);
        return Some(Effect::Seq(Vec::new()));
    }
    cur.eat("Xは").then_some(())?;
    if let Some(n) = cur.take_u8() {
        cur.eat("から始まる").then_some(())?;
        fin(cur).then_some(())?;
        body.vars.x_base = Some(n);
        return Some(Effect::Seq(Vec::new()));
    }
    let value = if cur.eat("これの攻撃力である") {
        Value::ThisAtk
    } else if cur.eat("これのコストである") {
        Value::ThisCost
    } else if cur.eat("自分の場のフォロワーの枚数である") {
        Value::AllyFollowerCount
    } else if cur.eat("場のフォロワーの枚数である") {
        Value::AllFollowerCount
    } else if cur.eat("自分の【コンボ】である") {
        Value::Combo
    } else if cur.eat("これで引いたカードのコストである") {
        Value::AddedCost
    } else if cur.eat("選んだフォロワーの攻撃力である") || cur.eat("選んだカードの攻撃力である")
    {
        Value::ChosenAttack(0)
    } else if take_parts(
        cur,
        &[
            THIS_BATTLE,
            ENTERS_FIELD,
            OWN,
            "アーティファクト・フォロワー",
            NO,
            KINDS,
            "である",
        ],
    ) {
        Value::ArtifactKinds
    } else if cur.eat("自分のクレストの数である") {
        Value::CrestCount
    } else if cur.eat("これでデッキに戻した枚数である") {
        Value::ReturnedCount
    } else if cur.eat("自分の場の他のフォロワーの枚数である") {
        Value::OtherAllyFollowerCount
    } else if cur.eat("自分の場の他のカードの枚数である") {
        // 「自分の場の他のカードの枚数である」（(card:10371110)）。
        Value::OtherAllyCardCount
    } else if take_parts(
        cur,
        &[
            OWN,
            FIELD_OF,
            "【守護】を持つ",
            FOLLOWER,
            NO,
            COUNT,
            "である",
        ],
    ) {
        Value::AllyWardFollowerCount
    } else if cur.eat("自分の場の土の印の数である") {
        Value::AllySigils(SigilKind::EarthSigil)
    } else if cur.eat("自分の場の証拠の数である") {
        Value::AllySigils(SigilKind::Clue)
    } else if cur.eat("これで破壊した枚数である") {
        Value::DestroyedCount
    } else if cur.eat("これに【融合】した種類である") {
        Value::FusedKinds
    } else if cur.eat("自分の手札のアミュレットの枚数である") {
        Value::HandAmuletCount
    } else if cur.eat("自分の手札の枚数である") {
        Value::HandCount(CardFilter::default())
    } else if cur.eat("選んだカードのコストである") {
        Value::DiscardedCost
    } else if cur.eat("選んだフォロワーの体力である") || cur.eat("選んだカードの体力である")
    {
        Value::ChosenLife(0)
    } else if cur.eat("これで回復した値である") {
        Value::LastHealed
    } else if cur.eat("これで捨てた枚数である") {
        Value::DiscardedCount
    } else if take_enemy_leader_missing_life(cur) {
        Value::EnemyLeaderMissingLife
    } else if let Some(n) = take_x_original_cost_followers(cur) {
        Value::AllyFollowersOfOriginalCostAtLeast(n)
    } else if take_enemy_minus_ally_followers(cur) {
        Value::EnemyMinusAllyFollowerCount
    } else if let Some(value) = take_x_hand_tribe(cur, ctx) {
        // 手札のタイプ付きフォロワーの枚数をXとする定義。
        value
    } else if let Some(value) = take_x_hand_class(cur, ctx) {
        value
    } else if cur.eat("これで消滅したカードの枚数である") {
        Value::DeckBanishedCount
    } else if cur.eat("このバトル中に場に出た自分の他の") {
        let id = ctx.names.take_card(cur)?;
        cur.eat("の枚数である").then_some(())?;
        Value::EnteredThisBattleNamed(id)
    } else {
        let tribe = take_x_tribe(cur, ctx)?;
        Value::AllyFollowerCountOfTribe(tribe)
    };
    fin(cur).then_some(())?;
    body.vars.x = Some(value);
    Some(Effect::Seq(Vec::new()))
}

/// プレイしたカードの元のコストをXとする定義の文：トリガーの「元のコストX」の定義で、段ではない（`AtTrigger::AllyCardPlayedSameCostOnBoard` が表す）。
/// そのトリガーの能力でだけ読み、ほかの文のXには値を与えない。
pub(super) fn rule_played_cost_definition(
    cur: &mut Cur<'_>,
    body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    (body.played_cost == Some(false)).then_some(())?;
    cur.eat(X_PLAYED_COST).then_some(())?;
    fin(cur).then_some(())?;
    body.played_cost = Some(true);
    Some(Effect::Seq(Vec::new()))
}

/// `rule_define_x` が読む「自分の場の（タイプ）・フォロワーの枚数である」のタイプ。
fn take_x_tribe(cur: &mut Cur<'_>, ctx: &Ctx) -> Option<Tribes> {
    let mut probe = *cur;
    probe.eat("自分の場の").then_some(())?;
    let tribe = ctx.names.take_tribe(&mut probe)?;
    probe.eat("フォロワーの枚数である").then_some(())?;
    *cur = probe;
    Some(tribe)
}

/// 相手のリーダーの体力の最大値と今の体力の差を表す、「」で括った句（Xの値の定義）。
fn take_enemy_leader_missing_life(cur: &mut Cur<'_>) -> bool {
    let mut probe = *cur;
    if !probe.eat("「") {
        return false;
    }
    if !take_parts(
        &mut probe,
        &[
            ENEMY,
            LEADER,
            NO,
            "体力の最大値",
            FROM,
            "、",
            ENEMY,
            LEADER,
            NO,
            "体力",
            WO,
            "引いた数",
        ],
    ) {
        return false;
    }
    if !probe.eat("」である") {
        return false;
    }
    *cur = probe;
    true
}

/// 相手の場のフォロワーの枚数から自分の場のフォロワーの枚数を引いた数を表す句。
/// 文面では「」で括る（(card:10811110)）。
fn take_enemy_minus_ally_followers(cur: &mut Cur<'_>) -> bool {
    let mut probe = *cur;
    if !probe.eat("「") {
        return false;
    }
    if !take_parts(
        &mut probe,
        &[
            ENEMY,
            FIELD_OF,
            FOLLOWER,
            NO,
            COUNT,
            FROM,
            "、",
            OWN,
            FIELD_OF,
            FOLLOWER,
            NO,
            COUNT,
            WO,
            "引いた数",
        ],
    ) {
        return false;
    }
    if !probe.eat("」である") {
        return false;
    }
    *cur = probe;
    true
}

/// `rule_define_x` の「自分の場の元のコストn以上のフォロワーの枚数である」：n。
/// 「元のコスト」はコスト変更を参照しない（`Cond::SubjectOriginalCostIs` と同じ）。
fn take_x_original_cost_followers(cur: &mut Cur<'_>) -> Option<u8> {
    let mut probe = *cur;
    let n = take_num_before(&mut probe, "自分の場の元のコスト", "以上の")?;
    probe.eat("フォロワーの枚数である").then_some(())?;
    *cur = probe;
    Some(n)
}

/// 「自分の手札の（タイプ）・フォロワーの枚数である」：手札にあるそのタイプのフォロワーの `Value::HandCount`。
fn take_x_hand_tribe(cur: &mut Cur<'_>, ctx: &Ctx) -> Option<Value> {
    let mut probe = *cur;
    probe.eat("自分の手札の").then_some(())?;
    let tribe = ctx.names.take_tribe(&mut probe)?;
    probe.eat("フォロワーの枚数である").then_some(())?;
    *cur = probe;
    Some(Value::HandCount(CardFilter {
        kind: Some(CardKind::Follower),
        tribe,
        ..CardFilter::ANY
    }))
}

/// 区切りのX・Yの定義の文。本体より先に読み、定義より前に使われたX（「…Xダメージ。Xはこれの攻撃力である。」）も解決する。
pub(in crate::parse) fn scan_x(text: &str, ctx: &Ctx) -> Vars {
    let mut x = None;
    let mut y = None;
    let mut z = None;
    let mut base = None;
    for (idx, _) in text.match_indices(SPLIT_FAITH_HEAD) {
        let after = &text[idx + SPLIT_FAITH_HEAD.len()..];
        if starts_with_parts(after, &[SPLIT_FAITH_MID, SPLIT_FAITH_TAIL, "。"]) {
            x = Some(Value::FaithSplit(0));
            y = Some(Value::FaithSplit(1));
            z = Some(Value::FaithSplit(2));
        }
    }
    for (idx, _) in text.match_indices("X/Yは") {
        let after = &text[idx + "X/Yは".len()..];
        // 「X/Yはこれの攻撃力/体力である。」（(card:11023110)）。
        if after.starts_with("これの攻撃力/体力である。") {
            x = Some(Value::ThisAtk);
            y = Some(Value::ThisLife);
        } else if let Some((atk, life)) = x_destroyed_tribe_totals(after, ctx) {
            x = Some(atk);
            y = Some(life);
        }
    }
    for (idx, _) in text.match_indices("Xは") {
        let after = &text[idx + "Xは".len()..];
        if let Some(rest) = after.strip_prefix("これの攻撃力である。") {
            let _ = rest;
            x = Some(Value::ThisAtk);
        } else if after.starts_with("これのコストである。") {
            x = Some(Value::ThisCost);
        } else if after.starts_with("自分の場のフォロワーの枚数である。") {
            x = Some(Value::AllyFollowerCount);
        } else if after.starts_with("場のフォロワーの枚数である。") {
            x = Some(Value::AllFollowerCount);
        } else if after.starts_with("自分の【コンボ】である。") {
            x = Some(Value::Combo);
        } else if after.starts_with("これで引いたカードのコストである。") {
            x = Some(Value::AddedCost);
        } else if after.starts_with("選んだフォロワーの攻撃力である。")
            || after.starts_with("選んだカードの攻撃力である。")
        {
            x = Some(Value::ChosenAttack(0));
        } else if after.starts_with("自分のクレストの数である。") {
            x = Some(Value::CrestCount);
        } else if after.starts_with("これでデッキに戻した枚数である。") {
            x = Some(Value::ReturnedCount);
        } else if after.starts_with("これで破壊した枚数である。") {
            // 「これで破壊した枚数である」（(card:10163110)）。
            x = Some(Value::DestroyedCount);
        } else if after.starts_with("これに【融合】した種類である。") {
            // 「これに【融合】した種類である」（(card:10324110)）。
            x = Some(Value::FusedKinds);
        } else if after.starts_with("自分の手札のアミュレットの枚数である。") {
            // 「自分の手札のアミュレットの枚数である」（(card:10761120)）。
            x = Some(Value::HandAmuletCount);
        } else if after.starts_with("自分の手札の枚数である。") {
            // 「自分の手札の枚数である」（(card:10113120)）。
            x = Some(Value::HandCount(CardFilter::default()));
        } else if after.starts_with("選んだカードのコストである。") {
            // 能力が捨てたカード。
            x = Some(Value::DiscardedCost);
        } else if after.starts_with("選んだフォロワーの体力である。")
            || after.starts_with("選んだカードの体力である。")
        {
            x = Some(Value::ChosenLife(0));
        } else if after.starts_with("これで回復した値である。") {
            x = Some(Value::LastHealed);
        } else if after.starts_with("これで捨てた枚数である。") {
            x = Some(Value::DiscardedCount);
        } else if starts_with_parts(
            after,
            &[
                "「",
                ENEMY,
                LEADER,
                NO,
                "体力の最大値",
                FROM,
                "、",
                ENEMY,
                LEADER,
                NO,
                "体力",
                WO,
                "引いた数",
                "」である。",
            ],
        ) {
            x = Some(Value::EnemyLeaderMissingLife);
        } else if let Some(value) = x_original_cost_followers(after) {
            x = Some(value);
        } else if starts_with_parts(
            after,
            &[
                "「",
                ENEMY,
                FIELD_OF,
                FOLLOWER,
                NO,
                COUNT,
                FROM,
                "、",
                OWN,
                FIELD_OF,
                FOLLOWER,
                NO,
                COUNT,
                WO,
                "引いた数",
                "」である。",
            ],
        ) {
            x = Some(Value::EnemyMinusAllyFollowerCount);
        } else if let Some(value) = x_tribe_follower_count(after, ctx) {
            x = Some(value);
        } else if let Some(value) = x_hand_tribe_follower_count(after, ctx) {
            // 手札のタイプ付きフォロワーの枚数をXとする定義。
            x = Some(value);
        } else if after.starts_with("自分の場の他のフォロワーの枚数である。") {
            x = Some(Value::OtherAllyFollowerCount);
        } else if after.starts_with("自分の場の他のカードの枚数である。") {
            // 「自分の場の他のカードの枚数である」（(card:10371110)）。
            x = Some(Value::OtherAllyCardCount);
        } else if starts_with_parts(
            after,
            &[
                OWN,
                FIELD_OF,
                "【守護】を持つ",
                FOLLOWER,
                NO,
                COUNT,
                "である。",
            ],
        ) {
            x = Some(Value::AllyWardFollowerCount);
        } else if after.starts_with("自分の場の土の印の数である。") {
            x = Some(Value::AllySigils(SigilKind::EarthSigil));
        } else if after.starts_with("自分の場の証拠の数である。") {
            x = Some(Value::AllySigils(SigilKind::Clue));
        } else if starts_with_parts(
            after,
            &[
                THIS_BATTLE,
                ENTERS_FIELD,
                OWN,
                "アーティファクト・フォロワー",
                NO,
                KINDS,
                "である。",
            ],
        ) {
            x = Some(Value::ArtifactKinds);
        } else if after.starts_with("これで消滅したカードの枚数である。") {
            x = Some(Value::DeckBanishedCount);
        } else if let Some(value) = x_hand_class_count(after, ctx) {
            x = Some(value);
        } else if after.starts_with("このバトル中に場に出た自分の他の『") {
            // 「Xはこのバトル中に場に出た自分の他の『X』の枚数である。」
            if let Some(end) = after.find("』の枚数である。") {
                let name = &after["このバトル中に場に出た自分の他の『".len()..end];
                if let Some(id) = ctx.names.cards.get(name) {
                    x = Some(Value::EnteredThisBattleNamed(*id));
                }
            }
        } else {
            let digits = after.chars().take_while(char::is_ascii_digit).count();
            if digits > 0 && after[digits..].starts_with("から始まる。") {
                base = after[..digits].parse().ok();
            }
        }
    }
    Vars {
        x,
        y,
        z,
        x_base: base,
    }
}

/// 「自分の手札の（クラス）・カードの枚数である。」 の値。
fn x_hand_class_count(after: &str, ctx: &Ctx) -> Option<Value> {
    let mut cur = Cur::new(after);
    let value = take_x_hand_class(&mut cur, ctx)?;
    cur.eat("。").then_some(())?;
    Some(value)
}

/// 「自分の場の元のコストn以上のフォロワーの枚数である。」 の値。
fn x_original_cost_followers(after: &str) -> Option<Value> {
    let mut cur = Cur::new(after);
    let n = take_x_original_cost_followers(&mut cur)?;
    cur.eat("。").then_some(())?;
    Some(Value::AllyFollowersOfOriginalCostAtLeast(n))
}

/// このターン中に破壊された自分のタイプ付きフォロワーの、元の攻撃力と体力の合計の定義：Xが攻撃力の合計、Yが体力の合計（(card:90034120)）。
fn take_x_destroyed_tribe_totals(cur: &mut Cur<'_>, ctx: &Ctx) -> Option<(Value, Value)> {
    let mut probe = *cur;
    take_parts(&mut probe, &[THIS_TURN, DESTROYED, OWN]).then_some(())?;
    let tribe = ctx.names.take_tribe(&mut probe)?;
    take_parts(
        &mut probe,
        &[FOLLOWER, NO, "元の攻撃力/体力", NO, "合計である"],
    )
    .then_some(())?;
    *cur = probe;
    Some((
        Value::DestroyedTribeAtkThisTurn(tribe),
        Value::DestroyedTribeLifeThisTurn(tribe),
    ))
}

/// `take_x_destroyed_tribe_totals` を、定義の文末（「。」）まで含めて読む。
fn x_destroyed_tribe_totals(after: &str, ctx: &Ctx) -> Option<(Value, Value)> {
    let mut cur = Cur::new(after);
    let totals = take_x_destroyed_tribe_totals(&mut cur, ctx)?;
    cur.eat("。").then_some(())?;
    Some(totals)
}

/// 自分の場のタイプ付きフォロワーの枚数をXとする定義 → `Value::AllyFollowerCountOfTribe`。
fn x_tribe_follower_count(after: &str, ctx: &Ctx) -> Option<Value> {
    let rest = after.strip_prefix("自分の場の")?;
    let mut probe = Cur::new(rest);
    let tribe = ctx.names.take_tribe(&mut probe)?;
    probe.eat("フォロワーの枚数である。").then_some(())?;
    Some(Value::AllyFollowerCountOfTribe(tribe))
}

/// 「自分の手札の（タイプ）・フォロワーの枚数である。」 → そのタイプの `Value::HandCount`。
/// プレイ中のカードはもう手札に無い。
fn x_hand_tribe_follower_count(after: &str, ctx: &Ctx) -> Option<Value> {
    let rest = after.strip_prefix("自分の手札の")?;
    let mut probe = Cur::new(rest);
    let tribe = ctx.names.take_tribe(&mut probe)?;
    probe.eat("フォロワーの枚数である。").then_some(())?;
    Some(Value::HandCount(CardFilter {
        kind: Some(CardKind::Follower),
        tribe,
        ..CardFilter::ANY
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;

    #[test]
    fn the_chosen_healed_and_board_counts_define_x() {
        let names = Names::default();
        // 「Xは選んだフォロワーの体力である」：選択の枠は最後の選択。
        let text = [
            OWN,
            FIELD_OF,
            FOLLOWER,
            "2枚",
            WO,
            "選ぶ。",
            ENEMY,
            FIELD_OF,
            FOLLOWER,
            FROM,
            RANDOM,
            "2枚",
            "にXダメージ。",
            "Xは選んだフォロワーの体力である。",
        ]
        .concat();
        let card = card_abilities(&text, &names, CardKind::Spell);
        assert_eq!(card.len(), 1, "{card:?}");
        assert_eq!(card[0].choices[0].filter, ChoiceFilter::AllyFollower);
        assert_eq!(
            card[0].effect,
            Effect::Damage(Target::RandomEnemyFollowers(2), Value::ChosenLife(0))
        );
        // 「Xはこれで回復した値である」：前の段が回復した値。
        let text = [OWN, LEADER, WO, "X回復。", "Xはこれで回復した値である。"].concat();
        let card = abilities(&text, &names, CardKind::Spell);
        assert_eq!(
            card[0].effect,
            Effect::Heal(Target::OwnLeader, Value::LastHealed)
        );
        // Xを、元のコストn以上のフォロワーの枚数とする定義。
        let text = [
            ENEMY,
            LEADER,
            TO,
            "Xダメージ。",
            "Xは",
            OWN,
            FIELD_OF,
            ORIGINAL_COST,
            "7",
            "以上のフォロワーの枚数である。",
        ]
        .concat();
        let card = abilities(&text, &names, CardKind::Spell);
        assert_eq!(
            card[0].effect,
            Effect::Damage(
                Target::EnemyLeader,
                Value::AllyFollowersOfOriginalCostAtLeast(7)
            )
        );
        // 「Xは「相手の…から、自分の…を引いた数」である」：枚数を引いた数。
        let text = [
            ENEMY,
            FIELD_OF,
            FOLLOWER,
            FROM,
            RANDOM,
            "X枚を破壊。",
            "Xは「",
            ENEMY,
            FIELD_OF,
            FOLLOWER,
            "の枚数から、",
            OWN,
            FIELD_OF,
            FOLLOWER,
            "の枚数を引いた数」である。",
        ]
        .concat();
        let card = abilities(&text, &names, CardKind::Spell);
        assert_eq!(
            card[0].effect,
            Effect::DestroyRandomEnemyFollowers(Value::EnemyMinusAllyFollowerCount)
        );
        // 似ているが知らない定義は読まない（Xを使う文も読まない）。
        assert!(
            card_abilities(
                "自分のリーダーをX回復。Xは自分の場のフォロワーの数である。",
                &names,
                CardKind::Spell,
            )
            .is_empty()
        );
        // 似ているが「以下」の枚数と、「回復した枚数」は読まない。
        assert!(
            card_abilities(
                &[
                    ENEMY,
                    LEADER,
                    TO,
                    "Xダメージ。",
                    "Xは",
                    OWN,
                    FIELD_OF,
                    ORIGINAL_COST,
                    "7",
                    "以下のフォロワーの枚数である。",
                ]
                .concat(),
                &names,
                CardKind::Spell,
            )
            .is_empty()
        );
        assert!(
            card_abilities(
                &[OWN, LEADER, WO, "X回復。", "Xはこれで回復した枚数である。",].concat(),
                &names,
                CardKind::Spell,
            )
            .is_empty()
        );
        // 似ているが、選んだカードの「体力の最大値」と、引く側が「カード」の数は読まない。
        assert!(
            card_abilities(
                &[
                    OWN,
                    FIELD_OF,
                    FOLLOWER,
                    "1枚",
                    WO,
                    "選ぶ。",
                    ENEMY,
                    LEADER,
                    TO,
                    "Xダメージ。",
                    "Xは選んだフォロワーの体力の最大値である。",
                ]
                .concat(),
                &names,
                CardKind::Spell,
            )
            .is_empty()
        );
        assert!(
            card_abilities(
                &[
                    ENEMY,
                    FIELD_OF,
                    FOLLOWER,
                    FROM,
                    RANDOM,
                    "X枚を破壊。",
                    "Xは「",
                    ENEMY,
                    FIELD_OF,
                    FOLLOWER,
                    "の枚数から、",
                    OWN,
                    FIELD_OF,
                    CARD,
                    "の枚数を引いた数」である。",
                ]
                .concat(),
                &names,
                CardKind::Spell,
            )
            .is_empty()
        );
    }

    #[test]
    fn two_variables_of_one_definition_are_read() {
        let names = Names {
            cards: HashMap::from([("試験用の魔手".to_string(), CardId::new(5550020))]),
            tribes: vec![("試験用のタイプ".to_string(), Tribes::PUPPETRY)],
            ..Default::default()
        };
        // 「X/Yは…元の攻撃力/体力の合計である」：Xが攻撃力、Yが体力。
        let text = [
            THIS,
            ENTERS_FIELD,
            WHEN,
            "これは+X/+Yする。",
            "X/Yは",
            THIS_TURN,
            DESTROYED,
            OWN,
            "試験用のタイプ・フォロワーの",
            "元の攻撃力/体力の合計である。",
        ]
        .concat();
        let card = abilities(&text, &names, CardKind::Follower);
        assert_eq!(card.len(), 1, "{card:?}");
        assert_eq!(
            card[0].effect,
            Effect::BuffX(
                Target::This,
                Value::DestroyedTribeAtkThisTurn(Tribes::PUPPETRY),
                Value::DestroyedTribeLifeThisTurn(Tribes::PUPPETRY),
            )
        );
        // X・Y・Zは信仰値の分割で、分割（`SplitFaith`）は解決の始めの1段。
        let text = [
            "『試験用の魔手』",
            "1枚を",
            OWN,
            INTO_FIELD,
            "出す。",
            "それは+X/+Xする。",
            OWN,
            LEADER,
            WO,
            "Y回復。",
            ENEMY,
            LEADER,
            TO,
            "Zダメージ。",
            SPLIT_FAITH_HEAD,
            SPLIT_FAITH_MID,
            SPLIT_FAITH_TAIL,
            "。",
        ]
        .concat();
        let card = abilities(&text, &names, CardKind::Spell);
        assert_eq!(card.len(), 1, "{card:?}");
        assert_eq!(
            card[0].effect,
            Effect::Seq(vec![
                Effect::SplitFaith,
                Effect::Summon(CardId::new(5550020), Value::Const(1)),
                Effect::BuffX(Target::Summoned, Value::FaithSplit(0), Value::FaithSplit(0)),
                Effect::Heal(Target::OwnLeader, Value::FaithSplit(1)),
                Effect::Damage(Target::EnemyLeader, Value::FaithSplit(2)),
            ])
        );
        // 似ているが、別の定義（合計・枚数）は読まない。
        assert!(
            abilities(
                &[
                    THIS,
                    ENTERS_FIELD,
                    WHEN,
                    "これは+X/+Yする。",
                    "X/Yは",
                    THIS_TURN,
                    DESTROYED,
                    OWN,
                    "フォロワーの枚数である。",
                ]
                .concat(),
                &names,
                CardKind::Follower,
            )
            .is_empty()
        );
        // 似ているが「ランダムに決まる」の無い文は読まない。
        assert!(
            abilities(
                &[
                    "『試験用の魔手』",
                    "1枚を",
                    OWN,
                    INTO_FIELD,
                    "出す。",
                    "それは+X/+Xする。",
                    OWN,
                    LEADER,
                    WO,
                    "Y回復。",
                    ENEMY,
                    LEADER,
                    TO,
                    "Zダメージ。",
                    SPLIT_FAITH_HEAD,
                    SPLIT_FAITH_MID,
                    "決まる。",
                ]
                .concat(),
                &names,
                CardKind::Spell,
            )
            .is_empty()
        );
    }

    #[test]
    fn the_banished_class_and_entered_counts_define_x() {
        let names = Names {
            cards: HashMap::from([("試験用のα".to_string(), CardId::new(5550021))]),
            classes: vec![("ニュートラル".to_string(), Class::Neutral)],
            ..Default::default()
        };
        assert_eq!(
            abilities(
                &[
                    ENEMY,
                    FIELD_OF,
                    FOLLOWER,
                    ALL,
                    TO,
                    "X",
                    SPLIT_DAMAGE,
                    "。",
                    "Xはこれで消滅したカードの枚数である。",
                ]
                .concat(),
                &names,
                CardKind::Spell,
            )[0]
            .effect,
            Effect::SplitDamage(Target::EnemyFollowers, Value::DeckBanishedCount)
        );
        assert_eq!(
            abilities(
                &[
                    ENEMY,
                    LEADER,
                    TO,
                    "Xダメージ。",
                    "Xは",
                    OWN,
                    HAND_OF,
                    "ニュートラル・カードの枚数である。",
                ]
                .concat(),
                &names,
                CardKind::Spell,
            )[0]
            .effect,
            Effect::Damage(
                Target::EnemyLeader,
                Value::HandCount(CardFilter {
                    class: Some(Class::Neutral),
                    ..CardFilter::ANY
                }),
            )
        );
        // 「Xがn以上なら」は定義のXで判定する。
        let text = [
            "【ファンファーレ】",
            "これは+X/+Xする。",
            "Xが2以上なら、",
            "これは進化する。",
            "Xは",
            THIS_BATTLE,
            ENTERS_FIELD,
            "自分の他の『試験用のα』の枚数である。",
        ]
        .concat();
        let card = abilities(&text, &names, CardKind::Follower);
        let Effect::Seq(steps) = &card[0].effect else {
            panic!("{card:?}");
        };
        assert!(
            matches!(
                &steps[1],
                Effect::If(
                    Cond::EnteredThisBattleNamedAtLeast(card, 2),
                    _
                ) if *card == CardId::new(5550021)
            ),
            "{steps:?}"
        );
        // 条件にならない定義のXの閾値は、スペルブーストの回数に読み替えない。
        assert!(
            card_abilities(
                &[
                    "【ファンファーレ】",
                    "Xが2以上なら、",
                    "これは+1/+1する。",
                    "Xは",
                    OWN,
                    FIELD_OF,
                    "フォロワーの枚数である。",
                ]
                .concat(),
                &names,
                CardKind::Follower,
            )
            .is_empty()
        );
        // 定義の文だけではXに値が入らない。
        assert!(
            card_abilities(
                &[
                    "【ファンファーレ】",
                    ENEMY,
                    LEADER,
                    TO,
                    "Xダメージ。",
                    &format!("{X_PLAYED_COST}。"),
                ]
                .concat(),
                &names,
                CardKind::Follower,
            )
            .is_empty()
        );
    }
}
