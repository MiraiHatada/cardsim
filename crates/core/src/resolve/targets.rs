//! `Target` をユニットとリーダーに解決すること。

use crate::random::Halt;
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use super::{
    CardDb, CardFilter, CardId, CardKind, Ctx, Evolution, Game, InstanceId, RandomValue,
    ReserveCard, ReserveZone, Seat, Target, Tribes, Unit,
};

use crate::reserve::try_filter;
use crate::state::Unseen;
use crate::trace::{Narrow, Picked, Picker, SeatSet, Selector};

/// 手札を絞り込むときの中身の無い札の扱い。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum UnseenTargets {
    /// 対象を確定するには中身が要る。中身の無い札があれば失敗する。
    Fail,
    /// 変化を適用するだけなら中身の無い札は除く。抜いた中身への変化を後から参照することはない。
    Skip,
}

impl UnseenTargets {
    /// この扱いで札の中身を参照するか。
    fn asks(self, card: &ReserveCard) -> bool {
        self == Self::Fail || !card.is_unseen()
    }
}

impl Game {
    pub(super) fn living_followers(&self, seat: Seat) -> impl Iterator<Item = &Unit> {
        self.player(seat)
            .board
            .iter()
            .filter(|u| u.is_follower() && !u.is_dead())
    }

    /// 同一性IDが指すカード。場のユニット・手札のカード・デッキのカードのどこにあってもよい。
    /// カードが場・手札・デッキのどれかを離れたら `None`（選んだフォロワーが消滅した）。
    pub(super) fn card_of(&self, id: InstanceId) -> Result<Option<CardId>, Unseen> {
        if let Some((seat, i)) = self.find_unit(id) {
            return Ok(Some(self.player(seat).board[i].card));
        }
        let held = [Seat::First, Seat::Second].into_iter().find_map(|seat| {
            self.player(seat)
                .hand
                .iter()
                .chain(self.player(seat).deck.iter())
                .find(|h| h.id == id)
        });
        held.map(|h| Ok(h.seen()?.0)).transpose()
    }

    /// `seat` の手札のうち、`accepts` がカードIDを受け入れるカードの個体ID（手札の並び順）。
    pub(super) fn hand_ids_where(
        &self,
        seat: Seat,
        unseen: UnseenTargets,
        accepts: impl Fn(CardId) -> bool,
    ) -> Result<Vec<InstanceId>, Unseen> {
        let hand = self.player(seat).hand.iter().filter(|h| unseen.asks(h));
        let found = try_filter(hand, |h| Ok(accepts(h.seen()?.0)))?;
        Ok(found.into_iter().map(|h| h.id).collect())
    }

    /// `seat` の手札のうち、`pick` が選んで `filter` に適合するカードの位置と個体ID（手札の並び順）。
    /// `pick` が外した札と、絞り込みの無いときの札の中身は尋ねない。
    pub(super) fn hand_matches(
        &self,
        db: &CardDb,
        seat: Seat,
        filter: &CardFilter,
        ctx: &Ctx,
        pick: impl Fn(InstanceId) -> bool,
    ) -> Result<Vec<(usize, InstanceId)>, Unseen> {
        let mut found = Vec::new();
        for (i, h) in self.player(seat).hand.iter().enumerate() {
            if !pick(h.id) {
                continue;
            }
            if *filter != CardFilter::ANY {
                let (card, state) = h.seen()?;
                let def = db.get(card);
                if !self.filter_matches(db, filter, def, state.cost(def), ctx)? {
                    continue;
                }
            }
            found.push((i, h.id));
        }
        Ok(found)
    }

    /// `seat` の山札のうち、`filter` に適合して `accepts` がカードIDを受け入れるカードの位置。
    pub(super) fn deck_matches(
        &self,
        db: &CardDb,
        seat: Seat,
        filter: &CardFilter,
        ctx: &Ctx,
        accepts: impl Fn(CardId) -> bool,
    ) -> Result<Vec<usize>, Unseen> {
        let mut found = Vec::new();
        for (i, c) in self.player(seat).deck.iter().enumerate() {
            let (card, state) = c.seen()?;
            let def = db.get(card);
            if self.filter_matches(db, filter, def, state.deck_cost(def), ctx)? && accepts(card) {
                found.push(i);
            }
        }
        Ok(found)
    }

    /// 段が働く場のユニット。`&mut self` を取るのはランダムな対象の乱数のためだけ。
    ///
    /// 手札・デッキの個体を選ぶ対象では、記録の当て先を `ctx.reserve_at` に残す。
    /// 乱数で手札から選ぶ対象は `Pick` を積み、そのまとまりを当て先にする。
    pub(super) fn target_units(
        &mut self,
        db: &CardDb,
        t: &Target,
        ctx: &mut Ctx,
    ) -> Result<Vec<InstanceId>, Halt> {
        self.target_units_with(db, t, ctx, UnseenTargets::Fail)
    }

    /// 変化を適用するだけの効果の対象。条件で手札を絞るときは中身の無い札を除く。
    /// 対象の枚数や中身を参照する効果には使わない。
    pub(super) fn change_targets(
        &mut self,
        db: &CardDb,
        t: &Target,
        ctx: &mut Ctx,
    ) -> Result<Vec<InstanceId>, Halt> {
        self.target_units_with(db, t, ctx, UnseenTargets::Skip)
    }

    fn target_units_with(
        &mut self,
        db: &CardDb,
        t: &Target,
        ctx: &mut Ctx,
        unseen: UnseenTargets,
    ) -> Result<Vec<InstanceId>, Halt> {
        // 同じ段で加えたカードのまとまりは、使う時点の加えたカード全部で作る。
        if matches!(t, Target::Added)
            && ctx.added_group.is_none()
            && !ctx.referents.added().is_empty()
        {
            ctx.added_group =
                self.trace_gathered(ctx.referents.added(), SeatSet::of(ctx.controller));
        }
        // 同じ発動の前の能力が加えたカードのまとまりも、最初に読む段で作る。
        if matches!(t, Target::AddedThisActivation)
            && ctx.activation_added_at.is_none()
            && !ctx.activation_added.is_empty()
        {
            ctx.activation_added_at =
                self.trace_gathered(&ctx.activation_added, SeatSet::of(ctx.controller));
        }
        let out = self.target_units_inner(db, t, ctx, unseen)?;
        // 封をしていない盤面（探索の複製）は記録を積まないので、当て先を組み立てない。
        ctx.reserve_at = if self.is_sealed() {
            Self::reserve_selector(t, ctx)
        } else {
            None
        };
        Ok(out)
    }

    /// `t` が選ぶ個体のうち、手札・デッキにあるものの記録の当て先。場のユニットだけなら None。
    fn reserve_selector(t: &Target, ctx: &Ctx) -> Option<Selector> {
        let controller = ctx.controller;
        let hand = |filter| {
            Some(Selector::Zone {
                seat: controller,
                zone: ReserveZone::Hand,
                filter: Box::new(filter),
                narrow: Narrow::All,
            })
        };
        let opp_hand = |filter| {
            Some(Selector::Zone {
                seat: controller.other(),
                zone: ReserveZone::Hand,
                filter: Box::new(filter),
                narrow: Narrow::All,
            })
        };
        match t {
            Target::Chosen(n) => ctx
                .chosen_groups
                .get(*n)
                .copied()
                .flatten()
                .and_then(Picked::group)
                .map(Selector::Group),
            Target::AllChosen => None,
            Target::Added => ctx.added_group.map(Selector::Group),
            Target::AddedThisActivation => ctx.activation_added_at.map(Selector::Group),
            Target::Remembered => ctx.remembered_at.clone(),
            // 手札のカードの能力が自分自身に働く場合（This）。能力の発生源のカードを正確に指す。
            Target::This => ctx.source_selector.clone(),
            Target::RandomAllyHandCardsMatching(..) => ctx.last_pick.map(Selector::Group),
            Target::AllyHandCards => hand(CardFilter::ANY),
            Target::AllyHandCardsMatching(filter) => hand(filter.clone()),
            Target::AllyHandCardsOfClass(class) => hand(CardFilter {
                class: Some(*class),
                ..CardFilter::ANY
            }),
            Target::AllyHandSpellsOfTribe(tribe) => hand(CardFilter {
                kind: Some(CardKind::Spell),
                tribe: *tribe,
                ..CardFilter::ANY
            }),
            Target::AllyHandFollowers | Target::AllyHandFollowersOfTribe(_) => {
                let tribe = match t {
                    Target::AllyHandFollowersOfTribe(tribe) => *tribe,
                    _ => Tribes::NONE,
                };
                hand(CardFilter {
                    kind: Some(CardKind::Follower),
                    tribe,
                    ..CardFilter::ANY
                })
            }
            Target::EnemyHandFollowers => opp_hand(CardFilter {
                kind: Some(CardKind::Follower),
                ..CardFilter::ANY
            }),
            Target::EnemyHandCards => opp_hand(CardFilter::ANY),
            _ => None,
        }
    }

    fn target_units_inner(
        &mut self,
        db: &CardDb,
        t: &Target,
        ctx: &mut Ctx,
        unseen: UnseenTargets,
    ) -> Result<Vec<InstanceId>, Halt> {
        let opp = ctx.controller.other();
        let t = t.clone();
        Ok(match t {
            Target::Chosen(n) => ctx.chosen.get(n).cloned().unwrap_or_default(),
            Target::AllChosen => ctx.chosen.concat(),
            Target::This => ctx.source.into_iter().collect(),
            Target::Summoned => ctx.referents.read_summoned(),
            Target::EnemyFollowers => self.living_followers(opp).map(|u| u.id).collect(),
            Target::RandomEnemyFollowers(n) => {
                let pool: Vec<InstanceId> = self.living_followers(opp).map(|u| u.id).collect();
                self.pick_random(pool, n)?
            }
            Target::RandomEnemyFollowersNotChosen(slot, n) => {
                let chosen = ctx.chosen.get(slot).cloned().unwrap_or_default();
                let pool: Vec<InstanceId> = self
                    .living_followers(opp)
                    .map(|u| u.id)
                    .filter(|id| !chosen.contains(id))
                    .collect();
                self.pick_random(pool, n)?
            }
            Target::RandomAllyFollowers(n) => {
                let pool: Vec<InstanceId> = self
                    .living_followers(ctx.controller)
                    .map(|u| u.id)
                    .collect();
                self.pick_random(pool, n)?
            }
            Target::RandomAllySuperEvolved(n) => {
                let pool: Vec<InstanceId> = self
                    .living_followers(ctx.controller)
                    .filter(|u| u.evolution == Evolution::SuperEvolved)
                    .map(|u| u.id)
                    .collect();
                self.pick_random(pool, n)?
            }
            Target::AllyFollowers => self
                .living_followers(ctx.controller)
                .map(|u| u.id)
                .collect(),
            Target::OtherAllyFollowers => self
                .living_followers(ctx.controller)
                .filter(|u| Some(u.id) != ctx.source)
                .map(|u| u.id)
                .collect(),
            Target::AllyUnevolvedFollowers => self
                .living_followers(ctx.controller)
                .filter(|u| u.evolution == Evolution::None)
                .map(|u| u.id)
                .collect(),
            Target::OtherAllyFollowersOfClass(class) => self
                .living_followers(ctx.controller)
                .filter(|u| Some(u.id) != ctx.source && db.get(u.card).class == class)
                .map(|u| u.id)
                .collect(),
            Target::AllyFollowersOfTribe(tribe) => self
                .living_followers(ctx.controller)
                .filter(|u| u.tribes.matches(tribe))
                .map(|u| u.id)
                .collect(),
            Target::AllyNamed(card) => self
                .player(ctx.controller)
                .board
                .iter()
                .filter(|u| u.card == card && !u.is_dead())
                .map(|u| u.id)
                .collect(),
            Target::Added => ctx.referents.read_added(),
            Target::AddedThisActivation => ctx.activation_added.clone(),
            Target::Entering | Target::Engaged => ctx
                .subject
                .filter(|&id| self.find_unit(id).is_some())
                .into_iter()
                .collect(),
            Target::AllFollowers => {
                let first = self.active().unwrap_or(ctx.controller);
                [first, first.other()]
                    .into_iter()
                    .flat_map(|s| self.living_followers(s).map(|u| u.id))
                    .collect()
            }
            Target::AllFollowersNotOfTribe(tribe) => {
                let first = self.active().unwrap_or(ctx.controller);
                [first, first.other()]
                    .into_iter()
                    .flat_map(|s| self.living_followers(s))
                    .filter(|u| !u.tribes.matches(tribe))
                    .map(|u| u.id)
                    .collect()
            }
            Target::OtherFollowers => {
                let first = self.active().unwrap_or(ctx.controller);
                [first, first.other()]
                    .into_iter()
                    .flat_map(|s| self.living_followers(s).map(|u| u.id))
                    .filter(|&id| Some(id) != ctx.source)
                    .collect()
            }
            Target::AllAmulets => {
                let first = self.active().unwrap_or(ctx.controller);
                [first, first.other()]
                    .into_iter()
                    .flat_map(|s| {
                        self.player(s)
                            .board
                            .iter()
                            .filter(|u| u.kind == CardKind::Amulet && !u.is_dead())
                            .map(|u| u.id)
                    })
                    .collect()
            }
            Target::MaxLifeFollowers => {
                let first = self.active().unwrap_or(ctx.controller);
                let Some(max_life) = [first, first.other()]
                    .into_iter()
                    .flat_map(|s| self.living_followers(s).map(|u| u.life))
                    .max()
                else {
                    return Ok(Vec::new());
                };
                [first, first.other()]
                    .into_iter()
                    .flat_map(|s| self.living_followers(s))
                    .filter(|u| u.life == max_life)
                    .map(|u| u.id)
                    .collect()
            }
            Target::RandomMaxAtkFollowers(n) => {
                let first = self.active().unwrap_or(ctx.controller);
                let sides = [first, first.other()];
                let Some(max_atk) = sides
                    .into_iter()
                    .flat_map(|s| self.living_followers(s).map(|u| u.atk))
                    .max()
                else {
                    return Ok(Vec::new());
                };
                let pool: Vec<InstanceId> = sides
                    .into_iter()
                    .flat_map(|s| self.living_followers(s))
                    .filter(|u| u.atk == max_atk)
                    .map(|u| u.id)
                    .collect();
                self.pick_random(pool, n)?
            }
            Target::RandomEnemyMaxAtk(n) => {
                let Some(max_atk) = self.living_followers(opp).map(|u| u.atk).max() else {
                    return Ok(Vec::new());
                };
                let pool: Vec<InstanceId> = self
                    .living_followers(opp)
                    .filter(|u| u.atk == max_atk)
                    .map(|u| u.id)
                    .collect();
                self.pick_random(pool, n)?
            }
            Target::EnemyFollowersWithLife(n) => self
                .living_followers(opp)
                .filter(|u| u.life == n)
                .map(|u| u.id)
                .collect(),
            Target::EnemyDamagedFollowers => self
                .living_followers(opp)
                .filter(|u| u.life < u.max_life)
                .map(|u| u.id)
                .collect(),
            Target::RandomEnemyFollowersWith(kw, n) => {
                let pool: Vec<InstanceId> = self
                    .living_followers(opp)
                    .filter(|u| u.keywords.contains(kw))
                    .map(|u| u.id)
                    .collect();
                self.pick_random(pool, n)?
            }
            Target::EnemyHandFollowers | Target::AllyHandFollowers => {
                let seat = if t == Target::EnemyHandFollowers {
                    opp
                } else {
                    ctx.controller
                };
                self.hand_ids_where(seat, unseen, |c| db.get(c).kind == CardKind::Follower)?
            }
            Target::EnemyFollowersLifeAtMost(n) => self
                .living_followers(opp)
                .filter(|u| u.life <= i32::from(n))
                .map(|u| u.id)
                .collect(),
            Target::AllyAmulets => self
                .player(ctx.controller)
                .board
                .iter()
                .filter(|u| u.kind == CardKind::Amulet && !u.is_dead())
                .map(|u| u.id)
                .collect(),
            Target::AllyAmuletsOfTribe(tribe) => self
                .player(ctx.controller)
                .board
                .iter()
                .filter(|u| u.kind == CardKind::Amulet && !u.is_dead() && u.tribes.matches(tribe))
                .map(|u| u.id)
                .collect(),
            Target::RandomAllyNamed(card, n) => {
                let pool: Vec<InstanceId> = self
                    .player(ctx.controller)
                    .board
                    .iter()
                    .filter(|u| !u.is_dead() && u.card == card)
                    .map(|u| u.id)
                    .collect();
                self.pick_random(pool, n)?
            }
            Target::RandomAllyWhere(f, n) => {
                let pool: Vec<InstanceId> = self
                    .living_followers(ctx.controller)
                    .filter(|u| {
                        !(f.other && Some(u.id) == ctx.source)
                            && !(f.unevolved && u.evolution != Evolution::None)
                            && !(f.not_attacked && u.attacks > 0)
                            && u.keywords.contains(f.keywords)
                            && f.min_original_cost.is_none_or(|c| db.get(u.card).cost >= c)
                            && u.tribes.matches(f.tribe)
                    })
                    .map(|u| u.id)
                    .collect();
                self.pick_random(pool, n)?
            }
            Target::LeftmostAllyFollowerOfClass(class) => self
                .living_followers(ctx.controller)
                .find(|u| db.get(u.card).class == class)
                .map(|u| u.id)
                .into_iter()
                .collect(),
            // 場の古い順の先頭n枚：場の並びの先頭からn枚。
            Target::LeftmostAllyFollowers(n) => self
                .living_followers(ctx.controller)
                .take(usize::from(n))
                .map(|u| u.id)
                .collect(),
            Target::RandomOtherFollowers(n) => {
                let first = self.active().unwrap_or(ctx.controller);
                let pool: Vec<InstanceId> = [first, first.other()]
                    .into_iter()
                    .flat_map(|s| self.living_followers(s).map(|u| u.id))
                    .filter(|&id| Some(id) != ctx.source)
                    .collect();
                self.pick_random(pool, n)?
            }
            Target::RandomAllyWithLastWords(n) => {
                let pool: Vec<InstanceId> = self
                    .player(ctx.controller)
                    .board
                    .iter()
                    .filter(|u| !u.is_dead() && u.has_last_words(db))
                    .map(|u| u.id)
                    .collect();
                self.pick_random(pool, n)?
            }
            Target::AllyHandCardsOfClass(class) => {
                self.hand_ids_where(ctx.controller, unseen, |c| db.get(c).class == class)?
            }
            // 「自分の手札の（タイプ）・スペルすべて」（マナリア・スペル。タイプと種類の両方で絞る）。
            Target::AllyHandSpellsOfTribe(tribe) => {
                self.hand_ids_where(ctx.controller, unseen, |c| {
                    let def = db.get(c);
                    def.kind == CardKind::Spell && def.tribes.matches(tribe)
                })?
            }
            Target::AllyHandCards => self
                .player(ctx.controller)
                .hand
                .iter()
                .map(|h| h.id)
                .collect(),
            Target::Remembered => ctx.remembered.clone(),
            // 自分の場にある他のカードすべて（(card:10371110)・(card:10373110)・(card:10374110)）。
            // フォロワーとアミュレットで、能力を持つカード自身は除く。
            Target::OtherAllyCards => self
                .player(ctx.controller)
                .board
                .iter()
                .filter(|u| !u.is_dead() && Some(u.id) != ctx.source)
                .map(|u| u.id)
                .collect(),
            // 「相手の手札すべて」（(card:90044310)）：手札の並び順で返す。
            Target::EnemyHandCards => self.player(opp).hand.iter().map(|h| h.id).collect(),
            // 相手の場から、交戦相手を除くフォロワーをランダムにn枚（(card:10263110)）：交戦相手は `ctx.subject` で、いなければ相手のフォロワーすべてから選ぶ。
            Target::RandomEnemyFollowersExceptEngaged(n) => {
                let engaged = ctx.subject;
                let pool: Vec<InstanceId> = self
                    .living_followers(opp)
                    .filter(|u| Some(u.id) != engaged)
                    .map(|u| u.id)
                    .collect();
                self.pick_random(pool, n)?
            }
            // 相手の場から、攻撃力がn以下のフォロワーをランダムにX枚（(card:10364112)）：Xは解決する時点の値。
            // 攻撃力は現時点の値で絞る。
            Target::RandomEnemyFollowersAtkAtMost(atk, count) => {
                let n = self.eval_value(db, &count, ctx)?.clamp(0, 255) as u8;
                let pool: Vec<InstanceId> = self
                    .living_followers(opp)
                    .filter(|u| u.atk <= i32::from(atk))
                    .map(|u| u.id)
                    .collect();
                self.pick_random(pool, n)?
            }
            // 「自分の手札の（タイプ）・フォロワーすべて」（(card:10172130)）：「自分の手札の（タイプ）・スペルすべて」と対で、どちらもタイプと種類で絞る。
            Target::AllyHandFollowersOfTribe(tribe) => {
                self.hand_ids_where(ctx.controller, unseen, |c| {
                    let def = db.get(c);
                    def.kind == CardKind::Follower && def.tribes.matches(tribe)
                })?
            }
            // 相手の場の、それと同名のフォロワーすべて（(card:10334110)）。
            // 「それ」は同じ発動の中で先の能力が選んだカード（【超進化時】が【進化時】の選んだカードを指す）。
            // 同じ能力が選んだカード（(card:11074110)）も読む。
            // 同名は同じカードID [fact:card-id.same-name]。
            Target::EnemySameNameAsChosen => {
                let cards: Vec<CardId> = if ctx.activation_chosen.is_empty() {
                    ctx.chosen_cards.iter().flatten().copied().collect()
                } else {
                    ctx.activation_chosen.clone()
                };
                self.living_followers(opp)
                    .filter(|u| cards.contains(&u.card))
                    .map(|u| u.id)
                    .collect()
            }
            // 相手のフォロワーすべてと、そのリーダー（(card:10363210)・(card:90024310) ほか）：場の分はフォロワーだけ。
            // リーダーは `target_leaders` が返す（`Effect::SplitDamage` が余りをそこへ与える） [rule:damage.distribute-with-leader]。
            Target::EnemyFollowersAndLeader | Target::EnemyFollowersAndAllLeaders => {
                self.living_followers(opp).map(|u| u.id).collect()
            }
            Target::AllyFollowersAndLeader => self
                .living_followers(ctx.controller)
                .map(|u| u.id)
                .collect(),
            // 「自分の手札の（条件）・カードすべて」（(card:10114120)）。
            Target::AllyHandCardsMatching(filter) => {
                let hand = &self.player(ctx.controller).hand;
                let asked = |id| hand.iter().any(|h| h.id == id && unseen.asks(h));
                self.hand_matches(db, ctx.controller, &filter, ctx, asked)?
                    .into_iter()
                    .map(|(_, id)| id)
                    .collect()
            }
            // 「自分の手札の（条件）・カードからランダムn枚」（(card:10334120)）。
            Target::RandomAllyHandCardsMatching(filter, n) => {
                let seat = ctx.controller;
                let mut pool = self.hand_matches(db, seat, &filter, ctx, |_| true)?;
                // 選ばれた手札のカードは持ち主だけが知る [rule:visible.random-result] [rule:visible.hand-events]。
                let candidates = pool.iter().map(|&(_, id)| id).collect::<Vec<_>>();
                let mut out = Vec::new();
                while out.len() < usize::from(n) && !pool.is_empty() {
                    let values: Vec<RandomValue> = pool
                        .iter()
                        .map(|&(i, _)| self.hand_value(seat, i))
                        .collect();
                    let position = self.pick_private(seat, &values)?;
                    out.push(pool.remove(position).1);
                }
                // どの個体を選んだかを積む。後の段の「それ」はこのまとまりで指す。
                // 手札の中で起きることなので、枚数も持ち主だけが知る [rule:visible.hand-events]。
                let picked = self.trace_pick(
                    Selector::Zone {
                        seat: ctx.controller,
                        zone: ReserveZone::Hand,
                        filter: Box::new(filter),
                        narrow: Narrow::All,
                    },
                    Picker::Random(ctx.controller),
                    &out,
                    SeatSet::of(ctx.controller),
                    SeatSet::of(ctx.controller),
                    false,
                    None,
                    &candidates,
                    false,
                );
                ctx.last_pick = picked.group();
                out
            }
            Target::EnemyLeader
            | Target::OwnLeader
            | Target::MaxLifeLeaders
            | Target::AllLeaders
            | Target::MinLifeLeaders
            | Target::LinkedFaith => Vec::new(),
        })
    }

    /// `pool` からランダムに引いた、重複なしのn枚のユニット。値は場の位置で表す。
    pub(super) fn pick_random(
        &mut self,
        mut pool: Vec<InstanceId>,
        n: u8,
    ) -> Result<Vec<InstanceId>, Halt> {
        let mut out = Vec::new();
        while out.len() < usize::from(n) && !pool.is_empty() {
            let candidates = self.unit_values(&pool);
            let position = self.pick_public(&candidates)?;
            out.push(pool.remove(position));
        }
        Ok(out)
    }

    pub(super) fn target_leaders(&self, t: &Target, ctx: &Ctx) -> Vec<Seat> {
        match t {
            Target::EnemyLeader => vec![ctx.controller.other()],
            // 相手のフォロワーすべてと、そのリーダー：リーダーは相手プレイヤーの席 [rule:damage.followers-and-leader]。
            Target::EnemyFollowersAndLeader => vec![ctx.controller.other()],
            // 「…とリーダーすべて」（(card:10852120)）：両方のリーダー。`AllLeaders` と同じくターンプレイヤーが先。
            Target::EnemyFollowersAndAllLeaders => {
                let first = self.active().unwrap_or(ctx.controller);
                vec![first, first.other()]
            }
            Target::AllyFollowersAndLeader => vec![ctx.controller],
            Target::OwnLeader => vec![ctx.controller],
            Target::MaxLifeLeaders => {
                let first = self.active().unwrap_or(ctx.controller);
                let second = first.other();
                let l1 = self.player(first).life;
                let l2 = self.player(second).life;
                match l1.cmp(&l2) {
                    core::cmp::Ordering::Greater => vec![first],
                    core::cmp::Ordering::Less => vec![second],
                    core::cmp::Ordering::Equal => vec![first, second],
                }
            }
            Target::AllLeaders => {
                let first = self.active().unwrap_or(ctx.controller);
                vec![first, first.other()]
            }
            Target::MinLifeLeaders => {
                let first = self.active().unwrap_or(ctx.controller);
                let second = first.other();
                let l1 = self.player(first).life;
                let l2 = self.player(second).life;
                match l1.cmp(&l2) {
                    core::cmp::Ordering::Less => vec![first],
                    core::cmp::Ordering::Greater => vec![second],
                    core::cmp::Ordering::Equal => vec![first, second],
                }
            }
            Target::Chosen(n) if ctx.chosen_leader.get(*n).copied().unwrap_or(false) => {
                vec![ctx.controller.other()]
            }
            _ => Vec::new(),
        }
    }
}
