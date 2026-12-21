//! 期限つきの変更を席ごとに管理する。
//!
//! 永続の分と席ごとの箱は `Timed` の操作を通して更新する。

use crate::card::Keywords;
use crate::state::{LeaderMarks, Seat};

/// [`Timed`] が値を重ねるための演算。攻撃力やコストは加算、キーワードとリーダーの印は集合の和。
pub trait TimedValue: Copy + Eq {
    /// 何も変わっていない値。
    const ZERO: Self;

    /// 値を重ねる。数は足し、印は和にする。
    #[must_use]
    fn stack(self, other: Self) -> Self;

    /// 今の値 `current` に期限つきで付与するとき、新しく足す分。
    #[must_use]
    fn newly_granted(self, current: Self) -> Self;

    /// 永続の付与後に箱に残す分。付与した印は箱から外し、数値はそのまま残す。
    fn after_permanent_grant(boxed: Self, added: Self) -> Self;
}

impl TimedValue for i32 {
    const ZERO: Self = 0;

    fn stack(self, other: Self) -> Self {
        self + other
    }

    fn newly_granted(self, _current: Self) -> Self {
        self
    }

    fn after_permanent_grant(boxed: Self, _added: Self) -> Self {
        boxed
    }
}

impl TimedValue for Keywords {
    const ZERO: Self = Self::NONE;

    fn stack(self, other: Self) -> Self {
        self.union(other)
    }

    /// 期限つきの付与では、すでに持っている印を重ねない [rule:grant.until-opponent-turn-end-own]。
    fn newly_granted(self, current: Self) -> Self {
        self.without(current)
    }

    /// 期限なしで付与した印は期限つきの管理から外す [rule:grant.until-end-keeps-own] [rule:grant.until-opponent-turn-end-own]。
    fn after_permanent_grant(boxed: Self, added: Self) -> Self {
        boxed.without(added)
    }
}

impl TimedValue for LeaderMarks {
    const ZERO: Self = Self::NONE;

    fn stack(self, other: Self) -> Self {
        self.union(other)
    }

    /// 期限つきの付与では、すでに持っている印を重ねない [rule:grant.until-opponent-turn-end-own]。
    fn newly_granted(self, current: Self) -> Self {
        self.without(current)
    }

    /// 期限なしで付与した印は期限つきの管理から外す [rule:grant.until-end-keeps-own] [rule:grant.until-opponent-turn-end-own]。
    fn after_permanent_grant(boxed: Self, added: Self) -> Self {
        boxed.without(added)
    }
}

/// 永続の分と席ごとの箱を持つ [rule:grant.expiry-seat]。
/// 現在の値は基礎値に永続の分と両方の箱を重ねたもの。ユニットの攻撃力では印刷の値も永続の分に含めるので、基礎値は0。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Timed<T> {
    permanent: T,
    by_seat: [T; 2],
}

impl<T: TimedValue> Default for Timed<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: TimedValue> Timed<T> {
    /// 永続の分も箱も空。
    pub fn new() -> Self {
        Self {
            permanent: T::ZERO,
            by_seat: [T::ZERO; 2],
        }
    }

    /// 永続の分だけを持つ。箱は空。
    pub fn settled(permanent: T) -> Self {
        Self {
            permanent,
            by_seat: [T::ZERO; 2],
        }
    }

    /// 永続の分と期限の席ごとの箱を、そのまま置く。書き出したものを読み戻す口で、今の値を計算しない。
    pub fn from_parts(permanent: T, by_seat: [T; 2]) -> Self {
        Self { permanent, by_seat }
    }

    /// 永続の分。
    pub fn permanent(&self) -> T {
        self.permanent
    }

    /// 期限の席 `seat` の箱。
    pub fn until(&self, seat: Seat) -> T {
        self.by_seat[seat.index()]
    }

    /// 基礎値に永続の分と両方の箱を重ねた現在の値。
    pub fn current(&self, base: T) -> T {
        base.stack(self.permanent)
            .stack(self.by_seat[0])
            .stack(self.by_seat[1])
    }

    /// 永続の変化（進化・通常の強化・期限なしの付与）を重ねる。
    /// キーワードの期限なしの付与は、同じ印を2つの箱から外す。
    pub fn add(&mut self, value: T) {
        self.permanent = self.permanent.stack(value);
        for boxed in &mut self.by_seat {
            *boxed = T::after_permanent_grant(*boxed, value);
        }
    }

    /// 期限の席 `seat` の箱に重ねる。キーワードは今の値で持っている印を入れない。
    pub fn grant(&mut self, seat: Seat, value: T, base: T) {
        let current = self.current(base);
        let added = value.newly_granted(current);
        let index = seat.index();
        self.by_seat[index] = self.by_seat[index].stack(added);
    }

    /// 期限の席 `seat` の箱を空にする。同じ席で2回呼んでも同じ。
    pub fn end_turn(&mut self, seat: Seat) {
        self.by_seat[seat.index()] = T::ZERO;
    }
}

/// 値の指定は数だけ。印の和では、基礎の値にある印を差分で消せない。
impl Timed<i32> {
    /// 永続の指定。両方の箱を空にして値を `n` にする。
    pub fn set(&mut self, base: i32, n: i32) {
        self.permanent = n - base;
        self.by_seat = [0; 2];
    }

    /// 期限つきの指定。両方の箱を空にして、現在の値が `n` になる差分を `seat` の箱に入れる。
    pub fn set_until(&mut self, base: i32, seat: Seat, n: i32) {
        let settled = base + self.permanent;
        self.by_seat = [0; 2];
        self.by_seat[seat.index()] = n - settled;
    }
}

impl Timed<Keywords> {
    /// 指定した印を永続の分と両方の箱から外す。
    pub fn strip(&mut self, mask: Keywords) {
        self.permanent = self.permanent.without(mask);
        for boxed in &mut self.by_seat {
            *boxed = boxed.without(mask);
        }
    }
}

impl Timed<LeaderMarks> {
    /// 指定した印を永続の分と両方の箱から外す。
    pub fn strip(&mut self, mask: LeaderMarks) {
        self.permanent = self.permanent.without(mask);
        for boxed in &mut self.by_seat {
            *boxed = boxed.without(mask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::Keywords;

    const FIRST: Seat = Seat::First;
    const SECOND: Seat = Seat::Second;

    /// ターンを終えた席の箱だけが空になる。
    #[test]
    fn each_seat_box_expires_on_its_own_turn_end() {
        let mut timed = Timed::<i32>::settled(1);
        timed.grant(FIRST, 2, 0);
        timed.grant(SECOND, 3, 0);
        assert_eq!(timed.current(0), 6);
        timed.end_turn(FIRST);
        assert_eq!(timed.current(0), 4);
        assert_eq!(timed.until(FIRST), 0);
        assert_eq!(timed.until(SECOND), 3);
        timed.end_turn(SECOND);
        assert_eq!(timed.current(0), 1);
    }

    /// 同じ席で2回終わらせても同じ。
    #[test]
    fn ending_the_same_seat_twice_changes_nothing() {
        let mut timed = Timed::<i32>::settled(1);
        timed.grant(FIRST, 2, 0);
        timed.grant(SECOND, 3, 0);
        timed.end_turn(FIRST);
        let once = timed;
        timed.end_turn(FIRST);
        assert_eq!(timed, once);
    }

    /// 永続の付与は永続の分に重なる。付与と重ならない箱の値は残る。
    #[test]
    fn add_stacks_on_the_permanent_part() {
        let mut timed = Timed::<i32>::settled(2);
        timed.grant(FIRST, 3, 0);
        timed.add(4);
        assert_eq!(timed.permanent(), 6);
        assert_eq!(timed.current(0), 9);
        timed.end_turn(FIRST);
        assert_eq!(timed.current(0), 6);

        let mut words = Timed::<Keywords>::settled(Keywords::WARD);
        words.grant(FIRST, Keywords::STORM, Keywords::NONE);
        words.add(Keywords::RUSH);
        assert_eq!(words.permanent(), Keywords::WARD | Keywords::RUSH);
        assert_eq!(words.until(FIRST), Keywords::STORM);
        assert_eq!(
            words.current(Keywords::NONE),
            Keywords::WARD | Keywords::RUSH | Keywords::STORM
        );
    }

    /// 同じ席の箱への付与は重なる。
    #[test]
    fn grants_to_the_same_seat_stack() {
        let mut timed = Timed::<i32>::settled(1);
        timed.grant(FIRST, 2, 0);
        timed.grant(FIRST, 3, 0);
        assert_eq!(timed.until(FIRST), 5);
        assert_eq!(timed.current(0), 6);
        timed.end_turn(FIRST);
        assert_eq!(timed.current(0), 1);

        let mut words = Timed::<Keywords>::settled(Keywords::NONE);
        words.grant(FIRST, Keywords::WARD, Keywords::NONE);
        words.grant(FIRST, Keywords::RUSH, Keywords::NONE);
        assert_eq!(words.until(FIRST), Keywords::WARD | Keywords::RUSH);
    }

    /// 永続の指定より前の期限つきの変更は戻らない。
    #[test]
    fn a_permanent_set_clears_both_boxes_for_good() {
        let mut timed = Timed::<i32>::settled(1);
        timed.grant(FIRST, 2, 0);
        timed.grant(SECOND, 3, 0);
        timed.set(0, 5);
        assert_eq!(timed.current(0), 5);
        assert_eq!(timed.until(FIRST), 0);
        assert_eq!(timed.until(SECOND), 0);
        timed.end_turn(FIRST);
        timed.end_turn(SECOND);
        assert_eq!(timed.current(0), 5);
    }

    /// 期限つきの指定が切れると、印刷の値に永続の分を加えた値に戻る。
    #[test]
    fn a_timed_set_returns_to_the_permanent_value_when_it_expires() {
        // コストなど、印刷の値を基礎値として渡す場合。
        let mut timed = Timed::<i32>::new();
        timed.add(1);
        assert_eq!(timed.current(2), 3, "printed 2 plus permanent 1");
        timed.set_until(2, FIRST, 7);
        assert_eq!(timed.current(2), 7);
        assert_eq!(timed.until(FIRST), 4);
        assert_eq!(timed.until(SECOND), 0);
        timed.end_turn(FIRST);
        assert_eq!(
            timed.current(2),
            3,
            "back to the printed 2 plus permanent 1"
        );
    }

    /// 期限つきの指定はもう一方の席の箱も空にする。
    #[test]
    fn a_timed_set_clears_the_other_seat_box() {
        let mut timed = Timed::<i32>::settled(1);
        timed.grant(FIRST, 2, 0);
        timed.grant(SECOND, 3, 0);
        timed.set_until(0, SECOND, 5);
        assert_eq!(timed.current(0), 5);
        assert_eq!(timed.until(FIRST), 0);
        assert_eq!(timed.until(SECOND), 4);
        timed.end_turn(SECOND);
        assert_eq!(timed.current(0), 1);
    }

    /// 指定の後の付与は新しい箱に重なる。
    #[test]
    fn a_grant_after_a_set_lands_in_the_new_box() {
        let mut timed = Timed::<i32>::settled(1);
        timed.grant(FIRST, 2, 0);
        timed.set(0, 4);
        timed.grant(SECOND, 2, 0);
        assert_eq!(timed.current(0), 6);
        assert_eq!(timed.until(FIRST), 0);
        assert_eq!(timed.until(SECOND), 2);
        timed.end_turn(SECOND);
        assert_eq!(timed.current(0), 4);
    }

    /// 外した印は永続の分にも期限つきの箱にも残らない。
    #[test]
    fn strip_removes_a_mark_from_the_permanent_part_and_both_boxes() {
        let mut timed = Timed::<Keywords>::settled(Keywords::WARD | Keywords::RUSH);
        timed.grant(FIRST, Keywords::STORM, Keywords::NONE);
        timed.grant(SECOND, Keywords::BANE, Keywords::NONE);
        assert_eq!(
            timed.current(Keywords::NONE),
            Keywords::WARD | Keywords::RUSH | Keywords::STORM | Keywords::BANE
        );
        timed.strip(Keywords::WARD | Keywords::STORM);
        assert_eq!(
            timed.current(Keywords::NONE),
            Keywords::RUSH | Keywords::BANE
        );
        assert_eq!(timed.until(FIRST), Keywords::NONE);
        assert_eq!(timed.until(SECOND), Keywords::BANE);
        timed.end_turn(SECOND);
        assert_eq!(timed.current(Keywords::NONE), Keywords::RUSH);
    }

    /// 既存の印には期限つきで重ねて付与しない。別の席の箱にある印も含む。
    #[test]
    fn a_timed_grant_skips_the_marks_already_held() {
        let mut timed = Timed::<Keywords>::settled(Keywords::WARD);
        timed.grant(FIRST, Keywords::WARD | Keywords::RUSH, Keywords::NONE);
        assert_eq!(timed.until(FIRST), Keywords::RUSH);
        assert_eq!(
            timed.current(Keywords::NONE),
            Keywords::WARD | Keywords::RUSH
        );
        // 先攻の箱にある【突進】は後攻の箱に入らない。
        timed.grant(SECOND, Keywords::RUSH | Keywords::STORM, Keywords::NONE);
        assert_eq!(timed.until(SECOND), Keywords::STORM);
        assert_eq!(
            timed.current(Keywords::NONE),
            Keywords::WARD | Keywords::RUSH | Keywords::STORM
        );
    }

    /// `Timed<LeaderMarks>::strip` は指定した印だけを永続の分と両方の箱から外す。
    #[test]
    fn strip_removes_a_leader_mark_from_the_permanent_part_and_both_boxes() {
        let mut marks = Timed::<LeaderMarks>::from_parts(
            LeaderMarks::BARRIER,
            [
                LeaderMarks::DAMAGE_CAP_0.union(LeaderMarks::BARRIER),
                LeaderMarks::BARRIER,
            ],
        );
        marks.strip(LeaderMarks::BARRIER);
        assert_eq!(marks.permanent(), LeaderMarks::NONE);
        assert_eq!(
            marks.until(FIRST),
            LeaderMarks::DAMAGE_CAP_0,
            "the other mark in the same box stays"
        );
        assert_eq!(marks.until(SECOND), LeaderMarks::NONE);
        assert!(
            !marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::BARRIER)
        );
    }

    /// 永続の付与は、同じ印を2つの箱から外す。
    #[test]
    fn a_permanent_grant_removes_the_mark_from_the_boxes() {
        let mut timed = Timed::<Keywords>::settled(Keywords::NONE);
        timed.grant(FIRST, Keywords::WARD | Keywords::RUSH, Keywords::NONE);
        timed.grant(SECOND, Keywords::WARD, Keywords::NONE);
        assert_eq!(timed.until(FIRST), Keywords::WARD | Keywords::RUSH);
        assert_eq!(timed.until(SECOND), Keywords::NONE, "already held in FIRST");
        timed.add(Keywords::WARD);
        assert_eq!(timed.until(FIRST), Keywords::RUSH);
        assert_eq!(timed.until(SECOND), Keywords::NONE);
        timed.end_turn(FIRST);
        assert_eq!(timed.current(Keywords::NONE), Keywords::WARD);
    }
}
