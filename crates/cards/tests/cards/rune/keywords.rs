//! キーワード：付与・喪失・印刷されたキーワード。

use super::*;
use crate::common;
use cardsim_core::Target;

// スタッツ・クラス・タイプはカードIDテーブルから、能力も印刷された性質もスクリプトが持つ。
// (card:10631110) は能力が無いので `r.card` に【突進】だけを書く。
#[test]
fn celestial_hand_has_no_scripted_effect() {
    let db = common::card_db();
    let def = db.get(CardId::new(CELESTIAL_HAND));
    assert!(def.abilities.is_empty(), "no scripted abilities");
    assert!(
        def.keywords.contains(Keywords::RUSH),
        "the script writes the printed rush"
    );
}

/// 《文面:10134110》
/// 選んだ式神が【疾走】を持つ。
#[test]
fn quon_super_evolve_grants_storm_to_a_shikigami() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![QUON], 7, 10));
    step(&mut g, &db, Action::Play { hand: 0 }); // 【エンハンス_10】には届かないので【ファンファーレ】だけが働く
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    step(&mut g, &db, Action::Choose(Pick::Ally(1)));
    assert!(
        g.player(Seat::First).board[1]
            .keywords
            .contains(Keywords::STORM),
        "the chosen shikigami has storm"
    );
}

// (card:10433110)：ファンファーレで能力を失わせて3ダメージ、超進化でクレストを得る。
#[test]
fn elmott_silences_and_damages_and_grants_the_crest() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![ELMOTT], 3, 7));
    let opp = common::player_mut(&mut g, Seat::Second);
    let mut target = unit(501, QUICKBLADER, 2, 5, Keywords::NONE, 0);
    target.keyword_parts = cardsim_core::Timed::settled(Keywords::BANE | Keywords::WARD);
    target.refresh_keywords();
    opp.board.push(target);

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));

    let opp = g.player(Seat::Second);
    assert_eq!(opp.board[0].life, 2);
    assert_eq!(
        opp.board[0].keywords,
        Keywords::NONE,
        "the abilities are gone"
    );

    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(ELMOTT_CREST));
}

// 《文面:90034350》
// 自分のフォロワー1枚に2回攻撃を許す。
#[test]
fn great_return_grants_double_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![GREAT_RETURN], 1, 7));
    common::player_mut(&mut g, Seat::First).board =
        vec![unit(501, QUICKBLADER, 1, 1, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Ally(0)));

    let me = g.player(Seat::First);
    assert!(me.board[0].keywords.contains(Keywords::DOUBLE_ATTACK));
}

/// (card:90034350) で超進化後の(card:10654110) を選んでも、3回攻撃できる《カードQ&A:90034350》。
#[test]
fn great_return_keeps_a_super_evolved_armes_at_three_attacks() {
    let db = common::card_db();
    let armes = 10654110;
    let mut g = setup(&db, &Setup::evolve(vec![GREAT_RETURN], 1, 7));
    let mut unit = unit_from_db(&db, 501, armes);
    unit.evolution = cardsim_core::Evolution::SuperEvolved;
    unit.atk_parts.add(3);
    unit.refresh_atk();
    unit.life += 3;
    unit.max_life += 3;
    unit.add_keywords(Keywords::TRIPLE_ATTACK);
    common::player_mut(&mut g, Seat::First).board = vec![unit];
    common::player_mut(&mut g, Seat::Second).life = 100;

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Ally(0)));
    let armes = &g.player(Seat::First).board[0];
    assert!(
        armes.keywords.contains(Keywords::DOUBLE_ATTACK),
        "the spell grants two attacks on top of three"
    );

    for _ in 0..3 {
        step(
            &mut g,
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        );
    }
    let opp = g.player(Seat::Second);
    assert_eq!(opp.life, 61, "three attacks of 13");
    assert!(g.player(Seat::First).board[0].out_of_attacks());
    assert!(
        !g.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. })),
        "three attacks, not four"
    );
}

// 《文面:11132310》
#[test]
fn marine_walk_lets_the_chosen_follower_ignore_ward() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![11132310], 3));
    common::player_mut(&mut g, Seat::First).board = vec![
        unit(700, QUICKBLADER, 1, 1, Keywords::NONE, 0),
        unit(701, QUICKBLADER, 1, 1, Keywords::NONE, 0),
    ];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(950, QUICKBLADER, 1, 1, Keywords::WARD, 0)];
    let at_leader = |attacker| Action::Attack {
        attacker,
        target: Target::Leader,
    };
    assert!(!g.legal_actions(&db).contains(&at_leader(0)));
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Ally(0)));
    let legal = g.legal_actions(&db);
    assert!(legal.contains(&at_leader(0)));
    assert!(!legal.contains(&at_leader(1)));
}
