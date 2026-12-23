//! プレイしたとき [rule:play.stage] ほか。

mod ordering {
    use crate::cards::ordering::*;

    use cardsim_core::{CardId, Effect, Seat};

    // ----- プレイしたとき -------------------------------------------------------

    /// 「スペルをプレイしたとき」の能力は、スペルを使った時点で場にあったカードだけを参照する [rule:play.spell-played]。
    #[test]
    fn spell_played_watchers_are_taken_when_the_spell_is_played() {
        let db = order_db(Effect::Summon(CardId::new(WATCHER), 1.into()));
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).board = vec![unit(600, WATCHER)];
        let before = g.player(Seat::Second).life;
        cast(&mut g, &db);
        assert_eq!(
            g.player(Seat::Second).life,
            before - 2,
            "only the watcher that was on the board when the spell was played works"
        );
        assert_eq!(g.player(Seat::First).board.len(), 2);
    }
}

mod rulings {
    use crate::cards::rulings::*;

    use cardsim_core::{Evolution, Seat};

    /// フォロワーのプレイで働く能力は、クレストを得た順によらず、ほかのカードの「…が場に出たとき」より先に働く [rule:play.stage] [rule:play.order-over-held]。
    #[test]
    fn played_triggers_before_other_cards_enter_triggers() {
        let db = faq_db();
        let mut g = setup(&db, &[1]);
        let me = player_mut(&mut g, Seat::First);
        me.leader_area.crests.push(crest_of(50, CREST_ENTER_SHRINK));
        me.leader_area.crests.push(crest_of(51, CREST_PLAY_EVOLVE));
        play(&mut g, &db, 0);
        let u = &g.player(Seat::First).board[0];
        assert_eq!(u.evolution, Evolution::Evolved);
        assert_eq!((u.atk, u.life), (2, 2));
    }
}

mod watchers {
    use crate::cards::watchers::*;

    use cardsim_core::{Action, CardId, Phase, Pick, Seat};

    // ----- 財宝・カードをプレイ・融合したとき -------------------------

    #[test]
    fn playing_a_loot_card_fires_the_trigger() {
        let db = watchers_db();
        let mut g = start(&db, &[LOOT_CARD, NOTHING, 1, 2]);
        add_amulet(&mut g, Seat::First, 50, USURPER, 5);
        add_unit(&mut g, Seat::Second, 60, 11, 4, 6);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play the loot card");
        assert_eq!(g.player(Seat::Second).board[0].life, 3, "3 damage");
    }

    #[test]
    fn playing_another_card_does_not() {
        let db = watchers_db();
        let mut g = start(&db, &[NOTHING, LOOT_CARD, 1, 2]);
        add_amulet(&mut g, Seat::First, 50, USURPER, 5);
        add_unit(&mut g, Seat::Second, 60, 11, 4, 6);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play a plain spell");
        assert_eq!(g.player(Seat::Second).board[0].life, 6);
    }

    #[test]
    fn fusing_loot_fires_it_once_per_action() {
        // 財宝を2枚同時に融合しても、働くのは1回。
        // このテストでは、財宝を2枚融合しても3ダメージが1回だけ働く。
        let db = watchers_db();
        let mut g = start(&db, &[LOOT_FUSER, LOOT_CARD, LOOT_CARD, NOTHING]);
        add_amulet(&mut g, Seat::First, 50, USURPER, 5);
        add_unit(&mut g, Seat::Second, 60, 11, 4, 6);
        g.step(&db, Action::Fuse { hand: 0 }).expect("fuse");
        g.step(&db, Action::Choose(Pick::Hand(1))).expect("first");
        g.step(&db, Action::Choose(Pick::Hand(2))).expect("second");
        // 財宝はもう無いので、選ぶ候補が尽きて融合が解決する。
        assert_eq!(g.phase, Phase::Main(Seat::First));
        let fuser = &g.player(Seat::First).hand[0];
        assert_eq!(fuser.card(), CardId::new(LOOT_FUSER));
        assert_eq!(fuser.state().fused.len(), 2, "fused 2 loot cards");
        assert_eq!(
            g.player(Seat::Second).board[0].life,
            3,
            "once even for 2 fused"
        );
    }

    // ----- コストが変化したフォロワーを使ったとき -----------------------

    #[test]
    fn a_follower_played_with_a_changed_cost_fires() {
        let db = watchers_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        add_amulet(&mut g, Seat::First, 50, LAB, 5);
        player_mut(&mut g, Seat::First).hand[0].state_mut().cost = cardsim_core::Timed::settled(-1);
        let before = g.player(Seat::First).hand.len();
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert_eq!(g.player(Seat::First).hand.len(), before - 1 + 1, "draws 1");
        assert_eq!(g.player(Seat::First).board[0].countdown, Some(4), "5 - 1");
    }

    #[test]
    fn an_unmodified_follower_does_not() {
        let db = watchers_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        add_amulet(&mut g, Seat::First, 50, LAB, 5);
        let before = g.player(Seat::First).hand.len();
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert_eq!(g.player(Seat::First).hand.len(), before - 1);
        assert_eq!(g.player(Seat::First).board[0].countdown, Some(5));
    }

    #[test]
    fn a_cost_that_went_back_to_the_original_does_not_fire() {
        // 《カードQ&A:10332210》：9になった後10に戻ったカードは「変化している」に当たらない（プレイした時点のコストを参照する）。
        let db = watchers_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        add_amulet(&mut g, Seat::First, 50, LAB, 5);
        player_mut(&mut g, Seat::First).hand[0].state_mut().cost = cardsim_core::Timed::settled(-1);
        player_mut(&mut g, Seat::First).hand[0]
            .state_mut()
            .cost
            .add(1);
        let before = g.player(Seat::First).hand.len();
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert_eq!(
            g.player(Seat::First).hand.len(),
            before - 1,
            "does not work when the current cost equals the original"
        );
        assert_eq!(g.player(Seat::First).board[0].countdown, Some(5));
    }
}
