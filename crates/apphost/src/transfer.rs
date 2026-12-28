//! An app's files on their way to its servers and from them (`transfer`):
//! where they are on the phone, by the paths `files` has them at.

use std::fs::File;
use std::path::Path;

use crate::bindings::bek::host::host_api::{HttpRequest, HttpResponse};
use crate::bindings::bek::phone::transfer::Host;
use crate::net::{Cargo, Request, Response};
use crate::private::own_path;
use crate::state::AppState;

impl Host for AppState {
    fn start(
        &mut self,
        request: HttpRequest,
        from: Option<String>,
        into: Option<String>,
    ) -> wasmtime::Result<Result<u32, String>> {
        let HttpRequest { method, url, headers, body } = request;
        let request = Request { method, url, headers, body };
        let cargo = self.cargo(from.as_deref(), into.as_deref());
        let begun = cargo.and_then(|cargo| self.transfers.start(&self.fetches, request, cargo));
        if let (Ok(id), Some(path)) = (&begun, into) {
            self.shared.coming.push((*id, path));
        }
        Ok(begun)
    }

    fn progress(&mut self, id: u32) -> wasmtime::Result<Option<(u64, u64)>> {
        Ok(self.transfers.progress(id))
    }

    fn answer(&mut self, id: u32) -> wasmtime::Result<Option<Result<HttpResponse, String>>> {
        let answer = self.transfers.answer(id);
        if answer.is_some() {
            self.shared.came(id);
        }
        Ok(answer.map(|answer| {
            answer.map(|Response { status, headers, body }| HttpResponse { status, headers, body })
        }))
    }

    fn stop(&mut self, id: u32) -> wasmtime::Result<()> {
        self.transfers.stop(id);
        self.shared.came(id);
        Ok(())
    }
}

impl AppState {
    /// The files at `from` and `into`, for a transfer.
    fn cargo(&mut self, from: Option<&str>, into: Option<&str>) -> Result<Cargo, String> {
        let from = from.map(|path| {
            let file = self.shared_at(path).filter(|file| file.is_file());
            let opened = file.and_then(|file| File::open(file).ok());
            opened.ok_or_else(|| format!("there is no file {path}"))
        });
        let into = into.map(|path| {
            let place = self.place_for(path, 0).filter(|place| !place.is_dir());
            let there = place.filter(|place| place.parent().is_some_and(Path::is_dir));
            let own = own_path(path).is_some();
            let most = if own { self.shared.private.room() } else { u64::MAX };
            there.map(|place| (place, most)).ok_or_else(|| format!("no file may be at {path}"))
        });
        Ok(Cargo { from: from.transpose()?, into: into.transpose()? })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use super::*;
    use crate::calls::tests::state;
    use crate::net::{Fetches, Network};
    use crate::private::Private;

    /// Large enough for `fetch` to refuse it.
    const LARGE: usize = (9 << 20) + 5;

    fn file() -> Vec<u8> {
        (0..LARGE).map(|at| (at % 251) as u8).collect()
    }

    /// A folder of a test's own.
    fn folder() -> PathBuf {
        static NTH: AtomicU32 = AtomicU32::new(0);
        let nth = NTH.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("bek-transfer-{}-{nth}", std::process::id()))
    }

    /// An app that may reach `origin`, its store in `data`, with a file of
    /// its own to send.
    fn app(origin: &str, data: &Path) -> AppState {
        let mut app = state(&["storage"]);
        let network = Network::new(&[], true, Arc::new(|| {}));
        app.fetches = Fetches::new(network, &[origin.to_owned()]);
        app.shared.private = Private::new(data);
        fs::create_dir_all(data.join("files/media")).unwrap();
        fs::write(data.join("files/media/out"), file()).unwrap();
        app
    }

    /// A server on this machine that takes one request and answers it with
    /// `answer` and what it was sent: its origin, and the request's head.
    fn echo(answer: &'static str) -> (String, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (mut asked, mut byte) = (Vec::new(), [0]);
            while !asked.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                asked.push(byte[0]);
            }
            let asked = String::from_utf8(asked).unwrap().to_lowercase();
            let length = asked.split_once("content-length: ").unwrap().1.lines().next().unwrap();
            let mut body = vec![0; length.parse().unwrap()];
            stream.read_exact(&mut body).unwrap();
            let length = body.len();
            let head = format!("HTTP/1.1 {answer}\r\ncontent-length: {length}\r\n\r\n");
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body).unwrap();
            asked
        });
        (origin, server)
    }

    fn put(origin: &str, body: Vec<u8>) -> HttpRequest {
        let headers = vec![("Content-Length".to_owned(), "7".to_owned())];
        HttpRequest { method: "PUT".to_owned(), url: format!("{origin}/a"), headers, body }
    }

    fn answered(app: &mut AppState, id: u32) -> Result<HttpResponse, String> {
        loop {
            if let Some(answer) = app.answer(id).unwrap() {
                return answer;
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn started(app: &mut AppState, request: HttpRequest) -> Result<u32, String> {
        let [from, into] = ["~/media/out", "~/media/in"].map(|path| Some(path.to_owned()));
        app.start(request, from, into).unwrap()
    }

    #[test]
    fn a_large_file_goes_and_another_comes_into_its_place() {
        let (data, (origin, server)) = (folder(), echo("200 OK"));
        let mut app = app(&origin, &data);
        let id = started(&mut app, put(&origin, Vec::new())).unwrap();
        assert!(app.progress(id).unwrap().is_some_and(|(done, all)| done <= all));
        let answer = answered(&mut app, id).unwrap();
        assert_eq!((answer.status, answer.body.len()), (200, 0));
        let asked = server.join().unwrap();
        assert!(asked.contains(&format!("content-length: {LARGE}\r\n")), "{asked}");
        assert_eq!(asked.matches("content-length").count(), 1);
        assert_eq!(fs::read(data.join("files/media/in")).unwrap(), file());
        assert_eq!(fs::read_dir(data.join("files/media")).unwrap().count(), 2, "no part is left");
        assert!(app.transfers.moved() || app.fetches.arrived());
        assert_eq!(app.progress(id).unwrap(), None, "it is over");
        assert!(app.answer(id).unwrap().unwrap().is_err(), "and answered once");
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_refusal_is_read_and_not_kept_as_the_file() {
        let (data, (origin, server)) = (folder(), echo("403 Forbidden"));
        let mut app = app(&origin, &data);
        fs::write(data.join("files/media/out"), b"why not").unwrap();
        let id = started(&mut app, put(&origin, Vec::new())).unwrap();
        let answer = answered(&mut app, id).unwrap();
        assert_eq!((answer.status, &answer.body[..]), (403, &b"why not"[..]));
        assert!(!data.join("files/media/in").exists());
        server.join().unwrap();
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn one_goes_only_where_the_app_may_with_a_file_that_is_there() {
        let data = folder();
        let mut app = app("http://127.0.0.1:9", &data);
        assert!(started(&mut app, put("https://example.com", Vec::new())).is_err());
        let none = Some("~/media/none".to_owned());
        assert!(app.start(put("http://127.0.0.1:9", Vec::new()), none, None).unwrap().is_err());
        for outside in ["Pictures/a.jpg", "~/", "~/none/a", "~/../account", "~/media"] {
            let into = Some(outside.to_owned());
            let begun = app.start(put("http://127.0.0.1:9", Vec::new()), None, into).unwrap();
            assert!(begun.is_err(), "{outside}");
        }
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn one_stopped_has_no_answer_and_leaves_no_file() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let data = folder();
        let mut app = app(&origin, &data);
        let id = started(&mut app, put(&origin, Vec::new())).unwrap();
        let (mut stream, _) = listener.accept().unwrap();
        stream.read_exact(&mut [0; 8]).unwrap();
        app.stop(id).unwrap();
        assert!(!app.transfers.any());
        assert_eq!(app.progress(id).unwrap(), None);
        assert!(!data.join("files/media/in").exists());
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_tests_answer_is_kept_as_the_file() {
        let data = folder();
        let mut app = app("https://example.com", &data);
        let canned = Network::canned(vec![("https://example.com/a".to_owned(), b"one".to_vec())]);
        app.fetches = Fetches::new(canned, &["https://example.com".to_owned()]);
        let id = started(&mut app, put("https://example.com", Vec::new())).unwrap();
        assert_eq!(app.progress(id).unwrap(), Some((3, 3)));
        assert_eq!(answered(&mut app, id).unwrap().status, 200);
        assert_eq!(fs::read(data.join("files/media/in")).unwrap(), b"one");
        fs::remove_dir_all(data).unwrap();
    }
}
