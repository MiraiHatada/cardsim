//! 盤面の文字列とその FNV-1a 64。
//!
//! 記録の `opening`・`end`・`result` の `hash` は、この文字列の FNV-1a 64 [kamo:hash]。
//! 内部の連番（`InstanceId`）・乱数の状態・与えた値の列・記録と経過を入れないので、エンジンが番号の振り方を変えても値が変わらない。
//! 人が読める形なので、食い違ったときは2つの版の文字列を差分で比べられる。

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Display;

use cardsim_core::{
    Activation, BoardLoss, CardId, CardKind, ChoiceFilter, Crest, Deck, DeckBottom, Evolution,
    Faith, FusionFilter, Gained, Game, Held, InstanceId, LeaderArea, LeaderMarks, Outcome, Pending,
    Phase, Player, ReserveCard, Rewrite, Seat, Slot, Tribes, Unit,
};

use crate::deck::class_name;
use crate::hash::Hash;
use crate::reserve;
use crate::syntax::seat_name;

/// 盤面を決まった形の文字列に書き出す [kamo:hash]。
///
/// 改行で区切り、各行は空白1つで区切った語の並び。
/// 語は `キー:値` か、行の名前の語。
/// 0・偽・空の並びを表す語は省く。値の有無を区別する欄は値が無いときだけ省く。語が残らない行や空の区画も省く。
/// 山札は順の無い集まりなので、カードIDと状態の文字列の昇順に並べる。
///
/// 行動と行動の間で呼ぶ。処理待ち（`Game::queue`）が空でなければパニックする。
pub fn board_text(game: &Game) -> String {
    assert!(
        !game.is_resolving(),
        "the board string is taken between steps, but abilities are queued"
    );
    let mut out = String::new();
    Line::default().word("board-text").write(&mut out);
    Line::default()
        .number("turn", game.turn)
        .always("phase", phase_word(game.phase))
        .write(&mut out);
    // `Game` の `players`・`phase`・`turn`・`pending` だけを読む。
    // 入れない欄は、個体の番号そのもの、内部の連番（`next_id`・`next_hidden_id`）、乱数の状態・与えた値の列・記録と経過（`rng`・`given`・`history`・`moments`）、処理待ちの `queue`。
    // `queue` は空を `Game::is_resolving` で確かめる。
    // これらは private で、この crate からは名前を書けない。
    // 欄が増えたときは、core の `Game` と `Deck` のハッシュの分解が止める。
    let locations = locations(game);
    for seat in [Seat::First, Seat::Second] {
        write_player(&mut out, &game.players[seat.index()], seat, &locations);
    }
    if let Some(pending) = &game.pending {
        write_pending(&mut out, pending, &locations);
    }
    out
}

/// 盤面の文字列の FNV-1a 64 [kamo:hash]。
pub fn board_hash(game: &Game) -> Hash {
    Hash::of(board_text(game).as_bytes())
}

/// 盤面の文字列の1行。語を省くかどうかは値の型ごとのメソッドが決める [kamo:hash]。
#[derive(Default)]
struct Line(Vec<String>);

impl Line {
    /// 行の名前を表す語。
    fn word(&mut self, word: &str) -> &mut Self {
        self.0.push(word.to_string());
        self
    }

    /// 位置と番号、名前を持つ値。初期値でも書く。
    fn always(&mut self, key: &str, value: impl Display) -> &mut Self {
        self.0.push(format!("{key}:{value}"));
        self
    }

    /// 数。0なら書かない。
    fn number<N: Display + Default + PartialEq>(&mut self, key: &str, value: N) -> &mut Self {
        self.option(key, (value != N::default()).then_some(value))
    }

    /// 増減量。正の値には `+` を付け、0なら書かない。
    fn signed(&mut self, key: &str, value: i32) -> &mut Self {
        self.option(key, (value != 0).then(|| signed_word(value)))
    }

    /// 真偽。偽なら書かない。
    fn flag(&mut self, key: &str, value: bool) -> &mut Self {
        self.option(key, value.then_some(true))
    }

    /// 並び。`/` で区切り、空なら書かない。
    fn list<T: Display>(&mut self, key: &str, items: impl IntoIterator<Item = T>) -> &mut Self {
        let items: Vec<String> = items.into_iter().map(|item| item.to_string()).collect();
        self.option(key, (!items.is_empty()).then(|| items.join("/")))
    }

    /// `None` なら書かない。`Some` の中身は0や空でも書く。
    fn option(&mut self, key: &str, value: Option<impl Display>) -> &mut Self {
        if let Some(value) = value {
            self.always(key, value);
        }
        self
    }

    /// 行を書き出す。語が1つも無ければ何も書かない。
    fn write(&self, out: &mut String) {
        if !self.0.is_empty() {
            out.push_str(&self.0.join(" "));
            out.push('\n');
        }
    }
}

/// 席ごとの区画。空なら見出しも書かない。
fn write_section(out: &mut String, name: &str, seat: Seat, lines: impl IntoIterator<Item = Line>) {
    let mut lines = lines.into_iter().peekable();
    if lines.peek().is_none() {
        return;
    }
    Line::default().word(name).word(seat_name(seat)).write(out);
    for line in lines {
        line.write(out);
    }
}

/// 個体のIDからその時点の場所の書き方への対応。
///
/// 場・手札・リーダーエリアの位置（1から）。山札は順を持たないので、位置では指さない。
type Locations = BTreeMap<InstanceId, String>;

/// 盤面にある個体の場所。
fn locations(game: &Game) -> Locations {
    let mut locations = Locations::new();
    for seat in [Seat::First, Seat::Second] {
        let player = game.player(seat);
        for (index, card) in player.hand.iter().enumerate() {
            locations.insert(card.id, format!("hand:{}.{}", seat_name(seat), index + 1));
        }
        for (index, unit) in player.board.iter().enumerate() {
            locations.insert(unit.id, format!("unit:{}.{}", seat_name(seat), index + 1));
        }
        for (index, crest) in player.leader_area.crests.iter().enumerate() {
            locations.insert(crest.id, format!("crest:{}.{}", seat_name(seat), index + 1));
        }
    }
    locations
}

/// 個体の場所。どの個体も指さなければ `None`、場所を特定できなければ `gone`。
fn location(locations: &Locations, id: InstanceId) -> Option<String> {
    if id == InstanceId::NONE {
        return None;
    }
    if id == InstanceId::HAND_COPY {
        return Some("hand-copy".to_string());
    }
    Some(
        locations
            .get(&id)
            .cloned()
            .unwrap_or_else(|| "gone".to_string()),
    )
}

/// 席のプレイヤーの欄。
fn write_player(out: &mut String, player: &Player, seat: Seat, locations: &Locations) {
    // 盤面の型は `..` を使わずに分解する。core に欄が足されたらここがコンパイルできなくなる。
    let Player {
        life,
        max_life,
        max_pp,
        pp,
        ep,
        sep,
        deck,
        deck_cost_halvings,
        hand,
        board,
        leader_area,
        cemetery,
        cards_sent_to_cemetery,
        banished,
        turns_taken,
        extra_pp,
        extra_pp_armed,
        evolved_this_turn,
        tally,
        leader_marks,
        leader_damage_taken_bonus,
        deck_bottom,
        combo,
        cards_created,
    } = player;
    Line::default()
        .word("player")
        .word(seat_name(seat))
        .write(out);
    Line::default()
        .number("life", *life)
        .number("max-life", *max_life)
        .number("max-pp", *max_pp)
        .number("pp", *pp)
        .number("ep", *ep)
        .number("sep", *sep)
        .number("deck-cost-halvings", *deck_cost_halvings)
        .number("cemetery", *cemetery)
        .number("cards-sent-to-cemetery", *cards_sent_to_cemetery)
        .number("turns-taken", *turns_taken)
        .list("leader-marks", leader_marks_words(leader_marks.permanent()))
        .list(
            "leader-marks-until-first",
            leader_marks_words(leader_marks.until(Seat::First)),
        )
        .list(
            "leader-marks-until-second",
            leader_marks_words(leader_marks.until(Seat::Second)),
        )
        .number("leader-damage-taken-bonus", *leader_damage_taken_bonus)
        .number("followers-entered", tally.followers_entered)
        .number("battle-evolves", tally.battle_evolves)
        .list("played-original-costs", costs(tally.played_original_costs))
        .number("combo", *combo)
        .number("cards-created", *cards_created)
        .write(out);
    Line::default()
        .flag("extra-pp", *extra_pp)
        .flag("extra-pp-armed", *extra_pp_armed)
        .flag("evolved-this-turn", *evolved_this_turn)
        .flag("attacked-leader-this-turn", tally.attacked_leader_this_turn)
        .flag("attacked-leader-last-turn", tally.attacked_leader_last_turn)
        .always("deck-bottom", deck_bottom_word(*deck_bottom))
        .flag(
            "follower-attacked-this-turn",
            tally.follower_attacked_this_turn,
        )
        .flag("leader-damaged-this-turn", tally.leader_damaged_this_turn)
        .write(out);

    // 手札と場は並びに意味があるので、そのまま書く [kamo:hash]。
    write_section(
        out,
        "hand",
        seat,
        hand.iter().enumerate().map(|(index, card)| {
            let mut line = Line::default();
            push_card(line.always("hand", index + 1), card);
            line
        }),
    );
    write_section(
        out,
        "board",
        seat,
        board
            .iter()
            .enumerate()
            .map(|(index, unit)| unit_line(unit, index, locations)),
    );
    write_section(out, "deck", seat, deck_lines(deck));
    write_section(out, "leader-area", seat, leader_area_lines(leader_area));

    Line::default()
        .list("banished", card_ids(banished))
        .write(out);
    Line::default()
        .list(
            "entered-by-card",
            tally
                .entered_by_card
                .iter()
                .map(|(card, count)| format!("{}.{count}", card.raw())),
        )
        .write(out);
    Line::default()
        .list("artifacts-entered", card_ids(&tally.artifacts_entered))
        .write(out);
    Line::default()
        .list("destroyed-followers", card_ids(&tally.destroyed_followers))
        .write(out);
    Line::default()
        .list(
            "destroyed-followers-this-turn",
            card_ids(&tally.destroyed_followers_this_turn),
        )
        .write(out);
    Line::default()
        .list("destroyed-amulets", card_ids(&tally.destroyed_amulets))
        .write(out);
    // アクトしていないことと、タイプの無いアミュレットだけをアクトしたこと（`-`）を分ける。
    Line::default()
        .option(
            "engaged-amulets-this-turn",
            tally.engaged_amulets_this_turn.map(tribes_or_dash),
        )
        .write(out);
}

/// 山札のカードの行。順の無い集まりなので、カードIDと状態の文字列の昇順に並べる。
///
/// `Deck` の `cards` は private の欄なので分解できず、`Deck::cards` で読む。
fn deck_lines(deck: &Deck) -> impl Iterator<Item = Line> {
    let mut cards: Vec<&ReserveCard> = deck.cards().iter().collect();
    cards.sort_by_key(|card| {
        (
            card.card().raw(),
            reserve::write(card.state()).unwrap_or_default(),
        )
    });
    cards.into_iter().map(|card| {
        let mut line = Line::default();
        push_card(&mut line, card);
        line
    })
}

/// 控えの札の語。`id` は内部の連番なので入れない [kamo:hash]。
fn push_card(line: &mut Line, card: &ReserveCard) {
    line.always("card", card.card().raw()).option(
        "state",
        reserve::write(card.state()).map(|fields| format!("{{{fields}}}")),
    );
}

/// 場のユニットの行。
fn unit_line(unit: &Unit, index: usize, locations: &Locations) -> Line {
    let Unit {
        id: _, // 内部の連番
        card,
        kind,
        atk: _, // 写し。正から書く。
        life,
        max_life,
        keywords: _, // 写し。正から書く。
        atk_parts,
        keyword_parts,
        evolution,
        entered_turn,
        attacks,
        destroyed,
        countdown,
        sigils,
        fused_kinds,
        engage_used,
        once_used,
        seq_step,
        options_used,
        granted,
        held,
        hand_granted,
        board_loss,
        copy_source,
        fused_public,
        tribes,
    } = unit;
    let mut line = Line::default();
    line.always("unit", index + 1)
        .always("card", card.raw())
        .always("kind", kind_word(*kind))
        .number("atk", atk_parts.permanent())
        .signed("atk-until-first", atk_parts.until(Seat::First))
        .signed("atk-until-second", atk_parts.until(Seat::Second))
        .number("life", *life)
        .number("max-life", *max_life)
        .option(
            "keywords",
            reserve::keywords_word(keyword_parts.permanent()),
        )
        .option(
            "keywords-until-first",
            reserve::keywords_word(keyword_parts.until(Seat::First)),
        )
        .option(
            "keywords-until-second",
            reserve::keywords_word(keyword_parts.until(Seat::Second)),
        )
        .option("evolution", evolution_word(*evolution))
        .number("entered-turn", *entered_turn)
        .number("attacks", *attacks)
        .flag("destroyed", *destroyed)
        .option("countdown", *countdown)
        .number("sigils", *sigils)
        .number("fused-kinds", *fused_kinds)
        .flag("engage-used", *engage_used)
        .flag("once-used", *once_used)
        .number("seq-step", *seq_step)
        .number("options-used", *options_used)
        .list("granted", granted_words(granted))
        .list("held", held_numbers(*held))
        .number("hand-granted", *hand_granted)
        .option("board-loss", board_loss_word(*board_loss))
        .option("copy-source", location(locations, *copy_source))
        .flag("fused-public", *fused_public)
        .list("tribes", tribe_ids(*tribes));
    line
}

/// リーダーエリアの【信仰】とクレストの行。
fn leader_area_lines(area: &LeaderArea) -> Vec<Line> {
    let LeaderArea { faiths, crests } = area;
    let mut lines = Vec::new();
    for (index, faith) in faiths.iter().enumerate() {
        let Faith {
            source,
            value,
            granted,
        } = faith;
        let mut line = Line::default();
        line.always("faith", index + 1)
            .always("card", source.raw())
            .number("value", *value)
            .list("granted", faith_granted_words(granted));
        lines.push(line);
    }
    for (index, crest) in crests.iter().enumerate() {
        let Crest {
            id: _, // 内部の連番
            card,
            countdown,
            once_used,
            options_used,
            seq_step,
        } = crest;
        let mut line = Line::default();
        line.always("crest", index + 1)
            .always("card", card.raw())
            .option("countdown", *countdown)
            .flag("once-used", *once_used)
            .number("seq-step", *seq_step)
            .number("options-used", *options_used);
        lines.push(line);
    }
    lines
}

/// 選んでいる途中の盤面。成立の直前の帳簿と、選んでいる起動・枠を書く。
/// 確定の瞬間に積む記録は盤面の状態ではないので入れない。
fn write_pending(out: &mut String, pending: &Pending, locations: &Locations) {
    let Pending {
        activation,
        slots,
        draft,
    } = pending;
    Line::default().word("pending").write(out);
    let before = draft.enactment.before();
    let mut line = Line::default();
    line.word("before")
        .word(seat_name(before.seat))
        .number("pp", before.pp)
        .flag("extra-pp", before.extra_pp)
        .flag("extra-pp-armed", before.extra_pp_armed)
        .number("combo", before.combo)
        .number("ep", before.ep)
        .number("sep", before.sep)
        .flag("evolved-this-turn", before.evolved_this_turn)
        .number("hand-len", before.hand_len);
    if let Some(unit) = &before.unit {
        line.option("target", location(locations, unit.id))
            .option("evolution", evolution_word(unit.evolution))
            .number("atk", unit.atk.permanent())
            .signed("atk-until-first", unit.atk.until(Seat::First))
            .signed("atk-until-second", unit.atk.until(Seat::Second))
            .number("life", unit.life)
            .number("max-life", unit.max_life)
            .flag("engage-used", unit.engage_used);
    }
    line.write(out);
    match activation {
        Activation::Play {
            card,
            enhance,
            played_as,
        } => {
            Line::default()
                .always("activation", "play")
                .number("enhance", *enhance)
                .option("played-as", played_as.map(CardId::raw))
                .write(out);
            let mut line = Line::default();
            push_card(&mut line, card);
            line.write(out);
        }
        Activation::Evolve { unit, super_evolve } => Line::default()
            .always("activation", "evolve")
            .flag("super-evolve", *super_evolve)
            .option("target", location(locations, *unit))
            .write(out),
        Activation::Engage { unit } => Line::default()
            .always("activation", "engage")
            .option("target", location(locations, *unit))
            .write(out),
        Activation::Fuse { card } => Line::default()
            .always("activation", "fuse")
            .option("target", location(locations, *card))
            .write(out),
    }
    for (index, slot) in slots.iter().enumerate() {
        write_slot(out, index, slot, locations);
    }
}

/// 選択の枠。
fn write_slot(out: &mut String, index: usize, slot: &Slot, locations: &Locations) {
    let Slot {
        ability,
        filter,
        count,
        picked,
        picked_leader,
        modes,
    } = slot;
    let mut line = Line::default();
    line.always("slot", index + 1)
        .always("ability", ability + 1);
    push_filter(&mut line, *filter);
    line.number("count", *count)
        .list(
            "picked",
            picked
                .iter()
                .map(|id| location(locations, *id).unwrap_or_else(|| "none".to_string())),
        )
        .flag("picked-leader", *picked_leader)
        .list("modes", modes)
        .write(out);
}

/// 選ぶものの語。
fn push_filter(line: &mut Line, filter: ChoiceFilter) {
    let mut word = |name: &str| {
        line.always("filter", name);
    };
    match filter {
        ChoiceFilter::EnemyFollower => word("enemy-follower"),
        ChoiceFilter::EnemyFollowerOrLeader => word("enemy-follower-or-leader"),
        ChoiceFilter::OtherAllyFollower => word("other-ally-follower"),
        ChoiceFilter::AllyHandFollower => word("ally-hand-follower"),
        ChoiceFilter::AllyHandCard => word("ally-hand-card"),
        ChoiceFilter::AllyHandSpell => word("ally-hand-spell"),
        ChoiceFilter::AllyHandSpellboost => word("ally-hand-spellboost"),
        ChoiceFilter::AllyHandAmulet => word("ally-hand-amulet"),
        ChoiceFilter::AllyFollower => word("ally-follower"),
        ChoiceFilter::AllyCard => word("ally-card"),
        ChoiceFilter::BoardCard => word("board-card"),
        ChoiceFilter::BoardFollower => word("board-follower"),
        ChoiceFilter::OtherFollower => word("other-follower"),
        ChoiceFilter::EnemyBoardCard => word("enemy-board-card"),
        ChoiceFilter::EnemyDamagedFollower => word("enemy-damaged-follower"),
        ChoiceFilter::OtherAllyUnevolvedFollower => word("other-ally-unevolved-follower"),
        ChoiceFilter::EnemySuperEvolvedFollower => word("enemy-super-evolved-follower"),
        ChoiceFilter::EnemyFollowerLifeAtMost(life) => {
            word("enemy-follower-life-at-most");
            line.number("life", life);
        }
        ChoiceFilter::EnemyFollowerAtkAtMost(atk) => {
            word("enemy-follower-atk-at-most");
            line.number("atk", atk);
        }
        ChoiceFilter::AllyFollowerNamed(card) => {
            word("ally-follower-named");
            line.always("card", card.raw());
        }
        ChoiceFilter::AllyFollowerOfTribe(tribe) => {
            word("ally-follower-of-tribe");
            line.list("tribes", tribe_ids(tribe));
        }
        ChoiceFilter::AllyHandFollowerOfTribe { tribe, max_cost } => {
            word("ally-hand-follower-of-tribe");
            line.list("tribes", tribe_ids(tribe))
                .option("max-cost", max_cost);
        }
        ChoiceFilter::AllyFollowerOfOriginalCostAtLeast(cost) => {
            word("ally-follower-of-original-cost-at-least");
            line.number("cost", cost);
        }
        ChoiceFilter::AllyFollowerWithKeyword(keywords) => {
            word("ally-follower-with-keyword");
            line.option("keywords", reserve::keywords_word(keywords));
        }
        ChoiceFilter::FusionMaterial(filter) => {
            word("fusion-material");
            match filter {
                FusionFilter::Kind { kind, class, tribe } => {
                    line.always("kind", kind.map_or("any", kind_word))
                        .always("class", class.map_or("any", class_name))
                        .list("tribes", tribe_ids(tribe));
                }
                FusionFilter::Names(first, second) => {
                    line.always("names", format!("{}/{}", first.raw(), second.raw()));
                }
            }
        }
        ChoiceFilter::Mode(modes) => {
            word("mode");
            line.number("modes", modes);
        }
    }
}

/// 盤面の終わり方。
fn phase_word(phase: Phase) -> String {
    match phase {
        Phase::Mulligan(seat) => format!("mulligan {}", seat_name(seat)),
        Phase::Main(seat) => format!("main {}", seat_name(seat)),
        Phase::Choosing(seat) => format!("choosing {}", seat_name(seat)),
        Phase::Over(Outcome::Win(seat)) => format!("over {}-wins", seat_name(seat)),
        Phase::Over(Outcome::Draw) => "over draw".to_string(),
    }
}

/// カードの種類の語。
fn kind_word(kind: CardKind) -> &'static str {
    match kind {
        CardKind::Follower => "follower",
        CardKind::Spell => "spell",
        CardKind::Amulet => "amulet",
        CardKind::Crest => "crest",
    }
}

/// 進化の語。進化していなければ `None`。
fn evolution_word(evolution: Evolution) -> Option<&'static str> {
    match evolution {
        Evolution::None => None,
        Evolution::Evolved => Some("evolved"),
        Evolution::SuperEvolved => Some("super-evolved"),
    }
}

/// 場で失った能力を表す語。何も失っていなければ `None`。
fn board_loss_word(loss: BoardLoss) -> Option<&'static str> {
    match loss {
        BoardLoss::None => None,
        BoardLoss::LastWords => Some("last-words"),
        BoardLoss::All => Some("all"),
    }
}

/// リーダーの印を表す語をビット順に並べる。
fn leader_marks_words(marks: LeaderMarks) -> impl Iterator<Item = &'static str> {
    [
        (LeaderMarks::BARRIER, "barrier"),
        (LeaderMarks::DAMAGE_CAP_0, "damage-cap-0"),
    ]
    .into_iter()
    .filter(move |&(mark, _)| marks.contains(mark))
    .map(|(_, word)| word)
}

/// デッキの下のカードの語。
fn deck_bottom_word(bottom: DeckBottom) -> &'static str {
    match bottom {
        DeckBottom::Reaper => "reaper",
        DeckBottom::Victory => "victory",
    }
}

/// 整数の表記。正の値にだけ `+` を補う。
fn signed_word(value: i32) -> String {
    if value > 0 {
        format!("+{value}")
    } else {
        value.to_string()
    }
}

/// まだ持っている印刷された能力の番号（1から、昇順）。
fn held_numbers(held: Held) -> impl Iterator<Item = usize> {
    (0..Held::WIDTH)
        .filter(move |&ability| held.holds(ability))
        .map(|ability| ability + 1)
}

/// 付与されたテキストを表す語（`カードID.能力の番号`、番号は1から）。
fn granted_words(granted: &[(CardId, u8)]) -> impl Iterator<Item = String> {
    granted
        .iter()
        .map(|(card, ability)| format!("{}.{}", card.raw(), u16::from(*ability) + 1))
}

/// 信仰に付与されたテキストと書き換えを付与順に書く [kamo:hash]。
fn faith_granted_words(granted: &[Gained]) -> impl Iterator<Item = String> {
    granted.iter().map(|gained| match gained {
        Gained::Text(card, ability) => format!("{}.{}", card.raw(), u16::from(*ability) + 1),
        Gained::Rewrite(Rewrite::ModeCountPlus(n)) => format!("mode-count-plus.{n}"),
        Gained::Rewrite(rewrite) => {
            panic!("a rewrite granted to a faith has no board word: {rewrite:?}")
        }
    })
}

/// カードIDの並び。
fn card_ids(cards: &[CardId]) -> impl Iterator<Item = u32> {
    cards.iter().map(|card| card.raw())
}

/// 公式のタイプIDの並び（ビット順）。
fn tribe_ids(tribes: Tribes) -> impl Iterator<Item = u32> {
    (0..32).filter(move |&id| tribes.matches(Tribes::from_id(id)))
}

/// タイプIDを `/` で区切る。タイプが無ければ `-`。
fn tribes_or_dash(tribes: Tribes) -> String {
    let ids: Vec<String> = tribe_ids(tribes).map(|id| id.to_string()).collect();
    if ids.is_empty() {
        "-".to_string()
    } else {
        ids.join("/")
    }
}

/// ビットが立っているコストを昇順に並べる。
fn costs(bits: u16) -> impl Iterator<Item = u32> {
    (0..u16::BITS).filter(move |&cost| bits & (1 << cost) != 0)
}
