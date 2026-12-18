//! ダメージ・回復・破壊・消滅と、リーダーの体力を変える規則。

use super::fin;
use super::readers::take_value;
use crate::parse::body::Body;
use crate::parse::cursor::Cur;
use crate::parse::noun::{NKind, Side, Zone, take_np};
use crate::parse::parts::{
    BANISH, CARD, ENEMY, FIELD_OF, FOLLOWER, FROM, HAND_OF, LEADER, LOWEST_COST, NO, ONE_CARD, OR,
    OTHER, OWN, RANDOM, SPLIT_DAMAGE, TO, WO, take_parts,
};
use crate::parse::pronoun::take_target;
use crate::parse::{Ctx, Effect, Rewrite, Target};

pub(super) fn rule_set_enemy_leader_max_life(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("相手のリーダーの体力の最大値を").then_some(())?;
    let n = i32::from(cur.take_u8()?);
    cur.eat("にする").then_some(())?;
    fin(cur).then_some(Effect::SetEnemyLeaderMaxLife(n))
}

/// 相手の場のフォロワーか相手のリーダーなど、複数の対象からランダムに1つ選んでダメージを与える文 → `Effect::DamageRandom`。
/// 範囲は文面のとおりの2つだけ（(card:10404110)・(card:10524110)）。
pub(super) fn rule_damage_random_pool(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    let pool = if take_parts(
        cur,
        &[
            ENEMY, FIELD_OF, FOLLOWER, OR, ENEMY, LEADER, FROM, RANDOM, ONE_CARD, TO,
        ],
    ) {
        cardsim_core::effect::RandomDamagePool::EnemyFollowersAndLeader
    } else if take_parts(
        cur,
        &[
            FIELD_OF, OTHER, FOLLOWER, OR, OWN, LEADER, OR, ENEMY, LEADER, FROM, RANDOM, ONE_CARD,
            TO,
        ],
    ) {
        cardsim_core::effect::RandomDamagePool::OtherFollowersAndLeaders
    } else {
        return None;
    };
    let amount = i32::from(cur.take_u8()?);
    cur.eat("ダメージ").then_some(())?;
    fin(cur).then_some(Effect::DamageRandom { pool, amount })
}

/// 「自分のリーダーの体力の最大値をnにする。」 → `Effect::SetOwnLeaderMaxLife` （最大値より上ならその値まで下がる）。
pub(super) fn rule_leader_max_life(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("自分のリーダーの体力の最大値を").then_some(())?;
    let n = i32::from(cur.take_u8()?);
    cur.eat("にする").then_some(())?;
    fin(cur).then_some(Effect::SetOwnLeaderMaxLife(n))
}

pub(super) fn rule_split_damage(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let mut target = take_target(cur, body, ctx)?;
    // 相手のフォロワーすべてとリーダーへダメージを割りふる形：割りふりが両方を覆うので `EnemyFollowersAndLeader`。
    // 素のダメージの規則は2段のままにする（スクリプトはこの言い回しをそう書く）。
    if target == Target::EnemyFollowers {
        let mut probe = *cur;
        if probe.eat("と")
            && let Some(np) = take_np(&mut probe, ctx)
            && np.to_target() == Some(Target::EnemyLeader)
        {
            *cur = probe;
            target = Target::EnemyFollowersAndLeader;
        }
    }
    cur.eat("に").then_some(())?;
    let value = take_value(cur, body)?;
    cur.eat(SPLIT_DAMAGE).then_some(())?;
    fin(cur).then_some(Effect::SplitDamage(target, value))
}

pub(super) fn rule_damage(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let mut targets = vec![take_target(cur, body, ctx)?];
    while cur.eat("と") {
        targets.push(take_target(cur, body, ctx)?);
    }
    cur.eat("に").then_some(())?;
    let value = take_value(cur, body)?;
    cur.eat("ダメージ").then_some(())?;
    fin(cur).then_some(())?;
    match targets.as_slice() {
        [one] => Some(Effect::Damage(one.clone(), value)),
        // 相手のフォロワーすべてとリーダーに同じXのダメージを与える形は1段で、2段ではない：
        // フォロワーとリーダーが同じXを同時に受ける。両方のリーダーに与える形も同じ理由で1段。
        [Target::EnemyFollowers, Target::EnemyLeader] => {
            Some(Effect::Damage(Target::EnemyFollowersAndLeader, value))
        }
        [Target::EnemyFollowers, Target::AllLeaders] => {
            Some(Effect::Damage(Target::EnemyFollowersAndAllLeaders, value))
        }
        _ => Some(Effect::Seq(
            targets
                .into_iter()
                .map(|target| Effect::Damage(target, value.clone()))
                .collect(),
        )),
    }
}

pub(super) fn rule_destroy(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    // 相手の場のフォロワーからランダムにX枚を破壊する文：Xは能力自身の値（`Effect::DestroyRandomEnemyFollowers`）。
    let mut probe = *cur;
    if let Some(np) = take_np(&mut probe, ctx)
        && np.random_x
        && np.side == Side::Enemy
        && np.zone == Zone::Board
        && np.kind == NKind::Follower
        && probe.eat("を破壊")
        && fin(&mut probe)
        && let Some(x) = body.value_of_x()
    {
        *cur = probe;
        return Some(Effect::DestroyRandomEnemyFollowers(x));
    }
    // 「…からランダム1枚と…からランダム1枚を破壊。」（(card:10954112)）。
    // 「と」で並べた対象を順に破壊する。
    let mut targets = vec![take_target(cur, body, ctx)?];
    while cur.eat("と") {
        targets.push(take_target(cur, body, ctx)?);
    }
    cur.eat("を破壊").then_some(())?;
    fin(cur).then_some(())?;
    if targets.len() == 1 {
        Some(Effect::Destroy(targets.pop().expect("one")))
    } else {
        Some(Effect::Seq(
            targets.into_iter().map(Effect::Destroy).collect(),
        ))
    }
}

/// 自分の手札でコストが最も小さいカードをランダムに1枚消滅させる文 → `Effect::BanishCheapestHandCard` （(card:90061140)） [rule:leave.banish-hand]。
pub(super) fn rule_banish_cheapest_hand_card(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    take_parts(
        cur,
        &[
            OWN,
            HAND_OF,
            LOWEST_COST,
            CARD,
            FROM,
            RANDOM,
            ONE_CARD,
            WO,
            BANISH,
        ],
    )
    .then_some(())?;
    fin(cur).then_some(Effect::BanishCheapestHandCard)
}

pub(super) fn rule_banish(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    if cur.eat("クレストすべてを消滅") {
        return fin(cur).then_some(Effect::BanishAllCrests);
    }
    let target = take_target(cur, body, ctx)?;
    cur.eat("を消滅").then_some(())?;
    fin(cur).then_some(Effect::Banish(target))
}

pub(super) fn rule_heal(cur: &mut Cur<'_>, body: &mut Body, ctx: &Ctx) -> Option<Effect> {
    let mut targets = vec![take_target(cur, body, ctx)?];
    while cur.eat("と") {
        targets.push(take_target(cur, body, ctx)?);
    }
    cur.eat("を").then_some(())?;
    if cur.eat("上限まで回復") {
        fin(cur).then_some(())?;
        return Some(if targets.len() == 1 {
            Effect::HealToFull(targets[0].clone())
        } else {
            Effect::Seq(targets.into_iter().map(Effect::HealToFull).collect())
        });
    }
    let value = take_value(cur, body)?;
    cur.eat("回復").then_some(())?;
    fin(cur).then_some(())?;
    match targets.as_slice() {
        [one] => Some(Effect::Heal(one.clone(), value)),
        // 味方フォロワーと自分のリーダーへの回復を同じ処理の段に保つ。
        [Target::AllyFollowers, Target::OwnLeader] => {
            Some(Effect::Heal(Target::AllyFollowersAndLeader, value))
        }
        _ => Some(Effect::Seq(
            targets
                .into_iter()
                .map(|target| Effect::Heal(target, value.clone()))
                .collect(),
        )),
    }
}

pub(super) fn rule_lower_enemy_leader_max_life(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("相手のリーダーの体力の最大値を-").then_some(())?;
    let n = cur.take_u8()?;
    cur.eat("する").then_some(())?;
    fin(cur).then_some(Effect::LowerEnemyLeaderMaxLife(n))
}

pub(super) fn rule_halve_enemy_leader_max_life(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    take_parts(cur, &[ENEMY, LEADER, NO, "体力の最大値", WO, "半分にする"]).then_some(())?;
    fin(cur).then_some(Effect::HalveEnemyLeaderMaxLife)
}

pub(super) fn rule_raise_enemy_leader_damage(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    _ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("相手のリーダーは「受けるダメージを+")
        .then_some(())?;
    let n = cur.take_u8()?;
    cur.eat("する。」を持つ").then_some(())?;
    fin(cur).then_some(Effect::Grant(
        Target::EnemyLeader,
        Rewrite::DamageTakenPlus(n).into(),
    ))
}

pub(super) fn rule_destroy_own_crest(
    cur: &mut Cur<'_>,
    _body: &mut Body,
    ctx: &Ctx,
) -> Option<Effect> {
    cur.eat("自分の『クレスト：").then_some(())?;
    let rest = cur.rest();
    let end = rest.find('』')?;
    let name = format!("クレスト：{}", &rest[..end]);
    let id = *ctx.names.cards.get(&name)?;
    cur.eat(&rest[..end + '』'.len_utf8()]);
    cur.eat("を破壊").then_some(())?;
    fin(cur).then_some(Effect::DestroyOwnCrest(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;

    #[test]
    fn a_split_damage_takes_a_changed_value() {
        // 分割ダメージの量を、前のターンにリーダーを攻撃したかで置き換える。
        let target = [ENEMY, FIELD_OF, FOLLOWER, ALL, TO].concat();
        let condition = [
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
        ]
        .concat();
        let text = format!("{target}8{SPLIT_DAMAGE}。{condition}8ダメージではなく9ダメージ。");
        let effect = sentence(&text, &Names::default(), CardKind::Spell);
        assert_eq!(
            effect,
            Effect::SplitDamage(
                Target::EnemyFollowers,
                Value::when(Cond::AttackedLeaderLastTurn, 9, 8)
            )
        );
    }

    #[test]
    fn the_enemy_leader_max_life_is_set() {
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
            sentence(
                &[ENEMY, LEADER, "の", LIFE, "の最大値を", "1", "にする。"].concat(),
                &names,
                spell,
            ),
            Effect::SetEnemyLeaderMaxLife(1)
        );
        unread("相手のリーダーの体力の最大値を1にしない。", &names, spell);
    }

    #[test]
    fn damage_is_dealt_to_a_random_pool() {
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
            sentence(
                &[
                    FIELD_OF,
                    OTHER,
                    FOLLOWER,
                    OR,
                    OWN,
                    LEADER,
                    OR,
                    ENEMY,
                    LEADER,
                    FROM,
                    RANDOM,
                    ONE_CARD,
                    TO,
                    "7",
                    "ダメージ。",
                ]
                .concat(),
                &names,
                spell,
            ),
            Effect::DamageRandom {
                pool: cardsim_core::effect::RandomDamagePool::OtherFollowersAndLeaders,
                amount: 7,
            }
        );
        unread(
            &[
                ENEMY,
                FIELD_OF,
                FOLLOWER,
                OR,
                OWN,
                LEADER,
                FROM,
                RANDOM,
                ONE_CARD,
                TO,
                "7",
                "ダメージ。",
            ]
            .concat(),
            &names,
            spell,
        );
    }
}
