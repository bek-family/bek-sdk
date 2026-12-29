//! The preview's page and its API, on this computer only. What is shown is
//! read from the published version; what a person does is sent to the
//! session's thread, and answered with the state after it.
//!
//! A page of another site in the same browser could send a POST here; one
//! that names another origin is refused, and so is a request for another
//! host name, which a site could point at this computer.

use std::io::{BufReader, BufWriter};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use apphost::Offer;

use crate::http::{self, Method, Request, Response};
use crate::published::Shared;
use crate::session::Action;
use crate::settings::{self, Settings};

/// The longest a reader waits for a new version before it is answered
/// with the one there is.
const LONGEST_WAIT: Duration = Duration::from_secs(20);
/// The longest a person's action may wait for the session's thread.
const ACTION_WAIT: Duration = Duration::from_secs(30);

const JSON: &str = "application/json";
const PAGE: &str = include_str!("../ui/index.html");
const STYLE: &str = include_str!("../ui/preview.css");
const SCRIPT: &str = include_str!("../ui/preview.js");

/// An action, and where to say the version that shows it.
pub struct Order {
    pub action: Action,
    pub done: Sender<u64>,
}

/// What every connection needs.
#[derive(Clone)]
pub struct Server {
    pub shared: Arc<Shared>,
    pub orders: Sender<Order>,
    pub port: u16,
}

impl Server {
    /// Answers every connection to `listener`, each on a thread of its own.
    pub fn serve(self, listener: &TcpListener) {
        for stream in listener.incoming().flatten() {
            let server = self.clone();
            let _ = std::thread::Builder::new()
                .name("connection".to_owned())
                .spawn(move || server.answer(stream));
        }
    }

    fn answer(&self, stream: TcpStream) {
        let Ok(reading) = stream.try_clone() else {
            return;
        };
        let response = match http::read(&mut BufReader::new(reading)) {
            Ok(request) => self.respond(&request),
            Err(error) => Response::text(400, &error.to_string()),
        };
        let _ = http::write(&mut BufWriter::new(stream), &response);
    }

    fn respond(&self, request: &Request) -> Response {
        if !self.is_own_host(request) {
            return Response::text(403, "this server answers 127.0.0.1 and localhost only");
        }
        match request.method {
            Method::Get => self.get(request),
            Method::Post if self.is_own_origin(request) => self.post(request),
            Method::Post => Response::text(403, "a page of another site cannot act here"),
            Method::Other => Response::text(405, "GET and POST only"),
        }
    }

    fn get(&self, request: &Request) -> Response {
        let after = request.query("after").and_then(|after| after.parse().ok());
        match request.path.as_str() {
            "/" => Response::new(200, "text/html; charset=utf-8", PAGE),
            "/preview.css" => Response::new(200, "text/css; charset=utf-8", STYLE),
            "/preview.js" => Response::new(200, "text/javascript; charset=utf-8", SCRIPT),
            "/api/state" => {
                let published = match after {
                    Some(after) => self.shared.after(after, LONGEST_WAIT),
                    None => self.shared.now(),
                };
                Response::new(200, JSON, published.state.clone())
            }
            "/api/screen.png" => Response::new(200, "image/png", self.shared.now().png.clone()),
            "/api/tree" => Response::new(200, JSON, self.shared.now().nodes.clone()),
            "/api/tree.txt" => {
                Response::new(200, "text/plain; charset=utf-8", self.shared.now().outline.clone())
            }
            "/api/logs" => {
                let published = self.shared.now();
                let after = after.unwrap_or(0);
                let lines: Vec<_> =
                    published.logs.iter().filter(|line| line.number > after).collect();
                Response::new(200, JSON, serde_json::to_string(&lines).unwrap_or_default())
            }
            "/api/store" => Response::new(200, JSON, self.shared.now().stored.clone()),
            _ => Response::text(404, "no such page"),
        }
    }

    fn post(&self, request: &Request) -> Response {
        let current = || self.current_settings();
        match action(request, current) {
            Ok(action) => self.act(action),
            Err(words) => Response::text(400, &words),
        }
    }

    /// Sends an action to the session's thread and waits for it to be
    /// shown; answers with the state then.
    fn act(&self, action: Action) -> Response {
        let (done, shown) = mpsc::channel();
        if self.orders.send(Order { action, done }).is_err() {
            return Response::text(503, "the preview is ending");
        }
        match shown.recv_timeout(ACTION_WAIT) {
            Ok(_) => Response::new(200, JSON, self.shared.now().state.clone()),
            Err(_) => Response::text(503, "the app did not answer in time"),
        }
    }

    fn current_settings(&self) -> Settings {
        self.shared.now().settings.clone()
    }

    /// Whether the request names this computer: a site that points its own
    /// name here is refused.
    fn is_own_host(&self, request: &Request) -> bool {
        let Some(host) = request.header("host") else {
            return true;
        };
        [format!("127.0.0.1:{}", self.port), format!("localhost:{}", self.port)]
            .iter()
            .any(|own| own == host)
    }

    /// Whether a request comes from no page (a program) or from the
    /// preview's own.
    fn is_own_origin(&self, request: &Request) -> bool {
        request.header("origin").is_none_or(|origin| {
            let own = [
                format!("http://127.0.0.1:{}", self.port),
                format!("http://localhost:{}", self.port),
            ];
            own.iter().any(|own| own == origin)
        })
    }
}

/// The action a POST asks for.
fn action(request: &Request, current: impl FnOnce() -> Settings) -> Result<Action, String> {
    let number = |name: &str| -> Result<f32, String> {
        request
            .query(name)
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|value| value.is_finite())
            .ok_or_else(|| format!("{name} is a number"))
    };
    Ok(match request.path.as_str() {
        "/api/tap" => Action::Tap { x: number("x")?, y: number("y")? },
        "/api/hold" => Action::Hold { x: number("x")?, y: number("y")? },
        "/api/scroll" => Action::Scroll {
            x: number("x")?,
            y: number("y")?,
            dx: number("dx")?,
            dy: number("dy")?,
        },
        "/api/drag" => {
            Action::Drag { x: number("x")?, y: number("y")?, dx: number("dx")?, dy: number("dy")? }
        }
        "/api/press" => Action::Press { x: number("x")?, y: number("y")? },
        "/api/release" => Action::Release,
        "/api/pinch" => Action::Pinch {
            x: number("x")?,
            y: number("y")?,
            scale: number("scale")?,
            turn: if request.query("turn").is_some() { number("turn")? } else { 0.0 },
        },
        "/api/back" => Action::Back,
        "/api/type" => Action::Type(String::from_utf8_lossy(&request.body).into_owned()),
        "/api/key" => Action::Key(request.query("name").unwrap_or_default().parse()?),
        "/api/share" => {
            let words = String::from_utf8_lossy(&request.body).into_owned();
            let words = Some(words).filter(|words| !words.is_empty());
            Action::Shared(words.map(|words| Offer { words: Some(words), ..Offer::default() }))
        }
        "/api/reload" => Action::Reload,
        "/api/reset" => Action::Reset,
        "/api/settings" => Action::Set(changed_settings(request, current())?),
        _ => return Err(format!("no action {}", request.path)),
    })
}

/// `settings` with what the request's query changes in them: `size`,
/// `dark`, `locale`, `fixed_time`, `text_size`.
fn changed_settings(request: &Request, mut settings: Settings) -> Result<Settings, String> {
    let flag = |value: &str| match value {
        "1" | "true" => Ok(true),
        "0" | "false" => Ok(false),
        _ => Err(format!("{value} is not true or false")),
    };
    for (name, value) in &request.query {
        match name.as_str() {
            "size" => {
                (settings.width, settings.height) =
                    settings::size(value).ok_or("a size is like 402x800")?;
            }
            "dark" => settings.dark = flag(value)?,
            "fixed_time" => settings.fixed_time = flag(value)?,
            "locale" if settings::is_locale(value) => settings.locale.clone_from(value),
            "locale" => return Err(format!("{value} is not a language tag")),
            "text_size" => {
                settings.text_size =
                    settings::text_size(value).ok_or("a text size is 50 to 300")?;
            }
            _ => return Err(format!("no setting {name}")),
        }
    }
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(target: &str, body: &str) -> Request {
        let raw = format!("POST {target} HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        http::read(&mut raw.as_bytes()).unwrap()
    }

    #[test]
    fn a_post_names_its_action_and_its_numbers() {
        let tap = action(&post("/api/tap?x=10&y=20.5", ""), Settings::default);
        assert_eq!(tap, Ok(Action::Tap { x: 10.0, y: 20.5 }));
        let typed = action(&post("/api/type", "héllo"), Settings::default);
        assert_eq!(typed, Ok(Action::Type("héllo".to_owned())));
        let shared = action(&post("/api/share", "Look"), Settings::default);
        let look = Offer { words: Some("Look".to_owned()), ..Offer::default() };
        assert_eq!(shared, Ok(Action::Shared(Some(look))));
        let invented = action(&post("/api/share", ""), Settings::default);
        assert_eq!(invented, Ok(Action::Shared(None)));
        assert!(action(&post("/api/tap?x=10", ""), Settings::default).is_err());
        assert!(action(&post("/api/tap?x=NaN&y=1", ""), Settings::default).is_err());
    }

    #[test]
    fn settings_change_only_what_the_query_names() {
        let request = post("/api/settings?dark=1&size=360x740", "");
        let Ok(Action::Set(settings)) = action(&request, Settings::default) else {
            panic!("settings");
        };
        assert!(settings.dark);
        assert_eq!((settings.width, settings.height), (360, 740));
        assert_eq!(settings.locale, "en-US");
        assert!(action(&post("/api/settings?locale=x%20y", ""), Settings::default).is_err());
        assert!(action(&post("/api/settings?colour=red", ""), Settings::default).is_err());
    }

    #[test]
    fn another_sites_page_and_another_host_name_are_refused() {
        let (orders, _) = mpsc::channel();
        let server = Server { shared: Arc::default(), orders, port: 7300 };
        let request = |headers: &str| {
            let raw = format!("POST /api/back HTTP/1.1\r\n{headers}\r\n");
            http::read(&mut raw.as_bytes()).unwrap()
        };
        let foreign = request("Host: 127.0.0.1:7300\r\nOrigin: https://example.com\r\n");
        assert_eq!(server.respond(&foreign).status, 403);
        let rebound = request("Host: example.com:7300\r\n");
        assert_eq!(server.respond(&rebound).status, 403);
        assert!(server.is_own_origin(&request("Origin: http://localhost:7300\r\n")));
    }
}
