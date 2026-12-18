//! 固定の組み合わせと乱数の種で回す対局のフィンガープリント。
//! 合法手の並びと、各手の出来事の順および公開範囲を書き出す。
//! 両プレイヤーから見える盤面と隠れた領域の記録も含め、対局ごとの要約を保存値と照合する。
//! デッキを足し引きすると組が変わるので、フィンガープリントを作り直す。
//! 要約を作り直すときは `$env:UPDATE_BEHAVIOR_FINGERPRINTS=1; cargo test -p cardsim-cards --test behavior_fingerprint`。

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use cardsim_core::{CardDb, Game, Outcome, Phase, Seat};

#[path = "../../core/tests/game/observer.rs"]
pub mod observer;

use observer::{Numbers, action_text, observer_block, render_moment_truth};

const LIST: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/behavior_fingerprints.txt"
);

/// 対局を打ち切る手数の上限。終局か打ち切りかも要約に含める。
const MAX_ACTIONS: usize = 600;

/// パス順に並べた `fixtures/decks/` の全デッキを先攻に使う。
/// 後攻には指定の数だけ先のデッキを使い、末尾を越えたら先頭に戻る。
const SECOND_OFFSETS: [usize; 3] = [1, 7, 13];

/// 合法手を選ぶための乱数生成器。対局内の乱数とは独立。
struct TestRng(u64);

impl TestRng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        assert!(n > 0);
        ((u128::from(self.next_u64()) * n as u128) >> 64) as usize
    }
}

/// FNV-1aの64ビットハッシュ。
fn hash_text(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn hash_text_32(text: &str) -> u32 {
    hash_text(text) as u32
}

fn fixture_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/decks")
}

fn collect_damo_paths(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
            .map(|entry| entry.expect("directory entry").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, root, out);
            } else if path.extension().is_some_and(|ext| ext == "damo") {
                let relative = path.strip_prefix(root).expect("under fixtures/decks");
                let text = relative
                    .components()
                    .map(|component| component.as_os_str().to_str().expect("UTF-8 deck path"))
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(text);
            }
        }
    }

    let mut paths = Vec::new();
    walk(root, root, &mut paths);
    paths.sort();
    paths
}

fn load_deck(root: &Path, path: &str) -> Vec<cardsim_core::CardId> {
    let file = cardsim_files::load_deck(&root.join(path))
        .unwrap_or_else(|e| panic!("load deck {path}: {e}"));
    file.deck_list().expand()
}

fn phase_name(phase: Phase) -> String {
    match phase {
        Phase::Mulligan(seat) => format!("Mulligan({})", seat_name(seat)),
        Phase::Main(seat) => format!("Main({})", seat_name(seat)),
        Phase::Choosing(seat) => format!("Choosing({})", seat_name(seat)),
        Phase::Over(Outcome::Win(seat)) => format!("Over(Win({}))", seat_name(seat)),
        Phase::Over(Outcome::Draw) => "Over(Draw)".to_string(),
    }
}

fn seat_name(seat: Seat) -> &'static str {
    match seat {
        Seat::First => "First",
        Seat::Second => "Second",
    }
}

struct GameRun {
    key: String,
    seed: u64,
    game_hash: u64,
    action_hashes: Vec<u32>,
    action_texts: Vec<String>,
}

fn play_one(db: &CardDb, root: &Path, first_path: &str, second_path: &str, seed: u64) -> GameRun {
    let first = load_deck(root, first_path);
    let second = load_deck(root, second_path);
    let mut game = Game::new(db, [first, second], seed).expect("valid fixture decks");
    let mut rng = TestRng::new(seed ^ 0xE173_B3A7_0000_0001);
    let mut truth_numbers = Numbers::new();
    let mut observer_numbers = [Numbers::new(), Numbers::new()];
    let mut action_texts = Vec::new();
    let mut action_hashes = Vec::new();
    let mut whole_text = String::new();

    let mut steps = 0usize;
    while !game.is_over() && steps < MAX_ACTIONS {
        let legal = game.legal_actions(db);
        assert!(
            !legal.is_empty(),
            "seed {seed} step {steps}: no legal action while not over"
        );
        let action = legal[rng.below(legal.len())];
        let trace_start = game.trace().map_or(0, cardsim_core::Trace::len);

        let mut text = String::new();
        writeln!(text, "step {steps}").unwrap();
        writeln!(text, "turns={} phase={}", game.turn, phase_name(game.phase)).unwrap();
        writeln!(text, "legal:").unwrap();
        for legal_action in &legal {
            writeln!(text, "  {}", action_text(*legal_action)).unwrap();
        }
        writeln!(text, "action: {}", action_text(action)).unwrap();

        let moments = game
            .step_recording(db, action)
            .unwrap_or_else(|e| panic!("seed {seed} step {steps}: {action:?}: {e:?}"));
        writeln!(text, "moments:").unwrap();
        if moments.is_empty() {
            writeln!(text, "  (none)").unwrap();
        } else {
            for moment in &moments {
                writeln!(
                    text,
                    "  {}",
                    render_moment_truth(moment, &mut truth_numbers)
                )
                .unwrap();
            }
        }
        for (seat, numbers) in [Seat::First, Seat::Second]
            .into_iter()
            .zip(observer_numbers.iter_mut())
        {
            let block = observer_block(seat, &game, db, &moments, trace_start, numbers);
            text.push_str(&block);
        }

        action_hashes.push(hash_text_32(&text));
        whole_text.push_str(&text);
        action_texts.push(text);
        steps += 1;
    }

    writeln!(
        whole_text,
        "end: steps={steps} over={} turns={} phase={}",
        game.is_over(),
        game.turn,
        phase_name(game.phase)
    )
    .unwrap();
    let key = format!("{first_path}+{second_path}");
    GameRun {
        key,
        seed,
        game_hash: hash_text(&whole_text),
        action_hashes,
        action_texts,
    }
}

fn run_games() -> Vec<GameRun> {
    let db = cardsim_cards::card_db();
    let root = fixture_root();
    let decks = collect_damo_paths(&root);
    assert!(!decks.is_empty(), "no .damo decks under {}", root.display());
    let mut runs = Vec::new();
    let mut pair = 0u64;
    for &offset in &SECOND_OFFSETS {
        for i in 0..decks.len() {
            pair += 1;
            let first = &decks[i];
            let second = &decks[(i + offset) % decks.len()];
            runs.push(play_one(&db, &root, first, second, pair));
        }
    }
    runs
}

fn summary_line(run: &GameRun) -> String {
    let hashes = run
        .action_hashes
        .iter()
        .map(|hash| format!("{hash:08x}"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{} seed={} game={:016x} actions={} {}",
        run.key,
        run.seed,
        run.game_hash,
        run.action_hashes.len(),
        hashes
    )
}

#[test]
fn the_behavior_fingerprint_matches() {
    let runs = run_games();
    let mut now = String::new();
    for run in &runs {
        writeln!(now, "{}", summary_line(run)).unwrap();
    }

    if std::env::var_os("UPDATE_BEHAVIOR_FINGERPRINTS").is_some() {
        std::fs::write(LIST, &now).expect("write behavior fingerprint list");
        return;
    }

    let saved = std::fs::read_to_string(LIST).unwrap_or_else(|e| {
        panic!("read {LIST}: {e} (regenerate it with UPDATE_BEHAVIOR_FINGERPRINTS=1)")
    });

    let saved_lines: Vec<&str> = saved.lines().collect();
    for (index, run) in runs.iter().enumerate() {
        let current = summary_line(run);
        let Some(saved_line) = saved_lines.get(index) else {
            panic!(
                "the behavior fingerprint list is missing game {index} ({} seed {}); regenerate it with UPDATE_BEHAVIOR_FINGERPRINTS=1",
                run.key, run.seed
            );
        };
        if *saved_line == current {
            continue;
        }
        let fields: Vec<&str> = saved_line.split_whitespace().collect();
        assert!(
            fields.len() == 4 || fields.len() == 5,
            "line {} of {LIST} is malformed",
            index + 1
        );
        let current_head = format!("{} seed={}", run.key, run.seed);
        let saved_head = format!("{} {}", fields[0], fields[1]);
        assert!(
            saved_head == current_head,
            "the game list changed at game {index}: saved `{saved_head}`, now `{current_head}` (decks under fixtures/decks were added or removed); regenerate it with UPDATE_BEHAVIOR_FINGERPRINTS=1"
        );
        let saved_hashes = fields.get(4).copied().unwrap_or("");
        let saved_actions: Vec<&str> = if saved_hashes.is_empty() {
            Vec::new()
        } else {
            saved_hashes.split(',').collect()
        };
        let current_actions: Vec<String> = run
            .action_hashes
            .iter()
            .map(|hash| format!("{hash:08x}"))
            .collect();
        let common = saved_actions.len().min(current_actions.len());
        let mismatched_action =
            (0..common).find(|&action| saved_actions[action] != current_actions[action]);
        if let Some(action) = mismatched_action {
            let detail = run.action_texts.get(action).map_or_else(
                || "(no such action in this game)\n".to_string(),
                Clone::clone,
            );
            panic!(
                "behavior fingerprint mismatch in game {index} ({} seed {}), action {action}\n\
                 saved: {saved_line}\n\
                 now:   {current}\n\
                 action write-out:\n{detail}",
                run.key, run.seed
            );
        }
        if saved_actions.len() != current_actions.len() {
            let detail = run
                .action_texts
                .last()
                .map_or_else(|| "(no actions in this game)\n".to_string(), Clone::clone);
            panic!(
                "behavior fingerprint mismatch in game {index} ({} seed {}): saved has {} actions, now {} actions; the first {common} actions are the same\n\
                 saved: {saved_line}\n\
                 now:   {current}\n\
                 last action write-out:\n{detail}",
                run.key,
                run.seed,
                saved_actions.len(),
                current_actions.len()
            );
        }
        let detail = run
            .action_texts
            .last()
            .map_or_else(|| "(no actions in this game)\n".to_string(), Clone::clone);
        panic!(
            "behavior fingerprint mismatch in game {index} ({} seed {}): all actions are the same; only the end line differs\n\
             saved: {saved_line}\n\
             now:   {current}\n\
             last action write-out:\n{detail}",
            run.key, run.seed
        );
    }
    assert!(
        saved_lines.len() <= runs.len(),
        "the behavior fingerprint list has {} lines, expected {}; regenerate it with UPDATE_BEHAVIOR_FINGERPRINTS=1",
        saved_lines.len(),
        runs.len()
    );
}
