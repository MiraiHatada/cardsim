//! 編集中のデッキ：中身と形式、編集履歴、判定、保存。
//!
//! カードを足せるか、未保存の変更があるか、対局に使えるかは、画面ではなく [`DeckDraft`] が判定する。
//! 判定・追加・保存には、このデッキの形式で作った [`Cards`] を渡す。
//! 形式が違う [`Cards`] を渡すとパニックする。

use std::collections::BTreeMap;
use std::fmt;
use std::mem;

use cardsim_cards::{CardIdTable, ChangedCard, PATCHES, changed_cards};
use cardsim_core::{CardId, Class};
use cardsim_deckcheck::{CardStanding, play_format_of};
use cardsim_loadout::{DeckList, Environment, Format, FormatWord};
use cardsim_store::{DeckId, DeckSave, DeckVersion, NewDeck, StoredDeck, UserStore};

use crate::cards::Cards;
use crate::deck::{check_contents, save_deck};
use crate::deck_view::{DeckJudgment, DeckView};

/// カードを1枚足せなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddRefusal {
    /// この形式で使えない。データに無いカード、対象外の弾のカード、禁止カード。
    Unavailable,
    /// デッキのクラスでもニュートラルでもない。
    WrongClass,
    /// 同じカードの上限に達している。
    Limit { limit: usize },
}

/// 保存できなかった理由。どちらの場合もDBと編集中のデッキは変わらない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeckSaveError {
    /// 使えないデッキ。画面は判定を赤い帯に出す。
    Unusable(DeckJudgment),
    /// DBへの保存時のエラー。
    Store(String),
}

impl fmt::Display for DeckSaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unusable(_) => f.write_str("the deck is not usable, so it is not saved"),
            Self::Store(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for DeckSaveError {}

/// 編集履歴に残す操作前の形式とカード。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Contents {
    format: Format,
    /// カード定義のIDごとの枚数。枚数0のIDは持たない。
    cards: BTreeMap<CardId, u32>,
}

/// 編集中のデッキ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckDraft {
    /// 保存先。新しいデッキは、保存するまで無い。
    id: Option<DeckId>,
    name: String,
    class: Class,
    contents: Contents,
    /// 最後に保存した形式の語とカードごとの枚数。初回の保存までは `None`。
    saved: Option<(FormatWord, BTreeMap<CardId, u32>)>,
    /// 最新の版を組んだときの環境。初回の保存までは `None`。
    built: Option<Environment>,
    undo: Vec<Contents>,
    redo: Vec<Contents>,
}

impl DeckDraft {
    /// 新しいデッキ。0枚から始める。クラスは後から変えられない。
    ///
    /// `class` がニュートラルならパニックする。
    pub fn new(class: Class, format: Format) -> Self {
        assert_ne!(class, Class::Neutral, "a deck has a leader class");
        Self {
            id: None,
            name: String::new(),
            class,
            contents: Contents {
                format,
                cards: BTreeMap::new(),
            },
            saved: None,
            built: None,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// 保存してあるデッキの最新の版から始める。
    ///
    /// 後の弾のカードも足せるように、形式の語は変えずに最新の環境と制限を使う。
    /// 印刷IDで書かれたカードはカード定義のIDに寄せる。カードIDテーブルに無いIDは、使えないカードとして残す。
    pub fn open(stored: &StoredDeck, table: &CardIdTable) -> Self {
        let format = play_format_of(stored.file.format(), table);
        let cards = definition_counts(
            stored
                .file
                .deck
                .cards
                .iter()
                .map(|card| (card.value.id, card.value.count)),
            table,
        );
        Self {
            id: Some(stored.id),
            name: stored.name().to_string(),
            class: stored.file.class(),
            contents: Contents {
                format,
                cards: cards.clone(),
            },
            saved: Some((format.kind.word(), cards)),
            built: stored.file.format().map(|format| format.environment),
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn id(&self) -> Option<DeckId> {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// 名前を変える。新しいデッキはこの名前で保存する。
    /// 保存済みのデッキは `rename_deck` でDBの名前を変えてから、ここで表示名を合わせる。
    pub fn set_name(&mut self, name: &str) {
        name.clone_into(&mut self.name);
    }

    pub fn class(&self) -> Class {
        self.class
    }

    pub fn format(&self) -> Format {
        self.contents.format
    }

    /// 最新の版を組んだときの環境。新しいデッキには無い。
    pub fn built_environment(&self) -> Option<Environment> {
        self.built
    }

    /// カード定義 `card` の枚数。
    pub fn copies(&self, card: CardId) -> u32 {
        self.contents.cards.get(&card).copied().unwrap_or(0)
    }

    /// 合計の枚数。
    pub fn total(&self) -> usize {
        self.contents
            .cards
            .values()
            .map(|&count| count as usize)
            .sum()
    }

    /// 今の中身。
    pub fn list(&self) -> DeckList {
        DeckList::from_entries(
            self.class,
            self.contents
                .cards
                .iter()
                .map(|(&card, &count)| (card, count)),
        )
    }

    /// 判定、行、コスト曲線。
    pub fn view(&self, cards: &Cards) -> DeckView {
        self.require_format(cards);
        cards.deck_view_of(&self.name, &self.list())
    }

    /// 未保存の変更があるか。形式の語とカードごとの枚数を最後に保存した値と比べる。
    ///
    /// 環境だけの違いは数えない。初回の保存までは1枚でも入っていれば `true`。
    pub fn is_unsaved(&self) -> bool {
        match &self.saved {
            None => !self.contents.cards.is_empty(),
            Some((word, cards)) => {
                *word != self.contents.format.kind.word() || *cards != self.contents.cards
            }
        }
    }

    /// 組んだときの環境から今の形式の環境までに、数値か能力の変わったカード。新しいデッキでは空。
    pub fn changes_since_built(&self, table: &CardIdTable) -> Vec<ChangedCard> {
        let Some(built) = self.built else {
            return Vec::new();
        };
        let ids: Vec<CardId> = self.contents.cards.keys().copied().collect();
        changed_cards(
            &ids,
            built,
            self.contents.format.environment,
            table,
            PATCHES,
        )
    }

    /// カードを1枚足す。40枚を超えても足せる（入れ替えで先に足して後で抜く）。
    ///
    /// # Errors
    ///
    /// 足せない理由を返し、何も変えない。
    pub fn add(&mut self, cards: &Cards, card: CardId) -> Result<(), AddRefusal> {
        self.require_format(cards);
        let standing = cards.card_rules().standing(card);
        let CardStanding::Found {
            card: definition,
            limit,
            ..
        } = standing
        else {
            return Err(AddRefusal::Unavailable);
        };
        if !standing.usable() {
            return Err(AddRefusal::Unavailable);
        }
        if !standing.fits_class(self.class) {
            return Err(AddRefusal::WrongClass);
        }
        let copies = self.copies(definition);
        if copies as usize >= limit {
            return Err(AddRefusal::Limit { limit });
        }
        let mut next = self.contents.clone();
        next.cards.insert(definition, copies + 1);
        self.apply(next);
        Ok(())
    }

    /// カードを1枚抜く。0枚になったカードは中身から消える。入っていなければ何もせず `false`。
    pub fn remove(&mut self, card: CardId) -> bool {
        let copies = self.copies(card);
        if copies == 0 {
            return false;
        }
        let mut next = self.contents.clone();
        if copies == 1 {
            next.cards.remove(&card);
        } else {
            next.cards.insert(card, copies - 1);
        }
        self.apply(next)
    }

    /// この形式で使えないカードをまとめて抜き、抜いた枚数を返す。全部で1回の操作に数える。
    pub fn remove_unusable(&mut self, cards: &Cards) -> usize {
        self.require_format(cards);
        let rules = cards.card_rules();
        let mut next = self.contents.clone();
        next.cards.retain(|&card, _| rules.standing(card).usable());
        let before = self.total();
        self.apply(next);
        before - self.total()
    }

    /// 形式を `cards` の形式に変える。使えなくなったカードは残す。
    pub fn set_format(&mut self, cards: &Cards) {
        let mut next = self.contents.clone();
        next.format = cards.format();
        self.apply(next);
    }

    /// 版の中身を編集中のデッキに入れる。DBには書かない。
    ///
    /// 形式の語が同じなら編集中の形式を保つ。違えば復元する版の形式の語に合わせて最新の環境と制限を使う。
    /// このデッキの版でなければパニックする。
    pub fn restore_version(&mut self, version: &DeckVersion, table: &CardIdTable) {
        assert_eq!(
            Some(version.deck_id),
            self.id,
            "a version of another deck cannot be restored"
        );
        let format = if version.format.kind.word() == self.contents.format.kind.word() {
            self.contents.format
        } else {
            play_format_of(Some(version.format), table)
        };
        let cards = definition_counts(
            version.cards.iter().map(|card| (card.id, card.count)),
            table,
        );
        self.apply(Contents { format, cards });
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// 1段戻す。戻す段が無ければ何もせず `false`。
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        self.redo.push(mem::replace(&mut self.contents, previous));
        true
    }

    /// 1段やり直す。やり直す段が無ければ何もせず `false`。
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(mem::replace(&mut self.contents, next));
        true
    }

    /// 今の中身をDBに保存する。元に戻す履歴もやり直す履歴も残る。
    ///
    /// 新しいデッキはここで作り、保存してあるデッキは版を足す（最新の版と同じ中身なら足さない）。
    /// 40枚に足りないデッキは保存できる。
    ///
    /// # Errors
    ///
    /// デッキが使用不可なら判定を、DBへの保存に失敗したらエラーの内容を返す。
    pub fn save(&mut self, store: &mut UserStore, cards: &Cards) -> Result<(), DeckSaveError> {
        self.require_format(cards);
        let judgment = self.view(cards).judgment;
        if matches!(judgment, DeckJudgment::Unusable { .. }) {
            return Err(DeckSaveError::Unusable(judgment));
        }
        let list = self.list();
        let format = self.contents.format;
        match self.id {
            Some(id) => {
                let saved =
                    save_deck(store, id, &list, format, cards).map_err(DeckSaveError::Store)?;
                // 版が増えなければ、組んだときの環境もDBの最新の版に合わせて変えない。
                if matches!(saved, DeckSave::Saved(_)) {
                    self.built = Some(format.environment);
                }
            }
            None => {
                let name = self.name.trim().to_string();
                let id = self
                    .insert(store, cards, &list, &name)
                    .map_err(DeckSaveError::Store)?;
                self.id = Some(id);
                self.name = name;
                self.built = Some(format.environment);
            }
        }
        self.saved = Some((format.kind.word(), self.contents.cards.clone()));
        Ok(())
    }

    /// 新しいデッキを、取り込みと同じ検査を通してDBに入れる。
    fn insert(
        &self,
        store: &mut UserStore,
        cards: &Cards,
        list: &DeckList,
        name: &str,
    ) -> Result<DeckId, String> {
        check_contents(list, self.contents.format, cards)?;
        let rows: Vec<_> = self
            .contents
            .cards
            .iter()
            .map(|(&id, &count)| cardsim_kamo::CardEntry { id, count })
            .collect();
        let mut write = store.write()?;
        let id = write.insert_deck(&NewDeck {
            name,
            class: self.class,
            format: self.contents.format,
            cards: &rows,
        })?;
        write.commit()?;
        Ok(id)
    }

    /// 中身を `next` に置き換え、変更前の中身を履歴に積む。変わらなければ何もせず `false`。
    fn apply(&mut self, next: Contents) -> bool {
        if next == self.contents {
            return false;
        }
        self.undo.push(mem::replace(&mut self.contents, next));
        self.redo.clear();
        true
    }

    fn require_format(&self, cards: &Cards) {
        assert_eq!(
            cards.format(),
            self.contents.format,
            "the card data must be built for the format of the deck"
        );
    }
}

/// 印刷IDの違うカードもカード定義のIDごとに枚数を合計する。
fn definition_counts(
    entries: impl Iterator<Item = (CardId, u32)>,
    table: &CardIdTable,
) -> BTreeMap<CardId, u32> {
    let mut counts = BTreeMap::new();
    for (written, count) in entries {
        if count == 0 {
            continue;
        }
        let card = table.card_of(written.raw()).unwrap_or(written);
        let total: &mut u32 = counts.entry(card).or_default();
        *total = total.saturating_add(count);
    }
    counts
}
