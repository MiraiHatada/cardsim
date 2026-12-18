//! カードを動かすことと作ること（場、手札、デッキ、墓場）。

use alloc::vec;
use alloc::vec::Vec;

use super::{
    CardDb, CardFilter, CardId, CardKind, Ctx, Evolution, Game, Held, InstanceId, Keywords,
    MAX_BOARD, MAX_HAND, PlayFacts, QueueItem, Queued, ReserveCard, ReserveZone, Seat, Tribes,
    Unit, ViewEvent, WatchEvent, deck_card_cost,
};

use crate::effect::{Event, Zone};
use crate::state::BoardLoss;
use crate::trace::{EnterSource, Latent, LeaveTo, SeatSet, Selector};

/// プレイしたカードが場に出るときに渡す、プレイの情報と手札のスナップショット。
pub(super) struct PlayEntry {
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
    pub(super) fn enter_board(&mut self, db: &CardDb, seat: Seat, card: &ReserveCard) {
        self.enter_board_as(db, seat, card, Tribes::NONE);
    }

    /// ユニットにタイプを足す `enter_board`（【リアニメイト】：死者）。
    pub(super) fn enter_board_as(
        &mut self,
        db: &CardDb,
        seat: Seat,
        card: &ReserveCard,
        extra: Tribes,
    ) {
        let mut unit = self.fresh_unit(db, card);
        unit.extra_tribes = extra;
        self.place_unit(db, seat, unit);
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
    ) -> InstanceId {
        let PlayEntry {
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
        // プレイしたカードが場に出る。プレイは公開なので、手札の個体と場の個体の対応も両者が知る。
        self.trace_rekey(old, id, SeatSet::ALL);
        let unit = self.fresh_unit(db, &card);
        let card_id = card.card;
        self.arrive_unit(db, seat, unit);
        self.queue_enters_trigger(db, seat, id, card_id);
        self.queue_sigil_merge(db, seat, id, card_id);
        // 「プレイしたとき」の段は、プレイした時点の情報で積む [rule:play.stage]。
        let kind = db.get(card_id).kind;
        let same_cost_on_board = [Seat::First, Seat::Second]
            .into_iter()
            .flat_map(|s| self.player(s).board.iter())
            .any(|u| !u.is_dead() && u.id != id && db.get(u.card).cost == db.get(card_id).cost);
        let facts = PlayFacts {
            card: card_id,
            kind,
            enhanced,
            loot,
            cost_changed_follower,
            same_cost_on_board,
            actor: id,
        };
        self.queue_play_stage(db, seat, facts, hand, modes_played, Some(id));
        self.queue_enter_stage(db, seat, id, card_id);
        id
    }

    /// できあがったユニットを、出たばかりとして `seat` の場に置く。`enter_board` と同じく場に出た記録を取り、「場に出たとき」のトリガーを積む。
    pub(super) fn place_unit(&mut self, db: &CardDb, seat: Seat, unit: Unit) {
        self.arrive(db, seat, unit);
    }

    /// ユニットが `seat` の場に出たとき、場に出たフォロワーの数を記録し、カード自身の「これが場に出たとき」と登場の段を積む。
    pub(super) fn arrive(&mut self, db: &CardDb, seat: Seat, unit: Unit) {
        let (id, card) = (unit.id, unit.card);
        self.arrive_unit(db, seat, unit);
        self.queue_enters_trigger(db, seat, id, card);
        self.queue_sigil_merge(db, seat, id, card);
        self.queue_enter_stage(db, seat, id, card);
    }

    /// これが場に出たとき（`Event::Entered` × これ自身）の能力を積む。
    fn queue_enters_trigger(&mut self, db: &CardDb, seat: Seat, id: InstanceId, card: CardId) {
        let mut event = WatchEvent::with_actor(Event::Entered, seat, id);
        event.card = Some(card);
        event.kind = Some(db.get(card).kind);
        event.tribes = db.get(card).tribes;
        self.queue_triggers(db, seat, id, card, &event, false);
    }

    /// ユニットを `seat` の場に出し、場に出たカードの履歴を更新する。
    /// 誘発した能力と印の合算は呼び出し側が積む。
    fn arrive_unit(&mut self, db: &CardDb, seat: Seat, unit: Unit) {
        let def = db.get(unit.card);
        let (id, card) = (unit.id, unit.card);
        {
            let p = self.player_mut(seat);
            p.board.push(unit);
            if def.kind == CardKind::Follower {
                // このバトルで場に出たフォロワーの数（【連携】）。
                // 場の上限で出られなかったものは `summon` が `arrive` を通らないので数えない [rule:rally.overflow-not-counted]。
                p.followers_entered = p.followers_entered.saturating_add(1);
                // このバトル中に自分の場に出たカードXの枚数。場に出たものだけを数える。
                // 場の上限で出られなかったものは `summon` が `arrive` を通さず、変身も通さない [rule:count.same-name-entered]。
                // 名前を比べるのは特定のカードの条件を読むときだけなので、カードのidごとに数え、同じ名前の数は読む側で合算する。
                match p.entered_by_card.iter_mut().find(|(c, _)| *c == card) {
                    Some((_, n)) => *n = n.saturating_add(1),
                    None => p.entered_by_card.push((card, 1)),
                }
                // このバトルで場に出たアーティファクトフォロワーの種類。名前で数え、同じ名前は1種類 [rule:count.artifact-kinds]。
                // 場の上限で出られなかったものは `arrive` を通らないので数えない。
                if def.tribes.matches(Tribes::ARTIFACT)
                    && !p
                        .artifacts_entered
                        .iter()
                        .any(|&c| db.get(c).name == def.name)
                {
                    p.artifacts_entered.push(def.id);
                }
            }
        }
        self.record(|| ViewEvent::Entered {
            seat,
            unit: id,
            card,
        });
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
        // 解決を待つ間に場に出た同種の印アミュレットも消滅させる。
        // 新しい順に取り除けば、まだ走査していないインデックスがずれない。
        let len = self.player(seat).board.len();
        for j in (0..len).rev() {
            if j == i {
                continue;
            }
            let kept = &self.player(seat).board[j];
            if kept.is_dead() || !kept.has_sigils() || db.get(kept.card).sigil_kind() != Some(kind)
            {
                continue;
            }
            extra += u16::from(kept.sigils);
            let removed = self.player_mut(seat).board.remove(j);
            self.player_mut(seat).banished.push(removed.card);
            self.record(|| ViewEvent::Banished {
                seat,
                unit: removed.id,
                card: removed.card,
            });
            gone.push(removed);
        }
        if extra > 0
            && let Some(new_i) = self.player(seat).board.iter().position(|u| u.id == id)
        {
            let u = &mut self.player_mut(seat).board[new_i];
            let before = u.sigils;
            u.sigils = (u16::from(before) + extra).min(u16::from(u8::MAX)) as u8;
            if u.sigils != before {
                self.record(|| ViewEvent::SigilsChanged { unit: id });
            }
        }
        // 消滅した個体は場の古い順に「場で消滅したとき」を処理待ちに積む [rule:resolve.queue-order]。
        for removed in gone.into_iter().rev() {
            self.queue_banished_from_field(db, seat, &removed);
        }
    }

    /// 手札のカードから作る、このターンに出た場のユニット。
    pub(super) fn fresh_unit(&self, db: &CardDb, card: &ReserveCard) -> Unit {
        let def = db.get(card.card);
        Unit {
            id: card.id,
            card: card.card,
            kind: def.kind,
            atk: def.atk + card.atk_mod_total(),
            life: def.life + card.life_mod_total(),
            max_life: def.life + card.life_mod_total(),
            // 手札で与えられたキーワードも一緒に来る（(card:10722310)） [rule:grant.hand-keyword]。
            keywords: def.marks() | card.state.keywords,
            evolution: Evolution::None,
            entered_turn: self.turn,
            attacks: 0,
            destroyed: false,
            temp_atk: 0,
            temp_keywords: Keywords::NONE,
            opp_turn_keywords: Keywords::NONE,
            opp_turn_until: 0,
            countdown: def.countdown,
            // 印を持つアミュレットは1で場に出る [rule:sigil.enter]。
            sigils: u8::from(def.sigil_kind().is_some()),
            // 以前にこのカードへ融合していたか：手札で融合した種類の数を場のカードも持つ。
            fused_kinds: card.fused_kinds(db) as u8,
            engage_used: false,
            once_used: false,
            seq_step: 0,
            options_used: 0,
            // 手札で与えられた「それは…「【ラストワード】…」を持つ」も一緒に来る（(card:10272310)）。
            granted: card.granted().to_vec(),
            // 印刷された能力のうち、まだ失っていないもの。「【ラストワード】を失う」を手札で受けたカードは、そのビットが0のまま場に出る。
            held: card.state.held & Held::of(def),
            hand_granted: card.granted().len() as u8,
            board_loss: BoardLoss::None,
            copy_source: InstanceId::NONE,
            fused_public: false,
            extra_tribes: Tribes::NONE,
        }
    }

    /// 「変身する」：ユニットは場の同じ位置で、新しい同一性IDを持つ新しい `card` になる。
    /// 場を離れないので、ラストワードも「場に出たとき」も無い [rule:transform.definition] [rule:transform.not-leave]。
    /// 古い順の処理でも元の位置のまま働く [rule:transform.board-order]。
    /// 死んだユニットはそのまま。
    pub(super) fn transform_unit(&mut self, db: &CardDb, id: InstanceId, card: CardId) {
        let Some((seat, i)) = self.find_unit(id) else {
            return;
        };
        if self.player(seat).board[i].is_dead() {
            return;
        }
        let nid = self.alloc_id();
        let unit = self.fresh_unit(db, &ReserveCard::new(nid, card));
        self.player_mut(seat).board[i] = unit;
        self.record(|| ViewEvent::Transformed {
            from: id,
            to: nid,
            card,
        });
    }

    /// 「手札の…は…に変身する」：手札のカードが、手札の同じ位置で新しいカードになる。
    /// `Effect::TransformInHand` と同じく、手札での変化は引き継がない [rule:transform.in-hand-new]。
    /// そのカードを指す「それ」はついていく（`Ctx::source`、`Ctx::remembered`）。
    /// 例は(card:10114120)・(card:10272110)・(card:10334120)。
    ///
    /// 変身した枚数は持ち主だけが知る [rule:visible.hand-events]。
    /// 当て先があれば、適合するカードが無くても出来事を1つ積み、枚数を出来事の数に出さない。
    /// 封をしていない盤面は記録を積まないだけで、同じ状態になる。
    pub(super) fn transform_hand_cards(
        &mut self,
        ctx: &mut Ctx,
        at: Option<Selector>,
        ids: &[InstanceId],
        into: Latent<CardId>,
    ) {
        let owner = ctx.controller;
        let remembered_target = at.is_some() && at == ctx.remembered_at;
        let mut from = Vec::with_capacity(ids.len());
        let mut fresh = Vec::with_capacity(ids.len());
        for &id in ids {
            if !self.player(owner).hand.iter().any(|h| h.id == id) {
                continue;
            }
            let new = self.alloc_hidden_id(owner);
            let p = self.player_mut(owner);
            if let Some(h) = p.hand.iter_mut().find(|h| h.id == id) {
                *h = ReserveCard::new(new, into.truth);
                from.push(id);
                fresh.push(new);
            }
        }
        // 当て先を書けないときは、変身した個体のまとまりを当て先にする。
        let at = at.or_else(|| {
            if from.is_empty() {
                return None;
            }
            self.trace_gathered(&from, SeatSet::of(owner))
                .map(Selector::Group)
        });
        let group =
            at.and_then(|at| self.trace_transform(at, &from, into, &fresh, SeatSet::of(owner)));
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
    }
    /// 場から手札へ戻す。場に出ていたカードは公開なので、新しい個体は誰もが知る。
    fn hand_card_returned(&mut self, seat: Seat, id: InstanceId, card: CardId) {
        let at = self.player(seat).hand.len();
        self.trace_enter(
            seat,
            ReserveZone::Hand,
            at,
            EnterSource::Returned { card },
            &[id],
            SeatSet::ALL,
        );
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
        // フォロワーが場を離れた場合：手札に戻る場合も、手札があふれて墓場へ行く場合も、場を離れたことになる [rule:leave.definition]。
        if unit.is_follower() {
            self.queue_follower_left(db, seat);
        }
        if self.player(seat).hand.len() >= MAX_HAND {
            self.player_mut(seat).send_to_cemetery();
            self.record(|| ViewEvent::SentToCemetery {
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
        self.hand_card_returned(seat, nid, unit.card);
        self.record(|| ViewEvent::ReturnedToHand {
            seat,
            unit: unit.id,
            card: unit.card,
        });
    }

    pub(super) fn summon(&mut self, db: &CardDb, seat: Seat, card: CardId) -> Option<InstanceId> {
        self.player_mut(seat).cards_created += 1;
        if self.player(seat).board.len() >= MAX_BOARD {
            // 場の上限を超えると、カードは現れてすぐ消滅する [rule:zones.board-overflow-created]。
            // 場に出ていないので「場に出たとき」のトリガーは無く、「場で消滅したとき」の能力も働かない [rule:zones.board-overflow-created]。
            self.player_mut(seat).banished.push(card);
            return None;
        }
        let id = self.alloc_id();
        self.enter_board(db, seat, &ReserveCard::new(id, card));
        Some(id)
    }

    /// 手札のカード `id` を自分の場に出す（プレイではない [rule:enter.fanfare-play-only]）。
    /// 場が埋まっていれば何もせずに `false` を返し、カードは手札に残る [rule:zones.board-overflow-kept]。
    /// 出したカードの「それ」は、場に出た新しいユニットを指す。
    pub(super) fn put_hand_card_on_board(
        &mut self,
        db: &CardDb,
        ctx: &mut Ctx,
        id: InstanceId,
    ) -> bool {
        let seat = ctx.controller;
        if self.player(seat).board.len() >= MAX_BOARD {
            return false;
        }
        let Some(i) = self.player(seat).hand.iter().position(|h| h.id == id) else {
            return false;
        };
        let mut card = self.player_mut(seat).hand.remove(i);
        self.record(|| ViewEvent::HandReduced { seat, count: 1 });
        // 手札から場へ出るので、新しいIDのユニットになる。
        card.id = self.alloc_id();
        let nid = card.id;
        // 場に出たカードの種類は公開。手札での個体は持ち主だけが知る。
        self.trace_leave(
            seat,
            LeaveTo::Board(nid),
            ReserveZone::Hand,
            &[(id, card.card)],
            SeatSet::of(seat),
            SeatSet::ALL,
        );
        self.enter_board(db, seat, &card);
        ctx.reassign(id, nid);
        true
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
        let seat = ctx.controller;
        self.player_mut(seat).cards_created += 1;
        if self.player(seat).hand.len() >= MAX_HAND {
            // あふれたカードは手札に加わらず、墓場を増やす [rule:zones.hand-limit]。
            self.player_mut(seat).send_to_cemetery();
            ctx.overflow_cost += i32::from(db.get(card).cost);
            self.record(|| ViewEvent::Burned {
                seat,
                card: Latent::new(card, known_to),
            });
            return;
        }
        let id = self.alloc_id();
        self.player_mut(seat).hand.push(ReserveCard::new(id, card));
        let at = self.player(seat).hand.len() - 1;
        self.trace_enter(
            seat,
            ReserveZone::Hand,
            at,
            EnterSource::Generated { card },
            &[id],
            known_to,
        );
        self.record(|| ViewEvent::AddedToHand {
            seat,
            card: Latent::new(card, known_to),
        });
        ctx.push_added(id, known_to);
    }

    /// `original` のコピー（手札での変化を持ち、同一性は新しい）を持ち主の手札に加え、`ctx` に記録する。
    /// 手札が埋まっていれば手札に加わらず墓場を増やす [rule:zones.hand-limit]。
    /// `from` はコピー元の集まり（デッキからのコピーは、呼んだ側が `EnterHandFromDeck` を当ててから渡す）。
    pub(super) fn add_copy(
        &mut self,
        db: &CardDb,
        ctx: &mut Ctx,
        from: Selector,
        original: ReserveCard,
    ) {
        let seat = ctx.controller;
        let source = original.id;
        self.player_mut(seat).cards_created += 1;
        if self.player(seat).hand.len() >= MAX_HAND {
            // あふれたコピーは手札に加わらず、墓場を増やす [rule:zones.hand-limit]。
            self.player_mut(seat).send_to_cemetery();
            ctx.overflow_cost += i32::from(original.cost(db.get(original.card)));
            self.record(|| ViewEvent::Burned {
                seat,
                card: Latent::new(original.card, SeatSet::of(seat)),
            });
            return;
        }
        let id = self.alloc_id();
        self.player_mut(seat)
            .hand
            .push(ReserveCard { id, ..original });
        // コピーはコピーした側だけが知る（相手には見えない）。コピー元の個体を知るのは、自分のカードをコピーしたときだけ [rule:copy.source-hidden]。
        let at = self.player(seat).hand.len() - 1;
        let source_known_to = match &from {
            Selector::Zone { seat: owner, .. } if *owner == seat => SeatSet::of(seat),
            _ => SeatSet::NONE,
        };
        self.trace_enter(
            seat,
            ReserveZone::Hand,
            at,
            EnterSource::CopyOf {
                from,
                of: Latent::new(vec![source], source_known_to),
            },
            &[id],
            SeatSet::of(seat),
        );
        self.record(|| ViewEvent::AddedToHand {
            seat,
            card: Latent::new(original.card, SeatSet::of(seat)),
        });
        ctx.push_added(id, SeatSet::of(seat));
    }

    /// `ctx.controller` のデッキから取ったばかりのカードを手札に動かし（あふれれば手札に加わらず墓場を増やす）、`ctx` に記録する（`Target::Added`、`Value::AddedCost`）。
    pub(super) fn draw_into(
        &mut self,
        db: &CardDb,
        ctx: &mut Ctx,
        card: ReserveCard,
        filter: Option<&CardFilter>,
    ) {
        let seat = ctx.controller;
        // 手札が埋まっていて燃えるときのための、デッキでのコスト。
        let cost = deck_card_cost(&card, db.get(card.card));
        if let Some(id) = self.deck_to_hand(db, seat, card, filter) {
            self.queue_drawn_triggers(db, seat, id);
            ctx.push_added(id, SeatSet::of(seat));
        } else {
            ctx.overflow_cost += i32::from(cost);
        }
    }

    /// 適合する手札のカードをデッキの集まりに加える。
    /// カードは手札で受けた変化すべて [rule:hand-to-deck.keeps] と `InstanceId` を保つので、もう処理待ちにある【スペルブースト時】がそこでも見つけられる。
    pub(super) fn hand_to_deck(&mut self, seat: Seat, pick: impl Fn(&ReserveCard) -> bool) {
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
            self.trace_enter(
                seat,
                ReserveZone::Deck,
                at,
                EnterSource::Moved {
                    from: ReserveZone::Hand,
                },
                &ids,
                SeatSet::of(seat),
            );
            self.record(|| ViewEvent::HandReduced {
                seat,
                count: ids.len(),
            });
        }
    }

    /// 適合する手札のカードを左から墓場に動かし、その「これが捨てられたとき」を処理待ちに積む [rule:discard.left-order] [rule:resolve.queue-order]。
    /// `known_to` はどのカードを捨てたかを知る席。捨てたことと枚数は、墓場と手札の数で両者に見える。
    pub(super) fn discard(
        &mut self,
        db: &CardDb,
        ctx: &mut Ctx,
        pick: impl Fn(&ReserveCard) -> bool,
        known_to: SeatSet,
    ) {
        let seat = ctx.controller;
        let hand = core::mem::take(&mut self.player_mut(seat).hand);
        let (gone, kept): (Vec<ReserveCard>, Vec<ReserveCard>) =
            hand.into_iter().partition(|h| pick(h));
        self.player_mut(seat).hand = kept;
        let ids: Vec<(InstanceId, CardId)> = gone.iter().map(|h| (h.id, h.card)).collect();
        if !ids.is_empty() {
            // どの個体かも、どのカードかも `known_to` だけが知る（手札の消滅と同じ扱い）。
            self.trace_leave(
                seat,
                LeaveTo::Cemetery,
                ReserveZone::Hand,
                &ids,
                known_to,
                known_to,
            );
        }
        for h in gone {
            let cost = h.cost(db.get(h.card));
            self.player_mut(seat).send_to_cemetery();
            self.record(|| ViewEvent::Discarded {
                seat,
                card: Latent::new(h.card, known_to),
            });
            ctx.discarded.push((h.card, cost));
            let mut event = WatchEvent::with_actor(Event::Discarded, seat, h.id);
            event.card = Some(h.card);
            event.kind = Some(db.get(h.card).kind);
            event.tribes = db.get(h.card).tribes;
            for (ai, ability) in db.get(h.card).card_abilities() {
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
                            card: h.card,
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
        use crate::card::{CardDb, CardDef, CardId, CardKind, Class, Keywords};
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
            game.enter_board(&db, Seat::First, &card);
        }
        assert_eq!(game.player(Seat::First).board.len(), MAX_BOARD);
        let hand = game.player(Seat::First).hand[0].clone();
        game.enter_board_played(
            &db,
            Seat::First,
            hand,
            super::PlayEntry {
                hand: vec![],
                modes_played: false,
                enhanced: false,
                loot: false,
                cost_changed_follower: false,
            },
        );
    }
}
