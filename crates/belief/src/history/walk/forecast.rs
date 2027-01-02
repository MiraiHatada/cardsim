//! 残りの需要と、それを満たせる手札と山札の枚数から、引く札と非公開で出る札の重みを求める。
//!
//! 見込みの元に各選択肢の [`Change`] を適用して重みを求める。見込みが0でも選択肢は残す。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use cardsim_core::{CardDb, CardId, InstanceId, ReserveZone};

use super::super::assign::{Back, Edit, Need, Pool, Pools, Shift, Slots, Stock, Table, Workspace};

use super::super::choose::Chooser;
use super::super::select::{Estimate, floored};
use super::{Key, Walk};

/// 見えた枚数から求めた確率の下限。
/// 枚数は山札に入る札や条件で引く札を数えずに求めるので、ありえないとは言い切らない。
const COUNTED_FLOOR: f64 = 0.02;

/// 手にある札か、公開で手札に来る札。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Held {
    kind: CardId,
    /// この札を引いた枠。引く以外の方法で手札に加わった札は `None`。
    slot: Option<usize>,
    /// 手札に来る出来事。今あるものは0。
    since: usize,
    /// 後で名指される個体なら、最後に名指される出来事。それまでに手札にあれば足りる需要だけを満たせる。
    until: Option<usize>,
}

/// 残りの需要1つ。
#[derive(Clone)]
struct Want {
    /// `hand` はこの需要を満たせる手札の番号の集合。
    need: Need<Key>,
    kind: CardId,
    /// この番号以降の出来事で手札に入った札だけが使える。制限が無ければ0。
    since: usize,
    /// この出来事より前に手札に要る。
    limit: usize,
    fit: Option<Slots>,
    /// 手札にあるだけで満たせる需要か。
    presence: bool,
    /// 失う札の推測。
    guess: bool,
}

impl Want {
    /// 手にある札 `held` で満たせるか。
    fn met_by(&self, held: &Held) -> bool {
        matches!(self.need.key, Key::Kind(_))
            && held.kind == self.kind
            && held.since >= self.since
            && held.since < self.limit
            && held
                .until
                .is_none_or(|until| self.presence && self.limit <= until)
            && self
                .fit
                .as_ref()
                .zip(held.slot)
                .is_none_or(|(fit, slot)| fit.contains(slot))
    }
}

/// 山札の札1枚。
struct Stored {
    key: Key,
    card: CardId,
    cost: u8,
    /// マリガンで戻す札。引き直しでは引けない。
    returned: bool,
}

/// 選択肢ごとの変化。同じ [`Outlook`] に対してこの値が等しければ見込みも等しい。
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Change {
    pool: Option<Shift<Key>>,
    /// この選択で満たす需要が指定する個体のキー。
    met: Option<Key>,
    /// 手札に加わる札。
    gained: Option<Held>,
    /// 手札から出る札の番号。
    lost: Option<usize>,
}

impl Change {
    /// 山札の `key` の区分から1枚出す。引けなかった出来事より前に出る必要がある札なら `leaving` は真。
    fn taking(key: Key, leaving: bool) -> Self {
        Self {
            pool: Some(Shift {
                key,
                taken: Some(leaving),
                back: None,
            }),
            ..Self::default()
        }
    }

    /// 札を出した区分に1枚戻す。
    fn with_back(mut self, back: Back) -> Self {
        if let Some(shift) = &mut self.pool {
            shift.back = Some(back);
        }
        self
    }
}

/// まだ作っていない札の需要に、1枚だけの区分を足す。
fn add_unmade(stock: &mut Stock<Key>, wants: &[Want]) {
    for want in wants {
        if let Key::Made(_) = want.need.key {
            let pool = Pool {
                deck: 1,
                ..Default::default()
            };
            stock.pools.set(want.need.key, Some(pool));
        }
    }
}

/// 見込みの元。
struct Outlook {
    wants: Vec<Want>,
    /// 手札の番号ごとの個体ID。個体IDを使わない初期手札や公開で手札に加わる札、既に出した札は `None`。
    hand: Vec<Option<InstanceId>>,
    stock: Stock<Key>,
}

impl Outlook {
    fn new(mut wants: Vec<Want>, held: &[(Option<InstanceId>, Held)], stock: Stock<Key>) -> Self {
        for want in &mut wants {
            want.need.hand = held
                .iter()
                .enumerate()
                .filter(|(_, (_, held))| want.met_by(held))
                .map(|(i, _)| i)
                .collect();
        }
        Self {
            wants,
            hand: held.iter().map(|&(id, _)| id).collect(),
            stock,
        }
    }

    /// 個体IDが `id` の札の手札での番号。
    fn held(&self, id: InstanceId) -> Option<usize> {
        self.hand.iter().position(|&held| held == Some(id))
    }

    /// `items` に含まれる需要と区分の決まりだけを残した `Outlook`。
    fn only(&self, items: &[Item]) -> Self {
        let wants = items
            .iter()
            .filter_map(|item| match *item {
                Item::Want(i) => Some(i),
                Item::Rule(_) => None,
            })
            .collect::<BTreeSet<usize>>();
        let mut stock = self.stock.clone();
        for rule in Rule::all(&self.stock) {
            if items.contains(&Item::Rule(rule)) {
                continue;
            }
            if let Some(pool) = stock.pools.get_mut(rule.key()) {
                match rule {
                    Rule::Held(_) => pool.held = 0,
                    Rule::Kept(_) => pool.kept = None,
                    Rule::Leaves(_) => pool.leaves = None,
                }
            }
        }
        Self {
            wants: wants.iter().map(|&i| self.wants[i].clone()).collect(),
            hand: self.hand.clone(),
            stock,
        }
    }

    /// 推測を除く需要の数と区分の決まりの数の合計。
    fn constraints(&self) -> usize {
        self.wants.iter().filter(|w| !w.guess).count() + Rule::all(&self.stock).len()
    }

    /// `key` が個体を指定していて、その個体の需要があれば、その需要の番号。
    fn individual_want(&self, key: Key) -> Option<usize> {
        if matches!(key, Key::Kind(_)) {
            return None;
        }
        self.wants.iter().position(|w| w.need.key == key)
    }

    /// 既に出すと決めた札を見込みの元から除く。手札に加わる札は扱わない。
    fn apply(&mut self, change: &Change) {
        debug_assert!(change.gained.is_none());
        if let Some(i) = change.met.and_then(|key| self.individual_want(key)) {
            self.wants.remove(i);
        }
        if let Some(lost) = change.lost {
            self.hand[lost] = None;
            for want in &mut self.wants {
                want.need.hand.remove(lost);
            }
        }
        if let Some(shift) = &change.pool {
            self.stock.shift(shift);
        }
    }
}

/// 区分の枚数の決まり1つ。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    Held(Key),
    Kept(Key),
    Leaves(Key),
}

impl Rule {
    fn all(stock: &Stock<Key>) -> Vec<Self> {
        let mut rules = Vec::new();
        for (key, pool) in stock.pools.iter() {
            if pool.held > 0 {
                rules.push(Self::Held(key));
            }
            if pool.kept.is_some() {
                rules.push(Self::Kept(key));
            }
            if pool.leaves.is_some() {
                rules.push(Self::Leaves(key));
            }
        }
        rules
    }

    fn key(self) -> Key {
        match self {
            Self::Held(key) | Self::Kept(key) | Self::Leaves(key) => key,
        }
    }
}

/// 全部は置けないときに、残すか外すかを決める項目。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    /// [`Outlook::wants`] の番号の需要。
    Want(usize),
    Rule(Rule),
}

/// 選択肢ごとの見込み。変わる所が同じ選択肢は、結果を使い回す。
struct Forecast {
    outlook: Outlook,
    table: Table<Key>,
    work: Workspace,
    made: Vec<(Change, Option<f64>)>,
}

impl Forecast {
    fn new(outlook: Outlook) -> Self {
        let needs: Vec<Need<Key>> = outlook.wants.iter().map(|w| w.need.clone()).collect();
        // 手札に加える札の番号は、今の手札の次。
        let table = Table::new(&needs, &outlook.stock, outlook.hand.len() + 1);
        Self {
            outlook,
            table,
            work: Workspace::default(),
            made: Vec::new(),
        }
    }

    /// 選択肢ごとの重み。`None` の選択肢は0。
    ///
    /// どの選択肢でも割り当てに失敗したら、すべての選択肢から同じ需要と区分の決まりを除いて見積もる。
    /// 選択肢ごとに除くと、需要を満たせなくする札が有利になる。
    /// 戻り値の第2要素は、推測以外の条件も外したか、条件を緩めても割り当てられなかった場合に真。
    fn weights(
        mut self,
        changes: &[Option<Change>],
        shuffle: impl FnMut(&mut [usize]),
    ) -> (Vec<f64>, bool) {
        // どの選択肢でも満たせない需要があれば、割り当てを試さずに済む。
        let stuck = self.stuck(changes);
        let mut chances = if stuck.contains(&true) {
            alloc::vec![None; changes.len()]
        } else {
            self.chances(changes)
        };
        let mut unplaceable = false;
        if chances.iter().all(Option::is_none) && changes.iter().any(Option::is_some) {
            let relaxed = self.relaxed(changes, &stuck, shuffle);
            let kept = relaxed.constraints();
            chances = Forecast::new(relaxed).chances(changes);
            unplaceable = kept < self.outlook.constraints() || chances.iter().all(Option::is_none);
        }
        let weights = chances
            .into_iter()
            .map(|chance| chance.unwrap_or(0.0))
            .collect();
        (weights, unplaceable)
    }

    fn chances(&mut self, changes: &[Option<Change>]) -> Vec<Option<f64>> {
        changes
            .iter()
            .map(|change| change.and_then(|change| self.chance(change)))
            .collect()
    }

    /// 割り当てを試さずに、どの選択肢でも満たせないと分かる需要に印を付ける。
    fn stuck(&self, changes: &[Option<Change>]) -> Vec<bool> {
        let stuck = |want: &Want| {
            let key = want.need.key;
            let copies = self
                .outlook
                .stock
                .pools
                .get(key)
                .map_or(0, |pool| pool.deck + pool.returned);
            want.need.hand.is_empty()
                && (want.need.draws.is_empty() || copies == 0)
                && !changes.iter().flatten().any(|change| {
                    change.met == Some(key)
                        || change.gained.is_some_and(|held| want.met_by(&held))
                        || change
                            .pool
                            .is_some_and(|shift| shift.key == key && shift.back.is_some())
                })
        };
        self.outlook.wants.iter().map(stuck).collect()
    }

    /// 需要を期限順に足し、次に区分の決まり、最後に失う札の推測を足す。どれかの選択肢ですべてを満たせる間は残す。
    /// 同じ期限の需要の順は `shuffle` で決める。
    /// 区分の決まりは `Rule::Held` を先にし、その中とほかの順も `shuffle` で決める。`stuck` の需要は足さない。
    /// 全部の需要と決まりを置ける選択肢が無いときに呼ぶ。
    fn relaxed(
        &self,
        changes: &[Option<Change>],
        stuck: &[bool],
        mut shuffle: impl FnMut(&mut [usize]),
    ) -> Outlook {
        let outlook = &self.outlook;
        let mut wants: Vec<usize> = (0..outlook.wants.len()).filter(|&i| !stuck[i]).collect();
        shuffle(&mut wants);
        wants.sort_by_key(|&i| outlook.wants[i].limit);
        let rules = Rule::all(&outlook.stock);
        let mut order: Vec<usize> = (0..rules.len()).collect();
        shuffle(&mut order);
        // 確保する枚数は、引けなかった出来事より前に出す札の数も減らす。先に足せば、決まりを足すほど置きにくくなり、二分探索できる。
        order.sort_by_key(|&i| !matches!(rules[i], Rule::Held(_)));
        let (wants, guesses): (Vec<usize>, Vec<usize>) =
            wants.into_iter().partition(|&i| !outlook.wants[i].guess);
        let items: Vec<Item> = wants
            .into_iter()
            .map(Item::Want)
            .chain(order.into_iter().map(|i| Item::Rule(rules[i])))
            .chain(guesses.into_iter().map(Item::Want))
            .collect();
        let placeable = |items: &[Item]| {
            let mut forecast = Forecast::new(outlook.only(items));
            changes
                .iter()
                .flatten()
                .any(|&change| forecast.chance(change).is_some())
        };
        let mut kept: Vec<Item> = Vec::new();
        let mut rest = &items[..];
        // `stuck` の需要が無ければ、最初に試す組は呼び出し側で既に割り当てに失敗している。
        let mut known_to_fail = !stuck.contains(&true);
        // 先頭から何項目まで残せるかを二分探索し、次の1項目を除いて繰り返す。
        while !rest.is_empty() {
            let with = |len: usize| [&kept[..], &rest[..len]].concat();
            if !core::mem::take(&mut known_to_fail) && placeable(&with(rest.len())) {
                return outlook.only(&with(rest.len()));
            }
            // 何も足さなくても置けなければ、足して確かめることは無い。
            if kept.is_empty() && !placeable(&[]) {
                break;
            }
            let (mut fits, mut fails) = (0, rest.len());
            while fails - fits > 1 {
                let middle = fits.midpoint(fails);
                if placeable(&with(middle)) {
                    fits = middle;
                } else {
                    fails = middle;
                }
            }
            kept = with(fits);
            rest = &rest[fits + 1..];
        }
        outlook.only(&kept)
    }

    fn chance(&mut self, change: Change) -> Option<f64> {
        let same = self.alike(change);
        if let Some(&(_, chance)) = self.made.iter().find(|(made, _)| *made == same) {
            return chance;
        }
        let chance = self.evaluate(&change);
        self.made.push((same, chance));
        chance
    }

    /// `change` と同じ値になる変化の代表。どの需要にも区分の制限にも関係しない札は、種類を区別しない。
    fn alike(&self, mut change: Change) -> Change {
        if let Some(held) = change.gained
            && !self.outlook.wants.iter().any(|want| want.met_by(&held))
        {
            change.gained = None;
        }
        if let Some(shift) = &mut change.pool
            && !self.table.concerns(shift.key)
        {
            shift.key = Key::Made(usize::MAX);
        }
        change
    }

    /// `Outlook` を書き換えずに `change` を適用した後の見込みを求める。
    fn evaluate(&mut self, change: &Change) -> Option<f64> {
        let wants = &self.outlook.wants;
        let edit = Edit {
            removed: change.met.and_then(|key| self.outlook.individual_want(key)),
            gained: change.gained.map(|_| self.outlook.hand.len()),
            lost: change.lost,
            shift: change.pool,
        };
        self.work.chance(&mut self.table, &edit, |i| {
            change.gained.is_some_and(|held| wants[i].met_by(&held))
        })
    }
}

/// 後で見えた「条件に合う札が山札に何枚あったか」から決まる、今の引きの重み。
struct Counted<'a> {
    filter: &'a cardsim_core::CardFilter,
    /// 条件に合う札と合わない札の重み。
    fits: f64,
    misfits: f64,
}

impl<'a> Counted<'a> {
    /// 山札 `len` 枚のうち `matching` 枚が条件に合い、あと `draws` 枚引いた後に `left` 枚が残る。
    ///
    /// どの引きも同じ立場なので、今の1枚が合う確率は、合う札を引く枚数を残りの引きで割った値。
    fn new(
        filter: &'a cardsim_core::CardFilter,
        len: usize,
        matching: usize,
        left: usize,
        draws: usize,
    ) -> Option<Self> {
        if draws == 0 || matching == 0 || matching == len {
            return None;
        }
        let wanted = matching.saturating_sub(left) as f64 / draws as f64;
        let wanted = wanted.clamp(COUNTED_FLOOR, 1.0 - COUNTED_FLOOR);
        let plain = matching as f64 / len as f64;
        Some(Self {
            filter,
            fits: wanted / plain,
            misfits: (1.0 - wanted) / (1.0 - plain),
        })
    }

    fn weight(&self, db: &CardDb, kind: CardId) -> f64 {
        let def = db.get(kind);
        if self.filter.matches_at(def, def.cost) {
            self.fits
        } else {
            self.misfits
        }
    }
}

impl<C: Chooser> Walk<'_, '_, C> {
    /// 名前の付いた個体は、1つずつの区分。
    fn key_of(&self, id: InstanceId, kind: CardId) -> Key {
        if self.bound.contains(&id) {
            Key::One(id)
        } else {
            Key::Kind(kind)
        }
    }

    /// `card` が山札に残っていれば引けたはずの出来事のうち、最初のもの。その前に種類ごと変身すれば、変身先で判定する。
    fn missed(&self, at: usize, card: CardId, cost: u8) -> Option<usize> {
        self.analysis
            .misses
            .iter()
            .find(|(miss, filter)| {
                if *miss <= at {
                    return false;
                }
                let (mut kind, mut cost) = (card, cost);
                for &(changed, from, into) in &self.analysis.kind_changes {
                    if at < changed && changed < *miss && from == kind {
                        (kind, cost) = (into, self.db.get(into).cost);
                    }
                }
                filter.matches_at(self.db.get(kind), cost)
            })
            .map(|&(miss, _)| miss)
    }

    /// `at` と `miss` の間に個体も種類も非公開のまま山札から出る枚数。
    fn exits_before(&self, at: usize, miss: usize) -> usize {
        self.analysis
            .deck_exits
            .iter()
            .filter(|&&(exit, _)| at < exit && exit < miss)
            .map(|&(_, len)| len)
            .sum()
    }

    /// 山札の枚数と、後の出来事で必要な枚数を数える。`next` 番以降の引きの枠を使う。
    /// `leaving` は、`at` 番の出来事で山札から出る札のうち、まだ選んでいない枚数。
    fn stock(&self, at: usize, next: usize, leaving: usize, cards: &[Stored]) -> Stock<Key> {
        let mut pools: Pools<Key> = Pools::default();
        let mut earliest: BTreeMap<Key, (usize, CardId, usize)> = BTreeMap::new();
        for card in cards {
            let pool = pools.or_default(card.key);
            if card.returned {
                pool.returned += 1;
            } else {
                pool.deck += 1;
            }
            if let Some(miss) = self.missed(at, card.card, card.cost) {
                let entry = earliest.entry(card.key).or_insert((miss, card.card, 0));
                if miss < entry.0 {
                    (entry.0, entry.1) = (miss, card.card);
                }
                entry.2 += 1;
            }
        }
        for (key, (miss, card, count)) in earliest {
            let mut window = self
                .analysis
                .miss_window(self.db, self.db.get(card), next, miss);
            // 引かずに出る札には、引きの枠の続きから出る順に番号を振る。この枠で需要は満たせない。
            let exits = self.exits_before(at, miss) + if at < miss { leaving } else { 0 };
            let after = self.analysis.slot_count();
            window = window.iter().chain(after..after + exits).collect();
            if let Some(pool) = pools.get_mut(key) {
                pool.leaves = Some((window, count));
            }
        }
        self.hold(at, &mut pools);
        // 引き直しが終わるまでは、戻す位置にこれから配る札も戻す枚数に含める。
        let returned = if next < self.analysis.returned_at {
            self.analysis.doomed.len()
        } else {
            cards.iter().filter(|c| c.returned).count()
        };
        Stock {
            size: cards.iter().filter(|c| !c.returned).count(),
            returned,
            early: (next..self.analysis.returned_at).collect(),
            pools,
        }
    }

    /// 後の出来事まで山札に残す必要がある札を、現時点の山札にある枚数まで数える。
    fn hold(&self, at: usize, pools: &mut Pools<Key>) {
        let analysis = self.analysis;
        let mut counted: BTreeSet<InstanceId> = BTreeSet::new();
        // 山札に必要な時点が複数あれば、最後の時点まで引き切れない。
        let keep = |pool: &mut Pool, until: usize| {
            let window = Slots::below(analysis.slots_before(until));
            if pool
                .kept
                .as_ref()
                .is_none_or(|old| old.len() < window.len())
            {
                pool.kept = Some(window);
            }
        };
        // 今より後に山札に作る札の枚数。必要になる前に作る分は、今の山札に残さなくてよい。
        let mut spare: Vec<usize> = analysis
            .creations
            .iter()
            .map(|c| {
                if c.zone == ReserveZone::Deck && c.at >= at {
                    c.capacity
                } else {
                    0
                }
            })
            .collect();
        for hold in analysis.deck_holds.iter().filter(|h| h.at > at) {
            if let Some(&id) = hold.name.and_then(|name| self.names.get(&name)) {
                if let Some(pool) = pools.get_mut(Key::One(id)) {
                    keep(pool, hold.at);
                }
                continue;
            }
            let unborn = hold.name.is_some_and(|name| {
                self.analysis
                    .births
                    .get(&name)
                    .is_some_and(|&(born, _)| born >= at)
            });
            let Some(pool) = pools.get_mut(Key::Kind(hold.kind)) else {
                continue;
            };
            if unborn {
                continue;
            }
            let made = analysis.creations.iter().zip(&spare).position(|(c, &n)| {
                n > 0 && c.at < hold.at && c.kind.is_none_or(|kind| kind == hold.kind)
            });
            if let Some(made) = made {
                spare[made] -= 1;
                continue;
            }
            if !hold.consumes {
                keep(pool, hold.at);
            } else if hold.name.is_none_or(|name| counted.insert(name)) {
                pool.held += 1;
            }
        }
        for pool in pools.values_mut() {
            let copies = pool.deck + pool.returned;
            pool.held = pool.held.min(copies);
            if copies <= pool.held {
                pool.kept = None;
            }
        }
    }

    /// `kind` の札を引いて使える枠。[`Analysis::use_window`] と同じ。
    fn use_window(&self, kind: CardId, since: usize, from: usize, limit: usize) -> Slots {
        let mut windows = self.windows.borrow_mut();
        let all = windows.entry((kind, since)).or_insert_with(|| {
            self.analysis
                .use_window(self.db, self.db.get(kind), since, 0, usize::MAX)
        });
        all.range(from, self.analysis.slots_before(limit))
    }

    /// 出来事 `at` の時点の残りの需要。引きの枠は `next` 番から後を使う。
    fn wants(&self, at: usize, next: usize) -> Vec<Want> {
        let analysis = self.analysis;
        let deck = &self.replay.reserves()[self.opp.index()].deck;
        let mut wants = Vec::new();
        for (i, target) in self.plan.targets.iter().enumerate() {
            if target.deadline <= at {
                continue;
            }
            let limit = if at < target.present_by {
                target.present_by
            } else {
                target.deadline
            };
            let born = target.name.and_then(|name| analysis.births.get(&name));
            // 手札に作る札は、作った時に満たされる。作った後は、使うまで手札に残す。
            if matches!(target.after, Some((made, ReserveZone::Hand)) if at < made) {
                continue;
            }
            let mut after = None;
            let key = match target.name.and_then(|name| self.names.get(&name)) {
                // 名前を結んだ個体は、山札にある場合だけ引く必要がある。
                Some(&id) if deck.iter().any(|c| c.id == id) => Key::One(id),
                Some(_) => continue,
                // 公開で手札に生まれる個体は、生まれた時に満たされる。
                None if matches!(born, Some(&(_, ReserveZone::Hand))) => continue,
                // 山札に作る札は、作るまで専用の区分に置く。作る時点は、公開で生まれた出来事か、出どころが決めた出来事。
                None => {
                    after = born
                        .map(|&(born, _)| born)
                        .or_else(|| target.after.map(|(made, _)| made).filter(|&made| at < made));
                    after.map_or(Key::Kind(target.kind), |_| Key::Made(i))
                }
            };
            let mut draws = self.use_window(target.kind, after.unwrap_or(0), next, limit);
            if let Some(fit) = &target.fit {
                draws = draws.intersection(fit);
            }
            if let Some(after) = after {
                draws = draws.range(analysis.slots_before(after + 1), usize::MAX);
            }
            // 需要を満たす前に手札が空になるなら、その後で手札に入った札しか使えない。
            let emptied = analysis
                .whole_exits
                .iter()
                .rev()
                .find(|&&(exit, kept)| at <= exit && exit < limit && kept != Some(target.kind))
                .map(|&(exit, _)| exit);
            if let Some(exit) = emptied {
                draws = draws.range(analysis.slots_before(exit + 1), usize::MAX);
            }
            wants.push(Want {
                need: Need {
                    key,
                    hand: Slots::default(),
                    draws,
                },
                kind: target.kind,
                since: emptied.map_or(0, |exit| exit + 1),
                limit,
                fit: target.fit.clone(),
                presence: target.presence,
                guess: target.guess,
            });
        }
        wants
    }

    /// 公開で手札に加わる個体のうち、需要が名指していないもの。個体を指定しない需要を満たせる。
    fn coming(&self, at: usize) -> impl Iterator<Item = (Option<InstanceId>, Held)> + '_ {
        let analysis = self.analysis;
        analysis
            .births
            .iter()
            .filter(move |&(name, &(born, zone))| {
                zone == ReserveZone::Hand
                    && born >= at
                    && !self.names.contains_key(name)
                    && !analysis.demands.iter().any(|d| d.name == Some(*name))
            })
            .filter_map(move |(name, &(born, _))| {
                let held = Held {
                    kind: *analysis.kinds.get(name)?,
                    slot: None,
                    since: born,
                    until: None,
                };
                Some((None, held))
            })
    }

    /// 今の手札と山札からの見込みの元。作る前の札は、1枚ずつの区分に置く。
    fn outlook(&self, at: usize, next: usize, leaving: usize) -> Outlook {
        let reserve = &self.replay.reserves()[self.opp.index()];
        let returned = &self.returned[self.opp.index()];
        let stored = |card: &cardsim_core::ReserveCard, returned: bool| Stored {
            key: self.key_of(card.id, card.card()),
            card: card.card(),
            cost: cardsim_core::state::deck_card_cost(card, self.db.get(card.card())),
            returned,
        };
        let mut cards: Vec<Stored> = reserve
            .deck
            .iter()
            .map(|c| stored(c, returned.contains(&c.id)))
            .collect();
        cards.extend(
            reserve
                .hand
                .iter()
                .filter(|c| self.doomed.contains(&c.id))
                .map(|c| stored(c, true)),
        );
        let mut stock = self.stock(at, next, leaving, &cards);
        let wants = self.wants(at, next);
        add_unmade(&mut stock, &wants);
        let mut held: Vec<(Option<InstanceId>, Held)> = reserve
            .hand
            .iter()
            .filter(|c| !self.doomed.contains(&c.id))
            .map(|c| {
                let held = Held {
                    kind: c.card(),
                    slot: self.drawn_slot.get(&c.id).copied(),
                    since: 0,
                    until: self.named_until(at, c.id),
                };
                (Some(c.id), held)
            })
            .collect();
        held.extend(self.coming(at));
        Outlook::new(wants, &held, stock)
    }

    /// 相手が隠れて引く候補ごとの重み。`burned` の引きは手札に入らない。
    pub(super) fn draw_weights(
        &mut self,
        at: usize,
        candidates: &[InstanceId],
        burned: bool,
    ) -> Estimate {
        let slot = self.analysis.hidden_initial_hand.len() + self.slot;
        let outlook = self.outlook(at, slot + 1, 0);
        let mut kinds = Vec::with_capacity(candidates.len());
        let changes: Vec<Option<Change>> = candidates
            .iter()
            .map(|&id| {
                let card = self.reserve_card(id).expect("a candidate is in the deck");
                kinds.push(card.card());
                Some(self.draw_change(&outlook, at, card, slot, burned))
            })
            .collect();
        let (mut weights, unplaceable) =
            Forecast::new(outlook).weights(&changes, |items| self.chooser.shuffle(items));
        if !burned {
            for (w, &id) in weights.iter_mut().zip(candidates) {
                *w *= self.survival(at, id);
            }
        }
        let mut odds = floored(weights);
        odds.unplaceable = unplaceable;
        let deck = self.zone_cards(self.opp, ReserveZone::Deck);
        let counted = self.counted(at, slot, deck.iter().map(cardsim_core::ReserveCard::card));
        for (w, kind) in odds.weights.iter_mut().zip(kinds) {
            *w *= self.memory.draw_weight(kind, at)
                * counted.as_ref().map_or(1.0, |c| c.weight(self.db, kind));
        }
        odds
    }

    /// `slot` 番の枠の後で山札の条件に合う札の枚数が見えるなら、その枚数に合わせて引く重み。`deck` は今の山札の種類。
    fn counted(
        &self,
        at: usize,
        slot: usize,
        deck: impl Iterator<Item = CardId>,
    ) -> Option<Counted<'_>> {
        let analysis = self.analysis;
        let (until, filter, left) = analysis
            .deck_counts
            .iter()
            .find(|(until, ..)| *until > at)?;
        // 山札へ戻る枠は枚数を減らさない。
        if analysis.doomed.contains(&slot) {
            return None;
        }
        let draws = (slot..analysis.slots_before(*until))
            .filter(|slot| !analysis.doomed.contains(slot))
            .count();
        let (mut len, mut matching) = (0, 0);
        for kind in deck {
            let def = self.db.get(kind);
            len += 1;
            matching += usize::from(filter.matches_at(def, def.cost));
        }
        Counted::new(filter, len, matching, *left, draws)
    }

    /// `at` で引く札 `id` が後で名指されるまでに、手札からの一様な選択で手札を離れず変身もしない確率。
    ///
    /// 選ぶときに後で名指す札を避ける分、引くときの重みにこの確率を掛ける。
    fn survival(&self, at: usize, id: InstanceId) -> f64 {
        let Some(until) = self.named_until(at, id) else {
            return 1.0;
        };
        let kind = self.reserve_card(id).map(cardsim_core::ReserveCard::card);
        let hand = self.zone_cards(self.opp, ReserveZone::Hand);
        self.analysis
            .hand_picks
            .iter()
            // 引く札が融合する札と同じ種類なら、その札自身が融合する可能性があるので素材に選ばれる確率は考慮しない。
            .filter(|pick| {
                at < pick.at && pick.at < until && (pick.fusing.is_none() || pick.fusing != kind)
            })
            .map(|pick| {
                let named = hand
                    .iter()
                    .filter(|c| !self.doomed.contains(&c.id) && self.named_later(pick.at, c.id));
                let mut kept = named.clone().count();
                // 融合する札自身は素材の候補に含まれない。
                if named.clone().any(|c| Some(c.card()) == pick.fusing) {
                    kept -= 1;
                }
                let free = pick.from.saturating_sub(kept);
                free.saturating_sub(pick.len) as f64 / free.max(1) as f64
            })
            .product()
    }

    /// `slot` 番の枠で `card` を引いたときの変化。
    fn draw_change(
        &self,
        outlook: &Outlook,
        at: usize,
        card: &cardsim_core::ReserveCard,
        slot: usize,
        burned: bool,
    ) -> Change {
        let kind = card.card();
        let key = self.key_of(card.id, kind);
        let cost = cardsim_core::state::deck_card_cost(card, self.db.get(kind));
        let mut change = Change::taking(key, self.missed(at, kind, cost).is_some());
        if self.analysis.doomed.contains(&slot) {
            return change.with_back(Back::Returned);
        }
        // 引いた後で手札がすべて出るなら、その前に引いても需要は満たせない。
        let met = outlook.individual_want(key).is_some_and(|i| {
            let want = &outlook.wants[i];
            want.since <= at && want.fit.as_ref().is_none_or(|fit| fit.contains(slot))
        });
        if met && !burned {
            change.met = Some(key);
        } else if !burned {
            change.gained = Some(Held {
                kind,
                slot: Some(slot),
                since: 0,
                until: self.named_until(at, card.id),
            });
        }
        change
    }

    /// 相手の手札か山札から見えずに出る候補ごとの重み。`chosen` はこの選択で既に出すと決めた札。
    ///
    /// `to_deck` は、手札からデッキへ戻す移動。覚えた食い違いは `used_at` 番の出来事の記録を使う。
    pub(super) fn leave_weights(
        &mut self,
        at: usize,
        used_at: usize,
        chosen: &[InstanceId],
        candidates: &[InstanceId],
        to_deck: bool,
    ) -> Estimate {
        let next = self.analysis.hidden_initial_hand.len() + self.slot;
        let leaving = self
            .analysis
            .deck_exits
            .iter()
            .find(|&&(exit, _)| exit == at)
            .map_or(0, |&(_, len)| len.saturating_sub(chosen.len() + 1));
        let mut base = self.outlook(at, next, leaving);
        for &id in chosen {
            let change = self.removal(&base, at, id, to_deck);
            base.apply(&change);
        }
        let mut kinds = Vec::with_capacity(candidates.len());
        let changes: Vec<Option<Change>> = candidates
            .iter()
            .map(|&id| {
                kinds.push(self.kind_of(id));
                // 後で名指される個体は、出るともう名指せない。
                (to_deck || !self.named_later(at, id)).then(|| self.removal(&base, at, id, to_deck))
            })
            .collect();
        let (weights, unplaceable) =
            Forecast::new(base).weights(&changes, |items| self.chooser.shuffle(items));
        let mut odds = floored(weights);
        odds.unplaceable = unplaceable;
        for (w, kind) in odds.weights.iter_mut().zip(kinds) {
            *w *= kind.map_or(1.0, |kind| self.memory.pick_weight(kind, used_at));
        }
        odds
    }

    /// `id` が手札か山札から出るときの変化。
    fn removal(&self, outlook: &Outlook, at: usize, id: InstanceId, to_deck: bool) -> Change {
        let Some(card) = self.reserve_card(id) else {
            return Change::default();
        };
        let kind = card.card();
        let in_hand = self
            .zone_cards(self.opp, ReserveZone::Hand)
            .iter()
            .any(|c| c.id == id);
        if in_hand {
            return Change {
                pool: to_deck.then_some(Shift {
                    key: Key::Kind(kind),
                    taken: None,
                    back: Some(Back::Deck),
                }),
                lost: outlook.held(id),
                ..Change::default()
            };
        }
        let key = self.key_of(id, kind);
        let cost = cardsim_core::state::deck_card_cost(card, self.db.get(kind));
        let mut change = Change::taking(key, self.missed(at, kind, cost).is_some());
        change.met = outlook.individual_want(key).map(|_| key);
        change
    }

    /// 初期の手札の `index` 番の枠に配る、残りの種類ごとの重み。
    pub(super) fn deal_weights(&mut self, index: usize, rest: &[CardId]) -> Estimate {
        let analysis = self.analysis;
        let dealt = &self.initial_hand;
        let at = analysis.hidden_initial_hand[index];
        let stored = |&card: &CardId, returned: bool| Stored {
            key: Key::Kind(card),
            card,
            cost: self.db.get(card).cost,
            returned,
        };
        let mut cards: Vec<Stored> = rest.iter().map(|c| stored(c, false)).collect();
        cards.extend(
            dealt
                .iter()
                .enumerate()
                .filter(|(i, _)| analysis.doomed.contains(i))
                .map(|(_, c)| stored(c, true)),
        );
        let mut stock = self.stock(at, index + 1, 0, &cards);
        let mut held: Vec<(Option<InstanceId>, Held)> = dealt
            .iter()
            .enumerate()
            .filter(|(i, _)| !analysis.doomed.contains(i))
            .map(|(i, &kind)| {
                let held = Held {
                    kind,
                    slot: Some(i),
                    since: 0,
                    until: None,
                };
                (None, held)
            })
            .collect();
        held.extend(self.coming(at));
        let wants = self.wants(at, index + 1);
        add_unmade(&mut stock, &wants);
        let outlook = Outlook::new(wants, &held, stock);
        let returns = analysis.doomed.contains(&index);
        let changes: Vec<Option<Change>> = rest
            .iter()
            .map(|&kind| {
                let key = Key::Kind(kind);
                let leaving = self.missed(at, kind, self.db.get(kind).cost).is_some();
                let mut change = Change::taking(key, leaving && !returns);
                if returns {
                    change = change.with_back(Back::Returned);
                } else {
                    change.gained = Some(Held {
                        kind,
                        slot: Some(index),
                        since: 0,
                        until: None,
                    });
                }
                Some(change)
            })
            .collect();
        let (weights, unplaceable) =
            Forecast::new(outlook).weights(&changes, |items| self.chooser.shuffle(items));
        let mut odds = floored(weights);
        odds.unplaceable = unplaceable;
        let counted = self.counted(at, index, cards.iter().map(|card| card.card));
        for (w, &kind) in odds.weights.iter_mut().zip(rest) {
            *w *= self.memory.draw_weight(kind, at)
                * counted.as_ref().map_or(1.0, |c| c.weight(self.db, kind));
        }
        odds
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    const A: CardId = CardId::new(1);
    const B: CardId = CardId::new(2);

    /// `A` の需要。`fit` があれば、手札のうち引いた枠が `fit` に含まれる札だけを使う。
    fn want(fit: Option<&[usize]>, draws: &[usize]) -> Want {
        Want {
            need: Need {
                key: Key::Kind(A),
                hand: Slots::default(),
                draws: draws.iter().copied().collect(),
            },
            kind: A,
            since: 0,
            limit: 100,
            fit: fit.map(|fit| fit.iter().copied().collect()),
            presence: false,
            guess: false,
        }
    }

    /// `slot` 番の枠で引いた `A`。
    fn held(slot: usize) -> Held {
        Held {
            kind: A,
            slot: Some(slot),
            since: 0,
            until: None,
        }
    }

    /// 手札が `hand` で、山札3枚のうち `A` が1枚。
    fn forecast(wants: Vec<Want>, hand: &[Held]) -> Forecast {
        let mut stock: Stock<Key> = Stock {
            size: 3,
            ..Default::default()
        };
        stock.pools.or_default(Key::Kind(A)).deck = 1;
        let hand: Vec<_> = (0..)
            .zip(hand)
            .map(|(n, &held)| (Some(InstanceId(n)), held))
            .collect();
        Forecast::new(Outlook::new(wants, &hand, stock))
    }

    fn losing(lost: usize) -> Change {
        Change {
            lost: Some(lost),
            ..Change::default()
        }
    }

    fn gaining(slot: usize) -> Change {
        Change {
            gained: Some(held(slot)),
            ..Change::default()
        }
    }

    #[test]
    fn cards_of_one_kind_drawn_in_different_slots_are_not_reused_for_each_other() {
        // 1件目を満たせるのは枠0で引いた `A` だけ。2件目は手札のどちらの `A` でも、枠5で引く `A` でもよい。
        let wants = vec![want(Some(&[0]), &[]), want(None, &[5])];
        let mut after_loss = forecast(wants, &[held(0), held(1)]);
        // 枠0の札を失うと1件目を満たせない。枠1の札を失うと2件目を満たすには枠5で `A` を引く必要がある（確率1/3）。
        assert_eq!(after_loss.chance(losing(0)), None);
        let lost = after_loss.chance(losing(1)).expect("placeable");
        assert!((lost - 1.0 / 3.0).abs() < 1e-12);

        let mut after_draw = forecast(vec![want(Some(&[0]), &[])], &[]);
        assert_eq!(after_draw.chance(gaining(0)), Some(1.0));
        assert_eq!(after_draw.chance(gaining(1)), None);
    }

    #[test]
    fn kinds_that_nothing_asks_for_are_computed_once_and_give_the_same_bits() {
        let c = CardId::new(3);
        let mut forecast = forecast(vec![want(None, &[0, 1])], &[]);
        for kind in [B, c] {
            forecast
                .outlook
                .stock
                .pools
                .or_default(Key::Kind(kind))
                .deck = 1;
        }
        let mut forecast = Forecast::new(forecast.outlook);
        let take = |kind| {
            let mut change = Change::taking(Key::Kind(kind), false);
            change.gained = Some(Held {
                kind,
                slot: Some(0),
                since: 0,
                until: None,
            });
            change
        };
        let bits = |forecast: &mut Forecast, kind| forecast.evaluate(&take(kind)).map(f64::to_bits);
        assert_eq!(bits(&mut forecast, B), bits(&mut forecast, c));
        assert!(forecast.alike(take(B)) == forecast.alike(take(c)));
        assert!(forecast.alike(take(B)) != forecast.alike(take(A)));
        for kind in [B, c, A] {
            assert_eq!(
                forecast.chance(take(kind)).map(f64::to_bits),
                bits(&mut forecast, kind)
            );
        }
    }

    const C: CardId = CardId::new(3);

    /// `draws` の枠で引ける `kind` の需要。
    fn need_of(kind: CardId, limit: usize, draws: &[usize]) -> Want {
        Want {
            need: Need {
                key: Key::Kind(kind),
                hand: Slots::default(),
                draws: draws.iter().copied().collect(),
            },
            kind,
            since: 0,
            limit,
            fit: None,
            presence: false,
            guess: false,
        }
    }

    /// 山札は `A` が1枚、`B` が3枚と、`extra` の種類と枚数。
    fn outlook_of(wants: Vec<Want>, extra: &[(CardId, usize)]) -> Outlook {
        let mut stock: Stock<Key> = Stock {
            size: 4 + extra.iter().map(|&(_, deck)| deck).sum::<usize>(),
            ..Default::default()
        };
        stock.pools.or_default(Key::Kind(A)).deck = 1;
        stock.pools.or_default(Key::Kind(B)).deck = 3;
        for &(kind, deck) in extra {
            stock.pools.or_default(Key::Kind(kind)).deck = deck;
        }
        Outlook::new(wants, &[], stock)
    }

    /// 手札に入らずに山札から出る `kind`。
    fn milled(kind: CardId) -> Option<Change> {
        Some(Change::taking(Key::Kind(kind), false))
    }

    fn weights(outlook: Outlook, changes: &[Option<Change>], reverse: bool) -> Vec<f64> {
        Forecast::new(outlook)
            .weights(changes, |items| {
                if reverse {
                    items.reverse();
                }
            })
            .0
    }

    #[test]
    fn a_demand_that_cannot_be_placed_is_dropped_from_every_choice_alike() {
        // `C` は山札に無く、置けない。`A` を失う選択肢だけから `A` の需要を外すと、失う方が重くなる。
        let wants = vec![need_of(C, 100, &[1]), need_of(A, 100, &[0])];
        let found = weights(outlook_of(wants, &[]), &[milled(B), milled(A)], false);
        assert!((found[0] - 1.0 / 3.0).abs() < 1e-12, "{found:?}");
        assert_eq!(found[1], 0.0, "{found:?}");
    }

    #[test]
    fn demands_that_only_together_cannot_be_placed_are_cut_at_the_latest_deadline() {
        // `C` は1枚で、需要は2件。期限の早い方と `A` の需要を残す。
        let wants = vec![
            need_of(C, 30, &[1, 2]),
            need_of(C, 20, &[1, 2]),
            need_of(A, 40, &[0]),
        ];
        let found = weights(outlook_of(wants, &[(C, 1)]), &[milled(B), milled(A)], false);
        assert!(found[0] > 0.0 && found[1] == 0.0, "{found:?}");
    }

    #[test]
    fn demands_with_the_same_deadline_are_kept_in_the_order_the_shuffle_gives() {
        // 引ける枠が1つしかないので、`A` と `C` の需要のうち抽選で先になった方だけが残る。
        let wants = || vec![need_of(A, 100, &[0]), need_of(C, 100, &[0])];
        let changes = [milled(A), milled(C), milled(B)];
        let kept_a = weights(outlook_of(wants(), &[(C, 1)]), &changes, false);
        let kept_b = weights(outlook_of(wants(), &[(C, 1)]), &changes, true);
        assert_eq!(kept_a[0], 0.0, "{kept_a:?}");
        assert!(kept_a[1] > 0.0, "{kept_a:?}");
        assert_eq!(kept_b[1], 0.0, "{kept_b:?}");
        assert!(kept_b[0] > 0.0, "{kept_b:?}");
    }

    #[test]
    fn an_earlier_demand_is_kept_whatever_the_shuffle_gives() {
        let wants = || vec![need_of(A, 100, &[0]), need_of(C, 50, &[0])];
        for reverse in [false, true] {
            let found = weights(
                outlook_of(wants(), &[(C, 1)]),
                &[milled(A), milled(C), milled(B)],
                reverse,
            );
            assert!(found[0] > 0.0 && found[1] == 0.0, "{found:?}");
        }
    }

    #[test]
    fn a_pool_rule_is_relaxed_before_a_demand() {
        // `A` の区分は後で使う1枚を残す決まりで、需要に使える札が無い。決まりを外して需要を残す。
        let mut outlook = outlook_of(vec![need_of(A, 100, &[0])], &[]);
        outlook.stock.pools.or_default(Key::Kind(A)).held = 1;
        let found = weights(outlook, &[milled(B), milled(A)], false);
        assert!((found[0] - 1.0 / 3.0).abs() < 1e-12, "{found:?}");
        assert_eq!(found[1], 0.0, "{found:?}");
    }

    #[test]
    fn a_leaving_rule_is_kept_when_a_card_held_for_later_meets_it() {
        // `A` が山札から出る決まりは、後で出る1枚が満たすので、2つの決まりは両立する。`B` の決まりは満たせない。
        let mut outlook = outlook_of(vec![], &[]);
        let a = outlook.stock.pools.or_default(Key::Kind(A));
        a.held = 1;
        a.leaves = Some((Slots::default(), 1));
        outlook.stock.pools.or_default(Key::Kind(B)).leaves = Some((Slots::default(), 1));
        // 抽選では、単独では満たせない `A` の決まりが先になる。
        let relaxed = Forecast::new(outlook).relaxed(&[Some(Change::default())], &[], |items| {
            if items.len() == 3 {
                items.copy_from_slice(&[1, 0, 2]);
            }
        });
        let pool = |kind| relaxed.stock.pools.get(Key::Kind(kind)).expect("a pool");
        assert_eq!(pool(A).held, 1);
        assert!(pool(A).leaves.is_some());
        assert!(pool(B).leaves.is_none());
    }

    #[test]
    fn a_narrowed_window_is_restored_when_its_rule_is_relaxed() {
        // `A` は枠0で山札から出る必要があるが、需要を満たせるのは枠1だけ。この制限を外すと枠1を使える。
        let mut outlook = outlook_of(vec![need_of(A, 100, &[1])], &[]);
        outlook.stock.pools.or_default(Key::Kind(A)).leaves = Some(([0].into_iter().collect(), 1));
        let found = weights(outlook, &[milled(B), milled(A)], false);
        assert!(found[0] > 0.0, "{found:?}");
        assert_eq!(found[1], 0.0, "{found:?}");
    }

    #[test]
    fn a_card_named_later_serves_only_a_demand_that_keeps_it_in_hand() {
        let held = Held {
            kind: A,
            slot: None,
            since: 0,
            until: Some(20),
        };
        let mut want = need_of(A, 20, &[]);
        assert!(!want.met_by(&held));
        want.presence = true;
        assert!(want.met_by(&held));
        want.limit = 21;
        assert!(!want.met_by(&held));
    }

    #[test]
    fn dropping_only_a_guess_is_not_reported_as_unplaceable() {
        // `C` は山札に無く、置けない。推測なら黙って外し、需要なら置けなかったと印を付ける。
        for guess in [true, false] {
            let mut missing = need_of(C, 100, &[0]);
            missing.guess = guess;
            let wants = vec![missing, need_of(A, 100, &[1])];
            let (_, unplaceable) =
                Forecast::new(outlook_of(wants, &[])).weights(&[milled(B), milled(A)], |_| {});
            assert_eq!(unplaceable, !guess);
        }
    }

    #[test]
    fn a_choice_leaves_the_base_outlook_as_it_was() {
        let mut forecast = forecast(vec![want(None, &[0, 1])], &[]);
        let base = forecast.chance(Change::default());
        let changes = [
            Change::taking(Key::Kind(A), false),
            Change::taking(Key::Kind(A), true).with_back(Back::Returned),
            Change::taking(Key::Kind(B), false).with_back(Back::Deck),
        ];
        for change in changes {
            forecast.evaluate(&change);
            let after = forecast.evaluate(&Change::default());
            assert_eq!(after.map(f64::to_bits), base.map(f64::to_bits));
        }
        let outlook = &forecast.outlook;
        assert_eq!(outlook.stock.size, 3);
        assert!(outlook.stock.pools.get(Key::Kind(B)).is_none());
    }
}
