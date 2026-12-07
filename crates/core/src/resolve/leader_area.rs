//! リーダーエリア（[`crate::state::LeaderArea`]）のクレストと【信仰】。

use super::{
    CardDb, CardId, Ctx, FaithGain, Game, InstanceId, QueueItem, Seat, Trigger, ViewEvent,
};

impl Game {
    /// `seat` にクレスト `card` を与える。
    /// ただしもう持っている [rule:crest.no-duplicate] か、リーダーエリアが埋まっている [rule:crest.leader-area-limit] なら与えない（カードの残りは働く） [rule:crest.full]。
    pub(super) fn gain_crest(&mut self, db: &CardDb, seat: Seat, card: CardId) {
        let p = self.player(seat);
        if p.leader_area.crests.iter().any(|c| c.card == card)
            || p.leader_area.is_full()
            || !db.contains(card)
        {
            return;
        }
        let id = self.alloc_id();
        let countdown = db.get(card).countdown;
        self.player_mut(seat)
            .leader_area
            .crests
            .push(crate::state::Crest {
                id,
                card,
                countdown,
                once_used: false,
                options_used: 0,
            });
        self.record(|| ViewEvent::CrestGained { seat, card });
        self.queue_triggers(db, seat, id, card, Trigger::CrestGained, false);
    }

    /// クレストのカウントダウンを変える。0でクレストを取り除いて真を返す。【ラストワード】を積むのは呼び出し側。
    /// ターン開始時は直接召喚の後になる [rule:turn-start.direct-summon]。
    pub(crate) fn add_crest_countdown(
        &mut self,
        seat: Seat,
        id: InstanceId,
        card: CardId,
        delta: i32,
    ) -> bool {
        let p = self.player(seat);
        let Some(i) = p.leader_area.crests.iter().position(|c| c.id == id) else {
            return false;
        };
        let Some(c) = p.leader_area.crests[i].countdown else {
            return false;
        };
        let c = (i32::from(c) + delta).clamp(0, i32::from(u8::MAX)) as u8;
        self.player_mut(seat).leader_area.crests[i].countdown = Some(c);
        let lost = c == 0;
        // 0になったクレストも、カウントが0の盤面を写してから取り除く。
        self.record(|| ViewEvent::CountdownChanged { unit: id });
        if lost {
            self.player_mut(seat).leader_area.crests.remove(i);
            self.record(|| ViewEvent::CrestLost { seat, card });
        }
        lost
    }

    /// 解決中のカードが読む【信仰】（`CardDef::faith_source` が指すカードの信仰。無ければ None）。
    pub(super) fn faith_of(&self, db: &CardDb, ctx: &Ctx) -> Option<usize> {
        let linked = db.get(ctx.source_card?).faith_source()?;
        self.player(ctx.controller)
            .leader_area
            .faiths
            .iter()
            .position(|f| f.source == linked)
    }

    /// 解決中のカードが参照する信仰値。紐づく【信仰】が持ち主のリーダーエリアに無ければ0 [rule:faith.linked-absent]。
    pub(super) fn faith_value(&self, db: &CardDb, ctx: &Ctx) -> u32 {
        let Some(i) = self.faith_of(db, ctx) else {
            return 0;
        };
        self.player(ctx.controller).leader_area.faiths[i].value
    }

    /// 信仰値の+1を処理待ちの末尾に積む（信仰の段の先頭の項目） [rule:faith.increase-timing]。
    /// `seat` の【信仰】に `gain` で上がるものが無ければ積まない。
    /// 信仰はバトルの開始時に置いたまま増えも減りもしないので、積んだ時点で判定しても解決の時点と同じ [rule:faith.placed]。
    pub(super) fn queue_faith_gain(&mut self, db: &CardDb, seat: Seat, gain: FaithGain) {
        if self
            .player(seat)
            .leader_area
            .faiths
            .iter()
            .any(|f| faith_gains(db, f.source, gain))
        {
            self.queue.push_back(QueueItem::FaithGain(seat, gain));
        }
    }

    /// `seat` の【信仰】のうち、`gain` で上がるものすべてに+1 [rule:faith.increase]。
    /// `QueueItem::FaithGain` の解決。
    pub(super) fn gain_faith(&mut self, db: &CardDb, seat: Seat, gain: FaithGain) {
        for i in 0..self.player(seat).leader_area.faiths.len() {
            let f = &self.player(seat).leader_area.faiths[i];
            if !faith_gains(db, f.source, gain) {
                continue;
            }
            let faith = f.source;
            let f = &mut self.player_mut(seat).leader_area.faiths[i];
            f.value += 1;
            let value = f.value;
            self.record(|| ViewEvent::FaithChanged { seat, faith, value });
        }
    }
}

/// `source` の【信仰】が `gain` で上がるか。
fn faith_gains(db: &CardDb, source: CardId, gain: FaithGain) -> bool {
    db.get(source).faith.is_some_and(|d| d.gain == gain)
}
