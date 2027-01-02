//! 行動が確定するまで成立と選択を記録しないこと [rule:choose.pending-hidden] [rule:fusion.target-while-choosing]。

use cardsim_core::effect::{self, Target as EffectTarget};
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Cond, Effect, Event,
    FusionFilter, Game, Ledger, Phase, Pick, Seat, Selector, Tally, Tribes, Trigger, Value,
    ViewEvent, Watch,
};

use crate::common::*;

const VANILLA: u32 = 20;
const HAND_SPELL: u32 = 21;
const BOARD_SPELL: u32 = 22;
const EVO_HAND: u32 = 23;
const EVO_NONE: u32 = 24;
const FUSER: u32 = 26;
const MATERIAL: u32 = 27;
const AMULET: u32 = 28;
const FANFARE_CHOOSER: u32 = 29;
const ENGAGED_WATCHER: u32 = 30;
const CHOOSELESS_AMULET: u32 = 31;
const CLUE_ENGAGED_WATCHER: u32 = 32;

fn def(id: u32, kind: CardKind, cost: u8, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("enactment test {id}"),
        kind,
        cost,
        atk: i32::from(kind == CardKind::Follower),
        life: i32::from(kind == CardKind::Follower),
        abilities,
        ..Default::default()
    }
}

fn test_db() -> CardDb {
    let mut db = CardDb::new();
    for card in [
        def(VANILLA, CardKind::Follower, 1, Vec::new()),
        def(
            HAND_SPELL,
            CardKind::Spell,
            1,
            vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::ModifyCost(EffectTarget::Chosen(0), -1),
                )
                .choose(ChoiceFilter::AllyHandCard, 1),
            ],
        ),
        def(
            BOARD_SPELL,
            CardKind::Spell,
            1,
            vec![
                Ability::new(Trigger::Spell, Effect::Buff(EffectTarget::Chosen(0), 1, 1))
                    .choose(ChoiceFilter::AllyFollower, 1),
            ],
        ),
        def(
            EVO_HAND,
            CardKind::Follower,
            2,
            vec![
                Ability::new(
                    Trigger::Evolve,
                    Effect::ModifyCost(EffectTarget::Chosen(0), -1),
                )
                .choose(ChoiceFilter::AllyHandCard, 1),
            ],
        ),
        def(EVO_NONE, CardKind::Follower, 2, Vec::new()),
        def(
            FUSER,
            CardKind::Follower,
            2,
            vec![
                Ability::new(Trigger::Fused, Effect::Seq(Vec::new())).choose(
                    ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                        kind: None,
                        class: None,
                        tribe: Tribes::NONE,
                    }),
                    9,
                ),
            ],
        ),
        def(MATERIAL, CardKind::Follower, 1, Vec::new()),
        def(
            AMULET,
            CardKind::Amulet,
            1,
            vec![
                Ability::new(
                    Trigger::Engage(1),
                    Effect::ModifyCost(EffectTarget::Chosen(0), -1),
                )
                .choose(ChoiceFilter::AllyHandCard, 1),
            ],
        ),
        def(
            FANFARE_CHOOSER,
            CardKind::Follower,
            2,
            vec![
                Ability::new(
                    Trigger::Fanfare,
                    Effect::ModifyCost(EffectTarget::Chosen(0), -1),
                )
                .choose(ChoiceFilter::AllyHandCard, 1),
            ],
        ),
        def(
            ENGAGED_WATCHER,
            CardKind::Follower,
            1,
            vec![Ability::new(
                Watch::on(effect::Event::Engaged),
                Effect::Seq(Vec::new()),
            )],
        ),
        def(
            CHOOSELESS_AMULET,
            CardKind::Amulet,
            1,
            vec![Ability::new(
                Trigger::Engage(1),
                Effect::If(
                    Cond::ActedAmuletThisTurn(Tribes::NONE),
                    Box::new(Effect::Damage(EffectTarget::EnemyLeader, Value::Const(3))),
                ),
            )],
        ),
        def(
            CLUE_ENGAGED_WATCHER,
            CardKind::Follower,
            1,
            vec![Ability::new(
                Watch::on(effect::Event::Engaged).tribe(Tribes::CLUE),
                Effect::Damage(EffectTarget::EnemyLeader, Value::Const(1)),
            )],
        ),
    ] {
        db.insert(card);
    }
    db
}

fn game(db: &CardDb, hand: &[u32]) -> Game {
    let mut g = build_game(db, [deck(VANILLA, 40), deck(VANILLA, 40)], 7);
    let p = player_mut(&mut g, Seat::First);
    p.max_pp = 10;
    p.pp = 10;
    p.ep = 2;
    p.sep = 2;
    p.turns_taken = 5;
    p.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &card)| make_hand_card(900 + i as u32, card))
        .collect();
    g
}

fn events(game: &Game) -> Vec<&Event> {
    game.trace().expect("sealed").events().collect()
}

fn trace_len(game: &Game) -> usize {
    game.trace().expect("sealed").len()
}

/// 出来事の並びのうち、成立と選択の記録だけを名前で比べる。
fn event_names(game: &Game, skip: usize) -> Vec<&'static str> {
    events(game)
        .into_iter()
        .skip(skip)
        .filter_map(|event| match event {
            Event::Leave { .. } => Some("Leave"),
            Event::Pick { .. } => Some("Pick"),
            Event::Mutate { .. } => Some("Mutate"),
            _ => None,
        })
        .collect()
}

fn public_values(game: &Game) -> String {
    let mut out = String::new();
    for seat in [Seat::First, Seat::Second] {
        let p = game.player(seat);
        out.push_str(&format!(
            "{seat:?} life={} max-life={} max-pp={} pp={} ep={} sep={} combo={} \
             extra-pp={} extra-pp-armed={} evolved-this-turn={} hand-len={} deck-len={} \
             banished={} cemetery={} cards-sent={} turns={} created={} tally={:?} board={:?};",
            p.life,
            p.max_life,
            p.max_pp,
            p.pp,
            p.ep,
            p.sep,
            p.combo,
            p.extra_pp,
            p.extra_pp_armed,
            p.evolved_this_turn,
            p.hand.len(),
            p.deck.len(),
            p.banished.len(),
            p.cemetery,
            p.cards_sent_to_cemetery,
            p.turns_taken,
            p.cards_created,
            p.tally,
            p.board,
        ));
    }
    out
}

fn assert_ledger_overlay_restores_before(
    before: &Game,
    provisional: &Game,
    seat: Seat,
    unit: Option<cardsim_core::InstanceId>,
) {
    let pending = provisional.pending.as_ref().expect("a pending activation");
    let ledger = *pending.before();
    assert_eq!(ledger, Ledger::capture(before, seat, unit));
    let mut overlaid = provisional.clone();
    ledger.apply(&mut overlaid);
    assert_eq!(Ledger::capture(&overlaid, seat, unit), ledger);
    assert_eq!(public_values(&overlaid), public_values(before));
    assert_eq!(
        overlaid.pending.as_ref().map(cardsim_core::Pending::before),
        Some(&ledger)
    );
}

/// プレイで対象を選んでいる間は何も書かず、確定の手でまとめて書く [rule:choose.pending-hidden]。
#[test]
fn a_play_writes_nothing_until_the_choice_confirms() {
    let db = test_db();
    for (card, pick_hand) in [(HAND_SPELL, true), (BOARD_SPELL, false)] {
        let mut g = game(&db, &[card, VANILLA]);
        if !pick_hand {
            player_mut(&mut g, Seat::First).board.push(make_unit(
                500,
                VANILLA,
                CardKind::Follower,
                1,
                1,
                cardsim_core::Keywords::NONE,
                0,
            ));
        }
        let start = trace_len(&g);
        let cost_before = g.player(Seat::First).tally.played_original_costs;
        let moments = g
            .step_recording(&db, Action::Play { hand: 0 })
            .expect("play");
        assert!(matches!(g.phase, Phase::Choosing(Seat::First)));
        assert_eq!(trace_len(&g), start, "nothing is written while choosing");
        assert!(moments.is_empty());
        assert_eq!(
            g.player(Seat::First).tally.played_original_costs,
            cost_before
        );
        // 仮の盤面は宣言のとおりに動いている。
        let me = g.player(Seat::First);
        assert_eq!(me.pp, 9);
        assert_eq!(me.combo, 1);
        assert_eq!(me.hand.len(), 1);

        let pick = if pick_hand {
            Pick::Hand(0)
        } else {
            Pick::Ally(0)
        };
        let moments = g.step_recording(&db, Action::Choose(pick)).expect("choose");
        assert_eq!(g.phase, Phase::Main(Seat::First));
        assert_eq!(
            g.player(Seat::First).tally.played_original_costs,
            cost_before | (1 << 1)
        );
        let names = event_names(&g, start);
        if pick_hand {
            assert_eq!(&names[..2], ["Leave", "Pick"]);
            assert!(names.contains(&"Mutate"));
        } else {
            assert_eq!(names[0], "Leave");
            assert!(!names.contains(&"Pick"));
        }
        assert!(matches!(events(&g)[start], Event::Leave { .. }));
        assert!(
            moments
                .iter()
                .any(|m| matches!(m.event, ViewEvent::Played { .. }))
        );
    }
}

/// 進化で対象を選んでいる間は何も書かず、確定の手でまとめて書く [rule:choose.pending-hidden]。
#[test]
fn an_evolution_writes_its_mutation_and_evolved_at_confirmation() {
    let db = test_db();
    // 対象あり：手札のカードを選ぶ。
    {
        let mut g = game(&db, &[VANILLA]);
        player_mut(&mut g, Seat::First).board.push(make_unit(
            500,
            EVO_HAND,
            CardKind::Follower,
            1,
            1,
            cardsim_core::Keywords::NONE,
            0,
        ));
        let start = trace_len(&g);
        let moments = g
            .step_recording(&db, Action::Evolve { unit: 0 })
            .expect("evolve");
        assert!(matches!(g.phase, Phase::Choosing(Seat::First)));
        assert_eq!(trace_len(&g), start);
        assert!(moments.is_empty());
        assert_eq!(g.player(Seat::First).tally.battle_evolves, 0);
        assert_eq!(g.player(Seat::First).hand[0].state().evolutions_seen, 0);
        assert!(g.player(Seat::First).evolved_this_turn);
        assert_eq!(g.player(Seat::First).ep, 1);
        assert_eq!(g.player(Seat::First).board[0].atk, 3);

        let moments = g
            .step_recording(&db, Action::Choose(Pick::Hand(0)))
            .expect("choose");
        assert_eq!(g.player(Seat::First).hand[0].state().evolutions_seen, 1);
        assert_eq!(g.player(Seat::First).tally.battle_evolves, 1);
        assert_eq!(event_names(&g, start), vec!["Mutate", "Pick", "Mutate"]);
        assert!(matches!(events(&g)[start], Event::Mutate { .. }));
        assert!(matches!(
            events(&g)[start + 1],
            Event::Pick {
                from: Selector::Choice { .. },
                ..
            }
        ));
        assert!(
            moments
                .iter()
                .any(|m| matches!(m.event, ViewEvent::Evolved { .. }))
        );
    }
    // 対象なし：能力の選択が無い。
    {
        let mut g = game(&db, &[]);
        player_mut(&mut g, Seat::First).board.push(make_unit(
            501,
            EVO_NONE,
            CardKind::Follower,
            1,
            1,
            cardsim_core::Keywords::NONE,
            0,
        ));
        let start = trace_len(&g);
        let moments = g
            .step_recording(&db, Action::Evolve { unit: 0 })
            .expect("evolve");
        assert_eq!(g.phase, Phase::Main(Seat::First));
        assert_eq!(g.player(Seat::First).tally.battle_evolves, 1);
        assert_eq!(event_names(&g, start), vec!["Mutate"]);
        assert!(
            moments
                .iter()
                .any(|m| matches!(m.event, ViewEvent::Evolved { .. }))
        );
    }
    // 手札が空：空の `Pick` を積む。
    {
        let mut g = game(&db, &[]);
        player_mut(&mut g, Seat::First).board.push(make_unit(
            502,
            EVO_HAND,
            CardKind::Follower,
            1,
            1,
            cardsim_core::Keywords::NONE,
            0,
        ));
        let start = trace_len(&g);
        let moments = g
            .step_recording(&db, Action::Evolve { unit: 0 })
            .expect("evolve");
        assert_eq!(g.phase, Phase::Main(Seat::First));
        let names = event_names(&g, start);
        assert_eq!(&names[..2], ["Mutate", "Pick"]);
        assert_eq!(names[2], "Mutate");
        let Event::Pick {
            count,
            picked,
            from,
            ..
        } = events(&g)[start + 1]
        else {
            unreachable!("the empty pick is recorded");
        };
        assert_eq!(count.truth, 0);
        assert!(picked.truth.is_empty());
        assert!(matches!(from, Selector::Choice { .. }));
        assert!(g.pending.is_none());
        assert!(
            moments
                .iter()
                .any(|m| matches!(m.event, ViewEvent::Evolved { .. }))
        );
    }
}

/// 【融合】の素材を選んでいる間は何も書かず、確定の手でまとめて書く [rule:fusion.target-while-choosing]。
#[test]
fn a_fusion_writes_target_material_leave_and_mutate_in_order_at_confirmation() {
    let db = test_db();
    for materials in [1usize, 2usize] {
        let mut hand = vec![FUSER];
        hand.extend(std::iter::repeat_n(MATERIAL, materials));
        let mut g = game(&db, &hand);
        let start = trace_len(&g);
        let moments = g
            .step_recording(&db, Action::Fuse { hand: 0 })
            .expect("fuse");
        assert!(matches!(g.phase, Phase::Choosing(Seat::First)));
        assert_eq!(trace_len(&g), start, "the target pick waits");
        assert_eq!(g.player(Seat::First).hand.len(), hand.len());
        assert!(moments.is_empty(), "the declaration writes no moment");
        assert_eq!(g.player(Seat::First).tally, Tally::default());
        for i in 0..materials {
            let moments = g
                .step_recording(&db, Action::Choose(Pick::Hand(1 + i)))
                .expect("material");
            if i + 1 < materials {
                assert_eq!(trace_len(&g), start, "the material picks wait");
                assert_eq!(g.player(Seat::First).hand.len(), hand.len());
                assert!(moments.is_empty(), "a material pick writes no moment");
                assert_eq!(g.player(Seat::First).tally, Tally::default());
            } else {
                let names: Vec<String> = moments
                    .iter()
                    .map(|moment| match &moment.event {
                        ViewEvent::Fused {
                            seat,
                            card,
                            materials,
                        } => format!("Fused({seat:?}, {card:?}, {materials})"),
                        other => format!("{other:?}"),
                    })
                    .collect();
                // 【融合】の能力の段には融合先の個体IDを出さない。
                assert_eq!(
                    names,
                    vec![
                        format!("Fused(First, {:?}, {materials})", CardId::new(FUSER)),
                        format!(
                            "DirectAbilityStarted {{ seat: First, source: None, card: {:?} }}",
                            CardId::new(FUSER)
                        ),
                        format!(
                            "AbilityEnded {{ seat: First, card: {:?} }}",
                            CardId::new(FUSER)
                        ),
                    ],
                    "the confirmation writes the fusion and the fused section"
                );
            }
        }
        assert_eq!(g.phase, Phase::Main(Seat::First));
        assert_eq!(g.player(Seat::First).tally, Tally::default());
        let names = event_names(&g, start);
        let mut expected = vec!["Pick"];
        expected.extend(std::iter::repeat_n("Pick", materials));
        expected.push("Leave");
        expected.push("Mutate");
        assert_eq!(names, expected);
        let mut target_group = None;
        let mut material_groups = Vec::new();
        let mut material_excludes = Vec::new();
        let events = events(&g);
        for event in &events[start..] {
            match event {
                Event::Pick {
                    from: Selector::FuseTarget { .. },
                    out,
                    ..
                } => target_group = Some(*out),
                Event::Pick {
                    from:
                        Selector::Choice {
                            exclude,
                            filter: ChoiceFilter::FusionMaterial(_),
                            ..
                        },
                    out,
                    ..
                } => {
                    material_groups.push(*out);
                    material_excludes.push(exclude.clone());
                }
                _ => {}
            }
        }
        let target_group = target_group.expect("the target pick has a group");
        assert_eq!(material_groups.len(), materials);
        let slot_group = material_groups[0];
        assert!(material_groups.iter().all(|group| *group == slot_group));
        assert_ne!(target_group, slot_group);
        assert_eq!(
            material_excludes[0],
            vec![Selector::Group(target_group)],
            "the material selector excludes the fusing card"
        );
        for exclude in &material_excludes[1..] {
            assert_eq!(
                exclude,
                &vec![Selector::Group(slot_group), Selector::Group(target_group)],
                "later material picks exclude the previous picks and the fusing card"
            );
        }
        let leave_at = start + 1 + materials;
        assert!(matches!(
            events[leave_at],
            Event::Leave {
                to: cardsim_core::LeaveTo::Banished,
                ..
            }
        ));
        assert!(matches!(
            events[leave_at + 1],
            Event::Mutate {
                at: Selector::Group(group),
                ..
            } if *group == target_group
        ));
    }
}

#[test]
fn the_played_and_entered_moments_see_the_same_play() {
    let db = test_db();
    let mut g = game(&db, &[FANFARE_CHOOSER, VANILLA]);
    let moments = g
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("play");
    assert!(moments.is_empty(), "the declaration writes no moment");
    let moments = g
        .step_recording(&db, Action::Choose(Pick::Hand(0)))
        .expect("choose");
    let played = moments
        .iter()
        .find(|moment| matches!(moment.event, ViewEvent::Played { .. }))
        .expect("the Played moment");
    let entered = moments
        .iter()
        .find(|moment| matches!(moment.event, ViewEvent::Entered { .. }))
        .expect("the Entered moment");
    let played_at = moments
        .iter()
        .position(|moment| matches!(moment.event, ViewEvent::Played { .. }))
        .expect("Played position");
    let entered_at = moments
        .iter()
        .position(|moment| matches!(moment.event, ViewEvent::Entered { .. }))
        .expect("Entered position");
    assert!(played_at < entered_at, "Played comes before Entered");
    let ViewEvent::Entered { unit, .. } = entered.event else {
        unreachable!("the Entered moment names a unit");
    };
    assert_eq!(played.game.pending, None);
    assert_eq!(played.game.player(Seat::First).hand.len(), 1);
    assert_eq!(played.game.player(Seat::First).pp, 8);
    assert_eq!(played.game.player(Seat::First).combo, 1);
    assert_eq!(
        played.game.player(Seat::First).tally.played_original_costs,
        1 << 2
    );
    assert!(
        played.game.find_unit(unit).is_none(),
        "the Played moment is before the follower enters the board"
    );
    assert!(
        entered.game.find_unit(unit).is_some(),
        "the Entered moment is after the follower enters the board"
    );
}

fn assert_opponent_view_restores_before(before: &Game, provisional: &Game) {
    let Phase::Choosing(seat) = provisional.phase else {
        panic!("the declaration must be choosing");
    };
    let seen = provisional.as_seen_by_opponent_during_choosing();
    assert_eq!(seen.phase, Phase::Main(seat));
    assert!(seen.pending.is_none());
    assert_eq!(public_values(&seen), public_values(before));
}

/// 選んでいるプレイヤーの相手に見える盤面は、宣言直前の公開の値と等しい。
#[test]
fn the_opponent_view_restores_the_public_board_for_every_choosing_action() {
    let db = test_db();
    // 選んでいないときは同じ盤面。
    {
        let g = game(&db, &[VANILLA]);
        assert_eq!(g.as_seen_by_opponent_during_choosing(), g);
    }
    // プレイ（手札を選ぶ枠と場を選ぶ枠）。
    for (card, pick_hand) in [(HAND_SPELL, true), (BOARD_SPELL, false)] {
        let mut g = game(&db, &[card, VANILLA]);
        if !pick_hand {
            player_mut(&mut g, Seat::First).board.push(make_unit(
                500,
                VANILLA,
                CardKind::Follower,
                1,
                1,
                cardsim_core::Keywords::NONE,
                0,
            ));
        }
        let before = g.clone();
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert_opponent_view_restores_before(&before, &g);
    }
    // 進化。
    {
        let mut g = game(&db, &[VANILLA]);
        player_mut(&mut g, Seat::First).board.push(make_unit(
            501,
            EVO_HAND,
            CardKind::Follower,
            1,
            1,
            cardsim_core::Keywords::NONE,
            0,
        ));
        let before = g.clone();
        g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
        assert_opponent_view_restores_before(&before, &g);
    }
    // アクト。
    {
        let mut g = game(&db, &[VANILLA]);
        player_mut(&mut g, Seat::First).board.push(make_unit(
            502,
            AMULET,
            CardKind::Amulet,
            0,
            0,
            cardsim_core::Keywords::NONE,
            0,
        ));
        let before = g.clone();
        g.step(&db, Action::Engage { unit: 0 }).expect("engage");
        assert_opponent_view_restores_before(&before, &g);
    }
    // 融合。
    {
        let mut g = game(&db, &[FUSER, MATERIAL]);
        let before = g.clone();
        g.step(&db, Action::Fuse { hand: 0 }).expect("fuse");
        assert_opponent_view_restores_before(&before, &g);
    }
}

/// アクトで対象を選んでいる間は何も書かず、確定の手でまとめて書く [rule:choose.pending-hidden]。
#[test]
fn an_engage_counts_at_confirmation_not_while_choosing() {
    let db = test_db();
    let mut g = game(&db, &[VANILLA]);
    player_mut(&mut g, Seat::First).board.push(make_unit(
        500,
        AMULET,
        CardKind::Amulet,
        0,
        0,
        cardsim_core::Keywords::NONE,
        0,
    ));
    let watcher = make_unit(
        501,
        ENGAGED_WATCHER,
        CardKind::Follower,
        1,
        1,
        cardsim_core::Keywords::NONE,
        0,
    );
    let watcher_id = watcher.id;
    player_mut(&mut g, Seat::First).board.push(watcher);
    let start = trace_len(&g);
    let moments = g
        .step_recording(&db, Action::Engage { unit: 0 })
        .expect("engage");
    assert!(matches!(g.phase, Phase::Choosing(Seat::First)));
    assert_eq!(trace_len(&g), start);
    assert!(moments.is_empty(), "the declaration writes no moment");
    assert_eq!(g.player(Seat::First).tally, Tally::default());
    assert!(
        g.player(Seat::First)
            .tally
            .engaged_amulets_this_turn
            .is_none()
    );
    assert!(g.player(Seat::First).board[0].engage_used);
    assert_eq!(g.player(Seat::First).pp, 9);

    let moments = g
        .step_recording(&db, Action::Choose(Pick::Hand(0)))
        .expect("choose");
    assert_eq!(g.phase, Phase::Main(Seat::First));
    assert_eq!(
        g.player(Seat::First).tally,
        Tally {
            engaged_amulets_this_turn: Some(Tribes::NONE),
            ..Tally::default()
        }
    );
    assert_eq!(event_names(&g, start), vec!["Pick", "Mutate"]);
    let names: Vec<String> = moments
        .iter()
        .map(|moment| match &moment.event {
            ViewEvent::AbilityFired { seat, source, card } => {
                format!("AbilityFired({seat:?}, {source:?}, {})", card.raw())
            }
            other => format!("{other:?}"),
        })
        .collect();
    let amulet_id = g.player(Seat::First).board[0].id;
    // 【アクト】の段が閉じてから、【アクト】に反応した能力の段が開く。
    assert_eq!(
        names,
        vec![
            format!(
                "DirectAbilityStarted {{ seat: First, source: Some({amulet_id:?}), card: {:?} }}",
                CardId::new(AMULET)
            ),
            format!(
                "AbilityEnded {{ seat: First, card: {:?} }}",
                CardId::new(AMULET)
            ),
            format!("AbilityFired(First, Some({watcher_id:?}), {ENGAGED_WATCHER})"),
            format!(
                "AbilityEnded {{ seat: First, card: {:?} }}",
                CardId::new(ENGAGED_WATCHER)
            ),
        ],
        "the act stage fires the watcher at confirmation"
    );
}

/// 【アクト】の履歴には印刷されたタイプでなく宣言時点のタイプが残る [rule:amulet.act-this-turn]。
#[test]
fn an_engage_records_the_amulets_current_tribes_not_the_printed_ones() {
    let db = test_db();
    assert_eq!(db.get(CardId::new(CHOOSELESS_AMULET)).tribes, Tribes::NONE);
    let mut g = game(&db, &[VANILLA]);
    let mut amulet = make_unit(
        500,
        CHOOSELESS_AMULET,
        CardKind::Amulet,
        0,
        0,
        cardsim_core::Keywords::NONE,
        0,
    );
    amulet.tribes = Tribes::CLUE;
    player_mut(&mut g, Seat::First).board.push(amulet);
    // 証拠のアミュレットのアクトにだけ反応する見張り。照合にも場のタイプが届くことを見る。
    player_mut(&mut g, Seat::First).board.push(make_unit(
        501,
        CLUE_ENGAGED_WATCHER,
        CardKind::Follower,
        1,
        1,
        cardsim_core::Keywords::NONE,
        0,
    ));
    g.step(&db, Action::Engage { unit: 0 }).expect("engage");
    assert_eq!(
        g.player(Seat::First).tally,
        Tally {
            engaged_amulets_this_turn: Some(Tribes::CLUE),
            ..Tally::default()
        }
    );
    // アクトの能力の3ダメージと、見張りの1ダメージ。
    assert_eq!(g.player(Seat::Second).life, 16);
}

/// 選択を伴わない【アクト】も解決前に `Engaged` を確定し、その能力から今回のアクトを履歴で参照できる。
#[test]
fn an_engage_that_skips_choosing_commits_before_its_ability_like_one_that_chooses() {
    let db = test_db();
    let mut g = game(&db, &[VANILLA]);
    player_mut(&mut g, Seat::First).board.push(make_unit(
        500,
        CHOOSELESS_AMULET,
        CardKind::Amulet,
        0,
        0,
        cardsim_core::Keywords::NONE,
        0,
    ));
    let watcher = make_unit(
        501,
        ENGAGED_WATCHER,
        CardKind::Follower,
        1,
        1,
        cardsim_core::Keywords::NONE,
        0,
    );
    let watcher_id = watcher.id;
    player_mut(&mut g, Seat::First).board.push(watcher);
    let start = trace_len(&g);
    let moments = g
        .step_recording(&db, Action::Engage { unit: 0 })
        .expect("engage");
    assert_eq!(g.phase, Phase::Main(Seat::First));
    assert!(
        event_names(&g, start).is_empty(),
        "an engage writes no establishment or pick record"
    );
    assert_eq!(g.player(Seat::Second).life, 17);
    assert_eq!(
        g.player(Seat::First).tally,
        Tally {
            engaged_amulets_this_turn: Some(Tribes::NONE),
            ..Tally::default()
        }
    );
    let damage_moment = moments
        .iter()
        .find(|moment| {
            matches!(
                moment.event,
                ViewEvent::LeaderDamaged {
                    seat: Seat::Second,
                    amount: 3,
                }
            )
        })
        .expect("the damaged leader moment");
    assert_eq!(
        damage_moment
            .game
            .player(Seat::First)
            .tally
            .engaged_amulets_this_turn,
        Some(Tribes::NONE),
        "the mark is on the board while the act ability resolves"
    );
    let fired_moment = moments
        .iter()
        .find(|moment| {
            matches!(
                moment.event,
                ViewEvent::AbilityFired {
                    seat: Seat::First,
                    source: Some(source),
                    card,
                } if source == watcher_id && card == CardId::new(ENGAGED_WATCHER)
            )
        })
        .expect("the engaged watcher fires");
    assert_eq!(
        fired_moment
            .game
            .player(Seat::First)
            .tally
            .engaged_amulets_this_turn,
        Some(Tribes::NONE),
        "the mark is recorded before the act's triggered ability"
    );
    let names: Vec<String> = moments
        .iter()
        .map(|moment| match &moment.event {
            ViewEvent::LeaderDamaged { seat, amount } => {
                format!("LeaderDamaged({seat:?}, {amount})")
            }
            ViewEvent::AbilityFired { seat, source, card } => {
                format!("AbilityFired({seat:?}, {source:?}, {})", card.raw())
            }
            other => format!("{other:?}"),
        })
        .collect();
    let amulet_id = g.player(Seat::First).board[0].id;
    assert_eq!(
        names,
        vec![
            format!(
                "DirectAbilityStarted {{ seat: First, source: Some({amulet_id:?}), card: {:?} }}",
                CardId::new(CHOOSELESS_AMULET)
            ),
            "LeaderDamaged(Second, 3)".to_string(),
            format!(
                "AbilityEnded {{ seat: First, card: {:?} }}",
                CardId::new(CHOOSELESS_AMULET)
            ),
            format!("AbilityFired(First, Some({watcher_id:?}), {ENGAGED_WATCHER})"),
            format!(
                "AbilityEnded {{ seat: First, card: {:?} }}",
                CardId::new(ENGAGED_WATCHER)
            ),
        ]
    );
}

#[test]
fn the_ledger_overlay_restores_the_public_board_for_every_choosing_action() {
    let db = test_db();
    // プレイ（手札を選ぶ）。
    {
        let mut g = game(&db, &[HAND_SPELL, VANILLA]);
        let before = g.clone();
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        assert_ledger_overlay_restores_before(&before, &g, Seat::First, None);
    }
    // 進化。
    {
        let mut g = game(&db, &[VANILLA]);
        let unit = make_unit(
            500,
            EVO_HAND,
            CardKind::Follower,
            1,
            1,
            cardsim_core::Keywords::NONE,
            0,
        );
        let id = unit.id;
        player_mut(&mut g, Seat::First).board.push(unit);
        let before = g.clone();
        g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
        assert_ledger_overlay_restores_before(&before, &g, Seat::First, Some(id));
    }
    // アクト。
    {
        let mut g = game(&db, &[VANILLA]);
        let unit = make_unit(
            501,
            AMULET,
            CardKind::Amulet,
            0,
            0,
            cardsim_core::Keywords::NONE,
            0,
        );
        let id = unit.id;
        player_mut(&mut g, Seat::First).board.push(unit);
        let before = g.clone();
        g.step(&db, Action::Engage { unit: 0 }).expect("engage");
        assert_ledger_overlay_restores_before(&before, &g, Seat::First, Some(id));
    }
    // 融合。
    {
        let mut g = game(&db, &[FUSER, MATERIAL]);
        let before = g.clone();
        g.step(&db, Action::Fuse { hand: 0 }).expect("fuse");
        assert_ledger_overlay_restores_before(&before, &g, Seat::First, None);
    }
}

#[test]
fn the_pending_ledger_is_part_of_equality_and_hashing() {
    let db = test_db();
    let mut g = game(&db, &[HAND_SPELL, VANILLA]);
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let mut changed = g.clone();
    changed
        .pending
        .as_mut()
        .expect("a pending")
        .draft
        .enactment
        .before_mut()
        .pp += 1;
    assert_ne!(g.pending, changed.pending);
    assert_ne!(g.state_hash(), changed.state_hash());
}
