//! 数える：コンボ・連携・場に出た数・破壊された数 [rule:combo.count] ほか。

mod combo {
    use crate::cards::combo::*;

    use cardsim_core::{Action, Seat};

    #[test]
    fn combo_counts_the_card_being_played() {
        let db = combo_db();
        let mut g = setup(&db, &[X_SPELL, X_SPELL, X_SPELL]);
        assert_eq!(g.player(Seat::First).combo, 0);
        let mut life = enemy_life(&g);
        for n in 1..=3 {
            play_first(&mut g, &db);
            assert_eq!(g.player(Seat::First).combo, n);
            assert_eq!(
                life - enemy_life(&g),
                i32::from(n),
                "card {n} sees combo {n}"
            );
            life = enemy_life(&g);
        }
    }

    #[test]
    fn combo_three_works_on_the_third_card_only() {
        let db = combo_db();
        let mut g = setup(&db, &[COMBO_3_BUFF, COMBO_3_BUFF, COMBO_3_BUFF]);
        for _ in 0..3 {
            play_first(&mut g, &db);
        }
        let stats: Vec<(i32, i32)> = g
            .player(Seat::First)
            .board
            .iter()
            .map(|u| (u.atk, u.life))
            .collect();
        assert_eq!(stats, vec![(1, 1), (1, 1), (2, 2)]);
    }

    #[test]
    fn cards_put_onto_the_board_by_effects_do_not_count() {
        let db = combo_db();
        let mut g = setup(&db, &[SUMMON_SPELL, X_SPELL]);
        play_first(&mut g, &db);
        assert_eq!(g.player(Seat::First).board.len(), 2);
        assert_eq!(g.player(Seat::First).combo, 1);
        let life = enemy_life(&g);
        play_first(&mut g, &db);
        assert_eq!(life - enemy_life(&g), 2);
    }

    #[test]
    fn add_combo_raises_the_count_for_later_cards() {
        // 1枚目に(card:10011120)をプレイするとコンボは2になり、次にプレイするカードは3として判定される [rule:combo.plus-one]。
        let db = combo_db();
        let mut g = setup(&db, &[ADD_COMBO, COMBO_3_BUFF]);
        play_first(&mut g, &db);
        assert_eq!(g.player(Seat::First).combo, 2);
        play_first(&mut g, &db);
        assert_eq!(g.player(Seat::First).combo, 3);
        let buffed = &g.player(Seat::First).board[1];
        assert_eq!((buffed.atk, buffed.life), (2, 2));
    }

    // ターン終了時のコンボはそのターンにプレイしたカードの最終合計で判定する [rule:combo.turn-end]。
    #[test]
    fn turn_end_combo_uses_the_final_count() {
        let db = combo_db();
        // 1枚目にアミュレット、さらに2回プレイ：ターンの終わりにコンボ3 → 引く。
        let mut g = setup(&db, &[END_AMULET, X_SPELL, X_SPELL]);
        for _ in 0..3 {
            play_first(&mut g, &db);
        }
        let hand = g.player(Seat::First).hand.len();
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::First).hand.len(), hand + 1);

        // プレイが2回だけ：引かない。
        let mut g = setup(&db, &[END_AMULET, X_SPELL]);
        for _ in 0..2 {
            play_first(&mut g, &db);
        }
        let hand = g.player(Seat::First).hand.len();
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::First).hand.len(), hand);
    }

    #[test]
    fn draw_x_draws_combo_cards() {
        let db = combo_db();
        let mut g = setup(&db, &[X_SPELL, X_SPELL, DRAW_X]);
        play_first(&mut g, &db);
        play_first(&mut g, &db);
        let deck = g.player(Seat::First).deck.len();
        play_first(&mut g, &db);
        assert_eq!(deck - g.player(Seat::First).deck.len(), 3);
        assert_eq!(g.player(Seat::First).hand.len(), 3);
    }

    #[test]
    fn x_is_this_followers_attack() {
        let db = combo_db();
        let mut g = setup(&db, &[ATK_X]);
        let life = enemy_life(&g);
        play_first(&mut g, &db);
        assert_eq!(life - enemy_life(&g), 3);
    }

    #[test]
    fn combo_resets_at_every_turn_start() {
        let db = combo_db();
        let mut g = setup(&db, &[X_SPELL, ADD_COMBO]);
        play_first(&mut g, &db);
        play_first(&mut g, &db);
        assert_eq!(g.player(Seat::First).combo, 3);
        g.step(&db, Action::EndTurn).unwrap();
        // 「このターン中に自分がプレイした」：相手のターンの間はコンボ0。
        assert_eq!(g.player(Seat::First).combo, 0);
        g.step(&db, Action::EndTurn).unwrap();
        assert_eq!(g.player(Seat::First).combo, 0);
    }
}

mod artifacts_and_puppets {
    use crate::cards::artifacts_and_puppets::*;

    use cardsim_core::{Action, CardId, Seat};

    // このバトルで場に出たアーティファクトフォロワーの種類は同名で数える [fact:card-id.same-name] [rule:count.artifact-kinds]。
    // 効果で直接出たトークンも数えるが、場の上限で出られなかったものは数えない [rule:count.artifact-kinds-tokens]。
    #[test]
    fn this_enters_fires_for_summons_and_counts_artifact_kinds() {
        let db = portal_db();
        let mut g = setup(&db, &[SUMMON_ANALYZE, SUMMON_ANALYZE]);
        let deck = g.player(Seat::First).deck.len();
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let me = g.player(Seat::First);
        assert_eq!(me.deck.len(), deck - 2, "each summoned artifact drew");
        assert_eq!(
            me.tally.artifacts_entered.len(),
            1,
            "the same card counts once"
        );

        // 場が埋まっていると、アーティファクトは消滅し、何も引かない。
        let mut g = setup(&db, &[SUMMON_ANALYZE]);
        player_mut(&mut g, Seat::First).board = (0..5).map(|i| unit(600 + i, 1, 1, 1)).collect();
        let deck = g.player(Seat::First).deck.len();
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(g.player(Seat::First).deck.len(), deck);
        assert!(g.player(Seat::First).tally.artifacts_entered.is_empty());
    }

    // 破壊されたフォロワーとアミュレットは別々に記録し、破壊されたカードを種類ごとに数える [rule:count.destroyed-two-kinds]。
    #[test]
    fn destroyed_followers_are_recorded_and_copied_by_kind() {
        let db = portal_db();
        let mut g = setup(&db, &[REVIVE]);
        player_mut(&mut g, Seat::First).tally.destroyed_followers = vec![
            CardId::new(PUPPET),
            CardId::new(PUPPET),
            CardId::new(ANCIENT),
        ];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let mut got: Vec<u32> = g
            .player(Seat::First)
            .hand
            .iter()
            .map(|h| h.card().raw())
            .collect();
        got.sort_unstable();
        assert_eq!(got, vec![PUPPET, ANCIENT], "two different kinds");

        // 破壊されたカードが1種類だけなら、1枚だけ手札に加わる。
        let mut g = setup(&db, &[REVIVE]);
        player_mut(&mut g, Seat::First).tally.destroyed_followers =
            vec![CardId::new(PUPPET), CardId::new(PUPPET)];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(g.player(Seat::First).hand.len(), 1);
    }
}

mod deck_cards {
    use crate::cards::deck_cards::*;

    use cardsim_core::{Action, CardId, CardKind, Keywords, Seat};

    // ----- 元のコストが最大のアミュレット ------------------------------

    // 破壊されたアミュレットは、破壊されたフォロワーとは別に記録される [rule:count.destroyed-two-kinds]。
    #[test]
    fn mieve_calls_back_only_the_most_expensive_destroyed_amulet() {
        // (card:10162130)：このバトルで破壊された自分のアミュレットのうち、元のコストが最大のものからランダムに1枚、その同名のカードを1枚自分の場に出す。
        let db = deck_cards_db();
        // 場に出ないスペル（`CardId(8)`）を、死の確認を起こすためだけに使う。
        let mut g = start(&db, &[8, 8, 8, 8], &[FOLLOWER_1]);
        player_mut(&mut g, Seat::First).tally.destroyed_amulets = vec![
            CardId::new(AMULET_TWO),
            CardId::new(AMULET_THREE),
            CardId::new(AMULET_FIVE_A),
            CardId::new(AMULET_FIVE_B),
            CardId::new(AMULET_FIVE_A),
        ];
        let unit = make_unit(50, MIEVE, CardKind::Follower, 5, 7, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(unit);
        // 進化して攻撃する代わりに、破壊だけを起こす（能力の解決で死の確認をする）。
        player_mut(&mut g, Seat::First).board[0].life = 0;
        g.step(&db, Action::Play { hand: 0 })
            .expect("play a filler");
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 1, "the last words put out exactly one");
        let came = me.board[0].card.raw();
        assert!(
            came == AMULET_FIVE_A || came == AMULET_FIVE_B,
            "only the costliest (5) amulet comes out (came: {came})"
        );
    }
}
