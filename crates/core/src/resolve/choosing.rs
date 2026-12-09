//! 選ぶ段階：候補を集め、能力を働かせ始め、選んだものを記録する。

use alloc::vec::Vec;

use super::{
    Activation, CardDb, CardId, CardKind, ChoiceFilter, Cond, Ctx, Evolution, FAITH_SOURCE,
    FaithGain, Game, GroupRef, HandOrigin, InstanceId, Keywords, Pending, Phase, Pick, Player,
    Queued, ReferentGroups, ReserveCard, ReserveMutation, ReserveZone, Seat, Slot, Tribes, Trigger,
    ViewEvent, activates,
};

use crate::trace::{LeaveTo, Picker, SeatSet, Selector};

impl Game {
    /// `filter` の合法な選択。`picked`・`picked_leader`・`modes` と、能力を持つカード自身（進化・アクト・融合の元）を飛ばす。
    pub(crate) fn candidates(
        &self,
        db: &CardDb,
        seat: Seat,
        filter: ChoiceFilter,
        picked: &[InstanceId],
        picked_leader: bool,
        modes: &[u8],
    ) -> Vec<Pick> {
        let source = self.pending.as_ref().and_then(|p| match &p.activation {
            Activation::Evolve { unit, .. } | Activation::Engage { unit } => Some(*unit),
            Activation::Fuse { card } => Some(*card),
            Activation::Play { .. } => None,
        });
        let me = self.player(seat);
        let opp = self.player(seat.other());
        let fresh = |id: InstanceId| !picked.contains(&id) && Some(id) != source;
        let all = match filter {
            ChoiceFilter::EnemyFollower | ChoiceFilter::EnemyFollowerOrLeader => {
                let mut out: Vec<Pick> = opp
                    .board
                    .iter()
                    .enumerate()
                    .filter(|(_, u)| {
                        u.is_follower() && !u.is_dead() && Self::chosen_by_enemy(u) && fresh(u.id)
                    })
                    .map(|(i, _)| Pick::Enemy(i))
                    .collect();
                if filter == ChoiceFilter::EnemyFollowerOrLeader && !picked_leader {
                    out.push(Pick::EnemyLeader);
                }
                out
            }
            // 2つは言い方が違うだけ：能力を持つカード自身は決して候補にならない。
            ChoiceFilter::OtherAllyFollower | ChoiceFilter::AllyFollower => me
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| u.is_follower() && !u.is_dead() && fresh(u.id))
                .map(|(i, _)| Pick::Ally(i))
                .collect(),
            ChoiceFilter::EnemyFollowerLifeAtMost(n) => opp
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| {
                    u.is_follower()
                        && !u.is_dead()
                        && u.life <= i32::from(n)
                        && Self::chosen_by_enemy(u)
                        && fresh(u.id)
                })
                .map(|(i, _)| Pick::Enemy(i))
                .collect(),
            ChoiceFilter::EnemyDamagedFollower => opp
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| {
                    u.is_follower()
                        && !u.is_dead()
                        && u.life < u.max_life
                        && Self::chosen_by_enemy(u)
                        && fresh(u.id)
                })
                .map(|(i, _)| Pick::Enemy(i))
                .collect(),
            ChoiceFilter::OtherAllyUnevolvedFollower => me
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| {
                    u.is_follower() && !u.is_dead() && u.evolution == Evolution::None && fresh(u.id)
                })
                .map(|(i, _)| Pick::Ally(i))
                .collect(),
            // 「自分の場のカードX 1枚」（(card:10632310)・(card:10932110)・(card:10933110)）。
            // 名前で絞る。
            ChoiceFilter::AllyFollowerNamed(card) => {
                let name = &db.get(card).name;
                me.board
                    .iter()
                    .enumerate()
                    .filter(|(_, u)| {
                        u.is_follower()
                            && !u.is_dead()
                            && db.get(u.card).name == *name
                            && fresh(u.id)
                    })
                    .map(|(i, _)| Pick::Ally(i))
                    .collect()
            }
            // 「自分の場の（タイプ）・フォロワー1枚」（(card:10032110) のゴーレム）。
            ChoiceFilter::AllyFollowerOfTribe(tribe) => me
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| {
                    u.is_follower() && !u.is_dead() && u.tribes(db).matches(tribe) && fresh(u.id)
                })
                .map(|(i, _)| Pick::Ally(i))
                .collect(),
            // 「自分の手札の（タイプ）・フォロワー1枚」（(card:10473110)・(card:10572110)）。
            // コストは現時点での手札のコストで判定する [rule:hand-to-board.copy]。
            ChoiceFilter::AllyHandFollowerOfTribe { tribe, max_cost } => me
                .hand
                .iter()
                .enumerate()
                .filter(|(_, h)| {
                    let def = db.get(h.card);
                    def.kind == CardKind::Follower
                        && def.tribes.matches(tribe)
                        && max_cost.is_none_or(|m| h.cost(def) <= m)
                        && fresh(h.id)
                })
                .map(|(i, _)| Pick::Hand(i))
                .collect(),
            // 「自分の場の元のコストn以上のフォロワー1枚」（(card:90074320)）：コスト変更は無視する。
            ChoiceFilter::AllyFollowerOfOriginalCostAtLeast(n) => me
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| {
                    u.is_follower() && !u.is_dead() && db.get(u.card).cost >= n && fresh(u.id)
                })
                .map(|(i, _)| Pick::Ally(i))
                .collect(),
            // 「場の他のフォロワー1枚」（(card:10534120)）：両方の場。相手側は【オーラ】・【潜伏】を選べない。
            ChoiceFilter::OtherFollower => {
                let mut out: Vec<Pick> = me
                    .board
                    .iter()
                    .enumerate()
                    .filter(|(_, u)| u.is_follower() && !u.is_dead() && fresh(u.id))
                    .map(|(i, _)| Pick::Ally(i))
                    .collect();
                out.extend(
                    opp.board
                        .iter()
                        .enumerate()
                        .filter(|(_, u)| {
                            u.is_follower()
                                && !u.is_dead()
                                && Self::chosen_by_enemy(u)
                                && fresh(u.id)
                        })
                        .map(|(i, _)| Pick::Enemy(i)),
                );
                out
            }
            ChoiceFilter::FusionMaterial(f) => me
                .hand
                .iter()
                .enumerate()
                .filter(|(_, h)| f.matches(db, db.get(h.card)) && fresh(h.id))
                .map(|(i, _)| Pick::Hand(i))
                .collect(),
            ChoiceFilter::AllyCard => me
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| !u.is_dead() && fresh(u.id))
                .map(|(i, _)| Pick::Ally(i))
                .collect(),
            ChoiceFilter::BoardCard => {
                let mut out: Vec<Pick> = me
                    .board
                    .iter()
                    .enumerate()
                    .filter(|(_, u)| !u.is_dead() && fresh(u.id))
                    .map(|(i, _)| Pick::Ally(i))
                    .collect();
                out.extend(
                    opp.board
                        .iter()
                        .enumerate()
                        .filter(|(_, u)| !u.is_dead() && Self::chosen_by_enemy(u) && fresh(u.id))
                        .map(|(i, _)| Pick::Enemy(i)),
                );
                out
            }
            ChoiceFilter::AllyHandFollower
            | ChoiceFilter::AllyHandCard
            | ChoiceFilter::AllyHandSpell
            | ChoiceFilter::AllyHandSpellboost => {
                let kind = match filter {
                    ChoiceFilter::AllyHandFollower => Some(CardKind::Follower),
                    ChoiceFilter::AllyHandSpell => Some(CardKind::Spell),
                    _ => None,
                };
                me.hand
                    .iter()
                    .enumerate()
                    .filter(|(_, h)| kind.is_none_or(|k| db.get(h.card).kind == k) && fresh(h.id))
                    .filter(|(_, h)| {
                        filter != ChoiceFilter::AllyHandSpellboost || db.get(h.card).has_spellboost
                    })
                    .map(|(i, _)| Pick::Hand(i))
                    .collect()
            }
            ChoiceFilter::Mode(n) => (0..n)
                .filter(|m| !modes.contains(m))
                .map(|m| Pick::Mode(usize::from(m)))
                .collect(),
            // 手札にある自分のアミュレット1枚（(card:10161110)）。
            ChoiceFilter::AllyHandAmulet => me
                .hand
                .iter()
                .enumerate()
                .filter(|(_, h)| db.get(h.card).kind == CardKind::Amulet && fresh(h.id))
                .map(|(i, _)| Pick::Hand(i))
                .collect(),
            // 「相手の場のカード1枚」（(card:10204110)）：フォロワーとアミュレット。
            ChoiceFilter::EnemyBoardCard => opp
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| !u.is_dead() && Self::chosen_by_enemy(u) && fresh(u.id))
                .map(|(i, _)| Pick::Enemy(i))
                .collect(),
            // 「場のフォロワー1枚」（(card:10201310)）：両方の場のフォロワー（アミュレットは選べない）。
            // 相手側は【オーラ】・【潜伏】を選べず、この絞り方は `OtherFollower` と同じ。
            ChoiceFilter::BoardFollower => {
                let mut out: Vec<Pick> = me
                    .board
                    .iter()
                    .enumerate()
                    .filter(|(_, u)| u.is_follower() && !u.is_dead() && fresh(u.id))
                    .map(|(i, _)| Pick::Ally(i))
                    .collect();
                out.extend(
                    opp.board
                        .iter()
                        .enumerate()
                        .filter(|(_, u)| {
                            u.is_follower()
                                && !u.is_dead()
                                && Self::chosen_by_enemy(u)
                                && fresh(u.id)
                        })
                        .map(|(i, _)| Pick::Enemy(i)),
                );
                out
            }
            // 相手の場にいる、超進化したフォロワー1枚（(card:10261110)）。
            ChoiceFilter::EnemySuperEvolvedFollower => opp
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| {
                    u.is_follower()
                        && !u.is_dead()
                        && u.evolution == Evolution::SuperEvolved
                        && Self::chosen_by_enemy(u)
                        && fresh(u.id)
                })
                .map(|(i, _)| Pick::Enemy(i))
                .collect(),
            // 「相手の場の攻撃力n以下のフォロワー1枚」（(card:10272120)）：現時点の攻撃力。
            ChoiceFilter::EnemyFollowerAtkAtMost(n) => opp
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| {
                    u.is_follower()
                        && !u.is_dead()
                        && u.atk <= i32::from(n)
                        && Self::chosen_by_enemy(u)
                        && fresh(u.id)
                })
                .map(|(i, _)| Pick::Enemy(i))
                .collect(),
            // 「自分の場の【…】を持つフォロワー1枚」（(card:10262310)）：付与されたキーワードも数える。
            ChoiceFilter::AllyFollowerWithKeyword(kw) => me
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| {
                    u.is_follower() && !u.is_dead() && u.keywords.contains(kw) && fresh(u.id)
                })
                .map(|(i, _)| Pick::Ally(i))
                .collect(),
        };
        Self::restrict_by_choice_lock(opp, all, picked, picked_leader, modes)
    }

    /// 相手の場の `CHOICE_LOCK` を持つフォロワーが候補にいれば、能力の選択は `CHOICE_LOCK` を持つフォロワーだけになる（(card:90074120)）。
    /// 選ぶ所がどこでも、選ぶプレイヤー自身の場でもこの制限が働く。
    /// (card:10201310) では自分の場のフォロワーを選べない 《カードQ&A:10201310》。
    /// 候補に無ければ選択は自由 《カードQ&A:10261110》。1枚選べば、残りは自由 [rule:choose.lock-second-free] 《カードQ&A:90074120》。
    fn restrict_by_choice_lock(
        opp: &Player,
        all: Vec<Pick>,
        picked: &[InstanceId],
        picked_leader: bool,
        modes: &[u8],
    ) -> Vec<Pick> {
        if !picked.is_empty() || picked_leader || !modes.is_empty() {
            return all;
        }
        let locked: Vec<InstanceId> = opp
            .board
            .iter()
            .filter(|u| !u.is_dead() && u.keywords.contains(Keywords::CHOICE_LOCK))
            .map(|u| u.id)
            .collect();
        if locked.is_empty() {
            return all;
        }
        let only_locked: Vec<Pick> = all
            .iter()
            .copied()
            .filter(|pick| match pick {
                Pick::Enemy(i) => opp.board.get(*i).is_some_and(|u| locked.contains(&u.id)),
                Pick::Ally(_) | Pick::Hand(_) | Pick::EnemyLeader | Pick::Mode(_) | Pick::Done => {
                    false
                }
            })
            .collect();
        if only_locked.is_empty() {
            all
        } else {
            only_locked
        }
    }

    pub(super) fn slot_candidates(&self, db: &CardDb, seat: Seat, slot: &Slot) -> Vec<Pick> {
        let all = self.candidates(
            db,
            seat,
            slot.filter,
            &slot.picked,
            slot.picked_leader,
            &slot.modes,
        );
        // 【融合】の素材は直前に選んだ素材より手札の番号が後ろのものだけを選べる。
        // 素材の組が同じなら解決後の盤面は同じで、選んだ順番はどこにも残らない（`finish_activation` は手札の順に積む）。
        // そのため、同じ組に届く順番を1本にするだけ（探索が同じ盤面を順番の数だけ数えないようにする）。
        // 行動の番号・`ACTION_SPACE`・盤面のハッシュは変えない。
        if !matches!(slot.filter, ChoiceFilter::FusionMaterial(_)) {
            return all;
        }
        // 素材を選んでいる間は手札が動かない：`choose`（`record_pick`）は選んだ id を枠に控えるだけで、素材を手札から取り除くのは融合が解決するとき（枠が閉じた後）。
        // だから直前に選んだ素材の現時点の手札の位置を引けば、`Slot` に欄を足さずに「直前の素材より後ろ」を表せる。
        // 盤面のハッシュの形も変えない。
        let Some(&last) = slot.picked.last() else {
            return all; // 1枚目は候補すべて
        };
        let Some(pos) = self.player(seat).hand.iter().position(|h| h.id == last) else {
            return all; // 手札に無い id は控えられない（念のため絞らない）
        };
        all.into_iter()
            .filter(|pick| !matches!(pick, Pick::Hand(i) if *i <= pos))
            .collect()
    }

    pub(crate) fn current_candidates(&self, db: &CardDb, seat: Seat) -> Vec<Pick> {
        let Some(p) = &self.pending else {
            return Vec::new();
        };
        match p.slots.iter().find(|s| !s.is_full()) {
            Some(slot) => self.slot_candidates(db, seat, slot),
            None => Vec::new(),
        }
    }

    /// `activation` について `trigger` の能力を働かせ始める。
    /// 対象を選ばなければならないなら `Phase::Choosing` に入り、そうでなければその場で解決する。
    pub(crate) fn begin_activation(
        &mut self,
        db: &CardDb,
        seat: Seat,
        activation: Activation,
        trigger: Trigger,
    ) {
        let (card, enhance, super_evolving) = match &activation {
            Activation::Play {
                card,
                enhance,
                played_as,
            } => (played_as.unwrap_or(card.card), *enhance, false),
            Activation::Evolve { unit, super_evolve } => {
                let (s, i) = self
                    .find_unit(*unit)
                    .expect("evolving unit is on the board");
                (self.player(s).board[i].card, 0, *super_evolve)
            }
            Activation::Engage { unit } => {
                let (s, i) = self.find_unit(*unit).expect("acting unit is on the board");
                (self.player(s).board[i].card, 0, false)
            }
            Activation::Fuse { card } => {
                let h = self.player(seat).hand.iter().find(|h| h.id == *card);
                (h.expect("fusing card is in the hand").card, 0, false)
            }
        };
        // 選ぶ数は解決するときと同じ値の【奥義】のゲージと元のカードから決める。
        // 選択肢の数に届いていれば、1つだけ選ぶのではなく、すべてを選ぶ（【解放奥義】など） [rule:mode.choose-at-play]。
        let mut ctx = self.eval_ctx(seat, enhance, super_evolving);
        match &activation {
            Activation::Play {
                card, played_as, ..
            } => {
                ctx.gauge =
                    Some(self.player(seat).turns_taken + u32::from(card.state.evolutions_seen));
                ctx.fused_kinds = card.fused_kinds(db);
                // Xはプレイしたカードのスペルブーストを数える。【結晶】のアミュレットの形は新しいカードなので0から。
                ctx.this_spellboosts = match played_as {
                    Some(form) if db.get(*form).kind != CardKind::Spell => 0,
                    _ => card.state.spellboosts,
                };
            }
            Activation::Evolve { unit, .. } | Activation::Engage { unit } => {
                ctx.source = Some(*unit);
                // 場のカードが持つ「これに【融合】した種類」（(card:10933110) の【超進化時】）。
                ctx.fused_kinds = self
                    .find_unit(*unit)
                    .map_or(0, |(s, i)| usize::from(self.player(s).board[i].fused_kinds));
            }
            Activation::Fuse { card: unit } => ctx.source = Some(*unit),
        }
        let def = db.get(card);
        let lost = ctx
            .source
            .is_some_and(|id| self.abilities_lost(db, id, card))
            || (trigger == Trigger::Fanfare
                && def.kind == CardKind::Follower
                && self.follower_fanfare_suppressed(db, seat));
        let mut slots = Vec::new();
        for (ai, ability) in def.card_abilities() {
            if lost || !activates(ability.trigger, trigger, super_evolving) {
                continue;
            }
            for spec in &ability.choices {
                let mut count = self.eval_value(db, &spec.count, &ctx).max(0) as usize;
                let mut modes = Vec::new();
                if let ChoiceFilter::Mode(n) = spec.filter {
                    count = (count + self.mode_count_bonus(db, seat)).min(usize::from(n));
                    if count == usize::from(n) {
                        // 1つだけでなくすべてを選ぶ：決めることが無い。
                        modes = (0..n).collect();
                    }
                }
                slots.push(Slot {
                    ability: ai,
                    filter: spec.filter,
                    count,
                    picked: Vec::new(),
                    picked_leader: false,
                    modes,
                    group: None,
                });
            }
        }
        let fuse_group = match &activation {
            Activation::Fuse { card: target } => self.trace_fuse_target(seat, card, *target),
            _ => None,
        };
        self.pending = Some(Pending {
            activation,
            slots,
            fuse_group,
        });
        self.advance_choosing(db, seat);
    }

    /// 【融合】の対象を `Pick` として積む。種類は公開、個体は持ち主だけが知る [rule:fusion.revealed]。
    fn trace_fuse_target(
        &mut self,
        seat: Seat,
        card: CardId,
        target: InstanceId,
    ) -> Option<GroupRef> {
        let turn = self.turn;
        // 真の候補は合法手の判定と同じ。素材の条件は個体によらないので、同じ種類なら同じ結果になる。
        let candidates: Vec<InstanceId> = if self.history.verifies() {
            self.player(seat)
                .hand
                .iter()
                .filter(|h| h.card == card && h.state.fused_turn != turn)
                .map(|h| h.id)
                .collect()
        } else {
            Vec::new()
        };
        self.trace_pick(
            Selector::FuseTarget { seat, card, turn },
            Picker::Player(seat),
            &[target],
            SeatSet::of(seat),
            None,
            &candidates,
            true,
        )
    }

    pub(crate) fn choose(&mut self, db: &CardDb, seat: Seat, pick: Pick) {
        self.record_pick(db, seat, pick);
        self.advance_choosing(db, seat);
    }

    /// 枠 `index` で選んだ手札のカードを `Pick` として積む。
    /// `from` は実際の候補と同じ集合になるよう、能力の発生源と、同じ枠で既に選んだ個体を除く。
    fn trace_choice(
        &mut self,
        db: &CardDb,
        seat: Seat,
        index: usize,
        id: InstanceId,
        picked_before: &[InstanceId],
    ) {
        let pending = self.pending.as_ref().expect("choosing without a pending");
        let slot = &pending.slots[index];
        if !slot.filter.picks_reserve() {
            return;
        }
        let from = Self::choice_selector(pending, index, seat);
        // 真の候補（`Game::candidates` の手札の分）。検証のときにだけ作る。
        let candidates: Vec<InstanceId> = if self.history.verifies() {
            self.candidates(db, seat, slot.filter, picked_before, false, &[])
                .into_iter()
                .filter_map(|pick| match pick {
                    Pick::Hand(i) => self.player(seat).hand.get(i).map(|h| h.id),
                    _ => None,
                })
                .collect()
        } else {
            Vec::new()
        };
        let required = matches!(
            &pending.activation,
            Activation::Play { card, played_as, .. }
                if db.get(played_as.unwrap_or(card.card)).kind == CardKind::Spell
        );
        let group = self.trace_pick(
            from,
            Picker::Player(seat),
            &[id],
            SeatSet::of(seat),
            slot.group,
            &candidates,
            required,
        );
        if let Some(pending) = self.pending.as_mut() {
            pending.slots[index].group = group;
        }
    }

    /// 枠 `index` の手札の候補の記録の当て先。
    fn choice_selector(pending: &Pending, index: usize, seat: Seat) -> Selector {
        let slot = &pending.slots[index];
        let mut exclude: Vec<Selector> = Vec::new();
        if let Some(group) = slot.group {
            exclude.push(Selector::Group(group));
        }
        // 【融合】の素材からは、融合するカード自身を選べない。
        if let Some(group) = pending.fuse_group {
            exclude.push(Selector::Group(group));
        }
        Selector::Choice {
            seat,
            zone: ReserveZone::Hand,
            filter: slot.filter,
            exclude,
        }
    }

    /// 手札の候補が無くて1枚も選ばずに閉じた枠を、空の `Pick` として積む。選んだかどうかは持ち主だけが知る [rule:choose.hand-hidden]。
    /// 後の段の操作の当て先もこのまとまりになるので、出来事の数と番号が揃う。
    fn trace_empty_choice(&mut self, seat: Seat, index: usize) {
        let pending = self.pending.as_ref().expect("choosing without a pending");
        let slot = &pending.slots[index];
        if !slot.filter.picks_reserve() || slot.group.is_some() {
            return;
        }
        let from = Self::choice_selector(pending, index, seat);
        let group = self.trace_pick(
            from,
            Picker::Player(seat),
            &[],
            SeatSet::of(seat),
            None,
            &[],
            false,
        );
        if let Some(pending) = self.pending.as_mut() {
            pending.slots[index].group = group;
        }
    }

    /// `pick` を最初の空いた枠に記録し、選ぶのを進めない。対局ではいつも [`Self::choose`] を通る。
    /// テストは `Game::legal_actions` に存在しない【融合】の順番をたどる（選ぶ順番は正規化してある）。
    ///
    /// 隠れた領域のカードを選ぶ枠では、選んだ時点で `Pick` を積む。
    /// `from` は実際の候補と同じ集合になるよう、能力の発生源と、同じ枠で既に選んだ個体を除く。
    pub(super) fn record_pick(&mut self, db: &CardDb, seat: Seat, pick: Pick) {
        let id = match pick {
            Pick::Enemy(i) => Some(self.player(seat.other()).board[i].id),
            Pick::Ally(i) => Some(self.player(seat).board[i].id),
            Pick::Hand(i) => Some(self.player(seat).hand[i].id),
            Pick::EnemyLeader | Pick::Mode(_) | Pick::Done => None,
        };
        let index = self
            .pending
            .as_ref()
            .expect("choosing without a pending activation")
            .slots
            .iter()
            .position(|s| !s.is_full())
            .expect("choosing with no open slot");
        let pending = self.pending.as_mut().expect("choosing without a pending");
        let slot = &mut pending.slots[index];
        let picked_before = slot.picked.clone();
        match (pick, id) {
            (Pick::EnemyLeader, _) => slot.picked_leader = true,
            (Pick::Mode(m), _) => slot.modes.push(m as u8),
            // 【融合】：素材は足りた。枠は選んだものを取る。
            (Pick::Done, _) => slot.count = slot.picked.len(),
            (_, Some(id)) => slot.picked.push(id),
            (_, None) => unreachable!("board and hand picks have an id"),
        }
        if let Some(id) = id
            && matches!(pick, Pick::Hand(_))
        {
            self.trace_choice(db, seat, index, id, &picked_before);
        }
    }

    /// 埋まった枠を飛ばし、候補の残っていない枠を閉じる。空いた枠が無くなれば解決する。
    pub(super) fn advance_choosing(&mut self, db: &CardDb, seat: Seat) {
        loop {
            let open = {
                let p = self.pending.as_ref().expect("pending activation");
                p.slots.iter().position(|s| !s.is_full())
            };
            let Some(idx) = open else { break };
            let slot = &self.pending.as_ref().unwrap().slots[idx];
            if !self.slot_candidates(db, seat, slot).is_empty() {
                self.phase = Phase::Choosing(seat);
                return;
            }
            // 対象が足りない：選べるだけ選び、残りは不発 [rule:choose.fanfare-partial]。
            self.trace_empty_choice(seat, idx);
            let p = self.pending.as_mut().unwrap();
            let s = &mut p.slots[idx];
            s.count = s.picked.len() + usize::from(s.picked_leader) + s.modes.len();
        }
        self.phase = Phase::Main(seat);
        self.finish_activation(db, seat);
    }

    pub(super) fn finish_activation(&mut self, db: &CardDb, seat: Seat) {
        let Pending {
            activation,
            slots,
            fuse_group,
        } = self.pending.take().expect("pending activation");
        // 選んだ手札のカードのまとまり（枠ごと。`Pick` は選んだ時点で積んである）。後の段の操作はそのまとまりを当て先にする。
        let slot_groups: Vec<Option<GroupRef>> = slots.iter().map(|slot| slot.group).collect();
        // 同じ働かせ方の後の能力の「それ」：前の枠が選んだカード。
        // どの能力も解決する前に取り出しておく（【超進化時】が働く前に【進化時】が選んだフォロワーを消滅させることがある）。
        let slot_cards: Vec<(usize, Vec<CardId>)> = slots
            .iter()
            .map(|s| {
                (
                    s.ability,
                    s.picked.iter().filter_map(|&id| self.card_of(id)).collect(),
                )
            })
            .collect();
        // 選んだときの持ち主と種類。解決の段が場を変えても読める（`Cond::ChoseAlly`）。
        let slot_ally_kinds: Vec<(usize, Vec<CardKind>)> = slots
            .iter()
            .map(|s| {
                let board = &self.player(seat).board;
                let kinds = s
                    .picked
                    .iter()
                    .filter_map(|&id| board.iter().find(|u| u.id == id).map(|u| u.kind))
                    .collect();
                (s.ability, kinds)
            })
            .collect();
        // 対象は財宝カードのプレイ時、または【融合】したとき（(card:10323110)・(card:10324122)）。
        // コストが変化したフォロワーのプレイ時（(card:10332210)）も対象。
        // どちらもプレイ・融合した時点のクレストと場のカードを参照する。
        // プレイしたカードが場に出る前の一覧なので、カード自身は含まれない。
        // 解決はプレイ・融合したカードの能力の後。
        let (loot_action, cost_changed_follower) = match &activation {
            Activation::Play {
                card, played_as, ..
            } => {
                let played = played_as.unwrap_or(card.card);
                let form = db.get(played);
                let own = db.get(card.card);
                (
                    form.tribes.matches(Tribes::LOOT),
                    form.kind == CardKind::Follower && card.cost(own) != own.cost,
                )
            }
            Activation::Fuse { .. } => {
                // 【融合】は一度の行動で1回（財宝を2枚融合しても-1） [rule:play.loot-or-fused]。
                let loot = slots
                    .iter()
                    .flat_map(|s| s.picked.iter().copied())
                    .any(|id| {
                        self.player(seat)
                            .hand
                            .iter()
                            .any(|h| h.id == id && db.get(h.card).tribes.matches(Tribes::LOOT))
                    });
                (loot, false)
            }
            Activation::Evolve { .. } | Activation::Engage { .. } => (false, false),
        };
        // どちらのトリガーも働かないカードが多いので、一覧は要るときだけ作る。
        let play_watchers = if loot_action || cost_changed_follower {
            self.watchers(seat)
        } else {
            Vec::new()
        };
        let mut this_cost = None;
        let mut rally = None;
        let mut gauge = None;
        let mut fused_cost = 0;
        let fused_kinds;
        // 融合の素材にアミュレットがあったか（アミュレットを素材にした融合の見張り）。
        let mut fused_amulet = false;
        // このカードのスペルブースト回数をプレイした時点で読む（X用）。
        let mut this_spellboosts = 0;
        // プレイしたスペルが墓場に残すカード（【アクセラレート】ではプレイした形ではなくカード自身）。
        let mut cemetery_card = None;
        let (card, source, enhance, super_evolving, trigger) = match activation {
            Activation::Fuse { card: target } => {
                // 素材は墓場に行かずに手札を離れる [rule:fusion.definition]。消滅として数える。
                let materials: Vec<InstanceId> = slots
                    .iter()
                    .flat_map(|s| s.picked.iter().copied())
                    .collect();
                let turn = self.turn;
                let p = self.player_mut(seat);
                let (gone, kept): (Vec<ReserveCard>, Vec<ReserveCard>) =
                    core::mem::take(&mut p.hand)
                        .into_iter()
                        .partition(|h| materials.contains(&h.id));
                p.hand = kept;
                for h in &gone {
                    fused_cost += i32::from(h.cost(db.get(h.card)));
                    p.banished.push(h.card);
                }
                fused_amulet = gone.iter().any(|h| db.get(h.card).kind == CardKind::Amulet);
                let fused_cards: Vec<CardId> = gone.iter().map(|h| h.card).collect();
                let gone_cards: Vec<(InstanceId, CardId)> =
                    gone.iter().map(|h| (h.id, h.card)).collect();

                // 素材の個体も種類も、融合したプレイヤーだけが知る。消滅に加わる順（手札の並び）で積む [rule:fusion.revealed]。
                self.trace_leave(
                    seat,
                    LeaveTo::Banished,
                    ReserveZone::Hand,
                    &gone_cards,
                    SeatSet::of(seat),
                    SeatSet::of(seat),
                );
                if !gone_cards.is_empty() {
                    self.record(|| ViewEvent::HandReduced {
                        seat,
                        count: gone_cards.len(),
                    });
                }
                self.mutate_reserve(
                    db,
                    fuse_group.map(Selector::Group),
                    &[target],
                    ReserveMutation::Fuse {
                        materials: fused_cards,
                        turn,
                    },
                );
                let t = self
                    .player_mut(seat)
                    .hand
                    .iter()
                    .find(|h| h.id == target)
                    .expect("fusing card is in the hand");
                fused_kinds = t.fused_kinds(db);
                (t.card, Some(target), 0, false, Trigger::Fused)
            }
            Activation::Play {
                mut card,
                enhance,
                played_as,
            } => {
                rally = Some(self.player(seat).followers_entered);
                gauge = Some(self.player(seat).turns_taken + u32::from(card.state.evolutions_seen));
                fused_kinds = card.fused_kinds(db);
                cemetery_card = Some(card.card);
                let def = db.get(card.card);
                this_cost = Some(card.cost(def));
                this_spellboosts = card.state.spellboosts;
                let mut cid = card.card;
                if let Some(form) = played_as {
                    // 【アクセラレート】／【結晶】：プレイした形が解決する。
                    // スペルの形はカード自身を墓場に送り、アミュレットの形はその形の新しいカードとして場に出る（手札での変化はかからない）。
                    this_cost = Some(db.get(form).cost);
                    cid = form;
                    if db.get(form).kind != CardKind::Spell {
                        card = ReserveCard::new(card.id, form);
                        this_spellboosts = 0;
                    }
                }
                match db.get(cid).kind {
                    CardKind::Spell => (cid, None, enhance, false, Trigger::Spell),
                    CardKind::Follower | CardKind::Amulet => {
                        // 手札から場へ出るので、新しいIDのユニットになる。
                        let id = self.enter_board_played(db, seat, card);
                        (cid, Some(id), enhance, false, Trigger::Fanfare)
                    }
                    CardKind::Crest => unreachable!("crests are never played"),
                }
            }
            Activation::Evolve { unit, super_evolve } => {
                let (s, i) = self.find_unit(unit).expect("evolving unit is on the board");
                let u = &self.player(s).board[i];
                // 以前にこのカードへ融合していたかを場のカードから読む（手札から引き継いでいる）。
                fused_kinds = usize::from(u.fused_kinds);
                (u.card, Some(unit), 0, super_evolve, Trigger::Evolve)
            }
            Activation::Engage { unit } => {
                let (s, i) = self.find_unit(unit).expect("acting unit is on the board");
                let u = &self.player(s).board[i];
                fused_kinds = usize::from(u.fused_kinds);
                let card = u.card;
                let cost = db
                    .get(card)
                    .engage_cost()
                    .expect("the card has an engage cost");
                (card, Some(unit), 0, false, Trigger::Engage(cost))
            }
        };

        // 自分がスペルをプレイしたとき・【エンハンス】でカードをプレイしたとき：カードをプレイした時点で持っていたクレスト（持った順）。
        // カード自身の能力の後に処理待ちに積む [rule:play.spell-played] [rule:play.enhance-played]。
        let crest_watchers: Vec<(InstanceId, CardId)> = if trigger == Trigger::Spell || enhance > 0
        {
            self.player(seat)
                .leader_area
                .crests
                .iter()
                .map(|c| (c.id, c.card))
                .collect()
        } else {
            Vec::new()
        };
        // 自分が【エンハンス】でカードをプレイしたとき：カードをプレイした時点で信仰が得ていた能力。
        // クレストと場のカードより先に処理待ちに積む [rule:faith.enhanced-play-before-crest]。
        let faith_watchers: Vec<(CardId, u8)> =
            if enhance > 0 && matches!(trigger, Trigger::Spell | Trigger::Fanfare) {
                self.player(seat)
                    .leader_area
                    .faiths
                    .iter()
                    .flat_map(|f| f.granted.iter().copied())
                    .filter(|&(c, a)| {
                        db.get(c).abilities[usize::from(a)].trigger == Trigger::EnhancedPlay
                    })
                    .collect()
            } else {
                Vec::new()
            };
        // スペルをプレイしたとき：スペルをプレイした時点にあった場のカード。
        // カード自身の能力の後に処理待ちに積む [rule:play.spell-played] [rule:play.spell-played-order]。
        // クレストは【エンハンス】のプレイと同じ段にして、持った順に積む（`crest_watchers`）。
        let spell_watchers: Vec<(InstanceId, CardId)> = if trigger == Trigger::Spell {
            self.player(seat)
                .board
                .iter()
                .filter(|u| !u.is_dead())
                .map(|u| (u.id, u.card))
                .collect()
        } else {
            Vec::new()
        };

        // `Trigger::AllyCardPlayed`：その時点にあったクレストと場のカード。
        // 出したカードの能力の後に積む（場に出たばかりのプレイしたカード自身は働かない）。
        let card_played_watchers: Vec<(InstanceId, CardId)> =
            if matches!(trigger, Trigger::Spell | Trigger::Fanfare) {
                let p = self.player(seat);
                p.leader_area
                    .crests
                    .iter()
                    .map(|c| (c.id, c.card))
                    .chain(
                        p.board
                            .iter()
                            .filter(|u| !u.is_dead() && Some(u.id) != source)
                            .map(|u| (u.id, u.card)),
                    )
                    .collect()
            } else {
                Vec::new()
            };
        // 同じ元のコストのカードが場にあるかは、プレイしたカードの能力が働く前に決める（《カードQ&A:10503210》）。
        let same_cost_on_board = matches!(trigger, Trigger::Spell | Trigger::Fanfare)
            && [Seat::First, Seat::Second]
                .into_iter()
                .flat_map(|s| self.player(s).board.iter())
                .any(|u| {
                    !u.is_dead() && Some(u.id) != source && db.get(u.card).cost == db.get(card).cost
                });
        let played_hand: Option<Vec<(InstanceId, CardId)>> =
            matches!(trigger, Trigger::Spell | Trigger::Fanfare).then(|| {
                self.player(seat)
                    .hand
                    .iter()
                    .map(|h| (h.id, h.card))
                    .collect()
            });

        // スペルをプレイしたときのスペルブースト：その時点の手札すべてが1回。
        // 回数はこの時点で増やし、【スペルブースト時】は処理待ちに積んで、スペルの能力の後に働く [rule:spellboost.queued]。
        // このスペルで引いたカードは受けない [rule:spellboost.new-cards-not-boosted]。
        // プレイと融合は別の経路なので、融合してもスペルブーストは進まない [rule:fusion.no-spellboost]。
        if trigger == Trigger::Spell {
            let hand = played_hand.as_deref().expect("a spell has a hand snapshot");
            self.spellboost_played_hand(db, seat, hand);
        }

        let def = db.get(card);
        // 能力をすべて失ったユニットは【進化時】無しで進化する（アクトもできない）。
        // 【ファンファーレ】が働かないフォロワーかは、そのフォロワーをプレイするときに判定する。
        let lost = source.is_some_and(|id| self.abilities_lost(db, id, card))
            || (trigger == Trigger::Fanfare
                && def.kind == CardKind::Follower
                && self.follower_fanfare_suppressed(db, seat));
        // プレイした時点で決める条件 [rule:cond.highlander-at-play]。
        // どの能力が働くよりも前に、働くすべての能力の分を判定し、再実行の段もこの答えを読む。
        let at_play: Vec<(usize, bool)> = if matches!(trigger, Trigger::Spell | Trigger::Fanfare) {
            let probe = self.eval_ctx(seat, enhance, super_evolving);
            def.card_abilities()
                .filter(|(_, ability)| activates(ability.trigger, trigger, super_evolving))
                .flat_map(|(_, ability)| ability.effect.at_play_conds())
                .map(|c| {
                    (
                        core::ptr::from_ref::<Cond>(c) as usize,
                        self.eval_cond(db, c, &probe),
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        // 同じ発動の前の能力が加えたカード（`Target::AddedThisActivation`）。発動の外へは持ち越さない。
        let mut activation_added: Vec<InstanceId> = Vec::new();
        for (ai, ability) in def.card_abilities() {
            if lost || !activates(ability.trigger, trigger, super_evolving) || self.is_over() {
                continue;
            }
            let own: Vec<&Slot> = slots.iter().filter(|s| s.ability == ai).collect();
            let chosen_groups: Vec<Option<GroupRef>> = slots
                .iter()
                .enumerate()
                .filter(|(_, s)| s.ability == ai)
                .map(|(i, _)| slot_groups[i])
                .collect();
            let chosen = own.iter().map(|s| s.picked.clone()).collect();
            let chosen_leader = own.iter().map(|s| s.picked_leader).collect();
            let modes = own.iter().flat_map(|s| s.modes.iter().copied()).collect();
            // 同じ働かせ方の後の能力の「それ」：前の能力が選んだもの。
            let activation_chosen: Vec<CardId> = slot_cards
                .iter()
                .filter(|(a, _)| *a < ai)
                .flat_map(|(_, cards)| cards.iter().copied())
                .collect();
            let mut ctx = Ctx {
                controller: seat,
                source,
                enhance,
                gauge,
                super_evolving,
                chosen,
                chosen_ally_kinds: slot_ally_kinds
                    .iter()
                    .filter(|(a, _)| *a == ai)
                    .map(|(_, kinds)| kinds.clone())
                    .collect(),
                chosen_cards: slot_cards
                    .iter()
                    .filter(|(a, _)| *a == ai)
                    .map(|(_, cards)| cards.clone())
                    .collect(),
                chosen_leader,
                modes,
                referents: ReferentGroups::default(),
                subject: None,
                discarded: Vec::new(),
                overflow_cost: 0,
                last_healed: 0,
                this_cost,
                source_card: Some(card),
                source_options_used: None,
                rally,
                fused_cost,
                fused_kinds,
                remembered: Vec::new(),
                returned: 0,
                gone: None,
                this_spellboosts,
                settled: at_play.clone(),
                faith_split: [0; 3],
                destroyed: 0,
                deck_banished: 0,
                fanfare_activated: 0,
                activation_chosen,
                activation_added: activation_added.clone(),
                activation_added_at: None,
                source_selector: fuse_group.map(Selector::Group),
                reserve_at: None,
                chosen_groups,
                added_group: None,
                remembered_at: None,
                last_pick: None,
            };
            self.exec(db, &ability.effect, &mut ctx);
            // この能力が加えたカードを、同じ発動の後の能力へ渡す。
            activation_added.extend_from_slice(ctx.referents.added_all());
        }

        if trigger == Trigger::Spell {
            let card = cemetery_card.expect("a played spell has a card to put in the cemetery");
            self.player_mut(seat).send_to_cemetery();
            self.record(|| ViewEvent::PutInCemetery { seat, card });
        }
        // 信仰の段：このプレイの信仰値の+1、次にこのプレイの前に信仰が得ていた能力。
        // プレイしたカードの能力の後 [rule:faith.same-trigger] [rule:faith.enhanced-after-played] [rule:faith.step-order]。
        // 同じ契機のクレストと場のカードの能力より先 [rule:faith.enhanced-play-before-crest]。
        if matches!(trigger, Trigger::Spell | Trigger::Fanfare) {
            if enhance > 0 {
                self.queue_faith_gain(db, seat, FaithGain::EnhancedPlay);
            }
            // モードをいくつ選んでも+1 [rule:faith.increase]。
            if slots.iter().any(|s| !s.modes.is_empty()) {
                self.queue_faith_gain(db, seat, FaithGain::ModePlay);
            }
        }
        for (card, ability) in faith_watchers {
            self.enqueue(
                db,
                Queued {
                    controller: seat,
                    source: FAITH_SOURCE,
                    card,
                    ability: usize::from(ability),
                    super_evolving: false,
                    subject: None,
                    cost: None,
                    gone: None,
                },
            );
        }
        // クレスト：スペルをプレイしたときの能力と【エンハンス】でプレイしたときの能力を同じ段に、持った順に積む。
        // 場のカードはクレストの後 [rule:play.spell-played-order] [rule:crest.stage-order]。
        for (id, crest) in crest_watchers {
            if !self
                .player(seat)
                .leader_area
                .crests
                .iter()
                .any(|c| c.id == id)
            {
                continue;
            }
            if trigger == Trigger::Spell {
                self.queue_spell_played(db, seat, id, crest, card);
            }
            if enhance > 0 {
                self.queue_triggers(db, seat, id, crest, Trigger::EnhancedPlay, false);
            }
        }
        for (id, watcher) in spell_watchers {
            let alive = self
                .find_unit(id)
                .is_some_and(|(s, i)| !self.player(s).board[i].is_dead());
            if alive {
                self.queue_spell_played(db, seat, id, watcher, card);
            }
        }
        if same_cost_on_board {
            for (id, watcher) in card_played_watchers {
                self.queue_triggers(
                    db,
                    seat,
                    id,
                    watcher,
                    Trigger::AllyCardPlayedSameCostOnBoard,
                    false,
                );
            }
        }
        // 手札で働く、自分のカードのプレイ時の能力：カードをプレイした時点で持っていた手札のカード。
        // カード自身の能力と、先に積んだ見張りの後 [rule:in-hand.card-played]。
        if let Some(hand) = played_hand {
            self.queue_hand_triggers(db, seat, Some(hand), None, HandOrigin::CardPlayed);
        }
        // 財宝カードのプレイ時、または【融合】したとき、コストが変化したフォロワーのプレイ時：プレイ・融合した時点のクレストと場のカードを積む。
        // プレイ・融合したカードの能力の後 [rule:play.loot-or-fused]。
        if loot_action {
            for &(id, watcher) in &play_watchers {
                self.queue_triggers(db, seat, id, watcher, Trigger::LootPlayedOrFused, false);
            }
        }
        if cost_changed_follower {
            for &(id, watcher) in &play_watchers {
                self.queue_triggers(
                    db,
                    seat,
                    id,
                    watcher,
                    Trigger::AllyFollowerPlayedCostChanged,
                    false,
                );
            }
        }
        if matches!(trigger, Trigger::Engage(_)) {
            // そのターンにアクトしたアミュレットの記録に残す。タイプごとに数える条件が読む [rule:act.this-turn]。
            let tribes = db.get(card).tribes;
            let p = self.player_mut(seat);
            p.engaged_amulets_this_turn = p.engaged_amulets_this_turn.union(tribes);
            p.engaged_amulet_this_turn = true;
            self.queue_amulet_engaged(db, seat, card);
        }
        // 「自分が【融合】したとき」（(card:10173210)）：融合した時点のクレストと場のカード。
        // 融合したカード自身の「これに【融合】したとき」の後 [rule:fusion.ally-fused]。
        if trigger == Trigger::Fused {
            self.queue_ally_fused(db, seat, fused_amulet);
        }
        if trigger == Trigger::Evolve {
            let id = source.expect("evolve has a source");
            self.after_evolution(db, seat, id, card, super_evolving);
        }
        self.collect_deaths(db);
        self.drain_queue(db);
    }
}

#[cfg(test)]
mod tests {
    use alloc::collections::BTreeMap;
    use alloc::collections::BTreeSet;
    use alloc::format;
    use alloc::vec;
    // 【融合】の素材は「直前に選んだ素材より後ろ」の手札だけを選べる。
    // それでも届く盤面は変わらない（選んだ順番は盤面に残らない）ことを、すべての順番で確かめる。
    // 正しくない順番は `legal_actions` に出ないので、合法かどうかの確認を通らない `Game::record_pick` でたどる。

    use super::*;
    use crate::Action;
    use crate::action::ActionError;
    use crate::card::CardDef;
    use crate::effect::{Ability, Effect, FusionFilter};

    /// テストが手で書くIDの下限。
    const TEST_ID_BASE: u32 = 1 << 31;

    /// テストの番号 `n` の個体ID。`Game::alloc_id` が1回の対局の中で振るIDは `1 << 31` に届かないので、エンジンのIDと重ならない。
    fn test_id(n: u32) -> InstanceId {
        InstanceId(TEST_ID_BASE + n)
    }

    const FILLER: u32 = 1;
    /// 【融合】カード：素材は手札のどれでもよい。
    const FUSER: u32 = 100;
    /// 【融合】フォロワー・カード：素材はフォロワーだけ。
    const FUSER_FOLLOWERS: u32 = 101;
    const FOLLOWER_A: u32 = 201;
    const FOLLOWER_B: u32 = 202;
    const SPELL_C: u32 = 203;
    const AMULET_D: u32 = 204;
    /// 「自分の手札2枚を捨てる」：【融合】ではない手札の選択。
    const DISCARD_TWO: u32 = 205;

    fn def(id: u32, kind: CardKind, cost: u8, abilities: Vec<Ability>) -> CardDef {
        CardDef {
            id: CardId::new(id),
            name: format!("fusion order test {id}"),
            kind,
            cost,
            atk: 1,
            life: 1,
            abilities,
            ..Default::default()
        }
    }

    /// 【融合】カード（`kind` が `Some` ならその種類だけ）と、このカードへの融合で働く能力
    fn fusion(kind: Option<CardKind>) -> Ability {
        Ability::new(Trigger::Fused, Effect::Seq(Vec::new())).choose(
            ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                kind,
                class: None,
                tribe: Tribes::NONE,
            }),
            9,
        )
    }

    fn fusion_db() -> CardDb {
        let mut db = CardDb::new();
        for card in [
            def(FILLER, CardKind::Follower, 1, Vec::new()),
            def(FUSER, CardKind::Follower, 3, vec![fusion(None)]),
            def(
                FUSER_FOLLOWERS,
                CardKind::Follower,
                3,
                vec![fusion(Some(CardKind::Follower))],
            ),
            def(FOLLOWER_A, CardKind::Follower, 1, Vec::new()),
            def(FOLLOWER_B, CardKind::Follower, 2, Vec::new()),
            def(SPELL_C, CardKind::Spell, 1, Vec::new()),
            def(AMULET_D, CardKind::Amulet, 1, Vec::new()),
            def(
                DISCARD_TWO,
                CardKind::Spell,
                0,
                vec![
                    Ability::new(Trigger::Spell, Effect::Seq(Vec::new()))
                        .choose(ChoiceFilter::AllyHandCard, 2),
                ],
            ),
        ] {
            db.insert(card);
        }
        db
    }

    /// `hand` をその順に持つ `Phase::Main(First)`（デッキはすべて `FILLER`）。
    fn game(db: &CardDb, hand: &[u32]) -> Game {
        let decks = [vec![CardId::new(FILLER); 30], vec![CardId::new(FILLER); 30]];
        let mut g = Game::new(db, decks, 9).expect("the decks are valid");
        g.step(db, Action::Mulligan { swap: 0 }).expect("mulligan");
        g.step(db, Action::Mulligan { swap: 0 }).expect("mulligan");
        assert_eq!(g.phase, Phase::Main(Seat::First));
        let me = &mut g.players[Seat::First.index()];
        me.hand = hand
            .iter()
            .enumerate()
            .map(|(i, &card)| ReserveCard::new(test_id(900 + i as u32), CardId::new(card)))
            .collect();
        me.max_pp = 10;
        me.pp = 10;
        g
    }

    fn hand_cards(g: &Game) -> Vec<u32> {
        g.players[Seat::First.index()]
            .hand
            .iter()
            .map(|h| h.card.raw())
            .collect()
    }

    /// 素材n枚でたどる順番の数（非空の組すべての順列 = Σ_{k=1..n} P(n,k)）。
    fn order_count(n: usize) -> usize {
        (1..=n).map(|k| (n - k + 1..=n).product::<usize>()).sum()
    }

    fn factorial(n: usize) -> usize {
        (1..=n).product()
    }

    fn permutations(items: &[usize]) -> Vec<Vec<usize>> {
        if items.is_empty() {
            return vec![Vec::new()];
        }
        let mut out = Vec::new();
        for (i, &first) in items.iter().enumerate() {
            let mut rest = items.to_vec();
            rest.remove(i);
            for tail in permutations(&rest) {
                out.push(core::iter::once(first).chain(tail).collect());
            }
        }
        out
    }

    /// 非空の組すべてを、すべての順番で選ぶ列。
    fn all_orders(candidates: &[usize]) -> Vec<Vec<usize>> {
        (1..1usize << candidates.len())
            .flat_map(|mask| {
                let subset: Vec<usize> = (0..candidates.len())
                    .filter(|i| mask & (1 << i) != 0)
                    .map(|i| candidates[i])
                    .collect();
                permutations(&subset)
            })
            .collect()
    }

    /// `order` の順番で素材を選び、確定した後（`Pick::Done`）の盤面を返す。
    /// `order` は手札の番号で受け取り、`record_pick` は合法かどうかを参照しない（正規化した順番以外もたどる）。
    fn settle(db: &CardDb, hand: &[u32], fuser: usize, order: &[usize]) -> Game {
        let mut g = game(db, hand);
        g.step(db, Action::Fuse { hand: fuser }).expect("fuse");
        let hand_before = hand_cards(&g);
        for &i in order {
            g.record_pick(db, Seat::First, Pick::Hand(i));
            assert_eq!(
                hand_cards(&g),
                hand_before,
                "the hand order does not change while materials are picked"
            );
        }
        g.step(db, Action::Choose(Pick::Done)).expect("done");
        assert_eq!(g.phase, Phase::Main(Seat::First), "{order:?}");
        assert!(g.pending.is_none(), "{order:?}");
        g
    }

    /// すべての順番（合法の確認を通らない）と、正規化した順番（合法手だけ）で素材を選び、組ごとの確定後の盤面を返す。
    /// 両方の行き先が一致することをこの関数で確かめる。
    fn boards_by_subset(
        db: &CardDb,
        hand: &[u32],
        fuser: usize,
        candidates: &[usize],
    ) -> BTreeMap<Vec<usize>, Game> {
        let orders = all_orders(candidates);
        assert_eq!(
            orders.len(),
            order_count(candidates.len()),
            "every order is walked ({} materials)",
            candidates.len()
        );

        // 1) すべての順番で選んだときの、確定の後の盤面。
        let mut boards: BTreeMap<Vec<usize>, Game> = BTreeMap::new();
        let mut counts: BTreeMap<Vec<usize>, usize> = BTreeMap::new();
        for order in &orders {
            let settled = settle(db, hand, fuser, order);
            let mut key = order.clone();
            key.sort_unstable();
            match boards.get(&key) {
                Some(first) => {
                    assert_eq!(
                        &settled, first,
                        "{order:?}: the pick order changes the board"
                    );
                    assert_eq!(settled.state_hash(), first.state_hash(), "{order:?}");
                }
                None => {
                    boards.insert(key.clone(), settled);
                }
            }
            *counts.entry(key).or_default() += 1;
        }
        assert_eq!(boards.len(), (1usize << candidates.len()) - 1);
        for (key, n) in &counts {
            assert_eq!(
                *n,
                factorial(key.len()),
                "{key:?}: every order of the set is there"
            );
        }

        // 2) 正規化した順番（手札の番号の小さい順）だけでも、すべての組に届く。
        let mut reached = 0;
        for mask in 1..1usize << candidates.len() {
            let subset: Vec<usize> = (0..candidates.len())
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| candidates[i])
                .collect();
            let mut g = game(db, hand);
            g.step(db, Action::Fuse { hand: fuser }).expect("fuse");
            let hand_before = hand_cards(&g);
            for &i in &subset {
                let legal = g.legal_actions(db);
                assert!(
                    legal.contains(&Action::Choose(Pick::Hand(i))),
                    "{subset:?}: hand {i} is not legal (missed)"
                );
                g.step(db, Action::Choose(Pick::Hand(i))).expect("material");
                if g.phase == Phase::Choosing(Seat::First) {
                    // 選んでも素材は手札に残る（取り除くのは確定した後）。だから直前の素材の位置は、`Slot` に控えずに現時点の手札から引ける。
                    assert_eq!(
                        hand_cards(&g),
                        hand_before,
                        "the hand does not move while materials are picked"
                    );
                } else {
                    assert_eq!(
                        Some(&i),
                        subset.last(),
                        "{subset:?}: settled with later materials still left"
                    );
                }
            }
            if g.phase == Phase::Choosing(Seat::First) {
                assert!(
                    g.legal_actions(db).contains(&Action::Choose(Pick::Done)),
                    "{subset:?}: cannot finish the picks"
                );
                g.step(db, Action::Choose(Pick::Done)).expect("done");
            }
            let first = boards.get(&subset).expect("every set is reached");
            assert_eq!(&g, first, "{subset:?}: the same board after normalizing");
            assert_eq!(g.state_hash(), first.state_hash(), "{subset:?}");
            reached += 1;
        }
        assert_eq!(reached, boards.len());
        boards
    }

    /// 4枚の素材（うち2枚は同じカード）のすべての組を、すべての順番で選ぶ。確定の後の盤面は組だけで決まり、正規化した順番だけでもすべての組に届く。
    #[test]
    fn every_order_reaches_the_same_board() {
        let db = fusion_db();
        // 融合カードは真ん中（自分の位置が素材にならないことも確かめる）。
        let hand = [FOLLOWER_A, FUSER, FOLLOWER_B, FOLLOWER_A, SPELL_C];
        let boards = boards_by_subset(&db, &hand, 1, &[0, 2, 3, 4]);
        assert_eq!(boards.len(), 15, "4 materials have 2^4 - 1 non-empty sets");
        assert_eq!(
            boards[&vec![0, 2, 3, 4]].player(Seat::First).hand.len(),
            1,
            "fusing everything leaves only the fusing card in the hand"
        );
    }

    /// 素材の条件があるカードでも、確定後の盤面は組だけで決まる。スペル・アミュレットは素材にならない。
    #[test]
    fn a_material_condition_keeps_the_same_boards() {
        let db = fusion_db();
        let hand = [
            SPELL_C,
            FUSER_FOLLOWERS,
            FOLLOWER_A,
            AMULET_D,
            FOLLOWER_B,
            FOLLOWER_A,
        ];
        let boards = boards_by_subset(&db, &hand, 1, &[2, 4, 5]);
        assert_eq!(boards.len(), 7, "3 followers have 2^3 - 1 non-empty sets");

        let mut g = game(&db, &hand);
        g.step(&db, Action::Fuse { hand: 1 }).expect("fuse");
        let legal = g.legal_actions(&db);
        assert!(
            !legal.contains(&Action::Choose(Pick::Hand(0))),
            "a spell is not a material"
        );
        assert!(
            !legal.contains(&Action::Choose(Pick::Hand(3))),
            "an amulet is not a material"
        );
    }

    /// 素材を選んでいる間の合法手：1枚目は全部、2枚目からは直前に選んだ素材より後ろだけ。
    #[test]
    fn later_picks_are_the_hand_cards_after_the_last_material() {
        let db = fusion_db();
        let hand = [FOLLOWER_A, FUSER, FOLLOWER_B, FOLLOWER_A, SPELL_C];
        let mut g = game(&db, &hand);
        g.step(&db, Action::Fuse { hand: 1 }).expect("fuse");
        assert_eq!(
            g.legal_actions(&db),
            vec![
                Action::Choose(Pick::Hand(0)),
                Action::Choose(Pick::Hand(2)),
                Action::Choose(Pick::Hand(3)),
                Action::Choose(Pick::Hand(4)),
            ],
            "the first pick is anything but the fusing card (no Done yet)"
        );
        g.step(&db, Action::Choose(Pick::Hand(2)))
            .expect("material");
        assert_eq!(
            g.legal_actions(&db),
            vec![
                Action::Choose(Pick::Hand(3)),
                Action::Choose(Pick::Hand(4)),
                Action::Choose(Pick::Done),
            ],
            "the second pick is only after the last material (Done unchanged)"
        );
        // 後ろでない手は合法でなく、盤面も変えない。
        let before = g.clone();
        assert_eq!(
            g.step(&db, Action::Choose(Pick::Hand(0))),
            Err(ActionError::Illegal)
        );
        assert_eq!(g, before);
        // 後ろに素材が無くなったら自動で確定する（選べる素材が無くなれば自動で終わる）。
        g.step(&db, Action::Choose(Pick::Hand(4)))
            .expect("material");
        assert_eq!(g.phase, Phase::Main(Seat::First));
        assert!(g.pending.is_none());
    }

    /// 素材の組が違えば盤面も違う（この検査が盤面を見分けていることの確認）。
    #[test]
    fn different_sets_leave_different_boards() {
        let db = fusion_db();
        let hand = [FUSER, FOLLOWER_A, FOLLOWER_B, SPELL_C, AMULET_D];
        let boards = boards_by_subset(&db, &hand, 0, &[1, 2, 3, 4]);
        let hashes: BTreeSet<u64> = boards.values().map(Game::state_hash).collect();
        assert_eq!(hashes.len(), 15, "15 material sets make 15 boards");
    }

    /// 【融合】以外の手札の選択（捨てる2枚など）は正規化しない。
    #[test]
    fn other_hand_choices_are_not_normalized() {
        let db = fusion_db();
        let hand = [DISCARD_TWO, FOLLOWER_A, FOLLOWER_B, SPELL_C];
        let mut g = game(&db, &hand);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play the spell");
        assert_eq!(g.phase, Phase::Choosing(Seat::First));
        // プレイしたスペルはもう手札に無い：[FOLLOWER_A, FOLLOWER_B, SPELL_C]。
        g.step(&db, Action::Choose(Pick::Hand(2)))
            .expect("first discard");
        assert_eq!(
            g.legal_actions(&db),
            vec![Action::Choose(Pick::Hand(0)), Action::Choose(Pick::Hand(1)),],
            "the second pick may be an earlier hand card (only fusion materials are normalized)"
        );
    }
}
