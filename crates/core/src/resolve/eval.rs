//! 条件と値の計算（`Cond`、`Value`）。

use alloc::vec::Vec;

use super::{
    CardDb, CardId, CardKind, Cond, Ctx, Evolution, Game, InstanceId, Keywords, ReferentGroups,
    SUPER_EVOLVE_TURN, Seat, Settled, Tribes, Unit, Value,
};

impl Game {
    pub(crate) fn eval_ctx(&self, controller: Seat, enhance: u8, super_evolving: bool) -> Ctx {
        Ctx {
            controller,
            source: None,
            enhance,
            gauge: None,
            super_evolving,
            chosen: Vec::new(),
            chosen_ally_kinds: Vec::new(),
            chosen_cards: Vec::new(),
            chosen_leader: Vec::new(),
            modes: Vec::new(),
            referents: ReferentGroups::default(),
            subject: None,
            discarded: Vec::new(),
            overflow_cost: 0,
            last_healed: 0,
            this_cost: None,
            source_card: None,
            source_options_used: None,
            rally: None,
            fused_cost: 0,
            fused_kinds: 0,
            remembered: Vec::new(),
            returned: 0,
            gone: None,
            this_spellboosts: 0,
            settled: Vec::new(),
            faith_split: [0; 3],
            destroyed: 0,
            deck_banished: 0,
            fanfare_activated: 0,
            activation_chosen: Vec::new(),
            activation_added: Vec::new(),
            activation_added_at: None,
            source_selector: None,
            reserve_at: None,
            chosen_groups: Vec::new(),
            added_group: None,
            remembered_at: None,
            last_pick: None,
        }
    }

    pub(crate) fn eval_value(&self, db: &CardDb, v: &Value, ctx: &Ctx) -> i32 {
        match v {
            Value::Const(n) => *n,
            Value::ThisCost => i32::from(ctx.this_cost.unwrap_or(0)),
            Value::DiscardedCost => ctx.discarded.iter().map(|&(_, cost)| i32::from(cost)).sum(),
            Value::AllyFollowerCount => self.living_followers(ctx.controller).count() as i32,
            Value::AllFollowerCount => {
                (self.living_followers(Seat::First).count()
                    + self.living_followers(Seat::Second).count()) as i32
            }
            Value::AddedCost => {
                let in_hand: i32 = self
                    .player(ctx.controller)
                    .hand
                    .iter()
                    .filter(|h| ctx.referents.added_all().contains(&h.id))
                    .map(|h| i32::from(h.cost(db.get(h.card))))
                    .sum();
                in_hand + ctx.overflow_cost
            }
            Value::LastHealed => ctx.last_healed,
            Value::Combo => i32::from(self.player(ctx.controller).combo),
            Value::OtherAllyFollowerCount => self
                .living_followers(ctx.controller)
                .filter(|u| Some(u.id) != ctx.source)
                .count() as i32,
            Value::ArtifactKinds => self.player(ctx.controller).artifacts_entered.len() as i32,
            Value::FusedCost => ctx.fused_cost,
            Value::FusedKinds => ctx.fused_kinds as i32,
            Value::AllyWardFollowerCount => self
                .living_followers(ctx.controller)
                .filter(|u| u.keywords.contains(Keywords::WARD))
                .count() as i32,
            Value::HandAmuletCount => self
                .player(ctx.controller)
                .hand
                .iter()
                .filter(|h| db.get(h.card).kind == CardKind::Amulet)
                .count() as i32,
            Value::ReturnedCount => ctx.returned as i32,
            Value::SpellboostsFrom(start) => start + i32::from(ctx.this_spellboosts),
            // 自分の場のその種類の印の数をXとする（土の印・証拠）。
            Value::AllySigils(kind) => self
                .player(ctx.controller)
                .board
                .iter()
                .filter(|u| !u.is_dead() && db.get(u.card).sigil_kind() == Some(*kind))
                .map(|u| i32::from(u.sigils))
                .sum(),
            // このバトル中に場に出た、このカード以外のカードXの枚数 [rule:count.same-name-entered-rest]。
            Value::EnteredThisBattleNamed(card) => {
                self.entered_this_battle(db, ctx.controller, *card, ctx.source)
            }
            Value::FaithSplit(i) => ctx.faith_split.get(usize::from(*i)).copied().unwrap_or(0),
            // 自分の場のフォロワーの数を、相手の場のフォロワーの数から引いた値（(card:10811110)）。
            Value::EnemyMinusAllyFollowerCount => {
                self.living_followers(ctx.controller.other()).count() as i32
                    - self.living_followers(ctx.controller).count() as i32
            }
            // 「Xは選んだカードの攻撃力」（(card:10473110)）。手札での変更も含む。
            Value::ChosenAttack(slot) => {
                ctx.chosen
                    .get(*slot)
                    .and_then(|ids| ids.first())
                    .map_or(0, |&id| {
                        if let Some((s, i)) = self.find_unit(id) {
                            return self.player(s).board[i].atk;
                        }
                        self.player(ctx.controller)
                            .hand
                            .iter()
                            .find(|h| h.id == id)
                            .map_or(0, |h| {
                                let def = db.get(h.card);
                                def.atk + h.atk_mod_total()
                            })
                    })
            }
            // 自分の場にいる、元のコストがn以上のフォロワーの数（(card:10674110) の【超進化時】）。
            Value::AllyFollowersOfOriginalCostAtLeast(n) => self
                .living_followers(ctx.controller)
                .filter(|u| db.get(u.card).cost >= *n)
                .count() as i32,
            Value::Neg(inner) => -self.eval_value(db, inner, ctx),
            // 自分の手札の枚数がX（(card:10111130) ほか）。
            // プレイしたカードはもう手札に無く、同じ能力の前の段で引いたカードは数える（《カードQ&A:10111130》）。
            // 絞り込みは `CardFilter`（タイプと種類。「コストXの…」も読む）。コストは現時点での手札のコスト。
            Value::HandCount(filter) => self
                .player(ctx.controller)
                .hand
                .iter()
                .filter(|h| {
                    let def = db.get(h.card);
                    self.filter_matches(db, filter, def, h.cost(def), ctx)
                })
                .count() as i32,
            Value::AllyFollowerCountOfTribe(tribe) => self
                .living_followers(ctx.controller)
                .filter(|u| u.tribes(db).matches(*tribe))
                .count() as i32,
            // 自分の場にある他のカードの数：フォロワーとアミュレット（能力を持つカード自身は除く）。
            Value::OtherAllyCardCount => self
                .player(ctx.controller)
                .board
                .iter()
                .filter(|u| !u.is_dead() && Some(u.id) != ctx.source)
                .count() as i32,
            // 自分のクレストの数がX：信仰は数えない [rule:crest.count-excludes-faith]。
            // 発動しているクレスト自身も含める [rule:crest.count-includes-self]。
            Value::CrestCount => self.player(ctx.controller).leader_area.crests.len() as i32,
            Value::DestroyedCount => ctx.destroyed as i32,
            Value::DeckBanishedCount => ctx.deck_banished as i32,
            Value::DiscardedCount => ctx.discarded.len() as i32,
            Value::EnemyLeaderMissingLife => {
                let p = self.player(ctx.controller.other());
                (p.max_life - p.life).max(0)
            }
            // 「Xは選んだカードの体力である」（(card:10262310)）。攻撃力と同じく、手札での変更も含む。
            Value::ChosenLife(slot) => {
                ctx.chosen
                    .get(*slot)
                    .and_then(|ids| ids.first())
                    .map_or(0, |&id| {
                        if let Some((s, i)) = self.find_unit(id) {
                            return self.player(s).board[i].life;
                        }
                        self.player(ctx.controller)
                            .hand
                            .iter()
                            .find(|h| h.id == id)
                            .map_or(0, |h| {
                                let def = db.get(h.card);
                                def.life + h.life_mod_total()
                            })
                    })
            }
            // このターンに破壊された自分の（タイプ）フォロワーの元の攻撃力と体力の合計（(card:90034120)）。
            // 破壊されたカードの印刷された値を足す 《FAQ:s99nerwk4》。
            // 破壊された(card:90034120) 自身も元の1/1で数える。
            Value::DestroyedTribeAtkThisTurn(tribe) => {
                self.destroyed_tribe_stats_this_turn(db, ctx.controller, *tribe, |def| def.atk)
            }
            Value::DestroyedTribeLifeThisTurn(tribe) => {
                self.destroyed_tribe_stats_this_turn(db, ctx.controller, *tribe, |def| def.life)
            }
            Value::ThisAtk => ctx
                .source
                .and_then(|id| self.find_unit(id))
                .map_or(0, |(s, i)| self.player(s).board[i].atk.max(0)),
            Value::ThisLife => ctx
                .source
                .and_then(|id| self.find_unit(id))
                .map_or(0, |(s, i)| self.player(s).board[i].life.max(0)),
            Value::If(c, a, b) => {
                if self.eval_cond(db, c, ctx) {
                    self.eval_value(db, a, ctx)
                } else {
                    self.eval_value(db, b, ctx)
                }
            }
        }
    }

    /// ターン終了を押した時点で決める条件を判定する [rule:turn-end.settled]。
    pub(super) fn eval_settled(&self, db: &CardDb, settled: Settled<'_>, ctx: &Ctx) -> bool {
        match settled {
            Settled::Cond(c) => self.eval_cond(db, c, ctx),
            // 「信仰値を-nして」は、ターン終了を押した時点のこのカードに紐づく信仰の値がn以上かで決まる [rule:turn-end.faith-pay-settled] [rule:faith.linked]。
            // 払うときに値を見直すのは `Effect::PayFaith` の解決。
            Settled::FaithPay { cost, .. } => self.faith_of(db, ctx).is_some_and(|i| {
                self.player(ctx.controller).leader_area.faiths[i].value >= u32::from(cost)
            }),
        }
    }

    pub(super) fn eval_cond(&self, db: &CardDb, c: &Cond, ctx: &Ctx) -> bool {
        let at = core::ptr::from_ref::<Cond>(c) as usize;
        if let Some(&(_, held)) = ctx.settled.iter().find(|(a, _)| *a == at) {
            return held;
        }
        let me = self.player(ctx.controller);
        match c {
            Cond::Enhanced(n) => ctx.enhance >= *n,
            Cond::Overflow => me.overflow(),
            Cond::SuperEvolving => ctx.super_evolving,
            Cond::MaxPpAtLeast(n) => me.max_pp >= *n,
            Cond::OwnLeaderLifeAtMost(n) => me.life <= *n,
            Cond::SuperEvolveTurn => me.turns_taken >= SUPER_EVOLVE_TURN[ctx.controller.index()],
            Cond::HandSpellsAtLeast(n) => {
                let spells = me
                    .hand
                    .iter()
                    .filter(|h| db.get(h.card).kind == CardKind::Spell)
                    .count();
                spells >= usize::from(*n)
            }
            Cond::OwnBoardAtLeast(n) => {
                me.board.iter().filter(|u| !u.is_dead()).count() >= usize::from(*n)
            }
            Cond::OwnEvolvedFollower => self
                .living_followers(ctx.controller)
                .any(|u| u.evolution != Evolution::None),
            Cond::OwnSuperEvolvedFollower => self
                .living_followers(ctx.controller)
                .any(|u| u.evolution == Evolution::SuperEvolved),
            // 【ラストワード】ではユニットはもう場にいない：死んだときの姿を読む [rule:grant.lastword-evolved-state]。
            Cond::ThisEvolved => match ctx.gone.as_ref() {
                Some(gone) => gone.form.evolution != Evolution::None,
                None => ctx
                    .source
                    .and_then(|id| self.find_unit(id))
                    .is_some_and(|(s, i)| self.player(s).board[i].evolution != Evolution::None),
            },
            Cond::DiscardedKind(kind) => {
                ctx.discarded.iter().any(|&(c, _)| db.get(c).kind == *kind)
            }
            Cond::ThisCostIs(n) => ctx.this_cost == Some(*n),
            Cond::AttackingFollower => ctx.subject.is_some(),
            Cond::EngagedDamaged => {
                ctx.subject
                    .and_then(|id| self.find_unit(id))
                    .is_some_and(|(s, i)| {
                        let u = &self.player(s).board[i];
                        u.life < u.max_life
                    })
            }
            Cond::SubjectOriginalCostIs(n) => ctx
                .subject
                .and_then(|id| self.find_unit(id))
                .is_some_and(|(s, i)| db.get(self.player(s).board[i].card).cost == *n),
            Cond::HandTopOriginalCostsExceed(n) => {
                let top = |seat: Seat| -> u32 {
                    let mut costs: Vec<u8> = self
                        .player(seat)
                        .hand
                        .iter()
                        .map(|h| db.get(h.card).cost)
                        .collect();
                    costs.sort_unstable_by(|a, b| b.cmp(a));
                    costs
                        .iter()
                        .take(usize::from(*n))
                        .map(|&c| u32::from(c))
                        .sum()
                };
                top(ctx.controller) > top(ctx.controller.other())
            }
            Cond::AttackedLeaderLastTurn => me.attacked_leader_last_turn,
            Cond::RallyAtLeast(n) => ctx.rally.unwrap_or(me.followers_entered) >= u16::from(*n),
            Cond::OwnTurn => self.active() == Some(ctx.controller),
            Cond::GaugeAtLeast(n) => ctx.gauge.is_some_and(|g| g >= u32::from(*n)),
            Cond::ComboAtLeast(n) => me.combo >= *n,
            Cond::OwnFollowerOriginalCostAtLeast(n) => self
                .living_followers(ctx.controller)
                .any(|u| db.get(u.card).cost >= *n),
            Cond::FusedCostAtLeast(n) => ctx.fused_cost >= i32::from(*n),
            Cond::FusedKindsAtLeast(n) => ctx.fused_kinds >= usize::from(*n),
            Cond::ArtifactKindsAtLeast(n) => me.artifacts_entered.len() >= usize::from(*n),
            Cond::DeckHighlander | Cond::DeckHighlanderAtPlay => {
                let mut names: Vec<&str> = me
                    .deck
                    .iter()
                    .map(|h| db.get(h.card).name.as_str())
                    .collect();
                names.sort_unstable();
                names.windows(2).all(|w| w[0] != w[1])
            }
            Cond::OwnAmuletsAtLeast(n) => {
                me.board
                    .iter()
                    .filter(|u| u.kind == CardKind::Amulet && !u.is_dead())
                    .count()
                    >= usize::from(*n)
            }
            Cond::OwnCardOriginalCostAtLeast(n) => me
                .board
                .iter()
                .any(|u| !u.is_dead() && db.get(u.card).cost >= *n),
            Cond::OwnCardsOfOriginalCostAtLeast { cost, count, other } => {
                // フォロワーとアミュレットを数える（証拠も1枚） [rule:cond.original-cost-count]。
                me.board
                    .iter()
                    .filter(|u| !u.is_dead() && (!other || Some(u.id) != ctx.source))
                    .filter(|u| db.get(u.card).cost == *cost)
                    .count()
                    >= usize::from(*count)
            }
            Cond::Chose(slot) => ctx.chosen.get(*slot).is_some_and(|c| !c.is_empty()),
            // 場を探さない：選んだカードが破壊されても、選んだときの答えのまま。
            Cond::ChoseAlly(slot, kind) => ctx
                .chosen_ally_kinds
                .get(*slot)
                .is_some_and(|kinds| kinds.contains(kind)),
            Cond::SubjectCostIn(mask) => ctx.subject.is_some_and(|id| {
                me.hand.iter().any(|h| {
                    h.id == id && {
                        let cost = h.cost(db.get(h.card));
                        cost < 16 && mask & (1 << cost) != 0
                    }
                })
            }),
            Cond::SubjectSuperEvolved => ctx
                .subject
                .and_then(|id| self.find_unit(id))
                .is_some_and(|(s, i)| self.player(s).board[i].evolution == Evolution::SuperEvolved),
            Cond::SubjectNamed(card) => {
                ctx.subject
                    .and_then(|id| self.find_unit(id))
                    .is_some_and(|(s, i)| {
                        db.get(self.player(s).board[i].card).name == db.get(*card).name
                    })
            }
            Cond::SubjectClass(class) => ctx
                .subject
                .and_then(|id| self.find_unit(id))
                .is_some_and(|(s, i)| db.get(self.player(s).board[i].card).class == *class),
            Cond::HandSameCostAtLeast(n) => {
                let mut counts = [0usize; 256];
                for h in &me.hand {
                    counts[usize::from(h.cost(db.get(h.card)))] += 1;
                }
                counts.iter().any(|&c| c >= usize::from(*n))
            }
            Cond::OwnLifeAboveEnemy => me.life > self.player(ctx.controller.other()).life,
            Cond::OwnLastWordsCard => me
                .board
                .iter()
                .any(|u| !u.is_dead() && u.has_last_words(db)),
            Cond::SpellboostsAtLeast(n) => ctx.this_spellboosts >= *n,
            // このバトル中に場に出た、このカード以外のカードXの枚数がn以上なら（(card:10931110)） [rule:count.same-name-entered]。
            Cond::EnteredThisBattleNamedAtLeast(card, n) => {
                self.entered_this_battle(db, ctx.controller, *card, ctx.source) >= i32::from(*n)
            }
            // 「自分の場にカードXがあるなら」。フォロワーとアミュレットのどちらでもよい。
            Cond::BattleEvolvesAtLeast(n) => me.battle_evolves >= *n,
            Cond::PlayedOriginalCostsInclude(costs) => me.played_original_costs & costs == *costs,
            Cond::OtherCardOfOriginalCostOnBoard(cost) => [Seat::First, Seat::Second]
                .into_iter()
                .flat_map(|s| self.player(s).board.iter())
                .any(|u| !u.is_dead() && Some(u.id) != ctx.source && db.get(u.card).cost == *cost),
            Cond::OwnNamedOnBoard(card) => me
                .board
                .iter()
                .any(|u| !u.is_dead() && db.get(u.card).name == db.get(*card).name),
            Cond::BothMaxPpAtLeast(n) => {
                me.max_pp >= *n && self.player(ctx.controller.other()).max_pp >= *n
            }
            Cond::NoAllyFollowerAttackedThisTurn => !me.follower_attacked_this_turn,
            Cond::ThisLifeAtMost(n) => ctx
                .source
                .and_then(|id| self.find_unit(id))
                .is_some_and(|(s, i)| self.player(s).board[i].life <= *n),
            Cond::ThisAtkLessThanLife => {
                ctx.source
                    .and_then(|id| self.find_unit(id))
                    .is_some_and(|(s, i)| {
                        let u = &self.player(s).board[i];
                        u.atk < u.life
                    })
            }
            Cond::ThisAtkGreaterThanLife => ctx
                .source
                .and_then(|id| self.find_unit(id))
                .is_some_and(|(s, i)| {
                    let u = &self.player(s).board[i];
                    u.atk > u.life
                }),
            Cond::ActedAmuletThisTurn(tribe) => {
                me.engaged_amulet_this_turn && me.engaged_amulets_this_turn.matches(*tribe)
            }
            Cond::SubjectHasKeyword(kw) => ctx
                .subject
                .and_then(|id| self.find_unit(id))
                .is_some_and(|(s, i)| self.player(s).board[i].keywords.contains(*kw)),
            Cond::HandCountAtLeast(n) => me.hand.len() >= usize::from(*n),
            // 「これが超進化後なら」（(card:10153110)）：ふつうの進化では成り立たない。
            // 【ラストワード】では、`Cond::ThisEvolved` と同じく死んだときの姿を読む。
            Cond::ThisSuperEvolved => match ctx.gone.as_ref() {
                Some(gone) => gone.form.evolution == Evolution::SuperEvolved,
                None => ctx
                    .source
                    .and_then(|id| self.find_unit(id))
                    .is_some_and(|(s, i)| {
                        self.player(s).board[i].evolution == Evolution::SuperEvolved
                    }),
            },
            Cond::Not(inner) => !self.eval_cond(db, inner, ctx),
        }
    }

    /// このターンに破壊された自分の（タイプ）フォロワーの元の攻撃力と体力の合計（(card:90034120)） 《FAQ:s99nerwk4》。
    /// `stat` で攻撃力か体力を選ぶ。
    fn destroyed_tribe_stats_this_turn(
        &self,
        db: &CardDb,
        seat: Seat,
        tribe: Tribes,
        stat: impl Fn(&crate::card::CardDef) -> i32,
    ) -> i32 {
        self.player(seat)
            .destroyed_followers_this_turn
            .iter()
            .filter_map(|&c| {
                let def = db.get(c);
                def.tribes.matches(tribe).then(|| stat(def))
            })
            .sum()
    }

    /// `card` と同じ名前で、このバトル中に自分の場に出たカードXの枚数（(card:10931110)） [rule:count.same-name-entered-rest]。
    /// `entered_by_card` はカード定義ごとの数なので、同じ名前の定義の項目をすべて合算する。
    /// `source` が同名でまだ場にいるなら1を引く（このカード自身は数えない）。
    /// 場の上限で出られなかったものと変身は `arrive` を通らないので数に入っていない。
    pub(super) fn entered_this_battle(
        &self,
        db: &CardDb,
        seat: Seat,
        card: CardId,
        source: Option<InstanceId>,
    ) -> i32 {
        let name = &db.get(card).name;
        let entered: i32 = self
            .player(seat)
            .entered_by_card
            .iter()
            .filter(|(c, _)| db.get(*c).name == *name)
            .map(|&(_, n)| i32::from(n))
            .sum();
        let itself = source
            .and_then(|id| self.find_unit(id))
            .is_some_and(|(s, i)| db.get(self.player(s).board[i].card).name == *name);
        entered - i32::from(itself)
    }

    // ----- 選ぶこと -------------------------------------------------------

    /// 相手の能力の選択に選ばれるか（【オーラ】・【潜伏】・印を持つアミュレットは選ばれない） [rule:random.distinct] [rule:earth-sigil.untargetable] [rule:evidence.untargetable]。
    pub(super) fn chosen_by_enemy(u: &Unit) -> bool {
        !u.keywords.contains(Keywords::AURA)
            && !u.keywords.contains(Keywords::AMBUSH)
            && !u.has_sigils()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardDef;
    use crate::state::Held;
    use alloc::string::ToString;
    use alloc::vec;
    const SAME_NAME_A: u32 = 1;
    const SAME_NAME_B: u32 = 2;
    const OTHER_NAME: u32 = 3;

    /// 同じ名前のフォロワー2種と、別の名前のフォロワー1種。
    fn db() -> CardDb {
        let mut db = CardDb::new();
        for (id, name) in [
            (SAME_NAME_A, "same name"),
            (SAME_NAME_B, "same name"),
            (OTHER_NAME, "other name"),
        ] {
            db.insert(CardDef {
                id: CardId::new(id),
                name: name.to_string(),
                kind: CardKind::Follower,
                cost: 1,
                atk: 1,
                life: 1,
                ..Default::default()
            });
        }
        db
    }

    fn game(db: &CardDb) -> Game {
        let deck = vec![CardId::new(SAME_NAME_A); 10];
        Game::new(db, [deck.clone(), deck], 1).expect("a valid deck")
    }

    fn board_unit(id: InstanceId, card: CardId) -> Unit {
        Unit {
            id,
            card,
            kind: CardKind::Follower,
            atk: 1,
            life: 1,
            max_life: 1,
            keywords: Keywords::NONE,
            evolution: Evolution::None,
            entered_turn: 0,
            attacks: 0,
            destroyed: false,
            temp_atk: 0,
            temp_keywords: Keywords::NONE,
            opp_turn_keywords: Keywords::NONE,
            opp_turn_until: 0,
            countdown: None,
            sigils: 0,
            fused_kinds: 0,
            engage_used: false,
            once_used: false,
            seq_step: 0,
            options_used: 0,
            granted: Vec::new(),
            held: Held::ALL,
            hand_granted: 0,
            fused_public: false,
            copy_source: InstanceId::NONE,
            board_loss: crate::BoardLoss::None,
            extra_tribes: Tribes::NONE,
        }
    }

    #[test]
    fn entered_this_battle_counts_every_entry_with_the_same_name() {
        let db = db();
        let mut game = game(&db);
        game.players[Seat::First.index()].entered_by_card =
            vec![(CardId::new(SAME_NAME_A), 2), (CardId::new(SAME_NAME_B), 3)];
        assert_eq!(
            game.entered_this_battle(&db, Seat::First, CardId::new(SAME_NAME_A), None),
            5
        );

        game.players[Seat::First.index()].entered_by_card =
            vec![(CardId::new(SAME_NAME_A), 2), (CardId::new(OTHER_NAME), 7)];
        assert_eq!(
            game.entered_this_battle(&db, Seat::First, CardId::new(SAME_NAME_A), None),
            2
        );
    }

    #[test]
    fn entered_this_battle_does_not_count_the_source_of_the_same_name() {
        let db = db();
        let mut game = game(&db);
        game.players[Seat::First.index()].entered_by_card =
            vec![(CardId::new(SAME_NAME_A), 2), (CardId::new(SAME_NAME_B), 3)];
        let source = InstanceId(1 << 31);
        game.players[Seat::First.index()]
            .board
            .push(board_unit(source, CardId::new(SAME_NAME_A)));
        assert_eq!(
            game.entered_this_battle(&db, Seat::First, CardId::new(SAME_NAME_A), Some(source)),
            4
        );
    }
}
