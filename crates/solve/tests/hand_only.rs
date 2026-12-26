//! 「手札だけの本人」の立場（自分の山札も見えない）で解くことを確かめる。

mod common;

use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect, FusionFilter, Game,
    HideError, Keywords, Phase, Pick, Seat, Tribes, Trigger,
};
use cardsim_solve::{Answer, Next, NodeId, Plan, Question, SolveError, solve};

use common::*;

fn hand_only(game: &Game) -> Question {
    Question::hand_only(game.clone()).expect("a question inside a turn")
}

/// 自分の山札を含む見えない札をランダムに入れ替え、見つけた手順で勝てることを確かめる。
fn replay_on_stuffed_boards(db: &CardDb, question: &Question, plan: &Plan) {
    let pool = filler_pool(db);
    for seed in 0..8 {
        let board = stuffed(question, &pool, seed);
        follow_on(db, board, plan, &format!("board {seed}"));
    }
}

/// (card:10213310) で1枚引き、引いた札を使わずに【コンボ】を進めて(card:10113140) で攻撃する。
#[test]
fn a_win_that_only_needs_the_combo_of_a_draw_is_found() {
    let db = db();
    let mut game = base_game(&db, 5);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[GARDEN, RHINOCEROUS]);
    set_deck(&mut game, Seat::First, &[FORESIGHT, FAIRY]);
    set_life(&mut game, Seat::Second, 2);
    let question = hand_only(&game);
    let solution = solve(&db, &question, |_| true);
    let Answer::Found(plan) = solution.answer else {
        panic!(
            "the combo attack wins whatever is drawn: {:?}",
            solution.answer
        );
    };
    // (card:10213310)、(card:10113140)、攻撃。
    assert_eq!(plan.length(), 3);
    // 引いた札を使う手は合法手から落ちる。
    assert!(solution.hidden_branches > 0);
    assert_find_follows(&db, &question, 3, "the combo of a draw");
    replay_on_stuffed_boards(&db, &question, &plan);
}

/// 引いた札の【疾走】でしか勝てない局面は、その札の中身が見えなければ勝ちと数えない。
#[test]
fn a_win_that_needs_the_drawn_card_is_not_found() {
    let db = db();
    let mut game = base_game(&db, 7);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[FORESIGHT]);
    set_deck(&mut game, Seat::First, &[QUICKBLADER, MARAUDER]);
    set_life(&mut game, Seat::Second, 1);
    assert!(matches!(
        solve(&db, &own(&game), |_| true).answer,
        Answer::Found(_)
    ));
    let solution = solve(&db, &hand_only(&game), |_| true);
    assert_eq!(
        solution.answer,
        Answer::NoWin {
            hidden_branches: true
        }
    );
    assert_find_gives_up(&db, &hand_only(&game), "the drawn card is unseen");
}

/// 手札のフォロワーを素材にする【融合】を持つフォロワー。融合すると、相手のフォロワー1枚と相手のリーダーに1ダメージ。
const FUSER: u32 = 999_301;
/// `FUSER` を手札に加え、1枚引き、相手のリーダーに1ダメージを与えるスペル。
const FUSER_SPELL: u32 = 999_302;

fn fusion_db() -> CardDb {
    let mut db = db();
    let followers = ChoiceFilter::FusionMaterial(FusionFilter::Kind {
        kind: Some(CardKind::Follower),
        class: None,
        tribe: Tribes::NONE,
    });
    db.insert(CardDef {
        id: CardId::new(FUSER),
        name: "test".to_string(),
        kind: CardKind::Follower,
        cost: 5,
        atk: 1,
        life: 1,
        abilities: vec![
            Ability::new(
                Trigger::Fused,
                Effect::Seq(vec![
                    Effect::Damage(EffectTarget::RandomEnemyFollowers(1), 1.into()),
                    Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
                ]),
            )
            .choose(followers, 8),
        ],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(FUSER_SPELL),
        name: "test".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::AddToHand(CardId::new(FUSER), 1.into()),
                Effect::Draw(1.into()),
                Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
            ]),
        )],
        ..Default::default()
    });
    db
}

/// 手順のどこかに「ここで【融合】を終える」があるか。
fn ends_a_fusion(plan: &Plan, node: NodeId) -> bool {
    let node = plan.node(node);
    node.action == Action::Choose(Pick::Done)
        || node.branches.iter().any(|branch| match branch.next {
            Next::Node(next) => ends_a_fusion(plan, next),
            Next::Win => false,
        })
}

/// 引いた札が素材になりうる間は、解く側は「ここで【融合】を終える」を指す。
/// 実際の盤面で引いた札が素材でなければ【融合】は先に終わるので、手順の再生はその手を飛ばす。
#[test]
fn a_fusion_that_already_ended_on_the_real_board_skips_the_done() {
    let db = fusion_db();
    for drawn in [QUICKBLADER, GARDEN] {
        let mut game = base_game(&db, 71);
        game.turn = 5;
        set_hand(&mut game, Seat::First, &[FAIRY, FUSER_SPELL]);
        set_deck(&mut game, Seat::First, &[drawn]);
        game.players[Seat::First.index()].pp = 1;
        let ward = (
            WHITE_FOX,
            1,
            3,
            Keywords::WARD,
            0,
            cardsim_core::Tribes::NONE,
        );
        set_board(&mut game, Seat::Second, &[ward, ward]);
        set_life(&mut game, Seat::Second, 2);
        let question = hand_only(&game);
        let solution = solve(&db, &question, |_| true);
        let Answer::Found(plan) = solution.answer else {
            panic!("the spell and the fusion win: {:?}", solution.answer);
        };
        // スペルと【融合】。素材を選ぶことと終えることは数えない。
        assert_eq!(plan.length(), 2);
        assert!(ends_a_fusion(&plan, plan.root()));
        for seed in 0..8 {
            follow(&db, &question, &plan, seed, &format!("drawn card {drawn}"));
        }
    }
}

/// 中身を抜けない局面は、問いを作るときに断る。
#[test]
fn a_question_whose_cards_cannot_be_hidden_is_refused() {
    let db = db();
    let mut game = base_game(&db, 72);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[DRAGONEWT_CRUSH]);
    set_deck(&mut game, Seat::First, &[FAIRY, FAIRY]);
    let fox = (
        WHITE_FOX,
        1,
        3,
        Keywords::WARD,
        0,
        cardsim_core::Tribes::NONE,
    );
    set_board(&mut game, Seat::Second, &[fox, fox]);
    let play = game
        .legal_actions(&db)
        .into_iter()
        .find(|action| matches!(action, Action::Play { .. }))
        .expect("the spell can be played");
    game.step(&db, play).expect("the spell");
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    // 選択済みの札のIDに自分の山札の札のIDを指定する。選択の途中なので、その札の中身は抜けない。
    let id = game.players[Seat::First.index()]
        .deck
        .iter()
        .next()
        .expect("a card in the deck")
        .id;
    game.pending.as_mut().expect("a choice").slots[0]
        .picked
        .push(id);
    assert!(Question::own(game.clone()).is_ok());
    assert_eq!(
        Question::hand_only(game).err(),
        Some(SolveError::Unhideable(HideError::Pending(id)))
    );
}
