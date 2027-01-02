//! 候補の手札かデッキに、後で公開される個体が公開時まで残ることを確かめる。

use std::collections::BTreeSet;

use cardsim_belief::{Candidate, Hypothesis, KnownList, PlayerKnowledge, Replay, check};
use cardsim_core::{
    Action, CardDb, CardId, EnterSource, Event, Game, Pick, RandomValue, ReserveZone, Seat,
};

mod common;
use common::{
    ADD_DESTROYED_TO_DECK_SPELL, ADD_TO_DECK_SPELL, ADD_TOKEN_SPELL, ADDED_TOKEN, BLANK_SPELL,
    BOOST_SPELL, BOUNCE_SPELL, COPY_HAND_SPELL, COSTLY, DESTROY_SPELL, DISCOUNT_FOLLOWER,
    DOUBLE_FUSE_SPELL, FREE_DRAW_SPELL, HAND_TO_DECK_SPELL, PUT_HAND_SPELL, REPLACE_DECK_SPELL,
    choose_hand, choose_hand_with, db, draw_values, end_turn_with, hand_index, next_draw_value,
    play, play_with, walked, world,
};

/// 真の仮説が検査を通り、シードごとの候補も観測者の知識と矛盾しないことを確かめる。
fn candidates_agree(game: &Game, prior: &[u32]) {
    let _ = candidates_agree_for(game, Seat::First, prior);
}

/// 観測者を `observer` にして `candidates_agree` を行い、作った候補を返す。
fn candidates_agree_for(game: &Game, observer: Seat, prior: &[u32]) -> Vec<Candidate> {
    let db = db();
    let knowledge = PlayerKnowledge::observe(game, observer).expect("knowledge");
    let truth = Hypothesis::from_truth(game, observer).expect("sealed");
    let report = check(&db, &knowledge, &truth);
    assert!(report.passed(), "truth: {report:?}");
    let prior = KnownList::new(prior.iter().map(|&card| CardId::new(card)).collect());
    let candidates = walked(&db, &knowledge, &prior);
    for (candidate, seed) in candidates.iter().zip(0..) {
        assert_leaves_from_their_zone(&db, &candidate.hypothesis, seed);
    }
    candidates
}

/// 手札とデッキから出る個体は、出る時点でその領域にある。検査は終わりの枚数を比べるだけで、途中の食い違いが打ち消し合うと見逃す。
fn assert_leaves_from_their_zone(db: &CardDb, hypothesis: &Hypothesis, seed: u64) {
    let mut replay = Replay::new(db, &[]);
    for event in hypothesis.completed.events() {
        if let Event::Leave {
            seat, from, cards, ..
        } = event
        {
            let reserve = &replay.reserves()[seat.index()];
            let zone = match from {
                ReserveZone::Hand => &reserve.hand,
                ReserveZone::Deck => &reserve.deck,
            };
            for id in &cards.truth {
                assert!(
                    zone.iter().any(|card| card.id == *id),
                    "seed {seed}: {id:?} leaves {from:?} but is not there"
                );
            }
        }
        replay.apply(event).expect("the trace replays");
    }
}

/// ターンを終え、次のターンの開始時に `seat` が `card` を引く。
fn turn_to(game: &mut Game, seat: Seat, card: u32) {
    let db = db();
    let values = next_draw_value(game, seat, card);
    end_turn_with(game, &db, values);
}

/// 後攻の手札の `position` 番にあるカード `card` を、乱数の選択の値として与える。
fn second_hand_card(position: u8, card: u32) -> RandomValue {
    RandomValue::HandCard {
        seat: Seat::Second,
        position,
        card: CardId::new(card),
    }
}

/// 手札をデッキに戻した後の引きを、マリガンで埋まった位置への引き直しと取り違えない。
/// 取り違えると、その引きに後でプレイする個体を割り当てられない。
#[test]
fn a_draw_after_a_card_returned_to_the_deck_is_not_taken_for_a_redraw() {
    let db = db();
    let mut game = world(
        &db,
        &[],
        &[1; 8],
        &[],
        &[
            COSTLY,
            BLANK_SPELL,
            HAND_TO_DECK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
        ],
        1,
    );
    turn_to(&mut game, Seat::Second, COSTLY);
    play(&mut game, &db, Seat::Second, COSTLY);
    turn_to(&mut game, Seat::First, 1);
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    turn_to(&mut game, Seat::First, 1);
    turn_to(&mut game, Seat::Second, HAND_TO_DECK_SPELL);
    let values = vec![second_hand_card(0, BLANK_SPELL)];
    play_with(&mut game, &db, Seat::Second, HAND_TO_DECK_SPELL, values);
    turn_to(&mut game, Seat::First, 1);
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    candidates_agree(
        &game,
        &[
            COSTLY,
            BLANK_SPELL,
            HAND_TO_DECK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
        ],
    );
}

/// 観測者がコピーしたカードと同じ種類でも、先にプレイされた個体をコピー元とみなさない。
/// 同じ個体にすると、コピーの時点で相手の手札にその種類が無くなる。
#[test]
fn a_played_card_is_not_the_card_of_the_same_kind_copied_later() {
    let db = db();
    let mut deck = vec![2, 2];
    deck.extend([BLANK_SPELL; 6]);
    let mut game = world(&db, &[COPY_HAND_SPELL], &[1; 8], &[], &deck, 1);
    turn_to(&mut game, Seat::Second, 2);
    play(&mut game, &db, Seat::Second, 2);
    turn_to(&mut game, Seat::First, 1);
    turn_to(&mut game, Seat::Second, 2);
    turn_to(&mut game, Seat::First, 1);
    let values = vec![second_hand_card(0, 2)];
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
    candidates_agree(&game, &deck);
}

/// 手札からデッキに戻った個体が見えないときは、後でプレイする個体を選ばない。
/// 手札の全個体がすでに名指されていても、後でプレイする個体は区別できる。
#[test]
fn a_hidden_return_to_the_deck_keeps_the_card_that_is_played_later() {
    let db = db();
    let hand = [1, BOUNCE_SPELL, ADD_TOKEN_SPELL, HAND_TO_DECK_SPELL];
    let mut game = world(&db, &[], &[1; 8], &hand, &[BLANK_SPELL; 3], 1);
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    play(&mut game, &db, Seat::Second, BLANK_SPELL);
    play(&mut game, &db, Seat::Second, 1);
    play(&mut game, &db, Seat::Second, BOUNCE_SPELL);
    game.step(&db, Action::Choose(Pick::Ally(0)))
        .expect("choose the follower to return");
    play(&mut game, &db, Seat::Second, ADD_TOKEN_SPELL);
    let bounced = hand_index(&game, Seat::Second, 1) as u8;
    // デッキに戻すスペルは解決の前に手札を出るので、位置はその後の手札で数える。
    let position =
        bounced - u8::from(bounced > hand_index(&game, Seat::Second, HAND_TO_DECK_SPELL) as u8);
    let values = vec![second_hand_card(position, 1)];
    play_with(&mut game, &db, Seat::Second, HAND_TO_DECK_SPELL, values);
    play(&mut game, &db, Seat::Second, ADDED_TOKEN);
    candidates_agree(
        &game,
        &[
            1,
            BOUNCE_SPELL,
            ADD_TOKEN_SPELL,
            HAND_TO_DECK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
        ],
    );
}

/// 手札からデッキに戻った個体が見えず、プレイまでに引きがあれば、後でプレイする個体が戻って引き直された候補も作る。
#[test]
fn a_hidden_return_to_the_deck_may_take_a_card_that_can_be_drawn_again() {
    let db = db();
    let hand = [
        1,
        BOUNCE_SPELL,
        ADD_TOKEN_SPELL,
        HAND_TO_DECK_SPELL,
        FREE_DRAW_SPELL,
    ];
    let mut game = world(&db, &[], &[1; 8], &hand, &[BLANK_SPELL; 3], 1);
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    play(&mut game, &db, Seat::Second, BLANK_SPELL);
    play(&mut game, &db, Seat::Second, 1);
    play(&mut game, &db, Seat::Second, BOUNCE_SPELL);
    game.step(&db, Action::Choose(Pick::Ally(0)))
        .expect("choose the follower to return");
    play(&mut game, &db, Seat::Second, ADD_TOKEN_SPELL);
    let bounced = hand_index(&game, Seat::Second, 1) as u8;
    // デッキに戻すスペルは解決の前に手札を出るので、位置はその後の手札で数える。
    let position =
        bounced - u8::from(bounced > hand_index(&game, Seat::Second, HAND_TO_DECK_SPELL) as u8);
    let values = vec![second_hand_card(position, 1)];
    play_with(&mut game, &db, Seat::Second, HAND_TO_DECK_SPELL, values);
    let values = draw_values(Seat::Second, &[BLANK_SPELL], &[]);
    play_with(&mut game, &db, Seat::Second, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::Second, ADDED_TOKEN);
    let mut prior = hand.to_vec();
    prior.extend([BLANK_SPELL; 3]);
    let returned: Vec<CardId> = candidates_agree_for(&game, Seat::First, &prior)
        .iter()
        .map(|candidate| returned_card(&candidate.hypothesis))
        .collect();
    assert!(returned.contains(&CardId::new(1)), "{returned:?}");
    assert!(returned.contains(&CardId::new(ADDED_TOKEN)), "{returned:?}");
}

/// 後攻が手札からデッキに戻した個体のカード。
fn returned_card(hypothesis: &Hypothesis) -> CardId {
    let db = db();
    let mut replay = Replay::new(&db, &[]);
    for event in hypothesis.completed.events() {
        if let Event::Enter {
            seat: Seat::Second,
            zone: ReserveZone::Deck,
            source: EnterSource::Moved { .. },
            cards,
            ..
        } = event
        {
            let hand = &replay.reserves()[Seat::Second.index()].hand;
            return hand
                .iter()
                .find(|card| card.id == cards.truth[0])
                .expect("the card is in the hand")
                .card();
        }
        replay.apply(event).expect("the trace replays");
    }
    panic!("no card returned to the deck");
}

/// 手札から場に出たカードの種類だけが公開されたときは、後でプレイする個体を選ばない。
/// 同じ種類の個体がどれもすでに名指されていても、後でプレイする個体は区別できる。
#[test]
fn a_hidden_put_from_the_hand_keeps_the_card_that_is_played_later() {
    let db = db();
    // デッキが空なので、出たカードに結び付ける初期デッキの個体が無く、手札から選ぶ。
    // 盤面は先攻のメインから始まり、ターンを終えないので引きが無く、手札に名指していないカードは残らない。
    let hand = [2, 2, BOUNCE_SPELL, BOUNCE_SPELL, PUT_HAND_SPELL];
    let mut game = world(&db, &hand, &[], &[], &[1; 8], 1);
    play(&mut game, &db, Seat::First, 2);
    play(&mut game, &db, Seat::First, 2);
    for _ in 0..2 {
        play(&mut game, &db, Seat::First, BOUNCE_SPELL);
        game.step(&db, Action::Choose(Pick::Ally(0)))
            .expect("choose the follower to return");
    }
    play(&mut game, &db, Seat::First, PUT_HAND_SPELL);
    let position = hand_index(&game, Seat::First, 2);
    choose_hand(&mut game, &db, position);
    play(&mut game, &db, Seat::First, 2);
    candidates_agree_for(&game, Seat::Second, &hand);
}

/// 手札から場に出たカードの種類しか見えなくても、引いていなければ初期手札の個体だと分かる。
/// デッキに同じ種類の個体が残っていても、手札に一度もプレイしない札があっても候補を作れる。
#[test]
fn a_hidden_put_without_a_draw_takes_a_card_of_the_initial_hand() {
    let db = db();
    let board = |spare: &[u32], deck: &[u32]| {
        let mut hand = vec![2, 2, BOUNCE_SPELL, BOUNCE_SPELL, PUT_HAND_SPELL];
        hand.extend(spare);
        let mut game = world(&db, &hand, deck, &[], &[1; 8], 1);
        play(&mut game, &db, Seat::First, 2);
        play(&mut game, &db, Seat::First, 2);
        for _ in 0..2 {
            play(&mut game, &db, Seat::First, BOUNCE_SPELL);
            game.step(&db, Action::Choose(Pick::Ally(0)))
                .expect("choose the follower to return");
        }
        play(&mut game, &db, Seat::First, PUT_HAND_SPELL);
        let position = hand_index(&game, Seat::First, 2);
        choose_hand(&mut game, &db, position);
        play(&mut game, &db, Seat::First, 2);
        let prior = [&hand[..], deck].concat();
        candidates_agree_for(&game, Seat::Second, &prior);
    };
    board(&[], &[2; 3]);
    board(&[], &[BLANK_SPELL; 3]);
    board(&[BLANK_SPELL], &[]);
}

/// 融合の素材が見えないときは、手札に加わって後でプレイされるカードよりも、種類を推測した個体を優先して選ぶ。
#[test]
fn a_guessed_card_is_fused_before_an_added_card_that_is_played_later() {
    let db = db();
    let hand = [1, ADD_TOKEN_SPELL];
    let mut game = world(
        &db,
        &[COPY_HAND_SPELL],
        &[1; 8],
        &hand,
        &[DOUBLE_FUSE_SPELL, BLANK_SPELL, BLANK_SPELL],
        1,
    );
    turn_to(&mut game, Seat::Second, DOUBLE_FUSE_SPELL);
    play(&mut game, &db, Seat::Second, ADD_TOKEN_SPELL);
    turn_to(&mut game, Seat::First, 1);
    let copied = hand_index(&game, Seat::Second, 1) as u8;
    let values = vec![second_hand_card(copied, 1)];
    play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    let target = hand_index(&game, Seat::Second, DOUBLE_FUSE_SPELL);
    game.step(&db, Action::Fuse { hand: target }).expect("fuse");
    // 素材は手札の左から順に選ぶ。
    let material = hand_index(&game, Seat::Second, 1);
    choose_hand(&mut game, &db, material);
    let material = hand_index(&game, Seat::Second, BLANK_SPELL);
    let values = next_draw_value(&game, Seat::Second, BLANK_SPELL);
    choose_hand_with(&mut game, &db, material, values);
    play(&mut game, &db, Seat::Second, ADDED_TOKEN);
    candidates_agree(
        &game,
        &[
            1,
            ADD_TOKEN_SPELL,
            DOUBLE_FUSE_SPELL,
            BLANK_SPELL,
            BLANK_SPELL,
        ],
    );
}

/// 見えずにデッキに戻った個体を後で手札からプレイするなら、それまでに引き直している。
#[test]
fn a_card_returned_to_the_deck_is_drawn_again_before_it_is_played() {
    let db = db();
    let hand = [1, HAND_TO_DECK_SPELL];
    let mut game = world(&db, &[], &[1; 8], &hand, &[BLANK_SPELL; 6], 1);
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    play(&mut game, &db, Seat::Second, BLANK_SPELL);
    let values = vec![second_hand_card(0, 1)];
    play_with(&mut game, &db, Seat::Second, HAND_TO_DECK_SPELL, values);
    turn_to(&mut game, Seat::First, 1);
    turn_to(&mut game, Seat::Second, 1);
    play(&mut game, &db, Seat::Second, 1);
    let mut prior = vec![1, HAND_TO_DECK_SPELL];
    prior.extend([BLANK_SPELL; 6]);
    candidates_agree(&game, &prior);
}

/// コストが下がってからデッキに戻った個体は、直後の引きに限らずプレイまでのどの引きでも引き直せる。
#[test]
fn a_card_discounted_before_it_returned_is_drawn_again_at_any_later_draw() {
    let db = db();
    let hand = [DISCOUNT_FOLLOWER, HAND_TO_DECK_SPELL];
    let mut game = world(&db, &hand, &[BLANK_SPELL; 6], &[], &[1; 8], 1);
    // デッキに戻すスペルをプレイすると、手札のフォロワーはデッキに戻る前にスペルブーストでコストが下がる [rule:spellboost.each-spell]。
    let values = vec![RandomValue::HandCard {
        seat: Seat::First,
        position: 0,
        card: CardId::new(DISCOUNT_FOLLOWER),
    }];
    play_with(&mut game, &db, Seat::First, HAND_TO_DECK_SPELL, values);
    turn_to(&mut game, Seat::Second, 1);
    turn_to(&mut game, Seat::First, BLANK_SPELL);
    turn_to(&mut game, Seat::Second, 1);
    turn_to(&mut game, Seat::First, DISCOUNT_FOLLOWER);
    play(&mut game, &db, Seat::First, DISCOUNT_FOLLOWER);
    let mut prior = hand.to_vec();
    prior.extend([BLANK_SPELL; 6]);
    let drawn_at: BTreeSet<usize> = candidates_agree_for(&game, Seat::Second, &prior)
        .iter()
        .map(|candidate| position_of_redraw(&candidate.hypothesis))
        .collect();
    assert_eq!(drawn_at.len(), 2, "both draws can take it: {drawn_at:?}");
}

/// 最後にプレイした個体をデッキから引き直した出来事の番号。
fn position_of_redraw(hypothesis: &Hypothesis) -> usize {
    let played = hypothesis
        .completed
        .events()
        .filter_map(|event| match event {
            Event::Leave {
                seat: Seat::First,
                cards,
                ..
            } => cards.truth.first().copied(),
            _ => None,
        })
        .next_back()
        .expect("the card is played");
    hypothesis
        .completed
        .events()
        .position(|event| {
            matches!(
                event,
                Event::Enter {
                    source: EnterSource::Drawn { .. },
                    cards,
                    ..
                } if cards.truth.contains(&played)
            )
        })
        .expect("the card is drawn again")
}

/// デッキに加わった個体を手札でコストが下がった後にプレイするなら、コストが下がる時点までに引いている。
#[test]
fn a_card_added_to_the_deck_is_drawn_before_its_discount() {
    let db = db();
    let hand = [DISCOUNT_FOLLOWER, ADD_DESTROYED_TO_DECK_SPELL, BOOST_SPELL];
    let mut game = world(&db, &[DESTROY_SPELL], &[1; 8], &hand, &[BLANK_SPELL; 6], 1);
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    play(&mut game, &db, Seat::Second, DISCOUNT_FOLLOWER);
    turn_to(&mut game, Seat::First, 1);
    play(&mut game, &db, Seat::First, DESTROY_SPELL);
    game.step(&db, Action::Choose(Pick::Enemy(0)))
        .expect("destroy the follower");
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    let values = vec![RandomValue::Card(CardId::new(DISCOUNT_FOLLOWER))];
    play_with(
        &mut game,
        &db,
        Seat::Second,
        ADD_DESTROYED_TO_DECK_SPELL,
        values,
    );
    turn_to(&mut game, Seat::First, 1);
    turn_to(&mut game, Seat::Second, DISCOUNT_FOLLOWER);
    play(&mut game, &db, Seat::Second, BOOST_SPELL);
    turn_to(&mut game, Seat::First, 1);
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    play(&mut game, &db, Seat::Second, DISCOUNT_FOLLOWER);
    let mut prior = hand.to_vec();
    prior.extend([BLANK_SPELL; 6]);
    candidates_agree_for(&game, Seat::First, &prior);
}

/// 置き換えたデッキのカードを後で手札からプレイするなら、それまでに引いている。
#[test]
fn a_card_of_a_replaced_deck_is_drawn_before_it_is_played() {
    let db = db();
    let hand = [REPLACE_DECK_SPELL, FREE_DRAW_SPELL];
    let mut game = world(&db, &[], &[1; 8], &hand, &[BLANK_SPELL; 6], 1);
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    play(&mut game, &db, Seat::Second, REPLACE_DECK_SPELL);
    let values = draw_values(Seat::Second, &[ADDED_TOKEN], &[]);
    play_with(&mut game, &db, Seat::Second, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::Second, ADDED_TOKEN);
    let mut prior = vec![REPLACE_DECK_SPELL, FREE_DRAW_SPELL];
    prior.extend([BLANK_SPELL; 6]);
    candidates_agree(&game, &prior);
}

/// デッキに加えたカードを後で手札からプレイするなら、それまでに引いている。
#[test]
fn a_card_added_to_the_deck_is_drawn_before_it_is_played() {
    let db = db();
    let hand = [ADD_TO_DECK_SPELL, FREE_DRAW_SPELL];
    let mut game = world(&db, &[], &[1; 8], &hand, &[BLANK_SPELL; 6], 1);
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    play(&mut game, &db, Seat::Second, ADD_TO_DECK_SPELL);
    let values = draw_values(Seat::Second, &[ADDED_TOKEN], &[]);
    play_with(&mut game, &db, Seat::Second, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::Second, ADDED_TOKEN);
    let mut prior = vec![ADD_TO_DECK_SPELL, FREE_DRAW_SPELL];
    prior.extend([BLANK_SPELL; 6]);
    candidates_agree(&game, &prior);
}

/// 持ち主だけが知る形でデッキに加えたカードも、後で手札からプレイするなら、それまでに引いている。
#[test]
fn a_hidden_card_added_to_the_deck_is_drawn_before_it_is_played() {
    let db = db();
    let hand = [1, ADD_DESTROYED_TO_DECK_SPELL, FREE_DRAW_SPELL];
    let mut game = world(&db, &[DESTROY_SPELL], &[1; 8], &hand, &[BLANK_SPELL; 6], 1);
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    play(&mut game, &db, Seat::Second, 1);
    turn_to(&mut game, Seat::First, 1);
    play(&mut game, &db, Seat::First, DESTROY_SPELL);
    game.step(&db, Action::Choose(Pick::Enemy(0)))
        .expect("destroy the follower");
    turn_to(&mut game, Seat::Second, BLANK_SPELL);
    let values = vec![RandomValue::Card(CardId::new(1))];
    play_with(
        &mut game,
        &db,
        Seat::Second,
        ADD_DESTROYED_TO_DECK_SPELL,
        values,
    );
    let values = draw_values(Seat::Second, &[1], &[]);
    play_with(&mut game, &db, Seat::Second, FREE_DRAW_SPELL, values);
    play(&mut game, &db, Seat::Second, 1);
    let mut prior = vec![1, ADD_DESTROYED_TO_DECK_SPELL, FREE_DRAW_SPELL];
    prior.extend([BLANK_SPELL; 6]);
    candidates_agree(&game, &prior);
}
