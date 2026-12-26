//! リソースと場の上限、決着 [rule:zones.board-limit] ほか。

mod basic_rules {
    use crate::common::*;
    use cardsim_core::{
        Action, CardId, CardKind, Keywords, Outcome, Phase, Seat, Target, ViewEvent,
    };

    // PPは自分のターンごとに1増え、10で止まる [rule:zones.pp]。
    #[test]
    fn pp_grows_by_one_and_caps_at_ten() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);

        for own_turn in 1..=12 {
            let expected_pp = (own_turn as u8).min(10);
            assert_eq!(game.player(Seat::First).turns_taken, own_turn);
            assert_eq!(game.player(Seat::First).max_pp, expected_pp);
            assert_eq!(game.player(Seat::First).pp, expected_pp);

            game.step(&db, Action::EndTurn).unwrap();

            assert_eq!(game.player(Seat::Second).turns_taken, own_turn);
            assert_eq!(game.player(Seat::Second).max_pp, expected_pp);
            assert_eq!(game.player(Seat::Second).pp, expected_pp);

            game.step(&db, Action::EndTurn).unwrap();
        }
    }

    // リーダーの体力は20 [rule:zones.leader-life]。
    #[test]
    fn leader_life_is_twenty() {
        let db = db();
        let game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        for seat in [Seat::First, Seat::Second] {
            assert_eq!(
                (game.player(seat).life, game.player(seat).max_life),
                (20, 20)
            );
        }
    }

    // 手札の上限：手札が9枚なら、ターンのドローで引いたカードは手札に加わらず、墓場を増やす。
    // 消滅ではない [rule:zones.hand-limit]。
    #[test]
    fn hand_limit_overflow_fills_the_cemetery() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        // 山札には、ほかのカードと区別できるカードを1枚だけ置く。
        let top = deck_card(&mut game, 2);
        let drawn = top.card();
        let p1 = player_mut(&mut game, Seat::First);
        p1.deck.clear();
        p1.deck.push(top);

        let p1 = player_mut(&mut game, Seat::First);
        p1.hand.clear();
        for i in 0..9 {
            p1.hand.push(make_hand_card(1000 + i, 1));
        }
        assert_eq!(game.player(Seat::First).hand.len(), 9);
        assert!(game.player(Seat::First).banished.is_empty());
        assert_eq!(game.player(Seat::First).cemetery, 0);

        game.step(&db, Action::EndTurn).unwrap();
        let moments = game
            .step_recording(&db, Action::EndTurn)
            .expect("the turn ends");
        assert!(
            moments.iter().any(|moment| matches!(
                moment.event,
                ViewEvent::Burned { seat: Seat::First, card, .. } if card.truth == drawn
            )),
            "the only card in the deck burned"
        );

        let p1_after = game.player(Seat::First);
        assert_eq!(p1_after.hand.len(), 9);
        assert!(p1_after.banished.is_empty(), "the overflow is not banished");
        assert_eq!(p1_after.cemetery, 1);
        assert_eq!(p1_after.cards_sent_to_cemetery, 1);
    }

    // デッキ切れ：ターン開始時に空のデッキから引くと、引いた側が負けて `Phase::Over` になる。
    #[test]
    fn deck_out_at_turn_start() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);

        player_mut(&mut game, Seat::First).deck.clear();

        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.phase, Phase::Main(Seat::Second));

        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.phase, Phase::Over(Outcome::Win(Seat::Second)));
        assert!(game.is_over());
    }

    // 場の上限：場に5体いると、フォロワーとアミュレットはプレイできず、スペルはプレイできる。
    #[test]
    fn board_limit_allows_spells_only() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);

        let p1 = player_mut(&mut game, Seat::First);
        p1.pp = 10;
        p1.max_pp = 10;
        p1.board.clear();
        for i in 0..5 {
            p1.board.push(make_unit(
                100 + i,
                1,
                CardKind::Follower,
                1,
                1,
                Keywords::NONE,
                1,
            ));
        }
        assert_eq!(p1.board.len(), 5);

        p1.hand.clear();
        p1.hand.push(make_hand_card(1010, 1)); // フォロワー（コスト1）
        p1.hand.push(make_hand_card(1011, 9)); // アミュレット（コスト1）
        p1.hand.push(make_hand_card(1012, 8)); // スペル（コスト1）

        let legal = game.legal_actions(&db);
        assert!(!legal.contains(&Action::Play { hand: 0 }));
        assert!(!legal.contains(&Action::Play { hand: 1 }));
        assert!(legal.contains(&Action::Play { hand: 2 }));

        let moments = game
            .step_recording(&db, Action::Play { hand: 2 })
            .expect("the spell is playable");
        assert!(
            moments.iter().any(|moment| matches!(
                moment.event,
                ViewEvent::PutInCemetery { seat: Seat::First, card } if card == CardId::new(8)
            )),
            "the played spell is in the cemetery"
        );
        assert_eq!(game.player(Seat::First).board.len(), 5);
        assert_eq!(game.player(Seat::First).cemetery, 1);
    }

    // リーダーの体力が0になると、攻撃した側の勝ちでゲームが終わる。終了後の `Game::legal_actions` は空。
    #[test]
    fn leader_zero_life_game_over() {
        let db = db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);

        player_mut(&mut game, Seat::Second).life = 2;
        let turn = game.turn;
        player_mut(&mut game, Seat::First).board.push(make_unit(
            101,
            4,
            CardKind::Follower,
            2,
            1,
            Keywords::STORM,
            turn,
        ));

        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .unwrap();

        assert_eq!(game.player(Seat::Second).life, 0);
        assert_eq!(game.phase, Phase::Over(Outcome::Win(Seat::First)));
        assert!(game.is_over());
        assert!(game.legal_actions(&db).is_empty());
    }
}

mod primitives {
    use crate::cards::primitives::*;

    use cardsim_core::{Effect, Seat};

    // PP回復はPP最大値を超えず、エクストラPPで増えた分の枠も回復しない [rule:zones.pp-recover-cap]。
    #[test]
    fn recover_pp_is_capped_by_max_pp() {
        let db = spell_db(Effect::RecoverPp(3.into()), None);
        let mut g = setup(&db, 0);
        cast(&mut g, &db);
        // 5 - 1（コスト）+ 3 = 7、最大値5で止まる。
        assert_eq!(g.player(Seat::First).pp, 5);

        let mut g = setup(&db, 0);
        player_mut(&mut g, Seat::First).pp = 2;
        cast(&mut g, &db);
        assert_eq!(g.player(Seat::First).pp, 4);
    }
}

mod rulings {
    use crate::cards::rulings::*;

    use cardsim_core::{Action, Evolution, Outcome, Phase, Seat, Target as AttackTarget};

    // ----- 勝敗 -------------------------------------------------------------------

    /// お互いのリーダーが同時に0になると、ターンプレイヤーでない側が勝つ [rule:zones.both-leaders-zero]。
    #[test]
    fn both_leaders_at_zero_the_non_turn_player_wins() {
        let db = faq_db();
        let mut g = setup(&db, &[BOTH3]);
        player_mut(&mut g, Seat::First).life = 3;
        player_mut(&mut g, Seat::Second).life = 3;
        play(&mut g, &db, 0);
        assert_eq!(g.phase, Phase::Over(Outcome::Win(Seat::Second)));
    }

    /// (card:10153310)：
    /// 両方のリーダーの体力が2のとき、相手のリーダーへの3ダメージが、自分のリーダーへの2ダメージより先にゲームを終わらせる [rule:zones.leader-zero] 《カードQ&A:10153310》。
    #[test]
    fn the_game_ends_as_soon_as_a_leader_reaches_zero() {
        let db = faq_db();
        let mut g = setup(&db, &[SNAKE]);
        player_mut(&mut g, Seat::First).life = 2;
        player_mut(&mut g, Seat::Second).life = 2;
        play(&mut g, &db, 0);
        assert_eq!(g.phase, Phase::Over(Outcome::Win(Seat::First)));
        assert_eq!(g.player(Seat::First).life, 2);
    }

    /// (card:90054120)：
    /// 「ぶっとび」の1ダメージで相手のリーダーが0になり、破壊されたフォロワーのラストワードが相手のリーダーを回復するより先に勝つ [rule:zones.leader-zero] 《カードQ&A:90054120》。
    /// ぶっとびは破壊の後、【ラストワード】より先に働く [rule:evolve.knockout-timing]。
    #[test]
    fn last_words_heal_comes_too_late_after_the_leader_reached_zero() {
        let db = faq_db();
        let mut g = setup(&db, &[]);
        let mut att = unit(10, 11, 4, 4);
        att.evolution = Evolution::SuperEvolved;
        player_mut(&mut g, Seat::First).board.push(att);
        player_mut(&mut g, Seat::Second)
            .board
            .push(unit(20, LW_HEAL, 1, 2));
        player_mut(&mut g, Seat::Second).life = 1;
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: AttackTarget::Follower(0),
            },
        )
        .unwrap();
        assert_eq!(g.phase, Phase::Over(Outcome::Win(Seat::First)));
    }
}

/// 名指しのカードを相手の手札に加える [rule:zones.hand-add-opponent]。
mod added_to_the_opponents_hand {
    use crate::cards::builders::*;
    use cardsim_core::{CardId, Effect, Seat};

    const GIFT: u32 = 520;
    const GIVE: u32 = 521;

    #[test]
    fn the_named_card_enters_the_opponents_hand_and_a_full_hand_fills_the_cemetery() {
        let db = db_with([
            follower(GIFT, 1, 1, Vec::new()),
            spell(GIVE, Effect::AddToOpponentHand(CardId::new(GIFT), 1.into())),
        ]);
        for (held, expected_hand, burned) in [(2, 3, 0), (9, 9, 1)] {
            let mut g = setup(&db, &[GIVE]);
            player_mut(&mut g, Seat::Second).hand =
                (0..held).map(|i| make_hand_card(700 + i, 1)).collect();
            let before = g.player(Seat::Second).clone();
            let own_cemetery = g.player(Seat::First).cemetery;
            play(&mut g, &db, 0);
            let opp = g.player(Seat::Second);
            assert_eq!(opp.hand.len(), expected_hand, "{held} held");
            assert_eq!(opp.cemetery, before.cemetery + burned);
            assert_eq!(opp.cards_created, before.cards_created + 1);
            // 使ったスペルだけが自分の墓場に入る。
            assert_eq!(g.player(Seat::First).cemetery, own_cemetery + 1);
            assert_eq!(g.player(Seat::First).hand.len(), 0);
        }
    }
}
