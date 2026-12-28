//! 条件の読み方 [rule:cond.highlander-at-resolve] ほか。

mod ordering {
    use crate::cards::ordering::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{Cond, Effect, Seat};

    // ----- 二者択一の1つの文 (`IfElse`) ---------------------------------------

    /// `Effect::IfElse` は条件を段の始まりで1度だけ読み、1つの支流だけが働く。支流が副作用で条件を変えても、もう一方の支流は働かない。
    /// 2つの `If` を平らに並べた `Seq([If(c, …), If(Not(c), …)])` は1つ目の支流の後に2つ目の条件を読み、変わっていれば両方が働く。
    /// 答えが2つある1つの文の文面に `IfElse` を使うのはそのため。
    #[test]
    fn if_else_reads_the_condition_once_and_runs_one_branch() {
        let cond = || Cond::OwnBoardAtLeast(1);
        let destroy = || Effect::Destroy(Target::AllyFollowers);
        let hurt_leader = || Effect::Damage(Target::OwnLeader, 5.into());

        let db = order_db(Effect::IfElse(
            cond(),
            Box::new(destroy()),
            Box::new(hurt_leader()),
        ));
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).board = vec![unit(600, PLAIN)];
        cast(&mut g, &db);
        assert!(g.player(Seat::First).board.is_empty(), "the true arm ran");
        assert_eq!(
            g.player(Seat::First).life,
            20,
            "the condition was read once, so the else arm did not run"
        );

        let db = order_db(Effect::Seq(vec![
            Effect::If(cond(), Box::new(destroy())),
            Effect::If(Cond::Not(Box::new(cond())), Box::new(hurt_leader())),
        ]));
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).board = vec![unit(600, PLAIN)];
        cast(&mut g, &db);
        assert!(g.player(Seat::First).board.is_empty());
        assert_eq!(
            g.player(Seat::First).life,
            15,
            "the flat pair read the second condition after the destroy, so both arms ran"
        );
    }
}

/// 誘発能力の条件は契機の時点で決まり、値は能力が働く時点で読む [rule:resolve.condition-at-event]。
mod at_event {
    use crate::cards::ordering::*;
    use cardsim_core::effect::{Event, Target};
    use cardsim_core::{
        Ability, Actor, CardDb, CardDef, CardId, CardKind, Cond, Effect, Seat, Trigger, Value,
        Watch,
    };

    const SUBJECT: u32 = 130;

    /// `spell` を持つスペルの定義に加え、`trigger` を契機に `effect` が働くフォロワーを定義する。
    fn db_with_subject(spell: Effect, trigger: Trigger, effect: Effect) -> CardDb {
        let mut db = order_db(spell);
        db.insert(CardDef {
            id: CardId::new(SUBJECT),
            name: "subject".to_string(),
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            abilities: vec![Ability::new(trigger, effect)],
            ..Default::default()
        });
        db
    }

    fn hit(damage: Value) -> Effect {
        Effect::Damage(Target::EnemyLeader, damage)
    }

    #[test]
    fn a_condition_is_settled_at_the_event_that_triggers_the_ability() {
        let summon = || Effect::Summon(CardId::new(SUBJECT), 1.into());
        let hurt = || Effect::Damage(Target::OwnLeader, 15.into());
        let low = || Cond::OwnLeaderLifeAtMost(10);
        // 自分のリーダーの体力は契機の時点で20、能力が働く時点で5。
        // 条件を満たしていた方だけが働き、後から満たした方は働かない。
        let effect = || {
            Effect::Seq(vec![
                Effect::If(Cond::Not(Box::new(low())), Box::new(hit(1.into()))),
                Effect::If(low(), Box::new(hit(2.into()))),
            ])
        };
        let cases: [(&str, Trigger, Effect, bool); 3] = [
            (
                "this enters",
                Watch::on(Event::Entered).into(),
                Effect::Seq(vec![summon(), hurt()]),
                false,
            ),
            (
                "you play a spell",
                Watch::on(Event::Played)
                    .by(Actor::Ally)
                    .kind(CardKind::Spell)
                    .into(),
                hurt(),
                true,
            ),
            (
                "last words",
                Trigger::last_words(),
                Effect::Seq(vec![Effect::Destroy(Target::AllyFollowers), hurt()]),
                true,
            ),
        ];
        for (name, trigger, spell, on_board) in cases {
            let db = db_with_subject(spell, trigger, effect());
            let mut g = setup(&db);
            if on_board {
                player_mut(&mut g, Seat::First).board = vec![unit(600, SUBJECT)];
            }
            cast(&mut g, &db);
            assert_eq!(g.player(Seat::First).life, 5, "{name}");
            assert_eq!(g.player(Seat::Second).life, 19, "{name}");
        }
    }

    #[test]
    fn a_value_is_read_when_the_ability_resolves() {
        // 場に出た時点の味方は1枚で、能力が働くときは2枚。
        let spell = Effect::Seq(vec![
            Effect::Summon(CardId::new(SUBJECT), 1.into()),
            Effect::Summon(CardId::new(PLAIN), 1.into()),
        ]);
        let db = db_with_subject(
            spell,
            Watch::on(Event::Entered).into(),
            hit(Value::AllyFollowerCount),
        );
        let mut g = setup(&db);
        cast(&mut g, &db);
        assert_eq!(g.player(Seat::Second).life, 18);
    }
}

/// 選んだときの事実と、プレイした時点の条件。
mod decided_earlier {
    use crate::cards::ordering::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Cond, Effect, Game, Pick,
        Seat, Trigger,
    };

    fn spell_with(abilities: Vec<Ability>) -> CardDb {
        let mut db = order_db(Effect::Seq(Vec::new()));
        db.insert(CardDef {
            id: CardId::new(SPELL),
            name: "test spell".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities,
            ..Default::default()
        });
        db
    }

    fn ping_if(cond: Cond) -> Effect {
        Effect::If(
            cond,
            Box::new(Effect::Damage(Target::EnemyLeader, 1.into())),
        )
    }

    fn at_play() -> Cond {
        Cond::DeckHighlanderAtPlay
    }

    fn deck_of_two_same(g: &mut Game) {
        let deck = deck_cards(g, PLAIN, 2);
        player_mut(g, Seat::First).deck = deck.into();
    }

    // プレイした時点のデッキで判定する [rule:cond.highlander-at-play]。
    #[test]
    fn a_condition_at_play_ignores_the_draw_before_it() {
        // 引くと重複は消えるが、プレイした時点で重複があった。
        let db = order_db(Effect::Seq(vec![
            Effect::Draw(2.into()),
            ping_if(at_play()),
        ]));
        let mut g = setup(&db);
        deck_of_two_same(&mut g);
        cast(&mut g, &db);
        assert_eq!(g.player(Seat::Second).life, 20);
        // 素の条件は解決の時点で読むので成り立つ。
        let db = order_db(Effect::Seq(vec![
            Effect::Draw(2.into()),
            ping_if(Cond::DeckHighlander),
        ]));
        let mut g = setup(&db);
        deck_of_two_same(&mut g);
        cast(&mut g, &db);
        assert_eq!(g.player(Seat::Second).life, 19);
    }

    #[test]
    fn a_condition_at_play_ignores_an_earlier_ability_of_the_same_card() {
        let db = spell_with(vec![
            Ability::new(Trigger::Spell, Effect::Draw(2.into())),
            Ability::new(Trigger::Spell, ping_if(at_play())),
        ]);
        let mut g = setup(&db);
        deck_of_two_same(&mut g);
        cast(&mut g, &db);
        assert_eq!(g.player(Seat::Second).life, 20);
    }

    #[test]
    fn a_value_condition_at_play_ignores_the_draw_before_it() {
        let db = order_db(Effect::Seq(vec![
            Effect::Draw(2.into()),
            Effect::Damage(
                Target::EnemyLeader,
                cardsim_core::Value::when(at_play(), 1, 0),
            ),
        ]));
        let mut g = setup(&db);
        deck_of_two_same(&mut g);
        cast(&mut g, &db);
        assert_eq!(g.player(Seat::Second).life, 20);
    }

    // 奥義ゲージは、カードをプレイした時点の値を見る [rule:ougi.at-play]。
    // プレイ中に手札のカードのゲージが進んでも、そのカード自身の判定はプレイ時の9のまま。
    #[test]
    fn a_gauge_condition_reads_the_value_at_play() {
        use cardsim_core::Evolution;
        use cardsim_core::effect::{EvolveKind, Target as EffectTarget};
        let db = order_db(Effect::Seq(vec![
            Effect::EvolveTargets(EffectTarget::AllyUnevolvedFollowers, EvolveKind::Evolve),
            Effect::If(
                Cond::GaugeAtLeast(10),
                Box::new(Effect::Damage(EffectTarget::EnemyLeader, 2.into())),
            ),
        ]));
        let mut g = setup(&db);
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 9;
        me.board = vec![unit(600, PLAIN)];
        me.hand.push(make_hand_card(701, PLAIN));
        cast(&mut g, &db);
        assert_eq!(g.player(Seat::First).board[0].evolution, Evolution::Evolved);
        assert_eq!(
            g.player(Seat::First).hand[0].state().evolutions_seen,
            1,
            "the hand card saw the evolution"
        );
        assert_eq!(
            g.player(Seat::Second).life,
            20,
            "the played card's gauge was 9 at play"
        );
    }

    /// 再実行の段も、プレイした時点の答えを読む。
    #[test]
    fn a_replayed_fanfare_keeps_the_answer_at_play() {
        let fanfare = |effect| Ability::new(Trigger::Fanfare, effect);
        let mut db = order_db(Effect::Seq(Vec::new()));
        db.insert(CardDef {
            id: CardId::new(SPELL),
            name: "replaying follower".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![
                fanfare(ping_if(at_play())),
                fanfare(Effect::If(
                    Cond::Not(Box::new(Cond::HandCountAtLeast(2))),
                    Box::new(Effect::Seq(vec![
                        Effect::Draw(2.into()),
                        Effect::ActivateOwnFanfare,
                    ])),
                )),
            ],
            ..Default::default()
        });
        // プレイした時点で重複があるので、引いて消えた後の再実行でも成り立たない。
        let mut g = setup(&db);
        deck_of_two_same(&mut g);
        cast(&mut g, &db);
        assert_eq!(g.player(Seat::First).hand.len(), 2, "replayed once");
        assert_eq!(g.player(Seat::Second).life, 20);
    }

    fn choose_then(effect: Effect, filter: ChoiceFilter) -> CardDb {
        spell_with(vec![Ability::new(Trigger::Spell, effect).choose(filter, 1)])
    }

    #[test]
    fn the_owner_and_kind_of_a_choice_are_those_when_it_was_chosen() {
        // 破壊の後でも、選んだときは自分のフォロワー。
        let db = choose_then(
            Effect::Seq(vec![
                Effect::Destroy(Target::Chosen(0)),
                ping_if(Cond::ChoseAlly(0, CardKind::Follower)),
            ]),
            ChoiceFilter::BoardFollower,
        );
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).board = vec![unit(600, PLAIN)];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
        assert!(g.player(Seat::First).board.is_empty(), "destroyed");
        assert_eq!(g.player(Seat::Second).life, 19);
        // 相手のフォロワーは自分のカードではない。
        let mut g = setup(&db);
        player_mut(&mut g, Seat::Second).board = vec![unit(700, PLAIN)];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        assert_eq!(g.player(Seat::Second).life, 20);
    }

    #[test]
    fn the_kind_of_a_choice_stays_after_it_transforms() {
        // 選んだときはアミュレットで、変身してフォロワーになっても答えは変わらない。
        let db = choose_then(
            Effect::Seq(vec![
                Effect::Transform(Target::Chosen(0), CardId::new(PLAIN)),
                ping_if(Cond::ChoseAlly(0, CardKind::Amulet)),
            ]),
            ChoiceFilter::AllyCard,
        );
        let mut g = setup(&db);
        let mut amulet = unit(600, AMULET_LW);
        amulet.kind = CardKind::Amulet;
        player_mut(&mut g, Seat::First).board = vec![amulet];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
        assert_eq!(g.player(Seat::First).board[0].card, CardId::new(PLAIN));
        assert_eq!(g.player(Seat::Second).life, 19);
    }

    #[test]
    fn a_choice_condition_reads_its_own_slot() {
        // 枠1が相手のフォロワーなので、枠1の「自分の」は偽。枠0は真。
        let db = spell_with(vec![
            Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    ping_if(Cond::ChoseAlly(0, CardKind::Follower)),
                    ping_if(Cond::ChoseAlly(1, CardKind::Follower)),
                ]),
            )
            .choose(ChoiceFilter::AllyFollower, 1)
            .choose(ChoiceFilter::EnemyFollower, 1),
        ]);
        let mut g = setup(&db);
        player_mut(&mut g, Seat::First).board = vec![unit(600, PLAIN)];
        player_mut(&mut g, Seat::Second).board = vec![unit(700, PLAIN)];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
        g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        assert_eq!(g.player(Seat::Second).life, 19);
    }
}

mod primitives {
    use crate::cards::primitives::*;
    use cardsim_core::effect::Event;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Cond, Effect, Evolution, Game,
        Keywords, Seat, TurnSide, Watch,
    };

    #[test]
    fn new_conditions() {
        let heal_if = |c: Cond| {
            spell_db(
                Effect::If(c, Box::new(Effect::Damage(Target::EnemyLeader, 1.into()))),
                None,
            )
        };
        let enemy_life = |db: &CardDb, prep: &dyn Fn(&mut Game)| {
            let mut g = setup(db, 0);
            prep(&mut g);
            cast(&mut g, db);
            g.player(Seat::Second).life
        };

        // HandSpellsAtLeast：唱えたスペルは解決の時点で手札を離れている。
        let db = heal_if(Cond::HandSpellsAtLeast(2));
        let add_spells = |n: usize| {
            move |g: &mut Game| {
                for i in 0..n {
                    player_mut(g, Seat::First)
                        .hand
                        .push(make_hand_card(950 + i as u32, 8));
                }
            }
        };
        assert_eq!(enemy_life(&db, &add_spells(1)), 20);
        assert_eq!(enemy_life(&db, &add_spells(2)), 19);

        // OwnBoardAtLeast はアミュレットも数える。
        let db = heal_if(Cond::OwnBoardAtLeast(2));
        let board = |kinds: &'static [CardKind]| {
            move |g: &mut Game| {
                player_mut(g, Seat::First).board = kinds
                    .iter()
                    .enumerate()
                    .map(|(i, &k)| make_unit(600 + i as u32, 2, k, 1, 1, Keywords::NONE, 0))
                    .collect();
            }
        };
        assert_eq!(enemy_life(&db, &board(&[CardKind::Follower])), 20);
        assert_eq!(
            enemy_life(&db, &board(&[CardKind::Follower, CardKind::Amulet])),
            19
        );

        // SuperEvolveTurn：先攻は7ターン目から。
        let db = heal_if(Cond::SuperEvolveTurn);
        let turns = |n: u32| move |g: &mut Game| player_mut(g, Seat::First).turns_taken = n;
        assert_eq!(enemy_life(&db, &turns(6)), 20);
        assert_eq!(enemy_life(&db, &turns(7)), 19);

        // OwnSuperEvolvedFollower：（超ではない）進化したフォロワーは数えない。
        let db = heal_if(Cond::OwnSuperEvolvedFollower);
        let with = |e: Evolution| {
            move |g: &mut Game| {
                let mut u = make_unit(600, 2, CardKind::Follower, 1, 1, Keywords::NONE, 0);
                u.evolution = e;
                player_mut(g, Seat::First).board = vec![u];
            }
        };
        assert_eq!(enemy_life(&db, &with(Evolution::Evolved)), 20);
        assert_eq!(enemy_life(&db, &with(Evolution::SuperEvolved)), 19);

        // OwnEvolvedFollower：進化も超進化もどちらも数える。
        let db = heal_if(Cond::OwnEvolvedFollower);
        assert_eq!(enemy_life(&db, &with(Evolution::None)), 20);
        assert_eq!(enemy_life(&db, &with(Evolution::Evolved)), 19);
        assert_eq!(enemy_life(&db, &with(Evolution::SuperEvolved)), 19);
    }

    #[test]
    fn this_evolved_reads_the_source_unit() {
        // 自分のターンが終わるとき相手のリーダーへ1ダメージを与え、自身が進化後なら3ダメージを与えるフォロワー。
        let mut db = spell_db(Effect::Draw(0.into()), None);
        db.insert(CardDef {
            id: CardId::new(103),
            name: "turn end pinger".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 5,
            abilities: vec![Ability::new(
                Watch::on(Event::TurnEnd(TurnSide::Own)),
                Effect::Damage(
                    Target::EnemyLeader,
                    cardsim_core::Value::when(Cond::ThisEvolved, 3, 1),
                ),
            )],
            ..Default::default()
        });
        for (evolution, life) in [(Evolution::None, 19), (Evolution::Evolved, 17)] {
            let mut g = setup(&db, 0);
            let mut u = make_unit(600, 103, CardKind::Follower, 1, 5, Keywords::NONE, 0);
            u.evolution = evolution;
            player_mut(&mut g, Seat::First).board = vec![u];
            g.step(&db, Action::EndTurn).unwrap();
            assert_eq!(g.player(Seat::Second).life, life);
        }
    }
}

mod artifacts_and_puppets {
    use crate::cards::artifacts_and_puppets::*;

    use cardsim_core::{Action, Seat};

    // デッキの残りが1枚でも「重複するカードがない」を満たす [rule:cond.highlander-one]。
    #[test]
    fn highlander_checks_the_deck_now() {
        let db = portal_db();
        let mut g = setup(&db, &[HIGHLANDER]);
        set_deck(&mut g, Seat::First, &[1, 2]);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(g.player(Seat::Second).life, 19);

        let mut g = setup(&db, &[HIGHLANDER]);
        set_deck(&mut g, Seat::First, &[1, 2, 1]);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(g.player(Seat::Second).life, 20);

        let mut g = setup(&db, &[HIGHLANDER]);
        set_deck(&mut g, Seat::First, &[1]);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            g.player(Seat::Second).life,
            19,
            "one card left: no duplicates"
        );

        // 0枚でも「重複するカードがない」を満たす [rule:cond.highlander-zero]。
        let mut g = setup(&db, &[HIGHLANDER]);
        set_deck(&mut g, Seat::First, &[]);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(
            g.player(Seat::Second).life,
            19,
            "no cards left: no duplicates"
        );
    }
}

mod conditions {
    use crate::cards::conditions::*;

    use cardsim_core::{Action, CardId, CardKind, Keywords, Seat};

    // ----- 自分の場に（名指しのカード）がある --------------------------------

    #[test]
    fn the_named_card_on_the_board_gives_the_bonus() {
        let db = conditions_db();
        let mut g = start(&db, &[NONYA, 1, 2, 3]);
        let prim = make_unit(50, PRIM, CardKind::Follower, 2, 2, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(prim);
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let played = g.player(Seat::First).board.last().expect("nonya");
        assert_eq!((played.atk, played.life), (3, 3));
        assert!(played.keywords.contains(Keywords::BANE), "it gets bane too");
    }

    #[test]
    fn without_the_named_card_nothing_happens() {
        let db = conditions_db();
        let mut g = start(&db, &[NONYA, 1, 2, 3]);
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let played = g.player(Seat::First).board.last().expect("nonya");
        assert_eq!((played.atk, played.life), (2, 2));
        assert!(!played.keywords.contains(Keywords::BANE));
    }

    // ----- 自分と相手のPPの最大値 ------------------------------------

    #[test]
    fn both_max_pp_at_ten_adds_the_token() {
        let db = conditions_db();
        let mut g = start(&db, &[GILNELISE_SPELL, 1, 2, 3]);
        player_mut(&mut g, Seat::Second).max_pp = 10;
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert!(
            g.player(Seat::First)
                .hand
                .iter()
                .any(|h| h.card() == CardId::new(GILNELISE_TOKEN)),
            "both at 10, so the card is added"
        );
    }

    #[test]
    fn one_side_below_ten_does_not() {
        let db = conditions_db();
        let mut g = start(&db, &[GILNELISE_SPELL, 1, 2, 3]);
        player_mut(&mut g, Seat::Second).max_pp = 9;
        let before = g.player(Seat::First).hand.len();
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert_eq!(
            g.player(Seat::First).hand.len(),
            before - 1,
            "only the played card is gone"
        );
        assert!(
            !g.player(Seat::First)
                .hand
                .iter()
                .any(|h| h.card() == CardId::new(GILNELISE_TOKEN))
        );
    }

    // ----- そのターン、自分のフォロワーが一度も攻撃していない ----------

    #[test]
    fn no_attack_this_turn_satisfies_the_rest_condition() {
        let db = conditions_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        give_crest(&mut g, 50, REST_CREST);
        player_mut(&mut g, Seat::First).life = 15;
        g.step(&db, Action::EndTurn).expect("end the turn");
        assert_eq!(g.player(Seat::First).life, 16, "no attack, so it heals 1");
    }

    #[test]
    fn an_attack_this_turn_breaks_the_rest_condition() {
        let db = conditions_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        give_crest(&mut g, 50, REST_CREST);
        player_mut(&mut g, Seat::First).life = 15;
        let id = g.alloc_id();
        let attacker = make_unit_with_id(id, 2, CardKind::Follower, 2, 2, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(attacker);
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: cardsim_core::Target::Leader,
            },
        )
        .expect("attack the leader");
        g.step(&db, Action::EndTurn).expect("end the turn");
        assert_eq!(g.player(Seat::First).life, 15, "it attacked, so no heal");
    }

    #[test]
    fn an_attacker_that_died_still_counts_as_attacked() {
        // 《FAQ:z1u1syfep》：攻撃したフォロワーが破壊されて場にいなくても「攻撃した」まま [rule:combat.rest]。
        let db = conditions_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        give_crest(&mut g, 50, REST_CREST);
        player_mut(&mut g, Seat::First).life = 15;
        let attacker = make_unit(60, 2, CardKind::Follower, 2, 2, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(attacker);
        let id = g.alloc_id();
        let wall = make_unit_with_id(id, 11, CardKind::Follower, 5, 5, Keywords::NONE, 0);
        player_mut(&mut g, Seat::Second).board.push(wall);
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: cardsim_core::Target::Follower(0),
            },
        )
        .expect("attack the follower");
        assert!(
            g.player(Seat::First).board.is_empty(),
            "the attacker is destroyed"
        );
        g.step(&db, Action::EndTurn).expect("end the turn");
        assert_eq!(g.player(Seat::First).life, 15);
    }

    // 攻撃できない状態のフォロワーが場にいても、攻撃宣言をしていなければ休息の条件を満たす [rule:combat.rest-cannot-attack]。
    #[test]
    fn a_cannot_attack_follower_still_satisfies_the_rest_condition() {
        let db = conditions_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        give_crest(&mut g, 50, REST_CREST);
        player_mut(&mut g, Seat::First).life = 15;
        let weak = make_unit(60, 2, CardKind::Follower, 2, 2, Keywords::CANNOT_ATTACK, 0);
        player_mut(&mut g, Seat::First).board.push(weak);
        g.step(&db, Action::EndTurn).expect("end the turn");
        assert_eq!(
            g.player(Seat::First).life,
            16,
            "it cannot attack, so it never attacked"
        );
    }

    // ----- このカードの体力がn以下 ----------------------------------

    #[test]
    fn this_life_at_most_buffs_the_dragon_followers_in_the_hand() {
        let db = conditions_db();
        let mut g = start(&db, &[DRAGON_HAND, 1, 2, 3]);
        let id = g.alloc_id();
        let unit = make_unit_with_id(id, SCORNFUL, CardKind::Follower, 5, 3, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(unit);
        g.step(&db, Action::EndTurn).expect("end the turn");
        let in_hand = g
            .player(Seat::First)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(DRAGON_HAND))
            .expect("the dragon follower");
        assert_eq!((in_hand.state().atk_mod, in_hand.state().life_mod), (1, 1));
    }

    #[test]
    fn a_healthy_this_does_not() {
        let db = conditions_db();
        let mut g = start(&db, &[DRAGON_HAND, 1, 2, 3]);
        let id = g.alloc_id();
        let unit = make_unit_with_id(id, SCORNFUL, CardKind::Follower, 5, 4, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board.push(unit);
        g.step(&db, Action::EndTurn).expect("end the turn");
        let in_hand = g
            .player(Seat::First)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(DRAGON_HAND))
            .expect("the dragon follower");
        assert_eq!((in_hand.state().atk_mod, in_hand.state().life_mod), (0, 0));
    }

    // ----- 出たフォロワーが【…】を持つ ---------------------------------

    #[test]
    fn a_ward_follower_that_enters_gets_the_bonus() {
        let db = conditions_db();
        let mut g = start(&db, &[3, 1, 2, 4]);
        give_crest(&mut g, 50, WILBERT_CREST);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play the ward follower");
        let played = g.player(Seat::First).board.last().expect("ward follower");
        assert_eq!((played.atk, played.life), (4, 5), "3/3 +1/+2");
    }

    #[test]
    fn a_follower_without_the_keyword_does_not() {
        let db = conditions_db();
        let mut g = start(&db, &[2, 1, 3, 4]);
        give_crest(&mut g, 50, WILBERT_CREST);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play a plain follower");
        let played = g.player(Seat::First).board.last().expect("follower");
        assert_eq!((played.atk, played.life), (2, 2));
    }

    // ----- 手札の枚数の条件（クレストの読み方） -----------------------

    #[test]
    fn with_six_or_more_cards_the_crest_heals_instead_of_drawing() {
        let db = conditions_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        give_crest(&mut g, 50, ACE_CREST);
        let me = player_mut(&mut g, Seat::First);
        me.life = 15;
        me.hand = (0..6).map(|i| make_hand_card(200 + i, NOTHING)).collect();
        let deck_before = g.player(Seat::First).deck.len();
        g.step(&db, Action::EndTurn).expect("end the turn");
        // 6枚以上なので回復だけで、引かない。
        assert_eq!(g.player(Seat::First).life, 16);
        assert_eq!(g.player(Seat::First).hand.len(), 6);
        assert_eq!(g.player(Seat::First).deck.len(), deck_before);
    }

    #[test]
    fn with_five_or_fewer_cards_the_crest_draws_instead_of_healing() {
        let db = conditions_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        give_crest(&mut g, 50, ACE_CREST);
        let me = player_mut(&mut g, Seat::First);
        me.life = 15;
        me.hand = (0..5).map(|i| make_hand_card(200 + i, NOTHING)).collect();
        g.step(&db, Action::EndTurn).expect("end the turn");
        assert_eq!(g.player(Seat::First).life, 15, "no heal");
        assert_eq!(g.player(Seat::First).hand.len(), 6, "draws 1");
    }

    // ----- 場のカードを元のコストで数える --------------------------

    // フォロワーとアミュレットを両方数える [rule:cond.original-cost-count]。
    #[test]
    fn the_original_cost_count_includes_amulets_and_other_cards() {
        let db = conditions_db();
        let mut g = start(&db, &[ORIGINAL_COST_OTHER, 1, 2, 3]);
        let amulet = make_unit(50, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        let other = make_unit(51, 1, CardKind::Follower, 1, 1, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board = vec![amulet, other];
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let played = g.player(Seat::First).board.last().expect("the played card");
        assert_eq!(
            (played.atk, played.life),
            (3, 2),
            "a cost-1 amulet and another cost-1 follower count"
        );
    }

    // 「他の」は能力を持つカード自身を除く [rule:cond.original-cost-count]。
    #[test]
    fn the_other_count_excludes_the_card_itself() {
        // 「他の」は自分自身を除く。場に元のコスト1のアミュレット1枚だけでは、ほかの1枚が無い。
        let db = conditions_db();
        let mut g = start(&db, &[ORIGINAL_COST_OTHER, 1, 2, 3]);
        player_mut(&mut g, Seat::First).board =
            vec![make_unit(50, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0)];
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let played = g.player(Seat::First).board.last().expect("the played card");
        assert_eq!((played.atk, played.life), (1, 1), "no other cost-1 card");

        // 「他の」の無い形は、自分自身も数えるので同じ盤面で2枚になる。
        let db = conditions_db();
        let mut g = start(&db, &[ORIGINAL_COST_SELF, 1, 2, 3]);
        player_mut(&mut g, Seat::First).board =
            vec![make_unit(50, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0)];
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let played = g.player(Seat::First).board.last().expect("the played card");
        assert_eq!((played.atk, played.life), (3, 2), "it counts itself");
    }

    /// コストを下げて出したカードも、印刷されたコストで数える [rule:cond.original-cost-count]。
    #[test]
    fn the_original_cost_count_uses_the_printed_cost_of_discounted_cards() {
        let db = conditions_db();
        let mut g = start(&db, &[ORIGINAL_COST_SELF, ORIGINAL_COST_OTHER]);
        player_mut(&mut g, Seat::First).board =
            vec![make_unit(50, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0)];
        player_mut(&mut g, Seat::First).hand[0].state_mut().cost = cardsim_core::Timed::settled(-1);
        g.step(&db, Action::Play { hand: 0 })
            .expect("play the discounted card");
        g.step(&db, Action::Play { hand: 0 })
            .expect("play the other card");
        let played = g.player(Seat::First).board.last().expect("the played card");
        assert_eq!(
            (played.atk, played.life),
            (3, 2),
            "the discounted card still counts by its printed cost"
        );
    }

    /// 元のコストが指定値と異なるカードは数えない [rule:cond.original-cost-count]。
    #[test]
    fn the_original_cost_count_ignores_cards_of_other_original_costs() {
        let db = conditions_db();
        let mut g = start(&db, &[ORIGINAL_COST_OTHER, 1, 2, 3]);
        let amulet = make_unit(50, 9, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
        let other = make_unit(51, 2, CardKind::Follower, 2, 2, Keywords::NONE, 0);
        player_mut(&mut g, Seat::First).board = vec![amulet, other];
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let played = g.player(Seat::First).board.last().expect("the played card");
        assert_eq!(
            (played.atk, played.life),
            (1, 1),
            "the cost-1 amulet and the cost-2 follower do not make two cost-1 cards"
        );
    }
}

mod effect_steps {
    use crate::cards::effect_steps::*;

    use cardsim_core::{Action, Keywords, Seat};

    // ----- このカードが超進化後なら -------------------------------------

    // 超進化していなければ【バリア】を持たない [rule:cond.barrier-under-super]。
    #[test]
    fn the_turn_end_heals_two_before_any_evolution() {
        let db = effect_steps_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, CELES, 1, 4);
        player_mut(&mut g, Seat::First).life = 10;
        end_turns(&mut g, &db, 1);
        assert_eq!(g.player(Seat::First).life, 12, "heals 2");
        assert!(
            !g.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::BARRIER),
            "not super-evolved, so no barrier"
        );
    }

    // 進化しただけでは【バリア】を持たない [rule:cond.barrier-under-super]。
    #[test]
    fn the_turn_end_heals_two_after_a_normal_evolution() {
        let db = effect_steps_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, CELES, 1, 4);
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 5;
        me.ep = 2;
        me.life = 10;
        g.turn = 5;
        g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
        end_turns(&mut g, &db, 1);
        assert_eq!(g.player(Seat::First).life, 12, "a normal evolution heals 2");
        assert!(
            !g.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::BARRIER),
            "no barrier"
        );
    }

    // 超進化している状態のターン終了時にだけ【バリア】を持つ [rule:cond.barrier-under-super]。
    #[test]
    fn the_turn_end_heals_four_and_grants_barrier_after_a_super_evolution() {
        let db = effect_steps_db();
        let mut g = start(&db, &[1, 2, 3, 4]);
        my_unit(&mut g, 50, CELES, 1, 4);
        let me = player_mut(&mut g, Seat::First);
        me.turns_taken = 7;
        me.sep = 2;
        me.life = 10;
        g.turn = 7;
        g.step(&db, Action::SuperEvolve { unit: 0 })
            .expect("super evolve");
        end_turns(&mut g, &db, 1);
        assert_eq!(g.player(Seat::First).life, 14, "heals 4");
        assert!(
            g.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::BARRIER),
            "super-evolved, so it has barrier"
        );
    }
}

mod acted_amulet_this_turn {
    use crate::common::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDb, CardDef, CardId, CardKind, Cond, Effect, Keywords, Seat, Tribes,
        Trigger,
    };

    const CLUE_AMULET: u32 = 401;
    const OTHER_AMULET: u32 = 402;
    const SPELL: u32 = 403;
    const ANY_SPELL: u32 = 404;
    const NO_TRIBE_AMULET: u32 = 405;

    /// 【アクト】したアミュレットのタイプで働く条件と、その条件で5ダメージを与えるスペル。
    fn test_db() -> CardDb {
        let mut db = crate::common::db();
        db.insert(CardDef {
            id: CardId::new(CLUE_AMULET),
            name: "clue amulet".to_string(),
            kind: CardKind::Amulet,
            cost: 0,
            tribes: Tribes::CLUE,
            // アクトしたアミュレットが場を離れてから条件を読むことを確かめるため、自身を破壊する。
            abilities: vec![Ability::new(
                Trigger::Engage(0),
                Effect::Destroy(Target::This),
            )],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(OTHER_AMULET),
            name: "officer amulet".to_string(),
            kind: CardKind::Amulet,
            cost: 0,
            tribes: Tribes::OFFICER,
            abilities: vec![Ability::new(Trigger::Engage(0), Effect::Seq(vec![]))],
            ..Default::default()
        });
        db.insert(CardDef {
            id: CardId::new(SPELL),
            name: "act check".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::If(
                    Cond::ActedAmuletThisTurn(Tribes::CLUE),
                    Box::new(Effect::Damage(Target::EnemyLeader, 5.into())),
                ),
            )],
            ..Default::default()
        });
        // タイプを絞らない形。
        db.insert(CardDef {
            id: CardId::new(ANY_SPELL),
            name: "any act check".to_string(),
            kind: CardKind::Spell,
            cost: 1,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::If(
                    Cond::ActedAmuletThisTurn(Tribes::NONE),
                    Box::new(Effect::Damage(Target::EnemyLeader, 5.into())),
                ),
            )],
            ..Default::default()
        });
        // タイプを持たないアミュレット。
        db.insert(CardDef {
            id: CardId::new(NO_TRIBE_AMULET),
            name: "no tribe amulet".to_string(),
            kind: CardKind::Amulet,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Engage(0), Effect::Seq(vec![]))],
            ..Default::default()
        });
        db
    }

    /// アクトした証拠のアミュレットが場を離れても条件は成り立つ [rule:amulet.act-this-turn]。
    #[test]
    fn acting_a_clue_amulet_counts_even_after_it_leaves_the_field() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        {
            let p = player_mut(&mut game, Seat::First);
            p.pp = 10;
            p.max_pp = 10;
            p.hand = vec![make_hand_card(50, SPELL)];
            p.board = vec![make_unit_with_tribes(
                60,
                CLUE_AMULET,
                CardKind::Amulet,
                0,
                0,
                Keywords::NONE,
                1,
                Tribes::CLUE,
            )];
        }
        game.step(&db, Action::Engage { unit: 0 }).unwrap();
        assert!(game.player(Seat::First).board.is_empty(), "act destroys it");
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::Second).life, 15);
    }

    /// 指定と異なるタイプのアミュレットをアクトしても条件を満たさない [rule:amulet.act-this-turn]。
    #[test]
    fn a_non_clue_amulet_does_not_satisfy_the_condition() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        {
            let p = player_mut(&mut game, Seat::First);
            p.pp = 10;
            p.max_pp = 10;
            p.hand = vec![make_hand_card(50, SPELL)];
            p.board = vec![make_unit_with_tribes(
                60,
                OTHER_AMULET,
                CardKind::Amulet,
                0,
                0,
                Keywords::NONE,
                1,
                Tribes::OFFICER,
            )];
        }
        game.step(&db, Action::Engage { unit: 0 }).unwrap();
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::Second).life, 20);
    }

    /// 前のターンのアクトは数えない [rule:amulet.act-this-turn]。
    #[test]
    fn the_count_is_recomputed_each_turn() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        {
            let p = player_mut(&mut game, Seat::First);
            p.pp = 10;
            p.max_pp = 10;
            p.board = vec![make_unit_with_tribes(
                60,
                CLUE_AMULET,
                CardKind::Amulet,
                0,
                0,
                Keywords::NONE,
                1,
                Tribes::CLUE,
            )];
        }
        game.step(&db, Action::Engage { unit: 0 }).unwrap();
        // 相手のターンを挟んで自分のターンに戻る。
        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        {
            let p = player_mut(&mut game, Seat::First);
            p.pp = 10;
            p.max_pp = 10;
            p.hand = vec![make_hand_card(70, SPELL)];
        }
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::Second).life, 20);
    }

    #[test]
    fn an_unfiltered_condition_is_false_without_an_act() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        {
            let p = player_mut(&mut game, Seat::First);
            p.pp = 10;
            p.max_pp = 10;
            p.hand = vec![make_hand_card(50, ANY_SPELL)];
        }
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::Second).life, 20);
    }

    /// タイプを持たないアミュレットをアクトしても、絞らない形は成り立つ [rule:amulet.act-this-turn]。
    #[test]
    fn an_unfiltered_condition_is_true_for_any_amulet_act() {
        let db = test_db();
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        {
            let p = player_mut(&mut game, Seat::First);
            p.pp = 10;
            p.max_pp = 10;
            p.hand = vec![make_hand_card(50, ANY_SPELL)];
            p.board = vec![make_unit(
                60,
                NO_TRIBE_AMULET,
                CardKind::Amulet,
                0,
                0,
                Keywords::NONE,
                1,
            )];
        }
        game.step(&db, Action::Engage { unit: 0 }).unwrap();
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::Second).life, 15);
    }
}

/// リーダーの体力を比べる条件と、手札・デッキの該当カードを合計する条件。
mod totals_and_life {
    use crate::cards::builders::*;
    use cardsim_core::effect::Target;
    use cardsim_core::{CardFilter, Class, Cond, Effect, Seat};

    const BEHIND: u32 = 570;
    const COUNT: u32 = 571;

    #[test]
    fn life_below_the_opponent_is_strict() {
        let db = db_with([spell(
            BEHIND,
            Effect::If(
                Cond::OwnLifeBelowEnemy,
                Box::new(Effect::Damage(Target::EnemyLeader, 3.into())),
            ),
        )]);
        for (mine, damage) in [(9, 3), (10, 0), (11, 0)] {
            let mut g = setup(&db, &[BEHIND]);
            player_mut(&mut g, Seat::First).life = mine;
            player_mut(&mut g, Seat::Second).life = 10;
            play(&mut g, &db, 0);
            assert_eq!(10 - g.player(Seat::Second).life, damage, "life {mine}");
        }
    }

    /// 手札とデッキの該当カードを足して数える。
    #[test]
    fn hand_and_deck_are_counted_together() {
        for (needed, damage) in [(5, 3), (6, 0)] {
            let db = db_with([spell(
                COUNT,
                Effect::If(
                    Cond::HandAndDeckAtLeast(
                        CardFilter {
                            class: Some(Class::Neutral),
                            ..CardFilter::ANY
                        },
                        needed,
                    ),
                    Box::new(Effect::Damage(Target::EnemyLeader, 3.into())),
                ),
            )]);
            let mut g = setup(&db, &[COUNT, 1, 1]);
            set_deck(&mut g, Seat::First, &[1, 1, 1]);
            play(&mut g, &db, 0);
            // プレイしたスペルは手札を離れているので、手札2枚とデッキ3枚の5枚。
            assert_eq!(20 - g.player(Seat::Second).life, damage, "needs {needed}");
        }
    }
}
