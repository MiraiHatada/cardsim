//! スクリプトが書き込むキーワードと、その働き。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10021110)：1コスト1/1、【疾走】。
#[test]
fn quickblader_attacks_on_the_turn_it_is_played() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 1;
    p1.max_pp = 1;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, QUICKBLADER));

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    // 【疾走】を持つので、プレイしたターンに相手のリーダーを攻撃できる。
    let opp_life_before = game.player(Seat::Second).life;
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Leader,
        },
    )
    .unwrap();
    assert_eq!(game.player(Seat::Second).life, opp_life_before - 1);
}

#[test]
fn geno_prints_double_attack_and_gearda_does_not() {
    let db = card_db();
    assert!(
        db.get(CardId::new(GENO))
            .keywords
            .contains(Keywords::DOUBLE_ATTACK)
    );
    // (card:10843110) は付与するだけで、印刷されたキーワードではない。
    assert!(
        !db.get(CardId::new(GEARDA))
            .keywords
            .contains(Keywords::DOUBLE_ATTACK)
    );
}

#[test]
fn immovable_officer_prints_cannot_attack_and_the_granters_do_not() {
    let db = card_db();
    assert!(
        db.get(CardId::new(IMMOVABLE_OFFICER))
            .keywords
            .contains(Keywords::CANNOT_ATTACK)
    );
    // 付与する側のカードは付与する「攻撃できない」を印刷されたキーワードとして持たない。
    for id in [SHIRLEY, LOVEMAX_BOMBER, YURIUS] {
        assert!(
            !db.get(CardId::new(id))
                .keywords
                .contains(Keywords::CANNOT_ATTACK),
            "card {id} should not have static CANNOT_ATTACK"
        );
    }
}
