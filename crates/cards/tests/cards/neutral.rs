//! ニュートラルのカードのテスト。仕組みの `mod` に分ける。
//!
//! クラスだけで使う補助関数とカードIDの定数をこのファイルに置く。

mod amulets;
mod buff;
mod cost;
mod crest;
mod damage;
mod direct_summon;
mod draw;
mod evidence;
mod evolve;
mod fanfare;
mod heal;
mod keywords;
mod last_words;
mod modes;
mod play_condition;
mod skybound_art;
mod stats;
mod summon;
mod transform;

use cardsim_core::{Action, CardDb, CardId, CardKind, Crest, Game, Keywords, Pick, Seat, Unit};

use crate::common;
use crate::common::test_id;

/// (card:90001110)。
pub(super) const GOBLIN: CardId = CardId::new(90001110);
/// (card:10001210)。
pub(super) const LOUPE: u32 = 10001210;
/// (card:10002210)。
pub(super) const GUILD: u32 = 10002210;
/// (card:10022210)。
pub(super) const CROWN: u32 = 10022210;
/// (card:10342210)。
pub(super) const SCORN: u32 = 10342210;
/// (card:10603210)。
pub(super) const DARK_DIMENSION: u32 = 10603210;
/// (card:10703210)。
pub(super) const BABELON: u32 = 10703210;
/// (card:10204122)。
pub(super) const GRIMNIR_CREST: u32 = 10204122;
/// (card:10524122)。
pub(super) const UNKEI_CREST: u32 = 10524122;
/// (card:10804110)。
pub(super) const ALBION: u32 = 10804110;
/// (card:10641310)。
pub(super) const GRANT: u32 = 10641310;
/// (card:10643310)。
pub(super) const BLADE: u32 = 10643310;
/// (card:10922310)。
pub(super) const TIES: u32 = 10922310;
/// (card:10502120)。
pub(super) const GUNBAI: u32 = 10502120;
/// (card:10204110)。
pub(super) const ODIN: u32 = 10204110;
/// (card:90004330)。
pub(super) const AMBROSIA: u32 = 90004330;
/// (card:10203120)。
pub(super) const FUNIKAL: u32 = 10203120;
/// (card:10401110)。
pub(super) const CATALINA: u32 = 10401110;
/// (card:10502110)。
pub(super) const GODDESS: u32 = 10502110;
/// (card:10614120)。
pub(super) const ASSAILANT: u32 = 10614120;
/// (card:10641120)。
pub(super) const RIPE_FISH: u32 = 10641120;
/// (card:10403110)。
pub(super) const GRAN_DJEETA: u32 = 10403110;
/// (card:10141310)。
pub(super) const FIRE_BREATH: u32 = 10141310;
/// (card:10002110)。
pub(super) const HENRIETTE: u32 = 10002110;
/// (card:10001110)。
pub(super) const UNYIELDING_FIGHTER: u32 = 10001110;
/// (card:10801110)。
pub(super) const HAMSA: u32 = 10801110;
/// (card:90004120)。
pub(super) const SATANS_SERVANT: u32 = 90004120;
/// (card:11003210)。
pub(super) const NACREHEIM: u32 = 11003210;
/// (card:90001210)。
pub(super) const DIVINE_EVIDENCE: u32 = 90001210;
/// (card:11001110)。
pub(super) const EXIAS: u32 = 11001110;
/// (card:11002110)。
pub(super) const DUNAMES: u32 = 11002110;
/// (card:11003110)。
pub(super) const CURIOS: u32 = 11003110;
/// (card:11004110)。
pub(super) const REZEAL: u32 = 11004110;
/// (card:11004112)。
pub(super) const REZEAL_CREST: u32 = 11004112;
/// (card:11002210)。
pub(super) const GODSLAYING_SCENE: u32 = 11002210;

/// 手札とPPを指定し、ターン数とEP/SEPを進化できる値にした盤面。
/// 両者の場・墓場・追放・クレストと相手の手札を空にする（デッキは(card:10021110) 40枚）。
pub(super) fn setup(db: &CardDb, hand: &[u32], pp: u8) -> Game {
    let mut game = common::init_game(db);
    for seat in [Seat::First, Seat::Second] {
        let p = common::player_mut(&mut game, seat);
        p.hand.clear();
        p.board.clear();
        p.cemetery = 0;
        p.cards_sent_to_cemetery = 0;
        p.banished.clear();
        p.leader_area.crests.clear();
        p.turns_taken = 10;
    }
    let me = common::player_mut(&mut game, Seat::First);
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &c)| common::make_hand_card(900 + i as u32, c))
        .collect();
    me.max_pp = pp;
    me.pp = pp;
    me.ep = 2;
    me.sep = 1;
    common::player_mut(&mut game, Seat::Second).sep = 1;
    game
}

/// 前のターンから場にいるフォロワー。
pub(super) fn unit(id: u32, card: u32, atk: i32, life: i32, keywords: Keywords) -> Unit {
    unit_with_tribes(id, card, atk, life, keywords, cardsim_core::Tribes::NONE)
}

pub(super) fn unit_with_tribes(
    id: u32,
    card: u32,
    atk: i32,
    life: i32,
    keywords: Keywords,
    tribes: cardsim_core::Tribes,
) -> Unit {
    common::make_unit_with_tribes(id, card, CardKind::Follower, atk, life, keywords, 0, tribes)
}

/// カードデータどおりのユニットを前のターンから場にいる状態で作る。
pub(super) fn board_card(db: &CardDb, id: u32, card: u32) -> Unit {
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

/// 手札をカードIDの並びにする。インスタンスIDは `base` から順に振る。
pub(super) fn hand(game: &mut Game, seat: Seat, base: u32, cards: &[u32]) {
    common::player_mut(game, seat).hand = cards
        .iter()
        .enumerate()
        .map(|(i, &c)| common::make_hand_card(base + i as u32, c))
        .collect();
}

/// 手札のカードIDの並び。
pub(super) fn hand_ids(game: &Game, seat: Seat) -> Vec<u32> {
    game.player(seat)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect()
}

/// 場のフォロワーどうしを攻撃する。
pub(super) fn attack_follower(game: &mut Game, db: &CardDb, attacker: usize, target: usize) {
    game.step(
        db,
        Action::Attack {
            attacker,
            target: cardsim_core::Target::Follower(target),
        },
    )
    .unwrap();
}

/// PPを `pp` にしてカード1枚を手札に置き、プレイする。
pub(super) fn play(db: &CardDb, game: &mut Game, card: u32, pp: u8) {
    let p1 = common::player_mut(game, Seat::First);
    p1.pp = pp;
    p1.max_pp = pp;
    // 場に同じ id のユニットを2つ置かないよう、id をずらす。
    let id = 500 + p1.board.len() as u32;
    p1.hand = vec![common::make_hand_card(id, card)];
    game.step(db, Action::Play { hand: 0 }).unwrap();
}

/// 合法手にある【アクト】のユニットの位置。
pub(super) fn engages(db: &CardDb, game: &Game) -> Vec<usize> {
    game.legal_actions(db)
        .into_iter()
        .filter_map(|a| match a {
            Action::Engage { unit } => Some(unit),
            _ => None,
        })
        .collect()
}

/// 相手の場に守護付きの1/3フォロワーを置く。
pub(super) fn enemy_ward(game: &mut Game) {
    common::player_mut(game, Seat::Second).board = vec![common::make_unit(
        900,
        common::QUICKBLADER,
        CardKind::Follower,
        1,
        3,
        Keywords::WARD,
        0,
    )];
}

/// クレストをリーダーの下に置く。
pub(super) fn hold_crest(game: &mut Game, seat: Seat, id: u32, card: u32, countdown: Option<u8>) {
    common::player_mut(game, seat)
        .leader_area
        .crests
        .push(Crest {
            id: test_id(id),
            card: CardId::new(card),
            countdown,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
}

/// 相手の場に指定した体力のフォロワーを並べる。
pub(super) fn enemy_followers(db: &CardDb, game: &mut Game, lives: &[i32]) {
    let def = db.get(CardId::new(common::QUICKBLADER));
    common::player_mut(game, Seat::Second).board = lives
        .iter()
        .enumerate()
        .map(|(i, &life)| {
            common::make_unit(
                900 + i as u32,
                common::QUICKBLADER,
                CardKind::Follower,
                1,
                life,
                def.marks(),
                0,
            )
        })
        .collect();
}

/// 合法手にある【モード】の選択肢。
pub(super) fn modes(game: &Game, db: &CardDb) -> Vec<usize> {
    game.legal_actions(db)
        .into_iter()
        .filter_map(|a| match a {
            Action::Choose(Pick::Mode(i)) => Some(i),
            _ => None,
        })
        .collect()
}

/// PPを `pp` にして、カード1枚を手札に置いたゲーム。
pub(super) fn game_with_hand(db: &CardDb, card: u32, pp: u8) -> Game {
    let mut game = common::init_game(db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = pp;
    p1.max_pp = pp;
    hand(&mut game, Seat::First, 1, &[card]);
    game
}
