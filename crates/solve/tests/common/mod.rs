#![allow(
    dead_code,
    reason = "the shared test helpers are not used by every test binary"
)]

//! 手で書いた局面の作り方。カードはカードIDテーブルとスクリプトだけを読む。

use cardsim_core::Timed;
use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    Ability, Action, BoardLoss, CardDb, CardDef, CardId, CardKind, Cond, Crest, DeckBottom, Effect,
    Event, Evolution, Game, Held, HiddenGame, InstanceId, Keywords, OptionReveal, Outcome, Phase,
    Pick, Player, RandomClass, RandomValue, ReserveCard, Rng, Seat, StepError, Tribes, Trigger,
    Unanswered, Unit, ValuesFailure,
};
use cardsim_solve::{Answer, Goal, Next, NodeId, Plan, Question, Solution, find, solve};
use std::collections::BTreeSet;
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
        seq_step: 0,
    };
    game.players[seat.index()].leader_area.crests.push(crest);
}

pub(crate) fn own(game: &Game) -> Question {
    Question::own(game.clone()).expect("a question inside a turn")
}

/// 相手だけが知る選択で勝ち筋が分かれる局面の、相手のフォロワー。1/1の【守護】。
/// 【ラストワード】でこちらのリーダーに1ダメージを与え、相手の手札にカードを1枚加える。どのカードが加わったかは相手だけが知る。
const SECRET_WARD: u32 = 999_201;
/// 能力を持たない8コストのフォロワー。
const EXPENSIVE: u32 = 999_202;
/// 能力を持たない1コストのフォロワー。
const CHEAP: u32 = 999_203;
/// 【進化時】：相手の手札の最大の元のコストが自分の手札の最大以上なら、相手のリーダーに20ダメージ。
const HIGH_READER: u32 = 999_204;
/// 【進化時】：このターンに自分のリーダーがダメージを受けていて、相手の手札の最大の元のコストが自分の手札の最大より小さければ、相手のリーダーに20ダメージ。
const LOW_READER: u32 = 999_205;
/// 能力を持たない5コストのフォロワー。
const MIDDLE: u32 = 999_206;

/// 相手の手札にランダムに加わるカードで勝ち筋が分かれる局面と、テスト用のカードを追加した `CardDb`。
/// 相手の手札に加わるカードは、8コストと1コストのどちらか。自分の手札は5コスト1枚でPPは0。
///
/// 8コストが加わったら `HIGH_READER` を、1コストなら `LOW_READER` を進化させれば勝てる。
/// どちらが加わったかは本人に分からないので、必ず勝てる手順は無い。
pub(crate) fn secret_choice_position() -> (CardDb, Game) {
    secret_choice_position_with(Effect::RandomOptions(
        OptionReveal::Owner,
        1,
        vec![
            Effect::AddToHand(CardId::new(EXPENSIVE), 1.into()),
            Effect::AddToHand(CardId::new(CHEAP), 1.into()),
        ],
    ))
}

/// [`secret_choice_position`] で相手の手札にカードを加える効果を `add` に置き換える。
pub(crate) fn secret_choice_position_with(add: Effect) -> (CardDb, Game) {
    let mut db = db();
    let follower = |id: u32, cost: u8, abilities: Vec<Ability>| CardDef {
        id: CardId::new(id),
        name: "test".to_string(),
        kind: CardKind::Follower,
        cost,
        atk: 1,
        life: 1,
        abilities,
        ..Default::default()
    };
    let damage = || Effect::Damage(EffectTarget::EnemyLeader, 20.into());
    let mine_is_more = Cond::HandTopOriginalCostsExceed(1);
    db.insert(follower(
        SECRET_WARD,
        1,
        vec![Ability::new(
            Trigger::last_words(),
            Effect::Seq(vec![
                Effect::Damage(EffectTarget::EnemyLeader, 1.into()),
                add,
            ]),
        )],
    ));
    db.insert(follower(EXPENSIVE, 8, Vec::new()));
    db.insert(follower(CHEAP, 1, Vec::new()));
    db.insert(follower(
        HIGH_READER,
        1,
        vec![Ability::new(
            Trigger::Evolve,
            Effect::If(
                Cond::Not(Box::new(mine_is_more.clone())),
                Box::new(damage()),
            ),
        )],
    ));
    db.insert(follower(
        LOW_READER,
        1,
        vec![Ability::new(
            Trigger::Evolve,
            Effect::If(
                Cond::OwnLeaderDamagedThisTurn,
                Box::new(Effect::If(mine_is_more, Box::new(damage()))),
            ),
        )],
    ));
    db.insert(follower(MIDDLE, 5, Vec::new()));

    let mut game = base_game(&db, 61);
    game.turn = 7;
    set_board(
        &mut game,
        Seat::First,
        &[
            (FAIRY, 1, 1, Keywords::NONE, 4, Tribes::PIXIE),
            (HIGH_READER, 1, 1, Keywords::NONE, 4, Tribes::NONE),
            (LOW_READER, 1, 1, Keywords::NONE, 4, Tribes::NONE),
        ],
    );
    set_board(
        &mut game,
        Seat::Second,
        &[(SECRET_WARD, 1, 1, Keywords::WARD, 0, Tribes::NONE)],
    );
    set_hand(&mut game, Seat::First, &[MIDDLE]);
    set_hand(&mut game, Seat::Second, &[]);
    set_ep(&mut game, Seat::First, 1, 0);
    game.players[Seat::First.index()].pp = 0;
    set_life(&mut game, Seat::Second, 20);
    (db, game)
}

/// 合法手を一様に選ぶ対局から、各ターンの初めの局面を集める。
pub(crate) fn simulate(db: &CardDb, seed: u64) -> Vec<Game> {
    let cards = [
        FAIRY,
        QUICKBLADER,
        FORESIGHT,
        WHITE_FOX,
        GARDEN,
        ARROW,
        FIRE_LIZARD,
        MARAUDER,
    ];
    let deck: Vec<CardId> = (0..40)
        .map(|i| CardId::new(cards[i % cards.len()]))
        .collect();
    let mut game = Game::new(db, [deck.clone(), deck], seed).expect("a valid game");
    let mut out = Vec::new();
    let mut last_turn = [u32::MAX; 2];
    let mut rng = seed;
    for _ in 0..400 {
        if game.deciding_seat().is_none() {
            break;
        }
        if let Phase::Main(seat) = game.phase
            && game.turn != last_turn[seat.index()]
        {
            last_turn[seat.index()] = game.turn;
            out.push(game.clone());
        }
        let actions = game.legal_actions(db);
        if actions.is_empty() {
            break;
        }
        rng = rng
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let index = (rng >> 33) as usize % actions.len();
        if game.step(db, actions[index]).is_err() {
            break;
        }
    }
    out
}

/// 手札・場・デッキを、全部の手を調べ切れる大きさまで小さくする。
pub(crate) fn reduce(mut game: Game) -> Game {
    for seat in [Seat::First, Seat::Second] {
        let player = &mut game.players[seat.index()];
        player.hand.truncate(2);
        let deck: Vec<_> = player.deck.iter().take(3).cloned().collect();
        player.deck = deck.into();
        player.board.truncate(2);
        player.max_pp = 10;
        player.pp = 10;
        player.ep = 0;
        player.sep = 0;
        player.turns_taken = 5;
        player.extra_pp = false;
        player.extra_pp_armed = false;
        player.evolved_this_turn = false;
        player.leader_marks = Timed::new();
        player.deck_bottom = DeckBottom::Reaper;
    }
    game.pending = None;
    game
}

/// `question` の見えないカードの中身を抜いた盤面。
pub(crate) fn hide(question: &Question) -> HiddenGame {
    let ids: Vec<InstanceId> = question
        .game()
        .players
        .iter()
        .flat_map(|player| player.hand.iter().chain(player.deck.iter()))
        .map(|card| card.id)
        .filter(|&id| question.hidden().contains(id))
        .collect();
    question.game().hide(&ids).expect("the cards can be hidden")
}

/// `seed` で乱数を初期化し、`plan` を指して勝てることを確かめる。
/// 相手がデッキから引いたカードのIDを返す。`name` は失敗時に表示する局面名。
pub(crate) fn follow(
    db: &CardDb,
    question: &Question,
    plan: &Plan,
    seed: u64,
    name: &str,
) -> Vec<CardId> {
    let mut game = question.game().clone();
    game.renew_random(seed);
    replay(
        db,
        game,
        plan,
        question.goal(),
        &format!("{name} seed {seed}"),
    )
}

/// `find` が行動を実行する回数の上限。手で作った小さな局面なら上限に達する前に探索が終わる。
pub(crate) const FIND_ENOUGH: u64 = 1_000_000;

/// 行動を `limit` 回実行したら打ち切る `find`。
pub(crate) fn find_within(db: &CardDb, question: &Question, limit: u64) -> Solution {
    find(db, question, |steps| steps < limit)
}

/// `find` の手順。「見つかった」でなければ `None`。
pub(crate) fn plan_of(found: &Solution) -> Option<&Plan> {
    match &found.answer {
        Answer::Found(plan) => Some(plan),
        Answer::NoWin { .. } | Answer::Unknown { .. } => None,
    }
}

/// `find` が上限に達する前に「無い」と答えることを確かめ、答えを返す。
pub(crate) fn assert_find_gives_up(db: &CardDb, question: &Question, name: &str) -> Answer {
    let found = find_within(db, question, FIND_ENOUGH);
    assert!(
        matches!(found.answer, Answer::NoWin { .. }),
        "{name}: there is no win, but `find` answers {:?} in {} step calls",
        found.answer,
        found.steps
    );
    assert!(found.steps < FIND_ENOUGH, "{name}: the board is too large");
    found.answer
}

/// `find` の手順が `shortest` 手以上で、乱数の値を指定せずに8通りの seed で指しても毎回目標を達成することを確かめる。
pub(crate) fn assert_find_follows(
    db: &CardDb,
    question: &Question,
    shortest: u32,
    name: &str,
) -> Solution {
    let found = find_within(db, question, FIND_ENOUGH);
    let Some(plan) = plan_of(&found) else {
        panic!(
            "{name}: no line in {} step calls: {:?}",
            found.steps, found.answer
        );
    };
    assert!(
        plan.length() >= shortest,
        "{name}: shorter than the shortest"
    );
    for seed in 0..8 {
        follow(db, question, plan, seed, name);
    }
    found
}

/// `solve` を打ち切らずに実行し、手順が見つかるかどうかを `find` と照合する。`solve` の答えを返す。
pub(crate) fn solve_and_find(db: &CardDb, question: &Question) -> Solution {
    let solution = solve(db, question, |_| true);
    let name = format!("{:?} at turn {}", question.goal(), question.game().turn);
    match &solution.answer {
        Answer::Found(plan) => {
            assert_find_follows(db, question, plan.length(), &name);
        }
        Answer::NoWin { .. } => {
            assert_find_gives_up(db, question, &name);
        }
        Answer::Unknown { .. } => panic!("{name}: the solve was not cut off"),
    }
    solution
}

/// 手順に「ターン終了」で目標を達成する分岐があるか。
pub(crate) fn ends_the_turn_to_win(plan: &Plan, node: NodeId) -> bool {
    let node = plan.node(node);
    node.branches.iter().any(|branch| match branch.next {
        Next::Win => node.action == Action::EndTurn,
        Next::Node(next) => ends_the_turn_to_win(plan, next),
    })
}

/// `plan` を `game` の手番のプレイヤーとして指し、必ず勝つことを確かめる。相手がデッキから引いたカードのIDを返す。
///
/// 分岐は、その行動で対局の記録に残った乱数の値のうち、解く本人が見られるものだけで選ぶ。
/// 相手の公開でない乱数の値は本人に分からないので、適合する分岐が複数あれば全部の分岐で勝つことを確かめる。
pub(crate) fn follow_on(db: &CardDb, game: Game, plan: &Plan, name: &str) -> Vec<CardId> {
    replay(db, game, plan, Goal::Lethal, name)
}

/// `game` で手順を指し、`goal` を達成することを確かめる。
fn replay(db: &CardDb, game: Game, plan: &Plan, goal: Goal, name: &str) -> Vec<CardId> {
    let (Phase::Main(solver) | Phase::Choosing(solver)) = game.phase else {
        panic!("{name}: the question is not inside a turn");
    };
    let mut replay = Replay {
        db,
        plan,
        solver,
        goal,
        root_turn: game.turn,
        name,
        drawn: Vec::new(),
    };
    if plan.is_empty() {
        replay.check_win(&game);
    } else {
        replay.walk(game, plan.root(), 0, Vec::new());
    }
    replay.drawn
}

/// 対局の記録に残った乱数の値と、解く本人が知らない値かどうか。
type Recorded = Vec<(RandomValue, bool)>;

struct Replay<'a> {
    db: &'a CardDb,
    plan: &'a Plan,
    solver: Seat,
    goal: Goal,
    root_turn: u32,
    name: &'a str,
    drawn: Vec<CardId>,
}

impl Replay<'_> {
    /// `node` から先を指す。`counted` はここまでに指した行動の数。
    /// `carried` は、前の行動で記録されたがまだ分岐と突き合わせていない乱数の値。
    fn walk(
        &mut self,
        mut game: Game,
        mut node: cardsim_solve::NodeId,
        mut counted: u32,
        mut carried: Recorded,
    ) {
        let (plan, name) = (self.plan, self.name);
        loop {
            let action = plan.node(node).action;
            let recorded = if self.is_skipped(&game, action) {
                mem::take(&mut carried)
            } else {
                assert!(
                    carried.is_empty(),
                    "{name}: values are left over before {action:?}: {carried:?}"
                );
                if !matches!(action, Action::Choose(_)) {
                    counted += 1;
                }
                assert!(
                    counted <= plan.length(),
                    "{name}: {counted} actions is longer than the plan"
                );
                self.step(&mut game, action)
            };
            let mut nexts: Vec<(Next, Recorded)> = plan
                .node(node)
                .branches
                .iter()
                .filter(|branch| {
                    branch.values.len() <= recorded.len()
                        && branch
                            .values
                            .iter()
                            .zip(&recorded)
                            .all(|(expected, (value, secret))| *secret || expected.matches(value))
                })
                .map(|branch| (branch.next.clone(), recorded[branch.values.len()..].to_vec()))
                // 値が余ってよいのは、次の「ここで【融合】を終える」を飛ばすときだけ。
                .filter(|(next, rest)| {
                    rest.is_empty()
                        || matches!(*next, Next::Node(n) if self.is_skipped(&game, plan.node(n).action))
                })
                .collect();
            let (last, rest) = nexts
                .pop()
                .unwrap_or_else(|| panic!("{name}: no branch for the values {recorded:?}"));
            for (next, rest) in nexts {
                match next {
                    Next::Node(next) => self.walk(game.clone(), next, counted, rest),
                    Next::Win => self.check_win(&game),
                }
            }
            match last {
                Next::Node(next) => {
                    node = next;
                    carried = rest;
                }
                Next::Win => return self.check_win(&game),
            }
        }
    }

    /// 手順の「ここで【融合】を終える」で、実際の盤面では【融合】がすでに終わっているか。
    /// 探索では引いた札も素材の候補に残るが、実際に素材にできる札が残っていなければ自動で終わる。
    fn is_skipped(&self, game: &Game, action: Action) -> bool {
        action == Action::Choose(Pick::Done) && !game.legal_actions(self.db).contains(&action)
    }

    /// `action` を指し、記録された乱数の値を返す。
    fn step(&mut self, game: &mut Game, action: Action) -> Recorded {
        let (solver, name) = (self.solver, self.name);
        assert_eq!(
            game.deciding_seat(),
            Some(solver),
            "{name}: the opponent has to act before the plan ends"
        );
        let start = game.trace().expect("the question is sealed").len();
        game.step(self.db, action)
            .unwrap_or_else(|e| panic!("{name}: {action:?} is rejected: {e:?}"));
        let recorded: Recorded = game
            .trace()
            .expect("the question is sealed")
            .events()
            .skip(start)
            .filter_map(|event| match event {
                Event::Random {
                    class, seat, value, ..
                } => Some((
                    value.truth.clone(),
                    *class != RandomClass::Public && *seat != solver,
                )),
                _ => None,
            })
            .collect();
        for (value, _) in &recorded {
            if let RandomValue::DeckCard { seat, card, .. } = value
                && *seat != solver
            {
                self.drawn.push(*card);
            }
        }
        recorded
    }

    fn check_win(&self, game: &Game) {
        let name = self.name;
        let cleared = self.goal == Goal::ClearBoard
            && game.phase == Phase::Main(self.solver)
            && game.players[self.solver.other().index()]
                .board
                .iter()
                .all(|unit| !unit.is_follower() || unit.is_dead());
        if !cleared {
            assert_eq!(
                game.phase,
                Phase::Over(Outcome::Win(self.solver)),
                "{name}: the plan says the goal is reached but the game is {:?}",
                game.phase
            );
        }
        // 決着は遅くとも相手のターン開始時。
        assert!(
            game.turn <= self.root_turn + 1,
            "{name}: the game went past the opponent's turn start"
        );
    }
}

/// 中身の無い札に詰めるカードの候補。手札か山札に入りうる全部のカード（トークンも）から、【直接召喚】を持つカードを除く。
/// 詰めたカードの【直接召喚】は実際の盤面では働くが、中身の見えない立場の定義では数えないので比較できない。
/// クレストと、親のカードからだけプレイする形（`alt_forms`）は、手札にも山札にも入らない。
pub(crate) fn filler_pool(db: &CardDb) -> Vec<CardId> {
    let alt_forms: BTreeSet<CardId> = db
        .iter()
        .flat_map(|def| def.alt_forms.iter().copied())
        .collect();
    let direct_summon = |def: &CardDef| {
        def.abilities.iter().any(|a| {
            matches!(&a.effect, Effect::If(_, inner) if matches!(**inner, Effect::DirectSummon))
        })
    };
    let pool: BTreeSet<CardId> = db
        .iter()
        .filter(|def| def.kind != CardKind::Crest && !alt_forms.contains(&def.id))
        .filter(|def| !direct_summon(def))
        .map(|def| def.id)
        .collect();
    pool.into_iter().collect()
}

/// `question` で見えない札を `pool` からランダムに選んだカードに置き換えた盤面。
pub(crate) fn stuffed(question: &Question, pool: &[CardId], seed: u64) -> Game {
    let mut rng = Rng::new(seed);
    let mut game = question.game().clone();
    for player in &mut game.players {
        for card in player.hand.iter_mut().chain(player.deck.iter_mut()) {
            if question.hidden().contains(card.id) {
                *card = ReserveCard::new(card.id, pool[rng.below(pool.len())]);
            }
        }
    }
    game.renew_random(seed);
    game
}

/// 問いを解くプレイヤーと開始ターン、目標。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Asker {
    pub(crate) seat: Seat,
    pub(crate) turn: u32,
    pub(crate) goal: Goal,
}

/// 乱数の値の分岐で、先へ進めない理由。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Stop {
    /// この値では何手かけても達成できない。
    Never,
    /// 見えないカードに左右される。
    Hidden,
}

/// 探索の実装とは独立に乱数の値を列挙し、値の組と行動後の盤面を `leaves` に追加する。
pub(crate) fn every_value(
    db: &CardDb,
    game: &HiddenGame,
    action: Action,
    asker: Asker,
    values: &mut Vec<RandomValue>,
    leaves: &mut Vec<(Vec<RandomValue>, HiddenGame)>,
) -> Result<(), Stop> {
    let mut trial = game.clone();
    let (answers, result) = trial.step_with_values(db, action, values.clone());
    match result {
        Ok(()) => {
            leaves.push((values.clone(), trial));
            Ok(())
        }
        Err(StepError::Stopped) => {
            let request = match answers.into_failure() {
                Some(ValuesFailure::Exhausted(request)) => request,
                Some(ValuesFailure::Mismatch | ValuesFailure::Leftover) => {
                    panic!("the values do not follow the request")
                }
                None => unreachable!("values stop only for a reason"),
            };
            let secret = is_opponents_secret(&request, asker.seat);
            // 相手のターンに入った後は、相手だけが知る乱数の値を試さない。
            if secret && request.turn != asker.turn {
                return Err(Stop::Never);
            }
            let mut distinct: Vec<RandomValue> = Vec::new();
            for candidate in &request.candidates {
                if !distinct.contains(candidate) {
                    distinct.push(candidate.clone());
                }
            }
            if secret && distinct.len() > 1 {
                return Err(Stop::Hidden);
            }
            for value in distinct {
                values.push(value);
                every_value(db, game, action, asker, values, leaves)?;
                values.pop();
            }
            Ok(())
        }
        Err(StepError::Unseen { turn }) => Err(if turn == asker.turn {
            Stop::Hidden
        } else {
            Stop::Never
        }),
        Err(StepError::Illegal) => panic!("{action:?} was legal but rejected"),
        Err(StepError::OutOfRange) => unreachable!("values answer with a candidate"),
    }
}

/// 相手だけが知る乱数か。山札切れは除く。
fn is_opponents_secret(request: &Unanswered, seat: Seat) -> bool {
    request.class != RandomClass::Public
        && request.seat != seat
        && !request
            .candidates
            .iter()
            .all(|candidate| matches!(candidate, RandomValue::DeckOut { .. }))
}

/// `solve` とは独立に、この局面で目標を達成したかを判定する。
pub(crate) fn reaches_goal(game: &HiddenGame, asker: Asker) -> bool {
    let seat = asker.seat;
    if matches!(game.phase(), Phase::Over(Outcome::Win(winner)) if winner == seat) {
        // 勝てば相手の場は問わないので、フォロワーの一掃が目標でも達成とみなす。
        return true;
    }
    match asker.goal {
        Goal::Lethal => false,
        // ターン終了を選ぶ前の自分の入力待ちで判定する。処理中の選択待ちとアミュレットは対象外。
        Goal::ClearBoard => {
            matches!(game.phase(), Phase::Main(s) if s == seat)
                && game
                    .side(seat.other())
                    .board
                    .iter()
                    .all(|unit| !unit.is_follower() || unit.is_dead())
        }
    }
}

/// `plan` のどの分岐でも目標を達成することを、乱数の値を全部試して確かめる。
pub(crate) fn assert_every_branch_wins(db: &CardDb, question: &Question, plan: &Plan, name: &str) {
    let game = hide(question);
    let asker = Asker {
        seat: game.active().expect("the question is inside a turn"),
        turn: game.turn(),
        goal: question.goal(),
    };
    if plan.is_empty() {
        assert!(reaches_goal(&game, asker), "{name}: the empty plan");
        return;
    }
    check_node(db, &game, plan, plan.root(), asker, name);
}

fn check_node(db: &CardDb, game: &HiddenGame, plan: &Plan, node: NodeId, asker: Asker, name: &str) {
    let node = plan.node(node);
    assert!(
        game.legal_actions(db).contains(&node.action),
        "{name}: {:?} is not legal",
        node.action
    );
    let mut leaves = Vec::new();
    if let Err(stop) = every_value(db, game, node.action, asker, &mut Vec::new(), &mut leaves) {
        panic!(
            "{name}: {:?} has a branch that stops: {stop:?}",
            node.action
        );
    }
    for (values, leaf) in leaves {
        let branch = node
            .branches
            .iter()
            .find(|branch| branch.values == values)
            .unwrap_or_else(|| panic!("{name}: {:?} has no branch for {values:?}", node.action));
        match branch.next {
            Next::Win => assert!(
                reaches_goal(&leaf, asker),
                "{name}: {:?} does not reach the goal with {values:?}",
                node.action
            ),
            Next::Node(next) => check_node(db, &leaf, plan, next, asker, name),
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

/// 枚数と個体のIDを変えずに `seat` の山札の各カードを別のカードに置き換える。
pub(crate) fn replace_own_deck(game: &mut Game, seat: Seat) {
    for card in &mut game.players[seat.index()].deck {
        let other = if card.card() == CardId::new(FAIRY) {
            SPIKE_DRAGON
        } else {
            FAIRY
        };
        *card = ReserveCard::with_state(card.id, CardId::new(other), mem::take(card.state_mut()));
    }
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
