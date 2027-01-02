//! 画面が見る盤面。
//!
//! [`BoardView::build`] が、画面が描くもの（カウンター・クレスト・カード・その絵のキーと印刷の数値・段階）を読み、単純なデータとして渡す。
//! 画面が `Game` の欄を自分で読むことはない。
//! 席ごとに見えるものは [`Visibility`] で決める。
//! 手札は表か「カードの裏」かで、裏の手札はカードIDを持たない。
//! 色・透明度・レイアウトなどの描画方法はGUIが決める。
//!
//! 印刷の値（`printed_atk`・`printed_life`・`printed_cost`）は進化前のカードに印刷された数値。
//! 画面は現在の数値と比べて色を変える。
//! 進化したフォロワーでも、印刷の値は進化前のカードの値にする（進化で増えた分も「変わった」として色を付けるため）。
//!
//! 数値とカードの種類は、開いたデータの `CardDb`（リビジョンを指定したなら巻き戻した定義）から読む。
//! 名前・文面・画像のキー・タイプの名前は目録から読む。

use std::sync::LazyLock;

use cardsim_cards::{CrestCrop, CrestIdTable, crest_id_table};
use cardsim_core::{
    Action, Activation, CardDb, CardDef, CardId, CardKind, Class, DeckBottom, Evolution, Game,
    InstanceId, Keywords, LeaderMarks, Outcome, Phase, ReserveCard, Seat, SigilKind, Tribes,
    ViewEvent,
};
use cardsim_data::{CardCatalog, CardMeta};

use crate::counts::{CountRow, Counter};
use crate::evolved::{EvolvedLine, evolved_lines};
use crate::interaction::Zone;
use crate::moments::shows_hand_card;
use crate::session::{Session, Step};

/// どの席の手札を表で見せてよいか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visibility {
    pub hand_face_up: [bool; 2],
}

impl Visibility {
    /// 今のビューアの規則。
    /// 人間がその席をプレイするか、画面が隠れた情報を見せるとき、その席の手札を表にする。
    pub fn for_seats(human: [bool; 2], show_hidden: bool) -> Self {
        Self {
            hand_face_up: [
                show_hidden || human[Seat::First.index()],
                show_hidden || human[Seat::Second.index()],
            ],
        }
    }

    /// 自分と相手の手札をどちらも裏向きにする。
    pub fn hidden() -> Self {
        Self {
            hand_face_up: [false; 2],
        }
    }

    /// `seat` のエクストラPPの有効化を見せてよいか。
    /// その席を操作する人間か、隠れた情報を見せるときだけ見せる [rule:extra-pp.arm-hidden]。
    pub fn shows_extra_pp_arm(&self, seat: Seat) -> bool {
        self.hand_face_up[seat.index()]
    }
}

/// 席のエクストラPPのスイッチの状態。有効化は持ち主の席にだけ見える [rule:extra-pp.arm-hidden]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtraPp {
    /// なし。
    None,
    /// 権利あり。
    Available,
    /// 有効化中。
    Armed,
}

/// クレストか【信仰】の丸に入れる絵。付与元のカードの絵を丸く切り出す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceView {
    /// 付与元のカードの絵。知らないカードなら `None`。
    pub image_key: Option<String>,
    /// 丸の中心のx座標。絵の幅を1000とする。
    pub x: u32,
    /// 丸の中心のy座標。絵の高さを1000とする。
    pub y: u32,
    /// 丸の直径。絵の幅を1000とする。
    pub diameter: u32,
}

/// クレストか信仰のIDに対応する絵の切り抜き範囲。表に無ければ進化前の絵の中央やや上を切り抜く。
fn crest_crop(id: CardId) -> CrestCrop {
    static TABLE: LazyLock<CrestIdTable> = LazyLock::new(crest_id_table);
    TABLE.get(id).copied().unwrap_or(CrestCrop {
        crest: id,
        evolved: false,
        x: 500,
        y: 350,
        diameter: 195,
    })
}

impl FaceView {
    /// `id` はクレストか信仰のID。
    fn new(catalog: &CardCatalog, id: CardId) -> Self {
        let crop = crest_crop(id);
        let evolution = if crop.evolved {
            Evolution::Evolved
        } else {
            Evolution::None
        };
        Self {
            image_key: image_key(catalog.get(crop.parent()), evolution),
            x: crop.x,
            y: crop.y,
            diameter: crop.diameter,
        }
    }
}

/// 信仰を置いたカードから、信仰のIDを求める。8桁目が2 [fact:card-id.parent]。
fn faith_id(source: CardId) -> CardId {
    CardId::new(source.raw() / 10 * 10 + 2)
}

/// 盤面の丸を識別するキー。クレストは個体IDで、個体IDの無い信仰は持ち主と信仰を置いたカードのIDで区別する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrestKey {
    Crest(InstanceId),
    Faith(Seat, CardId),
}

/// リーダーが持つクレスト。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrestView {
    /// 個体。経過の出来事が指すものと突き合わせる。
    pub instance: InstanceId,
    pub card: CardId,
    /// カード名から「クレスト：」を外したもの。
    pub name: String,
    pub face: FaceView,
    /// 付与元のカード。定義が無ければ `None`。
    pub giver: Option<CardInfo>,
    pub countdown: Option<u8>,
    /// カードが読む数。
    pub counts: Vec<CountRow>,
}

/// リーダーエリアの【信仰】。クレストと同じく両方のプレイヤーに見える。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaithView {
    /// それを置いたカード。名前は信仰の名前になる。
    pub card: CardId,
    pub name: String,
    pub face: FaceView,
    /// 置いたカードの情報。定義が無ければ `None`。
    pub giver: Option<CardInfo>,
    /// 信仰値。
    pub value: u32,
    /// 得ている能力の数（「自分の信仰は「…」を持つ」。繰り返しを含む）。
    pub granted: usize,
}

/// ツールチップが示すカードデータ（印刷されたカードで、変わった状態ではない）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardInfo {
    pub id: CardId,
    pub name: String,
    pub cost: u8,
    pub kind: CardKind,
    pub atk: i32,
    pub life: i32,
    pub tribes: Vec<String>,
    /// 画面に出す文面（行は改行、段の間は空の行）。
    pub text: String,
    /// 進化後の文面を段ごとに分けた行の並び。文面が無いか本体と同じなら `None`（[`evolved_lines`]）。
    pub evolved: Option<Vec<Vec<EvolvedLine>>>,
    /// 【アクセラレート】と【結晶】の形をカードの定義順に並べる。
    pub alt_forms: Vec<AltFormInfo>,
}

/// 別の形の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AltForm {
    /// 【アクセラレート】のスペル。
    Accelerate,
    /// 【結晶】のアミュレット。
    Crystallize,
}

impl AltForm {
    /// 別の形がスペルかアミュレットかで決める。
    ///
    /// # Panics
    ///
    /// フォロワーかクレストを指定した場合。
    fn of(kind: CardKind) -> Self {
        match kind {
            CardKind::Spell => Self::Accelerate,
            CardKind::Amulet => Self::Crystallize,
            CardKind::Follower | CardKind::Crest => {
                unreachable!("an alternate form is a spell or an amulet, not {kind:?}")
            }
        }
    }

    pub fn kind(self) -> CardKind {
        match self {
            Self::Accelerate => CardKind::Spell,
            Self::Crystallize => CardKind::Amulet,
        }
    }
}

/// 別の形。コストは選んだ環境のもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AltFormInfo {
    pub form: AltForm,
    pub cost: u8,
    /// 画面に出す文面（行は改行、段の間は空の行）。
    pub text: String,
}

impl CardInfo {
    fn new(
        def: &CardDef,
        meta: Option<&CardMeta>,
        name: String,
        tribes: Vec<String>,
        alt_forms: Vec<AltFormInfo>,
    ) -> Self {
        Self {
            id: def.id,
            name,
            cost: def.cost,
            kind: def.kind,
            atk: def.atk,
            life: def.life,
            tribes,
            text: meta.map_or_else(String::new, |meta| meta.text.display()),
            evolved: meta.and_then(|meta| {
                meta.evo_text
                    .as_ref()
                    .and_then(|evolved| evolved_lines(&meta.text, evolved))
            }),
            alt_forms,
        }
    }
}

/// 目録の名前・文面と `CardDb` の定義から作る。
/// `CardDb` に無いカードは `None`。
/// タイプは定義のビットから決め、名前は目録のタイプ名を引く。
/// 目録に無いカードも、カードIDテーブルにあれば名前とタイプを `CardDb` から出し、文面は空にする。
fn card_info(
    db: &CardDb,
    catalog: &CardCatalog,
    meta: Option<&CardMeta>,
    id: CardId,
) -> Option<CardInfo> {
    if !db.contains(id) {
        return None;
    }
    let def = db.get(id);
    Some(CardInfo::new(
        def,
        meta,
        card_name(db, meta, id),
        tribe_names(def.tribes, catalog),
        alt_form_infos(db, catalog, def),
    ))
}

/// `def` の別の形。コストと種類は `db`、文面は目録から引き、目録に無い形の文面は空にする。
fn alt_form_infos(db: &CardDb, catalog: &CardCatalog, def: &CardDef) -> Vec<AltFormInfo> {
    def.alt_forms
        .iter()
        .map(|&id| {
            let form = db.get(id);
            AltFormInfo {
                form: AltForm::of(form.kind),
                cost: form.cost,
                text: catalog
                    .get(id)
                    .map_or_else(String::new, |meta| meta.text.display()),
            }
        })
        .collect()
}

/// `tribes` のビットに対応するタイプ名を目録から引く。目録のどのカードにも無いビットは出さない。
pub(crate) fn tribe_names(tribes: Tribes, catalog: &CardCatalog) -> Vec<String> {
    let mut names = std::collections::BTreeMap::new();
    // 目録の名前の並びはタイプIDの順を約束しないので、タイプを1つだけ持つカードから名前を引く。
    for meta in catalog.iter() {
        let mut bits = (0..32).filter(|id| meta.def.tribes.matches(Tribes::from_id(*id)));
        if let (Some(id), None, [name]) = (bits.next(), bits.next(), meta.tribes.as_slice()) {
            names.entry(id).or_insert_with(|| name.clone());
        }
    }
    (0..32)
        .filter(|id| tribes.matches(Tribes::from_id(*id)))
        .filter_map(|id| names.get(&id).cloned())
        .collect()
}

pub(crate) fn card_name(db: &CardDb, meta: Option<&CardMeta>, id: CardId) -> String {
    meta.map_or_else(
        || {
            if db.contains(id) {
                db.get(id).name.clone()
            } else {
                "?".to_string()
            }
        },
        |meta| meta.def.name.clone(),
    )
}

/// 進化前・進化後の画像のキー。進化後の画像が無ければ進化前を使う。
fn image_key(meta: Option<&CardMeta>, evolution: Evolution) -> Option<String> {
    let meta = meta?;
    if evolution == Evolution::None {
        Some(meta.image_hash.clone())
    } else {
        Some(
            meta.evo_image_hash
                .clone()
                .unwrap_or_else(|| meta.image_hash.clone()),
        )
    }
}

/// 場のカードを描画するための情報。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardCardView {
    /// 場の枠（0オリジン）。
    pub slot: usize,
    /// 個体。経過の出来事が指すものと突き合わせる。
    pub instance: InstanceId,
    pub id: CardId,
    pub name: String,
    /// 読み込む絵（進化していれば進化後の絵）。知らないカードなら `None`。
    pub image_key: Option<String>,
    /// カードのクラス。定義が無ければ `None`。
    pub class: Option<Class>,
    pub evolution: Evolution,
    pub keywords: Keywords,
    pub is_follower: bool,
    /// 場のカードの種類。数の代わりに種類の名前を出すときに使う。
    pub kind: CardKind,
    pub stats: BoardStats,
    pub countdown: Option<u8>,
    pub sigils: u8,
    pub has_sigils: bool,
    /// 印の種類（土の印・証拠）。印を持たないカードか、カードを知らなければ `None`。
    pub sigil_kind: Option<SigilKind>,
    pub info: Option<CardInfo>,
    /// カードが読む数。
    pub counts: Vec<CountRow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardStats {
    pub atk: i32,
    pub life: i32,
    pub max_life: i32,
    /// 現時点のコスト。場のカードは手札での変更を引き継がないので、印刷のコストと同じ。
    pub cost: i32,
    /// 絵が示すコスト。
    pub printed_cost: i32,
    /// 進化前の印刷された攻撃力。
    pub printed_atk: i32,
    /// 進化前の印刷された体力。
    pub printed_life: i32,
}

/// 正体を知らない「裏」か、実際のカード。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandView {
    /// カードの裏。正体を示すカードIDは持たない。
    Hidden,
    FaceUp(HandCardView),
}

/// 表の手札のカード。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandCardView {
    /// 個体。場に出ると、場のカードとして新しい個体になる。
    pub instance: InstanceId,
    pub id: CardId,
    pub name: String,
    pub image_key: Option<String>,
    /// カードのクラス。定義が無ければ `None`。
    pub class: Option<Class>,
    /// 手札のカードを描く数値。カードデータが無ければ `None`。
    pub stats: Option<HandStats>,
    pub info: Option<CardInfo>,
    /// カードが読む数。裏の手札は [`HandView::Hidden`] なので持たない。
    pub counts: Vec<CountRow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandStats {
    /// 現時点での手札のコスト（コスト変更を反映）。
    pub cost: i32,
    /// 絵が示すコスト。
    pub printed_cost: i32,
    /// 手札での変更を含む攻撃力。
    pub atk: i32,
    pub life: i32,
    /// 絵が示す攻撃力。
    pub printed_atk: i32,
    pub printed_life: i32,
    pub is_follower: bool,
    pub kind: CardKind,
}

/// `Phase::Choosing` で選んでいるもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChoiceView {
    /// 能力が尋ねているカード。
    pub card: Option<CardId>,
    /// その名前。データが無ければ `"?"`。
    pub card_name: String,
    /// 能力を使うカードの場所。プレイしたカードはどの領域にも無いので `None`（[`PlayingCard`] が持つ）。
    pub source: Option<Zone>,
    /// これまでに選んだ場所。
    pub picked: Vec<Zone>,
    /// 相手のリーダーを選んだか。
    pub picked_leader: bool,
    /// これまでに選んだ【モード】の選択肢。
    pub picked_modes: Vec<usize>,
}

/// プレイしてから対象や【モード】を選び終えるまでのカード。
/// 盤面ではもう手札に無いので、プレイする前の手札から作る。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayingCard {
    pub seat: Seat,
    /// プレイする前の手札での位置。
    pub hand: usize,
    pub card: HandCardView,
}

/// `seat` が盤面 `before` でプレイした手札の `hand` 番のカード。
/// 手札を見せない席では、選んでいることも相手に見えないので `None` [rule:choose.pending-hidden]。
pub(crate) fn playing_card(
    before: &Game,
    db: &CardDb,
    catalog: &CardCatalog,
    seat: Seat,
    hand: usize,
    visibility: Visibility,
) -> Option<PlayingCard> {
    if !visibility.hand_face_up[seat.index()] {
        return None;
    }
    let counter = Counter {
        game: before,
        db,
        catalog,
        visibility,
    };
    let card = before.player(seat).hand.get(hand)?;
    Some(PlayingCard {
        seat,
        hand,
        card: hand_card_view(&counter, seat, card),
    })
}

/// 画面が見せる対局の段階。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhaseView {
    Mulligan { seat: Seat },
    Main { seat: Seat },
    Choosing { seat: Seat, choice: ChoiceView },
    Over { outcome: Outcome },
}

impl PhaseView {
    /// 行動を選ぶプレイヤーの席。終局なら `None`。
    pub fn acting(&self) -> Option<Seat> {
        match self {
            PhaseView::Mulligan { seat }
            | PhaseView::Main { seat }
            | PhaseView::Choosing { seat, .. } => Some(*seat),
            PhaseView::Over { .. } => None,
        }
    }
}

/// 先攻のマリガンを隠す場合は、履歴上のその手の添え字を返す。
/// 後攻の手札だけが見えるときは、後攻が決めるまで先攻が戻した枚数を隠す [fact:screen.mulligan]。
pub(crate) fn concealed_mulligan(steps: &[Step], visibility: Visibility) -> Option<usize> {
    if visibility.hand_face_up != [false, true] {
        return None;
    }
    // 履歴の末尾でマリガンの手番が先攻から後攻に移っていれば、後攻はまだ決めていない。
    let [.., before, last] = steps else {
        return None;
    };
    (before.game.phase == Phase::Mulligan(Seat::First)
        && last.game.phase == Phase::Mulligan(Seat::Second))
    .then(|| steps.len() - 1)
}

/// 手札を非公開にする席の選択開始と途中の `Choose` を、確定まで隠す。
/// [`concealed_mulligan`] の手も隠す。
pub(crate) struct HiddenChoices {
    /// 非表示にする手。添字はセッション内の位置。
    pub hidden: Vec<bool>,
    /// 確定の手に対応する宣言の手。値も添字もセッション内の位置。宣言を隠していなければ `None`。
    pub declaration: Vec<Option<usize>>,
}

impl HiddenChoices {
    pub(crate) fn of(steps: &[Step], visibility: Visibility) -> Self {
        let mut hidden = vec![false; steps.len()];
        let mut declaration = vec![None; steps.len()];
        let mut pending: [Option<usize>; 2] = [None, None];
        if let Some(index) = concealed_mulligan(steps, visibility) {
            hidden[index] = true;
        }
        for index in 1..steps.len() {
            let before = steps[index - 1].game.phase;
            let after = steps[index].game.phase;
            match (before, after, steps[index].action) {
                (Phase::Main(seat), Phase::Choosing(choosing), Some(_))
                    if seat == choosing && !visibility.hand_face_up[choosing.index()] =>
                {
                    hidden[index] = true;
                    pending[choosing.index()] = Some(index);
                }
                (Phase::Choosing(seat), Phase::Choosing(choosing), Some(Action::Choose(_)))
                    if seat == choosing && pending[seat.index()].is_some() =>
                {
                    hidden[index] = true;
                }
                (Phase::Choosing(seat), _, Some(Action::Choose(_)))
                    if pending[seat.index()].is_some() =>
                {
                    declaration[index] = pending[seat.index()].take();
                }
                _ => {}
            }
        }
        Self {
            hidden,
            declaration,
        }
    }
}

/// プレイヤーのカウンターとカード。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatView {
    pub seat: Seat,
    /// 手番の席か（手番として描く）。
    pub active: bool,
    pub life: i32,
    pub max_life: i32,
    /// リーダーが【バリア】を持つ [rule:damage.leader-barrier]。期限つきの分も含む。
    pub leader_barrier: bool,
    /// リーダーが1以上のダメージを0にする能力を持つ [rule:damage.leader-zero-shield]。期限つきの分も含む。
    pub leader_zero_shield: bool,
    /// リーダーが受けるダメージの増加分の合計 [rule:damage.taken-plus-one-stacks]。
    pub leader_damage_taken_bonus: u8,
    pub pp: u8,
    pub max_pp: u8,
    pub ep: u8,
    pub sep: u8,
    pub extra_pp: ExtraPp,
    /// エクストラPPが再び使えるまでのターン数。自分のターンだけを数える。未使用か、もう使えない場合は `None`。
    pub extra_pp_returns_in: Option<u32>,
    /// 得た順。枠は `faiths` の後に続く。
    pub crests: Vec<CrestView>,
    /// リーダーエリアの【信仰】（クレストと5つの枠を共有する）。
    pub faiths: Vec<FaithView>,
    pub deck_len: usize,
    /// デッキの下が勝利のカードか [rule:zones.deck-out]。
    pub deck_victory: bool,
    /// ゲームで見せる墓場の数。
    pub cemetery_count: u32,
    pub hand_len: usize,
    pub combo: u8,
    /// 場のカード。古い順（それぞれが自分の枠を知っている）。
    pub board: Vec<BoardCardView>,
    /// 手札のカード1枚につき1つ。手札の順。
    pub hand: Vec<HandView>,
}

/// 墓場やプレイの履歴に並べるカード（印刷されたカード）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedCardView {
    pub id: CardId,
    pub name: String,
    pub image_key: Option<String>,
    pub info: Option<CardInfo>,
}

impl ListedCardView {
    fn new(db: &CardDb, catalog: &CardCatalog, id: CardId) -> Self {
        let meta = catalog.get(id);
        Self {
            id,
            name: card_name(db, meta, id),
            image_key: meta.map(|meta| meta.image_hash.clone()),
            info: card_info(db, catalog, meta, id),
        }
    }
}

/// 手札からプレイしたカードと、その席のターン数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayedCardView {
    pub turn: u32,
    pub card: ListedCardView,
}

/// 表示位置までに各席が手札からプレイしたカード（先攻・後攻の順）。
/// プレイしたカードは公開されるので、見え方によらず全部を出す。
/// 手札を非公開にする席の選択を伴うプレイは、確定の手の経過に `Played` があれば一覧に加える。
pub(crate) fn played_cards(
    session: &Session,
    db: &CardDb,
    catalog: &CardCatalog,
    visibility: Visibility,
) -> [Vec<PlayedCardView>; 2] {
    let mut plays: [Vec<PlayedCardView>; 2] = [Vec::new(), Vec::new()];
    let all_steps = session.steps();
    let current = session.current();
    let hidden = HiddenChoices::of(all_steps, visibility);
    let steps = &all_steps[..=current];
    for (index, pair) in steps.windows(2).enumerate() {
        let (before, after) = (&pair[0], &pair[1]);
        let step_index = index + 1;
        if hidden.hidden[step_index] {
            continue;
        }
        if hidden.declaration[step_index].is_some() {
            for moment in &after.moments {
                if let ViewEvent::Played { seat, card, .. } = moment.event {
                    let declaration = hidden.declaration[step_index].expect("a declaration");
                    let before_declaration = steps[declaration - 1].game.player(seat).turns_taken;
                    plays[seat.index()].push(PlayedCardView {
                        turn: before_declaration,
                        card: ListedCardView::new(db, catalog, card),
                    });
                }
            }
            continue;
        }
        let Some(Action::Play { hand }) = after.action else {
            continue;
        };
        let Phase::Main(seat) = before.game.phase else {
            continue;
        };
        let Some(card) = before.game.player(seat).hand.get(hand) else {
            continue;
        };
        plays[seat.index()].push(PlayedCardView {
            turn: before.game.player(seat).turns_taken,
            card: ListedCardView::new(db, catalog, card.card()),
        });
    }
    plays
}

/// 表示位置までに各席の墓場へ行ったカード（先攻・後攻の順）。
/// 古い順。
/// 墓場の数は公開。
/// 破壊されたカードとプレイしたスペルは全部を出す。
/// 手札から捨てたカードは、捨てる形によって両者に見えるものと種類を持ち主だけが知るものがある [rule:discard.hand-clue]。
/// 引いてあふれたカードの種類も持ち主だけが知るので、その2つは `visibility` で見せてよいときだけ出す。
/// 「墓場を+n」と【ネクロマンス】はカードを動かさないので、一覧の枚数は墓場の数と合わなくてよい。
pub(crate) fn cemetery_cards(
    session: &Session,
    db: &CardDb,
    catalog: &CardCatalog,
    visibility: Visibility,
) -> [Vec<ListedCardView>; 2] {
    let mut lists: [Vec<ListedCardView>; 2] = [Vec::new(), Vec::new()];
    for step in session.steps()[..=session.current()].iter().skip(1) {
        // 経過の出来事から、墓場へ行ったカードを集める。
        // 破壊と、手札の上限により場から墓場へ行く出来事は、離れる直前にいた側を席として持つ。
        for moment in &step.moments {
            match moment.event {
                ViewEvent::Destroyed { seat, card, .. }
                | ViewEvent::SentToCemetery { seat, card, .. } => {
                    lists[seat.index()].push(ListedCardView::new(db, catalog, card));
                }
                ViewEvent::Discarded { seat, card } => {
                    if shows_hand_card(card.known_to, seat, visibility) {
                        lists[seat.index()].push(ListedCardView::new(db, catalog, card.truth));
                    }
                }
                ViewEvent::Burned { seat, card, .. } => {
                    if shows_hand_card(card.known_to, seat, visibility) {
                        lists[seat.index()].push(ListedCardView::new(db, catalog, card.truth));
                    }
                }
                ViewEvent::PutInCemetery { seat, card } => {
                    lists[seat.index()].push(ListedCardView::new(db, catalog, card));
                }
                _ => {}
            }
        }
    }
    lists
}

impl SeatView {
    pub fn board_card(&self, slot: usize) -> Option<&BoardCardView> {
        self.board.iter().find(|card| card.slot == slot)
    }

    pub fn hand_card(&self, slot: usize) -> Option<&HandCardView> {
        match self.hand.get(slot) {
            Some(HandView::FaceUp(card)) => Some(card),
            Some(HandView::Hidden) | None => None,
        }
    }
}

/// 画面が描くものすべて。両方の席と段階。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardView {
    pub phase: PhaseView,
    /// 手番の席のターン数。先攻・後攻それぞれ1から数える。マリガンと終局は0。
    pub turn: u32,
    pub seats: [SeatView; 2],
}

impl BoardView {
    /// 盤面のビューを作る。
    /// 数値とカードの種類は `db` から、名前・文面・画像のキーは `catalog` から読む。
    pub fn build(game: &Game, db: &CardDb, catalog: &CardCatalog, visibility: Visibility) -> Self {
        let view;
        let game = if matches!(game.phase, Phase::Choosing(seat) if !visibility.hand_face_up[seat.index()])
        {
            view = game.as_seen_by_opponent_during_choosing();
            &view
        } else {
            game
        };
        let active = game.deciding_seat();
        let seats = [Seat::First, Seat::Second]
            .map(|seat| seat_view(game, db, catalog, seat, active == Some(seat), visibility));
        let turn = game
            .deciding_seat()
            .map_or(0, |seat| game.player(seat).turns_taken);
        Self {
            phase: phase_view(game, catalog),
            turn,
            seats,
        }
    }

    pub fn seat(&self, seat: Seat) -> &SeatView {
        &self.seats[seat.index()]
    }
}

fn phase_view(game: &Game, catalog: &CardCatalog) -> PhaseView {
    match game.phase {
        Phase::Mulligan(seat) => PhaseView::Mulligan { seat },
        Phase::Main(seat) => PhaseView::Main { seat },
        Phase::Choosing(seat) => PhaseView::Choosing {
            seat,
            choice: choice_view(game, catalog),
        },
        Phase::Over(outcome) => PhaseView::Over { outcome },
    }
}

fn choice_view(game: &Game, catalog: &CardCatalog) -> ChoiceView {
    let card = game.pending_card();
    let card_name = card
        .and_then(|card| catalog.get(card))
        .map_or("?", |meta| meta.def.name.as_str())
        .to_string();
    let mut choice = ChoiceView {
        card,
        card_name,
        ..ChoiceView::default()
    };
    if let Some(pending) = &game.pending {
        choice.source = match &pending.activation {
            Activation::Play { .. } => None,
            Activation::Evolve { unit, .. } | Activation::Engage { unit } => zone_of(game, *unit),
            Activation::Fuse { card } => zone_of(game, *card),
        };
        for slot in &pending.slots {
            for &id in &slot.picked {
                if let Some(zone) = zone_of(game, id) {
                    choice.picked.push(zone);
                }
            }
            choice.picked_leader |= slot.picked_leader;
            choice
                .picked_modes
                .extend(slot.modes.iter().map(|&mode| usize::from(mode)));
        }
    }
    choice
}

/// 選んだカードがある場所。すでにプレイしたカード（どの領域にも無い）なら `None`。
fn zone_of(game: &Game, id: InstanceId) -> Option<Zone> {
    if let Some((seat, slot)) = game.find_unit(id) {
        return Some(Zone::board(seat, slot));
    }
    [Seat::First, Seat::Second].into_iter().find_map(|seat| {
        game.player(seat)
            .hand
            .iter()
            .position(|card| card.id == id)
            .map(|slot| Zone::hand(seat, slot))
    })
}

fn hand_card_view(counter: &Counter<'_>, seat: Seat, card: &ReserveCard) -> HandCardView {
    let Counter { db, catalog, .. } = *counter;
    let meta = catalog.get(card.card());
    let def = db.contains(card.card()).then(|| db.get(card.card()));
    let stats = def.map(|def| HandStats {
        cost: i32::from(card.cost(def)),
        printed_cost: i32::from(def.cost),
        atk: def.atk + card.atk_mod_total(),
        life: def.life + card.life_mod_total(),
        printed_atk: def.atk,
        printed_life: def.life,
        is_follower: def.kind == CardKind::Follower,
        kind: def.kind,
    });
    HandCardView {
        instance: card.id,
        id: card.card(),
        name: card_name(db, meta, card.card()),
        image_key: meta.map(|meta| meta.image_hash.clone()),
        class: def.map(|def| def.class),
        stats,
        info: card_info(db, catalog, meta, card.card()),
        counts: counter.hand(seat, card.id),
    }
}

fn seat_view(
    game: &Game,
    db: &CardDb,
    catalog: &CardCatalog,
    seat: Seat,
    active: bool,
    visibility: Visibility,
) -> SeatView {
    let player = game.player(seat);
    let extra_pp = if player.extra_pp_armed && visibility.shows_extra_pp_arm(seat) {
        ExtraPp::Armed
    } else if player.extra_pp {
        ExtraPp::Available
    } else {
        ExtraPp::None
    };
    let counter = Counter {
        game,
        db,
        catalog,
        visibility,
    };
    let giver = |id: CardId| card_info(db, catalog, catalog.get(id), id);
    let crests = player
        .leader_area
        .crests
        .iter()
        .map(|crest| CrestView {
            instance: crest.id,
            card: crest.card,
            name: catalog.get(crest.card).map_or_else(
                || card_name(db, None, crest.card),
                |meta| meta.def.name.trim_start_matches("クレスト：").to_string(),
            ),
            face: FaceView::new(catalog, crest.card),
            giver: giver(crest_crop(crest.card).parent()),
            countdown: crest.countdown,
            counts: counter.crest(seat, crest.card, crest.id),
        })
        .collect();
    let faiths = player
        .leader_area
        .faiths
        .iter()
        .map(|faith| FaithView {
            card: faith.source,
            name: card_name(db, catalog.get(faith.source), faith.source),
            face: FaceView::new(catalog, faith_id(faith.source)),
            giver: giver(faith.source),
            value: faith.value,
            granted: faith.granted.len(),
        })
        .collect();
    let board = player
        .board
        .iter()
        .enumerate()
        .map(|(slot, unit)| {
            let meta = catalog.get(unit.card);
            let def = db.contains(unit.card).then(|| db.get(unit.card));
            let (printed_atk, printed_life) =
                def.map_or((unit.atk, unit.max_life), |def| (def.atk, def.life));
            let (cost, printed_cost) =
                def.map_or((0, 0), |def| (i32::from(def.cost), i32::from(def.cost)));
            BoardCardView {
                slot,
                instance: unit.id,
                id: unit.card,
                name: card_name(db, meta, unit.card),
                image_key: image_key(meta, unit.evolution),
                class: def.map(|def| def.class),
                evolution: unit.evolution,
                keywords: unit.keywords,
                is_follower: unit.is_follower(),
                kind: unit.kind,
                stats: BoardStats {
                    atk: unit.atk,
                    life: unit.life,
                    max_life: unit.max_life,
                    cost,
                    printed_cost,
                    printed_atk,
                    printed_life,
                },
                countdown: unit.countdown,
                sigils: unit.sigils,
                has_sigils: unit.has_sigils(),
                sigil_kind: def.and_then(CardDef::sigil_kind),
                info: card_info(db, catalog, meta, unit.card),
                counts: counter.unit(seat, unit),
            }
        })
        .collect();
    let hand = player
        .hand
        .iter()
        .map(|card| {
            if !visibility.hand_face_up[seat.index()] {
                return HandView::Hidden;
            }
            HandView::FaceUp(hand_card_view(&counter, seat, card))
        })
        .collect();
    let marks = player.leader_marks.current(LeaderMarks::NONE);
    SeatView {
        seat,
        active,
        life: player.life,
        max_life: player.max_life,
        leader_barrier: marks.contains(LeaderMarks::BARRIER),
        leader_zero_shield: marks.contains(LeaderMarks::DAMAGE_CAP_0),
        leader_damage_taken_bonus: player.leader_damage_taken_bonus,
        pp: player.pp,
        max_pp: player.max_pp,
        ep: player.ep,
        sep: player.sep,
        extra_pp,
        extra_pp_returns_in: game.extra_pp_returns_in(seat),
        crests,
        faiths,
        deck_len: player.deck.len(),
        deck_victory: player.deck_bottom == DeckBottom::Victory,
        cemetery_count: player.cemetery,
        hand_len: player.hand.len(),
        combo: player.combo,
        board,
        hand,
    }
}
