//! Connections to a server on this machine, plain, as a test's network
//! allows.

use std::net::TcpListener;
use std::thread::JoinHandle;
use std::time::Instant;

use super::*;
use crate::net::Network;

/// A server that takes one connection, and what it does with it.
fn server(serve: impl FnOnce(WebSocket<TcpStream>) + Send + 'static) -> (String, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let served = std::thread::spawn(move || {
        let (tcp, _) = listener.accept().unwrap();
        serve(tungstenite::accept(tcp).unwrap());
    });
    (format!("127.0.0.1:{}", address.port()), served)
}

fn fetches(host: &str, allow_local: bool) -> Fetches {
    let network = Network::new(&[], allow_local, Arc::new(|| {}));
    Fetches::new(network, &[format!("http://{host}"), "https://example.com".to_owned()])
}

/// The next thing that comes of connection `id`, waited for.
fn wait(sockets: &mut Sockets, id: u32) -> SocketEvent {
    let began = Instant::now();
    loop {
        if let Some(event) = sockets.next(id) {
            return event;
        }
        assert!(began.elapsed() < Duration::from_secs(5), "nothing came");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn messages_go_both_ways_in_their_order_and_the_app_is_told() {
    let (host, served) = server(|mut socket| {
        for _ in 0..2 {
            let message = socket.read().unwrap();
            socket.send(message).unwrap();
        }
        socket.close(None).unwrap();
        while socket.read().is_ok() {}
    });
    let fetches = fetches(&host, true);
    let mut sockets = Sockets::default();
    let id = sockets.open(&fetches, &format!("ws://{host}/hub"), Vec::new()).unwrap();
    sockets.send(id, Message::binary(vec![7; 300_000])).unwrap();
    sockets.send(id, Message::text("salom")).unwrap();
    assert_eq!(wait(&mut sockets, id), SocketEvent::Opened);
    assert_eq!(wait(&mut sockets, id), SocketEvent::Binary(vec![7; 300_000]));
    assert!(fetches.take_arrived(), "the embedder runs the app");
    assert_eq!(wait(&mut sockets, id), SocketEvent::Text("salom".to_owned()));
    assert_eq!(wait(&mut sockets, id), SocketEvent::Closed(String::new()));
    assert!(!sockets.any(), "its number is forgotten");
    assert!(fetches.take_carried() > 600_000, "both ways are counted");
    served.join().unwrap();
}

#[test]
fn a_connection_let_go_ends_at_the_server() {
    let (host, served) = server(|mut socket| {
        let end = loop {
            match socket.read() {
                Ok(Message::Close(_)) | Err(_) => break true,
                Ok(_) => {}
            }
        };
        assert!(end);
    });
    let fetches = fetches(&host, true);
    let mut sockets = Sockets::default();
    let id = sockets.open(&fetches, &format!("ws://{host}/"), Vec::new()).unwrap();
    assert_eq!(wait(&mut sockets, id), SocketEvent::Opened);
    assert!(sockets.any() && !sockets.opening());
    sockets.close(id);
    served.join().unwrap();
    assert!(sockets.send(id, Message::text("x")).is_err());
}

#[test]
fn what_the_app_does_not_take_is_not_read_past_a_limit_and_none_is_lost() {
    const EACH: usize = 1 << 20;
    const COUNT: usize = 24;
    let (host, served) = server(|mut socket| {
        for nth in 0..COUNT {
            socket.send(Message::binary(vec![nth as u8; EACH])).unwrap();
        }
        while socket.read().is_ok() {}
    });
    let fetches = fetches(&host, true);
    let mut sockets = Sockets::default();
    let id = sockets.open(&fetches, &format!("ws://{host}/"), Vec::new()).unwrap();
    assert_eq!(wait(&mut sockets, id), SocketEvent::Opened);
    std::thread::sleep(Duration::from_millis(300));
    let waiting = sockets.open[&id].waiting.lock().unwrap().bytes;
    assert!(waiting <= MAX_WAITING + EACH, "{waiting} bytes wait");
    for nth in 0..COUNT {
        assert_eq!(wait(&mut sockets, id), SocketEvent::Binary(vec![nth as u8; EACH]));
    }
    sockets.close(id);
    served.join().unwrap();
}

#[test]
fn only_a_listed_origin_is_reached_and_plainly_only_the_local_network() {
    let mut sockets = Sockets::default();
    let mut refused = |fetches: &Fetches, url: &str| {
        sockets.open(fetches, url, Vec::new()).expect_err("it may not be opened")
    };
    let local = fetches("127.0.0.1:9", true);
    assert!(refused(&local, "wss://other.example/").contains("manifest"));
    assert!(refused(&local, "ws://example.com/").contains("not https"));
    assert!(refused(&local, "https://example.com/").contains("not a wss address"));
    assert!(refused(&fetches("127.0.0.1:9", false), "ws://127.0.0.1:9/").contains("local"));
}

#[test]
fn a_connection_is_being_opened_until_its_server_answers() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("127.0.0.1:{}", listener.local_addr().unwrap().port());
    let mut sockets = Sockets::default();
    assert!(!sockets.opening());
    let id = sockets.open(&fetches(&host, true), &format!("ws://{host}/"), Vec::new()).unwrap();
    let (tcp, _) = listener.accept().unwrap();
    assert!(sockets.any() && sockets.opening(), "taken, and not answered");
    drop(tcp);
    assert!(matches!(wait(&mut sockets, id), SocketEvent::Closed(_)));
    assert!(!sockets.any() && !sockets.opening());
}

#[test]
fn a_server_that_refuses_says_what_it_answered() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("127.0.0.1:{}", listener.local_addr().unwrap().port());
    let served = std::thread::spawn(move || {
        let (mut tcp, _) = listener.accept().unwrap();
        let mut asked = [0; 4096];
        let read = tcp.read(&mut asked).unwrap();
        tcp.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n").unwrap();
        String::from_utf8_lossy(&asked[..read]).into_owned()
    });
    let mut sockets = Sockets::default();
    let headers = vec![("Authorization".to_owned(), "Bearer x".to_owned())];
    let id = sockets.open(&fetches(&host, true), &format!("ws://{host}/"), headers).unwrap();
    let end = wait(&mut sockets, id);
    assert_eq!(end, SocketEvent::Closed("the server answered 401".to_owned()));
    let asked = served.join().unwrap().to_ascii_lowercase();
    assert!(asked.contains("authorization: bearer x"), "{asked}");
}
