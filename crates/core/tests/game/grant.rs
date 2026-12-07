//! 能力の付与と与えられたテキスト [rule:text.works-as-holder] ほか。

mod splits_and_transforms {
    use crate::cards::splits_and_transforms::*;

    use cardsim_core::{Action, Keywords, Pick, Seat};

    // ----- 手札のカードに【ラストワード】を付与 -------------------------

    #[test]
    fn icaros_grants_rush_and_a_last_word_to_a_hand_card() {
        // (card:10272310)：手札にあるアーティファクトフォロワー1枚に【突進】と「破壊されたときデッキから1枚引く」能力を与える。
        // 付与された【ラストワード】は場に出した後、破壊されたときに働く [rule:grant.hand-lastword]。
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
        assert!(me.hand[0].state.keywords.contains(Keywords::RUSH), "rush");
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

    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDb, CardId, CardKind, Effect, Evolution, Keywords, Seat, Trigger,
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
                Trigger::OwnTurnEnd,
                Effect::Summon(CardId::new(TOKEN), 1.into()),
            )],
        ));
        db.insert(follower(TOKEN, 1, Vec::new()));
        db.insert(follower(PLAIN, 1, Vec::new()));
        db.insert(follower(
            GIVE_OWN_TURN_END_DAMAGE,
            1,
            vec![Ability::new(
                Trigger::GrantedOwnTurnEnd,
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

    /// 超進化したフォロワーは、与えられた「持ち主のターンが終わるとき自身を破壊する」能力では破壊されない 《カードQ&A:10261120》。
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

    /// 与えるテキストの雛形を印刷したカードは、自分のターン終了時にその雛形を自分で働かせない [arch:ability.home]。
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

    /// 「ターン終了時」の雛形を印刷したカードも、その雛形を自分で働かせない [arch:ability.home]。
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
}
