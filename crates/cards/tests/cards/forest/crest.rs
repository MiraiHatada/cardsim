//! クレスト：リーダーが持つ能力。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10412310》
//
// 《文面:10412312》
#[test]
fn kiraboshi_creates_a_crest_at_combo_five() {
    let db = card_db();

    // 【コンボ_5】に届かなければクレストを持たない。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, KIRABOSHI);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 3);
        assert!(game.player(Seat::First).leader_area.crests.is_empty());
    }

    // 【コンボ_5】を満たすとクレストを持ち、次のターン開始時にカウントダウンが0になって【ラストワード】が働く。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 4;
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, KIRABOSHI);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 3);
        let me = game.player(Seat::First);
        assert_eq!(me.leader_area.crests.len(), 1);
        assert_eq!(me.leader_area.crests[0].card, CardId::new(KIRABOSHI_CREST));
        assert_eq!(me.leader_area.crests[0].countdown, Some(1));

        // 自分のターンを終了する。
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::First).leader_area.crests.len(), 1);

        // 相手のターンを終了し、自分のターン開始でカウントダウンが0になって【ラストワード】が働く。
        game.step(&db, Action::EndTurn).unwrap();
        assert!(game.player(Seat::First).leader_area.crests.is_empty());
        assert_eq!(game.player(Seat::Second).life, 19); // 20 - 1 = 19
        assert!(
            game.player(Seat::First)
                .hand
                .iter()
                .any(|h| h.card() == CardId::new(KIRABOSHI))
        );
    }
}

// 《文面:10712310》
//
// 《文面:10712312》
#[test]
fn anxiety_reduction_creates_a_crest_at_combo_three() {
    let db = card_db();

    // 【コンボ_3】に届かなければ1回復だけで、クレストを持たない。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).life = 15;
        give_hand(&mut game, Seat::First, ANXIETY_REDUCTION);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.player(Seat::First).life, 16);
        assert!(game.player(Seat::First).leader_area.crests.is_empty());
    }

    // 【コンボ_3】を満たすと1回復してクレストを持ち、次のターン開始で(card:10713310) が手札に加わる。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 2;
        common::player_mut(&mut game, Seat::First).life = 15;
        give_hand(&mut game, Seat::First, ANXIETY_REDUCTION);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.player(Seat::First).life, 16);
        let me = game.player(Seat::First);
        assert_eq!(me.leader_area.crests.len(), 1);
        assert_eq!(me.leader_area.crests[0].card, CardId::new(ANXIETY_CREST));

        // ターンを進める。
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();

        assert!(game.player(Seat::First).leader_area.crests.is_empty());
        assert!(
            game.player(Seat::First)
                .hand
                .iter()
                .any(|h| h.card() == CardId::new(MALICE_EXPANSION))
        );
    }
}

// 《文面:10713310》
//
// 《文面:10713312》
#[test]
fn malice_expansion_creates_a_crest_at_combo_three() {
    let db = card_db();

    // 【コンボ_3】に届かなければ2ダメージだけで、クレストを持たない。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, MALICE_EXPANSION);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 3);
        assert!(game.player(Seat::First).leader_area.crests.is_empty());
    }

    // 【コンボ_3】を満たすと2ダメージを与えてクレストを持ち、次のターン開始で(card:10712310) が手札に加わる。
    {
        let mut game = setup_game(&db);
        common::player_mut(&mut game, Seat::First).combo = 2;
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 5, 5);
        give_hand(&mut game, Seat::First, MALICE_EXPANSION);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        assert_eq!(game.player(Seat::Second).board[0].life, 3);
        let me = game.player(Seat::First);
        assert_eq!(me.leader_area.crests.len(), 1);
        assert_eq!(me.leader_area.crests[0].card, CardId::new(MALICE_CREST));

        // ターンを進める。
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();

        assert!(game.player(Seat::First).leader_area.crests.is_empty());
        assert!(
            game.player(Seat::First)
                .hand
                .iter()
                .any(|h| h.card() == CardId::new(ANXIETY_REDUCTION))
        );
    }
}

/// 《文面:10114110》
///
/// 《文面:10114112》
///
/// 進化で出る(card:90011110) 3枚が【疾走】を持つ。
#[test]
fn aria_crest_gives_fairies_storm() {
    let db = card_db();
    let mut g = setup_hand(&db, &[ARIA], 6);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(has_crest(&g, ARIA_CREST), "the fanfare gives the crest");
    assert_eq!(
        g.player(Seat::First).leader_area.crests[0].countdown,
        None,
        "the crest has no countdown"
    );

    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 4, "three fairies on evolve");
    for u in &me.board[1..] {
        assert_eq!(u.card, CardId::new(FAIRY));
        assert!(
            u.keywords.contains(Keywords::STORM),
            "the crest gives storm"
        );
    }
}

/// (card:10114112) をすでに持っているとき、2つ目のクレストは持たない《カードQ&A:10114110》。
#[test]
fn aria_does_not_stack_a_second_crest() {
    let db = card_db();
    let mut g = setup_hand(&db, &[ARIA], 6);
    hold_crest(&mut g, Seat::First, ARIA_CREST, None);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).leader_area.crests.len(),
        1,
        "does not gain a second crest"
    );
}

/// 《文面:10214112》
///
/// 次の自分のターン開始時に手札に加わる。
#[test]
fn titania_crest_adds_a_fairy_at_turn_start() {
    let db = card_db();
    let mut g = setup_hand(&db, &[], 0);
    hold_crest(&mut g, Seat::First, TITANIA_CREST, None);
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    assert!(
        hand_ids(&g, Seat::First).contains(&FAIRY),
        "a fairy is added at turn start"
    );
}

/// 《文面:10314112》
///
/// 場に出たフォロワーが-1/-1、カウントダウンはターン開始時に減る。
#[test]
fn kururu_crest_weakens_entering_followers() {
    let db = card_db();
    let mut g = setup_hand(&db, &[GENTLE_TRENT], 4);
    hold_crest(&mut g, Seat::First, KURURU_CREST, Some(2));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.board[0].atk, me.board[0].life), (3, 3), "-1/-1");
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        g.player(Seat::First).leader_area.crests[0].countdown,
        Some(1),
        "one less at the start of the own turn"
    );
}

/// (card:10114110) のクレストは妖精でないフォロワーには働かない（条件の裏側）。
#[test]
fn aria_crest_ignores_non_fairy_followers() {
    let db = card_db();
    let mut g = setup_hand(&db, &[GENTLE_TRENT], 4);
    hold_crest(&mut g, Seat::First, ARIA_CREST, None);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        !g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::STORM),
        "no storm because it is not a fairy"
    );
}

/// 《文面:10314110》
///
/// クレストは相手に渡り、自分のフォロワーは弱くならない。
#[test]
fn kururu_gives_the_crest_to_the_opponent() {
    let db = card_db();
    let mut g = setup_hand(&db, &[KURURU, GENTLE_TRENT], 8);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let crests = &g.player(Seat::Second).leader_area.crests;
    assert_eq!(crests.len(), 1, "the opponent holds it");
    assert_eq!(crests[0].card, CardId::new(KURURU_CREST));
    assert_eq!(crests[0].countdown, Some(2), "countdown 2");
    assert!(
        g.player(Seat::First).leader_area.crests.is_empty(),
        "the own player does not hold it"
    );
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        stats(&g, Seat::First),
        vec![(4, 6), (4, 4)],
        "the crest belongs to the opponent, so the own follower is not weakened (only the +3/+3 from super evolve)"
    );
}

/// 《文面:10313110》
///
/// 《文面:10414122》
///
/// クレストの進化は1枚目のコピーの「これが場に出たとき」より先に積まれる 《FAQ:bf7m_i6su》。
/// 進化するのは最初に場に出た(card:10313110) 1体だけ。
/// 最初のコピーは進化前の4/6をコピーするので、並びは6/8（進化）、4/5、4/4 … と場の上限まで。
#[test]
fn unkilling_unity_evolves_only_the_first_with_the_yuel_crest() {
    let db = card_db();
    let mut g = setup_hand(&db, &[UNKILLING_UNITY], 9);
    hold_crest(&mut g, Seat::First, YUELSOCIE_CREST, Some(4));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let board = &g.player(Seat::First).board;
    assert_eq!(board.len(), 5);
    assert_eq!(
        board[0].evolution,
        Evolution::Evolved,
        "only the first one evolves"
    );
    assert!(
        board[1..].iter().all(|u| u.evolution == Evolution::None),
        "the copies do not evolve"
    );
    assert_eq!(
        stats(&g, Seat::First),
        vec![(6, 8), (4, 5), (4, 4), (4, 3), (4, 2)],
        "the first copy is made from the 4/6 before evolving"
    );
}

// 《文面:10714120》
#[test]
fn deer_king_damages_at_turn_end_and_creates_a_crest() {
    let db = card_db();

    // 【ファンファーレ】で(card:90011310) が2枚手札に加わる。
    // 自分のターンが終わるとき、相手のフォロワーへ攻撃力ぶんの5点を割りふる。
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::Second, 201, QUICKBLADER, 1, 2);
        add_follower(&mut game, Seat::Second, 202, QUICKBLADER, 1, 2);
        add_follower(&mut game, Seat::Second, 203, QUICKBLADER, 1, 2);

        give_hand(&mut game, Seat::First, DEER_KING);
        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let me = game.player(Seat::First);
        assert_eq!(me.hand.len(), 2);
        assert_eq!(me.hand[0].card(), CardId::new(FOREST_MYSTERY));
        assert_eq!(me.hand[1].card(), CardId::new(FOREST_MYSTERY));

        // ターン終了
        game.step(&db, Action::EndTurn).unwrap();

        let opp = game.player(Seat::Second);
        // 5ダメージの割りふり。201（体力2）と202（体力2）は破壊され、203（体力2）は残り1。
        assert_eq!(opp.board.len(), 1);
        assert_eq!(opp.board[0].id.0, test_id(203).0);
        assert_eq!(opp.board[0].life, 1);
    }

    // 《文面:10714122》
    {
        let mut game = setup_game(&db);
        add_follower(&mut game, Seat::First, 101, DEER_KING, 5, 5);

        // 超進化する。
        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        assert!(
            game.player(Seat::First)
                .leader_area
                .crests
                .iter()
                .any(|c| c.card == CardId::new(DEER_KING_CREST))
        );

        // 【コンボ】2でターン終了しても増えない。
        common::player_mut(&mut game, Seat::First).combo = 2;
        let hand_len = game.player(Seat::First).hand.len();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::First).hand.len(), hand_len);

        // 相手のターンを終了して自分のターンに戻す。
        game.step(&db, Action::EndTurn).unwrap();

        // 【コンボ】3でターン終了すると(card:90011310) が1枚増える。
        common::player_mut(&mut game, Seat::First).combo = 3;
        let hand_len = game.player(Seat::First).hand.len();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::First).hand.len(), hand_len + 1);
        assert_eq!(
            game.player(Seat::First).hand.last().unwrap().card(),
            CardId::new(FOREST_MYSTERY)
        );
    }
}

/// 《文面:10414122》
///
/// (card:10412110) が自分の効果で手札に戻っても、クレストは「ターンごとに1回」を使う [rule:play.follower-played-gone]。
/// 続けてプレイした(card:10113110) は進化しない。
/// 場に残るフォロワーを先にプレイすれば、そのフォロワーは進化する。
#[test]
fn yuell_socie_crest_uses_its_once_per_turn_when_the_played_follower_leaves() {
    let db = card_db();

    // 【エンハンス_8】で(card:10412110) が(card:10001110) を出し、自身が手札に戻る。
    {
        let mut g = setup_hand(&db, &[CHLOE, UNYIELDING_FIGHTER, LILY], 10);
        hold_crest(&mut g, Seat::First, YUELSOCIE_CREST, Some(4));
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(g.phase, Phase::Choosing(Seat::First));
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        assert_eq!(
            board_cards(&g, Seat::First),
            vec![UNYIELDING_FIGHTER],
            "the chosen follower enters and Chloe returns to hand"
        );
        assert!(hand_ids(&g, Seat::First).contains(&CHLOE));
        assert!(
            g.player(Seat::First).leader_area.crests[0].once_used,
            "the crest spent its once-per-turn even though its subject left"
        );

        play(&mut g, &db, LILY);
        let board = &g.player(Seat::First).board;
        assert_eq!(
            board[0].evolution,
            Evolution::None,
            "the fighter did not evolve"
        );
        assert_eq!(
            board[1].evolution,
            Evolution::None,
            "Lilia does not evolve because the crest already used its once-per-turn"
        );
    }

    // (card:10412110) の代わりにふつうのフォロワーを先にプレイすれば、それが進化する。
    {
        let mut g = setup_hand(&db, &[QUICKBLADER, LILY], 10);
        hold_crest(&mut g, Seat::First, YUELSOCIE_CREST, Some(4));
        play(&mut g, &db, QUICKBLADER);
        let board = &g.player(Seat::First).board;
        assert_eq!(
            board[0].evolution,
            Evolution::Evolved,
            "the crest evolves the played follower"
        );
    }
}

// 《文面:11012310》
//
// 《文面:11012312》
#[test]
fn beast_memoir_summons_evidence_and_the_crest_summons_a_rat_at_turn_start() {
    let db = card_db();
    let mut game = setup_game(&db);
    give_hand(&mut game, Seat::First, BEAST_MEMOIR);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(DIVINE_EVIDENCE));
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(
        me.leader_area.crests[0].card,
        CardId::new(BEAST_MEMOIR_CREST)
    );
    assert_eq!(me.leader_area.crests[0].countdown, Some(2));

    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();

    let me = game.player(Seat::First);
    assert_eq!(me.leader_area.crests[0].countdown, Some(1));
    assert!(
        me.board.iter().any(|u| u.card == CardId::new(CURIOUS_RAT)),
        "the crest summons the rat at the start of the turn"
    );
}

// 《文面:11111310》
//
// 《文面:11111312》
#[test]
fn scale_spread_lowers_enemy_life_on_its_owners_two_turn_ends() {
    let db = card_db();
    let mut g = setup_hand(&db, &[11111310], 7);
    add_follower(&mut g, Seat::First, 701, QUICKBLADER, 1, 9);
    add_follower(&mut g, Seat::Second, 801, QUICKBLADER, 3, 12);
    add_follower(&mut g, Seat::Second, 802, QUICKBLADER, 3, 5);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(stats(&g, Seat::Second), [(3, 12), (3, 5)]);

    end_turn(&mut g, &db);
    assert_eq!(stats(&g, Seat::Second), [(3, 7)], "a 3/5 follower dies");
    assert_eq!(stats(&g, Seat::First), [(1, 9)]);

    step(&mut g, &db, Action::EndTurn);
    assert_eq!(
        stats(&g, Seat::Second),
        [(3, 7)],
        "not at the enemy turn end"
    );
    end_turn(&mut g, &db);
    assert_eq!(stats(&g, Seat::Second), [(3, 2)]);

    step(&mut g, &db, Action::EndTurn);
    assert!(g.player(Seat::First).leader_area.crests.is_empty());
}

/// (card:10813310) の+1/+1が先に働き、(card:10314112) の-1/-1が次に働く 《FAQ:6nbopbk97ngm》。
/// 1/1で出たフォロワーはどちらも1/1で場に残る。
#[test]
fn water_mirror_buff_works_before_the_kururu_crest() {
    let db = card_db();
    let mut g = setup_hand(&db, &[10813310], 5);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER, common::KNIGHT]);
    hold_crest(&mut g, Seat::First, KURURU_CREST, Some(2));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let stats: Vec<(i32, i32)> = g
        .player(Seat::First)
        .board
        .iter()
        .map(|u| (u.atk, u.life))
        .collect();
    assert_eq!(stats, vec![(1, 1), (1, 1)]);
}
