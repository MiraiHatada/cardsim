//! 1枚を読む trait と、読むための成果物。
//!
//! `serve` はこの trait だけを使う。
//! [`crate::reader`] がカード・数字・目印の見本と盤面の重みから読み手を組み立てる。テストでは合成した認識結果を返す実装を渡せる。

use cardsim_nerve::{Artifact, Reading};

use super::source::Frame;

/// 1枚を読む trait。
pub trait Reader {
    /// 読むための成果物のうち、無いもの。無ければ空。
    fn missing_artifacts(&self) -> Vec<Artifact>;

    /// 1枚を読む。読めなかったら理由を返し、`serve` はエラーの行にして読みを続ける。
    fn read(&mut self, frame: &Frame) -> Result<Reading, String>;
}

/// 読むための成果物が1つも無い読み手。読み手の組み立てに失敗したときに使う。
pub struct UnavailableReader {
    pub message: String,
}

impl Reader for UnavailableReader {
    fn missing_artifacts(&self) -> Vec<Artifact> {
        Vec::new()
    }

    fn read(&mut self, _frame: &Frame) -> Result<Reading, String> {
        Err(self.message.clone())
    }
}
