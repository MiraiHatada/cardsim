//! 取得物の変換のテストの入口。
//!
//! 取得したデータを読む入口は `common/fetched_data.rs` に分けてある。

use cardsim_data::CardCatalog;
use cardsim_raw::{ConvertError, convert};

/// 取得の形のJSONを変換して目録にする。目録の検査のエラーは変換のエラーに寄せる。
pub(crate) fn catalog_from(json: &[u8]) -> Result<CardCatalog, ConvertError> {
    let (imported, _) = convert(json)?;
    match CardCatalog::from_import(imported) {
        Ok(catalog) => Ok(catalog),
        Err(cardsim_data::CatalogError::Invalid(msg)) => Err(ConvertError::Invalid(msg)),
    }
}
