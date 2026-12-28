//! カードが読む数（カード情報の行）と対局中の集計（詳細情報）。
//!
//! 行の種類はカードIDではなく能力が読む条件と値の型から決める。
//! `match` を網羅にし、型を追加したときは行の出し方も明示させる。

use std::collections::{BTreeMap, BTreeSet};

use cardsim_core::{
    Ability, AbilityRead, Actor, CardDb, CardFilter, CardId, CardKind, ChoiceFilter, ChoiceSpec,
    Cond, Effect, Game, InstanceId, Keywords, ReserveCard, Seat, SigilKind, Tribes, Trigger, Unit,
    Value,
    effect::{Event, Target},
};
use cardsim_data::CardCatalog;

use crate::board::{Visibility, card_name, tribe_names};

/// 行が表す数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CountKind {
    /// 【奥義】のゲージ。
    Ougi,
    /// 【解放奥義】のゲージ。
    KaihouOugi,
    /// 【連携】。
    Rally,
    /// 進化した回数。
    BattleEvolves,
    /// 元のコストの集合。ビットnはコストnに対応する。`wanted` は条件の集合、`played` はそのうちプレイ済みのコスト。
    PlayedOriginalCosts {
        wanted: u16,
        played: u16,
    },
    /// このバトルで場に出た `card` の数。`name` は能力を持つカードと別名の場合に使う。
    EnteredNamed {
        card: CardId,
        name: Option<String>,
    },
    ArtifactKinds,
    /// 融合した種類の数。条件だけが読み、条件の数が1なら融合の有無。
    FusedKinds,
    /// スペルブーストの回数。
    Spellboost,
    /// 初期値に【スペルブースト時】の能力で増えた分を足したX。
    SpellboostX,
    ThisCost,
    AllyFollowers,
    AllFollowers,
    Combo,
    ThisAtk,
    ThisLife,
    OtherAllyFollowers,
    AllyWardFollowers,
    HandAmulets,
    Sigils(SigilKind),
    /// 相手の場のフォロワー数から自分の場のフォロワー数を引いた値。
    FollowerDifference,
    OriginalCostFollowers(u8),
    /// 手札でフィルターに適合するカードの枚数。
    HandCards(CardFilter),
    /// 自分の場の指定タイプのフォロワーの数。`names` はタイプの名前。
    TribeFollowers {
        tribes: Tribes,
        names: Vec<String>,
    },
    OtherAllyCards,
    Crests,
    EnemyMissingLife,
    Countdown,
}

/// 文面のXの名前の付け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XForm {
    /// 「X（何の数か）」。
    Named,
    /// 「X（今プレイすると）」：手札のカードで、プレイすると数が動くもの。
    PlayNow,
    /// 「X」だけ。
    Bare,
    /// 同じカードが異なる値を読むときは、「X」を付けずに数の名前だけを出す。
    Unlettered,
}

/// カード情報の1行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountRow {
    pub kind: CountKind,
    /// 今の値。手札のカードのXは、今プレイしたときの値。
    pub value: i32,
    /// 条件の数。
    pub goal: Option<i32>,
    /// 文面のXなら、名前の付け方。
    pub x: Option<XForm>,
}

/// 行を作るのに読むもの。
pub(crate) struct Counter<'a> {
    pub game: &'a Game,
    pub db: &'a CardDb,
    pub catalog: &'a CardCatalog,
    pub visibility: Visibility,
}

/// 数を読むカードがある場所。
#[derive(Clone, Copy)]
enum Place<'a> {
    Hand(InstanceId),
    Board(&'a Unit),
    Crest(InstanceId),
}

/// まだ条件の数を選んでいない行。
struct Draft {
    kind: CountKind,
    value: i32,
    goals: Vec<i32>,
    x: bool,
}

/// 値を表示できる条件。
enum Secrecy {
    /// 公開の情報。
    Public,
    /// 手札の中身。手札を表にしていなければ見えない。
    Hand,
    /// 融合した種類。公開していない融合は、手札を表にしていなければ見えない [rule:fusion.revealed]。
    Fusion,
}

impl Counter<'_> {
    /// 表向きの手札にあるカードの行。
    pub(crate) fn hand(&self, seat: Seat, card: InstanceId) -> Vec<CountRow> {
        let Some(hand_card) = self.game.player(seat).hand.iter().find(|h| h.id == card) else {
            return Vec::new();
        };
        let Ok((id, _)) = hand_card.seen() else {
            return Vec::new();
        };
        self.rows(seat, id, Place::Hand(card))
    }

    /// 場のカードの行。
    pub(crate) fn unit(&self, seat: Seat, unit: &Unit) -> Vec<CountRow> {
        self.rows(seat, unit.card, Place::Board(unit))
    }

    /// クレストの行。
    pub(crate) fn crest(&self, seat: Seat, card: CardId, instance: InstanceId) -> Vec<CountRow> {
        self.rows(seat, card, Place::Crest(instance))
    }

    fn rows(&self, seat: Seat, card: CardId, place: Place<'_>) -> Vec<CountRow> {
        if !self.db.contains(card) {
            return Vec::new();
        }
        let def = self.db.get(card);
        let reads: Vec<(&Ability, Vec<AbilityRead<'_>>)> = self
            .abilities(seat, card, place)
            .into_iter()
            .map(|ability| (ability, ability.reads()))
            .collect();
        let x_start = reads
            .iter()
            .flat_map(|(_, reads)| reads)
            .find_map(|read| match read {
                AbilityRead::Value(Value::XFrom(n)) => Some(*n),
                _ => None,
            })
            .unwrap_or(0);
        // 違う値を2種類以上読むカードは、どれがXかを型から決められない。
        let mut read_values: Vec<&Value> = Vec::new();
        for read in reads.iter().flat_map(|(_, reads)| reads) {
            if let AbilityRead::Value(value) = read
                && !matches!(value, Value::Const(_) | Value::Neg(_) | Value::If(..))
                && !read_values.contains(value)
            {
                read_values.push(value);
            }
        }
        let many_values = read_values.len() > 1;

        let mut drafts: Vec<Draft> = Vec::new();
        // 【スペルブースト時】の能力が処理待ちの間は、スペルブーストの回数とXの増加分が異なる [rule:spellboost.x-raised]。
        if let Place::Hand(id) = place
            && def.has_spellboost
            && let Some(card) = self.game.player(seat).hand.iter().find(|h| h.id == id)
            && let Ok((_, state)) = card.seen()
        {
            add(
                &mut drafts,
                CountKind::Spellboost,
                i32::from(state.spellboosts),
                None,
                false,
            );
        }
        for (ability, reads) in &reads {
            // 自身が場に出たときにしか働かない能力には、場で同名カードの数を表示しない。
            // 変身後のカードは場に出た枚数に含まれず、自身の分を引くと1枚少なくなる [rule:count.same-name-entered] [rule:transform.no-enter]。
            let spent =
                matches!(place, Place::Board(_)) && works_only_on_own_entry(ability.trigger);
            let mut steps: Vec<&Effect> = Vec::new();
            for read in reads {
                match *read {
                    AbilityRead::Step(step) => steps.push(step),
                    AbilityRead::Cond(Cond::EnteredThisBattleNamedAtLeast(..))
                    | AbilityRead::Value(Value::EnteredThisBattleNamed(_))
                        if spent => {}
                    AbilityRead::Cond(cond) => {
                        if let Some((kind, value, goal)) =
                            self.condition(seat, card, place, cond, x_start)
                        {
                            let x = kind == CountKind::SpellboostX;
                            add(&mut drafts, kind, value, Some(goal), x);
                        }
                    }
                    AbilityRead::Value(value) => {
                        if value.reads_resolution()
                            || steps
                                .iter()
                                .any(|step| moves(step, &ability.choices, def.kind, value))
                            || (matches!(place, Place::Board(_))
                                && ability.trigger == Trigger::Fanfare
                                && moves_when_played(value))
                        {
                            continue;
                        }
                        if let Some((kind, now)) = self.value(seat, card, place, value) {
                            add(&mut drafts, kind, now, None, true);
                        }
                    }
                }
            }
        }

        drafts
            .into_iter()
            .map(|draft| {
                let goal = draft
                    .goals
                    .iter()
                    .copied()
                    .filter(|&goal| draft.value < goal)
                    .min()
                    .or_else(|| draft.goals.iter().copied().max());
                let value = if draft.kind == CountKind::FusedKinds && goal == Some(1) && !draft.x {
                    draft.value.min(1)
                } else {
                    draft.value
                };
                let x = draft.x.then(|| {
                    if many_values {
                        XForm::Unlettered
                    } else if draft.kind == CountKind::SpellboostX {
                        XForm::Bare
                    } else if matches!(place, Place::Hand(_)) && kind_moves_when_played(&draft.kind)
                    {
                        XForm::PlayNow
                    } else {
                        XForm::Named
                    }
                });
                CountRow {
                    kind: draft.kind,
                    value,
                    goal,
                    x,
                }
            })
            .collect()
    }

    /// `place` のカードが今持っている能力。場と手札のカードは、失っていない印刷の能力の後に与えられたテキストが並ぶ。
    /// 与えられたテキストの「これ」と「同名」は、持っているカードを指す [rule:text.works-as-holder]。
    fn abilities(&self, seat: Seat, card: CardId, place: Place<'_>) -> Vec<&Ability> {
        let granted =
            |&(source, index): &(CardId, u8)| &self.db.get(source).abilities[usize::from(index)];
        let printed = self.db.get(card).card_abilities();
        match place {
            Place::Board(unit) => unit
                .abilities(self.db)
                .map(|(source, index, _)| granted(&(source, index)))
                .collect(),
            Place::Hand(id) => {
                let hand = &self.game.player(seat).hand;
                let Some(held) = hand.iter().find(|h| h.id == id).map(ReserveCard::state) else {
                    return Vec::new();
                };
                let given = held.granted.iter().flat_map(|given| given.iter());
                printed
                    .filter(|&(index, _)| held.held.holds(index))
                    .map(|(_, ability)| ability)
                    .chain(given.map(granted))
                    .collect()
            }
            Place::Crest(_) => printed.map(|(_, ability)| ability).collect(),
        }
    }

    /// `place` のカードが読む `value` の今の値。
    fn now(&self, seat: Seat, place: Place<'_>, value: &Value) -> Option<i32> {
        match place {
            Place::Hand(id) => self.game.play_value(self.db, seat, id, value),
            Place::Board(unit) => self.game.board_value(self.db, unit.id, value),
            Place::Crest(id) => self.game.board_value(self.db, id, value),
        }
    }

    fn visible(&self, seat: Seat, place: Place<'_>, secrecy: &Secrecy) -> bool {
        if self.visibility.hand_face_up[seat.index()] {
            return true;
        }
        match secrecy {
            Secrecy::Public => true,
            Secrecy::Hand => false,
            Secrecy::Fusion => matches!(place, Place::Board(unit) if unit.fused_public),
        }
    }

    /// 条件から作る行の種類・現在値・条件の数。
    fn condition(
        &self,
        seat: Seat,
        card: CardId,
        place: Place<'_>,
        cond: &Cond,
        x_start: i32,
    ) -> Option<(CountKind, i32, i32)> {
        let tally = &self.game.player(seat).tally;
        match cond {
            Cond::GaugeAtLeast(n) => {
                let Place::Hand(id) = place else {
                    return None;
                };
                let kind = if *n >= 15 {
                    CountKind::KaihouOugi
                } else {
                    CountKind::Ougi
                };
                let gauge = self.game.ougi_gauge(seat, id)?;
                Some((kind, i32::try_from(gauge).ok()?, i32::from(*n)))
            }
            Cond::RallyAtLeast(n) => Some((
                CountKind::Rally,
                i32::from(tally.followers_entered),
                i32::from(*n),
            )),
            Cond::BattleEvolvesAtLeast(n) => Some((
                CountKind::BattleEvolves,
                i32::from(tally.battle_evolves),
                i32::from(*n),
            )),
            Cond::PlayedOriginalCostsInclude(wanted) => {
                let played = tally.played_original_costs & wanted;
                Some((
                    CountKind::PlayedOriginalCosts {
                        wanted: *wanted,
                        played,
                    },
                    played.count_ones() as i32,
                    wanted.count_ones() as i32,
                ))
            }
            Cond::EnteredThisBattleNamedAtLeast(named, n) => {
                let value = self.now(seat, place, &Value::EnteredThisBattleNamed(*named))?;
                Some((self.entered_kind(card, *named), value, i32::from(*n)))
            }
            Cond::ArtifactKindsAtLeast(n) => {
                let value = self.now(seat, place, &Value::ArtifactKinds)?;
                Some((CountKind::ArtifactKinds, value, i32::from(*n)))
            }
            Cond::XRaisedAtLeast(n) => {
                let Place::Hand(_) = place else {
                    return None;
                };
                let value = self.now(seat, place, &Value::XFrom(x_start))?;
                Some((CountKind::SpellboostX, value, x_start + i32::from(*n)))
            }
            Cond::FusedKindsAtLeast(n) => {
                if !self.visible(seat, place, &Secrecy::Fusion) {
                    return None;
                }
                let value = self.now(seat, place, &Value::FusedKinds)?;
                Some((CountKind::FusedKinds, value, i32::from(*n)))
            }
            // 中の条件は別に読まれる。
            Cond::Not(_) => None,
            // 出さない：盤面を見れば分かる数（手札の枚数、場の数、体力など）、盤面に大きく出る【コンボ_n】、
            // 数ではない状態、前の段か選択の結果。
            Cond::Enhanced(_)
            | Cond::Overflow
            | Cond::SuperEvolving
            | Cond::MaxPpAtLeast(_)
            | Cond::OwnLeaderLifeAtMost(_)
            | Cond::SuperEvolveTurn
            | Cond::HandSpellsAtLeast(_)
            | Cond::OwnBoardAtLeast(_)
            | Cond::OwnSuperEvolvedFollower
            | Cond::OwnEvolvedFollower
            | Cond::ThisEvolved
            | Cond::DiscardedKind(_)
            | Cond::ThisCostIs(_)
            | Cond::ThisCostAtMost(_)
            | Cond::OwnLeaderDamagedThisTurn
            | Cond::AttackingFollower
            | Cond::EngagedDamaged
            | Cond::HandTopOriginalCostsExceed(_)
            | Cond::AttackedLeaderLastTurn
            | Cond::OwnTurn
            | Cond::ComboAtLeast(_)
            | Cond::OwnFollowerOriginalCostAtLeast(_)
            | Cond::FusedCostAtLeast(_)
            | Cond::DeckHighlander
            | Cond::OwnAmuletsAtLeast(_)
            | Cond::OwnCardOriginalCostAtLeast(_)
            | Cond::OwnCardsOfOriginalCostAtLeast { .. }
            | Cond::Chose(_)
            | Cond::ChoseAlly(..)
            | Cond::HandSameCostAtLeast(_)
            | Cond::OwnLifeAboveEnemy
            | Cond::OwnLifeBelowEnemy
            | Cond::HandAndDeckAtLeast(..)
            | Cond::OwnLastWordsCard
            | Cond::OwnNamedOnBoard(_)
            | Cond::BothMaxPpAtLeast(_)
            | Cond::NoAllyFollowerAttackedThisTurn
            | Cond::ThisLifeAtMost(_)
            | Cond::ThisAtkLessThanLife
            | Cond::ThisAtkGreaterThanLife
            | Cond::ActedAmuletThisTurn(_)
            | Cond::HandCountAtLeast(_)
            | Cond::ThisSuperEvolved
            | Cond::OtherCardOfOriginalCostOnBoard(_)
            | Cond::DeckHighlanderAtPlay => None,
        }
    }

    fn entered_kind(&self, card: CardId, named: CardId) -> CountKind {
        CountKind::EnteredNamed {
            card: named,
            name: (named != card).then(|| card_name(self.db, self.catalog.get(named), named)),
        }
    }

    /// 値（文面のX）から作る行の種類と現在値。
    fn value(
        &self,
        seat: Seat,
        card: CardId,
        place: Place<'_>,
        value: &Value,
    ) -> Option<(CountKind, i32)> {
        let in_hand = matches!(place, Place::Hand(_));
        let (kind, secrecy) = match value {
            Value::ThisCost if in_hand => (CountKind::ThisCost, Secrecy::Public),
            Value::XFrom(_) if in_hand => (CountKind::SpellboostX, Secrecy::Public),
            Value::AllyFollowerCount => (CountKind::AllyFollowers, Secrecy::Public),
            Value::AllFollowerCount => (CountKind::AllFollowers, Secrecy::Public),
            Value::Combo => (CountKind::Combo, Secrecy::Public),
            Value::ThisAtk => (CountKind::ThisAtk, Secrecy::Public),
            Value::ThisLife => (CountKind::ThisLife, Secrecy::Public),
            Value::OtherAllyFollowerCount => (CountKind::OtherAllyFollowers, Secrecy::Public),
            Value::ArtifactKinds => (CountKind::ArtifactKinds, Secrecy::Public),
            Value::FusedKinds => (CountKind::FusedKinds, Secrecy::Fusion),
            Value::AllyWardFollowerCount => (CountKind::AllyWardFollowers, Secrecy::Public),
            Value::HandAmuletCount => (CountKind::HandAmulets, Secrecy::Hand),
            Value::AllySigils(kind) => (CountKind::Sigils(*kind), Secrecy::Public),
            Value::EnteredThisBattleNamed(named) => {
                (self.entered_kind(card, *named), Secrecy::Public)
            }
            Value::EnemyMinusAllyFollowerCount => (CountKind::FollowerDifference, Secrecy::Public),
            Value::AllyFollowersOfOriginalCostAtLeast(n) => {
                (CountKind::OriginalCostFollowers(*n), Secrecy::Public)
            }
            Value::HandCount(filter) => (
                CountKind::HandCards(filter.clone()),
                // 手札の枚数は公開。
                if *filter == CardFilter::ANY {
                    Secrecy::Public
                } else {
                    Secrecy::Hand
                },
            ),
            Value::AllyFollowerCountOfTribe(tribes) => (
                CountKind::TribeFollowers {
                    tribes: *tribes,
                    names: tribe_names(*tribes, self.catalog),
                },
                Secrecy::Public,
            ),
            Value::OtherAllyCardCount => (CountKind::OtherAllyCards, Secrecy::Public),
            Value::CrestCount => (CountKind::Crests, Secrecy::Public),
            Value::EnemyLeaderMissingLife => (CountKind::EnemyMissingLife, Secrecy::Public),
            Value::ThisCountdown => (CountKind::Countdown, Secrecy::Public),
            // 出さない値は、定数・手札に限って意味がある値（手札以外の場合）・前の段か選択の結果で決まる値・解決時に自身が加わる値。
            // `Neg` と `If` の中の値は別に読まれる。
            Value::Const(_)
            | Value::ThisCost
            | Value::XFrom(_)
            | Value::DiscardedCost
            | Value::AddedCost
            | Value::LastHealed
            | Value::FusedCost
            | Value::ReturnedCount
            | Value::FaithSplit(_)
            | Value::ChosenAttack(_)
            | Value::ChosenLife(_)
            | Value::DestroyedCount
            | Value::DeckBanishedCount
            | Value::DiscardedCount
            | Value::DestroyedTribeAtkThisTurn(_)
            | Value::DestroyedTribeLifeThisTurn(_)
            | Value::Neg(_)
            | Value::If(..) => return None,
        };
        if !self.visible(seat, place, &secrecy) {
            return None;
        }
        Some((kind, self.now(seat, place, value)?))
    }
}

/// 同じ数の行があれば条件の数とXの印を足し、無ければ行を作る。
fn add(drafts: &mut Vec<Draft>, kind: CountKind, value: i32, goal: Option<i32>, x: bool) {
    if let Some(draft) = drafts.iter_mut().find(|draft| draft.kind == kind) {
        draft.goals.extend(goal);
        draft.x |= x;
        return;
    }
    drafts.push(Draft {
        kind,
        value,
        goals: goal.into_iter().collect(),
        x,
    });
}

/// 【ファンファーレ】か「これが場に出たとき」か。
fn works_only_on_own_entry(trigger: Trigger) -> bool {
    match trigger {
        Trigger::Fanfare => true,
        Trigger::On(watch) => watch.event == Event::Entered && watch.actor == Actor::This,
        Trigger::Spell
        | Trigger::Evolve
        | Trigger::SuperEvolve
        | Trigger::Engage(_)
        | Trigger::Fused => false,
    }
}

/// カードをプレイすると数が動く値。
fn moves_when_played(value: &Value) -> bool {
    match value {
        Value::Combo
        | Value::HandCount(_)
        | Value::HandAmuletCount
        | Value::AllyFollowerCount
        | Value::AllFollowerCount
        | Value::AllyWardFollowerCount
        | Value::AllyFollowersOfOriginalCostAtLeast(_)
        | Value::AllyFollowerCountOfTribe(_)
        | Value::EnemyMinusAllyFollowerCount => true,
        // 「他の」の数はプレイするカードを数えないので動かない。
        Value::OtherAllyFollowerCount
        | Value::OtherAllyCardCount
        | Value::Const(_)
        | Value::DiscardedCost
        | Value::ThisCost
        | Value::AddedCost
        | Value::LastHealed
        | Value::ThisAtk
        | Value::ThisLife
        | Value::ArtifactKinds
        | Value::FusedCost
        | Value::FusedKinds
        | Value::ReturnedCount
        | Value::XFrom(_)
        | Value::AllySigils(_)
        | Value::EnteredThisBattleNamed(_)
        | Value::FaithSplit(_)
        | Value::ChosenAttack(_)
        | Value::Neg(_)
        | Value::If(..)
        | Value::CrestCount
        | Value::DestroyedCount
        | Value::ChosenLife(_)
        | Value::DestroyedTribeAtkThisTurn(_)
        | Value::DestroyedTribeLifeThisTurn(_)
        | Value::DeckBanishedCount
        | Value::DiscardedCount
        | Value::EnemyLeaderMissingLife
        | Value::ThisCountdown => false,
    }
}

/// 行の種類から、プレイで値が変わるかを判定する。
fn kind_moves_when_played(kind: &CountKind) -> bool {
    match kind {
        CountKind::Combo
        | CountKind::HandCards(_)
        | CountKind::HandAmulets
        | CountKind::AllyFollowers
        | CountKind::AllFollowers
        | CountKind::AllyWardFollowers
        | CountKind::OriginalCostFollowers(_)
        | CountKind::TribeFollowers { .. }
        | CountKind::FollowerDifference => true,
        CountKind::Ougi
        | CountKind::KaihouOugi
        | CountKind::Rally
        | CountKind::BattleEvolves
        | CountKind::PlayedOriginalCosts { .. }
        | CountKind::EnteredNamed { .. }
        | CountKind::ArtifactKinds
        | CountKind::FusedKinds
        | CountKind::Spellboost
        | CountKind::SpellboostX
        | CountKind::ThisCost
        | CountKind::ThisAtk
        | CountKind::ThisLife
        | CountKind::OtherAllyFollowers
        | CountKind::Sigils(_)
        | CountKind::OtherAllyCards
        | CountKind::Crests
        | CountKind::EnemyMissingLife
        | CountKind::Countdown => false,
    }
}

/// 段が変えるもの。
#[derive(Clone, Copy, Default)]
struct Changes {
    hand: bool,
    /// 自分の場に能力を持つカード以外のカードが出入りする。
    own_board: bool,
    /// 能力を持つカード自身が場を離れうるか、数え方が変わりうる。
    self_board: bool,
    enemy_board: bool,
    /// 自分の場にカードが出る。
    entering: bool,
    /// 自分の場のフォロワーのタイプが変わる。
    tribes: bool,
    this: bool,
    enemy_life: bool,
    crests: bool,
    sigils: bool,
    combo: bool,
    countdown: bool,
}

/// 対象が届く先。
#[derive(Clone, Copy, Default)]
struct Reach {
    this: bool,
    own: bool,
    enemy: bool,
    enemy_leader: bool,
}

impl Reach {
    fn or(self, other: Reach) -> Reach {
        Reach {
            this: self.this || other.this,
            own: self.own || other.own,
            enemy: self.enemy || other.enemy,
            enemy_leader: self.enemy_leader || other.enemy_leader,
        }
    }
}

/// `step` が `value` の数えるものを変えうるか。変わるなら現在値は解決時の値として出せない。
/// `kind` は能力を持つカードの種類。アミュレット自身が場を離れてもフォロワー数は変わらない。
fn moves(step: &Effect, choices: &[ChoiceSpec], kind: CardKind, value: &Value) -> bool {
    let changes = changes(step, choices);
    let followers = changes.own_board || (changes.self_board && kind == CardKind::Follower);
    match value {
        Value::HandCount(_) | Value::HandAmuletCount => changes.hand,
        Value::AllyFollowerCount
        | Value::AllyWardFollowerCount
        | Value::AllyFollowersOfOriginalCostAtLeast(_) => followers,
        Value::AllyFollowerCountOfTribe(_) => followers || changes.tribes,
        // 「他の」の数は、能力を持つカード自身が離れても変わらない。
        Value::OtherAllyFollowerCount => changes.own_board,
        // 印が増減すると、印を持つアミュレットが場に出るか破壊されることがある。
        Value::OtherAllyCardCount => changes.own_board || changes.sigils,
        Value::AllFollowerCount | Value::EnemyMinusAllyFollowerCount => {
            followers || changes.enemy_board
        }
        Value::ArtifactKinds | Value::EnteredThisBattleNamed(_) => changes.entering,
        // 出たカードが印を持つアミュレットなら、印が増える。
        Value::AllySigils(_) => changes.sigils || changes.entering,
        Value::CrestCount => changes.crests,
        Value::Combo => changes.combo,
        Value::ThisAtk | Value::ThisLife => changes.this,
        Value::EnemyLeaderMissingLife => changes.enemy_life,
        Value::ThisCountdown => changes.countdown,
        // 段では動かないか、そもそも出さない値。
        Value::Const(_)
        | Value::DiscardedCost
        | Value::ThisCost
        | Value::AddedCost
        | Value::LastHealed
        | Value::FusedCost
        | Value::FusedKinds
        | Value::ReturnedCount
        | Value::XFrom(_)
        | Value::FaithSplit(_)
        | Value::ChosenAttack(_)
        | Value::Neg(_)
        | Value::If(..)
        | Value::DestroyedCount
        | Value::ChosenLife(_)
        | Value::DestroyedTribeAtkThisTurn(_)
        | Value::DestroyedTribeLifeThisTurn(_)
        | Value::DeckBanishedCount
        | Value::DiscardedCount => false,
    }
}

/// 段そのものが変えるもの。入れ子の段は別に読まれる。
fn changes(step: &Effect, choices: &[ChoiceSpec]) -> Changes {
    let none = Changes::default();
    let hand = Changes { hand: true, ..none };
    let summon = Changes {
        own_board: true,
        entering: true,
        ..none
    };
    let from_hand = Changes {
        hand: true,
        ..summon
    };
    let reach = |target: &Target| reach(target, choices);
    // 場を離れうる段。
    let leave = |target: &Target| {
        let reach = reach(target);
        Changes {
            own_board: reach.own,
            self_board: reach.this,
            enemy_board: reach.enemy,
            this: reach.this,
            enemy_life: reach.enemy_leader,
            ..none
        }
    };
    let restat = |target: &Target| Changes {
        this: reach(target).this,
        ..none
    };
    let keywords = |target: &Target, keywords: Keywords| {
        let reach = reach(target);
        let ward = keywords.contains(Keywords::WARD);
        Changes {
            own_board: ward && reach.own,
            self_board: ward && reach.this,
            ..none
        }
    };
    match step {
        Effect::Draw(_)
        | Effect::DrawFiltered(..)
        | Effect::DrawFilteredDistinct(..)
        | Effect::DrawHighestCost(_)
        | Effect::AddToHand(..)
        | Effect::CopyHandLeft(_)
        | Effect::CopyEnemyHand(_)
        | Effect::CopyEnemyDeck(_)
        | Effect::AddDestroyedCopies { .. }
        | Effect::AddChosenCardToHand(_)
        | Effect::Discard(_)
        | Effect::DiscardHand
        | Effect::DiscardHandExcept(_)
        | Effect::DiscardHandMatching(_)
        | Effect::DiscardRandomHandMatching { .. }
        | Effect::RandomHandToDeck(_)
        | Effect::HandAllToDeck
        | Effect::HandToDeck(_)
        | Effect::BanishCheapestHandCard
        | Effect::TransformHandAndDeck { .. }
        | Effect::TransformChosenToEnemyDeckCopy(_) => hand,
        Effect::Summon(..)
        | Effect::SummonFromDeck { .. }
        | Effect::SummonOneOf { enemy: false, .. }
        | Effect::SummonDestroyedAmulets { .. }
        | Effect::SummonDestroyedFollowers { .. }
        | Effect::Reanimate(_)
        | Effect::CopyToBoard(..)
        | Effect::CopyChosenToBoard(_)
        | Effect::CopyBanishedToBoard
        | Effect::SummonDeadCard
        | Effect::StealCopy(_) => summon,
        Effect::PutFromHand(_) | Effect::PutOnBoard(..) => from_hand,
        Effect::SummonForOpponent(..)
        | Effect::SummonOneOf { enemy: true, .. }
        | Effect::DestroyRandomEnemyFollowers(_) => Changes {
            enemy_board: true,
            ..none
        },
        // 離れるカードが印を持つアミュレットなら、印が減る。
        Effect::Destroy(target) | Effect::Banish(target) | Effect::Transform(target, _) => {
            Changes {
                sigils: reach(target).own || reach(target).this,
                ..leave(target)
            }
        }
        Effect::Damage(target, _) | Effect::SplitDamage(target, _) => leave(target),
        Effect::ReturnToHand(target) => Changes {
            hand: true,
            sigils: reach(target).own || reach(target).this,
            ..leave(target)
        },
        Effect::DamageRandom { .. } => Changes {
            own_board: true,
            self_board: true,
            enemy_board: true,
            this: true,
            enemy_life: true,
            ..none
        },
        Effect::Buff(target, ..)
        | Effect::BuffX(target, ..)
        | Effect::BuffUntilEndOfTurn(target, _)
        | Effect::DoubleStats(target)
        | Effect::EvolveTargets(target, _)
        | Effect::SwapStats(target) => restat(target),
        Effect::SetStats { target, .. } => leave(target),
        Effect::Grant(target, gift) => keywords(target, gift.keywords),
        Effect::Lose(target, lost) => keywords(target, *lost),
        Effect::LoseAbilities(target) => keywords(target, Keywords::WARD),
        Effect::Heal(target, _) | Effect::HealToFull(target) => Changes {
            this: reach(target).this,
            enemy_life: reach(target).enemy_leader,
            ..none
        },
        Effect::LowerEnemyLeaderMaxLife(_)
        | Effect::SetEnemyLeaderMaxLife(_)
        | Effect::HalveEnemyLeaderMaxLife => Changes {
            enemy_life: true,
            ..none
        },
        Effect::GainCrest { enemy: false, .. }
        | Effect::DestroyOwnCrest(_)
        | Effect::BanishAllCrests
        | Effect::AddCrestCountdown(..)
        | Effect::AddAllCrestCountdown(_) => Changes {
            crests: true,
            ..none
        },
        Effect::AddEarthSigils { .. } | Effect::ConsumeSigil { .. } | Effect::EarthRite { .. } => {
            Changes {
                sigils: true,
                ..none
            }
        }
        Effect::AddCombo(_) => Changes {
            combo: true,
            ..none
        },
        Effect::AddCountdown(_) => Changes {
            countdown: true,
            ..none
        },
        Effect::GrantTribes(target, _) => Changes {
            tribes: reach(target).own || reach(target).this,
            ..none
        },
        Effect::AddCountdownTo(target, _) => Changes {
            countdown: reach(target).this,
            ..none
        },
        Effect::TransformAllToDeckFollower => Changes {
            own_board: true,
            self_board: true,
            this: true,
            ..none
        },
        // 数えるものを変えないか、入れ子だけを持つ段。
        Effect::Seq(_)
        | Effect::If(..)
        | Effect::IfElse(..)
        | Effect::Afterwards(_)
        | Effect::RaiseMaxPp(_)
        | Effect::RecoverPp(_)
        | Effect::Repeat(..)
        | Effect::RepeatX(..)
        | Effect::Modes(_)
        | Effect::InTurn(_)
        | Effect::NextUnusedOption(_)
        | Effect::SetCost(..)
        | Effect::ModifyCost(..)
        | Effect::ModifyCostUntilEndOfTurn(..)
        | Effect::ModifyCostUntilOpponentTurnEnd(..)
        | Effect::SetCostUntilEndOfTurn(..)
        | Effect::HalveDeckCosts
        | Effect::GrantText(..)
        | Effect::LoseLastWords(_)
        | Effect::GainCrest { enemy: true, .. }
        | Effect::OncePerTurn(_)
        | Effect::TransformThis(_)
        | Effect::PayFaith { .. }
        | Effect::GrantFaith(_)
        | Effect::SetOwnLeaderMaxLife(_)
        | Effect::AddGaugeToHand(_)
        | Effect::Remember(_)
        | Effect::AddToDeck(..)
        | Effect::Necromancy { .. }
        | Effect::AddCemetery(_)
        | Effect::RecoverEp(_)
        | Effect::Spellboost(..)
        | Effect::RaiseX(_)
        | Effect::DrawForOpponent(_)
        | Effect::RandomOptions(..)
        | Effect::PayPp { .. }
        | Effect::SplitFaith
        | Effect::BuffDeckFollowers(..)
        | Effect::RandomUnusedOption(_)
        | Effect::DedupeDeck
        | Effect::DirectSummon
        | Effect::RecoverSep(_)
        | Effect::BanishDeck(_)
        | Effect::AddDestroyedHighestCostToDeck
        | Effect::ActivateOwnFanfare
        | Effect::ReplaceDeck(_)
        | Effect::TransformDeckBottomToVictory
        | Effect::AddToOpponentHand(..)
        | Effect::ModifyDeckCosts { .. } => none,
    }
}

/// 効果の対象が及ぶ範囲。選択による対象は `choices` で判定し、記憶した対象は両方の場に及びうるとみなす。
fn reach(target: &Target, choices: &[ChoiceSpec]) -> Reach {
    let none = Reach::default();
    let this = Reach { this: true, ..none };
    let own = Reach { own: true, ..none };
    let own_all = Reach { this: true, ..own };
    let enemy = Reach {
        enemy: true,
        ..none
    };
    let both = Reach {
        this: true,
        own: true,
        enemy: true,
        ..none
    };
    let enemy_leader = Reach {
        enemy_leader: true,
        ..none
    };
    match target {
        Target::This => this,
        &Target::Chosen(slot) => choices
            .get(slot)
            .map_or(both, |choice| choice_reach(choice.filter)),
        Target::AllChosen => choices
            .iter()
            .map(|choice| choice_reach(choice.filter))
            .fold(none, Reach::or),
        Target::Summoned | Target::Entering | Target::Remembered => both,
        Target::AllFollowers
        | Target::AllFollowersNotOfTribe(_)
        | Target::MaxLifeFollowers
        | Target::RandomMaxAtkFollowers(_) => both,
        Target::RandomAllyFollowers(_)
        | Target::RandomAllySuperEvolved(_)
        | Target::AllyFollowers
        | Target::AllyUnevolvedFollowers
        | Target::AllyFollowersOfTribe(_)
        | Target::AllyNamed(_)
        | Target::AllyAmulets
        | Target::AllyAmuletsOfTribe(_)
        | Target::RandomAllyNamed(..)
        | Target::RandomAllyWhere(..)
        | Target::RandomAllyWithLastWords(_)
        | Target::AllyFollowersAndLeader => own_all,
        Target::OtherAllyFollowers
        | Target::OtherAllyFollowersOfClass(_)
        | Target::OtherAllyCards
        | Target::LeftmostAllyFollowerOfClass(_)
        | Target::LeftmostAllyFollowers(_) => own,
        Target::OtherFollowers | Target::RandomOtherFollowers(_) | Target::AllAmulets => Reach {
            this: false,
            ..both
        },
        Target::EnemyFollowers
        | Target::RandomEnemyFollowers(_)
        | Target::RandomEnemyFollowersNotChosen(..)
        | Target::Engaged
        | Target::RandomEnemyMaxAtk(_)
        | Target::RandomEnemyFollowersWith(..)
        | Target::EnemyFollowersWithLife(_)
        | Target::EnemyDamagedFollowers
        | Target::EnemyFollowersLifeAtMost(_)
        | Target::RandomEnemyFollowersExceptEngaged(_)
        | Target::RandomEnemyFollowersAtkAtMost(..)
        | Target::EnemySameNameAsChosen => enemy,
        Target::EnemyLeader => enemy_leader,
        Target::MaxLifeLeaders | Target::MinLifeLeaders | Target::AllLeaders => enemy_leader,
        Target::EnemyFollowersAndLeader | Target::EnemyFollowersAndAllLeaders => Reach {
            enemy: true,
            ..enemy_leader
        },
        // 手札の対象、自分のリーダー、信仰は場の数を変えない。
        Target::Added
        | Target::LinkedFaith
        | Target::AddedThisActivation
        | Target::EnemyHandFollowers
        | Target::AllyHandFollowers
        | Target::AllyHandCardsOfClass(_)
        | Target::AllyHandSpellsOfTribe(_)
        | Target::AllyHandCards
        | Target::OwnLeader
        | Target::EnemyHandCards
        | Target::AllyHandFollowersOfTribe(_)
        | Target::AllyHandCardsMatching(_)
        | Target::RandomAllyHandCardsMatching(..) => none,
    }
}

/// 選択肢が対象にできる範囲。手札の選択と【モード】は場を対象にしない。
fn choice_reach(filter: ChoiceFilter) -> Reach {
    let none = Reach::default();
    let own = Reach { own: true, ..none };
    let enemy = Reach {
        enemy: true,
        ..none
    };
    match filter {
        ChoiceFilter::EnemyFollower
        | ChoiceFilter::EnemyFollowerLifeAtMost(_)
        | ChoiceFilter::EnemyDamagedFollower
        | ChoiceFilter::EnemyBoardCard
        | ChoiceFilter::EnemySuperEvolvedFollower
        | ChoiceFilter::EnemyFollowerAtkAtMost(_) => enemy,
        ChoiceFilter::EnemyFollowerOrLeader => Reach {
            enemy_leader: true,
            ..enemy
        },
        ChoiceFilter::OtherAllyFollower
        | ChoiceFilter::AllyFollower
        | ChoiceFilter::AllyCard
        | ChoiceFilter::OtherAllyUnevolvedFollower
        | ChoiceFilter::AllyFollowerNamed(_)
        | ChoiceFilter::AllyFollowerOfTribe(_)
        | ChoiceFilter::AllyFollowerOfOriginalCostAtLeast(_)
        | ChoiceFilter::AllyFollowerWithKeyword(_) => own,
        ChoiceFilter::BoardCard | ChoiceFilter::BoardFollower | ChoiceFilter::OtherFollower => {
            own.or(enemy)
        }
        ChoiceFilter::AllyHandFollower
        | ChoiceFilter::AllyHandCard
        | ChoiceFilter::AllyHandSpell
        | ChoiceFilter::AllyHandSpellboost
        | ChoiceFilter::AllyHandFollowerOfTribe { .. }
        | ChoiceFilter::AllyHandAmulet
        | ChoiceFilter::FusionMaterial(_)
        | ChoiceFilter::Mode(_) => none,
    }
}

/// 場に出た数を集計するカードと、その枚数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedEntered {
    pub card: CardId,
    pub name: String,
    /// 見出しの下に並べる短い名前。一覧の中で重なるものは正式な名前。
    pub short_name: String,
    pub count: u16,
}

/// 席ごとの対局中の集計。値が0の項目も含む。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatDetail {
    pub battle_evolves: u16,
    /// 【連携】の数。
    pub rally: u16,
    /// プレイした元のコスト。添字0がコスト1。
    pub played_costs: [bool; 8],
    /// カードID順。
    pub entered_named: Vec<NamedEntered>,
    /// 場に出たアーティファクトの種類の名前。出た順。
    pub artifacts: Vec<String>,
}

/// 能力が場に出た数を参照するカードのID。カードID順。
fn counted_cards(db: &CardDb) -> Vec<CardId> {
    let mut counted = BTreeSet::new();
    for def in db.iter() {
        for read in def.abilities.iter().flat_map(Ability::reads) {
            match read {
                AbilityRead::Value(Value::EnteredThisBattleNamed(card))
                | AbilityRead::Cond(Cond::EnteredThisBattleNamedAtLeast(card, _)) => {
                    counted.insert(*card);
                }
                _ => {}
            }
        }
    }
    counted.into_iter().collect()
}

/// 一覧の中で短い名前が重なるものは、正式な名前にする。
fn short_names(names: &[String]) -> Vec<String> {
    let mut uses: BTreeMap<&str, usize> = BTreeMap::new();
    for name in names {
        *uses
            .entry(cardsim_describe::short_card_name(name))
            .or_default() += 1;
    }
    names
        .iter()
        .map(|name| {
            let short = cardsim_describe::short_card_name(name);
            if uses[short] > 1 {
                name.clone()
            } else {
                short.to_string()
            }
        })
        .collect()
}

/// 両方の席の対局中の集計（先攻・後攻の順）。すべて公開の情報。
pub fn seat_details(game: &Game, db: &CardDb, catalog: &CardCatalog) -> [SeatDetail; 2] {
    let counted = counted_cards(db);
    let names: Vec<String> = counted
        .iter()
        .map(|&card| card_name(db, catalog.get(card), card))
        .collect();
    let short = short_names(&names);
    [Seat::First, Seat::Second].map(|seat| {
        let tally = &game.player(seat).tally;
        SeatDetail {
            battle_evolves: tally.battle_evolves,
            rally: tally.followers_entered,
            played_costs: std::array::from_fn(|i| {
                tally.played_original_costs & (1 << (i + 1)) != 0
            }),
            entered_named: counted
                .iter()
                .zip(names.iter().zip(&short))
                .map(|(&card, (name, short_name))| NamedEntered {
                    card,
                    name: name.clone(),
                    short_name: short_name.clone(),
                    count: tally
                        .entered_by_card
                        .iter()
                        .filter(|(entered, _)| *entered == card)
                        .map(|&(_, n)| n)
                        .sum(),
                })
                .collect(),
            artifacts: tally
                .artifacts_entered
                .iter()
                .map(|&card| card_name(db, catalog.get(card), card))
                .collect(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::short_names;

    #[test]
    fn short_names_that_collide_in_the_list_stay_full() {
        let names = [
            "青の見本・アルファ",
            "赤の見本・ベータ＆ガンマ",
            "白の見本・デルタ",
            "黒の見本・デルタ",
            "区切りの無い見本",
        ]
        .map(str::to_string);
        assert_eq!(
            short_names(&names),
            [
                "アルファ",
                "ベータ＆ガンマ",
                "白の見本・デルタ",
                "黒の見本・デルタ",
                "区切りの無い見本",
            ]
        );
    }
}
