//! ネメシスのカード。仕組み・効果の話題ごとのモジュール。

mod accelerate;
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
mod fusion;
mod granted_text;
mod heal;
mod keywords;
mod last_words;
mod modes;
mod play_condition;
mod reanimate;
mod skybound_art;
mod summon;
mod transform;
mod x_values;

use std::collections::BTreeMap;

use cardsim_core::{
    Action, CardDb, CardId, CardKind, Crest, Evolution, Game, InstanceId, Keywords, Outcome, Phase,
    Pick, ReserveCard, Rewrite, Seat, Target, Unit,
};

use crate::common;
use crate::common::test_id;

/// (card:10002210)。
const GUILD: u32 = 10002210;
/// (card:10071110)。
const CAT: u32 = 10071110;
/// (card:10071120)。
const MARIONETTE_LANCER: u32 = 10071120;
/// (card:10071130)。
const IRON_BEAST: u32 = 10071130;
/// (card:10072110)。
const WHIPPER: u32 = 10072110;
/// (card:10072120)。
const STEELCLAD_HORSEMAN: u32 = 10072120;
/// (card:10072210)。
const DOLLS_THEATER: u32 = 10072210;
/// (card:10171110)。
const IRIS: u32 = 10171110;
/// (card:10171120)。
const DIRK: u32 = 10171120;
/// (card:10171130)。
const GUNNER: u32 = 10171130;
/// (card:10171140)。
const AUTOMATA: u32 = 10171140;
/// (card:10171310)。
const SUBSTITUTE: u32 = 10171310;
/// (card:10171320)。
const CHARGE: u32 = 10171320;
/// (card:10172110)。
const LUKINA: u32 = 10172110;
/// (card:10172120)。
const DOLL_USER: u32 = 10172120;
/// (card:10172130)。
const NOA: u32 = 10172130;
/// (card:10172310)。
const CASCADE: u32 = 10172310;
/// (card:10172320)。
const REKIDO: u32 = 10172320;
/// (card:10173110)。
const RESOLUTION_MIRIAM: u32 = 10173110;
/// (card:10173120)。
const SYLVIA: u32 = 10173120;
/// (card:10173130)。
const LIAM: u32 = 10173130;
/// (card:10173140)。
const ARUETTE: u32 = 10173140;
/// (card:10173210)。
const ARTILLERY: u32 = 10173210;
/// (card:10174110)。
const MAIDEN_ACE: u32 = 10174110;
/// (card:10174112)。
const ACE_CREST: u32 = 10174112;
/// (card:10174120)。
const ORCHIS: u32 = 10174120;
/// (card:10174130)。
const LAMIA: u32 = 10174130;
/// (card:10271110)。
const ENGINE_BLADE: u32 = 10271110;
/// (card:10271120)。
const PUPPET_CAT: u32 = 10271120;
/// (card:10271210)。
const CATAPULT: u32 = 10271210;
/// (card:10272110)。
const FIA: u32 = 10272110;
/// (card:10272120)。
const AKIM: u32 = 10272120;
/// (card:10272310)。
const ICARUS: u32 = 10272310;
/// (card:10273110)。
const JASPER: u32 = 10273110;
/// (card:10273310)。
const COMBAT: u32 = 10273310;
/// (card:10274110)。
const SYMPHONIA: u32 = 10274110;
/// (card:10274120)。
const KALLA: u32 = 10274120;
/// (card:10371110)。
const AFFIRMER: u32 = 10371110;
/// (card:10371120)。
const SONIC: u32 = 10371120;
/// (card:10371310)。
const STRING_ASSAULT: u32 = 10371310;
/// (card:10372110)。
const PRAYER: u32 = 10372110;
/// (card:10372120)。
const ENGINEER: u32 = 10372120;
/// (card:10372210)。
const WILDERNESS: u32 = 10372210;
/// (card:10373110)。
const UNIFIER: u32 = 10373110;
/// (card:10373310)。
const ANNIHILATION: u32 = 10373310;
/// (card:10374110)。
const AXIA: u32 = 10374110;
/// (card:10374120)。
const LISHENA: u32 = 10374120;
/// (card:10414120)。
const YUEL_SOCIE: u32 = 10414120;
/// (card:10414122)。
const YUEL_SOCIE_CREST: u32 = 10414122;
/// (card:10471110)。
const SHO: u32 = 10471110;
/// (card:10471120)。
const TSUBASA: u32 = 10471120;
/// (card:10471130)。
const ISAAC: u32 = 10471130;
/// (card:10472110)。
const EUSTACE: u32 = 10472110;
/// (card:10472120)。
const ILSA: u32 = 10472120;
/// (card:10472310)。
const STONE_BREAK: u32 = 10472310;
/// (card:10473110)。
const CASSIUS: u32 = 10473110;
/// (card:10473310)。
const CHAOS_LEGION: u32 = 10473310;
/// (card:10474110)。
const LO: u32 = 10474110;
/// (card:10474112)。
const LO_CREST: u32 = 10474112;
/// (card:10474120)。
const BEELZEBUB: u32 = 10474120;
/// (card:10571110)。
const STAGE_MAKER: u32 = 10571110;
/// (card:10571120)。
const BLOOMING_TECHNICIAN: u32 = 10571120;
/// (card:10571310)。
const FLORAL_BLESSING: u32 = 10571310;
/// (card:10572110)。
const GEOGRAPHER: u32 = 10572110;
/// (card:10572120)。
const MOONLIT_RABBIT: u32 = 10572120;
/// (card:10572310)。
const REVIVE_TUNING: u32 = 10572310;
/// (card:10573110)。
const NEURON_INTERRUPTOR: u32 = 10573110;
/// (card:10573310)。
const SINCERE_BLOSSOM: u32 = 10573310;
/// (card:10574110)。
const SLOW: u32 = 10574110;
/// (card:10574112)。
const SLOW_CREST: u32 = 10574112;
/// (card:10574120)。
const IMARI: u32 = 10574120;
/// (card:10613110)。
const ATTENDANT: u32 = 10613110;
/// (card:10671110)。
const INFERIOR_TOY: u32 = 10671110;
/// (card:10671120)。
const BRIGHT_CREATOR: u32 = 10671120;
/// (card:10671310)。
const HEAVENLY_AXE_BESTOWAL: u32 = 10671310;
/// (card:10672110)。
const CLUMSY_PUPPET: u32 = 10672110;
/// (card:10672120)。
const TIMID_PIONEER: u32 = 10672120;
/// (card:10672310)。
const COMMON_BLUEPRINT: u32 = 10672310;
/// (card:10673110)。
const FOOLISH_WEAPON: u32 = 10673110;
/// (card:10673310)。
const VILE_AXE: u32 = 10673310;
/// (card:10674110)。
const KAMISHIRA: u32 = 10674110;
/// (card:10674120)。
const ANCIENT_AXE_YOGZENTA: u32 = 10674120;
/// (card:10771110)。
const EDGY_MASTER: u32 = 10771110;
/// (card:10771120)。
const DOPE_DANCER: u32 = 10771120;
/// (card:10771310)。
const STREET_RUN: u32 = 10771310;
/// (card:10772110)。
const CHILL_SKATER: u32 = 10772110;
/// (card:10772120)。
const BOLD_PAINTER: u32 = 10772120;
/// (card:10772310)。
const FLASH_BLINK: u32 = 10772310;
/// (card:10773110)。
const WILD_CASTER: u32 = 10773110;
/// (card:10773310)。
const TELEPORT_SLASH: u32 = 10773310;
/// (card:10774110)。
const SCARLET: u32 = 10774110;
/// (card:10774120)。
const MIU: u32 = 10774120;
/// (card:10844120)。
const LUMIORE: u32 = 10844120;
/// (card:10852120)。
const MARSHA: u32 = 10852120;
/// (card:10871110)。
const KRATOS: u32 = 10871110;
/// (card:10871120)。
const RIONA: u32 = 10871120;
/// (card:10871130)。
const ZIRK: u32 = 10871130;
/// (card:10872110)。
const LEYLA: u32 = 10872110;
/// (card:10872120)。
const LAZULI: u32 = 10872120;
/// (card:10872310)。
const UNTAINTED_DAYS: u32 = 10872310;
/// (card:10873110)。
const RECIPROCATE_MIRIAM: u32 = 10873110;
/// (card:10873310)。
const CUT_OPEN: u32 = 10873310;
/// (card:10874110)。
const ASHLEY_AND_LYDIA: u32 = 10874110;
/// (card:10874120)。
const SENPAI_ACE: u32 = 10874120;
/// (card:10901110)。
const JAILER: u32 = 10901110;
/// (card:10971110)。
const RUSTED_ROOKIE: u32 = 10971110;
/// (card:10971120)。
const TWIN_DRONE_GIRL: u32 = 10971120;
/// (card:10971310)。
const DIMENSIONAL_SELECTION: u32 = 10971310;
/// (card:10972110)。
const POLISHED_BODYGUARD: u32 = 10972110;
/// (card:10972120)。
const KNIFE_STRINGER: u32 = 10972120;
/// (card:10972310)。
const EXILE: u32 = 10972310;
/// (card:10973110)。
const IRON_CONFIDANT: u32 = 10973110;
/// (card:10973310)。
const HAKUGA_PHOSPHOR: u32 = 10973310;
/// (card:10974110)。
const CUTTHROAT: u32 = 10974110;
/// (card:10974112)。
const CUTTHROAT_CREST: u32 = 10974112;
/// (card:10974120)。
const EYES_EDEN: u32 = 10974120;
/// (card:90071110)。
const PUPPET: u32 = 90071110;
/// (card:90071120)。
const IMPROVED_PUPPET: u32 = 90071120;
/// (card:90071130)。
const ANALYZE_ARTIFACT: u32 = 90071130;
/// (card:90071140)。
const ANCIENT_ARTIFACT: u32 = 90071140;
/// (card:90071150)。
const MYSTIC_ARTIFACT: u32 = 90071150;
/// (card:90071160)。
const RADIANT_ARTIFACT: u32 = 90071160;
/// (card:90071210)。
const FUTURE_CORE: u32 = 90071210;
/// (card:90071220)。
const PAST_CORE: u32 = 90071220;
/// (card:90072110)。
const ATTACK_ARTIFACT: u32 = 90072110;
/// (card:90072120)。
const CASTLE_ARTIFACT: u32 = 90072120;
/// (card:90072130)。
const DOLL_SLAUGHTER: u32 = 90072130;
/// (card:90073110)。
const DESTROY_ARTIFACT_ALPHA: u32 = 90073110;
/// (card:90073120)。
const DESTROY_ARTIFACT_BETA: u32 = 90073120;
/// (card:90073130)。
const DESTROY_ARTIFACT_GAMMA: u32 = 90073130;
/// (card:90074110)。
const OMEGA: u32 = 90074110;
/// (card:90074120)。
const LOID: u32 = 90074120;
/// (card:90074130)。
const VICTORIA: u32 = 90074130;
/// (card:90074140)。
const IMARI_GOBLIN: u32 = 90074140;
/// (card:90074150)。
const FIRING_PIN_JAILER: u32 = 90074150;
/// (card:90074210)。
const WHITE_CHAPTER: u32 = 90074210;
/// (card:90074220)。
const BLACK_CHAPTER: u32 = 90074220;
/// (card:90074310)。
const SOUL_SOLO: u32 = 90074310;
/// (card:90074320)。
const HEAVENLY_AXE_ABYSS: u32 = 90074320;
/// (card:11071110)。
const OBLIVIATION_BUTLER: u32 = 11071110;
/// (card:11071120)。
const OTHERWORLD_VISITOR: u32 = 11071120;
/// (card:11071310)。
const ASSEMBLY_FAILURE: u32 = 11071310;
/// (card:11072110)。
const OBLIVIATION_CAPITALIST: u32 = 11072110;
/// (card:11072120)。
const LAUNCHER_CAT: u32 = 11072120;
/// (card:11072310)。
const DESTRUCTION_ARM: u32 = 11072310;
/// (card:11073110)。
const OBLIVIATION_GENTLEMAN: u32 = 11073110;
/// (card:11073310)。
const CRUELEST_CONTAINMENT: u32 = 11073310;
/// (card:11074110)。
const OBLIVIATION_RAMPAGE: u32 = 11074110;
/// (card:11074120)。
const DIMENSION_STRANGER: u32 = 11074120;
/// (card:11074122)。
const DIMENSION_STRANGER_CREST: u32 = 11074122;
/// (card:90001210)。
const CLUE: u32 = 90001210;
/// (card:11171110)。
const FESTIVAL_PUP: u32 = 11171110;
/// (card:11171120)。
const RESTING_MECHANIC: u32 = 11171120;
/// (card:11171310)。
const EXCAVATION: u32 = 11171310;
/// (card:11172110)。
const PUPPETEER: u32 = 11172110;
/// (card:11172120)。
const DEVOTION_JASPER: u32 = 11172120;
/// (card:11172310)。
const PUPPET_PRODUCTION: u32 = 11172310;
/// (card:11173110)。
const PLEASURE_LAZULI: u32 = 11173110;
/// (card:11173310)。
const SHOPPING: u32 = 11173310;
/// (card:11174110)。
const WINTRY_ORCHIS: u32 = 11174110;
/// (card:11174112)。
const WINTRY_CREST: u32 = 11174112;
/// (card:11174120)。
const STILL_VESHA: u32 = 11174120;
/// (card:90001130)。
const SNOW_KNIGHT: u32 = 90001130;

/// テストの盤面。`Default` はターン10・最大PP10（EP 2・SEP 2）。
pub(super) struct Setup {
    /// 手札。先頭から `test_id(hand_id_base + i)` を割り当てる。
    pub hand: Vec<u32>,
    /// 今のPP。
    pub pp: u8,
    /// 最大PP。
    pub max_pp: u8,
    pub turns_taken: u32,
    pub ep: u8,
    pub sep: u8,
    pub seed: u64,
    pub deck: u32,
    pub hand_id_base: u32,
    pub build: bool,
    pub clear: bool,
}

/// 超進化が解禁される先攻のターン数 [rule:evolve.super-unlock]。
const SUPER_EVOLVE_TURN: u8 = 7;

impl Default for Setup {
    fn default() -> Self {
        Self {
            hand: Vec::new(),
            pp: 10,
            max_pp: 10,
            turns_taken: 10,
            ep: 2,
            sep: 2,
            seed: 42,
            deck: common::QUICKBLADER,
            hand_id_base: 900,
            build: false,
            clear: false,
        }
    }
}

impl Setup {
    /// 手札 `hand`、`pp` PPの盤面。
    /// ターン数は `pp` に合わせる（自分のターンNの最大PPはN）。
    /// EP・SEPは `Game::new` のまま。
    pub(super) fn new(hand: &[u32], pp: u8) -> Self {
        Self {
            hand: hand.to_vec(),
            pp,
            max_pp: pp,
            turns_taken: u32::from(pp),
            ..Default::default()
        }
    }

    /// 進化できる盤面。
    /// ターン数は `pp` と超進化の解禁ターンの大きい方、最大PPはそのターン数。
    /// 今のPPは `pp`。
    /// EP 2・SEP 1。
    /// 両者の場・墓場・クレストは空。
    pub(super) fn evolvable(hand: &[u32], pp: u8) -> Self {
        let turns = pp.max(SUPER_EVOLVE_TURN);
        Self {
            turns_taken: u32::from(turns),
            max_pp: turns,
            ep: 2,
            sep: 1,
            clear: true,
            ..Self::new(hand, pp)
        }
    }

    /// デッキと seed を決めた盤面。ターン数10・PP 10。
    pub(super) fn with_deck(hand: &[u32], deck: u32, seed: u64) -> Self {
        Self {
            turns_taken: 10,
            pp: 10,
            deck,
            seed,
            hand_id_base: 500,
            build: true,
            ..Self::new(hand, 10)
        }
    }
}

/// `spec` の手札・PP・ターン数にして、`spec.clear` なら両者の場・墓場・クレストを空にする。
pub(super) fn setup(db: &CardDb, spec: &Setup) -> Game {
    let mut g = if spec.build {
        common::build_game(
            db,
            [
                common::deck(spec.deck, 40),
                common::deck(common::QUICKBLADER, 40),
            ],
            spec.seed,
        )
    } else {
        common::init_game(db)
    };
    if spec.clear {
        for seat in [Seat::First, Seat::Second] {
            let p = common::player_mut(&mut g, seat);
            p.hand.clear();
            p.board.clear();
            p.cemetery = 0;
            p.cards_sent_to_cemetery = 0;
            p.banished.clear();
            p.leader_area.crests.clear();
        }
    }
    let me = common::player_mut(&mut g, Seat::First);
    me.hand = spec
        .hand
        .iter()
        .enumerate()
        .map(|(i, &c)| common::make_hand_card(spec.hand_id_base + i as u32, c))
        .collect();
    me.max_pp = spec.max_pp;
    me.pp = spec.pp;
    me.turns_taken = spec.turns_taken;
    me.ep = spec.ep;
    me.sep = spec.sep;
    if spec.clear {
        let op = common::player_mut(&mut g, Seat::Second);
        op.max_pp = spec.max_pp;
        op.turns_taken = spec.turns_taken;
        op.sep = spec.sep;
    }
    g
}

/// 手札に `card` を加える。
pub(super) fn give_hand(game: &mut Game, card: u32) {
    let p1 = common::player_mut(game, Seat::First);
    let id = 100 + p1.hand.len() as u32;
    p1.hand.push(common::make_hand_card(id, card));
}

/// 先攻のターン数を `turn` にし、最大PPをそのターン数（10まで）に揃える。今のPPは最大PPまで下げる。
pub(super) fn set_turn(game: &mut Game, turn: u32) {
    let p = common::player_mut(game, Seat::First);
    p.turns_taken = turn;
    p.max_pp = u8::try_from(turn.min(10)).unwrap_or(10);
    p.pp = p.pp.min(p.max_pp);
}
/// キーワードを持たないフォロワー。
pub(super) fn unit(id: u32, card: u32, atk: i32, life: i32, entered_turn: u32) -> Unit {
    unit_with_tribes(
        id,
        card,
        atk,
        life,
        entered_turn,
        cardsim_core::Tribes::NONE,
    )
}

pub(super) fn unit_with_tribes(
    id: u32,
    card: u32,
    atk: i32,
    life: i32,
    entered_turn: u32,
    tribes: cardsim_core::Tribes,
) -> Unit {
    common::make_unit_with_tribes(
        id,
        card,
        CardKind::Follower,
        atk,
        life,
        Keywords::NONE,
        entered_turn,
        tribes,
    )
}

/// 前のターンから場にいるアミュレット。
pub(super) fn amulet(id: u32, card: u32) -> Unit {
    amulet_with_tribes(id, card, cardsim_core::Tribes::NONE)
}

pub(super) fn amulet_with_tribes(id: u32, card: u32, tribes: cardsim_core::Tribes) -> Unit {
    common::make_unit_with_tribes(id, card, CardKind::Amulet, 0, 0, Keywords::NONE, 0, tribes)
}

/// カードデータどおりのユニットを前のターンから場に置く（【カウントダウン】もデータから）。
pub(super) fn board_card(db: &CardDb, id: u32, card: u32) -> Unit {
    let def = db.get(CardId::new(card));
    let mut u = common::make_unit_with_tribes(
        id,
        card,
        def.kind,
        def.atk,
        def.life,
        def.marks(),
        0,
        def.tribes,
    );
    u.countdown = def.countdown;
    u
}

/// `seat` の場にフォロワーを出す。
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
    let entered_turn = match seat {
        Seat::First => 0,
        Seat::Second => 1,
    };
    let u = common::make_unit_with_tribes(
        id,
        card,
        CardKind::Follower,
        atk,
        life,
        Keywords::NONE,
        entered_turn,
        tribes,
    );
    common::player_mut(game, seat).board.push(u);
}

/// 手札のカードIDの並び。
pub(super) fn hand_ids(g: &Game, seat: Seat) -> Vec<u32> {
    g.player(seat).hand.iter().map(|h| h.card().raw()).collect()
}

/// 場のカードIDの並び。
pub(super) fn board_ids(g: &Game, seat: Seat) -> Vec<u32> {
    g.player(seat).board.iter().map(|u| u.card.raw()).collect()
}

/// 手札にある `card` の位置。
pub(super) fn hand_index(g: &Game, card: u32) -> usize {
    g.player(Seat::First)
        .hand
        .iter()
        .position(|h| h.card() == CardId::new(card))
        .unwrap_or_else(|| panic!("card {card} is not in the hand"))
}

/// 行動を進める。
pub(super) fn step(g: &mut Game, db: &CardDb, action: Action) {
    g.step(db, action)
        .unwrap_or_else(|e| panic!("step {action:?}: {e:?}"));
}

/// 手札の `card` をプレイする。
pub(super) fn play(g: &mut Game, db: &CardDb, card: u32) {
    let hand = hand_index(g, card);
    step(g, db, Action::Play { hand });
}

/// `pick` を選ぶ。
pub(super) fn choose(g: &mut Game, db: &CardDb, pick: Pick) {
    step(g, db, Action::Choose(pick));
}

/// ターンを終える。
pub(super) fn end_turn(g: &mut Game, db: &CardDb) {
    step(g, db, Action::EndTurn);
}

/// 攻撃して交戦で相打ちになる。
pub(super) fn attack_follower(g: &mut Game, db: &CardDb, attacker: usize, target: usize) {
    g.step(
        db,
        Action::Attack {
            attacker,
            target: Target::Follower(target),
        },
    )
    .unwrap();
}

/// クレストを作る。
pub(super) fn crest(card: u32, countdown: u8) -> Crest {
    Crest {
        id: test_id(800),
        card: CardId::new(card),
        countdown: Some(countdown),
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }
}

/// クレストをリーダーエリアに置く。
pub(super) fn push_crest(g: &mut Game, seat: Seat, card: u32, countdown: Option<u8>) {
    let p = common::player_mut(g, seat);
    let id = test_id(9000 + p.leader_area.crests.len() as u32);
    p.leader_area.crests.push(Crest {
        id,
        card: CardId::new(card),
        countdown,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    });
}

/// 選択が終わるまで、合法な手のうち最初の `Action::Choose` を選び続ける。
/// 2枚選ぶ枠は2回選ぶ。
/// 選んだカードは候補から外れるが、場・手札の番号は詰まらない。
pub(super) fn choose_first(g: &mut Game, db: &CardDb) {
    while g.phase == Phase::Choosing(Seat::First) {
        let pick = g
            .legal_actions(db)
            .into_iter()
            .find(|a| matches!(a, Action::Choose(_)))
            .expect("a pick");
        g.step(db, pick).expect("choose");
    }
}

/// 手札の `target` に手札の `materials` を融合し、選び終える。
pub(super) fn fuse(g: &mut Game, db: &CardDb, target: usize, materials: &[usize]) {
    g.step(db, Action::Fuse { hand: target }).expect("fuse");
    for &m in materials {
        g.step(db, Action::Choose(Pick::Hand(m))).expect("material");
    }
    if g.legal_actions(db).contains(&Action::Choose(Pick::Done)) {
        g.step(db, Action::Choose(Pick::Done)).unwrap();
    }
}

/// カードIDの並びからデッキを作る。IDは `Game::alloc_id` で振る。
pub(super) fn deck_from(game: &mut Game, cards: &[u32]) -> Vec<ReserveCard> {
    cards.iter().map(|&c| common::deck_card(game, c)).collect()
}

/// 素材n枚でたどる順番の数（非空の組すべての順列 = Σ_{k=1..n} P(n,k)）。
pub(super) fn order_count(n: usize) -> usize {
    (1..=n).map(|k| (n - k + 1..=n).product::<usize>()).sum()
}

/// `items` の順列。
pub(super) fn permutations(items: &[usize]) -> Vec<Vec<usize>> {
    if items.is_empty() {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for (i, &first) in items.iter().enumerate() {
        let mut rest = items.to_vec();
        rest.remove(i);
        for tail in permutations(&rest) {
            out.push(std::iter::once(first).chain(tail).collect());
        }
    }
    out
}

/// 非空の組すべてを、すべての順番で選ぶ列。
pub(super) fn all_orders(candidates: &[usize]) -> Vec<Vec<usize>> {
    (1..1usize << candidates.len())
        .flat_map(|mask| {
            let subset: Vec<usize> = (0..candidates.len())
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| candidates[i])
                .collect();
            permutations(&subset)
        })
        .collect()
}

/// `order` の順番で素材を選んだときに `picked` に入るのと同じ `InstanceId` の並びを書き込む。
/// 確定した後の盤面を返す。
/// 合法かどうかは確かめない。
pub(super) fn settle(db: &CardDb, hand: &[u32], fuser: usize, order: &[usize]) -> Game {
    let mut g = setup(db, &Setup::new(hand, 10));
    g.step(db, Action::Fuse { hand: fuser }).expect("fuse");
    // 枠に直接書き込むと選択が記録されないので、先に封を解く。
    g.detach_with_seed(0);
    let ids: Vec<InstanceId> = order
        .iter()
        .map(|&i| g.player(Seat::First).hand[i].id)
        .collect();
    let slot = g
        .pending
        .as_mut()
        .expect("choosing")
        .slots
        .first_mut()
        .expect("a material slot");
    slot.picked = ids;
    g.step(db, Action::Choose(Pick::Done)).expect("done");
    assert_eq!(g.phase, Phase::Main(Seat::First), "{order:?}");
    assert!(g.pending.is_none(), "{order:?}");
    g
}

/// 正規化した順番（手札の番号の小さい順）で、合法手だけで選ぶ。
pub(super) fn settle_normalized(db: &CardDb, hand: &[u32], fuser: usize, subset: &[usize]) -> Game {
    let mut g = setup(db, &Setup::new(hand, 10));
    g.step(db, Action::Fuse { hand: fuser }).expect("fuse");
    // 乱数生成器の状態を `settle` とそろえる。
    g.detach_with_seed(0);
    for &i in subset {
        assert!(
            g.legal_actions(db).contains(&Action::Choose(Pick::Hand(i))),
            "{subset:?}: hand {i} is not legal (missed)"
        );
        g.step(db, Action::Choose(Pick::Hand(i))).expect("material");
    }
    if g.phase == Phase::Choosing(Seat::First) {
        assert!(
            g.legal_actions(db).contains(&Action::Choose(Pick::Done)),
            "{subset:?}: cannot finish choosing"
        );
        g.step(db, Action::Choose(Pick::Done)).expect("done");
    }
    assert!(g.pending.is_none());
    g
}

/// 組ごとの確定後の盤面。
/// すべての順番（`picked` に直書き）と正規化した順番（合法手）の両方で盤面を作り、同じ組なら同じ盤面（`==` と `state_hash`）になることを確かめる。
pub(super) fn boards_by_subset(
    db: &CardDb,
    hand: &[u32],
    fuser: usize,
    candidates: &[usize],
) -> BTreeMap<Vec<usize>, Game> {
    let orders = all_orders(candidates);
    assert_eq!(
        orders.len(),
        order_count(candidates.len()),
        "tries every order ({} materials)",
        candidates.len()
    );
    let mut boards: BTreeMap<Vec<usize>, Game> = BTreeMap::new();
    let mut counts: BTreeMap<Vec<usize>, usize> = BTreeMap::new();
    for order in &orders {
        let settled = settle(db, hand, fuser, order);
        let mut key = order.clone();
        key.sort_unstable();
        match boards.get(&key) {
            Some(first) => {
                assert_eq!(
                    &settled, first,
                    "{order:?}: the board changes with the order"
                );
                assert_eq!(settled.state_hash(), first.state_hash(), "{order:?}");
            }
            None => {
                boards.insert(key.clone(), settled);
            }
        }
        *counts.entry(key).or_default() += 1;
    }
    assert_eq!(boards.len(), (1usize << candidates.len()) - 1);
    for (key, n) in &counts {
        assert_eq!(
            *n,
            (1..=key.len()).product::<usize>(),
            "{key:?}: every order of the subset is present"
        );
    }
    // 正規化した順番でも、すべての組がすべての順番で作った盤面と同じになる。
    let mut reached = 0;
    for mask in 1..1usize << candidates.len() {
        let subset: Vec<usize> = (0..candidates.len())
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| candidates[i])
            .collect();
        let g = settle_normalized(db, hand, fuser, &subset);
        let first = boards.get(&subset).expect("reach every subset");
        assert_eq!(&g, first, "{subset:?}: the same board after normalization");
        assert_eq!(g.state_hash(), first.state_hash(), "{subset:?}");
        reached += 1;
    }
    assert_eq!(reached, boards.len());
    boards
}

/// 選べる `Pick` の一覧。
pub(super) fn legal_choices(g: &Game, db: &CardDb) -> Vec<Pick> {
    g.legal_actions(db)
        .into_iter()
        .filter_map(|a| match a {
            Action::Choose(p) => Some(p),
            _ => None,
        })
        .collect()
}

/// 選択肢の前後で比べる値。先攻のリーダーのライフ、場の先頭の攻撃力、手札の先頭のコスト変更のうち先攻のターン終了時に切れる分。
pub(super) fn slow_option_signature(g: &Game) -> (i32, i32, i32) {
    let p = g.player(Seat::First);
    let atk = p.board.first().map_or(0, |u| u.atk);
    let temp = p
        .hand
        .first()
        .map_or(0, |h| h.state().cost.until(Seat::First));
    (p.life, atk, temp)
}

/// `Setup::evolvable` は、ターン数を超進化の解禁ターンまで上げ、最大PPをそのターン数にする。
/// 今のPPは渡した値のまま（テストがそのPPでカードをプレイできる）。
#[test]
fn the_evolvable_setup_keeps_the_turn_and_the_max_pp_in_step() {
    let db = common::card_db();
    for pp in 0..=10u8 {
        let g = setup(&db, &Setup::evolvable(&[], pp));
        let turn = pp.max(SUPER_EVOLVE_TURN);
        let me = g.player(Seat::First);
        assert_eq!(me.turns_taken, u32::from(turn), "pp {pp}");
        assert_eq!(me.max_pp, turn, "pp {pp}");
        assert_eq!(me.pp, pp, "pp {pp}");
        let op = g.player(Seat::Second);
        assert_eq!(op.turns_taken, u32::from(turn), "pp {pp}");
        assert_eq!(op.max_pp, turn, "pp {pp}");
    }
}

/// `set_turn` は、ターン数と最大PPを揃え、今のPPを最大PP以下にする。
#[test]
fn set_turn_keeps_the_turn_and_the_max_pp_in_step() {
    let db = common::card_db();
    for turn in 1..=15u32 {
        let mut g = setup(&db, &Setup::new(&[], 10));
        set_turn(&mut g, turn);
        let me = g.player(Seat::First);
        assert_eq!(me.turns_taken, turn, "turn {turn}");
        assert_eq!(
            me.max_pp,
            u8::try_from(turn.min(10)).unwrap(),
            "turn {turn}"
        );
        assert!(me.pp <= me.max_pp, "turn {turn}");
    }
}
