#![expect(
    dead_code,
    reason = "the shared test helpers are not used by every test binary"
)]

//! 自作のカードを使う対局と、再生用に手で組み立てた1手。
//!
//! 時間の期待値は、出来事の長さを手で足した数（ミリ秒）で書く。長さの表の定数は読まない。

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use cardsim_app::{
    Action, AgentKind, AgentRecord, BoardCardView, BoardStats, BoardView, CardId, CardKind, Cards,
    Class, CrestView, Declaration, Evolution, FaceView, GameSetup, HandCardView, HandView,
    InstanceId, Keywords, Match, MomentEvent, MomentView, MoveOrigin, PlayerRecord, ReplayMove,
    Seat, SeatClass, Session, Stage, StageKind, Visibility,
};
use cardsim_eumenides::{GreedyAgent, GreedyConfig};
use cardsim_gui_playback::{
    Amount, Director, Gap, Motion, PlayState, Playback, Policy, Speed, Stance, Wake,
};

/// 両方の手札が見える。
pub(crate) const OPEN: Visibility = Visibility {
    hand_face_up: [true, true],
};
/// 先攻の手札だけが見える。
pub(crate) const FIRST_ONLY: Visibility = Visibility {
    hand_face_up: [true, false],
};

pub(crate) fn test_cards() -> Arc<Cards> {
    let db = cardsim_testcards::db();
    let catalog = cardsim_testcards::catalog_of(&db);
    let table = cardsim_testcards::table_of(&db);
    Arc::new(Cards::from_parts(db, catalog, table))
}

fn player(class: Class, agent: &str) -> PlayerRecord {
    PlayerRecord::new(None, SeatClass::Class(class), AgentRecord::new(agent))
}

/// 自作のデッキの40枚。
pub(crate) fn test_deck(index: usize) -> Vec<CardId> {
    cardsim_testcards::decks()[index]
        .cards
        .iter()
        .flat_map(|&(id, count)| std::iter::repeat_n(id, count))
        .collect()
}

pub(crate) fn session_of(
    cards: &Cards,
    decks: [Vec<CardId>; 2],
    agents: [&str; 2],
    seed: u64,
) -> Session {
    let players = [
        player(Class::Sword, agents[0]),
        player(Class::Dragon, agents[1]),
    ];
    Session::start(cards, GameSetup::new(seed, decks, players)).expect("the test decks are valid")
}

pub(crate) fn match_of(cards: &Arc<Cards>, agents: [&str; 2], seed: u64) -> Match {
    let session = session_of(cards, [test_deck(0), test_deck(1)], agents, seed);
    Match::from_session(cards.clone(), session, AgentKind::Greedy, seed)
}

/// 両方の席がマリガンを終えた、人どうしの対局。
pub(crate) fn human_match(cards: &Arc<Cards>, seed: u64) -> Match {
    let mut matched = match_of(cards, ["human", "human"], seed);
    assert!(matched.apply(Action::Mulligan { swap: 0 }));
    assert!(matched.apply(Action::Mulligan { swap: 0 }));
    matched
}

/// 場が空で、両方の手札が表の盤面。
pub(crate) fn base_board() -> BoardView {
    let cards = test_cards();
    let matched = human_match(&cards, 1);
    matched.cards().board(matched.session(), OPEN)
}

pub(crate) fn follower(id: u32) -> BoardCardView {
    BoardCardView {
        slot: 0,
        instance: InstanceId(id),
        id: CardId::new(1),
        name: String::new(),
        image_key: None,
        class: None,
        evolution: Evolution::None,
        keywords: Keywords::default(),
        is_follower: true,
        kind: CardKind::Follower,
        stats: BoardStats {
            atk: 1,
            life: 1,
            max_life: 1,
            cost: 1,
            printed_cost: 1,
            printed_atk: 1,
            printed_life: 1,
        },
        countdown: None,
        sigils: 0,
        has_sigils: false,
        sigil_kind: None,
        info: None,
        counts: Vec::new(),
    }
}

/// `seat` の場を、個体 `ids` のフォロワーにした盤面。
pub(crate) fn with_field(mut board: BoardView, seat: Seat, ids: &[u32]) -> BoardView {
    board.seats[seat.index()].board = ids
        .iter()
        .enumerate()
        .map(|(slot, &id)| BoardCardView {
            slot,
            ..follower(id)
        })
        .collect();
    board
}

pub(crate) fn with_crest(mut board: BoardView, seat: Seat, id: u32, card: CardId) -> BoardView {
    board.seats[seat.index()].crests.push(CrestView {
        instance: InstanceId(id),
        card,
        name: String::new(),
        face: FaceView {
            image_key: None,
            x: 0,
            y: 0,
            diameter: 1,
        },
        giver: None,
        countdown: None,
        counts: Vec::new(),
    });
    board
}

/// `seat` の手札に表の札を1枚足した盤面。
pub(crate) fn with_card(mut board: BoardView, seat: Seat, card: CardId) -> BoardView {
    let view = &mut board.seats[seat.index()];
    view.hand.push(HandView::FaceUp(HandCardView {
        instance: cardsim_app::InstanceId(0),
        id: card,
        name: String::new(),
        image_key: None,
        class: None,
        stats: None,
        info: None,
        counts: Vec::new(),
    }));
    view.hand_len += 1;
    board
}

/// `seat` の手札を裏にした盤面。
pub(crate) fn face_down(mut board: BoardView, seat: Seat) -> BoardView {
    let view = &mut board.seats[seat.index()];
    view.hand = vec![HandView::Hidden; view.hand_len];
    board
}

pub(crate) fn moment(event: MomentEvent, board: &BoardView) -> MomentView {
    MomentView {
        event,
        stage: None,
        board: board.clone(),
    }
}

/// 同時の印が付いた経過。
pub(crate) fn staged(
    event: MomentEvent,
    kind: StageKind,
    first: bool,
    board: &BoardView,
) -> MomentView {
    MomentView {
        stage: Some(Stage { kind, first }),
        ..moment(event, board)
    }
}

/// `start` から `moments` をたどる手。人の入力とは扱わず、最後の経過の盤面を手の終わりの盤面とする。
pub(crate) fn replay(start: &BoardView, moments: Vec<MomentView>) -> ReplayMove {
    ReplayMove {
        start: start.clone(),
        declaration: None,
        chosen: Vec::new(),
        has_moments: !moments.is_empty(),
        end: moments
            .last()
            .map_or_else(|| start.clone(), |moment| moment.board.clone()),
        moments,
        origin: MoveOrigin::Other,
        visibility: OPEN,
    }
}

pub(crate) fn declared(mut replay: ReplayMove, declaration: Declaration) -> ReplayMove {
    replay.declaration = Some(declaration);
    replay
}

pub(crate) fn input(mut replay: ReplayMove) -> ReplayMove {
    replay.origin = MoveOrigin::Input;
    replay
}

pub(crate) fn policy(amount: Amount, gap: Gap) -> Policy {
    Policy {
        amount,
        gap,
        speed: Speed::One,
        skip: true,
    }
}

pub(crate) fn full() -> Policy {
    policy(Amount::Full, Gap::Normal)
}

pub(crate) fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

/// 1ミリ秒ずつ進めて記録した盤面の切り替え時刻と、手・間・動きの終了時刻（ミリ秒）。
#[derive(Debug)]
pub(crate) struct Run {
    pub boards: Vec<(u64, usize)>,
    pub caught: u64,
    pub gap: u64,
    pub motions: u64,
}

pub(crate) fn run(mut playback: Playback) -> Run {
    let mut boards = vec![(0, playback.board_number())];
    let (mut caught, mut gap, mut motions) = (None, None, None);
    for at in 0..30_000 {
        if at > 0 {
            playback.advance(ms(1));
        }
        let number = playback.board_number();
        if boards.last().is_some_and(|&(_, last)| last != number) {
            boards.push((at, number));
        }
        if playback.caught() {
            caught.get_or_insert(at);
        }
        if playback.gap_over() {
            gap.get_or_insert(at);
        }
        if playback.motions_done() {
            motions.get_or_insert(at);
        }
        if caught.is_some() && gap.is_some() && motions.is_some() {
            break;
        }
    }
    Run {
        boards,
        caught: caught.expect("the move reaches its end"),
        gap: gap.expect("the gap ends"),
        motions: motions.expect("the motions end"),
    }
}

/// `at` ミリ秒後の再生。
pub(crate) fn at(mut playback: Playback, at: u64) -> Playback {
    playback.advance(ms(at));
    playback
}

/// 画面に渡す再生状態と操作の可否。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shot {
    pub board: BoardView,
    pub stance: Option<Stance>,
    pub motions: Vec<Motion>,
    pub state: PlayState,
    pub gap_left: bool,
    pub wake: Wake,
    pub operable: bool,
    pub can_forward: bool,
}

pub(crate) fn shot(director: &Director, m: &Match) -> Shot {
    let frame = director.frame();
    Shot {
        board: frame.board.clone(),
        stance: frame.stance,
        motions: frame.motions,
        state: frame.state,
        gap_left: frame.gap_left,
        wake: director.wake(m),
        operable: director.operable(m),
        can_forward: director.can_forward(m),
    }
}

pub(crate) fn director(m: &Match, policy: Policy) -> Director {
    Director::new(m, OPEN, policy, 7)
}

/// 起こさなくてよくなるまで、10ミリ秒ずつ進める。
pub(crate) fn settle(director: &mut Director, m: &mut Match) {
    for _ in 0..100_000 {
        if director.wake(m) == Wake::Idle {
            return;
        }
        director.advance(m, ms(10));
    }
    panic!("the playback never becomes idle");
}

pub(crate) fn end_turn(director: &mut Director, m: &mut Match) -> bool {
    director.operate(m, |m| m.apply(Action::EndTurn))
}

/// `n` 回ターンを終えて、演出が終わった人どうしの対局と、そのまとめ役。
pub(crate) fn after_turns(cards: &Arc<Cards>, n: usize) -> (Match, Director) {
    let mut m = human_match(cards, 5);
    let mut director = director(&m, full());
    for _ in 0..n {
        assert!(end_turn(&mut director, &mut m));
        settle(&mut director, &mut m);
    }
    (m, director)
}

/// テスト用の対局を指すエージェント。見えない情報の候補を1つに絞る。
pub(crate) fn greedy_agent(seed: u64) -> GreedyAgent {
    GreedyAgent::with_config(
        seed,
        GreedyConfig {
            candidates: 1,
            ..GreedyConfig::default()
        },
    )
}

/// 貪欲法で `session` を終局まで進める。
pub(crate) fn played_out(cards: &Cards, session: Session, seed: u64) -> Session {
    let mut session = session;
    let mut agent = greedy_agent(seed);
    while !session.is_over() {
        session
            .step_agent(cards, &mut agent)
            .expect("the agent acts");
    }
    session
}

/// CPU同士の対局の開始から終局までの履歴。
pub(crate) fn finished_session(cards: &Cards, seed: u64) -> Session {
    let session = session_of(
        cards,
        [test_deck(0), test_deck(1)],
        ["greedy", "greedy"],
        seed,
    );
    played_out(cards, session, seed)
}

/// 終局まで進めたCPU同士の対局。
pub(crate) fn finished_game(cards: &Arc<Cards>, seed: u64) -> Match {
    let session = finished_session(cards, seed);
    Match::from_session(cards.clone(), session, AgentKind::Greedy, seed)
}

/// `at` ミリ秒後に出ている動きの名前。数字の大きさや対象は `motions()` で見る。
pub(crate) fn kinds(playback: &Playback) -> BTreeSet<String> {
    playback
        .motions()
        .iter()
        .map(|motion| {
            let name = format!("{:?}", motion.kind);
            name.split([' ', '{'])
                .next()
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}
