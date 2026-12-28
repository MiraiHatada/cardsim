//! 進化・超進化。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10072120)。
#[test]
fn steelclad_horseman_evolve_and_super_evolve() {
    let db = card_db();

    // 【進化】: 1枚召喚（自身と合わせて2枚）。
    {
        let mut game = setup(&db, &Setup::new(&[], 5));
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.ep = 1;
        p1.board.push(common::make_unit(
            1,
            STEELCLAD_HORSEMAN,
            CardKind::Follower,
            4,
            4,
            Keywords::WARD,
            1,
        ));
        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).board.len(), 2);
        assert_eq!(
            game.player(Seat::First).board[1].card,
            CardId::new(STEELCLAD_HORSEMAN)
        );
    }

    // 【超進化】: 2枚召喚（自身と合わせて3枚）。
    {
        let mut game = setup(&db, &Setup::new(&[], 7));
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.sep = 1;
        p1.board.push(common::make_unit(
            1,
            STEELCLAD_HORSEMAN,
            CardKind::Follower,
            4,
            4,
            Keywords::WARD,
            1,
        ));
        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).board.len(), 3);
        assert_eq!(
            game.player(Seat::First).board[1].card,
            CardId::new(STEELCLAD_HORSEMAN)
        );
        assert_eq!(
            game.player(Seat::First).board[2].card,
            CardId::new(STEELCLAD_HORSEMAN)
        );
    }
}

// (card:10572120)。
#[test]
fn moonlit_rabbit_evolves_on_spell() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    add_follower(&mut game, Seat::First, 1, MOONLIT_RABBIT, 1, 1);
    give_hand(&mut game, FLORAL_BLESSING);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        game.player(Seat::First).board[0].evolution,
        Evolution::Evolved
    );
}

// (card:10672110)。
#[test]
fn clumsy_puppet_evolve_both() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    give_hand(&mut game, CLUMSY_PUPPET);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.board[0].evolution, Evolution::Evolved);
    assert_eq!(p1.board[1].evolution, Evolution::Evolved);
}

// (card:10874120)。
#[test]
fn ace_fanfare_and_evolve() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    set_turn(&mut game, 5);
    common::player_mut(&mut game, Seat::First).ep = 1;
    add_follower(&mut game, Seat::First, 1, MARIONETTE_LANCER, 2, 1);
    give_hand(&mut game, SENPAI_ACE);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].card(), CardId::new(ANALYZE_ARTIFACT));

    // 進化時: 他の進化前フォロワーを進化させる
    game.step(&db, Action::Evolve { unit: 1 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board[0].evolution, Evolution::Evolved);
}

/// 《文面:10171130》
///
/// ファンファーレでコアが手札に来て、進化で3ダメージ。
#[test]
fn gunner_adds_core_and_evolve_deals_three() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[GUNNER], 2));
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 7, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![FUTURE_CORE]);

    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        4,
        "3 damage to 7 life"
    );
}

/// 《文面:10173120》
///
/// 破壊する枚数は通常進化が1枚、超進化が2枚。
#[test]
fn sylvia_evolve_destroys_one_and_super_evolve_two() {
    let db = common::card_db();

    let mut g = setup(&db, &Setup::evolvable(&[SYLVIA], 6));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 1, 1, 0),
        unit(701, common::QUICKBLADER, 1, 1, 0),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board.len(), 1, "destroys only one");

    let mut g = setup(&db, &Setup::evolvable(&[SYLVIA], 6));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 1, 1, 0),
        unit(701, common::QUICKBLADER, 1, 1, 0),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    assert!(g.player(Seat::Second).board.is_empty(), "destroys two");
}

/// 進化後のフォロワーのコピーは進化後のまま場に出る。《カードQ&A:10272120》。
#[test]
fn akim_copy_keeps_the_evolution() {
    let db = common::card_db();
    // 進化は【突進】を足さない。コピーはコピー元が持つキーワードだけを写す。
    for source_keywords in [Keywords::NONE, Keywords::RUSH] {
        let mut g = setup(&db, &Setup::evolvable(&[AKIM], 5));
        let mut evolved = unit(700, common::QUICKBLADER, 1, 1, 0);
        evolved.evolution = Evolution::Evolved;
        evolved.keyword_parts = cardsim_core::Timed::settled(source_keywords);
        evolved.refresh_keywords();
        common::player_mut(&mut g, Seat::Second).board = vec![evolved];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Evolve { unit: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        let me = g.player(Seat::First);
        assert_eq!(
            me.board[1].evolution,
            Evolution::Evolved,
            "the copy stays evolved"
        );
        assert_eq!(
            me.board[1].keywords.contains(Keywords::RUSH),
            source_keywords.contains(Keywords::RUSH),
            "the copy has the rush only if the source has it"
        );
    }
}

/// 場の進化前フォロワーのうち本来のコストが5以上の1枚が進化する。相手のフォロワー1枚に6ダメージ。
#[test]
fn vile_axe_evolves_a_big_follower_and_damages() {
    let db = card_db();
    let mut g = setup(&db, &Setup::with_deck(&[VILE_AXE], common::QUICKBLADER, 42));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![
            unit(9001, ATTENDANT, 5, 5, 1),
            unit(9002, common::QUICKBLADER, 1, 1, 1),
        ];
        common::player_mut(&mut g, Seat::Second).board =
            vec![unit(9003, common::QUICKBLADER, 4, 4, 1)];
    }
    play(&mut g, &db, VILE_AXE);
    let big = &g.player(Seat::First).board[0];
    assert_eq!(
        big.evolution,
        Evolution::Evolved,
        "a follower with original cost 5 or more evolves"
    );
    assert_eq!((big.atk, big.life), (7, 7));
    assert!(
        g.player(Seat::First).board[1].evolution == Evolution::None,
        "a 1-cost follower does not evolve"
    );
    assert_eq!(g.player(Seat::Second).board.len(), 0, "dies to 6 damage");
}

/// 《文面:10674110》
///
/// 出した2枚はどちらも元のコストが5以上なので、場に出たときに進化する。
#[test]
fn kamishira_summons_and_evolves_its_toys() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[KAMISHIRA], common::QUICKBLADER, 42),
    );
    play(&mut g, &db, KAMISHIRA);
    let me = g.player(Seat::First);
    assert_eq!(
        me.board.iter().map(|u| u.card.raw()).collect::<Vec<_>>(),
        vec![KAMISHIRA, INFERIOR_TOY, CLUMSY_PUPPET]
    );
    let toy = &me.board[1];
    assert_eq!(toy.evolution, Evolution::Evolved, "the toy also evolves");
    assert_eq!((toy.atk, toy.life), (3, 5), "1/3 → +2/+2");
    let puppet = &me.board[2];
    assert_eq!(
        puppet.evolution,
        Evolution::Evolved,
        "the puppet also evolves"
    );
    assert_eq!((puppet.atk, puppet.life), (4, 3), "2/1 → +2/+2");
}

/// コストを下げて出したフォロワーでも、元のコストが5以上なら進化する [rule:cond.original-cost-enters]。
#[test]
fn kamishira_evolves_a_discounted_big_follower() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[ATTENDANT], common::QUICKBLADER, 42),
    );
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![unit(9001, KAMISHIRA, 6, 6, 1)];
        me.hand[0].state_mut().cost = cardsim_core::Timed::settled(-2);
    }
    play(&mut g, &db, ATTENDANT);
    let u = g
        .player(Seat::First)
        .board
        .iter()
        .find(|u| u.card == CardId::new(ATTENDANT))
        .expect("the attendant is on the board");
    assert_eq!(
        u.evolution,
        Evolution::Evolved,
        "original cost 5, so it evolves"
    );
    assert_eq!((u.atk, u.life), (7, 7));
}

/// 《文面:10873310》
///
/// EPは最初のEP（2）を超えない [rule:zones.ep-recover-cap]。3種類未満では回復しない。
#[test]
fn cut_open_recovers_ep_with_three_artifact_kinds() {
    let db = card_db();

    let mut g = setup(&db, &Setup::with_deck(&[CUT_OPEN], common::QUICKBLADER, 42));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.ep = 1;
        me.tally.artifacts_entered = vec![
            CardId::new(MYSTIC_ARTIFACT),
            CardId::new(DESTROY_ARTIFACT_ALPHA),
            CardId::new(DESTROY_ARTIFACT_BETA),
        ];
        common::player_mut(&mut g, Seat::Second).board =
            vec![unit(9003, common::QUICKBLADER, 4, 4, 1)];
    }
    play(&mut g, &db, CUT_OPEN);
    choose(&mut g, &db, Pick::Enemy(0));
    assert_eq!(g.player(Seat::Second).board.len(), 0, "dies to 6 damage");
    assert_eq!(g.player(Seat::First).ep, 2, "EP 1 → 2");

    // 2種類では回復しない。
    let mut g = setup(&db, &Setup::with_deck(&[CUT_OPEN], common::QUICKBLADER, 42));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.ep = 1;
        me.tally.artifacts_entered = vec![
            CardId::new(MYSTIC_ARTIFACT),
            CardId::new(DESTROY_ARTIFACT_ALPHA),
        ];
        common::player_mut(&mut g, Seat::Second).board =
            vec![unit(9003, common::QUICKBLADER, 4, 4, 1)];
    }
    play(&mut g, &db, CUT_OPEN);
    choose(&mut g, &db, Pick::Enemy(0));
    assert_eq!(g.player(Seat::First).ep, 1, "no recovery with two kinds");

    // EPが2でも超えない。
    let mut g = setup(&db, &Setup::with_deck(&[CUT_OPEN], common::QUICKBLADER, 42));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.ep = 2;
        me.tally.artifacts_entered = vec![
            CardId::new(MYSTIC_ARTIFACT),
            CardId::new(DESTROY_ARTIFACT_ALPHA),
            CardId::new(DESTROY_ARTIFACT_BETA),
        ];
        common::player_mut(&mut g, Seat::Second).board =
            vec![unit(9003, common::QUICKBLADER, 4, 4, 1)];
    }
    play(&mut g, &db, CUT_OPEN);
    choose(&mut g, &db, Pick::Enemy(0));
    assert_eq!(g.player(Seat::First).ep, 2, "EP does not exceed 2");
}

/// 進化後の(card:90001110) のコピーは場に出たターンから相手のフォロワーを攻撃できる 《カードQ&A:10272120#1》。
/// 超進化後のコピーには超進化のルールも適用される 《カードQ&A:10272120#2》。
#[test]
fn akim_copies_of_evolved_goblins_have_the_evolution_rules() {
    let db = common::card_db();
    for evolution in [Evolution::Evolved, Evolution::SuperEvolved] {
        let mut g = setup(&db, &Setup::evolvable(&[AKIM], 5));
        let mut goblin = unit(700, 90001110, 3, 4, 0);
        goblin.evolution = evolution;
        common::player_mut(&mut g, Seat::Second).board = vec![goblin];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Evolve { unit: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        let attack = Action::Attack {
            attacker: 1,
            target: Target::Follower(0),
        };
        common::player_mut(&mut g, Seat::Second).board =
            vec![unit(701, common::QUICKBLADER, 2, 1, 0)];
        assert!(g.legal_actions(&db).contains(&attack), "{evolution:?}");
        let life = g.player(Seat::Second).life;
        g.step(&db, attack).unwrap();
        let copy = &g.player(Seat::First).board[1];
        assert_eq!(copy.evolution, evolution);
        // 超進化のルール：自分のターン中は受けるダメージが0で、能力で破壊されない。攻撃でフォロワーを破壊すると相手のリーダーに1ダメージ。
        let (taken, knockout) = match evolution {
            Evolution::SuperEvolved => (0, 1),
            _ => (2, 0),
        };
        assert_eq!(copy.life, 4 - taken, "{evolution:?}");
        assert_eq!(g.player(Seat::Second).life, life - knockout);

        // (card:10151310) で選ぶと、超進化後のコピーだけが残る。
        common::player_mut(&mut g, Seat::Second).board =
            vec![unit(702, common::QUICKBLADER, 1, 1, 0)];
        let me = common::player_mut(&mut g, Seat::First);
        me.pp = 1;
        me.hand = vec![common::make_hand_card(800, 10151310)];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        let left = match evolution {
            Evolution::SuperEvolved => 2,
            _ => 1,
        };
        assert_eq!(g.player(Seat::First).board.len(), left, "{evolution:?}");
    }
}
