//! ビショップ（Haven）のカードのテスト。仕組み・効果の話題ごとのモジュール。

mod amulets;
mod attack;
mod banished;
mod crest;
mod crystal;
mod damage;
mod discard;
mod draw;
mod evolve;
mod faith;
mod fanfare;
mod granted_text;
mod heal;
mod keywords;
mod last_words;
mod modes;
mod play_condition;
mod stats;
mod summon;
mod x_values;

use crate::common;
pub(super) use crate::common::QUICKBLADER;
use crate::common::test_id;
use cardsim_core::{
    Action, CardDb, CardId, CardKind, Crest, Game, Keywords, Pick, Seat, Target, Unit,
};

/// (card:10061110)。
pub(super) const HEALING_SISTER: u32 = 10061110;

/// (card:90061110)。
pub(super) const HOLY_FALCON: u32 = 90061110;

/// (card:10061120)。
pub(super) const PURE_WHITE_FOX: u32 = 10061120;

/// (card:10564122)。
pub(super) const KUKISHIRO_CREST: u32 = 10564122;

/// (card:10062110)。
pub(super) const PRIEST_OF_THE_IRON_FIST: u32 = 10062110;

/// (card:10461110)。
pub(super) const TRUE: u32 = 10461110;

/// (card:10461210)。
pub(super) const LILIE_LIGHTS: u32 = 10461210;

/// (card:10462210)。
pub(super) const AIRSHIP: u32 = 10462210;

/// (card:10463110)。
pub(super) const TYCHO: u32 = 10463110;

/// (card:10464110)。
pub(super) const GALLEON: u32 = 10464110;

/// (card:10464120)。
pub(super) const VIRA: u32 = 10464120;

/// (card:10561120)。
pub(super) const APOSTLE_OF_KNOTS: u32 = 10561120;

/// (card:10561310)。
pub(super) const WRATH_OF_THE_MIST: u32 = 10561310;

/// (card:10562120)。
pub(super) const CORNERED_MAIDEN: u32 = 10562120;

/// (card:10562210)。
pub(super) const PROTECTION_SHELL: u32 = 10562210;

/// (card:10661210)。
pub(super) const DEFILED_HOLY_WATER: u32 = 10661210;

/// (card:10663210)。
pub(super) const SUBLIME_SCRIPTURE: u32 = 10663210;

/// (card:10761210)。
pub(super) const SUNLIGHT_EARRING: u32 = 10761210;

/// (card:10762110)。
pub(super) const HOLY_PLANNER: u32 = 10762110;

/// (card:10863210)。
pub(super) const FRIENDS_CLASS: u32 = 10863210;

/// (card:10961110)。
pub(super) const ORDINANCE_MEMBER: u32 = 10961110;

/// (card:10962310)。
pub(super) const CARVED_PROMISE: u32 = 10962310;

/// (card:10964120)。
pub(super) const ORMELIO: u32 = 10964120;

/// (card:10662110)。
pub(super) const ANOINTER: u32 = 10662110;

/// (card:10662112)。
pub(super) const ANOINTER_CRYSTAL: u32 = 10662112;

/// (card:10962120)。
pub(super) const ALMIRAJ: u32 = 10962120;

/// (card:10962122)。
pub(super) const ALMIRAJ_CRYSTAL: u32 = 10962122;

/// (card:10952110)。
pub(super) const COLONEL: u32 = 10952110;

/// (card:10671110)。
pub(super) const INFERIOR_TOY: u32 = 10671110;

/// (card:10671112)。
pub(super) const TOY_ACCELERATE: u32 = 10671112;

/// (card:90061120)。
pub(super) const HOLYFLAME_TIGER: u32 = 90061120;

/// (card:90064110)。
pub(super) const PALADIN: u32 = 90064110;

/// (card:90064310)。
pub(super) const DESPAIR_TORRENT: u32 = 90064310;

/// (card:10161210)。
pub(super) const GENTLE_CHURCH: u32 = 10161210;

/// (card:10162210)。
pub(super) const SECRET_HOLY_LAND: u32 = 10162210;

/// (card:10163130)。
pub(super) const LAPIS: u32 = 10163130;

/// (card:10163132)。
pub(super) const LAPIS_CREST: u32 = 10163132;

/// (card:10263312)。
pub(super) const GRACE_CREST: u32 = 10263312;

/// (card:10264120)。
pub(super) const WILBERT: u32 = 10264120;

/// (card:10264122)。
pub(super) const WILBERT_CREST: u32 = 10264122;

/// (card:10264110)。
pub(super) const AETHER: u32 = 10264110;

/// (card:10361110)。
pub(super) const AFFIRMER: u32 = 10361110;

/// (card:10361112)。
pub(super) const AFFIRM_CREST: u32 = 10361112;

/// (card:10362110)。
pub(super) const PRAYER: u32 = 10362110;

/// (card:10362112)。
pub(super) const PRAYER_CREST: u32 = 10362112;

/// (card:10362210)。
pub(super) const TEMPLE: u32 = 10362210;

/// (card:10362220)。
pub(super) const WINGED_LION: u32 = 10362220;

/// (card:10363110)。
pub(super) const UNIFIER: u32 = 10363110;

/// (card:10363112)。
pub(super) const UNITY_CREST: u32 = 10363112;

/// (card:10363210)。
pub(super) const RADIANT_DISAPPOINTMENT: u32 = 10363210;

/// (card:10364120)。
pub(super) const MARWYN: u32 = 10364120;

/// (card:10364122)。
pub(super) const MARWYN_CREST: u32 = 10364122;

/// (card:10261120)。
pub(super) const DAMS: u32 = 10261120;

/// (card:10364110)。
pub(super) const HIMEKA: u32 = 10364110;

/// (card:10364112)。
pub(super) const HIMEKA_CREST: u32 = 10364112;

/// (card:11161110)。
pub(super) const SNOWBOUND_SPRINTER: u32 = 11161110;
/// (card:11161120)。
pub(super) const REINDEER: u32 = 11161120;
/// (card:11161310)。
pub(super) const FOUNT: u32 = 11161310;
/// (card:11162110)。
pub(super) const CRAFTY_MERCHANT: u32 = 11162110;
/// (card:11162120)。
pub(super) const CUDGEL_PRIEST: u32 = 11162120;
/// (card:11162310)。
pub(super) const PUNISHMENT: u32 = 11162310;
/// (card:11163110)。
pub(super) const UNICA: u32 = 11163110;
/// (card:11163310)。
pub(super) const REFINED_BAKING: u32 = 11163310;
/// (card:11163312)。
pub(super) const REFINED_BAKING_CREST: u32 = 11163312;
/// (card:11164110)。
pub(super) const ELANA_WINTER: u32 = 11164110;
/// (card:11164120)。
pub(super) const AETHER_SNOW: u32 = 11164120;
/// (card:90064220)。
pub(super) const ELANAS_PRAYER: u32 = 90064220;
/// (card:90001130)。
pub(super) const SNOW_KNIGHT: u32 = 90001130;
/// 手札とPPを指定し、両者の盤面を空にしたゲーム。両者とも進化できる状態にしてある。
pub(super) fn setup(db: &CardDb, hand: &[u32], pp: u8) -> Game {
    let mut g = common::init_game(db);
    for seat in [Seat::First, Seat::Second] {
        let p = common::player_mut(&mut g, seat);
        p.hand.clear();
        p.board.clear();
        p.cemetery = 0;
        p.cards_sent_to_cemetery = 0;
        p.banished.clear();
        p.leader_area.crests.clear();
        p.turns_taken = 10;
    }
    let me = common::player_mut(&mut g, Seat::First);
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &c)| common::make_hand_card(900 + i as u32, c))
        .collect();
    me.max_pp = pp;
    me.pp = pp;
    me.ep = 2;
    me.sep = 1;
    common::player_mut(&mut g, Seat::Second).sep = 1;
    g
}

/// 前のターンから場にいるフォロワー。
pub(super) fn unit(id: u32, card: u32, atk: i32, life: i32) -> Unit {
    common::make_unit(id, card, CardKind::Follower, atk, life, Keywords::NONE, 0)
}

/// キーワードを持つ、前のターンから場にいるフォロワー。
pub(super) fn unit_with_keywords(
    id: u32,
    card: u32,
    atk: i32,
    life: i32,
    keywords: Keywords,
) -> Unit {
    common::make_unit(id, card, CardKind::Follower, atk, life, keywords, 0)
}

/// カウントダウンを指定して場に置くアミュレット。
pub(super) fn amulet(id: u32, card: u32, countdown: Option<u8>) -> Unit {
    amulet_with_tribes(id, card, countdown, cardsim_core::Tribes::NONE)
}

pub(super) fn amulet_with_tribes(
    id: u32,
    card: u32,
    countdown: Option<u8>,
    tribes: cardsim_core::Tribes,
) -> Unit {
    let mut u =
        common::make_unit_with_tribes(id, card, CardKind::Amulet, 0, 0, Keywords::NONE, 0, tribes);
    u.countdown = countdown;
    u
}

/// カードを1枚だけ持つクレスト。IDはカードごとに一意。
pub(super) fn crest(card: u32, countdown: Option<u8>) -> Crest {
    Crest {
        id: test_id(card),
        card: CardId::new(card),
        countdown,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }
}

/// データの数値とキーワードで場に置くカード。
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

/// 席の場のカードIDの並び。
pub(super) fn board_ids(g: &Game, seat: Seat) -> Vec<u32> {
    g.player(seat).board.iter().map(|u| u.card.raw()).collect()
}

/// `Game::legal_actions` にある【モード】の選択肢。
pub(super) fn modes(g: &Game, db: &CardDb) -> Vec<usize> {
    g.legal_actions(db)
        .into_iter()
        .filter_map(|a| match a {
            Action::Choose(Pick::Mode(i)) => Some(i),
            _ => None,
        })
        .collect()
}

/// 攻撃を1回行う。
pub(super) fn attack(g: &mut Game, db: &CardDb, attacker: usize, target: Target) {
    g.step(db, Action::Attack { attacker, target }).unwrap();
}
