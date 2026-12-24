//! 対局を回して集計を出す開発の道具（example `match`）。
//!
//! clap の引数の宣言と、[`cardsim_probe::run`] を呼んで出力することだけを持つ。
//! 対局の回し方・ファイルの形は lib で決める。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the command line entry point prints the results"
)]

use std::path::PathBuf;

use clap::Parser;
use clap::builder::TypedValueParser as _;

use cardsim_probe::{
    AgentKind, Environment, FormatWord, Request, Rollout, parse_agent_kind, parse_environment,
    parse_format, parse_rollout, run,
};

#[derive(Debug, Parser)]
#[command(
    name = "match",
    about = "Plays `games` games between two agents on the card ID table built into the build, with names, texts and images from fetched/cards.json (the card catalog is cached in cache/)",
    long_about = "Plays `games` games between two agents on the card ID table built into the build, with names, texts and images from fetched/cards.json (the card catalog is cached in cache/).\n\nThe card ID table decides the usable sets and the card numbers. --env chooses the environment and its revision. --format chooses the format word. What is not given comes from the format rows of the two decks: the words must agree; without --env the newest form of that word is played, except that the two default decks are played in the environment they were built in. A deck's format row names the format it was built for and the environment it was built in; the environment does not decide the game's. Decks without a format row mean unlimited. The record says which format it was played in."
)]
struct Cli {
    #[arg(
        value_name = "games",
        default_value_t = 1000,
        help = "Number of games to play"
    )]
    games: u64,
    #[arg(
        long = "a",
        value_name = "kind",
        value_parser = clap::builder::PossibleValuesParser::new(["random", "greedy", "mcts", "az"])
            .map(|value: String| parse_agent_kind(&value).expect("a possible value")),
        default_value = "random",
        help = "Agent on side A"
    )]
    agent_a: AgentKind,
    #[arg(
        long = "b",
        value_name = "kind",
        value_parser = clap::builder::PossibleValuesParser::new(["random", "greedy", "mcts", "az"])
            .map(|value: String| parse_agent_kind(&value).expect("a possible value")),
        default_value = "random",
        help = "Agent on side B"
    )]
    agent_b: AgentKind,
    #[arg(
        long,
        value_name = "path",
        default_value = cardsim_probe::SWORD_DECK,
        help = "Deck on side A"
    )]
    deck_a: String,
    #[arg(
        long,
        value_name = "path",
        default_value = cardsim_probe::DRAGON_DECK,
        help = "Deck on side B"
    )]
    deck_b: String,
    #[arg(long, value_name = "N[.R]", value_parser = parse_environment, help = "Play in environment N.R (the Nth card set at revision R); R defaults to the newest revision of N. Without it the newest form of the decks' format word is played, except that the two default decks are played in the environment they were built in")]
    env: Option<Environment>,
    #[arg(long, value_name = "word", value_parser = parse_format, help = "Format of the games: rotation, unlimited or infinity; unlimited reads the newest banned/restricted list. Without it the decks' format rows decide (their words must agree)")]
    format: Option<FormatWord>,
    #[arg(
        long,
        value_name = "N",
        default_value_t = 0,
        help = "Added to every game seed"
    )]
    seed_offset: u64,
    #[arg(
        long,
        value_name = "dir",
        help = "Write every game as a .kamo file in this directory"
    )]
    record: Option<String>,
    #[arg(long, value_name = "N", help = "MCTS iterations per decision")]
    iters: Option<usize>,
    #[arg(long, value_name = "N", help = "Candidates of MCTS and AZ")]
    candidates: Option<usize>,
    #[arg(long, value_name = "N", help = "Candidates of MCTS only")]
    mcts_candidates: Option<usize>,
    #[arg(long, value_name = "N", help = "Candidates of AZ only")]
    az_candidates: Option<usize>,
    // `--candidates` が個別の指定より後に書かれたか。`cli_from_matches` が書き込む。
    #[arg(skip)]
    candidates_last_for_mcts: bool,
    #[arg(skip)]
    candidates_last_for_az: bool,
    #[arg(
        long,
        value_name = "X",
        allow_negative_numbers = true,
        help = "Evaluation scale of MCTS"
    )]
    scale: Option<f32>,
    #[arg(long, value_name = "N", help = "Horizon of MCTS in turns")]
    horizon: Option<u32>,
    #[arg(long, value_name = "kind", value_parser = clap::builder::PossibleValuesParser::new(["random", "greedy"])
        .map(|value: String| parse_rollout(&value).expect("a possible value")), help = "Rollout of MCTS: random or greedy")]
    rollout: Option<Rollout>,
    #[arg(
        long,
        value_name = "path",
        help = "Value net of side A (with --a mcts)"
    )]
    net_a: Option<String>,
    #[arg(
        long,
        value_name = "path",
        help = "Value net of side B (with --b mcts)"
    )]
    net_b: Option<String>,
    #[arg(
        long,
        value_name = "path",
        required_if_eq("agent_a", "az"),
        help = "Policy-value net of side A (with --a az)"
    )]
    az_a: Option<String>,
    #[arg(
        long,
        value_name = "path",
        required_if_eq("agent_b", "az"),
        help = "Policy-value net of side B (with --b az)"
    )]
    az_b: Option<String>,
    #[arg(long, value_name = "N", help = "AZ simulations per decision")]
    sims: Option<usize>,
    #[arg(
        long,
        value_name = "X",
        allow_negative_numbers = true,
        help = "AZ exploration constant"
    )]
    c_puct: Option<f32>,
}

impl Cli {
    /// MCTSの候補数。`--candidates` と `--mcts-candidates` は後に書いたほうが勝つ。
    fn mcts_candidates_value(&self) -> Option<usize> {
        match (self.candidates, self.mcts_candidates) {
            (Some(both), Some(only)) => Some(if self.candidates_last_for_mcts {
                both
            } else {
                only
            }),
            (both, only) => only.or(both),
        }
    }

    /// AZの候補数。`--candidates` と `--az-candidates` は後に書いたほうが勝つ。
    fn az_candidates_value(&self) -> Option<usize> {
        match (self.candidates, self.az_candidates) {
            (Some(both), Some(only)) => Some(if self.candidates_last_for_az {
                both
            } else {
                only
            }),
            (both, only) => only.or(both),
        }
    }

    /// 値が組み合わせで決まる引数の検査。clap の誤りとして出し、終了コードは2になる。
    fn check_pairs(&self) -> Result<(), clap::Error> {
        use clap::CommandFactory;
        use clap::error::ErrorKind;
        let fail =
            |message: String| Err(Cli::command().error(ErrorKind::ArgumentConflict, message));
        for (side, kind, net, az) in [
            ("a", self.agent_a, &self.net_a, &self.az_a),
            ("b", self.agent_b, &self.net_b, &self.az_b),
        ] {
            if net.is_some() && kind != AgentKind::Mcts {
                return fail(format!("--net-{side} needs --{side} mcts"));
            }
            if az.is_some() && kind != AgentKind::Az {
                return fail(format!("--az-{side} needs --{side} az"));
            }
        }
        Ok(())
    }

    /// `--env` を優先する。指定が無く両方が既定のデッキなら、デッキを組んだ環境を使う。
    fn environment(&self) -> Option<Environment> {
        let default_decks =
            self.deck_a == cardsim_probe::SWORD_DECK && self.deck_b == cardsim_probe::DRAGON_DECK;
        self.env
            .or_else(|| default_decks.then_some(cardsim_probe::DECKS_ENVIRONMENT))
    }

    /// 対局を回す依頼。
    fn request(&self) -> Request {
        Request {
            games: self.games,
            agent_a: self.agent_a,
            agent_b: self.agent_b,
            deck_a: PathBuf::from(&self.deck_a),
            deck_b: PathBuf::from(&self.deck_b),
            environment: self.environment(),
            format: self.format,
            seed_offset: self.seed_offset,
            record: self.record.as_ref().map(PathBuf::from),
            net_a: self.net_a.as_ref().map(PathBuf::from),
            net_b: self.net_b.as_ref().map(PathBuf::from),
            az_a: self.az_a.as_ref().map(PathBuf::from),
            az_b: self.az_b.as_ref().map(PathBuf::from),
            mcts_candidates: self.mcts_candidates_value(),
            az_candidates: self.az_candidates_value(),
            iterations: self.iters,
            sims: self.sims,
            c_puct: self.c_puct,
            eval_scale: self.scale,
            horizon: self.horizon,
            rollout: self.rollout,
        }
    }
}

/// 解析した引数から `Cli` を作る。`--candidates` と個別の指定は、引数の位置からどちらが後かを決める。
fn cli_from_matches(matches: &clap::ArgMatches) -> Result<Cli, clap::Error> {
    use clap::FromArgMatches;
    let mut cli = Cli::from_arg_matches(matches)?;
    let both = matches.index_of("candidates");
    let later = |only: Option<usize>| match (both, only) {
        (Some(both), Some(only)) => both > only,
        _ => false,
    };
    cli.candidates_last_for_mcts = later(matches.index_of("mcts_candidates"));
    cli.candidates_last_for_az = later(matches.index_of("az_candidates"));
    Ok(cli)
}

fn main() {
    let matches = <Cli as clap::CommandFactory>::command().get_matches();
    let cli = cli_from_matches(&matches).unwrap_or_else(|error| error.exit());
    if let Err(error) = cli.check_pairs() {
        error.exit();
    }
    match run(&cli.request(), &mut |line| eprintln!("{line}")) {
        Ok(report) => {
            for line in &report.lines {
                println!("{line}");
            }
        }
        Err(failure) => {
            for message in &failure.messages {
                eprintln!("error: {message}");
            }
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 引数を読む（`main` と同じ手順）。
    fn parse_cli<I, T>(args: I) -> Result<Cli, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        let matches = <Cli as clap::CommandFactory>::command().try_get_matches_from(args)?;
        cli_from_matches(&matches)
    }

    fn candidates(list: &[&str]) -> (Option<usize>, Option<usize>) {
        let cli = parse_cli(["match"].into_iter().chain(list.iter().copied()))
            .expect("the arguments parse");
        (cli.mcts_candidates_value(), cli.az_candidates_value())
    }

    /// `--candidates` と `--mcts-candidates`・`--az-candidates` は、後に書いたほうが勝つ。
    #[test]
    fn the_later_of_candidates_and_the_single_flags_wins() {
        assert_eq!(candidates(&["--candidates", "5"]), (Some(5), Some(5)));
        assert_eq!(
            candidates(&[
                "--candidates",
                "5",
                "--mcts-candidates",
                "7",
                "--az-candidates",
                "9"
            ]),
            (Some(7), Some(9))
        );
        assert_eq!(
            candidates(&[
                "--mcts-candidates",
                "7",
                "--az-candidates",
                "9",
                "--candidates",
                "5"
            ]),
            (Some(5), Some(5))
        );
        assert_eq!(
            candidates(&[
                "--mcts-candidates",
                "7",
                "--candidates",
                "5",
                "--az-candidates",
                "9"
            ]),
            (Some(5), Some(9))
        );
        assert_eq!(candidates(&["--az-candidates", "9"]), (None, Some(9)));
    }

    /// clap の宣言の整合を確かめる（組み合わせごとには叩かない）。
    #[test]
    fn the_argument_declaration_is_consistent() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    /// 対局の相手の種類と、そのネットの引数は組になる（解析のあとで panic せず、引数の誤りになる）。
    #[test]
    fn the_nets_must_match_the_agent_kinds() {
        for args in [
            vec!["1", "--net-a", "x.bin"],
            vec!["1", "--net-b", "x.bin"],
            vec!["1", "--a", "az", "--net-a", "x.bin", "--az-a", "y.bin"],
            vec!["1", "--az-a", "x.bin"],
            vec!["1", "--az-b", "x.bin"],
            vec!["1", "--a", "mcts", "--az-a", "x.bin"],
        ] {
            let cli = parse_cli(["match"].into_iter().chain(args.iter().copied()))
                .expect("the arguments parse");
            let error = cli.check_pairs().expect_err("the pair is wrong");
            assert!(error.to_string().contains("needs --"), "{args:?}: {error}");
        }
    }

    /// `--rollout` は random か greedy。ほかの値は引数の誤りとして断る。
    #[test]
    fn a_rollout_that_is_not_random_or_greedy_is_refused() {
        let error = parse_cli(["match", "--rollout", "bogus"]).expect_err("the rollout is refused");
        let text = error.to_string();
        assert!(
            text.contains("invalid value 'bogus' for '--rollout"),
            "{text}"
        );
    }
}
