//! 攻撃力・体力の増減、特定の値にする効果、デッキのカードの強化。

use super::*;
use crate::common;
use crate::common::card_db;

/// (card:11022110)。実機の場面で体力を1にされる相手のフォロワー。
const CHEEKY_DESIGNER: u32 = 11022110;

/// (card:10402110)。持ち主のターン終了時に、持ち主の側のフォロワーすべてを1回復する。
const YUNI: u32 = 10402110;

/// 《文面:10311110》
///
/// 2回で-0/-2。
#[test]
fn unkilling_affirmer_lowers_life_twice() {
    let db = card_db();
    let mut g = setup_hand(&db, &[UNKILLING_AFFIRMER], 2);
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 1, 5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 4);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 3);
}

/// 《文面:10312110》
///
/// 2回で-0/-6。
#[test]
fn unkilling_priest_lowers_all_enemies_twice() {
    let db = card_db();
    let mut g = setup_hand(&db, &[UNKILLING_PRIEST], 6);
    for i in 0..2 {
        add_follower(&mut g, Seat::Second, 700 + i, QUICKBLADER, 1, 9);
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(g.player(Seat::Second).board.iter().all(|u| u.life == 6));
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert!(
        g.player(Seat::Second).board.iter().all(|u| u.life == 3),
        "another -0/-3 on super evolve"
    );
}

/// 《文面:10113110》
///
/// 【コンボ_3】で選んで体力1、届かなければ何も起きない。
#[test]
fn lily_sets_an_enemy_life_to_one_only_at_combo_three() {
    let db = card_db();
    let mut g = setup_hand(&db, &[LILY], 2);
    common::player_mut(&mut g, Seat::First).combo = 2;
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 4, 5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(stats(&g, Seat::Second), vec![(4, 1)], "its life becomes 1");

    let mut g = setup_hand(&db, &[LILY], 2);
    common::player_mut(&mut g, Seat::First).combo = 1;
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 4, 5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        stats(&g, Seat::Second),
        vec![(4, 5)],
        "no choice because combo is below 3"
    );
}

/// 《文面:10113110》
///
/// 体力1になった4/1のフォロワーを進化させると6/3、超進化させると7/4 《カードQ&A:10113110》。
/// 体力は今の体力と最大値の両方を1にする [rule:stats.set-life]。
#[test]
fn lily_sets_life_and_maximum_to_one_and_evolution_raises_both() {
    let db = card_db();
    // (card:10001130) は4/5。
    // (card:10113110) の【ファンファーレ】で4/1（最大1）にしてから進化させる。
    let mut g = setup_hand(&db, &[LILY], 2);
    common::player_mut(&mut g, Seat::First).combo = 2;
    common::player_mut(&mut g, Seat::Second)
        .board
        .push(unit(700, GOLIATH, 4, 5));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(stats(&g, Seat::Second), vec![(4, 1)]);
    assert_eq!(g.player(Seat::Second).board[0].max_life, 1);
    // 相手のターンにして、相手がそのフォロワーを進化させる（進化は相手の操作）。
    g.step(&db, Action::EndTurn).unwrap();
    let second = common::player_mut(&mut g, Seat::Second);
    second.turns_taken = 10;
    second.ep = 2;
    second.sep = 1;
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(stats(&g, Seat::Second), vec![(6, 3)], "4/1 → +2/+2");
    assert_eq!(
        g.player(Seat::Second).board[0].max_life,
        3,
        "the maximum rises from 1"
    );

    // 超進化なら7/4で、最大値も4。
    let mut g = setup_hand(&db, &[LILY], 2);
    common::player_mut(&mut g, Seat::First).combo = 2;
    common::player_mut(&mut g, Seat::Second)
        .board
        .push(unit(700, GOLIATH, 4, 5));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    let second = common::player_mut(&mut g, Seat::Second);
    second.turns_taken = 10;
    second.sep = 1;
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(stats(&g, Seat::Second), vec![(7, 4)], "4/1 → +3/+3");
    assert_eq!(g.player(Seat::Second).board[0].max_life, 4);
}

/// 《文面:10113110》
///
/// 実機：体力1にした(card:11022110)（1/4）は、(card:10402110)のターン終了時の1回復でも1のまま（最大値も1）。
/// そのフォロワーを進化させると3/3で、その後の回復でも3のまま（進化の+2/+2は最大値1に足される） [rule:stats.set-life]。
#[test]
fn lily_life_one_survives_healing_before_and_after_evolution() {
    let db = card_db();
    let mut g = setup_hand(&db, &[LILY], 2);
    common::player_mut(&mut g, Seat::First).combo = 2;
    add_follower(&mut g, Seat::Second, 700, CHEEKY_DESIGNER, 1, 4);
    add_follower(&mut g, Seat::Second, 701, YUNI, 3, 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(stats(&g, Seat::Second), vec![(1, 1), (3, 3)]);

    // 相手のターンにして、そのターン終了時の回復を受ける。
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    let u = &g.player(Seat::Second).board[0];
    assert_eq!((u.atk, u.life, u.max_life), (1, 1, 1), "the heal keeps 1");

    // もう一度相手のターンにして進化させ、そのターン終了時の回復を受ける。
    g.step(&db, Action::EndTurn).unwrap();
    let second = common::player_mut(&mut g, Seat::Second);
    second.turns_taken = 10;
    second.ep = 2;
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let u = &g.player(Seat::Second).board[0];
    assert_eq!((u.atk, u.life, u.max_life), (3, 3, 3), "1/1 → +2/+2");
    g.step(&db, Action::EndTurn).unwrap();
    let u = &g.player(Seat::Second).board[0];
    assert_eq!((u.atk, u.life, u.max_life), (3, 3, 3), "the heal keeps 3");
}

/// 《文面:10314120》
///
/// -0/-6と、進化でトークンを手札に。
#[test]
fn ezdea_weakens_a_follower_and_adds_death_strike_on_evolve() {
    let db = card_db();
    let mut g = setup_hand(&db, &[EZDEA], 8);
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 3, 7);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(stats(&g, Seat::Second), vec![(3, 1)], "-0/-6");
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert!(
        hand_ids(&g, Seat::First).contains(&DEATH_STRIKE),
        "the evolve adds the death strike"
    );
}

#[test]
fn reflet_summons_a_fairy_when_its_stats_rise() {
    let db = card_db();

    // 場で攻撃力が上がると(card:90011110) が場に出る。
    // 同じターンに2回目（体力を上げるモード）では出ない。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::First, 200, REFLET, 2, 2);
        assert_eq!(game.player(Seat::First).board.len(), 1);

        // 1回目。(card:10413310) の攻撃力を上げるモードを選ぶ。
        give_hand(&mut game, Seat::First, ALFHEIM);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();

        let me = game.player(Seat::First);
        // (card:10812110) は3/2になり、能力で(card:90011110) が場に出る。
        assert_eq!(me.board.len(), 2);
        assert_eq!(me.board[0].card, CardId::new(REFLET));
        assert_eq!((me.board[0].atk, me.board[0].life), (3, 2));
        assert_eq!(me.board[1].card, CardId::new(FAIRY));
        assert_eq!((me.board[1].atk, me.board[1].life), (1, 1));

        // 2回目。(card:10413310) の体力を上げるモードを選ぶ。
        give_hand(&mut game, Seat::First, ALFHEIM);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Mode(2))).unwrap();

        let me = game.player(Seat::First);
        // 同じターンなので(card:90011110) は出ない（場のフォロワーは2体のまま）。
        assert_eq!(me.board.len(), 2);
        assert_eq!((me.board[0].atk, me.board[0].life), (3, 3));
    }

    // EPの進化でも出る。破壊されると【ラストワード】で(card:90011110) が手札に加わる。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::First, 200, REFLET, 2, 2);
        add_follower(&mut game, Seat::Second, 300, GOBLIN, 5, 5);

        // EPで進化する（7ターン目なので進化できる）。
        game.step(&db, Action::Evolve { unit: 0 }).unwrap();

        let me = game.player(Seat::First);
        // 進化で+2/+2され、(card:90011110) が場に出る。
        assert_eq!(me.board.len(), 2);
        assert_eq!(me.board[0].card, CardId::new(REFLET));
        assert_eq!((me.board[0].atk, me.board[0].life), (4, 4));
        assert_eq!(me.board[1].card, CardId::new(FAIRY));

        // 進化後は【突進】を持つので、相手の5/5に攻撃して倒れる（相手のフォロワーは体力1で残る）。
        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: ActionTarget::Follower(0),
            },
        )
        .unwrap();

        let me = game.player(Seat::First);
        // 破壊されて【ラストワード】で(card:90011110) が1枚手札に加わる。
        assert_eq!(me.board.len(), 1);
        assert_eq!(me.board[0].card, CardId::new(FAIRY));
        assert_eq!(me.hand.len(), 1);
        assert_eq!(me.hand[0].card(), CardId::new(FAIRY));
    }
}

#[test]
fn tia_enhances_and_adds_eve_when_stats_rise() {
    let db = card_db();

    // 【エンハンス_4】で場のフォロワーが+1/+1され、このカード自身の能力で(card:90014110) が手札に加わる。
    {
        let mut game = setup_game(&db);
        let me = common::player_mut(&mut game, Seat::First);
        me.pp = 4;
        me.max_pp = 4;
        add_follower(&mut game, Seat::First, 201, GOBLIN, 1, 2);

        give_hand(&mut game, Seat::First, TIA);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let me = game.player(Seat::First);
        assert_eq!(me.pp, 0);
        // (card:90001110) は1/2から2/3、このカードは2/2から3/3になる。
        assert_eq!(me.board.len(), 2);
        assert_eq!(me.board[0].card, CardId::new(GOBLIN));
        assert_eq!((me.board[0].atk, me.board[0].life), (2, 3));
        assert_eq!(me.board[1].card, CardId::new(TIA));
        assert_eq!((me.board[1].atk, me.board[1].life), (3, 3));

        // このカード自身の能力で(card:90014110) が手札に1枚加わる。
        assert_eq!(me.hand.len(), 1);
        assert_eq!(me.hand[0].card(), CardId::new(EVE));
    }

    // PP 3以下では【エンハンス_4】は働かない。
    // 場のフォロワーは+1/+1されず、(card:90014110) も手札に加わらない。
    {
        let mut game = setup_game(&db);
        let me = common::player_mut(&mut game, Seat::First);
        me.pp = 3;
        me.max_pp = 3;
        add_follower(&mut game, Seat::First, 201, GOBLIN, 1, 2);

        give_hand(&mut game, Seat::First, TIA);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let me = game.player(Seat::First);
        assert_eq!(me.pp, 1);
        // (card:90001110) は1/2のまま、このカードは2/2のまま。
        assert_eq!(me.board.len(), 2);
        assert_eq!(me.board[0].card, CardId::new(GOBLIN));
        assert_eq!((me.board[0].atk, me.board[0].life), (1, 2));
        assert_eq!(me.board[1].card, CardId::new(TIA));
        assert_eq!((me.board[1].atk, me.board[1].life), (2, 2));

        // (card:90014110) は手札に加わらない。
        assert!(me.hand.is_empty());
    }
}

// 《文面:10714112》
//
// デッキのカードは変更を持ち、引いたときに引き継ぐ [rule:deck.buff-followers]。
#[test]
fn dust_daze_crest_buffs_deck_followers_at_turn_end() {
    let db = card_db();

    let mut g = setup_with(&db, &[QUICKBLADER], QUICKBLADER, 42);
    {
        let deck = common::deck_cards(&mut g, QUICKBLADER, 5);
        let me = common::player_mut(&mut g, Seat::First);
        me.combo = 3;
        me.deck = deck.into();
    }
    hold_crest(&mut g, Seat::First, DUST_DAZE_CREST, Some(3));
    end_turn(&mut g, &db);
    let p = g.player(Seat::First);
    assert!(
        p.deck
            .iter()
            .all(|h| (h.state().deck_atk_mod, h.state().deck_life_mod) == (1, 1)),
        "every follower in the deck gets +1/+1"
    );
    assert!(
        p.deck
            .iter()
            .all(|h| (h.state().atk_mod, h.state().life_mod) == (0, 0)),
        "changes received in the deck are separate from changes in the hand"
    );

    // 引いても+1/+1は持ち越す（欄は引いても外さない）。
    end_turn(&mut g, &db);
    end_turn(&mut g, &db); // 自分のターン開始で1枚引く
    let drawn = g
        .player(Seat::First)
        .hand
        .last()
        .expect("the card drawn at turn start");
    assert_eq!(
        (drawn.state().deck_atk_mod, drawn.state().deck_life_mod),
        (1, 1),
        "still +1/+1 after drawing"
    );
    assert_eq!((drawn.state().atk_mod, drawn.state().life_mod), (0, 0));

    // 手札での変更は、デッキの変更とは別の欄に入る。
    let drawn_id = drawn.id;
    {
        let me = common::player_mut(&mut g, Seat::First);
        let drawn = me.hand.last_mut().expect("the card drawn at turn start");
        drawn.state_mut().atk_mod += 1;
        drawn.state_mut().life_mod += 2;
        assert_eq!(
            (drawn.state().deck_atk_mod, drawn.state().deck_life_mod),
            (1, 1),
            "the deck change remains"
        );
    }

    // 場に出るときはデッキの変更と手札の変更の和を持ち込む（`fresh_unit`）。
    // 相手のターン終了を挟んで自分のターンにする。
    // 引いたカード（デッキの+1/+1と手札の+1/+2）をプレイする。
    end_turn(&mut g, &db);
    let slot = g
        .player(Seat::First)
        .hand
        .iter()
        .position(|h| h.id == drawn_id)
        .expect("the drawn card is still in the hand");
    step(&mut g, &db, Action::Play { hand: slot });
    let u = &g.player(Seat::First).board[0];
    assert_eq!(
        (u.atk, u.life),
        (3, 4),
        "printed 1/1 plus the hand's +1/+2 plus the deck's +1/+1"
    );

    // 【コンボ_3】を満たさなければ何もしない。
    let mut g = setup_with(&db, &[QUICKBLADER], QUICKBLADER, 42);
    {
        let deck = common::deck_cards(&mut g, QUICKBLADER, 5);
        let me = common::player_mut(&mut g, Seat::First);
        me.combo = 2;
        me.deck = deck.into();
    }
    hold_crest(&mut g, Seat::First, DUST_DAZE_CREST, Some(3));
    end_turn(&mut g, &db);
    assert!(
        g.player(Seat::First)
            .deck
            .iter()
            .all(|h| (h.state().atk_mod, h.state().deck_atk_mod) == (0, 0)),
        "combo 2 does not buff the deck"
    );
}
