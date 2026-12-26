//! リーダーエリア（[`crate::state::LeaderArea`]）のクレストと【信仰】。

use super::{CardDb, CardId, Ctx, Game, InstanceId, Seat, WatchEvent};
use crate::effect::Event;
use crate::occurrence::Occurrence;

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
        let def = db.get(card);
        let countdown = def.countdown;
        self.player_mut(seat)
            .leader_area
            .crests
            .push(crate::state::Crest {
                id,
                card,
                countdown,
                once_used: false,
                options_used: 0,
                seq_step: 0,
            });
        let occurrence = Occurrence::CrestGained {
            seat,
            id,
            card,
            kind: def.kind,
            class: def.class,
            tribes: def.tribes,
            keywords: def.marks(),
        };
        let event = WatchEvent::from_occurrence(Event::CrestGained, &occurrence);
        self.commit(occurrence);
        self.queue_triggers(db, seat, id, card, &event, false);
    }

    /// クレストのカウントダウンを変える。0でクレストを取り除き、破壊の照合に渡す出来事を返す。【ラストワード】を積むのは呼び出し側。
    /// ターン開始時は直接召喚の後になる [rule:turn-start.direct-summon]。
    pub(crate) fn add_crest_countdown(
        &mut self,
        db: &CardDb,
        seat: Seat,
        id: InstanceId,
        card: CardId,
        delta: i32,
    ) -> Option<WatchEvent> {
        let p = self.player(seat);
        let i = p.leader_area.crests.iter().position(|c| c.id == id)?;
        let c = p.leader_area.crests[i].countdown?;
        let c = (i32::from(c) + delta).clamp(0, i32::from(u8::MAX)) as u8;
        self.player_mut(seat).leader_area.crests[i].countdown = Some(c);
        let lost = c == 0;
        // 0になったクレストも、カウントが0の盤面を写してから取り除く。
        self.commit(Occurrence::CountdownChanged {
            unit: id,
            countdown: c,
        });
        if !lost {
            return None;
        }
        self.player_mut(seat).leader_area.crests.remove(i);
        let def = db.get(card);
        let occurrence = Occurrence::CrestLost {
            seat,
            id,
            card,
            kind: def.kind,
            class: def.class,
            tribes: def.tribes,
            keywords: def.marks(),
        };
        let event = WatchEvent::from_occurrence(Event::Destroyed, &occurrence);
        self.commit(occurrence);
        Some(event)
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

    /// `seat` で元のカードが `source` の【信仰】の値を1増やす [rule:faith.increase] [rule:faith.order]。
    /// `QueueItem::FaithGain` の解決。
    pub(super) fn gain_faith(&mut self, seat: Seat, source: CardId) {
        let Some(i) = self
            .player(seat)
            .leader_area
            .faiths
            .iter()
            .position(|f| f.source == source)
        else {
            return;
        };
        let f = &mut self.player_mut(seat).leader_area.faiths[i];
        f.value += 1;
        let value = f.value;
        self.commit(Occurrence::FaithChanged {
            seat,
            faith: source,
            value,
        });
    }
}
