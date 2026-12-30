//! カードの定義を読んで、知識に出ない変化（生成、変身）で現れうる種類を調べる。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use cardsim_core::{AbilityHome, CardDb, CardId, Cond, Effect, Trigger};

/// 手札で自身を変身させるカード。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct HandSource {
    pub source: CardId,
    /// 変身させる能力が働く起点。
    pub trigger: Trigger,
    /// 変身までに能力が働く必要のある回数。
    pub required: u32,
}

/// 全カードの定義を1回走査して集めた生成・変身の一覧。
#[derive(Debug, Default)]
pub(super) struct CardChanges {
    /// 効果が作るカード。
    pub created: BTreeSet<CardId>,
    /// 効果が変身で生むカード。
    pub transformed: BTreeSet<CardId>,
    /// 手札で自身を変身させる効果の変身先。どこで働く能力も含む。
    pub hand_targets: BTreeSet<CardId>,
    /// 手札で自身の能力により変身するカードを、変身先ごとにカードID順に並べたもの。
    pub hand_sources: BTreeMap<CardId, Vec<HandSource>>,
}

impl CardChanges {
    pub(super) fn scan(db: &CardDb) -> Self {
        let mut out = Self::default();
        for def in db.iter() {
            for ability in &def.abilities {
                let mut targets = BTreeSet::new();
                out.walk(&ability.effect, &mut targets);
                out.hand_targets.extend(&targets);
                if ability.home != AbilityHome::Card {
                    continue;
                }
                for into in targets {
                    let sources = out.hand_sources.entry(into).or_default();
                    // 同じ変身先の能力がいくつもあれば、最初の1つで起点を数える。
                    if sources.last().is_none_or(|s| s.source != def.id) {
                        sources.push(HandSource {
                            source: def.id,
                            trigger: ability.trigger,
                            required: required_firings(&ability.effect).max(1),
                        });
                    }
                }
            }
        }
        // `db` の走査順に頼らず、乱数が選ぶ変身元の並びを固定する。
        for sources in out.hand_sources.values_mut() {
            sources.sort_unstable_by_key(|s| s.source);
        }
        out
    }

    /// `effect` が生成するカードと変身先を追加し、自身の変身先を `targets` に入れる。
    fn walk(&mut self, effect: &Effect, targets: &mut BTreeSet<CardId>) {
        match effect {
            Effect::Summon(card, _)
            | Effect::SummonForOpponent(card, _)
            | Effect::AddToHand(card, _)
            | Effect::AddToOpponentHand(card, _)
            | Effect::AddToDeck(card, _)
            | Effect::AddEarthSigils { token: card, .. } => {
                self.created.insert(*card);
            }
            Effect::SummonOneOf { cards, .. } => self.created.extend(cards.iter().copied()),
            Effect::ReplaceDeck(cards) => self.created.extend(cards.iter().copied()),
            Effect::TransformThis(into) => {
                self.transformed.insert(*into);
                targets.insert(*into);
            }
            Effect::Transform(_, into) | Effect::TransformHandAndDeck { into, .. } => {
                self.transformed.insert(*into);
            }
            _ => {}
        }
        for inner in effect.nested() {
            self.walk(inner, targets);
        }
    }
}

/// 手札で変身するまでに必要な起点の数。
fn required_firings(effect: &Effect) -> u32 {
    match effect {
        Effect::If(Cond::XRaisedAtLeast(n), _) => u32::from(*n),
        Effect::Afterwards(inner) => required_firings(inner),
        // 起点ごとにXが1ずつ増えるので、すべての段の条件を満たすには最大の増加分が必要。
        Effect::Seq(steps) => steps.iter().map(required_firings).max().unwrap_or(1),
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use alloc::boxed::Box;
    use alloc::vec;

    use cardsim_core::{Ability, CardDef, Value};

    use super::*;

    fn db_of(cards: impl IntoIterator<Item = (CardId, Vec<Ability>)>) -> CardDb {
        let mut db = CardDb::new();
        for (id, abilities) in cards {
            db.insert(CardDef {
                id,
                abilities,
                ..Default::default()
            });
        }
        db
    }

    /// 「その後、」に続くXの条件からも、変身に必要な起点の数を求める [rule:resolve.afterwards]。
    #[test]
    fn a_spellboost_count_after_afterwards_is_the_required_firings() {
        let effect = Effect::Afterwards(Box::new(Effect::If(
            Cond::XRaisedAtLeast(5),
            Box::new(Effect::TransformThis(CardId::new(91))),
        )));
        assert_eq!(required_firings(&effect), 5);
        // 条件を判定する前にXが1増えるので、5回目の起点で変身する。
        let raising = Effect::Seq(vec![Effect::RaiseX(1), effect]);
        assert_eq!(required_firings(&raising), 5);
    }

    #[test]
    fn earth_sigils_and_cards_added_to_the_opponents_hand_are_created() {
        let [sigil, added] = [90, 91].map(CardId::new);
        let effect = Effect::Seq(vec![
            Effect::AddEarthSigils {
                token: sigil,
                count: 1,
            },
            Effect::AddToOpponentHand(added, Value::Const(1)),
        ]);
        let db = db_of([(
            CardId::new(10),
            vec![Ability::new(Trigger::Fanfare, effect)],
        )]);
        assert_eq!(CardChanges::scan(&db).created, [sigil, added].into());
    }

    #[test]
    fn the_sources_of_a_hidden_transform_are_ordered_by_card_id() {
        let into = CardId::new(90);
        let db = db_of([30, 10, 20].map(|id| {
            let ability = Ability::new(Trigger::Fanfare, Effect::TransformThis(into));
            (CardId::new(id), vec![ability])
        }));
        let sources: Vec<CardId> = CardChanges::scan(&db).hand_sources[&into]
            .iter()
            .map(|s| s.source)
            .collect();
        assert_eq!(sources, [10, 20, 30].map(CardId::new));
    }

    #[test]
    fn a_transform_outside_the_cards_own_abilities_counts_as_a_target_but_not_as_a_source() {
        let into = CardId::new(90);
        let db = db_of([(
            CardId::new(10),
            vec![Ability::granted(
                Trigger::Fanfare,
                Effect::TransformThis(into),
            )],
        )]);
        let changes = CardChanges::scan(&db);
        assert!(changes.transformed.contains(&into));
        assert!(changes.hand_targets.contains(&into));
        assert!(!changes.hand_sources.contains_key(&into));
    }

    #[test]
    fn the_first_of_two_abilities_with_the_same_transform_target_is_counted() {
        let into = CardId::new(90);
        let boosted = Effect::If(
            Cond::XRaisedAtLeast(3),
            Box::new(Effect::TransformThis(into)),
        );
        let db = db_of([(
            CardId::new(10),
            vec![
                Ability::new(Trigger::spellboosted(), boosted),
                Ability::new(Trigger::Fanfare, Effect::TransformThis(into)),
            ],
        )]);
        assert_eq!(
            CardChanges::scan(&db).hand_sources[&into],
            vec![HandSource {
                source: CardId::new(10),
                trigger: Trigger::spellboosted(),
                required: 3,
            }]
        );
    }
}
