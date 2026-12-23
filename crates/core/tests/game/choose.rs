//! 対象の選択 [rule:choose.timing] ほか。

mod primitives {
    use crate::cards::primitives::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{Action, CardKind, ChoiceFilter, Effect, Keywords, Pick, Seat};

    #[test]
    fn ally_follower_choice_and_all_ally_targets() {
        let db = spell_db(
            Effect::Seq(vec![
                Effect::Grant(Target::Chosen(0), Keywords::WARD.into()),
                Effect::Buff(Target::AllyFollowers, 1, 1),
            ]),
            Some(ChoiceFilter::AllyFollower),
        );
        let mut g = setup(&db, 0);
        player_mut(&mut g, Seat::First).board = vec![
            make_unit(600, 2, CardKind::Follower, 2, 2, Keywords::NONE, 0),
            make_unit(601, 2, CardKind::Follower, 2, 2, Keywords::NONE, 0),
        ];
        cast(&mut g, &db);
        assert_eq!(
            g.legal_actions(&db),
            vec![Action::Choose(Pick::Ally(0)), Action::Choose(Pick::Ally(1))]
        );
        g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
        let board = &g.player(Seat::First).board;
        assert!(board.iter().all(|u| u.atk == 3 && u.life == 3));
        assert!(!board[0].keywords.contains(Keywords::WARD));
        assert!(board[1].keywords.contains(Keywords::WARD));
    }

    #[test]
    fn spell_choosing_an_ally_needs_an_ally() {
        let db = spell_db(
            Effect::Grant(Target::Chosen(0), Keywords::WARD.into()),
            Some(ChoiceFilter::AllyFollower),
        );
        let g = setup(&db, 0);
        assert!(!g.legal_actions(&db).contains(&Action::Play { hand: 0 }));
    }
}

mod zone_moves {
    use crate::cards::zone_moves::*;

    use cardsim_core::{Action, CardId, CardKind, Keywords, Pick, Seat};

    // 自分の場のカード1枚を選ぶ形は、フォロワーとアミュレットのどちらも選べる [rule:bounce.choose-board-card]。
    #[test]
    fn own_board_card_choice_includes_amulets() {
        let db = mech_db();
        let mut g = setup(&db, &[BOUNCE_OWN]);
        player_mut(&mut g, Seat::First).board =
            vec![make_unit(600, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0)];
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
        let me = g.player(Seat::First);
        assert!(me.board.is_empty());
        assert_eq!(me.hand.last().unwrap().card(), CardId::new(9));
    }
}

mod artifacts_and_puppets {
    use crate::cards::artifacts_and_puppets::*;

    use cardsim_core::{Action, Pick, Seat};

    #[test]
    fn life_at_most_choice_skips_bigger_followers() {
        let db = portal_db();
        let mut g = setup(&db, &[PIONEER]);
        player_mut(&mut g, Seat::Second).board = vec![unit(700, 2, 1, 4), unit(701, 2, 1, 3)];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert!(
            !g.legal_actions(&db)
                .contains(&Action::Choose(Pick::Enemy(0)))
        );
        g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
        assert_eq!(g.player(Seat::Second).board.len(), 1);
    }
}

mod choice_filters {
    use crate::cards::choice_filters::*;

    use cardsim_core::{Action, CardId, CardKind, Evolution, Keywords, Pick, Seat};

    // ----- 手札のアミュレット1枚 ---------------------------------------

    #[test]
    fn the_hand_amulet_is_the_only_candidate_and_loses_one_cost() {
        let db = choice_filters_db();
        // 手札：アミュレット（1）・スペル（1）・フォロワー。選べるのはアミュレットだけ。
        let mut g = start(&db, &[9, 8, 2]);
        my_unit(&mut g, 50, PRIEST, 2, 2);
        ready_to_evolve(&mut g);
        g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
        assert_eq!(picks(&g, &db), vec![Pick::Hand(0)], "only the amulet");
        g.step(&db, Action::Choose(Pick::Hand(0)))
            .expect("choose the amulet");
        let me = g.player(Seat::First);
        assert_eq!(me.hand[0].cost(db.get(CardId::new(9))), 0, "1 - 1");
        assert_eq!(
            me.hand[1].cost(db.get(CardId::new(8))),
            1,
            "the spell is not a candidate"
        );
    }

    // ----- 相手の場のカード1枚 -----------------------------------------

    #[test]
    fn the_enemy_board_card_takes_followers_and_amulets_but_not_aura() {
        let db = choice_filters_db();
        let mut g = start(&db, &[ODIN, 1, 2, 3]);
        let id = g.alloc_id();
        let unit = make_unit_with_id(id, 11, CardKind::Follower, 4, 4, Keywords::NONE, 0);
        player_mut(&mut g, Seat::Second).board.push(unit); // Enemy(0): フォロワー
        let id = g.alloc_id();
        let amulet = make_unit_with_id(id, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        player_mut(&mut g, Seat::Second).board.push(amulet); // Enemy(1): アミュレット
        let id = g.alloc_id();
        let unit = make_unit_with_id(id, 11, CardKind::Follower, 1, 1, Keywords::NONE, 0);
        player_mut(&mut g, Seat::Second).board.push(unit);
        player_mut(&mut g, Seat::Second).board[2].keyword_parts =
            cardsim_core::Timed::settled(Keywords::AURA); // Enemy(2): 【オーラ】は選べない
        player_mut(&mut g, Seat::Second).board[2].refresh_keywords();
        g.step(&db, Action::Play { hand: 0 }).expect("play odin");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Enemy(0), Pick::Enemy(1)],
            "followers and amulets; not the aura one"
        );
        g.step(&db, Action::Choose(Pick::Enemy(1)))
            .expect("choose the amulet");
        let opp = g.player(Seat::Second);
        assert_eq!(opp.board.len(), 2, "only the amulet goes");
        assert!(opp.board.iter().all(|u| u.kind == CardKind::Follower));
    }

    // ----- 場のフォロワー1枚 -------------------------------------------

    #[test]
    fn the_board_follower_leaves_out_amulets_and_can_be_own() {
        let db = choice_filters_db();
        let mut g = start(&db, &[REVERSE_CHANGE, 1, 2, 3]);
        my_unit(&mut g, 50, 3, 2, 3); // Ally(0): フォロワー
        let amulet = make_unit(51, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(amulet); // アミュレットは選べない
        enemy_unit(&mut g, 60, 11, 3, 3); // Enemy(0)
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Ally(0), Pick::Enemy(0)],
            "only the followers of both boards (no amulet)"
        );
        g.step(&db, Action::Choose(Pick::Ally(0))).expect("own");
        let me = g.player(Seat::First);
        assert_eq!(
            (me.board[0].atk, me.board[0].life),
            (4, 1),
            "+2/-2 on the 2/3"
        );
    }

    #[test]
    fn the_board_follower_can_pick_the_enemy_side() {
        let db = choice_filters_db();
        let mut g = start(&db, &[REVERSE_CHANGE, 1, 2, 3]);
        my_unit(&mut g, 50, 3, 2, 3);
        let enemy = enemy_unit(&mut g, 60, 11, 3, 3);
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        g.step(&db, Action::Choose(Pick::Enemy(0)))
            .expect("the enemy follower");
        let opp = g.player(Seat::Second);
        assert_eq!(
            (opp.board[0].atk, opp.board[0].life),
            (5, 1),
            "+2/-2 on the 3/3"
        );
        assert_eq!(opp.board[0].id, enemy);
    }

    // ----- 超進化後の相手フォロワー1枚 -------------------------------

    #[test]
    fn only_the_super_evolved_enemy_follower_is_a_candidate() {
        let db = choice_filters_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, CRUSHER, 2, 4);
        enemy_unit(&mut g, 60, 11, 3, 3); // Enemy(0): 進化前
        enemy_unit(&mut g, 61, 11, 6, 6); // Enemy(1): 超進化後
        player_mut(&mut g, Seat::Second).board[1].evolution = Evolution::SuperEvolved;
        ready_to_evolve(&mut g);
        g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Enemy(1)],
            "only the super-evolved one"
        );
        g.step(&db, Action::Choose(Pick::Enemy(1)))
            .expect("choose it");
        let opp = g.player(Seat::Second);
        assert_eq!(
            opp.board.len(),
            1,
            "only the super-evolved one is destroyed"
        );
        assert_eq!(opp.board[0].evolution, Evolution::None);
    }

    #[test]
    fn without_a_super_evolved_follower_the_evolve_ability_fizzles() {
        let db = choice_filters_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, CRUSHER, 2, 4);
        enemy_unit(&mut g, 60, 11, 3, 3);
        ready_to_evolve(&mut g);
        g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
        assert_eq!(picks(&g, &db), Vec::new(), "nothing to choose");
        assert_eq!(g.player(Seat::Second).board.len(), 1, "nothing happens");
    }

    // ----- 攻撃力4以下の相手フォロワー1枚 ---------------------------

    #[test]
    fn the_enemy_follower_atk_cap_uses_the_current_attack() {
        let db = choice_filters_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, AKIM, 3, 3);
        enemy_unit(&mut g, 60, 11, 5, 5); // Enemy(0): 5なので選べない
        enemy_unit(&mut g, 61, 11, 4, 4); // Enemy(1): 4なので選べる
        ready_to_evolve(&mut g);
        g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Enemy(1)],
            "only attack 4 or less"
        );
        g.step(&db, Action::Choose(Pick::Enemy(1)))
            .expect("choose it");
        let opp = g.player(Seat::Second);
        assert_eq!(opp.board.len(), 1, "the chosen one is banished");
        let me = g.player(Seat::First);
        let copy = me.board.last().expect("the copy");
        assert_eq!(
            (copy.atk, copy.life),
            (4, 4),
            "the copy takes the current stats"
        );
        assert_eq!(copy.card, CardId::new(11));
        assert!(copy.entered_turn == g.turn, "the copy entered this turn");
    }

    // ----- 自分の場の【守護】持ちフォロワー1枚 -------------------------

    #[test]
    fn the_ward_follower_is_the_only_candidate_and_x_is_its_life() {
        let db = choice_filters_db();
        let mut g = start(&db, &[DIVINE_GUARD, 1, 2, 3]);
        my_unit(&mut g, 50, 3, 3, 3); // Ally(0): 【守護】
        player_mut(&mut g, Seat::First).board[0].keyword_parts =
            cardsim_core::Timed::settled(Keywords::WARD);
        player_mut(&mut g, Seat::First).board[0].refresh_keywords();
        my_unit(&mut g, 51, 11, 2, 2); // Ally(1): 守護なし
        enemy_unit(&mut g, 60, 11, 2, 6);
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Ally(0)],
            "only the ward follower"
        );
        g.step(&db, Action::Choose(Pick::Ally(0)))
            .expect("choose the ward");
        let me = g.player(Seat::First);
        assert_eq!((me.board[0].atk, me.board[0].life), (3, 4), "+0/+1");
        assert_eq!(
            g.player(Seat::Second).board[0].life,
            2,
            "damage of the chosen follower's life 4 (6 - 4)"
        );
    }
}

mod choice_lock {
    use crate::cards::choice_lock::*;

    use cardsim_core::{Action, Keywords, Pick, Seat};

    // ----- 相手の選択肢を1つに絞る -----------------------------------

    #[test]
    fn the_locked_follower_is_the_only_choice_even_from_the_own_board() {
        // 《カードQ&A:10201310》：(card:10201310)は両方の場から1枚選ぶため、相手の場に(card:90074120)がいるときには、自分の場のフォロワーを選べない。
        let db = choice_lock_db();
        let mut g = start(&db, &[REVERSE_CHANGE, 1, 2, 3]);
        my_unit(&mut g, 50, 3, 2, 3);
        enemy_lloyd(&mut g, 60);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play reverse change");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Enemy(0)],
            "only the locked follower is a candidate"
        );
        g.step(&db, Action::Choose(Pick::Enemy(0))).expect("choose");
        let opp = g.player(Seat::Second);
        assert_eq!(
            (opp.board[0].atk, opp.board[0].life),
            (3, 4),
            "the +2/-2 works"
        );
    }

    #[test]
    fn without_the_locked_follower_both_boards_are_candidates() {
        let db = choice_lock_db();
        let mut g = start(&db, &[REVERSE_CHANGE, 1, 2, 3]);
        my_unit(&mut g, 50, 3, 2, 3);
        enemy_unit(&mut g, 60, ORKIS, 1, 6);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play reverse change");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Ally(0), Pick::Enemy(0)],
            "without a locking card both boards are candidates"
        );
    }

    #[test]
    fn a_super_evolved_follower_beside_an_unevolved_locked_one_is_a_candidate() {
        // 《カードQ&A:10261110#1》 進化前の(card:90074120)は縛りの対象外で、候補にも入らない。
        // 同じ場の超進化後の(card:10174120)は、(card:10261110)の進化時の選択肢に残る。
        let db = choice_lock_db();
        let mut g = start(&db, &[CRUSHER, 1, 2, 3]);
        my_unit(&mut g, 50, CRUSHER, 2, 4);
        enemy_lloyd(&mut g, 60);
        enemy_super_evolved(&mut g, 61, ORKIS);
        ready_to_evolve(&mut g);
        g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Enemy(1)],
            "the other super-evolved follower can be chosen"
        );
    }

    #[test]
    fn the_super_evolved_locked_follower_leaves_no_other_choice() {
        // 《カードQ&A:10261110#2》 両方が超進化後なら、縛られた(card:10174120)は選択肢から外れる。
        // 候補に残るのは(card:90074120)だけ。
        let db = choice_lock_db();
        let mut g = start(&db, &[CRUSHER, 1, 2, 3]);
        my_unit(&mut g, 50, CRUSHER, 2, 4);
        enemy_super_evolved_lloyd(&mut g, 60);
        enemy_super_evolved(&mut g, 61, ORKIS);
        ready_to_evolve(&mut g);
        g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Enemy(0)],
            "only the locked follower can be chosen"
        );
    }

    #[test]
    fn the_second_card_of_a_two_card_choice_is_free() {
        // [rule:choose.lock-second-free] と《カードQ&A:90074120》：2体を選ぶ効果で、1体目に「これしか選べない」を持つフォロワーを選ぶと、2体目は制限が外れて全ての対象から選べる。
        let db = choice_lock_db();
        let mut g = start(&db, &[SYLVIA, 1, 2, 3]);
        my_unit(&mut g, 50, SYLVIA, 5, 5);
        enemy_lloyd(&mut g, 60);
        enemy_unit(&mut g, 61, ORKIS, 1, 6);
        ready_to_evolve(&mut g);
        g.step(&db, Action::SuperEvolve { unit: 0 })
            .expect("super evolve");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Enemy(0)],
            "the first pick is only the locked follower"
        );
        g.step(&db, Action::Choose(Pick::Enemy(0)))
            .expect("choose lloyd");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Enemy(1)],
            "the second pick is free"
        );
        g.step(&db, Action::Choose(Pick::Enemy(1)))
            .expect("choose orkis");
        let opp = g.player(Seat::Second);
        assert!(opp.board.is_empty(), "both are destroyed");
    }

    #[test]
    fn a_locked_follower_that_cannot_be_chosen_does_not_bind() {
        // (card:90074120)が【潜伏】で候補から外れているときは、縛りも働かない。
        // 候補に入っていないカードは縛らない 《カードQ&A:10261110》。
        let db = choice_lock_db();
        let mut g = start(&db, &[REVERSE_CHANGE, 1, 2, 3]);
        my_unit(&mut g, 50, 3, 2, 3);
        enemy_unit(&mut g, 60, LLOYD, 1, 6);
        player_mut(&mut g, Seat::Second).board[0].keyword_parts =
            cardsim_core::Timed::settled(Keywords::WARD | Keywords::CHOICE_LOCK | Keywords::AMBUSH);
        player_mut(&mut g, Seat::Second).board[0].refresh_keywords();
        g.step(&db, Action::Play { hand: 0 })
            .expect("play reverse change");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Ally(0)],
            "a locked follower in stealth is no candidate, so it does not lock"
        );
    }
}
