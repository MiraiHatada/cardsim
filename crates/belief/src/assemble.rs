//! 仮説の隠れた値から候補の `Game` を組み立てる。候補の作り方に依らない部分。

use alloc::vec::Vec;

use cardsim_core::{BoardLoss, CardDb, CardId, Game, Held, InstanceId, ReserveCard, Rng, Seat};

use crate::knowledge::PlayerKnowledge;
use crate::public::{OpponentHidden, UnitPrivate, Zones};
use crate::{ApproxKind, Approximation};

/// 相手の隠れた値。`hand` と `deck` は進めた後の相手の手札と山札。
pub(crate) struct OpponentZones<'a> {
    pub hand: Vec<ReserveCard>,
    pub deck: Vec<ReserveCard>,
    pub banished: &'a [CardId],
    /// プレイして場に出た個体の隠れた欄。
    pub unit_private: &'a [(InstanceId, UnitPrivate)],
    /// 次に振る仮の個体ID。
    pub next_synth: u32,
    /// 相手だけが知る変身で次に使う個体ID。
    pub next_hidden: u32,
    /// 消滅したカードの不足分を補うための相手のデッキリスト。
    pub deck_kinds: &'a [CardId],
}

/// 公開の盤面と相手の隠れた値から `Game` を組み立てる。相手の手札とデッキの枚数が公開の枚数と違えば `None`。
pub(crate) fn assemble_game(
    db: &CardDb,
    knowledge: &PlayerKnowledge,
    zones: OpponentZones<'_>,
    seed: u64,
    rng: &mut Rng,
    approx: &mut Vec<Approximation>,
) -> Option<Game> {
    let observer = knowledge.seat();
    let opp = observer.other();
    let OpponentZones {
        hand,
        deck,
        banished,
        unit_private,
        next_synth,
        next_hidden,
        deck_kinds,
    } = zones;
    let events = knowledge.events().len();
    // 手札とデッキの枚数は公開。
    let public = &knowledge.board().players[opp.index()];
    if hand.len() != public.hand_len || deck.len() != public.deck_len {
        return None;
    }
    // 消滅した枚数は公開情報から分かる。不足分は相手のデッキリストから選ぶ。
    let want_banished = knowledge.board().players[opp.index()].banished_len;
    let mut banished = banished.to_vec();
    if banished.len() != want_banished {
        approx.push(Approximation {
            kind: ApproxKind::BanishedFilled,
            at: events,
        });
        banished.truncate(want_banished);
        while banished.len() < want_banished {
            banished.push(deck_kinds[rng.below(deck_kinds.len())]);
        }
    }
    let mut units = Vec::new();
    for u in &knowledge.board().players[opp.index()].board {
        // コピーは元の個体が手札で得た状態を引き継ぐ。
        let source = if u.copy_source == InstanceId::NONE {
            u.id
        } else {
            u.copy_source
        };
        if source == InstanceId::HAND_COPY {
            // 手札のどの個体をコピーしたかは見えないので、手札での変化は無いものとする。
            approx.push(Approximation {
                kind: ApproxKind::HandCopyState,
                at: events,
            });
        }
        let private = unit_private
            .iter()
            .find(|(id, _)| *id == source)
            .map(|(_, p)| p.clone())
            .unwrap_or_else(|| default_private(db, u.card));
        units.push((u.id, after_board_loss(db, u.card, private, u.board_loss)));
    }
    let next_id = next_synth
        .max(max_reserve_id(&hand, &deck))
        .max(knowledge.board().next_free_id());
    let hidden = OpponentHidden {
        zones: Zones {
            hand,
            deck,
            banished,
        },
        units,
        // 有効化は観測者に見えない。相手の手番が来たら、候補の側で有効化して使える [rule:extra-pp.arm-hidden]。
        extra_pp_armed: false,
        next_id,
        next_hidden_id: next_hidden,
    };
    Some(
        knowledge
            .board()
            .assemble(observer, knowledge.own(), &hidden, seed),
    )
}

fn max_reserve_id(hand: &[ReserveCard], deck: &[ReserveCard]) -> u32 {
    hand.iter()
        .chain(deck)
        .filter(|c| !c.id.is_hidden_alloc())
        .map(|c| c.id.0 + 1)
        .max()
        .unwrap_or(0)
}

/// 手札のカード `card` が場に出たときのユニットの隠れた欄。
pub(crate) fn private_of(db: &CardDb, card: &ReserveCard) -> UnitPrivate {
    let def = db.get(card.card());
    UnitPrivate {
        fused_kinds: card.fused_kinds() as u8,
        held: card.state().held & Held::of(def),
    }
}

/// 手札を経ずに場に出たユニットの隠れた欄。
fn default_private(db: &CardDb, card: CardId) -> UnitPrivate {
    UnitPrivate {
        fused_kinds: 0,
        held: Held::of(db.get(card)),
    }
}

/// 場に出たときの隠れた欄に、場で受けた公開の喪失を当てる。
fn after_board_loss(
    db: &CardDb,
    card: CardId,
    mut private: UnitPrivate,
    loss: BoardLoss,
) -> UnitPrivate {
    match loss {
        BoardLoss::None => {}
        BoardLoss::LastWords => {
            private.held = private.held.without(Held::of_last_words(db, card));
        }
        BoardLoss::All => {
            private.held = Held::NONE;
        }
    }
    private
}

/// 「それ」の対象を推測する [rule:referent.same-sentence]。
/// `opp` の手札に直前まで同じ方法で続けて入った個体を、同じ段で加えたカードとみなす。
/// ただし、1枚目が入る前にキューに積んだ手札の能力のまとまりを2枚目が入る前に解決した場合は、別の能力で加えたとみなす。
pub(crate) fn gathered_guess(completed: &[cardsim_core::Event], opp: Seat) -> Vec<InstanceId> {
    use cardsim_core::{Event, ReserveZone};

    let mut ids: Vec<InstanceId> = Vec::new();
    let mut way = None;
    // 逆順にたどって解決済みと分かったまとまりのうち、キューに積んだ出来事がまだ見つからないもの。
    let mut ended = Vec::new();
    for event in completed.iter().rev() {
        match event {
            Event::Enter {
                seat,
                zone: ReserveZone::Hand,
                cards,
                source,
                ..
            } if *seat == opp => {
                let found = core::mem::discriminant(source);
                if way.is_some_and(|way| way != found) || !ended.is_empty() {
                    break;
                }
                way = Some(found);
                ids.extend(cards.truth.iter().rev().copied());
            }
            Event::HandGroupResolved { group, .. } if way.is_some() => ended.push(*group),
            // 2枚の間にキューに積んで解決したまとまりは、1枚目への反応とみなす。
            Event::HandGroupQueued { group, .. } => ended.retain(|g| g != group),
            // 燃えた引きは手札に入らないだけで、「それ」のまとまりを区切らない [rule:referent.same-sentence]。
            Event::Burned { seat, .. } if *seat == opp => {}
            Event::HandGroupResolved { .. }
            | Event::Private { .. }
            | Event::Random { .. }
            | Event::Rekey { .. } => {}
            _ => break,
        }
    }
    ids.reverse();
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_core::{
        CardId, EnterSource, Event, GroupRef, HandOrigin, HandPublic, Latent, ReserveZone, SeatSet,
    };

    fn added(id: u32) -> Event {
        Event::Enter {
            group: GroupRef::public(id),
            seat: Seat::First,
            zone: ReserveZone::Hand,
            at: 0,
            source: EnterSource::Generated {
                card: CardId::new(1),
            },
            cards: Latent::new(alloc::vec![InstanceId(id)], SeatSet::ALL),
        }
    }

    const PUBLIC: HandPublic = HandPublic {
        leader_life: 20,
        combo: 0,
        active: None,
    };

    fn queued() -> Event {
        Event::HandGroupQueued {
            group: GroupRef::public(9),
            controller: Seat::First,
            origin: HandOrigin::Spellboosted,
            snapshot: Latent::new(Vec::new(), SeatSet::ALL),
            subject: None,
            public: PUBLIC,
        }
    }

    fn resolved() -> Event {
        Event::HandGroupResolved {
            group: GroupRef::public(9),
            controller: Seat::First,
            origin: HandOrigin::Spellboosted,
            public: PUBLIC,
        }
    }

    #[test]
    fn a_referent_stops_at_the_end_of_a_resolution_started_before_it() {
        // 1枚目の前にキューに積んだまとまりを2枚の間に解決すれば、「それ」は2枚目だけ。
        let events = [queued(), added(1), resolved(), added(2)];
        assert_eq!(gathered_guess(&events, Seat::First), [InstanceId(2)]);
    }

    #[test]
    fn a_referent_spans_a_reaction_to_its_first_card() {
        // 1枚目への反応の解決は、同じ段の区切りではない。
        let events = [added(1), queued(), resolved(), added(2)];
        assert_eq!(
            gathered_guess(&events, Seat::First),
            [InstanceId(1), InstanceId(2)]
        );
    }
}
