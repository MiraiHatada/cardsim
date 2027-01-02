//! カードを動かすことと作ること（場、手札、デッキ、墓場）。

use crate::random::Halt;
use alloc::vec::Vec;

use super::triggers::has_direct_summon;
use super::{
    CardDb, CardId, CardKind, Ctx, Evolution, Game, Held, InstanceId, MAX_BOARD, MAX_HAND,
    PlayFacts, QueueItem, Queued, ReserveCard, ReserveZone, Seat, Tribes, Unit, WatchCommon,
    WatchEvent,
};
use crate::Timed;
use crate::state::Unseen;

use crate::effect::{Event, Zone};
use crate::moments::{FollowerStats, StageKind, ViewEvent};
use crate::occurrence::{AddedSource, BoardLeave, Occurrence};
use crate::state::BoardLoss;
use crate::trace::{Decided, DrawFilterRef, DrawMethod, Latent, LeaveTo, SeatSet, Selector};

/// 場が埋まっていてすぐ消滅するカードの攻撃力と体力を求めるための情報。
#[derive(Clone, Copy)]
pub(super) enum Appearing<'a> {
    /// 効果で作るカード。印刷された値を使う。
    New(CardId),
    /// 手札のカードのコピー。手札で受けた変化を含める。
    Card(&'a ReserveCard),
    /// 場のユニットのコピー。コピー元の現在の値を使う。
    Copy(&'a Unit),
}

/// プレイしたカードが場に出るときに渡す、プレイの情報と手札のスナップショット。
pub(super) struct PlayEntry {
    /// プレイ確定時の照合データ。個体IDは場に出る前のもの。
    pub common: WatchCommon,
    /// プレイした時点の手札のカード（プレイしたカードを除く）。
    pub hand: Vec<(InstanceId, CardId)>,
    /// 【モード】を選んでプレイした。
    pub modes_played: bool,
    /// 【エンハンス】でプレイした。
    pub enhanced: bool,
    /// 財宝カードをプレイした。
    pub loot: bool,
    /// コストの変わったフォロワーをプレイした。
    pub cost_changed_follower: bool,
}

impl Game {
    pub(super) fn enter_board(
        &mut self,
        db: &CardDb,
        seat: Seat,
        card: &ReserveCard,
    ) -> Result<(), Halt> {
        self.enter_board_as(db, seat, card, Tribes::NONE)
    }

    /// ユニットにタイプを足す `enter_board`（【リアニメイト】：死者）。
    pub(super) fn enter_board_as(
        &mut self,
        db: &CardDb,
        seat: Seat,
        card: &ReserveCard,
        extra: Tribes,
    ) -> Result<(), Halt> {
        let mut unit = self.fresh_unit(db, card)?;
        unit.tribes = unit.tribes.union(extra);
        self.place_unit(db, seat, unit);
        Ok(())
    }

    /// 手札・デッキから場へ出たカードを、手札・デッキを離れた知識と一緒に置く。
    pub(super) fn enter_board_from(
        &mut self,
        db: &CardDb,
        seat: Seat,
        card: &ReserveCard,
        leave: BoardLeave,
    ) -> Result<WatchCommon, Halt> {
        let unit = self.fresh_unit(db, card)?;
        Ok(self.arrive_with(db, seat, unit, None, Some(leave)))
    }

    /// プレイしているカードの `enter_board`。
    /// 手札から公開の領域（場）へ出るので、新しい同一性IDを振る（`Game::play` が払った時点で振ってある）。
    /// 返すのは場に出たユニットのID。
    /// 【ファンファーレ】の後に働く能力を積む。
    /// プレイしたカード自身の「これが場に出たとき」→「プレイしたとき」の段→「…が場に出たとき」の段の順 [rule:play.stage]。
    pub(super) fn enter_board_played(
        &mut self,
        db: &CardDb,
        seat: Seat,
        mut card: ReserveCard,
        entry: PlayEntry,
    ) -> Result<InstanceId, Halt> {
        let PlayEntry {
            common,
            hand,
            modes_played,
            enhanced,
            loot,
            cost_changed_follower,
        } = entry;
        // 場の上限は `Game::legal_actions` が `Action::Play` を出さないことで守られる [rule:zones.board-limit]。
        // ここへ来たなら、その判定をくぐっている。
        debug_assert!(
            self.player(seat).board.len() < MAX_BOARD,
            "a played card enters a full board"
        );
        // 手札を離れた個体に、場の新しいIDが対応する。
        let old = card.id;
        card.id = self.alloc_id();
        let id = card.id;
        let unit = self.fresh_unit(db, &card)?;
        let (card_id, _) = card.seen()?;
        let keywords = unit.keywords;
        // プレイしたカードが場に出る。プレイは公開なので、手札の個体と場の個体の対応も両者が知る。
        let entered = self.arrive_unit(db, seat, unit, Some((old, id)), None);
        let entered_event = entered.event(Event::Entered);
        self.queue_enters_trigger(db, entered_event);
        self.queue_sigil_merge(db, seat, id, card_id);
        // 「プレイしたとき」の段は、プレイした時点の情報で積む [rule:play.stage]。
        let same_cost_on_board = [Seat::First, Seat::Second]
            .into_iter()
            .flat_map(|s| self.player(s).board.iter())
            .any(|u| !u.is_dead() && u.id != id && db.get(u.card).cost == db.get(card_id).cost);
        let facts = PlayFacts {
            card: card_id,
            enhanced,
            loot,
            cost_changed_follower: Some(cost_changed_follower),
            same_cost_on_board,
            keywords,
        };
        self.queue_play_stage(db, common, facts, id, hand, modes_played, Some(id));
        self.queue_enter_stage(db, entered_event);
        Ok(id)
    }

    /// できあがったユニットを、出たばかりとして `seat` の場に置く。`enter_board` と同じく場に出た記録を取り、「場に出たとき」のトリガーを積む。
    pub(super) fn place_unit(&mut self, db: &CardDb, seat: Seat, unit: Unit) {
        self.arrive(db, seat, unit);
    }

    /// ユニットが `seat` の場に出たとき、場に出たフォロワーの数を記録し、カード自身の「これが場に出たとき」と登場の段を積む。
    pub(super) fn arrive(&mut self, db: &CardDb, seat: Seat, unit: Unit) {
        self.arrive_with(db, seat, unit, None, None);
    }

    fn arrive_with(
        &mut self,
        db: &CardDb,
        seat: Seat,
        unit: Unit,
        rekey: Option<(InstanceId, InstanceId)>,
        leave: Option<BoardLeave>,
    ) -> WatchCommon {
        let (id, card) = (unit.id, unit.card);
        let entered = self.arrive_unit(db, seat, unit, rekey, leave);
        let entered_event = entered.event(Event::Entered);
        self.queue_enters_trigger(db, entered_event);
        self.queue_sigil_merge(db, seat, id, card);
        self.queue_enter_stage(db, entered_event);
        entered
    }

    /// これが場に出たとき（`Event::Entered` × これ自身）の能力を積む。
    pub(super) fn queue_enters_trigger(&mut self, db: &CardDb, event: WatchEvent) {
        let seat = event.seat;
        let id = event.actor().expect("an entered event has an actor");
        let card = event.card.expect("an entered event has a card");
        self.queue_triggers(db, seat, id, card, &event, false);
    }

    /// ユニットを `seat` の場に出し、場に出たカードの履歴を更新する。
    /// 誘発した能力と印の合算は呼び出し側が積む。
    /// 照合の共通の欄は、`commit` した `Occurrence` から作って返す。
    pub(super) fn arrive_unit(
        &mut self,
        db: &CardDb,
        seat: Seat,
        unit: Unit,
        rekey: Option<(InstanceId, InstanceId)>,
        leave: Option<BoardLeave>,
    ) -> WatchCommon {
        let (id, card) = (unit.id, unit.card);
        let kind = unit.kind;
        let class = db.get(card).class;
        let tribes = unit.tribes;
        let keywords = unit.keywords;
        let super_evolved = unit.evolution == crate::state::Evolution::SuperEvolved;
        self.player_mut(seat).board.push(unit);
        let occurrence = Occurrence::Entered {
            seat,
            unit: id,
            card,
            kind,
            class,
            tribes,
            keywords,
            super_evolved,
            rekey,
            leave,
        };
        let common = WatchCommon::from_occurrence(&occurrence);
        self.commit(occurrence);
        common
    }

    /// 場に出た印アミュレットの合算を「これが場に出たとき」の位置に積む [rule:sigil.enter]。
    fn queue_sigil_merge(&mut self, db: &CardDb, seat: Seat, id: InstanceId, card: CardId) {
        if db.get(card).sigil_kind().is_some() {
            self.queue.push_back(QueueItem::SigilMerge(seat, id));
        }
    }

    /// 番が来たら、場にある同種の印アミュレットを消滅させて自身の印に足す。
    /// 自身が場を離れていれば何もしない [rule:sigil.enter]。
    /// 消滅したカードは墓場に置かず、破壊としても扱わない [rule:leave.banish]。
    /// 消滅の記録には、カードを1枚取り除くごとにその直後の盤面を残す。
    pub(super) fn merge_sigils(&mut self, db: &CardDb, seat: Seat, id: InstanceId) {
        let Some((s, i)) = self.find_unit(id) else {
            return;
        };
        if s != seat || self.player(seat).board[i].is_dead() {
            return;
        }
        let card = self.player(seat).board[i].card;
        let Some(kind) = db.get(card).sigil_kind() else {
            return;
        };
        let mut extra = 0u16;
        let mut gone = Vec::new();
        // 印の合算で取り除くアミュレットは同時に消滅する [rule:sigil.enter]。印の数の変化は段に入れない。
        self.in_stage(StageKind::Leave, |game| {
            // 解決を待つ間に場に出た同種の印アミュレットも消滅させる。
            // 新しい順に取り除けば、まだ走査していないインデックスがずれない。
            let len = game.player(seat).board.len();
            for j in (0..len).rev() {
                if j == i {
                    continue;
                }
                let kept = &game.player(seat).board[j];
                if kept.is_dead()
                    || !kept.has_sigils()
                    || db.get(kept.card).sigil_kind() != Some(kind)
                {
                    continue;
                }
                extra += u16::from(kept.sigils);
                let removed = game.player_mut(seat).board.remove(j);
                game.player_mut(seat).banished.push(removed.card);
                let occurrence = Occurrence::Banished {
                    seat,
                    unit: removed.id,
                    card: removed.card,
                    kind: removed.kind,
                    class: db.get(removed.card).class,
                    tribes: removed.tribes,
                    keywords: removed.keywords,
                    super_evolved: removed.evolution == crate::state::Evolution::SuperEvolved,
                };
                let event = WatchEvent::from_occurrence(Event::Banished, &occurrence);
                game.commit(occurrence);
                gone.push((removed, event));
            }
        });
        if extra > 0
            && let Some(new_i) = self.player(seat).board.iter().position(|u| u.id == id)
        {
            let u = &mut self.player_mut(seat).board[new_i];
            let before = u.sigils;
            u.sigils = (u16::from(before) + extra).min(u16::from(u8::MAX)) as u8;
            if u.sigils != before {
                self.commit(Occurrence::SigilsChanged { unit: id });
            }
        }
        // 消滅した個体は場の古い順に「場で消滅したとき」を処理待ちに積む [rule:resolve.queue-order]。
        for (removed, event) in gone.into_iter().rev() {
            self.queue_banished_from_field(db, seat, &removed, event);
        }
    }

    /// 手札のカードから作る、このターンに出た場のユニット。
    pub(super) fn fresh_unit(&self, db: &CardDb, card: &ReserveCard) -> Result<Unit, Unseen> {
        let (card_id, state) = card.seen()?;
        let def = db.get(card_id);
        let atk = def.atk + state.atk_mod_total();
        // 手札で付与されたキーワードは場に出ても残る（(card:10722310)） [rule:grant.hand-keyword]。
        let keywords = def.marks() | state.keywords;
        Ok(Unit {
            id: card.id,
            card: card_id,
            kind: def.kind,
            atk,
            life: def.life + state.life_mod_total(),
            max_life: def.life + state.life_mod_total(),
            keywords,
            atk_parts: Timed::settled(atk),
            keyword_parts: Timed::settled(keywords),
            evolution: Evolution::None,
            entered_turn: self.turn,
            attacks: 0,
            destroyed: false,
            countdown: def.countdown,
            // 印を持つアミュレットは1で場に出る [rule:sigil.enter]。
            sigils: u8::from(def.sigil_kind().is_some()),
            // 以前にこのカードへ融合していたか：手札で融合した種類の数を場のカードも持つ。
            fused_kinds: state.fused_kinds() as u8,
            engage_used: false,
            once_used: false,
            seq_step: 0,
            options_used: 0,
            // 手札で与えられた「それは…「【ラストワード】…」を持つ」も一緒に来る（(card:10272310)）。
            granted: state.granted().to_vec(),
            // 印刷された能力のうち、まだ失っていないもの。「【ラストワード】を失う」を手札で受けたカードは、そのビットが0のまま場に出る。
            held: state.held & Held::of(def),
            hand_granted: state.granted().len() as u8,
            board_loss: BoardLoss::None,
            copy_source: InstanceId::NONE,
            fused_public: false,
            tribes: def.tribes,
        })
    }

    /// 「変身する」：ユニットは場の同じ位置で、新しい同一性IDを持つ新しい `card` になる。
    /// 場を離れないので、ラストワードも「場に出たとき」も無い [rule:transform.state-not-kept] [rule:transform.not-leave]。
    /// 古い順の処理でも元の位置のまま働く [rule:transform.board-order]。
    /// 死んだユニットはそのまま。
    pub(super) fn transform_unit(
        &mut self,
        db: &CardDb,
        id: InstanceId,
        card: CardId,
    ) -> Result<(), Halt> {
        let Some((seat, i)) = self.find_unit(id) else {
            return Ok(());
        };
        if self.player(seat).board[i].is_dead() {
            return Ok(());
        }
        let nid = self.alloc_id();
        let unit = self.fresh_unit(db, &ReserveCard::new(nid, card))?;
        self.player_mut(seat).board[i] = unit;
        self.commit(Occurrence::Transformed {
            from: id,
            to: nid,
            card,
        });
        Ok(())
    }

    /// 手札・デッキのカードを同じ位置で新しいカードに置き換える。
    /// 処理待ちの手札の能力で、デッキへ戻った本人も変身する [rule:in-hand.held-at-resolve]。
    /// 変身前の状態は引き継がない。手札で加えた変更の扱いは [rule:transform.in-hand-new] による。
    /// そのカードを指す「それ」はついていく（`Ctx::source`、`Ctx::remembered`）。
    /// 例は(card:10114120)・(card:10272110)・(card:10334120)。
    ///
    /// 変身した枚数は持ち主だけが知る [rule:visible.hand-events]。
    /// 当て先があれば、適合するカードが無くても出来事を1つ積み、枚数を出来事の数に出さない。
    /// 封をしていない盤面は記録を積まないだけで、同じ状態になる。
    pub(super) fn transform_reserve_cards(
        &mut self,
        db: &CardDb,
        ctx: &mut Ctx,
        at: Option<Selector>,
        ids: &[InstanceId],
        into: Latent<CardId>,
    ) -> Result<(), Halt> {
        let owner = ctx.controller;
        let remembered_target = at.is_some() && at == ctx.remembered_at;
        let mut from = Vec::with_capacity(ids.len());
        let mut fresh = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some((seat, zone, index)) = self.reserve_position(id) else {
                continue;
            };
            if seat != owner {
                continue;
            }
            let new = self.alloc_hidden_id(seat);
            let p = self.player_mut(seat);
            match zone {
                ReserveZone::Hand => p.hand[index] = ReserveCard::new(new, into.truth),
                ReserveZone::Deck => p.deck[index] = ReserveCard::new(new, into.truth),
            }
            from.push(id);
            fresh.push(new);
        }
        // 当て先を書けないときは、変身した個体のまとまりを当て先にする。
        let at = at.or_else(|| {
            if from.is_empty() {
                return None;
            }
            self.trace_gathered(&from, SeatSet::of(owner))
                .map(Selector::Group)
        });
        let group = at.and_then(|at| {
            self.commit(Occurrence::Transform {
                at,
                from: &from,
                into,
                ids: &fresh,
                known_to: SeatSet::of(owner),
            })
        });
        for (index, (&old, &new)) in from.iter().zip(&fresh).enumerate() {
            if ctx.source == Some(old) {
                // 後の段の「これ」は新しいカードを指す。記録の当て先も付け替える。
                ctx.source = Some(new);
                ctx.source_selector = group.map(|group| Selector::Element { group, index });
            }
        }
        for remembered in &mut ctx.remembered {
            if let Some(i) = from.iter().position(|id| id == remembered) {
                *remembered = fresh[i];
            }
        }
        // 覚えた当て先を付け替える。覚えたカードが変身したかは秘密なので、付け替え方は当て先だけで決める。
        if ctx.remembered_at.is_some() {
            ctx.remembered_at = if remembered_target {
                group.map(Selector::Group)
            } else {
                let remembered = ctx.remembered.clone();
                self.trace_gathered(&remembered, SeatSet::of(owner))
                    .map(Selector::Group)
            };
        }
        self.settle_deck(db, owner)
    }
    // ----- トリガー -------------------------------------------------------

    /// `seat` の手札かデッキにあるカード `id`（無ければ None）。
    pub(crate) fn card_in_hand_or_deck(&self, seat: Seat, id: InstanceId) -> Option<&ReserveCard> {
        let p = self.player(seat);
        p.hand.iter().chain(p.deck.iter()).find(|h| h.id == id)
    }

    /// `seat` のカード `id` がある領域。手札にもデッキにもなければ `None`。
    pub(crate) fn card_zone_in_hand_or_deck(&self, seat: Seat, id: InstanceId) -> Option<Zone> {
        let p = self.player(seat);
        if p.hand.iter().any(|h| h.id == id) {
            Some(Zone::HAND)
        } else if p.deck.iter().any(|h| h.id == id) {
            Some(Zone::DECK)
        } else {
            None
        }
    }

    /// 「手札に戻す」：ユニットは新しいカードとして持ち主の手札に行く（ダメージ、バフ、付与された能力は失う）。
    /// 手札が埋まっていれば、ラストワード無しで墓場に行く [rule:bounce.reset] [rule:zones.hand-limit]。
    pub(super) fn return_to_hand(&mut self, db: &CardDb, id: InstanceId) {
        let Some((seat, i)) = self.find_unit(id) else {
            return;
        };
        if self.player(seat).board[i].is_dead() || self.banished_on_leave(db, id) {
            return;
        }
        let unit = self.player_mut(seat).board.remove(i);
        // フォロワーが場を離れた場合：手札に戻る場合も、手札があふれて墓場へ行く場合も、場を離れたことになる [rule:leave.scope]。
        if unit.is_follower() {
            self.queue_follower_left(db, seat);
        }
        if self.player(seat).hand.len() >= MAX_HAND {
            self.player_mut(seat).send_to_cemetery();
            self.commit(Occurrence::SentToCemetery {
                seat,
                unit: unit.id,
                card: unit.card,
            });
            return;
        }
        let nid = self.alloc_id();
        self.player_mut(seat)
            .hand
            .push(ReserveCard::new(nid, unit.card));
        let at = self.player(seat).hand.len();
        self.commit(Occurrence::ReturnedToHand {
            seat,
            unit: unit.id,
            card: unit.card,
            id: nid,
            at,
        });
    }

    pub(super) fn summon(
        &mut self,
        db: &CardDb,
        seat: Seat,
        card: CardId,
    ) -> Result<Option<InstanceId>, Halt> {
        self.player_mut(seat).cards_created += 1;
        if self.player(seat).board.len() >= MAX_BOARD {
            self.vanish_on_arrival(db, seat, Appearing::New(card))?;
            return Ok(None);
        }
        let id = self.alloc_id();
        self.enter_board(db, seat, &ReserveCard::new(id, card))?;
        Ok(Some(id))
    }

    /// 場の上限を超えるので、`appearing` は `seat` の場に現れてすぐ消滅する [rule:zones.board-overflow-created]。
    /// 場に出ていないので「場に出たとき」のトリガーは無く、「場で消滅したとき」の能力も働かない [rule:zones.board-overflow-created]。
    pub(super) fn vanish_on_arrival(
        &mut self,
        db: &CardDb,
        seat: Seat,
        appearing: Appearing<'_>,
    ) -> Result<(), Unseen> {
        let card = match appearing {
            Appearing::New(card) => card,
            Appearing::Card(card) => card.seen()?.0,
            Appearing::Copy(unit) => unit.card,
        };
        self.player_mut(seat).banished.push(card);
        // 攻撃力と体力は聞き手がいるときだけ求める。場に置かないので個体IDは振らない。
        if !self.listeners.is_heard() {
            return Ok(());
        }
        let (kind, atk, life) = match appearing {
            Appearing::New(card) => {
                let unit = self.fresh_unit(db, &ReserveCard::new(InstanceId::NONE, card))?;
                (unit.kind, unit.atk, unit.life)
            }
            Appearing::Card(card) => {
                let unit = self.fresh_unit(db, card)?;
                (unit.kind, unit.atk, unit.life)
            }
            Appearing::Copy(unit) => (unit.kind, unit.atk, unit.life),
        };
        let stats = (kind == CardKind::Follower).then_some(FollowerStats { atk, life });
        self.record(|| ViewEvent::Vanished { seat, card, stats });
        Ok(())
    }

    /// デッキの枚数が、ほかの出来事を伴わずに `amount` だけ変わったことを知らせる。0なら何も知らせない。
    pub(super) fn record_deck_count(&mut self, seat: Seat, amount: i32) {
        if amount != 0 {
            self.record(|| ViewEvent::DeckCountChanged { seat, amount });
        }
    }

    /// 手札のカード `id` を自分の場に出す（プレイではない [rule:enter.fanfare-play-only]）。
    /// 場が埋まっていれば何もせずに `false` を返し、カードは手札に残る [rule:zones.board-overflow-kept]。
    /// 出したカードの「それ」は、場に出た新しいユニットを指す。
    pub(super) fn put_hand_card_on_board(
        &mut self,
        db: &CardDb,
        ctx: &mut Ctx,
        id: InstanceId,
    ) -> Result<bool, Halt> {
        let seat = ctx.controller;
        if self.player(seat).board.len() >= MAX_BOARD {
            return Ok(false);
        }
        let Some(i) = self.player(seat).hand.iter().position(|h| h.id == id) else {
            return Ok(false);
        };
        let mut card = self.player_mut(seat).hand.remove(i);
        self.commit(Occurrence::HandReduced { seat, count: 1 });
        // 手札から場へ出るので、新しいIDのユニットになる。
        card.id = self.alloc_id();
        let nid = card.id;
        // 場に出たカードの種類は公開。手札での個体は持ち主だけが知る。
        self.enter_board_from(
            db,
            seat,
            &card,
            BoardLeave {
                from: ReserveZone::Hand,
                id,
                known_to: SeatSet::of(seat),
                kinds_known_to: SeatSet::ALL,
            },
        )?;
        ctx.reassign(id, nid);
        Ok(true)
    }

    /// カードを手札に加え、`ctx` に記録する（`Target::Added`、`Value::AddedCost`）。
    /// `known_to` は加えた個体を知るプレイヤー。
    pub(super) fn add_to_hand(
        &mut self,
        db: &CardDb,
        ctx: &mut Ctx,
        card: CardId,
        known_to: SeatSet,
    ) {
        match self.insert_in_hand(db, ctx.controller, card, known_to) {
            Some(id) => ctx.push_added(id, known_to),
            None => ctx.overflow_cost += i32::from(db.get(card).cost),
        }
    }

    /// 作ったカードを `seat` の手札に加え、その個体IDを返す。
    /// 手札が上限ならカードは燃える。墓場を増やし `None` を返す [rule:zones.hand-limit]。
    fn insert_in_hand(
        &mut self,
        db: &CardDb,
        seat: Seat,
        card: CardId,
        known_to: SeatSet,
    ) -> Option<InstanceId> {
        debug_assert!(db.contains(card), "an added card is defined");
        self.player_mut(seat).cards_created += 1;
        if self.player(seat).hand.len() >= MAX_HAND {
            self.player_mut(seat).send_to_cemetery();
            self.commit(Occurrence::Burned {
                seat,
                card,
                known_to,
                from_deck: None,
            });
            return None;
        }
        let id = self.alloc_id();
        self.player_mut(seat).hand.push(ReserveCard::new(id, card));
        let at = self.player(seat).hand.len() - 1;
        self.commit(Occurrence::AddedToHand {
            seat,
            id,
            at,
            card,
            known_to,
            source: AddedSource::Generated,
        });
        Some(id)
    }

    /// 名指しのカードを `seat` の手札に加える。加わったカードは両者が知る [rule:visible.named-add]。
    /// 相手の手札に加えたカードは、後の段が参照する「加えたカード」には含めない。
    /// 手札が上限ならカードは燃え、`seat` の墓場を増やす [rule:zones.hand-limit]。
    pub(super) fn add_named_to_hand(&mut self, db: &CardDb, seat: Seat, card: CardId) {
        self.insert_in_hand(db, seat, card, SeatSet::ALL);
    }

    /// `original` のコピー（手札での変化を持ち、同一性は新しい）を持ち主の手札に加え、`ctx` に記録する。
    /// 手札が埋まっていれば手札に加わらず墓場を増やす [rule:zones.hand-limit]。
    /// `from` はコピー元の集まり（デッキからのコピーは、呼んだ側が `EnterHandFromDeck` を当ててから渡す）。
    /// `source_known_to` はコピー元の個体を知る席。
    pub(super) fn add_copy(
        &mut self,
        db: &CardDb,
        ctx: &mut Ctx,
        from: &Selector,
        source_known_to: SeatSet,
        original: ReserveCard,
    ) -> Result<(), Halt> {
        let seat = ctx.controller;
        let source = original.id;
        self.player_mut(seat).cards_created += 1;
        let (card, state) = original.seen()?;
        if self.player(seat).hand.len() >= MAX_HAND {
            // あふれたコピーは手札に加わらず、墓場を増やす [rule:zones.hand-limit]。
            self.player_mut(seat).send_to_cemetery();
            ctx.overflow_cost += i32::from(state.cost(db.get(card)));
            self.commit(Occurrence::Burned {
                seat,
                card,
                known_to: SeatSet::of(seat),
                from_deck: None,
            });
            return Ok(());
        }
        let id = self.alloc_id();
        self.player_mut(seat).hand.push(original.with_id(id));
        // コピーはコピーした側だけが知る（相手には見えない）。コピー元の個体を知るのは、自分のカードをコピーしたときだけ [rule:copy.source-hidden]。
        let at = self.player(seat).hand.len() - 1;
        self.commit(Occurrence::AddedToHand {
            seat,
            id,
            at,
            card,
            known_to: SeatSet::of(seat),
            source: AddedSource::CopyOf {
                from,
                source,
                source_known_to,
            },
        });
        ctx.push_added(id, SeatSet::of(seat));
        Ok(())
    }

    /// `ctx.controller` のデッキから取ったばかりのカードを手札に動かし（あふれれば手札に加わらず墓場を増やす）、`ctx` に記録する（`Target::Added`、`Value::AddedCost`）。
    pub(super) fn draw_into(
        &mut self,
        db: &CardDb,
        ctx: &mut Ctx,
        card: ReserveCard,
        method: DrawMethod<DrawFilterRef<'_>>,
    ) -> Result<(), Halt> {
        let seat = ctx.controller;
        // 手札が上限に達して燃えるときだけ、デッキでのコストを参照する。
        let burned_cost = if self.player(seat).hand.len() >= MAX_HAND {
            let (card_id, state) = card.seen()?;
            state.deck_cost(db.get(card_id))
        } else {
            0
        };
        if let Some((id, drawn)) = self.deck_to_hand(db, seat, card, method)? {
            self.queue_drawn_triggers(db, drawn)?;
            ctx.push_added(id, SeatSet::of(seat));
        } else {
            ctx.overflow_cost += i32::from(burned_cost);
        }
        Ok(())
    }

    /// 条件に適合する手札のカードをデッキに戻す。`how` は戻すカードの選び方。
    /// カードは手札で受けた変化すべて [rule:hand-to-deck.keeps] と `InstanceId` を保つので、もう処理待ちにある【スペルブースト時】がそこでも見つけられる。
    pub(super) fn hand_to_deck(
        &mut self,
        db: &CardDb,
        seat: Seat,
        pick: impl Fn(&ReserveCard) -> bool,
        how: Decided,
    ) -> Result<(), Halt> {
        let p = self.player_mut(seat);
        let (gone, kept): (Vec<ReserveCard>, Vec<ReserveCard>) = core::mem::take(&mut p.hand)
            .into_iter()
            .partition(|h| pick(h));
        p.hand = kept;
        let ids: Vec<InstanceId> = gone.iter().map(|h| h.id).collect();
        p.deck.extend(gone);
        if !ids.is_empty() {
            // `at` は加えたブロックの先頭。山札は順の無い集まりなので並びを表さない。
            let at = self.player(seat).deck.len() - ids.len();
            self.commit(Occurrence::HandToDeck {
                seat,
                at,
                ids: &ids,
                how,
            });
        }
        self.settle_deck(db, seat)
    }

    /// デッキへの追加・置き換えの直後に呼ぶ。
    /// 次の効果や誘発がデッキを参照する前に、中身の無い札が1枚でもあればデッキ全体の中身を抜く。
    /// デッキには順序がなく、引く札は乱数で決まるため、見える札と中身の無い札を混ぜない。
    ///
    /// 抜く札が【直接召喚】を持つなら、抜かずに失敗する。
    /// 存在が確定しているカードの能力を省略しないため。
    pub(crate) fn settle_deck(&mut self, db: &CardDb, seat: Seat) -> Result<(), Halt> {
        let cards = self.player(seat).deck.cards();
        if !cards.iter().any(ReserveCard::is_unseen) {
            return Ok(());
        }
        let direct = cards
            .iter()
            .filter_map(ReserveCard::as_hidden_source)
            .any(|(_, card)| has_direct_summon(db.get(card)));
        if direct {
            return Err(Halt::Unseen);
        }
        for card in &mut self.player_mut(seat).deck {
            card.blank();
        }
        Ok(())
    }

    /// 適合する手札のカードを左から墓場に動かし、その「これが捨てられたとき」を処理待ちに積む [rule:discard.left-order] [rule:resolve.queue-order]。
    ///
    /// どのカードを捨てたかは持ち主だけが知り、相手には枚数だけが見える [rule:discard.hidden]。
    /// 捨てられたときの能力が働くカードだけは、働いたことで両者に分かるので、退出を先に分けて記録する。
    /// `how` は残りの隠れた個体を受け取り、その選び方を返す。条件に合う札をすべて捨てる効果は、ここで選択を記録する。
    pub(super) fn discard(
        &mut self,
        db: &CardDb,
        ctx: &mut Ctx,
        pick: impl Fn(&ReserveCard) -> bool,
        how: impl FnOnce(&mut Self, &[InstanceId]) -> Decided,
    ) -> Result<(), Halt> {
        let seat = ctx.controller;
        let hand = core::mem::take(&mut self.player_mut(seat).hand);
        let (gone, kept): (Vec<ReserveCard>, Vec<ReserveCard>) =
            hand.into_iter().partition(|h| pick(h));
        self.player_mut(seat).hand = kept;
        let (mut working, mut silent) = (Vec::new(), Vec::new());
        for h in &gone {
            let (card, _) = h.seen()?;
            if db.get(card).works_when_discarded(db, h) {
                working.push((h.id, card));
            } else {
                silent.push((h.id, card));
            }
        }
        let leave = |game: &mut Self, ids: &[(InstanceId, CardId)], known_to, how| {
            if !ids.is_empty() {
                game.commit(Occurrence::LeaveReserve {
                    seat,
                    to: LeaveTo::Cemetery,
                    from: ReserveZone::Hand,
                    cards: ids,
                    known_to,
                    kinds_known_to: known_to,
                    how,
                });
            }
        };
        leave(self, &working, SeatSet::ALL, Decided::Public);
        let hidden: Vec<InstanceId> = silent.iter().map(|&(id, _)| id).collect();
        let how = how(self, &hidden);
        leave(self, &silent, SeatSet::of(seat), how);
        for h in gone {
            let known_to = if working.iter().any(|&(id, _)| id == h.id) {
                SeatSet::ALL
            } else {
                SeatSet::of(seat)
            };
            let (card, state) = h.seen()?;
            let def = db.get(card);
            let cost = state.cost(def);
            let keywords = def.marks() | state.keywords;
            let occurrence = Occurrence::Discarded {
                seat,
                id: h.id,
                card,
                kind: def.kind,
                class: def.class,
                tribes: def.tribes,
                keywords,
                known_to,
            };
            self.player_mut(seat).send_to_cemetery();
            let event = WatchEvent::from_occurrence(Event::Discarded, &occurrence);
            self.commit(occurrence);
            ctx.discarded.push((card, cost));
            for (ai, ability) in def.card_abilities() {
                if ability
                    .trigger
                    .fires(db, h.id, seat, ability.home, Zone::HAND, &event)
                    .is_some()
                {
                    self.enqueue(
                        db,
                        Queued {
                            controller: seat,
                            source: h.id,
                            card,
                            ability: ai,
                            super_evolving: false,
                            subject: None,
                            cost: Some(cost),
                            gone: None,
                        },
                    );
                }
            }
        }
        Ok(())
    }

    /// 「印の数が0になると、破壊される」（土の印・証拠） [rule:earth-sigil.untargetable] [rule:evidence.untargetable]。
    /// 能力による破壊ではないので、`destroy_unit` の「能力で破壊できない」を通さずに印を立てる。
    /// 消滅ではないので、墓場・`destroyed_amulets`・ラストワード・破壊時トリガーはいつもどおり働く。
    pub(super) fn break_sigil_amulet(&mut self, db: &CardDb, seat: Seat, i: usize) {
        self.player_mut(seat).board[i].destroyed = true;
        self.collect_deaths(db);
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString;
    use alloc::vec;
    /// 場の上限（`MAX_BOARD`）は `Game::legal_actions` が `Action::Play` を出さないことで守られる [rule:zones.board-limit]。
    /// `enter_board_played` の `debug_assert` は、その判定をくぐらずに呼ばれたときに止める。手札から場へ出る経路を直に呼んで確かめる。
    ///
    /// `debug_assert` は release のビルドに無いので、このテストも debug のビルドだけに置く。
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "a played card enters a full board")]
    fn a_played_card_cannot_enter_a_full_board() {
        use crate::action::Action;
        use crate::card::{CardDb, CardDef, CardId, CardKind, Class, Keywords, Tribes};
        use crate::effect::WatchCommon;
        use crate::state::{Game, MAX_BOARD, ReserveCard, Seat};

        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(1),
            name: "follower".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            keywords: Keywords::NONE,
            ..Default::default()
        });
        let deck = vec![CardId::new(1); 40];
        let mut game = Game::new(&db, [deck.clone(), deck], 1).expect("valid decks");
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("mulligan");
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("mulligan");
        for _ in 0..MAX_BOARD {
            let id = game.alloc_id();
            let card = ReserveCard::new(id, CardId::new(1));
            game.enter_board(&db, Seat::First, &card)
                .expect("a seen card");
        }
        assert_eq!(game.player(Seat::First).board.len(), MAX_BOARD);
        let hand = game.player(Seat::First).hand[0].clone();
        game.enter_board_played(
            &db,
            Seat::First,
            hand,
            super::PlayEntry {
                common: WatchCommon::from_stored(
                    Seat::First,
                    None,
                    Some(CardId::new(1)),
                    Some(CardKind::Follower),
                    Some(Class::Neutral),
                    Tribes::NONE,
                    Keywords::NONE,
                    None,
                    false,
                ),
                hand: vec![],
                modes_played: false,
                enhanced: false,
                loot: false,
                cost_changed_follower: false,
            },
        )
        .expect("a seen card");
    }
}
