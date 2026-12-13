//! 絞り込みの操作。条件を変えたらすぐ一覧を絞り、欄の開閉は設定に保存する。
//!
//! 条件は `cardsim-app` の [`cardsim_app::RecordFilter`] が持つ。ここは画面の条件を変え、適合しなくなった選択を外す。

use std::time::{SystemTime, UNIX_EPOCH};

use cardsim_app::{Notice, RecordId};
use gpui_kit::{App, Context};

use crate::screen::FilterValue;
use crate::view::{Band, BandLine, RecordsView};

impl RecordsView {
    /// 絞り込みの欄を開いているか。設定の値を読む（画面の欄に写さない）。
    pub(super) fn filter_open(&self, cx: &App) -> bool {
        self.settings.read(cx).record_filter_open()
    }

    /// 絞り込みの条件を1つ変える。変えたらすぐ一覧を絞る。
    pub(super) fn apply_filter(&mut self, value: &FilterValue, cx: &mut Context<Self>) {
        match value {
            FilterValue::Player(player) => self.filter.player = *player,
            FilterValue::Kind(kind) => self.filter.toggle_kind(*kind),
            FilterValue::Deck(deck) => self.filter.deck = *deck,
            FilterValue::Environment(environment) => self.filter.environment = *environment,
            FilterValue::Period(period) => self.filter.period = *period,
            FilterValue::OpponentClass(class) => self.filter.toggle_opponent_class(*class),
            FilterValue::Tag(tag) => {
                self.filter.tag = if self.filter.tag.as_ref() == tag.as_ref() {
                    None
                } else {
                    tag.clone()
                };
            }
            FilterValue::NeedsSelf => self.filter.needs_self = !self.filter.needs_self,
        }
        self.filter_changed(cx);
    }

    /// 効いている条件をすべて外す。
    pub(super) fn clear_filter(&mut self, cx: &mut Context<Self>) {
        if self.filter.is_empty() {
            return;
        }
        self.filter.clear();
        self.filter_changed(cx);
    }

    /// 条件を変えた後に、適合しなくなった記録の選択を外して描き直す。
    fn filter_changed(&mut self, cx: &mut Context<Self>) {
        self.drop_unmatched_selection();
        self.changed_screen(cx);
    }

    /// 記録の選択と範囲の起点・動く端から、条件に適合しなくなった記録を落とす。
    ///
    /// 起点が消えたら、次は選んでいる記録のうち表の並びで先頭の行にする。動く端も同じ行にする。
    pub(super) fn drop_unmatched_selection(&mut self) {
        if self.selected.is_empty() && self.anchor.is_none() && self.cursor.is_none() {
            return;
        }
        let now = now_seconds();
        let visible: Vec<RecordId> = self
            .library
            .records
            .iter()
            .filter(|summary| self.filter.matches(summary, now))
            .map(|summary| summary.id)
            .collect();
        self.selected.retain(|id| visible.contains(id));
        let first = visible
            .iter()
            .find(|id| self.selected.contains(id))
            .copied();
        let anchor_missing = self.anchor.is_some_and(|anchor| !visible.contains(&anchor));
        if anchor_missing {
            self.anchor = first;
        }
        if anchor_missing || self.cursor.is_some_and(|cursor| !visible.contains(&cursor)) {
            self.cursor = self.anchor.or(first);
        }
        if self.selected.is_empty() {
            self.clear_selection();
        }
    }

    /// 絞り込みの欄を開くか畳む。設定のファイルに保存する。
    pub(super) fn set_filter_open(&mut self, open: bool, cx: &mut Context<Self>) {
        let saved = self
            .settings
            .update(cx, |settings, cx| settings.set_record_filter_open(open, cx));
        if let Err(error) = saved {
            let notice = Notice::SettingsSaveFailed { error };
            self.band = Some(Band {
                lines: vec![BandLine::new(self.labels.notice(&notice), "")],
            });
        }
        self.changed_screen(cx);
    }

    /// メニューの「表示(V)」の「絞り込みの欄」で、欄の開閉を切り替える。
    pub(super) fn toggle_filter(&mut self, cx: &mut Context<Self>) {
        // ごみ箱のダイアログを開いている間は、後ろの絞り込みの欄を変えない。
        if self.trash_open {
            return;
        }
        let open = !self.filter_open(cx);
        self.set_filter_open(open, cx);
    }
}

/// 現在の時刻（UNIXの秒）。期間の絞り込みの基準に使う。時計を読むのは shell のこの crate。
pub(super) fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}
