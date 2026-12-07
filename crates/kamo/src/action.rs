//! 指し手の行と [`Action`] の相互の変換。

use cardsim_core::{Action, CardId, Pick, Seat, Target};

use crate::hash::Hash;
use crate::record::{
    AttackRow, AttackTarget, BodyLine, ChoosePick, ChooseRow, EndRow, FuseRow, MulliganCards,
    MulliganRow, PlayRow, Row, UnitRow,
};
use crate::syntax::{CardValue, Position};

/// 指し手の行を作るときに盤面から引くカード。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionCard {
    /// 行動するプレイヤーの手札の位置。
    Hand(usize),
    /// 相手の場の位置。
    Enemy(usize),
    /// 行動するプレイヤーの場の位置。
    Ally(usize),
}

/// [`Action`] から指し手の行を作る。`hash` は `EndTurn` のときだけ渡す。
pub fn action_to_row(
    action: Action,
    seat: Seat,
    hash: Option<Hash>,
    card: &dyn Fn(ActionCard) -> CardId,
) -> BodyLine {
    assert_eq!(
        hash.is_some(),
        matches!(action, Action::EndTurn),
        "only an end row carries a hash"
    );
    let row = match action {
        Action::Mulligan { swap } => Row::Mulligan(MulliganRow {
            seat,
            cards: MulliganCards::Returned(
                (0..u8::BITS as usize)
                    .filter(|index| swap & (1u8 << index) != 0)
                    .map(Position::Index)
                    .collect(),
            ),
        }),
        Action::Play { hand } => Row::Play(PlayRow {
            hand: Position::Index(hand),
            card: CardValue::Id(card(ActionCard::Hand(hand))),
        }),
        Action::Attack { attacker, target } => Row::Attack(AttackRow {
            unit: Position::Index(attacker),
            card: CardValue::Id(card(ActionCard::Ally(attacker))),
            target: match target {
                Target::Leader => AttackTarget::Leader,
                Target::Follower(index) => AttackTarget::Follower {
                    position: Position::Index(index),
                    card: CardValue::Id(card(ActionCard::Enemy(index))),
                },
            },
        }),
        Action::Evolve { unit } => Row::Evolve(UnitRow {
            unit: Position::Index(unit),
            card: CardValue::Id(card(ActionCard::Ally(unit))),
        }),
        Action::SuperEvolve { unit } => Row::SuperEvolve(UnitRow {
            unit: Position::Index(unit),
            card: CardValue::Id(card(ActionCard::Ally(unit))),
        }),
        Action::Engage { unit } => Row::Engage(UnitRow {
            unit: Position::Index(unit),
            card: CardValue::Id(card(ActionCard::Ally(unit))),
        }),
        Action::Fuse { hand } => Row::Fuse(FuseRow {
            hand: Position::Index(hand),
            card: CardValue::Id(card(ActionCard::Hand(hand))),
        }),
        Action::Choose(pick) => Row::Choose(ChooseRow {
            pick: match pick {
                Pick::Enemy(index) => ChoosePick::Enemy {
                    position: Position::Index(index),
                    card: CardValue::Id(card(ActionCard::Enemy(index))),
                },
                Pick::Ally(index) => ChoosePick::Ally {
                    position: Position::Index(index),
                    card: CardValue::Id(card(ActionCard::Ally(index))),
                },
                Pick::Hand(index) => ChoosePick::Hand {
                    position: Position::Index(index),
                    card: CardValue::Id(card(ActionCard::Hand(index))),
                },
                Pick::Mode(index) => ChoosePick::Mode(u32::try_from(index).unwrap_or(u32::MAX)),
                Pick::EnemyLeader => ChoosePick::EnemyLeader,
                Pick::Done => ChoosePick::Done,
            },
        }),
        Action::ArmExtraPp => Row::ArmExtraPp,
        Action::EndTurn => Row::End(EndRow { hash }),
    };
    BodyLine::new(row)
}

/// 指し手の行から [`Action`] を取り出す。指し手でない行は `None`。
pub fn row_to_action(line: &BodyLine) -> Option<Action> {
    line.action()
}

impl BodyLine {
    /// 指し手の行の [`Action`]。指し手でない行と、位置かカードの値が具体的でない行は `None`。
    pub fn action(&self) -> Option<Action> {
        Some(match &self.row {
            Row::Mulligan(mulligan) => {
                let MulliganCards::Returned(returns) = &mulligan.cards else {
                    return None;
                };
                let mut swap = 0u8;
                for &position in returns {
                    let Position::Index(position) = position else {
                        return None;
                    };
                    let bit = 1u8.checked_shl(u32::try_from(position).ok()?)?;
                    swap |= bit;
                }
                Action::Mulligan { swap }
            }
            Row::Play(play) => {
                concrete(play.card)?;
                Action::Play {
                    hand: index(play.hand)?,
                }
            }
            Row::Attack(attack) => {
                concrete(attack.card)?;
                Action::Attack {
                    attacker: index(attack.unit)?,
                    target: match attack.target {
                        AttackTarget::Leader => Target::Leader,
                        AttackTarget::Follower { position, card } => {
                            concrete(card)?;
                            Target::Follower(index(position)?)
                        }
                    },
                }
            }
            Row::Evolve(unit) => {
                concrete(unit.card)?;
                Action::Evolve {
                    unit: index(unit.unit)?,
                }
            }
            Row::SuperEvolve(unit) => {
                concrete(unit.card)?;
                Action::SuperEvolve {
                    unit: index(unit.unit)?,
                }
            }
            Row::Engage(unit) => {
                concrete(unit.card)?;
                Action::Engage {
                    unit: index(unit.unit)?,
                }
            }
            Row::Fuse(fuse) => {
                concrete(fuse.card)?;
                Action::Fuse {
                    hand: index(fuse.hand)?,
                }
            }
            Row::Choose(choose) => Action::Choose(match choose.pick {
                ChoosePick::Enemy { position, card } => {
                    concrete(card)?;
                    Pick::Enemy(index(position)?)
                }
                ChoosePick::Ally { position, card } => {
                    concrete(card)?;
                    Pick::Ally(index(position)?)
                }
                ChoosePick::Hand { position, card } => {
                    concrete(card)?;
                    Pick::Hand(index(position)?)
                }
                ChoosePick::Mode(mode) => Pick::Mode(usize::try_from(mode).ok()?),
                ChoosePick::EnemyLeader => Pick::EnemyLeader,
                ChoosePick::Done => Pick::Done,
            }),
            Row::ArmExtraPp => Action::ArmExtraPp,
            Row::End(_) => Action::EndTurn,
            Row::Opening(_)
            | Row::Turn(_)
            | Row::Value(_)
            | Row::Dealt(_)
            | Row::Returned(_)
            | Row::Drew(_)
            | Row::Revealed(_)
            | Row::Entered(_)
            | Row::Destroyed(_)
            | Row::Banished(_)
            | Row::Transformed(_)
            | Row::Gap => return None,
        })
    }
}

/// カードの値が具体的か。`?`・`!` は具体的でない。
fn concrete(value: CardValue) -> Option<CardValue> {
    match value {
        CardValue::Id(_) => Some(value),
        CardValue::Unknown | CardValue::Unreadable => None,
    }
}

fn index(value: Position) -> Option<usize> {
    match value {
        Position::Index(index) => Some(index),
        Position::Unknown | Position::Unreadable => None,
    }
}
