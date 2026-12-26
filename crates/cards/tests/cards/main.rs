//! カードのスクリプトが働くことを確かめるテスト。クラスごとのモジュール。カードIDテーブルとスクリプトだけを読む。

// カードIDテーブルとスクリプトの補助は、クレートのほかのテストと1つにまとめる（`tests/common/mod.rs`）。
#[path = "../common/mod.rs"]
mod common;

mod abyss;
mod dragon;
mod forest;
mod haven;
mod neutral;
mod portal;
mod rune;
mod sword;

use cardsim_core::{CardDb, Game, Seat};

/// 先攻のメインフェイズ。両者の場は空で、先攻の手札は `card` だけ。残りPPとPP最大値はともに `pp`。
fn turn_holding(db: &CardDb, card: u32, pp: u8) -> Game {
    let decks = [(); 2].map(|()| common::deck(common::QUICKBLADER, 40));
    let mut g = common::build_game(db, decks, 1);
    let me = common::player_mut(&mut g, Seat::First);
    me.hand = vec![common::make_hand_card(900, card)];
    me.board.clear();
    me.max_pp = pp;
    me.pp = pp;
    common::player_mut(&mut g, Seat::Second).board.clear();
    g
}

/// 先攻の手札の0番がプレイ時の条件を満たし、枠が黄色に光るか [fact:screen.card-frames]。
fn lights_up(db: &CardDb, g: &Game) -> bool {
    g.meets_play_condition(db, Seat::First, 0)
        .expect("no card of this board is unseen")
}

/// 信仰を持つカードは、印刷された5枚だけ [rule:faith.cards]。
#[test]
fn the_five_faith_cards_are_the_printed_ones() {
    let db = common::card_db();
    let mut ids: Vec<u32> = db
        .iter()
        .filter(|def| def.faith.is_some())
        .map(|def| def.id.raw())
        .collect();
    ids.sort_unstable();
    assert_eq!(
        ids,
        vec![10354110, 10614120, 10624120, 10634120, 10664120],
        "the cards with a printed faith"
    );
}
