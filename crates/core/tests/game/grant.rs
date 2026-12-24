//! 能力の付与と与えられたテキスト [rule:text.works-as-holder] ほか。

mod timed_grants {
    use crate::common::*;
    use cardsim_core::effect::{Event, Target};
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Effect, Keywords, LeaderMarks, Rewrite,
        Seat, Trigger, TurnSide, Until, ViewEvent, Watch,
    };

    /// ターン終了まで自分のフォロワーすべてに【突進】と攻撃制限を付与する。
    const TEMP_GRANT: u32 = 710;
    /// 相手のターン終了まで相手のフォロワーすべてに攻撃制限を付与する。
    const OPP_TURN_GRANT: u32 = 711;
    /// 自分のリーダーの被ダメージを相手のターン終了まで無効にする [rule:damage.leader-zero-shield]。
    const SHIELD_LEADER: u32 = 712;
    /// 自分のターン終了時に両方のリーダーに1ダメージずつ与えるフォロワー。
    const END_PING: u32 = 713;
    /// 自分のフォロワーすべてに【突進】と攻撃制限を付与し、続けて【守護】を付与する。いずれも期限なし。
    const PERMANENT_GRANT: u32 = 714;
    /// 自分のフォロワーすべてにターン終了まで【バリア】を付与する。
    const TEMP_BARRIER: u32 = 715;
    /// 自分の場のフォロワーすべてに1ダメージを与える。
    const PING_ALLY_FOLLOWERS: u32 = 716;
    /// 自分のフォロワーすべてにターン終了まで【潜伏】を付与する。
    const TEMP_AMBUSH: u32 = 717;
    /// 自分のフォロワーすべての能力を失わせる。
    const SILENCE_ALLY: u32 = 718;
    /// 自分のフォロワーすべてにターン終了まで【守護】を付与してから、【守護】を失わせる。
    const GRANT_AND_LOSE_WARD: u32 = 719;
    /// 自分のリーダーに相手のターン終了まで【バリア】を付与する。
    const TEMP_LEADER_BARRIER: u32 = 720;
    /// 相手のターン終了時に自分のリーダーにダメージ無効を付与し、そのリーダーに1ダメージを与える。
    const OPP_END_SHIELD_AND_PING: u32 = 721;

    fn timed_db() -> CardDb {
        let mut db = db();
        let spell = |id: u32, effect: Effect| CardDef {
            id: CardId::new(id),
            name: format!("test spell {id}"),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        };
        db.insert(spell(
            TEMP_GRANT,
            Effect::Grant(
                Target::AllyFollowers,
                Keywords::RUSH
                    .and(Rewrite::CannotAttack)
                    .until(Until::EndOfTurn),
            ),
        ));
        db.insert(spell(
            OPP_TURN_GRANT,
            Effect::Grant(
                Target::EnemyFollowers,
                Rewrite::CannotAttack.until(Until::OpponentTurnEnd),
            ),
        ));
        db.insert(spell(
            SHIELD_LEADER,
            Effect::Grant(
                Target::OwnLeader,
                Rewrite::DamageCap { at_least: 1, to: 0 }.until(Until::OpponentTurnEnd),
            ),
        ));
        db.insert(spell(
            PERMANENT_GRANT,
            Effect::Seq(vec![
                Effect::Grant(
                    Target::AllyFollowers,
                    Keywords::RUSH.and(Rewrite::CannotAttack),
                ),
                Effect::Grant(Target::AllyFollowers, Keywords::WARD.into()),
            ]),
        ));
        db.insert(spell(
            TEMP_BARRIER,
            Effect::Grant(
                Target::AllyFollowers,
                Keywords::BARRIER.until(Until::EndOfTurn),
            ),
        ));
        db.insert(spell(
            PING_ALLY_FOLLOWERS,
            Effect::Damage(Target::AllyFollowers, 1.into()),
        ));
        db.insert(spell(
            TEMP_AMBUSH,
            Effect::Grant(
                Target::AllyFollowers,
                Keywords::AMBUSH.until(Until::EndOfTurn),
            ),
        ));
        db.insert(spell(
            SILENCE_ALLY,
            Effect::LoseAbilities(Target::AllyFollowers),
        ));
        db.insert(spell(
            GRANT_AND_LOSE_WARD,
            Effect::Seq(vec![
                Effect::Grant(
                    Target::AllyFollowers,
                    Keywords::WARD.until(Until::EndOfTurn),
                ),
                Effect::Lose(Target::AllyFollowers, Keywords::WARD),
            ]),
        ));
        db.insert(spell(
            TEMP_LEADER_BARRIER,
            Effect::Grant(
                Target::OwnLeader,
                Keywords::BARRIER.until(Until::OpponentTurnEnd),
            ),
        ));
        db.insert(CardDef {
            id: CardId::new(OPP_END_SHIELD_AND_PING),
            name: "opponent turn end: shield own leader and ping".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Opponent)),
                Effect::Seq(vec![
                    Effect::Grant(
                        Target::OwnLeader,
                        Rewrite::DamageCap { at_least: 1, to: 0 }.until(Until::OpponentTurnEnd),
                    ),
                    Effect::Damage(Target::OwnLeader, 1.into()),
                ]),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(END_PING),
            name: "turn end: all leaders take 1".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Damage(Target::AllLeaders, 1.into()),
            )],
            ..Default::default()
        });
        db
    }

    /// はがれた【バリア】は箱にも残らず、ターン終了後も戻らない [rule:grant.until-end-keeps-own]。
    #[test]
    fn a_consumed_barrier_does_not_return_after_the_turn() {
        let db = timed_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        {
            let me = player_mut(&mut g, Seat::First);
            me.board = vec![make_unit(
                600,
                1,
                CardKind::Follower,
                1,
                5,
                Keywords::NONE,
                0,
            )];
            me.hand = vec![
                make_hand_card(900, TEMP_BARRIER),
                make_hand_card(901, PING_ALLY_FOLLOWERS),
            ];
            me.pp = 10;
            me.max_pp = 10;
        }
        g.step(&db, Action::Play { hand: 0 })
            .expect("grant barrier until turn end");
        assert!(
            g.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::BARRIER)
        );
        g.step(&db, Action::Play { hand: 0 })
            .expect("damage the follower and consume the barrier");
        let unit = &g.player(Seat::First).board[0];
        assert_eq!(unit.life, 5, "the barrier absorbs the damage");
        assert!(!unit.keywords.contains(Keywords::BARRIER));
        assert_eq!(
            unit.keyword_parts.until(Seat::First),
            Keywords::NONE,
            "the consumed barrier is not left in the timed layer"
        );
        g.step(&db, Action::EndTurn).expect("end the turn");
        let unit = &g.player(Seat::First).board[0];
        assert!(!unit.keywords.contains(Keywords::BARRIER));
    }

    /// 攻撃で失った【潜伏】は箱にも残らず、写しを作り直してもターンが終わっても戻らない。
    #[test]
    fn a_consumed_ambush_does_not_return_after_the_turn() {
        let db = timed_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        {
            let me = player_mut(&mut g, Seat::First);
            me.board = vec![make_unit(
                600,
                1,
                CardKind::Follower,
                2,
                5,
                Keywords::STORM,
                0,
            )];
            me.hand = vec![make_hand_card(900, TEMP_AMBUSH)];
            me.pp = 10;
            me.max_pp = 10;
        }
        g.step(&db, Action::Play { hand: 0 })
            .expect("grant ambush until turn end");
        assert!(
            g.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::AMBUSH)
        );
        assert_eq!(
            g.player(Seat::First).board[0]
                .keyword_parts
                .until(Seat::First),
            Keywords::AMBUSH
        );
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: cardsim_core::Target::Leader,
            },
        )
        .expect("attack and consume ambush");
        let unit = &g.player(Seat::First).board[0];
        assert!(!unit.keywords.contains(Keywords::AMBUSH));
        assert_eq!(
            unit.keyword_parts.until(Seat::First),
            Keywords::NONE,
            "the consumed ambush is not left in the timed layer"
        );
        let mut refreshed = unit.clone();
        refreshed.refresh_keywords();
        assert!(!refreshed.keywords.contains(Keywords::AMBUSH));
        g.step(&db, Action::EndTurn).expect("end the turn");
        let unit = &g.player(Seat::First).board[0];
        assert!(!unit.keywords.contains(Keywords::AMBUSH));
        assert_eq!(unit.keyword_parts.until(Seat::First), Keywords::NONE);
    }

    /// `Effect::Lose` で外した印は期限つきの箱にも残らない。
    #[test]
    fn a_lost_timed_keyword_does_not_return_after_the_turn() {
        let db = timed_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        {
            let me = player_mut(&mut g, Seat::First);
            me.board = vec![make_unit(
                600,
                1,
                CardKind::Follower,
                1,
                5,
                Keywords::NONE,
                0,
            )];
            me.hand = vec![make_hand_card(900, GRANT_AND_LOSE_WARD)];
            me.pp = 10;
            me.max_pp = 10;
        }
        g.step(&db, Action::Play { hand: 0 })
            .expect("grant and lose ward");
        let unit = &g.player(Seat::First).board[0];
        assert!(!unit.keywords.contains(Keywords::WARD));
        assert_eq!(unit.keyword_parts.until(Seat::First), Keywords::NONE);
        g.step(&db, Action::EndTurn).expect("end the turn");
        assert!(
            !g.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::WARD)
        );
    }

    /// 能力をすべて失うと期限つきのキーワードも消えるが、攻撃力の期限つきの変化は残る [rule:silence.keeps-buffs]。
    #[test]
    fn silencing_removes_timed_keywords_and_keeps_timed_attack() {
        const TEMP_ATK: u32 = 720;
        let mut db = timed_db();
        let spell = |id: u32, effect: Effect| CardDef {
            id: CardId::new(id),
            name: format!("test spell {id}"),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        };
        db.insert(spell(
            TEMP_ATK,
            Effect::BuffUntilEndOfTurn(Target::AllyFollowers, 2),
        ));
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        {
            let me = player_mut(&mut g, Seat::First);
            me.board = vec![make_unit(
                600,
                1,
                CardKind::Follower,
                1,
                5,
                Keywords::NONE,
                0,
            )];
            me.hand = vec![
                make_hand_card(900, TEMP_BARRIER),
                make_hand_card(901, TEMP_ATK),
                make_hand_card(902, SILENCE_ALLY),
            ];
            me.pp = 10;
            me.max_pp = 10;
        }
        g.step(&db, Action::Play { hand: 0 })
            .expect("grant barrier");
        g.step(&db, Action::Play { hand: 0 }).expect("grant attack");
        g.step(&db, Action::Play { hand: 0 }).expect("silence");
        let unit = &g.player(Seat::First).board[0];
        assert!(!unit.keywords.contains(Keywords::BARRIER));
        assert_eq!(unit.keyword_parts.until(Seat::First), Keywords::NONE);
        assert_eq!(unit.atk, 3, "the timed attack buff is kept");
        assert_eq!(unit.atk_parts.until(Seat::First), 2);
        g.step(&db, Action::EndTurn).expect("end the turn");
        let unit = &g.player(Seat::First).board[0];
        assert_eq!(unit.atk, 1, "the timed attack buff expires");
        assert!(!unit.keywords.contains(Keywords::BARRIER));
    }

    /// 付与時に持っていなかった印だけを期限つきとして管理する [rule:grant.until-end-keeps-own]。
    #[test]
    fn an_until_turn_end_grant_only_tracks_the_keywords_the_unit_lacked() {
        let db = timed_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        {
            let me = player_mut(&mut g, Seat::First);
            me.board = vec![
                make_unit(600, 1, CardKind::Follower, 1, 5, Keywords::RUSH, 0),
                make_unit(601, 1, CardKind::Follower, 1, 5, Keywords::NONE, 0),
            ];
            me.hand = vec![make_hand_card(900, TEMP_GRANT)];
            me.pp = 10;
            me.max_pp = 10;
        }
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let board = &g.player(Seat::First).board;
        assert!(board[0].keywords.contains(Keywords::RUSH));
        assert!(board[0].keywords.contains(Keywords::CANNOT_ATTACK));
        assert_eq!(
            board[0].keyword_parts.until(Seat::First),
            Keywords::CANNOT_ATTACK,
            "the printed rush is not tracked by the deadline"
        );
        assert_eq!(
            board[1].keyword_parts.until(Seat::First),
            Keywords::RUSH | Keywords::CANNOT_ATTACK
        );

        g.step(&db, Action::EndTurn).unwrap();
        let board = &g.player(Seat::First).board;
        assert_eq!(
            board[0].keywords,
            Keywords::RUSH,
            "the printed rush remains"
        );
        assert_eq!(
            board[1].keywords,
            Keywords::NONE,
            "the granted keywords expire"
        );
    }

    /// 「相手のターン終了まで」の印は相手の席の箱に入り、相手がターンを終えると消える [rule:grant.expiry-seat] [rule:grant.until-opponent-turn-end]。
    #[test]
    fn an_opponent_turn_end_grant_lasts_through_the_opponents_turn() {
        let db = timed_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        player_mut(&mut g, Seat::Second).board.push(make_unit(
            700,
            1,
            CardKind::Follower,
            1,
            5,
            Keywords::NONE,
            0,
        ));
        {
            let me = player_mut(&mut g, Seat::First);
            me.hand = vec![
                make_hand_card(900, OPP_TURN_GRANT),
                make_hand_card(901, OPP_TURN_GRANT),
            ];
            me.pp = 10;
            me.max_pp = 10;
        }
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let unit = &g.player(Seat::Second).board[0];
        assert!(unit.keywords.contains(Keywords::CANNOT_ATTACK));
        assert_eq!(
            unit.keyword_parts.until(Seat::Second),
            Keywords::CANNOT_ATTACK,
            "from the giver's own turn the box is the opponent seat"
        );

        g.step(&db, Action::EndTurn).unwrap();
        let unit = &g.player(Seat::Second).board[0];
        assert!(
            unit.keywords.contains(Keywords::CANNOT_ATTACK),
            "lasts through the opponent's turn"
        );
        assert_eq!(unit.keyword_parts.until(Seat::First), Keywords::NONE);

        g.step(&db, Action::EndTurn).unwrap();
        let unit = &g.player(Seat::Second).board[0];
        assert!(!unit.keywords.contains(Keywords::CANNOT_ATTACK));
        assert_eq!(unit.keyword_parts.until(Seat::Second), Keywords::NONE);
    }

    /// 別の期限の席の箱で持っているリーダーの印は、期限つきで付与し直しても新しい箱に入らない [rule:grant.until-opponent-turn-end-own]。
    #[test]
    fn a_leader_mark_held_in_the_other_seat_box_is_not_granted_again() {
        let db = timed_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        {
            let me = player_mut(&mut g, Seat::First);
            me.hand = vec![make_hand_card(900, SHIELD_LEADER)];
            me.pp = 10;
            me.max_pp = 10;
            me.leader_marks
                .grant(Seat::First, LeaderMarks::DAMAGE_CAP_0, LeaderMarks::NONE);
        }
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let marks = &g.player(Seat::First).leader_marks;
        assert_eq!(marks.until(Seat::First), LeaderMarks::DAMAGE_CAP_0);
        assert_eq!(
            marks.until(Seat::Second),
            LeaderMarks::NONE,
            "the mark already held is not put in the new box"
        );
    }

    /// リーダーのダメージ無効は同じ期限の席への再付与では重ならず、相手のターン終了時の能力の処理中も働く [rule:damage.leader-zero-shield]。
    #[test]
    fn a_leader_shield_does_not_stack_in_its_seat_and_works_during_turn_end_abilities() {
        let db = timed_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        {
            let me = player_mut(&mut g, Seat::First);
            me.hand = vec![make_hand_card(900, SHIELD_LEADER)];
            me.pp = 10;
            me.max_pp = 10;
            me.leader_marks
                .grant(Seat::Second, LeaderMarks::DAMAGE_CAP_0, LeaderMarks::NONE);
        }
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            g.player(Seat::First).leader_marks.until(Seat::Second),
            LeaderMarks::DAMAGE_CAP_0,
            "a regrant does not stack the same mark in the expiry seat"
        );

        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        player_mut(&mut g, Seat::Second).board.push(make_unit(
            700,
            END_PING,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        ));
        {
            let me = player_mut(&mut g, Seat::First);
            me.hand = vec![make_hand_card(900, SHIELD_LEADER)];
            me.pp = 10;
            me.max_pp = 10;
        }
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::EndTurn).unwrap();
        g.step_recording(&db, Action::EndTurn).unwrap();
        assert_eq!(
            g.player(Seat::First).life,
            20,
            "the shield works while the opponent's turn-end abilities run"
        );
        assert_eq!(g.player(Seat::Second).life, 19, "the other leader takes 1");
        assert!(
            !g.player(Seat::First)
                .leader_marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::DAMAGE_CAP_0),
            "the shield expires after the turn-end stage"
        );
    }

    /// Aのリーダーが「相手のターン終了まで」のダメージ無効を得る。
    /// Aのターン中に得てもBのターン中に得ても、Bのターン終了時に切れる [rule:grant.expiry-seat] [rule:grant.until-opponent-turn-end]。
    #[test]
    fn a_leader_shield_expires_at_the_end_of_its_seat_turn() {
        let db = timed_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        {
            let me = player_mut(&mut g, Seat::First);
            me.hand = vec![make_hand_card(900, SHIELD_LEADER)];
            me.pp = 10;
            me.max_pp = 10;
        }
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            g.player(Seat::First).leader_marks.until(Seat::Second),
            LeaderMarks::DAMAGE_CAP_0,
            "the expiry seat is the opponent of the holder"
        );
        g.step(&db, Action::EndTurn).unwrap();
        assert!(
            g.player(Seat::First)
                .leader_marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::DAMAGE_CAP_0),
            "it lasts through the end of A's turn"
        );
        g.step(&db, Action::EndTurn).unwrap();
        let first = g.player(Seat::First);
        assert!(
            !first
                .leader_marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::DAMAGE_CAP_0),
            "it expires at the end of B's turn"
        );
        assert_eq!(first.leader_marks.until(Seat::Second), LeaderMarks::NONE);

        // Bのターン終了時にAが得たダメージ無効も、そのターンの終了処理が済むと切れる。
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        player_mut(&mut g, Seat::First).board = vec![make_unit(
            600,
            OPP_END_SHIELD_AND_PING,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        )];
        g.step(&db, Action::EndTurn).unwrap();
        g.step(&db, Action::EndTurn).unwrap();
        let first = g.player(Seat::First);
        assert_eq!(
            first.life, 20,
            "the shield works during B's turn-end abilities"
        );
        assert!(
            !first
                .leader_marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::DAMAGE_CAP_0),
            "it expires at the end of that same B turn"
        );
        assert_eq!(first.leader_marks.until(Seat::Second), LeaderMarks::NONE);
    }

    /// 期限つきの【バリア】は働くと期限の箱から外れ、ターン終了時にも戻らない [rule:grant.until-end-keeps-own]。
    #[test]
    fn a_consumed_timed_leader_barrier_leaves_its_box() {
        let db = timed_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        {
            let me = player_mut(&mut g, Seat::First);
            me.hand = vec![make_hand_card(900, TEMP_LEADER_BARRIER)];
            me.pp = 10;
            me.max_pp = 10;
        }
        player_mut(&mut g, Seat::Second).board = vec![make_unit(
            600,
            1,
            CardKind::Follower,
            2,
            1,
            Keywords::STORM,
            0,
        )];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            g.player(Seat::First).leader_marks.until(Seat::Second),
            LeaderMarks::BARRIER
        );
        g.step(&db, Action::EndTurn).unwrap();
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: cardsim_core::Target::Leader,
            },
        )
        .unwrap();
        let first = g.player(Seat::First);
        assert_eq!(first.life, 20, "the barrier absorbs the attack");
        assert_eq!(first.leader_marks.until(Seat::Second), LeaderMarks::NONE);
        assert!(
            !first
                .leader_marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::BARRIER)
        );
        g.step(&db, Action::EndTurn).unwrap();
        assert!(
            !g.player(Seat::First)
                .leader_marks
                .current(LeaderMarks::NONE)
                .contains(LeaderMarks::BARRIER),
            "the consumed barrier does not return at turn end"
        );
    }

    /// 付与ごとに対象が場に出た順に `KeywordsChanged` を1件ずつ記録する。
    #[test]
    fn each_grant_records_one_keyword_change_per_target_in_board_order() {
        let db = timed_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 1);
        {
            let me = player_mut(&mut g, Seat::First);
            me.board = vec![
                make_unit(600, 1, CardKind::Follower, 1, 5, Keywords::NONE, 0),
                make_unit(601, 1, CardKind::Follower, 1, 5, Keywords::NONE, 0),
            ];
            me.hand = vec![make_hand_card(900, PERMANENT_GRANT)];
            me.pp = 10;
            me.max_pp = 10;
        }
        let moments = g.step_recording(&db, Action::Play { hand: 0 }).unwrap();
        let changed: Vec<_> = moments
            .iter()
            .filter_map(|moment| match moment.event {
                ViewEvent::KeywordsChanged { unit, .. } => Some(unit),
                _ => None,
            })
            .collect();
        assert_eq!(
            changed,
            vec![test_id(600), test_id(601), test_id(600), test_id(601)],
            "one event per target for each grant, in board order"
        );
    }
}

mod splits_and_transforms {
    use crate::cards::splits_and_transforms::*;

    use cardsim_core::{Action, Keywords, Pick, Seat};

    // ----- 手札のカードに【ラストワード】を付与 -------------------------

    #[test]
    fn icaros_grants_rush_and_a_last_word_to_a_hand_card() {
        // (card:10272310)：手札にあるアーティファクトフォロワー1枚に【突進】と「破壊されたときデッキから1枚引く」能力を与える。
        // 付与された【ラストワード】は場に出した後、破壊されたときに働く [rule:text.in-hand] [rule:grant.hand-lastword]。
        // 手札にある間【突進】を持ち、場に出ても持ったまま [rule:grant.hand-keyword]。
        let db = splits_and_transforms_db();
        // 手札の3枚目は、場に出ないスペル（カード8）にして、死の確認だけを起こす。
        let mut g = start(&db, &[ICAROS, ARTIFACT, 8]);
        g.step(&db, Action::Play { hand: 0 }).expect("play icaros");
        assert_eq!(
            picks(&g, &db),
            vec![Pick::Hand(0)],
            "only the artifact follower"
        );
        g.step(&db, Action::Choose(Pick::Hand(0)))
            .expect("choose the artifact");
        let me = g.player(Seat::First);
        assert!(me.hand[0].state().keywords.contains(Keywords::RUSH), "rush");
        assert_eq!(me.hand[0].granted().len(), 1, "the granted last words");
        // 場に出して破壊すると、付与された【ラストワード】でデッキから1枚引く。
        g.step(&db, Action::Play { hand: 0 })
            .expect("play the artifact follower");
        assert!(
            g.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::RUSH)
        );
        assert_eq!(g.player(Seat::First).board[0].granted.len(), 1);
        let hand_before = g.player(Seat::First).hand.len();
        let deck_before = g.player(Seat::First).deck.len();
        player_mut(&mut g, Seat::First).board[0].life = 0;
        // 何かの能力の解決で死の確認を起こす（場のフォロワーは能力の解決の後に取り除かれる）。
        g.step(&db, Action::Play { hand: 0 })
            .expect("play a filler spell");
        let me = g.player(Seat::First);
        assert!(me.board.is_empty(), "the follower at 0 life is removed");
        assert_eq!(me.deck.len(), deck_before - 1, "drew 1 from the deck");
        assert_eq!(me.hand.len(), hand_before, "drew 1 and played 1");
    }
}

mod granted_text {
    use crate::cards::granted_text::*;

    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, Evolution, Game,
        Keywords, Pick, Seat, Trigger, TurnSide, Watch,
    };

    /// 自分のターン終了時にトークンを1枚出す印刷された能力を持つフォロワー。
    const PRINTED_SUMMON: u32 = 887;
    /// 能力を持たないフォロワー。与えられたテキストだけを持つ個体にする。
    const PLAIN: u32 = 888;
    /// `PRINTED_SUMMON` が出すトークン。
    const TOKEN: u32 = 889;
    /// 持ち主のターン終了時にリーダーへ1ダメージを与えるテキストの付与元。
    const GIVE_OWN_TURN_END_DAMAGE: u32 = 890;

    fn granted_order_db() -> CardDb {
        let mut db = granted_text_db();
        db.insert(follower(
            PRINTED_SUMMON,
            1,
            vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Summon(CardId::new(TOKEN), 1.into()),
            )],
        ));
        db.insert(follower(TOKEN, 1, Vec::new()));
        db.insert(follower(PLAIN, 1, Vec::new()));
        db.insert(follower(
            GIVE_OWN_TURN_END_DAMAGE,
            1,
            vec![Ability::granted(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Damage(Target::OwnLeader, 1.into()),
            )],
        ));
        db
    }

    /// 与えられた「持ち主のターンが終わるとき自身を破壊する」能力は、与えられたカードの持ち主のターンが終わるときにだけ働く《カードQ&A:10261120》（与えた側のターン終了時には働かない）。
    #[test]
    fn granted_own_turn_end_waits_for_the_holders_turn() {
        let db = granted_text_db();
        let mut g = setup(&db);
        let mut u = make_unit(700, 1, CardKind::Follower, 1, 5, Keywords::NONE, 0);
        u.granted.push((CardId::new(GIVE_DESTROY), 0));
        player_mut(&mut g, Seat::Second).board.push(u);

        // 与えた側（先手）のターン終了時には働かない。
        end_turns(&mut g, &db, 1);
        assert_eq!(
            g.player(Seat::Second).board.len(),
            1,
            "not destroyed at the end of the giver's (opponent's) turn"
        );

        // 持ち主（後手）のターン終了時に破壊される。
        end_turns(&mut g, &db, 1);
        assert!(
            g.player(Seat::Second).board.is_empty(),
            "destroyed at the end of the holder's turn"
        );
    }

    /// 超進化したフォロワーは、与えられた「持ち主のターンが終わるとき自身を破壊する」能力では破壊されない
    /// [rule:evolve.super-indestructible-own] [rule:evolve.super-rules-kept] 《カードQ&A:10261120》。
    #[test]
    fn granted_own_turn_end_does_not_destroy_a_super_evolved_follower() {
        let db = granted_text_db();
        let mut g = setup(&db);
        let mut u = make_unit(700, 1, CardKind::Follower, 1, 9, Keywords::NONE, 0);
        u.evolution = Evolution::SuperEvolved;
        u.granted.push((CardId::new(GIVE_DESTROY), 0));
        player_mut(&mut g, Seat::Second).board.push(u);

        end_turns(&mut g, &db, 2);
        assert_eq!(
            g.player(Seat::Second).board.len(),
            1,
            "a super-evolved follower is not destroyed at its own turn end"
        );
    }

    /// 「ターン終了時」とだけ書かれた与えられたテキストは、お互いのターン終了時に働く 《カードQ&A:10214120》。
    #[test]
    fn granted_turn_end_works_at_both_turn_ends() {
        let db = granted_text_db();
        let mut g = setup(&db);
        let mut u = make_unit(700, 1, CardKind::Follower, 1, 9, Keywords::NONE, 0);
        u.granted.push((CardId::new(GIVE_LEADER_DAMAGE), 0));
        player_mut(&mut g, Seat::Second).board.push(u);

        let before = g.player(Seat::Second).life;
        // 与えた側のターン終了時にも、「自分のリーダー」は持ち主のリーダーを指すので、持ち主のリーダーが1ダメージを受ける。
        end_turns(&mut g, &db, 1);
        assert_eq!(g.player(Seat::Second).life, before - 1);
        // 持ち主のターン終了時にもう1ダメージ。
        end_turns(&mut g, &db, 1);
        assert_eq!(g.player(Seat::Second).life, before - 2);
    }

    /// 与えるテキストの雛形を印刷したカードは、自分のターン終了時にその雛形を自分で働かせない。
    #[test]
    fn a_giver_does_not_run_the_template_it_prints() {
        let db = granted_text_db();
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).board.push(make_unit(
            700,
            GIVE_DESTROY,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        ));

        end_turns(&mut g, &db, 2);

        assert_eq!(
            g.player(Seat::First).board.len(),
            1,
            "the card that prints the template is not destroyed by it"
        );
    }

    /// 「ターン終了時」の雛形を印刷したカードも、その雛形を自分で働かせない。
    #[test]
    fn a_giver_does_not_run_the_turn_end_template_it_prints() {
        let db = granted_text_db();
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).board.push(make_unit(
            701,
            GIVE_LEADER_DAMAGE,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
        ));
        let before = g.player(Seat::First).life;

        end_turns(&mut g, &db, 2);

        assert_eq!(
            g.player(Seat::First).life,
            before,
            "the leader is not damaged by the template the card prints"
        );
    }

    /// 【ラストワード】の「これが進化後なら」は、破壊された時点の進化を参照する [rule:grant.lastword-evolved-state]。
    /// 破壊されたカードはすでに盤面にないので、盤面を参照すると常に偽になる。
    #[test]
    fn last_words_read_the_unit_as_it_died() {
        let db = granted_text_db();
        let mut g = setup(&db);

        // 進化していないときは働かない。
        player_mut(&mut g, Seat::First).board.push(make_unit(
            700,
            EVOLVED_LAST_WORDS,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        ));
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(400, WRATH));
        let before = g.player(Seat::Second).life;
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            g.player(Seat::Second).life,
            before,
            "no 4 damage before evolution"
        );

        // 進化してから破壊されると働く。
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).board.push(make_unit(
            700,
            EVOLVED_LAST_WORDS,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        ));
        player_mut(&mut g, Seat::First).ep = 2;
        g.step(&db, Action::Evolve { unit: 0 }).unwrap();
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(401, WRATH));
        let before = g.player(Seat::Second).life;
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            g.player(Seat::Second).life,
            before - 4,
            "after evolution the last words deal 4"
        );
    }

    /// 同じ契機では、印刷された能力が与えられたテキストより先に働く [rule:text.granted-after-printed]。
    /// 与えられたテキストが先なら、破壊されたユニットの印刷された能力は働かない [rule:resolve.left-field]。
    #[test]
    fn printed_abilities_work_before_granted_text() {
        let db = granted_order_db();
        let mut g = setup(&db);
        let mut u = make_unit(
            700,
            PRINTED_SUMMON,
            CardKind::Follower,
            1,
            5,
            Keywords::NONE,
            0,
        );
        u.granted.push((CardId::new(GIVE_DESTROY), 0));
        player_mut(&mut g, Seat::First).board.push(u);

        end_turns(&mut g, &db, 1);

        let board = &g.player(Seat::First).board;
        assert_eq!(board.len(), 1, "the token from the printed ability");
        assert_eq!(
            board[0].card,
            CardId::new(TOKEN),
            "the printed ability worked before the granted text destroyed the unit"
        );
    }

    /// 同じ契機の与えられたテキストが2つあるとき、与えた順に働く [rule:text.granted-after-printed]。
    /// 先に与えたテキストがユニットを場から離すと、後に与えたテキストは働かない [rule:resolve.left-field]。
    #[test]
    fn granted_texts_work_in_the_order_they_were_given() {
        let db = granted_order_db();
        // 破壊を先に与える：破壊が先に働き、後に与えた1ダメージは働かない。
        let mut g = setup(&db);
        let mut u = make_unit(700, PLAIN, CardKind::Follower, 1, 5, Keywords::NONE, 0);
        u.granted.push((CardId::new(GIVE_DESTROY), 0));
        u.granted.push((CardId::new(GIVE_OWN_TURN_END_DAMAGE), 0));
        player_mut(&mut g, Seat::First).board.push(u);
        let before = g.player(Seat::First).life;

        end_turns(&mut g, &db, 1);

        assert!(
            g.player(Seat::First).board.is_empty(),
            "the first granted text destroyed the unit"
        );
        assert_eq!(
            g.player(Seat::First).life,
            before,
            "the second granted text did not work after the unit left the field"
        );

        // 1ダメージを先に与える：1ダメージが先に働き、その後に破壊される。
        let mut g = setup(&db);
        let mut u = make_unit(700, PLAIN, CardKind::Follower, 1, 5, Keywords::NONE, 0);
        u.granted.push((CardId::new(GIVE_OWN_TURN_END_DAMAGE), 0));
        u.granted.push((CardId::new(GIVE_DESTROY), 0));
        player_mut(&mut g, Seat::First).board.push(u);
        let before = g.player(Seat::First).life;

        end_turns(&mut g, &db, 1);

        assert_eq!(
            g.player(Seat::First).life,
            before - 1,
            "the first granted text damaged the leader"
        );
        assert!(
            g.player(Seat::First).board.is_empty(),
            "the second granted text destroyed the unit"
        );
    }

    /// 付与された【ラストワード】は、カード自身の印刷された【ラストワード】の後に働く [rule:grant.lastword-after-own]。
    #[test]
    fn printed_last_word_works_before_the_granted_one() {
        const PRINTED_LW: u32 = 891;
        const GIVE_LW_HEAL: u32 = 892;
        let mut db = granted_text_db();
        db.insert(follower(
            PRINTED_LW,
            1,
            vec![Ability::new(
                cardsim_core::Trigger::last_words(),
                Effect::Damage(Target::EnemyLeader, 5.into()),
            )],
        ));
        db.insert(follower(
            GIVE_LW_HEAL,
            1,
            vec![Ability::granted(
                cardsim_core::Trigger::last_words(),
                Effect::Heal(Target::EnemyLeader, 1.into()),
            )],
        ));
        let mut g = setup(&db);
        let mut u = make_unit(700, PRINTED_LW, CardKind::Follower, 1, 1, Keywords::NONE, 0);
        u.granted.push((CardId::new(GIVE_LW_HEAL), 0));
        player_mut(&mut g, Seat::First).board.push(u);
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(410, WRATH));
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert_eq!(
            g.player(Seat::Second).life,
            16,
            "printed 5 damage then the granted heal 1"
        );
    }

    /// 付与された【ラストワード】が複数あるときは、与えた順に働く [rule:grant.lastword-order]。
    #[test]
    fn granted_last_words_work_in_the_order_they_were_given() {
        const GIVE_LW_DAMAGE: u32 = 893;
        const GIVE_LW_HEAL: u32 = 894;
        let mut db = granted_text_db();
        db.insert(follower(PLAIN, 1, Vec::new()));
        db.insert(follower(
            GIVE_LW_DAMAGE,
            1,
            vec![Ability::granted(
                cardsim_core::Trigger::last_words(),
                Effect::Damage(Target::EnemyLeader, 5.into()),
            )],
        ));
        db.insert(follower(
            GIVE_LW_HEAL,
            1,
            vec![Ability::granted(
                cardsim_core::Trigger::last_words(),
                Effect::Heal(Target::EnemyLeader, 1.into()),
            )],
        ));
        for (order, expected) in [
            ([GIVE_LW_DAMAGE, GIVE_LW_HEAL], 16),
            ([GIVE_LW_HEAL, GIVE_LW_DAMAGE], 15),
        ] {
            let mut g = setup(&db);
            let mut u = make_unit(700, PLAIN, CardKind::Follower, 1, 1, Keywords::NONE, 0);
            for &card in &order {
                u.granted.push((CardId::new(card), 0));
            }
            player_mut(&mut g, Seat::First).board.push(u);
            player_mut(&mut g, Seat::First)
                .hand
                .push(make_hand_card(410, WRATH));
            g.step(&db, Action::Play { hand: 0 }).expect("play");
            assert_eq!(
                g.player(Seat::Second).life,
                expected,
                "granted last words in the order {order:?}"
            );
        }
    }

    /// 手札で【ラストワード】を失っても、ほかの付与テキストは残り、場に出た後も働く [rule:grant.lose-lastword]。
    #[test]
    fn losing_last_words_in_the_hand_keeps_the_other_granted_text() {
        const GRANT_BOTH: u32 = 896;
        const LOSE_HAND_LAST_WORDS: u32 = 897;
        let mut db = granted_text_db();
        db.insert(follower(PLAIN, 1, Vec::new()));
        db.insert(CardDef {
            id: CardId::new(GRANT_BOTH),
            name: "grant two texts".to_string(),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::Seq(vec![
                        Effect::GrantText(Target::Chosen(0), 1),
                        Effect::GrantText(Target::Chosen(0), 2),
                    ]),
                )
                .choose(ChoiceFilter::AllyHandFollower, 1),
                Ability::granted(
                    Trigger::last_words(),
                    Effect::Damage(Target::EnemyLeader, 5.into()),
                ),
                Ability::granted(
                    Watch::on(Event::TurnEnd(TurnSide::Own)),
                    Effect::Destroy(Target::This),
                ),
            ],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(LOSE_HAND_LAST_WORDS),
            name: "lose last words in hand".to_string(),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::LoseLastWords(Target::Chosen(0)))
                    .choose(ChoiceFilter::AllyHandFollower, 1),
            ],
            ..Default::default()
        });
        let mut g = setup(&db);
        {
            let me = player_mut(&mut g, Seat::First);
            me.pp = 10;
            me.max_pp = 10;
            me.hand = vec![
                make_hand_card(900, GRANT_BOTH),
                make_hand_card(901, LOSE_HAND_LAST_WORDS),
                make_hand_card(902, PLAIN),
            ];
        }
        let hand_of = |g: &Game, card: u32| {
            g.player(Seat::First)
                .hand
                .iter()
                .position(|h| h.card() == CardId::new(card))
                .expect("the card in hand")
        };
        g.step(&db, Action::Play { hand: 0 }).expect("grant both");
        let target = hand_of(&g, PLAIN);
        g.step(&db, Action::Choose(Pick::Hand(target)))
            .expect("choose the follower");
        assert_eq!(
            g.player(Seat::First).hand[hand_of(&g, PLAIN)].granted(),
            &[(CardId::new(GRANT_BOTH), 1), (CardId::new(GRANT_BOTH), 2)]
        );
        let hand = hand_of(&g, LOSE_HAND_LAST_WORDS);
        g.step(&db, Action::Play { hand }).expect("lose last words");
        let target = hand_of(&g, PLAIN);
        g.step(&db, Action::Choose(Pick::Hand(target)))
            .expect("choose the follower");
        assert_eq!(
            g.player(Seat::First).hand[hand_of(&g, PLAIN)].granted(),
            &[(CardId::new(GRANT_BOTH), 2)],
            "only the granted last words is lost"
        );
        let hand = hand_of(&g, PLAIN);
        g.step(&db, Action::Play { hand })
            .expect("play the follower");
        assert_eq!(
            g.player(Seat::First).board[0].granted,
            vec![(CardId::new(GRANT_BOTH), 2)]
        );
        let enemy_life = g.player(Seat::Second).life;
        end_turns(&mut g, &db, 1);
        assert!(
            g.player(Seat::First).board.is_empty(),
            "the non-last-word text destroys the holder at its own turn end"
        );
        assert_eq!(
            g.player(Seat::Second).life,
            enemy_life,
            "the lost last word does not work"
        );
    }

    /// 「能力すべてを失う」を受けた後に、新たに付与された能力やステータス強化は正常に働く [rule:silence.later-grants]。
    #[test]
    fn a_later_buff_keyword_and_last_word_work_after_the_loss() {
        const SILENCE_BUFF_GRANT: u32 = 895;
        let mut db = granted_text_db();
        db.insert(CardDef {
            id: CardId::new(SILENCE_BUFF_GRANT),
            name: "silence then buff grant and last word".to_string(),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::Seq(vec![
                        Effect::LoseAbilities(Target::Chosen(0)),
                        Effect::Buff(Target::Chosen(0), 2, 1),
                        Effect::Grant(Target::Chosen(0), Keywords::RUSH.into()),
                        Effect::GrantText(Target::Chosen(0), 1),
                    ]),
                )
                .choose(ChoiceFilter::AllyFollower, 1),
                Ability::granted(
                    Trigger::last_words(),
                    Effect::Damage(Target::EnemyLeader, 4.into()),
                ),
            ],
            ..Default::default()
        });
        let mut g = setup(&db);
        {
            let me = player_mut(&mut g, Seat::First);
            me.pp = 10;
            me.max_pp = 10;
            me.board.push(make_unit(
                600,
                EVOLVED_LAST_WORDS,
                CardKind::Follower,
                2,
                2,
                Keywords::WARD,
                0,
            ));
            me.hand = vec![
                make_hand_card(900, SILENCE_BUFF_GRANT),
                make_hand_card(901, WRATH),
            ];
        }
        g.step(&db, Action::Play { hand: 0 })
            .expect("silence then grant");
        g.step(&db, Action::Choose(Pick::Ally(0)))
            .expect("choose the follower");
        {
            let u = &g.player(Seat::First).board[0];
            assert!(u.lost_all_abilities(&db));
            assert_eq!((u.atk, u.life), (4, 3), "the later +2/+1 works");
            assert!(
                u.keywords.contains(Keywords::RUSH) && !u.keywords.contains(Keywords::WARD),
                "the keyword granted after the loss works and the old one stays lost"
            );
        }
        g.step(&db, Action::Play { hand: 0 })
            .expect("destroy the follower");
        assert_eq!(
            g.player(Seat::Second).life,
            16,
            "the last word granted after the loss deals 4"
        );
    }
}

mod entry {
    use cardsim_core::{Gift, GiftItem, Keywords, Rewrite, Until};

    #[test]
    fn gift_builds_the_same_gift_as_the_struct_form() {
        let keyword: Gift = Keywords::RUSH.into();
        assert_eq!(
            keyword,
            Gift {
                keywords: Keywords::RUSH,
                rewrites: Vec::new(),
                until: Until::Permanent,
            }
        );
        assert_eq!(
            Rewrite::CannotAttack.until(Until::OpponentTurnEnd),
            Gift {
                keywords: Keywords::NONE,
                rewrites: vec![Rewrite::CannotAttack],
                until: Until::OpponentTurnEnd,
            }
        );
        assert_eq!(
            Keywords::WARD.and(Rewrite::IndestructibleByAbilities),
            Gift {
                keywords: Keywords::WARD,
                rewrites: vec![Rewrite::IndestructibleByAbilities],
                until: Until::Permanent,
            }
        );
        assert_eq!(
            Keywords::RUSH
                .and(Rewrite::CannotAttack)
                .and(Rewrite::ChoiceLock)
                .until(Until::EndOfTurn),
            Gift {
                keywords: Keywords::RUSH,
                rewrites: vec![Rewrite::CannotAttack, Rewrite::ChoiceLock],
                until: Until::EndOfTurn,
            }
        );
    }

    #[test]
    fn gift_item_carries_only_keywords_and_rewrites() {
        let rewrite: GiftItem = Rewrite::CannotAttack.into();
        let keywords: GiftItem = Keywords::WARD.into();
        assert_eq!(
            Keywords::RUSH.and(rewrite).and(keywords),
            Gift {
                keywords: Keywords::RUSH | Keywords::WARD,
                rewrites: vec![Rewrite::CannotAttack],
                until: Until::Permanent,
            }
        );
    }
}

/// 場に出た後に持たせるタイプ [rule:grant.tribe]。
mod granted_tribes {
    use crate::cards::builders::*;
    use cardsim_core::effect::{Actor, Event, Target};
    use cardsim_core::{Ability, CardDb, CardDef, CardId, Effect, Seat, Tribes, Watch};

    const PLAIN: u32 = 510;
    const BORN_SNOWMAN: u32 = 511;
    const ENTRY_WATCHER: u32 = 512;
    const SUMMON_THEN_GRANT: u32 = 513;
    const SUMMON_BORN: u32 = 514;
    const BUFF_SNOWMEN: u32 = 515;
    const COPY_SNOWMEN: u32 = 516;

    fn test_db() -> CardDb {
        db_with([
            follower(PLAIN, 1, 1, Vec::new()),
            CardDef {
                tribes: Tribes::SNOWMAN,
                ..follower(BORN_SNOWMAN, 1, 1, Vec::new())
            },
            follower(
                ENTRY_WATCHER,
                1,
                1,
                vec![Ability::new(
                    Watch::on(Event::Entered)
                        .by(Actor::OtherAlly)
                        .tribe(Tribes::SNOWMAN),
                    Effect::Damage(Target::EnemyLeader, 1.into()),
                )],
            ),
            spell(
                SUMMON_THEN_GRANT,
                Effect::Seq(vec![
                    Effect::Summon(CardId::new(PLAIN), 1.into()),
                    Effect::GrantTribes(Target::Summoned, Tribes::SNOWMAN),
                ]),
            ),
            spell(
                SUMMON_BORN,
                Effect::Summon(CardId::new(BORN_SNOWMAN), 1.into()),
            ),
            spell(
                BUFF_SNOWMEN,
                Effect::Buff(Target::AllyFollowersOfTribe(Tribes::SNOWMAN), 2, 0),
            ),
            spell(
                COPY_SNOWMEN,
                Effect::CopyToBoard(Target::AllyFollowersOfTribe(Tribes::SNOWMAN), 1.into()),
            ),
        ])
    }

    #[test]
    fn a_tribe_granted_after_entry_is_not_seen_by_the_entry_ability() {
        let db = test_db();
        for (card, damage) in [(SUMMON_THEN_GRANT, 0), (SUMMON_BORN, 1)] {
            let mut g = setup(&db, &[card]);
            player_mut(&mut g, Seat::First).board = vec![unit(600, ENTRY_WATCHER, 1, 1)];
            play(&mut g, &db, 0);
            assert_eq!(20 - g.player(Seat::Second).life, damage, "card {card}");
        }
    }

    #[test]
    fn a_later_effect_on_the_tribe_and_a_copy_see_the_granted_tribe() {
        let db = test_db();
        let mut g = setup(&db, &[SUMMON_THEN_GRANT, BUFF_SNOWMEN, COPY_SNOWMEN]);
        player_mut(&mut g, Seat::First).board = vec![unit(600, PLAIN, 1, 1)];
        play(&mut g, &db, 0);
        play(&mut g, &db, 0);
        let atks: Vec<i32> = g.player(Seat::First).board.iter().map(|u| u.atk).collect();
        assert_eq!(atks, [1, 3], "only the granted one is a snowman");
        play(&mut g, &db, 0);
        let board = &g.player(Seat::First).board;
        assert_eq!(board.len(), 3);
        assert!(
            board[2].tribes.matches(Tribes::SNOWMAN),
            "the copy keeps it"
        );
        assert!(!board[0].tribes.matches(Tribes::SNOWMAN));
    }
}
