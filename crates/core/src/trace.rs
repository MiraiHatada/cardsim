//! 隠れた領域（手札・デッキ）の出来事の記録。
//!
//! 封をした対局は、記録のための仕事の分だけ遅くなる。候補の世界で当て先を評価できるようにするための引き換え。
//! 起きたことの知識は `Game::commit` が記録する。
//! 観測のための `Pick`・`Gathered`・`HiddenOptions` と手札の起点のまとまりは、それぞれの `trace_*` が記録する。
//! 効果の処理（`resolve/effects/*`）は `Trace` に直接触れない。
//! `Trace::push` を直接呼ぶのは、`crates/belief` とテストが仮説の記録を組み立てるとき。

use crate::CardDef;
use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use crate::card::{CardDb, CardId, CardKind, Keywords};
use crate::effect::{CardFilter, ChoiceFilter, Effect};
use crate::occurrence::Occurrence;
use crate::state::{
    Game, HandOrigin, InstanceId, ReserveCard, ReserveMutation, ReserveZone, Seat, Unseen,
};

/// 積み終えた部分をまとめる大きさ。`Game::clone` はチャンクごとに `Arc` を共有するので、履歴の長さではなくチャンクの数だけをコピーする。
const CHUNK: usize = 256;

/// 真の値と、それを知るプレイヤー。観測者の射影は `known_to` に自分を含まない `truth` を落とす。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Latent<T> {
    pub truth: T,
    pub known_to: SeatSet,
}

impl<T> Latent<T> {
    pub fn new(truth: T, known_to: SeatSet) -> Self {
        Self { truth, known_to }
    }

    /// 両者が知る。
    pub fn public(truth: T) -> Self {
        Self::new(truth, SeatSet::ALL)
    }

    /// 誰も知らない。
    pub fn secret(truth: T) -> Self {
        Self::new(truth, SeatSet::NONE)
    }
}

/// 席の集合。ビット0が先攻、ビット1が後攻。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SeatSet(u8);

impl SeatSet {
    /// 誰も知らない。
    pub const NONE: Self = Self(0);
    /// 両方。
    pub const ALL: Self = Self(0b11);

    /// `seat` だけ。
    pub const fn of(seat: Seat) -> Self {
        Self(1 << seat.index())
    }

    pub const fn contains(self, seat: Seat) -> bool {
        self.0 & (1 << seat.index()) != 0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// 同じ解決の中で前の出来事が作った個体のまとまり。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroupRef {
    /// 公開のまとまりは両席共通の連番、非公開のまとまりは席ごとの連番。
    pub index: u32,
    /// 非公開のまとまりの持ち主。公開のまとまりは `None`。
    pub owner: Option<Seat>,
}

impl GroupRef {
    /// 両者が知るまとまり。
    pub const fn public(index: u32) -> Self {
        Self { index, owner: None }
    }

    /// 非公開のまとまり。`index` は持ち主の席の連番。
    pub const fn private(seat: Seat, index: u32) -> Self {
        Self {
            index,
            owner: Some(seat),
        }
    }
}

/// 手札で働く能力の条件が読む、公開の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandPublic {
    /// 能力の持ち主のリーダーの体力。
    pub leader_life: i32,
    /// 能力の持ち主の【コンボ】の値。
    pub combo: u8,
    /// 手札のまとまりを解決したときの手番の席。期限の席の判定に使う [rule:grant.expiry-seat]。
    pub active: Option<Seat>,
}

/// `Mutate` の適用先。
///
/// 隠れたカードを `InstanceId` で名指ししない。秘密の選択は [`Event::Pick`] の `picked` を通し、その後の出来事は `Group`・`Element` で指す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selector {
    /// `seat` の `zone` でその時点の `CardFilter` に適合するカードを `narrow` でさらに絞ったもの。
    Zone {
        seat: Seat,
        zone: ReserveZone,
        filter: Box<CardFilter>,
        narrow: Narrow,
    },
    /// その時点で `ChoiceFilter` に適合する、`seat` の `zone` のすべてのカード。
    /// 手札の選択の候補と同じ判定（[`ChoiceFilter::matches_reserve_card`]）。
    Choice {
        seat: Seat,
        zone: ReserveZone,
        filter: ChoiceFilter,
        /// 候補から除くもの（能力の発生源、同じ枠で既に選んだ個体）。実際の候補と同じ集合にする。
        exclude: Vec<Selector>,
    },
    /// 同じ解決の中で前の出来事が作ったまとまり。
    Group(GroupRef),
    /// まとまりの `index` 番の個体（能力の発生源など、まとまりの中の1枚）。
    Element { group: GroupRef, index: usize },
    /// `seat` の手札のうち、カードが `card` で、`turn` にまだ融合していないカードのすべて。
    /// 【融合】できる個体の集合で、`card` は公開、どの個体かは見えない [rule:fusion.revealed]。
    FuseTarget { seat: Seat, card: CardId, turn: u32 },
}

/// [`Selector::Zone`] で条件に適合した札をさらに絞る方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Narrow {
    /// 絞らない。
    All,
    /// 現在のコストが最小の札すべて。
    LowestCost,
    /// 手札の左からn枚。足りなければある分だけ [rule:copy.hand-left]。デッキには使わない [rule:deck.hidden-order]。
    Leftmost(u8),
    /// 条件に適合する札のうち、同名のカードが2枚以上あるものすべて。
    /// [`Event::Pick`] では同名のカードを1枚ずつ残し、残りを選ぶ [rule:deck.dedupe]。
    Duplicates,
    /// このカードを除くすべて。
    Except(CardId),
}

impl Narrow {
    /// [`Picker::Effect`] で同名のカードを1枚ずつ残してほかを選ぶか。
    pub const fn keeps_one_of_each(self) -> bool {
        matches!(self, Narrow::Duplicates)
    }
}

/// 両者に分かる、引くカードの条件。
///
/// ふつうは条件が1つ。見分けのつかない【モード】のどれかで引いたときは、ありうる条件を選択肢の順にすべて持ち、
/// どれで引いたかは持たない [rule:visible.choices]。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawFilter {
    first: CardFilter,
    rest: Vec<CardFilter>,
}

impl DrawFilter {
    /// ありうる条件。1つ以上ある。
    pub fn alternatives(&self) -> impl Iterator<Item = &CardFilter> {
        core::iter::once(&self.first).chain(&self.rest)
    }

    /// 条件が1つに決まっていれば、その条件。
    pub fn certain(&self) -> Option<&CardFilter> {
        self.rest.is_empty().then_some(&self.first)
    }

    /// 山札でのコストが `cost` の `def` を引けるか。ありうる条件のどれかに合えばよい。
    pub fn matches_at(&self, def: &CardDef, cost: u8) -> bool {
        self.alternatives().any(|f| f.matches_at(def, cost))
    }

    /// 条件が、状況で決まるコストの式を持つか。
    pub fn reads_cost(&self) -> bool {
        self.alternatives().any(|f| f.cost.is_some())
    }
}

/// 効果の解決中の [`DrawFilter`]。条件を借用する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DrawFilterRef<'a> {
    /// 実際に引く条件。
    pub filter: &'a CardFilter,
    /// 見分けのつかない条件のすべて（`filter` を含む）。見分けがつくなら空。
    pub unclear: &'a [CardFilter],
}

impl<'a> DrawFilterRef<'a> {
    /// 両者に1つに決まって見える条件。
    pub(crate) fn certain(filter: &'a CardFilter) -> Self {
        Self {
            filter,
            unclear: &[],
        }
    }

    /// 両者に分かる分だけを、記録が所有する形にする。
    pub(crate) fn seen(self) -> DrawFilter {
        match self.unclear {
            [first, rest @ ..] => DrawFilter {
                first: first.clone(),
                rest: rest.to_vec(),
            },
            [] => DrawFilter {
                first: self.filter.clone(),
                rest: Vec::new(),
            },
        }
    }
}

/// デッキからの引き方。引き方は両者に見え、引いたカードは持ち主だけに見える。
/// 効果の解決中は条件を借用し、記録では所有する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawMethod<F = DrawFilter> {
    /// 絞りなし。
    Any,
    /// 条件に適合するカードから。
    Matching(F),
    /// 条件に適合するカードのうち、デッキでの現在のコストが最大のものから [rule:deck.draw-highest-cost]。
    HighestCost(F),
}

impl<F> DrawMethod<F> {
    /// 引くカードを絞る条件。絞りなしは `None`。
    pub fn filter(&self) -> Option<&F> {
        match self {
            DrawMethod::Any => None,
            DrawMethod::Matching(filter) | DrawMethod::HighestCost(filter) => Some(filter),
        }
    }
}

impl DrawMethod<DrawFilterRef<'_>> {
    /// 記録が条件を所有できるように、両者に分かる分を複製する。
    pub(crate) fn owned(self) -> DrawMethod {
        match self {
            DrawMethod::Any => DrawMethod::Any,
            DrawMethod::Matching(filter) => DrawMethod::Matching(filter.seen()),
            DrawMethod::HighestCost(filter) => DrawMethod::HighestCost(filter.seen()),
        }
    }
}

/// 隠れた領域に入った由来。
#[derive(Clone, Debug, PartialEq)]
pub enum EnterSource {
    /// `Game::new` と `Game::seal_setup` が宣言した初期リスト。個体のIDは両者が知り、カードの種類は持ち主だけが知る。
    Initial { card: Latent<CardId> },
    /// 文面が名指ししたカード（`Effect::AddToHand` など）。
    Generated { card: CardId },
    /// デッキから引いた。
    Drawn { method: DrawMethod },
    /// ほかのカードのコピー。`from` が元の集まり（手札・デッキ）、`of` がコピー元の個体。
    CopyOf {
        from: Selector,
        of: Latent<Vec<InstanceId>>,
    },
    /// 手札とデッキの間を移った（手札からデッキへ）。
    Moved { from: ReserveZone },
    /// 場から手札へ戻った（新しい個体）。
    Returned { card: CardId },
}

/// 隠れた領域から出た行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaveTo {
    /// プレイした（能力を解決している途中、またはそのまま墓場へ）。
    Played,
    /// 場に出た。新しい個体のIDを持つ。
    Board(InstanceId),
    /// 墓場へ（捨てた、破壊された）。
    Cemetery,
    /// 消滅した。
    Banished,
}

/// 場に出たユニットの、画面に出る値。手札で受けた変化は、この値に表れる。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryView {
    pub atk: i32,
    pub life: i32,
    pub keywords: Keywords,
    /// 場に出た時点の `Unit::granted` の先頭 `hand_granted` 個と同じ、手札で与えられたテキストの並び [rule:copy.steal-reveals]。
    pub granted: Vec<(CardId, u8)>,
}

impl EntryView {
    /// 手札のカード `card` が場に出たときのユニットの、画面に出る値。
    ///
    /// # Panics
    ///
    /// 中身の無い札。
    pub fn of(db: &CardDb, card: &ReserveCard) -> Self {
        Self::try_of(db, card).expect("a normal board has no unseen card")
    }

    /// 手札のカード `card` を `played_as` の形でプレイしたときの、場に出るユニットの画面に出る値。
    /// 【結晶】のアミュレットなど、手札のカードを置き換えて場に出る形は手札での付与を引き継がないので、`granted` を空にする。
    ///
    /// # Panics
    ///
    /// 中身の無い札。
    pub fn of_play(db: &CardDb, card: &ReserveCard, played_as: Option<CardId>) -> Self {
        Self::try_of_play(db, card, played_as).expect("a normal board has no unseen card")
    }

    fn try_of(db: &CardDb, card: &ReserveCard) -> Result<Self, Unseen> {
        let (id, state) = card.seen()?;
        let def = db.get(id);
        Ok(Self {
            atk: def.atk + state.atk_mod_total(),
            life: def.life + state.life_mod_total(),
            keywords: def.marks() | state.keywords,
            granted: state.granted().to_vec(),
        })
    }

    /// プレイして場に出るカードの表示値。中身の無い札では `Unseen` を返す。
    pub(crate) fn try_of_play(
        db: &CardDb,
        card: &ReserveCard,
        played_as: Option<CardId>,
    ) -> Result<Self, Unseen> {
        let mut view = Self::try_of(db, card)?;
        if played_as.is_some_and(|form| db.get(form).kind != CardKind::Spell) {
            view.granted.clear();
        }
        Ok(view)
    }
}

/// プレイ時に観測者に見える値。支払ったPP、プレイの形、場に出たユニットの表示値を持つ。
/// プレイしたカードは公開情報 [fact:zones.battle-logs]。
/// 融合した種類の数と失った能力は画面に出ないので入れない。
/// ユニットが場を離れたり付与を失ったりした後も参照できるよう、登場時の付与をここに記録する [rule:copy.steal-reveals]。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PublicPlay {
    /// 払ったPP。
    pub paid: u8,
    /// 適用した【エンハンス】の値（0 = 無し）。
    pub enhance: u8,
    /// プレイした別の形（【アクセラレート】／【結晶】）。
    pub played_as: Option<CardId>,
    /// 場にユニットが出るとき、その値。
    pub entry: Option<EntryView>,
}

/// 誰が選んだか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picker {
    /// プレイヤーが選んだ（手札の選択・プレイ・【融合】の素材）。
    Player(Seat),
    /// 乱数で選んだ（本人だけ）。誰が知るかは `picked` の `known_to`。
    Random(Seat),
    /// 効果が条件に従って選んだ。個体を誰が知るかは `picked`、枚数を誰が知るかは `count` の `known_to` で決まる。
    /// [`Narrow::Duplicates`] では残す個体を乱数で決めることがある [rule:deck.dedupe]。
    Effect(Seat),
}

/// `trace_pick` を呼んだ証拠。ほかの処理で作れないように欄を非公開にする。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Picked(Option<GroupRef>);

impl Picked {
    /// 記録した `Pick` のまとまり。封をしていなければ `None`。
    pub(crate) fn group(self) -> Option<GroupRef> {
        self.0
    }
}

/// 手札・デッキから出る札をどう決めたか。
/// 記録には入れない。札を動かす処理が選び方を渡し忘れると、コンパイルできないようにするためのもの。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Decided {
    /// 札を選んだときに `trace_pick` が返した値。
    Picked(Picked),
    /// 合法手で選ばずに枠に直接書き込んだため `Pick` が無い。封をした対局では `debug_assert!` で検出する。
    Unrecorded,
    /// その領域の全部。
    Whole,
    /// どの個体か、またはどのカードかが両者に見える。
    Public,
}

impl Decided {
    /// 札の選び方が対局の封の有無や退出の記録の公開範囲と矛盾しないかを確かめる。
    pub(crate) fn debug_check(self, sealed: bool, known_to: SeatSet, kinds_known_to: SeatSet) {
        match self {
            Decided::Picked(picked) => {
                debug_assert!(
                    !sealed || picked.group().is_some(),
                    "a sealed game records the pick"
                );
            }
            Decided::Unrecorded => {
                debug_assert!(!sealed, "a sealed game moves only recorded picks");
            }
            Decided::Whole => {}
            Decided::Public => {
                debug_assert!(
                    known_to == SeatSet::ALL || kinds_known_to == SeatSet::ALL,
                    "a public move is visible to both players"
                );
            }
        }
    }
}

/// 乱数の結果を誰が知るかの区分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RandomClass {
    /// 公開：結果を両者が知る。
    Public,
    /// 候補が秘密：候補の集まり（山札など）と結果を、乱数の出来事としては誰にも渡さない。結果は、カードが見える領域に入る出来事で、見える者が知る。
    Constrained,
    /// 本人だけ：引いたプレイヤーだけが知る。
    Private,
}

/// 隠れた領域の出来事。
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// 手札かデッキにカードが入った。`at` は入った位置。
    /// デッキでは、初期の一覧は0からの位置、まとめて加えるときは加えたブロックの先頭で、山札は順の無い集まりなので並びを表さない。
    ///
    /// 手札に入る位置がすでに埋まっているとき（マリガン）は、そこにあったカードをデッキへ戻す。
    Enter {
        group: GroupRef,
        seat: Seat,
        zone: ReserveZone,
        at: usize,
        source: EnterSource,
        cards: Latent<Vec<InstanceId>>,
    },
    /// 手札かデッキからカードが出た。`from` は出た領域。`kinds` は `cards` と同じ並びのカードの種類で、場や墓場に現れて見えたときだけ観測者が知る。
    Leave {
        /// 出たカードの持ち主。手札とデッキの枚数の増減として見える。
        seat: Seat,
        to: LeaveTo,
        from: ReserveZone,
        /// プレイしたときに観測者に見える値（行き先がプレイのときだけ）。
        played: Option<PublicPlay>,
        cards: Latent<Vec<InstanceId>>,
        kinds: Latent<Vec<CardId>>,
    },
    /// デッキから引いたカードが手札の上限で燃えた [rule:zones.hand-limit]。引き方は両者に見える。
    Burned {
        seat: Seat,
        method: DrawMethod,
        /// 燃えた個体。誰にも見えない。
        card: Latent<InstanceId>,
        /// 燃えたカードの種類。持ち主だけが知る。
        kind: Latent<CardId>,
    },
    /// ターンが始まった。ここから次のターンの境目までの乱数の値は、このターンの `turn` の下に置く。
    TurnStart { seat: Seat },
    /// 同じ段で加えたカード（`Target::Added` の当て先）をまとめる。
    /// 同じ発動の前の能力が加えたカード（`Target::AddedThisActivation` の当て先）も同じ形でまとめる。`cards` の並びは加えた順。
    /// `from` は、まとまりの札を加えた `Enter` の番号（加えた順）。どの段が加えた札を指すかは文面で決まるので、札が見えなくても両者が知る。
    /// 途中で手札から場へ出た札の `Enter` も含む。加えた札でない（変身した後の覚えた札など）まとまりは `None`。
    Gathered {
        group: GroupRef,
        cards: Latent<Vec<InstanceId>>,
        from: Option<Vec<GroupRef>>,
    },
    /// まとまり `group` のうち `filter` に合う札を、手札から場に出し終えた [rule:draw.summon-drawn]。
    PutFromGroup {
        group: GroupRef,
        filter: CardFilter,
        /// 場に出た個体の、場でのID。
        units: Vec<InstanceId>,
        /// 合う札をすべて出したか。場が埋まったときは、手札に残った札が合うかを両者とも言えないので偽。
        all: bool,
    },
    /// 隠れた領域のカードを選んだ。`picked` が真の値で、`out` のまとまりが後続の出来事の当て先になる。
    Pick {
        from: Selector,
        /// 選んだ枚数。札がすぐに領域を出るかどうかに応じて呼び出し側が公開範囲を指定する [rule:visible.counts] [rule:visible.hand-events]。
        count: Latent<usize>,
        by: Picker,
        out: GroupRef,
        picked: Latent<Vec<InstanceId>>,
        /// 選んだ札がすべて直後の出来事で領域を出るか。
        leaves: bool,
        /// 選べなければプレイできない選択か [rule:choose.not-enough]。プレイしたカードから決まるので公開。
        required: bool,
    },
    /// 隠れた領域のカードの可変状態に対する操作。`op` は値の評価を済ませた操作、`at` は当て先。
    /// 当て先は効果が選んだ個体。操作を適用できなかったカード（`MutationResult::NotApplicable`）も含む。
    /// たどり直しでは当時の状態で当て先を評価し、操作を適用する。
    Mutate { at: Selector, op: ReserveMutation },
    /// プレイで場に出た個体に、場で振られた新しいID。
    /// プレイは公開なので、`from` と `to` の対応は両者が知る。
    Rekey {
        from: Latent<InstanceId>,
        to: InstanceId,
    },
    /// 手札・デッキでの変身。1回の効果につき当て先 `at` を持つ出来事を1つ積み、枚数は `from` に隠す。
    /// 公開の能力の変身先は文面から決まるので公開。
    Transform {
        at: Selector,
        from: Latent<Vec<InstanceId>>,
        into: Latent<CardId>,
        out: GroupRef,
        ids: Latent<Vec<InstanceId>>,
    },
    /// 席の手札とデッキの `from` すべてが `into` になった。起きたことと種類は公開で、枚数と個体は持ち主だけが知る。
    /// 種類から決まるので、候補はたどり直した手札とデッキから作り直す。
    TransformKind {
        seat: Seat,
        from: CardId,
        into: CardId,
        /// (元の個体, 新しい個体)。
        ids: Latent<Vec<(InstanceId, InstanceId)>>,
    },
    /// 手札内の能力の起点グループを積んだ。
    HandGroupQueued {
        group: GroupRef,
        controller: Seat,
        origin: HandOrigin,
        snapshot: Latent<Vec<(InstanceId, CardId)>>,
        subject: Option<InstanceId>,
        /// 積んだ時点の公開の値。ターン終了時の条件が読む [rule:turn-end.settled]。
        public: HandPublic,
    },
    /// 積んだ起点グループを、処理待ちの能力に展開した。
    HandGroupResolved {
        group: GroupRef,
        controller: Seat,
        origin: HandOrigin,
        /// 展開した時点の公開の値。
        public: HandPublic,
    },
    /// 手札で働く能力や、結果を隠す選択肢の結果のうち、持ち主だけが知る出来事 [rule:visible.hand-events] [rule:visible.random-option-hidden]。
    /// `event` は `Mutate`・`Pick`・`Transform`・`Gathered` のどれか。
    Private { owner: Seat, event: Box<Event> },
    /// 結果を隠す選択肢（`RandomOptions` の `Owner`）の一覧。選んだ結果は積まない [rule:visible.random-option-hidden]。
    /// 候補の世界を作る側は、この一覧から選び直す。選択肢は文面から決まる公開の値。
    HiddenOptions {
        owner: Seat,
        /// 選択肢の当て先のまとまり（この段の直前に積む `Gathered`。前の `Target::Added` の段が作っていれば、そのまとまり）。
        group: GroupRef,
        n: u8,
        options: Vec<Effect>,
        /// 選択肢が働いたときの手番の席。期限の席の判定に使う [rule:grant.expiry-seat]。
        active: Option<Seat>,
    },
    /// `filter` に適合するカードが、`seat` のデッキに無いと両者に分かった。起きるのは次の2つ。
    /// - デッキから絞って引く・出す効果が、適合するカードが無くて引けなかった。文面と、手札が増えないことは見える。
    /// - 公開の条件を満たし、場に空きもあるのに、そのカードが【直接召喚】されなかった。
    ///
    /// `distinct` は同名を除く効果で、除くカードIDは先に引いたカードから決まる。
    /// 公開にできるのは、手札で働く能力に絞って引く効果が無いから。足すときは、持ち主だけが知る形にするかを決め直す。
    /// 条件が複数ありうるときは、そのどれかに適合するカードが無かった。
    DeckLacks {
        seat: Seat,
        filter: DrawFilter,
        distinct: bool,
    },
    /// 乱数を引いた。`n` は候補の数、`value` は選んだ値。知る者は区分のとおり。
    Random {
        class: RandomClass,
        seat: Seat,
        /// 候補の数。非公開の領域から数えた値になりうるので、値と同じ者だけが知る。
        n: Latent<usize>,
        value: Latent<crate::random::RandomValue>,
        /// 山札から引いたカードとして選んだか。`DeckCard` のときだけ意味を持ち、記録の値の行の語を決める。
        drew: bool,
    },
}

/// 積んだ出来事の並び。積んだ部分はチャンクごとに `Arc` で共有し、追記は共有していない最後のチャンクに足す。
/// 複製は1つの `Arc` を共有するだけで、履歴の長さに比例しない。
#[derive(Clone, Debug, Default)]
pub struct Trace {
    /// 最後のチャンク。共有されていれば、次に積むときに新しいチャンクを始める。
    head: Option<Arc<Chunk>>,
    next_group: u32,
    /// 検証を有効にする（開発の検査。ふつうの対局では切ってある）。
    verify: bool,
    /// 検証用の記録：`Mutate`・`Pick` の出来事の番号と、その真の当て先・真の候補。
    /// 出来事そのものは真の値を持たない（たどり直しが記録の `Selector` を評価した集合と、ここを比べる）。
    expected: Vec<(usize, Vec<InstanceId>)>,
    /// 手札で働く能力や、結果を隠す選択肢を解決している間の、出来事を知るプレイヤー。
    private_to: Option<Seat>,
    /// 非公開のまとまりに次に振る番号（席ごと）。
    next_private_group: [u32; 2],
    /// 【直接召喚】を持つカードすべて。出なかったことから山札に無いと分かるカードを、真のデッキを読まずに挙げるために使う。
    direct_summons: Arc<[CardId]>,
}

/// 出来事のチャンク。新しいチャンクは古いチャンクを指す。
#[derive(Debug)]
struct Chunk {
    events: Vec<Event>,
    prev: Option<Arc<Chunk>>,
}

impl Trace {
    pub fn new() -> Self {
        Self::default()
    }

    fn gather(
        &mut self,
        cards: &[InstanceId],
        known_to: SeatSet,
        from: Option<Vec<GroupRef>>,
    ) -> GroupRef {
        let group = self.alloc_event_group();
        self.push(Event::Gathered {
            group,
            cards: Latent::new(cards.to_vec(), known_to),
            from,
        });
        group
    }

    /// `cards` を手札に加えた `Enter` の番号。加えた順。
    fn entered_by(&self, cards: &[InstanceId]) -> Vec<GroupRef> {
        let mut wanted = cards.to_vec();
        let mut from = Vec::new();
        for event in self.events().rev() {
            if wanted.is_empty() {
                break;
            }
            match event {
                // 手札から場へ出て、新しいIDになった。
                Event::Rekey { from, to } => {
                    for id in &mut wanted {
                        if id == to {
                            *id = from.truth;
                        }
                    }
                }
                Event::Enter {
                    group,
                    zone: ReserveZone::Hand,
                    cards,
                    ..
                } => {
                    let before = wanted.len();
                    wanted.retain(|id| !cards.truth.contains(id));
                    if wanted.len() != before {
                        from.push(*group);
                    }
                }
                _ => {}
            }
        }
        from.reverse();
        from
    }

    /// 【直接召喚】を持つカードすべて。カードIDの昇順。
    pub(crate) fn direct_summons(&self) -> Arc<[CardId]> {
        Arc::clone(&self.direct_summons)
    }

    /// `seat` が最後に自分のターンの終了を宣言してから今までに、そのデッキの中身が増えたか変わったか。起きたことは両者に見える。
    pub(crate) fn deck_changed_since_turn_end(&self, seat: Seat) -> bool {
        self.events()
            .rev()
            .take_while(|event| {
                !matches!(
                    event,
                    Event::HandGroupQueued { controller, origin: HandOrigin::OwnTurnEnd { .. }, .. }
                        if *controller == seat
                )
            })
            .any(|event| match event {
                Event::Enter { seat: s, zone, .. } => *s == seat && *zone == ReserveZone::Deck,
                Event::Transform { .. } => true,
                Event::TransformKind { seat: s, .. } => *s == seat,
                _ => false,
            })
    }

    /// 出来事を積む。手札で働く能力や、結果を隠す選択肢の解決中は、枚数として見えない出来事を [`Event::Private`] に包む。
    /// 最後のチャンクが `CHUNK` 個たまっていれば、新しいチャンクを始める。
    pub fn push(&mut self, event: Event) {
        let event = match self.private_to {
            Some(owner)
                if matches!(
                    event,
                    Event::Mutate { .. }
                        | Event::Pick { .. }
                        | Event::Transform { .. }
                        | Event::Gathered { .. }
                ) =>
            {
                Event::Private {
                    owner,
                    event: Box::new(event),
                }
            }
            _ => event,
        };
        if let Some(chunk) = self.head.as_mut()
            && let Some(chunk) = Arc::get_mut(chunk)
            && chunk.events.len() < CHUNK
        {
            chunk.events.push(event);
            return;
        }
        let prev = self.head.take();
        self.head = Some(Arc::new(Chunk {
            events: vec![event],
            prev,
        }));
    }

    /// 出来事が作る公開のまとまりの番号。記録に依存する番号なので、`Game` の状態のハッシュには入らない。
    pub fn alloc_group(&mut self) -> GroupRef {
        let group = GroupRef::public(self.next_group);
        self.next_group += 1;
        group
    }

    /// `Pick`・`Transform`・`Gathered` が作るまとまりの番号。
    /// 手札で働く能力や結果を隠す選択肢の解決中は、持ち主の席だけで番号を進める。公開の連番や相手の連番に欠番を残さない。
    fn alloc_event_group(&mut self) -> GroupRef {
        let Some(owner) = self.private_to else {
            return self.alloc_group();
        };
        let index = self.next_private_group[owner.index()];
        self.next_private_group[owner.index()] += 1;
        GroupRef::private(owner, index)
    }

    /// 積んだ出来事を古い順に。
    pub fn events(&self) -> impl DoubleEndedIterator<Item = &Event> {
        let mut chunks: Vec<&Chunk> = Vec::new();
        let mut current = self.head.as_deref();
        while let Some(chunk) = current {
            chunks.push(chunk);
            current = chunk.prev.as_deref();
        }
        chunks
            .into_iter()
            .rev()
            .flat_map(|chunk| chunk.events.iter())
    }

    /// 検証用の記録（`(出来事の番号, 真の集合)`）。検証を有効にしていなければ空。
    pub fn verification(&self) -> &[(usize, Vec<InstanceId>)] {
        &self.expected
    }

    /// 検証用の記録に、出来事の真の当て先（`Mutate`）・真の候補（`Pick`）を積む。
    pub fn expect(&mut self, index: usize, ids: &[InstanceId]) {
        if self.verify {
            self.expected.push((index, ids.to_vec()));
        }
    }

    pub fn len(&self) -> usize {
        let mut count = 0;
        let mut current = self.head.as_deref();
        while let Some(chunk) = current {
            count += chunk.events.len();
            current = chunk.prev.as_deref();
        }
        count
    }

    pub fn is_empty(&self) -> bool {
        self.head.is_none()
    }
}

/// `Game` が持つ記録。ゲームの状態の一部ではないので、`Game` の等値比較とハッシュには入れない。
/// 封をしていない `Game`（探索の複製）は記録を持たない。
#[derive(Clone, Debug, Default)]
pub struct History(Option<Arc<Trace>>);

impl History {
    pub fn sealed(trace: Trace) -> Self {
        Self(Some(Arc::new(trace)))
    }

    pub fn get(&self) -> Option<&Trace> {
        self.0.as_deref()
    }

    pub fn get_mut(&mut self) -> Option<&mut Trace> {
        self.0.as_mut().map(Arc::make_mut)
    }

    pub fn is_sealed(&self) -> bool {
        self.0.is_some()
    }

    /// 記録の当て先の検証が有効か。封をしていなければ偽。
    pub fn verifies(&self) -> bool {
        self.get().is_some_and(|trace| trace.verify)
    }

    /// 検証を有効にする（封をしていなければ何もしない）。
    pub fn set_verify(&mut self, on: bool) {
        if let Some(trace) = self.get_mut() {
            trace.verify = on;
        }
    }

    /// 検証用の記録（`(出来事の番号, 真の集合)`）。
    pub fn verification(&self) -> &[(usize, Vec<InstanceId>)] {
        self.get().map_or(&[], |trace| trace.expected.as_slice())
    }

    /// 出来事の真の当て先（`Mutate`）・真の候補（`Pick`）を積む。検証が切ってあれば何もしない。
    pub fn expect(&mut self, index: usize, ids: &[InstanceId]) {
        if let Some(trace) = self.get_mut()
            && trace.verify
        {
            trace.expected.push((index, ids.to_vec()));
        }
    }

    /// 手札で働く能力や、結果を隠す選択肢の解決の始まりと終わり。前の値を返す。解決中でなければ記録に触れない。
    pub(crate) fn set_private_to(&mut self, owner: Option<Seat>) -> Option<Seat> {
        let current = self.get().and_then(|trace| trace.private_to);
        if current != owner
            && let Some(trace) = self.get_mut()
        {
            trace.private_to = owner;
        }
        current
    }

    /// 封を解く（`Game::detach_with_seed` が作る封の無い盤面）。
    pub fn unseal(&mut self) {
        self.0 = None;
    }

    /// 封をして空の記録を置く。すでに封をしていればそれまでの記録を捨てる。
    /// `direct_summons` は【直接召喚】を持つカードすべて。
    pub(crate) fn seal(&mut self, direct_summons: Arc<[CardId]>) {
        self.0 = Some(Arc::new(Trace {
            direct_summons,
            ..Trace::new()
        }));
    }
}

impl PartialEq for History {
    /// 記録はゲームの状態ではない。
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for History {}

impl core::hash::Hash for History {
    /// 記録は `Game::state_hash` に入れない。
    fn hash<H: core::hash::Hasher>(&self, _: &mut H) {}
}

// ----- 積む所 ---------------------------------------------------------

impl Game {
    /// 封をしているか。封をしていない盤面では何も積まない。
    pub fn is_sealed(&self) -> bool {
        self.history.is_sealed()
    }

    /// 隠れた領域の出来事の記録（封をしていなければ None）。
    pub fn trace(&self) -> Option<&Trace> {
        self.history.get()
    }

    /// 記録の当て先が真の当て先と一致するかの検証を有効にする（開発の検査。封をしていなければ何もしない）。
    /// fuzz が有効にして、食い違いを失敗として報告する。
    pub fn set_trace_verification(&mut self, on: bool) {
        self.history.set_verify(on);
    }

    /// 結果を隠す選択肢の一覧を積む。選んだ結果は積まない [rule:visible.random-option-hidden]。
    /// `group` は選択肢の当て先のまとまり（[`Self::trace_added`]）。封をしていなければ無いので、そのときは積まない。
    pub(crate) fn trace_hidden_options(
        &mut self,
        owner: Seat,
        group: Option<GroupRef>,
        n: u8,
        options: &[Effect],
    ) {
        let Some(group) = group else {
            return;
        };
        let active = self.active();
        if let Some(trace) = self.history.get_mut() {
            trace.push(Event::HiddenOptions {
                owner,
                group,
                n,
                options: options.to_vec(),
                active,
            });
        }
    }

    /// `Owner` の選択肢を解決している間、隠れた領域の出来事を持ち主だけが知るようにして `f` を実行する [rule:visible.random-option-hidden]。
    pub(crate) fn with_private_options<R>(
        &mut self,
        owner: Seat,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let previous = self.history.set_private_to(Some(owner));
        let out = f(self);
        self.history.set_private_to(previous);
        out
    }

    /// 検証用の記録（`(出来事の番号, 真の集合)`）。検証を有効にしていなければ空。
    pub fn trace_verification(&self) -> &[(usize, Vec<InstanceId>)] {
        self.history.verification()
    }

    /// 手札かデッキにカードが入ったことを積む。`known_to` は入った個体を知るプレイヤー。
    /// 積んだまとまりを返す（封をしていなければ None）。
    pub(crate) fn trace_enter(
        &mut self,
        seat: Seat,
        zone: ReserveZone,
        at: usize,
        source: EnterSource,
        cards: &[InstanceId],
        known_to: SeatSet,
    ) -> Option<GroupRef> {
        let trace = self.history.get_mut()?;
        let group = trace.alloc_group();
        trace.push(Event::Enter {
            group,
            seat,
            zone,
            at,
            source,
            cards: Latent::new(cards.to_vec(), known_to),
        });
        Some(group)
    }

    /// 手札かデッキからカードが出たことを積む。`cards` は (個体, カードの種類)。個体を知るのが `known_to`、種類を知るのが `kinds_known_to`。
    pub(crate) fn trace_leave(
        &mut self,
        seat: Seat,
        to: LeaveTo,
        from: ReserveZone,
        cards: &[(InstanceId, CardId)],
        known_to: SeatSet,
        kinds_known_to: SeatSet,
    ) {
        self.push_leave(seat, to, from, None, cards, known_to, kinds_known_to);
    }

    /// デッキから引いたカードが手札の上限で燃えたことを積む。個体は誰も知らず、種類は持ち主だけが知る [rule:zones.hand-limit]。
    pub(crate) fn trace_burned(
        &mut self,
        seat: Seat,
        method: DrawMethod,
        card: InstanceId,
        kind: CardId,
    ) {
        if let Some(trace) = self.history.get_mut() {
            trace.push(Event::Burned {
                seat,
                method,
                card: Latent::secret(card),
                kind: Latent::new(kind, SeatSet::of(seat)),
            });
        }
    }

    /// 手札のカードをプレイしたことを積む。プレイしたカードは公開で、払ったPPなど観測者に見える値を持つ。
    pub(crate) fn trace_played(
        &mut self,
        seat: Seat,
        id: InstanceId,
        card: CardId,
        played: PublicPlay,
    ) {
        self.push_leave(
            seat,
            LeaveTo::Played,
            ReserveZone::Hand,
            Some(played),
            &[(id, card)],
            SeatSet::ALL,
            SeatSet::ALL,
        );
    }

    fn push_leave(
        &mut self,
        seat: Seat,
        to: LeaveTo,
        from: ReserveZone,
        played: Option<PublicPlay>,
        cards: &[(InstanceId, CardId)],
        known_to: SeatSet,
        kinds_known_to: SeatSet,
    ) {
        let Some(trace) = self.history.get_mut() else {
            return;
        };
        trace.push(Event::Leave {
            seat,
            to,
            from,
            played,
            cards: Latent::new(cards.iter().map(|c| c.0).collect(), known_to),
            kinds: Latent::new(cards.iter().map(|c| c.1).collect(), kinds_known_to),
        });
    }

    /// 加えた札でないまとまりを積む。封をしていなければ None。
    pub(crate) fn trace_gathered(
        &mut self,
        cards: &[InstanceId],
        known_to: SeatSet,
    ) -> Option<GroupRef> {
        let trace = self.history.get_mut()?;
        Some(trace.gather(cards, known_to, None))
    }

    /// 同じ段で加えた・引いたカード（同じ発動の前の能力が加えたカードも）のまとまりを積む [rule:referent.same-sentence]。封をしていなければ None。
    /// 結果を隠す選択肢の段では、選択肢を選ぶ前に積む。
    /// `Owner` の選択肢はどれも `Target::Added` に届くので、選んだ選択肢によらず同じまとまりになる [rule:visible.random-option-hidden]。
    /// `known_to` は、まとまりの個体を手札に加えたときに知ったプレイヤー。
    pub(crate) fn trace_added(
        &mut self,
        cards: &[InstanceId],
        known_to: SeatSet,
    ) -> Option<GroupRef> {
        let trace = self.history.get_mut()?;
        let from = trace.entered_by(cards);
        Some(trace.gather(cards, known_to, Some(from)))
    }

    /// 対象のまとまりから場に出した札を積む。まとまりを名指せなければ積まない。
    pub(crate) fn trace_put_from_group(
        &mut self,
        at: Option<&Selector>,
        filter: &CardFilter,
        units: Vec<InstanceId>,
        all: bool,
    ) {
        if let Some(Selector::Group(group)) = at
            && let Some(trace) = self.history.get_mut()
        {
            trace.push(Event::PutFromGroup {
                group: *group,
                filter: filter.clone(),
                units,
                all,
            });
        }
    }
    /// 隠れた領域のカードを選んだことを積み、札を動かすときに渡す [`Picked`] を返す。
    /// `known_to` は選んだ個体の公開範囲、`count_known_to` は枚数の公開範囲。`leaves` は選んだ札がすべて直後に領域を出るか。
    pub(crate) fn trace_pick(
        &mut self,
        from: Selector,
        by: Picker,
        picked: &[InstanceId],
        known_to: SeatSet,
        count_known_to: SeatSet,
        leaves: bool,
        out: Option<GroupRef>,
        candidates: &[InstanceId],
        required: bool,
    ) -> Picked {
        let Some(trace) = self.history.get_mut() else {
            return Picked(None);
        };
        let index = trace.len();
        let group = out.unwrap_or_else(|| trace.alloc_event_group());
        trace.push(Event::Pick {
            from,
            count: Latent::new(picked.len(), count_known_to),
            by,
            out: group,
            picked: Latent::new(picked.to_vec(), known_to),
            leaves,
            required,
        });
        trace.expect(index, candidates);
        Picked(Some(group))
    }

    /// プレイで場に出た個体に、場で振られた新しいIDの対応を積む。プレイは公開なので、対応は両者が知る。
    pub(crate) fn trace_rekey(&mut self, from: InstanceId, to: InstanceId, known_to: SeatSet) {
        let Some(trace) = self.history.get_mut() else {
            return;
        };
        trace.push(Event::Rekey {
            from: Latent::new(from, known_to),
            to,
        });
    }

    /// 手札・デッキでの変身を記録する。前後の個体IDを知るのは `known_to`。
    pub(crate) fn trace_transform(
        &mut self,
        at: Selector,
        from: &[InstanceId],
        into: Latent<CardId>,
        ids: &[InstanceId],
        known_to: SeatSet,
    ) -> Option<GroupRef> {
        let trace = self.history.get_mut()?;
        let index = trace.len();
        let out = trace.alloc_event_group();
        trace.push(Event::Transform {
            at,
            from: Latent::new(from.to_vec(), known_to),
            into,
            out,
            ids: Latent::new(ids.to_vec(), known_to),
        });
        trace.expect(index, from);
        Some(out)
    }

    /// 席の手札とデッキの種類がまとめて変わったことを積む。
    pub(crate) fn trace_transform_kind(
        &mut self,
        seat: Seat,
        from: CardId,
        into: CardId,
        ids: Vec<(InstanceId, InstanceId)>,
    ) {
        if let Some(trace) = self.history.get_mut() {
            trace.push(Event::TransformKind {
                seat,
                from,
                into,
                ids: Latent::new(ids, SeatSet::of(seat)),
            });
        }
    }

    /// 手札内の能力の起点グループを積んだことを積む。
    pub(crate) fn trace_hand_group_queued(
        &mut self,
        controller: Seat,
        origin: &HandOrigin,
        snapshot: &[(InstanceId, CardId)],
        subject: Option<InstanceId>,
        public: HandPublic,
    ) -> Option<GroupRef> {
        let trace = self.history.get_mut()?;
        let group = trace.alloc_group();
        trace.push(Event::HandGroupQueued {
            group,
            controller,
            origin: origin.clone(),
            snapshot: Latent::new(snapshot.to_vec(), SeatSet::of(controller)),
            subject,
            public,
        });
        Some(group)
    }

    /// 積んだ起点グループを展開したことを積む。
    pub(crate) fn trace_hand_group_resolved(
        &mut self,
        group: GroupRef,
        controller: Seat,
        origin: &HandOrigin,
        public: HandPublic,
    ) {
        let Some(trace) = self.history.get_mut() else {
            return;
        };
        trace.push(Event::HandGroupResolved {
            group,
            controller,
            origin: origin.clone(),
            public,
        });
    }

    /// 乱数の結果を積む。`value` は選んだ値で、`n` は候補の数。知る者は区分のとおり。
    /// `drew` は山札から引いたカードとして選んだか。
    pub(crate) fn trace_random(
        &mut self,
        class: RandomClass,
        seat: Seat,
        n: usize,
        value: crate::random::RandomValue,
        drew: bool,
    ) {
        let Some(trace) = self.history.get_mut() else {
            return;
        };
        // 候補の集合が非公開なら、デッキの持ち主にも候補数と抽選結果を公開しない。
        // 抽選結果が分かるのは、選ばれたカードが見える領域に入ったとき。
        let known_to = match class {
            RandomClass::Public => SeatSet::ALL,
            RandomClass::Constrained => SeatSet::NONE,
            RandomClass::Private => SeatSet::of(seat),
        };
        trace.push(Event::Random {
            class,
            seat,
            n: Latent::new(n, known_to),
            value: Latent::new(value, known_to),
            drew,
        });
    }

    /// 絞って引く・出す効果が、適合するカードが無くて引けなかったことを積む。
    pub(crate) fn trace_deck_lacks(&mut self, seat: Seat, filter: DrawFilter, distinct: bool) {
        let Some(trace) = self.history.get_mut() else {
            return;
        };
        trace.push(Event::DeckLacks {
            seat,
            filter,
            distinct,
        });
    }

    /// ターンが始まったことを積む。ここから次の境目までの乱数の値の行は、このターンの下に置く。
    pub(crate) fn trace_turn_start(&mut self, seat: Seat) {
        let Some(trace) = self.history.get_mut() else {
            return;
        };
        trace.push(Event::TurnStart { seat });
    }

    /// `seat` の `zone` で `filter` に適合する札の位置。絞り込みがあるときは中身の無い札を除く。
    /// 変化の適用先を選ぶためだけに使い、対象を確定する判定には使わない。
    /// `filter` のコストの式（`CardFilter::cost`）は記録する側の選択肢に無いので、あってはならない。
    fn visible_matching_indices(
        &self,
        db: &CardDb,
        seat: Seat,
        zone: ReserveZone,
        filter: &CardFilter,
    ) -> Vec<usize> {
        debug_assert!(
            filter.cost.is_none(),
            "the recorded selector's filter has a cost expression"
        );
        let p = self.player(seat);
        let cards: &[ReserveCard] = match zone {
            ReserveZone::Hand => &p.hand,
            ReserveZone::Deck => p.deck.cards(),
        };
        // すべてが対象のときは、カードを読まずに位置を返す（探索のロールアウトで毎ターン呼ばれる）。
        if *filter == CardFilter::ANY {
            return (0..cards.len()).collect();
        }
        (0..cards.len())
            .filter(|&i| {
                cards[i].seen().is_ok_and(|(card, state)| {
                    let def = db.get(card);
                    let cost = match zone {
                        ReserveZone::Hand => state.cost(def),
                        ReserveZone::Deck => state.deck_cost(def),
                    };
                    filter.matches_at(def, cost)
                })
            })
            .collect()
    }

    /// 手札・デッキのカードの可変状態へ `op` を当て、1つの `Mutate` として積む。
    ///
    /// 当てるのは `ids`（呼んだ側が選んだ個体）。`at` は記録の当て先で、当てた個体が無くても積む。
    /// 候補の世界では同じ当て先が別のカードに当たりうるため。
    /// 記録の当て先を実際の変更に使わないのは、記録の誤りが対局に出たり、たどり直しが同じ誤りで見逃したりしないため。
    /// 選んだ個体のうち手札・デッキにあるものを返す。操作を適用できなかったカードと中身の無い札も含む。
    /// 適用できなかったカードを除くと、記録の `Selector` を評価した集合と真の当て先が食い違う。
    pub(crate) fn mutate_reserve(
        &mut self,
        db: &CardDb,
        at: Option<Selector>,
        ids: &[InstanceId],
        op: ReserveMutation,
    ) -> Vec<InstanceId> {
        // 当て先はゲームの意味（呼んだ側が選んだ個体）で決める。
        // 記録の `Selector` はそれとは別に作り、確かめるときにだけ評価する（記録が誤っていてもゲームの振る舞いを変えない）。
        let mut applied = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some((seat, zone, index)) = self.reserve_position(id) else {
                continue;
            };
            let card = match zone {
                ReserveZone::Hand => &mut self.player_mut(seat).hand[index],
                ReserveZone::Deck => &mut self.player_mut(seat).deck[index],
            };
            card.apply_if_seen(db, zone, &op);
            applied.push(id);
        }
        if let Some(at) = at {
            self.commit(Occurrence::Mutate {
                at: Some(at),
                op,
                applied: &applied,
            });
        }
        applied
    }

    /// `seat` の `zone` の `filter` に適合するカードに `op` を当て、`Selector::Zone` で積む。
    ///
    /// 探索のロールアウトで毎ターン呼ばれるので、封をしていない盤面では当てた個体を集めない（たどり直しは `Selector` から当て先を求める）。
    /// 当てた個体を返すのは封をした盤面だけ。
    pub(crate) fn mutate_reserve_zone(
        &mut self,
        db: &CardDb,
        seat: Seat,
        zone: ReserveZone,
        filter: CardFilter,
        op: ReserveMutation,
    ) -> Vec<InstanceId> {
        let sealed = self.is_sealed();
        let applied = self.apply_reserve_mutation_zone(db, seat, zone, &filter, &op);
        // 適合するカードが無くても積む（候補の世界では当たりうる）。封をしていない盤面は積まない。
        if !sealed {
            return applied;
        }
        let at = Selector::Zone {
            seat,
            zone,
            filter: Box::new(filter),
            narrow: Narrow::All,
        };
        self.commit(Occurrence::Mutate {
            at: Some(at),
            op,
            applied: &applied,
        });
        applied
    }

    /// `seat` の `zone` にある `filter` に適合するカードに `op` を適用する。中身の無い札は飛ばす。
    /// 封をしていれば適用した個体を返す。
    pub(crate) fn apply_reserve_mutation_zone(
        &mut self,
        db: &CardDb,
        seat: Seat,
        zone: ReserveZone,
        filter: &CardFilter,
        op: &ReserveMutation,
    ) -> Vec<InstanceId> {
        let sealed = self.is_sealed();
        let mut applied = Vec::new();
        if *filter == CardFilter::ANY {
            // すべてが対象のときは、位置を集めずにその場で当てる。
            let len = match zone {
                ReserveZone::Hand => self.player(seat).hand.len(),
                ReserveZone::Deck => self.player(seat).deck.len(),
            };
            for i in 0..len {
                let card = match zone {
                    ReserveZone::Hand => &mut self.player_mut(seat).hand[i],
                    ReserveZone::Deck => &mut self.player_mut(seat).deck[i],
                };
                card.apply_if_seen(db, zone, op);
                if sealed {
                    applied.push(card.id);
                }
            }
        } else {
            let indices = self.visible_matching_indices(db, seat, zone, filter);
            for i in indices {
                let card = match zone {
                    ReserveZone::Hand => &mut self.player_mut(seat).hand[i],
                    ReserveZone::Deck => &mut self.player_mut(seat).deck[i],
                };
                card.apply_if_seen(db, zone, op);
                if sealed {
                    applied.push(card.id);
                }
            }
        }
        applied
    }

    /// `Mutate` を積む。検証が有効なら、操作を適用できなかったカードも含め、選んだ個体を真の当て先として別に記録する。
    pub(crate) fn trace_mutate(
        &mut self,
        at: Selector,
        op: ReserveMutation,
        applied: &[InstanceId],
    ) {
        let Some(trace) = self.history.get_mut() else {
            return;
        };
        let index = trace.len();
        trace.push(Event::Mutate { at, op });
        trace.expect(index, applied);
    }

    /// 手札かデッキにある個体の領域（手札を先に探す）。
    pub(crate) fn reserve_position(&self, id: InstanceId) -> Option<(Seat, ReserveZone, usize)> {
        for seat in [Seat::First, Seat::Second] {
            let p = self.player(seat);
            if let Some(i) = p.hand.iter().position(|h| h.id == id) {
                return Some((seat, ReserveZone::Hand, i));
            }
            if let Some(i) = p.deck.cards().iter().position(|h| h.id == id) {
                return Some((seat, ReserveZone::Deck, i));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_groups_are_counted_per_seat_without_advancing_public_groups() {
        let mut trace = Trace::new();
        let public = trace.alloc_group();
        trace.private_to = Some(Seat::Second);
        let second = trace.alloc_event_group();
        let second_again = trace.alloc_event_group();
        trace.private_to = Some(Seat::First);
        let first = trace.alloc_event_group();
        trace.private_to = None;
        let public_again = trace.alloc_group();
        assert_eq!(public, GroupRef::public(0));
        assert_eq!(public_again, GroupRef::public(1));
        assert_eq!(second, GroupRef::private(Seat::Second, 0));
        assert_eq!(second_again, GroupRef::private(Seat::Second, 1));
        assert_eq!(first, GroupRef::private(Seat::First, 0));
    }
}
