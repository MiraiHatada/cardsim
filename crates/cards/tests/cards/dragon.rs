//! ドラゴンのカードのテスト。

mod amulets;
mod attack;
mod buff;
mod cost;
mod crest;
mod damage;
mod discard;
mod draw;
mod evolve;
mod fanfare;
mod granted_text;
mod heal;
mod keywords;
mod last_words;
mod leader_target;
mod modes;
mod play_condition;
mod skybound_art;
mod stats;
mod summon;
mod tribes;
mod x_values;

use crate::common;
use crate::common::card_db;
use crate::common::test_id;
use crate::common::{KNIGHT, QUICKBLADER};
use cardsim_cards::WINGED_DRAGON;
use cardsim_core::state::MAX_HAND;
use cardsim_core::{
    Action, CardDb, CardId, CardKind, Crest, Evolution, Game, Keywords, Phase, Pick, Seat, Target,
    Unit,
};

/// (card:90044330)。
const ABYSS: u32 = 90044330;
/// (card:10944110)。
const ANTEMARIA: u32 = 10944110;
/// (card:10744112)。
const ASHEN_CREST: u32 = 10744112;
/// (card:90041110)。
const BABY_FIREDRAKE: CardId = CardId::new(90041110);
/// (card:10643310)。
const BLADE: u32 = 10643310;
/// (card:10341120)。
const BLIZZARD_DRAGONEWT: u32 = 10341120;
/// (card:10942120)。
const BUTLER: u32 = 10942120;
/// (card:10342210)。
const DISDAIN_NATION: u32 = 10342210;
/// (card:10342110)。
const DISDAIN_SUPPLICANT: u32 = 10342110;
/// (card:10641110)。
const DRAGONEWT: u32 = 10641110;
/// (card:10743110)。
const DRAGONEWT_PATHFINDER: u32 = 10743110;
/// (card:10744120)。
const ELDER: u32 = 10744120;
/// (card:10744122)。
const ELDER_CREST: u32 = 10744122;
/// (card:10721110)。
const ENGINEER: u32 = 10721110;
/// (card:10143210)。
const FAN: u32 = 10143210;
/// (card:10041110)。
const FIRE_LIZARD: u32 = 10041110;
/// (card:10242210)。
const FLAME_SWORD: u32 = 10242210;
/// (card:10843310)。
const FOXFIRE: u32 = 10843310;
/// (card:90044310)。
const FROST_BREATH: u32 = 90044310;
/// (card:10344120)。
const GARMIYU: u32 = 10344120;
/// (card:10344122)。
const GARMIYU_CREST: u32 = 10344122;
/// (card:90044320)。
const GARMIYU_FANG: u32 = 90044320;
/// (card:10341110)。
const CONTEMPT_AFFIRMER: u32 = 10341110;
/// (card:10344110)。
const CONTEMPT_SUCCESSOR: u32 = 10344110;
/// (card:10144130)。
const GARYU: u32 = 10144130;
/// (card:10843110)。
const GEARDA: u32 = 10843110;
/// (card:10504110)。
const GETENOU: u32 = 10504110;
/// (card:10001130)。
const GOLIATH: u32 = 10001130;
/// (card:10641310)。
const GRANT: u32 = 10641310;
/// (card:90044110)。
const HAIDOU_GOLD: u32 = 90044110;
/// (card:90044120)。
const HAIDOU_SILVER: u32 = 90044120;
/// (card:10244120)。
const HOCHAN: u32 = 10244120;
/// (card:10544110)。
const IRANTSA: u32 = 10544110;
/// (card:10241120)。
const IVORY_DRAGON: u32 = 10241120;
/// (card:10842110)。
const LEAF_RORO: u32 = 10842110;
/// (card:10442310)。
const LOVEMAX_BOMBER: u32 = 10442310;
/// (card:10441120)。
const MARIPPE: u32 = 10441120;
/// (card:10443110)。
const MEG: u32 = 10443110;
/// (card:10442120)。
const MUGEN: u32 = 10442120;
/// (card:10541310)。
const NAMI_DANSAI: u32 = 10541310;
/// (card:10143140)。
const NIGHTFALL: u32 = 10143140;
/// (card:10944120)。
const NOMAGDARA: u32 = 10944120;
/// (card:10342120)。
const OCEAN_RIDER: u32 = 10342120;
/// (card:90041130)。
const ORCA: CardId = CardId::new(90041130);
/// (card:10241310)。
const ORCA_CALL: u32 = 10241310;
/// (card:10244110)。
const PHILRAIN: u32 = 10244110;
/// (card:10242110)。
const PRINCESS: u32 = 10242110;
/// (card:10542310)。
const PROMINENCE_ROAR: u32 = 10542310;
/// (card:10942110)。
const RAIDER: u32 = 10942110;
/// (card:10642310)。
const RED_FLOW: u32 = 10642310;
/// (card:10641120)。
const RIPE_FISH: u32 = 10641120;
/// (card:10943110)。
const RUFFIAN: u32 = 10943110;
/// (card:10841120)。
const SAND_DUST: u32 = 10841120;
/// (card:10144112)。
const SCORCHING_CREST: u32 = 10144112;
/// (card:10541120)。
const SHIZUKU: u32 = 10541120;
/// (card:10243310)。
const STRIKE: u32 = 10243310;
/// (card:10941110)。
const THIEF: u32 = 10941110;
/// (card:10341310)。
const THUNDER_RAGE: u32 = 10341310;
/// (card:10441310)。
const TUBE_RIDE: u32 = 10441310;
/// (card:10644120)。
const VORALAI: u32 = 10644120;
/// (card:10401120)。
const VYR: u32 = 10401120;
/// (card:10841132)。
const WADATSUMI_CREST: u32 = 10841132;
/// (card:10544122)。
const YUUBE_CREST: u32 = 10544122;
/// (card:10444120)。
const ZOE: u32 = 10444120;
/// (card:11041110)。
const OBLIVIATION_MARAUDER: u32 = 11041110;
/// (card:11041120)。
const ICICLE_LIZARD: u32 = 11041120;
/// (card:11041310)。
const WATER_DRAGON_BLESSING: u32 = 11041310;
/// (card:11042110)。
const OBLIVIATION_CARRIER: u32 = 11042110;
/// (card:11042120)。
const SCOUT_DRAGONEWT: u32 = 11042120;
/// (card:11042310)。
const COLLECTION_BLOOM: u32 = 11042310;
/// (card:11043110)。
const OBLIVIATION_ROBBER: u32 = 11043110;
/// (card:11043310)。
const BIRD_EYE_VIEW: u32 = 11043310;
/// (card:11012110)。
const CURIOUS_MOUSE: u32 = 11012110;
/// (card:11044110)。
const OBLIVIATION_LIGHTOFF: u32 = 11044110;
/// (card:11044120)。
const DRAGONIC_FEAR_GILVA: u32 = 11044120;
/// (card:90001210)。
const CLUE: u32 = 90001210;

/// (card:11141110)。
const FROST_DRAGON: u32 = 11141110;
/// (card:11141120)。
const MERMAID: u32 = 11141120;
/// (card:11141310)。
const SLEEPING_DRAGONS: u32 = 11141310;
/// (card:11142110)。
const CRAFTSMAN: u32 = 11142110;
/// (card:11142120)。
const ZELL_MISTRAL: u32 = 11142120;
/// (card:11142310)。
const FIERCE_LANDING: u32 = 11142310;
/// (card:11143110)。
const EYFA: u32 = 11143110;
/// (card:11143310)。
const GIFTS: u32 = 11143310;
/// (card:11144110)。
const FENNIE: u32 = 11144110;
/// (card:11144120)。
const FILENE_WHITEFROST: u32 = 11144120;
/// (card:11144122)。
const FILENE_CRYSTAL: u32 = 11144122;
/// (card:90001140)。
const WILD_SNOWMAN: u32 = 90001140;

/// 手札を `cards` にする。インスタンスIDは席ごとに重ならない。
pub(super) fn set_hand(game: &mut Game, seat: Seat, cards: &[u32]) {
    let base = 500 + 100 * seat.index() as u32;
    common::player_mut(game, seat).hand = cards
        .iter()
        .enumerate()
        .map(|(i, &c)| common::make_hand_card(base + i as u32, c))
        .collect();
}

/// 手札とPPを定める。
pub(super) fn set_hand_and_pp(game: &mut Game, seat: Seat, cards: &[u32], pp: u8) {
    set_hand(game, seat, cards);
    let p = common::player_mut(game, seat);
    p.pp = pp;
    p.max_pp = pp;
}

/// 両者の手札・場・墓場・クレストを空にし、先攻の手札とPPを定める。
pub(super) fn setup(db: &CardDb, hand: &[u32], pp: u8) -> Game {
    let mut g = common::init_game(db);
    for seat in [Seat::First, Seat::Second] {
        let p = common::player_mut(&mut g, seat);
        p.hand.clear();
        p.board.clear();
        p.cemetery = 0;
        p.cards_sent_to_cemetery = 0;
        p.leader_area.crests.clear();
        p.turns_taken = 10;
    }
    set_hand_and_pp(&mut g, Seat::First, hand, pp);
    let me = common::player_mut(&mut g, Seat::First);
    me.ep = 2;
    me.sep = 1;
    common::player_mut(&mut g, Seat::Second).sep = 1;
    g
}

/// カードデータどおりの `Unit` を前のターンから場に置く。
pub(super) fn unit(db: &CardDb, id: u32, card: u32) -> Unit {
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

/// 盤面のターン数を最大PP以下に揃える。
/// ドラゴンは最大PPを上げられるので、最大PPはターン数以上。
/// 進化を使うテストでは、進化に要るターン数以上であることを呼び出し側が確かめる。
pub(super) fn align_turns(game: &mut Game, turns: u32) {
    for seat in [Seat::First, Seat::Second] {
        let p = common::player_mut(game, seat);
        p.turns_taken = turns.min(u32::from(p.max_pp));
    }
}

/// 前のターンから場にいる `atk`/`life` のフォロワー。
pub(super) fn follower(id: u32, card: u32, atk: i32, life: i32) -> Unit {
    follower_with_tribes(id, card, atk, life, cardsim_core::Tribes::NONE)
}

pub(super) fn follower_with_tribes(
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

/// 最大体力だけ `life` と異なるフォロワー。
pub(super) fn damaged_unit(id: u32, atk: i32, life: i32, max_life: i32) -> Unit {
    let mut u = follower_with_tribes(id, KNIGHT, atk, life, cardsim_core::Tribes::OFFICER);
    u.max_life = max_life;
    u
}

/// 相手の場に1枚だけフォロワーを置く。
pub(super) fn enemy_follower(game: &mut Game, atk: i32, life: i32, keywords: Keywords) {
    common::player_mut(game, Seat::Second).board = vec![common::make_unit(
        900,
        QUICKBLADER,
        CardKind::Follower,
        atk,
        life,
        keywords,
        0,
    )];
}

/// `seat` のPPを `pp` にして `card` をプレイする。
pub(super) fn play(db: &CardDb, game: &mut Game, seat: Seat, card: u32, pp: u8) {
    let p = common::player_mut(game, seat);
    p.pp = pp;
    p.max_pp = pp;
    let id = 1000 + p.board.len() as u32 + 10 * p.leader_area.crests.len() as u32;
    p.hand = vec![common::make_hand_card(id, card)];
    debug_assert!(
        game.legal_actions(db).contains(&Action::Play { hand: 0 }),
        "the card must be playable"
    );
    game.step(db, Action::Play { hand: 0 }).unwrap();
}

/// フォロワー `attacker` で `target` を攻撃する。
pub(super) fn attack(db: &CardDb, game: &mut Game, attacker: usize, target: Target) {
    debug_assert!(
        game.legal_actions(db)
            .contains(&Action::Attack { attacker, target }),
        "the attack must be legal"
    );
    game.step(db, Action::Attack { attacker, target }).unwrap();
}

/// 先攻の場に `card` を置き、相手の場に体力が `enemy_lives` のフォロワーを並べる。
pub(super) fn setup_attack(db: &CardDb, card: u32, enemy_lives: &[i32]) -> Game {
    let mut game = common::init_game(db);
    common::player_mut(&mut game, Seat::First).board = vec![unit(db, 1, card)];
    common::player_mut(&mut game, Seat::Second).board = enemy_lives
        .iter()
        .enumerate()
        .map(|(i, &life)| follower(900 + i as u32, QUICKBLADER, 1, life))
        .collect();
    game
}

/// 合法手にある【アクト】のユニット添え字。
pub(super) fn engages(db: &CardDb, game: &Game) -> Vec<usize> {
    game.legal_actions(db)
        .into_iter()
        .filter_map(|a| match a {
            Action::Engage { unit } => Some(unit),
            _ => None,
        })
        .collect()
}

/// 合法手にある【モード】の添え字。
pub(super) fn modes(game: &Game, db: &CardDb) -> Vec<usize> {
    game.legal_actions(db)
        .into_iter()
        .filter_map(|a| match a {
            Action::Choose(Pick::Mode(i)) => Some(i),
            _ => None,
        })
        .collect()
}

/// 手札の (カードID, コスト)。
pub(super) fn costs(db: &CardDb, game: &Game, seat: Seat) -> Vec<(u32, u8)> {
    game.player(seat)
        .hand
        .iter()
        .map(|h| (h.card().raw(), h.cost(db.get(h.card()))))
        .collect()
}

/// 手札のカードIDの並び。
pub(super) fn hand_ids(game: &Game, seat: Seat) -> Vec<u32> {
    game.player(seat)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect()
}

/// 場のカードIDの並び。
pub(super) fn board_ids(game: &Game, seat: Seat) -> Vec<u32> {
    game.player(seat)
        .board
        .iter()
        .map(|u| u.card.raw())
        .collect()
}

/// `hand` 番のカードをプレイできるか。
pub(super) fn can_play(db: &CardDb, game: &Game, hand: usize) -> bool {
    game.legal_actions(db).contains(&Action::Play { hand })
}

/// クレストを1つ持たせる。
pub(super) fn hold(game: &mut Game, seat: Seat, card: u32, countdown: Option<u8>) {
    common::player_mut(game, seat)
        .leader_area
        .crests
        .push(Crest {
            id: test_id(800 + card % 100),
            card: CardId::new(card),
            countdown,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
}

/// (card:10641110) をプレイし、手札の `pick` を捨てる（プレイ後の添え字）。
pub(super) fn discard_with_dragonewt(db: &CardDb, game: &mut Game, pick: usize) {
    let turn = game.turn;
    let p = common::player_mut(game, Seat::First);
    p.pp = 3;
    p.board.clear();
    let id = 700 + p.hand.len() as u32 + turn * 10;
    p.hand.insert(0, common::make_hand_card(id, DRAGONEWT));
    debug_assert!(
        game.legal_actions(db).contains(&Action::Play { hand: 0 }),
        "the dragonewt must be playable"
    );
    game.step(db, Action::Play { hand: 0 }).unwrap();
    debug_assert!(
        game.legal_actions(db)
            .contains(&Action::Choose(Pick::Hand(pick))),
        "the discard must be choosable"
    );
    game.step(db, Action::Choose(Pick::Hand(pick))).unwrap();
}

/// `card` のフォロワーを置き、超進化できる状態にする。
pub(super) fn ready_to_super_evolve(game: &mut Game, card: u32) {
    let p = common::player_mut(game, Seat::First);
    p.turns_taken = 8;
    p.board = vec![follower(1, card, 1, 5)];
}
