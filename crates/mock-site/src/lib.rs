//! 公式サイトのモック。
//! `data/fetched/` から、取得ツールが使うエンドポイントに公式と同じ形の応答を返す localhost のサーバー。
//!
//! 取得を、公式のサイトへ何度もアクセスせずに作り、失敗に強いことをテストで確かめるために置く。
//! 応答は毎回 `data/fetched/`（`--version` を渡したときは `data/fetched/history/`）から作るので、応答そのものはコミットしない。
//!
//! 要求の `Lang: en` には英語のディレクトリ（`cards_en.json`・`details_en/`・`glossary_en.json`・`keywords_en.json`）で答える。
//! 英語のディレクトリが無ければ、`Lang` に関わらず日本語で答える（取得の言語の確かめが止まることを試せる）。
//! これはモックの決めで、公式の振る舞いではない。
//!
//! 失敗の再現（`--fault` か `/__mock/fault`）：
//! `slow`（遅い）、`error`（HTTP 500など）、`busy`（HTTP 429と `Retry-After`）、`truncate`（Content-Length より短く送って切る）、`rename`（欄の名前の変化）。
//! `path` / `query` で当たる取得を絞り、`times` で次のN回だけにできる（[`FaultRule`]）。
//! アクセスの数は `GET /__mock/stats`（エンドポイントごとの回数と、時刻つきの記録）。
//!
//! ```no_run
//! use cardsim_mock_site::{MockSite, Options};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let mut site = MockSite::start(Options {
//!     data_dir: "data".into(),
//!     port: 0,
//!     ..Options::default()
//! })?;
//! println!("{}", site.url()); // http://127.0.0.1:<空いたポート>
//! site.stop();
//! # Ok(())
//! # }
//! ```

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the mock server prints the requests it serves"
)]

mod data;
mod fault;
mod http;
mod server;
mod sides;
mod stats;

pub use fault::{Fault, FaultRule};
pub use sides::Side;

use std::fmt;
use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::Value;

use crate::server::AppState;

/// データの読み込み元とモックの動作設定。既定値はCLIと共通。
#[derive(Clone, Debug)]
pub struct Options {
    /// データのディレクトリ（`data`）。`fetched/` の親。版Aで、最初に返す。
    pub data_dir: PathBuf,
    /// 2つ目のデータのディレクトリ（版B）。`/__mock/switch` が返す。
    pub data_dir_b: Option<PathBuf>,
    /// 0なら OS が空きポートを選ぶ（URL は [`MockSite::url`]）。
    pub port: u16,
    /// `data/fetched/history/` のファイルの取得時刻の接頭辞、または `current`。`None` は `current`。
    pub version: Option<String>,
    /// 最初からサイトへの要求すべてに働く失敗（`/__mock/fault` で後から切り替える。フィルターも含む）。
    pub fault: Option<Fault>,
    /// 要求ごとに表示する。
    pub verbose: bool,
    /// `/__mock/stats` が保持する要求ログの件数（数は常に完全）。
    pub log_limit: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            data_dir: PathBuf::from("data"),
            data_dir_b: None,
            port: 8787,
            version: None,
            fault: None,
            verbose: false,
            log_limit: 5000,
        }
    }
}

/// モックを開始できなかった理由。
#[derive(Debug)]
pub enum StartError {
    Io(io::Error),
    Data(String),
}

impl fmt::Display for StartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::Io(err) => write!(formatter, "cannot start the mock: {err}"),
            StartError::Data(message) => write!(formatter, "cannot read the data: {message}"),
        }
    }
}

impl std::error::Error for StartError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StartError::Io(err) => Some(err),
            StartError::Data(_) => None,
        }
    }
}

impl From<io::Error> for StartError {
    fn from(err: io::Error) -> Self {
        StartError::Io(err)
    }
}

/// 動いているモックのサーバー。drop で止まる（[`MockSite::stop`] でも止められる）。
pub struct MockSite {
    url: String,
    addr: SocketAddr,
    state: Arc<AppState>,
    shutdown: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

impl MockSite {
    pub fn start(options: Options) -> Result<MockSite, StartError> {
        let data = data::MockData::load(&options.data_dir, options.version.as_deref())
            .map_err(StartError::Data)?;
        let data_b = match &options.data_dir_b {
            Some(dir) => Some(
                data::MockData::load(dir, None)
                    .map_err(StartError::Data)
                    .map(Arc::new)?,
            ),
            None => None,
        };
        let sides = sides::Sides::new(Arc::new(data), data_b);
        let state = Arc::new(AppState {
            sides: Mutex::new(sides),
            fault: Mutex::new(options.fault.map(FaultRule::everywhere)),
            stats: Mutex::new(stats::Stats::new(options.log_limit)),
            verbose: options.verbose,
        });
        let listener = TcpListener::bind(("127.0.0.1", options.port))?;
        let addr = listener.local_addr()?;
        let shutdown = Arc::new(AtomicBool::new(false));
        let accept = {
            let state = Arc::clone(&state);
            let shutdown = Arc::clone(&shutdown);
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if shutdown.load(Ordering::SeqCst) {
                        break;
                    }
                    if let Ok(stream) = stream {
                        let state = Arc::clone(&state);
                        thread::spawn(move || server::handle(stream, state));
                    }
                }
            })
        };
        Ok(MockSite {
            url: format!("http://{addr}"),
            addr,
            state,
            shutdown,
            accept: Some(accept),
        })
    }

    /// `http://127.0.0.1:<port>`（`port` が0なら OS が選んだポート）。
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// 返している側の版の取得時刻（`current`、または `--version` が指したもの）。
    pub fn version(&self) -> String {
        self.state
            .sides
            .lock()
            .map(|sides| sides.current().version.clone())
            .unwrap_or_else(|_| "current".to_string())
    }

    /// B を読み込んだか（`--data-b`）。
    pub fn has_b(&self) -> bool {
        self.state
            .sides
            .lock()
            .map(|sides| {
                sides.to_json()["available"]
                    .as_array()
                    .is_some_and(|list| list.len() > 1)
            })
            .unwrap_or(false)
    }

    /// `/__mock/stats` が報告する `sides` のオブジェクト（有効な版と切り替えの記録）。
    pub fn sides(&self) -> Value {
        self.state
            .sides
            .lock()
            .map(|sides| sides.to_json())
            .unwrap_or(Value::Null)
    }

    /// `/__mock/stats` が `data` の下に報告する数（カード、詳細、画像など）。
    pub fn summary(&self) -> Value {
        self.state
            .sides
            .lock()
            .map(|sides| sides.current().summary())
            .unwrap_or(Value::Null)
    }

    /// `GET /__mock/stats` と同じ応答を HTTP の往復無しで返す。
    pub fn stats(&self) -> Value {
        server::stats_json(&self.state)
    }

    pub fn reset_stats(&self) {
        if let Ok(mut stats) = self.state.stats.lock() {
            stats.reset();
        }
        if let Ok(mut sides) = self.state.sides.lock() {
            sides.clear_pending();
        }
    }

    pub fn fault(&self) -> Option<Fault> {
        self.rule().map(|rule| rule.fault)
    }

    pub fn set_fault(&self, fault: Option<Fault>) {
        self.set_rule(fault.map(FaultRule::everywhere));
    }

    /// 有効な規則。フィルターと残りの回数も含む。
    pub fn rule(&self) -> Option<FaultRule> {
        self.state.fault.lock().ok().and_then(|guard| guard.clone())
    }

    pub fn set_rule(&self, rule: Option<FaultRule>) {
        if let Ok(mut guard) = self.state.fault.lock() {
            *guard = rule;
        }
    }

    /// 版の切り替えを設定する。
    /// `GET /__mock/switch?to=…[&at=N][&path=…][&query=…]` と同じ。
    /// `at` が無ければ次のサイトへの要求が `side` になり、`at=n` なら一致するn件目から。
    pub fn switch(
        &self,
        side: Side,
        at: Option<u64>,
        path: Option<&str>,
        query: Option<&str>,
    ) -> Result<(), String> {
        let mut sides = self
            .state
            .sides
            .lock()
            .map_err(|_| "failed to lock the version".to_string())?;
        sides.switch(
            side,
            at,
            path.map(str::to_string),
            query.map(str::to_string),
        )
    }

    /// 受け付けを止め、受け付けのスレッドを待つ。書き込み中の要求は終わらせる。
    pub fn stop(&mut self) {
        if self.accept.is_none() {
            return;
        }
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
        if let Some(handle) = self.accept.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for MockSite {
    fn drop(&mut self) {
        self.stop();
    }
}
