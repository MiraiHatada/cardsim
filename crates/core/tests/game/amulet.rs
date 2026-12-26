//! アミュレット [rule:amulet.countdown] ほか。

mod ordering {
    use crate::cards::ordering::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{CardId, CardKind, Effect, Keywords, Seat};

    /// 効果による「これはカウントダウンが0になると破壊される」。状態の変化はすぐ起こり、アミュレットは場を離れる。
    /// ラストワードは残りの段を待つ [rule:amulet.countdown] [rule:resolve.queue-order]。
    #[test]
    fn countdown_zero_from_an_effect_queues_the_last_words() {
        let db = order_db(Effect::Seq(vec![
            Effect::AddCountdownTo(Target::AllyAmulets, -1),
            Effect::AddCountdownTo(Target::AllyAmulets, -1),
            Effect::Buff(Target::AllyFollowers, 1, 1),
        ]));
        let mut g = setup(&db);
        let mut amulet = make_unit(600, AMULET_LW, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        amulet.countdown = Some(2);
        player_mut(&mut g, Seat::First).board = vec![amulet];
        cast(&mut g, &db);
        let board = &g.player(Seat::First).board;
        assert!(board.iter().all(|u| u.card != CardId::new(AMULET_LW)));
        assert_eq!(board.len(), 1);
        assert_eq!(board[0].card, CardId::new(PLAIN));
        assert_eq!(
            board[0].atk, 2,
            "the last words resolve after the buff step, so the summoned follower missed it"
        );
    }
}

mod effect_steps {
    use crate::cards::effect_steps::*;

    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, ChoiceFilter, Effect, Keywords, Pick, Seat,
        Trigger,
    };

    // ----- クレストのカウントをまとめて減らす ---------------------------

    #[test]
    fn the_engage_takes_the_crest_count_from_its_own_countdown() {
        // (card:10362210)の【アクト】：自身のカウントをX下げる（Xは自分のクレストの数）。
        let db = effect_steps_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        let temple = make_unit(50, TEMPLE, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(temple);
        player_mut(&mut g, Seat::First).board[0].countdown = Some(4);
        for (i, card) in [CardId::new(LILY), CardId::new(HIMEKA)].iter().enumerate() {
            player_mut(&mut g, Seat::First)
                .leader_area
                .crests
                .push(cardsim_core::Crest {
                    id: test_id(900 + i as u32),
                    card: *card,
                    countdown: None,
                    once_used: false,
                    options_used: 0,
                    seq_step: 0,
                });
        }
        g.step(&db, Action::Engage { unit: 0 }).expect("engage");
        let me = g.player(Seat::First);
        assert_eq!(me.board[0].countdown, Some(2), "4 minus 2 crests");
    }

    // 能力を失ったアミュレットは【アクト】できない [rule:silence.amulet-no-act]。
    #[test]
    fn a_silenced_amulet_cannot_engage() {
        let mut db = effect_steps_db();
        db.insert(CardDef {
            id: CardId::new(750),
            name: "silence one".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::LoseAbilities(Target::Chosen(0)))
                    .choose(ChoiceFilter::BoardCard, 1),
            ],
            ..Default::default()
        });
        let mut g = start(&db, &[750, 1, 2, 3]);
        let mut temple = make_unit(50, TEMPLE, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        temple.countdown = Some(4);
        player_mut(&mut g, Seat::First).board.push(temple);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
        assert!(g.player(Seat::First).board[0].lost_all_abilities(&db));
        assert!(
            !g.legal_actions(&db).contains(&Action::Engage { unit: 0 }),
            "a silenced amulet has no engage"
        );
    }

    #[test]
    fn the_engage_destroys_the_amulet_when_the_count_reaches_zero() {
        let db = effect_steps_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        let temple = make_unit(50, TEMPLE, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(temple);
        player_mut(&mut g, Seat::First).board[0].countdown = Some(2);
        for i in 0..2u32 {
            player_mut(&mut g, Seat::First)
                .leader_area
                .crests
                .push(cardsim_core::Crest {
                    id: test_id(900 + i),
                    card: CardId::new(LILY),
                    countdown: None,
                    once_used: false,
                    options_used: 0,
                    seq_step: 0,
                });
        }
        g.step(&db, Action::Engage { unit: 0 }).expect("engage");
        let me = g.player(Seat::First);
        assert!(me.board.is_empty(), "destroyed at count 0");
        assert_eq!(me.tally.destroyed_amulets, vec![CardId::new(TEMPLE)]);
    }
}
