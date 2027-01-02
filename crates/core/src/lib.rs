//! Shadowverse: Worlds Beyond のシミュレーターの純粋なゲームロジック。
//!
//! 不変条件はこの crate の `README.md` が持つ。
//!
//! 守り方：`#![no_std]` で標準ライブラリのI/Oと時刻を使えなくし、乱数は種つきの [`Rng`] を [`Game`] が持つ。
//! カードの定義は [`CardDb`] からの借用参照で受け、[`Game`] の本体に入れないことで `Clone` を安く保つ。

#![no_std]

extern crate alloc;

pub mod action;
pub mod card;
pub mod deck;
pub mod effect;
pub mod enact;
pub mod hash;
mod hidden;
pub mod moments;
mod occurrence;
mod random;
mod reserve;
mod resolve;
pub mod rng;
mod rules;
pub mod state;
mod tally;
mod timed;
pub mod trace;
mod unordered;
mod up_to_ids;

pub use action::{ACTION_SPACE, Action, ActionError, StepError, Target};
pub use card::{
    CardCode, CardDb, CardDef, CardForm, CardId, CardKind, CardSet, CardSetSlot, Class, Keywords,
    PrintedKind, Rarity, SigilKind, Tribes,
};
pub use deck::Deck;
pub use effect::{
    Ability, AbilityHome, AbilityRead, Actor, AllyFilter, AtTrigger, AttackTargetKind, CardFilter,
    ChoiceFilter, ChoiceSpec, Cond, CostChange, Effect, EvolutionKind, EvolutionMethod, EvolveKind,
    FusionFilter, Gift, GiftItem, GrantReceiver, GrantShape, NotAFieldMark, OptionReveal,
    PlayFacts, Rewrite, Stacking, SubjectFilter, SubjectKind, Trigger, TurnSide, Until, Value,
    Watch, Zone,
};
pub use enact::{Enactment, Ledger, LedgerUnit, PendingDraft};
pub use hidden::{HiddenGame, HiddenSide, HideError};
pub use moments::{
    AttackTarget, FollowerStats, KeywordChange, LeaderMarkChange, Moment, Notice, Stage, StageKind,
    StatsChange, ViewEvent,
};
pub use random::{Dealer, Question, RandomValue, Unanswered, Values, ValuesFailure};
pub use resolve::OptionProgress;
pub use rng::Rng;
pub use rules::{EVOLVE_TURN, SUPER_EVOLVE_TURN};
pub use state::{
    Activation, BoardLoss, Crest, DeckBottom, DuplicateInstanceId, Evolution, Faith, Gained, Game,
    GameParts, HandOrigin, Held, InstanceId, LeaderArea, LeaderMarks, MutationResult, Outcome,
    Pending, Phase, Pick, PickClose, Player, ReserveCard, ReserveMutation, ReserveState,
    ReserveZone, Seat, SetupError, Slot, Unit, Unseen,
};
pub use tally::Tally;
pub use timed::{Timed, TimedValue};
pub use trace::{
    DrawFilter, DrawMethod, EnterSource, EntryView, Event, GroupRef, HandPublic, Latent, LeaveTo,
    Narrow, Picker, PublicPlay, RandomClass, SeatSet, Selector, Trace,
};
pub use unordered::{UnordMap, UnordSet};
