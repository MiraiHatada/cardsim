//! 起きたことを逐次畳んで求める履歴の値（`Tally`）。

use alloc::vec::Vec;

use crate::card::{CardId, CardKind, Tribes};
use crate::moments::AttackTarget;
use crate::occurrence::Occurrence;
use crate::state::Seat;

/// 履歴を読んだ値。公開の出来事が同じなら、非公開の事実が違っても等しい。
///
/// `Game::commit` が両プレイヤーの [`Tally::fold`] に同じ `Occurrence` を渡す。
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Tally {
    /// 【連携】の数。このバトル中にこのプレイヤーの場に出たフォロワーを数える。
    pub followers_entered: u16,
    /// このバトル中に自分の場に出たカードXの枚数（(card:10931110)）。
    /// このプレイヤーの場に出たフォロワーの枚数をカードIDごとに持ち、初めて出た順に並べる。同名は同じカードID [fact:card-id.same-name]。
    /// 場の上限で出られなかったフォロワーと変身は数えない [rule:count.same-name-entered]。
    /// カードIDごとの数で持つのは、場に出たカードの履歴を全部持たずに済むため。
    pub entered_by_card: Vec<(CardId, u16)>,
    /// 自分の場に出たアーティファクトフォロワーの種類。
    /// トークンも含め、同名のカードは最初の1枚だけを記録する [rule:count.artifact-kinds-tokens] [fact:card-id.same-name]。
    pub artifacts_entered: Vec<CardId>,
    /// フォロワーのバトル通算の進化回数。効果による進化も超進化も数える [rule:ougi.battle-evolve-count]。
    pub battle_evolves: u16,
    /// バトル中にプレイした形の元のコストの集合。ビットnがコストn（15以上はビット15）。
    pub played_original_costs: u16,
    /// このバトルで破壊された自分のフォロワーを、トークンも含めて破壊順に並べる [rule:count.destroyed-tokens]。
    /// 消滅したカードや捨てたカードは含めない [rule:count.destroyed-scope]。
    /// 破壊されたフォロワーを使う効果が読む。
    /// `Effect::Reanimate`・`Effect::SummonDestroyedFollowers`・`Effect::AddDestroyedCopies`・`Effect::AddDestroyedHighestCostToDeck` が対象。
    pub destroyed_followers: Vec<CardId>,
    /// このターンに破壊された自分のフォロワーを破壊順に並べる。どちらのターンが始まっても空にする。
    /// このターンに破壊された自分の（タイプ）フォロワーの元の攻撃力と体力の合計（(card:90034120) 《FAQ:s99nerwk4》）に使う。
    /// 元の攻撃力と体力はカード定義から引けるので、カードIDだけを残す。
    pub destroyed_followers_this_turn: Vec<CardId>,
    /// このバトルで破壊された自分のアミュレットを破壊順に並べる。
    /// `Effect::SummonDestroyedAmulets` が場に出すカードを選ぶために読む。
    pub destroyed_amulets: Vec<CardId>,
    /// 自分のフォロワーがこのターンの間に攻撃したか。このプレイヤーのフォロワーが攻撃を宣言したときに立てる。
    /// その後にフォロワーが場を離れても下げない [rule:combat.rest]。このプレイヤーのターンの開始で下げる。
    pub follower_attacked_this_turn: bool,
    /// このプレイヤーのフォロワーがこのターンに相手のリーダーを攻撃した。
    pub attacked_leader_this_turn: bool,
    /// このプレイヤーのフォロワーが前の自分のターンに相手のリーダーを攻撃した（「直前の自分のターンに…リーダーを攻撃していた」）。
    pub attacked_leader_last_turn: bool,
    /// このプレイヤーのリーダーがこのターン中にダメージを受けた。0ダメージも数える [rule:damage.leader-damaged-zero]。
    /// どちらのプレイヤーのターンが始まっても `false` に戻す [rule:damage.leader-damaged-this-turn]。
    pub leader_damaged_this_turn: bool,
    /// このターンに【アクト】した自分のアミュレットのタイプの和。場を離れたアミュレットの分も残す。
    /// 未アクトなら `None`。タイプを持たないアミュレットだけをアクトしたなら `Some(Tribes::NONE)`。
    /// `Cond::ActedAmuletThisTurn` は、タイプ指定が無ければ `Some` か、あれば和と指定のタイプが重なるかを判定する [rule:amulet.act-this-turn]。
    /// どちらのプレイヤーのターンが始まっても `None` に戻す。
    pub engaged_amulets_this_turn: Option<Tribes>,
}

impl Tally {
    /// 起きたことを `me` の `Tally` に畳む。
    ///
    /// `TurnStarted` は両者の破壊と【アクト】のターン内の履歴を初期化する。攻撃の印はターンを始めたプレイヤーの分だけ戻す。
    pub(crate) fn fold(&mut self, me: Seat, occurrence: &Occurrence<'_>) {
        match occurrence {
            Occurrence::Played {
                seat,
                original_cost,
                ..
            } if *seat == me => {
                self.played_original_costs |= 1 << (*original_cost).min(15);
            }
            Occurrence::Evolved { seat, .. } if *seat == me => {
                self.battle_evolves = self.battle_evolves.saturating_add(1);
            }
            Occurrence::Entered {
                seat,
                card,
                kind,
                tribes,
                ..
            } if *seat == me => {
                if *kind == CardKind::Follower {
                    // このバトルで場に出たフォロワーの数（【連携】）。
                    // 場の上限で出られなかったものは `summon` が `arrive` を通らないので数えない [rule:rally.overflow-not-counted]。
                    self.followers_entered = self.followers_entered.saturating_add(1);
                    // このバトル中に自分の場に出たカードXの枚数。場に出たものだけを数える。
                    // 場の上限で出られなかったものは `summon` が `arrive` を通さず、変身も通さない [rule:count.same-name-entered]。
                    // 同名は同じカードIDなので、カードIDごとに数えれば読む側は同じカードIDの項目を読む [fact:card-id.same-name]。
                    match self.entered_by_card.iter_mut().find(|(c, _)| *c == *card) {
                        Some((_, n)) => *n = n.saturating_add(1),
                        None => self.entered_by_card.push((*card, 1)),
                    }
                    // このバトルで場に出たアーティファクトフォロワーの種類。
                    // 同名は同じカードIDなので、カードIDで1種類 [rule:count.artifact-kinds] [fact:card-id.same-name]。
                    // 場の上限で出られなかったものは `arrive` を通らないので数えない。
                    if tribes.matches(Tribes::ARTIFACT) && !self.artifacts_entered.contains(card) {
                        self.artifacts_entered.push(*card);
                    }
                }
            }
            Occurrence::LeaderDamaged { seat, .. } if *seat == me => {
                self.leader_damaged_this_turn = true;
            }
            Occurrence::Attacked { seat, target, .. } if *seat == me => {
                self.follower_attacked_this_turn = true;
                if *target == AttackTarget::Leader {
                    self.attacked_leader_this_turn = true;
                }
            }
            Occurrence::Destroyed {
                seat,
                card,
                follower,
                ..
            } if *seat == me => {
                if *follower {
                    self.destroyed_followers.push(*card);
                    // このターンに破壊された自分の（タイプ）フォロワーの元の攻撃力と体力の合計（(card:90034120)）。
                    // ターンの切り替わりで消える（`start_turn`）。
                    self.destroyed_followers_this_turn.push(*card);
                } else {
                    self.destroyed_amulets.push(*card);
                }
            }
            Occurrence::Engaged { seat, tribes, .. } if *seat == me => {
                self.engaged_amulets_this_turn = Some(
                    self.engaged_amulets_this_turn
                        .map_or(*tribes, |sum| sum.union(*tribes)),
                );
            }
            Occurrence::TurnStarted { seat } => {
                self.destroyed_followers_this_turn.clear();
                self.engaged_amulets_this_turn = None;
                self.leader_damaged_this_turn = false;
                if *seat == me {
                    self.follower_attacked_this_turn = false;
                    self.attacked_leader_last_turn =
                        core::mem::take(&mut self.attacked_leader_this_turn);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Keywords;
    use crate::card::Class;
    use crate::state::InstanceId;
    use crate::trace::PublicPlay;
    use alloc::vec;

    const OWN: Seat = Seat::First;
    const OTHER: Seat = Seat::Second;

    fn played(seat: Seat, original_cost: u8) -> Occurrence<'static> {
        Occurrence::Played {
            seat,
            id: InstanceId(1),
            card: CardId::new(1),
            kind: CardKind::Follower,
            class: Class::Forest,
            tribes: Tribes::NONE,
            played: PublicPlay {
                paid: 0,
                enhance: 0,
                played_as: None,
                entry: None,
            },
            original_cost,
        }
    }

    fn evolved(seat: Seat) -> Occurrence<'static> {
        Occurrence::Evolved {
            seat,
            unit: InstanceId(1),
            super_evolve: false,
            card: CardId::new(1),
            kind: CardKind::Follower,
            class: Class::Forest,
            tribes: Tribes::NONE,
            keywords: Keywords::NONE,
            hand_mutated: &[],
        }
    }

    fn entered(seat: Seat, card: CardId, kind: CardKind, tribes: Tribes) -> Occurrence<'static> {
        Occurrence::Entered {
            seat,
            unit: InstanceId(1),
            card,
            kind,
            class: Class::Forest,
            tribes,
            keywords: Keywords::NONE,
            super_evolved: false,
            rekey: None,
            leave: None,
        }
    }

    fn attacked(seat: Seat, target: AttackTarget) -> Occurrence<'static> {
        Occurrence::Attacked {
            seat,
            attacker: InstanceId(1),
            target,
            card: CardId::new(1),
            kind: CardKind::Follower,
            class: Class::Forest,
            tribes: Tribes::NONE,
            keywords: Keywords::NONE,
            super_evolved: false,
            ambushed: false,
        }
    }

    fn destroyed(seat: Seat, card: CardId, follower: bool) -> Occurrence<'static> {
        Occurrence::Destroyed {
            seat,
            unit: InstanceId(1),
            card,
            follower,
            kind: if follower {
                CardKind::Follower
            } else {
                CardKind::Amulet
            },
            class: Class::Forest,
            tribes: Tribes::NONE,
            keywords: Keywords::NONE,
            super_evolved: false,
        }
    }

    fn engaged(seat: Seat, tribes: Tribes) -> Occurrence<'static> {
        Occurrence::Engaged {
            seat,
            card: CardId::new(1),
            kind: CardKind::Amulet,
            class: Class::Forest,
            tribes,
            keywords: Keywords::NONE,
        }
    }

    fn turn_started(seat: Seat) -> Occurrence<'static> {
        Occurrence::TurnStarted { seat }
    }

    #[test]
    fn played_records_the_original_cost_for_the_acting_seat() {
        let mut own = Tally::default();
        own.fold(OWN, &played(OWN, 4));
        assert_eq!(own.played_original_costs, 1 << 4);
        own.fold(OWN, &played(OWN, 20));
        assert_eq!(own.played_original_costs, (1 << 4) | (1 << 15));

        let mut other = Tally::default();
        other.fold(OTHER, &played(OWN, 4));
        assert_eq!(other.played_original_costs, 0);
    }

    #[test]
    fn evolved_increments_battle_evolves_for_the_acting_seat() {
        let mut own = Tally::default();
        own.fold(OWN, &evolved(OWN));
        own.fold(OWN, &evolved(OWN));
        assert_eq!(own.battle_evolves, 2);

        let mut other = Tally::default();
        other.fold(OTHER, &evolved(OWN));
        assert_eq!(other.battle_evolves, 0);
    }

    #[test]
    fn entered_follower_counts_rally_named_entries_and_artifact_kinds() {
        let mut own = Tally::default();
        own.fold(
            OWN,
            &entered(OWN, CardId::new(10), CardKind::Follower, Tribes::NONE),
        );
        own.fold(
            OWN,
            &entered(OWN, CardId::new(20), CardKind::Follower, Tribes::ARTIFACT),
        );
        own.fold(
            OWN,
            &entered(OWN, CardId::new(10), CardKind::Follower, Tribes::NONE),
        );
        own.fold(
            OWN,
            &entered(OWN, CardId::new(20), CardKind::Follower, Tribes::ARTIFACT),
        );
        assert_eq!(own.followers_entered, 4);
        assert_eq!(
            own.entered_by_card,
            vec![(CardId::new(10), 2), (CardId::new(20), 2)]
        );
        assert_eq!(own.artifacts_entered, vec![CardId::new(20)]);

        let mut other = Tally::default();
        other.fold(
            OTHER,
            &entered(OWN, CardId::new(20), CardKind::Follower, Tribes::ARTIFACT),
        );
        assert_eq!(other, Tally::default());
    }

    #[test]
    fn entered_non_follower_does_not_change_the_tally() {
        let mut own = Tally::default();
        own.fold(
            OWN,
            &entered(OWN, CardId::new(30), CardKind::Amulet, Tribes::ARTIFACT),
        );
        assert_eq!(own, Tally::default());
    }

    #[test]
    fn attacked_marks_the_attacking_seat_and_the_leader_target() {
        let mut own = Tally::default();
        own.fold(OWN, &attacked(OWN, AttackTarget::Unit(InstanceId(9))));
        assert!(own.follower_attacked_this_turn);
        assert!(!own.attacked_leader_this_turn);
        own.fold(OWN, &attacked(OWN, AttackTarget::Leader));
        assert!(own.attacked_leader_this_turn);

        let mut other = Tally::default();
        other.fold(OTHER, &attacked(OWN, AttackTarget::Leader));
        assert_eq!(other, Tally::default());
    }

    #[test]
    fn destroyed_counts_followers_and_amulets_for_the_owner_seat() {
        let mut own = Tally::default();
        own.fold(OWN, &destroyed(OWN, CardId::new(1), true));
        own.fold(OWN, &destroyed(OWN, CardId::new(2), false));
        own.fold(OWN, &destroyed(OWN, CardId::new(3), true));
        assert_eq!(
            own.destroyed_followers,
            vec![CardId::new(1), CardId::new(3)]
        );
        assert_eq!(
            own.destroyed_followers_this_turn,
            vec![CardId::new(1), CardId::new(3)]
        );
        assert_eq!(own.destroyed_amulets, vec![CardId::new(2)]);

        let mut other = Tally::default();
        other.fold(OTHER, &destroyed(OWN, CardId::new(1), true));
        assert_eq!(other, Tally::default());
    }

    #[test]
    fn banished_does_not_count_as_destroyed() {
        let mut own = Tally::default();
        own.fold(
            OWN,
            &Occurrence::Banished {
                seat: OWN,
                unit: InstanceId(1),
                card: CardId::new(1),
                kind: CardKind::Follower,
                class: Class::Forest,
                tribes: Tribes::NONE,
                keywords: Keywords::NONE,
                super_evolved: false,
            },
        );
        assert_eq!(own, Tally::default());
    }

    #[test]
    fn engaged_accumulates_amulet_tribes_for_the_acting_seat() {
        let mut own = Tally::default();
        own.fold(OWN, &engaged(OWN, Tribes::CLUE));
        assert_eq!(own.engaged_amulets_this_turn, Some(Tribes::CLUE));
        own.fold(OWN, &engaged(OWN, Tribes::EARTH_SIGIL));
        assert_eq!(
            own.engaged_amulets_this_turn,
            Some(Tribes::CLUE.union(Tribes::EARTH_SIGIL))
        );

        let mut other = Tally::default();
        other.fold(OTHER, &engaged(OWN, Tribes::CLUE));
        assert_eq!(other, Tally::default());
    }

    #[test]
    fn engaged_without_a_tribe_still_marks_the_amulet() {
        let mut own = Tally::default();
        assert_eq!(own.engaged_amulets_this_turn, None);
        own.fold(OWN, &engaged(OWN, Tribes::NONE));
        assert_eq!(own.engaged_amulets_this_turn, Some(Tribes::NONE));
        own.fold(OWN, &turn_started(OWN));
        assert_eq!(own.engaged_amulets_this_turn, None);
    }

    #[test]
    fn turn_started_clears_this_turn_values_for_both_seats_and_attack_flags_for_the_starter() {
        let mut other = Tally {
            destroyed_followers_this_turn: vec![CardId::new(1)],
            engaged_amulets_this_turn: Some(Tribes::CLUE),
            follower_attacked_this_turn: true,
            attacked_leader_this_turn: true,
            ..Default::default()
        };
        other.fold(OTHER, &turn_started(OWN));
        assert!(other.destroyed_followers_this_turn.is_empty());
        assert_eq!(other.engaged_amulets_this_turn, None);
        assert!(other.follower_attacked_this_turn);
        assert!(other.attacked_leader_this_turn);
        assert!(!other.attacked_leader_last_turn);

        let mut own = Tally {
            destroyed_followers_this_turn: vec![CardId::new(1)],
            engaged_amulets_this_turn: Some(Tribes::CLUE),
            follower_attacked_this_turn: true,
            attacked_leader_this_turn: true,
            ..Default::default()
        };
        own.fold(OWN, &turn_started(OWN));
        assert!(own.destroyed_followers_this_turn.is_empty());
        assert_eq!(own.engaged_amulets_this_turn, None);
        assert!(!own.follower_attacked_this_turn);
        assert!(!own.attacked_leader_this_turn);
        assert!(own.attacked_leader_last_turn);

        own.fold(OWN, &turn_started(OWN));
        assert!(!own.attacked_leader_last_turn);
    }

    #[test]
    fn turn_started_keeps_the_battle_long_values() {
        let mut tally = Tally {
            followers_entered: 3,
            entered_by_card: vec![(CardId::new(1), 3)],
            artifacts_entered: vec![CardId::new(2)],
            battle_evolves: 2,
            played_original_costs: 1 << 4,
            destroyed_followers: vec![CardId::new(1)],
            destroyed_amulets: vec![CardId::new(2)],
            ..Default::default()
        };
        let expected = tally.clone();
        tally.fold(OWN, &turn_started(OWN));
        assert_eq!(tally, expected);
    }
}
