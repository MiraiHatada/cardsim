//! ターンの流れ、行動の合法性、戦闘を定義する。
//! ルールは `[rule:…]` の名前で引く。

use alloc::vec;
use alloc::vec::Vec;

use crate::action::{Action, ActionError, Target};
use crate::card::{CardDb, CardId, CardKind, Keywords};
use crate::effect::{
    CardFilter, ChoiceFilter, Event, Rewrite, Trigger, TurnSide, WatchCommon, WatchEvent,
};
use crate::enact::{Enactment, Ledger};
use crate::moments::AttackTarget;
use crate::occurrence::{EnterSpec, Occurrence};
use crate::state::{
    Activation, DirectSummonKind, Evolution, Game, InstanceId, MAX_BOARD, MAX_HAND, MAX_PP,
    OPENING_HAND, Outcome, Phase, Pick, QueueItem, ReserveCard, ReserveMutation, ReserveZone, Seat,
    Unit,
};
use crate::trace::{EntryView, PublicPlay, SeatSet};

/// 進化が解禁される席ごとの自分のターン数 [rule:evolve.unlock]。
pub const EVOLVE_TURN: [u32; 2] = [5, 4];
/// 超進化が解禁される席ごとの自分のターン数 [rule:evolve.super-unlock]。
pub const SUPER_EVOLVE_TURN: [u32; 2] = [7, 6];
const EXTRA_PP_REFRESH_TURN: u32 = 6;

impl Game {
    pub fn legal_actions(&self, db: &CardDb) -> Vec<Action> {
        match self.phase {
            Phase::Over(_) => Vec::new(),
            Phase::Mulligan(seat) => {
                let n = self.player(seat).hand.len();
                // `swap` のビットで表せるのは `OPENING_HAND` 枚まで。
                // `action.rs` のコンパイル時の assert が、この枚数と行動の番号の範囲を合わせてある。
                debug_assert!(
                    n <= OPENING_HAND,
                    "the mulligan hand holds {n} cards, more than OPENING_HAND"
                );
                (0..1u16 << n)
                    .map(|m| Action::Mulligan { swap: m as u8 })
                    .collect()
            }
            Phase::Main(seat) => self.main_actions(db, seat),
            Phase::Choosing(seat) => {
                let mut out: Vec<Action> = self
                    .current_candidates(db, seat)
                    .into_iter()
                    .map(Action::Choose)
                    .collect();
                if self.can_end_materials() {
                    out.push(Action::Choose(Pick::Done));
                }
                out
            }
        }
    }

    /// 【融合】の素材は1枚以上選べば選び終えてよい。
    fn can_end_materials(&self) -> bool {
        self.pending.as_ref().is_some_and(|p| {
            p.slots.iter().find(|s| !s.is_full()).is_some_and(|s| {
                matches!(s.filter, ChoiceFilter::FusionMaterial(_)) && !s.picked.is_empty()
            })
        })
    }

    /// 手札のカードの【融合】の素材を選ぶフィルター（無ければ None）。
    fn fusion_filter(db: &CardDb, card: CardId) -> Option<ChoiceFilter> {
        db.get(card)
            .abilities(Trigger::Fused)
            .flat_map(|a| &a.choices)
            .map(|c| c.filter)
            .find(|f| matches!(f, ChoiceFilter::FusionMaterial(_)))
    }

    fn main_actions(&self, db: &CardDb, seat: Seat) -> Vec<Action> {
        let me = self.player(seat);
        let mut out = Vec::new();

        let budget = me.available_pp();
        for (i, hand_card) in me.hand.iter().enumerate() {
            let def = db.get(hand_card.card);
            let ok = match self.played_form(db, seat, hand_card) {
                Some(form) => {
                    let fits = db.get(form).kind == CardKind::Spell || me.board.len() < MAX_BOARD;
                    fits && self.spell_targets_ok(db, seat, hand_card, form)
                }
                None => {
                    let fits = def.kind == CardKind::Spell || me.board.len() < MAX_BOARD;
                    hand_card.cost(def) <= budget
                        && fits
                        && self.spell_targets_ok(db, seat, hand_card, hand_card.card)
                }
            };
            if !def.rewrites.contains(&Rewrite::Unplayable) && ok {
                out.push(Action::Play { hand: i });
            }
        }

        // 【融合】：カードごとに1ターンに1回でき、PPを払わない。手札に素材が1枚以上あれば合法 [rule:fusion.in-hand-once]。
        for (i, hand_card) in me.hand.iter().enumerate() {
            let Some(filter) = Self::fusion_filter(db, hand_card.card) else {
                continue;
            };
            if hand_card.state.fused_turn != self.turn
                && !self
                    .candidates(db, seat, filter, &[hand_card.id], false, &[])
                    .is_empty()
            {
                out.push(Action::Fuse { hand: i });
            }
        }

        out.extend(self.attack_actions(seat));

        let s = seat.index();
        if !me.evolved_this_turn {
            for (i, unit) in me.board.iter().enumerate() {
                if !unit.is_follower() || unit.evolution != Evolution::None {
                    continue;
                }
                if me.ep > 0 && me.turns_taken >= EVOLVE_TURN[s] {
                    out.push(Action::Evolve { unit: i });
                }
                if me.sep > 0 && me.turns_taken >= SUPER_EVOLVE_TURN[s] {
                    out.push(Action::SuperEvolve { unit: i });
                }
            }
        }

        for (i, unit) in me.board.iter().enumerate() {
            if self.can_engage(db, seat, unit) {
                out.push(Action::Engage { unit: i });
            }
        }

        // 解除は「まだ有効化していない」と同じなので、`Agent` の合法手には入れない [rule:extra-pp.disarm]（画面では取り消しとして扱う）。
        if me.extra_pp && !me.extra_pp_armed {
            out.push(Action::ArmExtraPp);
        }
        out.push(Action::EndTurn);
        out
    }

    /// 対象を選ぶスペルはすべての対象が選べなければならない [rule:choose.not-enough]。
    /// 捨てる手札も選べなければならない [rule:discard.spell-needs-choice]。
    /// 手札を複数枚選ぶ形は指定の枚数に届かなければならない [rule:discard.spell-needs-choice] [rule:hand-to-deck.choose]。
    /// スペル自身はプレイすると手札を離れるので、候補にはならない。`card` は `hand_card` をプレイする形（`alt_forms` の要素か `hand_card.card`）。
    fn spell_targets_ok(
        &self,
        db: &CardDb,
        seat: Seat,
        hand_card: &ReserveCard,
        card: CardId,
    ) -> bool {
        let def = db.get(card);
        if def.kind != CardKind::Spell {
            // ファンファーレは選べる手札が無くても出せ、選べる分だけ選んで働く [rule:discard.fanfare-noop] [rule:hand-to-deck.choose]。
            return true;
        }
        let enhance = self.enhance_level(db, seat, hand_card);
        let ctx = self.eval_ctx(seat, enhance, false);
        def.abilities(Trigger::Spell)
            .flat_map(|a| &a.choices)
            .all(|spec| {
                let need = self.eval_value(db, &spec.count, &ctx).max(0) as usize;
                self.candidates(db, seat, spec.filter, &[hand_card.id], false, &[])
                    .len()
                    >= need
            })
    }

    /// 【アクセラレート】／【結晶】：残りのPPがカードのコストより少ないとき、残りのPP以下で最大のコストの形でプレイする [rule:accelerate.auto] [rule:crystal.auto]。
    /// None = `hand_card.card` としてプレイする（かプレイできない）。形のコストはカードのコストの変化で変わらない [rule:accelerate.cost]。
    pub fn played_form(&self, db: &CardDb, seat: Seat, hand_card: &ReserveCard) -> Option<CardId> {
        let def = db.get(hand_card.card);
        let budget = self.player(seat).available_pp();
        if hand_card.cost(def) <= budget {
            return None;
        }
        def.alt_forms
            .iter()
            .copied()
            .filter(|&f| db.get(f).cost <= budget)
            .max_by_key(|&f| db.get(f).cost)
    }

    /// 【アクト】：1ターンに1回、コストの分のPPがあれば [rule:amulet.act]。スペルと違い、対象が無くても止まらない。
    /// ファンファーレと同じく、選ぶものはある時だけ取る [rule:amulet.act-choose-empty]。
    fn can_engage(&self, db: &CardDb, seat: Seat, unit: &Unit) -> bool {
        let Some(cost) = db.get(unit.card).engage_cost() else {
            return false;
        };
        !unit.engage_used
            && !unit.is_dead()
            && !unit.lost_all_abilities(db)
            && cost <= self.player(seat).available_pp()
    }

    fn attack_actions(&self, seat: Seat) -> Vec<Action> {
        let me = self.player(seat);
        let opp = self.player(seat.other());
        // 潜伏と威圧のフォロワーは攻撃されず、自身の守護も無効 [rule:keyword.ward-priority]。
        let attackable: Vec<usize> = opp
            .board
            .iter()
            .enumerate()
            .filter(|(_, u)| {
                u.is_follower()
                    && !u.keywords.contains(Keywords::AMBUSH)
                    && !u.keywords.contains(Keywords::INTIMIDATE)
            })
            .map(|(i, _)| i)
            .collect();
        let wards: Vec<usize> = attackable
            .iter()
            .copied()
            .filter(|&i| opp.board[i].keywords.contains(Keywords::WARD))
            .collect();

        let mut out = Vec::new();
        for (a, unit) in me.board.iter().enumerate() {
            let (vs_follower, vs_leader) = self.attack_rights(unit);
            if !wards.is_empty() && !unit.keywords.contains(Keywords::IGNORE_WARD) {
                if vs_follower {
                    out.extend(wards.iter().map(|&d| Action::Attack {
                        attacker: a,
                        target: Target::Follower(d),
                    }));
                }
                continue;
            }
            if vs_leader {
                out.push(Action::Attack {
                    attacker: a,
                    target: Target::Leader,
                });
            }
            if vs_follower {
                out.extend(attackable.iter().map(|&d| Action::Attack {
                    attacker: a,
                    target: Target::Follower(d),
                }));
            }
        }
        out
    }

    /// ターンプレイヤーのユニットの状態タプル `(フォロワーを攻撃できる, リーダーを攻撃できる)`。
    /// 場に出たターンでも、進化・超進化したフォロワーはフォロワーを攻撃できる。
    /// この攻撃権は【突進】のキーワードではない [rule:evolve.bonus] [rule:evolve.super-bonus] [rule:evolve.attack-kept]。
    fn attack_rights(&self, unit: &Unit) -> (bool, bool) {
        if !unit.is_follower()
            || unit.out_of_attacks()
            || unit.keywords.contains(Keywords::CANNOT_ATTACK)
        {
            return (false, false);
        }
        if unit.entered_turn != self.turn || unit.keywords.contains(Keywords::STORM) {
            return (true, true);
        }
        (
            unit.keywords.contains(Keywords::RUSH) || unit.evolution != Evolution::None,
            false,
        )
    }

    pub fn step(&mut self, db: &CardDb, action: Action) -> Result<(), ActionError> {
        // 与えた値で流すときは、指し手を試してから盤面を差し替える。
        // 値が尽きた・候補に無い・余ったならその指し手は失敗し、盤面は変えない。
        if self.given.is_given() {
            // 経過の記録は複製で写らない。
            // 試す盤面へ移し、成否によらず戻す（`step_recording` は失敗なら `Err` を返すので、途中の経過は捨てられる）。
            let moments = core::mem::take(&mut self.moments);
            let mut trial = self.clone();
            trial.moments = moments;
            let result = trial.step_inner(db, action);
            let moments = core::mem::take(&mut trial.moments);
            if result.is_err() {
                self.moments = moments;
                return result;
            }
            if let Err(error) = trial.given.outcome() {
                self.moments = moments;
                return Err(error);
            }
            *self = trial;
            self.moments = moments;
            Ok(())
        } else {
            self.step_inner(db, action)
        }
    }

    fn step_inner(&mut self, db: &CardDb, action: Action) -> Result<(), ActionError> {
        if !self.legal_actions(db).contains(&action) {
            return Err(ActionError::Illegal);
        }
        match (self.phase, action) {
            (Phase::Mulligan(seat), Action::Mulligan { swap }) => self.mulligan(db, seat, swap),
            (Phase::Main(seat), Action::Play { hand }) => self.play(db, seat, hand),
            (Phase::Main(seat), Action::Attack { attacker, target }) => {
                self.attack(db, seat, attacker, target);
            }
            (Phase::Main(seat), Action::Evolve { unit }) => {
                self.begin_evolve(db, seat, unit, false);
            }
            (Phase::Main(seat), Action::SuperEvolve { unit }) => {
                self.begin_evolve(db, seat, unit, true);
            }
            (Phase::Main(seat), Action::Engage { unit }) => self.engage(db, seat, unit),
            (Phase::Main(seat), Action::Fuse { hand }) => {
                let card = self.player(seat).hand[hand].id;
                let enactment = self.enact_fuse(seat, card);
                self.begin_activation(
                    db,
                    seat,
                    Activation::Fuse { card },
                    Trigger::Fused,
                    enactment,
                );
            }
            (Phase::Main(seat), Action::ArmExtraPp) => {
                let _ = self.enact_arm_extra_pp(seat);
            }
            (Phase::Choosing(seat), Action::Choose(pick)) => self.choose(db, seat, pick),
            (Phase::Main(seat), Action::EndTurn) => self.end_turn(db, seat),
            _ => unreachable!("legal_actions only yields actions matching the phase"),
        }
        self.check_leaders();
        // 個体のIDの一意性。テストが手で作った盤面も毎手確かめる。
        debug_assert_eq!(self.check_instance_ids(), Ok(()));
        // 手で組み立てた盤面も含め、攻撃力とキーワードの写しが正と一致することを確かめる。
        debug_assert_eq!(self.check_timed_parts(), None);
        Ok(())
    }

    fn mulligan(&mut self, db: &CardDb, seat: Seat, swap: u8) {
        let mut returned = Vec::new();
        for i in 0..self.player(seat).hand.len() {
            if swap & (1 << i) == 0 {
                continue;
            }
            // 引き直すカードは、戻すカードを山札に入れる前に選ぶ（戻したカードは候補に入らない）。
            let card = self
                .take_deck_card_any(seat)
                .expect("deck has cards after the opening draw");
            let mut fresh = card;
            fresh.apply_mutation(db, ReserveZone::Deck, &ReserveMutation::EnterHandFromDeck);
            let old = core::mem::replace(&mut self.player_mut(seat).hand[i], fresh);
            // 戻したカードはデッキで同一性を保つ。
            returned.push(old);
        }
        // 手札の位置 `i` に入れたカードとして積む。その位置にあったカードはデッキへ戻る。
        let swaps: Vec<(usize, InstanceId)> = (0..self.player(seat).hand.len())
            .filter(|&i| swap & (1 << i) != 0)
            .map(|i| (i, self.player(seat).hand[i].id))
            .collect();
        for (i, id) in swaps {
            self.commit(Occurrence::EnterReserve {
                seat,
                zone: ReserveZone::Hand,
                at: i,
                source: EnterSpec::Drawn { filter: None },
                ids: &[id],
                known_to: SeatSet::of(seat),
            });
        }
        // 戻したカードは山札の集まりに加えるだけ。山札は順の無い集まりなので、混ぜる操作は無い。
        self.player_mut(seat).deck.extend(returned);

        match seat {
            Seat::First => self.phase = Phase::Mulligan(Seat::Second),
            Seat::Second => self.start_turn(db, Seat::First),
        }
    }

    fn start_turn(&mut self, db: &CardDb, seat: Seat) {
        self.turn += 1;
        self.phase = Phase::Main(seat);
        // 【コンボ】はこのターンの間のプレイだけを数える [rule:combo.count]。
        for p in &mut self.players {
            p.combo = 0;
        }
        let p = self.player_mut(seat);
        p.turns_taken += 1;
        p.max_pp = (p.max_pp + 1).min(MAX_PP);
        p.pp = p.max_pp;
        if seat == Seat::Second && p.turns_taken == EXTRA_PP_REFRESH_TURN {
            p.extra_pp = true;
        }
        for unit in &mut self.player_mut(seat).board {
            unit.attacks = 0;
            unit.engage_used = false;
            unit.once_used = false;
        }
        // 値の行をどのターンの下に置くかを記録で分けられるようにする。
        // このターンに破壊された自分のフォロワーの記録も、ターンの切り替わりで消す（(card:90034120) の元の攻撃力と体力の合計）。
        // そのターンにアクトしたアミュレットだけを数える [rule:amulet.act-this-turn]。
        // 自分のフォロワーがこのターンにまだ攻撃していないという条件：そのプレイヤーのターンが来たら数え直す。
        // 資源と攻撃の回数を作り直したところで「ターンが始まった」を写す。
        // カウントダウン・ターン開始時の能力・ドローは、それぞれの出来事としてこの後に続く。
        self.commit(Occurrence::TurnStarted { seat });
        // ターン開始時点の場とリーダーエリアを参照し、能力とカウントダウンをまとめて積む [rule:turn-start.order]。
        // クレストの能力で場に出たカードは、このターン開始時の能力の誘発やカウントダウンの対象にならない。
        let board: Vec<(InstanceId, CardId)> = self
            .player(seat)
            .board
            .iter()
            .filter(|u| !u.is_dead())
            .map(|u| (u.id, u.card))
            .collect();
        let unit_ids: Vec<InstanceId> = self.player(seat).board.iter().map(|u| u.id).collect();
        let crests: Vec<(InstanceId, CardId)> = self
            .player_mut(seat)
            .leader_area
            .crests
            .iter_mut()
            .map(|c| {
                c.once_used = false;
                (c.id, c.card)
            })
            .collect();
        // 1：クレストの「自分のターン開始時」。付与された順 [rule:turn-start.crests-first] [rule:crest.turn-order]。
        // 0になったターンにも働く [rule:crest.countdown]。
        for &(id, card) in &crests {
            let mut event = WatchEvent::without_actor(Event::TurnStart(TurnSide::Own), seat);
            event.turn = Some(seat);
            event.set_card(db, card);
            self.queue_triggers(db, seat, id, card, &event, false);
        }
        // 2：クレストのカウントダウン。能力の後に進み、0になったクレストは失われる [rule:crest.countdown]。
        for &(id, card) in &crests {
            self.queue
                .push_back(QueueItem::CrestCountdown(seat, id, card));
        }
        // 3：アミュレットのカウントダウン。0になったアミュレットは破壊される [rule:amulet.countdown]。
        for id in unit_ids {
            self.queue.push_back(QueueItem::UnitCountdown(seat, id));
        }
        // 4：場のカードの「自分のターン開始時」。古い順 [rule:turn-start.order]。
        for (id, card) in board {
            let mut event = WatchEvent::without_actor(Event::TurnStart(TurnSide::Own), seat);
            event.turn = Some(seat);
            event.set_card(db, card);
            if let Some((s, i)) = self.find_unit(id) {
                let u = &self.player(s).board[i];
                event.set_unit_state(
                    u.tribes,
                    u.keywords,
                    u.evolution == crate::state::Evolution::SuperEvolved,
                );
            }
            self.queue_triggers(db, seat, id, card, &event, false);
        }
        // 5：【直接召喚】。場のカードの能力の後、割れたアミュレットの【ラストワード】より前 [rule:turn-start.direct-summon]。
        self.queue
            .push_back(QueueItem::DirectSummon(seat, DirectSummonKind::TurnStart));
        self.collect_deaths(db);
        self.drain_queue(db);
        if self.is_over() {
            return;
        }
        // 両方のプレイヤーが毎ターン引く。先攻の1ターン目も [rule:turn.first-draw]。
        if let Some((_, drawn)) = self.draw(db, seat) {
            self.queue_drawn_triggers(db, drawn);
            self.drain_queue(db);
        }
    }

    fn end_turn(&mut self, db: &CardDb, seat: Seat) {
        let enactment = self.enact_end_turn(seat);
        let turn_common = self
            .commit_enactment(db, &enactment)
            .expect("ending the turn commits an occurrence");
        // [rule:turn-end.order]：クレストを付与された順に、次に場のカードを古い順に処理する。
        // どれが働くかは両方のプレイヤーについて、ターン終了を押したこの瞬間に決める [rule:turn-end.settled]。
        // 自分の段 → デッキの【直接召喚】→ 相手の段（クレスト → 場）を続けて積み、一度に処理する。
        // 同じ契機の段：手札の「自分のターン終了時」を、自分のクレストと場のカードより先に積む [rule:in-hand.turn-end] [rule:resolve.same-trigger-order]。
        self.queue_own_turn_end_stage(db, seat, turn_common);
        // デッキで働く自分のターン終了時：場のカードの能力の後、それが破壊したカードのラストワードの前（《カードQ&A:10903210》）。
        // ターン終了ボタンを押した時点で条件を判定し、解決時には判定し直さない [rule:turn-end.settled]。
        let candidates = self.turn_end_direct_summon_candidates(db, seat);
        self.queue
            .push_back(QueueItem::TurnEndDirectSummon(seat, candidates));
        // 「相手のターン終了時」の能力は、相手のクレストを付与された順に積み、次に相手の場のカードを古い順に積む [rule:turn-end.enemy-crests]。
        self.queue_opponent_turn_end_stage(db, seat.other(), turn_common);
        self.drain_queue(db);
        if self.is_over() {
            return;
        }
        // 「ターン終了まで」はターン終了時の処理がすべて終わった後に切れる [rule:stats.until-turn-end]。
        self.expire_until_end_of_turn(db, seat);
        // 使わなかった有効化はここで解除する。権利は残る [rule:extra-pp.commit]。
        self.player_mut(seat).extra_pp_armed = false;
        self.start_turn(db, seat.other());
    }

    /// デッキが0枚のときのドローを処理する。死神のカードを引けば負け、勝利のカードを引けば勝ち [rule:zones.deck-out]。
    /// 引く値（死神のカードか勝利のカードか）を1つ出してから決着する。
    pub(crate) fn deck_out(&mut self, seat: Seat) {
        let bottom = self.player(seat).deck_bottom;
        let value = crate::random::RandomValue::DeckOut { seat, bottom };
        let _ = self.random_constrained(seat, &[value]);
        let winner = if bottom == crate::state::DeckBottom::Victory {
            seat
        } else {
            seat.other()
        };
        self.phase = Phase::Over(Outcome::Win(winner));
    }

    /// 1枚引く。手札に入ればそのカードの同一性IDを返す。
    /// 山札は順の無い集まりなので、中から乱数で1枚選ぶ [fact:deck.draw-random]。
    pub(crate) fn draw(&mut self, db: &CardDb, seat: Seat) -> Option<(InstanceId, WatchCommon)> {
        let Some(card) = self.take_deck_card_any(seat) else {
            self.deck_out(seat);
            return None;
        };
        self.deck_to_hand(db, seat, card, None)
    }

    /// デッキから取ったカードを手札に加える。デッキでの半減と補正によるコスト差を永続の分に移し、期限つきの分は保つ。
    /// 手札とデッキの間を移る個体は同一性を保つ [rule:hand-to-deck.keeps]。
    ///
    /// 手札が上限なら燃える。燃えたカードはデッキから墓場へ行くので、`Leave` として積む。
    /// 返すのは入った個体と、記録のまとまり。
    pub(crate) fn deck_to_hand(
        &mut self,
        db: &CardDb,
        seat: Seat,
        mut card: ReserveCard,
        filter: Option<&CardFilter>,
    ) -> Option<(InstanceId, WatchCommon)> {
        if self.player(seat).hand.len() >= MAX_HAND {
            // あふれたカードは手札に加わらず、墓場を増やす [rule:zones.hand-limit]。
            let card_id = card.card;
            let id = card.id;
            self.player_mut(seat).send_to_cemetery();
            self.commit(Occurrence::Burned {
                seat,
                card: card_id,
                known_to: SeatSet::of(seat),
                from_deck: Some(id),
            });
            return None;
        }
        let id = card.id;
        let card_id = card.card;
        card.apply_mutation(db, ReserveZone::Deck, &ReserveMutation::EnterHandFromDeck);
        let cost = card.cost(db.get(card_id));
        let keywords = db.get(card_id).marks() | card.state.keywords;
        self.player_mut(seat).hand.push(card);
        let at = self.player(seat).hand.len() - 1;
        let def = db.get(card_id);
        let occurrence = Occurrence::Drawn {
            seat,
            id,
            at,
            card: card_id,
            kind: def.kind,
            class: def.class,
            tribes: def.tribes,
            cost,
            keywords,
            filter,
        };
        let common = WatchCommon::from_occurrence(&occurrence);
        self.commit(occurrence);
        Some((id, common))
    }

    /// 使えるPPで届く最大の【エンハンス】のしきい値（0 = 無し）。
    pub(crate) fn enhance_level(&self, db: &CardDb, seat: Seat, hand_card: &ReserveCard) -> u8 {
        let avail = self.player(seat).available_pp();
        let def = db.get(hand_card.card);
        // 自分のフォロワーでは【エンハンス】が働かない：ふつうのコストを払ってプレイする。
        if def.kind == CardKind::Follower && self.follower_fanfare_suppressed(db, seat) {
            return 0;
        }
        def.enhance
            .iter()
            .copied()
            .filter(|&n| n <= avail)
            .max()
            .unwrap_or(0)
    }

    /// `amount` を払う。有効化したエクストラPPの権利は、PPが足りないときだけ使う [rule:extra-pp.commit]。
    pub(crate) fn pay(&mut self, seat: Seat, amount: u8) {
        let p = self.player_mut(seat);
        if p.pp >= amount {
            p.pp -= amount;
        } else {
            debug_assert!(p.extra_pp && p.extra_pp_armed && p.pp + 1 >= amount);
            p.extra_pp = false;
            p.extra_pp_armed = false;
            p.pp = p.pp + 1 - amount;
        }
    }

    /// プレイの成立を仮の盤面に当てる。手札を離れ、PPを払い、【コンボ】を1増やす。
    fn enact_play(&mut self, db: &CardDb, seat: Seat, hand: usize) -> Enactment {
        let before = Ledger::capture(self, seat, None);
        let played_as = self.played_form(db, seat, &self.player(seat).hand[hand]);
        let p = self.player_mut(seat);
        let hand_card = p.hand.remove(hand);
        // プレイしているカードは自分自身を数える [rule:combo.count]。
        p.combo = p.combo.saturating_add(1);
        let def = db.get(hand_card.card);
        // プレイした形の元のコストで数える（《カードQ&A:10904110》）。
        let original_cost = played_as.map_or(def.cost, |form| db.get(form).cost);
        let (enhance, kind, paid) = match played_as {
            Some(form) => {
                let form = db.get(form);
                self.pay(seat, form.cost);
                (0, form.kind, form.cost)
            }
            None => {
                let enhance = self.enhance_level(db, seat, &hand_card);
                let paid = if enhance > 0 {
                    enhance
                } else {
                    hand_card.cost(def)
                };
                self.pay(seat, paid);
                (enhance, def.kind, paid)
            }
        };
        // 払ったPPと、場に出るユニットの画面に出る値は観測者に見える。
        let entry = matches!(kind, CardKind::Follower | CardKind::Amulet)
            .then(|| EntryView::of_play(db, &hand_card, played_as));
        Enactment::Play {
            before,
            seat,
            id: hand_card.id,
            card: hand_card.card,
            played: PublicPlay {
                paid,
                enhance,
                played_as,
                entry,
            },
            original_cost,
        }
    }

    fn play(&mut self, db: &CardDb, seat: Seat, hand: usize) {
        let hand_card = self.player(seat).hand[hand].clone();
        let enactment = self.enact_play(db, seat, hand);
        let Enactment::Play { played, .. } = &enactment else {
            unreachable!("play returns a play enactment");
        };
        let (enhance, played_as) = (played.enhance, played.played_as);
        let trigger = match db.get(played_as.unwrap_or(hand_card.card)).kind {
            CardKind::Spell => Trigger::Spell,
            CardKind::Follower | CardKind::Amulet => Trigger::Fanfare,
            CardKind::Crest => unreachable!("crests are never in a hand"),
        };
        let activation = Activation::Play {
            card: hand_card,
            enhance,
            played_as,
        };
        self.begin_activation(db, seat, activation, trigger, enactment);
    }

    /// 仮の盤面でPPを払い、アクト済みにする。成立の記録には宣言時点のタイプを残す。
    fn enact_engage(&mut self, seat: Seat, unit: usize, id: InstanceId, cost: u8) -> Enactment {
        let before = Ledger::capture(self, seat, Some(id));
        let (card, tribes) = {
            let u = &self.player(seat).board[unit];
            (u.card, u.tribes)
        };
        self.player_mut(seat).board[unit].engage_used = true;
        self.pay(seat, cost);
        Enactment::Engage {
            before,
            seat,
            unit: id,
            card,
            tribes,
        }
    }

    fn engage(&mut self, db: &CardDb, seat: Seat, unit: usize) {
        let u = &self.player(seat).board[unit];
        let (id, cost) = (u.id, db.get(u.card).engage_cost().expect("legal engage"));
        let enactment = self.enact_engage(seat, unit, id, cost);
        self.begin_activation(
            db,
            seat,
            Activation::Engage { unit: id },
            Trigger::Engage(cost),
            enactment,
        );
    }

    /// 融合の成立を始める。素材は最後の選択で決まるので、確定の時に完成する。
    fn enact_fuse(&self, seat: Seat, target: InstanceId) -> Enactment {
        Enactment::Fuse {
            before: Ledger::capture(self, seat, None),
            seat,
            target,
            materials: Vec::new(),
        }
    }

    /// 進化の成立を仮の盤面に当てる。EP・SEPを払い、このターンに進化したことを立てる。
    fn enact_evolve(&mut self, seat: Seat, unit: InstanceId, super_evolve: bool) -> Enactment {
        let before = Ledger::capture(self, seat, Some(unit));
        let p = self.player_mut(seat);
        if super_evolve {
            p.sep -= 1;
        } else {
            p.ep -= 1;
        }
        self.evolve_unit(unit, super_evolve, true);
        Enactment::Evolve {
            before,
            seat,
            unit,
            super_evolve,
            manual: true,
        }
    }

    fn begin_evolve(&mut self, db: &CardDb, seat: Seat, unit: usize, super_evolve: bool) {
        let id = self.player(seat).board[unit].id;
        let enactment = self.enact_evolve(seat, id, super_evolve);
        self.begin_activation(
            db,
            seat,
            Activation::Evolve {
                unit: id,
                super_evolve,
            },
            Trigger::Evolve,
            enactment,
        );
    }

    /// 進化によるステータスと状態の変化。能力は働かせない。攻撃権は `unit.evolution` から決まるので、キーワードは足さない [rule:evolve.attack-kept]。
    fn evolve_unit(&mut self, id: InstanceId, super_evolve: bool, manual: bool) -> Option<Seat> {
        let (seat, i) = self.find_unit(id)?;
        let p = self.player_mut(seat);
        let u = &mut p.board[i];
        let bonus = if super_evolve { 3 } else { 2 };
        u.add_atk(bonus);
        u.life += bonus;
        u.max_life += bonus;
        u.evolution = if super_evolve {
            Evolution::SuperEvolved
        } else {
            Evolution::Evolved
        };
        if manual {
            p.evolved_this_turn = true;
        }
        Some(seat)
    }

    /// 効果による進化。手札の進化回数もこの場で変え、記録を積む。
    pub(crate) fn apply_evolution(
        &mut self,
        db: &CardDb,
        id: InstanceId,
        super_evolve: bool,
        manual: bool,
    ) -> Option<WatchCommon> {
        let seat = self.evolve_unit(id, super_evolve, manual)?;
        let hand_mutated = self.apply_reserve_mutation_zone(
            db,
            seat,
            ReserveZone::Hand,
            &CardFilter::ANY,
            &ReserveMutation::AddEvolutions(1),
        );
        let (card, kind, class, tribes, keywords, _) = self.unit_watch_facts(db, id);
        let occurrence = Occurrence::Evolved {
            seat,
            unit: id,
            super_evolve,
            card,
            kind,
            class,
            tribes,
            keywords,
            hand_mutated: &hand_mutated,
        };
        let common = WatchCommon::from_occurrence(&occurrence);
        self.commit(occurrence);
        Some(common)
    }

    /// 場のユニットのカウントダウンを `delta` だけ変え、0なら破壊の印を付ける。死亡を集めるのは呼び出し側。
    pub(crate) fn add_unit_countdown(&mut self, id: InstanceId, delta: i32) {
        let Some(u) = self.unit_mut(id) else {
            return;
        };
        let Some(c) = u.countdown else {
            return;
        };
        let c = (i32::from(c) + delta).clamp(0, i32::from(u8::MAX)) as u8;
        u.countdown = Some(c);
        if c == 0 {
            u.destroyed = true;
        }
        self.commit(Occurrence::CountdownChanged { unit: id });
    }

    fn attack(&mut self, db: &CardDb, seat: Seat, attacker: usize, target: Target) {
        let opp = seat.other();
        let att_id = self.player(seat).board[attacker].id;
        let def_id = match target {
            Target::Leader => None,
            Target::Follower(d) => Some(self.player(opp).board[d].id),
        };
        let enactment = self.enact_attack(seat, attacker, att_id, def_id);
        // 自分のフォロワーがこのターンにまだ攻撃していないという条件は、攻撃宣言で満たされなくなる（破壊されても戻らない） [rule:combat.rest]。
        let attack_common = self
            .commit_enactment(db, &enactment)
            .expect("an attack commits an occurrence");

        // 【攻撃時】は戦闘の前に解決する。攻撃した側か対象が死んでいれば戦闘は無い [rule:combat.triggers-first]。
        // 能力の解決で攻撃対象が死んだら、次の項目を解決する前にぶっとびが働く [rule:evolve.knockout-on-attack] [rule:evolve.knockout-timing]。
        self.queue_attack_triggers(db, attack_common, def_id);
        self.drain_attack_queue(db, att_id, def_id, opp);
        let living = |g: &Game, id: InstanceId| {
            g.find_unit(id)
                .is_some_and(|(s, i)| !g.player(s).board[i].is_dead())
        };
        if self.is_over() || !living(self, att_id) || def_id.is_some_and(|d| !living(self, d)) {
            self.collect_deaths(db);
            self.drain_queue(db);
            return;
        }
        let att = {
            let (s, i) = self.find_unit(att_id).expect("living attacker");
            self.player(s).board[i].clone()
        };

        let mut damaged = Vec::new();
        let dealt = match def_id {
            None => self.damage_leader(opp, att.atk.max(0)),
            Some(def_id) => {
                let def = {
                    let (s, i) = self.find_unit(def_id).expect("living defender");
                    self.player(s).board[i].clone()
                };
                // ダメージを受けたうえで破壊されなかったとき。
                // 持ち主のターンに超進化していてダメージを受けないフォロワーも、0ダメージを受けたものとして数える [rule:damage.survived]。
                damaged = vec![def.id, att.id];
                let dealt = self.damage_unit(def.id, att.atk.max(0));
                self.damage_unit(att.id, def.atk.max(0));
                // 必殺は与えたダメージが0でも働く [rule:keyword.bane]。
                if att.keywords.contains(Keywords::BANE) {
                    self.destroy_unit(db, def.id);
                }
                if def.keywords.contains(Keywords::BANE) {
                    self.destroy_unit(db, att.id);
                }
                dealt
            }
        };

        if dealt > 0 && att.keywords.contains(Keywords::DRAIN) {
            self.heal_leader(db, seat, dealt);
        }
        self.collect_deaths(db);
        // ぶっとびは破壊の後、【ラストワード】など処理待ちの能力より先に働く [rule:evolve.knockout-timing]。
        if def_id.is_some_and(|def_id| self.knockback_happens(att_id, def_id)) {
            self.damage_leader(opp, 1);
        }
        self.check_leaders();
        // 交戦でダメージを受けたうえで破壊されなかった場合も数える [rule:damage.survived]。
        self.queue_survived_damage(db, &damaged);
        self.drain_queue(db);
    }

    /// 攻撃の成立を仮の盤面に当てる。攻撃の回数を増やし、【潜伏】を解く。
    fn enact_attack(
        &mut self,
        seat: Seat,
        attacker: usize,
        att_id: InstanceId,
        def_id: Option<InstanceId>,
    ) -> Enactment {
        let before = Ledger::capture(self, seat, None);
        let a = &mut self.player_mut(seat).board[attacker];
        a.attacks += 1;
        let ambushed = a.keywords.contains(Keywords::AMBUSH);
        a.strip_keywords(Keywords::AMBUSH);
        Enactment::Attack {
            before,
            seat,
            attacker: att_id,
            target: match def_id {
                None => AttackTarget::Leader,
                Some(id) => AttackTarget::Unit(id),
            },
            ambushed,
        }
    }

    /// エクストラPPを有効にする成立。
    fn enact_arm_extra_pp(&mut self, seat: Seat) -> Enactment {
        let before = Ledger::capture(self, seat, None);
        self.player_mut(seat).extra_pp_armed = true;
        Enactment::ArmExtraPp { before, seat }
    }

    /// ターンを終える成立。
    fn enact_end_turn(&mut self, seat: Seat) -> Enactment {
        Enactment::EndTurn {
            before: Ledger::capture(self, seat, None),
            seat,
        }
    }

    /// 超進化した攻撃側が生き残り、攻撃対象が倒れたときにぶっとびが働く [rule:evolve.super-knockout] [rule:evolve.knockout-timing]。
    pub(crate) fn knockback_happens(&self, attacker: InstanceId, target: InstanceId) -> bool {
        let attacker_alive_and_super = self.find_unit(attacker).is_some_and(|(s, i)| {
            let u = &self.player(s).board[i];
            !u.is_dead() && u.evolution == Evolution::SuperEvolved
        });
        let target_dead = !self
            .find_unit(target)
            .is_some_and(|(s, i)| !self.player(s).board[i].is_dead());
        attacker_alive_and_super && target_dead
    }

    /// リーダーが0以下になればゲームを終える。効果の段と戦闘のたびに呼ぶので、その後の段と処理待ちの能力はもう起きない [rule:zones.leader-zero]。
    /// 両者同時なら、ターンプレイヤーでない側が勝つ [rule:zones.both-leaders-zero]。
    pub(crate) fn check_leaders(&mut self) {
        if self.is_over() {
            return;
        }
        let first_dead = self.players[0].life <= 0;
        let second_dead = self.players[1].life <= 0;
        self.phase = match (first_dead, second_dead) {
            (true, true) => match self.active() {
                Some(seat) => Phase::Over(Outcome::Win(seat.other())),
                None => Phase::Over(Outcome::Draw),
            },
            (true, false) => Phase::Over(Outcome::Win(Seat::Second)),
            (false, true) => Phase::Over(Outcome::Win(Seat::First)),
            (false, false) => return,
        };
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;
    // 行動の境界では処理待ちのキューが空。`Game::step` が成功して返る時点を、選ぶ途中（`Choosing`）も含めて確かめる。
    // キューは非公開なので、このモジュールの中から見る。

    use super::*;
    use crate::card::CardDef;
    use crate::effect::Target as EffectTarget;
    use crate::effect::{Ability, ChoiceFilter, Effect, Value};
    use crate::rng::Rng;

    /// 何もせずに場に出るだけのフォロワー。
    const FILLER: u32 = 1;
    /// 2枚引くスペル。
    const DRAW_TWO: u32 = 2;
    /// 自分のフォロワー1体を選び、+1/+1するスペル。選ぶ段階を通る。
    const PICK_AND_BUFF: u32 = 3;
    /// 自分の手札1枚を選び、捨てるスペル。選ぶ段階を通る。
    const PICK_AND_DISCARD: u32 = 4;
    /// 【ファンファーレ】で相手のフォロワー1体を選び、+1/+1するフォロワー。
    const PICK_ON_ENTER: u32 = 5;

    fn def(id: u32, kind: CardKind, cost: u8, abilities: Vec<Ability>) -> CardDef {
        CardDef {
            id: CardId::new(id),
            name: format!("boundary test {id}"),
            kind,
            cost,
            atk: 1,
            life: 2,
            abilities,
            ..Default::default()
        }
    }

    fn boundary_db() -> CardDb {
        let mut db = CardDb::new();
        for card in [
            def(FILLER, CardKind::Follower, 1, Vec::new()),
            def(
                DRAW_TWO,
                CardKind::Spell,
                1,
                vec![Ability::new(Trigger::Spell, Effect::Draw(Value::Const(2)))],
            ),
            def(
                PICK_AND_BUFF,
                CardKind::Spell,
                1,
                vec![
                    Ability::new(Trigger::Spell, Effect::Buff(EffectTarget::Chosen(0), 1, 1))
                        .choose(ChoiceFilter::AllyFollower, 1),
                ],
            ),
            def(
                PICK_AND_DISCARD,
                CardKind::Spell,
                1,
                vec![
                    Ability::new(Trigger::Spell, Effect::Discard(0))
                        .choose(ChoiceFilter::AllyHandCard, 1),
                ],
            ),
            def(
                PICK_ON_ENTER,
                CardKind::Follower,
                2,
                vec![
                    Ability::new(
                        Trigger::Fanfare,
                        Effect::Buff(EffectTarget::Chosen(0), 1, 1),
                    )
                    .choose(ChoiceFilter::EnemyFollower, 1),
                ],
            ),
        ] {
            db.insert(card);
        }
        db
    }

    /// ランダムな合法手で対局を進め、`Main` と `Choosing` の境界でキューが空であることを確かめる。
    #[test]
    fn the_queue_is_empty_at_every_action_boundary() {
        let db = boundary_db();
        let deck: Vec<CardId> = [
            FILLER,
            FILLER,
            DRAW_TWO,
            PICK_AND_BUFF,
            PICK_AND_DISCARD,
            PICK_ON_ENTER,
        ]
        .iter()
        .cycle()
        .take(30)
        .map(|&c| CardId::new(c))
        .collect();
        let mut saw_choosing = false;
        for seed in 0..40u64 {
            let mut game =
                Game::new(&db, [deck.clone(), deck.clone()], seed).expect("a valid deck");
            let mut rng = Rng::new(seed);
            for _ in 0..400 {
                if matches!(game.phase, Phase::Over(_)) {
                    break;
                }
                let actions = game.legal_actions(&db);
                assert!(!actions.is_empty(), "seed {seed}: no legal action");
                let action = actions[rng.below(actions.len())];
                game.step(&db, action).expect("a legal action succeeds");
                match game.phase {
                    Phase::Mulligan(_) | Phase::Main(_) | Phase::Choosing(_) => {
                        saw_choosing |= game.phase == Phase::Choosing(Seat::First)
                            || game.phase == Phase::Choosing(Seat::Second);
                        assert!(
                            game.queue.is_empty(),
                            "seed {seed}: the queue is not empty at a {:?} boundary",
                            game.phase
                        );
                    }
                    Phase::Over(_) => {}
                }
            }
        }
        assert!(saw_choosing, "the games never reached a choice");
    }
}
