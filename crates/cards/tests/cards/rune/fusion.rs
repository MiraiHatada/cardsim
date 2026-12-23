//! 【融合】の素材を選ぶ順番を core が正規化しても、確定した後の盤面は変わらないことのテスト。
//!
//! 実カードで、素材の組をすべての順番で選んだときの盤面が組だけで決まることと、正規化した順番（合法手だけ）でもすべての組について同じ盤面に届くことを確かめる。
//! 順番は `Pending` の `picked` に直接書き込んでたどる。
//! 合法手は正規化した順番しか出さない。
//! 【融合】のコストと、素材を選び終える条件も確かめる。

use std::collections::BTreeSet;

use super::*;
use crate::common;

#[test]
fn every_fusion_order_reaches_the_same_board() {
    let db = common::card_db();
    for fuser in [SEFIE, COURTESAN] {
        let hand = [fuser, ANALYZE, ANCIENT, MYSTIC];
        let boards = boards_by_subset(&db, &hand, 0, &[1, 2, 3]);
        assert_eq!(
            boards.len(),
            7,
            "{fuser}: non-empty subsets of three materials"
        );
        let hashes: BTreeSet<u64> = boards.values().map(Game::state_hash).collect();
        assert_eq!(
            hashes.len(),
            7,
            "{fuser}: different subsets give different boards"
        );

        // 最初の素材を選ぶときは候補の全部が合法で、`Pick::Done` は無い。
        let mut g = setup(&db, &Setup::new(hand.to_vec(), 10));
        step(&mut g, &db, Action::Fuse { hand: 0 });
        assert_eq!(
            g.legal_actions(&db),
            vec![
                Action::Choose(Pick::Hand(1)),
                Action::Choose(Pick::Hand(2)),
                Action::Choose(Pick::Hand(3)),
            ],
            "{fuser}"
        );
    }
}

// 《文面:10933110》
// 超進化時は【融合】していたときだけ働く。
#[test]
fn courtesan_super_evolve_needs_fusion() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![COURTESAN, QUICKBLADER], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![unit(9001, IMMERSIVE_SUBJECT, 2, 2, Keywords::NONE, 1)];
        me.turns_taken = 7;
        me.sep = 2;
    }
    step(&mut g, &db, Action::Fuse { hand: 0 });
    let material = hand_index(&g, QUICKBLADER);
    // 素材が他に無いので、選ぶと【融合】は自動で終わる（選べる素材が無くなれば閉じる）。
    step(&mut g, &db, Action::Choose(Pick::Hand(material)));
    let slot = hand_index(&g, COURTESAN);
    step(&mut g, &db, Action::Play { hand: slot });
    step(&mut g, &db, Action::SuperEvolve { unit: 1 });
    step(&mut g, &db, Action::Choose(Pick::Ally(0)));
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::DRAIN),
        "fusion gave it drain"
    );

    // 【融合】していなければ、選ぶ操作が出ない（条件は続く「1枚を選ぶ」にも掛かる）。
    let mut g = setup(&db, &Setup::main(vec![COURTESAN], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![unit(9001, IMMERSIVE_SUBJECT, 2, 2, Keywords::NONE, 1)];
        me.turns_taken = 7;
        me.sep = 2;
    }
    let slot = hand_index(&g, COURTESAN);
    step(&mut g, &db, Action::Play { hand: slot });
    step(&mut g, &db, Action::SuperEvolve { unit: 1 });
    assert_eq!(
        g.phase,
        Phase::Main(Seat::First),
        "no fusion, so it cannot choose"
    );
    assert!(
        !g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::DRAIN),
        "no drain without fusion"
    );
}

// 残りPPが2未満でも融合はできるが、(card:10931110) は出ず、PPも消費しない [rule:fusion.extra-pp-cost] [rule:fusion.pp-one-not-spent]。
#[test]
fn sefie_fusion_needs_two_pp() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![SEFIE, QUICKBLADER], 10));
    common::player_mut(&mut g, Seat::First).pp = 1;

    step(&mut g, &db, Action::Fuse { hand: 0 });
    let material = hand_index(&g, QUICKBLADER);
    // 素材が他に無いので、選ぶと【融合】は自動で終わる（選べる素材が無くなれば閉じる）。
    step(&mut g, &db, Action::Choose(Pick::Hand(material)));

    let me = g.player(Seat::First);
    assert!(me.board.is_empty(), "not enough PP, so no subject");
    assert_eq!(me.pp, 1, "the remaining 1 is not spent");
}

// エクストラPPを有効にして2以上にすれば出る [rule:fusion.extra-pp-cost]。
#[test]
fn sefie_fusion_spends_an_armed_extra_pp() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![SEFIE, QUICKBLADER], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.pp = 1;
        me.extra_pp = true;
        me.extra_pp_armed = true;
    }

    step(&mut g, &db, Action::Fuse { hand: 0 });
    let material = hand_index(&g, QUICKBLADER);
    // 素材が他に無いので、選ぶと【融合】は自動で終わる（選べる素材が無くなれば閉じる）。
    step(&mut g, &db, Action::Choose(Pick::Hand(material)));

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(IMMERSIVE_SUBJECT));
    assert_eq!(me.pp, 0);
    assert!(!me.extra_pp, "the extra PP right is spent");
    assert!(!me.extra_pp_armed);
}

// 【融合】してもスペルブーストは進まない [rule:fusion.no-spellboost]。
#[test]
fn fusion_does_not_spellboost_the_hand() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::main(vec![SEFIE, QUICKBLADER, BLAZE, WISDOM], 10),
    );
    step(&mut g, &db, Action::Fuse { hand: 0 });
    let material = hand_index(&g, QUICKBLADER);
    step(&mut g, &db, Action::Choose(Pick::Hand(material)));
    step(&mut g, &db, Action::Choose(Pick::Done));
    assert_eq!(
        hand_card(&g, BLAZE).state().spellboosts,
        0,
        "fusion is not a spell play"
    );

    // スペルをプレイすれば1回進む（回数を数えていることの確認）。
    let wisdom = hand_index(&g, WISDOM);
    step(&mut g, &db, Action::Play { hand: wisdom });
    assert_eq!(hand_card(&g, BLAZE).state().spellboosts, 1);
}
