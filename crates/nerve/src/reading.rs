//! 目が見たものの型と、その1行の読み書き。

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_core::{CardId, Rarity};

use crate::line::{Field, Item, LineError, Parsed, Scalar, Writer};

/// 画面の種類。目が分けるのは対戦中の画面と、それ以外（待機）だけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// 対戦中の画面。
    Battle,
    /// 対戦中とみなせない画面。
    Idle,
}

impl Scene {
    pub fn name(self) -> &'static str {
        match self {
            Scene::Battle => "battle",
            Scene::Idle => "idle",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "battle" => Some(Scene::Battle),
            "idle" => Some(Scene::Idle),
            _ => None,
        }
    }
}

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

    fn parse(word: &str) -> Option<Self> {
        match word {
            "me" => Some(Side::Me),
            "enemy" => Some(Side::Enemy),
            _ => None,
        }
    }
}

/// 画面から測った色の分類。球と縁の光に使う。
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

/// カードIDを決めた段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// 索引のマージンが下限以上だった。
    Index,
    /// 索引のマージンが足りず、相関の判定で決まった。
    Ncc,
    /// 候補が無かった。
    NoCandidates,
    /// 索引のマージンが足りず、相関の判定を使えなかった。
    LowMargin,
    /// 索引のマージンが足りず、相関の判定が断った。
    NccRefused,
}

impl Decision {
    pub fn name(self) -> &'static str {
        match self {
            Decision::Index => "index",
            Decision::Ncc => "ncc",
            Decision::NoCandidates => "no_candidates",
            Decision::LowMargin => "low_margin",
            Decision::NccRefused => "ncc_refused",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "index" => Some(Decision::Index),
            "ncc" => Some(Decision::Ncc),
            "no_candidates" => Some(Decision::NoCandidates),
            "low_margin" => Some(Decision::LowMargin),
            "ncc_refused" => Some(Decision::NccRefused),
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
    pub turn: Option<Side>,
    pub my_pp: Option<u8>,
    pub my_pp_max: Option<u8>,
    pub combo: Option<u8>,
    pub my_hand: Option<u8>,
    pub my_deck: Option<u8>,
    pub my_grave: Option<u8>,
    pub enemy_life: Option<u8>,
    pub my_life: Option<u8>,
    pub enemy_ep: Option<u8>,
    pub enemy_sep: Option<u8>,
    pub my_ep: Option<u8>,
    pub my_sep: Option<u8>,
    pub extra_pp_cooldown: Option<u8>,
    pub extra_pp_side: Option<Side>,
}

/// 1回の読み。目が見たものを、意味づけの手前で持つ。
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub scene: Scene,
    pub hud: Hud,
    /// 手札を読んだときだけ `Some`。空の手札と、読んでいない手札を区別する。
    pub hand: Option<Hand>,
    /// 盤面を読んだときだけ `Some`。
    pub board: Option<Board>,
    pub turn_button: TurnButton,
}

/// 自分の手札。カードは左から右の順。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hand {
    pub cards: Vec<HandCard>,
}

/// 手札の位置ごとのカードの読み。
#[derive(Clone, Debug, PartialEq)]
pub struct HandCard {
    /// 手札の左からの位置（0オリジン）。持ち上げられたカードの穴も1枚として数える。
    pub index: u32,
    /// 同定したカードID。同定できなければ `None`。
    pub card: Option<CardId>,
    /// 一致した名前。表示どおり（カタログ名かスタイル名）。
    pub name: Option<String>,
    /// 名前の帯の見える部分の生のOCRテキスト。
    pub ocr: String,
    /// コストバッジの中心のx座標。フレーム幅に対する割合。
    pub cost_badge_x: f32,
    /// 画像照合によるカードID。
    pub art: Option<CardId>,
    /// 画像照合のマージン。
    pub art_conf: f32,
    /// OCRテキスト1文字あたりの名前照合コスト。
    pub name_rate: Option<f32>,
    /// 一致した名前のマージン。
    pub name_margin: Option<f32>,
}

/// 盤面の読み。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Board {
    pub slots: Vec<BoardSlot>,
    pub amulets: Vec<BoardAmulet>,
    /// カードIDを出すマージンの下限。
    pub gate: f32,
}

/// 検出したフォロワーの枠と、その枠に見えたもの。
#[derive(Clone, Debug, PartialEq)]
pub struct BoardSlot {
    pub side: Side,
    /// その側の枠の中で左からの番号（0オリジン）。読み手は側ごとに0からの連番を求める。
    pub index: u32,
    /// フレームの画素座標。
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// 同定したカードID。同定できなければ `None`。
    pub card: Option<CardId>,
    /// 索引の次点距離と最良距離の差。
    pub margin: f32,
    /// 索引のマージンが足りず、相関の判定でカードIDを出したか。
    pub judged: bool,
    pub decision: Decision,
    /// 相関の判定で決まったときの相関。
    pub ncc: Option<f32>,
    /// フレームの色から読んだレアリティ。
    pub rarity: Option<Rarity>,
    /// カードを包む球の色。
    pub sphere: Option<Colour>,
    /// 縁の光の色。
    pub light: Option<Colour>,
    /// 攻撃力と体力のバッジの間に見えた能力バッジ。
    pub ability_badges: Vec<AbilityBadge>,
}

/// 検出したアミュレットの枠。
#[derive(Clone, Debug, PartialEq)]
pub struct BoardAmulet {
    pub side: Side,
    /// その側のアミュレットの中で左からの番号（0オリジン）。読み手は側ごとに0からの連番を求める。
    pub index: u32,
    /// フレームの画素座標。
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// 同定したカードID。同定できなければ `None`。
    pub card: Option<CardId>,
}

/// ターン終了ボタンに見えたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnButton {
    /// ボタンの色から読んだ手番の側。
    pub side: Option<Side>,
    /// ボタンの周りに緑の輪が見えたか。
    pub green_ring: bool,
}

/// 読みを1行に書く。`writer` は封筒と種別を書いた後のもの。
pub(crate) fn write(writer: &mut Writer, reading: &Reading) {
    writer.word("scene", reading.scene.name());
    write_hud(writer, &reading.hud);
    if let Some(hand) = &reading.hand {
        writer.number("hand.count", hand.cards.len());
        for card in &hand.cards {
            writer.item("hand", &hand_card_item(card));
        }
    }
    if let Some(board) = &reading.board {
        writer.number("board.slots", board.slots.len());
        writer.number("board.amulets", board.amulets.len());
        writer.float("board.gate", board.gate);
        for slot in &board.slots {
            writer.item("board.slot", &board_slot_item(slot));
        }
        for amulet in &board.amulets {
            writer.item("board.amulet", &board_amulet_item(amulet));
        }
    }
    if let Some(side) = reading.turn_button.side {
        writer.word("turn_button.side", side.name());
    }
    writer.flag("turn_button.green_ring", reading.turn_button.green_ring);
}

/// 行の欄から読みを組み立てる。知らない欄は読み飛ばす。
pub(crate) fn read(parsed: &Parsed<'_>) -> Result<Reading, LineError> {
    let scene = required(parsed, "scene", |field| {
        enum_word(field, Scene::parse, "scene")
    })?;
    let hud = read_hud(parsed)?;
    let hand = read_hand(parsed)?;
    let board = read_board(parsed)?;
    let turn_button = read_turn_button(parsed)?;
    Ok(Reading {
        scene,
        hud,
        hand,
        board,
        turn_button,
    })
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
    if let Some(side) = hud.turn {
        writer.word("hud.turn", side.name());
    }
    for (name, value) in [
        ("hud.my_pp", hud.my_pp),
        ("hud.my_pp_max", hud.my_pp_max),
        ("hud.combo", hud.combo),
        ("hud.my_hand", hud.my_hand),
        ("hud.my_deck", hud.my_deck),
        ("hud.my_grave", hud.my_grave),
        ("hud.enemy_life", hud.enemy_life),
        ("hud.my_life", hud.my_life),
        ("hud.enemy_ep", hud.enemy_ep),
        ("hud.enemy_sep", hud.enemy_sep),
        ("hud.my_ep", hud.my_ep),
        ("hud.my_sep", hud.my_sep),
        ("hud.extra_pp_cooldown", hud.extra_pp_cooldown),
    ] {
        if let Some(value) = value {
            writer.number(name, value);
        }
    }
    if let Some(side) = hud.extra_pp_side {
        writer.word("hud.extra_pp_side", side.name());
    }
}

fn read_hud(parsed: &Parsed<'_>) -> Result<Hud, LineError> {
    Ok(Hud {
        enemy_hand: optional(parsed, "hud.enemy_hand", Field::number)?,
        enemy_deck: optional(parsed, "hud.enemy_deck", Field::number)?,
        enemy_grave: optional(parsed, "hud.enemy_grave", Field::number)?,
        enemy_pp: optional(parsed, "hud.enemy_pp", Field::number)?,
        enemy_pp_max: optional(parsed, "hud.enemy_pp_max", Field::number)?,
        turn: optional(parsed, "hud.turn", |field| {
            enum_word(field, Side::parse, "side")
        })?,
        my_pp: optional(parsed, "hud.my_pp", Field::number)?,
        my_pp_max: optional(parsed, "hud.my_pp_max", Field::number)?,
        combo: optional(parsed, "hud.combo", Field::number)?,
        my_hand: optional(parsed, "hud.my_hand", Field::number)?,
        my_deck: optional(parsed, "hud.my_deck", Field::number)?,
        my_grave: optional(parsed, "hud.my_grave", Field::number)?,
        enemy_life: optional(parsed, "hud.enemy_life", Field::number)?,
        my_life: optional(parsed, "hud.my_life", Field::number)?,
        enemy_ep: optional(parsed, "hud.enemy_ep", Field::number)?,
        enemy_sep: optional(parsed, "hud.enemy_sep", Field::number)?,
        my_ep: optional(parsed, "hud.my_ep", Field::number)?,
        my_sep: optional(parsed, "hud.my_sep", Field::number)?,
        extra_pp_cooldown: optional(parsed, "hud.extra_pp_cooldown", Field::number)?,
        extra_pp_side: optional(parsed, "hud.extra_pp_side", |field| {
            enum_word(field, Side::parse, "side")
        })?,
    })
}

fn hand_card_item(card: &HandCard) -> Item {
    let mut item = Item::new();
    item.number(card.index);
    item.optional_number(card.card.map(CardId::raw));
    item.optional_text(card.name.as_deref());
    item.text(&card.ocr);
    item.float(card.cost_badge_x);
    item.optional_number(card.art.map(CardId::raw));
    item.float(card.art_conf);
    item.optional_float(card.name_rate);
    item.optional_float(card.name_margin);
    item
}

fn read_hand(parsed: &Parsed<'_>) -> Result<Option<Hand>, LineError> {
    let items: Vec<&Field<'_>> = parsed
        .fields
        .iter()
        .filter(|field| field.name() == "hand")
        .collect();
    let Some(count) = optional(parsed, "hand.count", Field::number::<usize>)? else {
        if items.is_empty() {
            return Ok(None);
        }
        return Err(parsed.bad("a hand card without the field 'hand.count'"));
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
    Ok(Some(Hand { cards }))
}

fn read_hand_card(field: &Field<'_>, position: usize) -> Result<HandCard, LineError> {
    need_values(field, 9)?;
    let index = item_number(field, 0)?;
    if index != position as u32 {
        return Err(item_error(field, 0, "the card's position"));
    }
    Ok(HandCard {
        index,
        card: item_optional_number::<u32>(field, 1)?.map(CardId::new),
        name: item_optional_text(field, 2)?.map(str::to_string),
        ocr: item_text(field, 3)?.to_string(),
        cost_badge_x: item_float(field, 4)?,
        art: item_optional_number::<u32>(field, 5)?.map(CardId::new),
        art_conf: item_float(field, 6)?,
        name_rate: item_optional_float(field, 7)?,
        name_margin: item_optional_float(field, 8)?,
    })
}

fn board_slot_item(slot: &BoardSlot) -> Item {
    let mut item = Item::new();
    item.word(slot.side.name());
    item.number(slot.index);
    item.float(slot.x0);
    item.float(slot.y0);
    item.float(slot.x1);
    item.float(slot.y1);
    item.optional_number(slot.card.map(CardId::raw));
    item.float(slot.margin);
    item.flag(slot.judged);
    item.word(slot.decision.name());
    item.optional_float(slot.ncc);
    item.optional_word(slot.rarity.map(Rarity::name));
    item.optional_word(slot.sphere.map(Colour::name));
    item.optional_word(slot.light.map(Colour::name));
    if slot.ability_badges.is_empty() {
        item.none();
    } else {
        let mut badges = String::new();
        for (position, badge) in slot.ability_badges.iter().enumerate() {
            if position > 0 {
                badges.push('|');
            }
            badges.push_str(badge.name());
        }
        item.word(&badges);
    }
    item
}

fn board_amulet_item(amulet: &BoardAmulet) -> Item {
    let mut item = Item::new();
    item.word(amulet.side.name());
    item.number(amulet.index);
    item.float(amulet.x0);
    item.float(amulet.y0);
    item.float(amulet.x1);
    item.float(amulet.y1);
    item.optional_number(amulet.card.map(CardId::raw));
    item
}

fn read_board(parsed: &Parsed<'_>) -> Result<Option<Board>, LineError> {
    let slot_items: Vec<&Field<'_>> = parsed
        .fields
        .iter()
        .filter(|field| field.name() == "board.slot")
        .collect();
    let amulet_items: Vec<&Field<'_>> = parsed
        .fields
        .iter()
        .filter(|field| field.name() == "board.amulet")
        .collect();
    let slots = optional(parsed, "board.slots", Field::number::<usize>)?;
    let amulets = optional(parsed, "board.amulets", Field::number::<usize>)?;
    let gate = optional(parsed, "board.gate", Field::float)?;
    let (Some(slots), Some(amulets)) = (slots, amulets) else {
        if slots.is_some() || amulets.is_some() || gate.is_some() {
            return Err(
                parsed.bad("the fields 'board.slots' and 'board.amulets' must appear together")
            );
        }
        if !slot_items.is_empty() || !amulet_items.is_empty() {
            return Err(parsed.bad("a board item without 'board.slots' and 'board.amulets'"));
        }
        return Ok(None);
    };
    let Some(gate) = gate else {
        return Err(parsed.missing("board.gate"));
    };
    if slot_items.len() != slots {
        return Err(parsed.bad(format!(
            "the field 'board.slots' is {slots}, but there are {} slots",
            slot_items.len()
        )));
    }
    if amulet_items.len() != amulets {
        return Err(parsed.bad(format!(
            "the field 'board.amulets' is {amulets}, but there are {} amulets",
            amulet_items.len()
        )));
    }
    let mut read_slots = Vec::with_capacity(slots);
    let mut next_slot = [0u32; 2];
    for field in &slot_items {
        let slot = read_board_slot(field)?;
        let side = side_index(slot.side);
        if slot.index != next_slot[side] {
            return Err(item_error(field, 1, "the side's next position"));
        }
        next_slot[side] += 1;
        read_slots.push(slot);
    }
    let mut read_amulets = Vec::with_capacity(amulets);
    let mut next_amulet = [0u32; 2];
    for field in &amulet_items {
        let amulet = read_board_amulet(field)?;
        let side = side_index(amulet.side);
        if amulet.index != next_amulet[side] {
            return Err(item_error(field, 1, "the side's next position"));
        }
        next_amulet[side] += 1;
        read_amulets.push(amulet);
    }
    Ok(Some(Board {
        slots: read_slots,
        amulets: read_amulets,
        gate,
    }))
}

fn side_index(side: Side) -> usize {
    match side {
        Side::Me => 0,
        Side::Enemy => 1,
    }
}

fn read_board_slot(field: &Field<'_>) -> Result<BoardSlot, LineError> {
    need_values(field, 15)?;
    let side = item_enum(field, 0, Side::parse, "side")?;
    let index = item_number(field, 1)?;
    Ok(BoardSlot {
        side,
        index,
        x0: item_float(field, 2)?,
        y0: item_float(field, 3)?,
        x1: item_float(field, 4)?,
        y1: item_float(field, 5)?,
        card: item_optional_number::<u32>(field, 6)?.map(CardId::new),
        margin: item_float(field, 7)?,
        judged: item_flag(field, 8)?,
        decision: item_enum(field, 9, Decision::parse, "decision")?,
        ncc: item_optional_float(field, 10)?,
        rarity: item_optional_word(field, 11)?
            .map(|word| Rarity::parse(word).ok_or_else(|| item_error(field, 11, "a rarity")))
            .transpose()?,
        sphere: item_optional_word(field, 12)?
            .map(|word| Colour::parse(word).ok_or_else(|| item_error(field, 12, "a colour")))
            .transpose()?,
        light: item_optional_word(field, 13)?
            .map(|word| Colour::parse(word).ok_or_else(|| item_error(field, 13, "a colour")))
            .transpose()?,
        ability_badges: read_badges(field, 14)?,
    })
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

fn read_board_amulet(field: &Field<'_>) -> Result<BoardAmulet, LineError> {
    need_values(field, 7)?;
    let side = item_enum(field, 0, Side::parse, "side")?;
    let index = item_number(field, 1)?;
    Ok(BoardAmulet {
        side,
        index,
        x0: item_float(field, 2)?,
        y0: item_float(field, 3)?,
        x1: item_float(field, 4)?,
        y1: item_float(field, 5)?,
        card: item_optional_number::<u32>(field, 6)?.map(CardId::new),
    })
}

fn read_turn_button(parsed: &Parsed<'_>) -> Result<TurnButton, LineError> {
    Ok(TurnButton {
        side: optional(parsed, "turn_button.side", |field| {
            enum_word(field, Side::parse, "side")
        })?,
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

fn item_text<'f>(field: &'f Field<'_>, position: usize) -> Result<&'f str, LineError> {
    match scalar(field, position)? {
        Scalar::Text(text) => Ok(text),
        Scalar::Word(_) => Err(item_error(field, position, "a quoted string")),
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

fn item_optional_float(field: &Field<'_>, position: usize) -> Result<Option<f32>, LineError> {
    match item_optional(field, position)? {
        None => Ok(None),
        Some(Scalar::Word(word)) => word
            .parse::<f32>()
            .map(Some)
            .map_err(|_| item_error(field, position, "a number")),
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

fn item_optional_text<'f>(
    field: &'f Field<'_>,
    position: usize,
) -> Result<Option<&'f str>, LineError> {
    match item_optional(field, position)? {
        None => Ok(None),
        Some(Scalar::Text(text)) => Ok(Some(text)),
        Some(Scalar::Word(_)) => Err(item_error(field, position, "a quoted string")),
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
