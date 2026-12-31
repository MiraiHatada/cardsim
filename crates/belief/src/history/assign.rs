//! 残りの需要を手札と今後の引きの枠にまとめて割り当てる。
//!
//! 置けるかは二部グラフの最大マッチングで正確に決め、置けるときの割合だけを見積もる。
//! 引く札を選ぶときも、手札から見えずに出る札を選ぶときも、選んだ後の状態をここで見込む。
//! ここで出すのは重みで、0でも選択肢は消えない（下限は呼び出し側が付ける）。

use alloc::vec::Vec;

/// 番号の集合。番号ごとに1ビットを使い、128以上の番号を追加するときだけヒープに領域を確保する。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Slots {
    /// 番号0〜127。長い対局でも引きの枠はほぼこの範囲。
    low: [u64; 2],
    /// 128以上の番号。64個ごとに1語。
    high: Vec<u64>,
}

impl Slots {
    pub(super) fn insert(&mut self, slot: usize) {
        let word = slot / 64;
        let words = if word < 2 {
            &mut self.low[..]
        } else {
            if word - 2 >= self.high.len() {
                self.high.resize(word - 1, 0);
            }
            &mut self.high[..]
        };
        words[if word < 2 { word } else { word - 2 }] |= 1 << (slot % 64);
    }

    pub(super) fn remove(&mut self, slot: usize) {
        let word = match slot / 64 {
            i @ 0..=1 => Some(&mut self.low[i]),
            i => self.high.get_mut(i - 2),
        };
        if let Some(word) = word {
            *word &= !(1 << (slot % 64));
        }
    }

    /// 0以上 `end` 未満の番号。
    pub(super) fn below(end: usize) -> Self {
        let mut slots = Self::default();
        for word in 0..end.div_ceil(64) {
            let bits = match end - word * 64 {
                n @ 0..64 => (1u64 << n) - 1,
                _ => u64::MAX,
            };
            match word {
                0..=1 => slots.low[word] = bits,
                _ => slots.high.push(bits),
            }
        }
        slots
    }

    pub(super) fn contains(&self, slot: usize) -> bool {
        let word = match slot / 64 {
            i @ 0..=1 => Some(&self.low[i]),
            i => self.high.get(i - 2),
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
        self.low.iter().chain(&self.high).copied()
    }

    /// 両方にある番号。
    pub(super) fn intersection(&self, other: &Self) -> Self {
        Self {
            low: [self.low[0] & other.low[0], self.low[1] & other.low[1]],
            high: self
                .high
                .iter()
                .zip(&other.high)
                .map(|(a, b)| a & b)
                .collect(),
        }
    }

    /// `from` 以上 `end` 未満の番号。
    pub(super) fn range(&self, from: usize, end: usize) -> Self {
        // `i` 語目のうち範囲に入るビット。
        let mask = |i: usize| {
            let below = |n: usize| match n.saturating_sub(i * 64) {
                n @ 0..64 => (1u64 << n) - 1,
                _ => u64::MAX,
            };
            below(end) & !below(from)
        };
        Self {
            low: [self.low[0] & mask(0), self.low[1] & mask(1)],
            high: self
                .high
                .iter()
                .enumerate()
                .map(|(i, word)| word & mask(i + 2))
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

impl Pool {
    fn counts(&self) -> Counts {
        Counts {
            deck: self.deck,
            returned: self.returned,
            leaves: self.leaves.as_ref().map_or(0, |&(_, count)| count),
        }
    }
}

/// 山札に戻す札の扱い。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Back {
    /// 引き直しでも引ける。
    Deck,
    /// マリガンで戻す札。引き直しでは引けない。
    Returned,
}

/// 山札の1区分の変化。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Shift<K> {
    pub key: K,
    /// 山札から出る札が無ければ `None`。あれば、引けなかった出来事より前に出る必要があるか。
    pub taken: Option<bool>,
    /// この区分に戻す札の扱い。
    pub back: Option<Back>,
}

/// 区分の値のうち、選択で変わるもの。
#[derive(Clone, Copy, Debug, Default)]
struct Counts {
    deck: usize,
    returned: usize,
    /// [`Pool::leaves`] の枚数。
    leaves: usize,
}

impl Counts {
    /// `shift` を適用した後の区分 `pool` と山札の枚数 `size`。山札から出る札に対応する区分が無ければ、山札の枚数だけを減らす。
    fn shifted<K>(pool: Option<Self>, size: usize, shift: &Shift<K>) -> (Option<Self>, usize) {
        let (mut pool, mut size) = (pool, size);
        if let Some(leaving) = shift.taken {
            if let Some(counts) = &mut pool {
                counts.deck = counts.deck.saturating_sub(1);
                if leaving {
                    counts.leaves = counts.leaves.saturating_sub(1);
                }
            }
            size = size.saturating_sub(1);
        }
        match shift.back {
            Some(Back::Deck) => {
                pool.get_or_insert_default().deck += 1;
                size += 1;
            }
            Some(Back::Returned) => pool.get_or_insert_default().returned += 1,
            None => {}
        }
        (pool, size)
    }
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

    pub(super) fn values_mut(&mut self) -> impl Iterator<Item = &mut Pool> {
        self.0.iter_mut().map(|(_, pool)| pool)
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (K, &Pool)> {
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

impl<K: Ord + Copy> Stock<K> {
    pub(super) fn shift(&mut self, shift: &Shift<K>) {
        let pool = self.pools.get(shift.key).map(Pool::counts);
        let (counts, size) = Counts::shifted(pool, self.size, shift);
        self.size = size;
        if let Some(counts) = counts {
            let pool = self.pools.or_default(shift.key);
            pool.deck = counts.deck;
            pool.returned = counts.returned;
            if let Some((_, count)) = &mut pool.leaves {
                *count = counts.leaves;
            }
        }
    }
}

/// マッチングの右側の札か枠を、どの需要にも割り当てていないことを表す値。
const FREE: usize = usize::MAX;

/// `words` 語にそろえたビット列。
fn flat(slots: &Slots, words: usize) -> impl Iterator<Item = u64> + '_ {
    slots.words().chain(core::iter::repeat(0)).take(words)
}

/// `words` 語にそろえたビット列を順に並べる。
fn rows<'a>(sets: impl ExactSizeIterator<Item = &'a Slots>, words: usize) -> Vec<u64> {
    let mut rows = alloc::vec![0; sets.len() * words];
    for (row, set) in rows.chunks_exact_mut(words).zip(sets) {
        for (out, word) in row.iter_mut().zip(set.words()) {
            *out = word;
        }
    }
    rows
}

/// 立っているビットをすべて含むのに要る語数。
fn width(slots: &Slots) -> usize {
    slots
        .words()
        .enumerate()
        .filter(|&(_, word)| word != 0)
        .map(|(i, _)| i + 1)
        .max()
        .unwrap_or(0)
}

/// 両方にある番号の数。
#[inline]
fn common(a: &[u64], b: &[u64]) -> usize {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a & b).count_ones() as usize)
        .sum()
}

#[inline]
fn count(a: &[u64]) -> usize {
    a.iter().map(|w| w.count_ones() as usize).sum()
}

/// `row` にあって `seen` に無い、最小の番号。
#[inline]
fn first_open(row: &[u64], seen: &[u64]) -> Option<usize> {
    row.iter()
        .zip(seen)
        .enumerate()
        .find_map(|(i, (row, seen))| {
            let open = row & !seen;
            (open != 0).then(|| i * 64 + open.trailing_zeros() as usize)
        })
}

#[inline]
fn contains(a: &[u64], slot: usize) -> bool {
    a.get(slot / 64)
        .is_some_and(|w| w & (1 << (slot % 64)) != 0)
}

/// `from` の `head..tail` を除いた値を `to` に写す。
fn copy_around<T: Copy>(to: &mut Vec<T>, from: &[T], head: usize, tail: usize) {
    to.clear();
    to.extend_from_slice(&from[..head]);
    to.extend_from_slice(&from[tail..]);
}

/// 選択前の区分の状態。
struct BasePool {
    counts: Counts,
    held: usize,
    kept: Option<Vec<u64>>,
    /// [`Pool::leaves`] の枠。
    window: Option<Vec<u64>>,
}

/// 選択肢の間で共有する需要と山札の情報。
///
/// 需要は、引ける枠の少ない順、同じなら区分の順に並べ直して持つ。選択肢ごとの割り当てと見積もりはこの順に行う。
pub(super) struct Table<K> {
    /// 山札の区分と需要のキー。昇順。添え字を区分の番号にする。
    keys: Vec<K>,
    /// 区分の番号ごと。山札に区分が無ければ `None`。
    pools: Vec<Option<BasePool>>,
    /// 残す札や使えない札がある区分の番号。枚数の不足は、これらと選択で変わる区分だけで起こる。
    reserved: Vec<usize>,
    /// 需要か出る枠がある区分の番号。昇順。割り当ての不足は、これらだけで起こる。
    demanded: Vec<usize>,
    /// 並べ直した順の需要ごとの、呼び出し側の番号。
    caller: Vec<usize>,
    /// 呼び出し側の番号ごとの、並べ直した順。
    position: Vec<usize>,
    /// 需要ごとの区分の番号。
    kinds: Vec<usize>,
    /// 需要ごとの引ける枠の数。
    lens: Vec<usize>,
    /// 手札の番号の集合。需要ごとに `hand_words` 語。
    hand: Vec<u64>,
    /// 引きの枠の集合。需要ごとに `draw_words` 語。
    draws: Vec<u64>,
    hand_words: usize,
    draw_words: usize,
    size: usize,
    returned: usize,
    /// 戻す札が山札に戻る前の引きの枠。`draw_words` 語。
    early: Vec<u64>,
    /// 需要 `d` が使える枠のうち、先に置く需要 `p` が埋める枠数の期待値。添え字は `p * 需要の数 + d`。
    filled: Vec<f64>,
    /// `filled` の各行を計算済みか。
    made: Vec<bool>,
    /// 置けなかった需要の組。新しく使ったものから順に並べる。
    certificates: Vec<Certificate>,
}

/// 覚えておく [`Certificate`] の数。
const CERTIFICATES: usize = 8;

/// 需要の数が近傍（使える手札と引きの枠）の大きさを超える集合。Hallの定理より、この集合を含む需要は全部は満たせない。
struct Certificate {
    /// `Table` での需要の番号。
    needs: Vec<usize>,
    /// 組のどれかが置ける手札の番号の数。
    hand: usize,
    /// 組のどれかが置ける引きの枠の数。
    draws: usize,
}

impl<K: Ord + Copy> Table<K> {
    /// `cards` は手札の番号の数。選択で手札に加える札の番号も含める。
    pub(super) fn new(needs: &[Need<K>], stock: &Stock<K>, cards: usize) -> Self {
        let mut keys: Vec<K> = stock
            .pools
            .iter()
            .map(|(key, _)| key)
            .chain(needs.iter().map(|n| n.key))
            .collect();
        keys.sort_unstable();
        keys.dedup();
        let kind_of = |key: K| {
            keys.binary_search(&key)
                .expect("the keys include every need")
        };
        let mut caller: Vec<usize> = (0..needs.len()).collect();
        caller.sort_by_key(|&i| (needs[i].draws.len(), needs[i].key));
        let mut position = alloc::vec![0; needs.len()];
        for (at, &i) in caller.iter().enumerate() {
            position[i] = at;
        }

        let hand_words = needs
            .iter()
            .map(|n| width(&n.hand))
            .chain(core::iter::once(cards.div_ceil(64)))
            .max()
            .unwrap_or(1)
            .max(1);
        let windows = stock.pools.iter().flat_map(|(_, pool)| {
            pool.kept
                .iter()
                .chain(pool.leaves.iter().map(|(window, _)| window))
        });
        let draw_words = needs
            .iter()
            .map(|n| &n.draws)
            .chain(windows)
            .chain(core::iter::once(&stock.early))
            .map(width)
            .max()
            .unwrap_or(1)
            .max(1);

        let pools = keys
            .iter()
            .map(|&key| {
                stock.pools.get(key).map(|pool| BasePool {
                    counts: pool.counts(),
                    held: pool.held,
                    kept: pool.kept.as_ref().map(|s| flat(s, draw_words).collect()),
                    window: pool
                        .leaves
                        .as_ref()
                        .map(|(s, _)| flat(s, draw_words).collect()),
                })
            })
            .collect::<Vec<Option<BasePool>>>();
        let reserved = (0..keys.len())
            .filter(|&kind| {
                pools[kind]
                    .as_ref()
                    .is_some_and(|p| p.held > 0 || p.kept.is_some())
            })
            .collect();
        let mut demanded: Vec<usize> = needs.iter().map(|n| kind_of(n.key)).collect();
        demanded.extend(
            (0..keys.len())
                .filter(|&kind| pools[kind].as_ref().is_some_and(|p| p.window.is_some())),
        );
        demanded.sort_unstable();
        demanded.dedup();
        Self {
            pools,
            reserved,
            demanded,
            kinds: caller.iter().map(|&i| kind_of(needs[i].key)).collect(),
            lens: caller.iter().map(|&i| needs[i].draws.len()).collect(),
            hand: rows(caller.iter().map(|&i| &needs[i].hand), hand_words),
            draws: rows(caller.iter().map(|&i| &needs[i].draws), draw_words),
            hand_words,
            draw_words,
            size: stock.size,
            returned: stock.returned,
            early: flat(&stock.early, draw_words).collect(),
            filled: alloc::vec![0.0; needs.len() * needs.len()],
            made: alloc::vec![false; needs.len()],
            certificates: Vec::new(),
            caller,
            position,
            keys,
        }
    }

    /// `key` の区分の変化が、山札の枚数のほかに見込みを変えうるか。
    ///
    /// 偽の区分は需要も出る枠も残す札も無いので、どの区分でも同じ値になる。
    pub(super) fn concerns(&self, key: K) -> bool {
        self.keys.binary_search(&key).is_ok_and(|kind| {
            self.demanded.binary_search(&kind).is_ok() || self.reserved.contains(&kind)
        })
    }

    /// 割り当てに失敗した需要の集合 `needs` と、使える手札の枚数と引きの枠数を記録する。
    fn remember(&mut self, needs: Vec<usize>) {
        let (hw, dw) = (self.hand_words, self.draw_words);
        let union = |words: &[u64], w: usize| {
            (0..w)
                .map(|at| {
                    needs
                        .iter()
                        .fold(0, |all, &n| all | words[n * w + at])
                        .count_ones() as usize
                })
                .sum()
        };
        let certificate = Certificate {
            hand: union(&self.hand, hw),
            draws: union(&self.draws, dw),
            needs,
        };
        self.certificates.truncate(CERTIFICATES - 1);
        self.certificates.insert(0, certificate);
    }

    /// 記録した集合のうち、`edit` の後も手札と引きの枠が足りないと言い切れるものがあるか。
    ///
    /// 枠を狭める変化と手札から出る札は、置ける所を減らすだけなので数えない。
    fn refuted(&mut self, edit: &Edit<K>, gains: &impl Fn(usize) -> bool) -> bool {
        let removed = edit.removed.map(|i| self.position[i]);
        let found = self.certificates.iter().position(|c| {
            let needs = c.needs.len() - c.needs.iter().filter(|&&n| Some(n) == removed).count();
            let gained = edit.gained.is_some() && c.needs.iter().any(|&n| gains(self.caller[n]));
            c.hand + c.draws + usize::from(gained) < needs
        });
        if let Some(at) = found {
            self.certificates[..=at].rotate_right(1);
        }
        found.is_some()
    }

    /// `p` 番の需要が後の需要の枠を埋める見込みを `sum` に足す。`p` より後の需要の分だけ。
    fn add_filled(&mut self, p: usize, sum: &mut [f64]) {
        let n = self.lens.len();
        let row = p * n..(p + 1) * n;
        if !self.made[p] {
            self.made[p] = true;
            let w = self.draw_words;
            let own = &self.draws[p * w..(p + 1) * w];
            let len = self.lens[p].max(1) as f64;
            for (d, out) in self.filled[row.clone()].iter_mut().enumerate().skip(p + 1) {
                *out = common(own, &self.draws[d * w..(d + 1) * w]) as f64 / len;
            }
        }
        for (sum, &add) in sum[p + 1..].iter_mut().zip(&self.filled[row][p + 1..]) {
            *sum += add;
        }
    }
}

/// 選択による `Table` からの差分。
pub(super) struct Edit<K> {
    /// 除く需要の、呼び出し側の番号。
    pub removed: Option<usize>,
    /// 手札に加える札の番号。
    pub gained: Option<usize>,
    /// 手札から出る札の番号。
    pub lost: Option<usize>,
    pub shift: Option<Shift<K>>,
}

impl<K> Default for Edit<K> {
    fn default() -> Self {
        Self {
            removed: None,
            gained: None,
            lost: None,
            shift: None,
        }
    }
}

/// 見込みの計算に使う作業領域。選択肢の間で使い回す。
#[derive(Debug, Default)]
pub(super) struct Workspace {
    /// 変化した区分の番号と値。
    changed: Option<(usize, Option<Counts>)>,
    size: usize,
    /// この選択の需要。区分の番号・枠の数・手札の番号の集合・引きの枠の集合。
    kinds: Vec<usize>,
    lens: Vec<usize>,
    hand: Vec<u64>,
    draws: Vec<u64>,
    /// 各需要に対応する `Table` での番号。
    base: Vec<usize>,
    hand_words: usize,
    draw_words: usize,
    /// 右側の札・枠を割り当てた需要。無ければ [`FREE`]。
    hand_owners: Vec<usize>,
    draw_owners: Vec<usize>,
    /// 手札だけで需要を満たすときの割り当て。
    on_hand: Vec<usize>,
    seen_hand: Vec<u64>,
    seen_draws: Vec<u64>,
    /// 需要に割り当てた引きの枠。
    taken: Vec<u64>,
    /// 付け替えでたどっている需要と札・枠の番号。最後の値は枠かどうか。
    path: Vec<(usize, usize, bool)>,
    /// 割り当てでは手札で満たす需要、見積もりでは引きの枠で満たす需要に印を付ける。
    held: Vec<bool>,
    /// 山札から引いて満たす需要の数。区分の番号ごと。
    drawn: Vec<usize>,
    /// 需要の番号を並べる場所。
    order: Vec<usize>,
    /// 先に置いた需要が埋める枠数の期待値。`Table` の需要の順に並べる。
    sum: Vec<f64>,
    /// 区分の番号ごとの、置いた需要の数と、置いた需要の並びの先頭と末尾。
    placed: Vec<(usize, usize, usize)>,
    /// 同じ区分で次に置いた需要。
    next: Vec<usize>,
}

impl Workspace {
    /// 残りの需要を、手にある札と引きの枠に置ける見込み。置けなければ `None`。
    ///
    /// 引ける枠の少ない需要から順に手札を割り当てる。残りの需要に引きの枠を割り当て、その需要だけで割合を見積もる。
    /// `gains` は呼び出し側の番号の需要が、手札に加える札で満たせるか。
    pub(super) fn chance<K: Ord + Copy>(
        &mut self,
        table: &mut Table<K>,
        edit: &Edit<K>,
        gains: impl Fn(usize) -> bool,
    ) -> Option<f64> {
        if table.refuted(edit, &gains) {
            return None;
        }
        self.shift(table, edit);
        let changed = self.changed.map(|(kind, _)| kind);
        for kind in table.reserved.iter().copied().chain(changed) {
            if let Some(counts) = self.counts(table, kind) {
                let (held, kept) = table.pools[kind]
                    .as_ref()
                    .map_or((0, false), |p| (p.held, p.kept.is_some()));
                if counts.deck + counts.returned < held + usize::from(kept) {
                    return None;
                }
            }
        }
        self.load(table, edit, gains);
        self.match_hand();

        // 山札から引いて満たす需要を区分ごとに数え、枚数の上限を超えないか確かめる。
        let real = self.kinds.len();
        self.drawn.clear();
        self.drawn.resize(table.keys.len(), 0);
        for (i, &kind) in self.kinds.iter().enumerate() {
            if !self.held[i] {
                self.drawn[kind] += 1;
            }
        }
        // 枠を狭めたり需要を足したりしなければ `Table` の値を使える。
        let mut plain = true;
        for &kind in &table.demanded {
            let used = self.drawn[kind];
            let Some(counts) = self.counts(table, kind) else {
                // 区分の無い種類は山札に1枚も無い。
                if used > 0 {
                    return None;
                }
                continue;
            };
            let pool = table.pools[kind].as_ref();
            let held = pool.map_or(0, |p| p.held);
            let available = (counts.deck + counts.returned).saturating_sub(held);
            if used > available {
                return None;
            }
            let Some(window) = pool.and_then(|p| p.window.as_ref()) else {
                continue;
            };
            let w = self.draw_words;
            // 区分の全枚数が山札から出るなら、需要を満たす札も引けなかった出来事より前に引く必要がある。
            if counts.leaves >= counts.deck + counts.returned {
                for i in 0..real {
                    if self.kinds[i] == kind && !self.held[i] {
                        plain = false;
                        let draws = &mut self.draws[i * w..(i + 1) * w];
                        for (word, keep) in draws.iter_mut().zip(window) {
                            *word &= keep;
                        }
                        self.lens[i] = count(draws);
                    }
                }
            }
            // 既存の需要を満たす札と後で名指しされる札を除き、残りの枚数分だけ需要を追加する。
            for _ in 0..counts.leaves.saturating_sub(used + held) {
                plain = false;
                self.kinds.push(kind);
                self.lens.push(count(window));
                self.hand.resize(self.kinds.len() * self.hand_words, 0);
                self.draws.extend_from_slice(window);
                self.held.push(false);
                self.drawn[kind] += 1;
            }
        }

        let placed = if self.order_free(table) {
            self.place_free(table)
        } else {
            self.place(table)
        };
        placed.then(|| self.estimate(table, plain))
    }

    /// 引きに回る需要の組が割り当ての順によらず、区分の上限も超えないか。
    ///
    /// 残ったどの需要にも手札を使えなければ、引きの枠を割り当てても手札の割り当ては変わらない。
    fn order_free<K>(&self, table: &Table<K>) -> bool {
        let w = self.hand_words;
        let swaps = (0..self.kinds.len())
            .any(|i| !self.held[i] && self.hand[i * w..(i + 1) * w].iter().any(|&word| word != 0));
        if swaps {
            return false;
        }
        let early = table.early.iter().any(|&word| word != 0);
        (0..table.pools.len()).all(|kind| {
            let Some(counts) = self.counts(table, kind) else {
                return true;
            };
            let pool = table.pools[kind].as_ref();
            let held = pool.map_or(0, |p| p.held);
            let kept = pool.is_some_and(|p| p.kept.is_some());
            let drawn = self.drawn[kind];
            (!early || drawn <= counts.deck)
                && (!kept || drawn + held < counts.deck + counts.returned)
        })
    }

    /// [`Self::order_free`] のときの [`Self::place`]。割り当てた枠でなく、置けるかだけが結果を決める。
    fn place_free<K: Ord + Copy>(&mut self, table: &mut Table<K>) -> bool {
        let w = self.draw_words;
        self.draw_owners.clear();
        self.draw_owners.resize(w * 64, FREE);
        self.taken.clear();
        self.taken.resize(w, 0);
        for need in 0..self.kinds.len() {
            if self.held[need] {
                continue;
            }
            // 空いた枠があれば、付け替えを試さずに割り当てる。
            let open = (0..w).find_map(|word| {
                let open = self.draws[need * w + word] & !self.taken[word];
                (open != 0).then(|| (word, open.trailing_zeros() as usize))
            });
            if let Some((word, bit)) = open {
                self.taken[word] |= 1 << bit;
                self.draw_owners[word * 64 + bit] = need;
                continue;
            }
            self.seen_hand.fill(0);
            self.seen_draws.fill(0);
            if !self.augment(need, true) {
                self.certify(table, need);
                return false;
            }
        }
        true
    }

    /// `need` の付け替えが失敗したときの、たどった需要の組を覚える。足した需要が含まれれば覚えない。
    fn certify<K: Ord + Copy>(&mut self, table: &mut Table<K>, need: usize) {
        let mut needs = alloc::vec![need];
        for (seen, owners) in [
            (&self.seen_hand, &self.hand_owners),
            (&self.seen_draws, &self.draw_owners),
        ] {
            for (word, &bits) in seen.iter().enumerate() {
                let mut bits = bits;
                while bits != 0 {
                    needs.push(owners[word * 64 + bits.trailing_zeros() as usize]);
                    bits &= bits - 1;
                }
            }
        }
        // 足した需要は、選択肢ごとに数が変わる。
        if needs.iter().any(|&n| n >= self.base.len()) {
            return;
        }
        table.remember(needs.iter().map(|&n| self.base[n]).collect());
    }

    /// 選択で変わる区分と山札の枚数。`Table` に無いキーで見込みに影響するのは山札の枚数だけ。
    fn shift<K: Ord + Copy>(&mut self, table: &Table<K>, edit: &Edit<K>) {
        self.changed = None;
        self.size = table.size;
        let Some(shift) = &edit.shift else {
            return;
        };
        let kind = table.keys.binary_search(&shift.key).ok();
        let pool = kind.and_then(|kind| table.pools[kind].as_ref().map(|p| p.counts));
        let (pool, size) = Counts::shifted(pool, self.size, shift);
        self.size = size;
        self.changed = kind.map(|kind| (kind, pool));
    }

    fn counts<K>(&self, table: &Table<K>, kind: usize) -> Option<Counts> {
        match self.changed {
            Some((changed, counts)) if changed == kind => counts,
            _ => table.pools[kind].as_ref().map(|p| p.counts),
        }
    }

    /// この選択の需要を作業領域に写す。
    fn load<K>(&mut self, table: &Table<K>, edit: &Edit<K>, gains: impl Fn(usize) -> bool) {
        let (hw, dw) = (table.hand_words, table.draw_words);
        self.hand_words = hw;
        self.draw_words = dw;
        let removed = edit.removed.map(|i| table.position[i]);
        // 除く需要の前と後。
        let n = table.lens.len();
        let (head, tail) = removed.map_or((n, n), |at| (at, at + 1));
        copy_around(&mut self.kinds, &table.kinds, head, tail);
        copy_around(&mut self.lens, &table.lens, head, tail);
        copy_around(&mut self.hand, &table.hand, head * hw, tail * hw);
        copy_around(&mut self.draws, &table.draws, head * dw, tail * dw);
        self.base.clear();
        self.base.extend((0..head).chain(tail..n));
        if let Some(card) = edit.gained {
            for (row, &at) in self.hand.chunks_exact_mut(hw).zip(&self.base) {
                if gains(table.caller[at]) {
                    row[card / 64] |= 1 << (card % 64);
                }
            }
        }
        if let Some(card) = edit.lost
            && card / 64 < hw
        {
            for row in self.hand.chunks_exact_mut(hw) {
                row[card / 64] &= !(1 << (card % 64));
            }
        }
        self.held.clear();
        self.held.resize(self.kinds.len(), false);
    }
    /// 需要を順に処理し、手札だけで満たせる需要の数を最大にする。
    fn match_hand(&mut self) {
        self.hand_owners.clear();
        self.hand_owners.resize(self.hand_words * 64, FREE);
        self.seen_hand.resize(self.hand_words, 0);
        self.seen_draws.resize(self.draw_words, 0);
        let w = self.hand_words;
        for i in 0..self.kinds.len() {
            if self.hand[i * w..(i + 1) * w].iter().any(|&word| word != 0) {
                self.seen_hand.fill(0);
                self.augment(i, false);
            }
        }
        // 割り当てた札が途中で変わることがあるので、最終的な対応表から手札で満たす需要を求める。
        for &need in &self.hand_owners {
            if need != FREE {
                self.held[need] = true;
            }
        }
        self.on_hand.clone_from(&self.hand_owners);
    }

    /// 需要 `root` に右側の札か枠を割り当てる。すでに別の需要に割り当てていれば、その需要をほかの札か枠に移せるか試す。
    /// 未訪問の札、次に未訪問の枠をそれぞれ番号の小さい順に試す。
    fn augment(&mut self, root: usize, with_draws: bool) -> bool {
        let (hw, dw) = (self.hand_words, self.draw_words);
        self.path.clear();
        let mut need = root;
        loop {
            let card = first_open(&self.hand[need * hw..need * hw + hw], &self.seen_hand);
            let owner = if let Some(card) = card {
                self.seen_hand[card / 64] |= 1 << (card % 64);
                self.path.push((need, card, false));
                self.hand_owners[card]
            } else if with_draws
                && let Some(slot) =
                    first_open(&self.draws[need * dw..need * dw + dw], &self.seen_draws)
            {
                self.seen_draws[slot / 64] |= 1 << (slot % 64);
                self.path.push((need, slot, true));
                self.draw_owners[slot]
            } else {
                // 行き止まり。1つ前の需要の次の札か枠を試す。
                match self.path.pop() {
                    Some((previous, _, _)) => {
                        need = previous;
                        continue;
                    }
                    None => return false,
                }
            };
            if owner == FREE {
                break;
            }
            need = owner;
        }
        if let Some(&(_, slot, true)) = self.path.last() {
            self.taken[slot / 64] |= 1 << (slot % 64);
        }
        for &(need, at, is_slot) in &self.path {
            if is_slot {
                self.draw_owners[at] = need;
            } else {
                self.hand_owners[at] = need;
            }
        }
        true
    }
    /// `order` を引ける枠の少ない順、同じなら区分の順に並べる。同じ順位の需要は元の順を保つ。
    fn sort_order(&mut self) {
        let (lens, kinds) = (&self.lens, &self.kinds);
        let rank = |&i: &usize| (lens[i], kinds[i]);
        if !self.order.is_sorted_by_key(rank) {
            self.order.sort_by_key(rank);
        }
    }

    /// 手札だけでは満たせない需要に引きの枠も割り当てる。区分の上限を超えたら該当する枠を外して試し直す。
    /// 成功したら割り当てを `draw_owners` に残して真を返す。
    fn place<K: Ord + Copy>(&mut self, table: &mut Table<K>) -> bool {
        self.hand_owners.clone_from(&self.on_hand);
        self.taken.clear();
        self.taken.resize(self.draw_words, 0);
        self.draw_owners.clear();
        self.draw_owners.resize(self.draw_words * 64, FREE);
        self.order.clear();
        self.order
            .extend((0..self.kinds.len()).filter(|&i| !self.held[i]));
        self.sort_order();
        for at in 0..self.order.len() {
            let need = self.order[at];
            self.seen_hand.fill(0);
            self.seen_draws.fill(0);
            if !self.augment(need, true) {
                self.certify(table, need);
                return false;
            }
        }
        let Some((window, users)) = self.over_cap(table) else {
            return true;
        };
        let w = self.draw_words;
        for need in users {
            let before = self.draws[need * w..(need + 1) * w].to_vec();
            let len = self.lens[need];
            for (word, keep) in self.draws[need * w..(need + 1) * w].iter_mut().zip(&window) {
                *word &= !keep;
            }
            self.lens[need] = count(&self.draws[need * w..(need + 1) * w]);
            let retry = self.place(table);
            self.draws[need * w..(need + 1) * w].copy_from_slice(&before);
            self.lens[need] = len;
            if retry {
                return true;
            }
        }
        false
    }

    /// 区分ごとの枚数の上限を超えた引きの範囲と、そこに割り当てた需要。需要は枠の番号の順。
    ///
    /// 戻す札は引き直しの枠では引けない。後の出来事のために残す札は、その出来事より前には引き切れない。
    fn over_cap<K>(&self, table: &Table<K>) -> Option<(Vec<u64>, Vec<usize>)> {
        let early = !table.early.iter().all(|&w| w == 0);
        for kind in 0..table.pools.len() {
            let Some(counts) = self.counts(table, kind) else {
                continue;
            };
            let pool = table.pools[kind].as_ref();
            let kept = pool.and_then(|p| p.kept.as_deref());
            // 引き直しの枠も残す札も無ければ、枠の範囲ごとに上限を調べる必要は無い。
            if kept.is_none() && !early {
                continue;
            }
            let held = pool.map_or(0, |p| p.held);
            if early && self.users(kind, &table.early).count() > counts.deck {
                return Some((
                    table.early.clone(),
                    self.users(kind, &table.early).collect(),
                ));
            }
            if let Some(kept) = kept
                && self.users(kind, kept).count() + held + 1 > counts.deck + counts.returned
            {
                return Some((kept.to_vec(), self.users(kind, kept).collect()));
            }
        }
        None
    }

    /// `window` 内の枠に割り当てた区分 `kind` の需要を枠の番号順に返す。
    fn users<'a>(&'a self, kind: usize, window: &'a [u64]) -> impl Iterator<Item = usize> + 'a {
        self.draw_owners
            .iter()
            .enumerate()
            .filter(move |&(slot, &need)| {
                need != FREE && self.kinds[need] == kind && contains(window, slot)
            })
            .map(|(_, &need)| need)
    }

    /// 引きの枠に割り当てた需要について、実際に引ける割合を見積もる。
    ///
    /// 枠の少ない需要から置き、置くカードと置き先の枠の組の数を、カードの行き先の数で割って掛ける。
    /// 先に置いた需要は、それぞれの候補の枠を等確率で埋めるとみなす。
    /// 同じ種類の需要では、札を入れ替えても条件を満たす分を割り引く。
    ///
    /// `plain` が真なら需要の枠は `Table` のままで、追加の需要も無い。
    fn estimate<K: Ord + Copy>(&mut self, table: &mut Table<K>, plain: bool) -> f64 {
        self.held.fill(false);
        for (word, &bits) in self.taken.iter().enumerate() {
            let mut bits = bits;
            while bits != 0 {
                self.held[self.draw_owners[word * 64 + bits.trailing_zeros() as usize]] = true;
                bits &= bits - 1;
            }
        }
        self.order.clear();
        self.order
            .extend((0..self.kinds.len()).filter(|&i| self.held[i]));
        self.sort_order();

        self.placed.clear();
        self.placed.resize(table.keys.len(), (0, FREE, FREE));
        self.next.clear();
        self.next.resize(self.kinds.len(), FREE);
        self.sum.clear();
        self.sum.resize(table.lens.len(), 0.0);

        let w = self.draw_words;
        // 引き直しの枠の数と、戻す札が山札に戻った後の枚数。
        let size = self.size;
        let early_total = count(&table.early);
        let after = (size.saturating_sub(early_total) + table.returned).max(1);
        let mut total = 1.0;
        for at in 0..self.order.len() {
            let i = self.order[at];
            let kind = self.kinds[i];
            let demand = i * w..(i + 1) * w;
            let (deck, returned) = self
                .counts(table, kind)
                .map_or((0, 0), |c| (c.deck, c.returned));
            let copies = deck + returned;
            // 同じ区分で先に置いた需要の数。
            let (before, head, tail) = self.placed[kind];
            let cards = copies.saturating_sub(before);
            let filled: f64 = if plain {
                let base = self.base[i];
                let filled = self.sum[base];
                table.add_filled(base, &mut self.sum);
                filled
            } else {
                self.order[..at]
                    .iter()
                    .map(|&p| {
                        common(&self.draws[p * w..(p + 1) * w], &self.draws[demand.clone()]) as f64
                            / self.lens[p].max(1) as f64
                    })
                    .sum()
            };
            let len = self.lens[i];
            // 同じ種類の需要どうしは、枠を入れ替えても同じ置き方になる。入れ替えられる分を割り引く。
            let free = len.saturating_sub(before).max(1) as f64;
            let mut swappable = 0.0;
            let mut p = head;
            while p != FREE {
                let shared = common(&self.draws[p * w..(p + 1) * w], &self.draws[demand.clone()]);
                swappable += shared.saturating_sub(before) as f64 / free;
                p = self.next[p];
            }
            let distinct = 1.0 - swappable / (before + 1) as f64;
            let slots = (len as f64 - filled).max(1.0) * distinct;
            // 引き直しの枠の1枚あたりの確率を1としたときの、この需要の札の枠ごとの重みの平均。
            let early = common(&self.draws[demand], &table.early);
            let late = len - early;
            let regular =
                early as f64 + late as f64 * size.saturating_sub(early_total) as f64 / after as f64;
            let back = late as f64 * size as f64 / after as f64;
            let share = (deck as f64 * regular + returned as f64 * back)
                / copies.max(1) as f64
                / len.max(1) as f64;
            total *= cards as f64 * slots * share / size.saturating_sub(at).max(1) as f64;

            if tail == FREE {
                self.placed[kind] = (before + 1, i, i);
            } else {
                self.next[tail] = i;
                self.placed[kind] = (before + 1, head, i);
            }
        }
        total
    }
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
        let mut table = Table::new(needs, stock, 0);
        Workspace::default()
            .chance(&mut table, &Edit::default(), |_| false)
            .unwrap_or(0.0)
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
        assert_eq!(list(&a.intersection(&b)), [3, 130]);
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
    fn a_range_keeps_the_numbers_from_the_start_up_to_the_end() {
        let list = |s: &Slots| s.iter().collect::<Vec<_>>();
        let all = slots(&[0, 3, 63, 64, 127, 128, 200]);
        assert_eq!(list(&all.range(0, usize::MAX)), list(&all));
        assert_eq!(list(&all.range(3, 128)), [3, 63, 64, 127]);
        assert_eq!(list(&all.range(64, 129)), [64, 127, 128]);
        assert_eq!(list(&all.range(4, 63)), Vec::<usize>::new());
        assert_eq!(list(&all.range(129, 200)), Vec::<usize>::new());
        for end in [0, 1, 63, 64, 65, 128, 129, 300] {
            assert_eq!(list(&Slots::below(end)), (0..end).collect::<Vec<_>>());
        }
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
    fn a_kind_the_deck_does_not_have_cannot_be_drawn() {
        let mut table = Table::new(&[need(5, &[], &[0])], &stock(&[(1, pool(2))], 2), 0);
        let found = Workspace::default().chance(&mut table, &Edit::default(), |_| false);
        assert_eq!(found, None);
    }

    #[test]
    fn which_demand_takes_the_card_on_hand_changes_the_chance() {
        // 山札4枚のうち1が1枚、手札にも1が1枚。引ける枠が0だけの需要と、0と1の需要がある。
        // 手札の札を前者だけが使えるなら、後者は山札の1を枠0か1で引く。確率は1/2。
        let pools = stock(&[(1, pool(1)), (2, pool(3))], 4);
        let needs = [need(1, &[0], &[0]), need(1, &[], &[0, 1])];
        close(chance(&needs, &pools), 0.5);
        // 後者だけが使えるなら、前者は枠0で引く。確率は1/4。
        let needs = [need(1, &[], &[0]), need(1, &[0], &[0, 1])];
        close(chance(&needs, &pools), 0.25);
        // どちらも使えるときは、後の需要が手札の札を取り、前の需要は枠に移る。
        let needs = [need(1, &[0], &[0]), need(1, &[0], &[0, 1])];
        close(chance(&needs, &pools), 0.25);
    }

    #[test]
    fn demands_with_the_same_number_of_slots_are_told_apart_by_the_slots() {
        // 5枚の山札に1と2が1枚ずつ。別々の2枠に来るのは2×2÷(5×4)、同じ2枠に2枚とも来るのは10通りのうち1通り。
        let apart = [need(1, &[], &[0, 1]), need(2, &[], &[2, 3])];
        close(chance(&apart, &one_each(&[1, 2], 5)), 0.2);
        let shared = [need(1, &[], &[0, 1]), need(2, &[], &[0, 1])];
        close(chance(&shared, &one_each(&[1, 2], 5)), 0.1);
    }

    #[test]
    fn a_kept_card_is_drawn_in_a_slot_after_the_one_it_must_stay_for() {
        // 1は1枚で、枠0より後まで山札に残す。需要は最初に枠0へ置くが、枠を外して置き直すと枠1に置ける。
        let kept = |slots_kept: &[usize]| Pool {
            kept: Some(slots(slots_kept)),
            ..pool(1)
        };
        let needs = [need(1, &[], &[0, 1])];
        assert!(chance(&needs, &stock(&[(1, kept(&[0]))], 3)) > 0.0);
        close(chance(&needs, &stock(&[(1, kept(&[0, 1]))], 3)), 0.0);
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
