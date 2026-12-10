//! デッキファイルの読み込みと書き出し、取り込みの検査、デッキの見出し。
//!
//! 画面とヘッドレスの runner が1つの定義を共有する。
//! デッキの検査そのものは `cardsim-deckcheck` が持つ。

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;

use cardsim_cards::{check_environment, newest_format};
use cardsim_core::{CardId, CardSet};
use cardsim_data::CardCatalog;
use cardsim_deckcheck::{
    DECK_SIZE, DeckProblem, card_definition_ids, check_deck_in, is_only_incomplete,
};
use cardsim_files::deck_display_name;
use cardsim_kamo::{
    Annotations, CardEntry, DeckFile, Generated, class_name, parse_deck, write_deck,
};
use cardsim_loadout::{DeckList, Environment, Format, FormatWord};
use cardsim_record::{AgentRecord, DeckRecord, PlayerRecord};
use cardsim_store::{DeckId, DeckSave, NewDeck, UserStore};

use crate::cards::Cards;

/// `.damo` を取り込み、利用者のDBの表に書いてIDを返す。
///
/// 印刷IDを拒み、取り込むときに確定した形式で [rule:deck.size] [rule:deck.rotation] [rule:deck.unlimited] [rule:deck.infinity] を見る。
/// 形式は `format` の行で、無ければこのデータの最新のアンリミテッド。
/// 40枚に足りないことだけが問題なら、途中のデッキとして取り込む。
/// ほかの問題があれば取り込まない。
/// 検査に通ってから1つのトランザクションで書く。
/// 形式は取り込むときに確定して書く。
pub fn import_deck(store: &mut UserStore, source: &Path, cards: &Cards) -> Result<DeckId, String> {
    if !source.is_file() {
        return Err(format!("{}: not a file", source.display()));
    }
    if !source
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("damo"))
    {
        return Err(format!("{}: not a .damo deck", source.display()));
    }
    let text = std::fs::read_to_string(source)
        .map_err(|error| format!("{}: {error}", source.display()))?;
    let file = parse_deck(&text).map_err(|error| format!("{}: {error}", source.display()))?;
    let name = deck_display_name(&file, source);
    let deck = file.deck_list();
    let format = file.format().unwrap_or_else(|| latest_format(cards));
    // 同じカードの行が2つあれば1行にまとめる。表の組（`version_id`・`card_id`）が1行を決める。
    let mut totals: BTreeMap<u32, u32> = BTreeMap::new();
    for entry in &file.deck.cards {
        let total = totals.entry(entry.value.id.raw()).or_default();
        *total = total.checked_add(entry.value.count).ok_or_else(|| {
            format!(
                "{}: card {} has too many copies",
                source.display(),
                entry.value.id
            )
        })?;
    }
    let rows: Vec<CardEntry> = totals
        .into_iter()
        .map(|(id, count)| CardEntry {
            id: CardId::new(id),
            count,
        })
        .collect();
    check_contents(&deck, format, cards)
        .map_err(|error| format!("{}: deck \"{name}\": {error}", source.display()))?;
    let mut write = store.write()?;
    let id = write.insert_deck(&NewDeck {
        name: &name,
        class: file.class(),
        format,
        cards: &rows,
    })?;
    write.commit()?;
    Ok(id)
}

/// デッキの中身を版として保存する。
///
/// 検査は [`import_deck`] と同じ（印刷IDを断り、環境がカードIDテーブルの範囲にあるかと、形式のとおりかを確かめる）。
/// 40枚に足りないことだけが問題なら、途中のデッキとして保存する。
/// クラスは組んだデッキのものを使い、DBのデッキのクラスと違えばエラーにして何も書かない。
/// 最新の版と形式の語とカードが同じなら、版を作らない。
/// 検査に落ちたら何も書かない。
pub fn save_deck(
    store: &mut UserStore,
    id: DeckId,
    deck: &DeckList,
    format: Format,
    cards: &Cards,
) -> Result<DeckSave, String> {
    check_contents(deck, format, cards).map_err(|error| format!("deck {id}: {error}"))?;
    let mut write = store.write()?;
    let saved = write.save_deck(id, deck, format)?;
    write.commit()?;
    Ok(saved)
}

/// デッキの中身の検査。`import_deck` と `save_deck` が同じ検査を通る。
/// 環境がカードIDテーブルの範囲にあるかを確かめ、印刷IDを断り、形式のとおりに検査する。
/// 40枚に足りないことだけが問題なら通す。
fn check_contents(deck: &DeckList, format: Format, cards: &Cards) -> Result<(), String> {
    check_environment(format.environment, cards.table())?;
    card_definition_ids(deck, cards.table()).map_err(|error| error.to_string())?;
    if let Err(problems) = check_deck_in(
        deck,
        cards.db(),
        cards.table(),
        format,
        cardsim_cards::LIMITS,
    ) {
        if !is_only_incomplete(&problems) {
            let found: Vec<String> = problems
                .iter()
                .map(|problem| describe_problem(problem, cards.catalog()))
                .collect();
            return Err(found.join("; "));
        }
    }
    Ok(())
}

/// 表から正規形の `.damo` を書き出す。
///
/// `format` の行は必ず書き、`card` の行はカードIDの昇順にする。
/// 生成の注釈（カード名）は目録から作り直す。
/// 既にあるファイルは上書きしない。
pub fn export_deck(
    store: &UserStore,
    id: DeckId,
    path: &Path,
    catalog: &CardCatalog,
) -> Result<(), String> {
    let stored = store
        .deck(id)?
        .ok_or_else(|| format!("{}: no deck {id} in the user store", store.path().display()))?;
    let mut file = stored.file;
    for card in &mut file.deck.cards {
        card.annotations = Annotations::empty();
        if let Some(meta) = catalog.get(card.value.id) {
            card.annotations.generated.push(Generated {
                word: 1,
                text: meta.def.name.clone(),
            });
        }
    }
    let text = write_deck(&file);
    if path.exists() {
        return Err(format!(
            "{}: already exists; refusing to overwrite",
            path.display()
        ));
    }
    let mut out = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(out) => out,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(format!(
                "{}: already exists; refusing to overwrite",
                path.display()
            ));
        }
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    if let Err(error) = out.write_all(text.as_bytes()) {
        drop(out);
        let _ = std::fs::remove_file(path);
        return Err(format!("{}: {error}", path.display()));
    }
    Ok(())
}

/// `.damo` に `format` の行が無ければ、取り込むデータの最新のアンリミテッドを使う。
fn latest_format(cards: &Cards) -> Format {
    newest_format(FormatWord::Unlimited, cards.table())
}

/// 取り込めない理由の1行（CLIのエラーは英語）。
/// カード名は目録から引く。
pub(crate) fn describe_problem(problem: &DeckProblem, catalog: &CardCatalog) -> String {
    match problem {
        DeckProblem::Incomplete { cards } => {
            format!("incomplete deck: {cards} cards (a deck has {DECK_SIZE})")
        }
        DeckProblem::TooManyCards { cards } => {
            format!("too many cards: {cards} (a deck has {DECK_SIZE})")
        }
        DeckProblem::TooManyCopies {
            card, count, limit, ..
        } => {
            let name = catalog
                .get(*card)
                .map_or("?", |meta| meta.def.name.as_str());
            format!("{count} copies of \"{name}\" (at most {limit})")
        }
        DeckProblem::WrongClass { class, cards } => {
            let ids: Vec<String> = cards.iter().map(std::string::ToString::to_string).collect();
            format!(
                "cards outside the deck's class ({}): {}",
                class_name(*class),
                ids.join(", ")
            )
        }
        DeckProblem::Unavailable { cards } => {
            let ids: Vec<String> = cards.iter().map(std::string::ToString::to_string).collect();
            format!("cards not usable in this data: {}", ids.join(", "))
        }
        DeckProblem::UnknownLimits { serial, newest } => {
            format!("the limits list {serial} is not in this build (the newest is {newest})")
        }
    }
}

/// デッキ名・クラスと `agent`（`AgentRecord::kind`）から、記録の見出し用のプレイヤー情報を作る。
pub fn deck_player(file: &DeckFile, agent: &str) -> PlayerRecord {
    PlayerRecord::new(
        Some(DeckRecord {
            name: file.deck.name().map(str::to_string),
        }),
        cardsim_kamo::SeatClass::Class(file.class()),
        AgentRecord::new(agent),
    )
}

/// デッキの `format` の行が指す、組んだときの環境。行が無ければ `None`。
///
/// 形式の語は落とす。
pub fn deck_created_environment(file: &DeckFile) -> Option<Environment> {
    file.format().map(|format| format.environment)
}

/// デッキの `format` の行が指す、組んだときの弾。行が無ければ `None`。
pub fn deck_created_card_set(file: &DeckFile) -> Option<CardSet> {
    deck_created_environment(file).map(|environment| environment.card_set)
}
