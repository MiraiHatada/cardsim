//! エルフのカードのテスト。中を仕組みの `mod` に分ける。

mod amulets;
mod buff;
mod combo;
mod cost;
mod crest;
mod damage;
mod discard;
mod draw;
mod evolve;
mod faith;
mod fusion;
mod granted_text;
mod hand;
mod heal;
mod keywords;
mod last_words;
mod leader_target;
mod modes;
mod skybound_art;
mod stats;
mod summon;
mod transform;
mod tribes;
mod x_values;

use cardsim_core::{
    Action, CardDb, CardId, CardKind, Crest, Evolution, Game, Keywords, Phase, Pick, Seat, Unit,
    action::Target as ActionTarget,
};

use crate::common;
use crate::common::test_id;
use crate::common::{FAIRY, FOREST_MYSTERY, QUICKBLADER};

// カードID。同じカードを指す名前を2つ作らない。
const GOBLIN: u32 = 90001110;
const VERDANT_FAIRY: u32 = 90011120;
const EVE: u32 = 90014110;
const ROSE_FLASH: u32 = 90014310;
const DEATH_STRIKE: u32 = 90014320;
const HEAVENLY_SPEAR_ABYSS: u32 = 90014330;
const GOLIATH: u32 = 10001130;
const FAIRY_TAMER: u32 = 10011110;
const STRAY_BEASTMAN: u32 = 10011120;
const GENTLE_TRENT: u32 = 10011130;
const RIOT_GARDEN: u32 = 10011210;
const ADVENTURE_ELF_MAY: u32 = 10012110;
const SELWYN: u32 = 10012120;
const INSECT_NOTICE: u32 = 10012310;
const MAID_ETIQUETTE: u32 = 10021310;
const DANCING_FAIRY: u32 = 10111110;
const CONTACT_FAIRY: u32 = 10111120;
const DEEP_FAIRY_BEAST: u32 = 10111130;
const ELDER_WEEDMAN: u32 = 10111150;
const FAIRY_GATHERING: u32 = 10111310;
const FROST_CRYSTALIA_ERIN: u32 = 10112110;
const PURE_WATER_FAIRY: u32 = 10112120;
const BABY_CARBUNCLE: u32 = 10112130;
const PHOSPHORESCENT_ROCK: u32 = 10112210;
const FRAGRANT_YEARNING: u32 = 10112310;
const LILY: u32 = 10113110;
const BACKWOOD: u32 = 10113120;
const BAYLE: u32 = 10113130;
const SLAUGHTEROUS_RHINOCEROACH: u32 = 10113140;
const HOLY_TREE_STAFF: u32 = 10113210;
const ARIA: u32 = 10114110;
const ARIA_CREST: u32 = 10114112;
const AMATSU: u32 = 10114130;
const WILD_GIRL: u32 = 10211110;
const WOODEN_HAMMER_DWARF: u32 = 10211120;
const FOREST_MARCH: u32 = 10211310;
const ARDENT_ELF_LEONEEL: u32 = 10212110;
const FAIRY_FENCER: u32 = 10212120;
const AMBUSH_FROM_THE_TREES: u32 = 10212310;
const FOREST_CHIVALRY_CYNTHIA: u32 = 10213110;
const GARDEN_GUIDANCE: u32 = 10213310;
const TITANIA: u32 = 10214110;
const TITANIA_CREST: u32 = 10214112;
const RIMARGA: u32 = 10214120;
const UNKILLING_AFFIRMER: u32 = 10311110;
const FAIRY_SWORD_BEARER: u32 = 10311120;
const WILD_ONSLAUGHT: u32 = 10311310;
const UNKILLING_PRIEST: u32 = 10312110;
const DEEP_FOREST_WARRIOR: u32 = 10312120;
const UNKILLING_VILLAGE: u32 = 10312210;
const UNKILLING_UNITY: u32 = 10313110;
const EXPELLING_DEATH_ARROW: u32 = 10313310;
const KURURU: u32 = 10314110;
const KURURU_CREST: u32 = 10314112;
const EZDEA: u32 = 10314120;
const KOU_AND_YOU: u32 = 10411110;
const MANAMARU: u32 = 10411120;
const HOUKIBOSHI: u32 = 10411310;
const CHLOE: u32 = 10412110;
const UNYIELDING_FIGHTER: u32 = 10001110;
const ANTHURIUM: u32 = 10412120;
const KIRABOSHI: u32 = 10412310;
const KIRABOSHI_CREST: u32 = 10412312;
const CUPITAN: u32 = 10413110;
const ALFHEIM: u32 = 10413310;
const EWIYA: u32 = 10414110;
const YUELSOCIE_CREST: u32 = 10414122;
const PRUDENT_TANUKI: u32 = 10511110;
const FOREST_HANETSUKI_MASTER: u32 = 10511120;
const FLIGHT_OF_INSECT_FLOWER: u32 = 10511310;
const BUDDING_BUDDIES: u32 = 10512110;
const QUIET_CHEER: u32 = 10512310;
const GUIDING_BOATMAN: u32 = 10513110;
const GRACEFUL_FLOWER: u32 = 10513310;
const LHOLESFORCE: u32 = 10514110;
const MIROKU: u32 = 10514120;
const NURTURING_WOODSMAN: u32 = 10611110;
const PARADISE_MONKEY: u32 = 10611120;
const CELESTIAL_SPEAR_BESTOWAL: u32 = 10611310;
const MERCIFUL_CARRIER: u32 = 10612110;
const FLOWER_DEDICATION: u32 = 10612310;
const ATTENDANT: u32 = 10613110;
const CELESTIAL_SPEAR_OF_LOVE: u32 = 10613310;
const ORTENIA: u32 = 10614110;
const SASANID: u32 = 10614120;
const LAZY_MAID: u32 = 10621120;
const GROWTH_BEAR: u32 = 10711110;
const ELF_TRAPPER: u32 = 10711120;
const MIND_SHIFT: u32 = 10711310;
const GREENBREEZE_RAPIER: u32 = 10712110;
const ARCHER_COMMANDER: u32 = 10712120;
const ANXIETY_REDUCTION: u32 = 10712310;
const ANXIETY_CREST: u32 = 10712312;
const FROZEN_ARCHER: u32 = 10713110;
const MALICE_EXPANSION: u32 = 10713310;
const MALICE_CREST: u32 = 10713312;
const DUST_DAZE: u32 = 10714110;
const DUST_DAZE_CREST: u32 = 10714112;
const DEER_KING: u32 = 10714120;
const DEER_KING_CREST: u32 = 10714122;
const SALVATIONAL_BRAVERY: u32 = 10802310;
const MARLON: u32 = 10811110;
const CITRUS: u32 = 10811120;
const MOERU: u32 = 10811130;
const REFLET: u32 = 10812110;
const LYCORIS: u32 = 10812120;
const TRANQUIL_SOLITUDE: u32 = 10812310;
const MITZELL: u32 = 10813110;
const WATER_MIRROR_TRUST: u32 = 10813310;
const SETUS_AND_MAISIA: u32 = 10814110;
const TIA: u32 = 10814120;
const MARSHA: u32 = 10852120;
const SPROUTING_CREW: u32 = 10911110;
const FOREST_TRAP: u32 = 10911210;
const ROOTED: u32 = 10912110;
const SPA_RESORT_MONKEY: u32 = 10912120;
const GREEN_UMBRELLA: u32 = 10912310;
const BRANCH_BOSS: u32 = 10913110;
const HIGAN_TOUSUI: u32 = 10913310;
const MAGACHIYO: u32 = 10914110;
const HIEN: u32 = 10914120;
const UNGIA: u32 = 10943310;
const ELEGANT_SITTER: u32 = 11011110;
const PACK_SERVANT: u32 = 11011120;
const NATURES_REBIRTH: u32 = 11011310;
const CURIOUS_RAT: u32 = 11012110;
const GARDEN_ELF: u32 = 11012120;
const BEAST_MEMOIR: u32 = 11012310;
const BEAST_MEMOIR_CREST: u32 = 11012312;
const PARTNER_DOG: u32 = 11013110;
const NOSHE_INTERROGATION: u32 = 11013310;
const DETECTIVE_NOSHE: u32 = 11014110;
const LIFE_SOWING_ABERRATION: u32 = 11014120;
const DIVINE_EVIDENCE: u32 = 90001210;

/// 両者の手札と場を空にし、10 PP・7ターン目にしたゲーム。
pub(super) fn setup_game(db: &CardDb) -> Game {
    let mut game = common::init_game(db);
    for seat in [Seat::First, Seat::Second] {
        let p = common::player_mut(&mut game, seat);
        p.hand.clear();
        p.board.clear();
        p.pp = 10;
        p.max_pp = 10;
        p.ep = 2;
        p.sep = 2;
        p.turns_taken = 7;
    }
    common::player_mut(&mut game, Seat::First).combo = 0;
    common::player_mut(&mut game, Seat::Second).life = 20;
    game
}

/// 手札を `hand` にしてPPを `pp` にした、10ターン目のゲーム。両者の場と墓場は空。
pub(super) fn setup_hand(db: &CardDb, hand: &[u32], pp: u8) -> Game {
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
    me.combo = 0;
    common::player_mut(&mut game, Seat::Second).sep = 1;
    game
}

/// デッキを `deck` 40枚にし、手札を `hand` にした5ターン目のゲーム。
pub(super) fn setup_with(db: &CardDb, hand: &[u32], deck: u32, seed: u64) -> Game {
    let mut game = common::build_game(
        db,
        [common::deck(deck, 40), common::deck(QUICKBLADER, 40)],
        seed,
    );
    let me = common::player_mut(&mut game, Seat::First);
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &c)| common::make_hand_card(500 + i as u32, c))
        .collect();
    me.max_pp = 10;
    me.pp = 10;
    me.turns_taken = 5;
    game
}

/// 席の手札に `card` を1枚加える。
pub(super) fn give_hand(game: &mut Game, seat: Seat, card: u32) {
    let p = common::player_mut(game, seat);
    let id = 100 * (seat.index() as u32 + 1) + p.hand.len() as u32;
    p.hand.push(common::make_hand_card(id, card));
}

/// 場に、キーワードと進化の状態を指定したカードを置く。
pub(super) fn add_unit(
    game: &mut Game,
    seat: Seat,
    id: u32,
    card: u32,
    kind: CardKind,
    atk: i32,
    life: i32,
    keywords: Keywords,
    evolution: Evolution,
) {
    add_unit_with_tribes(
        game,
        seat,
        id,
        card,
        kind,
        atk,
        life,
        keywords,
        evolution,
        cardsim_core::Tribes::NONE,
    );
}

pub(super) fn add_unit_with_tribes(
    game: &mut Game,
    seat: Seat,
    id: u32,
    card: u32,
    kind: CardKind,
    atk: i32,
    life: i32,
    keywords: Keywords,
    evolution: Evolution,
    tribes: cardsim_core::Tribes,
) {
    let mut u = common::make_unit_with_tribes(id, card, kind, atk, life, keywords, 0, tribes);
    u.evolution = evolution;
    common::player_mut(game, seat).board.push(u);
}

/// 場に、キーワードを持たないフォロワーを置く。
pub(super) fn add_follower(game: &mut Game, seat: Seat, id: u32, card: u32, atk: i32, life: i32) {
    add_follower_with_tribes(game, seat, id, card, atk, life, cardsim_core::Tribes::NONE);
}

pub(super) fn add_follower_with_tribes(
    game: &mut Game,
    seat: Seat,
    id: u32,
    card: u32,
    atk: i32,
    life: i32,
    tribes: cardsim_core::Tribes,
) {
    add_unit_with_tribes(
        game,
        seat,
        id,
        card,
        CardKind::Follower,
        atk,
        life,
        Keywords::NONE,
        Evolution::None,
        tribes,
    );
}

/// キーワードを持たないフォロワー。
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

/// 席の手札のカードIDの並び。
pub(super) fn hand_ids(game: &Game, seat: Seat) -> Vec<u32> {
    game.player(seat)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect()
}

/// 先攻の手札の (カードID, コスト) の並び。
pub(super) fn hand_costs(db: &CardDb, game: &Game) -> Vec<(u32, u8)> {
    game.player(Seat::First)
        .hand
        .iter()
        .map(|h| (h.card().raw(), h.cost(db.get(h.card()))))
        .collect()
}

/// 先攻の手札の `card` のコスト。
pub(super) fn cost_of(game: &Game, db: &CardDb, card: u32) -> u8 {
    game.player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card().raw() == card)
        .map(|h| h.cost(db.get(h.card())))
        .expect("the card is in the hand")
}

/// 先攻が `card` のクレストを持つか。
pub(super) fn has_crest(game: &Game, card: u32) -> bool {
    game.player(Seat::First)
        .leader_area
        .crests
        .iter()
        .any(|c| c.card == CardId::new(card))
}

/// 席にクレストを置く。
pub(super) fn hold_crest(game: &mut Game, seat: Seat, card: u32, countdown: Option<u8>) {
    let p = common::player_mut(game, seat);
    let id = test_id(8000 + p.leader_area.crests.len() as u32);
    p.leader_area.crests.push(Crest {
        id,
        card: CardId::new(card),
        countdown,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    });
}

/// 席の場の (攻撃力, 体力) の並び。
pub(super) fn stats(game: &Game, seat: Seat) -> Vec<(i32, i32)> {
    game.player(seat)
        .board
        .iter()
        .map(|u| (u.atk, u.life))
        .collect()
}

/// 席の場のカードIDの並び。
pub(super) fn board_cards(game: &Game, seat: Seat) -> Vec<u32> {
    game.player(seat)
        .board
        .iter()
        .map(|u| u.card.raw())
        .collect()
}

/// 行動を進める。失敗すればその行動とエラーを出す。
pub(super) fn step(game: &mut Game, db: &CardDb, action: Action) {
    game.step(db, action)
        .unwrap_or_else(|e| panic!("step {action:?}: {e:?}"));
}

/// 先攻の手札の `card` をプレイする。
pub(super) fn play(game: &mut Game, db: &CardDb, card: u32) {
    let hand = game
        .player(Seat::First)
        .hand
        .iter()
        .position(|h| h.card() == CardId::new(card))
        .expect("the card is in the hand");
    step(game, db, Action::Play { hand });
}

/// 先攻が選ぶ。
pub(super) fn choose(game: &mut Game, db: &CardDb, pick: Pick) {
    step(game, db, Action::Choose(pick));
}

/// 先攻のターンを終える。
pub(super) fn end_turn(game: &mut Game, db: &CardDb) {
    step(game, db, Action::EndTurn);
}

/// 選択が終わるまで、合法な手のうち最初の `Action::Choose` を選び続ける。
pub(super) fn choose_first(game: &mut Game, db: &CardDb) {
    while game.phase == Phase::Choosing(Seat::First) {
        let pick = game
            .legal_actions(db)
            .into_iter()
            .find(|a| matches!(a, Action::Choose(_)))
            .expect("a pick");
        game.step(db, pick).expect("choose");
    }
}
