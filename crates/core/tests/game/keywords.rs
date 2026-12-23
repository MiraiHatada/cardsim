//! キーワード [rule:keyword.bane] ほか。

mod basic_rules {
    use crate::common::*;
    use cardsim_core::{Action, CardId, CardKind, Evolution, Keywords, Seat, Target};

    // 守護：相手が守護のフォロワーを持てば、攻撃できるのは守護のフォロワーだけ（リーダーは無し）。
    #[test]
    fn ward_restricts_attack_targets() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);

        let p2 = player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(make_unit(
            201,
            2,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        ));
        p2.board.push(make_unit(
            202,
            3,
            CardKind::Follower,
            3,
            3,
            Keywords::WARD,
            0,
        ));
        p2.board.push(make_unit(
            203,
            2,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        ));

        let p1 = player_mut(&mut game, Seat::First);
        p1.board.clear();
        p1.board.push(make_unit(
            101,
            2,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        ));

        let legal = game.legal_actions(&db);
        assert!(!legal.contains(&Action::Attack {
            attacker: 0,
            target: Target::Leader
        }));
        assert!(!legal.contains(&Action::Attack {
            attacker: 0,
            target: Target::Follower(0)
        }));
        assert!(legal.contains(&Action::Attack {
            attacker: 0,
            target: Target::Follower(1)
        }));
        assert!(!legal.contains(&Action::Attack {
            attacker: 0,
            target: Target::Follower(2)
        }));
    }

    /// 潜伏・威圧と守護を同時に持つフォロワーは守護が無効なので、守護に縛られずリーダーや他のフォロワーを攻撃できる [rule:keyword.ward-priority]。
    #[test]
    fn stealth_or_intimidate_with_ward_disables_the_ward_restriction() {
        let db = db();
        for keyword in [Keywords::AMBUSH, Keywords::INTIMIDATE] {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            let p2 = player_mut(&mut game, Seat::Second);
            p2.board.clear();
            p2.board.push(make_unit(
                201,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            ));
            p2.board.push(make_unit(
                202,
                3,
                CardKind::Follower,
                3,
                3,
                Keywords::WARD | keyword,
                0,
            ));
            let p1 = player_mut(&mut game, Seat::First);
            p1.board.clear();
            p1.board.push(make_unit(
                101,
                2,
                CardKind::Follower,
                2,
                2,
                Keywords::NONE,
                0,
            ));
            let legal = game.legal_actions(&db);
            assert!(
                legal.contains(&Action::Attack {
                    attacker: 0,
                    target: Target::Leader
                }),
                "the leader is open with {keyword:?}"
            );
            assert!(
                legal.contains(&Action::Attack {
                    attacker: 0,
                    target: Target::Follower(0)
                }),
                "the other follower is open with {keyword:?}"
            );
            assert!(
                !legal.contains(&Action::Attack {
                    attacker: 0,
                    target: Target::Follower(1)
                }),
                "the ambush or intimidate follower is not attackable with {keyword:?}"
            );
        }
    }

    // 必殺：必殺の1/1が4/4を攻撃すると破壊し、4/4が必殺の1/1を攻撃しても破壊される。
    #[test]
    fn bane_mutual_destruction() {
        let db = db();

        // 必殺の1/1が4/4を攻撃すると破壊する
        {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            player_mut(&mut game, Seat::First).board.push(make_unit(
                101,
                6,
                CardKind::Follower,
                1,
                1,
                Keywords::BANE,
                0,
            ));
            player_mut(&mut game, Seat::Second).board.push(make_unit(
                201,
                11,
                CardKind::Follower,
                4,
                4,
                Keywords::NONE,
                0,
            ));

            game.step(
                &db,
                Action::Attack {
                    attacker: 0,
                    target: Target::Follower(0),
                },
            )
            .unwrap();

            assert!(game.player(Seat::First).board.is_empty());
            assert!(game.player(Seat::Second).board.is_empty());
            assert_eq!(
                game.player(Seat::First).tally.destroyed_followers,
                vec![CardId::new(6)]
            );
            assert_eq!(
                game.player(Seat::Second).tally.destroyed_followers,
                vec![CardId::new(11)]
            );
            assert_eq!(game.player(Seat::First).cemetery, 1);
            assert_eq!(game.player(Seat::Second).cemetery, 1);
        }

        // 4/4が必殺の1/1を攻撃しても破壊される
        {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            player_mut(&mut game, Seat::First).board.push(make_unit(
                101,
                11,
                CardKind::Follower,
                4,
                4,
                Keywords::NONE,
                0,
            ));
            player_mut(&mut game, Seat::Second).board.push(make_unit(
                201,
                6,
                CardKind::Follower,
                1,
                1,
                Keywords::BANE,
                0,
            ));

            game.step(
                &db,
                Action::Attack {
                    attacker: 0,
                    target: Target::Follower(0),
                },
            )
            .unwrap();

            assert!(game.player(Seat::First).board.is_empty());
            assert!(game.player(Seat::Second).board.is_empty());
            assert_eq!(
                game.player(Seat::First).tally.destroyed_followers,
                vec![CardId::new(11)]
            );
            assert_eq!(
                game.player(Seat::Second).tally.destroyed_followers,
                vec![CardId::new(6)]
            );
            assert_eq!(game.player(Seat::First).cemetery, 1);
            assert_eq!(game.player(Seat::Second).cemetery, 1);
        }

        // 必殺は攻撃力0でも働く [rule:keyword.bane]
        {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            let mut zero_bane = make_unit(101, 6, CardKind::Follower, 0, 1, Keywords::BANE, 0);
            zero_bane.atk_parts = cardsim_core::Timed::settled(0);
            zero_bane.refresh_atk();
            player_mut(&mut game, Seat::First).board.push(zero_bane);
            player_mut(&mut game, Seat::Second).board.push(make_unit(
                201,
                11,
                CardKind::Follower,
                4,
                4,
                Keywords::NONE,
                0,
            ));

            game.step(
                &db,
                Action::Attack {
                    attacker: 0,
                    target: Target::Follower(0),
                },
            )
            .unwrap();

            assert!(game.player(Seat::Second).board.is_empty());
        }

        // 超進化した攻撃側は、自分のターンには【必殺】を持つ防御側に破壊されない。
        {
            let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
            let mut attacker = make_unit(101, 11, CardKind::Follower, 4, 4, Keywords::NONE, 0);
            attacker.evolution = Evolution::SuperEvolved;
            player_mut(&mut game, Seat::First).board.push(attacker);
            player_mut(&mut game, Seat::Second).board.push(make_unit(
                201,
                6,
                CardKind::Follower,
                1,
                1,
                Keywords::BANE,
                0,
            ));

            game.step(
                &db,
                Action::Attack {
                    attacker: 0,
                    target: Target::Follower(0),
                },
            )
            .unwrap();

            assert_eq!(game.player(Seat::First).board.len(), 1);
            assert_eq!(game.player(Seat::First).board[0].life, 4);
            assert!(game.player(Seat::Second).board.is_empty());
        }
    }
}

mod filters {
    use cardsim_core::{CardDef, CardFilter, CardId, CardKind, Keywords, Rewrite};

    /// カードの絞り込みでは、印刷された書き換えから写した印もキーワードの条件に使う。
    #[test]
    fn card_filter_keyword_matches_a_printed_rewrite_mark() {
        let def = CardDef {
            id: CardId::new(1),
            kind: CardKind::Follower,
            rewrites: vec![Rewrite::AttacksPerTurn(2), Rewrite::BanishOnLeave],
            keywords: Keywords::WARD,
            ..Default::default()
        };
        let filter = CardFilter {
            keywords: Keywords::DOUBLE_ATTACK,
            ..CardFilter::ANY
        };
        assert!(filter.matches(&def));
        assert!(filter.matches_at(&def, def.cost));
        let banishing = CardFilter {
            keywords: Keywords::BANISH_ON_LEAVE,
            ..CardFilter::ANY
        };
        assert!(banishing.matches(&def));
        let ward = CardFilter {
            keywords: Keywords::WARD,
            ..CardFilter::ANY
        };
        assert!(ward.matches(&def));
        let storm = CardFilter {
            keywords: Keywords::STORM,
            ..CardFilter::ANY
        };
        assert!(!storm.matches(&def));
    }
}

mod rulings {
    use crate::cards::rulings::*;

    use cardsim_core::{Action, Keywords, Seat};

    /// 【潜伏】は、そのフォロワーが能力でダメージを与えたときに失う [rule:keyword.ambush]。
    #[test]
    fn stealth_is_lost_when_dealing_ability_damage() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let mut u = unit(10, STEALTH_PING, 1, 1);
        u.keyword_parts = cardsim_core::Timed::settled(Keywords::AMBUSH);
        u.refresh_keywords();
        player_mut(&mut g, Seat::First).board.push(u);
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::Second).life, 19);
        assert!(
            !g.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::AMBUSH)
        );
    }

    /// ダメージの段の後に得た潜伏は残る（(card:10123120)） [rule:keyword.ambush-at-deal]。
    #[test]
    fn stealth_gained_after_the_damage_stays() {
        let db = faq_db();
        let mut g = setup(&db, &[PING_THEN_STEALTH]);
        play(&mut g, &db, 0);
        assert_eq!(g.player(Seat::Second).life, 19);
        assert!(
            g.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::AMBUSH)
        );
    }
}

/// 【覚醒】でない間は攻撃できない [rule:keyword.cannot-attack-without-overflow]。
mod cannot_attack_without_overflow {
    use crate::cards::builders::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{Action, CardId, Effect, Keywords, Rewrite, Seat};

    const SEALED: u32 = 560;
    const SUMMON_SEALED: u32 = 561;

    fn can_attack(g: &cardsim_core::Game, db: &cardsim_core::CardDb) -> bool {
        g.legal_actions(db)
            .iter()
            .any(|a| matches!(a, Action::Attack { .. }))
    }

    #[test]
    fn overflow_is_judged_when_the_attack_is_made() {
        let db = db_with([
            follower(SEALED, 2, 2, Vec::new()),
            spell(
                SUMMON_SEALED,
                Effect::Seq(vec![
                    Effect::Summon(CardId::new(SEALED), 1.into()),
                    Effect::Grant(
                        Target::Summoned,
                        Rewrite::CannotAttackWithoutOverflow.into(),
                    ),
                ]),
            ),
        ]);
        let mut g = setup(&db, &[SUMMON_SEALED]);
        let me = player_mut(&mut g, Seat::First);
        me.max_pp = 6;
        me.pp = 6;
        play(&mut g, &db, 0);
        assert!(
            g.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::CANNOT_ATTACK_WITHOUT_OVERFLOW)
        );
        // 場に出たターンの攻撃制限を外し、【覚醒】による制限だけを確かめる。
        player_mut(&mut g, Seat::First).board[0].entered_turn = 0;
        assert!(!can_attack(&g, &db), "max PP 6");
        player_mut(&mut g, Seat::First).max_pp = 7;
        assert!(can_attack(&g, &db), "max PP 7 in the same turn");
    }

    #[test]
    fn a_follower_without_it_attacks_before_overflow() {
        let db = db_with([follower(SEALED, 2, 2, Vec::new())]);
        let mut g = setup(&db, &[]);
        let me = player_mut(&mut g, Seat::First);
        me.max_pp = 6;
        me.board = vec![unit(600, SEALED, 2, 2)];
        assert!(can_attack(&g, &db));
    }
}
