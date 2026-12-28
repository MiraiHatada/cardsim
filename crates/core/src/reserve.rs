//! 控えの札の型。`Game` からでもカードIDと状態を直接参照できないように分ける。

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::card::{CardDb, CardDef, CardId, CardKind, Keywords};
use crate::state::{Held, InstanceId, Seat, granted_text_is_last_words};
use crate::timed::Timed;
use crate::up_to_ids::{HashUpToIds, IdHasher};

/// 控えの札：手札かデッキで待っているカード。
/// カードにかかった変化（ステータス・キーワード・コスト・融合…）は、デッキ・手札間を往復してもカードと一緒に残る [rule:hand-to-deck.keeps]。
/// 名前は誰に見えるかとは無関係。
///
/// 中身（カードIDと変化）の無い札もある。中身を参照するメソッドは `Unseen` を返すかパニックする。
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ReserveCard {
    /// 手札とデッキでの同一性。すべての個体が作られたときに一意のIDを持つ。
    /// 手札とデッキの間を移っても保つので、処理待ちの【スペルブースト時】がそこで見つけられる。
    pub id: InstanceId,
    /// 中身の無い札では [`UNSEEN_CARD`]。
    card: CardId,
    /// このカードにかかった変化。中身の無い札では何も受けていない状態。
    state: ReserveState,
}

impl HashUpToIds for ReserveCard {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        self.id.hash_up_to_ids(h);
        self.hash_contents_up_to_ids(h);
    }
}

impl ReserveCard {
    /// 番号を除く中身をハッシュする。番号の扱いは呼ぶ側が決める（手札は読み替え、山札は指されている札だけ残す）。
    pub(crate) fn hash_contents_up_to_ids(&self, h: &mut IdHasher) {
        // `..` を使わずに分解し、欄が増えたらここで止める。
        let Self { id: _, card, state } = self;
        card.hash_up_to_ids(h);
        state.hash_up_to_ids(h);
    }
}

/// 中身の無い札の `card` に置く予約値。個体IDを共通の欄に置いたまま、`ReserveCard` を大きくせずに表せる。
const UNSEEN_CARD: CardId = CardId::new(u32::MAX);

/// 控えの札に中身が無く、参照できない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unseen;

impl core::fmt::Debug for ReserveCard {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let Self { id, card, state } = self;
        let mut out = f.debug_struct("ReserveCard");
        out.field("id", id);
        if *card == UNSEEN_CARD {
            out.field("card", &Unseen);
        } else {
            out.field("card", card).field("state", state);
        }
        out.finish()
    }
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
    /// 「スペルブーストした回数」。手札とデッキで持ち越す [rule:hand-to-deck.keeps]。
    /// 場に出ると失われ、場から手札に戻ると新しいカードなので0から。
    pub spellboosts: u8,
    /// Xの増加分。【スペルブースト時】の能力が働くときに加算するので、処理待ちの間は `spellboosts` より少ないことがある [rule:spellboost.x-raised]。
    /// `spellboosts` と同じく手札とデッキで持ち越し、場に出ると失う。
    pub x_raised: u8,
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
            x_raised: 0,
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
    /// デッキ内のコストの指定。それまでの変更（半分にした回数とデッキ内の補正を含む）は消える [rule:cost.deck-set]。
    SetDeckCost(u8),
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
    /// Xをn増やす（上限で止める） [rule:spellboost.x-raised]。
    RaiseX(u8),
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
    /// 変化の無い札。
    ///
    /// # Panics
    ///
    /// `card` が中身の無い札の予約値。
    pub fn new(id: InstanceId, card: CardId) -> Self {
        Self::with_state(id, card, ReserveState::default())
    }

    /// 変化を持つ札。
    ///
    /// # Panics
    ///
    /// `card` が中身の無い札の予約値。
    pub fn with_state(id: InstanceId, card: CardId, state: ReserveState) -> Self {
        assert!(
            card != UNSEEN_CARD,
            "the card ID is reserved for unseen cards"
        );
        Self { id, card, state }
    }

    /// 中身の無い札。
    #[cfg(test)]
    pub(crate) fn unseen(id: InstanceId) -> Self {
        Self {
            id,
            card: UNSEEN_CARD,
            state: ReserveState::default(),
        }
    }

    /// カードIDと状態を消す。個体IDは保つ。
    pub(crate) fn blank(&mut self) {
        self.card = UNSEEN_CARD;
        self.state = ReserveState::default();
    }

    /// 中身が無いか。中身そのものが必要なら [`ReserveCard::seen`] で失敗を返す。
    pub(crate) fn is_unseen(&self) -> bool {
        self.card == UNSEEN_CARD
    }

    /// 見えている札だけに `mutation` を適用する。
    /// 一度抜いた中身は復元しないため、元の札に対する変化は後から参照されない。
    pub(crate) fn apply_if_seen(
        &mut self,
        db: &CardDb,
        zone: ReserveZone,
        mutation: &ReserveMutation,
    ) {
        if let Ok((card, state)) = self.seen_mut() {
            state.apply(db, card, zone, mutation);
        }
    }

    /// カードIDと状態の可変参照。中身の無い札では `Unseen` を返す。
    pub(crate) fn seen_mut(&mut self) -> Result<(CardId, &mut ReserveState), Unseen> {
        if self.card == UNSEEN_CARD {
            Err(Unseen)
        } else {
            Ok((self.card, &mut self.state))
        }
    }

    /// 手札で働く能力とデッキの【直接召喚】を集めるための個体IDとカードID。
    /// 中身の無い札は `None` にする。失敗にすると、カードが場に出たり離れたりするたびに指し手が止まる。
    pub(crate) fn as_hidden_source(&self) -> Option<(InstanceId, CardId)> {
        (self.card != UNSEEN_CARD).then_some((self.id, self.card))
    }

    /// 中身をそのままに個体IDを替える。
    #[must_use]
    pub fn with_id(self, id: InstanceId) -> Self {
        Self { id, ..self }
    }

    /// 個体ID・カードID・変化に分ける。
    ///
    /// # Panics
    ///
    /// 中身の無い札。
    pub fn into_parts(self) -> (InstanceId, CardId, ReserveState) {
        self.assert_seen();
        let Self { id, card, state } = self;
        (id, card, state)
    }

    /// カードIDと状態の参照。中身の無い札では `Unseen` を返す。
    pub fn seen(&self) -> Result<(CardId, &ReserveState), Unseen> {
        if self.card == UNSEEN_CARD {
            Err(Unseen)
        } else {
            Ok((self.card, &self.state))
        }
    }

    /// カードID。
    ///
    /// # Panics
    ///
    /// 中身の無い札。
    #[inline]
    pub fn card(&self) -> CardId {
        self.assert_seen();
        self.card
    }

    /// このカードにかかった変化。
    ///
    /// # Panics
    ///
    /// 中身の無い札。
    #[inline]
    pub fn state(&self) -> &ReserveState {
        self.assert_seen();
        &self.state
    }

    /// このカードにかかった変化を書き換える。
    ///
    /// # Panics
    ///
    /// 中身の無い札。
    #[inline]
    pub fn state_mut(&mut self) -> &mut ReserveState {
        self.assert_seen();
        &mut self.state
    }

    #[inline]
    fn assert_seen(&self) {
        assert!(
            self.card != UNSEEN_CARD,
            "asked for the contents of an unseen card"
        );
    }

    /// 山札のカードを中身で並べる順：カードID、状態の順。山札は順の無い集まりなので、並べる規則は中身で決める。
    /// 同じ中身の個体どうしはこの順で等しく、個体IDで決めるかは呼ぶ側が決める。
    pub fn deck_order(&self, other: &Self) -> core::cmp::Ordering {
        self.card
            .cmp(&other.card)
            .then_with(|| self.state.cmp(&other.state))
    }

    /// `zone` にあるこのカードの可変状態へ `mutation` を適用する。カード定義はコストの計算に使う。
    ///
    /// # Panics
    ///
    /// 中身の無い札。
    pub fn apply_mutation(
        &mut self,
        db: &CardDb,
        zone: ReserveZone,
        mutation: &ReserveMutation,
    ) -> MutationResult {
        self.assert_seen();
        self.state.apply(db, self.card, zone, mutation)
    }

    /// 状態に操作を適用する。中身の無い札では `Unseen` を返す。
    pub(crate) fn try_apply_mutation(
        &mut self,
        db: &CardDb,
        zone: ReserveZone,
        mutation: &ReserveMutation,
    ) -> Result<MutationResult, Unseen> {
        let (card, state) = self.seen_mut()?;
        Ok(state.apply(db, card, zone, mutation))
    }

    /// 手札にある間にこのカードに与えられたテキスト、与えた順。
    pub fn granted(&self) -> &[(CardId, u8)] {
        self.assert_seen();
        self.state.granted()
    }

    /// 印刷された【ラストワード】を持っていたが、今は持っていない。
    /// 手札で失うのは【ラストワード】だけ（`Effect::LoseLastWords`）なので、ビットが1つでも減っていれば失ったと判定する。
    pub fn lost_last_words(&self) -> bool {
        self.assert_seen();
        self.state.lost_last_words()
    }

    /// 「これに【融合】した種類」：`fused` の中の同名のカードの種類。
    pub fn fused_kinds(&self) -> usize {
        self.assert_seen();
        self.state.fused_kinds()
    }

    /// 攻撃力の変化の合計：手札での変化とデッキにある間の変化。
    pub fn atk_mod_total(&self) -> i32 {
        self.assert_seen();
        self.state.atk_mod_total()
    }

    /// 体力の変化の合計：手札での変化とデッキにある間の変化。
    pub fn life_mod_total(&self) -> i32 {
        self.assert_seen();
        self.state.life_mod_total()
    }

    /// 現時点のコスト。負になってよい [rule:cost.negative]。
    pub fn raw_cost(&self, def: &crate::card::CardDef) -> i32 {
        self.assert_seen();
        self.state.raw_cost(def)
    }

    /// プレイするときに払うコスト（0より下にならない）。
    pub fn cost(&self, def: &crate::card::CardDef) -> u8 {
        self.assert_seen();
        self.state.cost(def)
    }
}

impl ReserveState {
    /// 手札にある間にこのカードに与えられたテキスト、与えた順。
    pub(crate) fn granted(&self) -> &[(CardId, u8)] {
        self.granted.as_deref().map_or(&[], |v| v.as_slice())
    }

    /// 印刷された【ラストワード】を持っていたが、今は持っていない。
    pub(crate) fn lost_last_words(&self) -> bool {
        self.held != Held::ALL
    }

    /// 「これに【融合】した種類」：`fused` の中の同名のカードの種類。
    pub(crate) fn fused_kinds(&self) -> usize {
        let mut cards = self.fused.clone();
        cards.sort_unstable();
        cards.dedup();
        cards.len()
    }

    /// 攻撃力の変化の合計：手札での変化とデッキにある間の変化。
    pub(crate) fn atk_mod_total(&self) -> i32 {
        self.atk_mod + i32::from(self.deck_atk_mod)
    }

    /// 体力の変化の合計：手札での変化とデッキにある間の変化。
    pub(crate) fn life_mod_total(&self) -> i32 {
        self.life_mod + i32::from(self.deck_life_mod)
    }

    /// 現時点のコスト。負になってよい [rule:cost.negative]。
    pub(crate) fn raw_cost(&self, def: &CardDef) -> i32 {
        self.cost.current(i32::from(def.cost))
    }

    /// プレイするときに払うコスト（0より下にならない）。
    pub(crate) fn cost(&self, def: &CardDef) -> u8 {
        self.raw_cost(def).clamp(0, i32::from(u8::MAX)) as u8
    }

    /// デッキにある間のコスト。
    /// ここまでの変化を、デッキ全体のコストを半分にする効果の回数だけ半分にし（毎回切り上げ）[rule:cost.halve-deck-round-up]。
    /// そのうえで、デッキ内カードのコストの±nの変化を足す（`deck_cost_add`。それぞれの変化はその時点のコストにかかる）。
    pub(crate) fn deck_cost(&self, def: &CardDef) -> u8 {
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
            ReserveMutation::SetDeckCost(n) => {
                if zone != ReserveZone::Deck {
                    return NotApplicable;
                }
                self.cost.set(i32::from(def.cost), i32::from(n));
                self.deck_halvings = 0;
                self.deck_cost_add = 0;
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
            ReserveMutation::RaiseX(n) => {
                self.x_raised = self.x_raised.saturating_add(n);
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
    card.assert_seen();
    card.state.deck_cost(def)
}

/// 入力順にカードIDを返す。1枚でも中身が無ければ `Unseen` を返す。
pub(crate) fn try_card_ids<'a>(
    cards: impl IntoIterator<Item = &'a ReserveCard>,
) -> Result<Vec<CardId>, Unseen> {
    cards.into_iter().map(|c| Ok(c.seen()?.0)).collect()
}

/// 述語に適合する要素があるか。最初の適合より先に述語が失敗したら、その失敗を返す。
pub(crate) fn try_any<T>(
    items: impl IntoIterator<Item = T>,
    mut pred: impl FnMut(T) -> Result<bool, Unseen>,
) -> Result<bool, Unseen> {
    for item in items {
        if pred(item)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 述語に適合する要素の数。述語が1回でも失敗したら、その失敗を返す。
pub(crate) fn try_count<T>(
    items: impl IntoIterator<Item = T>,
    mut pred: impl FnMut(T) -> Result<bool, Unseen>,
) -> Result<usize, Unseen> {
    let mut count = 0;
    for item in items {
        count += usize::from(pred(item)?);
    }
    Ok(count)
}

/// 述語に適合する要素を入力順に集める。述語が1回でも失敗したら、その失敗を返す。
pub(crate) fn try_filter<T: Copy>(
    items: impl IntoIterator<Item = T>,
    mut pred: impl FnMut(T) -> Result<bool, Unseen>,
) -> Result<Vec<T>, Unseen> {
    let mut out = Vec::new();
    for item in items {
        if pred(item)? {
            out.push(item);
        }
    }
    Ok(out)
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests read the cards of boards they build with contents"
)]
mod tests {
    use super::*;
    use crate::hash::Fnv1a64;
    use core::hash::{Hash, Hasher};

    #[test]
    fn only_a_card_with_contents_can_be_seen() {
        assert_eq!(ReserveCard::unseen(InstanceId(1)).seen(), Err(Unseen));
        let state = ReserveState {
            atk_mod: 2,
            ..ReserveState::default()
        };
        let card = ReserveCard::with_state(InstanceId(1), CardId::new(7), state.clone());
        assert_eq!(card.seen(), Ok((CardId::new(7), &state)));
    }

    #[test]
    #[should_panic(expected = "asked for the contents of an unseen card")]
    fn asking_an_unseen_card_for_its_card_id_panics() {
        ReserveCard::unseen(InstanceId(1)).card();
    }

    #[test]
    #[should_panic(expected = "asked for the contents of an unseen card")]
    fn asking_an_unseen_card_for_its_state_panics() {
        ReserveCard::unseen(InstanceId(1)).state();
    }

    #[test]
    #[should_panic(expected = "asked for the contents of an unseen card")]
    fn asking_an_unseen_card_to_change_its_state_panics() {
        ReserveCard::unseen(InstanceId(1)).state_mut();
    }

    /// 予約値は実装の定数ではなく値で書く。
    #[test]
    #[should_panic(expected = "the card ID is reserved for unseen cards")]
    fn a_new_card_cannot_take_the_reserved_card_id() {
        ReserveCard::new(InstanceId(1), CardId::new(u32::MAX));
    }

    #[test]
    #[should_panic(expected = "the card ID is reserved for unseen cards")]
    fn a_card_with_a_state_cannot_take_the_reserved_card_id() {
        ReserveCard::with_state(
            InstanceId(1),
            CardId::new(u32::MAX),
            ReserveState::default(),
        );
    }

    #[test]
    fn unseen_cards_compare_hash_and_order_by_what_is_left() {
        let hash = |card: &ReserveCard| {
            let mut hasher = Fnv1a64::default();
            card.hash(&mut hasher);
            hasher.finish()
        };
        let first = ReserveCard::unseen(InstanceId(1));
        let same = ReserveCard::unseen(InstanceId(1));
        let other = ReserveCard::unseen(InstanceId(2));
        assert_eq!(first, same);
        assert_eq!(hash(&first), hash(&same));
        assert_ne!(first, other);
        assert_ne!(hash(&first), hash(&other));
        assert_eq!(first.deck_order(&other), core::cmp::Ordering::Equal);
    }
}
