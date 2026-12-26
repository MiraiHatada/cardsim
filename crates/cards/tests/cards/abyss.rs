//! ナイトメアのカードのテスト。
//!
//! 確かめる仕組み・効果の種類ごとのモジュールに分ける。

use crate::common;
use cardsim_core::{CardDb, CardId, CardKind, Game, Keywords, Seat, Unit};

mod amulets;
mod attack;
mod banished;
mod buff;
mod crest;
mod damage;
mod draw;
mod evolve;
mod granted_text;
mod heal;
mod keywords;
mod last_words;
mod leader_target;
mod modes;
mod play_condition;
mod reanimate;
mod summon;
mod x_values;

pub(super) const ANRIETTE: u32 = 10002110; // (card:10002110) 3コスト3/3
pub(super) const WOLF_MASTER: u32 = 10051110; // (card:10051110) 6コスト3/6
pub(super) const NIGHT_OGRE: u32 = 10051120; // (card:10051120) 3コスト4/3
pub(super) const LESSER_MUMMY: u32 = 10051130; // (card:10051130) 2コスト2/2
pub(super) const CHAOTIC_CURSE: u32 = 10051310; // (card:10051310) 2コスト スペル
pub(super) const OLIVIE: u32 = 10104110; // (card:10104110) 7コスト4/4
pub(super) const CELES: u32 = 10153110; // (card:10153110) 4コスト1/4
pub(super) const BOUNTY_CREST: u32 = 10153142;
pub(super) const PIYURA: u32 = 10252110; // (card:10252110) 3コスト2/4
pub(super) const BAT_SUMMON: u32 = 10252310; // (card:10252310) 2コスト スペル
pub(super) const GINSETSU: u32 = 10254110;
pub(super) const KARON_CREST: u32 = 10254122;
pub(super) const LULUNAI: u32 = 10354120;
pub(super) const ALMEIDA: u32 = 10451110; // (card:10451110) 2コスト3/1
pub(super) const FEDIEL: u32 = 10454110; // (card:10454110) 7コスト5/5
pub(super) const RELIEVE_WOLF: u32 = 10551110; // (card:10551110) 2コスト2/2
pub(super) const CRIMSON_SOUL_USER: u32 = 10551120; // (card:10551120) 4コスト3/2
pub(super) const CRUEL_BURST: u32 = 10552310; // (card:10552310) 2コスト スペル
pub(super) const FATAL_TAKER: u32 = 10553110; // (card:10553110) 9コスト7/7
pub(super) const HARSH_OKUBAHANA_CREST: u32 = 10553312; // (card:10553312) クレスト
pub(super) const MILTEO_LUZON_CREST: u32 = 10554112; // (card:10554112) クレスト
pub(super) const SHAKUDO: u32 = 10554120; // (card:10554120) 9コスト4/4
pub(super) const STRONGEST_CHARM: u32 = 10652310; // (card:10652310) 7コスト スペル
pub(super) const ARMES: u32 = 10654110; // (card:10654110) 9コスト10/10
pub(super) const YOUTH_SONG: u32 = 10752310; // (card:10752310) 7コスト スペル
pub(super) const TAMER_SKELETON: u32 = 10753110; // (card:10753110) 7コスト3/4
pub(super) const NIGHT_SONG_LIVE: u32 = 10753310; // (card:10753310) 3コスト スペル
pub(super) const ANSERGE: u32 = 10851110; // (card:10851110) 4コスト2/3
pub(super) const DEPARTURE_EXIT: u32 = 10852310; // (card:10852310) 3コスト スペル
pub(super) const TWINKLE_DEVIL: u32 = 10952120; // (card:10952120) 7コスト7/7
pub(super) const REAPER_EXORCISM: u32 = 10953310; // (card:10953310) 2コスト スペル
pub(super) const SNOWBALL_SCAMPS: u32 = 11151110; // (card:11151110) 7コスト7/2
pub(super) const FROZEN_FIEND: u32 = 11151120; // (card:11151120) 6コスト2/12
pub(super) const BLADEBOUND: u32 = 11151310; // (card:11151310) 1コスト スペル
pub(super) const SPIDERESS: u32 = 11152110; // (card:11152110) 2コスト1/4
pub(super) const ALMINA: u32 = 11152120; // (card:11152120) 3コスト1/2
pub(super) const MONSTROUS_RESURRECTION: u32 = 11152310; // (card:11152310) 3コスト スペル
pub(super) const WISHFUL_TWINS: u32 = 11153110; // (card:11153110) 4コスト2/6
pub(super) const SNOW_DAY: u32 = 11153310; // (card:11153310) 2コスト スペル
pub(super) const VANIA: u32 = 11154110; // (card:11154110) 5コスト4/4
pub(super) const VANIA_CREST: u32 = 11154112; // (card:11154112) クレスト
pub(super) const FESTIVE_CERBERUS: u32 = 11154120; // (card:11154120) 2コスト2/2
pub(super) const SNOW_KNIGHT: u32 = 90001130; // (card:90001130)
pub(super) const WILD_SNOWMAN: u32 = 90001140; // (card:90001140)
pub(super) const CLUE: u32 = 90001210;
pub(super) const SKELETON: u32 = 90051110;
pub(super) const BAT: u32 = 90051120;
pub(super) const GHOST: u32 = 90051130;
pub(super) const PUTRID_ZOMBIE: u32 = 90051140;
pub(super) const MIMI: u32 = 90054110;
pub(super) const COCO: u32 = 90054120;
pub(super) const HITOTSUO: u32 = 90054130;
pub(super) const SCREAM_SPREAD: u32 = 90054310;
pub(super) const LOVE_FLIGHT: u32 = 90054320;

/// 手札とPPを指定し、ターン数・EP/SEPを進化できる状態にした盤面。
/// 自分の場と墓場を空にし、コンボを0にする。
/// 相手の場も空にする。
pub(super) fn setup(db: &CardDb, hand: &[u32], pp: u8) -> Game {
    let mut g = common::init_game(db);
    let me = common::player_mut(&mut g, Seat::First);
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &c)| common::make_hand_card(900 + i as u32, c))
        .collect();
    me.board.clear();
    me.cemetery = 0;
    me.cards_sent_to_cemetery = 0;
    me.combo = 0;
    me.max_pp = pp;
    me.pp = pp;
    me.turns_taken = 10;
    me.ep = 2;
    me.sep = 2;
    common::player_mut(&mut g, Seat::Second).board.clear();
    g
}

/// 指定した攻撃力と体力のフォロワーを場に置くための `Unit`。
pub(super) fn unit(id: u32, card: u32, atk: i32, life: i32) -> Unit {
    unit_with_tribes(id, card, atk, life, cardsim_core::Tribes::NONE)
}

pub(super) fn unit_with_tribes(
    id: u32,
    card: u32,
    atk: i32,
    life: i32,
    tribes: cardsim_core::Tribes,
) -> Unit {
    common::make_unit_with_tribes(
        id,
        card,
        CardKind::Follower,
        atk,
        life,
        Keywords::NONE,
        0,
        tribes,
    )
}

/// データの数値とキーワードを持つ場のフォロワー。
pub(super) fn board_card(db: &CardDb, card: u32) -> Unit {
    let def = db.get(CardId::new(card));
    common::make_unit_with_tribes(
        600,
        card,
        def.kind,
        def.atk,
        def.life,
        def.marks(),
        0,
        def.tribes,
    )
}

/// 自分の場の `i` 番が【バリア】を持つか。
pub(super) fn has_barrier(g: &Game, i: usize) -> bool {
    g.player(Seat::First).board[i]
        .keywords
        .contains(Keywords::BARRIER)
}

/// 証拠1の(card:90001210)。
pub(super) fn evidence(id: u32) -> Unit {
    let mut u = common::make_unit_with_tribes(
        id,
        CLUE,
        CardKind::Amulet,
        0,
        0,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::CLUE,
    );
    u.sigils = 1;
    u
}

/// データの数値とキーワードを持つ場のカード。IDは呼び出し側が決める。
pub(super) fn card_on_board(db: &CardDb, id: u32, card: u32) -> Unit {
    let def = db.get(CardId::new(card));
    common::make_unit_with_tribes(
        id,
        card,
        def.kind,
        def.atk,
        def.life,
        def.marks(),
        0,
        def.tribes,
    )
}

/// 手札のカードのIDの並び。
pub(super) fn hand_ids(game: &cardsim_core::Game, seat: Seat) -> Vec<u32> {
    game.player(seat)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect()
}
