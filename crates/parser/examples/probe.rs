//! 効果文の照合の道具の入口。`cargo run -q -p cardsim-parser --example probe -- <command>`。

use clap::{Parser, Subcommand};

use cardsim_core::CardId;
use cardsim_parser::{
    DEFAULT_DATA, Selection, check, draft_mode, dump, list, measure, stats, survey_mode,
};

#[derive(Parser)]
#[command(
    name = "probe",
    about = "Parses the effect texts of the official card data and compares the structure with the scripts (the scripts are right)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[arg(long, value_name = "cards.json", default_value = DEFAULT_DATA, global = true, help = "Fetched card list")]
    data: String,
    #[arg(
        long,
        global = true,
        help = "Only the cards in the rotation, with their crests and alternate forms"
    )]
    rotation_only: bool,
    #[arg(long = "set", value_name = "set", value_delimiter = ',', value_parser = parse_set, global = true, help = "Only the cards printed in this set; repeatable and comma-separated")]
    sets: Vec<u32>,
}

#[derive(Subcommand)]
enum Command {
    #[command(
        about = "Report the unapproved structure differences and the printed properties that differ from the scripts"
    )]
    Check,
    #[command(about = "Count how much of the texts reads")]
    Measure,
    #[command(about = "Survey the scripts for structures that could be written more plainly")]
    Survey,
    #[command(about = "Write a draft of the scripts of a set")]
    Draft {
        #[arg(long, value_name = "dir", help = "Directory to write the draft to")]
        out: Option<String>,
    },
    #[command(about = "List the cards of the selection")]
    List,
    #[command(about = "Print statistics of the selection")]
    Stats,
    #[command(about = "Print the details of one card")]
    Dump {
        #[arg(
            value_name = "id",
            required_unless_present = "id_flag",
            help = "Card id (also `--id`)"
        )]
        id: Option<u32>,
        #[arg(
            long = "id",
            value_name = "id",
            conflicts_with = "id",
            help = "Card id"
        )]
        id_flag: Option<u32>,
    },
}

/// `--set` の1項目。前後の空白は捨てる。
fn parse_set(raw: &str) -> Result<u32, String> {
    raw.trim()
        .parse::<u32>()
        .map_err(|_| format!("{raw:?} is not a set number"))
}

impl Cli {
    fn selection(&self) -> Selection {
        let mut sets = self.sets.clone();
        sets.sort_unstable();
        sets.dedup();
        Selection {
            sets,
            rotation_only: self.rotation_only,
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let data = cli.data.clone();
    let selection = cli.selection();
    match cli.command.unwrap_or(Command::Check) {
        Command::Check => std::process::exit(check(&data, &selection)),
        Command::Measure => std::process::exit(measure(&data, &selection)),
        Command::Survey => survey_mode(&data, &selection),
        Command::List => std::process::exit(list(&data, &selection)),
        Command::Stats => stats(&data, &selection),
        Command::Draft { out } => std::process::exit(draft_mode(&data, &selection, out.as_ref())),
        Command::Dump { id, id_flag } => {
            let id = id.or(id_flag).expect("clap requires a card id");
            dump(&data, CardId::new(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_set_filter_takes_several_sets() {
        let selection =
            Cli::try_parse_from(["probe", "check", "--set", "10009, 10008", "--set", "90000"])
                .expect("the arguments parse")
                .selection();
        assert_eq!(selection.sets, vec![10008, 10009, 90000]);
        assert!(selection.any());
        assert_eq!(Selection::default().label(), "all scripted cards");
        assert_eq!(selection.label(), "set 10008, 10009, 90000");
    }

    /// clap の宣言の整合を確かめる（組み合わせごとには叩かない）。
    #[test]
    fn the_argument_declaration_is_consistent() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    /// 解析が止まったときの終了コード。通れば `None`。
    fn exit_code(list: &[&str]) -> Option<i32> {
        let words = std::iter::once("probe").chain(list.iter().copied());
        Cli::try_parse_from(words)
            .err()
            .map(|error| error.exit_code())
    }

    #[test]
    fn help_exits_with_zero() {
        assert_eq!(exit_code(&["--help"]), Some(0));
    }

    #[test]
    fn an_unknown_argument_exits_with_two() {
        assert_eq!(exit_code(&["--no-such-flag"]), Some(2));
    }

    /// `--set` の1項目は弾の番号（手で書いた値の解析）。読めない値は断る。
    #[test]
    fn a_set_that_is_not_a_number_exits_with_two() {
        assert_eq!(exit_code(&["check", "--set", "x"]), Some(2));
        assert_eq!(exit_code(&["check", "--set", "10010"]), None);
    }
}
