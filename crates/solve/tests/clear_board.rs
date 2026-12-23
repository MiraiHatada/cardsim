//! 手で書いた局面で、相手の場のフォロワーを全部いなくする目標を確かめる。期待値は公式の文面から手で数える。

mod common;

use cardsim_core::{Action, Game, Keywords, Phase, Seat, Target};
use cardsim_solve::{Answer, Goal, Next, Plan, Question, solve};

use common::*;

/// (card:10022110)。2コスト1/2。倒すと(card:90021110) が出る。
const COACHWOMAN: u32 = 10022110;
/// (card:90021120)。1コスト2/2のトークン。能力は無い。
const STEEL_KNIGHT: u32 = 90021120;
/// (card:10701310)。4コスト。相手の場のカード1枚を消滅させるスペル。
const TEARS: u32 = 10701310;
/// (card:10012120)。7コスト4/6。【疾走】。超進化すると相手のフォロワーを手札に戻す。
const SELWYN: u32 = 10012120;
/// (card:10763110)。6コスト4/6。【守護】。【ラストワード】で自分のリーダーを3回復。
const DEACON: u32 = 10763110;
/// (card:10062210)。1コストのアミュレット。
const AVIAN_STATUE: u32 = 10062210;
/// (card:10214110)。4コスト2/2。進化すると相手のフォロワー1枚を(card:90011110) に変身させる。
const TITANIA: u32 = 10214110;
/// (card:10564110)。4コスト2/2。【ファンファーレ】で2つの【モード】から1つを選ぶ。
const SOFINA: u32 = 10564110;
/// (card:10524110)。9コスト7/7。自分のターン終了時、進化前なら相手のフォロワーすべてに7ダメージ。
const OLUON: u32 = 10524110;
/// (card:10433112)。相手に置くと、相手のターン開始時にこちらのリーダーへ1ダメージ。
const ELMOTT_CREST: u32 = 10433112;

/// 相手の場のフォロワーを全部いなくする目標の問い。
fn clear_board(game: &Game) -> Question {
    Question::own(game.clone())
        .expect("a question inside a turn")
        .with_goal(Goal::ClearBoard)
}

/// 手順のルートから第1分岐をたどった行動の並び。
fn actions(plan: &Plan) -> Vec<Action> {
    let mut actions = Vec::new();
    let mut node = plan.root();
    loop {
        actions.push(plan.node(node).action);
        match plan.node(node).branches.first().expect("a branch").next {
            Next::Node(next) => node = next,
            Next::Win => return actions,
        }
    }
}

#[test]
fn attacks_that_kill_every_enemy_follower_are_the_shortest_plan() {
    let db = db();
    let mut game = base_game(&db, 41);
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
        &[
            (FAIRY, 1, 1, Keywords::NONE, 0, cardsim_core::Tribes::PIXIE),
            (FAIRY, 1, 1, Keywords::NONE, 0, cardsim_core::Tribes::PIXIE),
        ],
    );
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!("two attacks kill the two followers: {:?}", solution.answer);
    };
    // 1/1どうしの交戦で両方が倒れる。2体を倒すには2回の攻撃が要り、1回では足りない。
    assert_eq!(plan.length(), 2);
    assert_eq!(
        actions(&plan),
        vec![
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
            Action::Attack {
                attacker: 0,
                target: Target::Follower(0),
            },
        ]
    );
}

#[test]
fn a_board_that_cannot_be_cleared_has_no_plan() {
    let db = db();
    let mut game = base_game(&db, 42);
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
            3,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::NONE,
        )],
    );
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    // (card:90011110) の攻撃1回では体力3のフォロワーを倒せず、ほかに手が無い。
    assert!(
        matches!(
            solution.answer,
            Answer::NoWin {
                hidden_branches: false
            }
        ),
        "one point of attack cannot kill a follower with three life: {:?}",
        solution.answer
    );
}

#[test]
fn a_last_words_follower_that_appears_must_also_fall() {
    let db = db();
    // 《文面:10022110》
    // 相手の1/2を倒すと1/1が出るので、それも倒さないと達成にならない。
    let mut game = base_game(&db, 43);
    game.turn = 5;
    set_board(
        &mut game,
        Seat::First,
        &[
            (
                STEEL_KNIGHT,
                2,
                2,
                Keywords::NONE,
                4,
                cardsim_core::Tribes::OFFICER,
            ),
            (FAIRY, 1, 1, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE),
        ],
    );
    set_board(
        &mut game,
        Seat::Second,
        &[(
            COACHWOMAN,
            1,
            2,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::NONE,
        )],
    );
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the knight that the last words summons also falls: {:?}",
            solution.answer
        );
    };
    // 2/2で1/2を倒し、出た1/1を1/1で倒す。2回の攻撃。
    assert_eq!(plan.length(), 2);
}

#[test]
fn a_last_words_follower_that_cannot_fall_leaves_the_board_uncleared() {
    let db = db();
    // (card:10022110) を倒しても、出た(card:90021110) を倒す手が残っていない。
    let mut game = base_game(&db, 44);
    game.turn = 5;
    set_board(
        &mut game,
        Seat::First,
        &[(
            STEEL_KNIGHT,
            2,
            2,
            Keywords::NONE,
            4,
            cardsim_core::Tribes::OFFICER,
        )],
    );
    set_board(
        &mut game,
        Seat::Second,
        &[(
            COACHWOMAN,
            1,
            2,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::NONE,
        )],
    );
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    assert!(
        matches!(
            solution.answer,
            Answer::NoWin {
                hidden_branches: false
            }
        ),
        "the summoned knight is still on the board: {:?}",
        solution.answer
    );
}

#[test]
fn a_banished_follower_leaves_the_board_clear() {
    let db = db();
    // 《文面:10701310》
    let mut game = base_game(&db, 45);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[TEARS]);
    set_board(
        &mut game,
        Seat::Second,
        &[(DEACON, 4, 6, Keywords::WARD, 0, cardsim_core::Tribes::NONE)],
    );
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!("the spell banishes the follower: {:?}", solution.answer);
    };
    // スペルをプレイして対象を選ぶ。対象を選ぶ行動は手順の長さに数えない。
    assert_eq!(plan.length(), 1);
    assert!(matches!(plan.node(plan.root()).action, Action::Play { .. }));
}

#[test]
fn a_returned_follower_leaves_the_board_clear() {
    let db = db();
    // 《文面:10012120》
    // プレイしただけの攻撃力4では体力6のフォロワーを倒せない。
    // 超進化すると【超進化時】の対象はこの1体に決まる [rule:choose.timing] ので、超進化してから攻撃で倒すことはできない。
    // 目標を達成できるのは手札に戻す手だけ。
    let mut game = base_game(&db, 46);
    game.turn = 7;
    // 超進化は先攻の7ターン目から解禁される。
    game.players[Seat::First.index()].turns_taken = 7;
    set_hand(&mut game, Seat::First, &[SELWYN]);
    set_ep(&mut game, Seat::First, 0, 1);
    set_board(
        &mut game,
        Seat::Second,
        &[(DEACON, 4, 6, Keywords::WARD, 0, cardsim_core::Tribes::NONE)],
    );
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the super evolve returns the follower: {:?}",
            solution.answer
        );
    };
    // プレイと超進化の2手。対象を選ぶ行動は手順の長さに数えない。
    assert_eq!(plan.length(), 2);
}

#[test]
fn a_win_counts_as_a_clear_board() {
    let db = db();
    // 相手の場に2/2が残っていて倒し切れないが、リーダーへの攻撃で勝てる。
    let mut game = base_game(&db, 47);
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
            STEEL_KNIGHT,
            2,
            2,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        )],
    );
    set_life(&mut game, Seat::Second, 1);
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!("a win is a clear board: {:?}", solution.answer);
    };
    assert_eq!(plan.length(), 1);
    assert_eq!(
        actions(&plan),
        vec![Action::Attack {
            attacker: 0,
            target: Target::Leader,
        }]
    );
}

#[test]
fn an_enemy_board_without_followers_is_clear_with_no_action() {
    let db = db();
    let mut game = base_game(&db, 48);
    game.turn = 5;
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!("no follower is already clear: {:?}", solution.answer);
    };
    assert_eq!(plan.length(), 0);
    assert!(plan.is_empty());

    // アミュレットは数えない。
    let mut game = base_game(&db, 49);
    game.turn = 5;
    set_amulet(&mut game, Seat::Second, AVIAN_STATUE, 0);
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!("an amulet is not a follower: {:?}", solution.answer);
    };
    assert_eq!(plan.length(), 0);
    assert!(plan.is_empty());
}

#[test]
fn a_transformed_follower_is_still_on_the_board() {
    let db = db();
    // 《文面:10214110》
    // 変身は置き換えなので、相手のフォロワーは場からいなくならない。変身後のフォロワーも倒さないと達成にならない。
    let mut game = base_game(&db, 50);
    game.turn = 5;
    set_ep(&mut game, Seat::First, 1, 0);
    set_board(
        &mut game,
        Seat::First,
        &[(TITANIA, 2, 2, Keywords::NONE, 4, cardsim_core::Tribes::NONE)],
    );
    // (card:10763110) の4/6は2/2の攻撃では倒せない。攻撃より先に進化して変身させる。
    set_board(
        &mut game,
        Seat::Second,
        &[(DEACON, 4, 6, Keywords::WARD, 0, cardsim_core::Tribes::NONE)],
    );
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the fairy that the transform makes must also fall: {:?}",
            solution.answer
        );
    };
    // 進化（変身の対象の選択は数えない）と、1/1になった変身後のフォロワーへの攻撃で2手。
    assert_eq!(plan.length(), 2);
    let actions = actions(&plan);
    assert!(matches!(actions[0], Action::Evolve { unit: 0 }));
    assert_eq!(
        actions.last(),
        Some(&Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        })
    );
}

#[test]
fn a_question_in_the_middle_of_a_choice_is_not_clear_yet() {
    let db = db();
    // 《文面:10564110》
    let mut game = base_game(&db, 51);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[SOFINA]);
    // プレイした直後は【モード】を選ぶ途中で、行動を処理し終えていない。
    game.step(&db, Action::Play { hand: 0 })
        .expect("the fanfare asks for a mode");
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the empty board is clear after the mode is chosen: {:?}",
            solution.answer
        );
    };
    // 【モード】を選ぶ行動（手順の長さに数えない）を処理し終えてから達成になる。
    assert!(
        !plan.is_empty(),
        "the mode is still unchosen: the plan must contain the choice"
    );
    assert!(matches!(plan.node(plan.root()).action, Action::Choose(_)));
}

#[test]
fn a_win_at_the_opponents_turn_start_counts_as_a_clear_board() {
    let db = db();
    // 相手の場の(card:10763110) は倒せないが、相手のターン開始時にクレストの2ダメージで勝てる。
    // フォロワーが残っていても、リーサルと同じ範囲で勝てば達成。
    let mut game = base_game(&db, 53);
    game.turn = 5;
    set_board(
        &mut game,
        Seat::Second,
        &[(DEACON, 4, 6, Keywords::WARD, 0, cardsim_core::Tribes::NONE)],
    );
    set_crest(&mut game, Seat::Second, BURNDNITE_CREST);
    set_life(&mut game, Seat::Second, 2);
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    let Answer::Found(plan) = solution.answer else {
        panic!("the crest wins: {:?}", solution.answer);
    };
    assert_eq!(plan.length(), 1);
    assert_eq!(actions(&plan), vec![Action::EndTurn]);
}

#[test]
fn an_end_of_turn_clear_after_the_turn_is_not_counted() {
    let db = db();
    // 《文面:10524110》
    // 《文面:10433112》
    // ターン終了時の能力で2体とも倒れるが、その局面は相手のターンなので達成と数えない。
    // 相手のターン開始時にこのクレストがこちらのリーダーを倒すので、相手の引きを挟まずに終局する。
    // ターン中の攻撃1回では2体を倒せない。
    let mut game = base_game(&db, 52);
    game.turn = 5;
    set_life(&mut game, Seat::First, 1);
    set_board(
        &mut game,
        Seat::First,
        &[(OLUON, 7, 7, Keywords::NONE, 4, cardsim_core::Tribes::NONE)],
    );
    set_board(
        &mut game,
        Seat::Second,
        &[
            (FAIRY, 1, 1, Keywords::NONE, 0, cardsim_core::Tribes::PIXIE),
            (FAIRY, 1, 1, Keywords::NONE, 0, cardsim_core::Tribes::PIXIE),
        ],
    );
    set_crest(&mut game, Seat::Second, ELMOTT_CREST);
    let solution = solve(&db, &clear_board(&game), |_| true).expect("the position is supported");
    assert!(
        matches!(
            solution.answer,
            Answer::NoWin {
                hidden_branches: false
            }
        ),
        "the board is cleared after the turn ends, not during it: {:?}",
        solution.answer
    );
}
