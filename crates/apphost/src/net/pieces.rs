//! A large file the embedder fetches for itself (a package, the system):
//! piece by piece, each a request of its own, so that a slow line has time
//! for it, what came is told as it comes, and one that was stopped, or
//! failed, is gone on with from where it was.

use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use ureq::http::StatusCode;

use super::{Network, counted, is_local, origin_of};

/// How much one request asks for: within its time on a slow line.
const PIECE: u64 = 1 << 20;
/// How many times a piece is asked for before it is said that it does not
/// come, and how long after one that did not.
const TRIES: u32 = 3;
const PAUSE: Duration = Duration::from_secs(1);

impl Network {
    /// The file of `size` bytes `url` serves, fetched into `body`, after
    /// what of it is there already. `went` is told how much there is before
    /// each piece, and says whether to go on. Whether all of it came. As
    /// `get`, it checks no origin, and blocks.
    ///
    /// # Errors
    ///
    /// When there is no network, the server cannot be reached, or it
    /// answers with none of the file; what came is in `body`.
    pub fn fetch_on(
        &self,
        url: &str,
        size: u64,
        body: &mut Vec<u8>,
        went: &mut dyn FnMut(u64) -> bool,
    ) -> Result<bool, String> {
        while (body.len() as u64) < size {
            if !went(body.len() as u64) {
                return Ok(false);
            }
            let mut tried = 1;
            while let Err(why) = self.piece(url, size, body) {
                if tried == TRIES {
                    return Err(why);
                }
                tried += 1;
                thread::sleep(PAUSE);
            }
        }
        Ok(went(body.len() as u64))
    }

    /// The next piece of it at the end of `body`; all of it in its place
    /// from a server that knows of no pieces.
    fn piece(&self, url: &str, size: u64, body: &mut Vec<u8>) -> Result<(), String> {
        let origin = origin_of(url)?;
        if is_local(&origin) && !self.allow_local {
            return Err(format!("{origin} is this phone or its local network"));
        }
        let from = body.len() as u64;
        let last = (from + PIECE).min(size) - 1;
        let agent = self.agent()?;
        let (came, carried) = counted(|| {
            let asked = agent.get(url).header("range", format!("bytes={from}-{last}"));
            let mut response = asked.call().map_err(|error| error.to_string())?;
            let (status, limit) = match response.status() {
                StatusCode::PARTIAL_CONTENT => (StatusCode::PARTIAL_CONTENT, last + 1 - from),
                StatusCode::OK => (StatusCode::OK, size),
                other => return Err(format!("{url} answered {other}")),
            };
            let came = response.body_mut().with_config().limit(limit).read_to_vec();
            came.map(|came| (status, came)).map_err(|error| format!("reading {url}: {error}"))
        });
        self.carried.fetch_add(carried, Ordering::AcqRel);
        let (status, came) = came?;
        if came.is_empty() {
            return Err(format!("{url} ended before all of it came"));
        }
        if status == StatusCode::OK {
            body.clear();
        }
        body.extend_from_slice(&came);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;

    use super::*;

    /// A server on this machine of `file`, for so many requests, in pieces
    /// or whole: its address.
    fn serving(file: Vec<u8>, requests: usize, pieces: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/file", listener.local_addr().unwrap());
        thread::spawn(move || {
            for stream in listener.incoming().take(requests) {
                let mut stream = stream.unwrap();
                let (mut asked, mut buffer) = (Vec::new(), [0; 1024]);
                while !asked.ends_with(b"\r\n\r\n") {
                    let read = stream.read(&mut buffer).unwrap();
                    asked.extend_from_slice(&buffer[..read]);
                }
                let asked = String::from_utf8(asked).unwrap().to_lowercase();
                let range = asked.split_once("bytes=").unwrap().1.lines().next().unwrap();
                let (from, last) = range.split_once('-').unwrap();
                let (from, last) = (from.parse().unwrap(), last.parse::<usize>().unwrap());
                let (status, body) = if pieces {
                    ("206 Partial Content", &file[from..=last])
                } else {
                    ("200 OK", &file[..])
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
            }
        });
        address
    }

    fn file() -> Vec<u8> {
        (0..PIECE * 2 + 5).map(|at| (at % 251) as u8).collect()
    }

    #[test]
    fn a_file_comes_in_pieces_and_goes_on_from_where_it_was_stopped() {
        let network = Network::new(&[], true, Arc::new(|| {}));
        let (file, mut body) = (file(), Vec::new());
        let (url, size) = (serving(file.clone(), 3, true), file.len() as u64);
        let whole = network.fetch_on(&url, size, &mut body, &mut |got| got < PIECE);
        assert_eq!((whole, body.len() as u64), (Ok(false), PIECE), "stopped after the first");
        let mut told = Vec::new();
        let whole = network.fetch_on(&url, size, &mut body, &mut |got| {
            told.push(got);
            true
        });
        assert_eq!((whole, body == file), (Ok(true), true));
        assert_eq!(told, [PIECE, PIECE * 2, size]);
        assert!(network.take_carried() > size);
    }

    #[test]
    fn a_server_without_pieces_gives_all_of_it_at_once() {
        let network = Network::new(&[], true, Arc::new(|| {}));
        let (file, mut body) = (file(), b"what came before".to_vec());
        let url = serving(file.clone(), 1, false);
        let whole = network.fetch_on(&url, file.len() as u64, &mut body, &mut |_| true);
        assert_eq!((whole, body == file), (Ok(true), true));
        let refused = Network::new(&[], false, Arc::new(|| {})).fetch_on(
            &url,
            9,
            &mut Vec::new(),
            &mut |_| true,
        );
        assert!(refused.is_err(), "the local network is not reached unless it may be");
    }
}
