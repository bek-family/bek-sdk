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
| `crates/sdk` | `bek-sdk`: the world as Rust, for an app to call the system through and to export itself with `bek_sdk::export!`; and Bek UI's widgets (`bek_sdk::ui`, `bek_sdk::run!`) |
| `crates/preview` | `bek-preview`: an app run and drawn as on the phone, live in a browser or as one screen ([docs/preview.md](docs/preview.md)) |
| `crates/package` | `bek-package`: an app's package (one component carrying its manifest and its publisher's signature, bek-host's ADR-1), a repository's signed index, and the checks a phone makes before it installs a package |
| `crates/apphost` | `bek-apphost`: the apps' host. It runs the phone's world in wasmtime, bounded in time and memory, and keeps manifests and each app's store |
| `crates/page` | `bek-page`: an app's page drawn with `bek-render`. The page is bek-host's element tree (`bek-dom`): its CSS and its layout. Also taps, scrolling and Back |
| `crates/render` | `bek-render`: drawing. Rounded boxes, borders, soft shadows, gradients, pictures and clips; text in Inter; icons from Material Symbols |
| `assets/fonts` | Inter and Material Symbols, cut to what the phone uses, with their licenses and the script that makes them |
| `examples/` | Example apps, built by `cargo xtask examples`: `counter` (the DOM by hand), `gallery` (Bek UI's components in markup), `tasks` (Bek UI's widgets) |
| `xtask/` | The project's tasks (`cargo xtask …`) |

## Bek UI

An app's UI is made of Bek UI's components, in either of two ways that look the same:

- **In markup, from any language:** `<x-page>`, `<x-title>`, `<x-section>`, `<x-row>` (with `<x-tile>`, `<x-text>`, `<x-value>`), `<x-icon>`, `<x-card>`, `<x-chips>`/`<x-chip>`, `<x-tabs>`/`<x-tab>`, `<x-field>`, `<x-search>`, `<x-dialog>`, `<x-sheet>`, `<x-snackbar>`, `<x-fab>`, `<x-nav-bar>`/`<x-nav-item>`, `<x-avatar>`, `<x-badge>`, `<x-empty>`, buttons by weight (`class="filled|tonal|outlined|text"`), `<input type="checkbox" switch>`. The host styles them in the system's tokens, light and dark; icons are Material Symbols by name (`<x-icon>wifi</x-icon>`). `examples/gallery` shows each.
- **With widgets, in Rust (`bek_sdk::ui`), as Flutter's:** a state, a view of widgets made from it (`page`, `section`, `ListTile`, `switch`, `field`, `chips`, `dialog`…), and messages that change it; the runtime changes the page only where the view differs. `examples/tasks` is an app written so.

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

Its `manifest.toml` names it and says what it needs (`crates/package/src/manifest.rs`). `cargo build --release --target wasm32-wasip2` builds it as a component; `bek-preview target/wasm32-wasip2/release/<name>.wasm` shows it, with the `manifest.toml` above it. See `examples/counter`.

The repository is private, as all of bek-family's are: cargo fetches it (and bek-host, for `bek-dom`) with git itself (`net.git-fetch-with-cli`), which has the credentials, and `cargo install --git https://github.com/bek-family/bek-sdk bek-preview` needs access to it.

## Build and test

Needs Rust (the toolchain in `rust-toolchain.toml` installs itself, with the `wasm32-wasip2` target).

```sh
cargo xtask check       # formatting, lints and unit tests: every change passes them
cargo xtask examples    # the example apps, in target/examples
cargo run -p bek-preview -- target/examples/counter.component.wasm
```

The code follows [docs/code-style.md](docs/code-style.md). The fonts are under their own licenses (`assets/fonts/LICENSE-*`); the rest is MIT.
