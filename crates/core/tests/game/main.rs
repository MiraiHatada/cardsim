//! core のテスト。ルールと仕組みの話題ごとのモジュールと、各モジュールが使うテストのカードの組（`cards`）。

#![expect(
    clippy::disallowed_methods,
    reason = "tests read the cards of boards they build with contents"
)]

mod cards;
mod common;

mod ability;
mod action_index;
mod amulet;
mod card_id;
mod cemetery;
mod choose;
mod combat;
mod cond;
mod copy;
mod cost;
mod counting;
mod crest;
mod damage;
mod dealer;
mod deciding_seat;
mod deck;
mod draw;
mod enactment;
mod engine;
mod enter;
mod evolve;
mod extra_pp;
mod faith;
mod fusion;
mod grant;
mod hidden_info;
mod in_hand;
mod instance_ids;
mod keyword_list;
mod keywords;
mod leave;
mod legal;
mod mode;
mod moments;
mod movement;
pub mod observer;
mod occurrence;
mod play;
mod play_condition;
mod random;
mod referent;
mod renew_random;
mod reserve_state;
mod resolve;
mod sequential;
mod sigils;
mod sizes;
mod spellboost;
mod stat_change;
mod state_hash;
mod stats;
mod targets;
mod trace;
mod transform;
mod turn;
mod values;
mod watch_parts;
mod zones;
