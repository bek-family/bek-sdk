//! `bek-preview`: an app on the computer as the phone shows it (the
//! library's documentation says how).

use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match bek_preview::run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("bek-preview: {error}");
            ExitCode::FAILURE
        }
    }
}
