//! 【コンボ】の数と、コンボのしきい値で働く能力。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10011120》
#[test]
fn stray_beastman_raises_combo_before_the_next_card() {
    let db = card_db();
    let mut game = setup_game(&db);

    give_hand(&mut game, Seat::First, STRAY_BEASTMAN);
    give_hand(&mut game, Seat::First, GENTLE_TRENT);

    assert_eq!(game.player(Seat::First).combo, 0);

    // 1枚目。(card:10011120) をプレイする。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    // プレイで+1、ファンファーレで+1なので `combo` は2。
    assert_eq!(game.player(Seat::First).combo, 2);

    // 2枚目。(card:10011130) をプレイする。3枚目として【コンボ_3】を満たす。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).combo, 3);

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 2);
    assert_eq!(board[1].card, CardId::new(GENTLE_TRENT));
    assert_eq!(board[1].evolution, Evolution::Evolved);
}

// 《文面:10011130》
#[test]
fn gentle_trent_evolves_and_heals_at_combo_three() {
    let db = card_db();

    // 【コンボ_3】に届かなければ進化しない。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, GENTLE_TRENT);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).board[0].evolution, Evolution::None);
    }

    // 【コンボ_3】を満たすと進化し、攻撃時にリーダーを2回復する。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 2;
        common::player_mut(&mut game, Seat::First).life = 15;
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 2, 2);

        give_hand(&mut game, Seat::First, GENTLE_TRENT);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let board = &game.player(Seat::First).board;
        assert_eq!(board[0].evolution, Evolution::Evolved);

        // 進化しているので【突進】で相手のフォロワーを攻撃できる。
        assert!(game.legal_actions(&db).contains(&Action::Attack {
            attacker: 0,
            target: ActionTarget::Follower(0),
        }));
        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: ActionTarget::Follower(0),
            },
        )
        .unwrap();

        // 攻撃時の能力で体力が15から17に回復する。
        assert_eq!(game.player(Seat::First).life, 17);
    }
}

/// 《文面:10111110》
///
/// 3枚目（このカード自身も1枚と数える）なら他のフォロワーだけが+1/+1、2枚目なら何も起きない。
#[test]
fn dancing_fairy_buffs_only_other_followers_at_combo_three() {
    let db = card_db();
    let mut g = setup_hand(&db, &[DANCING_FAIRY], 2);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    common::player_mut(&mut g, Seat::First).combo = 2;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        (me.board[0].atk, me.board[0].life),
        (2, 2),
        "the other follower gets +1/+1"
    );
    assert_eq!(
        (me.board[1].atk, me.board[1].life),
        (2, 1),
        "this card is not buffed because the text says another"
    );

    // 2枚目（コンボ2）では働かない。
    let mut g = setup_hand(&db, &[DANCING_FAIRY], 2);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    common::player_mut(&mut g, Seat::First).combo = 1;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].atk, 1, "combo is below 3");
}

/// 《文面:10113140》
///
/// 3枚目なら+3/+0。疾走はデータの性質。
#[test]
fn slaughterous_rhinoceroach_buffs_by_combo_and_has_storm() {
    let db = card_db();
    let mut g = setup_hand(&db, &[SLAUGHTEROUS_RHINOCEROACH], 3);
    common::player_mut(&mut g, Seat::First).combo = 2;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.board[0].atk, me.board[0].life), (3, 2), "+3/+0 on 0/2");
    assert!(me.board[0].keywords.contains(Keywords::STORM), "storm");
}

/// 《文面:10313310》
///
/// コンボの数だけ-0/-1。
#[test]
fn expelling_death_arrow_repeats_by_combo() {
    let db = card_db();
    let mut g = setup_hand(&db, &[EXPELLING_DEATH_ARROW], 1);
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 1, 6);
    common::player_mut(&mut g, Seat::First).combo = 2;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        3,
        "three times -0/-1 at combo 3"
    );
}

/// 《文面:10912110》
#[test]
fn rooted_assassin_gives_the_fairy_bane_on_combo_three() {
    let db = card_db();
    for (combo, bane) in [(0u8, false), (2, true)] {
        let mut g = setup_hand(&db, &[ROOTED], 10);
        common::player_mut(&mut g, Seat::First).combo = combo;
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let fairy = &g.player(Seat::First).hand[0];
        assert_eq!(fairy.card(), CardId::new(FAIRY));
        assert_eq!(fairy.state().keywords.contains(Keywords::BANE), bane);
    }
}

/// 《文面:10111140》
#[test]
fn working_grasshopper_draws_a_follower_of_cost_equal_to_the_combo() {
    use cardsim_core::{Action, Seat};
    let db = card_db();
    let mut game = setup_hand(&db, &[10111140], 10);
    // コスト1とコスト2。プレイしたこのカードで【コンボ】は2。
    common::set_deck(&mut game, Seat::First, &[10021110, 10001110, 10021110]);
    common::player_mut(&mut game, Seat::First).combo = 1;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&game, Seat::First), vec![10001110]);
}

/// 【コンボ_3】は、そのカード自身を含めてこのターンにプレイした枚数が3以上なら働く 《FAQ:sptbzf490w》。
/// (card:10012110) は3枚目と4枚目で働き、2枚目までは働かない。
#[test]
fn combo_three_works_from_the_third_card_onwards() {
    let db = card_db();
    let may = 10012110;
    let mut game = setup_hand(&db, &[may; 4], 10);
    common::player_mut(&mut game, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 20)];
    let mut fired = Vec::new();
    for _ in 0..4 {
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let choosing = game.phase == Phase::Choosing(Seat::First);
        if choosing {
            game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        }
        fired.push(choosing);
    }
    assert_eq!(fired, vec![false, false, true, true]);
    assert_eq!(game.player(Seat::Second).board[0].life, 14);
}
