//! 場に出す効果と、カードのコピー。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10512110》
#[test]
fn budding_buddies_summons_and_evolves_at_combo_five() {
    let db = card_db();

    // 【コンボ_5】に届かなければ召喚も進化もしない。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, BUDDING_BUDDIES);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let board = &game.player(Seat::First).board;
        assert_eq!(board.len(), 1);
        assert_eq!(board[0].evolution, Evolution::None);
    }

    // 【コンボ_5】を満たすと召喚し、両方が進化する。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 4;
        give_hand(&mut game, Seat::First, BUDDING_BUDDIES);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let board = &game.player(Seat::First).board;
        assert_eq!(board.len(), 2);
        assert_eq!(board[0].card, CardId::new(BUDDING_BUDDIES));
        assert_eq!(board[0].evolution, Evolution::Evolved);
        assert_eq!(board[1].card, CardId::new(BUDDING_BUDDIES));
        assert_eq!(board[1].evolution, Evolution::Evolved);
    }
}

// 《文面:10611110》
#[test]
fn nurturing_woodsman_adds_and_summons_verdant_fairies() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, NURTURING_WOODSMAN);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.player(Seat::First).hand.len(), 1);
    assert_eq!(
        game.player(Seat::First).hand[0].card(),
        CardId::new(VERDANT_FAIRY)
    );

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 2);
    assert_eq!(
        game.player(Seat::First).board[1].card,
        CardId::new(VERDANT_FAIRY)
    );
}

// 《文面:10614110》
#[test]
fn ortenia_summons_fairies_and_destroys_on_super_evolve() {
    let db = card_db();
    let mut game = setup_game(&db);
    add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 2, 2);
    give_hand(&mut game, Seat::First, ORTENIA);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.player(Seat::First).board.len(), 4);
    assert_eq!(
        game.player(Seat::First).board[1].card,
        CardId::new(VERDANT_FAIRY)
    );
    assert_eq!(
        game.player(Seat::First).board[2].card,
        CardId::new(VERDANT_FAIRY)
    );
    assert_eq!(
        game.player(Seat::First).board[3].card,
        CardId::new(VERDANT_FAIRY)
    );

    // 超進化する。
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(game.player(Seat::Second).board.is_empty());
}

// 《文面:10811120》
#[test]
fn citrus_summons_two_fairies_and_again_on_evolve() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, CITRUS);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.player(Seat::First).board.len(), 3);
    assert_eq!(game.player(Seat::First).board[1].card, CardId::new(FAIRY));
    assert_eq!(game.player(Seat::First).board[2].card, CardId::new(FAIRY));

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 5);
}

// 《文面:10812120》
#[test]
fn lycoris_summons_mitzell() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, LYCORIS);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 2);
    assert_eq!(board[0].card, CardId::new(LYCORIS));
    assert_eq!(board[1].card, CardId::new(MITZELL));
}

// 《文面:10813110》
#[test]
fn mitsell_summons_lycoris_and_gives_barrier() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, MITZELL);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 2);
    assert_eq!(board[0].card, CardId::new(MITZELL));
    assert_eq!(board[1].card, CardId::new(LYCORIS));
    assert!(board[0].keywords.contains(Keywords::BARRIER));
    assert!(board[1].keywords.contains(Keywords::BARRIER));
}

// 《文面:10711110》
//
// コピーは手札での強化も引き継ぐ 《用語集:コピー》。
#[test]
fn growth_bear_copies_the_card_with_its_hand_buffs() {
    let db = card_db();

    // 手札で+1/+2されたまま出す。
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, GROWTH_BEAR);
    {
        let hand = &mut common::player_mut(&mut game, Seat::First).hand;
        hand[0].state_mut().atk_mod = 1;
        hand[0].state_mut().life_mod = 2;
    }
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 2, "one copy");
    assert_eq!(
        (me.board[0].atk, me.board[0].life),
        (7, 8),
        "this with +1/+2"
    );
    assert_eq!(
        (me.board[1].atk, me.board[1].life),
        (7, 8),
        "the copy keeps the same buffs"
    );

    // 強化が無ければ素の6/6のコピー。
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, GROWTH_BEAR);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert_eq!((me.board[0].atk, me.board[0].life), (6, 6));
    assert_eq!((me.board[1].atk, me.board[1].life), (6, 6));
}

/// 《文面:10111120》
///
/// 【ファンファーレ】で場に1枚出て手札に1枚加わり、進化でもう1枚ずつ増える。
#[test]
fn contact_fairy_brings_fairies_on_fanfare_and_evolve() {
    let db = card_db();
    let mut g = setup_hand(&db, &[CONTACT_FAIRY], 4);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2, "the body and a fairy on the board");
    assert_eq!(me.board[1].card, CardId::new(FAIRY));
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![FAIRY],
        "a fairy in the hand"
    );

    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3, "another one on evolve");
    assert!(me.board[1..].iter().all(|u| u.card == CardId::new(FAIRY)));
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![FAIRY, FAIRY],
        "another one in the hand"
    );
}

/// 《文面:10211310》
///
/// 場に3枚。
#[test]
fn forest_march_summons_three_trents() {
    let db = card_db();
    let mut g = setup_hand(&db, &[FOREST_MARCH], 7);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    assert!(me.board.iter().all(|u| u.card == CardId::new(GENTLE_TRENT)));
    assert!(me.board.iter().all(|u| (u.atk, u.life) == (4, 4)));
}

/// 《文面:10212110》
///
/// 場に2枚出る（出た2枚の【ファンファーレ】は働かない）。このカードは【守護】を持つ。
#[test]
fn ardent_elf_leoneel_summons_two_carbuncles() {
    let db = card_db();
    let mut g = setup_hand(&db, &[ARDENT_ELF_LEONEEL], 6);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    assert!(
        me.board[1..]
            .iter()
            .all(|u| u.card == CardId::new(BABY_CARBUNCLE))
    );
    assert!(me.board[0].keywords.contains(Keywords::WARD), "ward");
}

/// 《文面:10313110》
///
/// コピーはその時点のステータスをコピーするので4/6 → 4/5 → 4/4 … と場の上限（5枚）まで積み重なる 《FAQ:bf7m_i6su》。
/// コピーの「これが場に出たとき」も働く [rule:copy.self-to-board]。
#[test]
fn unkilling_unity_copies_itself_up_to_the_board_limit() {
    let db = card_db();
    let mut g = setup_hand(&db, &[UNKILLING_UNITY], 9);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        stats(&g, Seat::First),
        vec![(4, 6), (4, 5), (4, 4), (4, 3), (4, 2)],
        "up to the board limit of five; each copy gets -0/-1"
    );
}

// 《文面:10412110》
#[test]
fn chloe_enhances_to_put_a_follower_on_the_board() {
    let db = card_db();

    // PP 7では【エンハンス_8】が働かず、手札のフォロワーを選ばない。このカードは場に残る。
    {
        let mut game = setup_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 7;
        give_hand(&mut game, Seat::First, CHLOE);
        give_hand(&mut game, Seat::First, QUICKBLADER);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        // 選ぶ段階に入らず、メインフェイズのまま。
        assert_eq!(game.phase, Phase::Main(Seat::First));
        let me = game.player(Seat::First);
        assert_eq!(me.board.len(), 1);
        assert_eq!(me.board[0].card, CardId::new(CHLOE));
        assert_eq!(me.hand.len(), 1);
        assert_eq!(me.hand[0].card(), CardId::new(QUICKBLADER));
    }

    // PP 8では【エンハンス_8】が働く。手札のフォロワーを場に出し、このカードを手札に戻す。
    {
        let mut game = setup_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 8;
        give_hand(&mut game, Seat::First, CHLOE);
        give_hand(&mut game, Seat::First, QUICKBLADER);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));

        // 手札の(card:10021110) を選ぶ。
        game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

        let me = game.player(Seat::First);
        // (card:10021110) が場に出て、このカードが手札に戻る。
        assert_eq!(me.board.len(), 1);
        assert_eq!(me.board[0].card, CardId::new(QUICKBLADER));
        assert_eq!(me.hand.len(), 1);
        assert_eq!(me.hand[0].card(), CardId::new(CHLOE));
    }
}

#[test]
fn water_mirror_trust_summons_two_followers_and_buffs() {
    let db = card_db();

    let mut game = setup_game(&db);
    let deck = vec![
        common::deck_card(&mut game, GENTLE_TRENT),
        common::deck_card(&mut game, STRAY_BEASTMAN),
        common::deck_card(&mut game, STRAY_BEASTMAN),
        common::deck_card(&mut game, GOBLIN),
        common::deck_card(&mut game, GOBLIN),
    ];
    let me = common::player_mut(&mut game, Seat::First);
    me.deck = deck.into();
    add_follower(&mut game, Seat::First, 201, GOBLIN, 1, 2);

    give_hand(&mut game, Seat::First, WATER_MIRROR_TRUST);
    // 山札から出す2枚は値で選ぶ（山札は順の無い集まり）。
    let values = vec![
        cardsim_core::RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(STRAY_BEASTMAN),
            state: None,
        },
        cardsim_core::RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(GOBLIN),
            state: None,
        },
    ];
    common::deal(&mut game, &db, Action::Play { hand: 0 }, values);

    let me = game.player(Seat::First);
    // 元のフォロワー（1/2）とデッキから出た(card:10011120) 2/2・(card:90001110) 1/2の計3体が場にいる。
    // すべて+1/+1されている。
    assert_eq!(me.board.len(), 3);
    assert_eq!(me.board[0].card, CardId::new(GOBLIN));
    assert_eq!((me.board[0].atk, me.board[0].life), (2, 3));

    let summoned_cards: Vec<u32> = me.board[1..].iter().map(|u| u.card.raw()).collect();
    assert!(summoned_cards.contains(&STRAY_BEASTMAN));
    assert!(summoned_cards.contains(&GOBLIN));

    for u in &me.board[1..] {
        if u.card == CardId::new(STRAY_BEASTMAN) {
            assert_eq!((u.atk, u.life), (3, 3));
        } else if u.card == CardId::new(GOBLIN) {
            assert_eq!((u.atk, u.life), (2, 3));
        }
    }

    // デッキから出たカードの【ファンファーレ】は働かない。
    // (card:10011120) の【コンボ】+1は働かず、`combo` は(card:10813310) のプレイによる1だけ。
    assert_eq!(me.combo, 1);

    // デッキからは2種類が1枚ずつ出たので、残りは3枚。
    // (card:10011130) 1枚、(card:10011120) 1枚、(card:90001110) 1枚が残る。
    assert_eq!(me.deck.len(), 3);
    let mut deck: Vec<u32> = me.deck.iter().map(|d| d.card().raw()).collect();
    deck.sort_unstable();
    assert_eq!(
        deck,
        vec![STRAY_BEASTMAN, GENTLE_TRENT, GOBLIN],
        "the two copies of a card taken out of the deck keep the rest"
    );
}

#[test]
fn growth_bear_puts_out_another() {
    let db = card_db();
    let mut g = setup_hand(&db, &[GROWTH_BEAR], 8);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert!(me.board.iter().all(|u| u.card == CardId::new(GROWTH_BEAR)));
}

// 《文面:11011110》
#[test]
fn elegant_sitter_summons_evidence_and_heals_with_two_original_cost_one_cards() {
    let db = card_db();

    // 元のコスト1のカードが証拠の1枚だけなら回復しない。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).life = 15;
        give_hand(&mut game, Seat::First, ELEGANT_SITTER);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).board.len(), 2);
        assert_eq!(
            game.player(Seat::First).board[1].card,
            CardId::new(DIVINE_EVIDENCE)
        );

        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).life, 15);
    }

    // (card:11012110)（元のコスト1）がいれば、証拠と合わせて2枚になり2回復する。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).life = 15;
        add_follower(&mut game, Seat::First, 101, CURIOUS_RAT, 1, 1);
        give_hand(&mut game, Seat::First, ELEGANT_SITTER);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Evolve { unit: 1 }).unwrap();
        assert_eq!(game.player(Seat::First).life, 17);
    }
}

// 《文面:11011120》
#[test]
fn pack_servant_summons_two_copies_on_play_and_evolve() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, PACK_SERVANT);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 3);
    assert!(board[0].keywords.contains(Keywords::RUSH));

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 5);
}

// 《文面:11013110》
#[test]
fn partner_dog_summons_evidence_and_a_rat_on_evolve_with_two_original_cost_one_cards() {
    let db = card_db();

    // 証拠1枚だけでは足りない。
    {
        let mut game = setup_game(&db);
        give_hand(&mut game, Seat::First, PARTNER_DOG);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).board.len(), 2);
        assert!(
            game.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::STORM)
        );
        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).board.len(), 2);
    }

    // (card:11012110)がいれば、証拠と合わせて2枚になりネズミを出す。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::First, 101, CURIOUS_RAT, 1, 1);
        give_hand(&mut game, Seat::First, PARTNER_DOG);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Evolve { unit: 1 }).unwrap();
        let board = &game.player(Seat::First).board;
        assert_eq!(board.len(), 4);
        assert_eq!(board[3].card, CardId::new(CURIOUS_RAT));
    }
}

// 《文面:11014110》
#[test]
fn detective_noshe_summons_the_dog_and_the_rat_without_their_fanfares() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, DETECTIVE_NOSHE);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 3);
    assert_eq!(board[1].card, CardId::new(PARTNER_DOG));
    assert_eq!(board[2].card, CardId::new(CURIOUS_RAT));
    assert_eq!(
        (board[2].atk, board[2].life),
        (1, 1),
        "the rat counts no other cost-1 card"
    );
    assert!(
        board.iter().all(|u| u.card != CardId::new(DIVINE_EVIDENCE)),
        "the summoned dog's fanfare does not work"
    );
}

// 《文面:11112120》
#[test]
fn reindeer_mademoiselle_brings_a_snowman_only_when_enhanced() {
    let db = card_db();
    for (pp, board) in [(1, vec![11112120]), (2, vec![11112120, 90001120])] {
        let mut g = setup_hand(&db, &[11112120], pp);
        step(&mut g, &db, Action::Play { hand: 0 });
        assert_eq!(board_cards(&g, Seat::First), board, "pp {pp}");
    }
}

// 《文面:11113110》
#[test]
fn icy_lily_sharpens_arriving_snowmen_and_hands_over_two_more() {
    let db = card_db();
    let mut g = setup_hand(&db, &[11113110, QUICKBLADER], 10);
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Play { hand: 0 });
    // スノーマンフォロワーだけが強化される。
    assert_eq!(stats(&g, Seat::First), [(1, 3), (2, 1), (1, 1)]);
    assert!(
        g.player(Seat::First).board[1]
            .keywords
            .contains(cardsim_core::Keywords::RUSH)
    );

    step(&mut g, &db, Action::Evolve { unit: 0 });
    assert_eq!(hand_ids(&g, Seat::First), [90001140, 90001130]);
    step(&mut g, &db, Action::Play { hand: 0 });
    let wild = &g.player(Seat::First).board[3];
    assert_eq!((wild.card.raw(), wild.atk, wild.life), (90001140, 3, 1));
}

/// (card:10412110) が場の最後の空きを埋めると、選んだ(card:10001130) は場に出ず、プレイしたカードは手札に戻る 《カードQ&A:10412110》。
#[test]
fn chloe_returns_without_the_follower_when_the_board_is_full() {
    let db = card_db();
    let mut game = setup_game(&db);
    for i in 0..4 {
        add_follower(&mut game, Seat::First, 600 + i, QUICKBLADER, 1, 1);
    }
    common::player_mut(&mut game, Seat::First).pp = 8;
    give_hand(&mut game, Seat::First, CHLOE);
    give_hand(&mut game, Seat::First, 10001130);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 4);
    assert!(me.board.iter().all(|u| u.card == CardId::new(QUICKBLADER)));
    assert!(me.hand.iter().any(|h| h.card() == CardId::new(CHLOE)));
}
