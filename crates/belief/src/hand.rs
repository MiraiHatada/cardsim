//! 手札で働く能力を、たどり直しの状態の上で働かせ直す。
//!
//! 能力の結果は相手の知識に無い。候補は、自分が選んだ手札で能力を働かせ直して同じ状態を作る。
//! 検査器も同じ計算で仮説を確かめるので、真の対局では記録の結果と一致する。ルールの fuzz が毎手確かめる。
//! 扱える効果は [`hand_effect_is_replayable`] が決める。全カードを `crates/cards/tests` の静的な検査が突き合わせる。

use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::effect::Target;
use cardsim_core::{
    CardDb, CardId, Cond, Effect, GrantReceiver, GrantShape, HandOrigin, HandPublic, InstanceId,
    ReserveCard, ReserveMutation, ReserveZone, Seat, UnordMap, Until, Zone,
};

use crate::{QueuedHandGroup, Reserve};

/// 手札で働く能力を働かせた結果の1段。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandStep {
    /// 起点グループの `index` 番の個体の状態を変える。
    Mutate { index: usize, op: ReserveMutation },
    /// 起点グループの `index` 番の個体 `id` が、手札で `into` に変身する。
    Transform {
        index: usize,
        id: InstanceId,
        into: CardId,
    },
}

/// `effect` を手札で働く能力として働かせ直せるか。
pub fn hand_effect_is_replayable(effect: &Effect) -> bool {
    match effect {
        Effect::If(cond, inner) => cond_is_public(cond) && hand_effect_is_replayable(inner),
        Effect::Afterwards(inner) => hand_effect_is_replayable(inner),
        // 段を並べた効果は、どの段も働かせ直せればよい。
        Effect::Seq(steps) => steps.iter().all(hand_effect_is_replayable),
        Effect::ModifyCost(Target::This, _)
        | Effect::SetCost(Target::This, _)
        | Effect::ModifyCostUntilEndOfTurn(Target::This, _)
        | Effect::SetCostUntilEndOfTurn(Target::This, _)
        | Effect::Buff(Target::This, _, _)
        | Effect::SwapStats(Target::This)
        | Effect::RaiseX(_)
        | Effect::TransformThis(_) => true,
        Effect::Grant(Target::This, _) => matches!(
            effect.grant_shape(GrantReceiver::Reserve),
            Some(GrantShape::ReserveKeywords(_))
        ),
        _ => false,
    }
}

fn cond_is_public(cond: &Cond) -> bool {
    match cond {
        Cond::Not(inner) => cond_is_public(inner),
        Cond::OwnLeaderLifeAtMost(_) | Cond::ComboAtLeast(_) | Cond::XRaisedAtLeast(_) => true,
        _ => false,
    }
}

fn cond_holds(cond: &Cond, public: HandPublic, x_raised: u8) -> bool {
    match cond {
        Cond::Not(inner) => !cond_holds(inner, public, x_raised),
        Cond::OwnLeaderLifeAtMost(n) => public.leader_life <= *n,
        Cond::ComboAtLeast(n) => public.combo >= *n,
        Cond::XRaisedAtLeast(n) => x_raised >= *n,
        _ => false,
    }
}

/// 条件を満たす効果の操作。効果が操作を持たなければ空。
/// `public` は条件が決まる時点の公開値。「その後、」に続く条件は能力が働く時点の公開値 `resolved` で判定する [rule:resolve.afterwards]。
/// `RaiseX` で `x_raised` を更新し、後の段の条件を更新後の値で判定する [rule:spellboost.x-raised]。
fn fired(
    effect: &Effect,
    public: HandPublic,
    resolved: HandPublic,
    x_raised: &mut u8,
    controller: Seat,
) -> Vec<Fired> {
    match effect {
        Effect::If(cond, inner) if cond_holds(cond, public, *x_raised) => {
            fired(inner, public, resolved, x_raised, controller)
        }
        Effect::Afterwards(inner) => fired(inner, resolved, resolved, x_raised, controller),
        Effect::Seq(steps) => steps
            .iter()
            .flat_map(|step| fired(step, public, resolved, x_raised, controller))
            .collect(),
        Effect::RaiseX(n) => {
            *x_raised = x_raised.saturating_add(*n);
            vec![Fired::Op(ReserveMutation::RaiseX(*n))]
        }
        Effect::ModifyCost(Target::This, n) => vec![Fired::Op(ReserveMutation::AddCost(*n))],
        Effect::SetCost(Target::This, n) => vec![Fired::Op(ReserveMutation::SetCost(*n))],
        Effect::ModifyCostUntilEndOfTurn(Target::This, n) => {
            let seat = Until::EndOfTurn
                .expiry_seat(public.active, controller)
                .expect("an until-turn-end change has an expiry seat");
            vec![Fired::Op(ReserveMutation::AddCostUntil { n: *n, seat })]
        }
        Effect::SetCostUntilEndOfTurn(Target::This, n) => {
            let seat = Until::EndOfTurn
                .expiry_seat(public.active, controller)
                .expect("an until-turn-end change has an expiry seat");
            vec![Fired::Op(ReserveMutation::SetCostUntil { n: *n, seat })]
        }
        Effect::Buff(Target::This, atk, life) => vec![Fired::Op(ReserveMutation::Buff {
            atk: *atk,
            life: *life,
        })],
        // 手札のカードの攻撃力と体力の交換 [rule:stats.swap-hand]。
        Effect::SwapStats(Target::This) => vec![Fired::Op(ReserveMutation::SwapStats)],
        Effect::Grant(Target::This, _) => {
            let Some(GrantShape::ReserveKeywords(keywords)) =
                effect.grant_shape(GrantReceiver::Reserve)
            else {
                return Vec::new();
            };
            vec![Fired::Op(ReserveMutation::GrantKeywords(keywords))]
        }
        Effect::TransformThis(into) => vec![Fired::Transform(*into)],
        _ => Vec::new(),
    }
}

enum Fired {
    Op(ReserveMutation),
    Transform(CardId),
}

/// 選択肢の効果が、手札の `target` の個体に与える変化。隠れた選択の引き直しと検査で使う [rule:visible.random-option-hidden]。
/// 候補が決められない形（ほかの当て先・評価しない条件・知らない効果）は `None`。
/// `owner` は選択肢の持ち主の席、`active` は選択肢が働いたときの手番の席。
fn option_mutations(
    effect: &Effect,
    target: &Target,
    owner: Seat,
    active: Option<Seat>,
) -> Option<Vec<ReserveMutation>> {
    match effect {
        Effect::Seq(steps) => {
            let mut out = Vec::new();
            for step in steps {
                out.extend(option_mutations(step, target, owner, active)?);
            }
            Some(out)
        }
        // 条件を評価しないので、`If` は引き直せない形とする。
        Effect::If(..) => None,
        Effect::Grant(to, _) if to == target => match effect.grant_shape(GrantReceiver::Reserve) {
            Some(GrantShape::ReserveKeywords(keywords)) => {
                Some(vec![ReserveMutation::GrantKeywords(keywords)])
            }
            _ => None,
        },
        Effect::Buff(t, atk, life) if t == target => Some(vec![ReserveMutation::Buff {
            atk: *atk,
            life: *life,
        }]),
        Effect::SwapStats(t) if t == target => Some(vec![ReserveMutation::SwapStats]),
        Effect::ModifyCost(t, n) if t == target => Some(vec![ReserveMutation::AddCost(*n)]),
        Effect::SetCost(t, n) if t == target => Some(vec![ReserveMutation::SetCost(*n)]),
        Effect::ModifyCostUntilEndOfTurn(t, n) if t == target => {
            let seat = Until::EndOfTurn
                .expiry_seat(active, owner)
                .expect("an until-turn-end change has an expiry seat");
            Some(vec![ReserveMutation::AddCostUntil { n: *n, seat }])
        }
        Effect::SetCostUntilEndOfTurn(t, n) if t == target => {
            let seat = Until::EndOfTurn
                .expiry_seat(active, owner)
                .expect("an until-turn-end change has an expiry seat");
            Some(vec![ReserveMutation::SetCostUntil { n: *n, seat }])
        }
        Effect::LoseLastWords(t) if t == target => Some(vec![ReserveMutation::LoseLastWords]),
        _ => None,
    }
}

/// 結果を隠す選択肢の効果を、候補が引き直せるか [rule:visible.random-option-hidden]。
/// 当て先は `Target::Added` だけ。`crates/cards/tests/reserve_routes.rs` が、スクリプトの `Owner` の選択肢がすべてこれを満たすことを確かめる。
pub fn option_effect_is_replayable(effect: &Effect) -> bool {
    option_mutations(effect, &Target::Added, Seat::First, Some(Seat::First))
        .is_some_and(|changes| !changes.is_empty())
}

/// 結果を隠す選択肢が `target` のカードに与える変化。`options` と同じ並び。
/// 候補の引き直しと検査の突き合わせは、この関数の返す変化だけを使う [rule:visible.random-option-hidden]。
/// 引き直せない形は、静的な検査がカードのスクリプトで落とす。ここでは変化が無いものとする。
pub(crate) fn option_changes(
    options: &[Effect],
    target: &Target,
    owner: Seat,
    active: Option<Seat>,
) -> Vec<Vec<ReserveMutation>> {
    options
        .iter()
        .map(|option| option_mutations(option, target, owner, active).unwrap_or_default())
        .collect()
}

/// 働かせ直しの途中で変えた個体。`None` は変身で手札の個体が別のカードになったもの。
type ChangedCards = UnordMap<InstanceId, Option<(ReserveZone, ReserveCard)>>;

/// 起点グループの能力を、スナップショットの左から文面の順に働かせた結果。
/// 前の段の結果を後の段の判定が読むので、変わった個体だけを手元に複製して進める。
pub(crate) fn steps(
    db: &CardDb,
    reserve: &Reserve,
    queued: &QueuedHandGroup,
    resolved: HandPublic,
) -> Vec<HandStep> {
    steps_inner(db, reserve, queued, resolved).0
}

/// `steps` の本体。働かせた後の個体も返す（検査で `Game` の結果と比べる）。
fn steps_inner(
    db: &CardDb,
    reserve: &Reserve,
    queued: &QueuedHandGroup,
    resolved: HandPublic,
) -> (Vec<HandStep>, ChangedCards) {
    // ターン終了時の条件は積んだ時点で決める [rule:turn-end.settled]。
    let public = match queued.origin {
        HandOrigin::OwnTurnEnd { .. } => queued.public,
        _ => resolved,
    };
    let mut out = Vec::new();
    let mut changed: ChangedCards = UnordMap::new();
    for (index, &(id, card)) in queued.snapshot.iter().enumerate() {
        for (_, ability) in db.get(card).card_abilities() {
            let state = match changed.get(&id) {
                Some(state) => state.clone(),
                None => reserve.get(id).map(|(zone, c)| (zone, c.clone())),
            };
            let zone = match state {
                Some((ReserveZone::Hand, _)) => Zone::HAND,
                Some((ReserveZone::Deck, _)) => Zone::DECK,
                None => Zone::HAND,
            };
            if !queued.origin.fires(
                db,
                id,
                queued.controller,
                queued.actor,
                zone,
                ability.trigger,
            ) {
                continue;
            }
            // 能力を解決できるかの判定は `Game::resolve_queued` と同じ。
            // 手札で働く能力は、変身を含め、本人が手札かデッキにあれば働く [rule:in-hand.held-at-resolve]。
            let in_reach = matches!(state, Some((ReserveZone::Hand | ReserveZone::Deck, _)));
            if !in_reach {
                continue;
            }
            let mut x_raised = match &state {
                Some((_, c)) if ability.trigger.is_spellboosted() => c.state().x_raised,
                _ => 0,
            };
            for step in fired(
                &ability.effect,
                public,
                resolved,
                &mut x_raised,
                queued.controller,
            ) {
                match step {
                    Fired::Op(op) => {
                        // 同じ能力の後の段は、前の段が変えた後の状態に当てる（`Seq` の順序）。
                        let current = changed.get(&id).cloned().unwrap_or_else(|| state.clone());
                        if let Some((zone, mut c)) = current {
                            c.apply_mutation(db, zone, &op);
                            changed.insert(id, Some((zone, c)));
                        }
                        out.push(HandStep::Mutate { index, op });
                    }
                    Fired::Transform(into) => {
                        changed.insert(id, None);
                        out.push(HandStep::Transform { index, id, into });
                    }
                }
            }
        }
    }
    (out, changed)
}

#[cfg(test)]
mod tests {
    use alloc::boxed::Box;
    use alloc::string::ToString;

    use super::*;
    use cardsim_core::effect::{Event, Target};
    use cardsim_core::{
        Ability, Action, Actor, CardDef, CardKind, Game, HandPublic, Keywords, Seat, Tribes,
        Trigger, Value, Watch,
    };

    /// 隠れた選択肢の「ターン終了まで」のコストの変化は、持ち主ではなく、働いた時の手番の席で切れる [rule:grant.expiry-seat]。
    #[test]
    fn a_hidden_option_until_turn_end_cost_expires_on_the_active_seat() {
        let options = [Effect::ModifyCostUntilEndOfTurn(Target::Added, -1)];
        let changes = option_changes(&options, &Target::Added, Seat::First, Some(Seat::Second));
        assert_eq!(
            changes,
            vec![vec![ReserveMutation::AddCostUntil {
                n: -1,
                seat: Seat::Second
            }]]
        );
    }
    /// 結果を隠す選択肢の形を縛る判定 [rule:visible.random-option-hidden]。
    /// 引き直す計算（`option_mutations`）と同じ `match` が、当て先と効果の種類を決める。
    #[test]
    fn only_options_that_change_the_added_cards_are_replayable() {
        let keyword = || Effect::Grant(Target::Added, Keywords::BANE.into());
        assert!(option_effect_is_replayable(&keyword()));
        assert!(option_effect_is_replayable(&Effect::Seq(vec![
            keyword(),
            Effect::Buff(Target::Added, 1, 0),
            Effect::LoseLastWords(Target::Added),
        ])));
        // 当て先が、手札に加えたカードではない。
        assert!(!option_effect_is_replayable(&Effect::Buff(
            Target::This,
            1,
            0
        )));
        assert!(!option_effect_is_replayable(&Effect::Seq(vec![
            keyword(),
            Effect::Grant(Target::This, Keywords::WARD.into()),
        ])));
        // 条件は評価しない。
        assert!(!option_effect_is_replayable(&Effect::If(
            Cond::ComboAtLeast(1),
            Box::new(keyword()),
        )));
        // 加えたカードに変化を作らない効果。
        assert!(!option_effect_is_replayable(&Effect::Draw(Value::Const(1))));
        assert!(!option_effect_is_replayable(&Effect::Seq(Vec::new())));
    }

    /// `Seq` の段は前の段の結果の状態に当てる。
    /// `SwapStats` の後の `Buff` と、その後のもう一方の手札の能力（コスト-1）の結果が、`Game` の解決と同じになる。
    #[test]
    fn a_sequence_applies_its_steps_in_order_like_the_game() {
        let mut db = CardDb::new();
        let hand = CardId::new(1);
        let clue = CardId::new(2);
        let filler = CardId::new(3);
        db.insert(CardDef {
            id: hand,
            name: "hand card".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 1,
            abilities: vec![
                Ability::new(
                    Trigger::On(
                        Watch::on(Event::Engaged)
                            .by(Actor::Ally)
                            .at(Zone::HAND)
                            .kind(CardKind::Amulet)
                            .tribe(Tribes::CLUE),
                    ),
                    Effect::Seq(vec![
                        Effect::SwapStats(Target::This),
                        Effect::Buff(Target::This, 1, 0),
                    ]),
                ),
                Ability::new(
                    Trigger::On(
                        Watch::on(Event::Engaged)
                            .by(Actor::Ally)
                            .at(Zone::HAND)
                            .kind(CardKind::Amulet)
                            .tribe(Tribes::CLUE),
                    ),
                    Effect::ModifyCost(Target::This, -1),
                ),
            ],
            ..Default::default()
        });
        db.insert(CardDef {
            id: clue,
            name: "clue amulet".to_string(),
            kind: CardKind::Amulet,
            cost: 0,
            tribes: Tribes::CLUE,
            abilities: vec![Ability::new(Trigger::Engage(0), Effect::Seq(vec![]))],
            ..Default::default()
        });
        db.insert(CardDef {
            id: filler,
            name: "filler".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });

        let id = InstanceId(10_000);
        let mut game = Game::new(&db, [vec![filler; 40], vec![filler; 40]], 1).expect("decks");
        game.step(&db, Action::Mulligan { swap: 0 }).unwrap();
        game.step(&db, Action::Mulligan { swap: 0 }).unwrap();
        {
            let p = &mut game.players[Seat::First.index()];
            p.hand = vec![ReserveCard::new(id, clue)];
            p.pp = 0;
            p.max_pp = 0;
        }
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.players[Seat::First.index()].hand = vec![ReserveCard::new(id, hand)];
        game.step(&db, Action::Engage { unit: 0 }).unwrap();
        let played = &game.players[Seat::First.index()].hand[0];
        assert_eq!(
            (
                played.state().atk_mod,
                played.state().life_mod,
                played.state().cost.permanent()
            ),
            (0, 1, -1),
            "core: swap 2/1 to 1/2, +1/+0 makes 2/2, then cost -1"
        );

        let reserve = Reserve {
            hand: vec![ReserveCard::new(id, hand)],
            deck: Vec::new(),
        };
        let public = HandPublic {
            leader_life: 20,
            combo: 0,
            active: Some(Seat::First),
        };
        let queued = QueuedHandGroup {
            controller: Seat::First,
            origin: HandOrigin::AllyAmuletEngaged {
                card: clue,
                tribes: db.get(clue).tribes,
            },
            snapshot: vec![(id, hand)],
            actor: None,
            public,
        };
        let (_, changed) = steps_inner(&db, &reserve, &queued, public);
        let replayed = changed
            .get(&id)
            .and_then(core::clone::Clone::clone)
            .map(|(_, card)| card)
            .expect("the hand card changed");
        assert_eq!(
            (
                replayed.state().atk_mod,
                replayed.state().life_mod,
                replayed.state().cost.permanent()
            ),
            (0, 1, -1),
            "the replay applies the steps in order"
        );
        assert_eq!(replayed.state(), played.state());
    }

    /// ターン終了時の能力でも、「その後、」に続く条件は処理待ちに積んだ時点ではなく能力が働く時点の値で判定する [rule:resolve.afterwards]。
    #[test]
    fn a_condition_after_afterwards_reads_the_resolved_values_at_turn_end() {
        let turn_end = |effect| {
            let mut db = CardDb::new();
            let hand = CardId::new(1);
            db.insert(CardDef {
                id: hand,
                kind: CardKind::Follower,
                abilities: vec![Ability::new(
                    Watch::on(Event::TurnEnd(cardsim_core::TurnSide::Own)).at(Zone::HAND),
                    effect,
                )],
                ..Default::default()
            });
            let id = InstanceId(10_002);
            let reserve = Reserve {
                hand: vec![ReserveCard::new(id, hand)],
                deck: Vec::new(),
            };
            let at = |combo| HandPublic {
                leader_life: 20,
                combo,
                active: Some(Seat::First),
            };
            let queued = QueuedHandGroup {
                controller: Seat::First,
                origin: HandOrigin::OwnTurnEnd {
                    settled: Vec::new(),
                },
                snapshot: vec![(id, hand)],
                actor: None,
                public: at(0),
            };
            steps(&db, &reserve, &queued, at(3)).len()
        };
        let when = || {
            Effect::If(
                Cond::ComboAtLeast(3),
                Box::new(Effect::ModifyCost(Target::This, -1)),
            )
        };
        assert_eq!(turn_end(when()), 0);
        assert_eq!(turn_end(Effect::Afterwards(Box::new(when()))), 1);
    }

    /// 手札だけで働く【スペルブースト時】も自身のXの増加分で条件を判定する。
    #[test]
    fn a_narrowed_spellboost_watch_reads_the_raised_x() {
        let mut db = CardDb::new();
        let hand = CardId::new(1);
        db.insert(CardDef {
            id: hand,
            name: "narrowed spellboost hand card".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            abilities: vec![Ability::new(
                Watch::on(Event::Spellboosted).at(Zone::HAND),
                Effect::If(
                    Cond::XRaisedAtLeast(2),
                    Box::new(Effect::Buff(Target::This, 1, 1)),
                ),
            )],
            ..Default::default()
        });
        let id = InstanceId(10_001);
        let mut card = ReserveCard::new(id, hand);
        card.state_mut().x_raised = 2;
        let reserve = Reserve {
            hand: vec![card],
            deck: Vec::new(),
        };
        let public = HandPublic {
            leader_life: 20,
            combo: 0,
            active: Some(Seat::First),
        };
        let queued = QueuedHandGroup {
            controller: Seat::First,
            origin: HandOrigin::Spellboosted,
            snapshot: vec![(id, hand)],
            actor: Some(id),
            public,
        };
        let (_, changed) = steps_inner(&db, &reserve, &queued, public);
        let replayed = changed
            .get(&id)
            .and_then(core::clone::Clone::clone)
            .map(|(_, card)| card)
            .expect("the hand card changed");
        assert_eq!(
            (replayed.state().atk_mod, replayed.state().life_mod),
            (1, 1)
        );
    }
}
