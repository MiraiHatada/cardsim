//! 【モード】の選択と、【コンボ】による全モードの適用。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10912310》
#[test]
fn green_umbrella_uses_one_or_all_modes_by_combo() {
    let db = card_db();

    // 【コンボ_3】に届かなければモードを1つ選ぶ。
    // モード（1）。
    // 4ダメージ。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, GREEN_UMBRELLA);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 1);
        assert_eq!(game.player(Seat::First).hand.len(), 0);
    }

    // モード（2）。手札に(card:90011310) と(card:90011110)。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, GREEN_UMBRELLA);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 5);
        let hand = &game.player(Seat::First).hand;
        assert_eq!(hand.len(), 2);
        assert_eq!(hand[0].card(), CardId::new(FOREST_MYSTERY));
        assert_eq!(hand[1].card(), CardId::new(FAIRY));
    }

    // 【コンボ_3】を満たすと選ばずに両方働く。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 2;
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, GREEN_UMBRELLA);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.phase, Phase::Main(Seat::First));
        assert_eq!(game.player(Seat::Second).board[0].life, 1);
        let hand = &game.player(Seat::First).hand;
        assert_eq!(hand.len(), 2);
        assert_eq!(hand[0].card(), CardId::new(FOREST_MYSTERY));
        assert_eq!(hand[1].card(), CardId::new(FAIRY));
    }
}

// 《文面:10413310》
#[test]
fn alfheim_uses_one_mode_before_unleashed() {
    let db = card_db();
    let mut game = setup_game(&db);
    common::player_mut(&mut game, Seat::First).turns_taken = 5;
    common::player_mut(&mut game, Seat::First).life = 19;
    add_follower(&mut game, Seat::First, 101, QUICKBLADER, 1, 1);
    give_hand(&mut game, Seat::First, ALFHEIM);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    // モード（1）。1枚引いてリーダーを1回復。
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();

    assert_eq!(game.player(Seat::First).life, 20);
    assert_eq!(game.player(Seat::First).hand.len(), 1);
    let u = &game.player(Seat::First).board[0];
    assert_eq!((u.atk, u.life), (1, 1));
    assert!(!u.keywords.contains(Keywords::RUSH));
    assert!(!u.keywords.contains(Keywords::WARD));
}

// 15ターン目なので【解放奥義】が働き、3つのモードすべてが働く。
#[test]
fn alfheim_uses_all_modes_with_unleashed() {
    let db = card_db();
    let mut game = setup_game(&db);
    common::player_mut(&mut game, Seat::First).turns_taken = 15;
    common::player_mut(&mut game, Seat::First).life = 19;
    add_follower(&mut game, Seat::First, 101, QUICKBLADER, 1, 1);
    give_hand(&mut game, Seat::First, ALFHEIM);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.phase, Phase::Main(Seat::First));
    assert_eq!(game.player(Seat::First).life, 20);
    assert_eq!(game.player(Seat::First).hand.len(), 1);
    let u = &game.player(Seat::First).board[0];
    assert_eq!((u.atk, u.life), (2, 2));
    assert!(u.keywords.contains(Keywords::RUSH));
    assert!(u.keywords.contains(Keywords::WARD));
}

// 《文面:10613310》
#[test]
fn celestial_spear_of_love_destroys_or_summons_by_mode() {
    let db = card_db();

    // モード（1）。攻撃力が最大の相手フォロワーを破壊する。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 2, 2);
        add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, CELESTIAL_SPEAR_OF_LOVE);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();

        let p2 = game.player(Seat::Second);
        assert_eq!(p2.board.len(), 1);
        assert_eq!(p2.board[0].atk, 2);
    }

    // モード（2）。(card:90011120) を場に出す。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, CELESTIAL_SPEAR_OF_LOVE);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 1);
        assert_eq!(p1.board[0].card, CardId::new(VERDANT_FAIRY));
    }
}

// 《文面:10514120》
#[test]
fn miroku_uses_modes_and_repeats_them_on_evolve() {
    let db = card_db();

    // モード（1）。(card:90011110) が手札に2枚加わる。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, MIROKU);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();

        let me = game.player(Seat::First);
        assert_eq!(me.hand.len(), 2);
        assert_eq!(me.hand[0].card(), CardId::new(FAIRY));
        assert_eq!(me.hand[1].card(), CardId::new(FAIRY));
    }

    // モード（2）。PPが2回復する。
    {
        let mut game = setup_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 5;
        p1.max_pp = 10;
        give_hand(&mut game, Seat::First, MIROKU);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        // コスト3を払ってPPは2。
        game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
        // PPが2回復してPPは4。
        assert_eq!(game.player(Seat::First).pp, 4);
    }

    // モード（3）。相手のフォロワーへ3点を割りふる。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 2);
        add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 1, 2);
        give_hand(&mut game, Seat::First, MIROKU);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Choose(Pick::Mode(2))).unwrap();

        let opp = game.player(Seat::Second);
        // 201に2ダメージ（破壊）、202に1ダメージ（残り1）。
        assert_eq!(opp.board.len(), 1);
        assert_eq!(opp.board[0].life, 1);
    }

    // 進化時にも【ファンファーレ】の能力がもう一度働く。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::First, 101, MIROKU, 2, 2);
        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        // モード（1）を選ぶ。
        game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
        assert_eq!(game.player(Seat::First).hand.len(), 2);
    }
}
