//! デッキから作る遊ぶ形式の既定 [arch:revision.play-format]。
//!
//! 既定は目当ての形式の語の最新。
//! カードIDテーブルの最新の弾・その最大のリビジョン・アンリミテッドなら最新の一覧の連番を使う。
//! 取得したデータは読まない。

use cardsim_cards::newest_format;
use cardsim_deckcheck::play_format_of;
use cardsim_loadout::{Environment, Format, FormatKind, FormatWord, LimitId};

/// デッキから作る既定は、形式の語の最新。行の無いデッキの語はアンリミテッド。
#[test]
fn a_decks_play_format_is_the_newest_of_its_word() {
    let table = cardsim_cards::card_id_table();
    assert_eq!(
        play_format_of(None, &table),
        newest_format(FormatWord::Unlimited, &table)
    );
    for format in [
        Format::rotation(Environment::new(4, 2)),
        Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(3),
            },
            Environment::new(9, 1),
        ),
        Format::new(FormatKind::Infinity, Environment::new(6, 2)),
    ] {
        assert_eq!(
            play_format_of(Some(format), &table),
            newest_format(format.kind.word(), &table),
            "{format:?}"
        );
    }
}

/// 形式の語が同じなら、デッキの `format` の行の環境と一覧の連番は既定に使わない。
#[test]
fn the_created_environment_of_a_deck_does_not_decide_the_default() {
    let table = cardsim_cards::card_id_table();
    let old = Some(Format::rotation(Environment::new(4, 2)));
    let new = Some(Format::rotation(Environment::new(10, 0)));
    assert_eq!(play_format_of(old, &table), play_format_of(new, &table));
}
