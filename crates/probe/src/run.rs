//! 1回の実行の依頼を受け、対局を回して集計の行を返す。
//!
//! カードデータ・デッキ・ネットの重みをここで読み、対局そのものは [`cardsim_arena`] に任せる。
//! 記録は [`cardsim_files`] で1局ずつファイルに書く。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use cardsim_arena::{AgentKind, Matchup, Side, Stats, play_games};
use cardsim_cards::CardIdTable;
use cardsim_core::{CardDb, CardId};
use cardsim_deckcheck::{
    DECK_SIZE, DeckProblem, card_definition_ids, check_deck_in, unscripted_cards,
};
use cardsim_eumenides::{AzConfig, AzNet, Leaf, MctsConfig, NetLeaf, Rollout};
use cardsim_files::{DataDirs, deck_display_name, file_stamp, load_deck, open_catalog, write_file};
use cardsim_kamo::{DeckFile, Record, class_name, refresh_annotations};
use cardsim_loadout::{Environment, Format, FormatWord};

use crate::card_data::card_db;
use crate::options::{choose_game_format, describe_format, describe_format_mismatch};

/// 1回の実行の依頼。端末の引数の値をそのまま写す。
#[derive(Clone, Debug)]
pub struct Request {
    pub games: u64,
    pub agent_a: AgentKind,
    pub agent_b: AgentKind,
    pub deck_a: PathBuf,
    pub deck_b: PathBuf,
    pub environment: Option<Environment>,
    pub format: Option<FormatWord>,
    pub seed_offset: u64,
    /// 記録を書くディレクトリ。無ければ書かない。
    pub record: Option<PathBuf>,
    /// MCTSの値のネット。`agent_a`・`agent_b` が `Mcts` のときだけ使う。
    pub net_a: Option<PathBuf>,
    pub net_b: Option<PathBuf>,
    /// AZの方策価値のネット。`agent_a`・`agent_b` が `Az` のときだけ使う。
    pub az_a: Option<PathBuf>,
    pub az_b: Option<PathBuf>,
    /// MCTSの候補数。`--candidates` と個別の指定のどちらを採るかは端末の引数が決める。
    pub mcts_candidates: Option<usize>,
    /// AZの候補数。
    pub az_candidates: Option<usize>,
    pub iterations: Option<usize>,
    pub sims: Option<usize>,
    pub c_puct: Option<f32>,
    pub eval_scale: Option<f32>,
    pub horizon: Option<u32>,
    pub rollout: Option<Rollout>,
}

/// 実行の結果。
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// 標準出力に出す行（集計）。
    pub lines: Vec<String>,
}

/// 対局を始められなかった理由。1つ1つが `error: ` を付けて出る。
#[derive(Clone, Debug)]
pub struct Failure {
    pub messages: Vec<String>,
}

impl Failure {
    fn new(message: impl Into<String>) -> Self {
        Self {
            messages: vec![message.into()],
        }
    }
}

/// 依頼を実行する。
/// 目録を作り直した知らせと警告は、分かった時点で `tell` に渡す（長い対局の前に見えるように、結果に溜めない）。
/// 使い方の誤りと、対局を始められない理由は [`Failure`] で返す（終了コード2は呼び手が決める）。
pub fn run(request: &Request, tell: &mut dyn FnMut(&str)) -> Result<Report, Failure> {
    let deck_a = load_deck(&request.deck_a).map_err(Failure::new)?;
    let deck_b = load_deck(&request.deck_b).map_err(Failure::new)?;
    let table = cardsim_cards::card_id_table();
    let format = choose_game_format(
        request.environment,
        request.format,
        [&deck_a, &deck_b],
        &table,
    )
    .map_err(|error| Failure::new(describe_format_mismatch(error)))?;
    let dirs = DataDirs::from_env(None).map_err(Failure::new)?;
    let cards_json = dirs.cards_json(cardsim_data::DataLang::Ja);
    let db = open_card_data(&cards_json, dirs.catalog_dir(), &table, format, tell)
        .map_err(Failure::new)?;
    finish(request, &deck_a, &deck_b, &db, &table, format, tell)
}

/// 目録を開いた後の実行。
fn finish(
    request: &Request,
    deck_a: &DeckFile,
    deck_b: &DeckFile,
    db: &CardDb,
    table: &CardIdTable,
    format: Format,
    tell: &mut dyn FnMut(&str),
) -> Result<Report, Failure> {
    let mut notes = Vec::new();
    for (deck, path) in [(&deck_a, &request.deck_a), (&deck_b, &request.deck_b)] {
        let problems = deck_problems(deck, db, table, format);
        if !problems.is_empty() {
            return Err(Failure {
                messages: problems
                    .into_iter()
                    .map(|problem| format!("deck \"{}\" cannot be used: {problem}", path.display()))
                    .collect(),
            });
        }
        if let Some(notice) = unscripted_warning(deck, path, db) {
            notes.push(notice);
        }
    }
    // 2つのデッキを検査し終えてから警告を出す（分ける前と同じ順）。
    for note in &notes {
        tell(note);
    }

    let name_a = deck_display_name(deck_a, &request.deck_a);
    let name_b = deck_display_name(deck_b, &request.deck_b);
    let deck_a_ids = card_definition_ids(&deck_a.deck_list(), table)
        .map_err(|error| Failure::new(format!("deck \"{name_a}\": {error}")))?;
    let deck_b_ids = card_definition_ids(&deck_b.deck_list(), table)
        .map_err(|error| Failure::new(format!("deck \"{name_b}\": {error}")))?;

    let mcts_a = mcts_config(request, request.net_a.as_deref(), db).map_err(Failure::new)?;
    let mcts_b = mcts_config(request, request.net_b.as_deref(), db).map_err(Failure::new)?;
    let az_a = match request.agent_a {
        AgentKind::Az => {
            Some(az_config(request, request.az_a.as_deref(), db).map_err(Failure::new)?)
        }
        _ => None,
    };
    let az_b = match request.agent_b {
        AgentKind::Az => {
            Some(az_config(request, request.az_b.as_deref(), db).map_err(Failure::new)?)
        }
        _ => None,
    };

    let matchup = Matchup {
        sides: [
            Side {
                deck: deck_a_ids,
                name: deck_a.deck.name().map(str::to_string),
                class: deck_a.class(),
            },
            Side {
                deck: deck_b_ids,
                name: deck_b.deck.name().map(str::to_string),
                class: deck_b.class(),
            },
        ],
        agents: [request.agent_a, request.agent_b],
        mcts: [mcts_a, mcts_b],
        az: [az_a, az_b],
        format,
    };

    let record_dir = request.record.clone();
    if let Some(dir) = &record_dir {
        std::fs::create_dir_all(dir)
            .unwrap_or_else(|error| panic!("create {}: {error}", dir.display()));
    }
    let games = request.games;
    let workers = std::thread::available_parallelism()
        .map(std::num::NonZero::get)
        .unwrap_or(1)
        .min(games.max(1) as usize);
    let start = Instant::now();
    let db_ref = db;
    let write = record_dir.map(|dir| {
        move |seed: u64, mut record: Record| {
            refresh_annotations(&mut record, &|id| {
                db_ref.contains(id).then(|| db_ref.get(id).name.as_str())
            });
            let stamp = file_stamp();
            let mut path = dir.join(format!("{stamp}-{seed:016x}.kamo"));
            let mut suffix = 1;
            while path.exists() {
                path = dir.join(format!("{stamp}-{seed:016x}-{suffix}.kamo"));
                suffix += 1;
            }
            write_file(&path, &record).unwrap_or_else(|error| panic!("write record: {error}"));
        }
    });
    let sink: Option<&(dyn Fn(u64, Record) + Sync)> = write
        .as_ref()
        .map(|write| write as &(dyn Fn(u64, Record) + Sync));
    let stats = play_games(
        db,
        &matchup,
        games,
        request.seed_offset,
        workers,
        20_000,
        sink,
    );
    let secs = start.elapsed().as_secs_f64();

    let Stats {
        wins_a,
        wins_b,
        draws,
        stuck,
        wins_a_first,
        wins_a_second,
        games_a_first,
        games_a_second,
        steps,
        turns,
        blind_moves_a,
        blind_moves_b,
    } = stats;
    let pct_a = 100.0 * wins_a as f64 / games.max(1) as f64;
    let pct_b = 100.0 * wins_b as f64 / games.max(1) as f64;
    let pct_a_first = if games_a_first > 0 {
        100.0 * wins_a_first as f64 / games_a_first as f64
    } else {
        0.0
    };
    let pct_a_second = if games_a_second > 0 {
        100.0 * wins_a_second as f64 / games_a_second as f64
    } else {
        0.0
    };
    let avg_actions = steps as f64 / games.max(1) as f64;
    let avg_turns = turns as f64 / games.max(1) as f64;
    let games_per_sec = games as f64 / secs;
    let decisions_per_sec = steps as f64 / secs;

    let mut lines = vec![
        format!(
            "{name_a}({}) vs {name_b}({}): {games} games",
            request.agent_a.name(),
            request.agent_b.name()
        ),
        format!(
            "  {name_a}: {wins_a} ({pct_a:.1}%)  {name_b}: {wins_b} ({pct_b:.1}%)  draws: {draws}  hit step limit: {stuck}"
        ),
        format!(
            "  {name_a} first: {wins_a_first}/{games_a_first} ({pct_a_first:.1}%)  {name_a} second: {wins_a_second}/{games_a_second} ({pct_a_second:.1}%)"
        ),
        format!(
            "  avg actions/game {avg_actions:.1}, avg turns/game {avg_turns:.1}, {games_per_sec:.1} games/s, {decisions_per_sec:.0} decisions/s"
        ),
    ];
    // 候補なしで指した手があれば、勝率への影響を判断できるように手数も示す。
    if blind_moves_a > 0 || blind_moves_b > 0 {
        lines.push(format!(
            "  blind moves (no candidate): {name_a} {blind_moves_a}  {name_b} {blind_moves_b}"
        ));
    }
    Ok(Report { lines })
}

/// 目録を開き、`format` の環境の `CardDb` を作る。作り直した知らせと警告は `tell` に渡す。
fn open_card_data(
    cards_json: &Path,
    cache_dir: &Path,
    table: &CardIdTable,
    format: Format,
    tell: &mut dyn FnMut(&str),
) -> Result<CardDb, String> {
    let opened = open_catalog(cards_json, cache_dir)
        .map_err(|error| format!("failed to load the card data: {cards_json:?}\n{error}"))?;
    // 知らせは CardDb を作る前に出す（作るのに失敗しても見える）。
    if let Some(reason) = &opened.rebuilt {
        tell(&format!(
            "rebuilt the card catalog from {} ({reason})",
            cards_json.display()
        ));
    }
    if let Some(warning) = &opened.cache_warning {
        tell(&format!("warning: {warning}"));
    }
    card_db(&opened.catalog, table, Some(format.environment))
        .map_err(|error| format!("failed to build the card database: {cards_json:?}\n{error}"))
}

/// 依頼の値から席のMCTSの設定を作る。`net` があれば葉をネットにする。
fn mcts_config(request: &Request, net: Option<&Path>, db: &CardDb) -> Result<MctsConfig, String> {
    let mut config = MctsConfig::default();
    if let Some(candidates) = request.mcts_candidates {
        config.candidates = candidates;
    }
    if let Some(iterations) = request.iterations {
        config.iterations = iterations;
    }
    if let Some(scale) = request.eval_scale {
        config.eval_scale = scale;
    }
    if let Some(horizon) = request.horizon {
        config.horizon_turns = horizon;
    }
    if let Some(rollout) = request.rollout {
        config.rollout = rollout;
    }
    if let Some(path) = net {
        let leaf = NetLeaf::from_bytes(&read_net(path)?, db)?;
        config.leaf = Leaf::Net(Arc::new(leaf));
    }
    Ok(config)
}

/// 依頼の値から席のAZの設定を作る。
fn az_config(request: &Request, net: Option<&Path>, db: &CardDb) -> Result<AzConfig, String> {
    let path = net.expect("--az-a / --az-b is required for an az agent");
    let mut config = AzConfig::new(Arc::new(AzNet::from_bytes(&read_net(path)?, db)?));
    config.candidates = request.az_candidates.unwrap_or(4);
    config.sims = request.sims.unwrap_or(100);
    config.c_puct = request.c_puct.unwrap_or(1.5);
    Ok(config)
}

/// `deck` を対局の形式で検査し、問題を英語の1行にする。
fn deck_problems(deck: &DeckFile, db: &CardDb, table: &CardIdTable, format: Format) -> Vec<String> {
    let deck = deck.deck_list();
    let Err(problems) = check_deck_in(&deck, db, table, format, cardsim_cards::LIMITS) else {
        return Vec::new();
    };
    problems
        .iter()
        .map(|problem| describe_deck_problem(problem, format, db))
        .collect()
}

/// デッキ検査の問題を英語の1行にする。
fn describe_deck_problem(problem: &DeckProblem, format: Format, db: &CardDb) -> String {
    match problem {
        DeckProblem::Incomplete { cards } => {
            format!("incomplete deck: {cards} cards (a deck has {DECK_SIZE})")
        }
        DeckProblem::TooManyCards { cards } => {
            format!("too many cards: {cards} (a deck has {DECK_SIZE})")
        }
        DeckProblem::TooManyCopies {
            card,
            cards,
            count,
            limit,
        } => {
            let ids: Vec<String> = cards.iter().map(std::string::ToString::to_string).collect();
            let name = &db.get(*card).name;
            format!(
                "{count} cards share the name \"{name}\" ({limit} at most): {}",
                ids.join(", ")
            )
        }
        DeckProblem::WrongClass { class, cards } => {
            let ids: Vec<String> = cards.iter().map(std::string::ToString::to_string).collect();
            format!(
                "these cards are outside the deck's class ({}): {}",
                class_name(*class),
                ids.join(", ")
            )
        }
        DeckProblem::Unavailable { cards } => {
            let ids: Vec<String> = cards.iter().map(std::string::ToString::to_string).collect();
            format!(
                "these cards are not usable in the {}: {}",
                describe_format(format),
                ids.join(", ")
            )
        }
        DeckProblem::UnknownLimits { serial, newest } => {
            format!("the limits list {serial} is not in this build (the newest is {newest})")
        }
    }
}

/// スクリプトの無いカードを持つデッキの警告。無ければ `None`。
fn unscripted_warning(deck: &DeckFile, path: &Path, db: &CardDb) -> Option<String> {
    let deck = deck.deck_list();
    let unscripted = unscripted_cards(&deck);
    if unscripted.is_empty() {
        return None;
    }
    let names: Vec<String> = unscripted
        .iter()
        .map(|&id| {
            let name = if db.contains(CardId::new(id)) {
                db.get(CardId::new(id)).name.as_str()
            } else {
                "?"
            };
            format!("{id} ({name})")
        })
        .collect();
    Some(format!(
        "warning: deck '{}' contains unscripted cards: {}",
        path.display(),
        names.join(", ")
    ))
}

/// ネットのファイルを読む。読み込みは shell の仕事。
fn read_net(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("failed to read {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 環境の外のデッキは、止めずに、使えない理由をすべて英語で並べる。
    #[test]
    fn a_deck_outside_the_environment_lists_every_problem() {
        let table = cardsim_cards::card_id_table();
        let db = card_db(&cardsim_data::CardCatalog::default(), &table, None)
            .expect("the newest environment");
        let format = cardsim_cards::newest_format(FormatWord::Rotation, &table);
        let deck = cardsim_kamo::parse_deck(
            "damo 1\ndeck-name \"old\"\nclass dragon\ncard 10141310 count:40\n",
        )
        .expect("the deck parses");
        let problems = deck_problems(&deck, &db, &table, format);
        let text = problems.join("\n");
        // (card:10141310) は第1弾のカードで、ローテーションの外。
        assert!(text.contains("not usable"), "{text}");
        assert!(text.contains("10141310"), "{text}");
        assert!(text.contains("40 cards share the name"), "{text}");
    }
}
