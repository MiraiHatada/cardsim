//! 候補を作る手順で本当の経歴をたどれるかを確かめる。途中で本当の選択肢を除くと、抽選ではその経歴を作れない。

mod common;

use cardsim_belief::{Followed, Generator, Hypothesis, KnownList, PlayerKnowledge};
use cardsim_core::{Action, CardDb, EnterSource, Event, Game, InstanceId, Phase, Pick, Seat};

use common::*;

/// `observer` の知識で、本当の経歴をたどる。
fn followed(db: &CardDb, game: &Game, observer: Seat) -> Followed {
    let knowledge = PlayerKnowledge::observe(game, observer).expect("knowledge");
    let truth = Hypothesis::from_truth(game, observer).expect("the game is traced");
    Generator::new(db, &knowledge).follow(&truth)
}

fn selectable(db: &CardDb, game: &Game, observer: Seat) -> Followed {
    let followed = followed(db, game, observer);
    assert_eq!(followed.shut_out, None);
    followed
}

/// 乱数で選んだ順と、記録でデッキに入った順。
fn picked_and_returned(game: &Game) -> (Vec<InstanceId>, Vec<InstanceId>) {
    let mut picked = Vec::new();
    let mut returned = Vec::new();
    for event in game.trace().expect("the game is traced").events() {
        match event {
            Event::Pick { picked: ids, .. } => picked.extend(ids.truth.iter().copied()),
            Event::Enter {
                source: EnterSource::Moved { .. },
                cards,
                ..
            } => returned.extend(cards.truth.iter().copied()),
            _ => {}
        }
    }
    (picked, returned)
}

#[test]
fn two_cards_returned_in_either_order_can_be_followed() {
    let db = db();
    // 後攻の手札の2枚を乱数で選んでデッキに戻す。選ぶ順は手札の並びと同じとは限らない。
    let mut reversed = false;
    for seed in 0..32 {
        let mut game = world(
            &db,
            &[],
            &[1, 1, 1],
            &[TWO_HAND_TO_DECK_SPELL, 2, 3],
            &[4, 4, 4],
            seed,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, TWO_HAND_TO_DECK_SPELL);
        let (picked, returned) = picked_and_returned(&game);
        assert_eq!(returned.len(), 2, "seed {seed}");
        reversed |= picked != returned;
        selectable(&db, &game, Seat::First);
    }
    assert!(reversed, "no game picked against the hand order");
}
#[test]
fn a_hidden_option_and_a_hidden_token_can_be_followed() {
    let db = db();
    for seed in 0..8 {
        let mut game = world(
            &db,
            &[],
            &[1, 1, 1],
            &[PRIVATE_OPTION_SPELL, ADD_TO_DECK_SPELL],
            &[1, 1, 1],
            seed,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, PRIVATE_OPTION_SPELL);
        play(&mut game, &db, Seat::Second, ADD_TO_DECK_SPELL);
        let followed = selectable(&db, &game, Seat::First);
        // デッキに加えたトークンは後で見えないので、種類は推測で違ってよい。
        assert_eq!(
            followed
                .approximated
                .iter()
                .filter(|a| a.kind == cardsim_belief::ApproxKind::GeneratedKind)
                .count(),
            1,
            "{:?}",
            followed.approximated
        );
    }
}

#[test]
fn two_effects_can_copy_the_same_card_in_a_row() {
    let db = db();
    // 相手の手札が1枚なので、2つの能力はどちらも同じ札をコピーする [rule:copy.enemy-hand-random]。
    let mut game = world(&db, &[TWO_COPIES_SPELL], &[1, 1, 1], &[2], &[1, 1, 1], 1);
    play(&mut game, &db, Seat::First, TWO_COPIES_SPELL);
    assert_eq!(game.player(Seat::First).hand.len(), 2);
    selectable(&db, &game, Seat::First);
}

#[test]
fn a_publicly_made_card_can_be_fused_into_after_a_hidden_creation() {
    let db = db();
    // 融合先の種類はデッキに無く、公開で手札に加わった1枚が当たる。
    // 見えない生成はほかの種類を作るので、融合先の出どころに当ててはいけない。
    for seed in 0..8 {
        let mut game = world(
            &db,
            &[],
            &[1, 1, 1],
            &[ADD_FUSE_SPELL, ADD_TO_DECK_SPELL, 4],
            &[2, 2, 2],
            seed,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, ADD_FUSE_SPELL);
        play(&mut game, &db, Seat::Second, ADD_TO_DECK_SPELL);
        let hand = hand_index(&game, Seat::Second, FUSE_SPELL);
        game.step(&db, Action::Fuse { hand }).expect("fuse");
        let material = hand_index(&game, Seat::Second, 4);
        choose_hand(&mut game, &db, material);
        if matches!(game.phase, Phase::Choosing(_)) {
            game.step(&db, Action::Choose(Pick::Done)).expect("done");
        }
        selectable(&db, &game, Seat::First);

        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        let truth = Hypothesis::from_truth(&game, Seat::First).expect("the game is traced");
        let prior = KnownList::new(truth.opponent_deck.clone());
        Generator::new(&db, &knowledge)
            .generate(&prior, seed)
            .expect("a candidate");
    }
}

#[test]
fn a_token_grown_from_a_publicly_made_card_can_follow_a_hidden_creation() {
    let db = db();
    // プレイするトークンは、公開で加わった札が手札で変身したもの。変身元はデッキに無い。
    // 非公開で生成するのは別の種類なので、この生成に需要を割り当てない選択肢が必要。
    for seed in 0..8 {
        let mut game = world(
            &db,
            &[],
            &[1, 1, 1],
            &[ADD_GROWING_SPELL, ADD_TO_DECK_SPELL, BOOST_SPELL],
            &[2, 2, 2],
            seed,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, ADD_GROWING_SPELL);
        play(&mut game, &db, Seat::Second, ADD_TO_DECK_SPELL);
        play(&mut game, &db, Seat::Second, BOOST_SPELL);
        play(&mut game, &db, Seat::Second, GROWN_TOKEN);
        selectable(&db, &game, Seat::First);

        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        let truth = Hypothesis::from_truth(&game, Seat::First).expect("the game is traced");
        let prior = KnownList::new(truth.opponent_deck.clone());
        Generator::new(&db, &knowledge)
            .generate(&prior, seed)
            .expect("a candidate");
    }
}

/// 真のデッキを事前分布にした候補が作れる。
fn generated(db: &CardDb, game: &Game, observer: Seat, seed: u64) {
    let knowledge = PlayerKnowledge::observe(game, observer).expect("knowledge");
    let truth = Hypothesis::from_truth(game, observer).expect("the game is traced");
    let prior = KnownList::new(truth.opponent_deck.clone());
    Generator::new(db, &knowledge)
        .generate(&prior, seed)
        .expect("a candidate");
}

#[test]
fn a_hidden_token_summoned_from_the_deck_can_be_followed() {
    let db = db();
    // デッキに加えたトークンは手札を経ずに場へ出る。
    // デッキリストに無い種類なので、非公開の生成に需要を割り当てないと抽選では作れない。
    for seed in 0..8 {
        let mut game = world(
            &db,
            &[],
            &[1, 1, 1],
            &[ADD_TO_DECK_SPELL, SUMMON_SPELL],
            &[BLANK_SPELL, BLANK_SPELL, BLANK_SPELL],
            seed,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, ADD_TO_DECK_SPELL);
        play(&mut game, &db, Seat::Second, SUMMON_SPELL);
        assert_eq!(game.player(Seat::Second).board.len(), 1, "seed {seed}");
        selectable(&db, &game, Seat::First);
        generated(&db, &game, Seat::First, seed);
    }
}

#[test]
fn a_hidden_token_copied_from_the_deck_can_be_followed() {
    let db = db();
    // 観測者は相手のデッキのトークンをコピーして種類を知る。どの個体かは知らない。
    let mut copied = 0;
    for seed in 0..16 {
        let mut game = world(
            &db,
            &[COPY_DECK_SPELL],
            &[1, 1, 1],
            &[ADD_TO_DECK_SPELL],
            &[BLANK_SPELL, BLANK_SPELL, BLANK_SPELL],
            seed,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, ADD_TO_DECK_SPELL);
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::First, COPY_DECK_SPELL);
        let token = cardsim_core::CardId::new(ADDED_TOKEN);
        if !game
            .player(Seat::First)
            .hand
            .iter()
            .any(|h| h.card() == token)
        {
            continue;
        }
        copied += 1;
        selectable(&db, &game, Seat::First);
        generated(&db, &game, Seat::First, seed);
    }
    assert!(copied > 0, "no game copied the token");
}

#[test]
fn a_hidden_token_kept_in_hand_and_one_played_later_can_both_be_followed() {
    let db = db();
    // 2枚のトークンは別々に非公開で生成される。1枚目はコピーされて手札に残り、2枚目がプレイされる。
    // コピー元とプレイの需要をまとめても、1枚目の生成にも種類を割り当てる必要がある。
    // 後攻の引きは、山札が1枚だけなので決まる。
    let token = cardsim_core::CardId::new(ADDED_TOKEN);
    let mut followed_games = 0;
    for seed in 0..16 {
        let mut game = world(
            &db,
            &[COPY_HAND_SPELL],
            &[1, 1, 1, 1],
            &[ADD_TO_DECK_SPELL, ADD_TO_DECK_SPELL],
            &[BLANK_SPELL],
            seed,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, ADD_TO_DECK_SPELL);
        end_turn(&mut game, &db);
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, ADD_TO_DECK_SPELL);
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::First, COPY_HAND_SPELL);
        if !game
            .player(Seat::First)
            .hand
            .iter()
            .any(|h| h.card() == token)
        {
            continue;
        }
        followed_games += 1;
        end_turn(&mut game, &db);
        let hand = game
            .player(Seat::Second)
            .hand
            .iter()
            .rposition(|h| h.card() == token)
            .expect("the second token is drawn");
        game.step(&db, Action::Play { hand }).expect("play");
        selectable(&db, &game, Seat::First);
        generated(&db, &game, Seat::First, seed);
    }
    assert!(followed_games > 0, "no game copied the token");
}

#[test]
fn a_card_born_in_a_replaced_deck_is_not_asked_of_the_old_deck() {
    let db = db();
    // 後攻は1枚引いてから山札を置き換え、新しい山札から1枚引く。先攻がその札を後攻の手札からコピーする。
    // コピー元は置き換えで生まれるので、元の山札から引く札や消滅させる札を選ぶときに残す必要は無い。
    let token = cardsim_core::CardId::new(ADDED_TOKEN);
    for seed in 0..8 {
        let mut game = world(
            &db,
            &[COPY_HAND_SPELL],
            &[1, 1, 1, 1],
            &[FREE_DRAW_SPELL, REPLACE_DECK_SPELL, FREE_DRAW_SPELL],
            &[1; 8],
            seed,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, FREE_DRAW_SPELL);
        play(&mut game, &db, Seat::Second, REPLACE_DECK_SPELL);
        let values = next_draw_value(&game, Seat::Second, ADDED_TOKEN);
        play_with(&mut game, &db, Seat::Second, FREE_DRAW_SPELL, values);
        let values = next_draw_value(&game, Seat::First, 1);
        end_turn_with(&mut game, &db, values);
        let position = hand_index(&game, Seat::Second, ADDED_TOKEN) as u8;
        let values = vec![cardsim_core::RandomValue::HandCard {
            seat: Seat::Second,
            position,
            card: token,
        }];
        play_with(&mut game, &db, Seat::First, COPY_HAND_SPELL, values);
        let followed = selectable(&db, &game, Seat::First);
        assert!(
            followed.unplaceable.is_empty(),
            "seed {seed}: {:?}",
            followed.unplaceable
        );
        generated(&db, &game, Seat::First, seed);
    }
}

#[test]
fn a_publicly_made_card_copied_before_it_is_played_can_be_followed() {
    let db = db();
    // 公開で加わったトークンを先攻がコピーし、後攻はそのトークンを後で使う。
    // コピーの時点で手札にあれば足りる需要と、後で使う需要を分けて数える。
    let token = cardsim_core::CardId::new(ADDED_TOKEN);
    let mut followed_games = 0;
    for seed in 0..16 {
        let mut game = world(
            &db,
            &[COPY_HAND_SPELL],
            &[1, 1, 1, 1],
            &[ADD_TOKEN_SPELL],
            &[1, 1, 1, 1],
            seed,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, ADD_TOKEN_SPELL);
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::First, COPY_HAND_SPELL);
        if !game
            .player(Seat::First)
            .hand
            .iter()
            .any(|h| h.card() == token)
        {
            continue;
        }
        followed_games += 1;
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, ADDED_TOKEN);
        selectable(&db, &game, Seat::First);
        generated(&db, &game, Seat::First, seed);
    }
    assert!(followed_games > 0, "no game copied the token");
}

#[test]
fn a_hidden_transform_can_be_followed_while_its_copy_is_being_played() {
    let db = db();
    // 相手の札が非公開で観測者のデッキのカードのコピーに変身する。観測者はそれをコピーして種類を知る。
    // 観測者がコピーをプレイして対象を選ぶ間、札はすでに手札を離れているがプレイはまだ記録に無い [rule:choose.pending-hidden]。
    let target = cardsim_core::CardId::new(CHOOSE_BUFF_SPELL);
    let mut copied = 0;
    for seed in 0..16 {
        let mut game = world(
            &db,
            &[COPY_HAND_SPELL, 2, 3],
            &[CHOOSE_BUFF_SPELL, CHOOSE_BUFF_SPELL, CHOOSE_BUFF_SPELL],
            &[DYNAMIC_TRANSFORM_SPELL, 4],
            &[BLANK_SPELL, BLANK_SPELL, BLANK_SPELL],
            seed,
        );
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, DYNAMIC_TRANSFORM_SPELL);
        let chosen = hand_index(&game, Seat::Second, 4);
        choose_hand(&mut game, &db, chosen);
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::First, COPY_HAND_SPELL);
        let hand = game.player(Seat::First).hand.len() - 1;
        if game.player(Seat::First).hand[hand].card() != target {
            continue;
        }
        copied += 1;
        game.step(&db, Action::Play { hand }).expect("play");
        assert_eq!(game.phase, Phase::Choosing(Seat::First), "seed {seed}");
        selectable(&db, &game, Seat::First);
        generated(&db, &game, Seat::First, seed);
    }
    assert!(copied > 0, "no game copied the transformed card");
}

#[test]
fn two_hidden_transforms_into_one_kind_can_be_followed_before_many_plays() {
    let db = db();
    // 2回の見えない変身が同じ種類を作り、1枚はプレイされ、もう1枚は手札に残ってコピーされる。
    // 途中のプレイのたびに出どころの組み合わせが増えるので、総当たりの前に2枚の変身先を決める必要がある。
    let made = cardsim_core::CardId::new(BLANK_SPELL);
    let mut copied = 0;
    for seed in 0..16 {
        let mut game = world(
            &db,
            &[COPY_HAND_SPELL],
            &[BLANK_SPELL; 4],
            &[DYNAMIC_TRANSFORM_SPELL, DYNAMIC_TRANSFORM_SPELL, 4, 4],
            &[FREE_DRAW_SPELL; 12],
            seed,
        );
        end_turn(&mut game, &db);
        for _ in 0..2 {
            play(&mut game, &db, Seat::Second, DYNAMIC_TRANSFORM_SPELL);
            let chosen = hand_index(&game, Seat::Second, 4);
            choose_hand(&mut game, &db, chosen);
        }
        play(&mut game, &db, Seat::Second, BLANK_SPELL);
        for _ in 0..10 {
            play(&mut game, &db, Seat::Second, FREE_DRAW_SPELL);
        }
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::First, COPY_HAND_SPELL);
        // 観測者が引いた1枚に、コピーした1枚が加わる。
        let own = &game.player(Seat::First).hand;
        if own.iter().filter(|h| h.card() == made).count() != 2 {
            continue;
        }
        copied += 1;
        selectable(&db, &game, Seat::First);
        generated(&db, &game, Seat::First, seed);
    }
    assert!(copied > 0, "no game copied the transformed card");
}
#[test]
fn a_history_of_another_game_is_shut_out() {
    let db = db();
    let play_one = |card: u32| {
        let mut game = world(&db, &[], &[1, 1, 1], &[card], &[1, 1, 1], 1);
        end_turn(&mut game, &db);
        play(&mut game, &db, Seat::Second, card);
        game
    };
    let game = play_one(2);
    let other = play_one(3);
    let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
    let truth = Hypothesis::from_truth(&other, Seat::First).expect("the game is traced");
    let followed = Generator::new(&db, &knowledge).follow(&truth);
    assert!(followed.shut_out.is_some());
}
