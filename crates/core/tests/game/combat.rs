//! 戦闘 [rule:combat.triggers-first] ほか。

mod basic_rules {
    use crate::common::*;
    use cardsim_core::{Action, CardId, CardKind, Keywords, Seat, Target};

    // 召喚酔い：このターンにプレイしたふつうのフォロワーは攻撃できない。
    // 【疾走】はリーダーにもフォロワーにも攻撃でき、【突進】はフォロワーには攻撃できるがリーダーにはできない。
    #[test]
    fn summoning_sickness_storm_and_rush() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);

        player_mut(&mut game, Seat::Second).board.push(make_unit(
            200,
            2,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        ));

        let turn = game.turn;
        let p1 = player_mut(&mut game, Seat::First);
        p1.board.clear();
        p1.board.push(make_unit(
            101,
            1,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            turn,
        ));
        p1.board.push(make_unit(
            102,
            4,
            CardKind::Follower,
            2,
            1,
            Keywords::STORM,
            turn,
        ));
        p1.board.push(make_unit(
            103,
            5,
            CardKind::Follower,
            1,
            3,
            Keywords::RUSH,
            turn,
        ));
        p1.board.push(make_unit(
            104,
            1,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            turn - 1,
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
            attacker: 1,
            target: Target::Leader
        }));
        assert!(legal.contains(&Action::Attack {
            attacker: 1,
            target: Target::Follower(0)
        }));

        assert!(!legal.contains(&Action::Attack {
            attacker: 2,
            target: Target::Leader
        }));
        assert!(legal.contains(&Action::Attack {
            attacker: 2,
            target: Target::Follower(0)
        }));

        assert!(legal.contains(&Action::Attack {
            attacker: 3,
            target: Target::Leader
        }));
        assert!(legal.contains(&Action::Attack {
            attacker: 3,
            target: Target::Follower(0)
        }));
    }

    // 戦闘：ダメージは同時。2/2どうしは両方死んで墓場に行く [rule:combat.simultaneous]。
    #[test]
    fn combat_simultaneous_damage() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);

        player_mut(&mut game, Seat::First).board.push(make_unit(
            101,
            2,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        ));
        player_mut(&mut game, Seat::Second).board.push(make_unit(
            201,
            2,
            CardKind::Follower,
            2,
            2,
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
            game.player(Seat::First).destroyed_followers,
            vec![CardId::new(2)]
        );
        assert_eq!(
            game.player(Seat::Second).destroyed_followers,
            vec![CardId::new(2)]
        );
        assert_eq!(game.player(Seat::First).cemetery, 1);
        assert_eq!(game.player(Seat::Second).cemetery, 1);
    }
}

mod artifacts_and_puppets {
    use crate::cards::artifacts_and_puppets::*;

    use cardsim_core::{CardId, Seat};

    #[test]
    fn clash_hits_before_combat_and_needs_a_living_source() {
        let db = portal_db();
        // ふつうの2/6が交戦時を持つフォロワーを攻撃する：先に交戦時の3が入り、次に戦闘で2ずつ。
        let mut g = setup(&db, &[]);
        player_mut(&mut g, Seat::First).board = vec![unit(600, 2, 2, 6)];
        player_mut(&mut g, Seat::Second).board = vec![unit(700, CLASHER, 2, 5)];
        attack_follower(&mut g, &db);
        assert_eq!(g.player(Seat::First).board[0].life, 1);
        assert_eq!(g.player(Seat::Second).board[0].life, 3);

        // こうして死んだフォロワーは破壊されたものとして記録される。
        let mut g = setup(&db, &[]);
        player_mut(&mut g, Seat::First).board = vec![unit(600, 2, 2, 3)];
        player_mut(&mut g, Seat::Second).board = vec![unit(700, CLASHER, 2, 5)];
        attack_follower(&mut g, &db);
        assert!(
            g.player(Seat::First).board.is_empty(),
            "the clash killed it before combat"
        );
        assert_eq!(g.player(Seat::Second).board[0].life, 5);
        assert_eq!(
            g.player(Seat::First).destroyed_followers,
            vec![CardId::new(2)]
        );

        // 攻撃した側の【攻撃時】が先に交戦時を持つフォロワーを倒す：交戦も戦闘も無い [rule:combat.clash-order]。
        let mut g = setup(&db, &[]);
        player_mut(&mut g, Seat::First).board = vec![unit(600, ATTACKER, 1, 5)];
        player_mut(&mut g, Seat::Second).board = vec![unit(700, CLASHER, 2, 5)];
        attack_follower(&mut g, &db);
        assert_eq!(g.player(Seat::First).board[0].life, 5);
        assert!(g.player(Seat::Second).board.is_empty());
    }
}
