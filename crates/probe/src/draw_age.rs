//! 手札からプレイしたカードを引いた時期別に数え、候補と実際の対局で内訳を比べる。

use cardsim_core::Seat;
use cardsim_core::state::{InstanceId, OPENING_HAND, ReserveZone};
use cardsim_core::trace::{EnterSource, Event, LeaveTo, Trace};

/// 手札からプレイしたカードの内訳。手札に加わってからプレイするまでに引いた枚数で分類する。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayAges {
    /// 最後に引いたカード。
    pub latest: usize,
    /// その後に1枚引いた。
    pub one: usize,
    /// その後に2枚か3枚引いた。
    pub two_or_three: usize,
    /// その後に4枚以上引いた。
    pub four_or_more: usize,
    /// 最初の手札（マリガンの引き直しを含む）。
    pub initial: usize,
    /// 引く以外の方法で手札に加わったカード（生成・コピー・場からの移動など）。
    pub not_drawn: usize,
    /// 手札に加わった記録が無いカード。
    pub untracked: usize,
}

impl PlayAges {
    /// 分類ごとに `other` の枚数を加える。
    pub fn add(&mut self, other: Self) {
        self.latest += other.latest;
        self.one += other.one;
        self.two_or_three += other.two_or_three;
        self.four_or_more += other.four_or_more;
        self.initial += other.initial;
        self.not_drawn += other.not_drawn;
        self.untracked += other.untracked;
    }

    /// 手札からプレイしたカードの総数。
    pub fn total(&self) -> usize {
        self.latest
            + self.one
            + self.two_or_three
            + self.four_or_more
            + self.initial
            + self.not_drawn
            + self.untracked
    }
}

/// 手札に来た経緯。
#[derive(Clone, Copy)]
enum Arrival {
    Initial,
    /// 初期手札を除き、このプレイヤーがそのカードを何枚目に引いたか。
    Drawn(usize),
    NotDrawn,
}

/// `seat` が手札からプレイしたカードを引いた時期別に数える。
///
/// `trace` は対局開始時（`Game::new`）からの記録。最初に引いた `OPENING_HAND` 枚とマリガンで引き直したカードを初期手札とする。
/// 手札の上限で燃えたカードも引いた枚数に含める。手札で変身したカードは元のカードが手札に加わった時期を引き継ぐ。
/// 手札に加わった記録が無いカードは `untracked` に数える。
pub fn play_ages(trace: &Trace, seat: Seat) -> PlayAges {
    // マリガンで引き直したカードを元の位置に戻せるように手札の順で保持する。
    let mut hand: Vec<(InstanceId, Arrival)> = Vec::new();
    let mut opening = 0;
    let mut draws = 0;
    let mut ages = PlayAges::default();
    for event in trace.events() {
        let event = match event {
            Event::Private { event, .. } => event.as_ref(),
            event => event,
        };
        match event {
            Event::Enter {
                seat: owner,
                zone: ReserveZone::Hand,
                at,
                source,
                cards,
                ..
            } if *owner == seat => {
                for &id in &cards.truth {
                    match source {
                        // 通常のドローが始まる前に、手札の埋まっている位置に引いた場合だけマリガンとみなす。
                        // 候補の記録では手札の枚数がずれることがあり、位置だけでは判定できない。
                        EnterSource::Drawn { .. } if draws == 0 && *at < hand.len() => {
                            hand[*at] = (id, Arrival::Initial);
                        }
                        EnterSource::Drawn { .. } if opening < OPENING_HAND => {
                            opening += 1;
                            hand.push((id, Arrival::Initial));
                        }
                        EnterSource::Drawn { .. } => {
                            draws += 1;
                            hand.push((id, Arrival::Drawn(draws)));
                        }
                        EnterSource::Initial { .. } => hand.push((id, Arrival::Initial)),
                        EnterSource::Generated { .. }
                        | EnterSource::CopyOf { .. }
                        | EnterSource::Moved { .. }
                        | EnterSource::Returned { .. } => hand.push((id, Arrival::NotDrawn)),
                    }
                }
            }
            // デッキに戻ったカードは次に引いた時点から数え直す。
            Event::Enter {
                seat: owner,
                zone: ReserveZone::Deck,
                source:
                    EnterSource::Moved {
                        from: ReserveZone::Hand,
                    },
                cards,
                ..
            } if *owner == seat => hand.retain(|(id, _)| !cards.truth.contains(id)),
            Event::Burned { seat: owner, .. } if *owner == seat => draws += 1,
            Event::Leave {
                seat: owner,
                to,
                from: ReserveZone::Hand,
                cards,
                ..
            } if *owner == seat => {
                if *to == LeaveTo::Played {
                    for id in &cards.truth {
                        let arrival = hand.iter().find(|(held, _)| held == id);
                        let slot = match arrival.map(|&(_, arrival)| arrival) {
                            Some(Arrival::Initial) => &mut ages.initial,
                            Some(Arrival::Drawn(at_draw)) => match draws - at_draw {
                                0 => &mut ages.latest,
                                1 => &mut ages.one,
                                2 | 3 => &mut ages.two_or_three,
                                _ => &mut ages.four_or_more,
                            },
                            Some(Arrival::NotDrawn) => &mut ages.not_drawn,
                            None => &mut ages.untracked,
                        };
                        *slot += 1;
                    }
                }
                hand.retain(|(id, _)| !cards.truth.contains(id));
            }
            Event::Transform { from, ids, .. } => {
                rename(&mut hand, from.truth.iter().zip(&ids.truth));
            }
            Event::TransformKind { ids, .. } => {
                rename(&mut hand, ids.truth.iter().map(|(old, new)| (old, new)));
            }
            _ => {}
        }
    }
    ages
}

/// 手札に加わった時期を保ったまま個体IDを変身後のものに置き換える。
fn rename<'a>(
    hand: &mut [(InstanceId, Arrival)],
    pairs: impl Iterator<Item = (&'a InstanceId, &'a InstanceId)>,
) {
    for (old, new) in pairs {
        if let Some(entry) = hand.iter_mut().find(|(id, _)| id == old) {
            entry.0 = *new;
        }
    }
}
