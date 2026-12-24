//! 手札・デッキへ届く変化の値と条件が、公開の情報だけで決まることの静的な検査。
//!
//! `Trace` の `Mutate` は値を評価した後の [`ReserveMutation`] を持ち、式を持ち運ばない。
//! その前提は「手札・デッキへ届く変化の値と、その変化を働かせる条件が、公開の情報だけで決まる」こと。
//! ここでは、手札・デッキへ届く `Effect` のケースを集め、その値と、それを囲む条件のケースが許可した集合に入っていることを確かめる。
//! 集合の外のケースが現れたら落ちる。
//! そのときは式を記録する形へ広げるか、明示的に未対応のエラーにする。
//!
//! 対象は `cardsim_cards::scripted()` のカードの、すべての能力。
//! ケースの名前は `Debug` の先頭の語（`Const(1)` なら `Const`）。

use std::collections::BTreeSet;

use cardsim_core::effect::{Event, Target};
use cardsim_core::{CardFilter, Cond, Effect, OptionReveal, Trigger, Value, Zone};

mod common;

/// `kind` が `Value` と `Cond` のケースの名前を返すことを確かめる。
#[test]
fn a_kind_is_the_variant_name() {
    assert_eq!(kind(&Value::Const(1)), "Const");
    assert_eq!(kind(&Cond::ThisEvolved), "ThisEvolved");
    assert_eq!(
        kind(&Value::If(
            Box::new(Cond::ThisEvolved),
            Box::new(Value::Const(1)),
            Box::new(Value::Const(0))
        )),
        "If"
    );
}

/// 手札・デッキへ届く変化の値として許可するケース。
///
/// 定数と、公開の場のユニットから読む値（攻撃力・体力・コスト）と、それらの四則だけ。
/// 手札やデッキの中身から読む値は無い。
const ALLOWED_VALUES: &[&str] = &[
    "Const",
    "ThisAtk",
    "ThisLife",
    "If",
    "Neg",
    // 公開の数を数えたもの：手札の枚数・コンボ・場のフォロワー・墓場から破壊されたカード・手札に戻した枚数。
    "HandCount",
    "Combo",
    "OtherAllyFollowerCount",
    "OtherAllyCardCount",
    "AllyWardFollowerCount",
    "AllyFollowerCountOfTribe",
    "DestroyedTribeAtkThisTurn",
    "DestroyedTribeLifeThisTurn",
    "ReturnedCount",
    // このバトルで場に出た同名のカードの数（出たカードは公開）。
    "EnteredThisBattleNamed",
    // このバトルで場に出たアーティファクトの種類の数（出たカードは公開）。
    "ArtifactKinds",
];
/// 手札・デッキへ届く変化を囲む条件として許可するケース。
///
/// コンボ・超進化したターン・【エンハンス】・場のユニットの状態・捨てたカード・【モード】の選択など、公開の情報で決まるものだけ。
const ALLOWED_CONDS: &[&str] = &[
    // ターン・PP・【覚醒】・【エンハンス】・進化。
    "OwnTurn",
    "SuperEvolveTurn",
    "SuperEvolving",
    "Overflow",
    "MaxPpAtLeast",
    "BothMaxPpAtLeast",
    "Enhanced",
    // 公開の場の状態と、このバトルで場に出たカード。
    "OwnEvolvedFollower",
    "OwnSuperEvolvedFollower",
    "OwnNamedOnBoard",
    "OwnAmuletsAtLeast",
    "OwnFollowerOriginalCostAtLeast",
    // 自分の場の元のコストnのカードの枚数（場のカードは公開）。
    "OwnCardsOfOriginalCostAtLeast",
    "OwnLeaderLifeAtMost",
    // このターンにリーダーがダメージを受けたか（ダメージは公開）。
    "OwnLeaderDamagedThisTurn",
    "NoAllyFollowerAttackedThisTurn",
    "AttackedLeaderLastTurn",
    "ArtifactKindsAtLeast",
    "EnteredThisBattleNamedAtLeast",
    "OtherCardOfOriginalCostOnBoard",
    // 進化の回数と、出したカードの印刷コストの記録（どちらも公開の経過）。
    "BattleEvolvesAtLeast",
    "PlayedOriginalCostsInclude",
    // 攻撃の相手（公開）。
    "AttackingFollower",
    "RallyAtLeast",
    "HandSpellsAtLeast",
    // 手札の枚数（公開）。
    "HandCountAtLeast",
    // 進化を見た回数と【スペルブースト】の回数（公開）。
    "GaugeAtLeast",
    "SpellboostsAtLeast",
    // 【融合】（融合した素材は公開） [rule:fusion.revealed]。
    "FusedCostAtLeast",
    "FusedKindsAtLeast",
    // プレイしたカードの【コンボ】。
    "ComboAtLeast",
    // 選んだこと・選んだカードの種類（選んだカードは公開）。
    "Chose",
    "ChoseAlly",
    // これの状態と、プレイ・捨てたときのコスト。
    "ThisLifeAtMost",
    "ThisAtkLessThanLife",
    "ThisAtkGreaterThanLife",
    "ThisSuperEvolved",
    "ThisCostIs",
    // 初期リストと、公開の経過から分かること（デッキの同名の重複）。
    "DeckHighlander",
    "DeckHighlanderAtPlay",
];

/// `Cond::DeckHighlanderAtPlay` は【ファンファーレ】とスペルの能力の、プレイした時点で決まる位置にだけ置く。
/// 選択の枚数の中は選ぶ段階にその場で読む（プレイの中なので同じ答え）。
#[test]
fn a_condition_decided_at_play_is_only_where_the_play_decides_it() {
    let db = common::card_db();
    let mut bad = Vec::new();
    for id in cardsim_cards::scripted() {
        for (index, ability) in db.get(id).abilities.iter().enumerate() {
            const AT_PLAY: &str = "DeckHighlanderAtPlay";
            if !format!("{ability:?}").contains(AT_PLAY) {
                continue;
            }
            let written = format!("{:?}", ability.effect).matches(AT_PLAY).count();
            let play = matches!(ability.trigger, Trigger::Spell | Trigger::Fanfare);
            if !play || ability.effect.at_play_conds().len() != written {
                bad.push(format!("{id}: ability {index}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// 手札で働く能力は、候補が働かせ直せる形だけ。
/// 外の形が現れたら落ちる。
/// そのときは `cardsim_belief::hand_effect_is_replayable` を広げ、働かせ直す計算も足す。
#[test]
fn every_hand_ability_can_be_replayed_by_a_candidate() {
    let db = common::card_db();
    let mut bad = Vec::new();
    let mut checked = 0;
    for id in cardsim_cards::scripted() {
        let def = db.get(id);
        for (index, ability) in def.card_abilities() {
            let trigger = ability.trigger;
            // 働く所に手札を含む見張りは、手札で働きうる。捨てられたときはカードが手札を離れて公開されるので、手札の秘密の再現に入らない。
            let in_hand = trigger.watch().is_some_and(|watch| {
                watch.zone.contains(Zone::HAND) && watch.event != Event::Discarded
            });
            if !in_hand {
                continue;
            }
            checked += 1;
            if !cardsim_belief::hand_effect_is_replayable(&ability.effect) {
                bad.push(format!("{} {}: ability {index}", id, def.name));
            }
        }
    }
    assert!(checked > 0, "the scripts have hand abilities");
    assert!(bad.is_empty(), "{bad:?}");
}

/// 結果を隠す選択肢の効果は、候補が引き直せる形だけ。
/// 外の形が現れたら落ちる。そのときは `cardsim_belief::option_effect_is_replayable` を広げ、引き直す計算も足す。
#[test]
fn every_hidden_option_can_be_replayed_by_a_candidate() {
    let db = common::card_db();
    let mut bad = Vec::new();
    let mut checked = 0;
    for id in cardsim_cards::scripted() {
        let def = db.get(id);
        for (index, ability) in def.abilities.iter().enumerate() {
            for option in hidden_option_effects(&ability.effect) {
                checked += 1;
                if !cardsim_belief::option_effect_is_replayable(option) {
                    bad.push(format!("{} {}: ability {index}", id, def.name));
                }
            }
        }
    }
    assert!(checked > 0, "the scripts have hidden options");
    assert!(bad.is_empty(), "{bad:?}");
}

/// `Owner` の選択肢の効果を、効果の木構造のすべてから集める。
fn hidden_option_effects(effect: &Effect) -> Vec<&Effect> {
    let mut out = Vec::new();
    if let Effect::RandomOptions(OptionReveal::Owner, _, options) = effect {
        out.extend(options);
    }
    for inner in effect.nested() {
        out.extend(hidden_option_effects(inner));
    }
    out
}

#[test]
fn only_public_values_and_conditions_reach_the_hidden_zones() {
    let db = common::card_db();

    let mut offenders: Vec<String> = Vec::new();
    let mut seen_values: BTreeSet<String> = BTreeSet::new();
    let mut seen_conds: BTreeSet<String> = BTreeSet::new();
    let mut checked = 0usize;
    for id in cardsim_cards::scripted() {
        let def = db.get(id);
        for (ai, ability) in def.abilities.iter().enumerate() {
            let mut hits = Vec::new();
            walk(&ability.effect, &mut Vec::new(), &mut hits);
            for hit in hits {
                checked += 1;
                for value in &hit.values {
                    seen_values.insert(value.clone());
                    if !ALLOWED_VALUES.contains(&value.as_str()) {
                        offenders.push(format!("{} {}: ability {ai}: value {value}", id, def.name));
                    }
                }
                for cond in &hit.conds {
                    seen_conds.insert(cond.clone());
                    if !ALLOWED_CONDS.contains(&cond.as_str()) {
                        offenders.push(format!(
                            "{} {}: ability {ai}: condition {cond}",
                            id, def.name
                        ));
                    }
                }
            }
        }
    }
    assert!(
        checked > 0,
        "no effect reaches the hand or the deck; the walk is broken"
    );
    assert!(
        offenders.is_empty(),
        "these nodes reach the hand or the deck with values or conditions that may be secret \
         ({checked} nodes checked; values {seen_values:?}, conditions {seen_conds:?}):\n{}",
        offenders.join("\n")
    );
}

/// 手札・デッキへ届く変化。
struct Hit {
    /// その変化が読む値のケース。
    values: Vec<String>,
    /// その変化を囲む条件のケース。
    conds: Vec<String>,
}

/// 効果の木構造をたどり、手札・デッキへ届く変化を、それを囲む条件とともに集める。
fn walk(effect: &Effect, conds: &mut Vec<String>, out: &mut Vec<Hit>) {
    match effect {
        Effect::Seq(steps)
        | Effect::Modes(steps)
        | Effect::InTurn(steps)
        | Effect::NextUnusedOption(steps) => {
            for step in steps {
                walk(step, conds, out);
            }
        }
        Effect::RandomOptions(_, _, steps) | Effect::RandomUnusedOption(steps) => {
            for step in steps {
                walk(step, conds, out);
            }
        }
        Effect::If(cond, inner) => {
            conds.push(cond_kind(cond));
            walk(inner, conds, out);
            conds.pop();
        }
        Effect::IfElse(cond, then, otherwise) => {
            conds.push(cond_kind(cond));
            walk(then, conds, out);
            walk(otherwise, conds, out);
            conds.pop();
        }
        Effect::Afterwards(inner) | Effect::OncePerTurn(inner) | Effect::Repeat(_, inner) => {
            walk(inner, conds, out);
        }
        Effect::DiscardRandomHandMatching { then, .. } => walk(then, conds, out),
        Effect::RepeatX(_, inner) => walk(inner, conds, out),
        _ => {}
    }
    if let Some(values) = reserve_values(effect) {
        let mut hit_conds = conds.clone();
        // 値の中の条件（`Value::If`）も、その変化を働かせる条件として数える。
        for value in &values {
            if let Value::If(cond, _, _) = value {
                hit_conds.push(cond_kind(cond));
            }
        }
        out.push(Hit {
            values: values.iter().map(kind).collect(),
            conds: hit_conds,
        });
    }
}

/// 手札・デッキへ届く変化なら、その変化が読む値を返す。届かないなら None。
fn reserve_values(effect: &Effect) -> Option<Vec<&Value>> {
    // 対象で決まる変化は、対象が手札・デッキのカードを指せるものだけを数える。
    let target = match effect {
        Effect::Buff(t, _, _)
        | Effect::BuffX(t, _, _)
        | Effect::SwapStats(t)
        | Effect::Grant(t, _)
        | Effect::GrantText(t, _)
        | Effect::LoseLastWords(t)
        | Effect::SetCost(t, _)
        | Effect::ModifyCost(t, _)
        | Effect::ModifyCostUntilEndOfTurn(t, _)
        | Effect::ModifyCostUntilOpponentTurnEnd(t, _)
        | Effect::SetCostUntilEndOfTurn(t, _)
        | Effect::Spellboost(t, _)
        | Effect::Transform(t, _) => Some(t),
        _ => None,
    };
    if let Some(target) = target {
        return target_reaches_reserve(target).then(|| match effect {
            Effect::BuffX(_, atk, life) => vec![atk, life],
            Effect::Spellboost(_, value) => vec![value],
            _ => Vec::new(),
        });
    }
    let values: Vec<&Value> = match effect {
        Effect::Draw(value) => vec![value],
        Effect::AddToHand(_, value) => vec![value],
        Effect::TransformThis(_)
        | Effect::HalveDeckCosts
        | Effect::ModifyDeckCosts { .. }
        | Effect::AddGaugeToHand(_)
        | Effect::BuffDeckFollowers(_, _)
        | Effect::PutFromHand(_)
        | Effect::PutOnBoard(_, _)
        | Effect::HandToDeck(_)
        | Effect::Discard(_)
        | Effect::DiscardHandMatching(_)
        | Effect::DiscardRandomHandMatching { .. }
        | Effect::RandomHandToDeck(_)
        | Effect::HandAllToDeck
        | Effect::AddToDeck(_, _)
        | Effect::DedupeDeck
        | Effect::DirectSummon
        | Effect::ReplaceDeck(_)
        | Effect::DiscardHandExcept(_)
        | Effect::BanishDeck(_)
        | Effect::AddDestroyedHighestCostToDeck
        | Effect::TransformHandAndDeck { .. }
        | Effect::TransformChosenToEnemyDeckCopy(_)
        | Effect::AddDestroyedCopies { .. }
        | Effect::AddChosenCardToHand(_)
        | Effect::CopyHandLeft(_)
        | Effect::CopyEnemyHand(_)
        | Effect::CopyEnemyDeck(_)
        | Effect::SummonFromDeck { .. }
        | Effect::DrawFiltered(_, _)
        | Effect::DrawFilteredDistinct(_, _)
        | Effect::DrawForOpponent(_)
        | Effect::CopyChosenToBoard(_)
        | Effect::BanishCheapestHandCard => Vec::new(),
        _ => return None,
    };
    let mut out = values;
    // `CardFilter` のコストの式も、その変化が読む値。
    let filters: Vec<&CardFilter> = match effect {
        Effect::DrawFiltered(filter, _) | Effect::DrawFilteredDistinct(filter, _) => vec![filter],
        Effect::ModifyDeckCosts { filter, .. } => vec![filter],
        Effect::SummonFromDeck { filter, .. } => vec![filter],
        Effect::PutOnBoard(_, filter) => vec![filter],
        Effect::DiscardHandMatching(filter) | Effect::DiscardRandomHandMatching { filter, .. } => {
            vec![filter]
        }
        _ => Vec::new(),
    };
    for filter in filters {
        if let Some(cost) = &filter.cost {
            out.push(cost);
        }
    }
    Some(out)
}

/// 対象が、手札・デッキのカードを指せるか。
fn target_reaches_reserve(target: &Target) -> bool {
    matches!(
        target,
        Target::Chosen(_)
            | Target::AllChosen
            | Target::Added
            | Target::AddedThisActivation
            | Target::Remembered
            | Target::This
            | Target::AllyHandCards
            | Target::AllyHandCardsMatching(_)
            | Target::AllyHandCardsOfClass(_)
            | Target::AllyHandFollowers
            | Target::AllyHandFollowersOfTribe(_)
            | Target::AllyHandSpellsOfTribe(_)
            | Target::EnemyHandCards
            | Target::EnemyHandFollowers
            | Target::RandomAllyHandCardsMatching(_, _)
    )
}

/// 条件のケースの名前。否定は包むだけなので、中の条件を読む。
fn cond_kind(cond: &Cond) -> String {
    match cond {
        Cond::Not(inner) => cond_kind(inner),
        other => kind(other),
    }
}

/// `Debug` の先頭の語（ケースの名前）。
fn kind<T: std::fmt::Debug>(value: &T) -> String {
    let text = format!("{value:?}");
    text.split(['(', ' ', '{'])
        .next()
        .unwrap_or_default()
        .to_string()
}
