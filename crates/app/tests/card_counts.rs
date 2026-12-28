//! カードが読む数の行と対局中の集計。
//!
//! 期待値はカードの文面と手計算に基づく。

use cardsim_app::{BoardView, Cards, CountKind, CountRow, HandView, Labels, SeatView, Visibility};
use cardsim_core::effect::{Event, Target, TurnSide};
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Cond, Effect, Game, Held,
    InstanceId, Phase, ReserveCard, Seat, SigilKind, Tribes, Trigger, Value, Watch,
};

mod common;

const FAIRY: u32 = 90011110;
/// (card:10424120)
const SIETE: u32 = 10424120;
/// (card:10931110)
const IMMERSIVE_SUBJECT: u32 = 10931110;
/// (card:10773310)
const TELEPORT_SLASH: u32 = 10773310;
/// (card:10724110)
const GILDARIA: u32 = 10724110;
/// (card:10131320)
const STORM_BLAST: u32 = 10131320;
/// (card:10513310)
const INSECT_BLOSSOM: u32 = 10513310;
/// (card:10844110)
const DRAKE_ALZARD: u32 = 10844110;
/// (card:10903210)
const AZVOLT: u32 = 10903210;
/// (card:10114130)
const AMATSU: u32 = 10114130;
/// (card:10811110)
const MARLON: u32 = 10811110;
/// (card:10111130)
const FAIRY_BEAST: u32 = 10111130;
/// (card:10761120)
const BROAD_MISSIONARY: u32 = 10761120;
/// (card:10324110)
const SYNTHESIZE: u32 = 10324110;
/// 能力の無いフォロワー（(card:10422120)、3コスト5/4）。
const BIG_FOLLOWER: u32 = 10422120;

/// 先攻のメインフェイズ。両者の手札と場は空で、デッキは(card:90011110)だけ。
fn game(cards: &Cards) -> Game {
    let deck = || vec![CardId::new(FAIRY); 40];
    let mut game = Game::new(cards.db(), [deck(), deck()], 1).expect("the decks are valid");
    for _ in 0..2 {
        game.step(cards.db(), Action::Mulligan { swap: 0 })
            .expect("a mulligan");
    }
    for seat in [Seat::First, Seat::Second] {
        let player = &mut game.players[seat.index()];
        player.hand.clear();
        player.pp = 10;
        player.max_pp = 10;
    }
    assert_eq!(game.phase, Phase::Main(Seat::First));
    game
}

/// `seat` の手札の末尾に `card` を足し、そのIDを返す。
fn give(game: &mut Game, seat: Seat, card: u32) -> InstanceId {
    let id = game.alloc_id();
    game.players[seat.index()]
        .hand
        .push(ReserveCard::new(id, CardId::new(card)));
    id
}

/// 先攻の手札の `id` をプレイする。
fn play(cards: &Cards, game: &mut Game, id: InstanceId) {
    let hand = game
        .player(Seat::First)
        .hand
        .iter()
        .position(|card| card.id == id)
        .expect("the card is in the hand");
    game.step(cards.db(), Action::Play { hand })
        .expect("the card can be played");
}

/// `seat` を一時的に手番にして `card` をプレイし、場の枠番号を返す。プレイ後のPPは10にする。
fn put_on_board(cards: &Cards, game: &mut Game, seat: Seat, card: u32) -> usize {
    let phase = game.phase;
    let hand = std::mem::take(&mut game.players[seat.index()].hand);
    game.phase = Phase::Main(seat);
    let id = give(game, seat, card);
    let at = game.player(seat).board.len();
    let index = game
        .player(seat)
        .hand
        .iter()
        .position(|c| c.id == id)
        .expect("the card was given");
    game.step(cards.db(), Action::Play { hand: index })
        .expect("the card can be played");
    game.players[seat.index()].pp = 10;
    game.players[seat.index()].hand = hand;
    game.phase = phase;
    at
}

fn view(cards: &Cards, game: &Game, visibility: Visibility) -> BoardView {
    BoardView::build(game, cards.db(), cards.catalog(), visibility)
}

fn open() -> Visibility {
    Visibility {
        hand_face_up: [true; 2],
    }
}

/// 画面に出す名前と値の組。
fn text(rows: &[CountRow]) -> Vec<(String, String)> {
    rows.iter()
        .map(|row| {
            (
                Labels::JA.count_row_name(row),
                Labels::JA.count_row_value(row),
            )
        })
        .collect()
}

/// 表の手札の `index` 番の行。
fn face_up_rows(seat: &SeatView, index: usize) -> &[CountRow] {
    match &seat.hand[index] {
        HandView::FaceUp(card) => &card.counts,
        HandView::Hidden => panic!("the card is face down"),
    }
}

/// 先攻の手札の `index` 番の行。
fn hand_rows(cards: &Cards, game: &Game, index: usize) -> Vec<(String, String)> {
    text(face_up_rows(
        view(cards, game, open()).seat(Seat::First),
        index,
    ))
}

fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    rows.iter()
        .map(|&(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

/// 1枚だけを手札に持つ盤面を `set` で整えて、そのカードの行を読む。
fn rows_of(cards: &Cards, card: u32, set: impl FnOnce(&mut Game)) -> Vec<(String, String)> {
    let mut game = game(cards);
    give(&mut game, Seat::First, card);
    set(&mut game);
    hand_rows(cards, &game, 0)
}

#[test]
fn the_cards_of_the_mock_show_the_rows_of_the_mock() {
    let cards = common::table_cards(None);
    let first = Seat::First.index();

    assert_eq!(
        rows_of(&cards, SIETE, |g| g.players[first].turns_taken = 12),
        pairs(&[("奥義", "12/10"), ("解放奥義", "12/15")])
    );
    assert_eq!(
        rows_of(&cards, IMMERSIVE_SUBJECT, |g| {
            g.players[first].tally.entered_by_card = vec![(CardId::new(IMMERSIVE_SUBJECT), 4)];
        }),
        pairs(&[("場に出た同名カードの数", "4/5")])
    );
    assert_eq!(
        rows_of(&cards, TELEPORT_SLASH, |g| {
            g.players[first].tally.artifacts_entered =
                vec![CardId::new(90071210), CardId::new(90071220)];
        }),
        pairs(&[("X（アーティファクトの種類）", "2")])
    );
    assert_eq!(
        rows_of(&cards, GILDARIA, |g| {
            g.players[first].tally.followers_entered = 13;
        }),
        pairs(&[("連携", "13/20")])
    );
    let mut blast = game(&cards);
    give(&mut blast, Seat::First, STORM_BLAST);
    let mut state = blast.players[first].hand[0].state().clone();
    state.spellboosts = 4;
    state.x_raised = 4;
    let id = blast.players[first].hand[0].id;
    blast.players[first].hand[0] = ReserveCard::with_state(id, CardId::new(STORM_BLAST), state);
    assert_eq!(
        hand_rows(&cards, &blast, 0),
        pairs(&[("スペルブースト", "4回"), ("X", "6")])
    );
    assert_eq!(
        rows_of(&cards, INSECT_BLOSSOM, |g| g.players[first].combo = 2),
        pairs(&[("X（今プレイすると）", "3")])
    );
    assert_eq!(
        rows_of(&cards, DRAKE_ALZARD, |g| {
            g.players[first].tally.entered_by_card = vec![(CardId::new(DRAKE_ALZARD), 1)];
        }),
        pairs(&[("X（場に出た同名カードの数）", "1/2")])
    );
    let mut jail = game(&cards);
    give(&mut jail, Seat::First, AZVOLT);
    jail.players[first].tally.played_original_costs =
        [1u16, 2, 3, 4, 5, 8].iter().fold(0, |set, n| set | 1 << n);
    assert_eq!(
        hand_rows(&cards, &jail, 0),
        pairs(&[("プレイした元のコスト", "6/8")])
    );
    let rows = face_up_rows(view(&cards, &jail, open()).seat(Seat::First), 0).to_vec();
    let CountKind::PlayedOriginalCosts { wanted, played } = rows[0].kind else {
        panic!("the row is about played costs: {rows:?}");
    };
    assert_eq!(wanted, 0b1_1111_1110);
    assert_eq!(played, 0b1_0011_1110, "6 and 7 are not played");
}

#[test]
fn a_goal_row_shows_the_next_goal_and_then_the_largest() {
    let cards = common::table_cards(None);
    let first = Seat::First.index();
    let at = |entered| {
        rows_of(&cards, DRAKE_ALZARD, |g| {
            g.players[first].tally.entered_by_card = vec![(CardId::new(DRAKE_ALZARD), entered)];
        })
    };
    assert_eq!(at(0), pairs(&[("X（場に出た同名カードの数）", "0/2")]));
    assert_eq!(at(3), pairs(&[("X（場に出た同名カードの数）", "3/2")]));
}

/// Xの行には、条件が指定する増加分に初期値を足して目標値を表示する。
#[test]
fn a_spellboost_condition_is_a_goal_of_x() {
    let cards = common::table_cards(None);
    let boosted = |db: &CardDb, card: CardId, spellboosts: u8| {
        let mut game = game(&cards);
        let id = give(&mut game, Seat::First, 10131320);
        let mut state = game.players[Seat::First.index()].hand[0].state().clone();
        state.spellboosts = spellboosts;
        state.x_raised = spellboosts;
        game.players[Seat::First.index()].hand[0] = ReserveCard::with_state(id, card, state);
        let view = BoardView::build(&game, db, cards.catalog(), open());
        text(face_up_rows(view.seat(Seat::First), 0))
    };
    // (card:10834110)：条件は10と20で、Xは0から始まる。
    let tetra = CardId::new(10834110);
    assert_eq!(
        boosted(cards.db(), tetra, 4),
        pairs(&[("スペルブースト", "4回"), ("X", "4/10")])
    );
    assert_eq!(
        boosted(cards.db(), tetra, 12),
        pairs(&[("スペルブースト", "12回"), ("X", "12/20")])
    );
    // Xの初期値が2、条件がスペルブースト3回のテスト用カード。
    let test_card = CardId::new(999_999);
    let mut db = cards.db().clone();
    db.insert(CardDef {
        id: test_card,
        kind: CardKind::Spell,
        has_spellboost: true,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Damage(Target::EnemyLeader, Value::XFrom(2)),
                Effect::If(
                    Cond::XRaisedAtLeast(3),
                    Box::new(Effect::Draw(Value::Const(1))),
                ),
            ]),
        )],
        ..Default::default()
    });
    assert_eq!(
        boosted(&db, test_card, 1),
        pairs(&[("スペルブースト", "1回"), ("X", "3/5")])
    );
}
#[test]
fn a_value_moved_by_an_earlier_step_of_the_same_ability_has_no_row() {
    let cards = common::table_cards(None);
    assert_eq!(rows_of(&cards, FAIRY_BEAST, |_| {}), pairs(&[]));
}

/// 前の段が印を増やすとアミュレットが場に出ることがあり、アミュレットを破壊すると印が減ることがある。
/// 相手の場のフォロワーを破壊する段は、自分の印を動かさない。
#[test]
fn sigil_steps_move_the_board_count_and_leaving_amulets_move_the_sigils() {
    let cards = common::table_cards(None);
    let rows = |steps: Vec<Effect>| {
        let test_card = CardId::new(999_990);
        let mut db = cards.db().clone();
        db.insert(CardDef {
            id: test_card,
            kind: CardKind::Spell,
            abilities: vec![Ability::new(Trigger::Spell, Effect::Seq(steps))],
            ..Default::default()
        });
        let mut game = game(&cards);
        give(&mut game, Seat::First, test_card.raw());
        let view = BoardView::build(&game, &db, cards.catalog(), open());
        face_up_rows(view.seat(Seat::First), 0).len()
    };
    let hit = |value: Value| Effect::Damage(Target::EnemyLeader, value);
    let others = || hit(Value::OtherAllyCardCount);
    let sigils = || hit(Value::AllySigils(SigilKind::EarthSigil));

    assert_eq!(rows(vec![others()]), 1);
    let add = Effect::AddEarthSigils {
        token: CardId::new(90031210),
        count: 1,
    };
    assert_eq!(rows(vec![add, others()]), 0);

    for leave in [Effect::Destroy, Effect::Banish, Effect::ReturnToHand] {
        assert_eq!(rows(vec![leave(Target::AllyAmulets), sigils()]), 0);
        assert_eq!(rows(vec![leave(Target::EnemyFollowers), sigils()]), 1);
    }
}

/// 前の段が印のアミュレットを出すか、タイプを与えるなら、今の印やタイプの数は答えにならない。
#[test]
fn a_summon_moves_the_sigils_and_a_granted_tribe_moves_the_tribe_count() {
    let cards = common::table_cards(None);
    let rows = |steps: Vec<Effect>| {
        let test_card = CardId::new(999_995);
        let mut db = cards.db().clone();
        db.insert(CardDef {
            id: test_card,
            kind: CardKind::Spell,
            abilities: vec![Ability::new(Trigger::Spell, Effect::Seq(steps))],
            ..Default::default()
        });
        let mut game = game(&cards);
        give(&mut game, Seat::First, test_card.raw());
        let view = BoardView::build(&game, &db, cards.catalog(), open());
        face_up_rows(view.seat(Seat::First), 0).len()
    };
    let sigils = || {
        Effect::Damage(
            Target::EnemyLeader,
            Value::AllySigils(SigilKind::EarthSigil),
        )
    };
    assert_eq!(rows(vec![sigils()]), 1);
    let summon = Effect::Summon(CardId::new(FAIRY), Value::Const(1));
    assert_eq!(rows(vec![summon, sigils()]), 0);

    let pixies = || {
        Effect::Damage(
            Target::EnemyLeader,
            Value::AllyFollowerCountOfTribe(Tribes::PIXIE),
        )
    };
    assert_eq!(rows(vec![pixies()]), 1);
    let grant = Effect::GrantTribes(Target::AllyFollowers, Tribes::PIXIE);
    assert_eq!(rows(vec![grant, pixies()]), 0);
}

/// 融合の条件が1種類以上でも、Xには融合した種類の実数を表示する。
#[test]
fn a_fused_count_read_as_x_is_not_cut_to_one() {
    let cards = common::table_cards(None);
    let test_card = CardId::new(999_994);
    let mut db = cards.db().clone();
    db.insert(CardDef {
        id: test_card,
        kind: CardKind::Spell,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Damage(Target::EnemyLeader, Value::FusedKinds),
                Effect::If(
                    Cond::FusedKindsAtLeast(1),
                    Box::new(Effect::Draw(Value::Const(1))),
                ),
            ]),
        )],
        ..Default::default()
    });
    let mut game = game(&cards);
    let id = give(&mut game, Seat::First, test_card.raw());
    let hand = &mut game.players[Seat::First.index()].hand;
    let mut state = hand[0].state().clone();
    state.fused = vec![CardId::new(1), CardId::new(2), CardId::new(3)];
    hand[0] = ReserveCard::with_state(id, test_card, state);
    let view = BoardView::build(&game, &db, cards.catalog(), open());
    assert_eq!(
        text(face_up_rows(view.seat(Seat::First), 0)),
        pairs(&[("X（融合）", "3/1")])
    );
}

#[test]
fn an_earlier_step_that_cannot_reach_the_own_board_keeps_the_row() {
    let cards = common::table_cards(None);
    let mut game = game(&cards);
    // (card:10723310)：相手のフォロワーを選んでから、自分のフォロワーの数のダメージ。
    give(&mut game, Seat::First, 10723310);
    put_on_board(&cards, &mut game, Seat::First, FAIRY);
    game.players[Seat::First.index()].tally.followers_entered = 10;
    assert_eq!(
        hand_rows(&cards, &game, 0),
        pairs(&[("連携", "10/10"), ("X（今プレイすると）", "1")])
    );
}

/// 手札の枚数を読む値は、プレイしたカードを除いた手札で数える。
#[test]
fn the_value_shown_before_playing_is_what_playing_does() {
    let cards = common::table_cards(None);
    let first = Seat::First.index();

    // 【コンボ】：引く枚数。
    let mut board = game(&cards);
    let blossom = give(&mut board, Seat::First, INSECT_BLOSSOM);
    board.players[first].combo = 2;
    assert_eq!(
        hand_rows(&cards, &board, 0),
        pairs(&[("X（今プレイすると）", "3")])
    );
    let drawn_before = board.players[first].deck.len();
    play(&cards, &mut board, blossom);
    assert_eq!(drawn_before - board.players[first].deck.len(), 3);

    // 手札の妖精フォロワーの数：攻撃力と体力の増加量。
    let mut board = game(&cards);
    let amatsu = give(&mut board, Seat::First, AMATSU);
    give(&mut board, Seat::First, FAIRY);
    give(&mut board, Seat::First, FAIRY);
    assert_eq!(
        hand_rows(&cards, &board, 0),
        pairs(&[("X（今プレイすると）", "2")])
    );
    play(&cards, &mut board, amatsu);
    let unit = &board.players[first].board[0];
    assert_eq!((unit.atk, unit.life), (2 + 2, 2 + 2));

    // 場のフォロワーの数の差（自分の場にはこのカード自身も含む）：破壊する相手のフォロワーの数。
    let mut board = game(&cards);
    for _ in 0..4 {
        put_on_board(&cards, &mut board, Seat::Second, BIG_FOLLOWER);
    }
    put_on_board(&cards, &mut board, Seat::First, FAIRY);
    let marlon = give(&mut board, Seat::First, MARLON);
    let enemies = board.players[Seat::Second.index()].board.len();
    let allies = board.players[first].board.len();
    let expected = enemies as i32 - (allies as i32 + 1);
    assert!(expected > 0, "{enemies} enemies and {allies} allies");
    assert_eq!(
        hand_rows(&cards, &board, 0),
        vec![("X（今プレイすると）".to_string(), expected.to_string())]
    );
    play(&cards, &mut board, marlon);
    assert_eq!(
        enemies - board.players[Seat::Second.index()].board.len(),
        expected as usize
    );
}

#[test]
fn a_full_board_is_counted_without_the_played_card() {
    let cards = common::table_cards(None);
    let mut board = game(&cards);
    for _ in 0..5 {
        put_on_board(&cards, &mut board, Seat::First, FAIRY);
        put_on_board(&cards, &mut board, Seat::Second, BIG_FOLLOWER);
    }
    give(&mut board, Seat::First, MARLON);
    let enemies = board.players[Seat::Second.index()].board.len() as i32;
    let allies = board.players[Seat::First.index()].board.len() as i32;
    assert_eq!(allies, 5);
    assert_eq!(
        hand_rows(&cards, &board, 0),
        vec![(
            "X（今プレイすると）".to_string(),
            (enemies - allies).to_string()
        )]
    );
}

/// 場がいっぱいで置けなくても、「これ」の値はプレイするカードから読む。
#[test]
fn a_full_board_still_reads_the_played_card_itself() {
    let cards = common::table_cards(None);
    // (card:10713110)：【ファンファーレ】のXは攻撃力で、攻撃力は3。
    for allies in [0, 5] {
        assert_eq!(
            rows_of(&cards, 10713110, |g| {
                for _ in 0..allies {
                    put_on_board(&cards, g, Seat::First, FAIRY);
                }
            }),
            pairs(&[("X（これの攻撃力）", "3")]),
            "{allies} allies"
        );
    }

    // 体力・カウントと、攻撃力と体力の比較も、場が埋まっているときに確かめる。
    let low = CardId::new(999_993);
    let high = CardId::new(999_992);
    let amulet = CardId::new(999_991);
    let mut db = cards.db().clone();
    for (id, atk, life) in [(low, 2, 5), (high, 6, 5)] {
        db.insert(CardDef {
            id,
            kind: CardKind::Follower,
            atk,
            life,
            ..Default::default()
        });
    }
    db.insert(CardDef {
        id: amulet,
        kind: CardKind::Amulet,
        countdown: Some(3),
        ..Default::default()
    });
    let holds = |cond: Cond| {
        Value::If(
            Box::new(cond),
            Box::new(Value::Const(1)),
            Box::new(Value::Const(0)),
        )
    };
    let mut board = game(&cards);
    for _ in 0..5 {
        put_on_board(&cards, &mut board, Seat::First, FAIRY);
    }
    let [low, high, amulet] =
        [low, high, amulet].map(|card| give(&mut board, Seat::First, card.raw()));
    let before = board.state_hash();
    for (card, value, expected) in [
        (low, Value::ThisLife, 5),
        (low, holds(Cond::ThisLifeAtMost(5)), 1),
        (low, holds(Cond::ThisAtkLessThanLife), 1),
        (low, holds(Cond::ThisAtkGreaterThanLife), 0),
        (high, holds(Cond::ThisAtkGreaterThanLife), 1),
        (amulet, Value::ThisCountdown, 3),
        (low, Value::AllyFollowerCount, 5),
    ] {
        assert_eq!(
            board.play_value(&db, Seat::First, card, &value),
            Some(expected),
            "{value:?}"
        );
    }
    assert_eq!(board.state_hash(), before);
}

/// プレイによって変わり【ファンファーレ】だけが読む数は、場に出たカードには表示しない。クレストが読む数は表示する。
#[test]
fn a_card_on_the_board_drops_the_numbers_only_its_fanfare_reads() {
    let cards = common::table_cards(None);
    let mut board = game(&cards);
    // (card:10113140)：【ファンファーレ】が【コンボ】を読む。
    let rhinoceros = give(&mut board, Seat::First, 10113140);
    assert_eq!(
        hand_rows(&cards, &board, 0),
        pairs(&[("X（今プレイすると）", "1")])
    );
    play(&cards, &mut board, rhinoceros);
    // (card:10364122)：Xはクレストの数。
    let crest = board.alloc_id();
    board.players[Seat::First.index()]
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id: crest,
            card: CardId::new(10364122),
            countdown: None,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
    let view = view(&cards, &board, open());
    let seat = view.seat(Seat::First);
    assert_eq!(seat.board.len(), 1);
    assert_eq!(seat.board[0].counts, []);
    assert_eq!(
        text(&seat.crests[0].counts),
        pairs(&[("X（クレストの数）", "1")])
    );
}

/// 自身が場に出たときにだけ同名カードの数を読むカードと、すでに3枚が場に出た場合の手札の表示。
/// (card:10931110) は「これが場に出たとき」、(card:10844110) は【ファンファーレ】で読む。
const ENTRY_COUNTERS: [(u32, (&str, &str)); 2] = [
    (IMMERSIVE_SUBJECT, ("場に出た同名カードの数", "3/5")),
    (DRAKE_ALZARD, ("X（場に出た同名カードの数）", "3/2")),
];

#[test]
fn a_same_name_count_of_an_entry_ability_is_dropped_once_the_card_is_on_the_board() {
    let cards = common::table_cards(None);
    for (card, hand_row) in ENTRY_COUNTERS {
        let mut board = game(&cards);
        board.players[Seat::First.index()].tally.entered_by_card = vec![(CardId::new(card), 3)];
        let id = give(&mut board, Seat::First, card);
        assert_eq!(hand_rows(&cards, &board, 0), pairs(&[hand_row]), "{card}");
        play(&cards, &mut board, id);
        assert_eq!(
            board_rows(cards.db(), &cards, &board, 0),
            pairs(&[]),
            "{card}"
        );
    }
}

/// 変身は場に出た回数に含まれない。ほかに同名カードが場に出ていなければ、自身の分を引くと-1になる [rule:transform.no-enter]。
#[test]
fn a_card_transformed_into_an_entry_counter_has_no_same_name_row() {
    let cards = common::table_cards(None);
    let spell = CardId::new(999_989);
    for (card, _) in ENTRY_COUNTERS {
        let mut db = cards.db().clone();
        db.insert(CardDef {
            id: spell,
            kind: CardKind::Spell,
            abilities: vec![Ability::new(
                Trigger::Spell,
                Effect::Transform(Target::AllyFollowers, CardId::new(card)),
            )],
            ..Default::default()
        });
        let mut board = game(&cards);
        let slot = put_on_board(&cards, &mut board, Seat::First, FAIRY);
        give(&mut board, Seat::First, spell.raw());
        board
            .step(&db, Action::Play { hand: 0 })
            .expect("the card can be played");
        assert_eq!(
            board.player(Seat::First).board[slot].card,
            CardId::new(card),
            "the follower was transformed"
        );
        assert_eq!(board_rows(&db, &cards, &board, slot), pairs(&[]), "{card}");
    }
}

/// 自身が場に出たとき以外にも同名カードの数を読むなら、場でも行を表示する。
/// 条件を満たすのに必要な枚数は、場に出た後も働く能力だけで決める。
#[test]
fn a_same_name_count_read_at_another_timing_stays_on_the_board() {
    let cards = common::table_cards(None);
    let test_card = CardId::new(999_988);
    // 条件とXの両方で同名の数を読む能力。
    let reader = |trigger: Trigger, goal: u8| {
        Ability::new(
            trigger,
            Effect::Seq(vec![
                Effect::If(
                    Cond::EnteredThisBattleNamedAtLeast(test_card, goal),
                    Box::new(Effect::Draw(Value::Const(1))),
                ),
                Effect::Damage(
                    Target::EnemyLeader,
                    Value::EnteredThisBattleNamed(test_card),
                ),
            ]),
        )
    };
    let turn_end = || Trigger::from(Watch::on(Event::TurnEnd(TurnSide::Own)));
    let other_entered = Trigger::from(Watch::on(Event::Entered).by(Actor::OtherAlly));

    for (abilities, in_hand, on_board) in [
        (vec![reader(turn_end(), 5)], "2/5", "2/5"),
        (vec![reader(other_entered, 5)], "2/5", "2/5"),
        // 場では【ファンファーレ】の3枚ではなく、ターン終了時の5枚を表示する。
        (
            vec![reader(Trigger::Fanfare, 3), reader(turn_end(), 5)],
            "2/3",
            "2/5",
        ),
    ] {
        let mut db = cards.db().clone();
        db.insert(CardDef {
            id: test_card,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities,
            ..Default::default()
        });
        let name = "X（場に出た同名カードの数）";
        let mut board = game(&cards);
        board.players[Seat::First.index()].tally.entered_by_card = vec![(test_card, 2)];
        give(&mut board, Seat::First, test_card.raw());
        let view = BoardView::build(&board, &db, cards.catalog(), open());
        assert_eq!(
            text(face_up_rows(view.seat(Seat::First), 0)),
            pairs(&[(name, in_hand)])
        );
        board
            .step(&db, Action::Play { hand: 0 })
            .expect("the card can be played");
        assert_eq!(
            board_rows(&db, &cards, &board, 0),
            pairs(&[(name, on_board)])
        );
    }
}

#[test]
fn reading_the_values_leaves_the_board_as_it_was() {
    let cards = common::table_cards(None);
    let mut board = game(&cards);
    let amatsu = put_on_board(&cards, &mut board, Seat::First, AMATSU);
    let hand = give(&mut board, Seat::First, MARLON);
    let unit = board.players[Seat::First.index()].board[amatsu].id;
    let before = board.clone();
    let hash = board.state_hash();

    assert!(
        board
            .play_value(
                cards.db(),
                Seat::First,
                hand,
                &Value::EnemyMinusAllyFollowerCount
            )
            .is_some()
    );
    assert!(
        board
            .board_value(cards.db(), unit, &Value::AllyFollowerCount)
            .is_some()
    );
    view(&cards, &board, open());

    assert_eq!(board.state_hash(), hash);
    assert_eq!(board, before);
}

/// 相手の手札を裏向きにすると、その中身が異なっても相手側の表示は変わらない。
#[test]
fn rows_of_a_face_down_hand_do_not_depend_on_what_is_in_it() {
    let cards = common::table_cards(None);
    let second = Seat::Second.index();
    let mut base = game(&cards);
    let amatsu = put_on_board(&cards, &mut base, Seat::Second, AMATSU);
    let missionary = put_on_board(&cards, &mut base, Seat::Second, BROAD_MISSIONARY);
    let synthesize = put_on_board(&cards, &mut base, Seat::Second, SYNTHESIZE);
    base.players[second].board[synthesize].fused_kinds = 2;

    let mut with_fairies = base.clone();
    for card in [FAIRY, FAIRY, AZVOLT] {
        give(&mut with_fairies, Seat::Second, card);
    }
    let mut without = base.clone();
    for card in [BIG_FOLLOWER, BIG_FOLLOWER, BIG_FOLLOWER] {
        give(&mut without, Seat::Second, card);
    }
    let hidden = Visibility {
        hand_face_up: [true, false],
    };
    let seat_view =
        |game: &Game, visibility| view(&cards, game, visibility).seat(Seat::Second).clone();
    let rows = |game: &Game, visibility, slot: usize| {
        text(&seat_view(game, visibility).board[slot].counts)
    };

    assert_eq!(
        seat_view(&with_fairies, hidden),
        seat_view(&without, hidden)
    );
    for slot in [amatsu, missionary, synthesize] {
        assert_eq!(rows(&with_fairies, hidden, slot), pairs(&[]));
    }
    assert_eq!(
        rows(&with_fairies, open(), amatsu),
        pairs(&[("X（手札のうち条件に合うカードの枚数）", "2")])
    );
    assert_eq!(
        rows(&with_fairies, open(), missionary),
        pairs(&[("X（手札のアミュレットの枚数）", "1")])
    );
    assert_eq!(
        rows(&with_fairies, open(), synthesize),
        pairs(&[("X（融合）", "2")])
    );
    assert_ne!(
        rows(&with_fairies, open(), amatsu),
        rows(&without, open(), amatsu)
    );

    // 公開された融合の数は、手札が裏向きでも表示する。
    let mut public = with_fairies.clone();
    public.players[second].board[synthesize].fused_public = true;
    assert_eq!(
        rows(&public, hidden, synthesize),
        pairs(&[("X（融合）", "2")])
    );
}

/// 【エンハンス_9】でプレイすると、これの攻撃力をXとする能力を自分に与えるテスト用のフォロワー。
const GIVER: u32 = 999_998;

fn giver_db(cards: &Cards) -> CardDb {
    let mut db = cards.db().clone();
    db.insert(CardDef {
        id: CardId::new(GIVER),
        kind: CardKind::Follower,
        cost: 1,
        atk: 2,
        life: 2,
        enhance: vec![9],
        abilities: vec![
            Ability::new(
                Trigger::Fanfare,
                Effect::If(
                    Cond::Enhanced(9),
                    Box::new(Effect::GrantText(Target::This, 1)),
                ),
            ),
            Ability::granted(
                Trigger::last_words(),
                Effect::Damage(Target::EnemyLeader, Value::ThisAtk),
            ),
        ],
        ..Default::default()
    });
    db
}

fn board_rows(db: &CardDb, cards: &Cards, game: &Game, slot: usize) -> Vec<(String, String)> {
    let view = BoardView::build(game, db, cards.catalog(), open());
    text(&view.seat(Seat::First).board[slot].counts)
}

#[test]
fn a_text_given_to_a_card_on_the_board_has_rows() {
    let cards = common::table_cards(None);
    let db = giver_db(&cards);
    let first = Seat::First.index();
    let played_with = |pp: u8| {
        let mut board = game(&cards);
        give(&mut board, Seat::First, GIVER);
        board.players[first].pp = pp;
        // 与えるテキストの雛形はカード自身の能力ではないので、手札では読まない。
        let in_hand = BoardView::build(&board, &db, cards.catalog(), open());
        assert_eq!(text(face_up_rows(in_hand.seat(Seat::First), 0)), pairs(&[]));
        board
            .step(&db, Action::Play { hand: 0 })
            .expect("the card can be played");
        board
    };

    assert_eq!(board_rows(&db, &cards, &played_with(5), 0), pairs(&[]));

    let mut board = played_with(10);
    assert_eq!(
        board_rows(&db, &cards, &board, 0),
        pairs(&[("X（これの攻撃力）", "2")])
    );
    board.players[first].board[0].add_atk(3);
    assert_eq!(
        board_rows(&db, &cards, &board, 0),
        pairs(&[("X（これの攻撃力）", "5")])
    );
}

/// 与えられたテキストの「これ」は、テキストを持っているカード（ここでは攻撃力1の(card:90011110)）を指す。
#[test]
fn a_text_given_to_a_card_in_hand_has_rows() {
    let cards = common::table_cards(None);
    let db = giver_db(&cards);
    let mut board = game(&cards);
    let fairy = give(&mut board, Seat::First, FAIRY);
    let rows = |board: &Game| {
        let view = BoardView::build(board, &db, cards.catalog(), open());
        text(face_up_rows(view.seat(Seat::First), 0))
    };
    assert_eq!(rows(&board), pairs(&[]));

    let mut state = board.players[Seat::First.index()].hand[0].state().clone();
    state.granted = Some(Box::new(vec![(CardId::new(GIVER), 1)]));
    board.players[Seat::First.index()].hand[0] =
        ReserveCard::with_state(fairy, CardId::new(FAIRY), state);
    assert_eq!(rows(&board), pairs(&[("X（これの攻撃力）", "1")]));
}

/// 手札で【ラストワード】を失ったカードは、その能力が読む数の行を持たない。
#[test]
fn a_last_words_lost_in_hand_has_no_row() {
    let cards = common::table_cards(None);
    let mut db = cards.db().clone();
    let test_card = CardId::new(999_996);
    db.insert(CardDef {
        id: test_card,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![
            Ability::new(
                Trigger::Fanfare,
                Effect::Damage(Target::EnemyLeader, Value::ArtifactKinds),
            ),
            Ability::new(
                Trigger::last_words(),
                Effect::Damage(Target::EnemyLeader, Value::ThisAtk),
            ),
        ],
        ..Default::default()
    });
    let mut board = game(&cards);
    let id = give(&mut board, Seat::First, test_card.raw());
    let rows = |board: &Game| {
        let view = BoardView::build(board, &db, cards.catalog(), open());
        text(face_up_rows(view.seat(Seat::First), 0))
    };
    assert_eq!(
        rows(&board),
        pairs(&[("アーティファクトの種類", "0"), ("これの攻撃力", "1")])
    );

    let hand = &mut board.players[Seat::First.index()].hand;
    let mut state = hand[0].state().clone();
    state.held = state.held.without(Held::of_last_words(&db, test_card));
    hand[0] = ReserveCard::with_state(id, test_card, state);
    assert_eq!(rows(&board), pairs(&[("X（アーティファクトの種類）", "0")]));
}

/// 手札のアーティファクトは、プレイすると自分の種類も数える。条件の数も同じ読み方で返す。
#[test]
fn an_artifact_in_hand_counts_itself_for_the_condition_and_the_value() {
    let cards = common::table_cards(None);
    let mut db = cards.db().clone();
    let test_card = CardId::new(999_997);
    db.insert(CardDef {
        id: test_card,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        tribes: Tribes::ARTIFACT,
        abilities: vec![Ability::new(
            Trigger::Fanfare,
            Effect::Seq(vec![
                Effect::If(
                    Cond::ArtifactKindsAtLeast(3),
                    Box::new(Effect::Draw(Value::Const(1))),
                ),
                Effect::Damage(Target::EnemyLeader, Value::ArtifactKinds),
            ]),
        )],
        ..Default::default()
    });
    let first = Seat::First.index();
    let second = Seat::Second.index();
    let mut board = game(&cards);
    give(&mut board, Seat::First, test_card.raw());
    board.players[first].tally.artifacts_entered =
        vec![CardId::new(90071210), CardId::new(90071220)];

    let view = BoardView::build(&board, &db, cards.catalog(), open());
    assert_eq!(
        text(face_up_rows(view.seat(Seat::First), 0)),
        pairs(&[("X（アーティファクトの種類）", "3/3")])
    );

    let life = board.players[second].life;
    let deck = board.players[first].deck.len();
    board
        .step(&db, Action::Play { hand: 0 })
        .expect("the card can be played");
    assert_eq!(life - board.players[second].life, 3);
    assert_eq!(deck - board.players[first].deck.len(), 1);
}

#[test]
fn the_details_count_every_item_of_both_seats() {
    let cards = common::table_cards(None);
    let mut board = game(&cards);
    let tally = &mut board.players[Seat::First.index()].tally;
    tally.battle_evolves = 2;
    tally.followers_entered = 7;
    tally.played_original_costs = 1 | 1 << 2 | 1 << 8 | 1 << 15;
    tally.entered_by_card = vec![(CardId::new(DRAKE_ALZARD), 1), (CardId::new(FAIRY), 3)];
    tally.artifacts_entered = vec![CardId::new(90071220), CardId::new(90071210)];

    let [first, second] = cardsim_app::seat_details(&board, cards.db(), cards.catalog());

    assert_eq!((first.battle_evolves, first.rally), (2, 7));
    assert_eq!(
        first.played_costs,
        [false, true, false, false, false, false, false, true],
        "cost 0 and 15 or more are not listed"
    );
    let named = |detail: &cardsim_app::SeatDetail| {
        detail
            .entered_named
            .iter()
            .map(|n| (n.card.raw(), n.short_name.clone(), n.count))
            .collect::<Vec<_>>()
    };
    // テーブルから作った目録の名前は `card-<id>` で、「・」が無いのでそのまま短い名前になる。
    assert_eq!(
        named(&first),
        [
            (DRAKE_ALZARD, format!("card-{DRAKE_ALZARD}"), 1),
            (IMMERSIVE_SUBJECT, format!("card-{IMMERSIVE_SUBJECT}"), 0),
        ]
    );
    assert_eq!(
        first.artifacts,
        ["card-90071220".to_string(), "card-90071210".to_string()]
    );
    assert_eq!(second.played_costs, [false; 8]);
    assert_eq!(named(&second).iter().map(|n| n.2).sum::<u16>(), 0);
}
