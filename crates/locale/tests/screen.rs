//! 画面の文言。期待値は実装を呼ばず、手で書いた文字列で確かめる。

use cardsim_locale::{
    AltFormName, CARD_BACK, CardKindName, ClassName, DiscName, ExtraPpName, KeywordName, Locale,
    MenuName, ScreenName, SeatName, SideName, SigilName, StatRow,
};

/// 語の enum のすべての値の文と、カードの裏の文字。札を出さないキーワードは `None`。
#[test]
fn every_word_has_its_text() {
    assert_eq!(Locale::Ja.sigil(SigilName::Earth), "土の印");
    assert_eq!(Locale::Ja.sigil(SigilName::Clue), "証拠");

    assert_eq!(Locale::Ja.class_name(ClassName::Neutral), "ニュートラル");
    assert_eq!(Locale::Ja.class_name(ClassName::Forest), "エルフ");
    assert_eq!(Locale::Ja.class_name(ClassName::Sword), "ロイヤル");
    assert_eq!(Locale::Ja.class_name(ClassName::Rune), "ウィッチ");
    assert_eq!(Locale::Ja.class_name(ClassName::Dragon), "ドラゴン");
    assert_eq!(Locale::Ja.class_name(ClassName::Abyss), "ナイトメア");
    assert_eq!(Locale::Ja.class_name(ClassName::Haven), "ビショップ");
    assert_eq!(Locale::Ja.class_name(ClassName::Portal), "ネメシス");

    assert_eq!(Locale::Ja.card_kind(CardKindName::Follower), "フォロワー");
    assert_eq!(Locale::Ja.card_kind(CardKindName::Spell), "スペル");
    assert_eq!(Locale::Ja.card_kind(CardKindName::Amulet), "アミュレット");
    assert_eq!(Locale::Ja.card_kind(CardKindName::Crest), "クレスト");

    assert_eq!(Locale::Ja.keyword(KeywordName::Ward), Some("守護"));
    assert_eq!(Locale::Ja.keyword(KeywordName::Storm), Some("疾走"));
    assert_eq!(Locale::Ja.keyword(KeywordName::Rush), Some("突進"));
    assert_eq!(Locale::Ja.keyword(KeywordName::Bane), Some("必殺"));
    assert_eq!(Locale::Ja.keyword(KeywordName::Drain), Some("ドレイン"));
    assert_eq!(Locale::Ja.keyword(KeywordName::Ambush), Some("潜伏"));
    assert_eq!(Locale::Ja.keyword(KeywordName::Intimidate), Some("威圧"));
    assert_eq!(Locale::Ja.keyword(KeywordName::Aura), Some("オーラ"));
    assert_eq!(Locale::Ja.keyword(KeywordName::Barrier), Some("バリア"));
    assert_eq!(
        Locale::Ja.keyword(KeywordName::DoubleAttack),
        Some("2回攻撃")
    );
    assert_eq!(
        Locale::Ja.keyword(KeywordName::CannotAttack),
        Some("攻撃不可")
    );
    assert_eq!(
        Locale::Ja.keyword(KeywordName::Indestructible),
        Some("破壊不可")
    );
    assert_eq!(
        Locale::Ja.keyword(KeywordName::TripleAttack),
        Some("3回攻撃")
    );
    assert_eq!(
        Locale::Ja.keyword(KeywordName::IgnoreWard),
        Some("守護無視")
    );
    assert_eq!(Locale::Ja.keyword(KeywordName::BanishOnLeave), None);
    assert_eq!(Locale::Ja.keyword(KeywordName::DamageCap3), None);
    assert_eq!(Locale::Ja.keyword(KeywordName::ChoiceLock), None);
    assert_eq!(
        Locale::Ja.keyword(KeywordName::CannotAttackWithoutOverflow),
        Some("覚醒でなければ攻撃不可")
    );

    assert_eq!(Locale::Ja.stat(StatRow::Pp), "PP");
    assert_eq!(Locale::Ja.stat(StatRow::Ep), "EP");
    assert_eq!(Locale::Ja.stat(StatRow::Sep), "SEP");
    assert_eq!(Locale::Ja.stat(StatRow::Deck), "デッキ");
    assert_eq!(Locale::Ja.stat(StatRow::Hand), "手札");
    assert_eq!(Locale::Ja.stat(StatRow::Cemetery), "墓場");
    assert_eq!(Locale::Ja.stat(StatRow::Combo), "コンボ");
    assert_eq!(Locale::Ja.stat(StatRow::ExtraPp), "エクストラPP");
    assert_eq!(Locale::Ja.stat(StatRow::Life), "体力");

    assert_eq!(Locale::Ja.extra_pp(ExtraPpName::None), "なし");
    assert_eq!(Locale::Ja.extra_pp(ExtraPpName::Available), "権利あり");
    assert_eq!(Locale::Ja.extra_pp(ExtraPpName::Armed), "有効化中");

    assert_eq!(CARD_BACK, "SV:WB");
}

/// 手番・ログ・リーダーの文が引数をそれぞれの位置に出す。
#[test]
fn the_turn_and_leader_texts_put_their_arguments_in_place() {
    assert_eq!(
        Locale::Ja.mulligan_phase(SeatName::First),
        "マリガン（先攻）"
    );
    assert_eq!(
        Locale::Ja.turn_phase(2, SeatName::Second),
        "ターン 2（後攻）"
    );
    assert_eq!(
        Locale::Ja.choosing_phase(2, SeatName::First, "カード"),
        "ターン 2（先攻）：カード の選択中"
    );
    assert_eq!(Locale::Ja.win(SeatName::First), "【対戦終了】先攻の勝利");
    assert_eq!(Locale::Ja.draw(), "【対戦終了】引き分け");
    assert_eq!(Locale::Ja.mulligan_log(), "── マリガン ──");
    assert_eq!(
        Locale::Ja.turn_log(2, SeatName::Second),
        "── ターン 2（後攻） ──"
    );
    assert_eq!(Locale::Ja.step_row(3, "攻撃"), "3: 攻撃");
    assert_eq!(Locale::Ja.moment_row("攻撃"), "  攻撃");

    assert_eq!(
        Locale::Ja.leader_heading(SeatName::First, "you", true),
        "【先攻】you　手番"
    );
    assert_eq!(
        Locale::Ja.leader_heading(SeatName::First, "you", false),
        "【先攻】you"
    );
    assert_eq!(Locale::Ja.life_line(15, 20), "体力 15/20");
    assert_eq!(Locale::Ja.pp_line(3, 5), "PP 3/5");
    assert_eq!(
        Locale::Ja.resource_line(1, 2, "なし"),
        "EP 1　SEP 2　エクストラPP なし"
    );
    assert_eq!(
        Locale::Ja.cards_line(30, 5, 4, 3),
        "デッキ 30　墓場 5　手札 4　コンボ 3"
    );
    assert_eq!(Locale::Ja.crest_with_countdown("カード", 2), "カード(2)");
    assert_eq!(
        Locale::Ja.crest_line(&["カード".to_string(), "カード2(2)".to_string()]),
        "クレスト カード / カード2(2)"
    );
    assert_eq!(
        Locale::Ja.faith_with_grant("カード", 3, 1),
        "カード 信仰値 3（能力 1）"
    );
    assert_eq!(Locale::Ja.faith("カード", 3), "カード 信仰値 3");
    assert_eq!(
        Locale::Ja.faiths_line(&["A 信仰値 3".to_string(), "B 信仰値 1".to_string()]),
        "信仰 A 信仰値 3 / B 信仰値 1"
    );
}

/// 盤面・手札・ボタンの文。雛形は引数をそれぞれの位置に出す。
#[test]
fn the_board_texts_put_their_arguments_in_place() {
    assert_eq!(Locale::Ja.stats(3, 4), "3/4");
    assert_eq!(Locale::Ja.countdown_value(2), "カウントダウン 2");
    assert_eq!(Locale::Ja.sigils(SigilName::Earth, 2), "土の印 2");
    assert_eq!(Locale::Ja.cost_line(5), "コスト 5");
    assert_eq!(Locale::Ja.mode_button(0, Some("A")), "（1）A");
    assert_eq!(Locale::Ja.mode_button(2, None), "（3）");
    assert_eq!(
        Locale::Ja.mode_heading(1, 0),
        "モードを1つ選択してください。"
    );
    assert_eq!(
        Locale::Ja.mode_heading(2, 1),
        "モードを2つ選択してください。（1/2）"
    );
    assert_eq!(Locale::Ja.fuse_done(), "【融合】の素材を決める");
    assert_eq!(Locale::Ja.card_action(Some(1)), "アクト（1）");
    assert_eq!(Locale::Ja.card_action(None), "融合");
    assert_eq!(
        Locale::Ja.fuse_heading(),
        "【融合】するカードを選択してください。"
    );
    assert_eq!(Locale::Ja.mulligan_button(), "マリガンを決定");
}

/// 開始画面と状態の文が引数をそれぞれの位置に出す。
#[test]
fn the_start_texts_put_their_arguments_in_place() {
    assert_eq!(Locale::Ja.player("人間", Some("デッキ")), "人間 / デッキ");
    assert_eq!(
        Locale::Ja.player("CPU（貪欲）", Some("テスト用ドラゴン（ランプ除去）")),
        "CPU（貪欲）/ テスト用ドラゴン（ランプ除去）",
        "the deck name keeps its own parentheses instead of nesting them"
    );
    assert_eq!(Locale::Ja.player("人間", None), "人間");
    assert_eq!(Locale::Ja.start_game(), "対局を始める");
    assert_eq!(Locale::Ja.status(false, true, false, false), "対戦終了");
    assert_eq!(Locale::Ja.status(false, false, false, true), "記録の再生");
    assert_eq!(
        Locale::Ja.status(true, false, false, false),
        "相手が考えています…"
    );
    assert_eq!(
        Locale::Ja.status(false, false, true, false),
        "あなたの番です"
    );
    assert_eq!(Locale::Ja.status(false, false, false, false), "待機中");
}

/// ツールチップと思考の文が引数をそれぞれの位置に出す。
#[test]
fn the_tooltip_and_thought_texts_put_their_arguments_in_place() {
    assert_eq!(
        Locale::Ja.card_tooltip(
            "カード",
            3,
            Some((2, 4)),
            Some("妖精・兵士"),
            Some("文面"),
            Some("進化文面"),
        ),
        "カード（コスト3） 2/4\n妖精・兵士\n文面\n進化後：進化文面"
    );
    assert_eq!(
        Locale::Ja.card_tooltip("カード", 3, None, None, None, None),
        "カード（コスト3）"
    );
    assert_eq!(
        Locale::Ja.joined_tribes(&["妖精".to_string(), "兵士".to_string()]),
        "妖精・兵士"
    );
    assert_eq!(
        Locale::Ja.thought_heading(Some("mcts"), Some("要約")),
        "思考の候補（mcts）要約"
    );
    assert_eq!(
        Locale::Ja.thought_heading(Some("mcts"), None),
        "思考の候補（mcts）"
    );
    assert_eq!(Locale::Ja.thought_heading(None, Some("要約")), "思考の候補");
    assert_eq!(Locale::Ja.visits(3), "訪問 3");
    assert_eq!(Locale::Ja.value(0.5), "値 0.500");
    assert_eq!(
        Locale::Ja.candidate("A", true, &["訪問 3".to_string()]),
        "▶ A　訪問 3"
    );
    assert_eq!(Locale::Ja.candidate("A", false, &[]), "A");
    assert_eq!(
        Locale::Ja.candidate_numbers(&["訪問 3".to_string(), "値 0.500".to_string()]),
        "訪問 3　値 0.500"
    );
}

/// 通知の文が引数をそれぞれの位置に出す。
#[test]
fn the_notice_texts_put_their_arguments_in_place() {
    assert_eq!(Locale::Ja.record_saved("7"), "記録を保存した（ID 7）");
    assert_eq!(
        Locale::Ja.record_save_failed("エラー"),
        "記録を保存できない：エラー"
    );
    assert_eq!(Locale::Ja.no_decks(), "デッキを2つ選ぶ");
    assert_eq!(
        Locale::Ja.settings_save_failed("エラー"),
        "設定を保存できない：エラー"
    );
    assert_eq!(Locale::Ja.record_opened(), "記録を開いた");
    assert_eq!(Locale::Ja.record_resumed(3), "記録の3手目から再開");
    assert_eq!(Locale::Ja.reseeded(3), "3手目の盤面から新しい乱数で続けた");
    assert_eq!(
        Locale::Ja.annotations_differ(2),
        "（注釈が目録と違う所が2か所）"
    );
    assert_eq!(
        Locale::Ja.record_notice("記録を開いた", Some("違い"), "記録"),
        "記録を開いた違い（記録）"
    );
    assert_eq!(
        Locale::Ja.record_notice("記録を開いた", None, "記録"),
        "記録を開いた（記録）"
    );
    assert_eq!(
        Locale::Ja.setup_failed("エラー"),
        "対局を始められない：エラー"
    );
    assert_eq!(
        Locale::Ja.deck_rejection("デッキ", "理由"),
        "デッキ「デッキ」の理由"
    );
    assert_eq!(
        Locale::Ja.deck_rejected(&["A".to_string(), "B".to_string()]),
        "対局を始められない：A。B"
    );
}

/// デッキと記録の理由が引数をそれぞれの位置に出す。
#[test]
fn the_problem_texts_put_their_arguments_in_place() {
    // 同名の枚数と禁止の文は、app の `the_deck_problem_sentences_keep_their_shape` が確かめる。
    assert_eq!(
        Locale::Ja.deck_incomplete(39),
        "枚数不足（枚数が39枚、40枚に足りない）"
    );
    assert_eq!(Locale::Ja.deck_size(41), "枚数が41枚（40枚）");
    assert_eq!(
        Locale::Ja.wrong_class("エルフ", &["1".to_string(), "2".to_string()]),
        "デッキのクラス（エルフ）でないカードがある（1、2）"
    );
    assert_eq!(
        Locale::Ja.unavailable_cards(&["1".to_string(), "2".to_string()]),
        "この形式で使用できないカードがある（1、2）"
    );
    assert_eq!(
        Locale::Ja.unknown_limits(3, 4),
        "禁止・制限の一覧の連番3がこのビルドの一覧より新しい（最新は4）"
    );

    assert_eq!(
        Locale::Ja.record_start_differs(),
        "記録の開始時の盤面がこのビルドと違う（カードデータかコードの版が違う）"
    );
    assert_eq!(
        Locale::Ja.record_value_differs(2, 10),
        "2手目の値の行がここでは合わないため、そこで再生を止めた（記録は10手）"
    );
    assert_eq!(
        Locale::Ja.record_illegal(2, 10),
        "2手目の行動がここでは合法でないため、そこで再生を止めた（記録は10手）"
    );
    assert_eq!(
        Locale::Ja.record_card_differs(2),
        "2手目のカードが記録と違う（記録のカードIDが違う）"
    );
    assert_eq!(
        Locale::Ja.record_hash_differs(2),
        "2手目の盤面のハッシュが記録と違う（カードデータやシムの版の違い、記録の手直しなどで起きる。記録を今のシムで流し直せるなら --rehash-record で書き直せる）"
    );
    assert_eq!(
        Locale::Ja.record_mark_differs(2),
        "2手目の席の印が記録と違う（印の席がその手を判断していない）"
    );
    assert_eq!(
        Locale::Ja.record_result_differs(),
        "再生した結果が記録の見出しと違う"
    );
}

/// 記録の「操作」の `agent` の語を、人間とCPUの種類の日本語の呼び名にする。
#[test]
fn the_agent_words_read_as_a_human_or_a_cpu_kind() {
    assert_eq!(Locale::Ja.agent_name("human"), "人間");
    assert_eq!(Locale::Ja.agent_name("greedy"), "CPU（貪欲）");
    assert_eq!(Locale::Ja.agent_name("random"), "CPU（ランダム）");
    assert_eq!(
        Locale::Ja.agent_name("mcts"),
        "CPU（mcts）",
        "an unknown word is kept in the parentheses"
    );
}

/// CPUの種類だけの呼び名。`agent_name` がこれを「CPU（…）」で包む。知らない語はそのまま残す。
#[test]
fn the_agent_kind_names_are_the_words_inside_the_cpu_parentheses() {
    assert_eq!(Locale::Ja.agent_kind_name("greedy"), "貪欲");
    assert_eq!(Locale::Ja.agent_kind_name("random"), "ランダム");
    assert_eq!(
        Locale::Ja.agent_kind_name("mcts"),
        "mcts",
        "an unknown word is kept as it is"
    );
}

/// 開始画面の seed と着手間隔・メニュー・題・ステータスバー・対戦画面の欄の文。雛形は引数をそれぞれの位置に出す。
#[test]
fn the_menu_status_and_panel_texts_read_as_written() {
    assert_eq!(Locale::Ja.seed(), "seed");
    assert_eq!(Locale::Ja.seed_value(42), "seed 42");
    assert_eq!(Locale::Ja.turn_tag(2), "T2");
    assert_eq!(Locale::Ja.menu_title("題", 'F'), "題(F)");
    assert_eq!(
        MenuName::ALL.map(|menu| Locale::Ja.menu(menu)),
        [
            ("ファイル", 'F'),
            ("編集", 'E'),
            ("画面", 'W'),
            ("対局", 'G'),
            ("記録", 'R'),
            ("表示", 'V'),
            ("ヘルプ", 'H')
        ]
    );
    assert_eq!(
        ScreenName::ALL.map(|screen| Locale::Ja.screen_name(screen)),
        [
            "ホーム",
            "対局検証",
            "デッキ編集",
            "記録",
            "戦績",
            "取り込み",
            "自動対戦",
            "データ管理",
            "ダウンロード",
            "設定"
        ]
    );
    assert_eq!(Locale::Ja.screen_unavailable(), "この画面はまだ使えません");
    assert_eq!(
        Locale::Ja.window_title(ScreenName::Deck, None),
        "cardsim デッキ編集"
    );
    assert_eq!(
        Locale::Ja.window_title(ScreenName::Play, Some("題")),
        "cardsim 対局検証 — 題"
    );
    assert_eq!(Locale::Ja.environment(10, 3), "第10弾 Rev3");
    assert_eq!(
        Locale::Ja.tabs(),
        [
            "自分の\nプレイ",
            "自分の\n墓場",
            "相手の\nプレイ",
            "相手の\n墓場"
        ]
    );
    assert_eq!(Locale::Ja.menu_quit(), "終了");
    assert_eq!(Locale::Ja.menu_cancel_selection(), "選択を解除");
    assert_eq!(Locale::Ja.menu_resume_from_here(), "この盤面から続ける");
    assert_eq!(Locale::Ja.menu_rename(), "名前を変更");
    assert_eq!(Locale::Ja.menu_about(), "バージョン情報");
    assert_eq!(Locale::Ja.about("1.2"), "cardsim 1.2");

    assert_eq!(Locale::Ja.new_game(), "新しい対局");
    assert_eq!(Locale::Ja.tab_close(), "タブを閉じる");
    assert_eq!(Locale::Ja.new_game_tab_name(1), "新しい対局 (1)");
    assert_eq!(Locale::Ja.new_game_tab_name(12), "新しい対局 (12)");
    assert_eq!(Locale::Ja.untitled(), "無題");
    assert_eq!(Locale::Ja.save_record(), "記録を保存");
    assert_eq!(Locale::Ja.end_turn(), "ターン終了");
    assert_eq!(Locale::Ja.show_hidden(), "非公開情報を表示");
    assert_eq!(Locale::Ja.hide_hidden(), "非公開情報を隠す");
    assert_eq!(
        Locale::Ja.record_players(&["A".to_string(), "B".to_string()]),
        "先攻：A　後攻：B"
    );
    assert_eq!(
        Locale::Ja.opponent_agent("CPU（貪欲）"),
        "相手：CPU（貪欲）"
    );
    assert_eq!(Locale::Ja.step_number(3), "手 3");
    assert_eq!(Locale::Ja.hidden_shown(), "非公開情報を表示中");
    assert_eq!(Locale::Ja.disc(DiscName::EndTurn), "ターン\n終了");
    assert_eq!(Locale::Ja.disc(DiscName::Waiting), "相手の番");
    assert_eq!(Locale::Ja.disc(DiscName::Latest), "最新の手へ\n戻る");
    assert_eq!(Locale::Ja.disc(DiscName::Record), "記録");
    assert_eq!(Locale::Ja.disc(DiscName::Over), "終局");
    assert_eq!(Locale::Ja.disc(DiscName::Mulligan), "マリガン");
    assert_eq!(Locale::Ja.extra_pp_button(), "PP+1");
    assert_eq!(Locale::Ja.leader_zero_shield(), "ダメージ0");
    assert_eq!(Locale::Ja.leader_damage_taken(3), "受けるダメージ+3");
    assert_eq!(Locale::Ja.extra_pp_wait(2), "2ターン後に再使用可");
    assert_eq!(Locale::Ja.deck_bottom(false), "死神のカード");
    assert_eq!(Locale::Ja.deck_bottom(true), "勝利のカード");
    assert_eq!(Locale::Ja.leader_down(true), "自分の体力が0");
    assert_eq!(Locale::Ja.leader_down(false), "相手の体力が0");
    assert_eq!(Locale::Ja.both_leaders_down(), "両方の体力が0");
    assert_eq!(Locale::Ja.decked_out(true), "自分のデッキ切れ");
    assert_eq!(Locale::Ja.decked_out(false), "相手のデッキ切れ");
    assert_eq!(Locale::Ja.victory_card(), "勝利のカード");
    assert_eq!(Locale::Ja.no_cards(), "まだありません。");
    assert_eq!(Locale::Ja.card_info_heading(), "カード情報");
    assert_eq!(
        Locale::Ja.card_info_empty(),
        "カードをクリックすると詳細表示"
    );
    assert_eq!(
        Locale::Ja.card_numbers(CardKindName::Follower, 9, 7, 7),
        "9/7/7"
    );
    assert_eq!(
        Locale::Ja.card_numbers(CardKindName::Spell, 1, 0, 0),
        "コスト1 スペル"
    );
    assert_eq!(
        Locale::Ja.card_numbers(CardKindName::Amulet, 1, 0, 0),
        "コスト1 アミュレット"
    );
    assert_eq!(
        Locale::Ja.alt_form_heading(AltFormName::Accelerate, 1),
        "アクセラレート　コスト1・スペル"
    );
    assert_eq!(
        Locale::Ja.alt_form_heading(AltFormName::Crystallize, 2),
        "結晶　コスト2・アミュレット"
    );
    assert_eq!(Locale::Ja.line_also_in_body(), "本体にもある行");
    assert_eq!(Locale::Ja.evolved_text(), "進化後");
    assert_eq!(
        Locale::Ja.no_thought(),
        "この手には思考の記録がありません。"
    );
    assert_eq!(Locale::Ja.reading_heading(), "読み筋");
    assert_eq!(
        Locale::Ja.reading_empty(),
        "読み筋はまだ記録されていません。候補ごとの先の手の並びを、ここに出します。"
    );
    assert_eq!(Locale::Ja.mode_prompt("カード"), "カード：【モード】を選ぶ");
    assert_eq!(Locale::Ja.mulligan_own(true), "自分");
    assert_eq!(Locale::Ja.mulligan_own(false), "相手");
    assert_eq!(
        Locale::Ja.mulligan_class_line(ClassName::Dragon, Some(SeatName::Second)),
        "ドラゴン・後攻"
    );
    assert_eq!(
        Locale::Ja.mulligan_class_line(ClassName::Dragon, None),
        "ドラゴン"
    );
    assert_eq!(Locale::Ja.mulligan_returned(0), "何も戻しませんでした");
    assert_eq!(Locale::Ja.mulligan_returned(2), "2枚を戻しました");
    assert_eq!(Locale::Ja.mulligan_decide(0), "何も戻さない");
    assert_eq!(Locale::Ja.mulligan_decide(3), "3枚を戻す");
    assert_eq!(Locale::Ja.mulligan_keep_lane(true), "手札");
    assert_eq!(Locale::Ja.mulligan_keep_lane(false), "残す");
    assert_eq!(Locale::Ja.mulligan_deck("自分"), "自分のデッキ");
    assert_eq!(Locale::Ja.mulligan_deck_count(36), "36枚");
    assert_eq!(Locale::Ja.playable(3), "指せる手（3）");
    assert_eq!(Locale::Ja.selected_actions(), "選んだカードの行動");
    assert_eq!(Locale::Ja.battle_log(), "対戦ログ");
    assert_eq!(Locale::Ja.position(1, 10), "1 / 10手");
    assert_eq!(Locale::Ja.replay_first(), "最初の盤面（Home）");
    assert_eq!(Locale::Ja.replay_previous(), "1手戻る（←）");
    assert_eq!(Locale::Ja.replay_next(), "1手進む（→）");
    assert_eq!(Locale::Ja.replay_last(), "最後の盤面（End）");
    assert_eq!(
        Locale::Ja.summary(&["A".to_string(), "B".to_string()]),
        "A / B"
    );
    assert_eq!(Locale::Ja.disarm(), "エクストラPPの有効化を解除");
    assert_eq!(Locale::Ja.battle_start(), "対戦開始");
}

/// 経過の文が引数をそれぞれの位置に出す。
#[test]
fn the_moment_texts_put_their_arguments_in_place() {
    assert_eq!(Locale::Ja.effect_heading("カード"), "カードの効果");
    assert_eq!(Locale::Ja.play_text(None, "カード"), "カードをプレイした");
    assert_eq!(
        Locale::Ja.play_text(Some(SideName::Opponent), "カード"),
        "相手がカードをプレイした"
    );
    assert_eq!(Locale::Ja.attack_text("A", "B"), "AがBを攻撃した");
    assert_eq!(Locale::Ja.destroyed_text("カード"), "カードが破壊された");
    assert_eq!(Locale::Ja.banished_text("カード"), "カードが消滅した");
    assert_eq!(Locale::Ja.returned_text("カード"), "カードが手札に戻った");
    assert_eq!(
        Locale::Ja.sent_to_cemetery_text("カード"),
        "カードが手札の上限のため墓場へ行った"
    );
    assert_eq!(Locale::Ja.entered_text(None, "カード"), "カードが場に出た");
    assert_eq!(
        Locale::Ja.entered_text(Some(SideName::Opponent), "カード"),
        "カードが相手の場に出た"
    );
    assert_eq!(Locale::Ja.transformed_text("カード"), "カードに変身した");
    assert_eq!(Locale::Ja.evolved_moment("カード"), "カードが進化した");
    assert_eq!(
        Locale::Ja.super_evolved_moment("カード"),
        "カードが超進化した"
    );
    assert_eq!(Locale::Ja.crest_gained_text(None, "カード"), "カードを得た");
    assert_eq!(
        Locale::Ja.crest_lost_text(Some(SideName::Own), "カード"),
        "自分がカードを失った"
    );
    assert_eq!(
        Locale::Ja.faith_changed_text(None, "カード", 3),
        "カードの信仰値が3になった"
    );
    assert_eq!(
        Locale::Ja.faith_changed_text(Some(SideName::Opponent), "カード", 3),
        "相手のカードの信仰値が3になった"
    );
}

/// 手札の出入りと墓場の行には、プレイヤーを指定したときだけ「自分」「相手」を付ける。
#[test]
fn the_hand_texts_name_the_side_only_when_asked() {
    let theirs = Some(SideName::Opponent);
    let ja = Locale::Ja;
    assert_eq!(ja.draw_text(None, Some("カード")), "引いた：カード");
    assert_eq!(ja.draw_text(theirs, Some("カード")), "相手が引いた：カード");
    assert_eq!(ja.draw_text(None, None), "1枚引いた");
    assert_eq!(ja.draw_text(theirs, None), "相手が1枚引いた");
    assert_eq!(
        ja.add_to_hand_text(None, Some("カード")),
        "手札に加えた：カード"
    );
    assert_eq!(
        ja.add_to_hand_text(theirs, Some("カード")),
        "相手の手札に加えた：カード"
    );
    assert_eq!(ja.add_to_hand_text(None, None), "手札に1枚加えた");
    assert_eq!(ja.add_to_hand_text(theirs, None), "相手の手札に1枚加えた");
    assert_eq!(ja.burned_text(None, Some("カード")), "燃えた：カード");
    assert_eq!(
        ja.burned_text(theirs, Some("カード")),
        "相手のカードが燃えた：カード"
    );
    assert_eq!(ja.burned_text(None, None), "1枚燃えた");
    assert_eq!(ja.burned_text(theirs, None), "相手のカードが1枚燃えた");
    assert_eq!(ja.discarded_text(None, Some("カード")), "捨てた：カード");
    assert_eq!(
        ja.discarded_text(theirs, Some("カード")),
        "相手が捨てた：カード"
    );
    assert_eq!(ja.discarded_text(None, None), "1枚捨てた");
    assert_eq!(ja.discarded_text(theirs, None), "相手が1枚捨てた");
    assert_eq!(ja.cemetery_changed_text(None, 3), "墓場が3枚増えた");
    assert_eq!(ja.cemetery_changed_text(theirs, 3), "相手の墓場が3枚増えた");
    assert_eq!(ja.cemetery_changed_text(None, -3), "墓場を3枚使った");
    assert_eq!(
        ja.cemetery_changed_text(theirs, -3),
        "相手が墓場を3枚使った"
    );
    assert_eq!(
        ja.banished_from_hand_text(None, 3),
        "手札のカードが3枚消滅した"
    );
    assert_eq!(
        ja.banished_from_hand_text(theirs, 3),
        "相手の手札のカードが3枚消滅した"
    );
    assert_eq!(ja.hand_reduced_text(None, 3), "手札が3枚減った");
    assert_eq!(ja.hand_reduced_text(theirs, 3), "相手の手札が3枚減った");
}

/// ダメージと回復は、色を付ける部分を分けて返す。
#[test]
fn damage_and_healing_keep_the_colored_part_apart() {
    let ja = Locale::Ja;
    let split = |head: &str, tail: &str| (head.to_string(), tail.to_string());
    assert_eq!(ja.damage_text("カード", 3), split("カードに", "3ダメージ"));
    assert_eq!(
        ja.leader_damage_text(SideName::Opponent, 1),
        split("相手のリーダーに", "1ダメージ")
    );
    assert_eq!(ja.heal_text("カード", 2), split("カードが", "2回復"));
    assert_eq!(
        ja.leader_heal_text(SideName::Own, 2),
        split("自分のリーダーが", "2回復")
    );
    assert_eq!(
        ja.leader_life_text(SideName::Own, 15),
        "自分のリーダーの体力が15になった"
    );
}

/// 増減の符号は、下がるだけのときに両方を `-` にする。
#[test]
fn a_stats_delta_signs_both_numbers() {
    let ja = Locale::Ja;
    assert_eq!(ja.stats_delta(1, 0), "+1/+0");
    assert_eq!(ja.stats_delta(2, 2), "+2/+2");
    assert_eq!(ja.stats_delta(-2, 0), "-2/-0");
    assert_eq!(ja.stats_delta(0, -1), "-0/-1");
    assert_eq!(ja.stats_delta(1, -1), "+1/-1");
    assert_eq!(ja.stats_added_text("カード", 1, 0), "カードが+1/+0された");
    assert_eq!(ja.stats_expired_text("カード", 2), "カードの+2/+0が切れた");
}

/// 攻撃力と体力のうち指定した値だけを表示する。
#[test]
fn a_set_stat_names_only_the_given_values() {
    let ja = Locale::Ja;
    assert_eq!(
        ja.stats_set_text("カード", Some(1), None),
        "カードの攻撃力が1になった"
    );
    assert_eq!(
        ja.stats_set_text("カード", None, Some(1)),
        "カードの体力が1になった"
    );
    assert_eq!(
        ja.stats_set_text("カード", Some(1), Some(2)),
        "カードの攻撃力が1、体力が2になった"
    );
}

/// 能力の付与・喪失・期限切れや、カウントダウンと印の数の変化を示す行。
#[test]
fn the_ability_texts_name_what_changed() {
    let ja = Locale::Ja;
    assert_eq!(
        ja.keyword_phrase(KeywordName::Rush).as_deref(),
        Some("【突進】")
    );
    assert_eq!(
        ja.keyword_phrase(KeywordName::DoubleAttack).as_deref(),
        Some("「2回攻撃」")
    );
    assert_eq!(ja.keyword_phrase(KeywordName::ChoiceLock), None);
    assert_eq!(
        ja.gained_text("カード", "【突進】"),
        "カードが【突進】を持った"
    );
    assert_eq!(
        ja.lost_text("カード", "【守護】"),
        "カードが【守護】を失った"
    );
    assert_eq!(
        ja.lost_text("カード", ja.last_words_phrase()),
        "カードが【ラストワード】を失った"
    );
    assert_eq!(
        ja.keywords_expired_text("カード", "【突進】"),
        "カードの【突進】が切れた"
    );
    assert_eq!(
        ja.all_abilities_lost_text("カード"),
        "カードが能力すべてを失った"
    );
    assert_eq!(ja.quoted("文"), "「文」");
    assert_eq!(ja.unknown_ability_text("カード"), "カードが能力を持った");
    assert_eq!(
        ja.countdown_changed_text("カード", 2),
        "カードのカウントダウンが2になった"
    );
    assert_eq!(
        ja.sigils_changed_text("カード", SigilName::Earth, Some(2)),
        "カードの土の印が2になった"
    );
    assert_eq!(
        ja.sigils_changed_text("カード", SigilName::Clue, None),
        "カードの証拠が変わった"
    );
    assert_eq!(ja.expiry_text(SideName::Own), "自分のターン終了まで");
    assert_eq!(ja.expiry_text(SideName::Opponent), "相手のターン終了まで");
}

/// 英語の欄がまだ無い文は、`Locale::En` でも日本語を返す。
#[test]
fn english_falls_back_to_the_japanese_screen_texts() {
    assert_eq!(Locale::En.class_name(ClassName::Forest), "エルフ");
    assert_eq!(Locale::En.stat(StatRow::Hand), "手札");
    assert_eq!(Locale::En.effect_heading("カード"), "カードの効果");
    assert_eq!(
        Locale::En.card_numbers(CardKindName::Spell, 1, 0, 0),
        "コスト1 スペル"
    );
    assert_eq!(Locale::En.extra_pp(ExtraPpName::Armed), "有効化中");
}

/// 取り込みの結果は、0の項目を出さない。仮定のシートだけでも、入れたことを言う。
#[test]
fn the_import_result_names_only_what_was_imported() {
    let ja = Locale::Ja;
    assert_eq!(ja.import_status(0, 0, 0), "");
    assert_eq!(ja.import_status(0, 1, 0), "仮定のシートを1件取り込みました");
    assert_eq!(
        ja.import_status(2, 0, 1),
        "2件を取り込みました、1件はもうありました"
    );
}

/// 記録の絞り込みの欄の文。
#[test]
fn the_records_filter_wording() {
    assert_eq!(Locale::Ja.records_filter_heading(), "絞り込み");
    assert_eq!(Locale::Ja.records_filter_fold(), "«");
    assert_eq!(Locale::Ja.records_filter_unfold(), "»");
    assert_eq!(Locale::Ja.records_filter_strip(3), "絞り込み 3");
    assert_eq!(Locale::Ja.records_filter_all(), "すべて");
    assert_eq!(Locale::Ja.records_filter_player(), "プレイヤー");
    assert_eq!(Locale::Ja.records_filter_kind(), "対戦の種類");
    assert_eq!(Locale::Ja.records_filter_deck(), "自分のデッキ");
    assert_eq!(Locale::Ja.records_filter_environment(), "環境");
    assert_eq!(Locale::Ja.records_filter_period(), "期間");
    assert_eq!(Locale::Ja.records_filter_days(7), "この7日");
    assert_eq!(Locale::Ja.records_filter_days(30), "この30日");
    assert_eq!(Locale::Ja.records_filter_days(90), "この90日");
    assert_eq!(Locale::Ja.records_filter_opponent_class(), "相手のクラス");
    assert_eq!(Locale::Ja.records_filter_tag(), "タグ");
    assert_eq!(
        Locale::Ja.records_filter_tag_row("大会前", 12),
        "#大会前 12"
    );
    assert_eq!(Locale::Ja.records_filter_untagged(172), "タグなし 172件");
    assert_eq!(Locale::Ja.records_filter_needs_self(3), "自分が未設定 3件");
    assert_eq!(Locale::Ja.records_filter_clear(), "すべて外す");
    assert_eq!(
        Locale::Ja.records_filter_no_matches(),
        "条件に合う記録はありません"
    );
    assert_eq!(Locale::Ja.records_filtered_count(84), "絞り込み：84件");
    assert_eq!(Locale::Ja.records_filter_toggle(), "絞り込みの欄");
    assert_eq!(Locale::Ja.record_player_unknown(), "不明");
    assert_eq!(Locale::En.record_player_unknown(), "Unknown");
}

/// まとめて直す欄の文。
#[test]
fn the_record_bulk_wording() {
    let ja = Locale::Ja;
    assert_eq!(ja.record_selection_count(3), "3件を選択中");
    assert_eq!(ja.record_bulk_heading(3), "3件をまとめて直す");
    assert_eq!(ja.record_bulk_mixed(), "複数の値");
    assert_eq!(
        ja.record_bulk_ids(&["#182".to_string(), "#180".to_string()], 0),
        "#182・#180"
    );
    assert_eq!(
        ja.record_bulk_ids(&["#182".to_string(), "#180".to_string()], 12),
        "#182・#180 ほか 12件"
    );
    assert_eq!(ja.date(2026, 12, 5), "2026/12/05");
    assert_eq!(
        ja.date_range(2026, 12, 5, 2026, 12, 7),
        "2026/12/05 〜 2026/12/07"
    );
    assert_eq!(ja.record_bulk_self_seats(2), "自分の席がある2件だけに書く");
    assert_eq!(ja.record_bulk_tag_add(), "タグを足す");
    assert_eq!(ja.record_bulk_tag_count("大会前", 3), "#大会前 3件");
    assert_eq!(ja.record_bulk_note(), "名前・席・メモは1件ずつ直す。");
    assert_eq!(
        ja.record_bulk_save_failed(3),
        "3件をまとめて直せませんでした"
    );
    assert_eq!(
        ja.record_bulk_no_self_seat(),
        "自分の席がある記録はありません"
    );

    let en = Locale::En;
    assert_eq!(en.record_selection_count(3), "3 selected");
    assert_eq!(en.record_bulk_heading(3), "Edit 3 records");
    assert_eq!(en.record_bulk_mixed(), "Multiple values");
    assert_eq!(
        en.record_bulk_ids(&["#182".to_string(), "#180".to_string()], 12),
        "#182, #180 and 12 more"
    );
    assert_eq!(en.date(2026, 12, 5), "2026-12-05");
}

/// 書き出しの文。
#[test]
fn the_export_wording() {
    let ja = Locale::Ja;
    assert_eq!(ja.export_selected(), "書き出す");
    assert_eq!(ja.export_kamo(), ".kamo に書き出す…");
    assert_eq!(ja.export_bulk(3), "⇩ 3件を書き出す…");
    assert_eq!(ja.export_status(3), "3件を書き出しました");
    assert_eq!(
        ja.export_file_failed("2026-12-12_0900_3.kamo"),
        "2026-12-12_0900_3.kamo を書き出せませんでした"
    );
    assert_eq!(ja.export_unavailable(), "書き出せませんでした");
    assert_eq!(Locale::En.export_status(2), "Exported 2 records");
}
