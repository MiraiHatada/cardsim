//! 文・トリガー・条件・値を読み取る規則。
//! `RULES` の順に文の規則を試し、一致した規則だけが入力を消費する。
//!
//! 新しい規則は効果の種類のモジュールに `rule_…` として書き、そのモジュールの `mod tests` で確かめる。
//! `RULES` には末尾へ `モジュール::rule_…` を足す（規則の名前は `RULE_USES` の報告に出るので変えない）。
//! 既存の規則の間へは入れない（表の順は一致の結果を変える）。

use std::sync::atomic::{AtomicUsize, Ordering};

use super::body::Rule;
use super::cursor::Cur;

mod buff;
mod condition;
mod copy;
mod cost;
mod damage;
mod deck;
mod destroyed;
mod draw;
mod fusion;
mod grant;
mod hand;
mod pay;
mod readers;
mod replacement;
mod resource;
mod sequence;
mod summon;
mod transform;
mod trigger;
mod x;

pub(in crate::parse) use condition::{
    take_cond_header, take_cond_prefix, take_elided_cond_prefix, take_named_cond_prefix,
};
pub(in crate::parse) use fusion::take_fusion_material;
pub(in crate::parse) use pay::{PayHeader, take_pay_header};
pub(in crate::parse) use readers::np_card_filter;
pub(in crate::parse) use replacement::{Applied, is_replacement_only, try_instead};
pub(in crate::parse) use trigger::take_trigger_sentence;
pub(in crate::parse) use x::scan_x;

/// 各規則が一致した回数（`RULES` の添え字）。報告用。
pub(super) static RULE_USES: [AtomicUsize; RULES.len()] =
    [const { AtomicUsize::new(0) }; RULES.len()];

pub(super) fn record_use(index: usize) {
    if let Some(counter) = RULE_USES.get(index) {
        counter.fetch_add(1, Ordering::Relaxed);
    }
}

pub(super) fn rule_uses() -> Vec<(&'static str, usize)> {
    RULES
        .iter()
        .enumerate()
        .map(|(i, (name, _))| (*name, RULE_USES[i].load(Ordering::Relaxed)))
        .collect()
}

pub(super) fn reset_rule_uses() {
    for counter in &RULE_USES {
        counter.store(0, Ordering::Relaxed);
    }
}

/// 文を終える：「。」かテキストの終わり。
pub(super) fn fin(cur: &mut Cur<'_>) -> bool {
    if cur.eat("。") {
        return true;
    }
    if cur.rest().trim().is_empty() {
        cur.skip_ws();
        return true;
    }
    false
}

pub(super) const RULES: &[(&str, Rule)] = &[
    ("split_damage", damage::rule_split_damage),
    ("draw_for_opponent", draw::rule_draw_for_opponent),
    ("damage", damage::rule_damage),
    ("destroy", damage::rule_destroy),
    (
        "banish_cheapest_hand_card",
        damage::rule_banish_cheapest_hand_card,
    ),
    ("banish", damage::rule_banish),
    ("draw", draw::rule_draw),
    ("add_to_hand", hand::rule_add_to_hand),
    ("summon", summon::rule_summon),
    ("buff_then_grant", buff::rule_buff_then_grant),
    ("buff_leftmost", buff::rule_buff_leftmost),
    ("buff", buff::rule_buff),
    ("grant", grant::rule_grant),
    ("lose", grant::rule_lose),
    ("heal", damage::rule_heal),
    ("choose", sequence::rule_choose),
    (
        "discard_random_amulet_then",
        hand::rule_discard_random_amulet_then,
    ),
    ("discard_hand_matching", hand::rule_discard_hand_matching),
    ("discard", hand::rule_discard),
    ("return_to_hand", hand::rule_return_to_hand),
    ("hand_to_deck", deck::rule_hand_to_deck),
    ("evolve", sequence::rule_evolve),
    ("gain_crest", resource::rule_gain_crest),
    ("modify_cost", cost::rule_modify_cost),
    ("add_countdown", resource::rule_add_countdown),
    ("add_combo", resource::rule_add_combo),
    ("recover_pp", resource::rule_recover_pp),
    ("raise_max_pp", resource::rule_raise_max_pp),
    ("spellboost", resource::rule_spellboost),
    ("add_sigils", resource::rule_add_sigils),
    ("consume_sigil", resource::rule_consume_sigil),
    ("consume_sigil_then", resource::rule_consume_sigil_then),
    ("repeat", sequence::rule_repeat),
    ("add_to_deck", deck::rule_add_to_deck),
    ("put_from_hand", hand::rule_put_from_hand),
    ("recover_ep", resource::rule_recover_ep),
    ("below_options", sequence::rule_below_options),
    ("copy_hand_left", copy::rule_copy_hand_left),
    ("copy_enemy_hand", copy::rule_copy_enemy_hand),
    ("copy_enemy_deck", copy::rule_copy_enemy_deck),
    ("transform", transform::rule_transform),
    ("add_countdown_named", resource::rule_add_countdown_named),
    (
        "lower_enemy_leader_max_life",
        damage::rule_lower_enemy_leader_max_life,
    ),
    (
        "halve_enemy_leader_max_life",
        damage::rule_halve_enemy_leader_max_life,
    ),
    (
        "raise_enemy_leader_damage",
        damage::rule_raise_enemy_leader_damage,
    ),
    ("destroy_own_crest", damage::rule_destroy_own_crest),
    ("afterwards", sequence::rule_afterwards),
    ("define_x", x::rule_define_x),
    ("spellboost_x", resource::rule_spellboost_x),
    // 追加した順（上の規則の番号は動かさない）。
    ("add_cemetery", resource::rule_add_cemetery),
    // デッキから出す。
    ("summon_from_deck", summon::rule_summon_from_deck),
    ("copy_chosen_to_board", copy::rule_copy_chosen_to_board),
    // 戦闘で破壊された・リーダーの最大ライフ・手札のゲージ。
    (
        "destroyed_this_battle",
        destroyed::rule_destroyed_this_battle,
    ),
    ("leader_max_life", damage::rule_leader_max_life),
    ("hand_gauge", hand::rule_hand_gauge),
    // ステータスを設定する。
    ("set_stats", buff::rule_set_stats),
    // 手札のカードの攻撃力と体力を入れ替える。
    ("swap_stats", buff::rule_swap_stats),
    // コピーする。
    ("copy_this_to_board", copy::rule_copy_this_to_board),
    ("steal_copy", copy::rule_steal_copy),
    ("add_chosen_copy", copy::rule_add_chosen_copy),
    ("copy_banished_to_board", copy::rule_copy_banished_to_board),
    // 【信仰】に能力を与える。
    ("grant_faith", grant::rule_grant_faith),
    // 1文で1つの効果になる言い回し。
    (
        "transform_all_to_deck_follower",
        transform::rule_transform_all_to_deck_follower,
    ),
    ("double_stats", buff::rule_double_stats),
    ("halve_deck_costs", cost::rule_halve_deck_costs),
    ("summon_dead_card", summon::rule_summon_dead_card),
    // 【融合】したコストの表による変身。
    ("fused_cost_transform", transform::rule_fused_cost_transform),
    // 1文で1段になる言い回しの続き。
    ("draw_all_named", draw::rule_draw_all_named),
    ("draw_cost_x", draw::rule_draw_cost_x),
    ("recover_sep", resource::rule_recover_sep),
    (
        "set_enemy_leader_max_life",
        damage::rule_set_enemy_leader_max_life,
    ),
    ("dedupe_deck", deck::rule_dedupe_deck),
    ("banish_deck_costs", deck::rule_banish_deck_costs),
    (
        "banish_deck_original_cost",
        deck::rule_banish_deck_original_cost,
    ),
    ("win_on_deck_out", deck::rule_win_on_deck_out),
    ("replace_deck", deck::rule_replace_deck),
    ("discard_hand_except", hand::rule_discard_hand_except),
    (
        "transform_to_enemy_deck_copy",
        transform::rule_transform_to_enemy_deck_copy,
    ),
    ("random_keywords", grant::rule_random_keywords),
    ("activate_own_fanfare", sequence::rule_activate_own_fanfare),
    (
        "destroyed_highest_cost_to_deck",
        destroyed::rule_destroyed_highest_cost_to_deck,
    ),
    (
        "summon_destroyed_followers",
        destroyed::rule_summon_destroyed_followers,
    ),
    (
        "remove_then_add_same_name",
        hand::rule_remove_then_add_same_name,
    ),
    ("direct_summon", summon::rule_direct_summon),
    (
        "transform_hand_and_deck",
        transform::rule_transform_hand_and_deck,
    ),
    ("summon_one_of", summon::rule_summon_one_of),
    ("damage_random_pool", damage::rule_damage_random_pool),
    ("played_cost_definition", x::rule_played_cost_definition),
    // 「その中の…すべてを自分の場に出す」（「…を2回行う」の中の文）。
    ("put_drawn_on_board", summon::rule_put_drawn_on_board),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rule_has_a_use_counter() {
        assert_eq!(RULE_USES.len(), RULES.len());
    }
}
