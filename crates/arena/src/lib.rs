//! 対局を回すサービス。
//!
//! デッキはカードIDの列、カードは [`CardDb`]、ネットの重みは値で受け取る。
//! ファイルを読まず、記録は1局ごとに値で呼び手へ渡す（全部の対局の記録を溜めない）。
//! スレッドの数は引数で受け、対局ごとの seed は `seed_offset + 対局の番号` にする。
//! このため集計はスレッドの数によらない。
//! スレッドを使うが、I/Oと標準出力はしない。

use cardsim_core::{CardDb, CardId, Class, Game, Outcome, Phase, Seat};
use cardsim_eumenides::{
    Agent, AzAgent, AzConfig, GreedyAgent, MctsAgent, MctsConfig, RandomAgent, play_game,
};
use cardsim_loadout::Format;
use cardsim_record::{Record, Recorder, SeatInput, note};

/// 対局する相手の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentKind {
    Random,
    Greedy,
    Mcts,
    Az,
}

impl AgentKind {
    /// 引数と記録に書く名前。
    pub fn name(self) -> &'static str {
        match self {
            Self::Random => "random",
            Self::Greedy => "greedy",
            Self::Mcts => "mcts",
            Self::Az => "az",
        }
    }
}

/// 席のデッキと、記録に書く見出し。
#[derive(Clone, Debug)]
pub struct Side {
    /// `Game::new` に渡すカードIDの列。
    pub deck: Vec<CardId>,
    /// 記録の席に書くデッキ名。無ければ書かない。
    pub name: Option<String>,
    pub class: Class,
}

/// 対局の設定。
#[derive(Clone, Debug)]
pub struct Matchup {
    /// A・Bの並び（先攻は `play_games` が seed から決める）。
    pub sides: [Side; 2],
    /// `sides` と同じ順の相手の種類。
    pub agents: [AgentKind; 2],
    /// ネットの重みを入れた、側ごとのMCTSの設定。
    pub mcts: [MctsConfig; 2],
    /// 側ごとのAZの設定。`AgentKind::Az` の側だけが持つ。
    pub az: [Option<AzConfig>; 2],
    /// 記録に書く、対局する形式。
    pub format: Format,
}

/// 対局の集計。A・Bは [`Matchup::sides`] の順。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub wins_a: u64,
    pub wins_b: u64,
    pub draws: u64,
    /// 手数の上限に当たって終わらなかった対局。
    pub stuck: u64,
    pub wins_a_first: u64,
    pub wins_a_second: u64,
    pub games_a_first: u64,
    pub games_a_second: u64,
    pub steps: usize,
    pub turns: u64,
    /// A側が候補を作れず、合法手から一様に選んだ手の数（`Agent::blind_moves`）。
    pub blind_moves_a: u64,
    /// B側が候補を作れず、合法手から一様に選んだ手の数。
    pub blind_moves_b: u64,
}

impl Stats {
    fn merge(&mut self, other: &Stats) {
        self.wins_a += other.wins_a;
        self.wins_b += other.wins_b;
        self.draws += other.draws;
        self.stuck += other.stuck;
        self.wins_a_first += other.wins_a_first;
        self.wins_a_second += other.wins_a_second;
        self.games_a_first += other.games_a_first;
        self.games_a_second += other.games_a_second;
        self.steps += other.steps;
        self.turns += other.turns;
        self.blind_moves_a += other.blind_moves_a;
        self.blind_moves_b += other.blind_moves_b;
    }
}

/// [`Matchup`] の対局を `games` 局回す。
///
/// `threads` 本のスレッドで回す。対局 `i` の seed は `seed_offset + i` で、`threads` によらない。
/// `record` があれば、終わった対局を1局ずつ `(seed, Record)` として呼び手へ渡す。
/// 記録はこの関数の中に溜めない。
pub fn play_games(
    db: &CardDb,
    matchup: &Matchup,
    games: u64,
    seed_offset: u64,
    threads: usize,
    max_steps: usize,
    record: Option<&(dyn Fn(u64, Record) + Sync)>,
) -> Stats {
    let workers = threads.max(1).min(games.max(1) as usize);
    let mut total = Stats::default();
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for worker in 0..workers {
            handles.push(scope.spawn(move || {
                let mut local = Stats::default();
                for game in (worker as u64..games).step_by(workers) {
                    let seed = seed_offset.wrapping_add(game);
                    let a_first = seed % 2 == 0;
                    if a_first {
                        local.games_a_first += 1;
                    } else {
                        local.games_a_second += 1;
                    }
                    // 席の順に並べた、デッキ・相手・記録の見出し。
                    let order = if a_first { [0, 1] } else { [1, 0] };
                    let decks = [
                        matchup.sides[order[0]].deck.clone(),
                        matchup.sides[order[1]].deck.clone(),
                    ];
                    let mut agent_a = make_agent(
                        matchup.agents[0],
                        seed.wrapping_mul(2),
                        &matchup.mcts[0],
                        matchup.az[0].as_ref(),
                    );
                    let mut agent_b = make_agent(
                        matchup.agents[1],
                        seed.wrapping_mul(2).wrapping_add(1),
                        &matchup.mcts[1],
                        matchup.az[1].as_ref(),
                    );
                    let mut agents: [&mut dyn Agent; 2] = if a_first {
                        [&mut *agent_a, &mut *agent_b]
                    } else {
                        [&mut *agent_b, &mut *agent_a]
                    };
                    let meta = GameMeta {
                        deck_names: [
                            matchup.sides[order[0]].name.clone(),
                            matchup.sides[order[1]].name.clone(),
                        ],
                        deck_classes: [
                            matchup.sides[order[0]].class,
                            matchup.sides[order[1]].class,
                        ],
                        agents: [
                            matchup.agents[order[0]].name().to_string(),
                            matchup.agents[order[1]].name().to_string(),
                        ],
                        format: matchup.format,
                    };
                    let played = match record {
                        Some(sink) => {
                            let (result, record) =
                                play_recorded(db, decks, seed, &mut agents, &meta, max_steps);
                            sink(seed, record);
                            result
                        }
                        None => play_game(db, decks, seed, &mut agents, max_steps),
                    };
                    local.blind_moves_a += u64::from(agent_a.blind_moves());
                    local.blind_moves_b += u64::from(agent_b.blind_moves());
                    match played {
                        Some((outcome, steps, turns)) => {
                            local.steps += steps;
                            local.turns += u64::from(turns);
                            match outcome {
                                Outcome::Draw => local.draws += 1,
                                Outcome::Win(seat) => {
                                    let a_won = (seat == Seat::First) == a_first;
                                    if a_won {
                                        local.wins_a += 1;
                                        if a_first {
                                            local.wins_a_first += 1;
                                        } else {
                                            local.wins_a_second += 1;
                                        }
                                    } else {
                                        local.wins_b += 1;
                                    }
                                }
                            }
                        }
                        None => local.stuck += 1,
                    }
                }
                local
            }));
        }
        for handle in handles {
            total.merge(&handle.join().expect("worker thread panicked"));
        }
    });
    total
}

/// 1局の記録に書く見出し。席の順。
struct GameMeta {
    deck_names: [Option<String>; 2],
    deck_classes: [Class; 2],
    agents: [String; 2],
    format: Format,
}

/// [`play_game`] に記録を足したもの。
/// 同じ行動を打ちながら、seed・デッキと、各行動およびその後の盤面のハッシュを書く。
fn play_recorded(
    db: &CardDb,
    decks: [Vec<CardId>; 2],
    seed: u64,
    agents: &mut [&mut dyn Agent; 2],
    meta: &GameMeta,
    max_steps: usize,
) -> (Option<(Outcome, usize, u32)>, Record) {
    let mut game = Game::new(db, decks.clone(), seed).expect("valid decks");
    let [first, second] = decks;
    let mut recorder = Recorder::new(
        &game,
        [
            SeatInput {
                deck: first,
                name: meta.deck_names[0].clone(),
                class: meta.deck_classes[0],
                agent: meta.agents[0].clone(),
            },
            SeatInput {
                deck: second,
                name: meta.deck_names[1].clone(),
                class: meta.deck_classes[1],
                agent: meta.agents[1].clone(),
            },
        ],
        meta.format,
    )
    .expect("the new game is sealed, so it can be recorded");
    let result = loop {
        if let Phase::Over(outcome) = game.phase {
            break Some((outcome, recorder.len(), game.turn));
        }
        if recorder.len() >= max_steps {
            break None;
        }
        let seat = game.deciding_seat().expect("the game is not over");
        let action = agents[seat.index()].act(db, &game);
        // 盤面を複製する代わりに、行動の前の盤面から行に書くカードを写す。
        let note = note(&game, action);
        game.step(db, action).expect("legal action must succeed");
        recorder
            .record_with(&note, action, &game)
            .expect("the new game is sealed");
    };
    (result, recorder.finish(&game))
}

fn make_agent(
    kind: AgentKind,
    seed: u64,
    mcts_config: &MctsConfig,
    az_config: Option<&AzConfig>,
) -> Box<dyn Agent> {
    match kind {
        AgentKind::Random => Box::new(RandomAgent::new(seed)),
        AgentKind::Greedy => Box::new(GreedyAgent::new(seed)),
        AgentKind::Mcts => Box::new(MctsAgent::new(seed, mcts_config.clone())),
        AgentKind::Az => Box::new(AzAgent::new(
            seed,
            az_config
                .expect("AzAgent requires a policy-value net")
                .clone(),
        )),
    }
}

/// 合法手から一様ランダムに選んで1局プレイする。
/// 結果と打った行動の数を返す。
/// `max_steps` に当たったら `None`。
pub fn random_game(
    db: &CardDb,
    decks: [Vec<CardId>; 2],
    seed: u64,
    max_steps: usize,
) -> Option<(Outcome, usize)> {
    let mut game = Game::new(db, decks, seed).expect("valid decks");
    let mut rng = cardsim_core::Rng::new(seed ^ 0xA5A5_5A5A);
    for step in 0..max_steps {
        if let cardsim_core::Phase::Over(outcome) = game.phase {
            return Some((outcome, step));
        }
        let actions = game.legal_actions(db);
        let action = actions[rng.below(actions.len())];
        game.step(db, action).expect("legal action must apply");
    }
    None
}
