//! 最小の HTTP/1.1サーバー。接続ごとに要求1件、常に `Connection: close`。
//!
//! HTTPのクレートを使わず手で書く。
//! モックは `Content-Length` より短い本文を書ける必要があり（接続が切れる失敗）、小さなHTTPのライブラリの多くはそれを許さない。

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::Duration;

/// ヘッダーだけ。これより大きいものはこのモックが扱う要求ではない。
const MAX_HEADER_BYTES: usize = 16 * 1024;

pub(crate) struct Request {
    pub method: String,
    /// 要求の対象。解析しない（`/path?key=value`）。
    pub target: String,
    pub headers: Vec<(String, String)>,
}

impl Request {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

pub(crate) struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
    /// ヘッダーが全体を約束していても、`body` のこのバイト数だけ送る。
    pub truncate_to: Option<usize>,
    /// `Retry-After` に付ける秒数。
    pub retry_after: Option<u64>,
}

/// HTTPのリクエスト行とヘッダーを読み取る。`Ok(None)` なら応答せず接続を閉じる。
pub(crate) fn read_request(stream: &mut TcpStream) -> io::Result<Option<Request>> {
    stream.set_read_timeout(Some(Duration::from_secs(15)))?;
    let mut buf: Vec<u8> = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    loop {
        if let Some(end) = find_headers_end(&buf) {
            return parse_head(&buf[..end]).map(Some);
        }
        if buf.len() > MAX_HEADER_BYTES {
            return Ok(None);
        }
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

fn find_headers_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|window| window == b"\r\n\r\n")
}

fn parse_head(head: &[u8]) -> io::Result<Request> {
    let text = std::str::from_utf8(head)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "request is not UTF-8"))?;
    let mut lines = text.split("\r\n");
    let line = lines
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "empty request"))?;
    let mut parts = line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no method"))?;
    let target = parts
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no target"))?;
    let mut headers = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_string(), value.trim().to_string()));
        }
    }
    Ok(Request {
        method: method.to_string(),
        target: target.to_string(),
        headers,
    })
}

/// 応答を書き、送った本文のバイト数を返す。
pub(crate) fn write_response(stream: &mut TcpStream, response: &Response) -> io::Result<usize> {
    stream.set_write_timeout(Some(Duration::from_secs(60)))?;
    let retry_after = response.retry_after.map_or(String::new(), |seconds| {
        format!("Retry-After: {seconds}\r\n")
    });
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{retry_after}Connection: close\r\nCache-Control: no-store\r\n\r\n",
        response.status,
        reason(response.status),
        response.content_type,
        response.body.len()
    );
    stream.write_all(head.as_bytes())?;
    let allowed = response
        .truncate_to
        .map_or(response.body.len(), |limit| limit.min(response.body.len()));
    stream.write_all(&response.body[..allowed])?;
    stream.flush()?;
    if allowed < response.body.len() {
        // 送るより多くを約束する。クライアントには本文が途中で止まって見える。
        let _ = stream.shutdown(Shutdown::Write);
    }
    Ok(allowed)
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Error",
    }
}
