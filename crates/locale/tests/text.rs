//! 説明文が使う文言。期待値は実装を呼ばず、手で書いた文字列で確かめる。

use cardsim_locale::{Locale, SeatName};

/// 席の呼び名。
#[test]
fn the_seat_names_are_first_and_second() {
    assert_eq!(Locale::Ja.seat(SeatName::First), "先攻");
    assert_eq!(Locale::Ja.seat(SeatName::Second), "後攻");
}

/// 文が受ける引数（数・文字列）を、それぞれの位置に出す。
#[test]
fn the_action_texts_put_their_arguments_in_place() {
    assert_eq!(
        Locale::Ja.step_line(SeatName::First, "攻撃: A → B"),
        "[先攻] 攻撃: A → B"
    );
    assert_eq!(Locale::Ja.hand_slot(0), "手札の1枚目");
    assert_eq!(Locale::Ja.hand_slot(4), "手札の5枚目");
    assert_eq!(Locale::Ja.mulligan_action(2), "マリガン: 2枚交換");
    assert_eq!(Locale::Ja.play_action("カード"), "プレイ: カード");
    assert_eq!(Locale::Ja.attack_action("A", "B"), "攻撃: A → B");
    assert_eq!(Locale::Ja.target_leader(), "リーダー");
    assert_eq!(Locale::Ja.evolve_action("カード"), "進化: カード");
    assert_eq!(Locale::Ja.super_evolve_action("カード"), "超進化: カード");
    assert_eq!(Locale::Ja.engage_action("カード"), "アクト: カード");
    assert_eq!(Locale::Ja.arm_extra_pp(), "エクストラPPを有効化");
    assert_eq!(Locale::Ja.fuse_action("カード"), "融合: カード");
    assert_eq!(Locale::Ja.choose_enemy("カード"), "選択: 相手の カード");
    assert_eq!(Locale::Ja.choose_enemy_leader(), "選択: 相手のリーダー");
    assert_eq!(Locale::Ja.choose_ally("カード"), "選択: 自分の カード");
    assert_eq!(Locale::Ja.choose_hand("カード"), "選択: 手札の カード");
    assert_eq!(Locale::Ja.choose_hidden_hand(), "選択: 手札の 1 枚");
    assert_eq!(Locale::Ja.choose_place("手札の1枚目"), "選択: 手札の1枚目");
    assert_eq!(Locale::Ja.choose_done(), "選択: 選び終える");
    assert_eq!(Locale::Ja.mode_action(0, "文面"), "モード（1）: 文面");
    assert_eq!(Locale::Ja.end_turn(), "ターン終了");
}

/// 英語の欄はまだ無いので、`Locale::En` でも日本語を返す。
#[test]
fn english_falls_back_to_the_japanese_texts() {
    assert_eq!(Locale::En.seat(SeatName::First), "先攻");
    assert_eq!(Locale::En.step_line(SeatName::Second, "X"), "[後攻] X");
    assert_eq!(Locale::En.hand_slot(0), "手札の1枚目");
    assert_eq!(Locale::En.mulligan_action(1), "マリガン: 1枚交換");
    assert_eq!(Locale::En.play_action("カード"), "プレイ: カード");
    assert_eq!(Locale::En.attack_action("A", "B"), "攻撃: A → B");
    assert_eq!(Locale::En.target_leader(), "リーダー");
    assert_eq!(Locale::En.evolve_action("カード"), "進化: カード");
    assert_eq!(Locale::En.super_evolve_action("カード"), "超進化: カード");
    assert_eq!(Locale::En.engage_action("カード"), "アクト: カード");
    assert_eq!(Locale::En.arm_extra_pp(), "エクストラPPを有効化");
    assert_eq!(Locale::En.fuse_action("カード"), "融合: カード");
    assert_eq!(Locale::En.choose_enemy("カード"), "選択: 相手の カード");
    assert_eq!(Locale::En.choose_enemy_leader(), "選択: 相手のリーダー");
    assert_eq!(Locale::En.choose_ally("カード"), "選択: 自分の カード");
    assert_eq!(Locale::En.choose_hand("カード"), "選択: 手札の カード");
    assert_eq!(Locale::En.choose_hidden_hand(), "選択: 手札の 1 枚");
    assert_eq!(Locale::En.choose_place("手札の1枚目"), "選択: 手札の1枚目");
    assert_eq!(Locale::En.choose_done(), "選択: 選び終える");
    assert_eq!(Locale::En.mode_action(0, "文面"), "モード（1）: 文面");
    assert_eq!(Locale::En.end_turn(), "ターン終了");
}
