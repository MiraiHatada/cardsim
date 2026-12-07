//! 1枚を読む trait と、読むための成果物。
//!
//! `serve` はこの trait だけを使う。
//! 本物の読み手（WindowsのOCR・カードの目録・索引）は [`crate::reader`] が組み、テストは合成した読みを返す実装を渡せる。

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
