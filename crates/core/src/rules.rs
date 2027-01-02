//! ターンの流れ、行動の合法性、戦闘を定義する。
//! ルールは `[rule:…]` の名前で引く。

use alloc::vec;
use alloc::vec::Vec;

use crate::action::{Action, ActionError, StepError, Target};
use crate::card::{CardDb, CardDef, CardId, CardKind, Keywords};
use crate::effect::{
    CardFilter, ChoiceFilter, Event, Rewrite, Trigger, TurnSide, WatchCommon, WatchEvent,
};
use crate::enact::{Enactment, Ledger};
use crate::moments::{AttackTarget, StageKind, ViewEvent};
use crate::occurrence::{DrawnCard, EnterSpec, Occurrence};
use crate::random::{Dealer, Halt, RandomValue, Values};
use crate::state::{
    Activation, DirectSummonKind, Evolution, Game, InstanceId, MAX_BOARD, MAX_HAND, MAX_PP,
    OPENING_HAND, Outcome, Phase, Pick, QueueItem, ReserveCard, ReserveMutation, ReserveZone, Seat,
    Unit, Unseen,
};
use crate::trace::{DrawFilterRef, DrawMethod, EntryView, PublicPlay, SeatSet};

/// 進化が解禁される席ごとの自分のターン数 [rule:evolve.unlock]。
pub const EVOLVE_TURN: [u32; 2] = [5, 4];
/// 超進化が解禁される席ごとの自分のターン数 [rule:evolve.super-unlock]。
pub const SUPER_EVOLVE_TURN: [u32; 2] = [7, 6];
const EXTRA_PP_REFRESH_TURN: u32 = 6;
const _: () = assert!(MAX_BOARD <= u8::BITS as usize);

/// 攻撃対象になり得る相手のフォロワー。ビット `i` は相手の場の `i` 番に対応する。
#[derive(Clone, Copy, Default)]
struct Defenders {
    followers: u8,
    wards: u8,
}

/// 各フォロワーが攻撃できる相手。`followers` のビットと場の位置の対応は [`Defenders`] と同じ。
#[derive(Clone, Copy)]
struct AttackReach {
    leader: bool,
    followers: u8,
}

impl AttackReach {
    fn hits(self, target: Target) -> bool {
        match target {
            Target::Leader => self.leader,
            Target::Follower(i) => i < MAX_BOARD && self.followers & (1 << i) != 0,
        }
    }
}

impl Game {
    pub fn legal_actions(&self, db: &CardDb) -> Vec<Action> {
        self.legal_actions_with_dropped(db).0
    }

    /// 合法手の並びと、中身の無い札を参照して除外した候補の有無。
    /// 中身の無い手札をプレイする手と【融合】の元にする手も除外に数える。
    pub fn legal_actions_with_dropped(&self, db: &CardDb) -> (Vec<Action>, bool) {
        let actions = match self.phase {
            Phase::Over(_) => Vec::new(),
            Phase::Mulligan(seat) => (0..1 << OPENING_HAND)
                .filter(|&swap| self.can_redraw(seat, swap))
                .map(|swap| Action::Mulligan { swap })
                .collect(),
            Phase::Main(seat) => return self.main_actions(db, seat),
            Phase::Choosing(seat) => {
                let (picks, dropped) = self.current_candidates(db, seat);
                let mut out: Vec<Action> = picks.into_iter().map(Action::Choose).collect();
                if self.can_end_materials() {
                    out.push(Action::Choose(Pick::Done));
                }
                return (out, dropped);
            }
        };
        (actions, false)
    }

    /// `action` が現在の合法手か。合法手を列挙せずに `legal_actions(db).contains(&action)` と同じ結果を返す。
    /// どんな値を渡してもよい。対象の選択中だけは現在の枠の候補を列挙して探す。
    pub fn is_legal(&self, db: &CardDb, action: Action) -> bool {
        match self.phase {
            Phase::Over(_) => false,
            Phase::Mulligan(seat) => matches!(
                action,
                Action::Mulligan { swap } if self.can_redraw(seat, swap)
            ),
            Phase::Main(seat) => self.is_legal_main(db, seat, action),
            Phase::Choosing(seat) => match action {
                Action::Choose(Pick::Done) => self.can_end_materials(),
                Action::Choose(pick) => self.current_candidates(db, seat).0.contains(&pick),
                _ => false,
            },
        }
    }

    fn is_legal_main(&self, db: &CardDb, seat: Seat, action: Action) -> bool {
        let me = self.player(seat);
        match action {
            Action::Play { hand } => me
                .hand
                .get(hand)
                .is_some_and(|c| matches!(self.can_play(db, seat, c), Ok(true))),
            Action::Fuse { hand } => me
                .hand
                .get(hand)
                .is_some_and(|c| matches!(self.can_fuse(db, seat, c), Ok(true))),
            Action::Attack { attacker, target } => me.board.get(attacker).is_some_and(|unit| {
                self.attack_reach(seat, unit, self.defenders(seat))
                    .hits(target)
            }),
            Action::Evolve { unit } => me
                .board
                .get(unit)
                .is_some_and(|u| self.can_evolve(seat, u, false)),
            Action::SuperEvolve { unit } => me
                .board
                .get(unit)
                .is_some_and(|u| self.can_evolve(seat, u, true)),
            Action::Engage { unit } => me
                .board
                .get(unit)
                .is_some_and(|u| self.can_engage(db, seat, u)),
            Action::ArmExtraPp => self.can_arm_extra_pp(seat),
            Action::EndTurn => true,
            Action::Mulligan { .. } | Action::Choose(_) => false,
        }
    }

    /// マリガンで `swap` のビットの位置を引き直せるか。
    fn can_redraw(&self, seat: Seat, swap: u8) -> bool {
        let n = self.player(seat).hand.len();
        // `swap` のビットで表せるのは `OPENING_HAND` 枚まで。
        // この枚数と行動番号の範囲の対応は `action.rs` でコンパイル時に検査する。
        debug_assert!(
            n <= OPENING_HAND,
            "the mulligan hand holds {n} cards, more than OPENING_HAND"
        );
        // 引き直すカードは戻す前に選ぶので、山札の枚数より多くは引き直せない。
        u16::from(swap) < 1 << n && swap.count_ones() as usize <= self.player(seat).deck.len()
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

    /// 手札のカードをプレイできるか。
    pub(crate) fn can_play(
        &self,
        db: &CardDb,
        seat: Seat,
        hand_card: &ReserveCard,
    ) -> Result<bool, Unseen> {
        let me = self.player(seat);
        let (card, state) = hand_card.seen()?;
        let def = db.get(card);
        if def.rewrites.contains(&Rewrite::Unplayable) {
            return Ok(false);
        }
        let budget = me.available_pp();
        let form = if state.cost(def) <= budget {
            def
        } else {
            match Self::alt_form(db, def, budget) {
                Some(form) => db.get(form),
                None => return Ok(false),
            }
        };
        if form.kind != CardKind::Spell && me.board.len() >= MAX_BOARD {
            return Ok(false);
        }
        self.spell_targets_ok(db, seat, hand_card, def, form)
    }

    /// 手札のカードに【融合】できるか。
    /// 【融合】はカードごとに1ターンに1回でき、PPを払わない。手札に素材が1枚以上あれば合法 [rule:fusion.in-hand-once]。
    fn can_fuse(&self, db: &CardDb, seat: Seat, hand_card: &ReserveCard) -> Result<bool, Unseen> {
        let (card, state) = hand_card.seen()?;
        let Some(filter) = Self::fusion_filter(db, card) else {
            return Ok(false);
        };
        Ok(state.fused_turn != self.turn
            && self.can_choose(db, seat, filter, &[hand_card.id], 1)?)
    }

    fn main_actions(&self, db: &CardDb, seat: Seat) -> (Vec<Action>, bool) {
        let me = self.player(seat);
        let mut out = Vec::new();
        let mut dropped = false;

        for (i, hand_card) in me.hand.iter().enumerate() {
            match self.can_play(db, seat, hand_card) {
                Ok(true) => out.push(Action::Play { hand: i }),
                Ok(false) => {}
                Err(Unseen) => dropped = true,
            }
        }

        for (i, hand_card) in me.hand.iter().enumerate() {
            match self.can_fuse(db, seat, hand_card) {
                Ok(true) => out.push(Action::Fuse { hand: i }),
                Ok(false) => {}
                Err(Unseen) => dropped = true,
            }
        }

        self.push_attacks(seat, &mut out);

        for (i, unit) in me.board.iter().enumerate() {
            if self.can_evolve(seat, unit, false) {
                out.push(Action::Evolve { unit: i });
            }
            if self.can_evolve(seat, unit, true) {
                out.push(Action::SuperEvolve { unit: i });
            }
        }

        for (i, unit) in me.board.iter().enumerate() {
            if self.can_engage(db, seat, unit) {
                out.push(Action::Engage { unit: i });
            }
        }

        if self.can_arm_extra_pp(seat) {
            out.push(Action::ArmExtraPp);
        }
        out.push(Action::EndTurn);
        (out, dropped)
    }

    /// 対象を選ぶスペルはすべての対象が選べなければならない [rule:choose.not-enough]。
    /// 捨てる手札も選べなければならない [rule:discard.spell-needs-choice]。
    /// 手札を複数枚選ぶ形は指定の枚数に届かなければならない [rule:discard.spell-needs-choice] [rule:hand-to-deck.choose]。
    /// スペル自身はプレイすると手札を離れるので、候補にはならない。
    /// `def` は `hand_card` の定義、`form` はプレイする形（`alt_forms` の要素の定義か `def`）。
    fn spell_targets_ok(
        &self,
        db: &CardDb,
        seat: Seat,
        hand_card: &ReserveCard,
        def: &CardDef,
        form: &CardDef,
    ) -> Result<bool, Unseen> {
        if form.kind != CardKind::Spell {
            // ファンファーレは選べる手札が無くても出せ、選べる分だけ選んで働く [rule:discard.fanfare-noop] [rule:hand-to-deck.choose]。
            return Ok(true);
        }
        let enhance = self.enhance_level_of(db, seat, def);
        let ctx = self.eval_ctx(seat, enhance, false);
        for spec in form.abilities(Trigger::Spell).flat_map(|a| &a.choices) {
            let need = self.eval_value(db, &spec.count, &ctx)?.max(0) as usize;
            if !self.can_choose(db, seat, spec.filter, &[hand_card.id], need)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// 【アクセラレート】／【結晶】：残りのPPがカードのコストより少ないとき、残りのPP以下で最大のコストの形でプレイする [rule:accelerate.auto] [rule:crystal.auto]。
    /// `None` なら元の形でプレイするか、プレイできない。別の形のコストに手札でのコスト変更は反映しない [rule:accelerate.cost]。
    ///
    /// # Panics
    ///
    /// `hand_card` に中身が無い場合。
    pub fn played_form(&self, db: &CardDb, seat: Seat, hand_card: &ReserveCard) -> Option<CardId> {
        self.try_played_form(db, seat, hand_card)
            .expect("a normal board has no unseen card")
    }

    /// プレイする別の形を返す。中身の無い札では `Unseen` を返す。
    pub(crate) fn try_played_form(
        &self,
        db: &CardDb,
        seat: Seat,
        hand_card: &ReserveCard,
    ) -> Result<Option<CardId>, Unseen> {
        let (card, state) = hand_card.seen()?;
        let def = db.get(card);
        let budget = self.player(seat).available_pp();
        if state.cost(def) <= budget {
            return Ok(None);
        }
        Ok(Self::alt_form(db, def, budget))
    }

    /// `def` の別の形のうち、コストが `budget` 以下で最大のもの。
    fn alt_form(db: &CardDb, def: &CardDef, budget: u8) -> Option<CardId> {
        def.alt_forms
            .iter()
            .copied()
            .filter(|&f| db.get(f).cost <= budget)
            .max_by_key(|&f| db.get(f).cost)
    }

    /// 後攻が使ったPP+1の権利を取り戻すまでに残る自分のターン数 [rule:extra-pp.turn-count]。
    /// 先攻、権利が未使用、または権利が戻るターン以降なら `None`。
    pub fn extra_pp_returns_in(&self, seat: Seat) -> Option<u32> {
        let p = self.player(seat);
        if seat != Seat::Second || p.extra_pp || p.turns_taken >= EXTRA_PP_REFRESH_TURN {
            return None;
        }
        Some(EXTRA_PP_REFRESH_TURN - p.turns_taken)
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

    /// 進化・超進化は合わせて1ターンに1回まで。それぞれ解禁ターン以降にEP・SEPを使う [rule:evolve.unlock] [rule:evolve.super-unlock]。
    fn can_evolve(&self, seat: Seat, unit: &Unit, super_evolve: bool) -> bool {
        let me = self.player(seat);
        let (points, from) = if super_evolve {
            (me.sep, SUPER_EVOLVE_TURN[seat.index()])
        } else {
            (me.ep, EVOLVE_TURN[seat.index()])
        };
        !me.evolved_this_turn
            && unit.is_follower()
            && unit.evolution == Evolution::None
            && points > 0
            && me.turns_taken >= from
    }

    /// 解除は「まだ有効化していない」と同じなので、`Agent` の合法手には入れない [rule:extra-pp.disarm]（画面では取り消しとして扱う）。
    fn can_arm_extra_pp(&self, seat: Seat) -> bool {
        let me = self.player(seat);
        me.extra_pp && !me.extra_pp_armed
    }

    /// `seat` が攻撃対象にできる相手のフォロワーと、そのうち守護を持つフォロワー。
    fn defenders(&self, seat: Seat) -> Defenders {
        let mut found = Defenders::default();
        for (i, unit) in self.player(seat.other()).board.iter().enumerate() {
            // 潜伏と威圧のフォロワーは攻撃されず、自身の守護も無効 [rule:keyword.ward-priority]。
            if !unit.is_follower()
                || unit.keywords.contains(Keywords::AMBUSH)
                || unit.keywords.contains(Keywords::INTIMIDATE)
            {
                continue;
            }
            found.followers |= 1 << i;
            if unit.keywords.contains(Keywords::WARD) {
                found.wards |= 1 << i;
            }
        }
        found
    }

    /// `unit` が今攻撃できる相手。
    fn attack_reach(&self, seat: Seat, unit: &Unit, defenders: Defenders) -> AttackReach {
        let (vs_follower, vs_leader) = self.attack_rights(unit, self.player(seat).overflow());
        let warded = defenders.wards != 0 && !unit.keywords.contains(Keywords::IGNORE_WARD);
        let followers = if warded {
            defenders.wards
        } else {
            defenders.followers
        };
        AttackReach {
            leader: vs_leader && !warded,
            followers: if vs_follower { followers } else { 0 },
        }
    }

    /// 自分の場の順に攻撃するフォロワーを選び、攻撃対象を相手のリーダー、相手の場の順に列挙する。
    fn push_attacks(&self, seat: Seat, out: &mut Vec<Action>) {
        let defenders = self.defenders(seat);
        let enemies = self.player(seat.other()).board.len();
        for (attacker, unit) in self.player(seat).board.iter().enumerate() {
            let reach = self.attack_reach(seat, unit, defenders);
            out.extend(
                core::iter::once(Target::Leader)
                    .chain((0..enemies).map(Target::Follower))
                    .filter(|&target| reach.hits(target))
                    .map(|target| Action::Attack { attacker, target }),
            );
        }
    }

    /// ターンプレイヤーのユニットの状態タプル `(フォロワーを攻撃できる, リーダーを攻撃できる)`。
    /// 場に出たターンでも、進化・超進化したフォロワーはフォロワーを攻撃できる。
    /// この攻撃権は【突進】のキーワードではない [rule:evolve.bonus] [rule:evolve.super-bonus] [rule:evolve.attack-kept]。
    fn attack_rights(&self, unit: &Unit, overflow: bool) -> (bool, bool) {
        // 【覚醒】の判定は攻撃しようとする時点で行う [rule:keyword.cannot-attack-without-overflow]。
        if !unit.is_follower()
            || unit.out_of_attacks()
            || unit.keywords.contains(Keywords::CANNOT_ATTACK)
            || (!overflow
                && unit
                    .keywords
                    .contains(Keywords::CANNOT_ATTACK_WITHOUT_OVERFLOW))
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

    /// 対局の乱数を使って `action` を実行し、盤面をその場で進める。
    ///
    /// # Errors
    ///
    /// [`ActionError`] を返すときは盤面を変更しない。
    /// 種を持たない対局（[`Game::new_with`]）では、合法手かどうかを調べる前に [`ActionError::Unseeded`] を返す。
    pub fn step(&mut self, db: &CardDb, action: Action) -> Result<(), ActionError> {
        if !self.seeded.0 {
            return Err(ActionError::Unseeded);
        }
        if !self.is_legal(db, action) {
            return Err(ActionError::Illegal);
        }
        // 通常の盤面には中身の無い札が無く、進行役もいないので、解決は途中で止まらない。
        self.apply_action(db, action)
            .expect("a normal board has no unseen card");
        Ok(())
    }

    /// 運の結果を `dealer` に尋ねながら `action` を実行し、進んだ盤面を返す。失敗したら盤面は返らない。
    /// 成功しても失敗しても進行役を返す。乱数の種の有無と乱数の状態は変えない。
    /// [`Dealer::listens`] が真なら、起きたことを起きた順に [`Dealer::notice`] で知らせる。
    ///
    /// # Errors
    ///
    /// 手が失敗した理由を [`StepError`] で返す。
    pub fn step_with<D: Dealer>(
        self,
        db: &CardDb,
        action: Action,
        dealer: D,
    ) -> (D, Result<Self, StepError>) {
        self.step_dealt(db, action, dealer, true)
    }

    /// [`Game::step_with`] の本体。`may_tell` が偽なら、進行役に知らせない。
    pub(crate) fn step_dealt<D: Dealer>(
        mut self,
        db: &CardDb,
        action: Action,
        dealer: D,
        may_tell: bool,
    ) -> (D, Result<Self, StepError>) {
        if !self.is_legal(db, action) {
            return (dealer, Err(StepError::Illegal));
        }
        if may_tell && dealer.listens() {
            self.listeners.add_dealer();
        }
        let (dealer, result) = self.with_dealer(dealer, |game| game.apply_action(db, action));
        self.listeners.remove_dealer();
        let result = match result {
            Ok(()) => Ok(self),
            Err(Halt::Stopped) => Err(StepError::Stopped),
            Err(Halt::OutOfRange) => Err(StepError::OutOfRange),
            Err(Halt::Unseen) => Err(StepError::Unseen { turn: self.turn }),
        };
        (dealer, result)
    }

    /// 盤面の複製と `values` を順に答える進行役を [`Game::step_with`] に渡し、`action` が成功したときだけ盤面を置き換える。
    /// 指定した値が原因で失敗したときは、戻り値の [`Values`] に理由が残る。
    pub fn step_with_values(
        &mut self,
        db: &CardDb,
        action: Action,
        values: Vec<RandomValue>,
    ) -> (Values, Result<(), StepError>) {
        let (values, next) = self.clone().step_with(db, action, Values::new(values));
        (values, next.map(|next| *self = next))
    }

    /// 合法と確かめた指し手を実行する。失敗したら残りの処理は実行しない。
    fn apply_action(&mut self, db: &CardDb, action: Action) -> Result<(), Halt> {
        match (self.phase, action) {
            (Phase::Mulligan(seat), Action::Mulligan { swap }) => self.mulligan(db, seat, swap)?,
            (Phase::Main(seat), Action::Play { hand }) => self.play(db, seat, hand)?,
            (Phase::Main(seat), Action::Attack { attacker, target }) => {
                self.attack(db, seat, attacker, target)?;
            }
            (Phase::Main(seat), Action::Evolve { unit }) => {
                self.begin_evolve(db, seat, unit, false)?;
            }
            (Phase::Main(seat), Action::SuperEvolve { unit }) => {
                self.begin_evolve(db, seat, unit, true)?;
            }
            (Phase::Main(seat), Action::Engage { unit }) => self.engage(db, seat, unit)?,
            (Phase::Main(seat), Action::Fuse { hand }) => {
                let card = self.player(seat).hand[hand].id;
                let enactment = self.enact_fuse(seat, card);
                self.begin_activation(
                    db,
                    seat,
                    Activation::Fuse { card },
                    Trigger::Fused,
                    enactment,
                )?;
            }
            (Phase::Main(seat), Action::ArmExtraPp) => {
                let _ = self.enact_arm_extra_pp(seat);
            }
            (Phase::Choosing(seat), Action::Choose(pick)) => self.choose(db, seat, pick)?,
            (Phase::Main(seat), Action::EndTurn) => self.end_turn(db, seat)?,
            _ => unreachable!("is_legal only accepts actions matching the phase"),
        }
        self.check_leaders();
        // 個体のIDの一意性。テストが手で作った盤面も毎手確かめる。
        debug_assert_eq!(self.check_instance_ids(), Ok(()));
        // 手で組み立てた盤面も含め、攻撃力とキーワードの写しが正と一致することを確かめる。
        debug_assert_eq!(self.check_timed_parts(), None);
        Ok(())
    }

    fn mulligan(&mut self, db: &CardDb, seat: Seat, swap: u8) -> Result<(), Halt> {
        let mut returned = Vec::new();
        for i in 0..self.player(seat).hand.len() {
            if swap & (1 << i) == 0 {
                continue;
            }
            // 引き直すカードは、戻すカードを山札に入れる前に選ぶ（戻したカードは候補に入らない）。
            let card = self
                .take_deck_card_any(seat)?
                .expect("deck has cards after the opening draw");
            let mut fresh = card;
            fresh.apply_if_seen(db, ReserveZone::Deck, &ReserveMutation::EnterHandFromDeck);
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
                source: EnterSpec::Drawn {
                    method: DrawMethod::Any,
                },
                ids: &[id],
                known_to: SeatSet::of(seat),
            });
        }
        // 戻したカードは山札の集まりに加えるだけ。山札は順の無い集まりなので、混ぜる操作は無い。
        self.player_mut(seat).deck.extend(returned);
        self.settle_deck(db, seat)?;

        match seat {
            Seat::First => self.phase = Phase::Mulligan(Seat::Second),
            Seat::Second => self.start_turn(db, Seat::First)?,
        }
        Ok(())
    }

    fn start_turn(&mut self, db: &CardDb, seat: Seat) -> Result<(), Halt> {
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
        self.drain_queue(db)?;
        if self.is_over() {
            return Ok(());
        }
        // 両方のプレイヤーが毎ターン引く。先攻の1ターン目も [rule:turn.first-draw]。
        if let Some((_, drawn)) = self.draw(db, seat)? {
            self.queue_drawn_triggers(db, drawn)?;
            self.drain_queue(db)?;
        }
        Ok(())
    }

    fn end_turn(&mut self, db: &CardDb, seat: Seat) -> Result<(), Halt> {
        let enactment = self.enact_end_turn(seat);
        let turn_common = self
            .commit_enactment(db, &enactment)
            .expect("ending the turn commits an occurrence");
        // [rule:turn-end.order]：クレストを付与された順に、次に場のカードを古い順に処理する。
        // どれが働くかは両方のプレイヤーについて、ターン終了を押したこの瞬間に決める [rule:turn-end.settled]。
        // 自分の段 → デッキの【直接召喚】→ 相手の段（クレスト → 場）を続けて積み、一度に処理する。
        // 同じ契機の段：手札の「自分のターン終了時」を、自分のクレストと場のカードより先に積む [rule:in-hand.turn-end] [rule:resolve.same-trigger-order]。
        self.queue_own_turn_end_stage(db, seat, turn_common)?;
        // デッキで働く自分のターン終了時：場のカードの能力の後、それが破壊したカードのラストワードの前（《カードQ&A:10903210》）。
        // ターン終了ボタンを押した時点で条件を判定し、解決時には判定し直さない [rule:turn-end.settled]。
        let candidates = self.turn_end_direct_summon_candidates(db, seat)?;
        let due = self.due_direct_summons(db, seat, DirectSummonKind::TurnEnd)?;
        self.queue
            .push_back(QueueItem::TurnEndDirectSummon(seat, candidates, due));
        // 「相手のターン終了時」の能力は、相手のクレストを付与された順に積み、次に相手の場のカードを古い順に積む [rule:turn-end.enemy-crests]。
        self.queue_opponent_turn_end_stage(db, seat.other(), turn_common)?;
        self.drain_queue(db)?;
        if self.is_over() {
            return Ok(());
        }
        // 「ターン終了まで」はターン終了時の処理がすべて終わった後に切れる [rule:stats.until-turn-end]。
        self.expire_until_end_of_turn(db, seat);
        // 使わなかった有効化はここで解除する。権利は残る [rule:extra-pp.commit]。
        self.player_mut(seat).extra_pp_armed = false;
        self.start_turn(db, seat.other())
    }

    /// デッキが0枚のときのドローを処理する。死神のカードを引けば負け、勝利のカードを引けば勝ち [rule:zones.deck-out]。
    /// 引く値（死神のカードか勝利のカードか）を1つ出してから決着する。
    pub(crate) fn deck_out(&mut self, seat: Seat) -> Result<(), Halt> {
        let bottom = self.player(seat).deck_bottom;
        let value = crate::random::RandomValue::DeckOut { seat, bottom };
        self.random_constrained(seat, &[value])?;
        let winner = if bottom == crate::state::DeckBottom::Victory {
            seat
        } else {
            seat.other()
        };
        self.phase = Phase::Over(Outcome::Win(winner));
        self.record(|| ViewEvent::DeckOut { seat, bottom });
        Ok(())
    }

    /// 1枚引く。手札に入ればそのカードの同一性IDを返す。
    /// 山札は順の無い集まりなので、中から乱数で1枚選ぶ [fact:deck.draw-random]。
    pub(crate) fn draw(
        &mut self,
        db: &CardDb,
        seat: Seat,
    ) -> Result<Option<(InstanceId, WatchCommon)>, Halt> {
        let Some(card) = self.take_deck_card_any(seat)? else {
            self.deck_out(seat)?;
            return Ok(None);
        };
        self.deck_to_hand(db, seat, card, DrawMethod::Any)
    }

    /// デッキから取ったカードを手札に加える。デッキでの半減と補正によるコスト差を永続の分に移し、期限つきの分は保つ。
    /// 手札とデッキの間を移る個体は同一性を保つ [rule:hand-to-deck.keeps]。
    ///
    /// 手札が上限なら燃え、引き方とともに [`crate::trace::Event::Burned`] として積む [rule:zones.hand-limit]。
    /// 返すのは入った個体と、記録のまとまり。
    pub(crate) fn deck_to_hand(
        &mut self,
        db: &CardDb,
        seat: Seat,
        mut card: ReserveCard,
        method: DrawMethod<DrawFilterRef<'_>>,
    ) -> Result<Option<(InstanceId, WatchCommon)>, Halt> {
        if self.player(seat).hand.len() >= MAX_HAND {
            // あふれたカードは手札に加わらず、墓場を増やす [rule:zones.hand-limit]。
            let (card_id, _) = card.seen()?;
            let id = card.id;
            self.player_mut(seat).send_to_cemetery();
            self.commit(Occurrence::Burned {
                seat,
                card: card_id,
                known_to: SeatSet::of(seat),
                from_deck: Some((id, method)),
            });
            return Ok(None);
        }
        let id = card.id;
        card.apply_if_seen(db, ReserveZone::Deck, &ReserveMutation::EnterHandFromDeck);
        let drawn = if card.is_unseen() {
            DrawnCard::Unseen
        } else {
            let (card_id, state) = card.seen()?;
            let def = db.get(card_id);
            DrawnCard::Seen {
                card: card_id,
                kind: def.kind,
                class: def.class,
                tribes: def.tribes,
                cost: state.cost(def),
                keywords: def.marks() | state.keywords,
            }
        };
        self.player_mut(seat).hand.push(card);
        let at = self.player(seat).hand.len() - 1;
        let occurrence = Occurrence::Drawn {
            seat,
            id,
            at,
            drawn,
            method,
        };
        let common = WatchCommon::from_occurrence(&occurrence);
        self.commit(occurrence);
        Ok(Some((id, common)))
    }

    /// 使えるPPで届く最大の【エンハンス】のしきい値（0 = 無し）。
    pub(crate) fn enhance_level(
        &self,
        db: &CardDb,
        seat: Seat,
        hand_card: &ReserveCard,
    ) -> Result<u8, Unseen> {
        Ok(self.enhance_level_of(db, seat, db.get(hand_card.seen()?.0)))
    }

    /// カード定義から【エンハンス】のしきい値を求める。
    fn enhance_level_of(&self, db: &CardDb, seat: Seat, def: &CardDef) -> u8 {
        let avail = self.player(seat).available_pp();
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
    pub(crate) fn enact_play(
        &mut self,
        db: &CardDb,
        seat: Seat,
        hand: usize,
    ) -> Result<Enactment, Unseen> {
        let before = Ledger::capture(self, seat, None);
        let played_as = self.try_played_form(db, seat, &self.player(seat).hand[hand])?;
        let p = self.player_mut(seat);
        let hand_card = p.hand.remove(hand);
        // プレイしているカードは自分自身を数える [rule:combo.count]。
        p.combo = p.combo.saturating_add(1);
        let (card_id, state) = hand_card.seen()?;
        let def = db.get(card_id);
        // プレイした形の元のコストで数える（《カードQ&A:10904110》）。
        let original_cost = played_as.map_or(def.cost, |form| db.get(form).cost);
        let (enhance, kind, paid) = match played_as {
            Some(form) => {
                let form = db.get(form);
                self.pay(seat, form.cost);
                (0, form.kind, form.cost)
            }
            None => {
                let enhance = self.enhance_level(db, seat, &hand_card)?;
                let paid = if enhance > 0 {
                    enhance
                } else {
                    state.cost(def)
                };
                self.pay(seat, paid);
                (enhance, def.kind, paid)
            }
        };
        // 払ったPPと、場に出るユニットの画面に出る値は観測者に見える。
        let entry = match kind {
            CardKind::Follower | CardKind::Amulet => {
                Some(EntryView::try_of_play(db, &hand_card, played_as)?)
            }
            CardKind::Spell | CardKind::Crest => None,
        };
        Ok(Enactment::Play {
            before,
            seat,
            id: hand_card.id,
            card: card_id,
            played: PublicPlay {
                paid,
                enhance,
                played_as,
                entry,
            },
            original_cost,
        })
    }

    fn play(&mut self, db: &CardDb, seat: Seat, hand: usize) -> Result<(), Halt> {
        let hand_card = self.player(seat).hand[hand].clone();
        let enactment = self.enact_play(db, seat, hand)?;
        let Enactment::Play { played, .. } = &enactment else {
            unreachable!("play returns a play enactment");
        };
        let (enhance, played_as) = (played.enhance, played.played_as);
        let (card_id, _) = hand_card.seen()?;
        let trigger = match db.get(played_as.unwrap_or(card_id)).kind {
            CardKind::Spell => Trigger::Spell,
            CardKind::Follower | CardKind::Amulet => Trigger::Fanfare,
            CardKind::Crest => unreachable!("crests are never in a hand"),
        };
        let activation = Activation::Play {
            card: hand_card,
            enhance,
            played_as,
        };
        self.begin_activation(db, seat, activation, trigger, enactment)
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

    fn engage(&mut self, db: &CardDb, seat: Seat, unit: usize) -> Result<(), Halt> {
        let u = &self.player(seat).board[unit];
        let (id, cost) = (u.id, db.get(u.card).engage_cost().expect("legal engage"));
        let enactment = self.enact_engage(seat, unit, id, cost);
        self.begin_activation(
            db,
            seat,
            Activation::Engage { unit: id },
            Trigger::Engage(cost),
            enactment,
        )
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

    fn begin_evolve(
        &mut self,
        db: &CardDb,
        seat: Seat,
        unit: usize,
        super_evolve: bool,
    ) -> Result<(), Halt> {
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
        )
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
    ) -> Result<Option<WatchCommon>, Halt> {
        let Some(seat) = self.evolve_unit(id, super_evolve, manual) else {
            return Ok(None);
        };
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
        Ok(Some(common))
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
        self.commit(Occurrence::CountdownChanged {
            unit: id,
            countdown: c,
        });
    }

    fn attack(
        &mut self,
        db: &CardDb,
        seat: Seat,
        attacker: usize,
        target: Target,
    ) -> Result<(), Halt> {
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
        self.drain_attack_queue(db, att_id, def_id, opp)?;
        let living = |g: &Game, id: InstanceId| {
            g.find_unit(id)
                .is_some_and(|(s, i)| !g.player(s).board[i].is_dead())
        };
        if self.is_over() || !living(self, att_id) || def_id.is_some_and(|d| !living(self, d)) {
            self.collect_deaths(db);
            return self.drain_queue(db);
        }
        let att = {
            let (s, i) = self.find_unit(att_id).expect("living attacker");
            self.player(s).board[i].clone()
        };

        let mut damaged = Vec::new();
        // 【ドレイン】の回復とぶっとびは戦闘の段に含めない。【必殺】による破壊は後続の `collect_deaths` の段に入る。
        let dealt = self.in_stage(StageKind::Combat, |game| match def_id {
            None => game.damage_leader(db, opp, att.atk.max(0)),
            Some(def_id) => {
                let def = {
                    let (s, i) = game.find_unit(def_id).expect("living defender");
                    game.player(s).board[i].clone()
                };
                // ダメージを受けたうえで破壊されなかったとき。
                // 持ち主のターンに超進化していてダメージを受けないフォロワーも、0ダメージを受けたものとして数える [rule:damage.survived]。
                damaged = vec![def.id, att.id];
                let dealt = game.damage_unit(def.id, att.atk.max(0));
                game.damage_unit(att.id, def.atk.max(0));
                // 必殺は与えたダメージが0でも働く [rule:keyword.bane]。
                if att.keywords.contains(Keywords::BANE) {
                    game.destroy_unit(db, def.id);
                }
                if def.keywords.contains(Keywords::BANE) {
                    game.destroy_unit(db, att.id);
                }
                dealt
            }
        });

        if dealt > 0 && att.keywords.contains(Keywords::DRAIN) {
            self.heal_leader(db, seat, dealt);
        }
        self.collect_deaths(db);
        // ぶっとびは破壊の後、【ラストワード】など処理待ちの能力より先に働く [rule:evolve.knockout-timing]。
        if def_id.is_some_and(|def_id| self.knockback_happens(att_id, def_id)) {
            self.damage_leader(db, opp, 1);
        }
        self.check_leaders();
        // 交戦でダメージを受けたうえで破壊されなかった場合も数える [rule:damage.survived]。
        self.queue_survived_damage(db, &damaged);
        self.drain_queue(db)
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

    mod stopped_by_the_dealer {
        //! 進行役がやめた手は、そこから先を進めない。
        //! 捨てる盤面は公開APIからは見えないので、このモジュールの中から確かめる。
        use super::*;
        use crate::random::{Dealer, Question};
        use crate::trace::Event;
        use alloc::vec;

        /// 能力の無いフォロワー。
        const PLAIN: u32 = 1;
        /// 3枚引いてから、相手のリーダーに2ダメージを与えるスペル。
        const DRAW_THEN_BURN: u32 = 2;

        /// `answers` 回は0番を答え、次の問いでやめる。
        struct QuitAfter {
            answers: usize,
        }

        impl Dealer for QuitAfter {
            fn deal(&mut self, _: &Question<'_>) -> Option<usize> {
                self.answers = self.answers.checked_sub(1)?;
                Some(0)
            }
        }

        fn db() -> CardDb {
            let burn = Effect::Damage(EffectTarget::EnemyLeader, Value::Const(2));
            let effect = Effect::Seq(vec![Effect::Draw(Value::Const(3)), burn]);
            let mut db = CardDb::new();
            db.insert(def(PLAIN, CardKind::Follower, 1, Vec::new()));
            db.insert(def(
                DRAW_THEN_BURN,
                CardKind::Spell,
                1,
                vec![Ability::new(Trigger::Spell, effect)],
            ));
            db
        }

        /// ターンプレイヤーの手札がスペル1枚だけの盤面。
        fn table(db: &CardDb) -> (Game, Seat) {
            let deck = vec![CardId::new(PLAIN); 30];
            let mut game = Game::new(db, [deck.clone(), deck], 1).expect("a valid deck");
            for _ in 0..2 {
                game.step(db, Action::Mulligan { swap: 0 })
                    .expect("a mulligan");
            }
            let seat = game.active().expect("a turn has started");
            let spell = ReserveCard::new(game.alloc_id(), CardId::new(DRAW_THEN_BURN));
            let player = game.player_mut(seat);
            player.hand = vec![spell];
            player.max_pp = 10;
            player.pp = 10;
            (game, seat)
        }

        fn random_records(game: &Game) -> usize {
            game.trace()
                .expect("the game is sealed")
                .events()
                .filter(|event| matches!(event, Event::Random { .. }))
                .count()
        }

        /// スペルを使い、捨てるはずの盤面と結果を返す。
        fn cast(db: &CardDb, game: &Game, answers: usize) -> (Game, Result<(), Halt>) {
            let mut board = game.clone();
            let (_, result) = board.with_dealer(QuitAfter { answers }, |board| {
                board.apply_action(db, Action::Play { hand: 0 })
            });
            (board, result)
        }

        #[test]
        fn nothing_after_the_quit_draw_runs() {
            let db = db();
            let (game, seat) = table(&db);
            let life = game.player(seat.other()).life;
            let drawn = random_records(&game);

            let (board, result) = cast(&db, &game, 3);
            assert_eq!(result, Ok(()));
            assert_eq!(random_records(&board), drawn + 3);
            assert_eq!(board.player(seat.other()).life, life - 2);

            let (board, result) = cast(&db, &game, 1);
            assert_eq!(result, Err(Halt::Stopped));
            assert_eq!(random_records(&board), drawn + 1);
            assert_eq!(board.player(seat.other()).life, life);
        }

        #[test]
        fn quitting_the_deck_out_draw_does_not_decide_the_game() {
            let db = db();
            let (mut game, seat) = table(&db);
            game.player_mut(seat).deck.clear();
            let drawn = random_records(&game);

            let (board, result) = cast(&db, &game, 3);
            assert_eq!(result, Ok(()));
            assert!(board.is_over(), "the draw from an empty deck loses");

            let (board, result) = cast(&db, &game, 0);
            assert_eq!(result, Err(Halt::Stopped));
            assert!(!board.is_over());
            assert_eq!(random_records(&board), drawn);
        }
    }

    // 中身の無い札はこのクレートの中でしか作れないので、指し手の入口の振る舞いもここで確かめる。
    mod unseen_cards {
        use super::*;
        use crate::action::Target;
        use crate::effect::{Actor, Cond, Event, FusionFilter, RandomDamagePool, Watch};
        use crate::random::ValuesFailure;
        use alloc::boxed::Box;
        use alloc::vec;

        /// 能力の無いフォロワー。
        const PLAIN: u32 = 1;
        /// 【ファンファーレ】で手札の種類を尋ねる条件を読むフォロワー。
        const READ_KIND: u32 = 2;
        /// 【ファンファーレ】で手札のコストを尋ねるフォロワー。
        const READ_COST: u32 = 3;
        /// 【ファンファーレ】で手札の種類を尋ね、続けて乱数を引くフォロワー。
        const READ_THEN_RANDOM: u32 = 4;
        /// 【ファンファーレ】で乱数を引き、続けて手札の種類を尋ねるフォロワー。
        const RANDOM_THEN_READ: u32 = 5;
        /// 自分がフォロワーをプレイしたとき、手札の種類を尋ねるフォロワー。
        const WATCH_READ: u32 = 6;
        /// 自分がフォロワーをプレイしたとき、乱数を引くフォロワー。
        const WATCH_RANDOM: u32 = 7;
        /// 自分の手札のフォロワー1枚を選ぶスペル。
        const CHOOSE_FOLLOWER: u32 = 8;
        /// 能力の無いフォロワーを素材に【融合】できるフォロワー。
        const FUSER: u32 = 9;

        fn read() -> Effect {
            Effect::If(
                Cond::HandSpellsAtLeast(1),
                Box::new(Effect::Damage(EffectTarget::EnemyLeader, Value::Const(1))),
            )
        }

        fn random() -> Effect {
            Effect::DamageRandom {
                pool: RandomDamagePool::EnemyFollowersAndLeader,
                amount: 1,
            }
        }

        fn db() -> CardDb {
            let fanfare = |effect| vec![Ability::new(Trigger::Fanfare, effect)];
            let watch = |effect| {
                let played = Watch::on(Event::Played)
                    .by(Actor::Ally)
                    .kind(CardKind::Follower);
                vec![Ability::new(played, effect)]
            };
            let follower = |id, abilities| def(id, CardKind::Follower, 1, abilities);
            let mut db = CardDb::new();
            for card in [
                follower(PLAIN, Vec::new()),
                follower(READ_KIND, fanfare(read())),
                follower(READ_COST, fanfare(Effect::BanishCheapestHandCard)),
                follower(
                    READ_THEN_RANDOM,
                    fanfare(Effect::Seq(vec![read(), random()])),
                ),
                follower(
                    RANDOM_THEN_READ,
                    fanfare(Effect::Seq(vec![random(), read()])),
                ),
                follower(
                    FUSER,
                    vec![
                        Ability::new(Trigger::Fused, Effect::Seq(Vec::new())).choose(
                            ChoiceFilter::FusionMaterial(FusionFilter::Names(
                                CardId::new(PLAIN),
                                CardId::new(PLAIN),
                            )),
                            9,
                        ),
                    ],
                ),
                follower(WATCH_READ, watch(read())),
                follower(WATCH_RANDOM, watch(random())),
                def(
                    CHOOSE_FOLLOWER,
                    CardKind::Spell,
                    1,
                    vec![
                        Ability::new(Trigger::Spell, Effect::Seq(Vec::new()))
                            .choose(ChoiceFilter::AllyHandFollower, 1),
                    ],
                ),
            ] {
                db.insert(card);
            }
            db
        }

        /// 指定した席の手札を置き換え、PPを10にする。`None` は中身の無い札。
        fn set_hand(game: &mut Game, seat: Seat, hand: &[Option<u32>]) {
            let hand = hand
                .iter()
                .map(|card| {
                    let id = game.alloc_id();
                    card.map_or_else(
                        || ReserveCard::unseen(id),
                        |c| ReserveCard::new(id, CardId::new(c)),
                    )
                })
                .collect();
            let player = game.player_mut(seat);
            player.hand = hand;
            player.max_pp = 10;
            player.pp = 10;
        }

        /// 対局を作り、ターンプレイヤーの場と手札を設定する。場のカードは攻撃できる。
        fn table(db: &CardDb, board: &[u32], hand: &[Option<u32>]) -> (Game, Seat) {
            let deck = vec![CardId::new(PLAIN); 30];
            let mut game = Game::new(db, [deck.clone(), deck], 1).expect("a valid deck");
            for _ in 0..2 {
                game.step(db, Action::Mulligan { swap: 0 })
                    .expect("a mulligan");
            }
            let seat = game.active().expect("a turn has started");
            for &card in board {
                set_hand(&mut game, seat, &[Some(card)]);
                pass(db, &mut game, Action::Play { hand: 0 });
            }
            for unit in &mut game.player_mut(seat).board {
                unit.entered_turn = 0;
            }
            set_hand(&mut game, seat, hand);
            (game, seat)
        }

        /// 運の値を与えずに `action` を実行し、通ることを確かめる。
        fn pass(db: &CardDb, game: &mut Game, action: Action) {
            game.step_with_values(db, action, Vec::new())
                .1
                .unwrap_or_else(|error| panic!("{action:?}: {error:?}"));
        }

        /// 手札の先頭をプレイすると失敗し、盤面が変わらないことを確かめる。エラーと `Values` が記録した理由を返す。
        fn failed_play(
            db: &CardDb,
            board: &[u32],
            hand: &[Option<u32>],
        ) -> (StepError, Option<ValuesFailure>) {
            let (mut game, _) = table(db, board, hand);
            let before = game.clone();
            let (answers, result) = game.step_with_values(db, Action::Play { hand: 0 }, Vec::new());
            let error = result.expect_err("the play fails");
            assert_eq!(game, before, "a failed action leaves the board as it was");
            (error, answers.into_failure())
        }

        fn stopped_at_the_unseen_card(db: &CardDb, board: &[u32], hand: &[Option<u32>]) {
            let turn = table(db, board, hand).0.turn;
            assert_eq!(
                failed_play(db, board, hand),
                (StepError::Unseen { turn }, None),
                "board {board:?}, hand {hand:?}"
            );
        }

        #[test]
        fn asking_an_unseen_hand_card_stops_the_action_and_keeps_the_board() {
            let db = db();
            for reader in [READ_KIND, READ_COST] {
                stopped_at_the_unseen_card(&db, &[], &[Some(reader), None]);
            }
        }

        #[test]
        fn a_failure_after_the_turn_passes_reports_the_new_turn() {
            let db = db();
            let deck = vec![CardId::new(PLAIN); 30];
            let mut game = Game::new(&db, [deck.clone(), deck], 1).expect("a valid deck");
            game.step(&db, Action::Mulligan { swap: 0 })
                .expect("a mulligan");
            // 後攻の引き直しを確定すると先攻の最初のターンに入る。
            // 先攻の手札を埋めておき、開始時に引いた札が燃えるときに中身を参照させる。
            while game.player(Seat::First).hand.len() < MAX_HAND {
                let id = game.alloc_id();
                let card = ReserveCard::new(id, CardId::new(PLAIN));
                game.player_mut(Seat::First).hand.push(card);
            }
            let ids: Vec<InstanceId> = (0..game.player(Seat::First).deck.len())
                .map(|_| game.alloc_id())
                .collect();
            let unseen: Vec<ReserveCard> = ids.into_iter().map(ReserveCard::unseen).collect();
            game.player_mut(Seat::First).deck = crate::deck::Deck::from(unseen);
            let values = vec![crate::random::RandomValue::UnseenDeckCard { seat: Seat::First }];
            let before = game.clone();
            let error = game
                .step_with_values(&db, Action::Mulligan { swap: 0 }, values)
                .1
                .expect_err("the opening draw fails");
            assert_eq!(
                error,
                StepError::Unseen {
                    turn: before.turn + 1
                }
            );
            assert_eq!(game, before, "a failed action leaves the board as it was");
        }

        #[test]
        fn actions_that_ask_no_contents_pass_with_an_unseen_card_in_hand() {
            let db = db();
            let (mut game, seat) = table(&db, &[PLAIN], &[Some(PLAIN), None]);
            let attack = Action::Attack {
                attacker: 0,
                target: Target::Leader,
            };
            pass(&db, &mut game, attack);
            pass(&db, &mut game, Action::Play { hand: 0 });
            assert_eq!(game.player(seat).board.len(), 2);
            assert_eq!(game.player(seat).hand.len(), 1);
        }

        #[test]
        fn nothing_after_a_failed_effect_runs() {
            let db = db();
            for (board, card) in [
                (&[][..], READ_THEN_RANDOM),
                (&[WATCH_READ, WATCH_RANDOM][..], PLAIN),
            ] {
                // 中身の無い札が無ければ後続の乱数まで進み、値を要求する。
                assert!(matches!(
                    failed_play(&db, board, &[Some(card)]),
                    (StepError::Stopped, Some(ValuesFailure::Exhausted(_)))
                ));
                stopped_at_the_unseen_card(&db, board, &[Some(card), None]);
            }
        }

        #[test]
        fn values_running_out_before_the_failure_asks_for_the_value() {
            let db = db();
            let error = failed_play(&db, &[], &[Some(RANDOM_THEN_READ), None]);
            assert!(
                matches!(
                    error,
                    (StepError::Stopped, Some(ValuesFailure::Exhausted(_)))
                ),
                "{error:?}"
            );
        }

        #[test]
        fn only_the_candidates_that_ask_an_unseen_card_are_dropped() {
            let db = db();
            // 見える札にフォロワーがいない。中身の無い札が候補になるか判定できない。
            let (game, _) = table(&db, &[], &[Some(CHOOSE_FOLLOWER), None]);
            let (actions, dropped) = game.legal_actions_with_dropped(&db);
            assert!(dropped);
            assert_eq!(game.legal_actions(&db), actions);
            assert_eq!(actions, vec![Action::EndTurn]);

            // 見える札だけで足りるので選択を始められる。
            let hand = [Some(CHOOSE_FOLLOWER), Some(PLAIN), None];
            let (game, _) = table(&db, &[], &hand);
            let (actions, dropped) = game.legal_actions_with_dropped(&db);
            assert!(dropped, "the unseen card cannot be played");
            assert_eq!(
                actions,
                vec![
                    Action::Play { hand: 0 },
                    Action::Play { hand: 1 },
                    Action::EndTurn
                ]
            );

            // 選択対象が無く、中身の無い札のために除外した行動も無い。
            let (game, _) = table(&db, &[], &[Some(CHOOSE_FOLLOWER)]);
            let (actions, dropped) = game.legal_actions_with_dropped(&db);
            assert!(!dropped, "nothing is dropped without an unseen card");
            assert_eq!(actions, vec![Action::EndTurn]);
        }

        #[test]
        fn an_unseen_card_is_dropped_from_the_picks_of_a_choice() {
            let db = db();
            let hand = [Some(CHOOSE_FOLLOWER), Some(PLAIN), Some(PLAIN)];
            let (mut game, seat) = table(&db, &[], &hand);
            pass(&db, &mut game, Action::Play { hand: 0 });
            let (picks, dropped) = game.legal_actions_with_dropped(&db);
            assert!(!dropped);
            assert_eq!(picks.len(), 2);

            // 選ぶ途中で手札の1枚の中身が無くなった盤面。
            let id = game.alloc_id();
            *game.player_mut(seat).hand.last_mut().expect("a hand card") = ReserveCard::unseen(id);
            let (left, dropped) = game.legal_actions_with_dropped(&db);
            assert!(dropped);
            assert_eq!(left, picks[..1]);

            // 候補が中身の無い札だけなら、合法手は1つも無い。選び終えることもできない。
            let id = game.alloc_id();
            game.player_mut(seat).hand[0] = ReserveCard::unseen(id);
            assert_eq!(game.legal_actions_with_dropped(&db), (Vec::new(), true));
            for pick in [Pick::Hand(0), Pick::Hand(1), Pick::Done] {
                assert!(!game.is_legal(&db, Action::Choose(pick)), "{pick:?}");
            }
        }

        #[test]
        fn is_legal_refuses_what_is_dropped_for_an_unseen_card() {
            let db = db();
            let (game, _) = table(&db, &[], &[Some(CHOOSE_FOLLOWER), None]);
            for action in [
                Action::Play { hand: 0 },
                Action::Play { hand: 1 },
                Action::Fuse { hand: 1 },
            ] {
                assert!(!game.is_legal(&db, action), "{action:?}");
            }
            assert!(game.is_legal(&db, Action::EndTurn));

            // 【融合】の素材を1枚選ぶと、残りの素材候補は中身の無い札だけになる。
            let hand = [Some(FUSER), Some(PLAIN), Some(PLAIN)];
            let (mut game, seat) = table(&db, &[], &hand);
            pass(&db, &mut game, Action::Fuse { hand: 0 });
            pass(&db, &mut game, Action::Choose(Pick::Hand(1)));
            let unseen = ReserveCard::unseen(game.alloc_id());
            game.player_mut(seat).hand[2] = unseen;
            assert!(!game.is_legal(&db, Action::Choose(Pick::Hand(2))));
            assert!(game.is_legal(&db, Action::Choose(Pick::Done)));
        }

        #[test]
        fn materials_passed_over_in_a_fusion_are_not_asked() {
            let db = db();
            let hand = [Some(FUSER), Some(PLAIN), Some(PLAIN), Some(PLAIN)];
            let (mut game, seat) = table(&db, &[], &hand);
            pass(&db, &mut game, Action::Fuse { hand: 0 });
            pass(&db, &mut game, Action::Choose(Pick::Hand(2)));

            // 選んだ素材より前の札は、もう候補にならない。
            let unseen = ReserveCard::unseen(game.alloc_id());
            game.player_mut(seat).hand[1] = unseen;
            let (picks, dropped) = game.legal_actions_with_dropped(&db);
            assert!(!dropped);
            assert_eq!(
                picks,
                [Pick::Hand(3), Pick::Done].map(Action::Choose).to_vec()
            );

            // 後ろの札は候補なので、中身を尋ねて落とす。
            let unseen = ReserveCard::unseen(game.alloc_id());
            game.player_mut(seat).hand[3] = unseen;
            let (picks, dropped) = game.legal_actions_with_dropped(&db);
            assert!(dropped);
            assert_eq!(picks, [Action::Choose(Pick::Done)]);
        }
    }
}
