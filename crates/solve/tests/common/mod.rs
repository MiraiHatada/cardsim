#![allow(
    dead_code,
    reason = "the shared test helpers are not used by every test binary"
)]

//! 手で書いた局面の作り方。カードはカードIDテーブルとスクリプトだけを読む。

use cardsim_core::Timed;
use cardsim_core::{
    Action, BoardLoss, CardDb, CardId, CardKind, Crest, DeckBottom, Event, Evolution, Game, Held,
    InstanceId, Keywords, Outcome, Phase, Player, RandomValue, ReserveCard, Seat, Unit,
};
use cardsim_solve::{Next, Plan, Question};
use std::mem;

/// (card:10021110)。1/1、【疾走】。
pub(crate) const QUICKBLADER: u32 = 10021110;
/// (card:90011110)。1/1のトークン。
pub(crate) const FAIRY: u32 = 90011110;
/// (card:10213310)。2コスト、1枚引くスペル。
pub(crate) const GARDEN: u32 = 10213310;
/// (card:10113140)。3コスト、【疾走】。【ファンファーレ】で攻撃力が【コンボ】の分だけ上がる。
pub(crate) const RHINOCEROUS: u32 = 10113140;
/// (card:10313310)。1コスト。ランダムな相手のフォロワー1枚を-0/-1することを、【コンボ】の回数だけ行う。
pub(crate) const ARROW: u32 = 10313310;
/// (card:10514110)。2コスト。進化すると相手のデッキから写す。
pub(crate) const WOLFRAUD: u32 = 10514110;
/// (card:10031310)。1コスト、1枚引くスペル。
pub(crate) const FORESIGHT: u32 = 10031310;
/// (card:10041310)。1コスト、相手のフォロワー1枚に2ダメージ。
pub(crate) const DRAGONEWT_CRUSH: u32 = 10041310;
/// (card:10061120)。2コスト1/3、【守護】。
pub(crate) const WHITE_FOX: u32 = 10061120;
/// (card:10002210)。3コスト、デッキからフォロワー1枚を引く。
pub(crate) const ADVENTURERS_GUILD: u32 = 10002210;
/// (card:10322120)。5コスト。デッキから、コスト3までのロイヤル・フォロワー1枚を場に出す。
pub(crate) const SNAPPY_SCOUT: u32 = 10322120;
/// (card:10642120)。8コスト、ターン終了時に進化して相手のリーダーに3ダメージ。
pub(crate) const SPIKE_DRAGON: u32 = 10642120;
/// (card:10942110)。2コスト1/2、【疾走】。
pub(crate) const MARAUDER: u32 = 10942110;
/// (card:10041110)。2コスト2/2。ファンファーレで相手のフォロワー1枚に1ダメージ。
pub(crate) const FIRE_LIZARD: u32 = 10041110;
/// (card:10602210)。3コストのアミュレット。【アクト】で手札1枚を相手のデッキのコピーに変身させる。
pub(crate) const ENCROACHED_WORLD: u32 = 10602210;
/// (card:10021120)。4コスト3/2。【突進】、【ラストワード】で自分のデッキから1枚引く。
pub(crate) const BATTLE_MERCHANT: u32 = 10021120;
/// (card:10641110)。3コスト2/3。【ラストワード】で自分のデッキから2枚引く。
pub(crate) const RESOLUTE_DRAGONEWT: u32 = 10641110;
/// (card:10221310)。2コスト。自分は2枚引き、相手は1枚引く。
pub(crate) const LUCRATIVE_DEAL: u32 = 10221310;
/// (card:10502120)。4コスト4/5。【進化時】に自分の手札と相手の手札の元のコストの大きい順3枚の合計を比べる。
pub(crate) const GUNBAI: u32 = 10502120;
/// (card:10744112)。
/// 持ち主のターン開始時にそのリーダーに2ダメージ。そのリーダーが回復したときも、持ち主のターンごとに1度だけ1ダメージ。
pub(crate) const BURNDNITE_CREST: u32 = 10744112;
/// (card:10574112)。持ち主のターン開始時に、まだ働いていない能力から無作為に選んだ1つが働く。
pub(crate) const SLAUS_CREST: u32 = 10574112;

/// ビルドのカードIDテーブルとスクリプトから作った `CardDb`。
pub(crate) fn db() -> CardDb {
    cardsim_cards::card_db()
}

/// 40枚の(card:90011110) どうしで始め、両方のマリガンを飛ばした `Phase::Main(Seat::First)` の対局。
pub(crate) fn base_game(db: &CardDb, seed: u64) -> Game {
    let deck: Vec<CardId> = (0..40).map(|_| CardId::new(FAIRY)).collect();
    let mut game = Game::new(db, [deck.clone(), deck], seed).expect("a valid game");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("the first mulligan");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("the second mulligan");
    assert_eq!(game.phase, Phase::Main(Seat::First));
    for seat in [Seat::First, Seat::Second] {
        reset_player(&mut game.players[seat.index()]);
    }
    // 「ターン終了」だけで山札切れにならないようにし、対局中に相手がカードを引いても山札が残るようにする。
    set_deck(&mut game, Seat::Second, &[FAIRY; 5]);
    game.pending = None;
    game
}

/// 手で書く局面のためにプレイヤーを空にする。PPは10にし、進化の解禁を越えたターン数にする。
fn reset_player(player: &mut Player) {
    player.life = 20;
    player.max_life = 20;
    player.max_pp = 10;
    player.pp = 10;
    player.ep = 0;
    player.sep = 0;
    player.turns_taken = 5;
    player.hand.clear();
    player.deck = Vec::new().into();
    player.board.clear();
    player.cemetery = 0;
    player.cards_sent_to_cemetery = 0;
    player.banished.clear();
    player.extra_pp = false;
    player.extra_pp_armed = false;
    player.evolved_this_turn = false;
    player.tally.attacked_leader_this_turn = false;
    player.tally.attacked_leader_last_turn = false;
    player.leader_marks = Timed::new();
    player.leader_damage_taken_bonus = 0;
    player.combo = 0;
    player.deck_bottom = DeckBottom::Reaper;
    player.tally.follower_attacked_this_turn = false;
}

/// 手札を置く。IDは `Game::alloc_id` で振る。
pub(crate) fn set_hand(game: &mut Game, seat: Seat, cards: &[u32]) {
    let hand = cards
        .iter()
        .map(|&card| ReserveCard::new(game.alloc_id(), CardId::new(card)))
        .collect();
    game.players[seat.index()].hand = hand;
}

/// デッキを置く。IDは `Game::alloc_id` で振る。
pub(crate) fn set_deck(game: &mut Game, seat: Seat, cards: &[u32]) {
    let deck = cards
        .iter()
        .map(|&card| ReserveCard::new(game.alloc_id(), CardId::new(card)))
        .collect();
    game.players[seat.index()].deck = deck;
}

/// 場を置く。`(カード, 攻撃力, 体力, キーワード, 出たターン, タイプ)`。
pub(crate) fn set_board(
    game: &mut Game,
    seat: Seat,
    units: &[(u32, i32, i32, Keywords, u32, cardsim_core::Tribes)],
) {
    let board = units
        .iter()
        .map(|&(card, atk, life, keywords, entered_turn, tribes)| Unit {
            id: game.alloc_id(),
            card: CardId::new(card),
            kind: CardKind::Follower,
            atk,
            life,
            max_life: life,
            keywords,
            atk_parts: Timed::settled(atk),
            keyword_parts: Timed::settled(keywords),
            evolution: Evolution::None,
            entered_turn,
            destroyed: false,
            attacks: 0,
            countdown: None,
            sigils: 0,
            fused_kinds: 0,
            engage_used: false,
            once_used: false,
            options_used: 0,
            seq_step: 0,
            granted: Vec::new(),
            held: Held::ALL,
            hand_granted: 0,
            fused_public: false,
            copy_source: InstanceId::NONE,
            board_loss: BoardLoss::None,
            tribes,
        })
        .collect();
    game.players[seat.index()].board = board;
}

pub(crate) fn set_life(game: &mut Game, seat: Seat, life: i32) {
    game.players[seat.index()].life = life;
    game.players[seat.index()].max_life = life.max(20);
}

/// 場をアミュレット1枚だけにする。`entered_turn` は出たターン。
pub(crate) fn set_amulet(game: &mut Game, seat: Seat, card: u32, entered_turn: u32) {
    let amulet = amulet_unit(game, card, entered_turn);
    game.players[seat.index()].board = vec![amulet];
}

/// 場に置くアミュレット。IDは `Game::alloc_id` で振る。`entered_turn` は出たターン。
pub(crate) fn amulet_unit(game: &mut Game, card: u32, entered_turn: u32) -> Unit {
    Unit {
        id: game.alloc_id(),
        card: CardId::new(card),
        kind: CardKind::Amulet,
        atk: 0,
        life: 0,
        max_life: 0,
        keywords: Keywords::NONE,
        atk_parts: Timed::settled(0),
        keyword_parts: Timed::settled(Keywords::NONE),
        evolution: Evolution::None,
        entered_turn,
        destroyed: false,
        attacks: 0,
        countdown: None,
        sigils: 0,
        fused_kinds: 0,
        engage_used: false,
        once_used: false,
        options_used: 0,
        seq_step: 0,
        granted: Vec::new(),
        held: Held::ALL,
        hand_granted: 0,
        fused_public: false,
        copy_source: InstanceId::NONE,
        board_loss: BoardLoss::None,
        tribes: cardsim_core::Tribes::NONE,
    }
}

pub(crate) fn set_ep(game: &mut Game, seat: Seat, ep: u8, sep: u8) {
    game.players[seat.index()].ep = ep;
    game.players[seat.index()].sep = sep;
}

/// カウントダウンの無いクレストをリーダーエリアに置く。IDは `Game::alloc_id` で振る。
pub(crate) fn set_crest(game: &mut Game, seat: Seat, card: u32) {
    let crest = Crest {
        id: game.alloc_id(),
        card: CardId::new(card),
        countdown: None,
        once_used: false,
        options_used: 0,
    };
    game.players[seat.index()].leader_area.crests.push(crest);
}

pub(crate) fn own(game: &Game) -> Question {
    Question::own(game.clone()).expect("a question inside a turn")
}

/// `seed` で乱数を初期化し、`plan` を指して勝てることを確かめる。
/// 分岐はその行動で対局の記録に残った乱数の値で選ぶ。
/// 相手がデッキから引いたカードのIDを返す。`name` は失敗時に表示する局面名。
pub(crate) fn follow(
    db: &CardDb,
    question: &Question,
    plan: &Plan,
    seed: u64,
    name: &str,
) -> Vec<CardId> {
    let root_turn = question.game().turn;
    let (Phase::Main(solver) | Phase::Choosing(solver)) = question.game().phase else {
        panic!("the question is not inside a turn");
    };
    let mut game = question.game().clone();
    game.renew_random(seed);
    let mut node = plan.root();
    let mut counted = 0u32;
    let mut drawn = Vec::new();
    loop {
        let action = plan.node(node).action;
        assert_eq!(
            game.deciding_seat(),
            Some(solver),
            "{name} seed {seed}: the opponent has to act before the plan ends"
        );
        let start = game.trace().expect("the question is sealed").len();
        game.step(db, action).expect("the plan is legal");
        if !matches!(action, Action::Choose(_)) {
            counted += 1;
        }
        let recorded: Vec<RandomValue> = game
            .trace()
            .expect("the question is sealed")
            .events()
            .skip(start)
            .filter_map(|event| match event {
                Event::Random { value, .. } => Some(value.truth.clone()),
                _ => None,
            })
            .collect();
        for value in &recorded {
            if let RandomValue::DeckCard { seat, card, .. } = value
                && *seat != solver
            {
                drawn.push(*card);
            }
        }
        let branch = plan
            .node(node)
            .branches
            .iter()
            .find(|branch| branch.matches(&recorded))
            .unwrap_or_else(|| panic!("{name} seed {seed}: no branch for the values {recorded:?}"));
        assert!(
            counted <= plan.length(),
            "{name} seed {seed}: {counted} actions is longer than the plan"
        );
        match branch.next {
            Next::Node(next) => node = next,
            Next::Win => {
                assert_eq!(
                    game.phase,
                    Phase::Over(Outcome::Win(solver)),
                    "{name} seed {seed}: the plan says a win but the game is {:?}",
                    game.phase
                );
                // 決着は遅くとも相手のターン開始時。
                assert!(
                    game.turn <= root_turn + 1,
                    "{name} seed {seed}: the game went past the opponent's turn start"
                );
                return drawn;
            }
        }
    }
}

/// 勝ち筋のあるテスト局面。`(名前, 局面, 最短手数)`。
///
/// 最短手数は想定した手順の自分の行動を手で数える。意図せず「ターン終了」だけで勝つ手順を検出するため。
pub(crate) fn found_positions(db: &CardDb) -> Vec<(&'static str, Game, u32)> {
    let mut out = Vec::new();

    let mut game = base_game(db, 21);
    game.turn = 5;
    set_board(
        &mut game,
        Seat::First,
        &[(FAIRY, 1, 1, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE)],
    );
    set_life(&mut game, Seat::Second, 1);
    out.push(("one attack", game, 1));

    let mut game = base_game(db, 22);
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
    out.push(("a choice before the attack", game, 2));

    let mut game = base_game(db, 23);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[FORESIGHT]);
    set_deck(&mut game, Seat::First, &[QUICKBLADER, MARAUDER]);
    set_life(&mut game, Seat::Second, 1);
    out.push(("a drawn storm follower", game, 3));

    let mut game = base_game(db, 24);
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
    out.push(("two random arrows", game, 3));

    let mut game = base_game(db, 25);
    game.turn = 7;
    set_hand(&mut game, Seat::First, &[SPIKE_DRAGON]);
    set_life(&mut game, Seat::Second, 3);
    out.push(("a turn-end ability", game, 2));

    let mut game = base_game(db, 26);
    game.turn = 7;
    set_hand(&mut game, Seat::First, &[SNAPPY_SCOUT]);
    set_deck(&mut game, Seat::First, &[QUICKBLADER, FORESIGHT, FORESIGHT]);
    set_life(&mut game, Seat::Second, 1);
    out.push(("a follower summoned from the deck", game, 2));

    let mut game = base_game(db, 27);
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
    out.push(("a draw for the enemy after the last words", game, 2));

    let mut game = base_game(db, 28);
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
    out.push(("two draws for the enemy in one action", game, 2));

    let mut game = base_game(db, 29);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[LUCRATIVE_DEAL]);
    set_deck(&mut game, Seat::First, &[QUICKBLADER, FAIRY]);
    set_deck(
        &mut game,
        Seat::Second,
        &[FAIRY, QUICKBLADER, GARDEN, ARROW, FORESIGHT],
    );
    set_life(&mut game, Seat::Second, 1);
    out.push(("a card that makes the enemy draw", game, 3));

    let mut game = base_game(db, 30);
    game.turn = 5;
    set_crest(&mut game, Seat::Second, BURNDNITE_CREST);
    set_life(&mut game, Seat::Second, 2);
    out.push(("a crest at the opponent's turn start", game, 1));

    let mut game = base_game(db, 31);
    game.turn = 5;
    set_deck(&mut game, Seat::Second, &[]);
    out.push(("the opponent's empty deck", game, 1));

    let mut game = base_game(db, 32);
    game.turn = 5;
    set_board(
        &mut game,
        Seat::First,
        &[(FAIRY, 1, 1, Keywords::NONE, 4, cardsim_core::Tribes::PIXIE)],
    );
    set_crest(&mut game, Seat::Second, BURNDNITE_CREST);
    set_life(&mut game, Seat::Second, 3);
    out.push(("an attack and a crest", game, 2));

    let mut game = base_game(db, 33);
    game.turn = 5;
    set_crest(&mut game, Seat::Second, SLAUS_CREST);
    // （1）と（2）はすでに働いており、（3）だけが残る。
    game.players[Seat::Second.index()].leader_area.crests[0].options_used = 0b011;
    set_life(&mut game, Seat::Second, 3);
    out.push(("the only unused option of a crest", game, 1));

    out
}

/// `seat` から見た相手の手札とデッキを、枚数と個体のIDはそのままに、別のカードへ置き換える。
/// 中身が見えないカードを丸ごと替えても答えが変わらないことを確かめるために使う。
///
/// (card:90011110) は8コストの(card:10642120) へ、ほかは(card:90011110) へ替える。
/// 元のコストが変わるカードがあるので、コストを読む能力（(card:10502120) の【進化時】）に答えが左右されないことも確かめられる。
pub(crate) fn replace_hidden_cards(game: &mut Game, seat: Seat) {
    let opponent = &mut game.players[seat.other().index()];
    let swap = |card: &mut ReserveCard| {
        let other = if card.card() == CardId::new(FAIRY) {
            SPIKE_DRAGON
        } else {
            FAIRY
        };
        *card = ReserveCard::with_state(card.id, CardId::new(other), mem::take(card.state_mut()));
    };
    for card in &mut opponent.hand {
        swap(card);
    }
    for card in &mut opponent.deck {
        swap(card);
    }
}
