//! A call between two devices, by hand: what they tell each other before
//! goes over a TCP connection, a line each, and a hum of its own stands for
//! what either says; nothing is recorded, nor played. On one device
//! `meet wait 7400`, on the other `meet call 192.0.2.1:7400`; each says once
//! a second how the line is, and how loud it hears the other.

use std::error::Error;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use bek_rtc::{ClientConfig, Event, FRAME, Line, Net, RATE, Servers, State};

/// How long they talk.
const TALKS: Duration = Duration::from_secs(20);
/// The hum of who waits, and of who calls, in Hz.
const HUMS: [u32; 2] = [330, 210];

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["wait", port] => {
            let listener = TcpListener::bind(("0.0.0.0", port.parse()?))?;
            talk(listener.accept()?.0, None)
        }
        ["call", address] => {
            let line = Line::offer(&Servers::default(), net())?;
            talk(TcpStream::connect(address)?, Some(line))
        }
        _ => Err("meet wait PORT, or meet call ADDRESS:PORT".into()),
    }
}

/// The network, for a call with no server.
fn net() -> Net {
    let tls = ClientConfig::builder().with_root_certificates(rustls::RootCertStore::empty());
    Net { tls: Arc::new(tls.with_no_client_auth()), carried: Arc::default(), told: Arc::new(|| {}) }
}

/// What the other end writes, line by line, its description's breaks as
/// they were.
fn told(stream: &TcpStream) -> std::io::Result<Receiver<String>> {
    let (sender, told) = mpsc::channel();
    let lines = BufReader::new(stream.try_clone()?).lines();
    thread::spawn(move || {
        for line in lines.map_while(Result::ok) {
            if sender.send(line.replace("\\n", "\r\n")).is_err() {
                return;
            }
        }
    });
    Ok(told)
}

/// The call: `line`, or the one that takes the other's offer.
fn talk(mut stream: TcpStream, line: Option<Line>) -> Result<(), Box<dyn Error>> {
    let told = told(&stream)?;
    let hum = HUMS[usize::from(line.is_some())];
    let offered = line.is_some();
    let line = match line {
        Some(line) => line,
        None => Line::answer(&told.recv()?, &Servers::default(), net())?,
    };
    let (began, mut said, mut loudest) = (Instant::now(), 0, 0);
    while began.elapsed() < TALKS {
        while let Some(event) = line.heard() {
            match event {
                Event::Described(sdp) => {
                    writeln!(stream, "{}", sdp.replace("\r\n", "\\n"))?;
                }
                Event::Candidate(way) => {
                    println!("a way: {way}");
                    writeln!(stream, "{way}")?;
                }
                Event::State(state) => println!("{:?}: {state:?}", began.elapsed()),
            }
        }
        for line_of in told.try_iter() {
            if line_of.starts_with("candidate:") {
                line.candidate(&line_of);
            } else if offered {
                line.answered(&line_of)?;
            }
        }
        if matches!(line.state(), State::Failed | State::Closed) {
            break;
        }
        loudest = loudest.max(speak(&line, hum, said));
        said += 1;
        if said % 50 == 0 {
            println!("{:?} {:?}, heard {loudest}", line.state(), line.quality());
            loudest = 0;
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

/// The `nth` 20 ms said, and as many heard: how loud they were at most.
fn speak(line: &Line, hum: u32, nth: usize) -> u16 {
    let at = |sample: usize| (nth * FRAME + sample) as f32 / RATE as f32;
    let wave = |sample| ((at(sample) * hum as f32 * std::f32::consts::TAU).sin() * 6000.0) as i16;
    let mut frame: [i16; FRAME] = std::array::from_fn(wave);
    line.voice().hear(&frame);
    line.voice().play(&mut frame);
    frame.iter().map(|sample| sample.unsigned_abs()).max().unwrap_or_default()
}
