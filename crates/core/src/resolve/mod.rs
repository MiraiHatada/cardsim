//! 能力を働かせること、対象を選ぶこと、効果を解釈すること。
//!
//! 効果の処理のルール：
//! - 体力が0になったフォロワーは、その効果の段のすぐ後に破壊される [rule:resolve.die-at-once]。
//! - 能力の途中で働いた能力（ラストワードなど）は処理待ちに入り、その後に解決する [rule:resolve.queue-order]。
//!   場を離れたカードの処理待ちの能力は何もしない [rule:resolve.left-field]。
//! - 同時の死は、ターンプレイヤーの側から先に、古い順に処理する [rule:lastword.destroyed-order]。
//!
//! モジュールの役割。
//! - `eval` は条件と値（`Cond`、`Value`）を扱う。
//! - `choosing` は選ぶ段階を扱う。候補から、記録した選択まで。
//! - `triggers` はトリガーの処理待ちと、それを流すことを扱う。
//! - `zones` はカードを動かすことと作ることを扱う（場、手札、デッキ、墓場）。
//! - `damage` はダメージ、回復、破壊、死んだものを集めることを扱う。
//! - `leader_area` はクレストと【信仰】を扱う。
//! - `referent` は「それ」のまとまりを扱う。
//! - `targets` は `Target` の解決を扱う。
//! - `stats` は進化、ステータスの変化、手札のコストを扱う。
//! - `filters` は `FusionFilter`・`CardFilter` への適合を扱う。
//! - `effects` は `Game::exec_step` のケースを、効果の種類でまとめたもの。

use crate::random::Halt;
use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::card::{CardDb, CardDef, CardId, CardKind, Keywords, SigilKind, Tribes};
use crate::effect::{
    AbilityHome, Actor, CardFilter, ChoiceFilter, Cond, Effect, EvolveKind, FaithGain,
    FusionFilter, PlayFacts, Target, Trigger, Value, WatchCommon, WatchEvent,
};
use crate::random::RandomValue;
use crate::rules::SUPER_EVOLVE_TURN;
use crate::state::{
    Activation, DirectSummonKind, Evolution, Game, HandGroup, HandOrigin, Held, InstanceId,
    MAX_BOARD, MAX_HAND, MAX_PP, Pending, Phase, Pick, Player, QueueEntry, QueueItem, Queued,
    ReserveCard, ReserveMutation, ReserveZone, Seat, Slot, Unit, Unseen,
};
use crate::trace::{GroupRef, HandPublic, Latent, Picked, SeatSet, Selector};

use referent::ReferentGroups;

pub use inspect::OptionProgress;
pub(crate) use triggers::cards_with_direct_summon;

mod choosing;
mod damage;
mod eval;
mod filters;
mod inspect;
mod leader_area;
mod play_condition;
mod referent;
mod stats;
mod targets;
mod triggers;
mod zones;

mod effects {
    pub(in crate::resolve) mod cards;
    pub(in crate::resolve) mod costs;
    pub(in crate::resolve) mod counters;
    pub(in crate::resolve) mod damage;
    pub(in crate::resolve) mod flow;
    pub(in crate::resolve) mod stats;
}

/// 【信仰】が得た能力の元（信仰は場のカードではない）。
pub(crate) const FAITH_SOURCE: InstanceId = InstanceId(u32::MAX);

/// 効果の「…n枚」「PPをn回復」「n枚を引く」の数（`Summon`・`SummonForOpponent`・`AddToHand`・`CopyToBoard`・`Draw`・`RecoverPp`）。
/// 段の始まりで1度だけ読む：0以下は何もせず、`u8::MAX` を超える値は `u8::MAX` として数える。
pub(crate) fn step_count(n: i32) -> u8 {
    n.clamp(0, i32::from(u8::MAX)) as u8
}

/// 解決中の効果が参照する文脈すべて。
pub(crate) struct Ctx {
    pub controller: Seat,
    pub source: Option<InstanceId>,
    /// プレイ時の値の見積もりで場に置けなかったカード。「これ」の攻撃力などを読むために保持する。
    pub unplaced: Option<Box<Unit>>,
    pub enhance: u8,
    /// プレイしているカードの【奥義】／【解放奥義】のゲージ（`turns_taken + evolutions_seen`）。
    pub gauge: Option<u32>,
    pub super_evolving: bool,
    /// 解決中の能力の、選択の枠ごとの選んだもの。
    pub chosen: Vec<Vec<InstanceId>>,
    /// `chosen` の、選んだときのカード（場を離れた後も種類を読むため）。
    pub chosen_cards: Vec<Vec<CardId>>,
    /// `chosen` のうち、選んだときに持ち主の場にあったものの種類（`Cond::ChoseAlly`）。
    pub chosen_ally_kinds: Vec<Vec<CardKind>>,
    /// それぞれの選択の枠で相手のリーダーを選んだか。
    pub chosen_leader: Vec<bool>,
    /// 解決中の能力で選んだ【モード】の選択肢。
    pub modes: Vec<u8>,
    /// これから働く選択肢と見分けのつかない【モード】の、引くカードの条件（`Effect::DrawFiltered` が取り出す）。無ければ空。
    pub unclear_draw: Vec<CardFilter>,
    /// 今の段のまとまりが出したユニットと、加えた・引いた手札のカード（「それ」） [rule:referent.same-sentence]。
    pub referents: ReferentGroups,
    /// 働いた能力を働かせたユニット（`Target::Entering`）。
    pub subject: Option<InstanceId>,
    /// 前の段が捨てたカードと、そのときのコスト（`Value::DiscardedCost`、`Cond::DiscardedKind`）。
    pub discarded: Vec<(CardId, u8)>,
    /// 前の段が引いた・加えたカードのうち、手札が埋まっていて燃えたもののコスト（`Value::AddedCost`）。
    pub overflow_cost: i32,
    /// 前の回復の段が実際に回復した体力（`Value::LastHealed`）。
    pub last_healed: i32,
    /// 解決中のカードをプレイした・捨てたときのコスト（`Value::ThisCost`）。
    pub this_cost: Option<u8>,
    /// 能力を解決しているカード（`Effect::GrantText`）。
    pub source_card: Option<CardId>,
    /// 解決中のカードをプレイした時点、場に出る前の【連携】の数（`Cond::RallyAtLeast`。 [rule:rally.not-self]）。
    pub rally: Option<u16>,
    /// 今解決している融合の素材の手札でのコストの合計（`Value::FusedCost`）。
    pub fused_cost: i32,
    /// 解決中のカードの「これに【融合】した種類」（`Value::FusedKinds`）。
    pub fused_kinds: usize,
    /// 解決中の能力のトリガーが `Trigger::Fused` か。
    pub fused_ability: bool,
    /// `Effect::Remember` が覚えたユニット（`Target::Remembered`）。
    pub remembered: Vec<InstanceId>,
    /// `Effect::HandAllToDeck` がデッキに戻したカード（`Value::ReturnedCount`）。
    pub returned: usize,
    /// 能力を働かせたユニットが場を離れたときの小さな姿。`Effect::SummonDeadCard`・`Cond::ThisEvolved`・`Cond::ThisSuperEvolved` が読む。
    /// `Effect::CopyBanishedToBoard` はこれとは別に、消滅する直前のユニット全体（`GoneUnit::unit`）を読む。
    /// 消滅を見張る能力には、能力を持つカードではなく消滅したカードの姿が入る。
    /// [rule:grant.lastword-evolved-state]
    pub gone: Option<crate::state::GoneUnit>,
    /// 解決中のカードのXの増加分（`Value::XFrom`、`Cond::XRaisedAtLeast`） [rule:spellboost.x-raised]。
    /// プレイしたカードではプレイ時点の値を使う。`Effect::RaiseX` は同じ能力の後続の段が参照するこの値も更新する。
    pub this_x_raised: u8,
    /// 契機やプレイの時点での条件の判定結果を、効果の木構造の中の番地と組にして持つ。
    /// `eval_cond` は条件を再判定せず、この結果を使う [rule:resolve.condition-at-event] [rule:cond.highlander-at-play]。
    /// `None` は見えないカードがあって判定できなかったことを表す。
    pub settled: Vec<(usize, Option<bool>)>,
    /// 能力の番が来た時点で支払えなかった段の番地 [rule:resolve.payment-at-start]。
    /// ここに無い段でも、支払う時点で足りなければ払わない。
    pub unpayable: Vec<usize>,
    /// X・Y・Zの合計が信仰値になるよう、ランダムに分ける。
    /// `Effect::SplitFaith` が引いた3つの取り分（`Value::FaithSplit`）を持つ [rule:faith.random-split]。
    pub faith_split: [i32; 3],
    /// 「これで破壊した枚数」：解決中の能力の破壊の段がここまでに取り除いたカード（`Value::DestroyedCount`。(card:10163110)）。
    pub destroyed: usize,
    /// `Effect::BanishDeck` が消滅させた枚数（`Value::DeckBanishedCount`）。
    pub deck_banished: usize,
    /// `Effect::ActivateOwnFanfare` がこの能力の中で働いた回数 [rule:enter.activate-again]。
    pub fanfare_activated: u8,
    /// 同じ働かせ方の中で、この能力より前の能力が選んだカード（枠の順、選ぶ段階が終わったときの姿）。後の能力の「それ」が指す。
    /// (card:10334110) の【超進化時】は【進化時】が選んだカードを指すが、そのとき【進化時】はもうそのカードを消滅させている。
    /// 働いた能力と最初の能力では空。
    pub activation_chosen: Vec<CardId>,
    /// 同じ働かせ方の中で、この能力より前の能力が加えた・引いた手札のカード（`Target::AddedThisActivation`）。
    /// 働いた能力と最初の能力では空で、発動をまたがない。
    pub activation_added: Vec<InstanceId>,
    /// `activation_added` を記録のまとまりにしたもの。最初に読む段で作る。
    pub activation_added_at: Option<GroupRef>,
    /// 解決中の能力の発生源が手札・デッキのカードのとき、その個体の記録の当て先（`Target::This`）。
    /// 起点グループの展開ではスナップショットの位置、変身した後は変身のまとまりを指す。
    pub source_selector: Option<Selector>,
    /// 直前の `target_units` が手札・デッキの個体を選んだときの、記録の当て先（[`crate::trace::Selector`]）。
    pub reserve_at: Option<Selector>,
    /// この能力で選んだ手札のカードの、記録のまとまり（選択の枠ごと）。
    pub chosen_groups: Vec<Option<Picked>>,
    /// この能力で加えたカードの、記録のまとまり（最初の1枚の [`crate::trace::Event::Enter`]）。
    pub added_group: Option<GroupRef>,
    /// `Effect::Remember` が覚えた集まりの、記録の当て先。
    pub remembered_at: Option<Selector>,
    /// 直前の、乱数で手札から選んだまとまりの記録。
    pub last_pick: Option<GroupRef>,
}

// ----- 「それ」のまとまり [rule:referent.same-sentence] -------------

impl Ctx {
    /// 手札に加えた・引いたカードを「それ」のまとまりに足す（`Target::Added`）。`known_to` は加えた個体を知るプレイヤー。
    /// 加えたカードのまとまり（`added_group`）は、次に `Target::Added` を読む段がその時点のカードで作り直す。
    fn push_added(&mut self, id: InstanceId, known_to: SeatSet) {
        self.referents.push_added(id, known_to);
        self.added_group = None;
    }

    /// `old` を指している「それ」を `new` に付け替える。カードが手札から場へ出て新しいIDを得たときに呼ぶ。
    /// `Ctx` が解決の途中で持つIDはすべてここを通す。
    pub(super) fn reassign(&mut self, old: InstanceId, new: InstanceId) {
        if let Some(source) = &mut self.source {
            reassign_id(source, old, new);
        }
        if let Some(subject) = &mut self.subject {
            reassign_id(subject, old, new);
        }
        for id in self.chosen.iter_mut().flatten() {
            reassign_id(id, old, new);
        }
        for id in &mut self.remembered {
            reassign_id(id, old, new);
        }
        for id in &mut self.activation_added {
            reassign_id(id, old, new);
        }
        self.referents.reassign(old, new);
    }
}

/// `id` が `old` なら `new` にする。
fn reassign_id(id: &mut InstanceId, old: InstanceId, new: InstanceId) {
    if *id == old {
        *id = new;
    }
}

// ----- 解釈 -------------------------------------------------------------

impl Game {
    /// `target_units` が選んだ個体のうち、手札・デッキにあるものへの操作を1つの `Mutate` として積む。
    /// 当て先は直前の `target_units` が選んだ（[`Ctx::reserve_at`]）。場のユニットは対象外。
    pub(super) fn mutate_targets(
        &mut self,
        db: &CardDb,
        ctx: &Ctx,
        ids: &[InstanceId],
        op: ReserveMutation,
    ) -> Vec<InstanceId> {
        // 当て先を書けない（封をしていない盤面の、まとまりや加えたカード）ときも、適用はする。
        self.mutate_reserve(db, ctx.reserve_at.clone(), ids, op)
    }

    /// 手札・デッキのカードへの +攻撃力／+体力。[`Game::mutate_targets`] の `Buff` 版。
    pub(super) fn buff_reserve(
        &mut self,
        db: &CardDb,
        ctx: &Ctx,
        ids: &[InstanceId],
        atk: i32,
        life: i32,
    ) {
        self.mutate_targets(db, ctx, ids, ReserveMutation::Buff { atk, life });
    }

    pub(crate) fn exec(&mut self, db: &CardDb, effect: &Effect, ctx: &mut Ctx) -> Result<(), Halt> {
        if self.is_over() {
            return Ok(());
        }
        self.exec_step(db, effect, ctx)?;
        self.check_leaders();
        Ok(())
    }

    /// 能力の番が来たら、支払えるかを判定してから `effect` を働かせる [rule:resolve.payment-at-start]。
    pub(crate) fn exec_turn(
        &mut self,
        db: &CardDb,
        effect: &Effect,
        ctx: &mut Ctx,
    ) -> Result<(), Halt> {
        let unpayable = self.unpayable_steps(db, effect, ctx);
        let outer = core::mem::replace(&mut ctx.unpayable, unpayable);
        let result = self.exec(db, effect, ctx);
        ctx.unpayable = outer;
        result
    }

    /// リーダーを参照せずに `effect` を働かせる。`exec` がこれを包む。
    fn exec_step(&mut self, db: &CardDb, effect: &Effect, ctx: &mut Ctx) -> Result<(), Halt> {
        match effect {
            Effect::Seq(..)
            | Effect::If(..)
            | Effect::IfElse(..)
            | Effect::Afterwards(..)
            | Effect::Repeat(..)
            | Effect::RepeatX(..)
            | Effect::Modes(..)
            | Effect::OncePerTurn(..)
            | Effect::InTurn(..)
            | Effect::NextUnusedOption(..)
            | Effect::Remember(..)
            | Effect::RandomOptions(..)
            | Effect::ActivateOwnFanfare
            | Effect::RandomUnusedOption(..) => self.effect_flow(db, effect, ctx),
            Effect::Damage(..)
            | Effect::SplitDamage(..)
            | Effect::Heal(..)
            | Effect::HealToFull(..)
            | Effect::Destroy(..)
            | Effect::BanishAllCrests
            | Effect::Banish(..)
            | Effect::BanishCheapestHandCard
            | Effect::DamageRandom { .. }
            | Effect::DestroyRandomEnemyFollowers(..) => self.effect_damage(db, effect, ctx),
            Effect::Buff(..)
            | Effect::BuffX(..)
            | Effect::SwapStats(..)
            | Effect::Grant(..)
            | Effect::GrantTribes(..)
            | Effect::SetStats { .. }
            | Effect::SetOwnLeaderMaxLife(..)
            | Effect::SetEnemyLeaderMaxLife(..)
            | Effect::GrantText(..)
            | Effect::LoseLastWords(..)
            | Effect::LoseAbilities(..)
            | Effect::Lose(..)
            | Effect::BuffUntilEndOfTurn(..)
            | Effect::EvolveTargets(..)
            | Effect::LowerEnemyLeaderMaxLife(..)
            | Effect::HalveEnemyLeaderMaxLife
            | Effect::DoubleStats(..)
            | Effect::BuffDeckFollowers(..) => self.effect_stats(db, effect, ctx),
            Effect::Summon(..)
            | Effect::SummonForOpponent(..)
            | Effect::AddEarthSigils { .. }
            | Effect::AddToHand(..)
            | Effect::Draw(..)
            | Effect::DrawFiltered(..)
            | Effect::DrawHighestCost(..)
            | Effect::AddToOpponentHand(..)
            | Effect::TransformThis(..)
            | Effect::AddGaugeToHand(..)
            | Effect::AddDestroyedCopies { .. }
            | Effect::Transform(..)
            | Effect::Discard(..)
            | Effect::DiscardHand
            | Effect::DiscardHandMatching(..)
            | Effect::DiscardRandomHandMatching { .. }
            | Effect::ReturnToHand(..)
            | Effect::PutFromHand(..)
            | Effect::PutOnBoard(..)
            | Effect::HandToDeck(..)
            | Effect::CopyHandLeft(..)
            | Effect::CopyEnemyHand(..)
            | Effect::CopyEnemyDeck(..)
            | Effect::SummonFromDeck { .. }
            | Effect::RandomHandToDeck(..)
            | Effect::HandAllToDeck
            | Effect::AddToDeck(..)
            | Effect::SummonOneOf { .. }
            | Effect::SummonDestroyedAmulets { .. }
            | Effect::DrawForOpponent(..)
            | Effect::TransformAllToDeckFollower
            | Effect::DrawFilteredDistinct(..)
            | Effect::CopyChosenToBoard(..)
            | Effect::AddChosenCardToHand(..)
            | Effect::CopyToBoard(..)
            | Effect::CopyBanishedToBoard
            | Effect::DedupeDeck
            | Effect::ReplaceDeck(..)
            | Effect::TransformDeckBottomToVictory
            | Effect::DiscardHandExcept(..)
            | Effect::DirectSummon
            | Effect::BanishDeck(..)
            | Effect::SummonDestroyedFollowers { .. }
            | Effect::AddDestroyedHighestCostToDeck
            | Effect::TransformHandAndDeck { .. }
            | Effect::TransformChosenToEnemyDeckCopy(..)
            | Effect::Reanimate(..)
            | Effect::StealCopy(..)
            | Effect::SummonDeadCard => self.effect_cards(db, effect, ctx),
            Effect::RaiseMaxPp(..)
            | Effect::RecoverPp(..)
            | Effect::PayFaith { .. }
            | Effect::SetCost(..)
            | Effect::ModifyCost(..)
            | Effect::ModifyCostUntilEndOfTurn(..)
            | Effect::ModifyCostUntilOpponentTurnEnd(..)
            | Effect::SetCostUntilEndOfTurn(..)
            | Effect::HalveDeckCosts
            | Effect::ModifyDeckCosts { .. }
            | Effect::Necromancy { .. }
            | Effect::EarthRite { .. }
            | Effect::ConsumeSigil { .. }
            | Effect::PayPp { .. }
            | Effect::RecoverSep(..)
            | Effect::RecoverEp(..) => self.effect_costs(db, effect, ctx),
            Effect::GrantFaith(..)
            | Effect::AddCombo(..)
            | Effect::AddCountdown(..)
            | Effect::AddCountdownTo(..)
            | Effect::AddAllCrestCountdown(..)
            | Effect::GainCrest { .. }
            | Effect::AddCrestCountdown(..)
            | Effect::SplitFaith
            | Effect::AddCemetery(..)
            | Effect::DestroyOwnCrest(..)
            | Effect::Spellboost(..)
            | Effect::RaiseX(..) => self.effect_counters(db, effect, ctx),
        }
    }
}

/// トリガー `own` の能力が、`trigger` の働かせ方で働くか。
/// 【進化時】はどちらの進化でも働き、【超進化時】は超進化だけで働く。
fn activates(own: Trigger, trigger: Trigger, super_evolving: bool) -> bool {
    own == trigger
        || (trigger == Trigger::Evolve && own == Trigger::SuperEvolve && super_evolving)
        || matches!((own, trigger), (Trigger::Engage(_), Trigger::Engage(_)))
}
