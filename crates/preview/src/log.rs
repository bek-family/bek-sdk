//! What happened, a line at a time: what the app logged, and what the
//! preview did with it. The newest lines are kept; each has a number, so
//! that a reader asks only for those after the last it has.

use std::collections::VecDeque;
use std::time::Instant;

use serde::Serialize;

/// How many lines are kept: older ones are let go.
const KEPT: usize = 2000;

/// Who said a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The app, through `log`, or a service it called that only logs yet.
    App,
    /// The preview: the app started, stopped, was built again.
    Preview,
}

/// One line.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    /// Its number, from 1, counting every line ever said.
    pub number: u64,
    /// Milliseconds since the preview started.
    pub millis: u64,
    pub source: Source,
    pub text: String,
}

/// The lines kept.
pub struct Log {
    lines: VecDeque<Line>,
    said: u64,
    started: Instant,
    /// Whether each line is also written to the terminal.
    echo: bool,
}

impl Log {
    #[must_use]
    pub fn new(echo: bool) -> Self {
        Self { lines: VecDeque::new(), said: 0, started: Instant::now(), echo }
    }

    pub fn push(&mut self, source: Source, text: impl Into<String>) {
        let text = text.into();
        if self.echo {
            let who = match source {
                Source::App => "app",
                Source::Preview => "preview",
            };
            eprintln!("{who}: {text}");
        }
        self.said += 1;
        let millis = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.lines.push_back(Line { number: self.said, millis, source, text });
        if self.lines.len() > KEPT {
            self.lines.pop_front();
        }
    }

    /// The lines after the one numbered `after`, of those kept.
    #[must_use]
    pub fn since(&self, after: u64) -> Vec<Line> {
        self.lines.iter().filter(|line| line.number > after).cloned().collect()
    }

    /// The number of the last line said; 0 before the first.
    #[must_use]
    pub fn last(&self) -> u64 {
        self.said
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_gets_only_the_lines_after_the_last_it_has() {
        let mut log = Log::new(false);
        log.push(Source::Preview, "started");
        log.push(Source::App, "hello");
        let since = log.since(1);
        assert_eq!(since.len(), 1);
        assert_eq!(since[0].text, "hello");
        assert_eq!(log.last(), 2);
    }

    #[test]
    fn only_the_newest_lines_are_kept() {
        let mut log = Log::new(false);
        for line in 0..KEPT + 5 {
            log.push(Source::App, line.to_string());
        }
        let kept = log.since(0);
        assert_eq!(kept.len(), KEPT);
        assert_eq!(kept[0].number, 6);
    }
}
