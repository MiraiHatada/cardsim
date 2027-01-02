//! 【融合】。

use super::*;
use crate::common;
use crate::common::card_db;

/// (card:10071110) と(card:10072110) で2枚のコアを手札に加え、コアを融合する。
/// 融合した素材は墓場ではなく消滅へ行く。
#[test]
fn cat_and_whipper_bring_the_cores_and_the_cores_fuse() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(&[CAT, WHIPPER], 10));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![FUTURE_CORE, PAST_CORE]);
    let legal = g.legal_actions(&db);
    assert!(!legal.contains(&Action::Play { hand: 0 }), "not playable");
    assert!(legal.contains(&Action::Fuse { hand: 0 }));

    fuse(&mut g, &db, 0, &[1]);
    assert_eq!(hand_ids(&g, Seat::First), vec![ATTACK_ARTIFACT]);
    let me = g.player(Seat::First);
    assert_eq!(me.banished, vec![CardId::new(PAST_CORE)]);
    assert_eq!(me.cemetery, 0, "materials do not go to the cemetery");

    // (card:90071220) を(card:90071210) に融合すると、(card:90072120) になる。
    let mut g = setup(&db, &Setup::new(&[PAST_CORE, FUTURE_CORE], 10));
    let legal = g.legal_actions(&db);
    assert!(
        !legal.contains(&Action::Play { hand: 0 }),
        "past core is not playable"
    );
    assert!(
        legal.contains(&Action::Fuse { hand: 0 }),
        "past core can fuse"
    );
    fuse(&mut g, &db, 0, &[1]);
    assert_eq!(hand_ids(&g, Seat::First), vec![CASTLE_ARTIFACT]);
}

/// 《文面:90072110》
///
/// 融合した素材のコストの合計で変身先が決まる [rule:fusion.material-cost]。
#[test]
fn attack_artifact_transforms_by_the_fused_cost_total() {
    let db = common::card_db();
    for (materials, cards, result) in [
        (
            &[1usize][..],
            &[ATTACK_ARTIFACT, ANALYZE_ARTIFACT][..],
            DESTROY_ARTIFACT_ALPHA,
        ),
        (
            &[1, 2][..],
            &[ATTACK_ARTIFACT, ANALYZE_ARTIFACT, ANCIENT_ARTIFACT][..],
            DESTROY_ARTIFACT_BETA,
        ),
        (
            &[1][..],
            &[ATTACK_ARTIFACT, MYSTIC_ARTIFACT][..],
            DESTROY_ARTIFACT_GAMMA,
        ),
    ] {
        let mut g = setup(&db, &Setup::new(cards, 10));
        fuse(&mut g, &db, 0, materials);
        assert_eq!(
            hand_ids(&g, Seat::First),
            vec![result],
            "materials {cards:?}"
        );
    }
}

/// 《文面:90073110》
///
/// 1種類だけでは変身せず、`DESTROY_ARTIFACT_BETA` と `DESTROY_ARTIFACT_GAMMA` の2種類で `OMEGA` になる [rule:fusion.kinds]。融合は1ターンに1回。
/// βを融合して次のターンにγを融合しても変身する 《カードQ&A:90073110》。
#[test]
fn alpha_becomes_omega_after_beta_and_gamma_over_two_turns() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::new(
            &[
                DESTROY_ARTIFACT_ALPHA,
                DESTROY_ARTIFACT_BETA,
                DESTROY_ARTIFACT_GAMMA,
            ],
            10,
        ),
    );
    fuse(&mut g, &db, 0, &[1]);
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![DESTROY_ARTIFACT_ALPHA, DESTROY_ARTIFACT_GAMMA],
        "one kind fused: still α"
    );
    assert!(
        !g.legal_actions(&db).contains(&Action::Fuse { hand: 0 }),
        "once per turn"
    );
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    let at = hand_ids(&g, Seat::First)
        .iter()
        .position(|&c| c == DESTROY_ARTIFACT_ALPHA)
        .unwrap();
    let gamma = hand_ids(&g, Seat::First)
        .iter()
        .position(|&c| c == DESTROY_ARTIFACT_GAMMA)
        .unwrap();
    fuse(&mut g, &db, at, &[gamma]);
    assert!(
        hand_ids(&g, Seat::First).contains(&OMEGA),
        "β and γ fused: Ω"
    );
}

/// 《文面:90073110》
///
/// 素材の条件がある【融合】。`DESTROY_ARTIFACT_BETA` が2枚あってもよい。同じ組なら、選ぶ順番を変えても盤面は同じ。
#[test]
fn a_material_condition_keeps_the_same_board_in_every_order() {
    let db = common::card_db();
    let hand = [
        DESTROY_ARTIFACT_ALPHA,
        DESTROY_ARTIFACT_BETA,
        DESTROY_ARTIFACT_GAMMA,
        DESTROY_ARTIFACT_BETA,
    ];
    let boards = boards_by_subset(&db, &hand, 0, &[1, 2, 3]);
    assert_eq!(boards.len(), 7, "non-empty subsets of three materials");
    let hand_of = |subset: &[usize]| -> Vec<u32> {
        boards[&subset.to_vec()]
            .player(Seat::First)
            .hand
            .iter()
            .map(|h| h.card().raw())
            .collect()
    };
    assert_eq!(
        hand_of(&[1, 2]),
        vec![OMEGA, DESTROY_ARTIFACT_BETA],
        "fusing beta and gamma gives omega"
    );
    assert_eq!(
        hand_of(&[2, 3]),
        vec![OMEGA, DESTROY_ARTIFACT_BETA],
        "omega in either order"
    );
    assert_eq!(
        hand_of(&[1, 3]),
        vec![DESTROY_ARTIFACT_ALPHA, DESTROY_ARTIFACT_GAMMA],
        "two beta alone do not transform"
    );

    // 素材の条件（`DESTROY_ARTIFACT_BETA` と `DESTROY_ARTIFACT_GAMMA`）に適合しないカードは候補にならない。
    let mut g = setup(&db, &Setup::new(&hand, 10));
    g.step(&db, Action::Fuse { hand: 0 }).expect("fuse");
    let legal = g.legal_actions(&db);
    assert!(
        !legal.contains(&Action::Choose(Pick::Hand(0))),
        "alpha itself is not a material"
    );
    assert_eq!(
        legal,
        vec![
            Action::Choose(Pick::Hand(1)),
            Action::Choose(Pick::Hand(2)),
            Action::Choose(Pick::Hand(3)),
        ],
        "only beta and gamma"
    );
}

/// 《文面:10173210》
///
/// (card:90071210) に(card:90071220) を融合すると、2ダメージが働く。
#[test]
fn artillery_damages_when_the_owner_fuses() {
    let db = card_db();
    let mut g = setup(&db, &Setup::evolvable(&[ARTILLERY, PAST_CORE], 5));
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 5, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![PAST_CORE, FUTURE_CORE],
        "the fanfare adds the future core"
    );

    // (card:90071210) に(card:90071220) を融合する。
    g.step(&db, Action::Fuse { hand: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        3,
        "2 damage when fused"
    );
}

/// 融合しなければ2ダメージは働かない。
#[test]
fn artillery_does_not_work_without_a_fusion() {
    let db = card_db();
    let mut g = setup(&db, &Setup::evolvable(&[ARTILLERY], 5));
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 5, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 5, "no fusion");
}

/// 《文面:11072110》
///
/// アミュレットを融合すると相手のフォロワー全体に1点。
#[test]
fn capitalist_damages_all_enemies_when_an_amulet_is_fused() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(&[OBLIVIATION_CAPITALIST, DESTRUCTION_ARM, CLUE], 10),
    );
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 1, 5, 0),
        unit(701, common::QUICKBLADER, 1, 5, 0),
    ];
    play(&mut g, &db, OBLIVIATION_CAPITALIST);
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![DESTRUCTION_ARM, CLUE, CLUE, CLUE],
        "the fanfare adds two clues to the one already in hand"
    );

    let target = hand_index(&g, DESTRUCTION_ARM);
    let material = hand_index(&g, CLUE);
    fuse(&mut g, &db, target, &[material]);

    let opp = g.player(Seat::Second);
    assert_eq!((opp.board[0].life, opp.board[1].life), (4, 4));
}

/// アミュレットではないカードの融合では、(card:11072110) は働かない。
#[test]
fn capitalist_ignores_a_follower_material() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(
            &[OBLIVIATION_CAPITALIST, ATTACK_ARTIFACT, ANALYZE_ARTIFACT],
            10,
        ),
    );
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 5, 0)];
    play(&mut g, &db, OBLIVIATION_CAPITALIST);

    let target = hand_index(&g, ATTACK_ARTIFACT);
    let material = hand_index(&g, ANALYZE_ARTIFACT);
    fuse(&mut g, &db, target, &[material]);

    assert_eq!(g.player(Seat::Second).board[0].life, 5);
}

/// (card:11072110) の【進化時】は、デッキの【融合】持ちを1枚だけ引く。
#[test]
fn capitalist_evolve_draws_one_card_with_fusion() {
    let db = card_db();
    let mut g = setup(&db, &Setup::evolvable(&[OBLIVIATION_CAPITALIST], 10));
    let d = deck_from(&mut g, &[common::QUICKBLADER, FUTURE_CORE, PAST_CORE]);
    common::player_mut(&mut g, Seat::First).deck = d.into();
    play(&mut g, &db, OBLIVIATION_CAPITALIST);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let fusion_in_hand = hand_ids(&g, Seat::First)
        .into_iter()
        .filter(|&c| c == FUTURE_CORE || c == PAST_CORE)
        .count();
    assert_eq!(fusion_in_hand, 1, "exactly one fusion card is drawn");
    let fusion_in_deck = common::deck_ids(&g.player(Seat::First).deck)
        .into_iter()
        .filter(|&c| c == FUTURE_CORE || c == PAST_CORE)
        .count();
    assert_eq!(fusion_in_deck, 1, "the other fusion card stays in the deck");
    assert!(
        !hand_ids(&g, Seat::First).contains(&common::QUICKBLADER),
        "the plain follower stays in the deck"
    );
}

/// 《文面:11072310》
///
/// アミュレットを融合すると(card:90001210) が場に出て、4ではなく8ダメージ。
#[test]
fn destruction_arm_deals_eight_after_fusing_an_amulet() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[DESTRUCTION_ARM, CLUE], 5));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 1, 10, 0),
        unit(701, common::QUICKBLADER, 1, 10, 0),
    ];
    fuse(&mut g, &db, 0, &[1]);
    assert_eq!(board_ids(&g, Seat::First), vec![CLUE]);

    play(&mut g, &db, DESTRUCTION_ARM);
    let opp = g.player(Seat::Second);
    assert_eq!((opp.board[0].life, opp.board[1].life), (2, 2));
}

#[test]
fn destruction_arm_deals_four_without_fusion() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[DESTRUCTION_ARM], 5));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 1, 10, 0),
        unit(701, common::QUICKBLADER, 1, 10, 0),
    ];
    play(&mut g, &db, DESTRUCTION_ARM);
    let opp = g.player(Seat::Second);
    assert_eq!((opp.board[0].life, opp.board[1].life), (6, 6));
}

/// 《文面:11073110》
///
/// アミュレットを融合すると、相手のフォロワー1枚を破壊し、リーダーを2回復する。
#[test]
fn gentleman_destroys_a_follower_and_heals_when_an_amulet_is_fused() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(&[OBLIVIATION_GENTLEMAN, DESTRUCTION_ARM, CLUE], 10),
    );
    common::player_mut(&mut g, Seat::First).life = 10;
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 5, 0)];
    play(&mut g, &db, OBLIVIATION_GENTLEMAN);

    let target = hand_index(&g, DESTRUCTION_ARM);
    let material = hand_index(&g, CLUE);
    fuse(&mut g, &db, target, &[material]);

    assert!(g.player(Seat::Second).board.is_empty());
    assert_eq!(g.player(Seat::First).life, 12);
}

/// (card:11073110) の見張りは、フォロワーだけを素材にした【融合】では働かない。
#[test]
fn gentleman_ignores_a_follower_material() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(
            &[OBLIVIATION_GENTLEMAN, ATTACK_ARTIFACT, ANALYZE_ARTIFACT],
            10,
        ),
    );
    common::player_mut(&mut g, Seat::First).life = 10;
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 5, 0)];
    play(&mut g, &db, OBLIVIATION_GENTLEMAN);

    let target = hand_index(&g, ATTACK_ARTIFACT);
    let material = hand_index(&g, ANALYZE_ARTIFACT);
    fuse(&mut g, &db, target, &[material]);

    assert_eq!(
        g.player(Seat::Second).board.len(),
        1,
        "nothing is destroyed"
    );
    assert_eq!(g.player(Seat::First).life, 10, "the leader is not healed");
}

/// 《文面:11073310》
///
/// 証拠2を消費して攻撃力最大のフォロワーを破壊する。証拠が足りなければ何も破壊しない。
#[test]
fn containment_spends_two_clues_to_destroy_the_highest_attack_follower() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[CRUELEST_CONTAINMENT], 1));
    let mut clue = amulet_with_tribes(600, CLUE, cardsim_core::Tribes::CLUE);
    clue.sigils = 2;
    common::player_mut(&mut g, Seat::First).board = vec![clue];
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 1, 5, 0),
        unit(701, common::QUICKBLADER, 3, 3, 0),
    ];

    play(&mut g, &db, CRUELEST_CONTAINMENT);

    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(opp.board[0].atk, 1, "the highest attack is destroyed");
    assert!(
        g.player(Seat::First).board.is_empty(),
        "the clue is used up"
    );
    assert_eq!(g.player(Seat::First).life, 17);

    // 証拠が1しかなければ、何も破壊しない。それでも前半の2回復は働き、証拠は減らない。
    let mut g = setup(&db, &Setup::new(&[CRUELEST_CONTAINMENT], 1));
    let mut clue = amulet_with_tribes(600, CLUE, cardsim_core::Tribes::CLUE);
    clue.sigils = 1;
    common::player_mut(&mut g, Seat::First).board = vec![clue];
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 5, 0)];
    play(&mut g, &db, CRUELEST_CONTAINMENT);
    assert_eq!(g.player(Seat::Second).board.len(), 1);
    assert_eq!(
        g.player(Seat::First).life,
        17,
        "the first heal works even without enough clues"
    );
    assert_eq!(
        g.player(Seat::First).board[0].sigils,
        1,
        "the clue is not reduced"
    );
}

// 実機：場に(card:11003210) と(card:11072110) を置き、(card:11072310) に(card:90001210) を融合する。
// 怪腕が物証を場に出し、資産家が1ダメージを与える。
// 次に物証が先にあったアミュレットを消滅させて証拠を1増やし、最後に消滅したアミュレットの能力で2回復する [rule:fusion.ally-fused] [rule:sigil.enter]。
#[test]
fn fusing_an_amulet_queues_the_evidence_merge_after_the_fusion_stage() {
    const NACREHEIM: u32 = 11003210;
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(&[OBLIVIATION_CAPITALIST, DESTRUCTION_ARM], 10),
    );
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.life = 15;
        let mut nige = amulet_with_tribes(600, NACREHEIM, cardsim_core::Tribes::CLUE);
        nige.sigils = 1;
        me.board = vec![nige];
    }
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 5, 0)];
    play(&mut g, &db, OBLIVIATION_CAPITALIST);

    let target = hand_index(&g, DESTRUCTION_ARM);
    let material = g
        .player(Seat::First)
        .hand
        .iter()
        .rposition(|h| h.card() == CardId::new(CLUE))
        .expect("a clue in hand");
    g.step(&db, Action::Fuse { hand: target }).expect("fuse");
    let moments = g
        .step_recording(&db, Action::Choose(Pick::Hand(material)))
        .expect("the clue is fused");
    assert_eq!(
        common::event_trace(&moments),
        vec![
            format!("fused First {DESTRUCTION_ARM} 1"),
            format!("entered First {CLUE}"),
            format!("fired First {OBLIVIATION_CAPITALIST}"),
            format!("damaged {} 1", common::QUICKBLADER),
            format!("banished First {NACREHEIM}"),
            format!("sigils changed {CLUE}"),
            format!("fired First {NACREHEIM}"),
            "healed First 2".to_string(),
        ],
        "the fusion watcher works before the evidence merge, and the banished amulet heals after it"
    );
    let me = g.player(Seat::First);
    assert_eq!(me.life, 17);
    assert_eq!(me.board.len(), 2);
    assert_eq!(me.board[1].card, CardId::new(CLUE));
    assert_eq!(me.board[1].sigils, 2);
    assert_eq!(g.player(Seat::Second).board[0].life, 4);
}

/// (card:11072310)・(card:11073310)・(card:11074110) の融合した時点で(card:90001210) を自分の場に1枚だけ出す。
/// 証拠は場で1枚にまとまるので、枚数は証拠の数（`sigils`）で見る [rule:sigil.enter]。
#[test]
fn the_fusion_trigger_puts_one_clue_on_the_board() {
    let db = card_db();
    for card in [DESTRUCTION_ARM, CRUELEST_CONTAINMENT, OBLIVIATION_RAMPAGE] {
        let mut g = setup(&db, &Setup::new(&[card, CLUE], 9));
        fuse(&mut g, &db, 0, &[1]);
        assert_eq!(board_ids(&g, Seat::First), vec![CLUE], "card {card}");
        assert_eq!(
            g.player(Seat::First).board[0].sigils,
            1,
            "card {card}: one clue, not two"
        );
    }
}

/// 《文面:11074110》
///
/// 選んだフォロワーと同名のフォロワーをすべて破壊し、融合していたなら相手の最大体力を半分にする [rule:choose.same-name-as-chosen]。
/// 選んだフォロワー自身も破壊される 《カードQ&A:11074110》。
#[test]
fn rampage_destroys_the_same_name_and_halves_the_max_life_when_fused() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[OBLIVIATION_RAMPAGE, CLUE], 9));
    // 9コストをプレイできるのは、実機では最大PPが9になるターン9以降。
    let me = g.player(Seat::First);
    assert_eq!((me.turns_taken, me.max_pp), (9, 9), "turn 9 has 9 PP");
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 1, 5, 0),
        unit(701, common::QUICKBLADER, 1, 5, 0),
        unit(702, 10041110, 1, 5, 0),
    ];
    fuse(&mut g, &db, 0, &[1]);
    play(&mut g, &db, OBLIVIATION_RAMPAGE);
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "both quickbladers are destroyed");
    assert_eq!(opp.board[0].card, CardId::new(10041110));
    assert_eq!((opp.max_life, opp.life), (10, 10), "20 halved to 10");
}

#[test]
fn rampage_does_not_halve_without_fusion() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[OBLIVIATION_RAMPAGE], 9));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 1, 5, 0),
        unit(701, common::QUICKBLADER, 1, 5, 0),
    ];
    play(&mut g, &db, OBLIVIATION_RAMPAGE);
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let opp = g.player(Seat::Second);
    assert!(opp.board.is_empty());
    assert_eq!((opp.max_life, opp.life), (20, 20));
}

/// 《文面:11074120》
///
/// 融合すると【突進】を得る。
#[test]
fn dimension_stranger_gains_rush_when_an_amulet_is_fused() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::new(&[DIMENSION_STRANGER, DESTRUCTION_ARM, CLUE], 10),
    );
    play(&mut g, &db, DIMENSION_STRANGER);
    assert!(
        !g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::RUSH)
    );
    let target = hand_index(&g, DESTRUCTION_ARM);
    let material = hand_index(&g, CLUE);
    fuse(&mut g, &db, target, &[material]);
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::RUSH)
    );
}

/// (card:11074120) は、フォロワーを素材にした【融合】でも【突進】を持つ。
#[test]
fn dimension_stranger_gains_rush_with_a_follower_material() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::new(&[DIMENSION_STRANGER, ATTACK_ARTIFACT, ANALYZE_ARTIFACT], 10),
    );
    play(&mut g, &db, DIMENSION_STRANGER);
    let target = hand_index(&g, ATTACK_ARTIFACT);
    let material = hand_index(&g, ANALYZE_ARTIFACT);
    fuse(&mut g, &db, target, &[material]);
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::RUSH)
    );
}

/// 《文面:11074122》
///
/// クレストの初期値は(card:11074120) の【ラストワード】で得た値（2）。
/// カウントが0になると(card:11074120) が1枚だけ出る。
#[test]
fn dimension_stranger_crest_starts_at_two_and_summons_one_follower() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(
            &[DIMENSION_STRANGER, FUTURE_CORE, PAST_CORE],
            common::QUICKBLADER,
            42,
        ),
    );
    play(&mut g, &db, DIMENSION_STRANGER);
    common::player_mut(&mut g, Seat::First).board[0].destroyed = true;
    end_turn(&mut g, &db); // 相手のターン。ラストワードでクレストを得る。

    let crest = g
        .player(Seat::First)
        .leader_area
        .crests
        .iter()
        .find(|c| c.card == CardId::new(DIMENSION_STRANGER_CREST))
        .expect("the last words gives the crest");
    assert_eq!(crest.countdown, Some(2), "【カウントダウン_2】");

    end_turn(&mut g, &db); // 先攻のターン開始：カウントが2から1になる。
    assert_eq!(
        g.player(Seat::First).leader_area.crests[0].countdown,
        Some(1),
        "one own turn: -1"
    );

    // 場に出る効果を持たない【融合】でカウントを0にする。
    let target = hand_index(&g, FUTURE_CORE);
    let material = hand_index(&g, PAST_CORE);
    fuse(&mut g, &db, target, &[material]);
    assert!(
        g.player(Seat::First).leader_area.crests.is_empty(),
        "one fusion takes the count to 0"
    );
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![DIMENSION_STRANGER],
        "one follower, not two"
    );
}

/// (card:11074120) の【ラストワード】は、(card:11074122) を実際の死亡を通して与える。
#[test]
fn dimension_stranger_last_words_gives_the_crest() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[DIMENSION_STRANGER], common::QUICKBLADER, 42),
    );
    play(&mut g, &db, DIMENSION_STRANGER);
    common::player_mut(&mut g, Seat::First).board[0].destroyed = true;
    end_turn(&mut g, &db);

    let crests = &g.player(Seat::First).leader_area.crests;
    assert!(
        crests
            .iter()
            .any(|c| c.card == CardId::new(DIMENSION_STRANGER_CREST))
    );
}

/// (card:11074120) の【超進化時】は【疾走】を与える。
#[test]
fn dimension_stranger_super_evolve_gains_storm() {
    let db = card_db();
    let mut g = setup(&db, &Setup::evolvable(&[DIMENSION_STRANGER], 3));
    play(&mut g, &db, DIMENSION_STRANGER);
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::STORM)
    );
}
