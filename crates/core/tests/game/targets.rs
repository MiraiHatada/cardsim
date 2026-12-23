//! 効果の対象の範囲（`Target`）。

mod primitives {
    use crate::cards::primitives::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{CardDef, CardId, CardKind, Effect, Keywords, Seat};

    #[test]
    fn ally_followers_of_tribe_skips_other_tribes() {
        let mut db = spell_db(
            Effect::Buff(
                Target::AllyFollowersOfTribe(cardsim_core::Tribes::PIXIE),
                1,
                0,
            ),
            None,
        );
        db.insert(CardDef {
            id: CardId::new(103),
            name: "fairy 1/1".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            tribes: cardsim_core::Tribes::PIXIE,
            ..Default::default()
        });
        let mut g = setup(&db, 1);
        player_mut(&mut g, Seat::First).board = vec![
            make_unit_with_tribes(
                600,
                103,
                CardKind::Follower,
                1,
                1,
                Keywords::NONE,
                0,
                cardsim_core::Tribes::PIXIE,
            ),
            make_unit(601, 1, CardKind::Follower, 1, 1, Keywords::NONE, 0),
        ];
        cast(&mut g, &db);
        let atk: Vec<i32> = g.player(Seat::First).board.iter().map(|u| u.atk).collect();
        assert_eq!(atk, vec![2, 1]);
    }
}

mod artifacts_and_puppets {
    use crate::cards::artifacts_and_puppets::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{Ability, Action, CardDef, CardId, CardKind, Effect, Seat, Trigger};

    #[test]
    fn opponent_hand_followers_can_be_buffed() {
        let mut db = portal_db();
        db.insert(CardDef {
            id: CardId::new(409),
            name: "buff enemy hand".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::Buff(Target::EnemyHandFollowers, 1, 0),
            )],
            ..Default::default()
        });
        let mut g = setup(&db, &[409]);
        player_mut(&mut g, Seat::Second).hand =
            vec![make_hand_card(800, 2), make_hand_card(801, 8)];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let mods: Vec<i32> = g
            .player(Seat::Second)
            .hand
            .iter()
            .map(|h| h.state().atk_mod)
            .collect();
        assert_eq!(mods, vec![1, 0], "the spell in hand is not a follower");
    }
}

mod target_ranges {
    use crate::cards::target_ranges::*;

    use cardsim_core::{Action, CardId, Keywords, Pick, Seat};

    // ----- 自分の場にある他のカード全部 ---------------------------------

    #[test]
    fn the_other_ally_cards_counts_and_destroys_followers_and_amulets() {
        let db = target_ranges_db();
        let mut g = start(&db, &[DESTROYER, 1, 2, 3]);
        my_unit(&mut g, 50, 2, 2, 2);
        my_amulet(&mut g, 51);
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 1, "the 2 other cards are destroyed");
        let played = &me.board[0];
        assert_eq!((played.atk, played.life), (6, 6), "4/4 + 2 other cards");
        assert_eq!(
            me.tally.destroyed_amulets,
            vec![CardId::new(9)],
            "the amulet is destroyed too"
        );
    }

    #[test]
    fn the_other_ally_cards_leaves_an_indestructible_card() {
        // (card:10374110)は「能力では破壊されない」を持つ。
        // 自分の他のカードをすべて破壊する効果でも、能力では破壊されないフォロワーは残る [rule:keyword.indestructible-vs-bane]。
        let db = target_ranges_db();
        let mut g = start(&db, &[DESTROYER, 1, 2, 3]);
        let hard = my_unit(&mut g, 50, 11, 4, 4);
        player_mut(&mut g, Seat::First).board[0].keyword_parts =
            cardsim_core::Timed::settled(Keywords::INDESTRUCTIBLE);
        player_mut(&mut g, Seat::First).board[0].refresh_keywords();
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 2, "the indestructible one stays");
        assert_eq!(me.board[0].id, hard);
    }

    // ----- 攻撃力n以下からランダムX枚 -------------------------------

    #[test]
    fn x_enemy_followers_with_attack_at_most_4_are_taken() {
        let db = target_ranges_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        // クレスト2つ（X = 2）。うち1つが(card:10364112)。
        let me = player_mut(&mut g, Seat::First);
        me.leader_area
            .crests
            .push(crest(900, HIMEKA_CREST, Some(4)));
        me.leader_area.crests.push(crest(901, PLAIN_CREST, None));
        enemy_unit(&mut g, 60, 2, 4, 4);
        enemy_unit(&mut g, 61, 2, 4, 4);
        enemy_unit(&mut g, 62, 2, 5, 5); // 攻撃力5は選ばれない
        end_turns(&mut g, &db, 1);
        let opp = g.player(Seat::Second);
        let marked_by_two = opp
            .board
            .iter()
            .filter(|u| {
                u.keywords.contains(Keywords::CANNOT_ATTACK)
                    && u.granted
                        .iter()
                        .any(|&(card, ability)| card == CardId::new(HIMEKA_CREST) && ability == 1)
            })
            .count();
        assert_eq!(marked_by_two, 2, "the 2 with attack 4 get both abilities");
        assert!(
            !opp.board[2].keywords.contains(Keywords::CANNOT_ATTACK),
            "the one with attack 5 is not picked"
        );
    }

    #[test]
    fn x_follows_the_crest_count() {
        let db = target_ranges_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        // クレスト1つ（X = 1）。
        player_mut(&mut g, Seat::First)
            .leader_area
            .crests
            .push(crest(900, HIMEKA_CREST, Some(4)));
        enemy_unit(&mut g, 60, 2, 4, 4);
        enemy_unit(&mut g, 61, 2, 4, 4);
        end_turns(&mut g, &db, 1);
        let opp = g.player(Seat::Second);
        let marked = opp
            .board
            .iter()
            .filter(|u| u.keywords.contains(Keywords::CANNOT_ATTACK))
            .count();
        assert_eq!(marked, 1, "X = 1 crest only");
    }

    // ----- 手札の〈タイプ〉・フォロワーすべて ---------------------------

    #[test]
    fn the_hand_puppets_all_get_the_buff_and_other_cards_do_not() {
        let db = target_ranges_db();
        // 手札：(card:10172130)・人形（先に持っていた1枚）・人形でないフォロワー・スペル。
        let mut g = start(&db, &[NOA, PUPPET, 2, 8]);
        g.step(&db, Action::Play { hand: 0 }).expect("play noa");
        let me = g.player(Seat::First);
        let puppets: Vec<_> = me
            .hand
            .iter()
            .filter(|h| db.get(h.card()).tribes.matches(PUPPET_TRIBE))
            .collect();
        assert_eq!(puppets.len(), 4, "the earlier 1 + the 3 added");
        assert!(
            puppets
                .iter()
                .all(|h| h.state().atk_mod == 1 && h.state().life_mod == 0),
            "every puppet follower gets +1/+0"
        );
        let others: Vec<_> = me
            .hand
            .iter()
            .filter(|h| !db.get(h.card()).tribes.matches(PUPPET_TRIBE))
            .collect();
        assert!(
            others.iter().all(|h| h.state().atk_mod == 0),
            "the other cards are unchanged"
        );
    }

    // ----- 左からn枚 [rule:choose.leftmost-n] ---------------------------------

    /// 自分の場は出た順に左から並ぶ [rule:order.board]。
    /// フォロワーを3枚出すと、先に出した2枚が「左から2枚」の対象になる。
    #[test]
    fn the_leftmost_two_followers_get_the_buff_in_board_order() {
        let db = target_ranges_db();
        let mut g = start(&db, &[1, 2, 3, BUFF_LEFTMOST_TWO]);
        for _ in 0..3 {
            g.step(&db, Action::Play { hand: 0 })
                .expect("play follower");
        }
        g.step(&db, Action::Play { hand: 0 }).expect("play buff");

        let board: Vec<(u32, i32)> = g
            .player(Seat::First)
            .board
            .iter()
            .map(|u| (u.card.raw(), u.atk))
            .collect();
        assert_eq!(
            board,
            vec![(1, 2), (2, 3), (3, 3)],
            "only the two oldest are buffed"
        );
    }

    // ----- 選んだフォロワーと同名のものすべて [rule:choose.same-name-as-chosen] -----

    #[test]
    fn the_chosen_follower_finds_the_same_card_followers() {
        let db = target_ranges_db();
        let mut g = start(&db, &[DESTROY_SAME_NAME]);
        enemy_unit(&mut g, 60, 2, 2, 2);
        enemy_unit(&mut g, 61, 3, 3, 3);
        enemy_unit(&mut g, 62, 2, 2, 2);

        g.step(&db, Action::Play { hand: 0 }).expect("play");
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        let opp = g.player(Seat::Second);
        assert_eq!(opp.board.len(), 1);
        assert_eq!(opp.board[0].card, CardId::new(3), "the other card stays");
    }
}
