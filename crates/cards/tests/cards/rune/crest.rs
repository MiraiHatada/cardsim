//! クレスト：クレストを得る・失う・数える効果と、クレストのトリガー。

use super::*;
use crate::common;
use cardsim_core::{Evolution, Target};

// 《文面:90031310》
// 《文面:10833112》
// クレストはマナリア・スペルにだけ働く。
#[test]
fn tico_crest_fires_only_on_manaria_spells() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![WISDOM, MANARIA_MISSILE], 10));
    push_crest(&mut g, Seat::First, TICO_CREST, None);

    let slot = hand_index(&g, WISDOM);

    step(&mut g, &db, Action::Play { hand: slot });
    assert_eq!(g.player(Seat::Second).life, 20, "not a Manaria spell");
    let slot = hand_index(&g, MANARIA_MISSILE);
    step(&mut g, &db, Action::Play { hand: slot });
    assert_eq!(g.player(Seat::Second).life, 19, "a Manaria spell");
}

/// (card:10133110) の【進化時】で、すでに(card:10133112) を持つときは2つ目を持たない《カードQ&A:10133110》。
#[test]
fn nono_does_not_stack_a_second_crest() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![NONO], 5, 7));
    let nono_crest = 10133112;
    push_crest(&mut g, Seat::First, nono_crest, None);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(501, QUICKBLADER, 1, 10, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));
    step(&mut g, &db, Action::Evolve { unit: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1, "no second crest");
    assert_eq!(me.leader_area.crests[0].card, CardId::new(nono_crest));
}

// 相手のターン終了時は、相手の場のカードとクレストの「相手のターン終了時」を拾う [rule:turn-end.enemy-crests]。
// クレストのカウントダウンは自分のターン開始時に-1され、0になると失う [rule:crest.countdown]。
#[test]
fn gluttony_crest_works_at_the_opponents_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![], 10));
    push_crest(&mut g, Seat::First, GLUTTONY_CREST, Some(1));

    step(&mut g, &db, Action::EndTurn); // 自分のターン終了時には働かない
    assert!(
        g.player(Seat::First).board.is_empty(),
        "it does not work at own turn end"
    );

    step(&mut g, &db, Action::EndTurn); // 相手のターン終了時に働く
    {
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 1);
        assert_eq!(me.board[0].card, CardId::new(AVATAR_OF_GLUTTONY));
        assert_eq!(me.board[0].evolution, Evolution::Evolved, "it evolves");
        assert!(
            me.leader_area.crests.is_empty(),
            "countdown 1 reaches 0 and the crest disappears"
        );
    }
}

/// 《文面:10232110》
/// 《文面:10232112》
/// 進化でクレストを得て、次の自分のターン開始時に1枚増える。
#[test]
fn barzent_summons_onions_and_the_crest_summons_at_turn_start() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![BARZENT], 5, 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(
        g.player(Seat::First)
            .board
            .iter()
            .filter(|u| u.card == CardId::new(ONION_CORPS))
            .count(),
        2,
        "two onion corps"
    );
    step(&mut g, &db, Action::Evolve { unit: 0 });
    assert!(
        g.player(Seat::First)
            .leader_area
            .crests
            .iter()
            .any(|c| c.card == CardId::new(BARZENT_CREST))
    );
    step(&mut g, &db, Action::EndTurn);
    step(&mut g, &db, Action::EndTurn);
    assert_eq!(
        g.player(Seat::First)
            .board
            .iter()
            .filter(|u| u.card == CardId::new(ONION_CORPS))
            .count(),
        3,
        "one more at own turn start"
    );
}

/// 《文面:10331310》
/// 《文面:10331312》
/// カウントが0になると2枚引いて4ダメージ。
#[test]
fn crystal_gaging_crest_draws_and_damages_at_zero() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![CRYSTAL_GAGING], 4, 10));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 3, 5, Keywords::NONE, 0),
        unit(701, QUICKBLADER, 2, 4, Keywords::NONE, 0),
    ];
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(
        crest_countdown(&g, Seat::First, CRYSTAL_GAGING_CREST),
        Some(2)
    );
    common::player_mut(&mut g, Seat::First).leader_area.crests[0].countdown = Some(1); // 次のターン開始で0
    step(&mut g, &db, Action::EndTurn);
    step(&mut g, &db, Action::EndTurn);
    assert!(
        g.player(Seat::First).leader_area.crests.is_empty(),
        "countdown 0 removes the crest"
    );
    assert_eq!(
        g.player(Seat::First).hand.len(),
        3,
        "the turn-start draw and the two-card draw"
    );
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "the 2/4 dies from 4 damage");
    assert_eq!(opp.board[0].life, 1, "the 3/5 survives with 1");
}

// (card:10433112)：自分のターン開始時に相手のリーダーへ1ダメージ。
#[test]
fn elmott_crest_damages_the_enemy_leader_at_turn_start() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![], 10, 7));
    push_crest(&mut g, Seat::First, ELMOTT_CREST, None);
    assert_eq!(g.player(Seat::Second).life, 20);

    step(&mut g, &db, Action::EndTurn);
    step(&mut g, &db, Action::EndTurn);

    assert_eq!(g.player(Seat::Second).life, 19);
}

// (card:10532110)：ファンファーレでクレストを得て、進化時にそのクレストを破壊する。
#[test]
fn insomnia_witch_grants_the_crest_and_evolve_destroys_it() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![INSOMNIA_WITCH], 4, 7));
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(
        me.leader_area.crests[0].card,
        CardId::new(INSOMNIA_WITCH_CREST)
    );

    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(501, QUICKBLADER, 1, 3, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Evolve { unit: 0 });
    let me = g.player(Seat::First);
    let opp = g.player(Seat::Second);
    assert_eq!(me.leader_area.crests.len(), 0);
    assert_eq!(opp.board.len(), 0);
}

// 《文面:10532112》
// カウントダウンが2進むと破壊され、ラストワードで場のフォロワーを3ダメージで減らす。
#[test]
fn insomnia_witch_crest_damages_at_countdown_zero() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![], 10, 7));
    push_crest(&mut g, Seat::First, INSOMNIA_WITCH_CREST, Some(2));
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(501, QUICKBLADER, 1, 3, Keywords::NONE, 0)];

    step(&mut g, &db, Action::EndTurn);
    step(&mut g, &db, Action::EndTurn);
    assert_eq!(g.player(Seat::First).leader_area.crests.len(), 1);
    assert_eq!(g.player(Seat::Second).board.len(), 1);

    step(&mut g, &db, Action::EndTurn);
    step(&mut g, &db, Action::EndTurn);
    assert_eq!(g.player(Seat::First).leader_area.crests.len(), 0);
    assert_eq!(g.player(Seat::Second).board.len(), 0);
}

// (card:10534110)：ファンファーレでクレストを得て、超進化時にデッキへ10枚加える。
#[test]
fn rinkle_grants_the_crest_and_adds_ten_copies() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![RINKLE], 1, 7));
    let initial_deck_len = g.player(Seat::First).deck.len();
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(RINKLE_CREST));

    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.deck.len(), initial_deck_len + 10);
    assert_eq!(
        me.deck
            .iter()
            .filter(|c| c.card() == CardId::new(RINKLE))
            .count(),
        10
    );
}

// (card:10634110)：ファンファーレで(card:10631110) 2体を出し、超進化時にクレストを得る。
#[test]
fn shiimu_summons_two_hands_and_grants_the_crest() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![SHIIMU], 3, 7));
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    assert!(me.board[0].keywords.contains(Keywords::DRAIN));

    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(SHIIMU_CREST));
}

// (card:10634112)：(card:10631110) が攻撃するとき+1/+0する。
#[test]
fn shiimu_crest_buffs_a_celestial_hand_on_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![], 10, 7));
    push_crest(&mut g, Seat::First, SHIIMU_CREST, None);
    let hand = unit_with_tribes(
        501,
        CELESTIAL_HAND,
        1,
        1,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::ENCROACHER,
    );
    common::player_mut(&mut g, Seat::First).board.push(hand);

    assert_eq!(g.player(Seat::Second).life, 20);
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Leader,
        },
    );

    let me = g.player(Seat::First);
    assert_eq!(me.board[0].atk, 2);
    assert_eq!(g.player(Seat::Second).life, 18);
}

// (card:10934112)：ターンに1回だけ、(card:10931110) が場に出たとき【疾走】を与える。
#[test]
fn sephie_crest_grants_storm_once_per_turn() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![], 10, 7));
    push_crest(&mut g, Seat::First, SEPHIE_CREST, None);

    common::player_mut(&mut g, Seat::First).hand = vec![
        common::make_hand_card(901, HUMAN_LOVE),
        common::make_hand_card(902, HUMAN_LOVE),
    ];

    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert!(me.board[0].keywords.contains(Keywords::STORM));

    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert!(!me.board[1].keywords.contains(Keywords::STORM));
}

/// 《文面:11033310》
#[test]
fn interrogation_adds_evidence_and_grants_the_crest() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![INTERROGATION], 2));
    step(&mut g, &db, Action::Play { hand: 0 });

    assert_eq!(hand_ids(&g, Seat::First), vec![CLUE]);
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(
        me.leader_area.crests[0].card,
        CardId::new(INTERROGATION_CREST)
    );
    assert_eq!(
        me.leader_area.crests[0].countdown, None,
        "the crest has no countdown"
    );
}
