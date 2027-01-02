//! 選ぶ段階：候補を集め、能力を働かせ始め、選んだものを記録する。

use crate::random::Halt;
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use super::zones::PlayEntry;
use super::{
    Activation, CardDb, CardFilter, CardId, CardKind, ChoiceFilter, Cond, Ctx, Evolution, Game,
    InstanceId, Keywords, Pending, Phase, Pick, PlayFacts, Player, ReferentGroups, ReserveCard,
    ReserveMutation, ReserveZone, Seat, Slot, Tribes, Trigger, Unseen, WatchCommon, activates,
};
use crate::reserve::try_any;

use crate::effect::EvolutionMethod;
use crate::enact::{Enactment, PendingDraft, PendingPick};
use crate::occurrence::Occurrence;
use crate::state::PickClose;
use crate::trace::{Decided, Picked, Picker, SeatSet, Selector};

/// 確定の瞬間に積んだ成立の記録と、照合へ渡す共通の欄。
struct CommittedActivation {
    slot_groups: Vec<Option<Picked>>,
    fuse_group: Option<Picked>,
    played: Option<WatchCommon>,
    evolved: Option<WatchCommon>,
    engaged: Option<WatchCommon>,
}

impl Game {
    /// 能力を持つカード自身（進化・アクト・融合の元）。
    fn pending_source(&self) -> Option<InstanceId> {
        self.pending.as_ref().and_then(|p| match &p.activation {
            Activation::Evolve { unit, .. } | Activation::Engage { unit } => Some(*unit),
            Activation::Fuse { card } => Some(*card),
            Activation::Play { .. } => None,
        })
    }

    /// `filter` に適合する候補を `need` 個選べるか。`excluded` と能力の発生源は数えない。
    /// 見える候補だけで足りれば真、中身の無い札を全部含めても足りなければ偽を返す。どちらとも言えなければ失敗する。
    pub(crate) fn can_choose(
        &self,
        db: &CardDb,
        seat: Seat,
        filter: ChoiceFilter,
        excluded: &[InstanceId],
        need: usize,
    ) -> Result<bool, Unseen> {
        let source = self.pending_source();
        let (picks, dropped) =
            self.candidates_with_dropped(db, seat, filter, excluded, false, &[], source);
        if picks.len() >= need {
            Ok(true)
        } else if picks.len() + dropped < need {
            Ok(false)
        } else {
            Err(Unseen)
        }
    }

    /// `filter` に適合する候補から能力の発生源 `source` と選択済みの候補を除く。判定できない候補があれば失敗する。
    /// 選択確定時には `Pending` を取り外しているため、元の起動の発生源を明示する。
    pub(crate) fn candidates_excluding(
        &self,
        db: &CardDb,
        seat: Seat,
        filter: ChoiceFilter,
        picked: &[InstanceId],
        picked_leader: bool,
        modes: &[u8],
        source: Option<InstanceId>,
    ) -> Result<Vec<Pick>, Unseen> {
        match self.candidates_with_dropped(db, seat, filter, picked, picked_leader, modes, source) {
            (picks, 0) => Ok(picks),
            _ => Err(Unseen),
        }
    }

    /// 選択できる候補と、中身の無い札を参照して除外した候補の数。
    /// 中身の無い札は、条件の無い選択でも候補にしない。どの札を選んだかを見分けられないため。
    fn candidates_with_dropped(
        &self,
        db: &CardDb,
        seat: Seat,
        filter: ChoiceFilter,
        picked: &[InstanceId],
        picked_leader: bool,
        modes: &[u8],
        source: Option<InstanceId>,
    ) -> (Vec<Pick>, usize) {
        let me = self.player(seat);
        let opp = self.player(seat.other());
        let fresh = |id: InstanceId| !picked.contains(&id) && Some(id) != source;
        let mut dropped = 0;
        // 手札の候補は1枚ずつ調べ、調べられないカードだけを落とす。
        let mut hand_picks = |accepts: &dyn Fn(&ReserveCard) -> Result<bool, Unseen>| {
            let mut out: Vec<Pick> = Vec::new();
            for (i, h) in me.hand.iter().enumerate() {
                if !fresh(h.id) {
                    continue;
                }
                match accepts(h) {
                    Ok(true) => out.push(Pick::Hand(i)),
                    Ok(false) => {}
                    Err(Unseen) => dropped += 1,
                }
            }
            out
        };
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
            // 同名（カードID）で絞る [fact:card-id.same-name]。
            ChoiceFilter::AllyFollowerNamed(card) => me
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| u.is_follower() && !u.is_dead() && u.card == card && fresh(u.id))
                .map(|(i, _)| Pick::Ally(i))
                .collect(),
            // 「自分の場の（タイプ）・フォロワー1枚」（(card:10032110) のゴーレム）。
            ChoiceFilter::AllyFollowerOfTribe(tribe) => me
                .board
                .iter()
                .enumerate()
                .filter(|(_, u)| {
                    u.is_follower() && !u.is_dead() && u.tribes.matches(tribe) && fresh(u.id)
                })
                .map(|(i, _)| Pick::Ally(i))
                .collect(),
            // 「自分の手札の（タイプ）・フォロワー1枚」（(card:10473110)・(card:10572110)）。
            // コストは現時点での手札のコストで判定する [rule:hand-to-board.copy]。
            ChoiceFilter::AllyHandFollowerOfTribe { tribe, max_cost } => hand_picks(&|h| {
                let (card, state) = h.seen()?;
                let def = db.get(card);
                Ok(def.kind == CardKind::Follower
                    && def.tribes.matches(tribe)
                    && max_cost.is_none_or(|m| state.cost(def) <= m))
            }),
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
            ChoiceFilter::FusionMaterial(f) => hand_picks(&|h| Ok(f.matches(db.get(h.seen()?.0)))),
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
                hand_picks(&|h| {
                    let def = db.get(h.seen()?.0);
                    Ok(kind.is_none_or(|k| def.kind == k)
                        && (filter != ChoiceFilter::AllyHandSpellboost || def.has_spellboost))
                })
            }
            ChoiceFilter::Mode(n) => (0..n)
                .filter(|m| !modes.contains(m))
                .map(|m| Pick::Mode(usize::from(m)))
                .collect(),
            // 手札にある自分のアミュレット1枚（(card:10161110)）。
            ChoiceFilter::AllyHandAmulet => {
                hand_picks(&|h| Ok(db.get(h.seen()?.0).kind == CardKind::Amulet))
            }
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
        let all = Self::restrict_by_choice_lock(opp, all, picked, picked_leader, modes);
        (all, dropped)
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

    /// 選択枠の候補と、中身の無い札を参照して除外した候補の数。
    fn slot_candidates(&self, db: &CardDb, seat: Seat, slot: &Slot) -> (Vec<Pick>, usize) {
        // 【融合】の素材は直前に選んだ素材より手札の番号が後ろのものだけを選べる。
        // 素材の組が同じなら解決後の盤面は同じで、選んだ順番はどこにも残らない（`finish_activation` は手札の順に積む）。
        // そのため、同じ組に届く順番を1本にするだけ（探索が同じ盤面を順番の数だけ数えないようにする）。
        // 行動の番号・`ACTION_SPACE`・盤面のハッシュは変えない。
        // 素材を選んでいる間は手札が動かない：`choose`（`record_pick`）は選んだ id を枠に控えるだけで、素材を手札から取り除くのは融合が解決するとき（枠が閉じた後）。
        // だから直前に選んだ素材の現時点の手札の位置を引けば、`Slot` に欄を足さずに「直前の素材より後ろ」を表せる。
        // 位置で外れる札の中身は尋ねない：直前の素材までの手札を、選び終えた札として渡す。
        let passed: Vec<InstanceId> = match (slot.filter, slot.picked.last()) {
            (ChoiceFilter::FusionMaterial(_), Some(&last)) => {
                let hand = &self.player(seat).hand;
                let end = hand
                    .iter()
                    .position(|h| h.id == last)
                    .map_or(0, |at| at + 1);
                hand[..end].iter().map(|h| h.id).collect()
            }
            _ => Vec::new(),
        };
        let picked = if passed.is_empty() {
            &slot.picked
        } else {
            &passed
        };
        self.candidates_with_dropped(
            db,
            seat,
            slot.filter,
            picked,
            slot.picked_leader,
            &slot.modes,
            self.pending_source(),
        )
    }

    /// 今の選択枠の候補と、中身の無い札を参照して除外した候補の有無。
    pub(crate) fn current_candidates(&self, db: &CardDb, seat: Seat) -> (Vec<Pick>, bool) {
        let Some(p) = &self.pending else {
            return (Vec::new(), false);
        };
        match p.slots.iter().find(|s| !s.is_full()) {
            Some(slot) => {
                let (picks, dropped) = self.slot_candidates(db, seat, slot);
                (picks, dropped > 0)
            }
            None => (Vec::new(), false),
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
        enactment: Enactment,
    ) -> Result<(), Halt> {
        let (card, enhance, super_evolving) = match &activation {
            Activation::Play {
                card,
                enhance,
                played_as,
            } => (played_as.unwrap_or(card.seen()?.0), *enhance, false),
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
                (h.expect("fusing card is in the hand").seen()?.0, 0, false)
            }
        };
        // 選ぶ数は解決するときと同じ値の【奥義】のゲージと元のカードから決める。
        // 選択肢の数に届いていれば、1つだけ選ぶのではなく、すべてを選ぶ（【解放奥義】など） [rule:mode.choose-at-play]。
        let mut ctx = self.eval_ctx(seat, enhance, super_evolving);
        match &activation {
            Activation::Play {
                card, played_as, ..
            } => {
                let (_, state) = card.seen()?;
                ctx.gauge = Some(self.gauge_of(seat, state));
                ctx.fused_kinds = state.fused_kinds();
                // 【結晶】のアミュレットは新しいカードなので、Xの増加分を引き継がない。
                ctx.this_x_raised = match played_as {
                    Some(form) if db.get(*form).kind != CardKind::Spell => 0,
                    _ => state.x_raised,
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
                let mut count = self.eval_value(db, &spec.count, &ctx)?.max(0) as usize;
                let mut modes = Vec::new();
                if let ChoiceFilter::Mode(n) = spec.filter {
                    count = (count + self.mode_count_bonus(seat)).min(usize::from(n));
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
                });
            }
        }
        let mut draft = Box::new(PendingDraft::new(enactment, slots.len()));
        if let Activation::Fuse { card: target } = &activation {
            let turn = self.turn;
            let card = self
                .player(seat)
                .hand
                .iter()
                .find(|h| h.id == *target)
                .expect("fusing card is in the hand")
                .seen()?
                .0;
            draft.picks.push(PendingPick::FuseTarget {
                card,
                turn,
                target: *target,
            });
        }
        self.pending = Some(Pending {
            activation,
            slots,
            draft,
        });
        self.advance_choosing(db, seat)
    }

    pub(crate) fn choose(&mut self, db: &CardDb, seat: Seat, pick: Pick) -> Result<(), Halt> {
        self.record_pick(seat, pick);
        self.advance_choosing(db, seat)
    }

    /// `pick` を最初の空いた枠に記録し、選ぶのを進めない。対局ではいつも [`Self::choose`] を通る。
    /// テストは `Game::legal_actions` に存在しない【融合】の順番をたどる（選ぶ順番は正規化してある）。
    ///
    /// 隠れた領域のカードの `Pick` は確定の瞬間まで `Pending` が持ち、番号はその瞬間に振る。
    /// 選んでいる間は記録を書かない [rule:choose.pending-hidden]。
    /// 融合の素材の選択も確定の瞬間まで記録しない [rule:fusion.target-while-choosing]。
    pub(super) fn record_pick(&mut self, seat: Seat, pick: Pick) {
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
        {
            let slot = &mut pending.slots[index];
            match (pick, id) {
                (Pick::EnemyLeader, _) => slot.picked_leader = true,
                (Pick::Mode(m), _) => slot.modes.push(m as u8),
                // 【融合】：素材は足りた。枠は選んだものを取る。
                (Pick::Done, _) => slot.count = slot.picked.len(),
                (_, Some(id)) => slot.picked.push(id),
                (_, None) => unreachable!("board and hand picks have an id"),
            }
        }
        if let Some(id) = id
            && matches!(pick, Pick::Hand(_))
        {
            pending
                .draft
                .picks
                .push(PendingPick::Pick { slot: index, id });
        }
        if pending.slots[index].is_full() && pending.draft.closes[index].is_none() {
            pending.draft.closes[index] = Some(PickClose::Filled);
        }
    }

    /// 埋まった枠を飛ばし、候補の残っていない枠を閉じる。空いた枠が無くなれば解決する。
    pub(super) fn advance_choosing(&mut self, db: &CardDb, seat: Seat) -> Result<(), Halt> {
        loop {
            let open = {
                let p = self.pending.as_ref().expect("pending activation");
                p.slots.iter().position(|s| !s.is_full())
            };
            let Some(idx) = open else { break };
            let has_candidates = {
                let slot = &self.pending.as_ref().unwrap().slots[idx];
                let (picks, dropped) = self.slot_candidates(db, seat, slot);
                if !picks.is_empty() {
                    true
                } else if dropped == 0 {
                    false
                } else if matches!(slot.filter, ChoiceFilter::FusionMaterial(_))
                    && !slot.picked.is_empty()
                {
                    // 【融合】は1枚選べば選び終えられるので、残りが分からなくても「選び終える」を出せる。
                    true
                } else {
                    // 候補が残っているか判定できないので、選択枠を閉じずに失敗する。
                    return Err(Halt::Unseen);
                }
            };
            if has_candidates {
                self.phase = Phase::Choosing(seat);
                return Ok(());
            }
            // 対象が足りない：選べるだけ選び、残りは不発 [rule:choose.not-enough]。
            let p = self.pending.as_mut().unwrap();
            let s = &mut p.slots[idx];
            let picked_any = !s.picked.is_empty() || s.picked_leader || !s.modes.is_empty();
            let reason = if picked_any {
                PickClose::Exhausted
            } else {
                PickClose::EmptyFromStart
            };
            if p.draft.closes[idx].is_none() {
                p.draft.closes[idx] = Some(reason);
            }
            let emits_empty = s.filter.picks_reserve()
                && !p
                    .draft
                    .picks
                    .iter()
                    .any(|pick| matches!(pick, PendingPick::Pick { slot, .. } if *slot == idx));
            if emits_empty {
                p.draft
                    .picks
                    .push(PendingPick::EmptyPick { slot: idx, reason });
            }
            let s = &mut p.slots[idx];
            s.count = s.picked.len() + usize::from(s.picked_leader) + s.modes.len();
        }
        self.phase = Phase::Main(seat);
        self.finish_activation(db, seat)
    }

    /// 確定時に成立と入力を記録し、選択のまとまりに番号を振る。
    /// 選んでいる間は記録を書かない [rule:choose.pending-hidden]。
    /// 融合の素材は確定の瞬間に記録する [rule:fusion.target-while-choosing]。
    fn commit_pending_activation(
        &mut self,
        db: &CardDb,
        seat: Seat,
        activation: &Activation,
        slots: &[Slot],
        draft: &PendingDraft,
    ) -> Result<CommittedActivation, Halt> {
        let (played, evolved, engaged) = match activation {
            Activation::Play { .. } => {
                let common = self
                    .commit_enactment(db, &draft.enactment)
                    .expect("a play commits an occurrence");
                (Some(common), None, None)
            }
            Activation::Evolve { .. } => {
                let hand_mutated = self.apply_reserve_mutation_zone(
                    db,
                    seat,
                    ReserveZone::Hand,
                    &CardFilter::ANY,
                    &ReserveMutation::AddEvolutions(1),
                );
                let common = self.commit_evolved_enactment(db, &draft.enactment, &hand_mutated);
                (None, Some(common), None)
            }
            Activation::Engage { .. } => {
                let common = self
                    .commit_enactment(db, &draft.enactment)
                    .expect("an engage commits an occurrence");
                (None, None, Some(common))
            }
            Activation::Fuse { .. } => (None, None, None),
        };
        let (slot_groups, fuse_group) =
            self.commit_pending_picks(db, seat, activation, slots, &draft.picks)?;
        Ok(CommittedActivation {
            slot_groups,
            fuse_group,
            played,
            evolved,
            engaged,
        })
    }

    /// 選択中に保持した `Pick` を、確定時に選んだ順で記録する。同じ枠の選択は同じまとまりに入れる。
    /// 選んでいる間は記録を書かない [rule:choose.pending-hidden]。
    /// 融合の素材の `Pick` も確定の瞬間まで記録しない [rule:fusion.target-while-choosing]。
    fn commit_pending_picks(
        &mut self,
        db: &CardDb,
        seat: Seat,
        activation: &Activation,
        slots: &[Slot],
        picks: &[PendingPick],
    ) -> Result<(Vec<Option<Picked>>, Option<Picked>), Halt> {
        let source = match activation {
            Activation::Evolve { unit, .. } | Activation::Engage { unit } => Some(*unit),
            Activation::Fuse { card } => Some(*card),
            Activation::Play { .. } => None,
        };
        let mut slot_groups = vec![None; slots.len()];
        let mut fuse_group = None;
        let mut slot_seen: Vec<Vec<InstanceId>> = vec![Vec::new(); slots.len()];
        let required = match activation {
            Activation::Play {
                card, played_as, ..
            } => db.get(played_as.unwrap_or(card.seen()?.0)).kind == CardKind::Spell,
            _ => false,
        };
        for record in picks {
            match record {
                PendingPick::FuseTarget { card, turn, target } => {
                    // 真の候補は合法手の判定と同じ。素材の条件は個体によらないので、同じ種類なら同じ結果になる。
                    let mut candidates: Vec<InstanceId> = Vec::new();
                    if self.history.verifies() {
                        for h in &self.player(seat).hand {
                            let (id, state) = h.seen()?;
                            if id == *card && state.fused_turn != *turn {
                                candidates.push(h.id);
                            }
                        }
                    }
                    fuse_group = Some(self.trace_pick(
                        Selector::FuseTarget {
                            seat,
                            card: *card,
                            turn: *turn,
                        },
                        Picker::Player(seat),
                        &[*target],
                        SeatSet::of(seat),
                        SeatSet::of(seat),
                        false,
                        None,
                        &candidates,
                        true,
                    ));
                }
                PendingPick::Pick { slot, id } => {
                    let slot_spec = &slots[*slot];
                    let mut exclude: Vec<Selector> = Vec::new();
                    if let Some(group) = slot_groups[*slot].and_then(Picked::group) {
                        exclude.push(Selector::Group(group));
                    }
                    // 【融合】の素材からは、融合するカード自身を選べない。
                    if let Some(group) = fuse_group.and_then(Picked::group) {
                        exclude.push(Selector::Group(group));
                    }
                    let from = Selector::Choice {
                        seat,
                        zone: ReserveZone::Hand,
                        filter: slot_spec.filter,
                        exclude,
                    };
                    // 真の候補（`Game::candidates_excluding` の手札の分）。検証のときにだけ作る。
                    let candidates: Vec<InstanceId> = if self.history.verifies() {
                        self.candidates_excluding(
                            db,
                            seat,
                            slot_spec.filter,
                            &slot_seen[*slot],
                            false,
                            &[],
                            source,
                        )?
                        .into_iter()
                        .filter_map(|pick| match pick {
                            Pick::Hand(i) => self.player(seat).hand.get(i).map(|h| h.id),
                            _ => None,
                        })
                        .collect()
                    } else {
                        Vec::new()
                    };
                    let picked = self.trace_pick(
                        from,
                        Picker::Player(seat),
                        &[*id],
                        SeatSet::of(seat),
                        SeatSet::of(seat),
                        false,
                        slot_groups[*slot].and_then(Picked::group),
                        &candidates,
                        required,
                    );
                    slot_groups[*slot] = Some(picked);
                    slot_seen[*slot].push(*id);
                }
                PendingPick::EmptyPick { slot, reason: _ } => {
                    let slot_spec = &slots[*slot];
                    let mut exclude: Vec<Selector> = Vec::new();
                    if let Some(group) = slot_groups[*slot].and_then(Picked::group) {
                        exclude.push(Selector::Group(group));
                    }
                    if let Some(group) = fuse_group.and_then(Picked::group) {
                        exclude.push(Selector::Group(group));
                    }
                    let from = Selector::Choice {
                        seat,
                        zone: ReserveZone::Hand,
                        filter: slot_spec.filter,
                        exclude,
                    };
                    slot_groups[*slot] = Some(self.trace_pick(
                        from,
                        Picker::Player(seat),
                        &[],
                        SeatSet::of(seat),
                        SeatSet::of(seat),
                        false,
                        None,
                        &[],
                        false,
                    ));
                }
            }
        }
        Ok((slot_groups, fuse_group))
    }

    pub(super) fn finish_activation(&mut self, db: &CardDb, seat: Seat) -> Result<(), Halt> {
        let Pending {
            activation,
            slots,
            mut draft,
        } = self.pending.take().expect("pending activation");
        if let Enactment::Fuse {
            seat, materials, ..
        } = &mut draft.enactment
        {
            let seat = *seat;
            *materials = self
                .player(seat)
                .hand
                .iter()
                .filter(|h| slots.iter().any(|s| s.picked.contains(&h.id)))
                .map(|h| Ok((h.id, h.seen()?.0)))
                .collect::<Result<_, Unseen>>()?;
        }
        // 成立と入力の記録を確定の瞬間に積み、選んだ手札のカードのまとまり（枠ごと）を得る。
        // 選んでいる間は何も書かない [rule:choose.pending-hidden] [rule:fusion.target-while-choosing]。
        let CommittedActivation {
            slot_groups,
            fuse_group,
            played: played_common,
            evolved: evolved_common,
            engaged: engaged_common,
        } = self.commit_pending_activation(db, seat, &activation, &slots, &draft)?;
        // 同じ働かせ方の後の能力の「それ」：前の枠が選んだカード。
        // どの能力も解決する前に取り出しておく（【超進化時】が働く前に【進化時】が選んだフォロワーを消滅させることがある）。
        let mut slot_cards: Vec<(usize, Vec<CardId>)> = Vec::with_capacity(slots.len());
        for s in &slots {
            let mut cards = Vec::with_capacity(s.picked.len());
            for &id in &s.picked {
                cards.extend(self.card_of(id)?);
            }
            slot_cards.push((s.ability, cards));
        }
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
        // プレイ・融合したカードの能力は段を積んでから実行する。段の解決はその能力の後。
        let (loot_action, cost_changed_follower) = match &activation {
            Activation::Play {
                card, played_as, ..
            } => {
                let (id, state) = card.seen()?;
                let played = played_as.unwrap_or(id);
                let form = db.get(played);
                let own = db.get(id);
                (
                    form.tribes.matches(Tribes::LOOT),
                    form.kind == CardKind::Follower && state.cost(own) != own.cost,
                )
            }
            Activation::Fuse { .. } => {
                // 【融合】は一度の行動で1回（財宝を2枚融合しても-1） [rule:play.loot-or-fused]。
                let picked = slots.iter().flat_map(|s| s.picked.iter().copied());
                let loot = try_any(picked, |id| {
                    try_any(&self.player(seat).hand, |h| {
                        Ok(h.id == id && db.get(h.seen()?.0).tribes.matches(Tribes::LOOT))
                    })
                })?;
                (loot, false)
            }
            Activation::Evolve { .. } | Activation::Engage { .. } => (false, false),
        };
        let modes_played = slots.iter().any(|s| !s.modes.is_empty());
        let mut this_cost = None;
        let mut rally = None;
        let mut gauge = None;
        let mut fused_cost = 0;
        let fused_kinds;
        // 融合の素材にアミュレットがあったか（アミュレットを素材にした融合の見張り）。
        let mut fused_amulet = false;
        // このカードのXの増加分をプレイ時に読む [rule:spellboost.x-raised]。
        let mut this_x_raised = 0;
        // プレイしたスペルが墓場に残すカード（【アクセラレート】ではプレイした形ではなくカード自身）。
        let mut cemetery_card = None;
        // プレイ時に手札で働く能力を集める。プレイしたカード自身と中身の無い札は含めない。
        let mut played_hand: Option<Vec<(InstanceId, CardId)>> = match &activation {
            Activation::Play { .. } => Some(
                self.player(seat)
                    .hand
                    .iter()
                    .filter_map(ReserveCard::as_hidden_source)
                    .collect(),
            ),
            Activation::Fuse { .. } | Activation::Evolve { .. } | Activation::Engage { .. } => None,
        };
        // プレイしたカードの個体ID。スペルは場に出ないので、手札にあったときのIDを使う。
        let played_card_id = match &activation {
            Activation::Play { card, .. } => card.id,
            _ => InstanceId::NONE,
        };
        let mut fused_common = None;
        let (card, source, enhance, super_evolving, trigger) = match activation {
            Activation::Fuse { card: target } => {
                // 素材は墓場に行かずに手札を離れる [rule:fusion.in-hand-once]。消滅として数える。
                let materials: Vec<InstanceId> = match &draft.enactment {
                    Enactment::Fuse { materials, .. } => {
                        materials.iter().map(|(id, _)| *id).collect()
                    }
                    _ => unreachable!("a fuse activation carries a fuse enactment"),
                };
                let turn = self.turn;
                let p = self.player_mut(seat);
                let (gone, kept): (Vec<ReserveCard>, Vec<ReserveCard>) =
                    core::mem::take(&mut p.hand)
                        .into_iter()
                        .partition(|h| materials.contains(&h.id));
                p.hand = kept;
                let mut gone_cards: Vec<(InstanceId, CardId)> = Vec::with_capacity(gone.len());
                for h in &gone {
                    let (card, state) = h.seen()?;
                    fused_cost += i32::from(state.cost(db.get(card)));
                    p.banished.push(card);
                    gone_cards.push((h.id, card));
                }
                fused_amulet = gone_cards
                    .iter()
                    .any(|&(_, card)| db.get(card).kind == CardKind::Amulet);
                let fused_cards: Vec<CardId> = gone_cards.iter().map(|&(_, card)| card).collect();

                // 素材の個体も種類も、融合したプレイヤーだけが知る。消滅に加わる順（手札の並び）で積む [rule:fusion.revealed]。
                // 合法手で選んだ素材の枠には必ず `Pick` がある。
                let how = slots
                    .iter()
                    .position(|s| matches!(s.filter, ChoiceFilter::FusionMaterial(_)))
                    .and_then(|slot| slot_groups[slot])
                    .map_or(Decided::Unrecorded, Decided::Picked);
                let (fusing, _) = self
                    .player(seat)
                    .hand
                    .iter()
                    .find(|h| h.id == target)
                    .expect("fusing card is in the hand")
                    .seen()?;
                let occurrence = Occurrence::FuseMaterials {
                    seat,
                    card: fusing,
                    cards: &gone_cards,
                    how,
                };
                fused_common = Some(WatchCommon::from_occurrence(&occurrence));
                self.commit(occurrence);
                self.mutate_reserve(
                    db,
                    fuse_group.and_then(Picked::group).map(Selector::Group),
                    &[target],
                    ReserveMutation::Fuse {
                        materials: fused_cards,
                        turn,
                    },
                );
                let (card, state) = self
                    .player(seat)
                    .hand
                    .iter()
                    .find(|h| h.id == target)
                    .expect("fusing card is in the hand")
                    .seen()?;
                fused_kinds = state.fused_kinds();
                (card, Some(target), 0, false, Trigger::Fused)
            }
            Activation::Play {
                card,
                enhance,
                played_as,
            } => {
                // スペルは元のカードを墓場に送る。
                cemetery_card = Some(card.seen()?.0);
                let at_play = self.values_at_play(db, seat, card, played_as)?;
                rally = Some(at_play.rally);
                gauge = Some(at_play.gauge);
                fused_kinds = at_play.fused_kinds;
                let played = at_play.played;
                this_cost = Some(played.cost);
                this_x_raised = played.x_raised;
                let (cid, card) = (played.id, played.card);
                match db.get(cid).kind {
                    CardKind::Spell => (cid, None, enhance, false, Trigger::Spell),
                    CardKind::Follower | CardKind::Amulet => {
                        // 手札から場へ出るので、新しいIDのユニットになる。
                        let id = self.enter_board_played(
                            db,
                            seat,
                            card,
                            PlayEntry {
                                common: played_common.expect("a play commits an occurrence"),
                                hand: played_hand
                                    .take()
                                    .expect("a played card has a hand snapshot"),
                                modes_played,
                                enhanced: enhance > 0,
                                loot: loot_action,
                                cost_changed_follower,
                            },
                        )?;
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

        // スペルをプレイしたときのスペルブースト：その時点の手札すべてが1回。
        // 回数はこの時点で増やし、【スペルブースト時】は処理待ちに積んで、スペルの能力の後に働く [rule:resolve.queue-order]。
        // このスペルで引いたカードは受けない [rule:spellboost.new-cards-not-boosted]。
        // プレイと融合は別の経路なので、融合してもスペルブーストは進まない [rule:fusion.no-spellboost]。
        if trigger == Trigger::Spell {
            // 手札全体を渡す。回数を増やす処理も能力を積む処理も、中身の無い札は除く。
            let hand: Vec<InstanceId> = self.player(seat).hand.iter().map(|h| h.id).collect();
            self.spellboost_played_hand(db, seat, &hand);
            // 「プレイしたとき」の段は、プレイしたカードの能力が働く前に積む [rule:play.stage]。
            let same_cost_on_board = [Seat::First, Seat::Second]
                .into_iter()
                .flat_map(|s| self.player(s).board.iter())
                .any(|u| !u.is_dead() && db.get(u.card).cost == db.get(card).cost);
            let facts = PlayFacts {
                card,
                enhanced: enhance > 0,
                loot: loot_action,
                cost_changed_follower: Some(cost_changed_follower),
                same_cost_on_board,
                keywords: db.get(card).marks(),
            };
            self.queue_play_stage(
                db,
                played_common.expect("a play commits an occurrence"),
                facts,
                played_card_id,
                played_hand.take().expect("a spell has a hand snapshot"),
                modes_played,
                None,
            );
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
        let at_play: Vec<(usize, Option<bool>)> =
            if matches!(trigger, Trigger::Spell | Trigger::Fanfare) {
                let probe = self.eval_ctx(seat, enhance, super_evolving);
                def.card_abilities()
                    .filter(|(_, ability)| activates(ability.trigger, trigger, super_evolving))
                    .flat_map(|(_, ability)| ability.effect.at_play_conds())
                    .map(|c| {
                        Ok((
                            core::ptr::from_ref::<Cond>(c) as usize,
                            Some(self.eval_cond(db, c, &probe)?),
                        ))
                    })
                    .collect::<Result<_, Unseen>>()?
            } else {
                Vec::new()
            };
        // プレイしたカードの能力はプレイ時に番が来るので、どの能力も働く前に支払えるかをまとめて判定する [rule:resolve.payment-at-start]。
        let unpayable: Vec<usize> = {
            let mut probe = self.eval_ctx(seat, enhance, super_evolving);
            probe.source_card = Some(card);
            def.card_abilities()
                .filter(|(_, ability)| activates(ability.trigger, trigger, super_evolving))
                .flat_map(|(_, ability)| self.unpayable_steps(db, &ability.effect, &probe))
                .collect()
        };
        // 【アクト】・【進化時】・【超進化時】・「これに【融合】したとき」を実行する前に、その行動で誘発する能力を積む [rule:resolve.queue-order]。
        if matches!(trigger, Trigger::Engage(_)) {
            let common = engaged_common.expect("an engage activation commits an occurrence");
            self.queue_amulet_engaged(db, common);
        }
        if trigger == Trigger::Fused {
            let common = fused_common.expect("a fused activation commits an occurrence");
            self.queue_ally_fused(db, common, fused_amulet, loot_action);
        }
        if trigger == Trigger::Evolve {
            // 進化したカード自身の「これが進化したとき」と「…が+されたとき」は進化の段より先に積む [rule:evolve.ally-evolved-order]。
            let common = evolved_common.expect("an evolve activation commits an occurrence");
            self.after_evolution(db, common, EvolutionMethod::Points);
        }
        // 直接働く能力があれば段を1回だけ開く。融合先のカードは手札にあるので個体IDを出さない。
        let opened = !lost
            && !self.is_over()
            && def
                .card_abilities()
                .any(|(_, ability)| activates(ability.trigger, trigger, super_evolving));
        if opened {
            self.commit(Occurrence::DirectAbilityStarted {
                seat,
                source: source.filter(|_| trigger != Trigger::Fused),
                card,
            });
        }
        // 同じ発動の前の能力が加えたカード（`Target::AddedThisActivation`）。発動の外へは持ち越さない。
        let mut activation_added: Vec<InstanceId> = Vec::new();
        for (ai, ability) in def.card_abilities() {
            if lost || !activates(ability.trigger, trigger, super_evolving) || self.is_over() {
                continue;
            }
            let own: Vec<&Slot> = slots.iter().filter(|s| s.ability == ai).collect();
            let chosen_groups: Vec<Option<Picked>> = slots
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
                unclear_draw: Vec::new(),
                controller: seat,
                source,
                unplaced: None,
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
                rally,
                fused_cost,
                fused_kinds,
                fused_ability: trigger == Trigger::Fused,
                remembered: Vec::new(),
                returned: 0,
                gone: None,
                this_x_raised,
                settled: at_play.clone(),
                unpayable: unpayable.clone(),
                faith_split: [0; 3],
                destroyed: 0,
                deck_banished: 0,
                fanfare_activated: 0,
                activation_chosen,
                activation_added: activation_added.clone(),
                activation_added_at: None,
                source_selector: fuse_group.and_then(Picked::group).map(Selector::Group),
                reserve_at: None,
                chosen_groups,
                added_group: None,
                remembered_at: None,
                last_pick: None,
            };
            self.exec(db, &ability.effect, &mut ctx)?;
            // この能力が加えたカードを、同じ発動の後の能力へ渡す。
            activation_added.extend_from_slice(ctx.referents.added_all());
        }

        if trigger == Trigger::Spell {
            let card = cemetery_card.expect("a played spell has a card to put in the cemetery");
            self.player_mut(seat).send_to_cemetery();
            self.commit(Occurrence::PutInCemetery { seat, card });
        }
        self.collect_deaths(db);
        if opened {
            self.commit(Occurrence::AbilityEnded { seat, card });
        }
        self.drain_queue(db)
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests read the cards of boards they build with contents"
)]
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
    /// 手札を2枚選ぶ枠と、自分のフォロワーを1枚選ぶ枠を持つフォロワー。
    const TWO_SLOTS: u32 = 206;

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
            def(
                TWO_SLOTS,
                CardKind::Follower,
                0,
                vec![
                    Ability::new(Trigger::Fanfare, Effect::Seq(Vec::new()))
                        .choose(ChoiceFilter::AllyHandCard, 2),
                    Ability::new(Trigger::Fanfare, Effect::Seq(Vec::new()))
                        .choose(ChoiceFilter::AllyFollower, 1),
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
            .map(|h| h.card().raw())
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
            g.record_pick(Seat::First, Pick::Hand(i));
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

    /// 枠を閉じた理由は、空の `Pick` を持つかどうかと別に持つ。
    #[test]
    fn a_close_reason_is_kept_apart_from_the_empty_pick() {
        let db = fusion_db();
        // 最初から候補が無い枠：空の `Pick` を1つ積み、理由は EmptyFromStart。
        let mut g = game(&db, &[TWO_SLOTS, FILLER]);
        g.step(&db, Action::Play { hand: 1 })
            .expect("play follower");
        g.step(&db, Action::Play { hand: 0 })
            .expect("play two slots");
        assert!(matches!(g.phase, Phase::Choosing(Seat::First)));
        {
            let draft = &g.pending.as_ref().expect("pending").draft;
            assert_eq!(draft.closes[0], Some(PickClose::EmptyFromStart));
            assert_eq!(draft.closes[1], None);
            assert!(matches!(
                draft.picks.as_slice(),
                [PendingPick::EmptyPick {
                    slot: 0,
                    reason: PickClose::EmptyFromStart
                }]
            ));
        }
        // 選び終えた枠：その場で記録して確かめる。
        g.record_pick(Seat::First, Pick::Ally(0));
        let draft = &g
            .pending
            .as_ref()
            .expect("pending still has the second slot")
            .draft;
        assert_eq!(draft.closes[1], Some(PickClose::Filled));
        assert!(
            !draft
                .picks
                .iter()
                .any(|pick| matches!(pick, PendingPick::EmptyPick { slot: 1, .. }))
        );

        // 選んだ後に候補が尽きた枠：選んだ `Pick` は積み、空の `Pick` は積まない。
        let mut g = game(&db, &[TWO_SLOTS, FILLER, FILLER]);
        g.step(&db, Action::Play { hand: 1 })
            .expect("play follower");
        g.step(&db, Action::Play { hand: 0 })
            .expect("play two slots");
        g.step(&db, Action::Choose(Pick::Hand(0)))
            .expect("choose the only hand card");
        assert!(matches!(g.phase, Phase::Choosing(Seat::First)));
        let draft = &g
            .pending
            .as_ref()
            .expect("pending still has the second slot")
            .draft;
        assert_eq!(draft.closes[0], Some(PickClose::Exhausted));
        assert!(
            draft
                .picks
                .iter()
                .any(|pick| matches!(pick, PendingPick::Pick { slot: 0, .. }))
        );
        assert!(
            !draft
                .picks
                .iter()
                .any(|pick| matches!(pick, PendingPick::EmptyPick { slot: 0, .. }))
        );
    }

    /// 選択の途中に運ぶ記録は盤面の状態ではないので、等値とハッシュに入らない。
    #[test]
    fn the_pending_records_do_not_change_equality_or_hashing() {
        let db = fusion_db();
        let mut g = game(&db, &[FUSER, FOLLOWER_A, FOLLOWER_B]);
        g.step(&db, Action::Fuse { hand: 0 }).expect("fuse");
        let mut changed = g.clone();
        let pending = changed.pending.as_mut().expect("a pending activation");
        pending.draft.picks.clear();
        pending.draft.closes[0] = None;
        assert_eq!(g, changed);
        assert_eq!(g.state_hash(), changed.state_hash());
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
