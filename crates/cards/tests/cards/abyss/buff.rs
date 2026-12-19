//! 能力による攻撃力・体力の上昇。

use super::*;
use crate::common;
use cardsim_core::effect::{EvolveKind, Target as EffectTarget};
use cardsim_core::{Ability, Action, CardId, ChoiceFilter, Effect, Pick, Seat, Trigger};

/// 《文面:10252110》
/// 《カードQ&A:10252110》の値を期待値にする。
/// (card:10252110) は6、(card:10104110) は9、(card:10002110) は8。
/// 超進化のたびに、超進化したフォロワーと自身の攻撃力が+2される。
#[test]
fn piyura_buffs_each_super_evolved_follower_and_itself() {
    // (card:10104110) の【超進化時】はニュートラルのテストが持つ。
    // このテストではこのカードの働きだけを確かめるので、スクリプトの有無に左右されないよう、《カードQ&A:10252110》の場面に要る能力をテストの中で組み立てる。
    // カードIDテーブルのステータスはそのまま使う。
    let mut db = common::card_db();
    let mut olivie = db.get(CardId::new(OLIVIE)).clone();
    olivie.abilities = vec![
        Ability::new(
            Trigger::SuperEvolve,
            Effect::EvolveTargets(EffectTarget::Chosen(0), EvolveKind::SuperEvolve),
        )
        .choose(ChoiceFilter::OtherAllyUnevolvedFollower, 1),
    ];
    db.insert(olivie);

    let mut g = setup(&db, &[], 10);
    common::player_mut(&mut g, Seat::First).board = vec![
        unit(600, PIYURA, 2, 4),
        unit(601, OLIVIE, 4, 4),
        unit(602, ANRIETTE, 3, 3),
    ];
    g.step(&db, Action::SuperEvolve { unit: 1 }).unwrap();
    // 【超進化時】では、進化前の他のフォロワーから(card:10002110) を選ぶ。
    g.step(&db, Action::Choose(Pick::Ally(2))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board[0].atk, 6, "the first follower: 2 + 2 + 2");
    assert_eq!(me.board[1].atk, 9, "the evolved follower: 4 + 3 + 2");
    assert_eq!(me.board[2].atk, 8, "the chosen follower: 3 + 3 + 2");
}

/// 《文面:10252110》
/// 自身が超進化したときは働かない。超進化の+3/+3だけが入る [rule:evolve.ally-other-super-evolved]。
#[test]
fn piyura_does_not_react_to_its_own_super_evolution() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 10);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, PIYURA, 2, 4)];
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let u = &g.player(Seat::First).board[0];
    assert_eq!(
        (u.atk, u.life),
        (5, 7),
        "no +2/+0 from its own super evolution"
    );
}

// 自分の死者フォロワーが場に出るたび【疾走】を与える能力は、ファンファーレで出る死者タイプのトークン自身にも働く [rule:undead.born-with-type]。
#[test]
fn tamer_skeleton_gives_storm_to_the_undead_tokens_it_summons() {
    let db = common::card_db();
    let mut g = setup(&db, &[TAMER_SKELETON], 7);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    let tokens: Vec<_> = me
        .board
        .iter()
        .filter(|u| u.card != CardId::new(TAMER_SKELETON))
        .collect();
    assert_eq!(tokens.len(), 2);
    assert!(
        tokens
            .iter()
            .any(|u| u.card == CardId::new(PUTRID_ZOMBIE) && u.keywords.contains(Keywords::STORM)),
        "the rotting zombie has storm"
    );
    assert!(
        tokens
            .iter()
            .any(|u| u.card == CardId::new(SKELETON) && u.keywords.contains(Keywords::STORM)),
        "the skeleton has storm"
    );
}

/// 実機：(card:10753110) の【超進化時】で(card:10252110) を破壊する。
/// 破壊されたフォロワーの能力は働かず、+2/+0は付かない [rule:resolve.left-field] [rule:resolve.queue-order]。
#[test]
fn tamer_skeleton_destroys_piyura_before_its_super_evolution_trigger_resolves() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 10);
    common::player_mut(&mut g, Seat::First).board = vec![
        card_on_board(&db, 600, TAMER_SKELETON),
        card_on_board(&db, 601, PIYURA),
    ];
    g.step(&db, Action::SuperEvolve { unit: 0 })
        .expect("tamer skeleton super evolves");
    g.step(&db, Action::Choose(Pick::Ally(1)))
        .expect("choose piyura to destroy");
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1, "piyura is destroyed");
    let tamer = &me.board[0];
    assert_eq!(tamer.card, CardId::new(TAMER_SKELETON));
    assert_eq!(
        (tamer.atk, tamer.life),
        (6, 7),
        "only the super evolution's +3/+3, not piyura's +2/+0"
    );
}
