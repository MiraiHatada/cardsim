//! 墓場 [rule:graveyard.count] と、手札の上限であふれたカード [rule:zones.hand-limit]。

mod hand_overflow {
    use crate::cards::primitives::*;

    use cardsim_core::state::MAX_HAND;
    use cardsim_core::{Ability, Action, CardDef, CardId, CardKind, Effect, Game, Seat, Trigger};

    /// 手札を9枚にする。先頭は `setup` が置いたスペル。
    fn fill_hand(g: &mut Game) {
        let me = player_mut(g, Seat::First);
        while me.hand.len() < MAX_HAND {
            let id = 800 + me.hand.len() as u32;
            me.hand.push(make_hand_card(id, 1));
        }
    }

    /// 手札9枚で2枚引くと、2枚目は手札に加わらず墓場を増やす。消滅ではない。
    #[test]
    fn a_draw_at_the_hand_limit_fills_the_cemetery() {
        let db = spell_db(Effect::Draw(2.into()), None);
        let mut g = setup(&db, 3);
        fill_hand(&mut g);

        cast(&mut g, &db);

        let me = g.player(Seat::First);
        assert_eq!(me.hand.len(), MAX_HAND, "the first draw fits");
        assert_eq!(
            me.cards_sent_to_cemetery, 2,
            "the overflowed card and the spell itself"
        );
        assert_eq!(me.cemetery, 2);
        assert!(me.banished.is_empty(), "the overflow is not banished");
        assert!(
            me.tally.destroyed_followers.is_empty(),
            "the overflow is not a destroyed card"
        );
    }

    /// 手札に加える効果でも、上限を超えたカードは墓場を増やす。破壊されたカードには入らない。
    #[test]
    fn an_added_card_that_does_not_fit_fills_the_cemetery() {
        let db = spell_db(Effect::AddToHand(CardId::new(LW_FOLLOWER), 2.into()), None);
        let mut g = setup(&db, 3);
        fill_hand(&mut g);

        cast(&mut g, &db);

        let me = g.player(Seat::First);
        assert_eq!(me.hand.len(), MAX_HAND, "one added card fits");
        assert_eq!(
            me.cards_sent_to_cemetery, 2,
            "the overflowed card and the spell itself"
        );
        assert!(me.banished.is_empty(), "the overflow is not banished");
        assert!(
            me.tally.destroyed_followers.is_empty(),
            "the overflow is not a reanimate candidate"
        );
    }

    /// あふれて墓場が増えた直後に【ネクロマンス】を払える。
    #[test]
    fn a_burn_makes_necromancy_payable() {
        let db = spell_db(
            Effect::Necromancy {
                cost: 1,
                then: Box::new(Effect::Damage(
                    cardsim_core::effect::Target::EnemyLeader,
                    2.into(),
                )),
            },
            None,
        );
        let mut g = setup(&db, 3);
        fill_hand(&mut g);
        // 自分のターン開始のドローで、手札9枚のまま引いたカードが燃える。
        end_turns(&mut g, &db, 2);
        assert_eq!(g.player(Seat::First).cemetery, 1);

        cast(&mut g, &db);

        assert_eq!(g.player(Seat::Second).life, 18, "necromancy 1 was paid");
        assert_eq!(
            g.player(Seat::First).cemetery,
            1,
            "paid 1 then the spell itself"
        );
    }

    /// 「墓場を+n」は数を増やし、【ネクロマンス】は数を減らす [rule:graveyard.count] [rule:necromance.spend]。
    #[test]
    fn add_cemetery_raises_the_number_and_necromancy_spends_it() {
        let db = spell_db(
            Effect::Seq(vec![
                Effect::AddCemetery(2),
                Effect::Necromancy {
                    cost: 3,
                    then: Box::new(Effect::Damage(
                        cardsim_core::effect::Target::EnemyLeader,
                        1.into(),
                    )),
                },
            ]),
            None,
        );
        let mut g = setup(&db, 3);
        player_mut(&mut g, Seat::First).cemetery = 3;

        cast(&mut g, &db);

        // 3 + 2 - 3 + 1（スペル自身）。
        assert_eq!(g.player(Seat::First).cemetery, 3);
        assert_eq!(g.player(Seat::Second).life, 19);
        assert_eq!(g.player(Seat::First).cards_sent_to_cemetery, 1);
    }

    /// 【ネクロマンス】を払えるかは能力の番が来た時点の墓場の数で決まる。同じ能力の前の段で増えた分は数えない [rule:resolve.payment-at-start]。
    #[test]
    fn cemetery_added_by_an_earlier_step_does_not_make_necromancy_payable() {
        let db = spell_db(
            Effect::Seq(vec![
                Effect::AddCemetery(2),
                Effect::Necromancy {
                    cost: 3,
                    then: Box::new(Effect::Damage(
                        cardsim_core::effect::Target::EnemyLeader,
                        1.into(),
                    )),
                },
            ]),
            None,
        );
        let mut g = setup(&db, 3);
        player_mut(&mut g, Seat::First).cemetery = 1;

        cast(&mut g, &db);

        // 1 + 2 + 1（スペル自身）。何も払わない。
        assert_eq!(g.player(Seat::First).cemetery, 4);
        assert_eq!(g.player(Seat::Second).life, 20);
    }

    /// 働く相手がいなくても、【ネクロマンス】は墓場を使う [rule:necromance.forced]。
    #[test]
    fn necromancy_spends_the_cemetery_without_a_target() {
        let db = spell_db(
            Effect::Necromancy {
                cost: 3,
                then: Box::new(Effect::Damage(
                    cardsim_core::effect::Target::EnemyFollowers,
                    1.into(),
                )),
            },
            None,
        );
        let mut g = setup(&db, 3);
        player_mut(&mut g, Seat::First).cemetery = 3;
        assert!(g.player(Seat::Second).board.is_empty());

        cast(&mut g, &db);

        // 3 - 3 + 1（スペル自身）。
        assert_eq!(g.player(Seat::First).cemetery, 1);
    }

    /// 手札に戻す効果で上限を超えたカードも墓場を増やす [rule:zones.hand-limit]。
    #[test]
    fn a_returned_card_that_does_not_fit_fills_the_cemetery() {
        let db = spell_db(
            Effect::ReturnToHand(cardsim_core::effect::Target::Chosen(0)),
            Some(cardsim_core::ChoiceFilter::EnemyFollower),
        );
        let mut g = setup(&db, 3);
        enemy(
            &mut g,
            &[(500, LW_FOLLOWER, 2, cardsim_core::Keywords::NONE)],
        );
        let opp = player_mut(&mut g, Seat::Second);
        opp.hand = (0..MAX_HAND)
            .map(|i| make_hand_card(700 + i as u32, 1))
            .collect();

        cast(&mut g, &db);
        g.step(&db, Action::Choose(cardsim_core::Pick::Enemy(0)))
            .expect("choose the enemy follower");

        let opp = g.player(Seat::Second);
        assert!(opp.board.is_empty());
        assert_eq!(opp.cemetery, 1, "the returned card goes to the cemetery");
        assert!(opp.tally.destroyed_followers.is_empty());
    }

    /// あふれたフォロワーは【リアニメイト】の候補にならない。破壊されたフォロワーだけが候補になる。
    #[test]
    fn an_overflowed_follower_is_not_reanimated() {
        const REANIMATE: u32 = 120;
        let mut db = spell_db(Effect::Draw(2.into()), None);
        db.insert(CardDef {
            id: CardId::new(REANIMATE),
            name: "reanimate spell".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(Trigger::Spell, Effect::Reanimate(4))],
            ..Default::default()
        });
        let mut g = setup(&db, 3);
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(901, REANIMATE));
        fill_hand(&mut g);

        // 引いてあふれたカードはフォロワーだが、破壊されたカードではない。
        cast(&mut g, &db);
        let me = g.player(Seat::First);
        assert!(me.tally.destroyed_followers.is_empty());
        assert_eq!(
            me.cards_sent_to_cemetery, 2,
            "the overflowed follower and the spell"
        );
        let hand = me
            .hand
            .iter()
            .position(|h| h.card() == CardId::new(REANIMATE))
            .expect("the reanimate spell is in the hand");
        g.step(&db, Action::Play { hand })
            .expect("play the reanimate spell");
        assert!(
            g.player(Seat::First).board.is_empty(),
            "the overflowed follower is not reanimated"
        );

        // 対照：破壊されたフォロワーがあれば、同じスペルで出る。
        let mut g = setup(&db, 3);
        player_mut(&mut g, Seat::First).tally.destroyed_followers = vec![CardId::new(1)];
        player_mut(&mut g, Seat::First).hand = vec![make_hand_card(900, REANIMATE)];
        g.step(&db, Action::Play { hand: 0 })
            .expect("play the reanimate spell");
        assert_eq!(
            g.player(Seat::First).board.len(),
            1,
            "a destroyed follower is reanimated"
        );
    }
}
