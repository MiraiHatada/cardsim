//! 探索のルートは観測者の知識から作る候補。秘密だけが違う対局で、同じ seed の `Agent` は同じ手を選ぶ [arch:belief.search]。

use cardsim_belief::PlayerKnowledge;
use cardsim_core::{CardDb, Game, Seat};
use cardsim_eumenides::{Agent, DeckBelief, GreedyAgent, MctsAgent, MctsConfig};

// 知識のテストと同じ小さなカードと盤面。
#[path = "../../belief/tests/common/mod.rs"]
mod common;
use common::{
    FAT, HEAVY, PICK_SPELL, RANDOM_PICK_SPELL, SUMMON_SPELL, choose_hand, db, end_turn, play, world,
};

fn config() -> MctsConfig {
    MctsConfig {
        candidates: 3,
        iterations: 40,
        ..MctsConfig::default()
    }
}

/// 先攻の観測者が同じ知識を持つ2つの盤面で、同じ seed の `MctsAgent` が同じ手と同じルートの統計を返す。
fn assert_same_choice(db: &CardDb, a: &Game, b: &Game, config: &MctsConfig) {
    let knowledge_a = PlayerKnowledge::observe(a, Seat::First).expect("knowledge");
    let knowledge_b = PlayerKnowledge::observe(b, Seat::First).expect("knowledge");
    assert_eq!(
        knowledge_a, knowledge_b,
        "the observer cannot tell the boards apart"
    );
    assert!(
        a.legal_actions(db).len() > 2,
        "the decision must have real alternatives"
    );
    for seed in [1u64, 2, 3] {
        let mut agent_a = MctsAgent::new(seed, config.clone());
        let mut agent_b = MctsAgent::new(seed, config.clone());
        let (action_a, action_b) = (agent_a.act(db, a), agent_b.act(db, b));
        assert_eq!(action_a, action_b, "seed {seed}: the chosen actions differ");
        assert_eq!(
            agent_a.last_thought(),
            agent_b.last_thought(),
            "seed {seed}: the root statistics differ"
        );
    }
}

/// 後攻のターンの始まりのPPを3にする。コストを下げた手札のカードが、プレイできるかを分ける。
fn limit_second_pp(game: &mut Game) {
    game.players[Seat::Second.index()].max_pp = 2;
}

/// 先攻が3枚の手札を持つ盤面で、後攻の秘密だけを違えるための組み立て。
fn first_hand() -> [u32; 3] {
    [1, 2, 3]
}

#[test]
fn the_deck_order_of_the_opponent_does_not_change_the_choice() {
    let db = db();
    let a = world(
        &db,
        &first_hand(),
        &[1; 6],
        &[],
        &[1, 1, 1, 1, FAT, HEAVY],
        1,
    );
    let b = world(
        &db,
        &first_hand(),
        &[1; 6],
        &[],
        &[FAT, HEAVY, 1, 1, 1, 1],
        1,
    );
    assert_same_choice(&db, &a, &b, &config());
}

#[test]
fn the_initial_hand_of_the_opponent_does_not_change_the_choice() {
    let db = db();
    // 初期リスト（手札とデッキを合わせた多重集合）は同じで、手札の中身が違う。
    let a = world(&db, &first_hand(), &[1; 6], &[FAT, HEAVY], &[1, 1, 1, 1], 1);
    let b = world(&db, &first_hand(), &[1; 6], &[1, 1], &[FAT, HEAVY, 1, 1], 1);
    assert_same_choice(&db, &a, &b, &config());
}

#[test]
fn a_hidden_choice_of_the_opponent_does_not_change_the_choice() {
    let db = db();
    // 後攻が手札から1枚を選んでコストを下げる。どれを選んだかは後攻だけが知る。
    let hand = [PICK_SPELL, FAT, HEAVY, 1];
    let mut a = world(&db, &first_hand(), &[1; 6], &hand, &[3, 3, 3], 1);
    let mut b = world(&db, &first_hand(), &[1; 6], &hand, &[3, 3, 3], 1);
    for game in [&mut a, &mut b] {
        limit_second_pp(game);
        end_turn(game, &db);
        play(game, &db, Seat::Second, PICK_SPELL);
    }
    choose_hand(&mut a, &db, 0);
    choose_hand(&mut b, &db, 2);
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
    }
    assert_same_choice(&db, &a, &b, &config());
}

#[test]
fn a_random_result_of_the_opponent_does_not_change_the_choice() {
    let db = db();
    // 後攻が手札から乱数で1枚を選ぶ。乱数の結果が違う2つの盤面で比べる。
    // 山札は順の無い集まりなので、引くカードは値で決める（観測者の知識を同じにするため） [arch:random.deck]。
    let hand = [RANDOM_PICK_SPELL, FAT, HEAVY, 1];
    let mut a = world(&db, &first_hand(), &[1; 6], &hand, &[3, 3, 3], 1);
    let mut b = world(&db, &first_hand(), &[1; 6], &hand, &[3, 3, 3], 1);
    let draw = |seat, card| cardsim_core::RandomValue::DeckCard {
        seat,
        card: cardsim_core::CardId::new(card),
        state: None,
    };
    for game in [&mut a, &mut b] {
        limit_second_pp(game);
        game.give_values(vec![draw(Seat::Second, 3)]);
        end_turn(game, &db);
    }
    a.give_values(vec![cardsim_core::RandomValue::HandCard {
        seat: Seat::Second,
        position: 0,
        card: cardsim_core::CardId::new(FAT),
    }]);
    play(&mut a, &db, Seat::Second, RANDOM_PICK_SPELL);
    b.give_values(vec![cardsim_core::RandomValue::HandCard {
        seat: Seat::Second,
        position: 1,
        card: cardsim_core::CardId::new(HEAVY),
    }]);
    play(&mut b, &db, Seat::Second, RANDOM_PICK_SPELL);
    for game in [&mut a, &mut b] {
        game.give_values(vec![draw(Seat::First, 1)]);
        end_turn(game, &db);
    }
    let costs = |g: &Game| -> Vec<u8> {
        g.player(Seat::Second)
            .hand
            .iter()
            .map(|h| h.cost(db.get(h.card)))
            .collect()
    };
    assert_ne!(costs(&a), costs(&b), "the random results differ");
    assert_same_choice(&db, &a, &b, &config());
}

#[test]
fn the_choice_does_not_depend_on_the_opponent_secrets_with_a_replaced_prior() {
    // 差し替えた事前分布でも、同じ知識なら同じ手を選ぶ。
    let db = db();
    let prior = std::sync::Arc::new(cardsim_belief::KnownList::new(
        [1u32, 1, 1, 1, FAT, HEAVY]
            .map(cardsim_core::CardId::new)
            .to_vec(),
    ));
    let config = MctsConfig {
        deck_belief: DeckBelief::Prior(prior),
        ..config()
    };
    let a = world(&db, &first_hand(), &[1; 6], &[FAT, HEAVY], &[1, 1, 1, 1], 1);
    let b = world(&db, &first_hand(), &[1; 6], &[1, 1], &[FAT, HEAVY, 1, 1], 1);
    assert_same_choice(&db, &a, &b, &config);
}

#[test]
fn the_open_list_is_the_default_belief() {
    assert_eq!(MctsConfig::default().deck_belief, DeckBelief::OpenList);
}

/// 先攻の観測者が同じ知識を持つ2つの盤面で、同じ seed の貪欲法が同じ手と同じ思考を返す。
fn assert_same_greedy_choice(db: &CardDb, a: &Game, b: &Game) {
    let knowledge_a = PlayerKnowledge::observe(a, Seat::First).expect("knowledge");
    let knowledge_b = PlayerKnowledge::observe(b, Seat::First).expect("knowledge");
    assert_eq!(
        knowledge_a, knowledge_b,
        "the observer cannot tell the boards apart"
    );
    assert!(
        a.legal_actions(db).len() > 2,
        "the decision must have real alternatives"
    );
    for seed in [1u64, 2, 3] {
        let mut agent_a = GreedyAgent::new(seed);
        let mut agent_b = GreedyAgent::new(seed);
        let (action_a, action_b) = (agent_a.act(db, a), agent_b.act(db, b));
        assert_eq!(action_a, action_b, "seed {seed}: the chosen actions differ");
        assert_eq!(
            agent_a.last_thought(),
            agent_b.last_thought(),
            "seed {seed}: the scores of the moves differ"
        );
    }
}

#[test]
fn the_greedy_choice_does_not_depend_on_the_opponent_secrets() {
    let db = db();
    // 後攻が手札から1枚を選んでコストを下げる。どれを選んだかは後攻だけが知る。
    let hand = [PICK_SPELL, FAT, HEAVY, 1];
    let mut a = world(&db, &first_hand(), &[1; 6], &hand, &[3, 3, 3], 1);
    let mut b = world(&db, &first_hand(), &[1; 6], &hand, &[3, 3, 3], 1);
    for game in [&mut a, &mut b] {
        limit_second_pp(game);
        end_turn(game, &db);
        play(game, &db, Seat::Second, PICK_SPELL);
    }
    choose_hand(&mut a, &db, 0);
    choose_hand(&mut b, &db, 2);
    for game in [&mut a, &mut b] {
        end_turn(game, &db);
    }
    assert_same_greedy_choice(&db, &a, &b);
}

#[test]
fn the_greedy_choice_does_not_depend_on_the_initial_hand_of_the_opponent() {
    let db = db();
    // 初期リスト（手札とデッキを合わせた多重集合）は同じで、手札の中身が違う。
    let a = world(&db, &first_hand(), &[1; 6], &[FAT, HEAVY], &[1, 1, 1, 1], 1);
    let b = world(&db, &first_hand(), &[1; 6], &[1, 1], &[FAT, HEAVY, 1, 1], 1);
    assert_same_greedy_choice(&db, &a, &b);
}

#[test]
fn the_greedy_choice_does_not_depend_on_the_deck_order_of_the_opponent() {
    let db = db();
    let a = world(
        &db,
        &first_hand(),
        &[1; 6],
        &[],
        &[1, 1, 1, 1, FAT, HEAVY],
        1,
    );
    let b = world(
        &db,
        &first_hand(),
        &[1; 6],
        &[],
        &[FAT, HEAVY, 1, 1, 1, 1],
        1,
    );
    assert_same_greedy_choice(&db, &a, &b);
}

// 乱数の状態も知識に入らない。デッキからランダムにフォロワーを出すスペルを持つ手札で、乱数の状態だけを進めた2つの盤面は、知識が等しい。
#[test]
fn the_greedy_choice_does_not_depend_on_the_state_of_the_random() {
    let db = db();
    let hand = [SUMMON_SPELL, 1, 1];
    let deck = [FAT, HEAVY, 1, 1, 1, 1];
    let a = world(&db, &hand, &deck, &[1, 1], &[3, 3, 3], 1);
    let b = world(&db, &hand, &deck, &[1, 1], &[3, 3, 3], 2);
    assert_same_greedy_choice(&db, &a, &b);
}

#[test]
#[should_panic(expected = "cannot observe its own decision point")]
fn an_unsealed_board_stops_the_search() {
    let db = db();
    let mut game = world(&db, &first_hand(), &[1; 6], &[], &[1, 2, 3], 1);
    game.detach_with_seed(1);
    let mut agent = MctsAgent::new(1, config());
    agent.act(&db, &game);
}
