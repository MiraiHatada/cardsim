//! 行動前の盤面から行動の説明文を作る。

use alloc::string::{String, ToString};

use cardsim_core::state::Activation;
use cardsim_core::{Action, CardId, Game, Pick, Seat, Target};
use cardsim_data::CardCatalog;
use cardsim_locale::{Locale, SeatName};

/// 目録 `catalog` のカード `id` の名前。無ければ `?`。
pub fn card_name(catalog: &CardCatalog, id: CardId) -> &str {
    catalog.get(id).map_or("?", |m| m.def.name.as_str())
}

/// カード名の最後の「・」より後ろ。「・」がなければ名前全体。
pub fn short_card_name(name: &str) -> &str {
    name.rsplit_once('・').map_or(name, |(_, short)| short)
}

/// 行動ログに表示する手札のカード情報。
#[derive(Clone, Copy)]
struct HandNames {
    /// プレイ・融合するカードの名前を表示するか。`false` なら手札の位置を表示する。
    played: bool,
    /// 手札から選んだカードの表示方法。
    picked: Picked,
}

#[derive(Clone, Copy)]
enum Picked {
    /// 選んだカード名を表示する。
    Name,
    /// 手札から選んだことだけを表示する。カード名と位置は隠す。
    Hidden,
    /// 選んだ手札の位置を表示する。
    Place,
}

impl HandNames {
    const ALL: Self = Self {
        played: true,
        picked: Picked::Name,
    };
}

/// 選択中の【モード】の文面。`index` は0オリジン。文面が見つからなければ空。
pub fn mode_text(game: &Game, catalog: &CardCatalog, index: usize) -> String {
    let evolving = game
        .pending
        .as_ref()
        .is_some_and(|pending| matches!(pending.activation, Activation::Evolve { .. }));
    game.pending_card()
        .and_then(|card| catalog.get(card))
        .and_then(|meta| meta.mode_options(evolving).into_iter().nth(index))
        .unwrap_or_default()
}

/// 行動前の盤面から行動の説明文を作る。
///
/// 席の印（`[先攻]` か `[後攻]`）を頭に付ける。文言は `locale` の言語で作る。
pub fn describe_action(
    game: &Game,
    catalog: &CardCatalog,
    action: Action,
    locale: Locale,
) -> String {
    describe(game, catalog, action, HandNames::ALL, locale)
}

/// 履歴の行動の説明文を作る。
/// 裏向きの手札から選んだカードは名前と位置を隠す。
/// プレイ・融合したカードは両方のプレイヤーに公開されるので名前を表示する。
///
/// `hand_face_up` は席ごとの手札が表か（[`Seat::index`] で引く）。
pub fn describe_step(
    game: &Game,
    catalog: &CardCatalog,
    action: Action,
    hand_face_up: [bool; 2],
    locale: Locale,
) -> String {
    let names = if hand_face_up[acting_seat(game).index()] {
        HandNames::ALL
    } else {
        HandNames {
            played: true,
            picked: Picked::Hidden,
        }
    };
    describe(game, catalog, action, names, locale)
}

/// `Agent` が比較した候補の説明文を作る。
///
/// 手札が裏の席では、手札のカードに触れる候補もその場所だけを出す（「手札の3枚目」）。
/// 選ばなかった候補が手札の残りを見せてしまうため。
/// 選んだ候補（`chosen`）は手そのものと同じに説明する。
///
/// `hand_face_up` は席ごとの手札が表か（[`Seat::index`] で引く）。
pub fn describe_candidate(
    game: &Game,
    catalog: &CardCatalog,
    action: Action,
    chosen: Option<Action>,
    hand_face_up: [bool; 2],
    locale: Locale,
) -> String {
    if chosen == Some(action) {
        return describe_step(game, catalog, action, hand_face_up, locale);
    }
    let names = if hand_face_up[acting_seat(game).index()] {
        HandNames::ALL
    } else {
        HandNames {
            played: false,
            picked: Picked::Place,
        }
    };
    describe(game, catalog, action, names, locale)
}

/// `game` で行動する席（対局が終わった後は先攻）。
fn acting_seat(game: &Game) -> Seat {
    game.deciding_seat().unwrap_or(Seat::First)
}

/// core の席を locale の語に写す。core に席が増えたらここが落ちる。
fn seat_name(seat: Seat) -> SeatName {
    match seat {
        Seat::First => SeatName::First,
        Seat::Second => SeatName::Second,
    }
}

fn describe(
    game: &Game,
    catalog: &CardCatalog,
    action: Action,
    names: HandNames,
    locale: Locale,
) -> String {
    let seat = acting_seat(game);
    let player = game.player(seat);
    let opponent = game.player(seat.other());
    // 手札のカードを名前で、名前を出せないときは場所で。
    let hand_card = |slot: usize, named: bool| -> String {
        if named {
            player
                .hand
                .get(slot)
                .map_or("?", |h| card_name(catalog, h.card()))
                .to_string()
        } else {
            locale.hand_slot(slot)
        }
    };

    let desc = match action {
        Action::Mulligan { swap } => locale.mulligan_action(swap.count_ones()),
        Action::Play { hand } => locale.play_action(&hand_card(hand, names.played)),
        Action::Attack { attacker, target } => {
            let atk_name = player
                .board
                .get(attacker)
                .map_or("?", |u| card_name(catalog, u.card));
            let tgt_name = match target {
                Target::Leader => locale.target_leader().to_string(),
                Target::Follower(i) => opponent
                    .board
                    .get(i)
                    .map_or("?", |u| card_name(catalog, u.card))
                    .to_string(),
            };
            locale.attack_action(atk_name, &tgt_name)
        }
        Action::Evolve { unit } => {
            let name = player
                .board
                .get(unit)
                .map_or("?", |u| card_name(catalog, u.card));
            locale.evolve_action(name)
        }
        Action::SuperEvolve { unit } => {
            let name = player
                .board
                .get(unit)
                .map_or("?", |u| card_name(catalog, u.card));
            locale.super_evolve_action(name)
        }
        Action::Engage { unit } => {
            let name = player
                .board
                .get(unit)
                .map_or("?", |u| card_name(catalog, u.card));
            locale.engage_action(name)
        }
        Action::ArmExtraPp => locale.arm_extra_pp().to_string(),
        Action::Fuse { hand } => locale.fuse_action(&hand_card(hand, names.played)),
        Action::Choose(pick) => match pick {
            Pick::Enemy(i) => {
                let name = opponent
                    .board
                    .get(i)
                    .map_or("?", |u| card_name(catalog, u.card));
                locale.choose_enemy(name)
            }
            Pick::EnemyLeader => locale.choose_enemy_leader().to_string(),
            Pick::Ally(i) => {
                let name = player
                    .board
                    .get(i)
                    .map_or("?", |u| card_name(catalog, u.card));
                locale.choose_ally(name)
            }
            Pick::Hand(i) => match names.picked {
                Picked::Name => locale.choose_hand(&hand_card(i, true)),
                Picked::Hidden => locale.choose_hidden_hand().to_string(),
                Picked::Place => locale.choose_place(&hand_card(i, false)),
            },
            Pick::Done => locale.choose_done().to_string(),
            Pick::Mode(i) => locale.mode_action(i, &mode_text(game, catalog, i)),
        },
        Action::EndTurn => locale.end_turn().to_string(),
    };

    locale.step_line(seat_name(seat), &desc)
}
