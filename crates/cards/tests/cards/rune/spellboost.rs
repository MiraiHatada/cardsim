//! 【スペルブースト】：スペルをプレイしたときの回数と、【スペルブースト時】の働き。

use super::*;
use crate::common;
use cardsim_core::CardKind;
use cardsim_core::Target;

// 《文面:10032120》
// スペルをプレイすると手札が1回ブーストされる [rule:spellboost.each-spell]。
#[test]
fn playing_a_spell_boosts_every_hand_card() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![WISDOM, BLAZE, FEELING], 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(hand_card(&g, BLAZE).state().spellboosts, 1);
    assert_eq!(hand_card(&g, FEELING).state().spellboosts, 1);
}

// そのスペルの効果で引いたカードは、そのプレイのスペルブーストを受けない [rule:spellboost.new-cards-not-boosted]。
// (card:10833310) で引いた(card:10131320) はX＝2のまま。
#[test]
fn a_card_drawn_by_the_spell_is_not_boosted() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![DROWSY], 10));
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER, STORM_BLAST]);

    step(&mut g, &db, Action::Play { hand: 0 }); // (card:10833310)：2枚引く
    assert_eq!(
        hand_card(&g, STORM_BLAST).state().spellboosts,
        0,
        "drawn after the snapshot of the hand"
    );

    // X = 2 + 回数 = 2。体力3のフォロワーが1になる。
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(7001, QUICKBLADER, 1, 3, Keywords::NONE, 1)];
    let storm = hand_index(&g, STORM_BLAST);
    step(&mut g, &db, Action::Play { hand: storm });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));
    assert_eq!(g.player(Seat::Second).board[0].life, 1, "X is 2");
}

// (card:10032120) はブーストごとにコスト-1 [rule:spellboost.each-spell]。
// 内部ではマイナスも持ち、表示と支払いは0で止まる [rule:cost.negative]。
// 4回で10 - 4 = 6。
#[test]
fn blaze_destroyer_costs_less_with_each_boost() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::main(vec![WISDOM, WISDOM, WISDOM, WISDOM, BLAZE], 10),
    );
    for _ in 0..4 {
        step(&mut g, &db, Action::Play { hand: 0 }); // (card:10031310)（手札に加わるカードは末尾に増える）
    }
    let blaze = hand_card(&g, BLAZE);
    assert_eq!(blaze.state().spellboosts, 4);
    assert_eq!(blaze.cost(db.get(blaze.card())), 6);
}

// スペルの能力でデッキに戻したカードでも【スペルブースト時】が働く [rule:resolve.queue-order]。
// デッキでコストが下がる 《FAQ:iolzdsq7zps》。
#[test]
fn a_card_returned_to_the_deck_is_still_boosted() {
    let db = common::card_db();
    let g = return_blaze_to_deck(&db);
    // 空のデッキに2枚戻して2枚引くので、(card:10032120) は必ず手札に戻る [rule:hand-to-deck.redraw-same]。
    let blaze = hand_card(&g, BLAZE);
    assert_eq!(
        blaze.state().spellboosts,
        5,
        "4 + the boost of playing the spell"
    );
    assert_eq!(blaze.cost(db.get(blaze.card())), 5, "10 - 5, in the deck");
}

// 引き直せばその続きから数える [rule:resolve.queue-order] 《カードQ&A:10134310》。
// (card:10032120) のコストが6 → 0になる例がある。
#[test]
fn the_count_continues_after_being_drawn_again() {
    let db = common::card_db();
    let mut g = return_blaze_to_deck(&db);
    // デッキ切れを避けるため、デッキに1枚足す。
    let card = common::deck_card(&mut g, QUICKBLADER);
    common::player_mut(&mut g, Seat::First).deck.push(card);

    let wisdom = hand_index(&g, WISDOM);
    step(&mut g, &db, Action::Play { hand: wisdom });
    let blaze = hand_card(&g, BLAZE);
    assert_eq!(blaze.state().spellboosts, 6);
    assert_eq!(blaze.cost(db.get(blaze.card())), 4, "10 - 6");
}

// 手札の段階で加算され、そのまま場に出る [rule:spellboost.stats-in-hand]。
// (card:10434110) は0/1 → 1/2になる。
#[test]
fn an_in_hand_buff_of_a_follower_enters_with_it() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![WAMDUZ, WISDOM], 10));
    step(&mut g, &db, Action::Play { hand: 1 }); // (card:10031310)
    let wamduz = hand_card(&g, WAMDUZ);
    assert_eq!((wamduz.state().atk_mod, wamduz.state().life_mod), (1, 1));
    assert_eq!(
        (
            wamduz.state().atk_mod + db.get(wamduz.card()).atk,
            wamduz.state().life_mod + db.get(wamduz.card()).life
        ),
        (1, 2)
    );

    step(&mut g, &db, Action::Play { hand: 0 }); // (card:10434110)
    let unit = &g.player(Seat::First).board[0];
    assert_eq!((unit.atk, unit.life), (1, 2), "the hand stats come along");
}

// 回数はプレイした時点で増えるが、【スペルブースト時】は処理待ちに入り、スペルの能力の後に働く [rule:resolve.queue-order]。
// 《FAQ:iolzdsq7zps》の手順2「この時点ではコストは6のまま」。
#[test]
fn the_boost_abilities_resolve_after_the_spell() {
    let db = order_db();
    let mut g = setup(
        &db,
        &Setup {
            seed: 7,
            ..Setup::new(vec![READ_HAND_COSTS, TEN_COST_BOOSTED, TEN_COST_PLAIN], 10)
        },
    );

    step(&mut g, &db, Action::Play { hand: 0 });
    // 能力の中では2枚とも10コストなので5ダメージ。
    assert_eq!(
        g.player(Seat::Second).life,
        15,
        "the cost change is still queued during the spell"
    );
    // 能力の後、キューの【スペルブースト時】でコストが1下がる。
    let boosted = hand_card(&g, TEN_COST_BOOSTED);
    assert_eq!(boosted.state().spellboosts, 1);
    assert_eq!(boosted.cost(db.get(boosted.card())), 9);
    let plain = hand_card(&g, TEN_COST_PLAIN);
    assert_eq!(plain.cost(db.get(plain.card())), 10);
}

// 捨てられたカードは手札にもデッキにもないので、処理待ちの【スペルブースト時】の能力は働かない [rule:in-hand.held-at-resolve]。
// 手札に無くても働くのはデッキにあるときだけ。
#[test]
fn a_card_discarded_by_the_spell_does_not_fire() {
    let mut db = common::card_db();
    db.insert(CardDef {
        id: CardId::new(DISCARD_OBSERVER),
        name: "spellboost observer".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Trigger::spellboosted(),
            Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
        )],
        ..Default::default()
    });
    let mut g = setup(
        &db,
        &Setup::main(vec![CHANGE, DISCARD_OBSERVER, QUICKBLADER], 10),
    );
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(7001, QUICKBLADER, 1, 3, Keywords::NONE, 1)];

    step(&mut g, &db, Action::Play { hand: 0 }); // (card:10642310)：手札1枚を捨て、相手のフォロワー1枚を破壊
    step(&mut g, &db, Action::Choose(Pick::Hand(0))); // スペルブーストしたカードを捨てる
    let moments = g
        .step_recording(&db, Action::Choose(Pick::Enemy(0)))
        .expect("choose the enemy follower");
    assert!(
        moments.iter().any(|moment| matches!(
            moment.event,
            cardsim_core::ViewEvent::Discarded { seat: Seat::First, card }
                if card.truth == CardId::new(DISCARD_OBSERVER)
        )),
        "the discarded card is the observer"
    );
    assert_eq!(
        g.player(Seat::First).cards_sent_to_cemetery,
        2,
        "the spell and the discarded card"
    );
    assert_eq!(
        g.player(Seat::Second).life,
        20,
        "the queued spellboost does nothing once the card is gone"
    );
}

// 選んだ手札1枚をn回スペルブーストする [rule:spellboost.trigger]。
#[test]
fn key_spirit_boosts_only_the_chosen_card() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![KEY, BLAZE, FEELING, WAMDUZ], 10));
    step(&mut g, &db, Action::Play { hand: 0 }); // (card:10931120)（相手の場は空なので選ぶ対象はない）
    step(&mut g, &db, Action::Evolve { unit: 0 });
    step(&mut g, &db, Action::Choose(Pick::Hand(0))); // (card:10032120)

    assert_eq!(hand_card(&g, BLAZE).state().spellboosts, 4);
    assert_eq!(hand_card(&g, FEELING).state().spellboosts, 0);
    assert_eq!(hand_card(&g, WAMDUZ).state().spellboosts, 0);
    assert_eq!(hand_card(&g, BLAZE).cost(db.get(CardId::new(BLAZE))), 6);
}

// 《文面:10131310》
// 【スペルブースト時】のカードを選ぶスペルは、候補が無ければプレイできない [rule:choose.not-enough] 《FAQ:gjm681sj1yd》《カードQ&A:10131310》。
// プレイすると、そのカードは「1回スペルブーストする」の1回と、スペルをプレイしたことによる1回で、合計2回ブーストされる。
#[test]
fn miracle_of_the_rainbow_needs_a_candidate() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![MIRACLE], 10));
    assert!(
        !g.legal_actions(&db).contains(&Action::Play { hand: 0 }),
        "no spellboost card in the hand"
    );

    common::player_mut(&mut g, Seat::First)
        .hand
        .push(common::make_hand_card(600, BLAZE));
    assert!(g.legal_actions(&db).contains(&Action::Play { hand: 0 }));

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Hand(0)));
    let blaze = hand_card(&g, BLAZE);
    assert_eq!(
        blaze.state().spellboosts,
        2,
        "1 from the spell's own effect and 1 from playing a spell"
    );
    assert_eq!(blaze.cost(db.get(blaze.card())), 8);
}

// (card:10131310) で相手が選んだ手札のカードは、観測者に見えない [rule:spellboost.chosen-hidden]。
// 選んだ個体だけが違う2つの盤面で、先攻の知識は等しい。
#[test]
fn the_card_chosen_by_the_opponent_with_miracle_of_the_rainbow_is_not_known() {
    use cardsim_belief::PlayerKnowledge;

    let db = common::card_db();
    let after_choosing = |picked: usize| {
        let mut g = common::build_game(
            &db,
            [common::deck(QUICKBLADER, 40), common::deck(QUICKBLADER, 40)],
            7,
        );
        // 後攻の手札を宣言し直して封をする。
        g.detach_with_seed(7);
        let op = common::player_mut(&mut g, Seat::Second);
        op.hand = [MIRACLE, BLAZE, FEELING]
            .iter()
            .enumerate()
            .map(|(i, &card)| common::make_hand_card(900 + i as u32, card))
            .collect();
        op.max_pp = 9;
        g.seal_setup(&db).expect("the setup seals");
        step(&mut g, &db, Action::EndTurn);
        let miracle = g
            .player(Seat::Second)
            .hand
            .iter()
            .position(|h| h.card() == CardId::new(MIRACLE))
            .expect("the spell is in the hand");
        step(&mut g, &db, Action::Play { hand: miracle });
        step(&mut g, &db, Action::Choose(Pick::Hand(picked)));
        step(&mut g, &db, Action::EndTurn);
        g
    };
    let (a, b) = (after_choosing(0), after_choosing(1));
    assert_ne!(
        a.player(Seat::Second).hand,
        b.player(Seat::Second).hand,
        "the chosen card differs in the hand"
    );
    assert_eq!(
        PlayerKnowledge::observe(&a, Seat::First).expect("knowledge"),
        PlayerKnowledge::observe(&b, Seat::First).expect("knowledge"),
        "the observer cannot tell which card was chosen"
    );
}
// 《文面:10431120》
// ターン終了時に攻撃力の回数だけブーストする [rule:spellboost.x-attack-at-resolve]。
#[test]
fn homeroom_teacher_boosts_by_its_attack_at_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![BLAZE], 10));
    g.players[Seat::First.index()].board = vec![unit(7100, HOMEROOM, 2, 1, Keywords::NONE, 1)];

    step(&mut g, &db, Action::EndTurn);
    let blaze = hand_card(&g, BLAZE);
    assert_eq!(blaze.state().spellboosts, 2, "X = the attack (2)");
    assert_eq!(blaze.cost(db.get(blaze.card())), 8);
}

// Xは働く時点の攻撃力を読む [rule:spellboost.x-attack-at-resolve]。
// 古い(card:10222110) が先に+1/+1するので、攻撃力3で3回ブーストする。
#[test]
fn homeroom_teacher_reads_the_attack_raised_earlier_at_turn_end() {
    const GERT: u32 = 10222110;
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![BLAZE], 10));
    let mut evolved = unit(7102, QUICKBLADER, 1, 3, Keywords::NONE, 1);
    evolved.evolution = cardsim_core::Evolution::SuperEvolved;
    g.players[Seat::First.index()].board = vec![
        unit(7101, GERT, 3, 3, Keywords::NONE, 1),
        evolved,
        unit(7100, HOMEROOM, 2, 1, Keywords::NONE, 1),
    ];

    step(&mut g, &db, Action::EndTurn);
    let me = g.player(Seat::First);
    assert_eq!(
        me.board[2].atk, 3,
        "raised by one before its own ability works"
    );
    let blaze = hand_card(&g, BLAZE);
    assert_eq!(
        blaze.state().spellboosts,
        3,
        "X = the attack at resolution (3)"
    );
}

// (card:10833310)・(card:10834110) のXは0から始まる。
// 【スペルブースト時】の能力が働くたびにXが1増える [rule:spellboost.x-raised]。
#[test]
fn x_conditions_read_the_raised_x() {
    let db = common::card_db();
    // (card:10834110)：Xが10で(card:90034340)、20で(card:90034350)。
    let mut g = setup(&db, &Setup::main(vec![TETRA], 10));
    set_boosted(hand_card_mut(&mut g, TETRA), 10);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert!(hand_has(&g, 90034340), "sonic four at X = 10");
    assert!(!hand_has(&g, 90034350));

    let mut g = setup(&db, &Setup::main(vec![TETRA], 10));
    set_boosted(hand_card_mut(&mut g, TETRA), 20);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert!(hand_has(&g, 90034340));
    assert!(hand_has(&g, 90034350), "great return at X = 20");

    // (card:10833310)：Xが5以上でリーダーを2回復し、PPを2回復。
    let mut g = setup(&db, &Setup::main(vec![DROWSY], 10));
    set_boosted(hand_card_mut(&mut g, DROWSY), 5);
    let me = common::player_mut(&mut g, Seat::First);
    me.pp = 3;
    me.life = 15;
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).life, 17);
    assert_eq!(g.player(Seat::First).pp, 2, "3 - 3 paid, then +2");
}

// コストを変更してもXは変わらない [rule:spellboost.x-independent] 《カードQ&A:10134310》。
#[test]
fn x_does_not_follow_the_cost() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![STORM_BLAST], 10));
    let storm = hand_card_mut(&mut g, STORM_BLAST);
    storm.state_mut().cost = cardsim_core::Timed::settled(-1); // コスト0でもXは2
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(7001, QUICKBLADER, 1, 3, Keywords::NONE, 1)];

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        1,
        "X = 2, not the cost"
    );
}

// 場から手札に戻ったカードは新しいカードになる（かかっている効果は元に戻る） [rule:bounce.new-card]。
#[test]
fn a_card_returned_from_the_board_starts_at_zero() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![WAMDUZ, WISDOM, INSECT], 10));
    step(&mut g, &db, Action::Play { hand: 1 }); // (card:10031310)：(card:10434110) を+1/+1
    step(&mut g, &db, Action::Play { hand: 0 }); // (card:10434110) 1/2
    step(&mut g, &db, Action::Play { hand: 0 }); // (card:10012310)：自分の場のカードを手札に戻す
    step(&mut g, &db, Action::Choose(Pick::Ally(0)));

    let back = hand_card(&g, WAMDUZ);
    assert_eq!(back.state().spellboosts, 0);
    assert_eq!(
        (back.state().atk_mod, back.state().life_mod),
        (0, 0),
        "a new card"
    );
}

// コピーは手札で受けている変更を引き継ぐ [rule:copy.inherits] [rule:copy.hand-left]。
#[test]
fn a_copy_keeps_the_spellboost_count() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::main(
            vec![GODDESS, BLAZE, QUICKBLADER, QUICKBLADER, QUICKBLADER],
            10,
        ),
    );
    hand_card_mut(&mut g, BLAZE).state_mut().spellboosts = 3;

    step(&mut g, &db, Action::Play { hand: 0 }); // (card:10502110)
    step(&mut g, &db, Action::Evolve { unit: 0 });
    step(&mut g, &db, Action::Choose(Pick::Hand(1))); // 捨てる3枚（(card:10021110)）
    step(&mut g, &db, Action::Choose(Pick::Hand(2)));
    step(&mut g, &db, Action::Choose(Pick::Hand(3)));

    let blazes: Vec<&ReserveCard> = g
        .player(Seat::First)
        .hand
        .iter()
        .filter(|h| h.card() == CardId::new(BLAZE))
        .collect();
    assert_eq!(blazes.len(), 2, "the original and its copy");
    assert_eq!(blazes[0].state().spellboosts, 3);
    assert_eq!(blazes[1].state().spellboosts, 3);
    assert_ne!(blazes[0].id, blazes[1].id);
}
/// 《文面:10131110》
/// 手札でブーストされて2/2になり、ファンファーレは攻撃力の2ダメージを与える。
#[test]
fn runeblade_conductor_boosts_itself_and_hits_for_its_attack() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::evolve(vec![RUNEBLADE_CONDUCTOR, WISDOM], 6, 10),
    );
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 3, 3, Keywords::NONE, 0)];
    step(&mut g, &db, Action::Play { hand: 1 }); // (card:10031310)
    let h = hand_card(&g, RUNEBLADE_CONDUCTOR);
    assert_eq!(
        (h.state().atk_mod, h.state().life_mod),
        (1, 1),
        "boosted once"
    );
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));
    let me = g.player(Seat::First);
    assert_eq!((me.board[0].atk, me.board[0].life), (2, 2), "enters as 2/2");
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        1,
        "X = attack, so 2 damage"
    );
}

/// 《文面:10131140》
/// 2枚引き、進化で手札が2回ブーストされる。
#[test]
fn dreamy_penguin_wizard_draws_and_boosts_the_hand_on_evolve() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::evolve(vec![DREAMY_PENGUIN_WIZARD, STORM_BLAST], 4, 10),
    );
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(
        g.player(Seat::First).hand.len(),
        3,
        "three cards after drawing two"
    );
    step(&mut g, &db, Action::Evolve { unit: 0 });
    assert_eq!(spellboosts(&g, STORM_BLAST), 2, "the hand is boosted twice");
}

/// 《文面:10132110》
/// ファンファーレで1回、進化でもう1回ブーストし、3ダメージを与える。
#[test]
fn teacher_mira_boosts_twice_and_damages_on_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![TEACHER_MIRA, STORM_BLAST], 2, 10));
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 4, 4, Keywords::NONE, 0)];
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(spellboosts(&g, STORM_BLAST), 1, "the fanfare boosts once");
    step(&mut g, &db, Action::Evolve { unit: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));
    assert_eq!(
        spellboosts(&g, STORM_BLAST),
        2,
        "the evolve boosts once more"
    );
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        1,
        "3 damage to the chosen enemy"
    );
}

/// 《文面:10132130》
/// この盤面では【スペルブースト時】の能力が2回働いてXが2になっている。進化で手札が2回ブーストされる。
#[test]
fn manaria_apprentice_william_deals_x_and_boosts_on_evolve() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::evolve(vec![MANARIA_APPRENTICE_WILLIAM, STORM_BLAST], 6, 10),
    );
    set_boosted(&mut common::player_mut(&mut g, Seat::First).hand[0], 2);
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 4, 4, Keywords::NONE, 0),
        unit(701, QUICKBLADER, 4, 4, Keywords::NONE, 0),
    ];
    step(&mut g, &db, Action::Play { hand: 0 });
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board[0].life, 2, "X = 2 damage");
    assert_eq!(opp.board[1].life, 2);
    step(&mut g, &db, Action::Evolve { unit: 0 });
    assert_eq!(spellboosts(&g, STORM_BLAST), 2, "the hand is boosted twice");
}

/// 《文面:10134120》
/// (card:90034130) が出て手札が3回ブーストされ、進化で3ダメージ。
#[test]
fn ann_and_grea_summon_and_boost_the_hand() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![ANN_AND_GREA, STORM_BLAST], 5, 10));
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 4, 4, Keywords::NONE, 0)];
    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    assert_eq!(
        me.board[1].card,
        CardId::new(ANN_GREAT_SPIRIT),
        "summons the great spirit"
    );
    assert_eq!(
        spellboosts(&g, STORM_BLAST),
        3,
        "the hand is boosted three times"
    );
    step(&mut g, &db, Action::Evolve { unit: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));
    assert_eq!(g.player(Seat::Second).board[0].life, 1, "3 damage");
}

/// 《文面:10232310》
/// X＝5を古い順に割りふる [rule:damage.distribute]（2/2は2で死に、残り3が2/10に入る）。
#[test]
fn chaos_flame_splits_the_spellboost_damage() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![CHAOS_FLAME], 3, 10));
    set_boosted(&mut common::player_mut(&mut g, Seat::First).hand[0], 5);
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 2, 2, Keywords::NONE, 0),
        unit(701, QUICKBLADER, 2, 10, Keywords::NONE, 0),
    ];
    step(&mut g, &db, Action::Play { hand: 0 });
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "the 2/2 dies from 2 damage");
    assert_eq!(opp.board[0].life, 7, "3 damage remain");
}

/// 《文面:90032110》
/// 攻撃で手札が1回ブーストされる。
#[test]
fn onion_corps_boosts_the_hand_when_it_attacks() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![STORM_BLAST], 0, 10));
    common::player_mut(&mut g, Seat::First).board = vec![unit_from_db(&db, 600, ONION_CORPS)];
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Leader,
        },
    );
    assert_eq!(
        spellboosts(&g, STORM_BLAST),
        1,
        "the attack trigger boosts once"
    );
}

// 《文面:11131110》
#[test]
fn spirit_charmer_brings_snowmen_by_its_spellboosts_and_boosts_on_death() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::main(vec![WISDOM, WISDOM, 11131110, 11131310], 10),
    );
    for _ in 0..2 {
        let hand = hand_index(&g, WISDOM);
        step(&mut g, &db, Action::Play { hand });
    }
    let hand = hand_index(&g, 11131110);
    step(&mut g, &db, Action::Play { hand });
    let board: Vec<u32> = g
        .player(Seat::First)
        .board
        .iter()
        .map(|u| u.card.raw())
        .collect();
    assert_eq!(board, [11131110, 90001120, 90001120]);

    assert_eq!(spellboosts(&g, 11131310), 2);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(950, QUICKBLADER, 5, 5, Keywords::STORM, 0)];
    step(&mut g, &db, Action::EndTurn);
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    );
    assert!(board_unit(&g, Seat::First, 11131110).is_none());
    assert_eq!(spellboosts(&g, 11131310), 3);
}

// 《文面:11131120》
#[test]
fn snow_statue_witch_boosts_by_the_snowmen_at_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![11131120, 11131310], 4, 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Evolve { unit: 0 });
    let board: Vec<u32> = g
        .player(Seat::First)
        .board
        .iter()
        .map(|u| u.card.raw())
        .collect();
    assert_eq!(board, [11131120, 90001120, 90001120, 90001130]);
    assert_eq!(spellboosts(&g, 11131310), 0);
    step(&mut g, &db, Action::EndTurn);
    assert_eq!(spellboosts(&g, 11131310), 3);
}

// 《文面:11131310》
#[test]
fn mirage_strike_gets_cheaper_and_destroys() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![WISDOM, WISDOM, 11131310], 10));
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(950, QUICKBLADER, 9, 9, Keywords::NONE, 0)];
    for _ in 0..2 {
        let hand = hand_index(&g, WISDOM);
        step(&mut g, &db, Action::Play { hand });
    }
    assert_eq!(hand_cost(&db, &g, 11131310), 5);
    let hand = hand_index(&g, 11131310);
    step(&mut g, &db, Action::Play { hand });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));
    assert!(g.player(Seat::Second).board.is_empty());
}

// 《文面:11132120》
// 直前に引いたカードもスペルブーストされる。
#[test]
fn frozen_sky_owl_draws_then_boosts_on_fanfare_and_evolve() {
    let db = common::card_db();
    let spec = Setup {
        deck: 11131310,
        ..Setup::evolve(vec![11132120], 2, 10)
    };
    let mut g = setup(&db, &spec);
    let boosts = |g: &Game| -> Vec<u8> {
        g.player(Seat::First)
            .hand
            .iter()
            .map(|h| h.state().spellboosts)
            .collect()
    };
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(boosts(&g), [1]);
    step(&mut g, &db, Action::Evolve { unit: 0 });
    assert_eq!(boosts(&g), [2, 1]);
}

// 《文面:11133310》
#[test]
fn cotton_snow_guidance_turns_wild_at_five_spellboosts() {
    let db = common::card_db();
    for (boosts, summoned) in [(4, 90001130), (5, 90001140)] {
        let mut g = setup(&db, &Setup::main(vec![11133310], 2));
        set_boosted(hand_card_mut(&mut g, 11133310), boosts);
        step(&mut g, &db, Action::Play { hand: 0 });
        let board: Vec<u32> = g
            .player(Seat::First)
            .board
            .iter()
            .map(|u| u.card.raw())
            .collect();
        assert_eq!(board, [summoned], "{boosts} boosts");
    }
}

// 《文面:11134120》
#[test]
fn polar_night_dorothy_exchanges_her_hand_for_six_boosted_cards() {
    let db = common::card_db();
    let spec = Setup {
        deck: 11131310,
        ..Setup::main(vec![11134120, WISDOM], 10)
    };
    let mut g = setup(&db, &spec);
    assert_eq!(hand_cost(&db, &g, 11134120), 12);
    hand_card_mut(&mut g, 11134120).state_mut().cost = cardsim_core::Timed::settled(-2);
    let deck_len = g.player(Seat::First).deck.len();
    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 6);
    assert_eq!(me.deck.len(), deck_len + 1 - 6);
    for h in &me.hand {
        if h.card() == CardId::new(11131310) {
            assert_eq!(h.state().spellboosts, 6);
            assert_eq!(h.cost(db.get(h.card())), 1);
        }
    }
    assert!(me.hand.iter().any(|h| h.card() == CardId::new(11131310)));
}

/// 手札でスペルをプレイするたびに、【スペルブースト時】でコストが1下がる。
/// (card:11132310) は3、(card:11134120) は12から始まる。
#[test]
fn marine_walk_and_dorothy_get_cheaper_with_each_spellboost() {
    let db = common::card_db();
    for (card, cost) in [(11132310, 3), (11134120, 12)] {
        let mut g = setup(&db, &Setup::main(vec![card, WISDOM, WISDOM], 10));
        assert_eq!(hand_cost(&db, &g, card), cost);
        for boosts in 1..=2 {
            step(&mut g, &db, Action::Play { hand: 1 });
            assert_eq!(hand_cost(&db, &g, card), cost - boosts, "{boosts} spells");
        }
    }
}

/// `card` を引いた直後の盤面。
fn game_when_drawn(moments: &[cardsim_core::Moment], card: u32) -> &Game {
    moments
        .iter()
        .find(|m| {
            matches!(m.event, cardsim_core::ViewEvent::Drawn { card: drawn, .. }
                if drawn.truth == CardId::new(card))
        })
        .map(|m| &m.game)
        .expect("the card is drawn")
}

/// (card:10134310) でデッキに戻して引き直したカードは、スペルブーストの回数を引き継ぐ。
/// さらにプレイで1回、能力で5回スペルブーストする 《カードQ&A:10134310#1》。
/// コスト6の(card:10032120) は0になる。
#[test]
fn overdimension_keeps_the_cost_progress_of_the_returned_blaze() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![OVER_DIMENSION, BLAZE], 18));
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 4]);
    let blaze = hand_card_mut(&mut g, BLAZE);
    blaze.state_mut().spellboosts = 4;
    blaze.state_mut().cost = cardsim_core::Timed::settled(-4);
    let moments = g.step_recording(&db, Action::Play { hand: 0 }).unwrap();
    let redrawn = game_when_drawn(&moments, BLAZE);
    assert_eq!(hand_cost(&db, redrawn, BLAZE), 6, "when redrawn");
    assert_eq!(spellboosts(&g, BLAZE), 10);
    assert_eq!(hand_cost(&db, &g, BLAZE), 0);
}

/// (card:10131320) のXは2から始まる。
/// Xが4のときにデッキに戻すと、引き直した時点では4のままで、その後に能力が6回働いて10になる 《カードQ&A:10134310#2》。
#[test]
fn overdimension_keeps_the_x_of_the_returned_storm_blast() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![OVER_DIMENSION, STORM_BLAST], 18));
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 4]);
    set_boosted(hand_card_mut(&mut g, STORM_BLAST), 2); // X = 2 + 2 = 4
    let moments = g.step_recording(&db, Action::Play { hand: 0 }).unwrap();
    let redrawn = game_when_drawn(&moments, STORM_BLAST);
    assert_eq!(
        hand_card(redrawn, STORM_BLAST).state().x_raised,
        2,
        "X is still 4 when redrawn"
    );
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(7001, QUICKBLADER, 1, 20, Keywords::NONE, 1)];
    let storm = hand_index(&g, STORM_BLAST);
    step(&mut g, &db, Action::Play { hand: storm });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));
    assert_eq!(g.player(Seat::Second).board[0].life, 10, "X is 10");
}

/// (card:10131320) がデッキに残ると、スペルのプレイで誘発した能力だけが働いてXが1増える。
/// 引き直した後のスペルブーストは手札だけに効く [rule:spellboost.x-raised] 《カードQ&A:10134310#2》。
#[test]
fn a_storm_blast_left_in_the_deck_gets_only_the_boost_of_the_play() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![OVER_DIMENSION, STORM_BLAST], 18));
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 40]);
    set_boosted(hand_card_mut(&mut g, STORM_BLAST), 2); // X = 4
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert!(!hand_has(&g, STORM_BLAST), "not among the five redrawn");
    let storm = me
        .deck
        .cards()
        .iter()
        .find(|card| card.card() == CardId::new(STORM_BLAST))
        .expect("the returned card stays in the deck");
    assert_eq!(storm.state().x_raised, 3, "X = 5");
}

/// エクストラPPを含む10PPを使い切った後、コスト0の(card:10134310) で回復するのはPP最大値の9まで 《カードQ&A:10134310#3》。
#[test]
fn overdimension_recovers_up_to_the_max_pp_after_the_extra_pp() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![QUON, OVER_DIMENSION], 9));
    let od = hand_card_mut(&mut g, OVER_DIMENSION);
    od.state_mut().spellboosts = 18;
    od.state_mut().cost = cardsim_core::Timed::settled(-18);
    common::player_mut(&mut g, Seat::First).extra_pp = true;
    step(&mut g, &db, Action::ArmExtraPp);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).pp, 0, "enhance 10");
    assert_eq!(hand_cost(&db, &g, OVER_DIMENSION), 0);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).pp, 9);
}
