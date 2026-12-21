//! 手で書いた局面のテスト。期待値は公式の文面から手で数える。

mod common;

use cardsim_core::{Action, Keywords, Outcome, Phase, Seat, Target};
use cardsim_solve::{Answer, HiddenCards, Question, SolveError, solve};

use common::*;

#[test]
fn one_attack_wins() {
    let db = db();
    let mut game = base_game(&db, 1);
    game.turn = 5;
    set_board(
        &mut game,
        Seat::First,
        &[(FAIRY, 1, 1, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE)],
    );
    set_life(&mut game, Seat::Second, 1);
    let question = own(&game);
    let solution = solve(&db, &question, |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!("an attack for the last life wins: {:?}", solution.answer);
    };
    assert_eq!(plan.length(), 1);
    assert_eq!(
        plan.node(plan.root()).action,
        Action::Attack {
            attacker: 0,
            target: Target::Leader,
        }
    );
}

#[test]
fn a_ward_must_fall_before_the_leader_and_a_choice_is_not_an_action() {
    let db = db();
    let mut game = base_game(&db, 2);
    game.turn = 5;
    set_board(
        &mut game,
        Seat::First,
        &[(FAIRY, 1, 1, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE)],
    );
    set_board(
        &mut game,
        Seat::Second,
        &[(
            WHITE_FOX,
            1,
            1,
            Keywords::WARD,
            0,
            cardsim_core::Tribes::NONE,
        )],
    );
    set_hand(&mut game, Seat::First, &[DRAGONEWT_CRUSH]);
    set_life(&mut game, Seat::Second, 1);
    let question = own(&game);
    let solution = solve(&db, &question, |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the spell removes the ward and an attack wins: {:?}",
            solution.answer
        );
    };
    // スペルをプレイし、対象を選び、攻撃する。対象を選ぶことは数えない。
    assert_eq!(plan.length(), 2);
    let mut has_choose = false;
    let mut node = plan.root();
    loop {
        if matches!(plan.node(node).action, Action::Choose(_)) {
            has_choose = true;
        }
        let branch = plan.node(node).branches.first().expect("a branch");
        match branch.next {
            cardsim_solve::Next::Node(next) => node = next,
            cardsim_solve::Next::Win => break,
        }
    }
    assert!(has_choose, "the spell has to choose its target");
}

#[test]
fn a_turn_end_ability_wins_on_the_same_turn() {
    let db = db();
    let mut game = base_game(&db, 3);
    game.turn = 7;
    set_hand(&mut game, Seat::First, &[SPIKE_DRAGON]);
    set_life(&mut game, Seat::Second, 3);
    let question = own(&game);
    let solution = solve(&db, &question, |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the turn-end evolve burns the leader: {:?}",
            solution.answer
        );
    };
    assert_eq!(plan.length(), 2);
}

#[test]
fn the_opponents_deck_out_on_their_turn_is_not_our_win() {
    let db = db();
    let mut game = base_game(&db, 4);
    game.turn = 5;
    set_deck(&mut game, Seat::First, &[FAIRY; 5]);
    set_deck(&mut game, Seat::Second, &[]);
    let question = own(&game);
    let solution = solve(&db, &question, |_| true).expect("the position is supported");
    assert!(
        matches!(
            solution.answer,
            Answer::NoWin {
                hidden_branches: false
            }
        ),
        "the win after the turn ends does not count: {:?}",
        solution.answer
    );
}

/// 相手のターン開始時の能力は開始時ドローより先に働く [rule:turn-start.order]。乱数を挟まずに相手のターンで勝っても、このターンの勝ちではない。
#[test]
fn a_win_at_the_opponents_turn_start_without_a_draw_is_not_our_win() {
    let db = db();
    let mut game = base_game(&db, 6);
    game.turn = 5;
    set_deck(&mut game, Seat::Second, &[FAIRY; 5]);
    set_life(&mut game, Seat::Second, 1);
    // (card:10144112) は、持ち主のターン開始時に持ち主のリーダーに1ダメージ。
    let id = game.alloc_id();
    game.players[Seat::Second.index()]
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id,
            card: cardsim_core::CardId::new(10144112),
            countdown: None,
            once_used: false,
            options_used: 0,
        });
    let question = own(&game);
    let solution = solve(&db, &question, |_| true).expect("the position is supported");
    assert!(
        matches!(
            solution.answer,
            Answer::NoWin {
                hidden_branches: false
            }
        ),
        "the crest wins on the opponent's turn, not on ours: {:?}",
        solution.answer
    );
}

#[test]
fn a_drawn_card_does_not_have_to_be_used() {
    let db = db();
    let mut game = base_game(&db, 5);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[GARDEN, RHINOCEROUS]);
    set_deck(&mut game, Seat::First, &[FORESIGHT, FAIRY]);
    set_life(&mut game, Seat::Second, 2);
    let question = own(&game);
    let solution = solve(&db, &question, |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the combo attack wins whatever is drawn: {:?}",
            solution.answer
        );
    };
    // (card:10213310)、(card:10113140)、攻撃。
    assert_eq!(plan.length(), 3);
}

#[test]
fn a_drawn_card_that_cannot_win_makes_the_turn_lose() {
    let db = db();
    let mut game = base_game(&db, 6);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[FORESIGHT]);
    set_deck(&mut game, Seat::First, &[QUICKBLADER, FIRE_LIZARD]);
    set_life(&mut game, Seat::Second, 1);
    let question = own(&game);
    let solution = solve(&db, &question, |_| true).expect("the position is supported");
    assert!(
        matches!(
            solution.answer,
            Answer::NoWin {
                hidden_branches: false
            }
        ),
        "one of the two cards drawn cannot win: {:?}",
        solution.answer
    );
}

#[test]
fn a_drawn_storm_follower_is_played_for_the_win() {
    let db = db();
    let mut game = base_game(&db, 7);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[FORESIGHT]);
    set_deck(&mut game, Seat::First, &[QUICKBLADER, MARAUDER]);
    set_life(&mut game, Seat::Second, 1);
    let question = own(&game);
    let solution = solve(&db, &question, |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "both drawn followers can attack for the win: {:?}",
            solution.answer
        );
    };
    // (card:10031310)、引いたフォロワー、攻撃。
    assert_eq!(plan.length(), 3);
    // 引いたカードごとに分岐する。
    assert_eq!(plan.node(plan.root()).branches.len(), 2);
}

#[test]
fn a_search_with_one_matching_card_is_deterministic() {
    let db = db();
    let mut game = base_game(&db, 8);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[ADVENTURERS_GUILD]);
    set_deck(
        &mut game,
        Seat::First,
        &[QUICKBLADER, FORESIGHT, FORESIGHT, FORESIGHT],
    );
    set_life(&mut game, Seat::Second, 1);
    let question = own(&game);
    let solution = solve(&db, &question, |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the only follower in the deck attacks for the win: {:?}",
            solution.answer
        );
    };
    // (card:10002210)、引いたフォロワー、攻撃。
    assert_eq!(plan.length(), 3);
}

#[test]
fn a_follower_summoned_from_the_deck_attacks_for_the_win() {
    let db = db();
    let mut game = base_game(&db, 9);
    game.turn = 7;
    set_hand(&mut game, Seat::First, &[SNAPPY_SCOUT]);
    set_deck(&mut game, Seat::First, &[QUICKBLADER, FORESIGHT, FORESIGHT]);
    set_life(&mut game, Seat::Second, 1);
    let question = own(&game);
    let solution = solve(&db, &question, |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the summoned storm follower attacks for the win: {:?}",
            solution.answer
        );
    };
    // (card:10322120)、出たフォロワーの攻撃。
    assert_eq!(plan.length(), 2);
}

#[test]
fn every_random_outcome_must_win() {
    let db = db();
    let mut game = base_game(&db, 10);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[ARROW]);
    set_board(
        &mut game,
        Seat::First,
        &[(FAIRY, 1, 1, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE)],
    );
    set_board(
        &mut game,
        Seat::Second,
        &[
            (
                WHITE_FOX,
                1,
                1,
                Keywords::WARD,
                0,
                cardsim_core::Tribes::NONE,
            ),
            (FAIRY, 1, 1, Keywords::NONE, 0, cardsim_core::Tribes::PIXIE),
        ],
    );
    set_life(&mut game, Seat::Second, 1);
    let question = own(&game);
    let solution = solve(&db, &question, |_| true).expect("the position is supported");
    assert!(
        matches!(
            solution.answer,
            Answer::NoWin {
                hidden_branches: false
            }
        ),
        "one of the two arrows leaves the ward alive: {:?}",
        solution.answer
    );
}

#[test]
fn every_random_outcome_wins_when_both_followers_fall() {
    let db = db();
    let mut game = base_game(&db, 11);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[FAIRY, ARROW]);
    set_board(
        &mut game,
        Seat::First,
        &[(FAIRY, 1, 1, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE)],
    );
    set_board(
        &mut game,
        Seat::Second,
        &[
            (
                WHITE_FOX,
                1,
                1,
                Keywords::WARD,
                0,
                cardsim_core::Tribes::NONE,
            ),
            (FAIRY, 1, 1, Keywords::NONE, 0, cardsim_core::Tribes::PIXIE),
        ],
    );
    set_life(&mut game, Seat::Second, 1);
    let question = own(&game);
    let solution = solve(&db, &question, |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!("both arrows kill both followers: {:?}", solution.answer);
    };
    // フォロワー、2本の矢、攻撃。
    assert_eq!(plan.length(), 3);
}

#[test]
fn cutting_off_mid_way_returns_unknown_with_the_completed_depth() {
    let db = db();
    let mut game = base_game(&db, 12);
    game.turn = 5;
    set_board(
        &mut game,
        Seat::First,
        &[
            (FAIRY, 1, 1, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE),
            (FAIRY, 1, 1, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE),
        ],
    );
    set_board(
        &mut game,
        Seat::Second,
        &[(
            WHITE_FOX,
            1,
            1,
            Keywords::WARD,
            0,
            cardsim_core::Tribes::NONE,
        )],
    );
    set_deck(&mut game, Seat::Second, &[FAIRY; 5]);
    set_life(&mut game, Seat::Second, 1);
    let question = own(&game);
    let full = solve(&db, &question, |_| true).expect("the position is supported");
    assert!(matches!(full.answer, Answer::Found(ref plan) if plan.length() == 2));
    // 深さ1の3手（【守護】への攻撃2つとターン終了）を調べ終え、深さ2の最初の手で打ち切る。
    let cut = solve(&db, &question, |steps| steps < 4).expect("the position is supported");
    assert_eq!(cut.answer, Answer::Unknown { tested: 1 });
}

#[test]
fn a_copy_from_the_unseen_deck_cannot_be_counted() {
    let db = db();
    // (card:10602210) の【アクト】は、手札1枚を相手プレイヤーのデッキにあるカードのコピーに変身させる。
    // 相手のデッキが【疾走】のフォロワーだけなら勝てるが、それは見えない中身に頼った勝ちなので数えない。
    for enemy_deck in [&[QUICKBLADER; 5][..], &[FAIRY; 5][..]] {
        let mut game = base_game(&db, 31);
        game.turn = 5;
        set_amulet(&mut game, Seat::First, ENCROACHED_WORLD, 4);
        set_hand(&mut game, Seat::First, &[FAIRY]);
        set_deck(&mut game, Seat::Second, enemy_deck);
        set_life(&mut game, Seat::Second, 1);
        let solution = solve(&db, &own(&game), |_| true).expect("the position is supported");
        assert!(
            matches!(
                solution.answer,
                Answer::NoWin {
                    hidden_branches: true
                }
            ),
            "the copied card is the enemy's hidden card: {:?}",
            solution.answer
        );
    }
}

#[test]
fn the_opponents_draw_after_the_last_words_does_not_stop_the_win() {
    let db = db();
    // 【守護】を持たせた(card:10021120) は先に倒す必要があり、倒すと【ラストワード】で相手が1枚引く。
    // 引いたカードは見えないが、その後の勝ちには関わらない。
    let mut game = base_game(&db, 32);
    game.turn = 5;
    set_board(
        &mut game,
        Seat::First,
        &[
            (FAIRY, 3, 4, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE),
            (FAIRY, 3, 4, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE),
        ],
    );
    set_board(
        &mut game,
        Seat::Second,
        &[(
            BATTLE_MERCHANT,
            3,
            2,
            Keywords::WARD,
            0,
            cardsim_core::Tribes::NONE,
        )],
    );
    set_deck(
        &mut game,
        Seat::Second,
        &[FAIRY, QUICKBLADER, GARDEN, ARROW, FORESIGHT],
    );
    set_life(&mut game, Seat::Second, 3);
    let solution = solve(&db, &own(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the ward falls and the leader takes the attack: {:?}",
            solution.answer
        );
    };
    // 【守護】を倒す攻撃とリーダーへの攻撃。
    assert_eq!(plan.length(), 2);
}

#[test]
fn two_opponent_draws_in_one_action_do_not_stop_the_win() {
    let db = db();
    // (card:10641110) は【ラストワード】で相手が2枚引く。
    // 同じ行動の中で相手の引きが2回重なっても、引いたカードは勝ちに関わらない。
    let mut game = base_game(&db, 33);
    game.turn = 5;
    set_board(
        &mut game,
        Seat::First,
        &[
            (FAIRY, 3, 4, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE),
            (FAIRY, 3, 4, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE),
        ],
    );
    set_board(
        &mut game,
        Seat::Second,
        &[(
            RESOLUTE_DRAGONEWT,
            2,
            3,
            Keywords::WARD,
            0,
            cardsim_core::Tribes::NONE,
        )],
    );
    set_deck(
        &mut game,
        Seat::Second,
        &[FAIRY, QUICKBLADER, GARDEN, ARROW, FORESIGHT],
    );
    set_life(&mut game, Seat::Second, 3);
    let solution = solve(&db, &own(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the ward falls and the leader takes the attack: {:?}",
            solution.answer
        );
    };
    assert_eq!(plan.length(), 2);
}

#[test]
fn our_card_that_makes_the_opponent_draw_can_still_win() {
    let db = db();
    // (card:10221310)：自分は2枚引き、相手は1枚引く。
    let mut game = base_game(&db, 34);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[LUCRATIVE_DEAL]);
    set_deck(&mut game, Seat::First, &[QUICKBLADER, FAIRY]);
    set_deck(
        &mut game,
        Seat::Second,
        &[FAIRY, QUICKBLADER, GARDEN, ARROW, FORESIGHT],
    );
    set_life(&mut game, Seat::Second, 1);
    let solution = solve(&db, &own(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the drawn storm follower attacks for the win: {:?}",
            solution.answer
        );
    };
    // (card:10221310)、引いた【疾走】、攻撃。
    assert_eq!(plan.length(), 3);
}

/// 0枚のデッキから引くと負ける [rule:zones.deck-out]。勝ち負けは公開の情報で決まるので、相手の山札切れの乱数は見えないカードに数えない。
#[test]
fn making_the_opponent_draw_from_an_empty_deck_wins() {
    let db = db();
    let mut game = base_game(&db, 37);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[LUCRATIVE_DEAL]);
    set_deck(&mut game, Seat::First, &[FAIRY, FAIRY]);
    set_deck(&mut game, Seat::Second, &[]);
    let solution = solve(&db, &own(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the opponent draws from the empty deck and loses: {:?}",
            solution.answer
        );
    };
    // (card:10221310) で自分が2枚引き、相手が0枚のデッキから引く。
    assert_eq!(plan.length(), 1);
}

#[test]
fn a_question_outside_a_turn_or_with_other_hidden_cards_is_refused() {
    let db = db();
    let mut game = base_game(&db, 38);
    game.turn = 5;
    set_deck(&mut game, Seat::Second, &[FAIRY, FAIRY]);
    let hidden = HiddenCards::from_ids(
        game.players[Seat::Second.index()]
            .deck
            .iter()
            .take(1)
            .map(|card| card.id),
    );
    assert_eq!(
        solve(&db, &Question::with_hidden(game.clone(), hidden), |_| true).err(),
        Some(SolveError::UnsupportedHiddenCards),
        "only the owner's hidden cards are supported"
    );
    game.phase = Phase::Over(Outcome::Win(Seat::First));
    assert_eq!(
        Question::own(game).err(),
        Some(SolveError::NotATurn),
        "a finished game has no turn to solve"
    );
}

#[test]
fn a_position_that_never_touches_the_unseen_cards_has_no_hidden_branch() {
    let db = db();
    let mut game = base_game(&db, 35);
    game.turn = 5;
    set_deck(&mut game, Seat::Second, &[FAIRY; 5]);
    let solution = solve(&db, &own(&game), |_| true).expect("the position is supported");
    assert!(
        matches!(
            solution.answer,
            Answer::NoWin {
                hidden_branches: false
            }
        ),
        "passing the turn draws for the enemy, which is not a hidden branch: {:?}",
        solution.answer
    );
}

#[test]
fn hidden_cards_do_not_change_the_answer_or_the_work() {
    let db = db();
    // 相手のデッキから写す局面：見えないカードの中身を乱数で選ぶ。
    let mut copy = base_game(&db, 13);
    copy.turn = 7;
    set_hand(&mut copy, Seat::First, &[WOLFRAUD]);
    set_deck(&mut copy, Seat::First, &[FAIRY; 5]);
    set_ep(&mut copy, Seat::First, 2, 2);
    set_hand(&mut copy, Seat::Second, &[FORESIGHT, QUICKBLADER, FAIRY]);
    set_deck(
        &mut copy,
        Seat::Second,
        &[
            FAIRY,
            QUICKBLADER,
            FORESIGHT,
            MARAUDER,
            GARDEN,
            ARROW,
            SPIKE_DRAGON,
            DRAGONEWT_CRUSH,
        ],
    );
    let solution = solve(&db, &own(&copy), |_| true).expect("the position is supported");
    assert!(
        matches!(
            solution.answer,
            Answer::NoWin {
                hidden_branches: true
            }
        ),
        "copying from the unseen deck cannot be counted: {:?}",
        solution.answer
    );

    // 相手が自分のデッキから1枚引く局面：引いたカードは見えないが、勝ちには関わらない。
    let mut draw = base_game(&db, 14);
    draw.turn = 5;
    set_board(
        &mut draw,
        Seat::First,
        &[
            (FAIRY, 3, 4, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE),
            (FAIRY, 3, 4, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE),
        ],
    );
    set_board(
        &mut draw,
        Seat::Second,
        &[(
            BATTLE_MERCHANT,
            3,
            2,
            Keywords::WARD,
            0,
            cardsim_core::Tribes::NONE,
        )],
    );
    set_deck(
        &mut draw,
        Seat::Second,
        &[FAIRY, QUICKBLADER, GARDEN, ARROW, FORESIGHT],
    );
    set_life(&mut draw, Seat::Second, 3);
    let solution = solve(&db, &own(&draw), |_| true).expect("the position is supported");
    assert!(
        matches!(solution.answer, Answer::Found(ref plan) if plan.length() == 2),
        "the ward falls and the leader takes the attack: {:?}",
        solution.answer
    );

    // 相手の手札の元のコストを条件で読む局面：進化の分岐は数えないが、ほかの分岐は調べる。
    let mut condition = base_game(&db, 15);
    condition.turn = 7;
    set_hand(&mut condition, Seat::First, &[GUNBAI, BATTLE_MERCHANT]);
    set_board(
        &mut condition,
        Seat::First,
        &[(FAIRY, 3, 4, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE)],
    );
    set_board(
        &mut condition,
        Seat::Second,
        &[(FAIRY, 1, 20, Keywords::WARD, 0, cardsim_core::Tribes::PIXIE)],
    );
    set_hand(&mut condition, Seat::Second, &[FAIRY]);
    set_ep(&mut condition, Seat::First, 1, 0);
    set_life(&mut condition, Seat::Second, 1);
    let solution = solve(&db, &own(&condition), |_| true).expect("the position is supported");
    assert!(
        matches!(
            solution.answer,
            Answer::NoWin {
                hidden_branches: true
            }
        ),
        "the evolution reads the unseen hand: {:?}",
        solution.answer
    );

    // どれも、相手の見えないカードを丸ごと別のカードに替えても、答えと調べた局面の数は変わらない。
    for game in [copy, draw, condition] {
        let first = solve(&db, &own(&game), |_| true).expect("the position is supported");
        let mut replaced = game.clone();
        replace_hidden_cards(&mut replaced, Seat::First);
        let second = solve(&db, &own(&replaced), |_| true).expect("the position is supported");
        assert_eq!(first.answer, second.answer);
        assert_eq!(first.steps, second.steps);
    }
}

#[test]
fn an_evolution_that_reads_the_unseen_hand_cannot_be_counted() {
    let db = db();
    // (card:10502120) の【進化時】は、自分の手札と相手の手札の元のコストの大きい順3枚の合計を比べる。
    // 相手の手札の中身は見えないので、この条件で相手の場を破壊して勝つ手順は数えない。
    let mut steps = None;
    for enemy_hand in [&[FAIRY][..], &[SPIKE_DRAGON][..]] {
        let mut game = base_game(&db, 36);
        game.turn = 7;
        set_hand(&mut game, Seat::First, &[GUNBAI, BATTLE_MERCHANT]);
        set_board(
            &mut game,
            Seat::First,
            &[(FAIRY, 3, 4, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE)],
        );
        set_board(
            &mut game,
            Seat::Second,
            &[(FAIRY, 1, 20, Keywords::WARD, 0, cardsim_core::Tribes::PIXIE)],
        );
        set_hand(&mut game, Seat::Second, enemy_hand);
        set_ep(&mut game, Seat::First, 1, 0);
        set_life(&mut game, Seat::Second, 1);
        let solution = solve(&db, &own(&game), |_| true).expect("the position is supported");
        assert!(
            matches!(
                solution.answer,
                Answer::NoWin {
                    hidden_branches: true
                }
            ),
            "the cost condition reads the enemy's unseen hand: {:?}",
            solution.answer
        );
        // 相手の手札の中身を替えても、調べる量は変わらない。
        if let Some(first) = steps {
            assert_eq!(
                first, solution.steps,
                "the work depends on the unseen hand: {enemy_hand:?}"
            );
        }
        steps = Some(solution.steps);
    }
}

#[test]
fn a_representative_draw_cannot_make_the_evolution_read_the_unseen_hand() {
    let db = db();
    // (card:10502120) の【進化時】は、(card:10221310) で相手が引いた1枚も相手の手札として読む。
    // (card:10502120) はデッキにあり、このスペルで引かないと手に入らない。
    // 引いた1枚は見えないので、代表の候補が何でも答えが変わらないことを確かめる。
    let mut steps = None;
    for enemy_deck in [&[FAIRY][..], &[SPIKE_DRAGON][..]] {
        let mut game = base_game(&db, 39);
        game.turn = 7;
        set_hand(&mut game, Seat::First, &[LUCRATIVE_DEAL]);
        set_deck(&mut game, Seat::First, &[GUNBAI, WHITE_FOX]);
        set_board(
            &mut game,
            Seat::First,
            &[(FAIRY, 3, 4, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE)],
        );
        set_deck(&mut game, Seat::Second, enemy_deck);
        set_board(
            &mut game,
            Seat::Second,
            &[(FAIRY, 1, 20, Keywords::WARD, 0, cardsim_core::Tribes::PIXIE)],
        );
        set_ep(&mut game, Seat::First, 1, 0);
        set_life(&mut game, Seat::Second, 1);
        let solution = solve(&db, &own(&game), |_| true).expect("the position is supported");
        assert!(
            matches!(
                solution.answer,
                Answer::NoWin {
                    hidden_branches: true
                }
            ),
            "the drawn card is read by the cost condition: {:?}",
            solution.answer
        );
        if let Some(first) = steps {
            assert_eq!(
                first, solution.steps,
                "the work depends on the drawn card: {enemy_deck:?}"
            );
        }
        steps = Some(solution.steps);
    }
}

#[test]
fn evolving_another_follower_does_not_read_the_unseen_hand() {
    let db = db();
    // 場に(card:10502120) がいても、別のフォロワーを進化させるだけではその【進化時】は働かない。
    // 相手の体力は8。(card:90011110) を進化させて2体で攻撃すれば届き、進化しなければ7点で足りない。
    let mut game = base_game(&db, 37);
    game.turn = 7;
    set_board(
        &mut game,
        Seat::First,
        &[
            (FAIRY, 3, 4, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE),
            (GUNBAI, 4, 5, Keywords::NONE, 4, cardsim_core::Tribes::NONE),
        ],
    );
    set_hand(&mut game, Seat::Second, &[SPIKE_DRAGON]);
    set_ep(&mut game, Seat::First, 1, 0);
    set_life(&mut game, Seat::Second, 8);
    let solution = solve(&db, &own(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!("evolving the other follower wins: {:?}", solution.answer);
    };
    // 進化と2体の攻撃。
    assert_eq!(plan.length(), 3);
}
