//! Just enough HTTP/1.1 for a page and an API on this computer: a request
//! read whole, with its query and its body, and a response written whole,
//! after which the connection closes.

use std::io::{self, BufRead, Read, Write};

/// The most a request's line and headers may be.
const MAX_HEAD: usize = 16 << 10;
/// The most a request's body may be: typed text, never a file.
const MAX_BODY: usize = 64 << 10;

/// A request's method, as far as the API tells them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Other,
}

/// A request, read.
#[derive(Debug)]
pub struct Request {
    pub method: Method,
    /// Its path, without the query: `/api/tap`.
    pub path: String,
    /// The query's names and values, decoded.
    pub query: Vec<(String, String)>,
    /// Its headers, their names in lowercase.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    /// The value of a query's name, if it is there.
    #[must_use]
    pub fn query(&self, name: &str) -> Option<&str> {
        self.query.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }

    /// The value of a header, by its name in lowercase.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
}

/// A response, to write.
#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl Response {
    #[must_use]
    pub fn new(status: u16, content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self { status, content_type, body: body.into() }
    }

    /// A short answer in words, for an error.
    #[must_use]
    pub fn text(status: u16, words: &str) -> Self {
        Self::new(status, "text/plain; charset=utf-8", format!("{words}\n"))
    }
}

/// Reads a request.
///
/// # Errors
///
/// When the connection fails or ends early, or the request is not one
/// this server reads (too long, or not HTTP).
pub fn read(stream: &mut impl BufRead) -> io::Result<Request> {
    let head = read_head(stream)?;
    let mut lines = head.split("\r\n");
    let line = lines.next().unwrap_or_default();
    let mut words = line.split(' ');
    let (method, target) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    if !target.starts_with('/') {
        return Err(invalid("not an HTTP request"));
    }
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .map_or(Ok(0), |(_, value)| value.parse::<usize>())
        .map_err(|_| invalid("a content length that is not a number"))?;
    if length > MAX_BODY {
        return Err(invalid("a body too long"));
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body)?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    Ok(Request {
        method: method_of(method),
        path: decode(path),
        query: pairs(query),
        headers,
        body,
    })
}

/// Writes a response, and says the connection closes after it.
///
/// # Errors
///
/// When the connection fails.
pub fn write(stream: &mut impl Write, response: &Response) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        response.status,
        reason(response.status),
        response.content_type,
        response.body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}

/// The request's line and headers, up to the empty line after them.
fn read_head(stream: &mut impl BufRead) -> io::Result<String> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut line = Vec::new();
        let limit = (MAX_HEAD - head.len()) as u64;
        if stream.by_ref().take(limit).read_until(b'\n', &mut line)? == 0 {
            return Err(invalid("a request that ends early or is too long"));
        }
        head.extend(line);
    }
    head.truncate(head.len() - 4);
    String::from_utf8(head).map_err(|_| invalid("a request that is not UTF-8"))
}

fn method_of(word: &str) -> Method {
    match word {
        "GET" => Method::Get,
        "POST" => Method::Post,
        _ => Method::Other,
    }
}

/// A query's `name=value` pairs, each decoded.
fn pairs(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode(name), decode(value))
        })
        .collect()
}

/// `%XX` and `+` as the bytes they stand for; anything else as it is.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = text.get(at + 1..at + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], escaped) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                at += 1;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Service Unavailable",
    }
}

fn invalid(words: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_has_its_method_path_query_headers_and_body() {
        let raw = b"POST /api/type?x=1&text=a%20b+c HTTP/1.1\r\nHost: localhost\r\n\
                    Content-Length: 5\r\n\r\nhello";
        let request = read(&mut &raw[..]).unwrap();
        assert_eq!(request.method, Method::Post);
        assert_eq!(request.path, "/api/type");
        assert_eq!(request.query("text"), Some("a b c"));
        assert_eq!(request.query("x"), Some("1"));
        assert_eq!(request.header("host"), Some("localhost"));
        assert_eq!(request.body, b"hello");
    }

    #[test]
    fn a_request_that_ends_early_or_is_too_long_is_refused() {
        assert!(read(&mut &b"GET / HTTP/1.1\r\n"[..]).is_err());
        let long = format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(MAX_HEAD));
        assert!(read(&mut long.as_bytes()).is_err());
        let big = format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1);
        assert!(read(&mut big.as_bytes()).is_err());
    }

    #[test]
    fn a_response_says_its_length_and_closes() {
        let mut out = Vec::new();
        write(&mut out, &Response::text(404, "no such page")).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("HTTP/1.1 404 Not Found\r\n"));
        assert!(text.contains("Content-Length: 13\r\n"));
        assert!(text.contains("Connection: close\r\n"));
        assert!(text.ends_with("\r\n\r\nno such page\n"));
    }

    #[test]
    fn a_broken_escape_is_kept_as_it_is() {
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%zz"), "%zz");
        assert_eq!(decode("%D1%8F"), "я");
    }
}
