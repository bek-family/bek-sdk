# bek-sdk

The kit for writing apps of [Bek OS](https://github.com/bek-family), a phone system without Google or Android. An app is a WebAssembly component of the phone's world, written in any language. This repository holds:

- the phone's world (`wit/`), which every app is built against;
- the crates that run an app and draw its page, which the phone itself uses;
- **bek-preview**, which runs an app on the computer exactly as the phone does.

**Status:** started (Bek OS's plan, R6). Rust apps have their bindings in `bek-sdk`, and `examples/counter` is an example app. bek-preview shows an app live, with its elements, its log and its store. It takes a new build at once, has an API for editors and agents, and can write single screens for tests. [Karvon Studio](https://github.com/karvon-studio/karvon) shows it in its Bek Preview window. Still to come: templates for C, C#, Go and Zig, `bek-app new/lint/pack`, and the system's components (`<x-button>`, …) with their style tokens.

## Layout

| Path | What |
| --- | --- |
| `wit/` | The phone's world, `bek:phone`, over bek-host's `bek:host` (`wit/deps/bek-host`) |
| `crates/sdk` | `bek-sdk`: the world as Rust, for an app to call the system through and to export itself with `bek_sdk::export!` |
| `crates/preview` | `bek-preview`: an app run and drawn as on the phone, live in a browser or as one screen ([docs/preview.md](docs/preview.md)) |
| `crates/apphost` | `bek-apphost`: the apps' host. It runs the phone's world in wasmtime, bounded in time and memory, and keeps manifests and each app's store |
| `crates/page` | `bek-page`: an app's page drawn with `bek-render`. The page is bek-host's element tree (`bek-dom`): its CSS and its layout. Also taps, scrolling and Back |
| `crates/render` | `bek-render`: drawing. Rounded boxes, borders, soft shadows, gradients, pictures and clips; text in Inter; icons from Material Symbols |
| `assets/fonts` | Inter and Material Symbols, cut to what the phone uses, with their licenses and the script that makes them |
| `examples/` | Example apps, built by `cargo xtask examples` |
| `xtask/` | The project's tasks (`cargo xtask …`) |

## An app in Rust

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
bek-sdk = { git = "https://github.com/bek-family/bek-sdk" }
```

```rust
use bek_sdk::bek::host::dom;

struct App;

impl bek_sdk::Guest for App {
    fn init() {
        dom::add_stylesheet(include_str!("../ui/style.css"));
        let _ = dom::set_markup(dom::root(), include_str!("../ui/main.html"));
    }

    fn update() {}
}

bek_sdk::export!(App);
```

`cargo build --release --target wasm32-wasip2` builds it as a component; `bek-preview target/wasm32-wasip2/release/<name>.wasm --manifest manifest` shows it. See `examples/counter`.

The repository is private, as all of bek-family's are: cargo fetches it (and bek-host, for `bek-dom`) with git itself (`net.git-fetch-with-cli`), which has the credentials, and `cargo install --git https://github.com/bek-family/bek-sdk bek-preview` needs access to it.

## Build and test

Needs Rust (the toolchain in `rust-toolchain.toml` installs itself, with the `wasm32-wasip2` target).

```sh
cargo xtask check       # formatting, lints and unit tests: every change passes them
cargo xtask examples    # the example apps, in target/examples
cargo run -p bek-preview -- target/examples/counter.component.wasm
```

The code follows [docs/code-style.md](docs/code-style.md). The fonts are under their own licenses (`assets/fonts/LICENSE-*`); the rest is MIT.
