//! 手札・場のフォロワーの強化。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10772310)。
#[test]
fn flash_blink_super_evolve_turn() {
    let db = card_db();

    // 超進化可能ターン: 場のフォロワーと手札のフォロワーが+1/+0。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 7);
        add_follower(&mut game, Seat::First, 1, MARIONETTE_LANCER, 2, 1);
        give_hand(&mut game, FLASH_BLINK);
        give_hand(&mut game, MARIONETTE_LANCER);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 3);
        assert_eq!(p1.hand[0].state().atk_mod, 1);
    }

    // 超進化可能ターン以外: 場のフォロワーだけが+1/+0。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut game, 5);
        add_follower(&mut game, Seat::First, 1, MARIONETTE_LANCER, 2, 1);
        give_hand(&mut game, FLASH_BLINK);
        give_hand(&mut game, MARIONETTE_LANCER);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 3);
        assert_eq!(p1.hand[0].state().atk_mod, 0);
    }
}

/// 《文面:10172130》
///
/// 加えた3枚と先に持っていた人形だけが+1/+0。
#[test]
fn noa_buffs_every_puppet_in_hand() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(&[NOA, PUPPET, common::QUICKBLADER], 6),
    );
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 5, "two already in hand plus three added");
    let puppets: Vec<&_> = me
        .hand
        .iter()
        .filter(|h| h.card().raw() == PUPPET)
        .collect();
    assert_eq!(puppets.len(), 4);
    assert!(
        puppets
            .iter()
            .all(|h| (h.state().atk_mod, h.state().life_mod) == (1, 0)),
        "every puppet follower gets +1/+0"
    );
    let other = me
        .hand
        .iter()
        .find(|h| h.card().raw() == common::QUICKBLADER)
        .unwrap();
    assert_eq!(
        (other.state().atk_mod, other.state().life_mod),
        (0, 0),
        "a non-puppet card is unchanged"
    );
}

/// 《文面:10174130》
///
/// 上がるのはアーティファクトフォロワーだけ。
#[test]
fn lamia_super_evolve_buffs_only_artifact_followers() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[LAMIA], 8));
    common::player_mut(&mut g, Seat::First).board = vec![
        unit(600, common::QUICKBLADER, 1, 1, 0),
        unit_with_tribes(
            601,
            ANALYZE_ARTIFACT,
            1,
            1,
            0,
            cardsim_core::Tribes::ARTIFACT,
        ),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::SuperEvolve { unit: 2 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        (me.board[1].atk, me.board[1].life),
        (2, 2),
        "artifact followers get +1/+1"
    );
    assert_eq!(
        (me.board[0].atk, me.board[0].life),
        (1, 1),
        "a non-artifact follower is unchanged"
    );
}

/// 《文面:10271120》
///
/// 超進化後のフォロワーがいるときだけ加え、加えた1枚だけが+3/+0。
#[test]
fn puppet_cat_adds_a_buffed_puppet_only_with_a_super_evolved_follower() {
    let db = common::card_db();
    // 超進化後のフォロワーがいる。
    let mut g = setup(&db, &Setup::evolvable(&[PUPPET_CAT], 1));
    let mut super_evolved = unit(600, common::QUICKBLADER, 1, 1, 0);
    super_evolved.evolution = Evolution::SuperEvolved;
    common::player_mut(&mut g, Seat::First).board = vec![super_evolved];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![common::QUICKBLADER, PUPPET_CAT]
    );
    assert!(me.board[1].keywords.contains(Keywords::RUSH), "rush");
    assert_eq!(hand_ids(&g, Seat::First), vec![PUPPET]);
    assert_eq!(
        (me.hand[0].state().atk_mod, me.hand[0].state().life_mod),
        (3, 0)
    );

    // 進化後のフォロワーだけでは働かない（「超進化後」）。
    let mut g = setup(&db, &Setup::evolvable(&[PUPPET_CAT], 1));
    let mut evolved = unit(600, common::QUICKBLADER, 1, 1, 0);
    evolved.evolution = Evolution::Evolved;
    common::player_mut(&mut g, Seat::First).board = vec![evolved];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(hand_ids(&g, Seat::First).is_empty(), "does not add");
}

/// 《文面:10371120》
///
/// ファンファーレで `DESTROY_ARTIFACT_GAMMA` を出し、進化で1枚を強化する。
#[test]
fn sonic_summons_gamma_and_buffs_an_artifact() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[SONIC], 7));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![SONIC, DESTROY_ARTIFACT_GAMMA]
    );
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.board[1].atk, me.board[1].life), (8, 6), "+3/+3 on 5/3");
}
