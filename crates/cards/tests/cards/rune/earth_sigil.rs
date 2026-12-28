//! 【土の印】・【土の秘術】：印の合算・消費・破壊と、印を数える効果。

use std::collections::BTreeSet;

use super::*;
use crate::common;
use cardsim_core::Evolution;

/// (card:90031210)。
const EARTH_SHARD: u32 = 90031210;

// 土の印のアミュレットが場に出ると印が1になり、他の土の印・アミュレットを消滅させて印を合算する 《用語集:土の印》 [rule:sigil.enter]。
// 消滅は破壊ではない。
// 墓場に置かない [rule:earth-sigil.banish]。
#[test]
fn a_second_sigil_amulet_merges_into_one() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![CAULDRON], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];
    let cemetery = g.player(Seat::First).cemetery;

    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    let amulets: Vec<_> = me
        .board
        .iter()
        .filter(|u| u.card == CardId::new(CAULDRON))
        .collect();
    assert_eq!(amulets.len(), 1, "the second amulet merges into one");
    assert_eq!(
        amulets[0].sigils, 2,
        "1 from the new amulet + 1 from the old"
    );
    assert_eq!(
        me.banished,
        vec![CardId::new(CAULDRON)],
        "the old amulet is banished"
    );
    assert_eq!(
        me.cemetery, cemetery,
        "banish does not put it in the cemetery"
    );
    assert!(me.tally.destroyed_amulets.is_empty(), "not a destroy");
}

// 実機：土の印1の(card:90031210) が場にある状態で(card:10031210) をプレイする。
// 釜の【ファンファーレ】で1枚引いた後、魔片が消滅し、釜の土の印が1増える [rule:sigil.enter]。
#[test]
fn playing_a_second_sigil_amulet_draws_before_the_merge() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(vec![CAULDRON], 10));
    let mut shard = earth_sigil_amulet(9001, 1);
    shard.card = CardId::new(EARTH_SHARD);
    common::player_mut(&mut g, Seat::First).board = vec![shard];
    let moments = g
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the second cauldron is played");
    assert_eq!(
        common::event_trace(&moments),
        vec![
            format!("played First {CAULDRON}"),
            format!("entered First {CAULDRON}"),
            format!("drawn First {QUICKBLADER}"),
            format!("banished First {EARTH_SHARD}"),
            format!("sigils changed {CAULDRON}"),
        ],
        "the fanfare draws, then the old amulet is banished and the sigils become two"
    );
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(CAULDRON));
    assert_eq!(me.board[0].sigils, 2);
    assert_eq!(me.banished, vec![CardId::new(EARTH_SHARD)]);
    assert_eq!(hand_ids(&g, Seat::First), vec![QUICKBLADER]);
}

// 1枚目の(card:10031210) をアクトした後に2枚目をプレイしても、残った新しい釜はアクトできる 《カードQ&A:10031210》 [rule:sigil.enter]。
#[test]
fn the_merged_amulet_can_engage_again() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![CAULDRON], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];

    step(&mut g, &db, Action::Engage { unit: 0 });
    assert_eq!(
        g.player(Seat::First).board[0].sigils,
        2,
        "the engage adds one sigil"
    );
    assert!(g.player(Seat::First).board[0].engage_used);

    step(&mut g, &db, Action::Play { hand: 0 }); // 2枚目の(card:10031210)
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].sigils, 3, "1 + 2");
    assert!(!me.board[0].engage_used, "the new amulet has not engaged");

    step(&mut g, &db, Action::Engage { unit: 0 });
    assert_eq!(g.player(Seat::First).board[0].sigils, 4);
}

// 印・アミュレットがあればその印を+nし、無ければ(card:90031210) を出して印をnにする [rule:earth-sigil.add]。
#[test]
fn adding_sigils_without_one_puts_out_the_shard() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![PRETTY], 10));
    let created = g.player(Seat::First).cards_created;

    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2, "the follower and the shard");
    let shard = board_unit(&g, Seat::First, SIGIL_SHARD).expect("the sigil shard");
    assert_eq!(shard.sigils, 2, "the sigil count is n, not 1");
    assert_eq!(me.cards_created, created + 1, "the effect created a card");
}

// 印があるときは(card:90031210) を出さず、その印を増やす [rule:earth-sigil.add] 《カードQ&A:10131120》。
#[test]
fn adding_sigils_with_one_does_not_put_out_the_shard() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![LITTLE_BEAST], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(7001, QUICKBLADER, 1, 2, Keywords::NONE, 1)];

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2, "the amulet and the follower; no shard");
    assert!(board_unit(&g, Seat::First, SIGIL_SHARD).is_none());
    assert_eq!(me.board[0].sigils, 2);
}

// 場が埋まっていて印が無いときは(card:90031210) を出せず不発。
// 一度現れて消滅するだけ [rule:zones.board-overflow-created]。
#[test]
fn a_full_board_leaves_the_sigils_at_zero() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![PRETTY], 10));
    common::player_mut(&mut g, Seat::First).board = (0..4)
        .map(|i| unit(9100 + i, QUICKBLADER, 1, 1, Keywords::NONE, 1))
        .collect();
    let created = g.player(Seat::First).cards_created;

    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 5);
    assert!(board_unit(&g, Seat::First, SIGIL_SHARD).is_none());
    assert_eq!(
        me.banished,
        vec![CardId::new(SIGIL_SHARD)],
        "it appears once and is banished"
    );
    assert_eq!(me.cards_created, created + 1);
    assert!(
        me.board.iter().all(|u| u.sigils == 0),
        "the sigils stay at 0"
    );
}

// 自分の場の土の印がn以上のとき、nを消費して働く 《用語集:土の秘術》 [rule:earth-rite.spend]。
// (card:10731110) は2/6で、進化すると+2/+2して4/8。
#[test]
fn the_sigil_ritual_needs_enough_sigils() {
    let db = common::card_db();

    // 印0: 働かない（進化しない）。
    let mut g = setup(&db, &Setup::main(vec![DINKY], 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    let dinky = board_unit(&g, Seat::First, DINKY).expect("dinky");
    assert_eq!((dinky.atk, dinky.life), (2, 6));
    assert_eq!(dinky.evolution, Evolution::None);

    // 印1: 進化して、印が0になった(card:10031210) は破壊される [rule:earth-sigil.untargetable]。
    let mut g = setup(&db, &Setup::main(vec![DINKY], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];
    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    let dinky = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(DINKY))
        .unwrap();
    assert_eq!(dinky.evolution, Evolution::Evolved);
    assert_eq!((dinky.atk, dinky.life), (4, 8), "2/6 + evolution +2/+2");
    assert!(
        board_unit(&g, Seat::First, CAULDRON).is_none(),
        "the amulet is destroyed"
    );
    assert_eq!(me.cemetery, 1);
    assert_eq!(me.tally.destroyed_amulets, vec![CardId::new(CAULDRON)]);

    // 印2: 進化して、印が1残る。
    let mut g = setup(&db, &Setup::main(vec![DINKY], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 2)];
    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    let dinky = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(DINKY))
        .unwrap();
    assert_eq!(dinky.evolution, Evolution::Evolved);
    let cauldron = board_unit(&g, Seat::First, CAULDRON).expect("the amulet remains");
    assert_eq!(cauldron.sigils, 1);
}

// 土の印の数が0になると破壊される 《用語集:土の印》 [rule:earth-sigil.untargetable] [rule:sigil.untargetable]。
// カウントダウンが0になったときと同じく、その場で破壊する [rule:amulet.countdown]。
#[test]
fn spending_the_last_sigil_destroys_the_amulet() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![ERUPTION], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];
    let deck = g.player(Seat::First).deck.len();
    let hand = g.player(Seat::First).hand.len();

    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert!(board_unit(&g, Seat::First, CAULDRON).is_none());
    assert_eq!(
        me.cards_sent_to_cemetery, 2,
        "the destroyed amulet and the spell itself"
    );
    assert_eq!(me.tally.destroyed_amulets, vec![CardId::new(CAULDRON)]);
    assert_eq!(
        me.deck.len(),
        deck - 1,
        "the ritual draws one after the destroy"
    );
    assert_eq!(me.hand.len(), hand, "play -1, draw +1");
}

// 土の印が0になったアミュレットは、印を消費した直後、その能力の効果より先に破壊される [rule:earth-rite.zero-destroy-timing]。
// (card:10133112) のターン終了時の【土の秘術_1】を使う。
// (card:10031210) が破壊されてから(card:90031120) が出る。
#[test]
fn the_zero_sigil_amulet_is_destroyed_before_the_rite_summon() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];
    push_crest(&mut g, Seat::First, 10133112, Some(3));

    let moments = g
        .step_recording(&db, Action::EndTurn)
        .expect("the turn ends");
    let trace = common::event_trace(&moments);
    let destroyed = trace
        .iter()
        .position(|event| event == &format!("destroyed First {CAULDRON}"))
        .expect("the cauldron is destroyed");
    let entered = trace
        .iter()
        .position(|event| event == &format!("entered First {GUARDIAN_GOLEM}"))
        .expect("the guardian golem enters");
    assert!(
        destroyed < entered,
        "the cauldron is destroyed before the golem enters: {trace:?}"
    );
    assert!(
        board_unit(&g, Seat::First, CAULDRON).is_none(),
        "the cauldron is gone"
    );
    assert!(
        board_unit(&g, Seat::First, GUARDIAN_GOLEM).is_some(),
        "the summoned golem remains"
    );
}

// 《文面:10032310》
// アミュレットが壊れたときの能力は、カウントダウンで割れたときも働く。
// 消滅では働かない [rule:amulet.destroyed-trigger]。
// 印0の破壊でも働く。
#[test]
fn the_zero_sigil_destruction_fires_amulet_destroyed() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![ERUPTION], 10));
    common::player_mut(&mut g, Seat::First).board = vec![
        unit(9001, ORMERIO, 3, 5, Keywords::NONE, 1),
        earth_sigil_amulet(9002, 1),
    ];
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(7001, QUICKBLADER, 1, 3, Keywords::NONE, 1),
        unit(7002, QUICKBLADER, 1, 3, Keywords::NONE, 1),
    ];

    step(&mut g, &db, Action::Play { hand: 0 });

    // (card:10032310) の2ダメージで1になり、(card:10964120) の（1）（3ダメージ×2）で両方死ぬ。
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "ormerio's amulet-destroyed trigger worked"
    );
    assert_eq!(
        board_unit(&g, Seat::First, ORMERIO).map(|u| u.life),
        Some(3),
        "only the 2 damage from eruption"
    );
}

// 同じ能力が繰り返し働くときは、そのたびに残った土の印の数で判定する《FAQ:bas0oeoyof8u》 [rule:earth-rite.forced]。
// (card:10533110) はゴーレム1枚ごとに「場に出たとき」が積まれ、それぞれ1消費する。
#[test]
fn each_entering_golem_spends_one_sigil() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![GOVERNOR], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];

    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    let golems: Vec<_> = me
        .board
        .iter()
        .filter(|u| u.card == CardId::new(GUARDIAN_GOLEM))
        .collect();
    assert_eq!(golems.len(), 2);
    let evolved: Vec<_> = golems
        .iter()
        .filter(|u| u.evolution == Evolution::Evolved)
        .collect();
    assert_eq!(evolved.len(), 1, "one sigil, so one evolves");
    assert_eq!(
        (evolved[0].atk, evolved[0].life),
        (5, 5),
        "3/3 + evolution +2/+2"
    );
    let plain = golems
        .iter()
        .find(|u| u.evolution == Evolution::None)
        .expect("the other stays plain");
    assert_eq!((plain.atk, plain.life), (3, 3));
    assert!(
        board_unit(&g, Seat::First, CAULDRON).is_none(),
        "0 sigils, so the amulet is destroyed"
    );
}

// 《文面:90064320》
// 土の印のアミュレットは能力では壊れない [rule:earth-sigil.untargetable]。
// 自分の能力では自分の土の印のアミュレットも選べる [rule:earth-sigil.own-choice]。
// 自分の能力も含む。
// 自分のアミュレットが対象なら、2ダメージも働く。
#[test]
fn a_sigil_amulet_survives_a_destroy_from_its_owner() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![ABYSS], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 3)];
    let life = g.player(Seat::Second).life;

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Ally(0)));

    let cauldron = board_unit(&g, Seat::First, CAULDRON).expect("the amulet remains");
    assert_eq!(cauldron.sigils, 3);
    assert_eq!(
        g.player(Seat::Second).life,
        life - 2,
        "the chosen condition is met"
    );
    assert_eq!(
        g.player(Seat::First).cemetery,
        1,
        "only the played spell goes to the cemetery"
    );
    assert_eq!(
        hand_card(&g, ABYSS).card(),
        CardId::new(ABYSS),
        "abyss returns to the hand"
    );
}

// 《文面:90064320》
// 相手のフォロワーを選ぶと、破壊するだけで2ダメージも手札に戻ることも無い。
// アミュレットを選んだときの条件は、続く「手札に加える」にもかかる [rule:resolve.if-covers-rest]。
#[test]
fn abyss_returns_only_when_it_destroys_an_own_amulet() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![ABYSS], 10));
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(7001, QUICKBLADER, 1, 3, Keywords::NONE, 1)];
    let life = g.player(Seat::Second).life;

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));

    assert!(
        g.player(Seat::Second).board.is_empty(),
        "the chosen enemy follower is destroyed"
    );
    assert_eq!(
        g.player(Seat::Second).life,
        life,
        "no 2 damage: it is not an own amulet"
    );
    assert!(
        g.player(Seat::First)
            .hand
            .iter()
            .all(|h| h.card() != CardId::new(ABYSS)),
        "abyss does not return to the hand"
    );
}

// 《文面:10964120》
// アミュレットをすべて破壊する全体効果でも、土の印のアミュレットは壊れない [rule:earth-sigil.untargetable]。
#[test]
fn a_sigil_amulet_survives_a_destroy_all() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![], 10));
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![
        unit(9001, ORMERIO, 3, 5, Keywords::NONE, 1),
        earth_sigil_amulet(9002, 2),
    ];
    me.ep = 2;

    step(&mut g, &db, Action::Evolve { unit: 0 });

    let cauldron = board_unit(&g, Seat::First, CAULDRON).expect("the amulet remains");
    assert_eq!(cauldron.sigils, 2);
    assert_eq!(g.player(Seat::First).cemetery, 0, "not destroyed");
    assert!(g.player(Seat::First).tally.destroyed_amulets.is_empty());
}

// 土の印のアミュレットは相手の能力で選べない [rule:earth-sigil.untargetable] 《FAQ:c3qs5tyrhkq》。
// (card:10664110) の【超進化時】は場のカード1枚を対象にするので、相手の場の(card:10031210) が候補に出ないことを確かめる。
#[test]
fn an_enemy_cannot_pick_the_sigil_amulet() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![], 10));
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![unit(9001, KANDIMA, 3, 3, Keywords::NONE, 1)];
    me.sep = 1;
    me.turns_taken = 7;
    common::player_mut(&mut g, Seat::Second).board = vec![
        earth_sigil_amulet(7001, 2),
        unit(7002, QUICKBLADER, 1, 2, Keywords::NONE, 1),
    ];

    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let legal = g.legal_actions(&db);
    assert!(
        !legal.contains(&Action::Choose(Pick::Enemy(0))),
        "the enemy amulet cannot be chosen"
    );
    assert!(
        legal.contains(&Action::Choose(Pick::Enemy(1))),
        "the follower can be chosen"
    );

    step(&mut g, &db, Action::Choose(Pick::Enemy(1)));
    let cauldron = board_unit(&g, Seat::Second, CAULDRON).expect("the amulet remains");
    assert_eq!(cauldron.sigils, 2);
}

// カウントダウンが0になって破壊されたアミュレットも破壊の記録に残る [rule:count.amulet-history-countdown]。
// そのアミュレットが(card:10664110) の【ファンファーレ】で場に出ることを確かめる。
#[test]
fn kandima_summons_an_amulet_destroyed_by_its_countdown() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![KANDIMA], 10));
    let mut statue = common::make_unit(
        9001,
        WINGED_STATUE,
        CardKind::Amulet,
        0,
        0,
        Keywords::NONE,
        0,
    );
    statue.countdown = Some(1);
    common::player_mut(&mut g, Seat::First).board = vec![statue];
    step(&mut g, &db, Action::EndTurn);
    step(&mut g, &db, Action::EndTurn);
    let me = g.player(Seat::First);
    assert!(
        board_unit(&g, Seat::First, WINGED_STATUE).is_none(),
        "the statue broke at countdown 0"
    );
    assert_eq!(me.tally.destroyed_amulets, vec![CardId::new(WINGED_STATUE)]);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert!(
        board_unit(&g, Seat::First, WINGED_STATUE).is_some(),
        "Kandima summons the statue destroyed by its countdown"
    );
}

// 《文面:10731310》
// 土の印の消費1回につき、手札の能力が1回働く [rule:earth-rite.ally-spent] [rule:in-hand.sigil-spent]。
// 不発は数えない。
// 1つの能力で2回消費すれば2回（コストが-2）。
#[test]
fn the_hand_reaction_counts_each_spent_sigil() {
    let db = common::card_db();

    // 1回消費: 4 → 3。
    let mut g = setup(&db, &Setup::main(vec![SLAVE_CALL, DINKY], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];
    step(&mut g, &db, Action::Play { hand: 1 }); // (card:10731110)
    assert_eq!(
        hand_card(&g, SLAVE_CALL).cost(db.get(CardId::new(SLAVE_CALL))),
        3
    );

    // 2回消費（(card:10533110) のゴーレム2枚）: 4 → 2。
    let mut g = setup(&db, &Setup::main(vec![SLAVE_CALL, GOVERNOR], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 2)];
    step(&mut g, &db, Action::Play { hand: 1 }); // (card:10533110)
    assert_eq!(
        hand_card(&g, SLAVE_CALL).cost(db.get(CardId::new(SLAVE_CALL))),
        2
    );

    // 消費しない: 4のまま。
    let mut g = setup(&db, &Setup::main(vec![SLAVE_CALL, DINKY], 10));
    step(&mut g, &db, Action::Play { hand: 1 });
    assert_eq!(
        hand_card(&g, SLAVE_CALL).cost(db.get(CardId::new(SLAVE_CALL))),
        4
    );
}

// 手札の「【土の秘術】したとき」の能力は、実際に消費した時点で処理待ちに積み、今の能力の後に手札の左から働く [rule:in-hand.sigil-spent]。
#[test]
fn hand_reactions_wait_for_the_current_ability_and_run_left_to_right() {
    const GLUTTONY_SPELL: u32 = 10733310;
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::main(vec![SLAVE_CALL, GLUTTONY_SPELL, DINKY], 10),
    );
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 1)];
    let moments = g
        .step_recording(&db, Action::Play { hand: 2 })
        .expect("play Dinky");
    let trace = common::event_trace(&moments);
    let evolved = trace
        .iter()
        .position(|event| event == &format!("evolved {DINKY} super=false"))
        .expect("Dinky's fanfare evolves it");
    let fired: Vec<u32> = moments
        .iter()
        .filter_map(|m| match m.event {
            cardsim_core::ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![SLAVE_CALL, GLUTTONY_SPELL],
        "the hand cards fire from the left"
    );
    let first_fired = trace
        .iter()
        .position(|event| event.starts_with("fired "))
        .expect("the hand reactions fire");
    assert!(
        evolved < first_fired,
        "the hand reactions wait for Dinky's fanfare"
    );
    assert_eq!(
        hand_card(&g, SLAVE_CALL).cost(db.get(CardId::new(SLAVE_CALL))),
        3
    );
    assert_eq!(
        hand_card(&g, GLUTTONY_SPELL).cost(db.get(CardId::new(GLUTTONY_SPELL))),
        3
    );
}

// 場が埋まっていても+1できる（(card:90031210) を出さないから） [rule:earth-sigil.add] 《カードQ&A:10131120》。
#[test]
fn adding_sigils_works_with_a_full_board_when_one_exists() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![NOVA], 10));
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![
        earth_sigil_amulet(9001, 1),
        unit(9101, QUICKBLADER, 1, 1, Keywords::NONE, 1),
        unit(9102, QUICKBLADER, 1, 1, Keywords::NONE, 1),
        unit(9103, QUICKBLADER, 1, 1, Keywords::NONE, 1),
        unit(9104, QUICKBLADER, 1, 1, Keywords::NONE, 1),
    ];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(7001, QUICKBLADER, 1, 2, Keywords::NONE, 1)];

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));

    assert_eq!(board_unit(&g, Seat::First, CAULDRON).unwrap().sigils, 2);
    assert!(board_unit(&g, Seat::First, SIGIL_SHARD).is_none());
    assert_eq!(g.player(Seat::First).board.len(), 5);
}

// 《文面:10133110》
// 【ファンファーレ】は土の印の数だけダメージを与える（`Value::AllySigils(SigilKind::EarthSigil)`）。
// 証拠は数えない [rule:sigil.enter]。
#[test]
fn x_reads_the_number_of_sigils() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![NONO], 10));
    let mut clue = common::make_unit_with_tribes(
        9002,
        11003210,
        CardKind::Amulet,
        0,
        0,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::CLUE,
    );
    clue.sigils = 1;
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 3), clue];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(7001, QUICKBLADER, 1, 10, Keywords::NONE, 1)];

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));

    assert_eq!(
        g.player(Seat::Second).board[0].life,
        7,
        "10 - 3: the clue does not count as an earth sigil"
    );
}

// 重複のない異なる2つが選ばれる [rule:random.two-options]。
// 3つの効果は互いに影響しないので、選ばれた2つだけが起きることを確かめる。
#[test]
fn kitty_trick_plays_two_of_three() {
    let db = common::card_db();
    let mut seen: BTreeSet<(bool, bool, bool)> = BTreeSet::new();
    for seed in 0..20u64 {
        let mut g = setup(
            &db,
            &Setup {
                seed,
                ..Setup::main(vec![KITTY], 10)
            },
        );
        {
            let me = common::player_mut(&mut g, Seat::First);
            me.board = vec![earth_sigil_amulet(9001, 2)];
            me.life = 15;
        }
        step(&mut g, &db, Action::Play { hand: 0 });

        let me = g.player(Seat::First);
        let golem = me.board.iter().any(|u| u.card == CardId::new(CLAY_GOLEM));
        let healed = me.life == 17;
        let sigils: u8 = me
            .board
            .iter()
            .filter(|u| u.card == CardId::new(SIGIL_SHARD))
            .map(|u| u.sigils)
            .sum();
        let three = sigils == 3;
        assert_eq!(
            [golem, healed, three].iter().filter(|&&b| b).count(),
            2,
            "seed {seed}: exactly two distinct effects work"
        );
        assert!(
            !me.board
                .iter()
                .any(|u| u.card == CardId::new(CAULDRON) && u.sigils > 0),
            "seed {seed}: it spends two sigils"
        );
        seen.insert((golem, healed, three));
    }
    assert_eq!(seen.len(), 3, "every combination happens (random)");
}

// 選んだ2つはどれも見える [rule:visible.random-option]。
#[test]
fn kitty_trick_reveals_the_chosen_options_to_the_opponent() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![KITTY], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 2)];
    let start = g.trace().expect("the test game is sealed").len();
    step(&mut g, &db, Action::Play { hand: 0 });
    common::assert_options_revealed_to_both(&g, start);
}

// 印が指定値以上あるときだけ働く 《用語集:土の秘術》。足りなければ何もしない。
#[test]
fn kitty_trick_needs_two_sigils() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![KITTY], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![earth_sigil_amulet(9001, 1)];
        me.life = 15;
    }
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].sigils, 1, "it does not spend a sigil");
    assert_eq!(me.life, 15, "it does not heal");
}

// 消滅は破壊ではない [rule:earth-sigil.banish]。土の印の守りは「能力で破壊されない」「相手の能力で選べない」だけなので、全体の消滅は効く。
#[test]
fn a_banish_all_amulets_removes_the_sigil_amulet() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![ABOMINATION], 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(9001, 2)];

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Mode(1)));

    let me = g.player(Seat::First);
    assert!(board_unit(&g, Seat::First, CAULDRON).is_none());
    assert_eq!(me.banished, vec![CardId::new(CAULDRON)]);
    assert_eq!(me.cemetery, 0, "banish does not put it in the cemetery");
    assert!(me.tally.destroyed_amulets.is_empty());
    assert!(
        me.board.iter().all(|u| u.card == CardId::new(ABOMINATION)),
        "only the abomination remains"
    );
}

// 《文面:11133110》
#[test]
fn starry_princess_melvie_spends_two_sigils_and_leaves_one_behind() {
    let db = common::card_db();
    for (sigils, drawn, life, left) in [(1, 0, 10, Some(1)), (2, 2, 12, None)] {
        let mut g = setup(&db, &Setup::evolve(Vec::new(), 10, 10));
        common::player_mut(&mut g, Seat::First).life = 10;
        common::player_mut(&mut g, Seat::First).board = vec![
            unit_from_db(&db, 700, 11133110),
            earth_sigil_amulet(701, sigils),
        ];
        step(&mut g, &db, Action::SuperEvolve { unit: 0 });
        let me = g.player(Seat::First);
        assert_eq!((me.hand.len(), me.life), (drawn, life), "{sigils} sigils");
        let amulet = me.board.iter().find(|u| u.kind == CardKind::Amulet);
        assert_eq!(amulet.map(|u| u.sigils), left, "{sigils} sigils");
    }

    let mut g = setup(&db, &Setup::main(Vec::new(), 10));
    common::player_mut(&mut g, Seat::First).board = vec![unit_from_db(&db, 700, 11133110)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(950, QUICKBLADER, 5, 5, Keywords::NONE, 0)];
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    );
    let board = &g.player(Seat::First).board;
    assert_eq!(board.len(), 1);
    assert_eq!((board[0].kind, board[0].sigils), (CardKind::Amulet, 1));
}

/// 場に土の印があれば、(card:10131120) が最後の空きを埋めても土の印を1増やせる 《カードQ&A:10131120#3》。
#[test]
fn apprentice_astrologer_adds_a_sigil_from_the_last_empty_slot() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![10131120, WISDOM], 10));
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![
        earth_sigil_amulet(9001, 1),
        unit(9101, QUICKBLADER, 1, 1, Keywords::NONE, 1),
        unit(9102, QUICKBLADER, 1, 1, Keywords::NONE, 1),
        unit(9103, QUICKBLADER, 1, 1, Keywords::NONE, 1),
    ];
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Hand(0)));
    assert_eq!(g.player(Seat::First).board.len(), 5);
    assert_eq!(board_unit(&g, Seat::First, CAULDRON).unwrap().sigils, 2);
}
