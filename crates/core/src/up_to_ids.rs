//! 探索用のハッシュ。個体の番号（[`InstanceId`]）を付け替えるだけで一致する盤面を同じ局面として扱う。
//!
//! 番号は、盤面をたどって最初に現れた順の連番に読み替える。たどる順は欄と並びの順で決まり、番号の値を参照しない。
//! 持ち主だけが知る変身に割り当てた番号は席ごとに区別し、予約値もそれぞれ区別する。
//! 山札は順の無い集まりなので最後にたどり、ほかの欄から指されている札にだけ読み替えた番号を付ける。
//!
//! 欄を足したときの番号の見落としがコンパイルで止まるように、状態の型は `..` を使わずに分解し、欄を [`HashUpToIds`] に通す。
//! `by_hash!` に渡した型に番号の欄を足すと、その欄だけ番号を読み替えずにハッシュするため、ほかの欄との参照関係を判別できなくなる。
//! `by_hash!` には番号を持たない型（プリミティブ、ビット集合、カードの定義に属する型など）だけを渡す。

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::hash::{Hash, Hasher};

use crate::card::{CardId, CardKind, Keywords, Tribes};
use crate::deck::Deck;
use crate::effect::{ChoiceFilter, EvolutionKind, EvolutionMethod, PlayFacts, Rewrite};
use crate::enact::{Enactment, Ledger, LedgerUnit, PendingDraft};
use crate::hash::Fnv1a64;
use crate::moments::AttackTarget;
use crate::state::{
    Activation, BoardLoss, Crest, DeckBottom, DirectSummonKind, Evolution, Faith, Gained, Game,
    GoneForm, GoneUnit, HandGroup, HandOrigin, Held, InstanceId, LeaderArea, LeaderMarks, Outcome,
    Pending, Phase, PickClose, Player, QueueEntry, QueueItem, Queued, ReserveState, Seat, Slot,
    Unit,
};
use crate::tally::Tally;
use crate::timed::Timed;
use crate::trace::{EntryView, GroupRef, PublicPlay};

/// 番号を読み替えながらハッシュする状態。
pub(crate) struct IdHasher {
    pub(crate) hasher: Fnv1a64,
    /// 現れた番号。`i` 番目の番号は `i` に読み替える。
    seen: Vec<InstanceId>,
}

impl IdHasher {
    fn new() -> Self {
        Self {
            hasher: Fnv1a64::default(),
            // 手札・場・クレストと参照先を合わせた数の目安。
            seen: Vec::with_capacity(48),
        }
    }

    fn position(&self, id: InstanceId) -> Option<usize> {
        self.seen.iter().position(|&seen| seen == id)
    }

    /// `id` の種類。予約の値は個体を指さないので、番号を持たない。
    fn write_class(&mut self, id: InstanceId) -> bool {
        let (class, numbered): (u8, bool) = match (id, id.hidden_owner()) {
            (InstanceId::NONE, _) => (0, false),
            (InstanceId::HAND_COPY, _) => (1, false),
            (_, None) => (2, true),
            (_, Some(Seat::First)) => (3, true),
            (_, Some(Seat::Second)) => (4, true),
        };
        self.hasher.write_u8(class);
        numbered
    }

    /// 欄が持つ番号。初めて現れた番号には次の連番を振る。
    fn id(&mut self, id: InstanceId) {
        if !self.write_class(id) {
            return;
        }
        let number = self.position(id).unwrap_or_else(|| {
            self.seen.push(id);
            self.seen.len() - 1
        });
        self.hasher.write_usize(number);
    }

    /// 山札の札の番号。ほかの欄が指していれば読み替えた番号を付け、指していなければ番号を残さない。
    pub(crate) fn deck_id(&mut self, id: InstanceId) {
        if !self.write_class(id) {
            return;
        }
        self.position(id).hash(&mut self.hasher);
    }
}

/// 番号を読み替えてハッシュする値。
pub(crate) trait HashUpToIds {
    fn hash_up_to_ids(&self, h: &mut IdHasher);
}

impl HashUpToIds for InstanceId {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        h.id(*self);
    }
}

macro_rules! by_hash {
    ($($ty:ty),* $(,)?) => {
        $(impl HashUpToIds for $ty {
            fn hash_up_to_ids(&self, h: &mut IdHasher) {
                self.hash(&mut h.hasher);
            }
        })*
    };
}

by_hash!(
    bool,
    u8,
    u16,
    u32,
    usize,
    i8,
    i16,
    i32,
    CardId,
    Keywords,
    Tribes,
    ChoiceFilter,
    Rewrite,
    Held,
    LeaderMarks,
    Timed<i32>,
    Timed<Keywords>,
    Timed<LeaderMarks>,
);

// データを持たない enum。いずれかのバリアントにフィールドを足すと `as` でコンパイルエラーになる。
macro_rules! by_tag {
    ($($ty:ty),* $(,)?) => {
        $(impl HashUpToIds for $ty {
            fn hash_up_to_ids(&self, h: &mut IdHasher) {
                h.hasher.write_u8(*self as u8);
            }
        })*
    };
}

by_tag!(
    BoardLoss,
    CardKind,
    DeckBottom,
    DirectSummonKind,
    Evolution,
    EvolutionKind,
    EvolutionMethod,
    PickClose,
    Seat,
);

impl HashUpToIds for Phase {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        core::mem::discriminant(self).hash(&mut h.hasher);
        match self {
            Phase::Mulligan(seat) | Phase::Main(seat) | Phase::Choosing(seat) => {
                seat.hash_up_to_ids(h);
            }
            Phase::Over(Outcome::Win(seat)) => seat.hash_up_to_ids(h),
            Phase::Over(Outcome::Draw) => {}
        }
    }
}

impl HashUpToIds for PlayFacts {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let PlayFacts {
            card,
            enhanced,
            loot,
            cost_changed_follower,
            same_cost_on_board,
            keywords,
        } = self;
        card.hash_up_to_ids(h);
        enhanced.hash_up_to_ids(h);
        loot.hash_up_to_ids(h);
        cost_changed_follower.hash_up_to_ids(h);
        same_cost_on_board.hash_up_to_ids(h);
        keywords.hash_up_to_ids(h);
    }
}

impl HashUpToIds for GroupRef {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let GroupRef { index, owner } = self;
        index.hash_up_to_ids(h);
        owner.hash_up_to_ids(h);
    }
}

impl<T: HashUpToIds> HashUpToIds for Option<T> {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        match self {
            None => h.hasher.write_u8(0),
            Some(value) => {
                h.hasher.write_u8(1);
                value.hash_up_to_ids(h);
            }
        }
    }
}

impl<T: HashUpToIds + ?Sized> HashUpToIds for Box<T> {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        (**self).hash_up_to_ids(h);
    }
}

impl<T: HashUpToIds> HashUpToIds for Vec<T> {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        h.hasher.write_usize(self.len());
        for value in self {
            value.hash_up_to_ids(h);
        }
    }
}

impl<T: HashUpToIds> HashUpToIds for VecDeque<T> {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        h.hasher.write_usize(self.len());
        for value in self {
            value.hash_up_to_ids(h);
        }
    }
}

impl<A: HashUpToIds, B: HashUpToIds> HashUpToIds for (A, B) {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        self.0.hash_up_to_ids(h);
        self.1.hash_up_to_ids(h);
    }
}

impl HashUpToIds for Unit {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let Unit {
            id,
            card,
            kind,
            atk,
            life,
            max_life,
            keywords,
            atk_parts,
            keyword_parts,
            evolution,
            entered_turn,
            attacks,
            destroyed,
            countdown,
            sigils,
            fused_kinds,
            engage_used,
            once_used,
            seq_step,
            options_used,
            granted,
            held,
            hand_granted,
            board_loss,
            copy_source,
            fused_public,
            tribes,
        } = self;
        id.hash_up_to_ids(h);
        card.hash_up_to_ids(h);
        kind.hash_up_to_ids(h);
        atk.hash_up_to_ids(h);
        life.hash_up_to_ids(h);
        max_life.hash_up_to_ids(h);
        keywords.hash_up_to_ids(h);
        atk_parts.hash_up_to_ids(h);
        keyword_parts.hash_up_to_ids(h);
        evolution.hash_up_to_ids(h);
        entered_turn.hash_up_to_ids(h);
        attacks.hash_up_to_ids(h);
        destroyed.hash_up_to_ids(h);
        countdown.hash_up_to_ids(h);
        sigils.hash_up_to_ids(h);
        fused_kinds.hash_up_to_ids(h);
        engage_used.hash_up_to_ids(h);
        once_used.hash_up_to_ids(h);
        seq_step.hash_up_to_ids(h);
        options_used.hash_up_to_ids(h);
        granted.hash_up_to_ids(h);
        held.hash_up_to_ids(h);
        hand_granted.hash_up_to_ids(h);
        board_loss.hash_up_to_ids(h);
        copy_source.hash_up_to_ids(h);
        fused_public.hash_up_to_ids(h);
        tribes.hash_up_to_ids(h);
    }
}

impl HashUpToIds for ReserveState {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let ReserveState {
            atk_mod,
            life_mod,
            deck_atk_mod,
            deck_life_mod,
            cost,
            deck_halvings,
            deck_cost_add,
            held,
            evolutions_seen,
            spellboosts,
            x_raised,
            fused,
            granted,
            keywords,
            fused_turn,
        } = self;
        atk_mod.hash_up_to_ids(h);
        life_mod.hash_up_to_ids(h);
        deck_atk_mod.hash_up_to_ids(h);
        deck_life_mod.hash_up_to_ids(h);
        cost.hash_up_to_ids(h);
        deck_halvings.hash_up_to_ids(h);
        deck_cost_add.hash_up_to_ids(h);
        held.hash_up_to_ids(h);
        evolutions_seen.hash_up_to_ids(h);
        spellboosts.hash_up_to_ids(h);
        x_raised.hash_up_to_ids(h);
        fused.hash_up_to_ids(h);
        granted.hash_up_to_ids(h);
        keywords.hash_up_to_ids(h);
        fused_turn.hash_up_to_ids(h);
    }
}

impl HashUpToIds for Gained {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        core::mem::discriminant(self).hash(&mut h.hasher);
        match self {
            Gained::Text(card, ability) => {
                card.hash_up_to_ids(h);
                ability.hash_up_to_ids(h);
            }
            Gained::Rewrite(rewrite) => rewrite.hash_up_to_ids(h),
        }
    }
}

impl HashUpToIds for Faith {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let Faith {
            source,
            value,
            granted,
        } = self;
        source.hash_up_to_ids(h);
        value.hash_up_to_ids(h);
        granted.hash_up_to_ids(h);
    }
}

impl HashUpToIds for Crest {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let Crest {
            id,
            card,
            countdown,
            once_used,
            options_used,
            seq_step,
        } = self;
        id.hash_up_to_ids(h);
        card.hash_up_to_ids(h);
        countdown.hash_up_to_ids(h);
        once_used.hash_up_to_ids(h);
        options_used.hash_up_to_ids(h);
        seq_step.hash_up_to_ids(h);
    }
}

impl HashUpToIds for LeaderArea {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let LeaderArea { faiths, crests } = self;
        faiths.hash_up_to_ids(h);
        crests.hash_up_to_ids(h);
    }
}

impl HashUpToIds for Tally {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let Tally {
            followers_entered,
            entered_by_card,
            artifacts_entered,
            battle_evolves,
            played_original_costs,
            destroyed_followers,
            destroyed_followers_this_turn,
            destroyed_amulets,
            follower_attacked_this_turn,
            attacked_leader_this_turn,
            attacked_leader_last_turn,
            leader_damaged_this_turn,
            engaged_amulets_this_turn,
        } = self;
        followers_entered.hash_up_to_ids(h);
        entered_by_card.hash_up_to_ids(h);
        artifacts_entered.hash_up_to_ids(h);
        battle_evolves.hash_up_to_ids(h);
        played_original_costs.hash_up_to_ids(h);
        destroyed_followers.hash_up_to_ids(h);
        destroyed_followers_this_turn.hash_up_to_ids(h);
        destroyed_amulets.hash_up_to_ids(h);
        follower_attacked_this_turn.hash_up_to_ids(h);
        attacked_leader_this_turn.hash_up_to_ids(h);
        attacked_leader_last_turn.hash_up_to_ids(h);
        leader_damaged_this_turn.hash_up_to_ids(h);
        engaged_amulets_this_turn.hash_up_to_ids(h);
    }
}

/// 山札を除くプレイヤーの欄をハッシュする。山札は番号の参照がすべて現れた後にたどるので、呼ぶ側に返す。
fn hash_player<'a>(player: &'a Player, h: &mut IdHasher) -> &'a Deck {
    let Player {
        life,
        max_life,
        max_pp,
        pp,
        ep,
        sep,
        deck,
        deck_cost_halvings,
        hand,
        board,
        leader_area,
        cemetery,
        cards_sent_to_cemetery,
        banished,
        turns_taken,
        extra_pp,
        extra_pp_armed,
        evolved_this_turn,
        tally,
        leader_marks,
        leader_damage_taken_bonus,
        deck_bottom,
        combo,
        cards_created,
    } = player;
    life.hash_up_to_ids(h);
    max_life.hash_up_to_ids(h);
    max_pp.hash_up_to_ids(h);
    pp.hash_up_to_ids(h);
    ep.hash_up_to_ids(h);
    sep.hash_up_to_ids(h);
    deck_cost_halvings.hash_up_to_ids(h);
    hand.hash_up_to_ids(h);
    board.hash_up_to_ids(h);
    leader_area.hash_up_to_ids(h);
    cemetery.hash_up_to_ids(h);
    cards_sent_to_cemetery.hash_up_to_ids(h);
    banished.hash_up_to_ids(h);
    turns_taken.hash_up_to_ids(h);
    extra_pp.hash_up_to_ids(h);
    extra_pp_armed.hash_up_to_ids(h);
    evolved_this_turn.hash_up_to_ids(h);
    tally.hash_up_to_ids(h);
    leader_marks.hash_up_to_ids(h);
    leader_damage_taken_bonus.hash_up_to_ids(h);
    deck_bottom.hash_up_to_ids(h);
    combo.hash_up_to_ids(h);
    cards_created.hash_up_to_ids(h);
    deck
}

impl HashUpToIds for Activation {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        core::mem::discriminant(self).hash(&mut h.hasher);
        match self {
            Activation::Play {
                card,
                enhance,
                played_as,
            } => {
                card.hash_up_to_ids(h);
                enhance.hash_up_to_ids(h);
                played_as.hash_up_to_ids(h);
            }
            Activation::Evolve { unit, super_evolve } => {
                unit.hash_up_to_ids(h);
                super_evolve.hash_up_to_ids(h);
            }
            Activation::Engage { unit } => unit.hash_up_to_ids(h),
            Activation::Fuse { card } => card.hash_up_to_ids(h),
        }
    }
}

impl HashUpToIds for Slot {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let Slot {
            ability,
            filter,
            count,
            picked,
            picked_leader,
            modes,
        } = self;
        ability.hash_up_to_ids(h);
        filter.hash_up_to_ids(h);
        count.hash_up_to_ids(h);
        picked.hash_up_to_ids(h);
        picked_leader.hash_up_to_ids(h);
        modes.hash_up_to_ids(h);
    }
}

impl HashUpToIds for AttackTarget {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        core::mem::discriminant(self).hash(&mut h.hasher);
        match self {
            AttackTarget::Leader => {}
            AttackTarget::Unit(unit) => unit.hash_up_to_ids(h),
        }
    }
}

impl HashUpToIds for LedgerUnit {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let LedgerUnit {
            id,
            evolution,
            atk,
            life,
            max_life,
            engage_used,
        } = self;
        id.hash_up_to_ids(h);
        evolution.hash_up_to_ids(h);
        atk.hash_up_to_ids(h);
        life.hash_up_to_ids(h);
        max_life.hash_up_to_ids(h);
        engage_used.hash_up_to_ids(h);
    }
}

impl HashUpToIds for Ledger {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let Ledger {
            seat,
            pp,
            extra_pp,
            extra_pp_armed,
            combo,
            ep,
            sep,
            evolved_this_turn,
            hand_len,
            unit,
        } = self;
        seat.hash_up_to_ids(h);
        pp.hash_up_to_ids(h);
        extra_pp.hash_up_to_ids(h);
        extra_pp_armed.hash_up_to_ids(h);
        combo.hash_up_to_ids(h);
        ep.hash_up_to_ids(h);
        sep.hash_up_to_ids(h);
        evolved_this_turn.hash_up_to_ids(h);
        hand_len.hash_up_to_ids(h);
        unit.hash_up_to_ids(h);
    }
}

impl HashUpToIds for EntryView {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let EntryView {
            atk,
            life,
            keywords,
            granted,
        } = self;
        atk.hash_up_to_ids(h);
        life.hash_up_to_ids(h);
        keywords.hash_up_to_ids(h);
        granted.hash_up_to_ids(h);
    }
}

impl HashUpToIds for PublicPlay {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let PublicPlay {
            paid,
            enhance,
            played_as,
            entry,
        } = self;
        paid.hash_up_to_ids(h);
        enhance.hash_up_to_ids(h);
        played_as.hash_up_to_ids(h);
        entry.hash_up_to_ids(h);
    }
}

impl HashUpToIds for Enactment {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        core::mem::discriminant(self).hash(&mut h.hasher);
        match self {
            Enactment::Play {
                before,
                seat,
                id,
                card,
                played,
                original_cost,
            } => {
                before.hash_up_to_ids(h);
                seat.hash_up_to_ids(h);
                id.hash_up_to_ids(h);
                card.hash_up_to_ids(h);
                played.hash_up_to_ids(h);
                original_cost.hash_up_to_ids(h);
            }
            Enactment::Evolve {
                before,
                seat,
                unit,
                super_evolve,
                manual,
            } => {
                before.hash_up_to_ids(h);
                seat.hash_up_to_ids(h);
                unit.hash_up_to_ids(h);
                super_evolve.hash_up_to_ids(h);
                manual.hash_up_to_ids(h);
            }
            Enactment::Engage {
                before,
                seat,
                unit,
                card,
                tribes,
            } => {
                before.hash_up_to_ids(h);
                seat.hash_up_to_ids(h);
                unit.hash_up_to_ids(h);
                card.hash_up_to_ids(h);
                tribes.hash_up_to_ids(h);
            }
            Enactment::Fuse {
                before,
                seat,
                target,
                materials,
            } => {
                before.hash_up_to_ids(h);
                seat.hash_up_to_ids(h);
                target.hash_up_to_ids(h);
                materials.hash_up_to_ids(h);
            }
            Enactment::Attack {
                before,
                seat,
                attacker,
                target,
                ambushed,
            } => {
                before.hash_up_to_ids(h);
                seat.hash_up_to_ids(h);
                attacker.hash_up_to_ids(h);
                target.hash_up_to_ids(h);
                ambushed.hash_up_to_ids(h);
            }
            Enactment::ArmExtraPp { before, seat } | Enactment::EndTurn { before, seat } => {
                before.hash_up_to_ids(h);
                seat.hash_up_to_ids(h);
            }
        }
    }
}

impl HashUpToIds for Pending {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let Pending {
            activation,
            slots,
            draft,
        } = self;
        // `picks` と `closes` は確定の瞬間に書く記録で、盤面の状態ではない（等値比較とハッシュにも入らない）。
        let PendingDraft {
            enactment,
            picks: _,
            closes: _,
        } = &**draft;
        activation.hash_up_to_ids(h);
        slots.hash_up_to_ids(h);
        enactment.hash_up_to_ids(h);
    }
}

impl HashUpToIds for GoneForm {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let GoneForm {
            card,
            evolution,
            seat,
        } = self;
        card.hash_up_to_ids(h);
        evolution.hash_up_to_ids(h);
        seat.hash_up_to_ids(h);
    }
}

impl HashUpToIds for GoneUnit {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let GoneUnit { form, unit } = self;
        form.hash_up_to_ids(h);
        unit.hash_up_to_ids(h);
    }
}

impl HashUpToIds for Queued {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let Queued {
            controller,
            source,
            card,
            ability,
            super_evolving,
            subject,
            cost,
            gone,
        } = self;
        controller.hash_up_to_ids(h);
        source.hash_up_to_ids(h);
        card.hash_up_to_ids(h);
        ability.hash_up_to_ids(h);
        super_evolving.hash_up_to_ids(h);
        subject.hash_up_to_ids(h);
        cost.hash_up_to_ids(h);
        gone.hash_up_to_ids(h);
    }
}

impl HashUpToIds for QueueEntry {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let QueueEntry {
            q,
            on_field,
            settled,
            hand,
            in_hand,
        } = self;
        q.hash_up_to_ids(h);
        on_field.hash_up_to_ids(h);
        settled.hash_up_to_ids(h);
        hand.hash_up_to_ids(h);
        in_hand.hash_up_to_ids(h);
    }
}

impl HashUpToIds for HandOrigin {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        core::mem::discriminant(self).hash(&mut h.hasher);
        match self {
            HandOrigin::AllyAmuletEngaged { card, tribes } => {
                card.hash_up_to_ids(h);
                tribes.hash_up_to_ids(h);
            }
            HandOrigin::AllyEvolved {
                kind,
                method,
                card,
                tribes,
                keywords,
            }
            | HandOrigin::EnemySuperEvolved {
                kind,
                method,
                card,
                tribes,
                keywords,
            } => {
                kind.hash_up_to_ids(h);
                method.hash_up_to_ids(h);
                card.hash_up_to_ids(h);
                tribes.hash_up_to_ids(h);
                keywords.hash_up_to_ids(h);
            }
            HandOrigin::CardEnters {
                entered,
                tribes,
                keywords,
                super_evolved,
            } => {
                entered.hash_up_to_ids(h);
                tribes.hash_up_to_ids(h);
                keywords.hash_up_to_ids(h);
                super_evolved.hash_up_to_ids(h);
            }
            HandOrigin::AllyFollowerLeft | HandOrigin::EarthRite | HandOrigin::Spellboosted => {}
            HandOrigin::CardPlayed { played } => played.hash_up_to_ids(h),
            HandOrigin::OwnTurnEnd { settled } => {
                h.hasher.write_usize(settled.len());
                for ((id, ability), values) in settled {
                    id.hash_up_to_ids(h);
                    ability.hash_up_to_ids(h);
                    values.hash_up_to_ids(h);
                }
            }
            HandOrigin::Drawn {
                card,
                cost,
                keywords,
            } => {
                card.hash_up_to_ids(h);
                cost.hash_up_to_ids(h);
                keywords.hash_up_to_ids(h);
            }
        }
    }
}

impl HashUpToIds for HandGroup {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        let HandGroup {
            controller,
            origin,
            snapshot,
            actor,
            group,
        } = self;
        controller.hash_up_to_ids(h);
        origin.hash_up_to_ids(h);
        snapshot.hash_up_to_ids(h);
        actor.hash_up_to_ids(h);
        group.hash_up_to_ids(h);
    }
}

impl HashUpToIds for QueueItem {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        core::mem::discriminant(self).hash(&mut h.hasher);
        match self {
            QueueItem::Ability(entry) => entry.hash_up_to_ids(h),
            QueueItem::HandGroup(group) => group.hash_up_to_ids(h),
            QueueItem::DirectSummon(seat, kind) => {
                seat.hash_up_to_ids(h);
                kind.hash_up_to_ids(h);
            }
            QueueItem::TurnEndDirectSummon(seat, candidates, due) => {
                seat.hash_up_to_ids(h);
                candidates.hash_up_to_ids(h);
                due.hash_up_to_ids(h);
            }
            QueueItem::FaithGain(seat, source) => {
                seat.hash_up_to_ids(h);
                source.hash_up_to_ids(h);
            }
            QueueItem::CrestCountdown(seat, crest, card) => {
                seat.hash_up_to_ids(h);
                crest.hash_up_to_ids(h);
                card.hash_up_to_ids(h);
            }
            QueueItem::UnitCountdown(seat, unit) | QueueItem::SigilMerge(seat, unit) => {
                seat.hash_up_to_ids(h);
                unit.hash_up_to_ids(h);
            }
        }
    }
}

impl Game {
    /// 番号の違いだけを無視する盤面のハッシュ。対象の欄は [`Game::state_hash`] と同じ。
    ///
    /// 番号の1対1の付け替えだけで重なる盤面は同じ値になる。それ以外の違いがあれば、64ビットの衝突を除いて値が違う。
    /// 行動と乱数の値は個体の番号ではなく、手札や場の位置、カードID、山札の札の中身などでカードを指す。
    /// 番号だけが違う盤面には同じ行動と乱数の値を指定できる。山札の並びは区別しないので、乱数の種が同じでも引く札が同じとは限らない。
    pub fn state_hash_up_to_ids(&self) -> u64 {
        // `..` を使わずに分解し、欄が増えたらここで止める。
        let Game {
            players,
            phase,
            turn,
            pending,
            queue,
            next_id: _,
            next_hidden_id: _,
            rng: _,
            dealer: _,
            seeded: _,
            history: _,
            listeners: _,
        } = self;
        let mut h = IdHasher::new();
        phase.hash_up_to_ids(&mut h);
        turn.hash_up_to_ids(&mut h);
        let decks = players.each_ref().map(|player| hash_player(player, &mut h));
        pending.hash_up_to_ids(&mut h);
        queue.hash_up_to_ids(&mut h);
        for deck in decks {
            deck.hash_up_to_ids(&mut h);
        }
        h.hasher.finish()
    }
}
