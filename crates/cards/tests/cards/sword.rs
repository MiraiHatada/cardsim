//! ロイヤルのカードのテスト。中を仕組みの `mod` に分ける。

mod amulets;
mod attack;
mod buff;
mod cost;
mod crest;
mod damage;
mod draw;
mod evidence;
mod evolve;
mod faith;
mod fusion;
mod granted_text;
mod heal;
mod keywords;
mod last_words;
mod leader_target;
mod modes;
mod rally;
mod skybound_art;
mod stats;
mod summon;
mod tribes;
mod x_values;

use cardsim_core::{
    Action, CardDb, CardId, CardKind, Evolution, Game, Keywords, Phase, Pick, Seat,
    Target as AttackTarget, Unit,
};

use crate::common;
use crate::common::{
    GOLD_COIN, GOLDEN_CUP, GOLDEN_NECKLACE, GOLDEN_SHOES, GOLDEN_SWORD, KNIGHT, QUICKBLADER,
    STEEL_KNIGHT,
};

// カードID。同じカードを指す名前を2つ作らない。
const CROWN: u32 = 10022210;
const BERTEZOL: u32 = 10924120;
const KAGEMITSU: u32 = 10124130;
const KAGEMITSU_CREST: u32 = 10124132;
const DISASTER_BREATH: u32 = 10141310;
const SIETE: u32 = 10424120;
const MEG: u32 = 10443110;
const BURNING_TIES: u32 = 10922310;
const ROSE: u32 = 10223110;
const BLADE: u32 = 10643310;
const GOLDEN_KNIGHT: u32 = 10423110;
const HALVED_DAYS: u32 = 10823310;
const BRETHREN: u32 = 10321120;
const FIGHTER: u32 = 10522110;
const CAT_NAVY: u32 = 10622120;
const RELIVE_RELIFE: u32 = 10822310;
const COACHMAN: u32 = 10022110;
const SPY: u32 = 10722110;
const VALIANT_SOLDIER: u32 = 10621110;
const MESSENGER: u32 = 10721120;
const LOYAL_GUARDSMAN: u32 = 10622110;
const SASHA: u32 = 10821130;
const BATTLE_MERCHANT: u32 = 10021120;
const MEDIC: u32 = 10722120;
const FEROCIOUS_COMMANDER: u32 = 10922120;
const AGRAVAIN: u32 = 10422110;
const NACHT_AND_VINCENT: u32 = 10821110;
const SERIE: u32 = 10221110;
const THREE_PRINCESSES_STRIKE: u32 = 10222310;
const SHIELD_BASH: u32 = 10321310;
const RANDALL: u32 = 10421110;
const REINFORCEMENTS: u32 = 10522310;
const PHALANX: u32 = 10921310;
const IAN: u32 = 10121110;
const MILITARY_DOG: u32 = 10121140;
const WALTZ: u32 = 10123120;
const RAKIL: u32 = 10222120;
const SWORDSMAN_SLASH: u32 = 10121310;
const STATIUM: u32 = 10123130;
const FIERCE_TACTICIAN: u32 = 10623110;
const ERNESTA: u32 = 10121120;
const ODA_NOBUNAGA: u32 = 10822120;
const HERETIC_SAMURAI: u32 = 10121150;
const ARTHUR: u32 = 10421120;
const MORDRED: u32 = 10421130;
const MUSASABI: u32 = 10122140;
const ZETA_AND_BEATRIX: u32 = 10424110;
const OKITA: u32 = 10823110;
const GENO: u32 = 10123110;
const GEARDA: u32 = 10843110;
const IMMOVABLE_OFFICER: u32 = 10523110;
const SHIRLEY: u32 = 10821120;
const LOVEMAX_BOMBER: u32 = 10442310;
const YURIUS: u32 = 10224120;
const HIGA_NO_CHOURITSU: u32 = 10721310;
const UNKEI: u32 = 10524120;
const UNKEI_CREST: u32 = 10524122;
const KISERU: u32 = 10521120;
const REIKINKA: u32 = 10523310;
const MARCH: u32 = 10622310;
const MARCH_CREST: u32 = 10622312;
const NONYA: u32 = 90023110;
const PRIM: u32 = 10223120;
const CLOSED_DEAL: u32 = 10221310;
const EMILIA: u32 = 10124120;
const SNAPPY_SCOUT: u32 = 10322120;
const USURPING_UNIFIER: u32 = 10323110;
const RETURNING_SWORD_FLASH: u32 = 10323310;
const USURPING_SUCCESSOR: u32 = 10324110;
const USURPER_AFFIRMER: u32 = 10321110;
const NEUTRAL_FOLLOWER: u32 = 10101110;
const SILENT_SIEGE: u32 = 10722310;
const CESAR: u32 = 10724120;
const DRAGON_FOLLOWER: u32 = 10041110;
const IDOMETA: u32 = 10624120;
const ABYSS: u32 = 90024320;
const PIRATE_FLAG: u32 = 90021210;
const SCOUT: u32 = 10921110;
const GUNNER: u32 = 10922110;
const AGE_D_OR: u32 = 10923310;
const BARBAROS: u32 = 10924110;
const KATZE: u32 = 10822110;
const TENTACLE_BITE: u32 = 10123310;
const USURPATION_SUPPLICANT: u32 = 10322110;
const USURPATION_HIDEOUT: u32 = 10322210;
const SURGING_FIRST_MATE: u32 = 10923110;
const SILENT_DRAW: u32 = 10723310;
const SILENT_GILDARIA: u32 = 10224110;
const HARMONY_GILDARIA: u32 = 10724110;
const GILDARIA_CREST: u32 = 10724112;
const BUNNY_BARON: u32 = 10824110;
const DESPERADO_SHOT: u32 = 90024330;
const LUMINOUS_KNIGHT: u32 = 10122110;
const LUMINOUS_MAGE: u32 = 10122120;
const LUMINOUS_LANCER: u32 = 10122130;
const LILALA: u32 = 10121130;
const IRONCROWN_MAJESTY: u32 = 10122310;
const AMELIA: u32 = 10123140;
const MARS: u32 = 10824120;
const TENKEN_JUYO: u32 = 10621310;
const LORD_NOEL: u32 = 10624110;
const GELT: u32 = 10222110;
const ALBERT: u32 = 10124110;
const KISSHO_FROG: u32 = 10522120;
const NEWSPAPER_SELLER: u32 = 11021110;
const JEWEL_LADY: u32 = 11021120;
const CHEEKY_DESIGNER: u32 = 11022110;
const TURNCOAT_GUARD: u32 = 11022120;
const PEACEFUL_DILETTANTE: u32 = 11023110;
const NO_LIFE_DETECTIVE: u32 = 11024110;
const ALMERIZE: u32 = 11024120;
const ALMERIZE_CREST: u32 = 11024122;
const CHARGE_COMMAND: u32 = 11021310;
const SCENE_INVESTIGATION: u32 = 11022310;
const NO_LIFE_QUESTION: u32 = 11023310;
const CLUE: u32 = 90001210;
const TRIAL_TABLET: u32 = 10303210;
const GODS_REPORTER: u32 = 10702110;
const REZEAL: u32 = 11004110;
const REZEAL_CREST: u32 = 11004112;

/// 前のターンから場にいるカード。種類・スタッツ・キーワードは `db` の定義どおり。
pub(super) fn card_unit(db: &CardDb, id: u32, card: u32) -> Unit {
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

/// キーワードを持たない、前のターンから場にいるフォロワー。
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

/// 席の手札を `cards` にしてPPを `pp` にする。
pub(super) fn put_in_hand(game: &mut Game, seat: Seat, cards: &[u32], pp: u8) {
    let p = common::player_mut(game, seat);
    p.pp = pp;
    p.max_pp = pp;
    let offset = p.board.len() as u32;
    p.hand = cards
        .iter()
        .enumerate()
        .map(|(i, &c)| common::make_hand_card(500 + offset + i as u32, c))
        .collect();
}

/// 席の手札のカードIDの並び。
pub(super) fn hand_ids(game: &Game, seat: Seat) -> Vec<u32> {
    game.player(seat)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect()
}

/// 先攻の手札の `(カードID, コスト)` の並び。
pub(super) fn hand_costs(db: &CardDb, game: &Game) -> Vec<(u32, u8)> {
    game.player(Seat::First)
        .hand
        .iter()
        .map(|h| (h.card().raw(), h.cost(db.get(h.card()))))
        .collect()
}

/// 先攻の手札にある(card:90021350) の枚数。
pub(super) fn coins(game: &Game) -> usize {
    game.player(Seat::First)
        .hand
        .iter()
        .filter(|h| h.card() == CardId::new(GOLD_COIN))
        .count()
}

/// 先攻の場の(card:90021210) のカウントダウンの並び。
pub(super) fn flag_countdowns(game: &Game) -> Vec<u8> {
    game.player(Seat::First)
        .board
        .iter()
        .filter(|u| u.card == CardId::new(PIRATE_FLAG))
        .map(|u| u.countdown.expect("flag has countdown"))
        .collect()
}

/// 後攻の場を、体力を `lives` にした(card:10021110) の並びにする。
pub(super) fn set_enemy_lives(db: &CardDb, game: &mut Game, lives: &[i32]) {
    let keywords = db.get(CardId::new(QUICKBLADER)).marks();
    common::player_mut(game, Seat::Second).board = lives
        .iter()
        .enumerate()
        .map(|(i, &life)| {
            common::make_unit(
                900 + i as u32,
                QUICKBLADER,
                CardKind::Follower,
                1,
                life,
                keywords,
                0,
            )
        })
        .collect();
}

/// 後攻の場をカードデータどおりの `card` `n` 体の並びにする。
pub(super) fn enemy_followers_of(db: &CardDb, game: &mut Game, card: u32, n: usize) {
    common::player_mut(game, Seat::Second).board = (0..n)
        .map(|i| card_unit(db, 900 + i as u32, card))
        .collect();
}

/// 先攻の場をカードデータどおりの `card` 1体にし、後攻の場を体力 `enemy_lives` の並びにする。
pub(super) fn attack_game(db: &CardDb, card: u32, enemy_lives: &[i32]) -> Game {
    let mut game = common::init_game(db);
    common::player_mut(&mut game, Seat::First).board = vec![card_unit(db, 1, card)];
    set_enemy_lives(db, &mut game, enemy_lives);
    game
}

/// 先攻の手札を `hand` にしてPPを `pp` にしたゲーム。場は空。
pub(super) fn hand_game(db: &CardDb, hand: &[u32], pp: u8) -> Game {
    let mut game = common::init_game(db);
    common::player_mut(&mut game, Seat::First).board.clear();
    put_in_hand(&mut game, Seat::First, hand, pp);
    game
}

/// 手札を指定し、PP・ターン数・EP/SEPを進化できる状態にした盤面。
/// 両者の手札・場・墓場・クレストは空にする（デッキは(card:10021110) 40枚）。
pub(super) fn evolvable_game(db: &CardDb, hand: &[u32], pp: u8) -> Game {
    let mut game = common::init_game(db);
    for seat in [Seat::First, Seat::Second] {
        let p = common::player_mut(&mut game, seat);
        p.hand.clear();
        p.board.clear();
        p.cemetery = 0;
        p.cards_sent_to_cemetery = 0;
        p.leader_area.crests.clear();
        p.turns_taken = 10;
    }
    put_in_hand(&mut game, Seat::First, hand, pp);
    let me = common::player_mut(&mut game, Seat::First);
    me.ep = 2;
    me.sep = 1;
    common::player_mut(&mut game, Seat::Second).sep = 1;
    game
}

/// 先攻のデッキに(card:10624120) を入れて【信仰】を置き、メインフェイズにしたゲーム。
pub(super) fn faith_game(db: &CardDb, hand: &[u32]) -> Game {
    let mut game = common::build_game(
        db,
        [common::deck(IDOMETA, 40), common::deck(QUICKBLADER, 40)],
        3,
    );
    put_in_hand(&mut game, Seat::First, hand, 10);
    common::player_mut(&mut game, Seat::First).turns_taken = 5;
    game
}
