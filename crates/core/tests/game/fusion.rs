//! 【融合】 [rule:fusion.in-hand-once] ほか。

mod fusion_cards {
    use crate::cards::fusion_cards::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{Action, CardId, Pick, Seat};

    #[test]
    fn cores_cannot_be_played_and_fuse_into_each_other() {
        let db = fusion_db();
        let mut g = setup(&db, &[CORE_A, CORE_B]);
        let legal = g.legal_actions(&db);
        assert!(
            !legal.contains(&Action::Play { hand: 0 }),
            "cannot be played"
        );
        assert!(legal.contains(&Action::Fuse { hand: 0 }));

        g.step(&db, Action::Fuse { hand: 0 }).unwrap();
        // 選ぶ段階：もう一方のコアだけが候補。候補を選び終えるまで `Pick::Done` は無い。
        let legal = g.legal_actions(&db);
        assert_eq!(legal, vec![Action::Choose(Pick::Hand(1))]);
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        // 候補が残っていないので、融合は自動的に解決する。
        let me = g.player(Seat::First);
        assert_eq!(hand_cards(&g), vec![ATTACK]);
        assert_eq!(
            me.banished,
            vec![CardId::new(CORE_B)],
            "materials leave without the cemetery"
        );
        assert_eq!(me.cemetery, 0);
        assert_eq!(me.combo, 0, "fusion is not a play");
        assert_eq!(me.pp, 10, "fusion costs no PP");
    }

    /// 【融合】で変身したカードは、同じターンに変身後のカードとしてもう一度融合できる [rule:fusion.again-after-transform]。
    #[test]
    fn transformed_card_may_fuse_again_and_cost_total_picks_the_result() {
        let db = fusion_db();
        let mut g = setup(&db, &[CORE_A, CORE_B, ART2, ART2]);
        g.step(&db, Action::Fuse { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        assert_eq!(hand_cards(&g), vec![ATTACK, ART2, ART2]);

        // 新しいカードは同じターンにもう一度融合する。コスト2の素材2枚で合計4になり、GAMMAに変身する。
        assert!(g.legal_actions(&db).contains(&Action::Fuse { hand: 0 }));
        g.step(&db, Action::Fuse { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        assert!(g.legal_actions(&db).contains(&Action::Choose(Pick::Done)));
        // 素材は融合が解決するまで手札に残る。
        g.step(&db, Action::Choose(Pick::Hand(2))).unwrap();
        assert_eq!(hand_cards(&g), vec![GAMMA]);

        // コスト2の素材1枚で合計2になり、BETAに変身する（`Pick::Done` で止める）。
        let mut g = setup(&db, &[ATTACK, ART2, ART2]);
        g.step(&db, Action::Fuse { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        g.step(&db, Action::Choose(Pick::Done)).unwrap();
        assert_eq!(hand_cards(&g), vec![BETA, ART2]);
    }

    #[test]
    fn a_card_fuses_once_per_turn() {
        let db = fusion_db();
        let mut g = setup(&db, &[GARDEN, 1, 1]);
        g.step(&db, Action::Fuse { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        g.step(&db, Action::Choose(Pick::Done)).unwrap();
        assert_eq!(hand_cards(&g), vec![GARDEN, 1]);
        assert!(!g.legal_actions(&db).contains(&Action::Fuse { hand: 0 }));
        g.step(&db, Action::EndTurn).unwrap();
        g.step(&db, Action::EndTurn).unwrap();
        assert!(
            g.legal_actions(&db).contains(&Action::Fuse { hand: 0 }),
            "next turn again"
        );
    }

    #[test]
    fn played_card_remembers_what_was_fused() {
        let db = fusion_db();
        let mut g = setup(&db, &[GARDEN]);
        let deck = g.player(Seat::First).deck.len();
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(deck - g.player(Seat::First).deck.len(), 1);

        let mut g = setup(&db, &[GARDEN, 1]);
        g.step(&db, Action::Fuse { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        let deck = g.player(Seat::First).deck.len();
        let at = g
            .player(Seat::First)
            .hand
            .iter()
            .position(|h| h.card() == CardId::new(GARDEN))
            .unwrap();
        g.step(&db, Action::Play { hand: at }).unwrap();
        assert_eq!(
            deck - g.player(Seat::First).deck.len(),
            2,
            "if fused into this"
        );
    }

    #[test]
    fn every_fusion_action_round_trips_through_its_index() {
        for a in [
            Action::Fuse { hand: 0 },
            Action::Fuse { hand: 8 },
            Action::Choose(Pick::Done),
        ] {
            assert_eq!(Action::from_index(a.index()), Some(a));
        }
        let _ = Target::This;
    }

    // アミュレット素材の融合の見張りは、素材にアミュレットがあるときだけ働く [rule:fusion.ally-fused-amulet]。
    #[test]
    fn the_amulet_watcher_only_works_with_amulet_materials() {
        for (material, expected) in [(PLAIN_AMULET, 17), (PLAIN_FOLLOWER, 18)] {
            let db = fusion_db();
            let mut g = setup(&db, &[ANY_CORE, material]);
            player_mut(&mut g, Seat::First).board.push(make_unit(
                700,
                FUSION_WATCHER,
                cardsim_core::CardKind::Follower,
                1,
                1,
                cardsim_core::Keywords::NONE,
                0,
            ));
            g.step(&db, Action::Fuse { hand: 0 }).unwrap();
            g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
            assert_eq!(
                g.player(Seat::Second).life,
                expected,
                "material {material}: the plain fusion works, the amulet one only for an amulet"
            );
        }
    }

    // 1回の融合でアミュレットを2枚素材にしても、アミュレット素材の見張りは1回だけ [rule:fusion.ally-fused-amulet-once] [rule:fusion.once-per-fuse]。
    #[test]
    fn the_amulet_watcher_works_once_with_two_amulet_materials() {
        let db = fusion_db();
        let mut g = setup(&db, &[ANY_CORE, PLAIN_AMULET, PLAIN_AMULET]);
        player_mut(&mut g, Seat::First).board.push(make_unit(
            700,
            FUSION_WATCHER,
            cardsim_core::CardKind::Follower,
            1,
            1,
            cardsim_core::Keywords::NONE,
            0,
        ));
        g.step(&db, Action::Fuse { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        g.step(&db, Action::Choose(Pick::Hand(2))).unwrap();
        assert_eq!(
            g.player(Seat::Second).life,
            17,
            "2 for the plain fusion and 1 for the amulet one, once"
        );
    }
}

mod granted_text {
    use crate::cards::granted_text::*;

    use cardsim_core::{Action, CardKind, Keywords, Pick, Seat};

    /// 「自分が【融合】したとき」は、1回の融合（素材が2枚でも）で1回だけ働く [rule:fusion.once-per-fuse]。
    #[test]
    fn ally_fused_works_once_per_fusion() {
        let db = granted_text_db();
        let mut g = setup(&db);
        // 場の(card:10173210) に相当するアミュレット。
        player_mut(&mut g, Seat::First).board.push(make_unit(
            700,
            SPITFIRE,
            CardKind::Amulet,
            0,
            0,
            Keywords::NONE,
            0,
        ));
        let me = player_mut(&mut g, Seat::First);
        me.hand = vec![
            make_hand_card(400, FUSER),
            make_hand_card(401, MATERIAL),
            make_hand_card(402, MATERIAL),
        ];
        me.max_pp = 10;
        me.pp = 10;

        let before = g.player(Seat::Second).life;
        g.step(&db, Action::Fuse { hand: 0 }).expect("fuse");
        while matches!(g.phase, cardsim_core::Phase::Choosing(_)) {
            let pick = g
                .legal_actions(&db)
                .into_iter()
                .find(|a| matches!(a, Action::Choose(Pick::Hand(_))))
                .expect("a material");
            g.step(&db, pick).unwrap();
        }
        assert_eq!(
            g.player(Seat::First).hand.len(),
            1,
            "only the fusing card stays in the hand"
        );
        assert_eq!(
            g.player(Seat::Second).life,
            before - 2,
            "works once even with 2 materials"
        );
    }
}
