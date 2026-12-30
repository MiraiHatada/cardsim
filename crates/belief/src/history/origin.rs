//! 需要ごとに、どこから来るかを進め直しのたびに決める。
//!
//! 出どころは引きの重みと作るカードの種類にだけ使う。どの個体に名前を結ぶかは制限しない。

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use cardsim_core::{CardDb, CardId, InstanceId, ReserveZone};

use super::assign::Slots;
use super::choose::Chooser;
use super::demand::{Analysis, CreationSource, Demand};
use super::select::{FLOOR, Memory, Trail};
use crate::knowledge::PlayerKnowledge;
use crate::prior::CardCounts;

/// 山札から手札に加える必要がある札。
#[derive(Clone, Debug)]
pub(super) struct Target {
    pub kind: CardId,
    /// この出来事より前に手札に要る。
    pub deadline: usize,
    /// 使い切る前に手札にあることを求められる最初の出来事。無ければ期限と同じ。
    pub present_by: usize,
    /// 手札にあるだけで満たせる需要か。
    pub presence: bool,
    pub name: Option<InstanceId>,
    /// 使った時の値が合う枠。
    pub fit: Option<Slots>,
    /// 対局中に山札に加わる札なら、加わる出来事の番号。
    pub after: Option<usize>,
}

impl Target {
    /// コピー元や変身元として必要な札。引く時期の範囲は指定しない。
    fn source(kind: CardId, deadline: usize) -> Self {
        Self {
            kind,
            deadline,
            present_by: deadline,
            presence: false,
            name: None,
            fit: None,
            after: None,
        }
    }
}

/// 1回の進め直しの出どころ。
#[derive(Debug, Default)]
pub(super) struct Plan {
    /// 期限の順。
    pub targets: Vec<Target>,
    /// 出来事の番号ごとの、作るカードに当てる種類。
    pub created: BTreeMap<usize, Vec<CardId>>,
}

/// 需要の出どころ。
#[derive(Clone, Copy)]
pub(super) enum Origin {
    Deck,
    Created(usize),
    HandTransform {
        source: CardId,
        deadline: usize,
    },
    /// 出どころを当てない。公開で生まれた個体か、数え上げない経路（作った札の変身など）で足りる。
    /// `born` は同じ種類の個体が公開で生まれたときの出来事と領域。
    Unplanned {
        born: Option<(usize, ReserveZone)>,
    },
}

/// 手札で変身するカードの変身元ごとの期限。乱数シードに依存しないので、需要ごとに前もって求める。
#[derive(Debug)]
pub(super) struct HandTransforms {
    /// 需要の番号ごとの（変身前の種類, 手札に要る期限）。
    sources: Vec<Vec<(CardId, usize)>>,
}

impl HandTransforms {
    pub(super) fn new(db: &CardDb, knowledge: &PlayerKnowledge, analysis: &Analysis) -> Self {
        let sources = analysis
            .demands
            .iter()
            .map(|demand| {
                analysis
                    .hand_sources
                    .get(&demand.kind)
                    .into_iter()
                    .flatten()
                    .filter_map(|source| {
                        Analysis::hand_transform_deadline(db, knowledge, source, demand.deadline)
                            .map(|deadline| (source.source, deadline))
                    })
                    .collect()
            })
            .collect();
        Self { sources }
    }
}

/// 需要の出どころを決める。
pub(super) fn choose(
    analysis: &Analysis,
    transforms: &HandTransforms,
    deck: &CardCounts,
    memory: &Memory,
    chooser: &mut impl Chooser,
    trail: &mut Trail,
) -> Plan {
    let mut remaining = deck.clone();
    let mut capacity: Vec<usize> = analysis.creations.iter().map(|c| c.capacity).collect();
    let mut plan = Plan::default();
    // デッキに無い種類は生成・コピー・変身からしか来ないので、作る所の空きを先に取る。
    let demands = analysis.demands.len();
    let at = |i: usize| {
        analysis
            .demands
            .get(i)
            .unwrap_or_else(|| &analysis.unheld[i - demands])
    };
    let has = |remaining: &CardCounts, kind: CardId| remaining.get(&kind).is_some_and(|&n| n > 0);
    let mut order: Vec<usize> = (0..demands + analysis.unheld.len()).collect();
    order.sort_by_key(|&i| has(deck, at(i).kind));
    for index in order {
        let demand = at(index);
        // 手札の需要に含めなかった札は、デッキリストからの抽選で選べない種類だけ出どころを決める。
        let unheld = index >= demands;
        if unheld && has(deck, demand.kind) {
            continue;
        }
        if analysis.is_born(demand) {
            plan.targets.push(target(demand));
            continue;
        }
        let hand_transforms = transforms.sources.get(index).map_or(&[][..], Vec::as_slice);
        // 出どころの番号は、覚えた重みを引くのに使うので、残りの枚数に依らず決める。
        let mut options: Vec<(usize, Origin)> = Vec::new();
        if has(&remaining, demand.kind) {
            options.push((0, Origin::Deck));
        }
        for (i, creation) in analysis.creations.iter().enumerate() {
            let source_ready = match creation.source {
                CreationSource::None | CreationSource::SameKind => true,
                CreationSource::Kind(source) => has(&remaining, source),
            };
            let taken = creation.one_kind
                && plan
                    .created
                    .get(&creation.at)
                    .is_some_and(|kinds| kinds.iter().any(|&kind| kind != demand.kind));
            if creation.at < demand.deadline
                && capacity[i] > 0
                && creation.kind.is_none_or(|kind| kind == demand.kind)
                && !taken
                && source_ready
            {
                options.push((1 + i, Origin::Created(i)));
            }
        }
        for (i, &(source, deadline)) in hand_transforms.iter().enumerate() {
            if has(&remaining, source) {
                options.push((
                    1 + analysis.creations.len() + i,
                    Origin::HandTransform { source, deadline },
                ));
            }
        }
        if options.is_empty() {
            if !unheld {
                plan.targets.push(target(demand));
            }
            continue;
        }
        // 作る種類が不明な出来事に需要を割り当てると、その種類が決まってしまう。
        // 本当の出どころが候補に無い場合に備え、割り当てない選択肢も残す。
        let binds = options.iter().any(|&(_, origin)| {
            matches!(origin, Origin::Created(i) if analysis.creations[i].kind.is_none())
        });
        if binds {
            let number = 1 + analysis.creations.len() + hand_transforms.len();
            let born = analysis.born_source(demand);
            options.push((number, Origin::Unplanned { born }));
        } else if unheld {
            continue;
        }
        let weights: Vec<f64> = options
            .iter()
            .map(|&(number, origin)| {
                let weight = memory.origin_weight(index, number);
                // 観測者の札に無さそうな種類のコピーは、まず起きない。選択肢からは消さない。
                match origin {
                    Origin::Created(i)
                        if analysis.creations[i].of_observer
                            && !analysis.observer_may_hold(demand.kind) =>
                    {
                        weight * FLOOR
                    }
                    // 公開で生まれた個体が無ければ、挙げた出どころのどれでもないことはまず無い。
                    Origin::Unplanned { born: None } => weight * FLOOR,
                    _ => weight,
                }
            })
            .collect();
        let (number, origin) = options[chooser.origin(demand, &options, &weights)];
        trail.origins.push((index, number, demand.kind));
        match origin {
            // `unheld` はデッキに無い種類だけなので、デッキの出どころは挙がらない。
            Origin::Deck => {
                take(&mut remaining, demand.kind);
                plan.targets.push(target(demand));
            }
            Origin::Created(i) => {
                capacity[i] = capacity[i].saturating_sub(1);
                let creation = &analysis.creations[i];
                if creation.kind.is_none() {
                    plan.created
                        .entry(creation.at)
                        .or_default()
                        .push(demand.kind);
                }
                let source = match creation.source {
                    CreationSource::None => None,
                    CreationSource::SameKind => Some(demand.kind),
                    CreationSource::Kind(source) => Some(source),
                };
                if let Some(source) = source
                    && has(&remaining, source)
                {
                    take(&mut remaining, source);
                    plan.targets.push(Target::source(source, creation.at));
                }
                // デッキに作ったカードは、引くまで手札に来ない。
                if creation.zone == ReserveZone::Deck && !unheld {
                    let mut made = target(demand);
                    made.after = Some(creation.at);
                    plan.targets.push(made);
                }
            }
            Origin::HandTransform { source, deadline } => {
                take(&mut remaining, source);
                plan.targets.push(Target::source(source, deadline));
            }
            // デッキに生まれた個体は、後の引きで手札に来る。
            Origin::Unplanned { born } => {
                if let Some((at, ReserveZone::Deck)) = born
                    && !unheld
                {
                    let mut drawn = target(demand);
                    drawn.after = Some(at);
                    plan.targets.push(drawn);
                }
            }
        }
    }
    plan.targets.sort_by_key(|t| (t.deadline, t.name, t.kind));
    plan
}

fn target(demand: &Demand) -> Target {
    Target {
        kind: demand.kind,
        deadline: demand.deadline,
        present_by: demand.present_by,
        presence: demand.presence,
        name: demand.name,
        fit: demand.fit.clone(),
        after: None,
    }
}

fn take(remaining: &mut CardCounts, kind: CardId) {
    if let Some(n) = remaining.get_mut(&kind) {
        *n = n.saturating_sub(1);
    }
}
