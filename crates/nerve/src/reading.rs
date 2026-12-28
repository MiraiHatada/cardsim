//! 目が見たものの型と、その1行の読み書き。

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use cardsim_core::{CardId, Rarity};

use crate::line::{Field, Item, LineError, Parsed, Scalar, Writer};

/// 盤面の自分側と相手側。手番の側にも使う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Me,
    Enemy,
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Side::Me => "me",
            Side::Enemy => "enemy",
        }
    }

    pub(crate) fn parse(word: &str) -> Option<Self> {
        match word {
            "me" => Some(Side::Me),
            "enemy" => Some(Side::Enemy),
            _ => None,
        }
    }
}

/// 画面から測った色の分類。縁の光に使う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    Red,
    Orange,
    Yellow,
    Lime,
    Green,
    Cyan,
    Blue,
    Violet,
    Magenta,
}

impl Colour {
    pub fn name(self) -> &'static str {
        match self {
            Colour::Red => "red",
            Colour::Orange => "orange",
            Colour::Yellow => "yellow",
            Colour::Lime => "lime",
            Colour::Green => "green",
            Colour::Cyan => "cyan",
            Colour::Blue => "blue",
            Colour::Violet => "violet",
            Colour::Magenta => "magenta",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "red" => Some(Colour::Red),
            "orange" => Some(Colour::Orange),
            "yellow" => Some(Colour::Yellow),
            "lime" => Some(Colour::Lime),
            "green" => Some(Colour::Green),
            "cyan" => Some(Colour::Cyan),
            "blue" => Some(Colour::Blue),
            "violet" => Some(Colour::Violet),
            "magenta" => Some(Colour::Magenta),
            _ => None,
        }
    }
}

/// 攻撃力と体力のバッジの間に見えた能力バッジ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilityBadge {
    LastWords,
    TurnFlag,
    Bane,
    Drain,
    Engage,
}

impl AbilityBadge {
    pub fn name(self) -> &'static str {
        match self {
            AbilityBadge::LastWords => "last_words",
            AbilityBadge::TurnFlag => "turn_flag",
            AbilityBadge::Bane => "bane",
            AbilityBadge::Drain => "drain",
            AbilityBadge::Engage => "engage",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "last_words" => Some(AbilityBadge::LastWords),
            "turn_flag" => Some(AbilityBadge::TurnFlag),
            "bane" => Some(AbilityBadge::Bane),
            "drain" => Some(AbilityBadge::Drain),
            "engage" => Some(AbilityBadge::Engage),
            _ => None,
        }
    }
}

/// 照合したカードにIDを付けなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unidentified {
    /// カードの位置は検出したが、合う見本が無い。
    /// 絵が見本に無い場合だけでなく、守護の膜やオーラの格子で絵が隠れた場合も含む。
    NoMatch,
    /// 点が足りないか、絵の位置・倍率・傾きが許容範囲外。盤面ではカードの種類が一致しない場合も含む。
    Unclear,
}

impl Unidentified {
    pub fn name(self) -> &'static str {
        match self {
            Unidentified::NoMatch => "no_match",
            Unidentified::Unclear => "unclear",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "no_match" => Some(Unidentified::NoMatch),
            "unclear" => Some(Unidentified::Unclear),
            _ => None,
        }
    }
}

/// エクストラPP（PP+1）ボタンの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtraPpState {
    /// 未使用でボタンが橙。再使用までのターン数（`extra_pp_cooldown`）が出ている間は押せない。
    Ready,
    /// PPの欄に「+1」が出ている。
    Armed,
    /// 使用済みでボタンが灰色。
    Used,
}

impl ExtraPpState {
    pub fn name(self) -> &'static str {
        match self {
            ExtraPpState::Ready => "ready",
            ExtraPpState::Armed => "armed",
            ExtraPpState::Used => "used",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "ready" => Some(ExtraPpState::Ready),
            "armed" => Some(ExtraPpState::Armed),
            "used" => Some(ExtraPpState::Used),
            _ => None,
        }
    }
}

/// HUDの数値とボタンの状態。読めない値は `None`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hud {
    pub enemy_hand: Option<u8>,
    pub enemy_deck: Option<u8>,
    pub enemy_grave: Option<u8>,
    pub enemy_pp: Option<u8>,
    pub enemy_pp_max: Option<u8>,
    pub my_pp: Option<u8>,
    pub my_pp_max: Option<u8>,
    pub my_combo: Option<u8>,
    pub enemy_combo: Option<u8>,
    pub my_hand: Option<u8>,
    pub my_deck: Option<u8>,
    pub my_grave: Option<u8>,
    /// 体力。負けた瞬間は負にもなる。
    pub enemy_life: Option<i16>,
    pub my_life: Option<i16>,
    /// 進化・超進化の残り回数（0〜2）。
    pub enemy_ep: Option<u8>,
    pub enemy_sep: Option<u8>,
    pub my_ep: Option<u8>,
    pub my_sep: Option<u8>,
    /// 進化・超進化の解禁までのターン数。解禁後は数字が表示されないため `None`。
    pub enemy_ep_unlock: Option<u8>,
    pub enemy_sep_unlock: Option<u8>,
    pub my_ep_unlock: Option<u8>,
    pub my_sep_unlock: Option<u8>,
    pub extra_pp_cooldown: Option<u8>,
    pub extra_pp_side: Option<Side>,
    pub extra_pp_state: Option<ExtraPpState>,
}

/// 1回の読み。目が見たものを、意味づけの手前で持つ。
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub hud: Hud,
    /// 認識した手札の並び。未読や判定不能は `None` で、手札0枚を意味しない。
    pub hand: Option<Hand>,
    /// 盤面を読んだときだけ `Some`。
    pub board: Option<Board>,
    /// リーダーの横のクレストと信仰の枠。対戦中の画面で読んだときだけ `Some`。
    pub crests: Option<Crests>,
    pub turn_button: TurnButton,
}

/// 片側のクレストと信仰の枠の数 [rule:crest.shared-slots]。
pub const CREST_SLOTS: usize = 5;

/// リーダーの横のクレストと信仰の枠。どちらの側も、番号は付いた順。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crests {
    pub me: [CrestSlot; CREST_SLOTS],
    pub enemy: [CrestSlot; CREST_SLOTS],
}

/// クレストと信仰の各枠の認識結果。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CrestSlot {
    /// 覆いや演出などで空かどうか判定できない。
    #[default]
    Unknown,
    /// 空の枠が見えた。
    Empty,
    /// クレストか信仰がある。
    Present {
        /// 付与元のカード [fact:card-id.parent]。特定できなければ `None`。
        card: Option<CardId>,
        count: CrestCount,
    },
}

/// クレストと信仰の右下の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrestCount {
    /// 数の札が無い。
    NoBadge,
    Read(u8),
    /// 札の有無を判定できないか、札の数を読み取れない。
    Unreadable,
}

/// 自分の手札の並び方。上げた形では大きな弧を描き、下げた形では右下に小さく並ぶ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandLayout {
    Raised,
    Lowered,
}

impl HandLayout {
    pub fn name(self) -> &'static str {
        match self {
            HandLayout::Raised => "raised",
            HandLayout::Lowered => "lowered",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "raised" => Some(HandLayout::Raised),
            "lowered" => Some(HandLayout::Lowered),
            _ => None,
        }
    }
}

/// 認識した自分の手札。カードは画面の左から順に並び、件数が手札の枚数を表す。
#[derive(Clone, Debug, PartialEq)]
pub struct Hand {
    pub layout: HandLayout,
    pub cards: Vec<HandCard>,
}

/// 手札の位置ごとのカードの読み。
#[derive(Clone, Debug, PartialEq)]
pub struct HandCard {
    /// 手札の左からの位置（0オリジン）。コストのバッジが見えない位置も1枚として数える。
    pub index: u32,
    /// コストバッジが見えたか。偽なら同定結果は空。カードが無いことを意味しない。
    /// カードの持ち上げ、覆い、暗転など、見えなかった理由は区別しない。
    pub seen: bool,
    /// コストバッジの中心のx座標。フレーム幅に対する割合。
    pub cost_badge_x: f32,
    /// 1フレームの絵から同定したカードID。同定できなければ `None`。
    pub card: Option<CardId>,
    /// 見本と相似変換で対応した特徴の数。照合しなければ `None`。
    pub inliers: Option<u32>,
    /// 照合したカードにIDを付けなかった理由。IDを付けたか照合しなかった場合は `None`。
    pub unidentified: Option<Unidentified>,
}

/// 盤面の認識結果。場のカードは側ごとに画面の左から並ぶ。
///
/// 1フレームでは空の場と演出でカードが隠れた場を区別できず、0枚を返すことがある。
/// `index` は両側とも画面の左から振る。相手の場では右のカードが古いので、出た順とは逆になる [rule:order.board]。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Board {
    /// 自分の場の枚数（0〜5）。言い切れなければ `None`。0は確かでないことがある。
    pub my_count: Option<u8>,
    /// 相手の場の枚数（0〜5）。言い切れなければ `None`。0は確かでないことがある。
    pub enemy_count: Option<u8>,
    /// 認識したカード。枚数を判断できた側は、その枚数と同じ件数が番号順に並ぶ。
    pub cards: Vec<BoardCard>,
}

/// 場のカードの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardKind {
    Follower,
    Amulet,
}

impl BoardKind {
    pub fn name(self) -> &'static str {
        match self {
            BoardKind::Follower => "follower",
            BoardKind::Amulet => "amulet",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "follower" => Some(BoardKind::Follower),
            "amulet" => Some(BoardKind::Amulet),
            _ => None,
        }
    }
}

/// 攻撃力・体力を表す数字の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// 元の値（白）。
    Base,
    /// 強化された値（緑）。
    Raised,
    /// ダメージを受けた値（赤）。
    Damaged,
}

impl Tone {
    pub fn name(self) -> &'static str {
        match self {
            Tone::Base => "base",
            Tone::Raised => "raised",
            Tone::Damaged => "damaged",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "base" => Some(Tone::Base),
            "raised" => Some(Tone::Raised),
            "damaged" => Some(Tone::Damaged),
            _ => None,
        }
    }
}

/// 場のカードの認識結果。読み取れない値は `None`。
#[derive(Clone, Debug, PartialEq)]
pub struct BoardCard {
    pub side: Side,
    /// 画面の左から数えた、その側での番号（0オリジン）。枚数を判断できなければ `None`。
    pub index: Option<u32>,
    /// フレームの画素座標。
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// 場のカードの種類。カードIDを答えた枠はそのカードの種類、ほかの枠は数字の欄から読んだ種類。分からなければ `None`。
    pub kind: Option<BoardKind>,
    pub super_evolved: bool,
    /// 進化したか。分からなければ `None`。
    /// フォロワーのIDを答えた枠は、照合した絵が進化後なら `Some(true)`、進化前なら `Some(false)`。
    /// アミュレットのIDを答えた枠は `None`。IDを答えなかった枠は、超進化と読めたときだけ `Some(true)`。
    pub evolved: Option<bool>,
    pub attack: Option<u8>,
    pub attack_tone: Option<Tone>,
    pub health: Option<u8>,
    pub health_tone: Option<Tone>,
    pub countdown: Option<u8>,
    pub stack: Option<u8>,
    /// 1フレームの絵から同定したカードID。同定できなければ `None`。
    pub card: Option<CardId>,
    /// 見本と相似変換で対応した特徴の数。照合しなければ `None`。
    pub inliers: Option<u32>,
    /// 照合したカードにIDを付けなかった理由。IDを付けたか照合しなかった場合は `None`。
    pub unidentified: Option<Unidentified>,
    /// フレームの色から読んだレアリティ。
    pub rarity: Option<Rarity>,
    /// 【守護】の盾が見えるか。超進化を含むフォロワーの枠だけを読む。読めなければ `None`。
    pub ward: Option<bool>,
    /// 【バリア】の球が見えるか。超進化を含むフォロワーの枠だけを読む。読めなければ `None`。
    pub barrier: Option<bool>,
    /// 縁の光の色。
    pub light: Option<Colour>,
    /// 攻撃力と体力のバッジの間に見えた能力バッジ。
    pub ability_badges: Vec<AbilityBadge>,
}

/// ターン終了ボタンに見えたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnButton {
    /// ボタンの周りに緑の輪が見えたか。
    pub green_ring: bool,
}

/// 読みを1行に書く。`writer` は封筒と種別を書いた後のもの。
pub(crate) fn write(writer: &mut Writer, reading: &Reading) {
    write_hud(writer, &reading.hud);
    if let Some(hand) = &reading.hand {
        writer.word("hand.layout", hand.layout.name());
        writer.number("hand.count", hand.cards.len());
        for card in &hand.cards {
            writer.item("hand", &hand_card_item(card));
        }
    }
    if let Some(board) = &reading.board {
        writer.number("board.cards", board.cards.len());
        if let Some(count) = board.my_count {
            writer.number("board.my_count", count);
        }
        if let Some(count) = board.enemy_count {
            writer.number("board.enemy_count", count);
        }
        for card in &board.cards {
            writer.item("board.card", &board_card_item(card));
        }
    }
    if let Some(crests) = &reading.crests {
        write_crests(writer, crests);
    }
    writer.flag("turn_button.green_ring", reading.turn_button.green_ring);
}

/// 行の欄から読みを組み立てる。知らない欄は読み飛ばす。
pub(crate) fn read(parsed: &Parsed<'_>) -> Result<Reading, LineError> {
    let hud = read_hud(parsed)?;
    let hand = read_hand(parsed)?;
    let board = read_board(parsed)?;
    let crests = read_crests(parsed)?;
    let turn_button = read_turn_button(parsed)?;
    Ok(Reading {
        hud,
        hand,
        board,
        crests,
        turn_button,
    })
}

/// 自分の0〜4番、相手の0〜4番の順に1枠ずつ書き出す。
/// 値は、側、番号、状態、カード、数。
fn write_crests(writer: &mut Writer, crests: &Crests) {
    for (side, slots) in [(Side::Me, &crests.me), (Side::Enemy, &crests.enemy)] {
        for (index, slot) in slots.iter().enumerate() {
            let mut item = Item::new();
            item.word(side.name());
            item.number(index);
            let (state, card, count) = match slot {
                CrestSlot::Unknown => ("unknown", None, None),
                CrestSlot::Empty => ("empty", None, None),
                CrestSlot::Present { card, count } => ("present", *card, Some(*count)),
            };
            item.word(state);
            item.optional_number(card.map(CardId::raw));
            match count {
                None => item.none(),
                Some(CrestCount::NoBadge) => item.word("no_badge"),
                Some(CrestCount::Unreadable) => item.word("unreadable"),
                Some(CrestCount::Read(number)) => item.number(number),
            }
            writer.item("crest", &item);
        }
    }
}

fn read_crests(parsed: &Parsed<'_>) -> Result<Option<Crests>, LineError> {
    let items: Vec<&Field<'_>> = parsed
        .fields
        .iter()
        .filter(|field| field.name() == "crest")
        .collect();
    if items.is_empty() {
        return Ok(None);
    }
    if items.len() != 2 * CREST_SLOTS {
        return Err(parsed.bad(format!(
            "the field 'crest' appears {} times, want {}",
            items.len(),
            2 * CREST_SLOTS
        )));
    }
    let mut crests = Crests::default();
    for (position, field) in items.iter().enumerate() {
        let (side, slots) = if position < CREST_SLOTS {
            (Side::Me, &mut crests.me)
        } else {
            (Side::Enemy, &mut crests.enemy)
        };
        let index = position % CREST_SLOTS;
        need_values(field, 5)?;
        if item_enum(field, 0, Side::parse, "side")? != side {
            return Err(item_error(field, 0, "the slot's side"));
        }
        if item_number::<usize>(field, 1)? != index {
            return Err(item_error(field, 1, "the slot's position"));
        }
        slots[index] = read_crest_slot(field)?;
    }
    Ok(Some(crests))
}

/// `present` の枠では数の欄に `-` を使えない。それ以外の枠ではカードと数をともに `-` にする。
fn read_crest_slot(field: &Field<'_>) -> Result<CrestSlot, LineError> {
    let card = item_optional_number::<u32>(field, 3)?.map(CardId::new);
    let count = item_optional_word(field, 4)?
        .map(|word| match word {
            "no_badge" => Ok(CrestCount::NoBadge),
            "unreadable" => Ok(CrestCount::Unreadable),
            _ => word
                .parse()
                .map(CrestCount::Read)
                .map_err(|_| item_error(field, 4, "a count")),
        })
        .transpose()?;
    match (item_word(field, 2)?, card, count) {
        ("unknown", None, None) => Ok(CrestSlot::Unknown),
        ("empty", None, None) => Ok(CrestSlot::Empty),
        ("present", card, Some(count)) => Ok(CrestSlot::Present { card, count }),
        _ => Err(item_error(
            field,
            2,
            "a state that fits the card and the count",
        )),
    }
}

fn write_hud(writer: &mut Writer, hud: &Hud) {
    for (name, value) in [
        ("hud.enemy_hand", hud.enemy_hand),
        ("hud.enemy_deck", hud.enemy_deck),
        ("hud.enemy_grave", hud.enemy_grave),
        ("hud.enemy_pp", hud.enemy_pp),
        ("hud.enemy_pp_max", hud.enemy_pp_max),
    ] {
        if let Some(value) = value {
            writer.number(name, value);
        }
    }
    for (name, value) in [
        ("hud.my_pp", hud.my_pp),
        ("hud.my_pp_max", hud.my_pp_max),
        ("hud.my_combo", hud.my_combo),
        ("hud.enemy_combo", hud.enemy_combo),
        ("hud.my_hand", hud.my_hand),
        ("hud.my_deck", hud.my_deck),
        ("hud.my_grave", hud.my_grave),
    ] {
        if let Some(value) = value {
            writer.number(name, value);
        }
    }
    for (name, value) in [
        ("hud.enemy_life", hud.enemy_life),
        ("hud.my_life", hud.my_life),
    ] {
        if let Some(value) = value {
            writer.number(name, value);
        }
    }
    for (name, value) in [
        ("hud.enemy_ep", hud.enemy_ep),
        ("hud.enemy_sep", hud.enemy_sep),
        ("hud.my_ep", hud.my_ep),
        ("hud.my_sep", hud.my_sep),
        ("hud.enemy_ep_unlock", hud.enemy_ep_unlock),
        ("hud.enemy_sep_unlock", hud.enemy_sep_unlock),
        ("hud.my_ep_unlock", hud.my_ep_unlock),
        ("hud.my_sep_unlock", hud.my_sep_unlock),
        ("hud.extra_pp_cooldown", hud.extra_pp_cooldown),
    ] {
        if let Some(value) = value {
            writer.number(name, value);
        }
    }
    if let Some(side) = hud.extra_pp_side {
        writer.word("hud.extra_pp_side", side.name());
    }
    if let Some(state) = hud.extra_pp_state {
        writer.word("hud.extra_pp_state", state.name());
    }
}

fn read_hud(parsed: &Parsed<'_>) -> Result<Hud, LineError> {
    Ok(Hud {
        enemy_hand: optional(parsed, "hud.enemy_hand", Field::number)?,
        enemy_deck: optional(parsed, "hud.enemy_deck", Field::number)?,
        enemy_grave: optional(parsed, "hud.enemy_grave", Field::number)?,
        enemy_pp: optional(parsed, "hud.enemy_pp", Field::number)?,
        enemy_pp_max: optional(parsed, "hud.enemy_pp_max", Field::number)?,
        my_pp: optional(parsed, "hud.my_pp", Field::number)?,
        my_pp_max: optional(parsed, "hud.my_pp_max", Field::number)?,
        my_combo: optional(parsed, "hud.my_combo", Field::number)?,
        enemy_combo: optional(parsed, "hud.enemy_combo", Field::number)?,
        my_hand: optional(parsed, "hud.my_hand", Field::number)?,
        my_deck: optional(parsed, "hud.my_deck", Field::number)?,
        my_grave: optional(parsed, "hud.my_grave", Field::number)?,
        enemy_life: optional(parsed, "hud.enemy_life", Field::signed)?,
        my_life: optional(parsed, "hud.my_life", Field::signed)?,
        enemy_ep: optional(parsed, "hud.enemy_ep", Field::number)?,
        enemy_sep: optional(parsed, "hud.enemy_sep", Field::number)?,
        my_ep: optional(parsed, "hud.my_ep", Field::number)?,
        my_sep: optional(parsed, "hud.my_sep", Field::number)?,
        enemy_ep_unlock: optional(parsed, "hud.enemy_ep_unlock", Field::number)?,
        enemy_sep_unlock: optional(parsed, "hud.enemy_sep_unlock", Field::number)?,
        my_ep_unlock: optional(parsed, "hud.my_ep_unlock", Field::number)?,
        my_sep_unlock: optional(parsed, "hud.my_sep_unlock", Field::number)?,
        extra_pp_cooldown: optional(parsed, "hud.extra_pp_cooldown", Field::number)?,
        extra_pp_side: optional(parsed, "hud.extra_pp_side", |field| {
            enum_word(field, Side::parse, "side")
        })?,
        extra_pp_state: optional(parsed, "hud.extra_pp_state", |field| {
            enum_word(field, ExtraPpState::parse, "extra PP state")
        })?,
    })
}

fn hand_card_item(card: &HandCard) -> Item {
    let mut item = Item::new();
    item.number(card.index);
    item.flag(card.seen);
    item.float(card.cost_badge_x);
    item.optional_number(card.card.map(CardId::raw));
    item.optional_number(card.inliers);
    item.optional_word(card.unidentified.map(Unidentified::name));
    item
}

fn read_hand(parsed: &Parsed<'_>) -> Result<Option<Hand>, LineError> {
    let items: Vec<&Field<'_>> = parsed
        .fields
        .iter()
        .filter(|field| field.name() == "hand")
        .collect();
    let layout = optional(parsed, "hand.layout", |field| {
        enum_word(field, HandLayout::parse, "hand layout")
    })?;
    let Some(count) = optional(parsed, "hand.count", Field::number::<usize>)? else {
        if items.is_empty() && layout.is_none() {
            return Ok(None);
        }
        return Err(parsed.bad("a hand without the field 'hand.count'"));
    };
    let Some(layout) = layout else {
        return Err(parsed.bad("a hand without the field 'hand.layout'"));
    };
    if items.len() != count {
        return Err(parsed.bad(format!(
            "the field 'hand.count' is {count}, but there are {} hand cards",
            items.len()
        )));
    }
    let mut cards = Vec::with_capacity(count);
    for (position, field) in items.iter().enumerate() {
        cards.push(read_hand_card(field, position)?);
    }
    Ok(Some(Hand { layout, cards }))
}

fn read_hand_card(field: &Field<'_>, position: usize) -> Result<HandCard, LineError> {
    need_values(field, 6)?;
    let index = item_number(field, 0)?;
    if index != position as u32 {
        return Err(item_error(field, 0, "the card's position"));
    }
    let card = HandCard {
        index,
        seen: item_flag(field, 1)?,
        cost_badge_x: item_float(field, 2)?,
        card: item_optional_number::<u32>(field, 3)?.map(CardId::new),
        inliers: item_optional_number::<u32>(field, 4)?,
        unidentified: item_reason(field, 5)?,
    };
    check_identity(field, 4, card.card, card.inliers, card.unidentified)?;
    if !card.seen && card.inliers.is_some() {
        return Err(item_error(field, 1, "true for an identified card"));
    }
    Ok(card)
}

/// 照合したカードには点があり、カードIDと理由のどちらか一方がある。
fn check_identity(
    field: &Field<'_>,
    position: usize,
    card: Option<CardId>,
    inliers: Option<u32>,
    unidentified: Option<Unidentified>,
) -> Result<(), LineError> {
    let answered = card.is_some() || unidentified.is_some();
    if (card.is_some() && unidentified.is_some()) || answered != inliers.is_some() {
        return Err(item_error(
            field,
            position,
            "a card, a reason or neither with the inliers",
        ));
    }
    Ok(())
}

fn item_reason(field: &Field<'_>, position: usize) -> Result<Option<Unidentified>, LineError> {
    item_optional_word(field, position)?
        .map(|word| {
            Unidentified::parse(word).ok_or_else(|| item_error(field, position, "a reason"))
        })
        .transpose()
}

fn board_card_item(card: &BoardCard) -> Item {
    let mut item = Item::new();
    item.word(card.side.name());
    item.optional_number(card.index);
    item.float(card.x0);
    item.float(card.y0);
    item.float(card.x1);
    item.float(card.y1);
    item.optional_word(card.kind.map(BoardKind::name));
    item.flag(card.super_evolved);
    item.optional_word(
        card.evolved
            .map(|evolved| if evolved { "true" } else { "false" }),
    );
    item.optional_number(card.attack);
    item.optional_word(card.attack_tone.map(Tone::name));
    item.optional_number(card.health);
    item.optional_word(card.health_tone.map(Tone::name));
    item.optional_number(card.countdown);
    item.optional_number(card.stack);
    item.optional_number(card.card.map(CardId::raw));
    item.optional_number(card.inliers);
    item.optional_word(card.unidentified.map(Unidentified::name));
    item.optional_word(card.rarity.map(Rarity::name));
    for shown in [card.ward, card.barrier] {
        item.optional_word(shown.map(|shown| if shown { "true" } else { "false" }));
    }
    item.optional_word(card.light.map(Colour::name));
    if card.ability_badges.is_empty() {
        item.none();
    } else {
        let mut badges = String::new();
        for (position, badge) in card.ability_badges.iter().enumerate() {
            if position > 0 {
                badges.push('|');
            }
            badges.push_str(badge.name());
        }
        item.word(&badges);
    }
    item
}

/// 片側の枚数の上限。
const MAX_SIDE_CARDS: u8 = 5;

fn read_board(parsed: &Parsed<'_>) -> Result<Option<Board>, LineError> {
    let items: Vec<&Field<'_>> = parsed
        .fields
        .iter()
        .filter(|field| field.name() == "board.card")
        .collect();
    let cards = optional(parsed, "board.cards", Field::number::<usize>)?;
    let my_count = optional(parsed, "board.my_count", Field::number::<u8>)?;
    let enemy_count = optional(parsed, "board.enemy_count", Field::number::<u8>)?;
    let Some(cards) = cards else {
        if my_count.is_some() || enemy_count.is_some() || !items.is_empty() {
            return Err(parsed.bad("a board field without 'board.cards'"));
        }
        return Ok(None);
    };
    if items.len() != cards {
        return Err(parsed.bad(format!(
            "the field 'board.cards' is {cards}, but there are {} cards",
            items.len()
        )));
    }
    let counts = [my_count, enemy_count];
    if counts.iter().flatten().any(|count| *count > MAX_SIDE_CARDS) {
        return Err(parsed.bad("a side has more than 5 cards"));
    }
    let mut read_cards = Vec::with_capacity(cards);
    let mut next = [0u32; 2];
    for field in &items {
        let card = read_board_card(field)?;
        let side = side_index(card.side);
        let expected = counts[side].map(|_| next[side]);
        if card.index != expected {
            return Err(item_error(field, 1, "the side's next position or '-'"));
        }
        next[side] += 1;
        if next[side] > u32::from(MAX_SIDE_CARDS) {
            return Err(parsed.bad("a side has more than 5 cards"));
        }
        read_cards.push(card);
    }
    for side in 0..2 {
        if counts[side].is_some_and(|count| u32::from(count) != next[side]) {
            return Err(parsed.bad("a side's count does not match its cards"));
        }
    }
    Ok(Some(Board {
        my_count,
        enemy_count,
        cards: read_cards,
    }))
}

fn side_index(side: Side) -> usize {
    match side {
        Side::Me => 0,
        Side::Enemy => 1,
    }
}

fn read_board_card(field: &Field<'_>) -> Result<BoardCard, LineError> {
    need_values(field, 23)?;
    let word = |position: usize| item_optional_word(field, position);
    let flag = |position: usize| match word(position)? {
        None => Ok(None),
        Some("true") => Ok(Some(true)),
        Some("false") => Ok(Some(false)),
        Some(_) => Err(item_error(field, position, "'true', 'false' or '-'")),
    };
    let tone = |position: usize| {
        word(position)?
            .map(|word| Tone::parse(word).ok_or_else(|| item_error(field, position, "a tone")))
            .transpose()
    };
    let colour = |position: usize| {
        word(position)?
            .map(|word| Colour::parse(word).ok_or_else(|| item_error(field, position, "a colour")))
            .transpose()
    };
    let card = BoardCard {
        side: item_enum(field, 0, Side::parse, "side")?,
        index: item_optional_number::<u32>(field, 1)?,
        x0: item_float(field, 2)?,
        y0: item_float(field, 3)?,
        x1: item_float(field, 4)?,
        y1: item_float(field, 5)?,
        kind: word(6)?
            .map(|word| BoardKind::parse(word).ok_or_else(|| item_error(field, 6, "a kind")))
            .transpose()?,
        super_evolved: item_flag(field, 7)?,
        evolved: flag(8)?,
        attack: item_optional_number::<u8>(field, 9)?,
        attack_tone: tone(10)?,
        health: item_optional_number::<u8>(field, 11)?,
        health_tone: tone(12)?,
        countdown: item_optional_number::<u8>(field, 13)?,
        stack: item_optional_number::<u8>(field, 14)?,
        card: item_optional_number::<u32>(field, 15)?.map(CardId::new),
        inliers: item_optional_number::<u32>(field, 16)?,
        unidentified: item_reason(field, 17)?,
        rarity: word(18)?
            .map(|word| Rarity::parse(word).ok_or_else(|| item_error(field, 18, "a rarity")))
            .transpose()?,
        ward: flag(19)?,
        barrier: flag(20)?,
        light: colour(21)?,
        ability_badges: read_badges(field, 22)?,
    };
    check_identity(field, 17, card.card, card.inliers, card.unidentified)?;
    if (card.attack.is_none() && card.attack_tone.is_some())
        || (card.health.is_none() && card.health_tone.is_some())
    {
        return Err(item_error(field, 10, "no tone without a value"));
    }
    Ok(card)
}

fn read_badges(field: &Field<'_>, position: usize) -> Result<Vec<AbilityBadge>, LineError> {
    let Some(word) = item_optional_word(field, position)? else {
        return Ok(Vec::new());
    };
    word.split('|')
        .map(|part| {
            AbilityBadge::parse(part)
                .ok_or_else(|| item_error(field, position, "an ability badge or '-'"))
        })
        .collect()
}

fn read_turn_button(parsed: &Parsed<'_>) -> Result<TurnButton, LineError> {
    Ok(TurnButton {
        green_ring: required(parsed, "turn_button.green_ring", Field::flag)?,
    })
}

fn required<'p, 'a, T>(
    parsed: &'p Parsed<'a>,
    name: &str,
    read: impl Fn(&'p Field<'a>) -> Result<T, LineError>,
) -> Result<T, LineError> {
    match parsed.field(name) {
        Some(field) => read(field),
        None => Err(parsed.missing(name)),
    }
}

fn optional<'p, 'a, T>(
    parsed: &'p Parsed<'a>,
    name: &str,
    read: impl Fn(&'p Field<'a>) -> Result<T, LineError>,
) -> Result<Option<T>, LineError> {
    match parsed.field(name) {
        Some(field) => read(field).map(Some),
        None => Ok(None),
    }
}

fn enum_word<T>(
    field: &Field<'_>,
    parse: impl Fn(&str) -> Option<T>,
    what: &str,
) -> Result<T, LineError> {
    let word = field.word()?;
    parse(word).ok_or_else(|| LineError::new(format!("unknown {what} '{word}'"), field.at()))
}

fn item_enum<T>(
    field: &Field<'_>,
    position: usize,
    parse: impl Fn(&str) -> Option<T>,
    what: &str,
) -> Result<T, LineError> {
    let word = item_word(field, position)?;
    parse(word).ok_or_else(|| item_error(field, position, what))
}

fn item_number<T: TryFrom<u64>>(field: &Field<'_>, position: usize) -> Result<T, LineError> {
    let word = item_word(field, position)?;
    let value = word
        .parse::<u64>()
        .map_err(|_| item_error(field, position, "a number"))?;
    T::try_from(value).map_err(|_| item_error(field, position, "a number that fits"))
}

fn item_float(field: &Field<'_>, position: usize) -> Result<f32, LineError> {
    let word = item_word(field, position)?;
    word.parse::<f32>()
        .map_err(|_| item_error(field, position, "a number"))
}

fn item_flag(field: &Field<'_>, position: usize) -> Result<bool, LineError> {
    match item_word(field, position)? {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(item_error(field, position, "true or false")),
    }
}

fn item_word<'a>(field: &Field<'a>, position: usize) -> Result<&'a str, LineError> {
    match scalar(field, position)? {
        Scalar::Word(word) => Ok(*word),
        Scalar::Text(_) => Err(item_error(field, position, "an unquoted word")),
    }
}

fn item_optional_number<T: TryFrom<u64>>(
    field: &Field<'_>,
    position: usize,
) -> Result<Option<T>, LineError> {
    match item_optional(field, position)? {
        None => Ok(None),
        Some(Scalar::Word(word)) => {
            let value = word
                .parse::<u64>()
                .map_err(|_| item_error(field, position, "a number"))?;
            T::try_from(value)
                .map(Some)
                .map_err(|_| item_error(field, position, "a number that fits"))
        }
        Some(Scalar::Text(_)) => Err(item_error(field, position, "an unquoted word")),
    }
}

fn item_optional_word<'a>(
    field: &Field<'a>,
    position: usize,
) -> Result<Option<&'a str>, LineError> {
    match item_optional(field, position)? {
        None => Ok(None),
        Some(Scalar::Word(word)) => Ok(Some(*word)),
        Some(Scalar::Text(_)) => Err(item_error(field, position, "an unquoted word")),
    }
}

fn item_optional<'f, 'a>(
    field: &'f Field<'a>,
    position: usize,
) -> Result<Option<&'f Scalar<'a>>, LineError> {
    let value = scalar(field, position)?;
    match value {
        Scalar::Word("-") => Ok(None),
        _ => Ok(Some(value)),
    }
}

fn scalar<'f, 'a>(field: &'f Field<'a>, position: usize) -> Result<&'f Scalar<'a>, LineError> {
    field.values().get(position).ok_or_else(|| {
        LineError::new(
            format!("the field '{}' has too few values", field.name()),
            field.at(),
        )
    })
}

fn need_values(field: &Field<'_>, want: usize) -> Result<(), LineError> {
    if field.values().len() < want {
        return Err(LineError::new(
            format!(
                "the field '{}' has {} values, want {want}",
                field.name(),
                field.values().len()
            ),
            field.at(),
        ));
    }
    Ok(())
}

fn item_error(field: &Field<'_>, position: usize, what: &str) -> LineError {
    LineError::new(
        format!(
            "the field '{}' wants {what} at value {position}",
            field.name()
        ),
        field.at(),
    )
}
