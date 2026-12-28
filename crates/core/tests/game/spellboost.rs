//! 【スペルブースト】 [rule:resolve.queue-order] ほか。

mod ordering {
    use crate::cards::ordering::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{Ability, CardDef, CardId, CardKind, Effect, Keywords, Seat, Trigger};

    // ----- スペルブースト -------------------------------------------------------

    /// 効果による【スペルブースト時】は能力の残りを待つ [rule:resolve.queue-order]。
    /// スペルのプレイそのものも手札のカードを1回ブーストするので、トリガーは2回働くことがある。どちらも出す段の後に働く。
    #[test]
    fn spellboost_trigger_waits_for_the_rest_of_the_ability() {
        let db = order_db(Effect::Seq(vec![
            Effect::Spellboost(Target::AllyHandCards, 1.into()),
            Effect::Summon(CardId::new(PLAIN), 1.into()),
        ]));
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(700, BOOSTED));
        cast(&mut g, &db);
        let board = &g.player(Seat::First).board;
        assert_eq!(board.len(), 1);
        assert_eq!(board[0].card, CardId::new(PLAIN));
        assert!(
            board[0].keywords.contains(Keywords::INDESTRUCTIBLE),
            "the spellboost trigger works after the summon, so it can grant indestructible to it"
        );
    }

    // プレイによるブーストの【スペルブースト時】は、同じプレイの「スペルをプレイしたとき」より先に働く [rule:spellboost.before-spell-played]。
    #[test]
    fn a_spellboost_trigger_works_before_a_spell_played_watcher() {
        const BOOST_HEAL: u32 = 130;
        let mut db = order_db(Effect::Seq(vec![]));
        db.insert(CardDef {
            id: CardId::new(BOOST_HEAL),
            name: "spellboost heal".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(
                Trigger::spellboosted(),
                Effect::Heal(Target::EnemyLeader, 1.into()),
            )],
            ..Default::default()
        });
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(700, BOOST_HEAL));
        player_mut(&mut g, Seat::First).board = vec![unit(600, WATCHER)];
        cast(&mut g, &db);
        assert_eq!(
            g.player(Seat::Second).life,
            18,
            "the spellboost heal at full life does nothing, then the watcher deals 2"
        );
    }

    // 手札とデッキにまたがる【スペルブースト時】は、プレイした時点の手札の左から順に解決する [rule:spellboost.hand-and-deck-order]。
    #[test]
    fn spellboost_triggers_in_hand_and_deck_keep_the_hand_order() {
        const LEFT_PING: u32 = 131;
        const RIGHT_HEAL: u32 = 132;
        let mut db = order_db(Effect::HandAllToDeck);
        let follower = |id: u32, effect: Effect| CardDef {
            id: CardId::new(id),
            name: format!("spellboost order {id}"),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(Trigger::spellboosted(), effect)],
            ..Default::default()
        };
        db.insert(follower(
            LEFT_PING,
            Effect::Damage(Target::EnemyLeader, 5.into()),
        ));
        db.insert(follower(
            RIGHT_HEAL,
            Effect::Heal(Target::EnemyLeader, 1.into()),
        ));
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).hand = vec![
            make_hand_card(900, SPELL),
            make_hand_card(901, LEFT_PING),
            make_hand_card(902, RIGHT_HEAL),
        ];
        cast(&mut g, &db);
        let deck: Vec<u32> = g
            .player(Seat::First)
            .deck
            .iter()
            .map(|card| card.card().raw())
            .collect();
        assert!(
            deck.contains(&LEFT_PING) && deck.contains(&RIGHT_HEAL),
            "the spell moved both hand cards into the deck"
        );
        assert_eq!(
            g.player(Seat::Second).life,
            16,
            "left damage 5 then right heal 1: 20 - 5 + 1"
        );
    }

    // デッキに戻したカードが手札に残ったカードより左にあれば、戻したカードが先に解決する [rule:spellboost.hand-and-deck-order]。
    #[test]
    fn a_returned_card_left_of_a_kept_card_works_first() {
        const LEFT_PING: u32 = 133;
        const RIGHT_HEAL: u32 = 134;
        const CHOOSE_TO_DECK: u32 = 135;
        let mut db = order_db(Effect::Seq(Vec::new()));
        let follower = |id: u32, effect: Effect| CardDef {
            id: CardId::new(id),
            name: format!("spellboost order {id}"),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(Trigger::spellboosted(), effect)],
            ..Default::default()
        };
        db.insert(follower(
            LEFT_PING,
            Effect::Damage(Target::EnemyLeader, 5.into()),
        ));
        db.insert(follower(
            RIGHT_HEAL,
            Effect::Heal(Target::EnemyLeader, 1.into()),
        ));
        db.insert(CardDef {
            id: CardId::new(CHOOSE_TO_DECK),
            name: "return one hand card to the deck".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![
                Ability::new(Trigger::Spell, Effect::HandToDeck(0))
                    .choose(cardsim_core::ChoiceFilter::AllyHandCard, 1),
            ],
            ..Default::default()
        });
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).hand = vec![
            make_hand_card(900, CHOOSE_TO_DECK),
            make_hand_card(901, LEFT_PING),
            make_hand_card(902, RIGHT_HEAL),
        ];
        g.step(&db, cardsim_core::Action::Play { hand: 0 })
            .expect("spell plays");
        g.step(
            &db,
            cardsim_core::Action::Choose(cardsim_core::Pick::Hand(0)),
        )
        .expect("choose the left card");
        let me = g.player(Seat::First);
        assert!(
            me.deck
                .iter()
                .any(|card| card.card() == CardId::new(LEFT_PING)),
            "the left card went to the deck"
        );
        assert_eq!(me.hand.len(), 1);
        assert_eq!(
            me.hand[0].card(),
            CardId::new(RIGHT_HEAL),
            "the right card stays"
        );
        assert_eq!(
            g.player(Seat::Second).life,
            16,
            "left damage 5 from the deck, then right heal 1 from the hand: 20 - 5 + 1"
        );
    }

    /// 【スペルブースト時】の能力が働くたびにXが増え、後続の段は更新後のXを読む [rule:spellboost.x-raised]。
    /// スペルのプレイで1回、能力の2つの段で1回ずつスペルブーストすると、与えるダメージは順に1、2、3になる。
    #[test]
    fn each_queued_spellboost_trigger_raises_x_before_reading_it() {
        let db = order_db(Effect::Seq(vec![
            Effect::Spellboost(Target::AllyHandCards, 1.into()),
            Effect::Spellboost(Target::AllyHandCards, 1.into()),
        ]));
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First)
            .hand
            .push(make_hand_card(700, RAISE_X_PING));
        cast(&mut g, &db);
        assert_eq!(
            g.player(Seat::Second).life,
            14,
            "the three triggers deal 1, 2 and 3 as each raises X before reading it"
        );
    }

    /// n回のスペルブーストでは手札の左から順に1回ずつブーストする処理をn周する [rule:spellboost.n-times-order]。
    /// 各周で左のカードがフォロワーを出し、その後に右のカードが味方全体を強化する。
    #[test]
    fn n_spellboosts_work_in_rounds_from_left_to_right() {
        const BOOSTER: u32 = 140;
        const SUMMONER: u32 = 141;
        const BUFFER: u32 = 142;
        const TOKEN: u32 = 143;
        let mut db = order_db(Effect::Seq(vec![]));
        let follower = |id: u32, abilities: Vec<Ability>| CardDef {
            id: CardId::new(id),
            name: format!("spellboost round test {id}"),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities,
            ..Default::default()
        };
        db.insert(follower(
            BOOSTER,
            vec![Ability::new(
                Trigger::Fanfare,
                Effect::Spellboost(Target::AllyHandCards, 2.into()),
            )],
        ));
        db.insert(follower(
            SUMMONER,
            vec![Ability::new(
                Trigger::spellboosted(),
                Effect::Summon(CardId::new(TOKEN), 1.into()),
            )],
        ));
        db.insert(follower(
            BUFFER,
            vec![Ability::new(
                Trigger::spellboosted(),
                Effect::Buff(Target::AllyFollowers, 1, 1),
            )],
        ));
        db.insert(follower(TOKEN, Vec::new()));
        let mut g = setup(&db);
        let me = player_mut(&mut g, Seat::First);
        me.board.clear();
        me.hand = vec![
            make_hand_card(900, BOOSTER),
            make_hand_card(901, SUMMONER),
            make_hand_card(902, BUFFER),
        ];
        me.max_pp = 10;
        me.pp = 10;
        cast(&mut g, &db);
        let board = &g.player(Seat::First).board;
        let tokens: Vec<_> = board
            .iter()
            .filter(|u| u.card == CardId::new(TOKEN))
            .collect();
        assert_eq!(tokens.len(), 2);
        assert_eq!(
            (tokens[0].atk, tokens[0].life),
            (3, 3),
            "the first token (1/1) was summoned before both buffs"
        );
        assert_eq!(
            (tokens[1].atk, tokens[1].life),
            (2, 2),
            "the second token (1/1) was summoned only before its own round's buff"
        );
    }

    /// デッキから直接場に出たカードは、手札で増えたXを引き継がない [rule:spellboost.deck-to-board-lost]。
    #[test]
    fn a_card_summoned_from_the_deck_does_not_keep_its_raised_x() {
        const SUMMON_FROM_DECK: u32 = 150;
        const BOOSTED_ENTERED: u32 = 151;
        let mut db = order_db(Effect::Seq(vec![]));
        db.insert(CardDef {
            id: CardId::new(SUMMON_FROM_DECK),
            name: "summon a follower from the deck".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::SummonFromDeck {
                    filter: cardsim_core::CardFilter::ANY,
                    count: 1,
                    distinct: false,
                },
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(BOOSTED_ENTERED),
            name: "entered: 2 to the enemy leader if it kept the raised X".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![Ability::new(
                cardsim_core::Watch::on(cardsim_core::effect::Event::Entered),
                Effect::If(
                    cardsim_core::Cond::XRaisedAtLeast(1),
                    Box::new(Effect::Damage(
                        cardsim_core::effect::Target::EnemyLeader,
                        2.into(),
                    )),
                ),
            )],
            ..Default::default()
        });
        let mut g = setup(&db);
        let me = player_mut(&mut g, Seat::First);
        me.hand = vec![make_hand_card(900, SUMMON_FROM_DECK)];
        me.deck.clear();
        let mut in_deck = deck_card(&mut g, BOOSTED_ENTERED);
        in_deck.state_mut().spellboosts = 2;
        in_deck.state_mut().x_raised = 2;
        player_mut(&mut g, Seat::First).deck = vec![in_deck].into();
        cast(&mut g, &db);
        let me = g.player(Seat::First);
        assert_eq!(me.board.len(), 1);
        assert_eq!(me.board[0].card, CardId::new(BOOSTED_ENTERED));
        assert_eq!(
            g.player(Seat::Second).life,
            20,
            "the field card does not carry the raised X"
        );
    }
}

mod spellboost_cards {
    use crate::cards::spellboost_cards::*;

    use cardsim_core::{Action, CardId, Seat};

    /// 「自分の手札すべて」のような範囲の対象は、デッキのカードには適用されない（デッキを探すのは id で指したときだけ）。
    #[test]
    fn range_targets_do_not_change_deck_cards() {
        let db = spellboost_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 3);
        let me = player_mut(&mut g, Seat::First);
        me.hand = vec![make_hand_card(500, RANGE), make_hand_card(501, 2)];
        me.max_pp = 10;
        me.pp = 10;
        // デッキのカードも個体のIDを持つ。
        let in_deck = deck_card(&mut g, 3);
        player_mut(&mut g, Seat::First).deck = vec![in_deck].into();

        g.step(&db, Action::Play { hand: 0 }).unwrap();

        let hand_card = g
            .player(Seat::First)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(2))
            .expect("the hand card stays");
        assert_eq!(
            hand_card.cost(db.get(hand_card.card())),
            1,
            "2 - 1 in the hand"
        );
        assert_eq!(hand_card.state().atk_mod, 1);

        let deck_card = &g.player(Seat::First).deck[0];
        assert_eq!(deck_card.card(), CardId::new(3));
        assert_eq!(
            deck_card.state().cost.permanent(),
            0,
            "the deck card is not a hand card"
        );
        assert_eq!(
            (
                deck_card.state().atk_mod,
                deck_card.state().life_mod,
                deck_card.state().deck_atk_mod,
                deck_card.state().deck_life_mod
            ),
            (0, 0, 0, 0)
        );
    }

    /// 能力の前の段でデッキに戻したカードは、id で指していればデッキでも見つかる（「デッキに戻したカードでもコストが下がる」）。
    #[test]
    fn a_card_returned_to_the_deck_is_found_by_identity() {
        let db = spellboost_db();
        let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 3);
        let me = player_mut(&mut g, Seat::First);
        me.hand = vec![
            make_hand_card(600, TO_DECK_AND_CHEAPEN),
            make_hand_card(601, 2),
        ];
        me.deck.clear();
        me.max_pp = 10;
        me.pp = 10;

        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(cardsim_core::Pick::Hand(0)))
            .unwrap();

        let deck = &g.player(Seat::First).deck;
        assert_eq!(deck.len(), 1);
        assert_eq!(deck[0].card(), CardId::new(2));
        assert_eq!(deck[0].id, test_id(601), "the identity stays in the deck");
        assert_eq!(
            deck[0].state().cost.permanent(),
            -1,
            "cheapened while in the deck"
        );
    }
}
