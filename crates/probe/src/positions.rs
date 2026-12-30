//! 計測に使う盤面の収集。`plan_count` と `lethal` が共有する。
//!
//! 第10弾環境のデッキと fuzz のランダムなデッキを使い、貪欲法どうしの対局からターン開始時の盤面を集める。
//! ターンごとに均等に取る。盤面は、手番のプレイヤーの知識だけから作った候補にもできる（[`candidate_board`]）。

use std::collections::BTreeMap;
use std::path::Path;

use cardsim_belief::{GenerateError, KnownList, PlayerKnowledge, generate, open_decklist};
use cardsim_core::{CardDb, CardId, Game, Phase, Seat};
use cardsim_data::CardCatalog;
use cardsim_eumenides::{Agent, GreedyAgent};
use cardsim_files::list_decks;
use cardsim_kamo::DeckFile;

use crate::fuzz::{Policy, Setup};

/// ターン開始時の盤面と、収集元の対局のプレイヤー・ターン数・デッキ情報。
#[derive(Clone)]
pub struct Candidate {
    pub game: Game,
    pub seat: Seat,
    pub turn: u32,
    /// 手番プレイヤーのデッキ名。ランダムなデッキには `fuzz` とクラス名を使う。
    pub deck: String,
    /// 自分のデッキのクラスのラベル。
    pub class: String,
}

/// 第10弾環境のデッキどうしの組と fuzz のランダムなデッキの組で対戦し、両プレイヤーのターン開始時の盤面を集める。
#[expect(
    clippy::print_stdout,
    reason = "the measurement examples print the decks they use"
)]
pub fn collect_boards(db: &CardDb, seed: u64) -> Vec<Candidate> {
    let mut out = Vec::new();
    let decks: Vec<DeckFile> = list_decks(Path::new(crate::NEWEST_DECKS))
        .expect("read the decks of the tenth environment")
        .into_iter()
        .map(|(_, deck)| deck)
        .collect();
    println!(
        "decks: {}",
        decks
            .iter()
            .map(|deck| deck.deck.name().unwrap_or_default())
            .collect::<Vec<_>>()
            .join(", ")
    );
    for (i, a) in decks.iter().enumerate() {
        // 対局数をデッキ数に比例させる。並びはクラスごとに固まるので、離れた2つと組ませてクラスを散らす。
        // どのデッキも、先攻と後攻が2局ずつになる。
        for distance in [decks.len() / 3, decks.len() / 2] {
            let j = (i + distance) % decks.len();
            let b = &decks[j];
            let game_seed = seed ^ (i as u64 * 1_000 + j as u64 * 10);
            let labels = [
                a.deck.name().unwrap_or_default().to_string(),
                b.deck.name().unwrap_or_default().to_string(),
            ];
            let classes = [format!("{:?}", a.class()), format!("{:?}", b.class())];
            play_and_collect(
                db,
                [a.deck_list().expand(), b.deck_list().expand()],
                game_seed,
                &labels,
                &classes,
                &mut out,
            );
        }
    }
    for s in 0..10u64 {
        let setup = Setup::from_seed(db, 100 + s);
        let labels = [
            format!("fuzz {:?}", setup.classes[0]),
            format!("fuzz {:?}", setup.classes[1]),
        ];
        let classes = [
            format!("{:?}", setup.classes[0]),
            format!("{:?}", setup.classes[1]),
        ];
        let setup = Setup {
            policies: [Policy::Greedy, Policy::Greedy],
            ..setup
        };
        play_and_collect(
            db,
            setup.decks.clone(),
            setup.seed,
            &labels,
            &classes,
            &mut out,
        );
    }
    out
}

fn play_and_collect(
    db: &CardDb,
    decks: [Vec<CardId>; 2],
    seed: u64,
    labels: &[String; 2],
    classes: &[String; 2],
    out: &mut Vec<Candidate>,
) {
    let mut game = Game::new(db, decks, seed).expect("valid decks");
    let mut agents = [GreedyAgent::new(seed * 2), GreedyAgent::new(seed * 2 + 1)];
    let mut last_turn = [u32::MAX; 2];
    for _ in 0..5_000 {
        let Some(seat) = game.deciding_seat() else {
            break;
        };
        if let Phase::Main(seat) = game.phase
            && game.turn != last_turn[seat.index()]
        {
            last_turn[seat.index()] = game.turn;
            out.push(Candidate {
                game: game.clone(),
                seat,
                turn: game.turn,
                deck: labels[seat.index()].clone(),
                class: classes[seat.index()].clone(),
            });
        }
        let action = agents[seat.index()].act(db, &game);
        game.step(db, action).expect("legal action must succeed");
    }
}

/// 開始盤面の手番のプレイヤーの知識だけから作った候補。相手のデッキのリストは公開として読む。
/// 上限に届いて作れなければ `None`。
pub fn candidate_board(db: &CardDb, candidate: &Candidate, index: usize) -> Option<Game> {
    let knowledge =
        PlayerKnowledge::observe(&candidate.game, candidate.seat).expect("a decision point");
    let list = open_decklist(&candidate.game, candidate.seat).expect("a sealed game");
    let seed = 0x9E37_79B9_7F4A_7C15 ^ index as u64;
    match generate(db, &knowledge, &KnownList::new(list), seed) {
        Ok(candidate) => Some(candidate.game),
        Err(GenerateError::LimitReached) => None,
        Err(e) => panic!("a candidate: {e}"),
    }
}

/// 盤面をターンの番号に散らして残す。
/// 各ターンの盤面から均等に `per_turn` 枚まで、全体で `boards` 枚まで。
pub fn sample(candidates: &[Candidate], per_turn: usize, boards: usize) -> Vec<Candidate> {
    let mut by_turn: BTreeMap<u32, Vec<&Candidate>> = BTreeMap::new();
    for candidate in candidates {
        by_turn.entry(candidate.turn).or_default().push(candidate);
    }
    let turns = by_turn.len().max(1);
    let per_turn = per_turn.min(boards.div_ceil(turns).max(1));
    let mut picked = Vec::new();
    for group in by_turn.values() {
        let k = per_turn.min(group.len());
        for i in 0..k {
            picked.push(group[i * group.len() / k].clone());
        }
    }
    picked.truncate(boards);
    picked
}

/// `seat` の手札と場を、カード名つきで1行にする。
pub fn card_names(catalog: &CardCatalog, game: &Game, seat: Seat) -> String {
    let player = game.player(seat);
    let hand: Vec<String> = player
        .hand
        .iter()
        .map(|card| {
            catalog
                .get(card.card())
                .map_or("?", |meta| meta.def.name.as_str())
                .to_string()
        })
        .collect();
    let board: Vec<String> = player
        .board
        .iter()
        .map(|unit| {
            format!(
                "{} {}/{}",
                catalog
                    .get(unit.card)
                    .map_or("?", |meta| meta.def.name.as_str()),
                unit.atk,
                unit.life
            )
        })
        .collect();
    format!("hand[{}] board[{}]", hand.join(", "), board.join(", "))
}
