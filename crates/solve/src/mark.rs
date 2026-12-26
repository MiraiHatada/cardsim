//! 局面の印。[`find`](crate::find) が調べた局面を覚え、手順が見つからなかったときに「無い」と言えるかを判定する。

use cardsim_core::UnordMap;

use crate::plan::NodeId;

/// 手順の各経路に含められる節の数。対象の選択も数える。
/// `find` の再帰1段のスタック使用量は約0.6KB（リリースビルドで実測）。64段なら約40KBで、メインスレッドのスタック1MBに収まる。
pub(crate) const MAX_LINE: usize = 64;

/// 局面の印。
#[derive(Clone, Copy, Debug)]
enum Mark {
    /// 達成できる。
    Won(Win),
    /// 探索中。`assumed` は別の経路からこの局面に戻り、「達成できない」とみなしたかどうか。
    Open { assumed: bool },
    /// 探索を終えても手順が見つからなかった。
    Lost,
}

/// 局面の印と、調べ漏れの可能性がある場合の記録。
///
/// 探索を終えても手順が見つからなかった局面の集合を考える。
/// この集合のどの局面でどの手を選んでも、負け・引き分け・相手の入力待ち・探索から除外した分岐のいずれかに至るか、集合内にとどまる乱数の選び方がある。
/// この条件が成り立てば、どう指しても目標を達成できない乱数の並びがある。途中で同じ局面に戻る経路があっても、必ず達成できる手順は無い。
/// 以下のフラグが1つでも立つと、この条件が成り立つとは限らない。
#[derive(Debug, Default)]
pub(crate) struct Marks {
    marks: UnordMap<u64, Mark>,
    /// 探索中に「達成できない」とみなした局面で、後から目標を達成できる手順が見つかった。
    wrong_assumption: bool,
    /// 手順の長さが上限に達したため、先の局面を調べなかった。
    line_cut: bool,
    /// 既知の手順をつなぐと長さの上限を超えるため、その手順を使わなかった。
    win_too_long: bool,
}

/// 次の局面の印を調べた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    /// 長さの上限内で使える手順がある。
    Won(Win),
    /// 使える手順が無い。
    NotWon,
    /// 初めての局面。探索中の印を付けた。調べ終えたら [`Marks::close`] を呼ぶ。
    Unexplored,
}

impl Marks {
    /// `key` の局面に探索中の印を付ける。
    pub(crate) fn open(&mut self, key: u64) {
        self.marks.insert(key, Mark::Open { assumed: false });
    }

    /// 乱数の値によって `key` の局面に至る手を候補から外すか。
    /// 探索中の局面なら「達成できない」とみなしたことを記録する。
    pub(crate) fn rules_out(&mut self, key: u64) -> bool {
        match self.marks.get_mut(&key) {
            Some(Mark::Open { assumed }) => {
                *assumed = true;
                true
            }
            Some(Mark::Lost) => true,
            Some(Mark::Won(_)) | None => false,
        }
    }

    /// 深さ `depth` から始めても長さの上限を超えない `key` の局面の手順。記録は変えない。
    pub(crate) fn usable_win(&self, key: u64, depth: usize) -> Option<Win> {
        match self.marks.get(&key) {
            Some(&Mark::Won(win)) if depth + win.height <= MAX_LINE => Some(win),
            _ => None,
        }
    }

    /// 深さ `depth` で `key` の局面に進む。初めての局面なら探索中の印を付ける。
    pub(crate) fn reach(&mut self, key: u64, depth: usize) -> Reach {
        if let Some(win) = self.usable_win(key, depth) {
            return Reach::Won(win);
        }
        match self.marks.get_mut(&key) {
            Some(Mark::Won(_)) => self.win_too_long = true,
            Some(Mark::Open { assumed }) => *assumed = true,
            Some(Mark::Lost) => {}
            None => {
                self.open(key);
                return Reach::Unexplored;
            }
        }
        Reach::NotWon
    }

    /// `key` の局面を調べ終える。`win` は見つかった手順。
    pub(crate) fn close(&mut self, key: u64, win: Option<Win>) {
        let mark = match win {
            Some(win) => {
                if matches!(self.marks.get(&key), Some(Mark::Open { assumed: true })) {
                    self.wrong_assumption = true;
                }
                Mark::Won(win)
            }
            None => Mark::Lost,
        };
        self.marks.insert(key, mark);
    }

    /// 深さ `depth` で手順の長さが上限に達したか。`has_candidates` は探索を続ける候補の手が残っているかどうか。
    pub(crate) fn stops_at_limit(&mut self, depth: usize, has_candidates: bool) -> bool {
        if depth + 1 < MAX_LINE {
            return false;
        }
        self.line_cut |= has_candidates;
        true
    }

    /// 探索を終えても手順が見つからなかったとき、「無い」と言えるか。
    pub(crate) fn proves_no_win(&self) -> bool {
        !(self.wrong_assumption || self.line_cut || self.win_too_long)
    }
}

/// 達成できる局面の節。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Win {
    pub(crate) node: NodeId,
    /// 分岐ごとの手数の最大値。対象の選択は数えない。
    pub(crate) length: u32,
    /// 分岐ごとの節の数の最大値。対象の選択も数える。
    pub(crate) height: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(height: usize) -> Win {
        Win {
            node: NodeId::new(0),
            length: 1,
            height,
        }
    }

    #[test]
    fn a_position_refuted_after_being_assumed_lost_still_proves_no_win() {
        let mut marks = Marks::default();
        assert_eq!(marks.reach(1, 1), Reach::Unexplored);
        assert!(marks.rules_out(1));
        assert_eq!(marks.reach(1, 2), Reach::NotWon);
        marks.close(1, None);
        assert!(marks.rules_out(1));
        assert_eq!(marks.reach(1, 1), Reach::NotWon);
        assert!(marks.proves_no_win());
    }

    #[test]
    fn a_position_won_without_being_assumed_lost_proves_no_win() {
        let mut marks = Marks::default();
        assert_eq!(marks.reach(1, 1), Reach::Unexplored);
        marks.close(1, Some(win(1)));
        assert!(!marks.rules_out(1));
        assert_eq!(marks.reach(1, 1), Reach::Won(win(1)));
        assert!(marks.proves_no_win());
    }

    #[test]
    fn a_wrong_assumption_about_an_open_position_taken_by_an_action_denies_nothing() {
        let mut marks = Marks::default();
        marks.open(1);
        assert!(marks.rules_out(1));
        marks.close(1, Some(win(1)));
        assert!(!marks.proves_no_win());
    }

    #[test]
    fn a_wrong_assumption_about_an_open_position_met_on_a_line_denies_nothing() {
        let mut marks = Marks::default();
        marks.open(1);
        assert_eq!(marks.reach(1, 1), Reach::NotWon);
        marks.close(1, Some(win(1)));
        assert!(!marks.proves_no_win());
    }

    #[test]
    fn skipping_moves_at_the_line_limit_denies_nothing() {
        let mut marks = Marks::default();
        assert!(!marks.stops_at_limit(MAX_LINE - 2, true));
        assert!(marks.stops_at_limit(MAX_LINE - 1, false));
        assert!(marks.proves_no_win());
        assert!(marks.stops_at_limit(MAX_LINE - 1, true));
        assert!(!marks.proves_no_win());
    }

    #[test]
    fn a_win_too_long_to_join_denies_nothing() {
        let mut marks = Marks::default();
        marks.open(1);
        marks.close(1, Some(win(2)));
        assert_eq!(marks.usable_win(1, MAX_LINE - 2), Some(win(2)));
        assert_eq!(marks.reach(1, MAX_LINE - 2), Reach::Won(win(2)));
        assert!(marks.proves_no_win());
        assert_eq!(marks.usable_win(1, MAX_LINE - 1), None);
        assert!(marks.proves_no_win(), "looking up a win records nothing");
        assert_eq!(marks.reach(1, MAX_LINE - 1), Reach::NotWon);
        assert!(!marks.proves_no_win());
    }
}
