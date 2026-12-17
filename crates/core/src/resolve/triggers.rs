//! トリガーの処理待ち：反応する能力を集め、処理待ちに入れ、順に流す。

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

use super::{
    AbilityHome, CardDb, CardFilter, CardId, CardKind, Ctx, Effect, FAITH_SOURCE, FaithGain, Game,
    HandGroup, HandOrigin, HandPublic, Held, InstanceId, Keywords, MAX_BOARD, QueueEntry,
    QueueItem, Queued, ReferentGroups, ReserveMutation, ReserveZone, Seat, Selector, Settled,
    Tribes, Trigger, Unit, ViewEvent,
};

/// 同じ契機で働く能力を積むための情報。積む順は [`Game::queue_stage`] が決める [rule:resolve.same-trigger-order]。
#[derive(Default)]
struct Stage<'a> {
    hand: Option<HandGroup>,
    faith: FaithStage,
    watchers: WatchStage<'a>,
    /// 自分の段の後に積む相手の手札の能力（超進化）。
    opponent_hand: Option<HandGroup>,
    /// 自分の手札・信仰・クレスト・場のカードの後に積む相手の能力。
    opponent: WatchStage<'a>,
}

/// 信仰値を上げる契機と、信仰が得た能力を働かせる契機。
#[derive(Default)]
struct FaithStage {
    seat: Option<Seat>,
    gains: [Option<FaithGain>; 2],
    trigger: Option<(Trigger, Option<InstanceId>)>,
}

impl FaithStage {
    fn at(seat: Seat) -> Self {
        Self {
            seat: Some(seat),
            ..Self::default()
        }
    }

    fn gain(&mut self, gain: FaithGain) {
        if let Some(slot) = self.gains.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(gain);
        }
    }

    fn trigger(&mut self, trigger: Trigger, subject: Option<InstanceId>) {
        self.trigger = Some((trigger, subject));
    }
}

/// 誘発の契機と、その契機を見張るカードの範囲。
#[derive(Default, Clone, Copy)]
enum WatchStage<'a> {
    #[default]
    None,
    /// 指定したプレイヤーのクレストと場に残っているカード。
    Seat {
        seat: Seat,
        event: WatchEvent,
        skip: Option<InstanceId>,
    },
    /// 指定したプレイヤーの場に残っているカード。クレストは含まない。
    Board { seat: Seat, event: WatchEvent },
    /// ターン終了時の能力。条件はターン終了を押した時点で判定する [rule:turn-end.settled]。
    TurnEnd { seat: Seat, trigger: Trigger },
    /// 場で消滅したカード `gone` を見張る能力。消える直前の姿を渡す [rule:leave.banished-watchers]。
    Banished {
        watcher: Seat,
        owner: Seat,
        gone: &'a Unit,
        trigger: Trigger,
    },
}

/// クレストと場のカードの「プレイしたとき」の能力が働くかを判定するための情報 [rule:play.stage]。
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlayFacts {
    /// プレイした形のカードID。
    pub card: CardId,
    pub kind: CardKind,
    /// 【エンハンス】でプレイした。
    pub enhanced: bool,
    /// 財宝カードをプレイした。
    pub loot: bool,
    /// コストの変わったフォロワーをプレイした。
    pub cost_changed_follower: bool,
    /// 場に同じ元のコストの別のカードがあった。
    pub same_cost_on_board: bool,
    /// プレイしたフォロワーが場で持つ個体ID。
    pub entered: Option<InstanceId>,
}

impl PlayFacts {
    /// `trigger` の能力がこのプレイで働くか。
    fn fires(&self, db: &CardDb, trigger: Trigger) -> bool {
        match trigger {
            Trigger::SpellPlayed => self.kind == CardKind::Spell,
            Trigger::SpellPlayedOfTribe(filter) => {
                self.kind == CardKind::Spell && db.get(self.card).tribes.matches(filter)
            }
            Trigger::EnhancedPlay => self.enhanced,
            Trigger::AllyFollowerPlayed => self.kind == CardKind::Follower,
            Trigger::AllyFollowerPlayedCostChanged => self.cost_changed_follower,
            Trigger::LootPlayedOrFused => self.loot,
            Trigger::AllyCardPlayedSameCostOnBoard => self.same_cost_on_board,
            Trigger::Fanfare
            | Trigger::Spell
            | Trigger::LastWords
            | Trigger::Evolve
            | Trigger::SuperEvolve
            | Trigger::AnyEvolution
            | Trigger::OwnTurnEnd
            | Trigger::AllyFollowerEnters(_)
            | Trigger::Discarded
            | Trigger::Strike
            | Trigger::InHandAllySuperEvolved
            | Trigger::InHandAllyEvolved
            | Trigger::InHandOwnTurnEnd
            | Trigger::InHandCardPlayed
            | Trigger::Engage(_)
            | Trigger::Drawn
            | Trigger::Granted
            | Trigger::GrantedOwnTurnEnd
            | Trigger::GrantedOpponentTurnEnd
            | Trigger::GrantedTurnEnd
            | Trigger::OwnTurnStart
            | Trigger::OwnLeaderHealed
            | Trigger::AllyFollowerAttacks(_)
            | Trigger::EnemyFollowerEnters
            | Trigger::StatRaised
            | Trigger::ThisEnters
            | Trigger::OpponentTurnEnd
            | Trigger::Fused
            | Trigger::AllyFused
            | Trigger::AllyFusedAmulet
            | Trigger::Clash
            | Trigger::AllyAmuletEngaged
            | Trigger::InHandAllyAmuletEngaged(_)
            | Trigger::AllyDrew
            | Trigger::AllyAmuletDestroyed
            | Trigger::CardDestroyed(_)
            | Trigger::AllyFollowerAttacksFollower(_)
            | Trigger::NoFollowerFanfare
            | Trigger::Spellboosted
            | Trigger::InHandEarthRite
            | Trigger::InHandAllyCardEnters(_)
            | Trigger::AllyFollowerEvolved
            | Trigger::AllyFollowerEntersOriginalCostAtLeast(_)
            | Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(_)
            | Trigger::EnemyFollowerAttacksLeaderWith(_)
            | Trigger::AllyFollowerLeft
            | Trigger::InHandEnemySuperEvolved
            | Trigger::EnemyFollowerLifeLowered
            | Trigger::SurvivedDamage
            | Trigger::AllyFollowerSurvivedDamage
            | Trigger::AllyFollowerDestroyedWithKeyword(_)
            | Trigger::OtherAllyFollowerSuperEvolved
            | Trigger::DeckOwnTurnStart
            | Trigger::DeckOwnTurnEnd
            | Trigger::DirectSummoned
            | Trigger::ModeCountPlusOne
            | Trigger::CrestGained
            | Trigger::BanishedFromField
            | Trigger::AllyCardBanishedFromField
            | Trigger::EnemyFollowerBanishedFromField => false,
        }
    }

    /// `trigger` の能力の「それ」。
    fn subject(&self, trigger: Trigger) -> Option<InstanceId> {
        match trigger {
            Trigger::AllyFollowerPlayed => self.entered,
            _ => None,
        }
    }
}

/// クレストと場のカードの能力が同じ契機で働くかの判定。
#[derive(Clone, Copy, Debug)]
enum WatchEvent {
    /// 指定したトリガーを持つ能力。`except` の個体は除く。
    Trigger {
        trigger: Trigger,
        subject: Option<InstanceId>,
        except: Option<InstanceId>,
    },
    /// カードのプレイ。
    Play(PlayFacts),
    /// フォロワーが場に出た。
    Enter {
        card: CardId,
        entered: InstanceId,
        tribes: Tribes,
    },
    /// フォロワーが進化した。
    Evolve {
        evolved: InstanceId,
        super_evolve: bool,
    },
    /// 融合した。
    Fuse { amulet: bool, loot: bool },
    /// フォロワーが攻撃した（自分のクレストの攻撃時の能力）。
    Attack {
        attacker: InstanceId,
        tribes: Tribes,
        engaged: bool,
    },
    /// キーワードを持つ相手のフォロワーが自分のリーダーを攻撃する。
    /// 攻撃される側のクレストの能力で、攻撃する側の段の後に積む [rule:crest.attacked-by-keyword]。
    AttacksLeaderWith {
        attacker: InstanceId,
        keywords: Keywords,
    },
    /// キーワードを持つフォロワーが破壊された。
    DestroyedWithKeyword { keywords: Keywords },
}

impl WatchEvent {
    fn fires(&self, db: &CardDb, source: InstanceId, trigger: Trigger) -> bool {
        match self {
            WatchEvent::Trigger {
                trigger: wanted,
                except,
                ..
            } => Some(source) != *except && granted_fires(trigger, *wanted),
            WatchEvent::Play(facts) => facts.fires(db, trigger),
            WatchEvent::Enter {
                card,
                entered,
                tribes,
            } => {
                source != *entered
                    && match trigger {
                        Trigger::AllyFollowerEnters(filter) => tribes.matches(filter),
                        Trigger::AllyFollowerEntersOriginalCostAtLeast(n) => {
                            db.get(*card).cost >= n
                        }
                        Trigger::Fanfare
                        | Trigger::Spell
                        | Trigger::LastWords
                        | Trigger::Evolve
                        | Trigger::SuperEvolve
                        | Trigger::AnyEvolution
                        | Trigger::OwnTurnEnd
                        | Trigger::Discarded
                        | Trigger::Strike
                        | Trigger::InHandAllySuperEvolved
                        | Trigger::InHandAllyEvolved
                        | Trigger::InHandOwnTurnEnd
                        | Trigger::InHandCardPlayed
                        | Trigger::Engage(_)
                        | Trigger::Drawn
                        | Trigger::Granted
                        | Trigger::GrantedOwnTurnEnd
                        | Trigger::GrantedOpponentTurnEnd
                        | Trigger::GrantedTurnEnd
                        | Trigger::OwnTurnStart
                        | Trigger::OwnLeaderHealed
                        | Trigger::AllyFollowerAttacks(_)
                        | Trigger::EnhancedPlay
                        | Trigger::SpellPlayed
                        | Trigger::EnemyFollowerEnters
                        | Trigger::StatRaised
                        | Trigger::ThisEnters
                        | Trigger::OpponentTurnEnd
                        | Trigger::Fused
                        | Trigger::AllyFused
                        | Trigger::AllyFusedAmulet
                        | Trigger::Clash
                        | Trigger::AllyFollowerPlayed
                        | Trigger::AllyAmuletEngaged
                        | Trigger::InHandAllyAmuletEngaged(_)
                        | Trigger::AllyDrew
                        | Trigger::AllyAmuletDestroyed
                        | Trigger::CardDestroyed(_)
                        | Trigger::AllyFollowerAttacksFollower(_)
                        | Trigger::NoFollowerFanfare
                        | Trigger::Spellboosted
                        | Trigger::InHandEarthRite
                        | Trigger::InHandAllyCardEnters(_)
                        | Trigger::SpellPlayedOfTribe(_)
                        | Trigger::AllyFollowerEvolved
                        | Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(_)
                        | Trigger::EnemyFollowerAttacksLeaderWith(_)
                        | Trigger::AllyFollowerLeft
                        | Trigger::InHandEnemySuperEvolved
                        | Trigger::EnemyFollowerLifeLowered
                        | Trigger::SurvivedDamage
                        | Trigger::AllyFollowerSurvivedDamage
                        | Trigger::AllyFollowerDestroyedWithKeyword(_)
                        | Trigger::LootPlayedOrFused
                        | Trigger::AllyFollowerPlayedCostChanged
                        | Trigger::OtherAllyFollowerSuperEvolved
                        | Trigger::DeckOwnTurnStart
                        | Trigger::DeckOwnTurnEnd
                        | Trigger::DirectSummoned
                        | Trigger::ModeCountPlusOne
                        | Trigger::AllyCardPlayedSameCostOnBoard
                        | Trigger::CrestGained
                        | Trigger::BanishedFromField
                        | Trigger::AllyCardBanishedFromField
                        | Trigger::EnemyFollowerBanishedFromField => false,
                    }
            }
            WatchEvent::Evolve {
                evolved,
                super_evolve,
            } => match trigger {
                Trigger::AllyFollowerEvolved => true,
                Trigger::OtherAllyFollowerSuperEvolved => *super_evolve && source != *evolved,
                Trigger::Fanfare
                | Trigger::Spell
                | Trigger::LastWords
                | Trigger::Evolve
                | Trigger::SuperEvolve
                | Trigger::AnyEvolution
                | Trigger::OwnTurnEnd
                | Trigger::AllyFollowerEnters(_)
                | Trigger::Discarded
                | Trigger::Strike
                | Trigger::InHandAllySuperEvolved
                | Trigger::InHandAllyEvolved
                | Trigger::InHandOwnTurnEnd
                | Trigger::InHandCardPlayed
                | Trigger::Engage(_)
                | Trigger::Drawn
                | Trigger::Granted
                | Trigger::GrantedOwnTurnEnd
                | Trigger::GrantedOpponentTurnEnd
                | Trigger::GrantedTurnEnd
                | Trigger::OwnTurnStart
                | Trigger::OwnLeaderHealed
                | Trigger::AllyFollowerAttacks(_)
                | Trigger::EnhancedPlay
                | Trigger::SpellPlayed
                | Trigger::EnemyFollowerEnters
                | Trigger::StatRaised
                | Trigger::ThisEnters
                | Trigger::OpponentTurnEnd
                | Trigger::Fused
                | Trigger::AllyFused
                | Trigger::AllyFusedAmulet
                | Trigger::Clash
                | Trigger::AllyFollowerPlayed
                | Trigger::AllyAmuletEngaged
                | Trigger::InHandAllyAmuletEngaged(_)
                | Trigger::AllyDrew
                | Trigger::AllyAmuletDestroyed
                | Trigger::CardDestroyed(_)
                | Trigger::AllyFollowerAttacksFollower(_)
                | Trigger::NoFollowerFanfare
                | Trigger::Spellboosted
                | Trigger::InHandEarthRite
                | Trigger::InHandAllyCardEnters(_)
                | Trigger::SpellPlayedOfTribe(_)
                | Trigger::AllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::EnemyFollowerAttacksLeaderWith(_)
                | Trigger::AllyFollowerLeft
                | Trigger::InHandEnemySuperEvolved
                | Trigger::EnemyFollowerLifeLowered
                | Trigger::SurvivedDamage
                | Trigger::AllyFollowerSurvivedDamage
                | Trigger::AllyFollowerDestroyedWithKeyword(_)
                | Trigger::LootPlayedOrFused
                | Trigger::AllyFollowerPlayedCostChanged
                | Trigger::DeckOwnTurnStart
                | Trigger::DeckOwnTurnEnd
                | Trigger::DirectSummoned
                | Trigger::ModeCountPlusOne
                | Trigger::AllyCardPlayedSameCostOnBoard
                | Trigger::CrestGained
                | Trigger::BanishedFromField
                | Trigger::AllyCardBanishedFromField
                | Trigger::EnemyFollowerBanishedFromField => false,
            },
            WatchEvent::Fuse { amulet, loot } => match trigger {
                Trigger::AllyFused => true,
                Trigger::AllyFusedAmulet => *amulet,
                Trigger::LootPlayedOrFused => *loot,
                Trigger::Fanfare
                | Trigger::Spell
                | Trigger::LastWords
                | Trigger::Evolve
                | Trigger::SuperEvolve
                | Trigger::AnyEvolution
                | Trigger::OwnTurnEnd
                | Trigger::AllyFollowerEnters(_)
                | Trigger::Discarded
                | Trigger::Strike
                | Trigger::InHandAllySuperEvolved
                | Trigger::InHandAllyEvolved
                | Trigger::InHandOwnTurnEnd
                | Trigger::InHandCardPlayed
                | Trigger::Engage(_)
                | Trigger::Drawn
                | Trigger::Granted
                | Trigger::GrantedOwnTurnEnd
                | Trigger::GrantedOpponentTurnEnd
                | Trigger::GrantedTurnEnd
                | Trigger::OwnTurnStart
                | Trigger::OwnLeaderHealed
                | Trigger::AllyFollowerAttacks(_)
                | Trigger::EnhancedPlay
                | Trigger::SpellPlayed
                | Trigger::EnemyFollowerEnters
                | Trigger::StatRaised
                | Trigger::ThisEnters
                | Trigger::OpponentTurnEnd
                | Trigger::Fused
                | Trigger::Clash
                | Trigger::AllyFollowerPlayed
                | Trigger::AllyAmuletEngaged
                | Trigger::InHandAllyAmuletEngaged(_)
                | Trigger::AllyDrew
                | Trigger::AllyAmuletDestroyed
                | Trigger::CardDestroyed(_)
                | Trigger::AllyFollowerAttacksFollower(_)
                | Trigger::NoFollowerFanfare
                | Trigger::Spellboosted
                | Trigger::InHandEarthRite
                | Trigger::InHandAllyCardEnters(_)
                | Trigger::SpellPlayedOfTribe(_)
                | Trigger::AllyFollowerEvolved
                | Trigger::AllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::EnemyFollowerAttacksLeaderWith(_)
                | Trigger::AllyFollowerLeft
                | Trigger::InHandEnemySuperEvolved
                | Trigger::EnemyFollowerLifeLowered
                | Trigger::SurvivedDamage
                | Trigger::AllyFollowerSurvivedDamage
                | Trigger::AllyFollowerDestroyedWithKeyword(_)
                | Trigger::AllyFollowerPlayedCostChanged
                | Trigger::OtherAllyFollowerSuperEvolved
                | Trigger::DeckOwnTurnStart
                | Trigger::DeckOwnTurnEnd
                | Trigger::DirectSummoned
                | Trigger::ModeCountPlusOne
                | Trigger::AllyCardPlayedSameCostOnBoard
                | Trigger::CrestGained
                | Trigger::BanishedFromField
                | Trigger::AllyCardBanishedFromField
                | Trigger::EnemyFollowerBanishedFromField => false,
            },
            WatchEvent::Attack {
                attacker: _,
                tribes,
                engaged,
            } => match trigger {
                Trigger::AllyFollowerAttacks(filter) => tribes.matches(filter),
                Trigger::AllyFollowerAttacksFollower(filter) => *engaged && tribes.matches(filter),
                Trigger::Fanfare
                | Trigger::Spell
                | Trigger::LastWords
                | Trigger::Evolve
                | Trigger::SuperEvolve
                | Trigger::AnyEvolution
                | Trigger::OwnTurnEnd
                | Trigger::AllyFollowerEnters(_)
                | Trigger::Discarded
                | Trigger::Strike
                | Trigger::InHandAllySuperEvolved
                | Trigger::InHandAllyEvolved
                | Trigger::InHandOwnTurnEnd
                | Trigger::InHandCardPlayed
                | Trigger::Engage(_)
                | Trigger::Drawn
                | Trigger::Granted
                | Trigger::GrantedOwnTurnEnd
                | Trigger::GrantedOpponentTurnEnd
                | Trigger::GrantedTurnEnd
                | Trigger::OwnTurnStart
                | Trigger::OwnLeaderHealed
                | Trigger::EnhancedPlay
                | Trigger::SpellPlayed
                | Trigger::EnemyFollowerEnters
                | Trigger::StatRaised
                | Trigger::ThisEnters
                | Trigger::OpponentTurnEnd
                | Trigger::Fused
                | Trigger::AllyFused
                | Trigger::AllyFusedAmulet
                | Trigger::Clash
                | Trigger::AllyFollowerPlayed
                | Trigger::AllyAmuletEngaged
                | Trigger::InHandAllyAmuletEngaged(_)
                | Trigger::AllyDrew
                | Trigger::AllyAmuletDestroyed
                | Trigger::CardDestroyed(_)
                | Trigger::NoFollowerFanfare
                | Trigger::Spellboosted
                | Trigger::InHandEarthRite
                | Trigger::InHandAllyCardEnters(_)
                | Trigger::SpellPlayedOfTribe(_)
                | Trigger::AllyFollowerEvolved
                | Trigger::AllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::EnemyFollowerAttacksLeaderWith(_)
                | Trigger::AllyFollowerLeft
                | Trigger::InHandEnemySuperEvolved
                | Trigger::EnemyFollowerLifeLowered
                | Trigger::SurvivedDamage
                | Trigger::AllyFollowerSurvivedDamage
                | Trigger::AllyFollowerDestroyedWithKeyword(_)
                | Trigger::LootPlayedOrFused
                | Trigger::AllyFollowerPlayedCostChanged
                | Trigger::OtherAllyFollowerSuperEvolved
                | Trigger::DeckOwnTurnStart
                | Trigger::DeckOwnTurnEnd
                | Trigger::DirectSummoned
                | Trigger::ModeCountPlusOne
                | Trigger::AllyCardPlayedSameCostOnBoard
                | Trigger::CrestGained
                | Trigger::BanishedFromField
                | Trigger::AllyCardBanishedFromField
                | Trigger::EnemyFollowerBanishedFromField => false,
            },
            WatchEvent::AttacksLeaderWith {
                attacker: _,
                keywords,
            } => match trigger {
                Trigger::EnemyFollowerAttacksLeaderWith(kw) => keywords.contains(kw),
                Trigger::Fanfare
                | Trigger::Spell
                | Trigger::LastWords
                | Trigger::Evolve
                | Trigger::SuperEvolve
                | Trigger::AnyEvolution
                | Trigger::OwnTurnEnd
                | Trigger::AllyFollowerEnters(_)
                | Trigger::Discarded
                | Trigger::Strike
                | Trigger::InHandAllySuperEvolved
                | Trigger::InHandAllyEvolved
                | Trigger::InHandOwnTurnEnd
                | Trigger::InHandCardPlayed
                | Trigger::Engage(_)
                | Trigger::Drawn
                | Trigger::Granted
                | Trigger::GrantedOwnTurnEnd
                | Trigger::GrantedOpponentTurnEnd
                | Trigger::GrantedTurnEnd
                | Trigger::OwnTurnStart
                | Trigger::OwnLeaderHealed
                | Trigger::AllyFollowerAttacks(_)
                | Trigger::EnhancedPlay
                | Trigger::SpellPlayed
                | Trigger::EnemyFollowerEnters
                | Trigger::StatRaised
                | Trigger::ThisEnters
                | Trigger::OpponentTurnEnd
                | Trigger::Fused
                | Trigger::AllyFused
                | Trigger::AllyFusedAmulet
                | Trigger::Clash
                | Trigger::AllyFollowerPlayed
                | Trigger::AllyAmuletEngaged
                | Trigger::InHandAllyAmuletEngaged(_)
                | Trigger::AllyDrew
                | Trigger::AllyAmuletDestroyed
                | Trigger::CardDestroyed(_)
                | Trigger::AllyFollowerAttacksFollower(_)
                | Trigger::NoFollowerFanfare
                | Trigger::Spellboosted
                | Trigger::InHandEarthRite
                | Trigger::InHandAllyCardEnters(_)
                | Trigger::SpellPlayedOfTribe(_)
                | Trigger::AllyFollowerEvolved
                | Trigger::AllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::AllyFollowerLeft
                | Trigger::InHandEnemySuperEvolved
                | Trigger::EnemyFollowerLifeLowered
                | Trigger::SurvivedDamage
                | Trigger::AllyFollowerSurvivedDamage
                | Trigger::AllyFollowerDestroyedWithKeyword(_)
                | Trigger::LootPlayedOrFused
                | Trigger::AllyFollowerPlayedCostChanged
                | Trigger::OtherAllyFollowerSuperEvolved
                | Trigger::DeckOwnTurnStart
                | Trigger::DeckOwnTurnEnd
                | Trigger::DirectSummoned
                | Trigger::ModeCountPlusOne
                | Trigger::AllyCardPlayedSameCostOnBoard
                | Trigger::CrestGained
                | Trigger::BanishedFromField
                | Trigger::AllyCardBanishedFromField
                | Trigger::EnemyFollowerBanishedFromField => false,
            },
            WatchEvent::DestroyedWithKeyword { keywords } => match trigger {
                Trigger::AllyFollowerDestroyedWithKeyword(kw) => keywords.contains(kw),
                Trigger::Fanfare
                | Trigger::Spell
                | Trigger::LastWords
                | Trigger::Evolve
                | Trigger::SuperEvolve
                | Trigger::AnyEvolution
                | Trigger::OwnTurnEnd
                | Trigger::AllyFollowerEnters(_)
                | Trigger::Discarded
                | Trigger::Strike
                | Trigger::InHandAllySuperEvolved
                | Trigger::InHandAllyEvolved
                | Trigger::InHandOwnTurnEnd
                | Trigger::InHandCardPlayed
                | Trigger::Engage(_)
                | Trigger::Drawn
                | Trigger::Granted
                | Trigger::GrantedOwnTurnEnd
                | Trigger::GrantedOpponentTurnEnd
                | Trigger::GrantedTurnEnd
                | Trigger::OwnTurnStart
                | Trigger::OwnLeaderHealed
                | Trigger::AllyFollowerAttacks(_)
                | Trigger::EnhancedPlay
                | Trigger::SpellPlayed
                | Trigger::EnemyFollowerEnters
                | Trigger::StatRaised
                | Trigger::ThisEnters
                | Trigger::OpponentTurnEnd
                | Trigger::Fused
                | Trigger::AllyFused
                | Trigger::AllyFusedAmulet
                | Trigger::Clash
                | Trigger::AllyFollowerPlayed
                | Trigger::AllyAmuletEngaged
                | Trigger::InHandAllyAmuletEngaged(_)
                | Trigger::AllyDrew
                | Trigger::AllyAmuletDestroyed
                | Trigger::CardDestroyed(_)
                | Trigger::AllyFollowerAttacksFollower(_)
                | Trigger::NoFollowerFanfare
                | Trigger::Spellboosted
                | Trigger::InHandEarthRite
                | Trigger::InHandAllyCardEnters(_)
                | Trigger::SpellPlayedOfTribe(_)
                | Trigger::AllyFollowerEvolved
                | Trigger::AllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::EnemyFollowerAttacksLeaderWith(_)
                | Trigger::AllyFollowerLeft
                | Trigger::InHandEnemySuperEvolved
                | Trigger::EnemyFollowerLifeLowered
                | Trigger::SurvivedDamage
                | Trigger::AllyFollowerSurvivedDamage
                | Trigger::LootPlayedOrFused
                | Trigger::AllyFollowerPlayedCostChanged
                | Trigger::OtherAllyFollowerSuperEvolved
                | Trigger::DeckOwnTurnStart
                | Trigger::DeckOwnTurnEnd
                | Trigger::DirectSummoned
                | Trigger::ModeCountPlusOne
                | Trigger::AllyCardPlayedSameCostOnBoard
                | Trigger::CrestGained
                | Trigger::BanishedFromField
                | Trigger::AllyCardBanishedFromField
                | Trigger::EnemyFollowerBanishedFromField => false,
            },
        }
    }

    fn subject(&self, trigger: Trigger) -> Option<InstanceId> {
        match self {
            WatchEvent::Trigger { subject, .. } => *subject,
            WatchEvent::Play(facts) => facts.subject(trigger),
            WatchEvent::Enter { entered, .. } => Some(*entered),
            WatchEvent::Evolve { evolved, .. } => Some(*evolved),
            WatchEvent::Attack { attacker, .. }
            | WatchEvent::AttacksLeaderWith { attacker, .. } => Some(*attacker),
            WatchEvent::Fuse { .. } | WatchEvent::DestroyedWithKeyword { .. } => None,
        }
    }
}

/// 見張るカードを取り出す範囲。
#[derive(Clone, Copy)]
enum WatchSources {
    Seat(Seat),
    Board(Seat),
}

/// 契機に応じて処理待ちの項目に持たせる情報。
enum WatchExtra<'a> {
    None,
    Banished {
        form: crate::state::GoneForm,
        unit: Option<&'a Unit>,
    },
}

/// トリガー `own` の能力が出来事 `trigger` で働くか。
/// 他のカードに与えたテキスト（`Trigger::Granted…`、`Effect::GrantText`）は、その文面が名指す出来事で働き、
/// 書いたカードでは働かない。
/// `Granted` は【ラストワード】。
/// `GrantedOwnTurnEnd`・`GrantedOpponentTurnEnd` は受け取ったカードの側から見た2つのターン終了時、`GrantedTurnEnd`（自分・相手の無い「ターン終了時」）はその両方 [rule:text.works-as-holder]。
fn granted_fires(own: Trigger, trigger: Trigger) -> bool {
    match own {
        Trigger::Granted => trigger == Trigger::LastWords,
        Trigger::GrantedOwnTurnEnd => trigger == Trigger::OwnTurnEnd,
        Trigger::GrantedOpponentTurnEnd => trigger == Trigger::OpponentTurnEnd,
        Trigger::GrantedTurnEnd => {
            matches!(trigger, Trigger::OwnTurnEnd | Trigger::OpponentTurnEnd)
        }
        _ => own == trigger,
    }
}

impl Game {
    /// 同じ契機で働く能力を手札 → 信仰 → クレスト → 場のカードの順に処理待ちに積む [rule:resolve.same-trigger-order]。
    /// 領域間の順は呼び出し側ではなくここで決める。
    fn queue_stage(&mut self, db: &CardDb, stage: Stage<'_>) {
        let Stage {
            hand,
            faith,
            watchers,
            opponent_hand,
            opponent,
        } = stage;
        // 能力を判定する間も `&self` を借りられるように、処理待ちのキューを一時的に取り出す。
        let mut queue = core::mem::take(&mut self.queue);
        if let Some(group) = hand {
            queue.push_back(QueueItem::HandGroup(group));
        }
        if let Some(seat) = faith.seat {
            for gain in faith.gains.into_iter().flatten() {
                if self.has_faith_gain(db, seat, gain) {
                    queue.push_back(QueueItem::FaithGain(seat, gain));
                }
            }
            if let Some((trigger, subject)) = faith.trigger {
                self.push_faith_abilities(&mut queue, db, seat, trigger, subject);
            }
        }
        self.push_watch_stage(&mut queue, db, watchers);
        if let Some(group) = opponent_hand {
            queue.push_back(QueueItem::HandGroup(group));
        }
        self.push_watch_stage(&mut queue, db, opponent);
        self.queue = queue;
    }

    fn has_faith_gain(&self, db: &CardDb, seat: Seat, gain: FaithGain) -> bool {
        self.player(seat)
            .leader_area
            .faiths
            .iter()
            .any(|f| db.get(f.source).faith.is_some_and(|d| d.gain == gain))
    }

    fn push_watch_stage(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        stage: WatchStage<'_>,
    ) {
        match stage {
            WatchStage::None => {}
            WatchStage::Seat { seat, event, skip } => {
                self.push_watched_abilities(
                    queue,
                    db,
                    seat,
                    WatchSources::Seat(seat),
                    skip,
                    &event,
                    &WatchExtra::None,
                );
            }
            WatchStage::Board { seat, event } => {
                self.push_watched_abilities(
                    queue,
                    db,
                    seat,
                    WatchSources::Board(seat),
                    None,
                    &event,
                    &WatchExtra::None,
                );
            }
            WatchStage::TurnEnd { seat, trigger } => {
                self.push_turn_end_abilities(queue, db, seat, trigger);
            }
            WatchStage::Banished {
                watcher,
                owner,
                gone,
                trigger,
            } => {
                let extra = WatchExtra::Banished {
                    form: crate::state::GoneForm {
                        card: gone.card,
                        evolution: gone.evolution,
                        seat: owner,
                    },
                    unit: (trigger == Trigger::EnemyFollowerBanishedFromField).then_some(gone),
                };
                let event = WatchEvent::Trigger {
                    trigger,
                    subject: None,
                    except: None,
                };
                self.push_watched_abilities(
                    queue,
                    db,
                    watcher,
                    WatchSources::Seat(watcher),
                    None,
                    &event,
                    &extra,
                );
            }
        }
    }

    fn push_queued(&self, queue: &mut VecDeque<QueueItem>, db: &CardDb, q: Queued) {
        if let Some(entry) = self.queue_entry(db, q, Vec::new()) {
            queue.push_back(QueueItem::Ability(entry));
        }
    }

    fn push_watched_abilities(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        controller: Seat,
        sources: WatchSources,
        skip: Option<InstanceId>,
        event: &WatchEvent,
        extra: &WatchExtra<'_>,
    ) {
        match sources {
            WatchSources::Seat(seat) => {
                let p = self.player(seat);
                for crest in &p.leader_area.crests {
                    if skip != Some(crest.id) {
                        self.push_watched_source(
                            queue, db, controller, crest.id, crest.card, event, extra,
                        );
                    }
                }
                for unit in &p.board {
                    if !unit.is_dead() && skip != Some(unit.id) {
                        self.push_watched_source(
                            queue, db, controller, unit.id, unit.card, event, extra,
                        );
                    }
                }
            }
            WatchSources::Board(seat) => {
                for unit in &self.player(seat).board {
                    if !unit.is_dead() && skip != Some(unit.id) {
                        self.push_watched_source(
                            queue, db, controller, unit.id, unit.card, event, extra,
                        );
                    }
                }
            }
        }
    }

    fn push_watched_source(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        controller: Seat,
        source: InstanceId,
        card: CardId,
        event: &WatchEvent,
        extra: &WatchExtra<'_>,
    ) {
        if !self.on_field(source) {
            return;
        }
        self.visit_own_abilities(db, source, card, |given, ai, own| {
            if !event.fires(db, source, own) {
                return;
            }
            let gone = match extra {
                WatchExtra::None => None,
                WatchExtra::Banished { form, unit } => Some(crate::state::GoneUnit {
                    form: *form,
                    unit: unit.map(|u| Box::new(u.clone())),
                }),
            };
            let q = Queued {
                controller,
                source,
                card: given,
                ability: usize::from(ai),
                super_evolving: false,
                subject: event.subject(own),
                cost: None,
                gone,
            };
            if let Some(entry) = self.queue_entry(db, q, Vec::new()) {
                queue.push_back(QueueItem::Ability(entry));
            }
        });
    }

    fn push_faith_abilities(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        seat: Seat,
        trigger: Trigger,
        subject: Option<InstanceId>,
    ) {
        for faith in &self.player(seat).leader_area.faiths {
            for &(card, ability) in &faith.granted {
                let def = &db.get(card).abilities[usize::from(ability)];
                if def.home != AbilityHome::Faith || def.trigger != trigger {
                    continue;
                }
                let q = Queued {
                    controller: seat,
                    source: FAITH_SOURCE,
                    card,
                    ability: usize::from(ability),
                    super_evolving: false,
                    subject,
                    cost: None,
                    gone: None,
                };
                self.push_queued(queue, db, q);
            }
        }
    }

    /// `source` が持つ能力を、一覧を作らず処理順に `visit` に渡す。
    fn visit_own_abilities(
        &self,
        db: &CardDb,
        source: InstanceId,
        card: CardId,
        mut visit: impl FnMut(CardId, u8, Trigger),
    ) {
        if let Some((seat, i)) = self.find_unit(source) {
            let unit = &self.player(seat).board[i];
            if unit.card == card {
                for (given, ai, own) in unit.abilities(db) {
                    visit(given, ai, own);
                }
                return;
            }
            // テストの盤面で別のカードが同じ個体IDを持つことがある。能力を失ったことを表すビットは場のユニットにだけ適用する。
            for (given, ai, own) in Held::ALL.printed(db, card) {
                visit(given, ai, own);
            }
            for (given, ai, own) in unit.granted_abilities(db) {
                visit(given, ai, own);
            }
        } else {
            for (given, ai, own) in Held::ALL.printed(db, card) {
                visit(given, ai, own);
            }
        }
    }

    fn visit_turn_end_entries(
        &self,
        db: &CardDb,
        controller: Seat,
        source: InstanceId,
        card: CardId,
        trigger: Trigger,
        mut visit: impl FnMut(QueueEntry),
    ) {
        self.visit_own_abilities(db, source, card, |given, ai, own| {
            if !granted_fires(own, trigger) {
                return;
            }
            let ability = &db.get(given).abilities[usize::from(ai)];
            let mut ctx = self.eval_ctx(controller, 0, false);
            ctx.source = Some(source);
            ctx.source_card = Some(given);
            let settled = ability
                .effect
                .settled()
                .into_iter()
                .map(|settled| self.eval_settled(db, settled, &ctx))
                .collect();
            let q = Queued {
                controller,
                source,
                card: given,
                ability: usize::from(ai),
                super_evolving: false,
                subject: None,
                cost: None,
                gone: None,
            };
            if let Some(entry) = self.queue_entry(db, q, settled) {
                visit(entry);
            }
        });
    }

    fn push_turn_end_abilities(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        seat: Seat,
        trigger: Trigger,
    ) {
        let p = self.player(seat);
        for crest in &p.leader_area.crests {
            self.push_turn_end_source(queue, db, seat, crest.id, crest.card, trigger);
        }
        for unit in &p.board {
            self.push_turn_end_source(queue, db, seat, unit.id, unit.card, trigger);
        }
    }

    fn push_turn_end_source(
        &self,
        queue: &mut VecDeque<QueueItem>,
        db: &CardDb,
        controller: Seat,
        source: InstanceId,
        card: CardId,
        trigger: Trigger,
    ) {
        self.visit_turn_end_entries(db, controller, source, card, trigger, |entry| {
            queue.push_back(QueueItem::Ability(entry));
        });
    }

    /// `source` が現時点で持っている能力を `(その能力を持つカード, 能力の番号, 働かせるトリガー)` で返す：場のユニットなら [`Unit::abilities`] を通す。
    /// まだ持っている印刷された能力と、その後に与えられたテキスト `Effect::GrantText` が対象で、この並びが働く順になる [rule:text.granted-after-printed]。
    /// クレストや手札・デッキのカードなら `card` のカード自身の能力すべて（そこでは能力を取り去る効果が無い）。
    /// テキストは自分のトリガーを保つので、出来事のトリガーとではなく [`granted_fires`] で比べる。
    pub(super) fn own_abilities(
        &self,
        db: &CardDb,
        source: InstanceId,
        card: CardId,
    ) -> Vec<(CardId, u8, Trigger)> {
        let mut out = Vec::new();
        self.visit_own_abilities(db, source, card, |given, ai, own| {
            out.push((given, ai, own));
        });
        out
    }

    /// `source` の能力のうち、この出来事 `trigger` で働くものを `(カード, 能力の番号)` で返す。
    /// 印刷のものと与えられたテキスト（`Game::own_abilities`）が対象。
    pub(super) fn firing(
        &self,
        db: &CardDb,
        source: InstanceId,
        card: CardId,
        trigger: Trigger,
    ) -> Vec<(CardId, u8)> {
        self.own_abilities(db, source, card)
            .into_iter()
            .filter(|&(_, _, own)| granted_fires(own, trigger))
            .map(|(given, ai, _)| (given, ai))
            .collect()
    }

    /// `seat` のクレストのどれかにある、フォロワーに【ファンファーレ】と【エンハンス】を働かせない能力。
    pub(crate) fn follower_fanfare_suppressed(&self, db: &CardDb, seat: Seat) -> bool {
        self.player(seat).leader_area.crests.iter().any(|c| {
            db.get(c.card)
                .abilities(Trigger::NoFollowerFanfare)
                .next()
                .is_some()
        })
    }

    /// 自分のアミュレットを【アクト】したときに働く能力を積む [rule:in-hand.act] [rule:in-hand.act-crest]。
    /// `amulet` はアクトしたアミュレット（手札の能力はタイプで絞る）。
    pub(super) fn queue_amulet_engaged(&mut self, db: &CardDb, seat: Seat, amulet: CardId) {
        let group = self.hand_group(
            db,
            seat,
            None,
            None,
            HandOrigin::AllyAmuletEngaged { card: amulet },
        );
        let event = WatchEvent::Trigger {
            trigger: Trigger::AllyAmuletEngaged,
            subject: None,
            except: None,
        };
        self.queue_stage(
            db,
            Stage {
                hand: Some(group),
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                },
                ..Stage::default()
            },
        );
    }

    /// `seat` のクレストと生きている場のカード。クレストは付与された順、場のカードは古い順 [rule:crest.stage-order] [rule:crest.grant-order]。
    pub(super) fn watchers(&self, seat: Seat) -> Vec<(InstanceId, CardId)> {
        let p = self.player(seat);
        p.leader_area
            .crests
            .iter()
            .map(|c| (c.id, c.card))
            .chain(
                p.board
                    .iter()
                    .filter(|u| !u.is_dead())
                    .map(|u| (u.id, u.card)),
            )
            .collect()
    }

    /// `seat` のクレストと場のカードの `trigger` を、`subject`（`Target::Entering`）と一緒に処理待ちに積む。
    pub(super) fn queue_watchers(
        &mut self,
        db: &CardDb,
        seat: Seat,
        trigger: Trigger,
        subject: Option<InstanceId>,
    ) {
        let event = WatchEvent::Trigger {
            trigger,
            subject,
            except: None,
        };
        self.queue_stage(
            db,
            Stage {
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                },
                ..Stage::default()
            },
        );
    }

    pub(crate) fn queue_triggers(
        &mut self,
        db: &CardDb,
        controller: Seat,
        source: InstanceId,
        card: CardId,
        trigger: Trigger,
        super_evolving: bool,
    ) {
        let mut queue = core::mem::take(&mut self.queue);
        self.visit_own_abilities(db, source, card, |given, ai, own| {
            if !granted_fires(own, trigger) {
                return;
            }
            let q = Queued {
                controller,
                source,
                card: given,
                ability: usize::from(ai),
                super_evolving,
                subject: None,
                cost: None,
                gone: None,
            };
            if let Some(entry) = self.queue_entry(db, q, Vec::new()) {
                queue.push_back(QueueItem::Ability(entry));
            }
        });
        self.queue = queue;
    }

    /// `attacker` の【攻撃時】の能力を処理待ちに積む。`engaged` は攻撃されたフォロワー。
    /// リーダーを攻撃したなら `None`。
    pub(crate) fn queue_attack_triggers(
        &mut self,
        db: &CardDb,
        seat: Seat,
        attacker: InstanceId,
        engaged: Option<InstanceId>,
    ) {
        let Some((_, i)) = self.find_unit(attacker) else {
            return;
        };
        let card = self.player(seat).board[i].card;
        for (given, ai) in self.firing(db, attacker, card, Trigger::Strike) {
            self.enqueue(
                db,
                Queued {
                    controller: seat,
                    source: attacker,
                    card: given,
                    ability: usize::from(ai),
                    super_evolving: false,
                    subject: engaged,
                    cost: None,
                    gone: None,
                },
            );
        }
        // 【交戦時】：攻撃した側、守る側の順に積む [rule:combat.clash-order]。リーダーへの攻撃では積まない [rule:combat.clash]。
        if let Some(defender) = engaged {
            self.queue_clash(db, seat, attacker, card, defender);
            if let Some((ds, di)) = self.find_unit(defender) {
                let dcard = self.player(ds).board[di].card;
                self.queue_clash(db, ds, defender, dcard, attacker);
            }
        }
        // クレストにある自分のフォロワーの攻撃時の能力。攻撃したフォロワー自身の【攻撃時】の後 [rule:crest.attack-order]。
        // 指定のキーワードを持つフォロワーがリーダーを攻撃したら、守る側のクレストの能力も積む（(card:10474112)）。
        // 攻撃する側の【攻撃時】と同じく戦闘の前に働く [rule:crest.attacked-by-keyword]。
        let def = db.get(card);
        if def.kind != CardKind::Follower {
            return;
        }
        let tribes = self.player(seat).board[i].tribes(db);
        let keywords = self.player(seat).board[i].keywords;
        let opponent = if engaged.is_none() {
            WatchStage::Seat {
                seat: seat.other(),
                event: WatchEvent::AttacksLeaderWith { attacker, keywords },
                skip: None,
            }
        } else {
            WatchStage::None
        };
        self.queue_stage(
            db,
            Stage {
                watchers: WatchStage::Seat {
                    seat,
                    event: WatchEvent::Attack {
                        attacker,
                        tribes,
                        engaged: engaged.is_some(),
                    },
                    skip: None,
                },
                opponent,
                ..Stage::default()
            },
        );
    }

    /// `unit`（`seat` のもの）の【交戦時】の能力を、`other` に対して処理待ちに積む。
    pub(super) fn queue_clash(
        &mut self,
        db: &CardDb,
        seat: Seat,
        unit: InstanceId,
        card: CardId,
        other: InstanceId,
    ) {
        for (given, ai) in self.firing(db, unit, card, Trigger::Clash) {
            self.enqueue(
                db,
                Queued {
                    controller: seat,
                    source: unit,
                    card: given,
                    ability: usize::from(ai),
                    super_evolving: false,
                    subject: Some(other),
                    cost: None,
                    gone: None,
                },
            );
        }
    }

    /// `seat` の手札（左から、能力は文面の順）のカードの能力を、1つの起点グループとして処理待ちに積む。
    /// どのトリガーを働かせるかは `origin` が持つ。`subject` はそのトリガーを起こしたフォロワー（`Cond::SubjectOriginalCostIs`）。
    /// `hand` は積む時点の手札のカードのコピー（`None` なら現時点の手札）。適合する能力が無くても、`hand` が空でも積む。
    pub(super) fn queue_hand_triggers(
        &mut self,
        db: &CardDb,
        seat: Seat,
        hand: Option<Vec<(InstanceId, CardId)>>,
        subject: Option<InstanceId>,
        origin: HandOrigin,
    ) {
        let group = self.hand_group(db, seat, hand, subject, origin);
        self.queue_stage(
            db,
            Stage {
                hand: Some(group),
                ..Stage::default()
            },
        );
    }

    /// 手札の起点グループを作る。
    fn hand_group(
        &mut self,
        db: &CardDb,
        seat: Seat,
        hand: Option<Vec<(InstanceId, CardId)>>,
        subject: Option<InstanceId>,
        origin: HandOrigin,
    ) -> HandGroup {
        let snapshot = hand.unwrap_or_else(|| {
            self.player(seat)
                .hand
                .iter()
                .map(|h| (h.id, h.card))
                .collect()
        });
        // 積んだ点を記録に積む（適合する能力が無いグループも）。
        let group = if self.is_sealed() {
            let public = self.hand_public(db, seat, subject);
            self.trace_hand_group_queued(seat, &origin, &snapshot, subject, public)
        } else {
            None
        };
        HandGroup {
            controller: seat,
            origin,
            snapshot,
            subject,
            group,
        }
    }

    /// 手札で働く能力の条件が読む公開の値。
    fn hand_public(&self, db: &CardDb, seat: Seat, subject: Option<InstanceId>) -> HandPublic {
        let p = self.player(seat);
        HandPublic {
            leader_life: p.life,
            combo: p.combo,
            subject_cost: subject
                .and_then(|id| self.find_unit(id))
                .map(|(s, i)| db.get(self.player(s).board[i].card).cost),
        }
    }

    /// `seat` の手札で働く自分のターン終了時の能力の起点グループを作る [rule:in-hand.turn-end]。
    /// 条件と「信仰値を-nして」を払えるかはこの時点で判定し、解決では判定し直さない [rule:turn-end.settled] [rule:turn-end.faith-pay-settled]。
    fn hand_turn_end_group(&mut self, db: &CardDb, seat: Seat) -> HandGroup {
        let snapshot: Vec<(InstanceId, CardId)> = self
            .player(seat)
            .hand
            .iter()
            .map(|h| (h.id, h.card))
            .collect();
        let mut settled = Vec::new();
        for &(id, card) in &snapshot {
            let mut ctx = self.eval_ctx(seat, 0, false);
            ctx.source = Some(id);
            ctx.source_card = Some(card);
            for (ai, ability) in db.get(card).card_abilities() {
                if ability.trigger != Trigger::InHandOwnTurnEnd {
                    continue;
                }
                let values = ability
                    .effect
                    .settled()
                    .into_iter()
                    .map(|settled| self.eval_settled(db, settled, &ctx))
                    .collect();
                settled.push(((id, ai), values));
            }
        }
        self.hand_group(
            db,
            seat,
            Some(snapshot),
            None,
            HandOrigin::OwnTurnEnd { settled },
        )
    }

    /// 自分のターン終了時の能力を手札 → 自分のクレスト → 場のカードの順に積む [rule:in-hand.turn-end] [rule:resolve.same-trigger-order]。
    pub(crate) fn queue_own_turn_end_stage(&mut self, db: &CardDb, seat: Seat) {
        let group = self.hand_turn_end_group(db, seat);
        self.queue_stage(
            db,
            Stage {
                hand: Some(group),
                watchers: WatchStage::TurnEnd {
                    seat,
                    trigger: Trigger::OwnTurnEnd,
                },
                ..Stage::default()
            },
        );
    }

    /// ターンを終えるプレイヤーの相手が持つ「相手のターン終了時」の能力を積む [rule:turn-end.order] [rule:turn-end.enemy-crests]。
    pub(crate) fn queue_opponent_turn_end_stage(&mut self, db: &CardDb, opponent: Seat) {
        self.queue_stage(
            db,
            Stage {
                watchers: WatchStage::TurnEnd {
                    seat: opponent,
                    trigger: Trigger::OpponentTurnEnd,
                },
                ..Stage::default()
            },
        );
    }

    // ----- スペルブースト -----------------------------------------------

    /// `ids` の【スペルブースト時】の能力を、1つの起点グループとして積む。
    /// スナップショットは、積む時点で手札かデッキにあったカード（回数を上げられたカード）。
    /// 領域を離れたカードは解決のときに何もしない [rule:spellboost.gone]（デッキでも働く [rule:resolve.queue-order]）。
    pub(super) fn queue_spellboosted(&mut self, db: &CardDb, seat: Seat, ids: &[InstanceId]) {
        let snapshot: Vec<(InstanceId, CardId)> = ids
            .iter()
            .filter_map(|&id| self.card_in_hand_or_deck(seat, id).map(|h| (id, h.card)))
            .collect();
        self.queue_hand_triggers(db, seat, Some(snapshot), None, HandOrigin::Spellboosted);
    }

    /// スペルのプレイ時、手札すべてが1回スペルブーストする [rule:spellboost.definition]。
    /// `hand` はスペルをプレイしたときに取った手札のコピーなので、スペルが後で引いたカードはこのブーストを受けない [rule:spellboost.new-cards-not-boosted]。
    /// 回数はこの時点で上がり、【スペルブースト時】の能力は処理待ちで待つ [rule:resolve.queue-order]。
    pub(super) fn spellboost_played_hand(
        &mut self,
        db: &CardDb,
        seat: Seat,
        hand: &[(InstanceId, CardId)],
    ) {
        // 回数はこの時点で上がり、【スペルブースト時】の能力は処理待ちで待つ [rule:resolve.queue-order]。手札を1つの `Mutate` として積む。
        let ids: Vec<InstanceId> = hand.iter().map(|&(id, _)| id).collect();
        let at = Selector::Zone {
            seat,
            zone: ReserveZone::Hand,
            filter: Box::new(CardFilter::ANY),
        };
        let boosted = self.mutate_reserve(db, Some(at), &ids, ReserveMutation::AddSpellboosts(1));
        self.queue_spellboosted(db, seat, &boosted);
    }

    /// 自分のフォロワーの進化の段を積む [rule:evolve.ally-evolved-order]。
    /// 自分の手札 → 超進化なら相手の手札 → 信仰 → クレスト → 場のカードの順 [rule:resolve.same-trigger-order]。
    pub(super) fn queue_evolution_stage(
        &mut self,
        db: &CardDb,
        seat: Seat,
        evolved: InstanceId,
        super_evolve: bool,
    ) {
        let own = self.hand_group(
            db,
            seat,
            None,
            Some(evolved),
            HandOrigin::AllyEvolved { super_evolve },
        );
        let enemy = super_evolve.then(|| {
            self.hand_group(
                db,
                seat.other(),
                None,
                Some(evolved),
                HandOrigin::EnemySuperEvolved,
            )
        });
        let mut faith = FaithStage::at(seat);
        faith.gain(FaithGain::AllyEvolved);
        faith.trigger(Trigger::AllyFollowerEvolved, Some(evolved));
        let event = WatchEvent::Evolve {
            evolved,
            super_evolve,
        };
        self.queue_stage(
            db,
            Stage {
                hand: Some(own),
                faith,
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                },
                opponent_hand: enemy,
                ..Stage::default()
            },
        );
    }

    /// 「プレイしたとき」の段を積む [rule:play.stage]。
    /// 手札の能力 → 信仰値の+1と信仰が得た能力 → クレストと場のカードの能力の順 [rule:resolve.same-trigger-order]。
    pub(super) fn queue_play_stage(
        &mut self,
        db: &CardDb,
        seat: Seat,
        facts: PlayFacts,
        hand: Vec<(InstanceId, CardId)>,
        modes_played: bool,
        skip: Option<InstanceId>,
    ) {
        let group = self.hand_group(db, seat, Some(hand), None, HandOrigin::CardPlayed);
        let mut faith = FaithStage::default();
        if facts.enhanced || modes_played {
            faith.seat = Some(seat);
            if facts.enhanced {
                faith.gain(FaithGain::EnhancedPlay);
            }
            if modes_played {
                faith.gain(FaithGain::ModePlay);
            }
            if facts.enhanced {
                faith.trigger(Trigger::EnhancedPlay, None);
            }
        }
        self.queue_stage(
            db,
            Stage {
                hand: Some(group),
                faith,
                watchers: WatchStage::Seat {
                    seat,
                    event: WatchEvent::Play(facts),
                    skip,
                },
                ..Stage::default()
            },
        );
    }

    /// すべての場のユニットと手札・デッキのカードの「ターン終了まで」の効果を終わらせる。
    pub(crate) fn expire_until_end_of_turn(&mut self, db: &CardDb) {
        let turn = self.turn;
        for seat in [Seat::First, Seat::Second] {
            for i in 0..self.player(seat).board.len() {
                let (id, stats, keywords) = {
                    let u = &mut self.player_mut(seat).board[i];
                    let (atk, words) = (u.atk, u.keywords);
                    u.atk -= u.temp_atk;
                    u.keywords = u.keywords.without(u.temp_keywords);
                    u.temp_atk = 0;
                    u.temp_keywords = Keywords::NONE;
                    if u.opp_turn_until == turn {
                        u.keywords = u.keywords.without(u.opp_turn_keywords);
                        u.opp_turn_keywords = Keywords::NONE;
                        u.opp_turn_until = 0;
                    }
                    (u.id, u.atk != atk, u.keywords != words)
                };
                if stats {
                    self.record(|| ViewEvent::StatsChanged { unit: id });
                }
                if keywords {
                    self.record(|| ViewEvent::KeywordsChanged { unit: id });
                }
            }
        }
        // 「ターン終了まで」のコスト変化は、デッキに戻したカードでも保たれ、ターン終了時に戻る [rule:hand-to-deck.keeps] [rule:cost.opponent-hand-until-their-end]。
        // 「相手のターン終了まで」のコスト変化は、そのターンの終わりに戻る（(card:90044310)）。
        // デッキに戻したカードのコスト変化もそのターンの終わりに戻る。
        for seat in [Seat::First, Seat::Second] {
            for zone in [ReserveZone::Hand, ReserveZone::Deck] {
                self.mutate_reserve_zone(
                    db,
                    seat,
                    zone,
                    CardFilter::ANY,
                    ReserveMutation::Expire { turn },
                );
            }
        }
    }

    /// `seat` が直前に引いた手札のカード `id` の「これを引いたとき」を処理待ちに積む。
    pub(crate) fn queue_drawn_triggers(&mut self, db: &CardDb, seat: Seat, id: InstanceId) {
        let card = self
            .player(seat)
            .hand
            .iter()
            .find(|h| h.id == id)
            .map(|h| h.card);
        if let Some(card) = card {
            let hand_group =
                self.hand_group(db, seat, Some(vec![(id, card)]), None, HandOrigin::Drawn);
            // クレストと場のカードが持つ、カードを引いたときに働く能力。「これを引いたとき」の後 [rule:draw.ally-drew]。
            let event = WatchEvent::Trigger {
                trigger: Trigger::AllyDrew,
                subject: Some(id),
                except: None,
            };
            self.queue_stage(
                db,
                Stage {
                    hand: Some(hand_group),
                    watchers: WatchStage::Seat {
                        seat,
                        event,
                        skip: None,
                    },
                    ..Stage::default()
                },
            );
        }
    }

    /// `seat` の場に直前に出た `entered` の「…が場に出たとき」の段を積む [rule:play.stage] [rule:resolve.same-trigger-order]。
    /// 手札（`CardEnters`）→ 信仰の+1（`CardEntered`）→ クレストと場のカード → 相手の「相手のフォロワーが場に出たとき」。
    /// 手札・クレスト・場のカードの能力は、フォロワーが場に出たときだけ積む。
    pub(super) fn queue_enter_stage(
        &mut self,
        db: &CardDb,
        seat: Seat,
        entered: InstanceId,
        entered_card: CardId,
    ) {
        let entered_tribes = self.find_unit(entered).map(|(s, i)| {
            let u = &self.player(s).board[i];
            (u.kind, u.tribes(db))
        });
        let follower = entered_tribes.is_some_and(|(kind, _)| kind == CardKind::Follower);
        let hand_group = follower.then(|| {
            self.hand_group(
                db,
                seat,
                None,
                Some(entered),
                HandOrigin::CardEnters {
                    entered: entered_card,
                },
            )
        });
        let mut faith = FaithStage::at(seat);
        faith.gain(FaithGain::CardEntered(entered_card));
        let (watchers, opponent) = if follower {
            let tribes = entered_tribes.expect("a follower entry has a unit").1;
            let event = WatchEvent::Enter {
                card: entered_card,
                entered,
                tribes,
            };
            let opp = seat.other();
            let enemy_event = WatchEvent::Trigger {
                trigger: Trigger::EnemyFollowerEnters,
                subject: Some(entered),
                except: None,
            };
            (
                WatchStage::Seat {
                    seat,
                    event,
                    skip: Some(entered),
                },
                WatchStage::Board {
                    seat: opp,
                    event: enemy_event,
                },
            )
        } else {
            (WatchStage::None, WatchStage::None)
        };
        self.queue_stage(
            db,
            Stage {
                hand: hand_group,
                faith,
                watchers,
                opponent,
                ..Stage::default()
            },
        );
    }
    /// 処理待ちの項目を順に解決する。解決の途中で積まれたものも含む。
    pub(crate) fn drain_queue(&mut self, db: &CardDb) {
        while let Some(item) = self.queue.pop_front() {
            if self.is_over() {
                self.queue.clear();
                return;
            }
            match item {
                QueueItem::Ability(entry) => self.resolve_queued(db, entry),
                QueueItem::HandGroup(group) => self.expand_hand_group(db, group),
                QueueItem::DirectSummon(seat, trigger) => self.direct_summon(db, seat, trigger),
                QueueItem::TurnEndDirectSummon(seat, candidates) => {
                    self.direct_summon_settled(db, seat, &candidates);
                }
                QueueItem::FaithGain(seat, gain) => self.gain_faith(db, seat, gain),
                QueueItem::CrestCountdown(seat, id, card) => {
                    if self.add_crest_countdown(seat, id, card, -1) {
                        self.queue_triggers(db, seat, id, card, Trigger::LastWords, false);
                    }
                }
                QueueItem::UnitCountdown(seat, id) => {
                    let Some((s, i)) = self.find_unit(id) else {
                        continue;
                    };
                    if s != seat || self.player(s).board[i].is_dead() {
                        continue;
                    }
                    self.add_unit_countdown(id, -1);
                    self.collect_deaths(db);
                }
                QueueItem::SigilMerge(seat, id) => self.merge_sigils(db, seat, id),
            }
        }
    }

    /// デッキのカードが `trigger` の【直接召喚】を持ち、その条件を満たすか。
    fn direct_summon_matches(
        &self,
        db: &CardDb,
        card: CardId,
        trigger: Trigger,
        ctx: &Ctx,
    ) -> bool {
        let def = db.get(card);
        def.abilities(trigger).any(|ability| match &ability.effect {
            Effect::If(cond, inner) => {
                matches!(**inner, Effect::DirectSummon) && self.eval_cond(db, cond, ctx)
            }
            _ => false,
        })
    }

    /// ターン終了ボタンを押した時点で【直接召喚】の条件を満たすデッキのカードを集める [rule:turn-end.settled]。
    pub(crate) fn turn_end_direct_summon_candidates(
        &self,
        db: &CardDb,
        seat: Seat,
    ) -> Vec<(InstanceId, CardId)> {
        let ctx = self.eval_ctx(seat, 0, false);
        self.player(seat)
            .deck
            .iter()
            .filter(|c| self.direct_summon_matches(db, c.card, Trigger::DeckOwnTurnEnd, &ctx))
            .map(|c| (c.id, c.card))
            .collect()
    }

    /// 【直接召喚】：`trigger` の能力の条件を満たすデッキのカードを、1種類につき1枚、場に空きがある間だけ場に出す [rule:zones.board-overflow-direct-summon]。
    /// 順はランダムで、同名のカードが多いほど選ばれやすい 《用語集:直接召喚》。プレイではないので【ファンファーレ】は働かない。
    pub(crate) fn direct_summon(&mut self, db: &CardDb, seat: Seat, trigger: Trigger) {
        let ctx = self.eval_ctx(seat, 0, false);
        self.direct_summon_with(db, seat, trigger, &ctx, None);
    }

    /// ターン終了ボタンを押した時点の候補だけから【直接召喚】する [rule:turn-end.settled]。
    /// 解決時にデッキに残っている候補だけを選ぶ。場の空きは出す時点で確かめる [rule:zones.board-overflow-direct-summon]。
    fn direct_summon_settled(
        &mut self,
        db: &CardDb,
        seat: Seat,
        candidates: &[(InstanceId, CardId)],
    ) {
        let ctx = self.eval_ctx(seat, 0, false);
        self.direct_summon_with(db, seat, Trigger::DeckOwnTurnEnd, &ctx, Some(candidates));
    }

    fn direct_summon_with(
        &mut self,
        db: &CardDb,
        seat: Seat,
        trigger: Trigger,
        ctx: &Ctx,
        settled: Option<&[(InstanceId, CardId)]>,
    ) {
        let mut names: Vec<&str> = Vec::new();
        loop {
            if self.player(seat).board.len() >= MAX_BOARD {
                return;
            }
            let pool: Vec<usize> = self
                .player(seat)
                .deck
                .iter()
                .enumerate()
                .filter(|&(_, c)| {
                    let def = db.get(c.card);
                    !names.contains(&def.name.as_str())
                        && match settled {
                            Some(candidates) => candidates
                                .iter()
                                .any(|&(id, card)| id == c.id && card == c.card),
                            None => self.direct_summon_matches(db, c.card, trigger, ctx),
                        }
                })
                .map(|(i, _)| i)
                .collect();
            if pool.is_empty() {
                return;
            }
            // 【直接召喚】の候補は山札の集まり。中から乱数で1枚選ぶ [fact:deck.draw-random]。
            let Some(mut card) = self.take_deck_card(seat, &pool, false) else {
                return;
            };
            names.push(db.get(card.card).name.as_str());
            let id = self.alloc_id();
            let old = card.id;
            card.id = id;
            let kind = card.card;
            self.trace_leave(
                seat,
                crate::LeaveTo::Board(id),
                ReserveZone::Deck,
                &[(old, kind)],
                crate::SeatSet::ALL,
                crate::SeatSet::ALL,
            );
            self.enter_board(db, seat, &card);
            self.queue_triggers(db, seat, id, kind, Trigger::DirectSummoned, false);
        }
    }

    /// 自分の【信仰】が持つ、選ぶ【モード】の数を増やす能力の数。与えるたびに重なる（《カードQ&A:10354110》）。
    pub(crate) fn mode_count_bonus(&self, db: &CardDb, seat: Seat) -> usize {
        self.player(seat)
            .leader_area
            .faiths
            .iter()
            .flat_map(|f| f.granted.iter())
            .filter(|&&(c, a)| {
                db.get(c).abilities[usize::from(a)].trigger == Trigger::ModeCountPlusOne
            })
            .count()
    }

    /// 処理待ちの能力の項目を1つ解決する。
    fn resolve_queued(&mut self, db: &CardDb, entry: QueueEntry) {
        let QueueEntry {
            q,
            on_field,
            settled,
            hand,
            in_hand,
        } = entry;
        let ability = &db.get(q.card).abilities[q.ability];
        // 場を離れたカード（クレストならリーダーエリア）はもう何もしない [rule:resolve.left-field]。
        // たとえば、処理待ちの前の方で破壊されたユニットの【交戦時】。
        if on_field && !self.on_field(q.source) {
            return;
        }
        // 手札で働く能力と【スペルブースト時】は、処理待ちの間にカードが手札からデッキへ戻っても働く。
        // 手札にもデッキにも無ければ（プレイした、捨てた、変身した）何もしない [rule:in-hand.must-be-in-hand] [rule:spellboost.gone]。
        let mut spellboosts = 0;
        if in_hand {
            match self.card_in_hand_or_deck(q.controller, q.source) {
                Some(h) if ability.trigger == Trigger::Spellboosted => {
                    spellboosts = h.state.spellboosts;
                }
                Some(_) => {}
                None => return,
            }
        }
        // 働いた能力は対象を聞かない。選択の枠は空のまま。
        // 手札・デッキで働く能力の解決中に積む経過は、種類を問わず持ち主だけが知る [rule:visible.hand-events]。
        let previous = self.moments.set_private_to(in_hand.then_some(q.controller));
        let public_source = self.on_field(q.source) || q.gone.is_some();
        self.record(|| ViewEvent::AbilityFired {
            seat: q.controller,
            source: public_source.then_some(q.source),
            card: q.card,
        });
        let mut ctx = Ctx {
            controller: q.controller,
            source: Some(q.source),
            enhance: 0,
            gauge: None,
            super_evolving: q.super_evolving,
            chosen: vec![Vec::new(); ability.choices.len()],
            chosen_ally_kinds: Vec::new(),
            chosen_cards: Vec::new(),
            chosen_leader: vec![false; ability.choices.len()],
            modes: Vec::new(),
            referents: ReferentGroups::default(),
            subject: q.subject,
            discarded: Vec::new(),
            overflow_cost: 0,
            last_healed: 0,
            this_cost: q.cost,
            rally: None,
            source_card: Some(q.card),
            fused_cost: 0,
            fused_kinds: 0,
            remembered: Vec::new(),
            returned: 0,
            gone: q.gone,
            this_spellboosts: spellboosts,
            settled: ability
                .effect
                .settled()
                .into_iter()
                .map(Settled::address)
                .zip(settled)
                .collect(),
            faith_split: [0; 3],
            destroyed: 0,
            deck_banished: 0,
            fanfare_activated: 0,
            activation_chosen: Vec::new(),
            activation_added: Vec::new(),
            activation_added_at: None,
            source_selector: hand.map(|(group, index)| Selector::Element { group, index }),
            reserve_at: None,
            chosen_groups: Vec::new(),
            added_group: None,
            remembered_at: None,
            last_pick: None,
        };
        // 手札で働く能力の結果は持ち主だけが知る [rule:visible.hand-events]。
        let private = ctx.source_selector.is_some().then_some(q.controller);
        let before = self.history.set_private_to(private);
        self.exec(db, &ability.effect, &mut ctx);
        self.history.set_private_to(before);
        self.collect_deaths(db);
        self.moments.set_private_to(previous);
    }

    /// 起点グループを、積んだ時点の定義の能力の項目に展開して処理待ちの先頭へ戻す。
    /// 展開した項目は [`Game::resolve_queued`] の判定をそのまま通る。
    /// 手札で働く能力は解決の時点で領域を判定するので、前の能力がカードを変身させれば後の能力は働かない [rule:transform.in-hand-new]。
    /// 展開した項目は先頭にあり、グループの能力が積んだ項目は末尾に回るので、それらより先に解決する。
    fn expand_hand_group(&mut self, db: &CardDb, group: HandGroup) {
        let HandGroup {
            controller,
            origin,
            snapshot,
            subject,
            group: queued,
        } = group;
        // 展開した点を記録に積む。
        if let Some(queued) = queued {
            let public = self.hand_public(db, controller, subject);
            self.trace_hand_group_resolved(queued, controller, &origin, public);
        }
        for (index, (id, card)) in snapshot.into_iter().enumerate().rev() {
            let abilities = &db.get(card).abilities;
            for ai in (0..abilities.len()).rev() {
                let ability = &abilities[ai];
                if ability.home != AbilityHome::Card || !origin.fires(db, ability.trigger) {
                    continue;
                }
                self.queue.push_front(QueueItem::Ability(QueueEntry {
                    q: Queued {
                        controller,
                        source: id,
                        card,
                        ability: ai,
                        super_evolving: false,
                        subject,
                        cost: None,
                        gone: None,
                    },
                    on_field: false,
                    settled: origin.settled_for(id, ai),
                    hand: queued.map(|group| (group, index)),
                    in_hand: true,
                }));
            }
        }
    }

    /// 働いた能力を処理待ちに入れる。
    /// ただし場のユニットがその能力を失っていれば入れない：`held` のビットがユニットのまだ持つ能力を表し、与えられたテキストは `granted` と一緒に落ちる。
    /// すでに待っている能力は積んだ後にユニットが能力を失っても順番を保つ [rule:resolve.queued-after-silence]。
    pub(crate) fn enqueue(&mut self, db: &CardDb, q: Queued) {
        if let Some(entry) = self.queue_entry(db, q, Vec::new()) {
            self.queue.push_back(QueueItem::Ability(entry));
        }
    }

    /// `q` の処理待ちの項目（ユニットが能力を失っていれば `None`）。
    /// `settled` はそのまま `QueueEntry` の `settled` 欄に書き込まれる。
    pub(crate) fn queue_entry(
        &self,
        db: &CardDb,
        q: Queued,
        settled: Vec<bool>,
    ) -> Option<QueueEntry> {
        if self.abilities_lost(db, q.source, q.card) {
            return None;
        }
        let on_field = self.on_field(q.source);
        Some(QueueEntry {
            q,
            on_field,
            settled,
            hand: None,
            in_hand: false,
        })
    }

    /// `id` が場の生きているユニットか、誰かが持っているクレスト。
    pub(super) fn on_field(&self, id: InstanceId) -> bool {
        self.find_unit(id)
            .is_some_and(|(s, i)| !self.player(s).board[i].is_dead())
            || self
                .players
                .iter()
                .any(|p| p.leader_area.crests.iter().any(|c| c.id == id))
    }

    /// 場のユニット `id` で `card` の印刷の能力が切れているか（「能力すべてを失う」）：もうどれも持っていない（[`Unit::held`]）。
    pub(crate) fn abilities_lost(&self, db: &CardDb, id: InstanceId, card: CardId) -> bool {
        self.find_unit(id).is_some_and(|(s, i)| {
            let u = &self.player(s).board[i];
            u.card == card && u.lost_all_abilities(db)
        })
    }

    /// 場のユニット `id` が持つ能力のうち、場で攻撃力か体力が+されたときのもの。
    /// プラスの部分を持つバフ、「ターン終了まで」の攻撃力の上乗せ、進化が該当する [rule:stat-up.evolve] [rule:resolve.queue-order]。
    pub(super) fn queue_stat_raised(&mut self, db: &CardDb, id: InstanceId) {
        if let Some((seat, i)) = self.find_unit(id) {
            let card = self.player(seat).board[i].card;
            self.queue_triggers(db, seat, id, card, Trigger::StatRaised, false);
        }
    }

    // ----- フォロワーが場を離れた・破壊された・融合した・下げられた・生き残った --

    /// 自分のアミュレットの破壊で働く信仰値の+1を、クレストと場のカードの能力より先に積む [rule:faith.amulet-gain-queued] [rule:faith.amulet-gain-before-watchers]。
    pub(super) fn queue_amulet_destroyed(&mut self, db: &CardDb, seat: Seat) {
        let mut faith = FaithStage::at(seat);
        faith.gain(FaithGain::AmuletDestroyed);
        let event = WatchEvent::Trigger {
            trigger: Trigger::AllyAmuletDestroyed,
            subject: None,
            except: None,
        };
        self.queue_stage(
            db,
            Stage {
                faith,
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                },
                ..Stage::default()
            },
        );
    }

    /// フォロワーが場を離れた場合（(card:10113130)）。
    /// 同じ契機の段を積む [rule:leave.ally-left-each] [rule:resolve.same-trigger-order]。
    /// ラストワードの後 [rule:lastword.destroyed-order]。
    /// 離れたフォロワーはもう場にいないので、自分が離れたことには反応しない。
    pub(super) fn queue_follower_left(&mut self, db: &CardDb, seat: Seat) {
        let group = self.hand_group(db, seat, None, None, HandOrigin::AllyFollowerLeft);
        let event = WatchEvent::Trigger {
            trigger: Trigger::AllyFollowerLeft,
            subject: None,
            except: None,
        };
        self.queue_stage(
            db,
            Stage {
                hand: Some(group),
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                },
                ..Stage::default()
            },
        );
    }

    /// 場から消滅したユニットの、消滅したときの誘発を積む [rule:leave.banished-trigger]。
    /// 消えた個体は場にいないので `on_field` は偽になり、能力は解決する。
    /// 印刷された能力と与えられたテキストの両方を読む（[`Unit::abilities`]。[rule:grant.lose-lastword] と同じ扱い）。
    /// 消える直前の姿を能力に持たせる [rule:resolve.queue-order] [rule:copy.banished]。
    /// 続けて、持ち主の「場の自分のカードが消滅したとき」と、相手の「相手のフォロワーが場から消滅したとき」の見張りを積む [rule:leave.banished-watchers]。
    /// 見張るカード自身はもう場にいないので、同時に消えたときには働かない。
    pub(super) fn queue_banished_from_field(&mut self, db: &CardDb, seat: Seat, gone: &Unit) {
        let form = crate::state::GoneForm {
            card: gone.card,
            evolution: gone.evolution,
            seat,
        };
        for (card, ai, own) in gone.abilities(db) {
            if own == Trigger::BanishedFromField {
                self.enqueue(
                    db,
                    Queued {
                        controller: seat,
                        source: gone.id,
                        card,
                        ability: usize::from(ai),
                        super_evolving: false,
                        subject: None,
                        cost: None,
                        gone: Some(crate::state::GoneUnit { form, unit: None }),
                    },
                );
            }
        }
        self.queue_banished_watchers(db, seat, seat, gone, Trigger::AllyCardBanishedFromField);
        if gone.is_follower() {
            self.queue_banished_watchers(
                db,
                seat.other(),
                seat,
                gone,
                Trigger::EnemyFollowerBanishedFromField,
            );
        }
    }

    /// 場で消滅したカード `gone`（持ち主は `owner`）を見張る `watcher` のクレストと場のカードの `trigger` を、消える直前の姿と一緒に積む [rule:leave.banished-watchers]。
    /// ユニット全体の複製は、コピーを出す能力（(card:11064120) の `Effect::CopyBanishedToBoard`）を持つ `Trigger::EnemyFollowerBanishedFromField` の見張りにだけ持たせる。
    /// ほかの見張りは小さな姿だけ。
    fn queue_banished_watchers(
        &mut self,
        db: &CardDb,
        watcher: Seat,
        owner: Seat,
        gone: &Unit,
        trigger: Trigger,
    ) {
        self.queue_stage(
            db,
            Stage {
                watchers: WatchStage::Banished {
                    watcher,
                    owner,
                    gone,
                    trigger,
                },
                ..Stage::default()
            },
        );
    }

    /// 自分の【…】持ちのフォロワーが破壊された場合（(card:10162110)）：破壊されたフォロワーが持っていたキーワードで、持ち主のクレストと場のカードについて判定する。
    pub(super) fn queue_follower_destroyed_with_keyword(
        &mut self,
        db: &CardDb,
        seat: Seat,
        dead: &Unit,
    ) {
        let event = WatchEvent::DestroyedWithKeyword {
            keywords: dead.keywords,
        };
        self.queue_stage(
            db,
            Stage {
                watchers: WatchStage::Seat {
                    seat,
                    event,
                    skip: None,
                },
                ..Stage::default()
            },
        );
    }

    /// 「自分が【融合】したとき」（(card:10173210)）：融合した時点にあった持ち主のクレスト（付与された順）と場のカード（古い順）。
    /// 融合したカードの能力を実行する前に積む [rule:fusion.ally-fused]。
    /// 1回の融合の行動は何枚の素材を入れても1回働かせる。
    /// 素材にアミュレットがあればアミュレットを素材にした融合の見張りも積む [rule:fusion.ally-fused-amulet]。
    /// 財宝の融合で働く能力も同じ段に積む [rule:play.loot-or-fused]。
    pub(super) fn queue_ally_fused(&mut self, db: &CardDb, seat: Seat, amulet: bool, loot: bool) {
        self.queue_stage(
            db,
            Stage {
                watchers: WatchStage::Seat {
                    seat,
                    event: WatchEvent::Fuse { amulet, loot },
                    skip: None,
                },
                ..Stage::default()
            },
        );
    }

    /// 相手のフォロワーの体力に-Xを加えたとき（(card:10314110)）：下げられたユニットの持ち主の相手プレイヤーのクレストと場のカードが働く。
    /// `Target::Entering` は下げられたフォロワーを指す。
    pub(super) fn queue_enemy_life_lowered(&mut self, db: &CardDb, id: InstanceId) {
        let Some((owner, _)) = self.find_unit(id) else {
            return;
        };
        self.queue_watchers(
            db,
            owner.other(),
            Trigger::EnemyFollowerLifeLowered,
            Some(id),
        );
    }

    /// これがダメージを受けたうえで破壊されなかったとき／ダメージを受けた自分のフォロワーが破壊されなかったとき：フォロワーへのダメージと死亡の処理の後に、生き残った `damaged` について積む。
    /// ダメージを受けたカード自身の能力と、持ち主のクレスト・場のカードが働く（(card:10344122)）。
    pub(crate) fn queue_survived_damage(&mut self, db: &CardDb, damaged: &[InstanceId]) {
        for &id in damaged {
            let Some((seat, i)) = self.find_unit(id) else {
                continue;
            };
            if self.player(seat).board[i].is_dead() {
                continue;
            }
            let card = self.player(seat).board[i].card;
            self.queue_triggers(db, seat, id, card, Trigger::SurvivedDamage, false);
            self.queue_watchers(db, seat, Trigger::AllyFollowerSurvivedDamage, Some(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardDef;
    use alloc::string::ToString;

    /// 手札の能力を1つも持たないカードだけのゲーム。
    fn game() -> (CardDb, Game) {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(1),
            name: "filler".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });
        let deck = vec![CardId::new(1); 10];
        let game = Game::new(&db, [deck.clone(), deck], 1).expect("a valid deck");
        (db, game)
    }

    /// 適合する能力が無い手札でも起点グループは積まれ、解決で何もせずに消える。
    #[test]
    fn a_group_is_queued_even_when_no_hand_ability_matches() {
        let (db, mut game) = game();
        let before = game.clone();
        game.queue_hand_triggers(&db, Seat::First, None, None, HandOrigin::CardPlayed);
        assert!(
            matches!(game.queue.front(), Some(QueueItem::HandGroup(_))),
            "the group is queued"
        );
        game.drain_queue(&db);
        assert!(
            game.queue.is_empty(),
            "the group disappears without working"
        );
        assert_eq!(game, before);
    }

    /// 手札が空でも起点グループは積まれる。
    #[test]
    fn an_empty_hand_still_queues_a_group() {
        let (db, mut game) = game();
        game.players[Seat::First.index()].hand.clear();
        let before = game.clone();
        game.queue_hand_triggers(&db, Seat::First, None, None, HandOrigin::CardPlayed);
        assert!(
            matches!(game.queue.front(), Some(QueueItem::HandGroup(_))),
            "the group is queued"
        );
        game.drain_queue(&db);
        assert!(game.queue.is_empty());
        assert_eq!(game, before);
    }
}
