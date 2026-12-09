//! カードIDテーブルと取得した目録から、対局に使う `CardDb` を組む。

use cardsim_cards::{CardIdTable, DbError, card_db_at, newest_environment};
use cardsim_core::CardDb;
use cardsim_data::CardCatalog;
use cardsim_loadout::Environment;

/// カードIDテーブルから、`environment` の `CardDb` を作り、目録の名前を重ねる。
/// `environment` が `None` なら最新の版。
///
/// 版を戻せないときは、目録に名前があればその名前を添える。
pub fn card_db(
    catalog: &CardCatalog,
    table: &CardIdTable,
    environment: Option<Environment>,
) -> Result<CardDb, String> {
    let newest = newest_environment(table);
    let environment = environment.unwrap_or(newest);
    let mut db = card_db_at((environment != newest).then_some(environment), table)
        .map_err(|error| with_card_name(&error, catalog))?;
    catalog.overlay(&mut db);
    Ok(db)
}

/// 版を戻せない理由に、目録から引いたカード名を添える。
fn with_card_name(error: &DbError, catalog: &CardCatalog) -> String {
    let name = match error {
        DbError::Environment(environment) => environment
            .card()
            .and_then(|id| catalog.get(id))
            .map(|meta| meta.def.name.clone()),
        DbError::NoSuchEnvironment(_) | DbError::UnknownLimits { .. } => None,
    };
    match name {
        Some(name) => format!("{error} ({name})"),
        None => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// カードIDテーブルに無いリビジョンは、対局を始める前に断る。
    #[test]
    fn a_revision_outside_the_card_id_table_is_refused_before_a_game() {
        let error = card_db(
            &CardCatalog::default(),
            &cardsim_cards::card_id_table(),
            Some(Environment::new(6, 3)),
        )
        .expect_err("no revision 3");
        assert!(error.contains("no revision 3"), "{error}");
    }
}
