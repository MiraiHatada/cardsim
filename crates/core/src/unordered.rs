//! 走査のAPIを持たない表。
//!
//! 引くだけの表を走査のAPIのある型で持つと、`iter`・`keys`・`values` で走査の順が結果に漏れうる。
//! このモジュールの型は作る・引く・入れる・消す・数えるAPIだけを持ち、走査のAPIを持たない。
//! 決まった順が必要な呼ぶ側は [`UnordMap::to_sorted_vec`] でキー順に受け取る。

use alloc::vec::Vec;

use core::fmt;
use core::hash::Hash;

use hashbrown::hash_map::Entry;

/// `UnordMap`・`UnordSet` のハッシュ。種を固定する。
///
/// 表に入るのはゲームの中で作る値だけで、ぶつかるキーを外から送り込む経路が無い。
/// HashDoS の守りは要らないので、種をOSやアドレスから取らないハッシュを使う。
type HashState = foldhash::fast::FixedState;

/// `UnordMap` の中身。`HashMap` を使ってよいのはこの定義だけ。
#[expect(
    clippy::disallowed_types,
    reason = "the iteration order of this table never leaves the type"
)]
type Table<K, V> = hashbrown::HashMap<K, V, HashState>;

/// `UnordSet` の中身。`HashSet` を使ってよいのはこの定義だけ。
#[expect(
    clippy::disallowed_types,
    reason = "the iteration order of this set never leaves the type"
)]
type Set<T> = hashbrown::HashSet<T, HashState>;

/// 走査のAPIを持たないマップ。中は `HashMap`。
///
/// 引くだけの表に使う。キーの順に回したいなら [`UnordMap::to_sorted_vec`] か `BTreeMap` にする。
#[derive(Clone)]
pub struct UnordMap<K, V> {
    entries: Table<K, V>,
}

impl<K, V> UnordMap<K, V> {
    fn from_entries(entries: Table<K, V>) -> Self {
        Self { entries }
    }
}

impl<K: Eq + Hash, V> UnordMap<K, V> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self::from_entries(Table::with_capacity_and_hasher(
            capacity,
            HashState::default(),
        ))
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        self.entries.insert(key, value)
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        self.entries.get(key)
    }

    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        self.entries.get_mut(key)
    }

    pub fn contains_key(&self, key: &K) -> bool {
        self.entries.contains_key(key)
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        self.entries.remove(key)
    }

    pub fn entry(&mut self, key: K) -> Entry<'_, K, V, HashState> {
        self.entries.entry(key)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// キーの昇順に並べた `(キー, 値)`。
    pub fn to_sorted_vec(&self) -> Vec<(&K, &V)>
    where
        K: Ord,
    {
        let mut entries: Vec<(&K, &V)> = self.entries.iter().collect();
        entries.sort_unstable_by_key(|(key, _)| *key);
        entries
    }
}

/// 表示もキーの昇順にする。導出の `Debug` は中の表の順をそのまま文字列に出す。
impl<K: Ord + fmt::Debug, V: fmt::Debug> fmt::Debug for UnordMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut entries: Vec<(&K, &V)> = self.entries.iter().collect();
        entries.sort_unstable_by_key(|(key, _)| *key);
        f.debug_map().entries(entries).finish()
    }
}

impl<K, V> Default for UnordMap<K, V> {
    fn default() -> Self {
        Self::from_entries(Table::default())
    }
}

impl<K: Eq + Hash, V: PartialEq> PartialEq for UnordMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
    }
}

impl<K: Eq + Hash, V: Eq> Eq for UnordMap<K, V> {}

impl<K: Eq + Hash, V> FromIterator<(K, V)> for UnordMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        Self::from_entries(iter.into_iter().collect())
    }
}

/// 走査のAPIを持たない集合。中は `HashSet`。
///
/// 入っているかだけを見る集合に使う。順に回したいなら `BTreeSet` か `Vec` にする。
#[derive(Clone)]
pub struct UnordSet<T> {
    items: Set<T>,
}

impl<T> UnordSet<T> {
    fn from_items(items: Set<T>) -> Self {
        Self { items }
    }
}

impl<T: Eq + Hash> UnordSet<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self::from_items(Set::with_capacity_and_hasher(
            capacity,
            HashState::default(),
        ))
    }

    pub fn insert(&mut self, value: T) -> bool {
        self.items.insert(value)
    }

    pub fn contains(&self, value: &T) -> bool {
        self.items.contains(value)
    }

    pub fn remove(&mut self, value: &T) -> bool {
        self.items.remove(value)
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl<T: Eq + Hash> Extend<T> for UnordSet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, values: I) {
        self.items.extend(values);
    }
}

/// 表示も昇順にする。導出の `Debug` は中の集合の順をそのまま文字列に出す。
impl<T: Ord + fmt::Debug> fmt::Debug for UnordSet<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut items: Vec<&T> = self.items.iter().collect();
        items.sort_unstable();
        f.debug_set().entries(items).finish()
    }
}

impl<T> Default for UnordSet<T> {
    fn default() -> Self {
        Self::from_items(Set::default())
    }
}

impl<T: Eq + Hash> FromIterator<T> for UnordSet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self::from_items(iter.into_iter().collect())
    }
}
