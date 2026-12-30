//! 残りの需要を手札と今後の引きの枠にまとめて割り当てる。
//!
//! 置けるかは二部グラフの最大マッチングで正確に決め、置けるときの割合だけを見積もる。
//! 引く札を選ぶときも、手札から見えずに出る札を選ぶときも、選んだ後の状態をここで見込む。
//! ここで出すのは重みで、0でも選択肢は消えない（下限は呼び出し側が付ける）。

use alloc::vec::Vec;

/// 番号の集合。番号ごとに1ビットを使い、64以上の番号を追加するときだけヒープに領域を確保する。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Slots {
    /// 番号0〜63。
    low: u64,
    /// 64以上の番号。64個ごとに1語。
    high: Vec<u64>,
}

impl Slots {
    pub(super) fn insert(&mut self, slot: usize) {
        if slot < 64 {
            self.low |= 1 << slot;
            return;
        }
        let word = slot / 64 - 1;
        if word >= self.high.len() {
            self.high.resize(word + 1, 0);
        }
        self.high[word] |= 1 << (slot % 64);
    }

    pub(super) fn remove(&mut self, slot: usize) {
        let word = if slot < 64 {
            Some(&mut self.low)
        } else {
            self.high.get_mut(slot / 64 - 1)
        };
        if let Some(word) = word {
            *word &= !(1 << (slot % 64));
        }
    }

    pub(super) fn contains(&self, slot: usize) -> bool {
        let word = if slot < 64 {
            Some(&self.low)
        } else {
            self.high.get(slot / 64 - 1)
        };
        word.is_some_and(|w| w & (1 << (slot % 64)) != 0)
    }

    #[inline]
    pub(super) fn len(&self) -> usize {
        self.words().map(|w| w.count_ones() as usize).sum()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.words().all(|w| w == 0)
    }

    #[inline]
    fn words(&self) -> impl Iterator<Item = u64> + '_ {
        core::iter::once(self.low).chain(self.high.iter().copied())
    }

    #[inline]
    fn common(&self, other: &Self) -> usize {
        self.words()
            .zip(other.words())
            .map(|(a, b)| (a & b).count_ones() as usize)
            .sum()
    }

    /// 両方にある番号。
    pub(super) fn intersection(&self, other: &Self) -> Self {
        Self {
            low: self.low & other.low,
            high: self
                .high
                .iter()
                .zip(&other.high)
                .map(|(a, b)| a & b)
                .collect(),
        }
    }

    /// `other` に無い番号。
    fn difference(&self, other: &Self) -> Self {
        Self {
            low: self.low & !other.low,
            high: self
                .high
                .iter()
                .enumerate()
                .map(|(i, a)| a & !other.high.get(i).copied().unwrap_or(0))
                .collect(),
        }
    }

    /// 番号の小さい順。
    #[inline]
    pub(super) fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.words().enumerate().flat_map(|(word, mut bits)| {
            core::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let bit = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                Some(word * 64 + bit)
            })
        })
    }
}

impl FromIterator<usize> for Slots {
    fn from_iter<I: IntoIterator<Item = usize>>(iter: I) -> Self {
        let mut slots = Self::default();
        for slot in iter {
            slots.insert(slot);
        }
        slots
    }
}

/// 残りの需要。`K` は需要を満たせる個体の区分（カードIDか個体IDなど）。
#[derive(Clone, Debug)]
pub(super) struct Need<K> {
    pub key: K,
    /// 手札・今引く札・公開で手札に加わる札のうち、需要を満たせる札の番号。
    pub hand: Slots,
    /// これからの引きの枠のうち、満たせるもの。
    pub draws: Slots,
}

/// 区分ごとの、デッキに残る札。
#[derive(Clone, Debug, Default)]
pub(super) struct Pool {
    /// どの引きでも引ける枚数。
    pub deck: usize,
    /// マリガンで戻す札の枚数。引き直しでは引けない。
    pub returned: usize,
    /// 後の出来事で山札から出るので、需要には使えない枚数。
    pub held: usize,
    /// 後の出来事まで山札に1枚は残す必要がある場合、その出来事より前の引きの枠。
    pub kept: Option<Slots>,
    /// 引けなかった出来事より前に山札から出る必要がある枚数と、出せる枠。
    pub leaves: Option<(Slots, usize)>,
}

/// 山札の内訳。区分のキーの昇順に並べる。
#[derive(Clone, Debug)]
pub(super) struct Pools<K>(Vec<(K, Pool)>);

impl<K> Default for Pools<K> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<K: Ord + Copy> Pools<K> {
    #[inline]
    fn find(&self, key: K) -> Result<usize, usize> {
        self.0.binary_search_by_key(&key, |&(k, _)| k)
    }

    pub(super) fn get(&self, key: K) -> Option<&Pool> {
        self.find(key).ok().map(|i| &self.0[i].1)
    }

    pub(super) fn get_mut(&mut self, key: K) -> Option<&mut Pool> {
        self.find(key).ok().map(|i| &mut self.0[i].1)
    }

    /// `key` の区分。無ければ空の区分を加える。
    pub(super) fn or_default(&mut self, key: K) -> &mut Pool {
        let i = self.find(key).unwrap_or_else(|i| {
            self.0.insert(i, (key, Pool::default()));
            i
        });
        &mut self.0[i].1
    }

    /// `key` の区分を `pool` にする。`None` なら区分を除く。
    pub(super) fn set(&mut self, key: K, pool: Option<Pool>) {
        match (self.find(key), pool) {
            (Ok(i), Some(pool)) => self.0[i].1 = pool,
            (Ok(i), None) => {
                self.0.remove(i);
            }
            (Err(i), Some(pool)) => self.0.insert(i, (key, pool)),
            (Err(_), None) => {}
        }
    }

    fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn values_mut(&mut self) -> impl Iterator<Item = &mut Pool> {
        self.0.iter_mut().map(|(_, pool)| pool)
    }

    fn iter(&self) -> impl Iterator<Item = (K, &Pool)> {
        self.0.iter().map(|(key, pool)| (*key, pool))
    }
}

impl<K: Ord + Copy> FromIterator<(K, Pool)> for Pools<K> {
    fn from_iter<I: IntoIterator<Item = (K, Pool)>>(iter: I) -> Self {
        let mut pools = Self::default();
        for (key, pool) in iter {
            pools.set(key, Some(pool));
        }
        pools
    }
}

/// 引く元の山札。
#[derive(Clone, Debug)]
pub(super) struct Stock<K> {
    pub pools: Pools<K>,
    /// 山札の枚数。戻す札は含まない。
    pub size: usize,
    /// マリガンで戻す札の枚数の合計。
    pub returned: usize,
    /// 戻す札が山札に戻る前の、これからの引きの枠。
    pub early: Slots,
}

impl<K> Default for Stock<K> {
    fn default() -> Self {
        Self {
            pools: Pools::default(),
            size: 0,
            returned: 0,
            early: Slots::default(),
        }
    }
}

/// マッチングの右側の番号から、割り当てた需要を引く表。
#[derive(Debug, Default)]
struct Owners(Vec<usize>);

/// 需要を割り当てていないことを表す値。
const FREE: usize = usize::MAX;

impl Owners {
    #[inline]
    fn get(&self, i: usize) -> Option<usize> {
        self.0.get(i).copied().filter(|&need| need != FREE)
    }

    #[inline]
    fn set(&mut self, i: usize, need: usize) {
        if i >= self.0.len() {
            self.0.resize(i + 1, FREE);
        }
        self.0[i] = need;
    }

    fn clear(&mut self) {
        self.0.clear();
    }

    fn copy_from(&mut self, other: &Self) {
        self.0.clone_from(&other.0);
    }

    /// (右側の番号, 需要) の組。番号の小さい順。
    fn pairs(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.0
            .iter()
            .copied()
            .enumerate()
            .filter(|&(_, need)| need != FREE)
    }
}

/// マッチングの右側。`hand` の番号は手にある札、`draws` の番号は引きの枠。
#[derive(Debug, Default)]
struct Matching {
    hand: Owners,
    draws: Owners,
}

/// 需要 `need` に右側の札か枠を割り当てる。すでに別の需要に割り当てていれば、その需要をほかの札か枠に移せるか試す。
fn augment<K>(
    needs: &[Need<K>],
    matching: &mut Matching,
    need: usize,
    with_draws: bool,
    seen: &mut (Slots, Slots),
) -> bool {
    for card in needs[need].hand.iter() {
        if seen.0.contains(card) {
            continue;
        }
        seen.0.insert(card);
        let owner = matching.hand.get(card);
        if owner.is_none_or(|other| augment(needs, matching, other, with_draws, seen)) {
            matching.hand.set(card, need);
            return true;
        }
    }
    if !with_draws {
        return false;
    }
    for slot in needs[need].draws.iter() {
        if seen.1.contains(slot) {
            continue;
        }
        seen.1.insert(slot);
        let owner = matching.draws.get(slot);
        if owner.is_none_or(|other| augment(needs, matching, other, with_draws, seen)) {
            matching.draws.set(slot, need);
            return true;
        }
    }
    false
}

/// 見込みの計算に使う作業領域。選択肢の間で使い回す。
#[derive(Debug)]
pub(super) struct Workspace<K> {
    /// 残りの需要。呼び出し側が詰める。[`Self::chance`] が並べ替え、書き換える。
    pub needs: Vec<Need<K>>,
    /// 手札だけで需要を満たすときの割り当て。
    on_hand: Owners,
    matching: Matching,
    /// 需要の番号を並べる場所。
    order: Vec<usize>,
    /// 山札から引いて満たす需要の数。[`Pools`] の区分順に並べる。
    drawn: Vec<usize>,
}

impl<K> Default for Workspace<K> {
    fn default() -> Self {
        Self {
            needs: Vec::new(),
            on_hand: Owners::default(),
            matching: Matching::default(),
            order: Vec::new(),
            drawn: Vec::new(),
        }
    }
}

impl<K: Ord + Copy> Workspace<K> {
    /// 残りの需要を、手にある札と引きの枠に置ける見込み。置けなければ0。
    ///
    /// 引ける枠の少ない需要から順に手札を割り当てる。残りの需要に引きの枠を割り当て、その需要だけで割合を見積もる。
    pub(super) fn chance(&mut self, stock: &Stock<K>) -> f64 {
        for (_, pool) in stock.pools.iter() {
            if pool.deck + pool.returned < pool.held + usize::from(pool.kept.is_some()) {
                return 0.0;
            }
        }
        let needs = &mut self.needs;
        needs.sort_by_key(|n| (n.draws.len(), n.key));
        self.matching.hand.clear();
        for i in 0..needs.len() {
            let mut seen = (Slots::default(), Slots::default());
            augment(needs, &mut self.matching, i, false, &mut seen);
        }
        self.on_hand.copy_from(&self.matching.hand);
        // 割り当てた札が途中で変わることがあるので、最終的な対応表から手札で満たす需要を求める。
        let held: Slots = self.on_hand.pairs().map(|(_, need)| need).collect();

        // 山札から引いて満たす需要を区分ごとに数え、枚数の上限を超えないか確かめる。
        let real = needs.len();
        self.drawn.clear();
        self.drawn.resize(stock.pools.len(), 0);
        for (i, need) in needs.iter().enumerate() {
            if !held.contains(i)
                && let Ok(pool) = stock.pools.find(need.key)
            {
                self.drawn[pool] += 1;
            }
        }
        for ((key, pool), &used) in stock.pools.iter().zip(&self.drawn) {
            let available = (pool.deck + pool.returned).saturating_sub(pool.held);
            if used > available {
                return 0.0;
            }
            let Some((window, count)) = &pool.leaves else {
                continue;
            };
            // 区分の全枚数が山札から出るなら、需要を満たす札も引けなかった出来事より前に引く必要がある。
            if *count >= pool.deck + pool.returned {
                for (i, need) in needs[..real].iter_mut().enumerate() {
                    if need.key == key && !held.contains(i) {
                        need.draws = need.draws.intersection(window);
                    }
                }
            }
            // 既存の需要を満たす札と後で名指しされる札を除き、残りの枚数分だけ需要を追加する。
            for _ in 0..count.saturating_sub(used + pool.held) {
                needs.push(Need {
                    key,
                    hand: Slots::default(),
                    draws: window.clone(),
                });
            }
        }

        if !self.place(&held, stock) {
            return 0.0;
        }
        self.order.clear();
        self.order
            .extend(self.matching.draws.pairs().map(|(_, need)| need));
        self.order.sort_unstable();
        estimate(&self.needs, &mut self.order, stock)
    }

    /// 手札だけでは満たせない需要に引きの枠も割り当てる。区分の上限を超えたら該当する枠を外して試し直す。
    /// 成功したら割り当てを `matching` に残して真を返す。
    fn place(&mut self, held: &Slots, stock: &Stock<K>) -> bool {
        self.matching.hand.copy_from(&self.on_hand);
        self.matching.draws.clear();
        let needs = &self.needs;
        self.order.clear();
        self.order
            .extend((0..needs.len()).filter(|&i| !held.contains(i)));
        self.order
            .sort_by_key(|&i| (needs[i].draws.len(), needs[i].key));
        for &i in &self.order {
            let mut seen = (Slots::default(), Slots::default());
            if !augment(needs, &mut self.matching, i, true, &mut seen) {
                return false;
            }
        }
        let Some((window, users)) = over_cap(needs, &self.matching, stock) else {
            return true;
        };
        for need in users {
            let draws = self.needs[need].draws.clone();
            self.needs[need].draws = draws.difference(&window);
            let retry = self.place(held, stock);
            self.needs[need].draws = draws;
            if retry {
                return true;
            }
        }
        false
    }
}

/// 区分ごとの枚数の上限を超えた引きの範囲と、そこに割り当てた需要。需要は枠の番号の順。
///
/// 戻す札は引き直しの枠では引けない。後の出来事のために残す札は、その出来事より前には引き切れない。
fn over_cap<K: Ord + Copy>(
    needs: &[Need<K>],
    matching: &Matching,
    stock: &Stock<K>,
) -> Option<(Slots, Vec<usize>)> {
    for (key, pool) in stock.pools.iter() {
        // 引き直しの枠も残す札も無ければ、枠の範囲ごとに上限を調べる必要は無い。
        if pool.kept.is_none() && stock.early.is_empty() {
            continue;
        }
        // `window` の中の枠に割り当てた、この区分の需要の数。
        let used = |window: &Slots| {
            matching
                .draws
                .pairs()
                .filter(|&(slot, need)| needs[need].key == key && window.contains(slot))
                .count()
        };
        let window = if used(&stock.early) > pool.deck {
            &stock.early
        } else {
            match &pool.kept {
                Some(kept) if used(kept) + pool.held + 1 > pool.deck + pool.returned => kept,
                _ => continue,
            }
        };
        let users = matching
            .draws
            .pairs()
            .filter(|&(slot, need)| needs[need].key == key && window.contains(slot))
            .map(|(_, need)| need)
            .collect();
        return Some((window.clone(), users));
    }
    None
}

/// 引きの枠に割り当てた需要について、実際に引ける割合を見積もる。`order` は需要の番号の並び。
///
/// 枠の少ない需要から置き、置くカードと置き先の枠の組の数を、カードの行き先の数で割って掛ける。
/// 先に置いた需要は、それぞれの候補の枠を等確率で埋めるとみなす。
/// 同じ種類の需要では、札を入れ替えても条件を満たす分を割り引く。
fn estimate<K: Ord + Copy>(needs: &[Need<K>], order: &mut [usize], stock: &Stock<K>) -> f64 {
    order.sort_by_key(|&i| (needs[i].draws.len(), needs[i].key));
    // 引き直しの枠の数と、戻す札が山札に戻った後の枚数。
    let early_total = stock.early.len();
    let after = (stock.size.saturating_sub(early_total) + stock.returned).max(1);
    let mut total = 1.0;
    for (placed, &i) in order.iter().enumerate() {
        let demand = &needs[i];
        let earlier = || order[..placed].iter().map(|&i| &needs[i]);
        let (deck, returned) = stock
            .pools
            .get(demand.key)
            .map_or((0, 0), |pool| (pool.deck, pool.returned));
        let copies = deck + returned;
        // 同じ区分で先に置いた需要の数。
        let before = earlier().filter(|p| p.key == demand.key).count();
        let cards = copies.saturating_sub(before);
        let filled: f64 = earlier()
            .map(|p| p.draws.common(&demand.draws) as f64 / p.draws.len().max(1) as f64)
            .sum();
        let len = demand.draws.len();
        // 同じ種類の需要どうしは、枠を入れ替えても同じ置き方になる。入れ替えられる分を割り引く。
        let free = len.saturating_sub(before).max(1) as f64;
        let swappable: f64 = earlier()
            .filter(|p| p.key == demand.key)
            .map(|p| p.draws.common(&demand.draws).saturating_sub(before) as f64 / free)
            .sum();
        let distinct = 1.0 - swappable / (before + 1) as f64;
        let slots = (len as f64 - filled).max(1.0) * distinct;
        // 引き直しの枠の1枚あたりの確率を1としたときの、この需要の札の枠ごとの重みの平均。
        let early = demand.draws.common(&stock.early);
        let late = len - early;
        let regular = early as f64
            + late as f64 * stock.size.saturating_sub(early_total) as f64 / after as f64;
        let back = late as f64 * stock.size as f64 / after as f64;
        let share = (deck as f64 * regular + returned as f64 * back)
            / copies.max(1) as f64
            / len.max(1) as f64;
        total *= cards as f64 * slots * share / stock.size.saturating_sub(placed).max(1) as f64;
    }
    total
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    fn slots(list: &[usize]) -> Slots {
        list.iter().copied().collect()
    }

    fn need(key: u8, hand: &[usize], draws: &[usize]) -> Need<u8> {
        Need {
            key,
            hand: slots(hand),
            draws: slots(draws),
        }
    }

    fn pool(deck: usize) -> Pool {
        Pool {
            deck,
            ..Default::default()
        }
    }

    fn stock(pools: &[(u8, Pool)], size: usize) -> Stock<u8> {
        Stock {
            pools: pools.iter().cloned().collect(),
            size,
            ..Default::default()
        }
    }

    fn one_each(keys: &[u8], size: usize) -> Stock<u8> {
        let pools: Vec<(u8, Pool)> = keys.iter().map(|&k| (k, pool(1))).collect();
        stock(&pools, size)
    }

    fn chance(needs: &[Need<u8>], stock: &Stock<u8>) -> f64 {
        let mut work = Workspace {
            needs: needs.to_vec(),
            ..Default::default()
        };
        work.chance(stock)
    }

    fn close(p: f64, want: f64) {
        assert!((p - want).abs() < 1e-12, "{p} != {want}");
    }

    #[test]
    fn a_kept_card_is_not_drawn_before_it_is_needed_in_the_deck() {
        // 後の出来事まで山札に残す必要があるカードが1枚しか無い。それより前の枠では引けない。
        let kept = Pool {
            kept: Some(slots(&[0])),
            ..pool(1)
        };
        let before = [need(1, &[], &[0])];
        close(chance(&before, &stock(&[(1, kept.clone())], 3)), 0.0);
        let after = [need(1, &[], &[1])];
        assert!(chance(&after, &stock(&[(1, kept)], 3)) > 0.0);
    }

    #[test]
    fn demands_of_one_kind_do_not_count_swapped_cards_twice() {
        // 4枚の山札に1が2枚。2枚とも引きの枠0〜2に来るのは、6通りの置き方のうち3通り。
        let same = [need(1, &[], &[0, 1, 2]), need(1, &[], &[0, 1, 2])];
        close(chance(&same, &stock(&[(1, pool(2))], 4)), 0.5);
        // 片方は枠0か1、もう片方は枠0〜3。2枚とも枠2と3に来る1通りだけが合わない。
        let nested = [need(1, &[], &[0, 1]), need(1, &[], &[0, 1, 2, 3])];
        close(chance(&nested, &stock(&[(1, pool(2))], 4)), 5.0 / 6.0);
        // 6枚の山札に1が3枚。3枚とも枠0〜2に来るのは、20通りのうち1通り。
        let three = vec![need(1, &[], &[0, 1, 2]); 3];
        close(chance(&three, &stock(&[(1, pool(3))], 6)), 0.05);
    }

    #[test]
    fn nested_slots_give_the_exact_chance() {
        // 5枚のうち1は先頭、2は先頭から2枚以内に来る確率が `(1/5) × (1/4)`。
        let needs = [need(1, &[], &[0]), need(2, &[], &[0, 1])];
        close(chance(&needs, &one_each(&[1, 2], 5)), 0.05);
    }

    #[test]
    fn crossing_slots_that_can_all_be_filled_keep_a_chance() {
        // 枠0は1・2・3のどれでも使える。枠1は2専用、枠2は3専用なので、3つとも置ける。
        let needs = [
            need(1, &[], &[0]),
            need(2, &[], &[0, 1]),
            need(3, &[], &[0, 2]),
        ];
        assert!(chance(&needs, &one_each(&[1, 2, 3], 5)) > 0.0);
    }

    #[test]
    fn more_demands_than_slots_have_no_chance() {
        let needs = [need(1, &[], &[0]), need(2, &[], &[0])];
        close(chance(&needs, &one_each(&[1, 2], 5)), 0.0);
    }

    #[test]
    fn slots_past_one_word_behave_as_a_set() {
        let list = |s: &Slots| s.iter().collect::<Vec<_>>();
        let a = slots(&[3, 64, 130]);
        let b = slots(&[3, 130, 200]);
        assert_eq!(list(&a), [3, 64, 130]);
        assert_eq!(a.len(), 3);
        assert!(a.contains(64) && a.contains(130));
        assert!(!a.contains(65) && !a.contains(500));
        assert_eq!(a.common(&b), 2);
        assert_eq!(list(&a.intersection(&b)), [3, 130]);
        assert_eq!(list(&a.difference(&b)), [64]);
        let mut c = a.clone();
        c.remove(130);
        c.remove(3);
        c.remove(999);
        assert_eq!(list(&c), [64]);
        assert!(!c.is_empty());
        c.remove(64);
        assert!(c.is_empty());
    }

    #[test]
    fn a_card_on_hand_past_one_word_meets_a_demand() {
        close(chance(&[need(1, &[70], &[])], &one_each(&[1], 6)), 1.0);
    }

    #[test]
    fn slots_past_one_word_are_counted() {
        let needs = [need(1, &[], &[3, 64, 130])];
        close(chance(&needs, &one_each(&[1], 6)), 0.5);
    }

    #[test]
    fn a_card_on_hand_goes_to_the_demand_with_the_fewest_slots() {
        // 山札はA・A・B、引く枠は今と次の2つ。先に使うAはどちらの枠でもよく、後に使うAは今の枠でだけ値が合う。
        // 今引いたA（手札の0番）を後の需要に割り当てる。残り2枚の山札から次にもう1枚のAを引く確率は1/2。
        let needs = [need(1, &[0], &[1]), need(1, &[0], &[])];
        close(
            chance(&needs, &stock(&[(1, pool(1)), (2, pool(1))], 2)),
            0.5,
        );
        // 今Bを引くと、今の枠でしか合わないAは置けない。
        let without = [need(1, &[], &[1]), need(1, &[], &[])];
        close(chance(&without, &stock(&[(1, pool(2))], 2)), 0.0);
    }

    #[test]
    fn a_draw_that_leaves_before_a_miss_is_counted_once() {
        // 山札はA・B、引く枠は0と1。Aは1の引きより前に山札から出る必要があり、使う需要が1つある。
        let pools = |count| {
            let leaving = Pool {
                leaves: Some((slots(&[0]), count)),
                ..pool(1)
            };
            stock(&[(1, leaving), (2, pool(1))], 2)
        };
        let needs = [need(1, &[], &[0, 1])];
        // Aを使うには、引けなかった出来事より前の枠0で引く必要がある。確率は1/2。
        close(chance(&needs, &pools(1)), 0.5);
        // Aを使わなくても、同じ枠で山札から出る必要がある。
        close(chance(&[], &pools(1)), 0.5);
    }

    #[test]
    fn a_returned_card_is_not_redrawn_but_can_be_drawn_later() {
        // 山札3枚と戻す札1枚。Aは戻す札だけで、引き直しの枠0では引けない。
        let mut stock: Stock<u8> = stock(
            &[(
                1,
                Pool {
                    returned: 1,
                    ..Default::default()
                },
            )],
            3,
        );
        stock.returned = 1;
        stock.early = slots(&[0]);
        close(chance(&[need(1, &[], &[0])], &stock), 0.0);
        // 手番の引き1番：引き直しの後の山札は3枚（3−1＋1）。
        close(chance(&[need(1, &[], &[1])], &stock), 1.0 / 3.0);
    }
}
