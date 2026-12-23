//! 盤面の文字列とその FNV-1a 64。
//!
//! 記録の `opening`・`end`・`result` の `hash` は、この文字列の FNV-1a 64 [kamo:hash]。
//! 内部の連番（`InstanceId`）・乱数の状態・与えた値の列・記録と経過を入れないので、エンジンが番号の振り方を変えても値が変わらない。
//! 人が読める形なので、食い違ったときは2つの版の文字列を差分で比べられる。

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::{
    Activation, BoardLoss, CardId, CardKind, ChoiceFilter, Crest, Deck, DeckBottom, Evolution,
    Faith, FusionFilter, Gained, Game, Held, InstanceId, Keywords, LeaderArea, LeaderMarks,
    Outcome, Pending, Phase, Player, ReserveCard, Rewrite, Seat, Slot, Tribes, Unit,
};

use crate::deck::class_name;
use crate::hash::Hash;
use crate::reserve;
use crate::syntax::seat_name;

/// 盤面を決まった形の文字列に書き出す [kamo:hash]。
///
/// 改行で区切り、各行は空白1つで区切った語の並び。
/// 語は `キー:値` か、行の名前の語。
/// 山札は順の無い集まりなので、カードIDと状態の文字列の昇順に並べる。
///
/// 行動と行動の間で呼ぶ。処理待ち（`Game::queue`）が空でなければパニックする。
pub fn board_text(game: &Game) -> String {
    assert!(
        !game.is_resolving(),
        "the board string is taken between steps, but abilities are queued"
    );
    let mut out = String::new();
    out.push_str("board-text\n");
    write_words(
        &mut out,
        &[
            format!("turn:{}", game.turn),
            format!("phase:{}", phase_word(game.phase)),
        ],
    );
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

/// 個体を指す語。盤面に無ければ `gone`。
fn location(locations: &Locations, id: InstanceId) -> String {
    if id == InstanceId::NONE {
        return "none".to_string();
    }
    if id == InstanceId::HAND_COPY {
        return "hand-copy".to_string();
    }
    locations
        .get(&id)
        .cloned()
        .unwrap_or_else(|| "gone".to_string())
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
    write_words(out, &["player".to_string(), seat_name(seat).to_string()]);
    write_words(
        out,
        &[
            format!("life:{life}"),
            format!("max-life:{max_life}"),
            format!("max-pp:{max_pp}"),
            format!("pp:{pp}"),
            format!("ep:{ep}"),
            format!("sep:{sep}"),
            format!("deck-cost-halvings:{deck_cost_halvings}"),
            format!("cemetery:{cemetery}"),
            format!("cards-sent-to-cemetery:{cards_sent_to_cemetery}"),
            format!("turns-taken:{turns_taken}"),
            format!(
                "leader-marks:{}",
                leader_marks_word(leader_marks.permanent())
            ),
            format!(
                "leader-marks-until-first:{}",
                leader_marks_word(leader_marks.until(Seat::First))
            ),
            format!(
                "leader-marks-until-second:{}",
                leader_marks_word(leader_marks.until(Seat::Second))
            ),
            format!("leader-damage-taken-bonus:{leader_damage_taken_bonus}"),
            format!("followers-entered:{}", tally.followers_entered),
            format!("battle-evolves:{}", tally.battle_evolves),
            format!(
                "played-original-costs:{}",
                costs_word(tally.played_original_costs)
            ),
            format!("combo:{combo}"),
            format!("cards-created:{cards_created}"),
        ],
    );
    write_words(
        out,
        &[
            format!("extra-pp:{extra_pp}"),
            format!("extra-pp-armed:{extra_pp_armed}"),
            format!("evolved-this-turn:{evolved_this_turn}"),
            format!(
                "attacked-leader-this-turn:{}",
                tally.attacked_leader_this_turn
            ),
            format!(
                "attacked-leader-last-turn:{}",
                tally.attacked_leader_last_turn
            ),
            format!("deck-bottom:{}", deck_bottom_word(*deck_bottom)),
            format!(
                "follower-attacked-this-turn:{}",
                tally.follower_attacked_this_turn
            ),
            format!(
                "leader-damaged-this-turn:{}",
                tally.leader_damaged_this_turn
            ),
        ],
    );

    // 手札と場は並びに意味があるので、そのまま書く [kamo:hash]。
    write_words(out, &["hand".to_string(), seat_name(seat).to_string()]);
    for (index, card) in hand.iter().enumerate() {
        let mut words = vec![format!("hand:{}", index + 1)];
        words.extend(card_words(card));
        write_words(out, &words);
    }
    write_words(out, &["board".to_string(), seat_name(seat).to_string()]);
    for (index, unit) in board.iter().enumerate() {
        write_words(out, &unit_words(unit, index, locations));
    }

    write_words(out, &["deck".to_string(), seat_name(seat).to_string()]);
    for card in deck_words(deck) {
        write_words(out, &card);
    }

    write_words(
        out,
        &["leader-area".to_string(), seat_name(seat).to_string()],
    );
    write_leader_area(out, leader_area);

    write_words(out, &[format!("banished:{}", cards_word(banished))]);
    let entered_by_card: Vec<String> = tally
        .entered_by_card
        .iter()
        .map(|(card, count)| format!("{}.{count}", card.raw()))
        .collect();
    write_words(
        out,
        &[format!(
            "entered-by-card:{}",
            numbers_or_dash(&entered_by_card)
        )],
    );
    write_words(
        out,
        &[format!(
            "artifacts-entered:{}",
            cards_word(&tally.artifacts_entered)
        )],
    );
    write_words(
        out,
        &[format!(
            "destroyed-followers:{}",
            cards_word(&tally.destroyed_followers)
        )],
    );
    write_words(
        out,
        &[format!(
            "destroyed-followers-this-turn:{}",
            cards_word(&tally.destroyed_followers_this_turn)
        )],
    );
    write_words(
        out,
        &[format!(
            "destroyed-amulets:{}",
            cards_word(&tally.destroyed_amulets)
        )],
    );
    write_words(
        out,
        &[format!(
            "engaged-amulets-this-turn:{}",
            match tally.engaged_amulets_this_turn {
                None => "none".to_string(),
                Some(tribes) => tribes_word(tribes),
            }
        )],
    );
}

/// 山札のカード。順の無い集まりなので、カードIDと状態の文字列の昇順に並べる。
///
/// `Deck` の `cards` は private の欄なので分解できず、`Deck::cards` で読む。
fn deck_words(deck: &Deck) -> Vec<Vec<String>> {
    let mut cards: Vec<&ReserveCard> = deck.cards().iter().collect();
    cards.sort_by_key(|card| {
        (
            card.card().raw(),
            reserve::write(card.state()).unwrap_or_default(),
        )
    });
    cards.into_iter().map(card_words).collect()
}

/// 控えの札の語。`id` は内部の連番なので入れない [kamo:hash]。
fn card_words(card: &ReserveCard) -> Vec<String> {
    let mut words = vec![format!("card:{}", card.card().raw())];
    if let Some(fields) = reserve::write(card.state()) {
        words.push(format!("state:{{{fields}}}"));
    }
    words
}

/// 場のユニットの語。
fn unit_words(unit: &Unit, index: usize, locations: &Locations) -> Vec<String> {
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
    vec![
        format!("unit:{}", index + 1),
        format!("card:{}", card.raw()),
        format!("kind:{}", kind_word(*kind)),
        format!("atk:{}", atk_parts.permanent()),
        format!(
            "atk-until-first:{}",
            signed_word(atk_parts.until(Seat::First))
        ),
        format!(
            "atk-until-second:{}",
            signed_word(atk_parts.until(Seat::Second))
        ),
        format!("life:{life}"),
        format!("max-life:{max_life}"),
        format!("keywords:{}", keywords_word(keyword_parts.permanent())),
        format!(
            "keywords-until-first:{}",
            keywords_word(keyword_parts.until(Seat::First))
        ),
        format!(
            "keywords-until-second:{}",
            keywords_word(keyword_parts.until(Seat::Second))
        ),
        format!("evolution:{}", evolution_word(*evolution)),
        format!("entered-turn:{entered_turn}"),
        format!("attacks:{attacks}"),
        format!("destroyed:{destroyed}"),
        format!("countdown:{}", option_word(*countdown)),
        format!("sigils:{sigils}"),
        format!("fused-kinds:{fused_kinds}"),
        format!("engage-used:{engage_used}"),
        format!("once-used:{once_used}"),
        format!("seq-step:{seq_step}"),
        format!("options-used:{options_used}"),
        format!("granted:{}", granted_word(granted)),
        format!("held:{}", held_word(*held)),
        format!("hand-granted:{hand_granted}"),
        format!("board-loss:{}", board_loss_word(*board_loss)),
        format!("copy-source:{}", location(locations, *copy_source)),
        format!("fused-public:{fused_public}"),
        format!("tribes:{}", tribes_word(*tribes)),
    ]
}

/// リーダーエリアの【信仰】とクレスト。
fn write_leader_area(out: &mut String, area: &LeaderArea) {
    let LeaderArea { faiths, crests } = area;
    for (index, faith) in faiths.iter().enumerate() {
        let Faith {
            source,
            value,
            granted,
        } = faith;
        write_words(
            out,
            &[
                format!("faith:{}", index + 1),
                format!("card:{}", source.raw()),
                format!("value:{value}"),
                format!("granted:{}", faith_granted_word(granted)),
            ],
        );
    }
    for (index, crest) in crests.iter().enumerate() {
        let Crest {
            id: _, // 内部の連番
            card,
            countdown,
            once_used,
            options_used,
        } = crest;
        write_words(
            out,
            &[
                format!("crest:{}", index + 1),
                format!("card:{}", card.raw()),
                format!("countdown:{}", option_word(*countdown)),
                format!("once-used:{once_used}"),
                format!("options-used:{options_used}"),
            ],
        );
    }
}

/// 選んでいる途中の盤面。成立の直前の帳簿と、選んでいる起動・枠を書く。
/// 確定の瞬間に積む記録は盤面の状態ではないので入れない。
fn write_pending(out: &mut String, pending: &Pending, locations: &Locations) {
    let Pending {
        activation,
        slots,
        draft,
    } = pending;
    out.push_str("pending\n");
    let before = draft.enactment.before();
    let mut words = vec![
        "before".to_string(),
        seat_name(before.seat).to_string(),
        format!("pp:{}", before.pp),
        format!("extra-pp:{}", before.extra_pp),
        format!("extra-pp-armed:{}", before.extra_pp_armed),
        format!("combo:{}", before.combo),
        format!("ep:{}", before.ep),
        format!("sep:{}", before.sep),
        format!("evolved-this-turn:{}", before.evolved_this_turn),
        format!("hand-len:{}", before.hand_len),
    ];
    match &before.unit {
        Some(unit) => {
            words.push(format!("target:{}", location(locations, unit.id)));
            words.push(format!("evolution:{}", evolution_word(unit.evolution)));
            words.push(format!("atk:{}", unit.atk.permanent()));
            words.push(format!(
                "atk-until-first:{}",
                signed_word(unit.atk.until(Seat::First))
            ));
            words.push(format!(
                "atk-until-second:{}",
                signed_word(unit.atk.until(Seat::Second))
            ));
            words.push(format!("life:{}", unit.life));
            words.push(format!("max-life:{}", unit.max_life));
            words.push(format!("engage-used:{}", unit.engage_used));
        }
        None => words.push("target:none".to_string()),
    }
    write_words(out, &words);
    match activation {
        Activation::Play {
            card,
            enhance,
            played_as,
        } => {
            write_words(
                out,
                &[
                    "activation:play".to_string(),
                    format!("enhance:{enhance}"),
                    format!(
                        "played-as:{}",
                        played_as.map_or_else(|| "none".to_string(), |card| card.raw().to_string())
                    ),
                ],
            );
            write_words(out, &card_words(card));
        }
        Activation::Evolve { unit, super_evolve } => write_words(
            out,
            &[
                "activation:evolve".to_string(),
                format!("super-evolve:{super_evolve}"),
                format!("target:{}", location(locations, *unit)),
            ],
        ),
        Activation::Engage { unit } => write_words(
            out,
            &[
                "activation:engage".to_string(),
                format!("target:{}", location(locations, *unit)),
            ],
        ),
        Activation::Fuse { card } => write_words(
            out,
            &[
                "activation:fuse".to_string(),
                format!("target:{}", location(locations, *card)),
            ],
        ),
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
    let mut words = vec![
        format!("slot:{}", index + 1),
        format!("ability:{}", ability + 1),
    ];
    words.extend(filter_words(*filter));
    words.push(format!("count:{count}"));
    let picked: Vec<String> = picked.iter().map(|id| location(locations, *id)).collect();
    words.push(format!("picked:{}", numbers_or_dash(&picked)));
    words.push(format!("picked-leader:{picked_leader}"));
    words.push(format!("modes:{}", numbers_word(modes)));
    write_words(out, &words);
}

/// 選ぶものの語。
fn filter_words(filter: ChoiceFilter) -> Vec<String> {
    let word = |name: &str| vec![format!("filter:{name}")];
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
            let mut words = word("enemy-follower-life-at-most");
            words.push(format!("life:{life}"));
            words
        }
        ChoiceFilter::EnemyFollowerAtkAtMost(atk) => {
            let mut words = word("enemy-follower-atk-at-most");
            words.push(format!("atk:{atk}"));
            words
        }
        ChoiceFilter::AllyFollowerNamed(card) => {
            let mut words = word("ally-follower-named");
            words.push(format!("card:{}", card.raw()));
            words
        }
        ChoiceFilter::AllyFollowerOfTribe(tribe) => {
            let mut words = word("ally-follower-of-tribe");
            words.push(format!("tribes:{}", tribes_word(tribe)));
            words
        }
        ChoiceFilter::AllyHandFollowerOfTribe { tribe, max_cost } => {
            let mut words = word("ally-hand-follower-of-tribe");
            words.push(format!("tribes:{}", tribes_word(tribe)));
            words.push(format!(
                "max-cost:{}",
                max_cost.map_or_else(|| "none".to_string(), |cost| cost.to_string())
            ));
            words
        }
        ChoiceFilter::AllyFollowerOfOriginalCostAtLeast(cost) => {
            let mut words = word("ally-follower-of-original-cost-at-least");
            words.push(format!("cost:{cost}"));
            words
        }
        ChoiceFilter::AllyFollowerWithKeyword(keywords) => {
            let mut words = word("ally-follower-with-keyword");
            words.push(format!("keywords:{}", keywords_word(keywords)));
            words
        }
        ChoiceFilter::FusionMaterial(filter) => {
            let mut words = word("fusion-material");
            match filter {
                FusionFilter::Kind { kind, class, tribe } => {
                    words.push(format!(
                        "kind:{}",
                        kind.map_or_else(|| "any".to_string(), |kind| kind_word(kind).to_string())
                    ));
                    words.push(format!(
                        "class:{}",
                        class.map_or_else(
                            || "any".to_string(),
                            |class| class_name(class).to_string()
                        )
                    ));
                    words.push(format!("tribes:{}", tribes_word(tribe)));
                }
                FusionFilter::Names(first, second) => {
                    words.push(format!("names:{}/{}", first.raw(), second.raw()));
                }
            }
            words
        }
        ChoiceFilter::Mode(modes) => {
            let mut words = word("mode");
            words.push(format!("modes:{modes}"));
            words
        }
    }
}

/// 1行を書く。
fn write_words(out: &mut String, words: &[String]) {
    out.push_str(&words.join(" "));
    out.push('\n');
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

/// 進化の語。
fn evolution_word(evolution: Evolution) -> &'static str {
    match evolution {
        Evolution::None => "none",
        Evolution::Evolved => "evolved",
        Evolution::SuperEvolved => "super-evolved",
    }
}

/// 場で受けた能力の喪失の語。
fn board_loss_word(loss: BoardLoss) -> &'static str {
    match loss {
        BoardLoss::None => "none",
        BoardLoss::LastWords => "last-words",
        BoardLoss::All => "all",
    }
}

/// キーワードの語の並び。1つも無ければ `-`。
fn keywords_word(keywords: Keywords) -> String {
    reserve::keywords_word(keywords).unwrap_or_else(|| "-".to_string())
}

/// リーダーの印をビット順に `/` で区切る。印がなければ `-`。
fn leader_marks_word(marks: LeaderMarks) -> String {
    let words: Vec<&str> = [
        (LeaderMarks::BARRIER, "barrier"),
        (LeaderMarks::DAMAGE_CAP_0, "damage-cap-0"),
    ]
    .into_iter()
    .filter(|&(mark, _)| marks.contains(mark))
    .map(|(_, word)| word)
    .collect();
    if words.is_empty() {
        "-".to_string()
    } else {
        words.join("/")
    }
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
fn held_word(held: Held) -> String {
    if held == Held::ALL {
        return "all".to_string();
    }
    let numbers: Vec<String> = (0..Held::WIDTH)
        .filter(|&ability| held.holds(ability))
        .map(|ability| (ability + 1).to_string())
        .collect();
    numbers_or_dash(&numbers)
}

/// 与えられたテキストの並び（`カードID.能力の番号`、番号は1から）。
fn granted_word(granted: &[(CardId, u8)]) -> String {
    let granted: Vec<String> = granted
        .iter()
        .map(|(card, ability)| format!("{}.{}", card.raw(), u16::from(*ability) + 1))
        .collect();
    numbers_or_dash(&granted)
}

/// 信仰への付与を受けた順に書く [kamo:hash]。
fn faith_granted_word(granted: &[Gained]) -> String {
    let granted: Vec<String> = granted
        .iter()
        .map(|gained| match gained {
            Gained::Text(card, ability) => format!("{}.{}", card.raw(), u16::from(*ability) + 1),
            Gained::Rewrite(Rewrite::ModeCountPlus(n)) => format!("mode-count-plus.{n}"),
            Gained::Rewrite(rewrite) => {
                panic!("a rewrite granted to a faith has no board word: {rewrite:?}")
            }
        })
        .collect();
    numbers_or_dash(&granted)
}

/// カードIDの並び。
fn cards_word(cards: &[CardId]) -> String {
    let cards: Vec<String> = cards.iter().map(|card| card.raw().to_string()).collect();
    numbers_or_dash(&cards)
}

/// タイプの語の並び：公式のタイプID（ビットの順）。1つも無ければ `-`。
fn tribes_word(tribes: Tribes) -> String {
    let ids: Vec<String> = (0..32)
        .filter(|&id| tribes.matches(Tribes::from_id(id)))
        .map(|id| id.to_string())
        .collect();
    numbers_or_dash(&ids)
}

/// 出したカードの印刷コストのビットの並び。1つも無ければ `-`。
fn costs_word(costs: u16) -> String {
    let costs: Vec<String> = (0..u16::BITS)
        .filter(|&cost| costs & (1 << cost) != 0)
        .map(|cost| cost.to_string())
        .collect();
    numbers_or_dash(&costs)
}

/// 数の並び。1つも無ければ `-`。
fn numbers_word(numbers: &[u8]) -> String {
    let numbers: Vec<String> = numbers.iter().map(ToString::to_string).collect();
    numbers_or_dash(&numbers)
}

fn numbers_or_dash(words: &[String]) -> String {
    if words.is_empty() {
        "-".to_string()
    } else {
        words.join("/")
    }
}

fn option_word(value: Option<u8>) -> String {
    value.map_or_else(|| "none".to_string(), |value| value.to_string())
}
