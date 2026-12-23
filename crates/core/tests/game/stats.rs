//! 攻撃力・体力 [rule:stats.holders] ほか。

mod deck_changes {
    use crate::cards::deck_changes::*;

    use cardsim_core::{Action, CardId, Pick, Seat};

    // 汎用のバフ（`Effect::Buff`）がデッキのカードに当たる経路でも、変更はデッキの欄（`deck_atk_mod`／`deck_life_mod`）に入る [rule:stats.holders]。
    #[test]
    fn a_buff_on_a_deck_card_lands_in_the_deck_stat_columns() {
        let db = deck_db();
        let mut g = setup(&db, &[RETURN_AND_BUFF, BIG7]);
        let target = g.player(Seat::First).hand[1].id;
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

        let h = g
            .player(Seat::First)
            .deck
            .iter()
            .find(|h| h.id == target)
            .expect("the buffed card is in the deck");
        assert_eq!(h.card(), CardId::new(BIG7));
        assert_eq!(
            (h.state().atk_mod, h.state().life_mod),
            (0, 0),
            "not in the hand columns"
        );
        assert_eq!((h.state().deck_atk_mod, h.state().deck_life_mod), (2, 2));
        assert_eq!((h.atk_mod_total(), h.life_mod_total()), (2, 2));
    }
}

mod zone_moves {
    use crate::cards::zone_moves::*;

    use cardsim_core::Seat;

    #[test]
    fn buff_x_uses_the_value_once() {
        let db = stat_up_and_copy_db();
        let mut g = setup(&db, &[328]);
        player_mut(&mut g, Seat::First).combo = 2;
        player_mut(&mut g, Seat::First).board = vec![unit(600, 1, 1)];
        play(&mut g, &db, 0);
        let u = &g.player(Seat::First).board[0];
        assert_eq!((u.atk, u.life), (4, 4));
    }
}

mod effect_steps {
    use crate::cards::effect_steps::*;
    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDef, CardId, CardKind, Effect, Keywords, Pick, Seat, Trigger, Watch,
    };

    // ----- 攻撃力・体力をnにする ---------------------------------------

    #[test]
    fn the_life_and_the_maximum_life_become_one() {
        // (card:10113110)：相手フォロワー1枚の体力を1にする。
        // このテストのカードは【コンボ_3】の条件を付けていないので、いつでも働く。
        let db = effect_steps_db();
        let mut g = start(&db, &[LILY, 1, 2, 3]);
        let enemy = g.alloc_id();
        let unit = make_unit_with_id(enemy, 11, CardKind::Follower, 4, 5, Keywords::NONE, 0);
        player_mut(&mut g, Seat::Second).board.push(unit);
        g.step(&db, Action::Play { hand: 0 }).expect("play lily");
        g.step(&db, Action::Choose(Pick::Enemy(0))).expect("choose");
        let u = &g.player(Seat::Second).board[0];
        assert_eq!(
            (u.atk, u.life),
            (4, 1),
            "the attack stays 4 and the life becomes 1"
        );
        assert_eq!(u.max_life, 1, "the maximum also becomes 1");
    }

    #[test]
    fn the_super_evolve_sets_every_enemy_attack_to_four_without_a_raise_trigger() {
        // (card:10364110)：相手フォロワーすべての攻撃力を4にする。
        // 「nにする」は「+された」ではない [rule:stat-up.plus] 《カードQ&A:10361120》。
        let mut db = effect_steps_db();
        // 相手のフォロワーに「自身の攻撃力か体力が場で上がったとき+9/+9」を持たせる。
        let mut watcher = db.get(CardId::new(11)).clone();
        watcher.abilities = vec![Ability::new(
            Watch::on(Event::StatRaised),
            Effect::Buff(Target::This, 9, 9),
        )];
        db.insert(watcher);
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, HIMEKA, 0, 4);
        enemy_unit(&mut g, 60, 11, 2, 2); // 2 → 4（上がる）
        enemy_unit(&mut g, 61, 11, 6, 6); // 6 → 4（下がる）
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 7;
        me.sep = 2;
        g.turn = 7;
        g.step(&db, Action::SuperEvolve { unit: 0 })
            .expect("super evolve");
        let opp = g.player(Seat::Second);
        assert_eq!(opp.board[0].atk, 4, "the 2 becomes 4 too");
        assert_eq!(opp.board[1].atk, 4, "the 6 drops to 4");
        assert_eq!(
            opp.board[1].life, 6,
            "not a raise, so the +9/+9 does not work"
        );
    }

    /// 期限つきの強化を上書きして指定した攻撃力はターン終了後も残る [rule:stats.set-overrides]。
    #[test]
    fn setting_the_attack_clears_the_until_turn_end_part() {
        const TEMP_ATK_ENEMY: u32 = 760;
        let mut db = effect_steps_db();
        db.insert(CardDef {
            id: CardId::new(TEMP_ATK_ENEMY),
            name: "enemy followers gain +1/+0 until turn end".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::BuffUntilEndOfTurn(Target::EnemyFollowers, 1),
            )],
            ..Default::default()
        });
        let mut g = start(&db, &[TEMP_ATK_ENEMY]);
        my_unit(&mut g, 50, HIMEKA, 0, 4);
        enemy_unit(&mut g, 60, 11, 2, 4);
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 7;
        me.sep = 2;
        g.turn = 7;
        g.step(&db, Action::Play { hand: 0 })
            .expect("play the temporary attack buff");
        assert_eq!(
            g.player(Seat::Second).board[0].atk,
            3,
            "2 + 1 until turn end"
        );
        g.step(&db, Action::SuperEvolve { unit: 0 })
            .expect("super evolve Himeka");
        assert_eq!(
            g.player(Seat::Second).board[0].atk,
            4,
            "Himeka sets the attack to 4"
        );
        g.step(&db, Action::EndTurn).expect("end the turn");
        assert_eq!(
            g.player(Seat::Second).board[0].atk,
            4,
            "the set attack stays 4 after the turn ends"
        );
    }
}

mod splits_and_transforms {
    use crate::cards::splits_and_transforms::*;

    use cardsim_core::{Action, Seat};

    // ----- 相手のリーダーの最大体力をnにする ---------------------------

    #[test]
    fn astaroth_sets_the_enemy_leader_max_life_to_one() {
        // (card:90004310)：相手のリーダーの最大体力を1にする。
        let db = splits_and_transforms_db();
        let mut g = start(&db, &[ASTATOTH, 1, 2, 3]);
        player_mut(&mut g, Seat::Second).life = 12;
        g.step(&db, Action::Play { hand: 0 })
            .expect("play astaroth");
        let opp = g.player(Seat::Second);
        assert_eq!(
            (opp.max_life, opp.life),
            (1, 1),
            "the maximum becomes 1 and the life drops to 1"
        );
        assert!(!g.is_over(), "at life 1 the game goes on");
        assert_eq!(
            g.player(Seat::First).max_life,
            20,
            "the own leader is unchanged"
        );
    }
}

mod reserve_stats {
    use crate::cards::reserve_stats::*;

    use cardsim_core::{Action, CardId, Pick, Seat};

    // 手札全体を対象にする `Buff` は、フォロワーには付き、スペル・アミュレットには付かない [rule:stats.holders]。
    #[test]
    fn a_buff_on_the_hand_skips_spells_and_amulets() {
        let db = reserve_db();
        let mut g = setup(&db, &[BUFF_HAND_ALL, 8, 9, 2]);
        play(&mut g, &db, 0);

        for card in [8, 9] {
            let h = in_hand(&g, card);
            assert_eq!(
                (h.state().atk_mod, h.state().life_mod),
                (0, 0),
                "card {card} (a spell or an amulet) takes no attack or life"
            );
            assert_eq!(
                (h.state().deck_atk_mod, h.state().deck_life_mod),
                (0, 0),
                "card {card}"
            );
        }
        let follower = in_hand(&g, 2);
        assert_eq!(
            (follower.state().atk_mod, follower.state().life_mod),
            (1, 1),
            "a follower in the hand still takes +1/+1"
        );
    }

    // 1枚を名指ししてデッキに戻した後も、そのカードの同一性IDを指す `Buff` は、デッキのスペル・アミュレットには付かない（`ReserveState::deck_atk_mod`・`deck_life_mod` も0のまま）。
    #[test]
    fn a_buff_on_a_deck_card_skips_spells_and_amulets() {
        let db = reserve_db();
        let mut g = setup(&db, &[RETURN_AND_BUFF, RETURN_AND_BUFF, 8, 9]);
        let (spell_id, amulet_id) = {
            let hand = &g.player(Seat::First).hand;
            (hand[2].id, hand[3].id)
        };

        // 1枚目：スペルをデッキに戻して+2/+2を向ける。手札は [戻す札, 8, 9] → [戻す札, 9]。
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
        // 2枚目：アミュレットをデッキに戻して+2/+2を向ける。手札は [戻す札, 9] → [9]。
        play(&mut g, &db, 0);
        g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

        for (id, card) in [(spell_id, 8), (amulet_id, 9)] {
            let h = g
                .player(Seat::First)
                .deck
                .iter()
                .find(|h| h.id == id)
                .unwrap_or_else(|| panic!("card {card} is in the deck"));
            assert_eq!(h.card(), CardId::new(card));
            assert_eq!(
                (h.state().atk_mod, h.state().life_mod),
                (0, 0),
                "card {card} in the deck"
            );
            assert_eq!(
                (h.state().deck_atk_mod, h.state().deck_life_mod),
                (0, 0),
                "card {card}"
            );
            assert_eq!(
                (h.atk_mod_total(), h.life_mod_total()),
                (0, 0),
                "card {card}"
            );
        }
    }

    // 「攻撃力がnになる」は場のユニットにだけ書き込み、手札のカードには書き込まない（スペル・アミュレット・フォロワー）。
    #[test]
    fn setting_the_stats_of_hand_cards_changes_nothing() {
        let db = reserve_db();
        let mut g = setup(&db, &[SET_HAND_ATK, 8, 9, 2]);
        play(&mut g, &db, 0);

        let me = g.player(Seat::First);
        assert_eq!(me.hand.len(), 3);
        for h in &me.hand {
            assert_eq!(
                (h.state().atk_mod, h.state().life_mod),
                (0, 0),
                "{:?} in the hand has no attack or life change",
                h.card()
            );
            assert_eq!(
                (h.state().deck_atk_mod, h.state().deck_life_mod),
                (0, 0),
                "{:?}",
                h.card()
            );
        }
    }
}

mod leader_max_life {
    use crate::common::*;

    use cardsim_core::effect::Target;
    use cardsim_core::{Ability, Action, CardDb, CardDef, CardId, Effect, Seat, Trigger, Value};

    /// 相手のリーダーの最大体力を半分にする。
    const HALVE: u32 = 800;

    /// 相手のリーダーに、失っている体力と同じダメージ。
    const MISSING: u32 = 801;

    fn leader_db() -> CardDb {
        let mut db = db();
        let spell = |id: u32, effect: Effect| CardDef {
            id: CardId::new(id),
            name: format!("leader test {id}"),
            kind: cardsim_core::CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        };
        db.insert(spell(HALVE, Effect::HalveEnemyLeaderMaxLife));
        db.insert(spell(
            MISSING,
            Effect::Damage(Target::EnemyLeader, Value::EnemyLeaderMissingLife),
        ));
        db
    }

    fn start(db: &CardDb, card: u32) -> cardsim_core::Game {
        let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 3);
        let me = player_mut(&mut g, Seat::First);
        me.hand = vec![make_hand_card(900, card)];
        me.max_pp = 10;
        me.pp = 10;
        g
    }

    // 最大体力が奇数のときは切り上げ、今の体力も新しい最大値まで下げる [rule:stats.leader-max-life] [rule:stats.halve-leader-max-life]。
    #[test]
    fn halving_rounds_up_and_lowers_the_current_life() {
        let db = leader_db();
        let mut g = start(&db, HALVE);
        let opp = player_mut(&mut g, Seat::Second);
        opp.max_life = 15;
        opp.life = 15;
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let opp = g.player(Seat::Second);
        assert_eq!((opp.max_life, opp.life), (8, 8));
    }

    // 3回使うと20→10→5→3になる [rule:stats.halve-leader-max-life]。
    #[test]
    fn halving_three_times_rounds_up_each_time() {
        let db = leader_db();
        let mut g = start(&db, HALVE);
        player_mut(&mut g, Seat::First).hand =
            (0..3).map(|i| make_hand_card(900 + i, HALVE)).collect();
        for _ in 0..3 {
            g.step(&db, Action::Play { hand: 0 }).unwrap();
        }
        let opp = g.player(Seat::Second);
        assert_eq!((opp.max_life, opp.life), (3, 3));
    }

    // Xは相手のリーダーの最大体力から今の体力を引いた数。
    #[test]
    fn x_is_the_life_the_enemy_leader_has_lost() {
        let db = leader_db();
        let mut g = start(&db, MISSING);
        let opp = player_mut(&mut g, Seat::Second);
        opp.max_life = 20;
        opp.life = 12;
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(g.player(Seat::Second).life, 4, "20 - 12 = 8 damage");
    }
}

mod negative_attack {
    use crate::common::*;
    use cardsim_core::effect::Target as EffectTarget;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Effect, Game, Keywords, Seat, Target,
        Trigger,
    };

    const LOWER: u32 = 860;
    const RAISE: u32 = 861;

    fn attack_db() -> CardDb {
        let mut db = db();
        let spell = |id: u32, effect: Effect| CardDef {
            id: CardId::new(id),
            name: format!("negative attack test {id}"),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        };
        db.insert(spell(
            LOWER,
            Effect::Buff(EffectTarget::AllyFollowers, -3, 0),
        ));
        db.insert(spell(
            RAISE,
            Effect::Buff(EffectTarget::AllyFollowers, 1, 0),
        ));
        db
    }

    fn start(db: &CardDb, hand: &[u32]) -> Game {
        let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 3);
        let me = player_mut(&mut g, Seat::First);
        me.hand = hand
            .iter()
            .enumerate()
            .map(|(i, &c)| make_hand_card(900 + i as u32, c))
            .collect();
        me.max_pp = 10;
        me.pp = 10;
        me.board = vec![make_unit(
            600,
            1,
            CardKind::Follower,
            1,
            5,
            Keywords::NONE,
            0,
        )];
        g
    }

    /// 0未満の攻撃力は内部では負のまま保持し、ダメージは0にする [rule:stats.negative-attack]。
    #[test]
    fn a_negative_attack_deals_zero_and_keeps_the_raw_value_for_later_buffs() {
        let db = attack_db();
        let mut g = start(&db, &[LOWER, RAISE]);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(g.player(Seat::First).board[0].atk, -2, "1 - 3");
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            g.player(Seat::First).board[0].atk,
            -1,
            "-2 + 1 stays negative"
        );
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: Target::Leader,
            },
        )
        .unwrap();
        assert_eq!(g.player(Seat::Second).life, 20, "negative attack deals 0");
    }
}
