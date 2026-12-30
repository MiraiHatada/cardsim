//! デッキの名前・メモ・タグの編集、デッキの複製とごみ箱への出し入れ。
//!
//! 呼び出しごとにトランザクションを開始し、途中で失敗したらすべての変更を取り消す。
//! ほかのアプリの変更を消さないように、タグの読み取りと更新は同じトランザクションで行う。

use std::path::Path;

use cardsim_store::{DeckId, StoreWrite, UserStore};

use crate::record_edit::tag_word;

/// デッキの名前を変える。版は作らない。空の名前は指定できない。ごみ箱にあるデッキの名前は変えられない。
pub fn rename_deck(db: &Path, id: DeckId, name: &str) -> Result<(), String> {
    write(db, |write| write.rename_deck(id, name))
}

/// デッキのメモを全文置き換える。版は作らない。ごみ箱にあるデッキのメモは変えられない。
pub fn set_deck_memo(db: &Path, id: DeckId, memo: &str) -> Result<(), String> {
    write(db, |write| write.set_deck_memo(id, memo))
}

/// デッキにタグを足す。もう付いているデッキには重ねない。先頭の `#` は落とす。
pub fn add_deck_tag(db: &Path, ids: &[DeckId], tag: &str) -> Result<(), String> {
    let tag = tag_word(tag)?;
    edit_tags(db, ids, |tags| {
        if !tags.contains(&tag) {
            tags.push(tag.clone());
        }
    })
}

/// デッキからタグを外す。先頭の `#` は落とす。
pub fn remove_deck_tag(db: &Path, ids: &[DeckId], tag: &str) -> Result<(), String> {
    let tag = tag_word(tag)?;
    edit_tags(db, ids, |tags| tags.retain(|current| current != &tag))
}

/// 最新の版の中身とタグとメモを写したデッキを作り、そのIDを返す。
pub fn duplicate_deck(db: &Path, id: DeckId, name: &str) -> Result<DeckId, String> {
    write(db, |write| write.duplicate_deck(id, name))
}

/// デッキをごみ箱へ入れる。もう入っているデッキが混ざっていたら誤りで、何も変えない。
pub fn trash_decks(db: &Path, ids: &[DeckId]) -> Result<(), String> {
    write(db, |write| {
        for &id in ids {
            if write.deck_in_trash(id)? {
                return Err(format!(
                    "{}: deck {id} is already in the trash",
                    db.display()
                ));
            }
            write.trash_deck(id)?;
        }
        Ok(())
    })
}

/// デッキをごみ箱から戻す。ごみ箱の外のデッキが混ざっていたら誤りで、何も変えない。
pub fn restore_decks(db: &Path, ids: &[DeckId]) -> Result<(), String> {
    write(db, |write| {
        for &id in ids {
            if !write.deck_in_trash(id)? {
                return Err(format!("{}: deck {id} is not in the trash", db.display()));
            }
            write.restore_deck(id)?;
        }
        Ok(())
    })
}

fn edit_tags(
    db: &Path,
    ids: &[DeckId],
    mut edit: impl FnMut(&mut Vec<String>),
) -> Result<(), String> {
    write(db, |write| {
        for &id in ids {
            let mut tags = write.deck_tags(id)?;
            edit(&mut tags);
            write.set_deck_tags(id, &tags)?;
        }
        Ok(())
    })
}

/// DBを開き、`change` が成功したときだけコミットする。
fn write<T>(
    db: &Path,
    change: impl FnOnce(&mut StoreWrite<'_>) -> Result<T, String>,
) -> Result<T, String> {
    if !db.is_file() {
        return Err(format!("{}: no user store", db.display()));
    }
    let mut store = UserStore::open(db)?;
    let mut write = store.write()?;
    let value = change(&mut write)?;
    write.commit()?;
    Ok(value)
}
