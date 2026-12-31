//! 需要ごとに、どこから来るかを進め直しのたびに決める。
//!
//! 出どころは引きの重みと作るカードの種類にだけ使う。どの個体に名前を結ぶかは制限しない。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::{CardDb, CardId, InstanceId, ReserveZone};

use super::assign::Slots;
use super::choose::{Chooser, Sampling};
use super::demand::{Analysis, CreationSource, Demand, Loss};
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
    /// 失う札の推測。全部は置けないときに、ほかの需要より先に外す。
    pub guess: bool,
}

impl Target {
    /// コピー元や変身元の札、または失うと推測した札。引く時期の範囲は指定しない。
    fn source(kind: CardId, deadline: usize) -> Self {
        Self {
            kind,
            deadline,
            present_by: deadline,
            presence: false,
            name: None,
            fit: None,
            after: None,
            guess: false,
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
    /// 出どころを割り当てられないと判定した最初の手札の需要の期限。
    pub unplaced: Option<usize>,
}

/// 行き先の無い需要があるときに出どころを引き直す回数の上限。
const REDRAWS: usize = 200;

/// 出どころの割り当て状況。
#[derive(Clone)]
struct Used {
    /// 山札に残る札。
    remaining: CardCounts,
    /// 作る所ごとの空き。
    capacity: Vec<usize>,
    /// 出来事の番号ごとの、作るカードに当てた種類。
    created: BTreeMap<usize, Vec<CardId>>,
}

impl Used {
    fn new(analysis: &Analysis, deck: &CardCounts) -> Self {
        Self {
            remaining: deck.clone(),
            capacity: analysis.creations.iter().map(|c| c.capacity).collect(),
            created: BTreeMap::new(),
        }
    }

    /// `demand` の出どころの候補。記録した重みを番号で引けるように、残り枚数によらず番号を決める。
    fn options(
        &self,
        analysis: &Analysis,
        demand: &Demand,
        hand_transforms: &[(CardId, usize)],
    ) -> Vec<(usize, Origin)> {
        let mut options = Vec::new();
        if has(&self.remaining, demand.kind) {
            options.push((0, Origin::Deck));
        }
        for (i, creation) in analysis.creations.iter().enumerate() {
            let source_ready = match creation.source {
                CreationSource::None | CreationSource::SameKind => true,
                CreationSource::Kind(source) => has(&self.remaining, source),
            };
            let taken = creation.one_kind
                && self
                    .created
                    .get(&creation.at)
                    .is_some_and(|kinds| kinds.iter().any(|&kind| kind != demand.kind));
            if creation.at < demand.deadline
                && self.capacity[i] > 0
                && creation.kind.is_none_or(|kind| kind == demand.kind)
                && !taken
                && source_ready
            {
                options.push((1 + i, Origin::Created(i)));
            }
        }
        for (i, &(source, deadline)) in hand_transforms.iter().enumerate() {
            if has(&self.remaining, source) {
                options.push((
                    1 + analysis.creations.len() + i,
                    Origin::HandTransform { source, deadline },
                ));
            }
        }
        options
    }

    /// `origin` に割り当てた山札の1枚か生成枠を残りから引き、生成する種類が未定なら記録する。コピー元と変身元の札は引かない。
    fn consume(&mut self, analysis: &Analysis, kind: CardId, origin: Origin) {
        match origin {
            Origin::Deck => take(&mut self.remaining, kind),
            Origin::Created(i) => {
                self.capacity[i] = self.capacity[i].saturating_sub(1);
                let creation = &analysis.creations[i];
                if creation.kind.is_none() {
                    self.created.entry(creation.at).or_default().push(kind);
                }
            }
            Origin::HandTransform { .. } | Origin::Unplanned { .. } => {}
        }
    }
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

/// 行き先の無い需要があれば、出どころの組を [`REDRAWS`] 回まで引き直す。`trail` には返す組の分だけを残す。
///
/// 出どころに漏れが無ければ、この組をたどっても経歴を作れない。
/// 漏れがあっても本当の経歴を除外しないように、確率 [`FLOOR`] でそのまま返す。
/// 上限まで引き直したら、行き先の無い需要があっても最後の組を返す。
pub(super) fn choose_placeable(
    analysis: &Analysis,
    transforms: &HandTransforms,
    deck: &CardCounts,
    memory: &Memory,
    sampling: &mut Sampling<'_>,
    trail: &mut Trail,
) -> Plan {
    for _ in 0..REDRAWS {
        let plan = choose(analysis, transforms, deck, memory, sampling, trail);
        if plan.unplaced.is_none() || sampling.rarely() {
            return plan;
        }
        trail.origins.clear();
    }
    choose(analysis, transforms, deck, memory, sampling, trail)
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
    let mut used = Used::new(analysis, deck);
    // 行き先が無いかどうかの判定では、確実に使った分だけを引く。
    // 抽選に無い経路でも満たせる需要や、ほかの需要と同じ札かもしれない `unheld` の分は引かない。
    // コピー元と変身元も作った札かもしれないので引かない。
    let mut certain = used.clone();
    let mut plan = Plan::default();
    // コピー元の種類とコピーの出来事。後で使う札をコピー元にできるので、ほかの需要を決めてから数える。
    let mut copies = Vec::new();
    // デッキに無い種類は生成・コピー・変身からしか来ないので、作る所の空きを先に取る。
    let demands = analysis.demands.len();
    let at = |i: usize| {
        analysis
            .demands
            .get(i)
            .unwrap_or_else(|| &analysis.unheld[i - demands])
    };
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
        let mut options = used.options(analysis, demand, hand_transforms);
        if options.is_empty() {
            if !unheld {
                if !analysis.may_come_unlisted(demand)
                    && certain
                        .options(analysis, demand, hand_transforms)
                        .is_empty()
                {
                    plan.unplaced.get_or_insert(demand.deadline);
                }
                // デッキに生まれた個体が満たすなら、生まれる前の山札には要らない。
                let mut drawn = target(demand);
                if let Some((at, ReserveZone::Deck)) = analysis.born_source(demand) {
                    drawn.after = Some(at);
                }
                plan.targets.push(drawn);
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
        used.consume(analysis, demand.kind, origin);
        if !unheld && !analysis.may_come_unlisted(demand) {
            certain.consume(analysis, demand.kind, origin);
        }
        match origin {
            // `unheld` はデッキに無い種類だけなので、デッキの出どころは挙がらない。
            Origin::Deck => plan.targets.push(target(demand)),
            Origin::Created(i) => {
                let creation = &analysis.creations[i];
                match creation.source {
                    CreationSource::None => {}
                    CreationSource::SameKind => copies.push((demand.kind, creation.at)),
                    CreationSource::Kind(source) if has(&used.remaining, source) => {
                        take(&mut used.remaining, source);
                        plan.targets.push(Target::source(source, creation.at));
                    }
                    CreationSource::Kind(_) => {}
                }
                // デッキに作ったカードは、引くまで手札に来ない。
                if creation.zone == ReserveZone::Deck && !unheld {
                    let mut made = target(demand);
                    made.after = Some(creation.at);
                    plan.targets.push(made);
                }
            }
            Origin::HandTransform { source, deadline } => {
                take(&mut used.remaining, source);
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
    keep_copy_sources(analysis, &mut plan.targets, &mut used.remaining, copies);
    // 失う札は推測なので、要る札の分を取った後で決め、印の判定にも使わない。
    for loss in &analysis.losses {
        let len = loss.creation.map_or(loss.len, |i| {
            loss.len
                .min(analysis.creations[i].capacity - used.capacity[i])
        });
        for _ in 0..len {
            let (kinds, weights) = lost_options(loss, &used.remaining);
            // どの種類を選んでも行き詰まりの原因を特定できないので、覚えには残さない。
            let Some(kind) = chooser.lost(&kinds, &weights) else {
                continue;
            };
            take(&mut used.remaining, kind);
            plan.targets.push(Target {
                guess: true,
                ..Target::source(kind, loss.at)
            });
        }
    }
    plan.created = used.created;
    plan.targets.sort_by_key(|t| (t.deadline, t.name, t.kind));
    plan
}

/// コピー元は手札に残るので、後で使う需要や手札にあれば足りる需要も同じ札で満たせる。
/// 該当する需要に「コピーの時点で手札にある」という条件を足す。無ければ山札の同じ種類の札にこの需要を新しく作る。
/// 同じ出来事のコピー元は別々の個体なので、需要も1件ずつ使う。
fn keep_copy_sources(
    analysis: &Analysis,
    targets: &mut Vec<Target>,
    remaining: &mut CardCounts,
    mut copies: Vec<(CardId, usize)>,
) {
    copies.sort_unstable_by_key(|&(kind, at)| (at, kind));
    let mut taken = BTreeSet::new();
    for (kind, at) in copies {
        let shared = targets
            .iter()
            .enumerate()
            .filter(|&(i, t)| {
                t.kind == kind
                    && (t.presence || t.deadline > at)
                    && t.after.is_none_or(|made| made < at)
                    && !t.name.is_some_and(|name| analysis.born.contains(&name))
                    && !taken.contains(&(at, i))
            })
            .min_by_key(|(_, t)| (t.presence, t.deadline))
            .map(|(i, _)| i);
        if let Some(i) = shared {
            let target = &mut targets[i];
            target.present_by = target.present_by.min(at);
            target.deadline = target.deadline.max(at);
            taken.insert((at, i));
        } else if has(remaining, kind) {
            take(remaining, kind);
            taken.insert((at, targets.len()));
            targets.push(Target {
                presence: true,
                ..Target::source(kind, at)
            });
        }
    }
}

/// 失う札の種類の候補と重み。既に需要に数えた札や作った札を失う場合は、`None` を選んで需要を足さない。
///
/// 手札のうち需要を足さなくてよい札の割合を `None` の重みにし、引いた札の割合を山札の残り枚数に比例して各種類に分ける。
/// 作った札と需要に数えた札は同じ札のことがあるので、多い方を取る。
/// 変身した札は引いた札が変わったものかもしれないので、引いた札の割合からは引かない。
fn lost_options(loss: &Loss, remaining: &CardCounts) -> (Vec<Option<CardId>>, Vec<f64>) {
    let fitting: Vec<(CardId, usize)> = remaining
        .iter()
        .filter(|&(&kind, &n)| n > 0 && loss.fits(kind))
        .map(|(&kind, &n)| (kind, n))
        .collect();
    let total: usize = fitting.iter().map(|&(_, n)| n).sum();
    let held = loss.held.max(1) as f64;
    let share = |n: usize| (n as f64 / held).max(FLOOR);
    let counted = loss.made.max(loss.known);
    let drawn = share(loss.held.saturating_sub(counted));
    let unadded = counted.saturating_add(loss.turned).min(loss.held);
    let mut kinds = vec![None];
    let mut weights = vec![if total == 0 { 1.0 } else { share(unadded) }];
    for (kind, n) in fitting {
        kinds.push(Some(kind));
        weights.push(drawn * n as f64 / total as f64);
    }
    (kinds, weights)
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
        guess: false,
    }
}

fn has(remaining: &CardCounts, kind: CardId) -> bool {
    remaining.get(&kind).is_some_and(|&n| n > 0)
}

fn take(remaining: &mut CardCounts, kind: CardId) {
    if let Some(n) = remaining.get_mut(&kind) {
        *n = n.saturating_sub(1);
    }
}
