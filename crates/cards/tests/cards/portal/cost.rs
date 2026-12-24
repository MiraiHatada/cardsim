//! コストと【エンハンス】。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10571110)。
#[test]
fn stage_maker_enhance() {
    let db = card_db();

    // 通常4 PP: 疾走を持たない
    {
        let mut game = setup(&db, &Setup::new(&[], 4));
        give_hand(&mut game, STAGE_MAKER);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 3);
        assert!(!p1.board[1].keywords.contains(Keywords::STORM));
        assert!(!p1.board[2].keywords.contains(Keywords::STORM));
    }

    // エンハンス7: 疾走を持つ
    {
        let mut game = setup(&db, &Setup::new(&[], 7));
        give_hand(&mut game, STAGE_MAKER);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 3);
        assert!(p1.board[1].keywords.contains(Keywords::STORM));
        assert!(p1.board[2].keywords.contains(Keywords::STORM));
    }
}

// (card:10671310)。
#[test]
fn heavenly_axe_bestowal() {
    let db = card_db();

    // 場に本来のコストが5以上のフォロワーがいるので、1枚引く。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        add_follower(&mut game, Seat::First, 1, STEELCLAD_HORSEMAN, 4, 4); // コスト5
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
        give_hand(&mut game, HEAVENLY_AXE_BESTOWAL);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 1); // 5 - 4
        assert_eq!(game.player(Seat::First).hand.len(), 1);
    }

    // 場に本来のコストが5以上のフォロワーがいないので、引かない。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        add_follower(&mut game, Seat::First, 1, MARIONETTE_LANCER, 2, 1); // コスト2
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
        give_hand(&mut game, HEAVENLY_AXE_BESTOWAL);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 1);
        assert_eq!(game.player(Seat::First).hand.len(), 0);
    }
}

// (card:10674120)。
#[test]
fn yogzenta_adds_the_abyss_with_a_big_follower() {
    let db = card_db();

    // 本来のコストが5以上のフォロワーがいる。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        add_follower(&mut game, Seat::First, 1, STEELCLAD_HORSEMAN, 4, 4);
        give_hand(&mut game, ANCIENT_AXE_YOGZENTA);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.hand.len(), 1);
        assert_eq!(p1.hand[0].card(), CardId::new(HEAVENLY_AXE_ABYSS));
    }

    // 本来のコストが5以上のフォロワーがいない。
    {
        let mut game = setup(&db, &Setup::new(&[], 10));
        give_hand(&mut game, ANCIENT_AXE_YOGZENTA);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.hand.len(), 0);
    }
}

// (card:10874110)。
#[test]
fn ashley_and_lydia_enhance_and_destroy_ward() {
    let db = card_db();

    // 通常5 PP: 相手フォロワーに守護を付与
    {
        let mut game = setup(&db, &Setup::new(&[], 5));
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
        give_hand(&mut game, ASHLEY_AND_LYDIA);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        let p2 = game.player(Seat::Second);
        assert!(p2.board[0].keywords.contains(Keywords::WARD));
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].evolution, Evolution::None);
    }

    // エンハンス9: 守護付与 + 進化して疾走 + 進化したとき守護持ちを破壊
    {
        let mut game = setup(&db, &Setup::new(&[], 9));
        add_follower(&mut game, Seat::Second, 2, 10041110, 1, 5);
        give_hand(&mut game, ASHLEY_AND_LYDIA);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].evolution, Evolution::Evolved);
        assert!(p1.board[0].keywords.contains(Keywords::STORM));

        // 付与された敵の守護フォロワーが破壊される
        assert_eq!(game.player(Seat::Second).board.len(), 0);
    }
}

/// 現在のコストが5を超えるアーティファクトフォロワーは選べない [rule:hand-to-board.copy]。
#[test]
fn geographer_skips_artifact_followers_above_five() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[GEOGRAPHER, MYSTIC_ARTIFACT], common::QUICKBLADER, 42),
    );
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.turns_taken = 7;
        me.max_pp = 7;
        me.pp = me.pp.min(7);
        me.sep = 2;
        // 手札でコストが3上がった状態（3 + 3 = 6）。
        me.hand[1].state_mut().cost = cardsim_core::Timed::settled(3);
    }
    play(&mut g, &db, GEOGRAPHER);
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let mystic = g
        .player(Seat::First)
        .hand
        .iter()
        .position(|h| h.card() == CardId::new(MYSTIC_ARTIFACT))
        .expect("the mystic artifact is in hand");
    let cands = legal_choices(&g, &db);
    assert!(
        !cands.contains(&Pick::Hand(mystic)),
        "the card at cost 6 is not selectable"
    );
    // (card:90073120)（コスト5）は選べる。
    let beta = g
        .player(Seat::First)
        .hand
        .iter()
        .position(|h| h.card() == CardId::new(DESTROY_ARTIFACT_BETA))
        .expect("beta is in hand");
    assert!(
        cands.contains(&Pick::Hand(beta)),
        "beta at cost 5 is selectable"
    );
}

/// 《文面:10673310》
///
/// コストを下げて出したフォロワーでも、元のコストが5以上なら数える [rule:cond.original-cost]。
#[test]
fn vile_axe_lowers_its_cost_for_a_discounted_big_follower() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[VILE_AXE, ATTENDANT], common::QUICKBLADER, 42),
    );
    common::player_mut(&mut g, Seat::First).hand[1]
        .state_mut()
        .cost = cardsim_core::Timed::settled(-2);
    play(&mut g, &db, ATTENDANT);
    let axe = g
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(VILE_AXE))
        .expect("the axe is in hand");
    assert_eq!(
        axe.state().cost.until(Seat::First),
        -1,
        "cost -1 until end of turn"
    );
    assert_eq!(axe.raw_cost(db.get(axe.card())), 2, "cost 3 -> 2");
}

/// 《文面:90074320》
///
/// 選んだカードは場に残り、同名のカードが手札に加わる。加わったカードのコストは5から2になる。
#[test]
fn heavenly_axe_abyss_adds_a_named_card_with_cost_minus_three() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[HEAVENLY_AXE_ABYSS], common::QUICKBLADER, 42),
    );
    common::player_mut(&mut g, Seat::First).board = vec![unit(9001, ATTENDANT, 5, 5, 1)];
    play(&mut g, &db, HEAVENLY_AXE_ABYSS);
    choose(&mut g, &db, Pick::Ally(0));
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![ATTENDANT],
        "the chosen card stays on the board"
    );
    let added = g
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(ATTENDANT))
        .expect("a card with the same name is added to hand");
    assert_eq!(added.raw_cost(db.get(added.card())), 2, "cost 5 -> 2");
}

/// 本来のコストが5以上のフォロワーがいなければプレイできない。
#[test]
fn heavenly_axe_abyss_needs_a_big_follower() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[HEAVENLY_AXE_ABYSS], common::QUICKBLADER, 42),
    );
    common::player_mut(&mut g, Seat::First).board = vec![unit(9001, common::QUICKBLADER, 1, 1, 1)];
    assert!(
        !g.legal_actions(&db).contains(&Action::Play { hand: 0 }),
        "a spell with no selectable target is not playable"
    );
}

/// 《文面:11173110》
///
/// 複数の【エンハンス】は、払う値以下のものがすべて働く《用語集:エンハンス》。
#[test]
fn pleasure_lazuli_enhances_by_the_pp_left() {
    let db = card_db();
    for (pp, evolved, drawn) in [
        (3, Evolution::None, false),
        (4, Evolution::Evolved, false),
        (9, Evolution::Evolved, false),
        (10, Evolution::Evolved, true),
    ] {
        let mut g = setup(&db, &Setup::new(&[PLEASURE_LAZULI], pp));
        common::set_deck(&mut g, Seat::First, &[common::QUICKBLADER, IRON_BEAST]);
        play(&mut g, &db, PLEASURE_LAZULI);

        let lazuli = &g.player(Seat::First).board[0];
        assert_eq!(lazuli.evolution, evolved, "pp {pp}");
        assert!(lazuli.keywords.contains(Keywords::WARD), "pp {pp}");
        let expected: &[u32] = if drawn { &[IRON_BEAST] } else { &[] };
        assert_eq!(hand_ids(&g, Seat::First), expected, "pp {pp}");
    }
}

/// 引くのはフォロワーだけで、コスト0はターン終了まで。
#[test]
fn pleasure_lazuli_draws_a_follower_that_is_free_until_end_of_turn() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[PLEASURE_LAZULI], 10));
    common::set_deck(&mut g, Seat::First, &[EXCAVATION, IRON_BEAST, EXCAVATION]);
    play(&mut g, &db, PLEASURE_LAZULI);

    let cost = |g: &Game| {
        let h = &g.player(Seat::First).hand[0];
        (h.card().raw(), h.cost(db.get(h.card())))
    };
    assert_eq!(cost(&g), (IRON_BEAST, 0));
    end_turn(&mut g, &db);
    assert_eq!(cost(&g), (IRON_BEAST, 6));
}
