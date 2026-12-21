//! ゲームの状態。このモジュールの型はすべて単なるデータなので `Game::clone` は安く、同じ seed と行動の列から作ったゲームは等しい。

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;

use core::ops::BitOr;

use crate::card::{CardDb, CardDef, CardId, CardKind, Keywords, Tribes};
use crate::deck::Deck;
use crate::effect::{
    AbilityHome, ChoiceFilter, Event, EvolutionKind, EvolutionMethod, PlayFacts, Rewrite, Trigger,
    TurnSide, WatchEvent, Zone,
};
use crate::enact::{Enactment, PendingDraft};
use crate::moments::MomentLog;
use crate::occurrence::{EnterSpec, Occurrence};
use crate::random::{GameRng, GivenValues, RandomValue};
use crate::tally::Tally;
use crate::timed::Timed;
use crate::trace::{GroupRef, History, SeatSet};

pub const START_LIFE: i32 = 20;
pub const MAX_PP: u8 = 10;
pub const MAX_HAND: usize = 9;
pub const MAX_BOARD: usize = 5;
pub const OPENING_HAND: usize = 4;
pub const START_EP: u8 = 2;
pub const START_SEP: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Seat {
    First,
    Second,
}

impl Seat {
    pub const fn index(self) -> usize {
        match self {
            Seat::First => 0,
            Seat::Second => 1,
        }
    }

    #[must_use]
    pub const fn other(self) -> Seat {
        match self {
            Seat::First => Seat::Second,
            Seat::Second => Seat::First,
        }
    }
}

/// 個体（`ReserveCard`・`Unit`・`Crest`）の同一性。作られてから、隠れた領域と公開の領域の境目をまたぐまで続く。
/// 初期リストのIDはカードIDの順に振るので、数値化はIDの値を出さない。コンピュータは値の大小や並びを手の判断に使わない。
///
/// 予約の値は [`InstanceId::NONE`] と [`InstanceId::HAND_COPY`] の2つで、どちらも個体を指さない。
/// `Game::alloc_id` は `HAND_COPY` より小さい値だけを振り、その上限を `assert!` で確かめる。
/// 持ち主だけが知る変身のIDは [`InstanceId::hidden_base`] から上を `Game::alloc_hidden_id` が席ごとに振る。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceId(pub u32);

impl InstanceId {
    /// どの個体も指さない値。`Option` にすると `Unit` が8バイト増える。
    pub const NONE: Self = Self(u32::MAX);
    /// 手札のカードのコピーとして場に出たユニットの `Unit::copy_source`。元の手札の個体は相手に見えない。
    pub const HAND_COPY: Self = Self(u32::MAX - 1);
    /// 持ち主だけが知る変身の新しい個体のIDの、席ごとの始まり。公開のIDに飛びを作らない。
    pub const fn hidden_base(seat: Seat) -> u32 {
        (1 + seat.index() as u32) << 30
    }

    /// 持ち主だけが知る変身の新しい個体か。
    pub const fn is_hidden_alloc(self) -> bool {
        self.0 >= Self::hidden_base(Seat::First) && self.0 < Self::HAND_COPY.0
    }

    /// 持ち主だけが知る変身の新しい個体の持ち主。
    pub const fn hidden_owner(self) -> Option<Seat> {
        if !self.is_hidden_alloc() {
            None
        } else if self.0 >= Self::hidden_base(Seat::Second) {
            Some(Seat::Second)
        } else {
            Some(Seat::First)
        }
    }
}

/// 両プレイヤーの手札・デッキ・場・クレストを通して同じIDが2つあること。`Game::check_instance_ids` が返す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DuplicateInstanceId {
    /// 重なったID。
    pub id: InstanceId,
    /// 後から見つかった領域。
    pub zone: &'static str,
    /// 先に見つかった領域。
    pub first: &'static str,
}

impl core::fmt::Display for DuplicateInstanceId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "id {:?} appears in {} and {}",
            self.id, self.zone, self.first
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Evolution {
    None,
    Evolved,
    SuperEvolved,
}

/// 印刷された能力のうち、まだ持っているもの。ビット `i` = `CardDef::abilities[i]`。
///
/// 「【ラストワード】を失う」「能力すべてを失う」は文面どおり"その時点で持っている"能力を失うので、能力はフラグではなく集合で持つ [rule:grant.lose-lastword]。
/// 場のカードは場に出たときにそのカードの能力の数だけビットを立て、失う効果処理が0にする。
/// 外から見えるのは `Unit::abilities`（ビットの立った印刷の能力と与えられたテキストの連結）だけ。
///
/// ビットの幅は16。カードの能力の数がこれを超えないことはテストで担保する。幅を広げるのはそのテストが落ちたとき。
///
/// 手札とデッキのカードは、まだ何も失っていないので [`Held::ALL`]。場に出るときにそのカードの能力の数へ切り詰める（`Game::fresh_unit`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Held(u16);

impl Held {
    /// ビットの数。
    pub const WIDTH: usize = u16::BITS as usize;
    /// 何も失っていない。
    pub const ALL: Self = Self(u16::MAX);
    /// 1つも持っていない（「能力すべてを失う」の後）。
    pub const NONE: Self = Self(0);

    /// `def` が印刷している能力の数だけ1のビット集合。
    pub fn of(def: &CardDef) -> Self {
        Self(((1u32 << def.abilities.len().min(Self::WIDTH)) - 1) as u16)
    }

    /// `card` に印刷された【ラストワード】のビット集合。ラストワードを失うときに消すビットを表す。
    /// `AbilityHome::Faith`・`Granted` の雛形はカードの能力として働かないので数えない。
    pub fn of_last_words(db: &CardDb, card: CardId) -> Self {
        db.get(card)
            .card_abilities()
            .filter(|(_, ability)| ability.trigger.is_last_words())
            .fold(Self::NONE, |held, (ai, _)| held.union(Self::bit(ai)))
    }

    /// 能力 `ability`（`CardDef::abilities` の番号）のビットだけ。幅を超える番号は0（カードの能力の数が幅を超えないことはテストが担保）。
    pub const fn bit(ability: usize) -> Self {
        if ability < Self::WIDTH {
            Self(1 << ability)
        } else {
            Self::NONE
        }
    }

    /// 能力 `ability` をまだ持っている。
    pub const fn holds(self, ability: usize) -> bool {
        self.0 & Self::bit(ability).0 != 0
    }

    /// 1つも持っていない。
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// `db` の `card` が印刷している能力のうち、この集合のビットが立っているもの（番号の順）を `(能力を持つカード, 番号, トリガー)` のイテレータで返す。
    /// 能力を読むAPIはこれを通す。
    /// `AbilityHome::Faith`・`Granted` の雛形はカードの能力として働かない（`CardDef::card_abilities`）。
    pub fn printed(
        self,
        db: &CardDb,
        card: CardId,
    ) -> impl Iterator<Item = (CardId, u8, Trigger)> + '_ {
        db.get(card)
            .abilities
            .iter()
            .enumerate()
            .filter(move |(ai, ability)| self.holds(*ai) && ability.home == AbilityHome::Card)
            .map(move |(ai, ability)| (card, ai as u8, ability.trigger))
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// `other` のビットを落とす。
    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

impl core::ops::BitAnd for Held {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

/// ユニットが場で受けた能力の喪失。後のものが前のものを含む。手札で受けた喪失は含まない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BoardLoss {
    #[default]
    None,
    LastWords,
    All,
}

/// 控えの札：手札かデッキで待っているカード。
/// カードにかかった変化（ステータス・キーワード・コスト・融合…）は、デッキ・手札間を往復してもカードと一緒に残る [rule:hand-to-deck.keeps]。
/// 名前は誰に見えるかとは無関係。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReserveCard {
    /// 手札とデッキでの同一性。すべての個体が作られたときに一意のIDを持つ。
    /// 手札とデッキの間を移っても保つので、処理待ちの【スペルブースト時】がそこで見つけられる。
    pub id: InstanceId,
    pub card: CardId,
    /// このカードにかかった変化。
    pub state: ReserveState,
}

/// 控えの札の可変状態。状態だけを独立に演算できるように、個体の識別とカード定義を含めない。
///
/// 順序は欄の宣言の順の辞書順。山札のカードを中身で並べる決まった順に使う。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReserveState {
    /// 手札にある間に受けたステータスの変化。プレイすれば場に持ち込む。見ている側はこの変化をこのカードのものと分かる。
    pub atk_mod: i32,
    pub life_mod: i32,
    /// カードがデッキにある間に受けたステータスの変化（デッキのフォロワー全体への+1/+1と、デッキのカード1枚を名指しした変化）：`ReserveState::buff_in_deck` を参照。
    /// 見ている側はどのデッキのカードが受けたか分からない。引いた後も残す（見ている側は、どのカードを引いたかも分からない）。
    /// `i16` にして控えの札の大きさを抑える。デッキ全体のバフは+1/+1。
    pub deck_atk_mod: i16,
    pub deck_life_mod: i16,
    /// 印刷のコストに加える永続の分と期限の席ごとの分 [rule:grant.expiry-seat]。
    /// [`ReserveCard::cost`] を参照。
    pub cost: Timed<i32>,
    /// このカードがデッキにある間に働いた、デッキ全体のコストを半分にする効果の回数。
    /// [`deck_card_cost`] を参照。
    pub deck_halvings: u8,
    /// このカードがデッキにある間に受けた、条件に適合するデッキ内カードのコストの±nの変化（(card:10334120)）。
    /// 半分にした回数の上に乗り、後から半分にする効果が働いたときは、半分にした後の値に合わせて計算し直す（`Effect::ModifyDeckCosts`）。
    /// デッキで何も受けなかったカードでは0。
    pub deck_cost_add: i8,
    /// 印刷された能力のうち、このカードがまだ持っているもの。
    /// 手札で「【ラストワード】を失う」を受けたカードは、場に出たときにそのビットが0のまま出る（[`Held`]）。
    pub held: Held,
    /// このカードが手札にある間の、このプレイヤーのフォロワーの進化の回数（【奥義】）。
    pub evolutions_seen: u8,
    /// 「スペルブーストした回数」。手札とデッキで持ち越す [rule:hand-to-deck.keeps] [rule:spellboost.x-from-count]。
    /// 場に出ると失われ、場から手札に戻ると新しいカードなので0から。
    pub spellboosts: u8,
    /// ここまでにこのカードに融合したカード、融合した順（「これに【融合】した種類」）。
    pub fused: Vec<CardId>,
    /// 手札・デッキにある間にこのカードに与えられたテキスト（「それは…「【ラストワード】…」を持つ」、(card:10272310)）。
    /// 要素は (与えたカード, その能力の番号) で、場のユニットに持ち込む。
    /// ほかのカードでは Box にして空にしておくので、3ワードではなく1ワードで済む（`sizes.rs` のテストが大きさを確かめる）。
    pub granted: Option<Box<Vec<(CardId, u8)>>>,
    /// 手札・デッキにある間に与えられたキーワード（加えたカードへの「それは【突進】を持つ」）。場に持ち込む。
    pub keywords: Keywords,
    /// このカードに最後に【融合】した通しのターン番号（0 = 無し）：1ターンに1回 [rule:fusion.in-hand-once]。
    /// 変身したカードは新しいカードなので、もう一度融合できる [rule:fusion.again-after-transform]。
    pub fused_turn: u32,
}

impl Default for ReserveState {
    /// 何も受けていない状態。`held` は何も失っていない [`Held::ALL`]。
    fn default() -> Self {
        Self {
            atk_mod: 0,
            life_mod: 0,
            deck_atk_mod: 0,
            deck_life_mod: 0,
            cost: Timed::new(),
            deck_halvings: 0,
            deck_cost_add: 0,
            held: Held::ALL,
            evolutions_seen: 0,
            spellboosts: 0,
            fused: Vec::new(),
            granted: None,
            keywords: Keywords::NONE,
            fused_turn: 0,
        }
    }
}

/// 控えの札がある領域。適用先を選ぶのは `Game` の責任で、カードは領域を持たない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReserveZone {
    Hand,
    Deck,
}

/// 手札・デッキのカードの状態を変える操作。期限つきの変更は期限の席を持つ。
/// 記録に積むので、材料の並びは所有する。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReserveMutation {
    /// 攻撃力・体力の加算。フォロワーだけが受ける [rule:stats.holders]。デッキでは飽和させて別の欄に持つ。
    Buff {
        atk: i32,
        life: i32,
    },
    /// 手札・デッキでの増減を含めた攻撃力と体力の入れ替え。
    SwapStats,
    /// コストの永続の指定。期限つきの変更も消す [rule:stats.set-overrides]。
    SetCost(u8),
    AddCost(i8),
    /// `seat` のターン終了までのコスト指定。それまでの期限つきの変更は両方の席から消す [rule:stats.set-overrides]。
    SetCostUntil {
        n: u8,
        seat: Seat,
    },
    /// `seat` のターン終了までのコスト加算 [rule:grant.expiry-seat]。
    AddCostUntil {
        n: i8,
        seat: Seat,
    },
    /// デッキ全体のコストを半分にする効果の1回 [rule:cost.halve-deck]。
    HalveDeckCost,
    AddDeckCost(i8),
    /// デッキから手札へ移す直前：デッキ内のコストを手札の表現へ移し、半分にした回数とデッキ内の補正を解除する。
    EnterHandFromDeck,
    GrantKeywords(Keywords),
    GrantText {
        card: CardId,
        ability: u8,
    },
    LoseLastWords,
    AddEvolutions(u8),
    AddSpellboosts(u8),
    /// 素材のカード定義を順に加え、融合したターンを記録する [rule:fusion.in-hand-once]。
    Fuse {
        materials: Vec<CardId>,
        turn: u32,
    },
    /// ターンを終えた `seat` のコスト変更の箱を空にする。
    Expire {
        seat: Seat,
    },
}

/// [`ReserveCard::apply_mutation`] の結果。`Applied` は数値が変化したことではなく、対象と操作が適用可能だったことを示す。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MutationResult {
    Applied,
    NotApplicable,
}

impl ReserveCard {
    pub fn new(id: InstanceId, card: CardId) -> Self {
        Self {
            id,
            card,
            state: ReserveState::default(),
        }
    }

    /// 山札のカードを中身で並べる順：カードID、状態の順。山札は順の無い集まりなので、並べる規則は中身で決める。
    /// 同じ中身の個体どうしはこの順で等しく、個体IDで決めるかは呼ぶ側が決める。
    pub fn deck_order(&self, other: &Self) -> core::cmp::Ordering {
        self.card
            .cmp(&other.card)
            .then_with(|| self.state.cmp(&other.state))
    }

    /// `zone` にあるこのカードの可変状態へ `mutation` を適用する。カード定義はコストの計算に使う。
    pub fn apply_mutation(
        &mut self,
        db: &CardDb,
        zone: ReserveZone,
        mutation: &ReserveMutation,
    ) -> MutationResult {
        self.state.apply(db, self.card, zone, mutation)
    }

    /// 手札にある間にこのカードに与えられたテキスト、与えた順。
    pub fn granted(&self) -> &[(CardId, u8)] {
        self.state.granted()
    }

    /// 印刷された【ラストワード】を持っていたが、今は持っていない。
    /// 手札で失うのは【ラストワード】だけ（`Effect::LoseLastWords`）なので、ビットが1つでも減っていれば失ったと判定する。
    pub fn lost_last_words(&self) -> bool {
        self.state.lost_last_words()
    }

    /// 「これに【融合】した種類」：`fused` の中の同名のカードの種類。
    pub fn fused_kinds(&self) -> usize {
        self.state.fused_kinds()
    }

    /// 攻撃力の変化の合計：手札での変化とデッキにある間の変化。
    pub fn atk_mod_total(&self) -> i32 {
        self.state.atk_mod_total()
    }

    /// 体力の変化の合計：手札での変化とデッキにある間の変化。
    pub fn life_mod_total(&self) -> i32 {
        self.state.life_mod_total()
    }

    /// 現時点のコスト。負になってよい [rule:cost.negative]。
    pub fn raw_cost(&self, def: &crate::card::CardDef) -> i32 {
        self.state.raw_cost(def)
    }

    /// プレイするときに払うコスト（0より下にならない）。
    pub fn cost(&self, def: &crate::card::CardDef) -> u8 {
        self.state.cost(def)
    }
}

impl ReserveState {
    /// 手札にある間にこのカードに与えられたテキスト、与えた順。
    fn granted(&self) -> &[(CardId, u8)] {
        self.granted.as_deref().map_or(&[], |v| v.as_slice())
    }

    /// 印刷された【ラストワード】を持っていたが、今は持っていない。
    fn lost_last_words(&self) -> bool {
        self.held != Held::ALL
    }

    /// 「これに【融合】した種類」：`fused` の中の同名のカードの種類。
    fn fused_kinds(&self) -> usize {
        let mut cards = self.fused.clone();
        cards.sort_unstable();
        cards.dedup();
        cards.len()
    }

    /// 攻撃力の変化の合計：手札での変化とデッキにある間の変化。
    fn atk_mod_total(&self) -> i32 {
        self.atk_mod + i32::from(self.deck_atk_mod)
    }

    /// 体力の変化の合計：手札での変化とデッキにある間の変化。
    fn life_mod_total(&self) -> i32 {
        self.life_mod + i32::from(self.deck_life_mod)
    }

    /// 現時点のコスト。負になってよい [rule:cost.negative]。
    fn raw_cost(&self, def: &CardDef) -> i32 {
        self.cost.current(i32::from(def.cost))
    }

    /// プレイするときに払うコスト（0より下にならない）。
    fn cost(&self, def: &CardDef) -> u8 {
        self.raw_cost(def).clamp(0, i32::from(u8::MAX)) as u8
    }

    /// デッキにある間のコスト。
    /// ここまでの変化を、デッキ全体のコストを半分にする効果の回数だけ半分にし（毎回切り上げ）[rule:cost.halve-deck-round-up]。
    /// そのうえで、デッキ内カードのコストの±nの変化を足す（`deck_cost_add`。それぞれの変化はその時点のコストにかかる）。
    fn deck_cost(&self, def: &CardDef) -> u8 {
        let halved = halved_cost(
            self.raw_cost(def).clamp(0, i32::from(u8::MAX)) as u8,
            self.deck_halvings,
        );
        (i32::from(halved) + i32::from(self.deck_cost_add)).clamp(0, i32::from(u8::MAX)) as u8
    }

    /// カードがデッキにある間に受けるステータスの変化を足す：デッキのフォロワー全体への+1/+1（`Effect::BuffDeckFollowers`）と、デッキにあるカードへの `Effect::Buff`。
    /// デッキのカードのステータスを書き込む所はすべてここを通すので、どれも手札の `atk_mod` に混ざらない（手札の変化は見ている側に見え、デッキの変化は見えないので分けて持つ）。
    fn buff_in_deck(&mut self, atk: i32, life: i32) {
        let clamp = |v: i32| v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
        self.deck_atk_mod = clamp(i32::from(self.deck_atk_mod) + atk);
        self.deck_life_mod = clamp(i32::from(self.deck_life_mod) + life);
    }

    /// 手札に移すときは、デッキでの半減と補正によるコスト差を永続の分に移す。
    /// 期限つきのコスト変更やデッキで受けたステータスの変化は保つ。
    fn enter_hand_from_deck(&mut self, def: &CardDef) {
        let in_deck = self.deck_cost(def);
        let shown = self.raw_cost(def).clamp(0, i32::from(u8::MAX));
        self.cost.add(i32::from(in_deck) - shown);
        self.deck_halvings = 0;
        self.deck_cost_add = 0;
    }

    /// デッキ全体のコストを半分にする効果を1回受ける：半分にした回数を増やし、デッキ内のコストの±nの補正を、半分にした後の値に合わせて直す（[`ReserveState::deck_cost`] を参照）。
    fn halve_deck_cost(&mut self, def: &CardDef) {
        let before = self.deck_cost(def);
        self.deck_halvings = self.deck_halvings.saturating_add(1);
        let base = halved_cost(
            self.raw_cost(def).clamp(0, i32::from(u8::MAX)) as u8,
            self.deck_halvings,
        );
        let after = before.div_ceil(2);
        self.deck_cost_add = (i32::from(after) - i32::from(base))
            .clamp(i32::from(i8::MIN), i32::from(i8::MAX)) as i8;
    }

    /// 手札・デッキのカードへの「それは「…」を持つ」（`Effect::GrantText`）。
    fn grant_text(&mut self, card: CardId, ability: u8) {
        self.granted
            .get_or_insert_with(Default::default)
            .push((card, ability));
    }

    /// 印刷または付与された【ラストワード】だけを失う [rule:grant.lose-lastword]。
    fn lose_last_words(&mut self, db: &CardDb, card: CardId) {
        self.held = self.held.without(Held::of_last_words(db, card));
        let keeps = |&(c, ai): &(CardId, u8)| !granted_text_is_last_words(db, c, ai);
        if let Some(granted) = self.granted.as_mut() {
            granted.retain(keeps);
            if granted.is_empty() {
                self.granted = None;
            }
        }
    }

    fn apply(
        &mut self,
        db: &CardDb,
        card: CardId,
        zone: ReserveZone,
        mutation: &ReserveMutation,
    ) -> MutationResult {
        use MutationResult::{Applied, NotApplicable};
        let def = db.get(card);
        match *mutation {
            ReserveMutation::Buff { atk, life } => {
                if def.kind != CardKind::Follower {
                    return NotApplicable;
                }
                match zone {
                    ReserveZone::Hand => {
                        self.atk_mod += atk;
                        self.life_mod += life;
                    }
                    ReserveZone::Deck => self.buff_in_deck(atk, life),
                }
                Applied
            }
            ReserveMutation::SwapStats => {
                if def.kind != CardKind::Follower {
                    return NotApplicable;
                }
                // 手札・デッキでの増減を合算した値を入れ替える。
                // 対象の領域の増減だけを書き換え、もう一方の領域の増減は残す。
                let atk = def.atk + self.atk_mod_total();
                let life = def.life + self.life_mod_total();
                match zone {
                    ReserveZone::Hand => {
                        self.atk_mod = life - def.atk - i32::from(self.deck_atk_mod);
                        self.life_mod = atk - def.life - i32::from(self.deck_life_mod);
                    }
                    ReserveZone::Deck => {
                        let clamp =
                            |v: i32| v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                        self.deck_atk_mod = clamp(life - def.atk - self.atk_mod);
                        self.deck_life_mod = clamp(atk - def.life - self.life_mod);
                    }
                }
                Applied
            }
            ReserveMutation::SetCost(n) => {
                self.cost.set(i32::from(def.cost), i32::from(n));
                Applied
            }
            ReserveMutation::AddCost(n) => {
                self.cost.add(i32::from(n));
                Applied
            }
            ReserveMutation::SetCostUntil { n, seat } => {
                self.cost.set_until(i32::from(def.cost), seat, i32::from(n));
                Applied
            }
            ReserveMutation::AddCostUntil { n, seat } => {
                // 同じ効果を何度も受けると、その分だけ重なる [rule:cost.temp-minus-stacks]。
                self.cost.grant(seat, i32::from(n), i32::from(def.cost));
                Applied
            }
            ReserveMutation::HalveDeckCost => {
                if zone != ReserveZone::Deck {
                    return NotApplicable;
                }
                self.halve_deck_cost(def);
                Applied
            }
            ReserveMutation::AddDeckCost(n) => {
                if zone != ReserveZone::Deck {
                    return NotApplicable;
                }
                let sum = i32::from(self.deck_cost_add) + i32::from(n);
                self.deck_cost_add = sum.clamp(i32::from(i8::MIN), i32::from(i8::MAX)) as i8;
                Applied
            }
            ReserveMutation::EnterHandFromDeck => {
                if zone != ReserveZone::Deck {
                    return NotApplicable;
                }
                self.enter_hand_from_deck(def);
                Applied
            }
            ReserveMutation::GrantKeywords(kw) => {
                self.keywords = self.keywords | kw;
                Applied
            }
            ReserveMutation::GrantText {
                card: source,
                ability,
            } => {
                self.grant_text(source, ability);
                Applied
            }
            ReserveMutation::LoseLastWords => {
                if zone != ReserveZone::Hand {
                    return NotApplicable;
                }
                self.lose_last_words(db, card);
                Applied
            }
            ReserveMutation::AddEvolutions(n) => {
                if zone != ReserveZone::Hand {
                    return NotApplicable;
                }
                self.evolutions_seen = self.evolutions_seen.saturating_add(n);
                Applied
            }
            ReserveMutation::AddSpellboosts(n) => {
                if n == 0 {
                    return NotApplicable;
                }
                // 回数が上限でも、正の回数を受けたカードは能力の予約を失わない。
                self.spellboosts = self.spellboosts.saturating_add(n);
                Applied
            }
            ReserveMutation::Fuse {
                ref materials,
                turn,
            } => {
                if zone != ReserveZone::Hand {
                    return NotApplicable;
                }
                self.fused.extend(materials.iter().copied());
                self.fused_turn = turn;
                Applied
            }
            ReserveMutation::Expire { seat } => {
                self.cost.end_turn(seat);
                Applied
            }
        }
    }
}

/// デッキ全体のコストを半分にする効果を `halvings` 回受けたカードのコスト（切り上げ） [rule:cost.halve-deck-round-up] [rule:cost.halve-deck]。
/// コスト1は1のままなので、何も変わらなくなればすぐ止める。
fn halved_cost(cost: u8, halvings: u8) -> u8 {
    let mut c = cost;
    for _ in 0..halvings {
        if c <= 1 {
            break;
        }
        c = c.div_ceil(2);
    }
    c
}

/// デッキにある間のカードのコスト。
/// ここまでの変化を、そのカードに働いたデッキ全体のコストを半分にする効果の回数だけ半分にし（毎回切り上げ） [rule:cost.halve-deck]。
/// そのうえで、そのカードに働いたデッキ内カードのコストの±nの変化を足す（`deck_cost_add`。それぞれの変化はその時点のコストにかかる）。
/// 後からデッキに入れたカードは半分にされた回数を持たないので、半分にならない 《FAQ:zwgbp__vnn》。
pub fn deck_card_cost(card: &ReserveCard, def: &crate::card::CardDef) -> u8 {
    card.state.deck_cost(def)
}

/// 場のフォロワーかアミュレット。場の並びは出た順なので、0番がその側で最も古いカード [rule:order.board]。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Unit {
    pub id: InstanceId,
    pub card: CardId,
    pub kind: CardKind,
    /// 現在の攻撃力。`atk_parts` から作る写し。
    /// 負の値も保持し、ダメージ計算と表示では0未満を0にする [rule:stats.negative-attack]。
    pub atk: i32,
    pub life: i32,
    pub max_life: i32,
    /// 現在のキーワード。`keyword_parts` から作る写し。
    pub keywords: Keywords,
    /// 攻撃力の正。永続の分には印刷の値と手札での変化も含む [rule:stats.until-turn-end]。
    pub atk_parts: Timed<i32>,
    /// キーワードの正。永続の分には印刷の印と手札での付与も含む [rule:grant.until-end-keeps-own] [rule:grant.until-opponent-turn-end]。
    pub keyword_parts: Timed<Keywords>,
    pub evolution: Evolution,
    /// このユニットが場に出た通しのターン番号。
    pub entered_turn: u32,
    /// このターンにした攻撃の数（攻撃できる回数が2回なら2回まで）。
    pub attacks: u8,
    /// 破壊の効果・必殺が付ける印。次の破壊の判定で取り除く。
    pub destroyed: bool,
    /// 【カウントダウン】の残り（None = カウントダウンが無い）。
    pub countdown: Option<u8>,
    /// 場の印の数。印を持つアミュレット（`CardDef::sigil_kind` が返るカード）だけが1以上を持つ。
    /// 場に出たときに1になる。
    /// 「土の印を+n」で増え、【土の秘術_n】や「証拠を-n」で減って0になると破壊される [rule:sigil.enter] [rule:earth-sigil.untargetable] [rule:earth-rite.spend] [rule:evidence.subtract]。
    /// 印の種類はカードの定義が持つ。
    pub sigils: u8,
    /// このカードに融合したカードの種類の数（手札から場に出るときに引き継ぐ。(card:10933110) の融合していたかどうかの条件）。
    /// 同名の個体のどれに融合したかは相手に見えない [rule:fusion.revealed]。
    pub fused_kinds: u8,
    /// このターンに【アクト】を使ったか。
    pub engage_used: bool,
    /// 持ち主の前のターンの開始以降に使った「自分のターンごとに1回」。
    pub once_used: bool,
    /// 下に並ぶ能力から順に1つだけ働く（`Effect::InTurn`）。ここまでに働いた選択肢の数。
    pub seq_step: u8,
    /// 下に並ぶ能力から、まだ働いていないものを1つランダムに働かせる：働いた選択肢、1つにつき1ビット（`Effect::RandomUnusedOption`）。
    /// 未使用の選択肢を順に働かせる `Effect::NextUnusedOption` も同じビットを使う [rule:crest.sequential]。
    /// 場を離れるまでユニットごとに持つ [rule:random.unused-option-per-card]。
    pub options_used: u8,
    /// `Effect::GrantText` がこのユニットに与えたテキスト、与えた順 [rule:text.granted-after-printed]。
    /// 要素は (テキストを与えたカード, その能力の番号)。
    /// それぞれ固有の誘発条件で、このユニットの能力として働く。
    /// 与えたカードでは働かない [rule:text.works-as-holder]（[`Unit::abilities`]）。
    pub granted: Vec<(CardId, u8)>,
    /// 印刷された能力のうち、このユニットがまだ持っているもの（[`Held`]）。
    /// 場に出たときにそのカードの能力の数だけビットが立ち、「【ラストワード】を失う」「能力すべてを失う」が0にする。
    /// 読む所は `Unit::abilities`（能力のAPI）だけを通す。
    pub held: Held,
    /// `granted` の先頭に並ぶ、手札で付与されたテキストの数。付与されたテキストはすべて相手に見える [rule:copy.steal-reveals]。
    /// [`Unit::reveal_hand_state`] は奪ったコピーでこの数を0にする。盤面の文字列にはこの数を記録する [kamo:hash]。
    pub hand_granted: u8,
    /// 場で受けた能力の喪失。相手に見える。
    pub board_loss: BoardLoss,
    /// このユニットが場のユニットのコピーなら、手札の分を受け継いだ元の個体。
    /// コピーでなければ [`InstanceId::NONE`]、手札のカードのコピーなら [`InstanceId::HAND_COPY`]。コピーしたことは相手に見える。
    pub copy_source: InstanceId,
    /// `fused_kinds` が両プレイヤーに見える [rule:copy.steal-reveals]。
    pub fused_public: bool,
    /// 印刷されたタイプと【リアニメイト】で得る死者など、付与されたタイプの和。
    pub tribes: Tribes,
}

impl Unit {
    /// 攻撃力の写しを正から作り直す。
    pub fn refresh_atk(&mut self) {
        self.atk = self.atk_parts.current(0);
    }

    /// キーワードの写しを正から作り直す。
    pub fn refresh_keywords(&mut self) {
        self.keywords = self.keyword_parts.current(Keywords::NONE);
    }

    /// 攻撃力とキーワードの写しが正と一致するか。
    pub fn copies_match_timed_parts(&self) -> bool {
        self.atk == self.atk_parts.current(0)
            && self.keywords == self.keyword_parts.current(Keywords::NONE)
    }

    /// 攻撃力の永続の分に加算する。
    pub fn add_atk(&mut self, value: i32) {
        self.atk_parts.add(value);
        self.refresh_atk();
    }

    /// `seat` の箱に攻撃力の変化を加算する。
    pub(crate) fn grant_atk_until(&mut self, seat: Seat, value: i32) {
        self.atk_parts.grant(seat, value, 0);
        self.refresh_atk();
    }

    /// 攻撃力を `n` にする（永続の指定）。
    pub fn set_atk(&mut self, n: i32) {
        self.atk_parts.set(0, n);
        self.refresh_atk();
    }

    /// `seat` の箱にある攻撃力の変化を消す。
    pub(crate) fn end_atk_turn(&mut self, seat: Seat) {
        self.atk_parts.end_turn(seat);
        self.refresh_atk();
    }

    /// キーワードを期限なしで付与し、同じ印を両方の箱から外す。
    pub fn add_keywords(&mut self, marks: Keywords) {
        self.keyword_parts.add(marks);
        self.refresh_keywords();
    }

    /// まだ持っていない印を `seat` の箱に付与する。
    pub(crate) fn grant_keywords_until(&mut self, seat: Seat, marks: Keywords) {
        self.keyword_parts.grant(seat, marks, Keywords::NONE);
        self.refresh_keywords();
    }

    /// 指定した印を永続の分と両方の箱から外す。攻撃力は変えない。
    pub fn strip_keywords(&mut self, mask: Keywords) {
        self.keyword_parts.strip(mask);
        self.refresh_keywords();
    }

    /// `seat` の箱にあるキーワードを消す。
    pub(crate) fn end_keywords_turn(&mut self, seat: Seat) {
        self.keyword_parts.end_turn(seat);
        self.refresh_keywords();
    }

    pub fn is_follower(&self) -> bool {
        self.kind == CardKind::Follower
    }

    pub fn is_dead(&self) -> bool {
        self.destroyed || (self.is_follower() && self.life <= 0)
    }

    /// このターンにもう攻撃できない。した攻撃の数と、今持っているキーワードで判定する。
    pub fn out_of_attacks(&self) -> bool {
        let allowed = if self.keywords.contains(Keywords::TRIPLE_ATTACK) {
            3
        } else if self.keywords.contains(Keywords::DOUBLE_ATTACK) {
            2
        } else {
            1
        };
        self.attacks >= allowed
    }

    /// 場の印を持つ（印アミュレット）。種類は `CardDef::sigil_kind`。
    pub fn has_sigils(&self) -> bool {
        self.sigils > 0
    }

    /// 「今持っている能力」：ビットの立った印刷の能力（`CardDef::abilities` の順）と、与えられたテキスト（与えた順）を `(能力を持つカード, 番号, トリガー)` のイテレータで返す。
    /// この並びが同じ契機の能力の働く順になる [rule:text.granted-after-printed]。
    /// 能力を読む所はすべてこのAPIを通す [rule:grant.lose-lastword]。
    pub fn abilities<'a>(
        &'a self,
        db: &'a CardDb,
    ) -> impl Iterator<Item = (CardId, u8, Trigger)> + 'a {
        self.held_printed(db).chain(self.granted_abilities(db))
    }

    /// ビットの立った印刷の能力だけ（[`Unit::abilities`] の前半）。
    pub fn held_printed<'a>(
        &'a self,
        db: &'a CardDb,
    ) -> impl Iterator<Item = (CardId, u8, Trigger)> + 'a {
        self.held.printed(db, self.card)
    }

    /// 与えられたテキスト（`Effect::GrantText`）を付与元のカード定義から与えた順に読む [rule:text.granted-after-printed]。
    /// `AbilityHome::Granted` も除外しない。雛形はカード自身の能力ではないので `held_printed` には入らない。
    pub fn granted_abilities<'a>(
        &'a self,
        db: &'a CardDb,
    ) -> impl Iterator<Item = (CardId, u8, Trigger)> + 'a {
        self.granted
            .iter()
            .map(move |&(card, ai)| (card, ai, db.get(card).abilities[usize::from(ai)].trigger))
    }

    /// 「【ラストワード】」：まだ持っている印刷の【ラストワード】（番号の順）と、与えられた【ラストワード】のテキスト（与えた順）。
    /// 能力が働く順に返す [rule:grant.lastword-after-own]。他のカードに与えるための雛形は含めない。
    pub fn last_words<'a>(&'a self, db: &'a CardDb) -> impl Iterator<Item = (CardId, u8)> + 'a {
        self.held_printed(db)
            .filter(|&(_, _, own)| own.is_last_words())
            .map(|(card, ai, _)| (card, ai))
            .chain(
                self.granted
                    .iter()
                    .filter(move |&&(card, ai)| granted_text_is_last_words(db, card, ai))
                    .copied(),
            )
    }

    /// 印刷された【ラストワード】が残っているか、付与された【ラストワード】を持つか。
    pub fn has_last_words(&self, db: &CardDb) -> bool {
        self.last_words(db).next().is_some()
    }

    /// 「能力すべてを失う」が働いている：印刷された能力があるのに、1つも持っていない。
    /// 【信仰】の雛形はカードの能力ではないので数えない（`CardDef::card_abilities`）。
    pub fn lost_all_abilities(&self, db: &CardDb) -> bool {
        db.get(self.card).card_abilities().next().is_some()
            && self.held_printed(db).next().is_none()
    }

    /// 「【ラストワード】を失う」が働いている：印刷された【ラストワード】を持っていたが、今は持っていない（与えられたテキストは数えない）。
    pub fn lost_last_words(&self, db: &CardDb) -> bool {
        db.get(self.card)
            .card_abilities()
            .any(|(_, ability)| ability.trigger.is_last_words())
            && !self.held_printed(db).any(|(_, _, own)| own.is_last_words())
    }

    /// 手札の分を受けた個体：コピーならその元、そうでなければ自身。
    pub fn hand_state_source(&self) -> InstanceId {
        if self.copy_source == InstanceId::NONE {
            self.id
        } else {
            self.copy_source
        }
    }

    /// 相手のユニットを奪ったコピーになったときに呼ぶ。
    /// 奪った側は持ち主として中身を見られ、元の持ち主も知っているので、手札の分はどちらにも見える値になる [rule:copy.steal-reveals]。
    pub(crate) fn reveal_hand_state(&mut self, db: &CardDb) {
        if self.lost_last_words(db) {
            self.board_loss = self.board_loss.max(BoardLoss::LastWords);
        }
        self.hand_granted = 0;
        self.copy_source = InstanceId::NONE;
        self.fused_public = true;
    }

    /// 場で与えられたテキスト（与えた順）。相手に見える。
    pub fn board_granted(&self) -> &[(CardId, u8)] {
        &self.granted[usize::from(self.hand_granted)..]
    }

    /// 手札で受けた喪失を除いて、[`Unit::lost_last_words`] と同じ判定をする。相手に見える値。
    pub fn lost_last_words_on_board(&self, db: &CardDb) -> bool {
        self.board_loss != BoardLoss::None
            && db
                .get(self.card)
                .card_abilities()
                .any(|(_, ability)| ability.trigger.is_last_words())
    }

    /// 手札で受けた喪失を除いて、[`Unit::lost_all_abilities`] と同じ判定をする。相手に見える値。
    pub fn lost_all_abilities_on_board(&self, db: &CardDb) -> bool {
        let mut printed = db.get(self.card).card_abilities().peekable();
        printed.peek().is_some()
            && printed.all(|(_, ability)| match self.board_loss {
                BoardLoss::None => false,
                BoardLoss::LastWords => ability.trigger.is_last_words(),
                BoardLoss::All => true,
            })
    }

    /// 「【ラストワード】を失う」：印刷された【ラストワード】のビットを落とし、与えられた【ラストワード】のテキストを外す。
    /// ターン終了時に働くテキストはラストワードではない [rule:grant.lose-lastword]。
    pub(crate) fn lose_last_words(&mut self, db: &CardDb) {
        self.held = self.held.without(Held::of_last_words(db, self.card));
        let keeps = |&(card, ai): &(CardId, u8)| !granted_text_is_last_words(db, card, ai);
        let hand = usize::from(self.hand_granted);
        self.hand_granted = self.granted[..hand].iter().filter(|g| keeps(g)).count() as u8;
        self.granted.retain(keeps);
        self.board_loss = self.board_loss.max(BoardLoss::LastWords);
    }

    /// 「能力すべてを失う」：印刷された能力のビットをすべて落とし、与えられたテキストを外す。
    pub(crate) fn lose_all_abilities(&mut self) {
        self.held = Held::NONE;
        self.granted.clear();
        self.hand_granted = 0;
        self.board_loss = BoardLoss::All;
    }
}

/// カードIDと能力番号が指す雛形は【ラストワード】か。
pub(crate) fn granted_text_is_last_words(db: &CardDb, card: CardId, ability: u8) -> bool {
    let ability = &db.get(card).abilities[usize::from(ability)];
    ability.home == AbilityHome::Granted && ability.trigger.is_last_words()
}

/// 付与されたテキストまたは書き換え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gained {
    /// テキストを与えたカードと能力の番号（`Effect::GrantFaith`）。
    Text(CardId, u8),
    /// 与えられた書き換え（`Effect::Grant`）。
    Rewrite(Rewrite),
}

/// リーダーエリアに置く【信仰】：デッキの信仰を持つカードが指す、信仰の持ち主ごとに1つ [rule:faith.placed]。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Faith {
    /// これを持ち込んだカードの `faith_source()`。`CardDef::faith_source` がこのカードを指すカードが、この信仰を読む [rule:faith.linked]。
    pub source: CardId,
    pub value: u32,
    /// 付与されたテキストと書き換え。付与された順に持つ。
    pub granted: Vec<Gained>,
}

impl Faith {
    /// テキストだけを付与された順に返す。
    pub fn texts(&self) -> impl Iterator<Item = (CardId, u8)> + '_ {
        self.granted.iter().filter_map(|gained| match *gained {
            Gained::Text(card, ability) => Some((card, ability)),
            Gained::Rewrite(_) => None,
        })
    }

    /// 書き換えだけを付与された順に返す。
    pub fn rewrites(&self) -> impl Iterator<Item = Rewrite> + '_ {
        self.granted.iter().filter_map(|gained| match *gained {
            Gained::Rewrite(rewrite) => Some(rewrite),
            Gained::Text(..) => None,
        })
    }
}

/// リーダーエリアに置くクレスト。場のカードではないので、対象にならず、カウントダウンが尽きるまで働く [rule:crest.leader-held]。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Crest {
    pub id: InstanceId,
    pub card: CardId,
    /// 【カウントダウン】の残り（None = ずっと）。
    pub countdown: Option<u8>,
    /// 持ち主の前のターンの開始以降に使った「自分のターンごとに1回」。
    pub once_used: bool,
    /// 下に並ぶ能力から、まだ働いていないものを1つランダムに働かせる：働いた選択肢、1つにつき1ビット（`Effect::RandomUnusedOption`）。
    /// 選択肢を順に働かせる `Effect::InTurn` と `Effect::NextUnusedOption` も同じビットを使う [rule:crest.sequential]。
    /// クレストはリーダーエリアにいる間これを持つ [rule:random.unused-option-per-card]。
    pub options_used: u8,
}

/// リーダーエリア：クレストと【信仰】を置く場所 [rule:crest.leader-area-limit]。
///
/// 【信仰】はバトルの開始に置かれ [rule:faith.placed]、クレストは後から得た順に並ぶ [rule:turn-end.crests-first]。
/// リーダーエリアの順は「信仰、次にクレストを得た順」なので、2つの並びで表せる。
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct LeaderArea {
    /// バトルの始めに置いた【信仰】。
    pub faiths: Vec<Faith>,
    /// 持っているクレスト、得た順。
    pub crests: Vec<Crest>,
}

impl LeaderArea {
    /// クレストと【信仰】を合わせて置ける数 [rule:crest.leader-area-limit] [rule:crest.shared-slots]。
    pub const SLOTS: usize = 5;

    /// 置いているクレストと【信仰】の数。
    pub fn len(&self) -> usize {
        self.faiths.len() + self.crests.len()
    }

    /// クレストも【信仰】も無い。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 枠がすべて埋まっている [rule:crest.leader-area-limit] [rule:crest.full]。
    pub fn is_full(&self) -> bool {
        self.len() >= Self::SLOTS
    }
}

/// リーダーの印を持つビット集合。ユニットの [`Keywords`] とは別にし、数値化や `.kamo` でユニットのキーワードの並びに影響させない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LeaderMarks(u8);

impl LeaderMarks {
    /// 定義されている印の数。
    pub const COUNT: usize = 2;
    /// ビット順の一覧。
    pub const ALL: [Self; Self::COUNT] = [Self::BARRIER, Self::DAMAGE_CAP_0];
    /// 空集合。
    pub const NONE: Self = Self(0);
    /// 【バリア】。ダメージを一度だけ0にし、働くと失われる [rule:damage.leader-barrier]。
    pub const BARRIER: Self = Self(1 << 0);
    /// 受ける1以上のダメージを0にする [rule:damage.leader-zero-shield]。
    pub const DAMAGE_CAP_0: Self = Self(1 << 1);

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

impl BitOr for LeaderMarks {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

/// デッキの下のカード。カードIDテーブルには載らないシステムのカード [rule:zones.deck-out]。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DeckBottom {
    /// 死神のカード。デッキが0枚で引くと負ける。
    #[default]
    Reaper,
    /// 勝利のカード。デッキが0枚で引くと勝つ。
    Victory,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Player {
    pub life: i32,
    pub max_life: i32,
    pub max_pp: u8,
    pub pp: u8,
    pub ep: u8,
    pub sep: u8,
    /// デッキ。順の無いカードの集まりで、並びは意味を持たない。
    /// デッキのカードは [`ReserveCard`] で、手札で受けた変化も一緒に戻る [rule:hand-to-deck.keeps]。
    /// カードはゲームのコピーの間で共有する（[`Deck`]。書き換えるときだけ複製するので、探索で盤面をコピーするのが安い）。
    pub deck: Deck,
    /// ここまでに働いた、デッキ全体のコストを半分にする効果の回数、プレイヤーごと（公開の情報。数値化が読む）。
    /// コストそのものはデッキのカードそれぞれが持つ（[`ReserveState::deck_halvings`]）ので、後からデッキに入れたカードは半分にならない。
    pub deck_cost_halvings: u8,
    /// 手札。並びは左からで、位置に意味がある（一度に複数のカードを場に出す効果の順番の基準） [rule:order.multi-enter]。
    pub hand: Vec<ReserveCard>,
    pub board: Vec<Unit>,
    /// クレストと【信仰】を置くリーダーエリア。
    pub leader_area: LeaderArea,
    /// 墓場：使い終わったカードの枚数を表す値 [rule:graveyard.count]。
    /// カードを送った数に「墓場を+n」を足し、【ネクロマンス】で使った数を引いた、ゲームで見せる数。
    pub cemetery: u32,
    /// 墓場へ送ったカードの枚数。`cemetery` は【ネクロマンス】で減り「墓場を+n」で増えるので、カードの数の検査には使えない。
    /// id は持たない [rule:graveyard.count]。
    pub cards_sent_to_cemetery: u32,
    /// 消滅したカード。墓場に数えない。
    /// 場の上限を超えて出たカード、【融合】の素材、場を離れる代わりに消滅したカード、置き換えたデッキやデッキから消したカードもここに入る。
    /// 印を合算したアミュレット（土の印・証拠）と、コピーに置き換えた場のカードもここに入る。
    pub banished: Vec<CardId>,
    /// ここまでに始まったこのプレイヤー自身のターンの数（最初のターンで1）。
    pub turns_taken: u32,
    /// 後攻のエクストラPPの権利。
    /// 権利は一度に1つだけで、1〜5ターン目の権利は6ターン目に新しいもので上書きする [rule:extra-pp.rights] [rule:extra-pp.turn-count]。
    pub extra_pp: bool,
    /// このターンのエクストラPPのスイッチが入っている [rule:extra-pp.arm]。
    pub extra_pp_armed: bool,
    pub evolved_this_turn: bool,
    /// 履歴を読んだ値。
    pub tally: Tally,
    /// リーダーの印。永続の分と期限の席ごとの箱を持つ [rule:grant.expiry-seat]。
    /// 【バリア】は一度働くと失われ、期限つきの印は期限の席のターン終了時に失われる [rule:damage.leader-barrier] [rule:damage.leader-zero-shield]。
    pub leader_marks: Timed<LeaderMarks>,
    /// このプレイヤーのリーダーへのダメージを+1する効果を重ねた分（(card:10474120)）。
    pub leader_damage_taken_bonus: u8,
    /// デッキが0枚のときに引くカード [rule:zones.deck-out]。
    pub deck_bottom: DeckBottom,
    /// 【コンボ】：このプレイヤーがこのターンに手札からプレイしたカードと、【コンボ】を+1する効果。
    /// 効果で場に出したカードと融合の素材は数えない。
    /// 両方のプレイヤーの数は、どのターンの開始でも0に戻る [rule:combo.count] [rule:enter.fanfare-play-only]。
    pub combo: u8,
    /// 効果でこのプレイヤーの側に生まれたカード（場に出したもの、手札に加えたもの、コピー）。
    /// 場の上限ですぐ消滅したものや、手札の上限で墓場へ行ったものも数える。クレストはカードではないので数えない。変身は置き換えなので数えない。
    /// カードの勘定の検査が、すべてのカードの出どころを数えられるようにする。
    pub cards_created: u32,
}

impl Player {
    /// このプレイヤーが領域に持つすべてのカード：デッキ、手札、場、墓場、消滅。
    /// 墓場は `cards_sent_to_cemetery`（墓場へ送ったカードの数）で数える。
    /// `cemetery` は【ネクロマンス】で減り「墓場を+n」で増えるので、カードの数と一致しない。
    /// プレイしているカード（`Activation::Play`）はどれにも入っていない。
    pub fn cards_in_zones(&self) -> usize {
        self.deck.len()
            + self.hand.len()
            + self.board.len()
            + self.cards_sent_to_cemetery as usize
            + self.banished.len()
    }

    /// カードを1枚墓場へ送る。ゲームで見せる数と、カードの数の検査に使う枚数を1増やす。
    pub fn send_to_cemetery(&mut self) {
        self.cemetery += 1;
        self.cards_sent_to_cemetery += 1;
    }

    /// 現時点で使えるPP。有効化したエクストラPPの権利を含む。
    pub fn available_pp(&self) -> u8 {
        self.pp + u8::from(self.extra_pp && self.extra_pp_armed)
    }

    /// 【覚醒】
    pub fn overflow(&self) -> bool {
        self.max_pp >= 7
    }
}

/// 選ぶ段階で選んだ対象。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pick {
    /// 相手の場の番号。
    Enemy(usize),
    /// 相手のリーダー。
    EnemyLeader,
    /// 行動するプレイヤーの場の番号。
    Ally(usize),
    /// 行動するプレイヤーの手札の番号。
    Hand(usize),
    /// 【モード】の能力の選択肢（0 =（1））。
    Mode(usize),
    /// 【融合】の素材を選び終える（1枚以上選んでから合法）。
    Done,
}

/// プレイヤーが対象を選んでいる間に働かせようとしているもの。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Activation {
    /// もう払って手札から取り除いたカード。適用したエンハンスの値を持つ。
    /// `played_as` はプレイする形。`CardDef::alt_forms` のどれか（【アクセラレート】／【結晶】）、カードそのものなら None。
    Play {
        card: ReserveCard,
        enhance: u8,
        played_as: Option<CardId>,
    },
    Evolve {
        unit: InstanceId,
        super_evolve: bool,
    },
    /// 場のアミュレットの【アクト】。もう払ってある。
    Engage { unit: InstanceId },
    /// 手札のカード `card` への【融合】（PPは無し。素材が選択の枠）。
    Fuse { card: InstanceId },
}

/// 働かせようとしている能力の、選択の枠の1つ。
#[derive(Clone, Debug)]
pub struct Slot {
    /// `CardDef::abilities` の中の能力の番号。
    pub ability: usize,
    pub filter: ChoiceFilter,
    pub count: usize,
    pub picked: Vec<InstanceId>,
    pub picked_leader: bool,
    /// `ChoiceFilter::Mode` の枠で選んだ選択肢（そこでは `picked` は空のまま）。
    pub modes: Vec<u8>,
}

impl PartialEq for Slot {
    fn eq(&self, other: &Self) -> bool {
        self.ability == other.ability
            && self.filter == other.filter
            && self.count == other.count
            && self.picked == other.picked
            && self.picked_leader == other.picked_leader
            && self.modes == other.modes
    }
}

impl Eq for Slot {}

impl core::hash::Hash for Slot {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.ability.hash(state);
        self.filter.hash(state);
        self.count.hash(state);
        self.picked.hash(state);
        self.picked_leader.hash(state);
        self.modes.hash(state);
    }
}

impl Slot {
    pub fn is_full(&self) -> bool {
        self.picked.len() + usize::from(self.picked_leader) + self.modes.len() >= self.count
    }
}

/// 場を離れたユニットの小さな姿。カードと進化と持ち主だけで、複製の割り当てが要らない [rule:grant.lastword-evolved-state]。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GoneForm {
    pub card: CardId,
    pub evolution: Evolution,
    /// 離れたときの持ち主。
    pub seat: Seat,
}

/// 場を離れたユニットの姿。`form` は常に持ち、消滅する直前のユニット全体はコピーの見張りだけが持つ [rule:copy.banished]。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GoneUnit {
    pub form: GoneForm,
    /// 消滅直前のユニット全体。相手のフォロワーの消滅を見張る能力にだけ渡し、コピーを出す効果が使う。
    pub unit: Option<Box<Unit>>,
}

/// 処理待ちにある、働いた能力（ラストワード、ターン終了時、「進化したとき」）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Queued {
    pub controller: Seat,
    pub source: InstanceId,
    pub card: CardId,
    pub ability: usize,
    pub super_evolving: bool,
    /// 能力を働かせたユニット（`Target::Entering`）。
    pub subject: Option<InstanceId>,
    /// 捨てられたときのカードのコスト（`Event::Discarded` の見張り）。
    pub cost: Option<u8>,
    /// 能力を働かせたユニットが場を離れたときの小さな姿。ラストワードと「場で消滅したとき」の能力が読む。
    /// コピーの見張りだけは、消滅する直前のユニット全体も別に持つ。ほかの能力では None。
    pub gone: Option<GoneUnit>,
}

/// 処理待ちに入れたときに決めたものを持つ `Queued` の能力。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct QueueEntry {
    pub q: Queued,
    /// 元が場の生きているユニットか持っているクレストだった。能力が解決するまでに離れていれば、能力は何もしない [rule:resolve.left-field]。
    pub on_field: bool,
    /// ターン終了時の能力で、押した時点で決めるもの：条件と、ターン終了時の「信仰値を-nして」を払えるか。
    /// 押した時点で判定したもので、`Effect::settled` の順 [rule:turn-end.settled] [rule:turn-end.faith-pay-settled]。ほかの能力では空。
    pub settled: Vec<bool>,
    /// 手札内の能力の起点グループ（`HandGroupQueued` のまとまり）と、そのスナップショットでの位置。
    /// 手札のカード自身を指す対象（`Target::This`）の記録の当て先になる。
    pub hand: Option<(GroupRef, usize)>,
    /// 手札かデッキのカードの能力か。この能力の解決中に積む経過は、持ち主だけが知る [rule:visible.hand-events]。
    pub in_hand: bool,
}

/// デッキの【直接召喚】が働く時点。持ち主のターン開始か終了。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum DirectSummonKind {
    TurnStart,
    TurnEnd,
}

/// 処理待ちの項目：能力、起点グループ（`HandGroup`）、デッキの【直接召喚】、信仰値の+1、カウントダウン、印の合算。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum QueueItem {
    Ability(QueueEntry),
    HandGroup(HandGroup),
    /// デッキの【直接召喚】。
    DirectSummon(Seat, DirectSummonKind),
    /// ターン終了ボタンを押した時点で条件を満たした【直接召喚】の候補（個体IDとカードID）。
    /// 解決時には条件を判定し直さない [rule:turn-end.settled]。
    TurnEndDirectSummon(Seat, Vec<(InstanceId, CardId)>),
    /// `Seat` と元のカードの `CardId` で指定した【信仰】の信仰値を1増やす。
    /// この信仰が得た能力より先に積む [rule:faith.increase-timing] [rule:faith.step-order] [rule:faith.order]。
    FaithGain(Seat, CardId),
    /// ターンの開始に積んだクレストのカウントダウン [rule:turn-start.order] [rule:crest.countdown]。
    CrestCountdown(Seat, InstanceId, CardId),
    /// ターンの開始に積んだ場のカードのカウントダウン [rule:turn-start.order] [rule:amulet.countdown]。
    UnitCountdown(Seat, InstanceId),
    /// 印の合算。そのカード自身の「これが場に出たとき」の位置に積む [rule:sigil.enter]。
    SigilMerge(Seat, InstanceId),
}

/// 手札内の能力を積んだ起点。どの出来事で積んだかと、トリガーの判定に要る値を持つ。
/// 同じ状態から同じ項目を作れるよう、クロージャは持たない。記録にも積むので公開する。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum HandOrigin {
    /// 自分のアミュレットの【アクト】 [rule:in-hand.act]。`card` と `tribes` はアクトしたアミュレットのもの。
    AllyAmuletEngaged { card: CardId, tribes: Tribes },
    /// 自分のフォロワーの進化。`kind` は進化か超進化かを表し、`method` は進化の方法を表す [rule:in-hand.evolve] [rule:in-hand.super-evolve]。
    /// 同名の判定は `card` のカードID、元のコストは `card` の定義から読む。
    /// タイプとキーワードは進化時点の値を使う [rule:resolve.subject-filter-at-event]。
    AllyEvolved {
        kind: EvolutionKind,
        method: EvolutionMethod,
        card: CardId,
        tribes: Tribes,
        keywords: Keywords,
    },
    /// 相手のフォロワーの超進化 [rule:in-hand.enemy-super-evolve]。
    /// 同名の判定は `card` のカードID、元のコストは `card` の定義から読む。
    /// タイプとキーワードは超進化時点の値を使う [rule:resolve.subject-filter-at-event]。
    EnemySuperEvolved {
        kind: EvolutionKind,
        method: EvolutionMethod,
        card: CardId,
        tribes: Tribes,
        keywords: Keywords,
    },
    /// フォロワーが場に出た。同名の判定は `entered` のカードID、元のコストは `entered` の定義から読む [rule:in-hand.named-enters]。
    /// タイプ・キーワード・超進化の状態は出来事の時点のものを使う [rule:resolve.subject-filter-at-event]。
    CardEnters {
        entered: CardId,
        tribes: Tribes,
        keywords: Keywords,
        super_evolved: bool,
    },
    /// 自分のフォロワーが場からいなくなった [rule:leave.ally-left-each]。
    AllyFollowerLeft,
    /// 自分のカードをプレイした [rule:in-hand.card-played]。
    CardPlayed { played: PlayFacts },
    /// 自分の【土の秘術】を使った [rule:in-hand.sigil-spent]。
    EarthRite,
    /// 自分のターン終了時 [rule:in-hand.turn-end]。
    /// `settled` は積んだ時点で判定したもの [rule:turn-end.settled] [rule:turn-end.faith-pay-settled] で、`(カードの個体, 能力の番号)` ごとに `Effect::settled` の順。
    OwnTurnEnd {
        settled: Vec<((InstanceId, usize), Vec<bool>)>,
    },
    /// これを引いたとき [rule:resolve.queue-order]。
    /// `card`・`cost`・`keywords` は引いたプレイヤーにだけ見える。
    Drawn {
        card: Option<CardId>,
        cost: Option<u8>,
        keywords: Keywords,
    },
    /// 【スペルブースト時】。手札でもデッキでも働く [rule:resolve.queue-order]。
    Spellboosted,
}

impl HandOrigin {
    /// 観測者に見える手札の起点を返す。
    /// `knows` が偽なら、持ち主だけが知る欄を伏せる。
    #[must_use]
    pub fn as_seen_by(&self, knows: bool) -> Self {
        if knows {
            return self.clone();
        }
        match self {
            // 開始グループの `snapshot` は `SeatSet::of(controller)` を `known_to` に持つ（`HandGroupQueued`）。
            // 手札のカードの個体と、その能力の条件の結果は持ち主だけが知る [rule:visible.counts] [rule:turn-end.settled]。
            HandOrigin::OwnTurnEnd { .. } => HandOrigin::OwnTurnEnd {
                settled: Vec::new(),
            },
            HandOrigin::Drawn { .. } => HandOrigin::Drawn {
                // 引いたカードの個体と種類は、`Enter` の `cards` を `known_to = owner` で伏せる（`Occurrence::Drawn`） [rule:visible.counts]。
                card: None,
                // 手札でのコストは、そのカードの値なので持ち主だけが知る [rule:visible.counts]。
                cost: None,
                // 手札で持つキーワードは、そのカードの値なので持ち主だけが知る [rule:visible.counts]。
                keywords: Keywords::NONE,
            },
            HandOrigin::CardPlayed { played } => HandOrigin::CardPlayed {
                played: PlayFacts {
                    // 手札で受けたコスト変更の有無は、`Leave` の `PublicPlay` に載せない。
                    // 手札の中で起きたことは持ち主だけが知る [rule:visible.hand-events]。
                    cost_changed_follower: None,
                    ..*played
                },
            },
            other => other.clone(),
        }
    }

    /// この起点で手札の個体 `source` の能力が働くか。`controller` はその持ち主。
    /// `actor` は出来事の本人で、`Watch::actor` の照合に使う。
    /// 【スペルブースト時】は `source_zone`（`source` の現在の領域）で照合する [rule:in-hand.held-at-resolve]。
    /// ほかの手札の誘発はデッキへ戻った後も働くので、手札として照合する [rule:in-hand.held-at-resolve]。
    pub fn fires(
        &self,
        db: &CardDb,
        source: InstanceId,
        controller: Seat,
        actor: Option<InstanceId>,
        source_zone: Zone,
        trigger: Trigger,
    ) -> bool {
        let needs_actor = matches!(
            self,
            HandOrigin::AllyEvolved { .. }
                | HandOrigin::EnemySuperEvolved { .. }
                | HandOrigin::CardEnters { .. }
                | HandOrigin::CardPlayed { .. }
        );
        // 本人が必要なのに復元できなければ、能力は働かない。デバッグビルドでは復元漏れを検出する。
        debug_assert!(!needs_actor || actor.is_some(), "{self:?} needs an actor");
        if needs_actor && actor.is_none() {
            return false;
        }
        let event = match *self {
            HandOrigin::AllyAmuletEngaged { card, tribes } => {
                let def = db.get(card);
                WatchEvent::from_stored(
                    Event::Engaged,
                    controller,
                    None,
                    Some(card),
                    Some(def.kind),
                    Some(def.class),
                    tribes,
                    def.marks(),
                    None,
                    false,
                )
            }
            HandOrigin::AllyEvolved {
                kind,
                method,
                card,
                tribes,
                keywords,
            } => {
                debug_assert!(
                    kind != EvolutionKind::Either && method != EvolutionMethod::Either,
                    "a hand evolution event uses the actual kind and method"
                );
                WatchEvent::from_stored(
                    Event::Evolved { kind, method },
                    controller,
                    Some(actor.expect("an evolved event has an actor")),
                    Some(card),
                    Some(CardKind::Follower),
                    Some(db.get(card).class),
                    tribes,
                    keywords,
                    None,
                    kind == EvolutionKind::SuperEvolved,
                )
            }
            HandOrigin::EnemySuperEvolved {
                kind,
                method,
                card,
                tribes,
                keywords,
            } => {
                debug_assert!(
                    kind != EvolutionKind::Either && method != EvolutionMethod::Either,
                    "a hand evolution event uses the actual kind and method"
                );
                WatchEvent::from_stored(
                    Event::Evolved { kind, method },
                    controller.other(),
                    Some(actor.expect("an evolved event has an actor")),
                    Some(card),
                    Some(CardKind::Follower),
                    Some(db.get(card).class),
                    tribes,
                    keywords,
                    None,
                    kind == EvolutionKind::SuperEvolved,
                )
            }
            HandOrigin::CardEnters {
                entered,
                tribes,
                keywords,
                super_evolved,
            } => {
                let def = db.get(entered);
                WatchEvent::from_stored(
                    Event::Entered,
                    controller,
                    Some(actor.expect("an entered event has an actor")),
                    Some(entered),
                    Some(def.kind),
                    Some(def.class),
                    tribes,
                    keywords,
                    None,
                    super_evolved,
                )
            }
            HandOrigin::AllyFollowerLeft => {
                let mut event = WatchEvent::without_actor(Event::Left, controller);
                event.kind = Some(CardKind::Follower);
                event
            }
            HandOrigin::CardPlayed { played } => {
                let actor = actor.expect("a played event has an actor");
                played.event(db, controller, actor)
            }
            HandOrigin::EarthRite => WatchEvent::without_actor(Event::EarthRite, controller),
            HandOrigin::OwnTurnEnd { .. } => {
                let mut event = WatchEvent::from_stored(
                    Event::TurnEnd(TurnSide::Own),
                    controller,
                    None,
                    None,
                    None,
                    None,
                    Tribes::NONE,
                    Keywords::NONE,
                    None,
                    false,
                );
                event.turn = Some(controller);
                event
            }
            HandOrigin::Drawn {
                card,
                cost,
                keywords,
            } => {
                let mut event = WatchEvent::with_actor(Event::Drawn, controller, source);
                event.cost = cost;
                event.keywords = keywords;
                if let Some(card) = card {
                    let def = db.get(card);
                    event.card = Some(card);
                    event.kind = Some(def.kind);
                    event.class = Some(def.class);
                    event.tribes = def.tribes;
                }
                event
            }
            HandOrigin::Spellboosted => {
                WatchEvent::with_actor(Event::Spellboosted, controller, source)
            }
        };
        let zone = match self {
            HandOrigin::Spellboosted => source_zone,
            _ => Zone::HAND,
        };
        trigger
            .fires(db, source, controller, AbilityHome::Card, zone, &event)
            .is_some()
    }

    /// 能力 `(id, ability)` を積んだ時点で判定した条件。ターン終了時だけ値を持つ [rule:turn-end.settled]。
    pub(crate) fn settled_for(&self, id: InstanceId, ability: usize) -> Vec<bool> {
        match self {
            HandOrigin::OwnTurnEnd { settled } => settled
                .iter()
                .find(|((source, index), _)| *source == id && *index == ability)
                .map(|(_, values)| values.clone())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }
}

/// 手札（【スペルブースト時】はデッキも）のカードの能力を、1回の呼び出しでまとめて積んだ項目。
/// 解決するときに、積んだ時点の定義から適合する能力を作る。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HandGroup {
    /// 能力の持ち主。
    pub controller: Seat,
    pub origin: HandOrigin,
    /// 積んだ時点のカード（左から）。定義はこのときの `CardId` に束縛する。
    pub snapshot: Vec<(InstanceId, CardId)>,
    /// 出来事を起こした個体ID。`Watch::actor` の照合に使い、能力の対象としても渡す。
    pub actor: Option<InstanceId>,
    /// 記録に積んだときのまとまり。封をしていなければ None。
    pub group: Option<GroupRef>,
}

#[derive(Clone, Debug)]
pub struct Pending {
    pub activation: Activation,
    pub slots: Vec<Slot>,
    /// 成立と、確定の瞬間まで運ぶ記録。記録は盤面の状態ではないので等値とハッシュに入れない。
    pub draft: Box<PendingDraft>,
}

impl Pending {
    /// 成立の直前の帳簿。
    pub fn before(&self) -> &crate::enact::Ledger {
        self.draft.enactment.before()
    }

    /// 成立。
    pub fn enactment(&self) -> &Enactment {
        &self.draft.enactment
    }
}

impl PartialEq for Pending {
    fn eq(&self, other: &Self) -> bool {
        self.activation == other.activation
            && self.slots == other.slots
            && self.draft.enactment == other.draft.enactment
    }
}

impl Eq for Pending {}

impl core::hash::Hash for Pending {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.activation.hash(state);
        self.slots.hash(state);
        self.draft.enactment.hash(state);
    }
}

/// 選択の枠を閉じた理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PickClose {
    /// 選ぶ数を満たした。
    Filled,
    /// 候補が尽きた。
    Exhausted,
    /// 最初から候補が無かった。
    EmptyFromStart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outcome {
    Win(Seat),
    Draw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Mulligan(Seat),
    Main(Seat),
    /// プレイヤーが `Game::pending` の対象を選んでいる。
    Choosing(Seat),
    Over(Outcome),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupError {
    UnknownCard(CardId),
    DeckTooSmall {
        seat: Seat,
        len: usize,
    },
    /// デッキの同名でない【信仰】がリーダーエリアの枠を超える。
    /// 信仰を持つカードはクラスごとに1種類まで [fact:faith.class-limit] なので、クラスの決まりを守ったデッキでは起きない。
    /// 上限を超えたときにどの信仰を残すかのルールは決まっていない。
    TooManyFaiths {
        seat: Seat,
        count: usize,
    },
    /// すでに封をしている。
    AlreadySealed,
    /// 初期値でない `ReserveState` を持つカードがある（変更の原因が分からない）。
    ChangedSetup {
        seat: Seat,
        zone: ReserveZone,
    },
    /// 与えた値が初手の候補に無い・種類が違う・尽きた、または余った。
    RandomValue,
}

/// [`Game::from_parts`] に渡す、候補の盤面の部品。
#[derive(Clone, Debug)]
pub struct GameParts {
    pub players: [Player; 2],
    pub phase: Phase,
    pub turn: u32,
    pub pending: Option<Pending>,
    /// 次に振る個体のID。置いたどの個体のIDよりも大きくする。
    pub next_id: u32,
    /// 席ごとの、持ち主だけが知る変身に次に振る個体のID。
    pub next_hidden_id: [u32; 2],
    /// 乱数の状態を作る seed。
    pub seed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub players: [Player; 2],
    pub phase: Phase,
    /// 通しのターン番号。どのターンの開始でも1増える（最初のターン = 1）。
    pub turn: u32,
    pub pending: Option<Pending>,
    /// 解決を待つ、働いた能力と手札内の能力の起点グループ。行動と行動の間ではいつも空。
    pub(crate) queue: VecDeque<QueueItem>,
    pub(crate) next_id: u32,
    /// 席ごとの、持ち主だけが知る変身に次に振る個体のID。
    pub(crate) next_hidden_id: [u32; 2],
    /// 対局の乱数。引くのは `random.rs` の区分つきのメソッドだけ。
    pub(crate) rng: GameRng,
    /// 外から与えた値の列。空なら乱数を引く。`Game::new_with_values` か `Game::give_values` で置くと、乱数の代わりに前から使う。
    /// 一度置いたら、以後の指し手はどれも値を置いてから指す（値の要らない手は空の列）。盤面ではなく入力なので、等値比較とハッシュに入らない。
    pub(crate) given: GivenValues,
    /// 隠れた領域の出来事の記録。状態ではないので、等値比較とハッシュに入らない。
    pub(crate) history: History,
    /// 1手の中の経過の記録。`Game::step_recording` の間だけ入る。状態ではないので、等値比較とハッシュに入らない。
    pub(crate) moments: MomentLog,
}

/// 盤面のハッシュ。盤面だけを入れ、記録に再生で作れないものは入れない。内部の連番と乱数の状態、与えた値の列、記録と経過がそれにあたる。
/// 乱数で流した対局と、その値の列で流した対局が同じ盤面なら、同じハッシュになる。
impl core::hash::Hash for Game {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        // `..` を使わずに分解し、欄が増えたらここで止める。足した欄は、このハッシュと記録の盤面の文字列 [kamo:hash] の両方で、入れるかを決める。
        // 盤面の文字列は pub でない欄を名前で書けないので、この分解が代わりに止める。
        let Game {
            players,
            phase,
            turn,
            pending,
            queue,
            next_id: _,
            next_hidden_id: _,
            rng: _,
            given: _,
            history: _,
            moments: _,
        } = self;
        players.hash(state);
        phase.hash(state);
        turn.hash(state);
        pending.hash(state);
        queue.hash(state);
    }
}

impl Player {
    fn new(deck: Deck, extra_pp: bool) -> Self {
        Self {
            life: START_LIFE,
            max_life: START_LIFE,
            max_pp: 0,
            pp: 0,
            ep: START_EP,
            sep: START_SEP,
            deck,
            deck_cost_halvings: 0,
            hand: Vec::new(),
            board: Vec::new(),
            leader_area: LeaderArea::default(),
            cemetery: 0,
            cards_sent_to_cemetery: 0,
            banished: Vec::new(),
            turns_taken: 0,
            extra_pp,
            extra_pp_armed: false,
            evolved_this_turn: false,
            tally: Tally::default(),
            leader_marks: Timed::new(),
            leader_damage_taken_bonus: 0,
            deck_bottom: DeckBottom::Reaper,
            combo: 0,
            cards_created: 0,
        }
    }
}

/// 初期リストのカードに、`CardId` の昇順で番号を振ったデッキ。同じ `CardId` どうしは入力の並びの順。
/// 番号だけを正規の順で振り、デッキの並びは入力のまま。入力の並びを変えても、同じリストなら同じ番号になる。
fn numbered_deck(cards: Vec<CardId>, next_id: &mut u32) -> Deck {
    let mut order: Vec<usize> = (0..cards.len()).collect();
    order.sort_by_key(|&i| cards[i]);
    let mut numbered: Vec<(usize, InstanceId)> = order
        .into_iter()
        .map(|i| {
            let id = InstanceId(*next_id);
            *next_id += 1;
            (i, id)
        })
        .collect();
    numbered.sort_by_key(|&(i, _)| i);
    cards
        .into_iter()
        .zip(numbered)
        .map(|(card, (_, id))| ReserveCard::new(id, card))
        .collect()
}

/// デッキから置かれる【信仰】の元：信仰を持つカードの `faith_source()` を、デッキの並びによらずカードIDの昇順に重複なく並べる [rule:faith.placed]。
/// リーダーエリアに置かれる信仰の数でもある [rule:crest.leader-area-limit]。
///
/// 再録は `base_card_id` で同じカード定義に寄り、その紐づけも同じカードを指すので、同名の信仰は1つになる [rule:faith.placed]。
/// 同名の判定には名前の文字列でなくカードIDを使う [fact:card-id.same-name]。
fn faith_sources(db: &CardDb, cards: impl IntoIterator<Item = CardId>) -> Vec<CardId> {
    let mut cards: Vec<CardId> = cards.into_iter().collect();
    // 山札は順の無い集まりなので、走査の順で結果が変わらないように並べる。
    // 信仰どうしの並びは実機で決まっていない [rule:faith.order]。
    cards.sort_unstable();
    let mut sources: Vec<CardId> = Vec::new();
    for card in cards {
        let def = db.get(card);
        // 信仰に紐づくだけのカード（(card:90034330)）は信仰を置かない。
        if def.faith.is_none() {
            continue;
        }
        // キーは名前ではなく、能力が読む信仰の持ち主（`CardDef::faith_source`） [fact:card-id.same-name]。
        if let Some(source) = def.faith_source()
            && !sources.contains(&source)
        {
            sources.push(source);
        }
    }
    // 置く順も、山札の並びや再録のIDによらずカードIDの昇順にする。
    sources.sort_unstable();
    sources
}

impl Game {
    /// 両方のデッキを集まりとして置き、初手を引き、マリガンの段階に入る。
    ///
    /// 初期リストを `Enter { source: Initial }` として積み、封をした状態で返す。
    /// 初期リストの個体のIDは、カードIDの昇順（同じカードIDどうしは入力の並びの順）に振ってある。
    /// 初期リストの並びは意味を持たないので、初手はその中から乱数で選ぶ [fact:deck.draw-random]。
    pub fn new(db: &CardDb, decks: [Vec<CardId>; 2], seed: u64) -> Result<Self, SetupError> {
        Self::setup(db, decks, GameRng::new(seed), GivenValues::default())
    }

    /// 値の出どころを外から与えて始める。初手を引く値も `values` から使い、エンジンの乱数は引かない。
    pub fn new_with_values(
        db: &CardDb,
        decks: [Vec<CardId>; 2],
        values: Vec<RandomValue>,
    ) -> Result<Self, SetupError> {
        let rng = GameRng::new(0);
        let game = Self::setup(db, decks, rng, GivenValues::new(values))?;
        if game.given.failed() {
            return Err(SetupError::RandomValue);
        }
        Ok(game)
    }

    /// 次の指し手で使う値の列を置く。置いた指し手の後に値が余ったら、その指し手は失敗する。
    /// 列が尽きた所で乱数が引かれたら、指し手は `ActionError::NeedsValue` でその引きの候補を返す。
    pub fn give_values(&mut self, values: Vec<RandomValue>) {
        self.given.give(values);
    }

    fn setup(
        db: &CardDb,
        decks: [Vec<CardId>; 2],
        rng: GameRng,
        given: GivenValues,
    ) -> Result<Self, SetupError> {
        for (deck, seat) in decks.iter().zip([Seat::First, Seat::Second]) {
            if let Some(&missing) = deck.iter().find(|&&c| !db.contains(c)) {
                return Err(SetupError::UnknownCard(missing));
            }
            if deck.len() < OPENING_HAND {
                return Err(SetupError::DeckTooSmall {
                    seat,
                    len: deck.len(),
                });
            }
            // 【信仰】はデッキの信仰を持つカードが指す、信仰の持ち主ごとに1つ置かれる [rule:faith.placed]。
            // リーダーエリアの枠を超えると、どれを残すかのルールが無いので断る。
            let count = faith_sources(db, deck.iter().copied()).len();
            if count > LeaderArea::SLOTS {
                return Err(SetupError::TooManyFaiths { seat, count });
            }
        }
        let [first, second] = decks;
        let mut next_id = 0;
        let first = numbered_deck(first, &mut next_id);
        let second = numbered_deck(second, &mut next_id);
        let mut game = Self {
            players: [Player::new(first, false), Player::new(second, true)],
            phase: Phase::Mulligan(Seat::First),
            turn: 0,
            pending: None,
            queue: VecDeque::new(),
            next_id,
            next_hidden_id: [
                InstanceId::hidden_base(Seat::First),
                InstanceId::hidden_base(Seat::Second),
            ],
            rng,
            given,
            history: History::default(),
            moments: MomentLog::default(),
        };
        game.history.seal();
        for seat in [Seat::First, Seat::Second] {
            // 初期リストを、そのままの位置で積む。
            let cards: Vec<(InstanceId, CardId)> = game
                .player(seat)
                .deck
                .iter()
                .map(|h| (h.id, h.card))
                .collect();
            for (at, &(id, card)) in cards.iter().enumerate() {
                game.commit(Occurrence::EnterReserve {
                    seat,
                    zone: ReserveZone::Deck,
                    at,
                    source: EnterSpec::Initial {
                        card,
                        card_known_to: SeatSet::of(seat),
                    },
                    ids: &[id],
                    known_to: SeatSet::ALL,
                });
            }
        }
        for seat in [Seat::First, Seat::Second] {
            // 【信仰】：信仰を持つカードが指す、信仰の持ち主ごとに1つ、始めの値で [rule:faith.placed]。
            let sources = faith_sources(db, game.player(seat).deck.iter().map(|h| h.card));
            for source in sources {
                let value = db.get(source).faith.expect("a faith source").start;
                game.player_mut(seat).leader_area.faiths.push(Faith {
                    source,
                    value,
                    granted: Vec::new(),
                });
            }
            // 初手は山札の集まりから乱数で選ぶだけ [fact:deck.draw-random]。番号は初期リストに振ってある。
            // 手札のカードは持ち主だけが知る [rule:visible.counts]。
            for at in 0..OPENING_HAND {
                let card = game
                    .take_deck_card_any(seat)
                    .expect("deck size checked above");
                let id = card.id;
                game.player_mut(seat).hand.push(card);
                game.commit(Occurrence::EnterReserve {
                    seat,
                    zone: ReserveZone::Hand,
                    at,
                    source: EnterSpec::Drawn { filter: None },
                    ids: &[id],
                    known_to: SeatSet::of(seat),
                });
            }
        }
        Ok(game)
    }

    /// テストが公開欄を直接書いて作った盤面で、その時点の手札・デッキを初期状態として宣言し、封をする。
    ///
    /// 手札・デッキに初期値でない [`ReserveState`] を持つカードがあればエラーにする。変更の原因が分からないため。
    /// すでに封をしていてもエラーにする。宣言の後の変更は公開のAPIで加える。
    pub fn seal_setup(&mut self, db: &CardDb) -> Result<(), SetupError> {
        if self.history.is_sealed() {
            return Err(SetupError::AlreadySealed);
        }
        for seat in [Seat::First, Seat::Second] {
            let p = self.player(seat);
            for (zone, cards) in [
                (ReserveZone::Hand, p.hand.as_slice()),
                (ReserveZone::Deck, p.deck.cards()),
            ] {
                if cards.iter().any(|h| h.state != ReserveState::default()) {
                    return Err(SetupError::ChangedSetup { seat, zone });
                }
                if let Some(missing) = cards.iter().find(|h| !db.contains(h.card)) {
                    return Err(SetupError::UnknownCard(missing.card));
                }
            }
        }
        self.history.seal();
        for seat in [Seat::First, Seat::Second] {
            let hand: Vec<(InstanceId, CardId)> = self
                .player(seat)
                .hand
                .iter()
                .map(|h| (h.id, h.card))
                .collect();
            let deck: Vec<(InstanceId, CardId)> = self
                .player(seat)
                .deck
                .iter()
                .map(|h| (h.id, h.card))
                .collect();
            // 手札の初期リストは持ち主だけが知る。デッキの初期リストの個体は両者が知り、種類は持ち主だけが知る。
            for (at, &(id, card)) in hand.iter().enumerate() {
                self.commit(Occurrence::EnterReserve {
                    seat,
                    zone: ReserveZone::Hand,
                    at,
                    source: EnterSpec::Initial {
                        card,
                        card_known_to: SeatSet::of(seat),
                    },
                    ids: &[id],
                    known_to: SeatSet::of(seat),
                });
            }
            for (at, &(id, card)) in deck.iter().enumerate() {
                self.commit(Occurrence::EnterReserve {
                    seat,
                    zone: ReserveZone::Deck,
                    at,
                    source: EnterSpec::Initial {
                        card,
                        card_known_to: SeatSet::of(seat),
                    },
                    ids: &[id],
                    known_to: SeatSet::ALL,
                });
            }
        }
        Ok(())
    }

    pub fn player(&self, seat: Seat) -> &Player {
        &self.players[seat.index()]
    }

    pub(crate) fn player_mut(&mut self, seat: Seat) -> &mut Player {
        &mut self.players[seat.index()]
    }

    /// 新しい個体のID。テストは盤面を直接作るときにもこれを使う。
    pub fn alloc_id(&mut self) -> InstanceId {
        assert!(
            self.next_id < InstanceId::HAND_COPY.0,
            "the instance ids reached the reserved values"
        );
        let id = InstanceId(self.next_id);
        self.next_id += 1;
        id
    }

    /// 持ち主だけが知る変身の新しい個体のID。公開のIDを消費しない。
    pub(crate) fn alloc_hidden_id(&mut self, seat: Seat) -> InstanceId {
        let end = match seat {
            Seat::First => InstanceId::hidden_base(Seat::Second),
            Seat::Second => InstanceId::HAND_COPY.0,
        };
        debug_assert!(
            self.next_hidden_id[seat.index()] < end,
            "the hidden instance ids reached the next range"
        );
        let id = InstanceId(self.next_hidden_id[seat.index()]);
        self.next_hidden_id[seat.index()] += 1;
        id
    }

    /// 席ごとの、持ち主だけが知る変身に次に振る個体のID。
    pub fn next_hidden_id(&self, seat: Seat) -> u32 {
        self.next_hidden_id[seat.index()]
    }

    /// 攻撃力かキーワードの写しが正と食い違う、場の最初の個体のID。
    pub fn check_timed_parts(&self) -> Option<InstanceId> {
        self.players
            .iter()
            .flat_map(|p| p.board.iter())
            .find(|u| !u.copies_match_timed_parts())
            .map(|u| u.id)
    }

    /// 両プレイヤーの手札・デッキ・場・クレストを通して、個体のIDが重複しないかを確かめる。
    /// 重なったら、そのIDと見つかった2つの領域を返す。
    pub fn check_instance_ids(&self) -> Result<(), DuplicateInstanceId> {
        let count: usize = self
            .players
            .iter()
            .map(|p| p.hand.len() + p.deck.len() + p.board.len() + p.leader_area.crests.len())
            .sum();
        let mut ids: Vec<InstanceId> = Vec::with_capacity(count);
        ids.extend(self.instance_ids().map(|(_, id)| id));
        ids.sort_unstable();
        let Some(id) = ids.windows(2).find(|w| w[0] == w[1]).map(|w| w[0]) else {
            return Ok(());
        };
        let mut zones = self
            .instance_ids()
            .filter(|&(_, zid)| zid == id)
            .map(|(zone, _)| zone);
        let first = zones.next().expect("the id appears twice");
        let zone = zones.next().expect("the id appears twice");
        Err(DuplicateInstanceId { id, zone, first })
    }

    /// 手札・デッキ・場・クレストにある個体の `(領域, ID)`。
    fn instance_ids(&self) -> impl Iterator<Item = (&'static str, InstanceId)> + '_ {
        self.players.iter().flat_map(|p| {
            p.hand
                .iter()
                .map(|h| ("hand", h.id))
                .chain(p.deck.iter().map(|h| ("deck", h.id)))
                .chain(p.board.iter().map(|u| ("board", u.id)))
                .chain(p.leader_area.crests.iter().map(|c| ("crests", c.id)))
        })
    }

    pub fn is_over(&self) -> bool {
        matches!(self.phase, Phase::Over(_))
    }

    /// 行動を決める席。マリガンも含む。終局は `None`。
    pub fn deciding_seat(&self) -> Option<Seat> {
        match self.phase {
            Phase::Mulligan(s) | Phase::Main(s) | Phase::Choosing(s) => Some(s),
            Phase::Over(_) => None,
        }
    }

    /// 手番のプレイヤー（マリガンの間とゲームの後は None）。
    pub fn active(&self) -> Option<Seat> {
        match self.phase {
            Phase::Main(s) | Phase::Choosing(s) => Some(s),
            Phase::Mulligan(_) | Phase::Over(_) => None,
        }
    }

    /// 能力を解決している途中か（処理待ちが空でない）。行動と行動の間ではいつも偽。
    pub fn is_resolving(&self) -> bool {
        !self.queue.is_empty()
    }

    /// 次に振る個体のID。
    pub fn next_instance_id(&self) -> u32 {
        self.next_id
    }

    /// 乱数の状態を `seed` から作り直し、記録を外す。同じ公開の盤面と隠れた値から組み立てた盤面を、乱数の状態を除いて比べるために使う。
    /// 封を解き、経過を捨てる。
    pub fn detach_with_seed(&mut self, seed: u64) {
        self.rng = GameRng::new(seed);
        self.given = GivenValues::default();
        self.history.unseal();
        self.moments = MomentLog::default();
    }

    /// 対局の途中で乱数を作り直して新しい `seed` から引く。
    /// 分岐のためのAPIで、記録（封）と経過はそのまま残す。
    ///
    /// 外から与えた値の列も空にし、以後は乱数から引く。山札は順の無い集まりなので、乱数を替えても山札の扱いは変わらない。
    /// 新しい seed は観測者に見えない。
    pub fn renew_random(&mut self, seed: u64) {
        self.rng = GameRng::new(seed);
        self.given = GivenValues::default();
    }

    /// 部品から候補の盤面を組み立てる。処理待ちは空、記録は持たない（封をしていない）。
    pub fn from_parts(parts: GameParts) -> Self {
        Self {
            players: parts.players,
            phase: parts.phase,
            turn: parts.turn,
            pending: parts.pending,
            queue: VecDeque::new(),
            next_id: parts.next_id,
            next_hidden_id: parts.next_hidden_id,
            rng: GameRng::new(parts.seed),
            given: GivenValues::default(),
            history: History::default(),
            moments: MomentLog::default(),
        }
    }

    /// `Phase::Choosing` の間にプレイ・進化しているカード。返すのは本体で、プレイした形は `played_as` が持つ。
    pub fn pending_card(&self) -> Option<CardId> {
        match &self.pending.as_ref()?.activation {
            Activation::Play { card, .. } => Some(card.card),
            Activation::Fuse { card } => {
                let seat = self.active()?;
                self.player(seat)
                    .hand
                    .iter()
                    .find(|h| h.id == *card)
                    .map(|h| h.card)
            }
            Activation::Evolve { unit, .. } | Activation::Engage { unit } => {
                let (s, i) = self.find_unit(*unit)?;
                Some(self.player(s).board[i].card)
            }
        }
    }

    /// 同一性から場のユニットを探す。
    pub fn find_unit(&self, id: InstanceId) -> Option<(Seat, usize)> {
        [Seat::First, Seat::Second].into_iter().find_map(|s| {
            self.player(s)
                .board
                .iter()
                .position(|u| u.id == id)
                .map(|i| (s, i))
        })
    }

    pub(crate) fn unit_mut(&mut self, id: InstanceId) -> Option<&mut Unit> {
        let (s, i) = self.find_unit(id)?;
        Some(&mut self.player_mut(s).board[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moments::{Moment, ViewEvent};

    /// 対局の記録と1手の中の経過は、分岐の乱数の作り直しでは消えない（`detach_with_seed` との違い）。
    #[test]
    fn renewing_the_random_keeps_the_record_and_the_moment_log() {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(1),
            kind: CardKind::Follower,
            cost: 1,
            ..Default::default()
        });
        let deck = alloc::vec![CardId::new(1); 8];
        let mut game = Game::new(&db, [deck.clone(), deck], 4).expect("a valid deck");
        game.moments.start();
        game.moments.push(Moment {
            event: ViewEvent::TurnStarted { seat: Seat::First },
            known_to: SeatSet::ALL,
            game: game.clone(),
        });

        game.renew_random(5);
        assert!(game.is_sealed(), "the record stays");
        assert!(game.is_recording_moments(), "the moment log stays");
        assert_eq!(game.moments.finish().len(), 1, "the moments stay");
    }

    /// 1種類のフォロワーだけの、マリガンをしていない対局。
    fn small_game() -> Game {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(1),
            kind: CardKind::Follower,
            cost: 1,
            ..Default::default()
        });
        let deck = alloc::vec![CardId::new(1); 8];
        Game::new(&db, [deck.clone(), deck], 4).expect("a valid deck")
    }

    /// `numbered_deck` はIDだけを `CardId` の昇順に振り、同じ `CardId` は入力の順、デッキの並びは変えない。
    #[test]
    fn numbered_deck_orders_ids_by_card_id_and_keeps_the_input_order() {
        let mut next_id = 0;
        let deck = numbered_deck(
            alloc::vec![
                CardId::new(2),
                CardId::new(1),
                CardId::new(2),
                CardId::new(1)
            ],
            &mut next_id,
        );
        let cards: Vec<u32> = deck.cards().iter().map(|card| card.card.raw()).collect();
        let ids: Vec<u32> = deck.cards().iter().map(|card| card.id.0).collect();
        assert_eq!(
            cards,
            alloc::vec![2, 1, 2, 1],
            "the deck keeps the input order"
        );
        assert_eq!(
            ids,
            alloc::vec![2, 0, 3, 1],
            "the IDs follow the card order, and ties keep the input order"
        );
        assert_eq!(next_id, 4);
    }

    /// 手札とデッキの変身のIDは席ごとの別の範囲から振り、公開のIDを消費しない。
    #[test]
    fn hidden_ids_are_allocated_per_seat_without_consuming_public_ids() {
        let mut game = small_game();
        let public = game.next_instance_id();
        let first = game.alloc_hidden_id(Seat::First);
        let first_again = game.alloc_hidden_id(Seat::First);
        let second = game.alloc_hidden_id(Seat::Second);
        // 隠れたIDの範囲は、実装の `hidden_base` ではなく値で確かめる。期待値が実装と一緒に動くと、公開のIDとの衝突を見逃す。
        assert_eq!(first.0, 1 << 30);
        assert_eq!(first_again.0, (1 << 30) + 1);
        assert_eq!(second.0, 1 << 31);
        assert_eq!(first.hidden_owner(), Some(Seat::First));
        assert_eq!(second.hidden_owner(), Some(Seat::Second));
        assert_ne!(first.0, public, "a hidden id is not the next public id");
        assert!(first.0 > public, "the hidden ids are above the public ids");
        assert_eq!(
            game.next_instance_id(),
            public,
            "the public sequence does not move"
        );
    }

    /// 各席の範囲の最後の1つまでは振れる。端は実装の定数ではなく値で書く。
    #[test]
    fn hidden_ids_reach_the_last_id_of_each_seat_range() {
        let mut game = small_game();
        game.next_hidden_id[Seat::First.index()] = (1 << 31) - 1;
        game.next_hidden_id[Seat::Second.index()] = u32::MAX - 2;
        assert_eq!(game.alloc_hidden_id(Seat::First).0, (1 << 31) - 1);
        assert_eq!(game.alloc_hidden_id(Seat::Second).0, u32::MAX - 2);
    }

    /// デバッグビルドでは、先攻に後攻の範囲の隠れたIDを振ろうとするとパニックする。
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "the hidden instance ids reached the next range")]
    fn hidden_ids_panic_at_the_end_of_the_first_seat_range() {
        let mut game = small_game();
        game.next_hidden_id[Seat::First.index()] = 1 << 31;
        game.alloc_hidden_id(Seat::First);
    }

    /// デバッグビルドでは、後攻の隠れたIDに予約値を振ろうとするとパニックする。
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "the hidden instance ids reached the next range")]
    fn hidden_ids_panic_at_the_reserved_value() {
        let mut game = small_game();
        game.next_hidden_id[Seat::Second.index()] = u32::MAX - 1;
        game.alloc_hidden_id(Seat::Second);
    }
}
