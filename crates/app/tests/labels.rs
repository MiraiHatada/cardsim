//! 画面の文言の言語。英語の欄はまだ無く、`Locale::En` でも日本語を返す。

use cardsim_app::{
    Action, BoardCardView, BoardStats, Button, Cards, DeckFile, DeckJudgment, DeckProblem,
    DeckRejection, DeckTitle, FormatWord, GameSetup, HandView, Labels, Locale, MenuName, Notice,
    PhaseView, PlayerRecord, ScreenName, Seat, SeatName, Session, ThoughtView, TimelineEntry,
    TimelineView, Visibility, describe_action,
};
use cardsim_core::{
    CardId, CardKind, Class, Evolution, InstanceId, Keywords, Phase, Pick, SigilKind, Target,
};

mod common;

fn player(deck: &DeckFile) -> PlayerRecord {
    cardsim_app::deck_player(deck, "human")
}

/// 思考の記録の見出しを試すための、候補を持たない思考。
fn thought(agent: &str) -> ThoughtView {
    ThoughtView {
        agent: agent.to_string(),
        summary: Some("summary".to_string()),
        candidates: Vec::new(),
    }
}

fn session(cards: &Cards, seed: u64) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword), player(&dragon)],
    );
    Session::start(cards, setup).expect("the decks are valid")
}

/// 手札のフォロワーを1枚場に出す。
fn play_a_follower(session: &mut Session, cards: &Cards) {
    let seat = session.game().deciding_seat().expect("a main phase");
    let action = session
        .game()
        .legal_actions(cards.db())
        .into_iter()
        .find(|action| match action {
            Action::Play { hand } => {
                cards
                    .db()
                    .get(session.game().player(seat).hand[*hand].card())
                    .kind
                    == CardKind::Follower
            }
            _ => false,
        })
        .expect("a playable follower in the hand");
    assert!(session.apply(cards, action));
}

/// 画面とログのターン番号は、先攻・後攻それぞれのターン数。両方の2ターン目が2になる。
#[test]
fn the_turn_number_counts_the_turns_of_each_seat() {
    let cards = common::test_cards();
    let mut session = session(&cards, 42);
    assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
    assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));

    let labels = Labels::JA;
    let visibility = Visibility::for_seats([true; 2], false);
    let mut board = cards.board(&session, visibility);
    assert_eq!(board.turn, 1);
    assert_eq!(labels.phase(&board.phase, board.turn), "ターン 1（先攻）");

    assert!(session.apply(&cards, Action::EndTurn));
    board = cards.board(&session, visibility);
    assert_eq!(board.turn, 1);
    assert_eq!(labels.phase(&board.phase, board.turn), "ターン 1（後攻）");

    assert!(session.apply(&cards, Action::EndTurn));
    board = cards.board(&session, visibility);
    assert_eq!(board.turn, 2);
    assert_eq!(labels.phase(&board.phase, board.turn), "ターン 2（先攻）");
    play_a_follower(&mut session, &cards);
    assert!(session.apply(&cards, Action::EndTurn));

    board = cards.board(&session, visibility);
    assert_eq!(board.turn, 2);
    assert_eq!(labels.phase(&board.phase, board.turn), "ターン 2（後攻）");
    play_a_follower(&mut session, &cards);

    let timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        visibility,
        Seat::First,
        labels,
    );
    for seat in [Seat::First, Seat::Second] {
        assert!(
            timeline.entries.iter().any(|entry| matches!(
                entry,
                TimelineEntry::Turn { turn: 2, seat: found, .. } if *found == seat
            )),
            "{seat:?} has no heading for its second turn"
        );
    }
    let plays = cards.plays(&session, visibility);
    for seat in [Seat::First, Seat::Second] {
        let turns: Vec<u32> = plays[seat.index()].iter().map(|play| play.turn).collect();
        assert_eq!(turns, vec![2], "{seat:?} has no play in its second turn");
    }
}

/// 対局のタブのデッキの組み合わせは、デッキ名を並べ、名前が無ければクラス名にする。
#[test]
fn the_deck_matchup_uses_the_deck_names_and_falls_back_to_the_classes() {
    let labels = Labels::JA;
    let mixed = [
        DeckTitle {
            name: Some("ランプ".to_string()),
            class: Some(Class::Dragon),
        },
        DeckTitle {
            name: None,
            class: Some(Class::Sword),
        },
    ];
    assert_eq!(labels.deck_matchup(&mixed), "ランプ 対 ロイヤル");
    let unnamed = [
        DeckTitle {
            name: None,
            class: Some(Class::Forest),
        },
        DeckTitle {
            name: None,
            class: None,
        },
    ];
    assert_eq!(labels.deck_matchup(&unnamed), "エルフ 対 不明");
}

/// 新しい対局のタブの名前は番号を半角の括弧で添える。名前を変えるメニューの語も見る。
#[test]
fn a_new_game_tab_carries_its_number_and_the_menu_renames_it() {
    let labels = Labels::JA;
    assert_eq!(labels.new_game_tab_name(1), "新しい対局 (1)");
    assert_eq!(labels.menu_rename(), "名前を変更");
}

/// 記録の「操作」の語は、人間とCPUの種類の日本語の呼び名で出す。知らない語も括弧に入れて残す。
#[test]
fn the_agent_words_read_as_a_human_or_a_cpu_kind() {
    assert_eq!(Labels::JA.agent_name("human"), "人間");
    assert_eq!(Labels::JA.agent_name("greedy"), "CPU（貪欲）");
    assert_eq!(Labels::JA.agent_name("random"), "CPU（ランダム）");
    assert_eq!(Labels::JA.agent_name("az"), "CPU（az）");
    assert_eq!(Labels::JA.agent_kind_name("greedy"), "貪欲");
    assert_eq!(Labels::JA.agent_kind_name("random"), "ランダム");
    assert_eq!(Labels::JA.agent_kind_name("az"), "az");
}

/// 思考の見出しは、`agent` の語をCPUの種類だけの呼び名にし、知らない語はそのまま残す。
#[test]
fn the_thought_heading_names_only_the_cpu_kind() {
    assert_eq!(
        Labels::JA.thought_heading(Some(&thought("greedy"))),
        "思考の候補（貪欲）summary"
    );
    assert_eq!(
        Labels::JA.thought_heading(Some(&thought("random"))),
        "思考の候補（ランダム）summary"
    );
    assert_eq!(
        Labels::JA.thought_heading(Some(&thought("mcts"))),
        "思考の候補（mcts）summary"
    );
    assert_eq!(Labels::JA.thought_heading(None), "思考の候補");
}

#[test]
fn english_falls_back_to_the_japanese_labels() {
    let ja = Labels::new(Locale::Ja);
    let en = Labels::new(Locale::En);
    assert_eq!(en.seat(Seat::First), ja.seat(Seat::First));
    assert_eq!(en.seat(Seat::Second), ja.seat(Seat::Second));
    assert_eq!(
        en.status(true, false, false, false),
        ja.status(true, false, false, false)
    );
    assert_eq!(
        en.tribes(&["妖精".to_string()]),
        ja.tribes(&["妖精".to_string()])
    );
    assert_eq!(en.lang().hand_slot(0), ja.lang().hand_slot(0));
    assert_eq!(en.lang().mulligan_action(2), ja.lang().mulligan_action(2));
    assert_eq!(
        en.lang().play_action("カード"),
        ja.lang().play_action("カード")
    );
    assert_eq!(
        en.lang().attack_action("A", en.target_leader()),
        ja.lang().attack_action("A", ja.target_leader())
    );
    assert_eq!(
        en.lang().step_line(SeatName::First, "X"),
        ja.lang().step_line(SeatName::First, "X")
    );
    assert_eq!(en.battle_start(), ja.battle_start());
    assert_eq!(en.disarm(), ja.disarm());
    assert_eq!(en.position(3, 10), ja.position(3, 10));
    assert_eq!(en.extra_pp_wait(2), ja.extra_pp_wait(2));
    assert_eq!(
        en.thought_heading(Some(&thought("mcts"))),
        ja.thought_heading(Some(&thought("mcts")))
    );
    for button in [
        Button::EndTurn,
        Button::ArmExtraPp,
        Button::DisarmExtraPp,
        Button::FuseDone,
        Button::Mulligan,
        Button::Mode(0),
    ] {
        assert_eq!(en.button(button, None), ja.button(button, None));
    }
    for menu in MenuName::ALL {
        assert_eq!(en.menu(menu), ja.menu(menu));
    }
    for screen in ScreenName::ALL {
        assert_eq!(en.screen_name(screen), ja.screen_name(screen));
    }
    assert_eq!(en.agent_name("greedy"), ja.agent_name("greedy"));
    assert_eq!(en.agent_kind_name("greedy"), ja.agent_kind_name("greedy"));
    assert_eq!(en.tabs(), ja.tabs());
}

#[test]
fn english_builds_the_same_board_and_log() {
    let cards = common::test_cards();
    let mut session = session(&cards, 42);
    session.apply(&cards, Action::Mulligan { swap: 0b01 });
    session.apply(&cards, Action::Mulligan { swap: 0 });
    session.apply(&cards, Action::EndTurn);
    session.goto(2);

    let ja = Labels::new(Locale::Ja);
    let en = Labels::new(Locale::En);
    let visibility = Visibility::for_seats([true; 2], false);
    let ja_board = cards.board(&session, visibility);
    let en_board = cards.board(&session, visibility);
    assert_eq!(
        ja.phase(&ja_board.phase, ja_board.turn),
        en.phase(&en_board.phase, en_board.turn)
    );
    for seat in [Seat::First, Seat::Second] {
        let (left, right) = (ja_board.seat(seat), en_board.seat(seat));
        assert_eq!(
            ja.leader(left, "you"),
            en.leader(right, "you"),
            "the leader lines of {} differ",
            ja.seat(seat)
        );
        for (a, b) in left.board.iter().zip(&right.board) {
            assert_eq!(ja.board_card(a), en.board_card(b));
        }
        for (a, b) in left.hand.iter().zip(&right.hand) {
            assert_eq!(ja.hand_card(a), en.hand_card(b));
        }
    }

    let ja_timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        visibility,
        Seat::First,
        ja,
    );
    let en_timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        visibility,
        Seat::First,
        en,
    );
    assert_eq!(ja_timeline, en_timeline);
    assert!(
        ja_timeline
            .entries
            .iter()
            .any(|entry| matches!(entry, TimelineEntry::Step { .. }))
    );

    // 行動の説明も同じ。
    let game = session.game();
    let actions = [
        Action::EndTurn,
        Action::ArmExtraPp,
        Action::Play { hand: 0 },
        Action::Attack {
            attacker: 0,
            target: Target::Leader,
        },
        Action::Choose(Pick::Hand(0)),
        Action::Choose(Pick::EnemyLeader),
    ];
    for action in actions {
        assert_eq!(
            describe_action(game, cards.catalog(), action, ja.lang()),
            describe_action(game, cards.catalog(), action, en.lang())
        );
    }

    // 手札の見え方によらず、手札の行も同じ形。
    let hidden = Visibility::hidden();
    let hidden_timeline = TimelineView::build(
        &session,
        cards.db(),
        cards.catalog(),
        hidden,
        Seat::First,
        en,
    );
    assert_eq!(
        hidden_timeline,
        TimelineView::build(
            &session,
            cards.db(),
            cards.catalog(),
            hidden,
            Seat::First,
            ja
        )
    );
    assert!(matches!(
        session.game().phase,
        Phase::Main(Seat::First | Seat::Second)
    ));
    assert!(matches!(
        en_board.phase,
        PhaseView::Main { .. } | PhaseView::Mulligan { .. } | PhaseView::Choosing { .. }
    ));
    assert!(matches!(
        en_board.seats[0].hand.first(),
        Some(HandView::FaceUp(_))
    ));
}

/// 印を持つアミュレットの表示用の盤面のカード。
fn sigil_amulet(name: &str, sigil_kind: Option<SigilKind>) -> BoardCardView {
    BoardCardView {
        slot: 0,
        instance: InstanceId::NONE,
        id: CardId::new(1),
        name: name.to_string(),
        image_key: None,
        class: None,
        evolution: Evolution::None,
        keywords: Keywords::NONE,
        is_follower: false,
        kind: CardKind::Amulet,
        stats: BoardStats {
            atk: 0,
            life: 0,
            max_life: 0,
            cost: 1,
            printed_cost: 1,
            printed_atk: 0,
            printed_life: 0,
        },
        countdown: None,
        sigils: 2,
        has_sigils: true,
        sigil_kind,
        info: None,
        counts: Vec::new(),
    }
}

#[test]
fn the_sigil_label_names_the_kind_of_sigil() {
    let labels = Labels::JA;
    let earth = sigil_amulet("earth", Some(SigilKind::EarthSigil));
    let clue = sigil_amulet("clue", Some(SigilKind::Clue));
    assert_eq!(
        labels.board_card(&earth).last().map(String::as_str),
        Some("土の印 2")
    );
    assert_eq!(
        labels.board_card(&clue).last().map(String::as_str),
        Some("証拠 2")
    );
}

/// 枚数は判定の横に出るので、帯の文は不足枚数に依らない。
#[test]
fn a_short_deck_is_told_it_lacks_cards_without_the_number() {
    for missing in [1, 30] {
        assert_eq!(
            Labels::JA.deck_trouble(&DeckJudgment::Short { missing }, FormatWord::Rotation),
            ["枚数が足りません"]
        );
    }
}

/// デッキの検査の文は、目録から引いた名前を受け取り、決まった形の文にする。
/// 二重かぎ括弧はカード名にだけ使うので、期待値ではエスケープで書く。
#[test]
fn the_deck_problem_sentences_keep_their_shape() {
    let labels = Labels::JA;
    let card = CardId::new(1);
    let problem = DeckProblem::TooManyCopies {
        card,
        cards: vec![card],
        count: 4,
        limit: 3,
    };
    assert_eq!(
        labels.deck_problem(&problem, Some("同名カード")),
        "\u{300E}同名カード\u{300F}が4枚（3枚まで）"
    );
    let banned = DeckProblem::TooManyCopies {
        card,
        cards: vec![card],
        count: 2,
        limit: 0,
    };
    assert_eq!(
        labels.deck_problem(&banned, Some("同名カード")),
        "\u{300E}同名カード\u{300F}は禁止されている（2枚）"
    );
    let incomplete = DeckProblem::Incomplete { cards: 39 };
    assert_eq!(
        labels.deck_problem(&incomplete, None),
        "枚数不足（枚数が39枚、40枚に足りない）"
    );
    let too_many = DeckProblem::TooManyCards { cards: 41 };
    assert_eq!(labels.deck_problem(&too_many, None), "枚数が41枚（40枚）");
    let notice = Notice::DeckRejected {
        problems: vec![DeckRejection {
            deck: "試験".to_string(),
            card_name: Some("同名カード".to_string()),
            problem,
        }],
    };
    assert_eq!(
        labels.notice(&notice),
        "対局を始められない：デッキ「試験」の\u{300E}同名カード\u{300F}が4枚（3枚まで）"
    );
}
