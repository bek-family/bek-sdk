# bek-sdk

The kit for writing apps of [Bek OS](https://github.com/bek-family), a phone system without Google or Android. An app is a WebAssembly component of the phone's world, written in any language. This repository holds:

- the phone's world (`crates/apphost/wit`), which every app is built against;
- the crates that run an app and draw its page, which the phone itself uses;
- **bek-preview**, which runs an app on the computer exactly as the phone does.

**Status:** started (Bek OS's plan, R6). `bek-app` begins an app from a template, builds it, previews it, tests it headless, holds it to the rules and signs it. Rust apps have their bindings and Bek UI's widgets in `bek-sdk`, their words in Fluent translations. bek-preview shows an app live, with its elements, its log and its store; it takes a new build at once, has an API for editors and agents, and writes single screens for tests. [Karvon Studio](https://github.com/karvon-studio/karvon) shows it in its Bek Preview window. It takes a change of the app's `ui/` and translations at once, sizes text as a phone's font size setting does, and stands in for the phone's contacts, calls, messages, place and files. Apps are written in Rust, in C (`bek-app new --lang c`), in Python (`src/app.py`, built by componentize-py) or in C# (a `.csproj`, built by componentize-dotnet).

## Layout

| Path | What |
| --- | --- |
| `crates/apphost/wit` | The phone's world, `bek:phone`, over bek-host's `bek:host` (`wit/deps/bek-host`); in the host's crate, so that it is whole without the repository |
| `crates/app` | `bek-app`: an app begun from a template (`templates/`), built, previewed, tested, linted and signed |
| `crates/sdk` | `bek-sdk`: the world as Rust, for an app to call the system through and to export itself with `bek_sdk::export!`; and Bek UI's widgets (`bek_sdk::ui`, `bek_sdk::run!`) |
| `crates/preview` | `bek-preview`: an app run and drawn as on the phone, live in a browser or as one screen ([docs/preview.md](docs/preview.md)); a library too, with the headless tests' runner |
| `crates/package` | `bek-package`: an app's package (one component carrying its manifest and its publisher's signature, bek-host's ADR-1), a repository's signed index, and the checks a phone makes before it installs a package |
| `crates/apphost` | `bek-apphost`: the apps' host. It runs the phone's world in wasmtime, bounded in time and memory, and keeps manifests and each app's store |
| `crates/page` | `bek-page`: an app's page drawn with `bek-render`. The page is bek-host's element tree (`bek-dom`): its CSS and its layout. What a `transform` draws larger or turned is drawn once and laid over the page as it moves, what is under it once too; `Moves` is the time a page moves by (`transition`, `animation`), and when it is next to be drawn for it: never, while nothing does. Also taps and their ripples, scrolling, swipes and Back, and the text field in focus edited as a desktop's is (`Editor`): a blinking caret, a selection, the keys, the clipboard's text; and what is on it for a screen reader (`reading`): each thing's place, role, name and state, in reading order |
| `crates/render` | `bek-render`: drawing. Rounded boxes, borders, soft shadows, gradients, pictures and clips; text in Manrope, code in Bek Mono; icons from Material Symbols |
| `crates/sound` | `bek-sound`: a voice message (Ogg Opus) written as a microphone hears it and read back, in Rust alone, and sound played quicker or slower at its own pitch; for whatever records and plays for the apps: the phone, the preview |
| `crates/moving` | `bek-moving`: pictures that move, each of their moments made a picture: drawings (Lottie, as much of it as messengers' stickers use), GIFs and `WebP`s; the frames of one that begins again kept small once they were drawn |
| `crates/rtc` | `bek-rtc`: a call's line between two devices as browsers have it (WebRTC): the ways found (ICE, STUN, a relay by TURN over datagrams, a stream or TLS), DTLS-SRTP and Opus, a jitter buffer that hides what is lost, and the echo taken out; and pictures beside the voices, frames of VP8 in packets, asked for again where they are lost, as many bits as the network lets; the sound's devices, the camera and the pictures' codec are its embedder's. `cargo test -p bek-rtc --test lines -- --ignored` calls a real Chrome both ways |
| `crates/render/fonts` | Manrope, Inter for the letters it has not, Bek Mono (Source Code Pro, cut and so renamed) for code, and Material Symbols, cut to what the phone uses, with their licenses and the script that makes them; in the renderer's crate, so that it is whole without the repository |
| `examples/` | Example apps, built by `cargo xtask examples`: `counter` (the DOM by hand), `gallery` (Bek UI's components in markup), `tasks` (Bek UI's widgets), `hello-c` (C, from bek-app's C template) |
| `xtask/` | The project's tasks (`cargo xtask …`) |

## Bek UI

An app's UI is made of Bek UI's components, in either of two ways that look the same:

- **In markup, from any language:** `<x-page>`, `<x-title>`, `<x-section>`, `<x-row>` (with `<x-tile>`, `<x-text>`, `<x-value>`), `<x-icon>`, `<x-card>`, `<x-chips>`/`<x-chip>`, `<x-tabs>`/`<x-tab>`, `<x-field>`, `<x-search>`, `<x-dialog>`, `<x-sheet>`, `<x-snackbar>`, `<x-fab>`, `<x-nav-bar>`/`<x-nav-item>`, `<x-avatar>`, `<x-badge>`, `<x-empty>`, buttons by weight (`class="filled|tonal|outlined|text"`), `<input type="checkbox" switch>`. The host styles them in the system's tokens, light and dark; icons are Material Symbols by name (`<x-icon>wifi</x-icon>`). `examples/gallery` shows each.
- **With widgets, in Rust (`bek_sdk::ui`), as Flutter's:** a state, a view of widgets made from it (`page`, `section`, `ListTile`, `switch`, `field`, `chips`, `dialog`…), and messages that change it; the runtime changes the page only where the view differs, matching a list's items by their keys (`Node::key`) where they have them, so that an item's element is kept and moved as items come and go. A scroll container marked `data-scroll="end"` (a conversation's messages) (`Node::from_end`) shows its end as it first shows, and stays there as it grows until a finger scrolls it away, and again once it is back at its end; scrolled away, what is seen of it stays where it is as earlier messages come above it or a picture there grows. `Node::on_end` (`end`, with `data-near-end`, how many pixels are near) is told `true` or `false` as the end of what scrolls comes near what is seen or leaves it, and `Node::on_sight` (`sight`, with `data-near-sight`) the same of an element in it: once each time, not at each frame. An element given `Node::on_swipe` (any element listening for `swipe`, in markup) moves with a finger moved sideways over it and, let go a third of its width along, is swiped `left` or `right`: a row swiped away, a photo swiped to the next. One that says which ways another is beside it, `Node::swipe_ways` (`data-swipe-ways`: `left`, `right`, both or none), glides there on the phone as it is let go, by a quick finger however near, and is told as it is there: a tab beside a tab; the other ways it goes a third as far as the finger, and back. One given `Node::on_swipe_left` (`swipe-left`) moves to the left only, by `data-swipe-most` pixels at most (72 if it does not say), and is told when it is let go past 56 of them: a message pulled aside to be answered. A page given `Node::on_turned_back` (`turn`) goes back to the one it was opened on with a finger moved to the right on it: told that it `begins`, the app shows both as when Back takes the page off, and that animation goes as far as the finger does; let go, it goes on (`away`) or back (`back`). `Node::scroll_blurs` (`data-scroll-blurs`) puts the keyboard away as a finger scrolls a list. One given `Node::on_hold` (`hold`) is told of a finger held on it, and by `Node::on_hold_at` where on it, and where it is itself as the page is scrolled (the event's value: its left, top, width and height): a menu put beside what was held. One given `Node::on_point` (`point`) is told where along it, from its top to its foot, a finger put on it goes, whichever way, and `up` once it is lifted: a list's letters at its edge. `Node::on_trace` tells the same finger both ways, across and down, past the element's edges too (a corner dragged, a row moved), and `Node::on_sketch` as shares of it, 0 to 1 (a picture drawn on). One with `Node::on_finger` (`finger`) has the finger from the moment it is put down until it is lifted or taken away, moved or not, and it is then no tap, no hold, no scroll and no swipe (a microphone held to speak); `Node::on_pull` (`pull`, whose value is how many pixels, and `up` once it is lifted) is told how far down a finger draws what is at its top, which does not scroll then (a sheet drawn down to be shut); `Node::on_pinch` (`pinch`) is told how far apart two fingers come and how far they turn (a photo seen from nearer, words put on one turned). A text field given `Node::on_caret` (`caret`, whose value is `from to`: how many characters are before what is selected and before its end, twice the same with nothing selected) is told where its caret is as it is given the focus and each time that changes, after what is typed; `Node::caret` (`data-caret`, the same `from to`) puts it there, as it changes, with a text the app changes and as the field is given the focus: with both, and `Caret::write` and `Caret::erase`, an app writes in the field itself, an emoji of its own panel where the caret is, a name completed. `Node::without_keyboard` (`inputmode="none"`) keeps the phone's keyboard down while the field has the focus and its caret, for a panel in its place. Its placeholder is drawn in `--bek-hint` of its CSS, else in its own colour at half. An element given `Node::scroll_to_top` (`data-scroll-top`, a new value for each time) is shown at the top of the container that scrolls it, once. What moves in its CSS (`transition`, `animation` with `@keyframes`, of `transform`, `opacity`, `background-color` and `color`) moves without the app; `Node::on_animation_end` (`animationend`, whose value is the animation's name) and `Node::on_transition_end` (`transitionend`, the property's) are told as it ends, and at once where the person wants no motion. A node given `Node::leaves` goes out before it is gone: no more in the view, it stays on the page in the class named there until the animation of that class ends (a menu that fades as it is shut). On the phone a sheet (`x-sheet`, or any element with `rises`, whose value is how far under it, in pixels, it comes from behind) rises as it appears and goes down as it is gone, by itself. `examples/tasks` is an app written so.

## Making an app

```sh
cargo install --git https://github.com/bek-family/bek-sdk bek-app
bek-app new notes             # notes/: a Rust app of Bek UI's widgets, from the template
cd notes
bek-app preview               # built and shown live at http://127.0.0.1:7300
bek-app test                  # its tests/*.toml, headless; --bless takes new shots
bek-app lint                  # the rules every app keeps
bek-app key ../my.key         # a publisher's key, once
bek-app pack --key ../my.key  # target/bek/notes-0.1.0.wasm, signed, for a repository
bek-app index ../store --key ../store.key   # a repository: its packages listed, index.json signed
```

An app's folder:

| Path | What |
| --- | --- |
| `manifest.toml` | Its name, version, what it needs, may reach and opens for other apps, its title and what it is about in each language (`crates/package/src/manifest.rs`) |
| `src/` | Its code: its state, its view, its messages |
| `ui/` | Its own look (`style.css`, in the system's tokens, and any stylesheets it imports), the colours only it has (`palette.css`) and any markup, which its package carries |
| `i18n/` | Its words, Fluent's `.ftl`: `en.ftl`, `uz.ftl`, `ru.ftl`, each with every word; `bek_sdk::i18n::t("key")` in code, `data-t="key"` in markup |
| `tests/` | Its headless tests, `<name>.toml`: taps, typing, Back, what the page must say, and shots held to `goldens.txt` (`crates/preview/src/check.rs`) |

`bek-app build` makes its package, `target/bek/<name>.wasm`: its component with its own files (`ui/`, `i18n/`, the `bek-resources` section) and its manifest packed in. `bek-app lint` holds it to the rules: lines of at most 100 characters; no markup or style in its code; every word in all three translations; colors from tokens only, or from the app's own `ui/palette.css`, which names each (`--chat-bubble: #effdde;`) and holds nothing else; a stylesheet's imports there (`@import "palette.css";` at the start of `ui/style.css`); a headless test; rustfmt and clippy (pedantic, functions of at most 40 lines).

The template's code, in short:

```rust
use bek_sdk::i18n::{t, t_with};
use bek_sdk::ui::{App, Node, Weight, button, caption, page, title};

#[derive(Default)]
struct State {
    taps: u32,
}

#[derive(Clone)]
enum Msg {
    Tap,
}

impl App for State {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        page([
            title(t("app-title")),
            caption(t_with("app-taps", &[("count", self.taps.into())])),
            button(t("app-tap"), Weight::Filled, Msg::Tap),
        ])
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Tap => self.taps += 1,
        }
    }
}

bek_sdk::run!(State);
```

An app may write its page in markup instead, from any language, as `examples/counter` does: `bek_sdk::resource("ui/main.html")`, `dom::set_markup`, and `bek_sdk::i18n::translate`.

What an app reaches beyond its page is the phone's world, `crates/apphost/wit/phone.wit`: its store, notifications, the phone's shared files, its camera and the rest, each as its manifest's `needs` let it. A server is asked through `fetch`, and tells of what comes by itself through `socket`, a WebSocket kept open, both over TLS and only to the origins the manifest lists under `network`: each one server, or a family whose first name is known only as the app runs (`https://*.r2.cloudflarestorage.com`: one name in the place of the `*`, over three or more). An app that needs `links` reads what any link leads to besides, for a preview of it: `fetch` then goes to any `https` address of the public internet, by GET with no body, and never to the phone's local network, whatever name leads there; a redirect comes back to the app, to follow or not. On the phone an app that needs `background` hears its sockets while it is open but not in front too. What it keeps for itself in files (a messenger's photos, a recording not sent yet) it has under `~/` wherever a file is named (`files`, `audio`, `video`, `recorder`): an app that needs `storage` has such a folder beside its store, seen by no other app nor among the person's files, and gone with it. A large file goes to its servers and comes from them through `transfer` (`transfer::start(request, from, into)`, then `progress` and `answer`), past what `fetch` has room and time for, and written straight into its file. A photo is made fit to be sent by `files::save_fitted(path, max, to)`: turned upright, no larger than `max` pixels a side, a JPEG with nothing in it of where it was taken; of a video it makes its first frame, which `files::image` shows too, and `video::dimensions` and `video::length` say how large it is and how long it lasts before it plays. A file anywhere else on the device reaches it through `pick`, as the person picks it in the device's own picker — a file to open, read whole, or a place to save what the app hands — which asks the manifest for nothing; `examples/notepad` opens and saves a text so (`pick::open`, `pick::save`, then `pick::answer` at its updates). An app that needs `files` may also have the files the person picks, as many as they like, copied into one of its shared folders by the device, never passing through the app (`pick::copy_in`, then `pick::copied`), as the phone's Music adds songs. bek-browser shows the computer's file dialog; the phone and bek-preview have no picker yet: `pick::offered` says so, and there a picker opens none (`0`). It copies text for the person to paste elsewhere through `clipboard` (`clipboard::copy(text, secret)`), written and never read, and only while it answers what the person did on its page; a secret (a password) is taken off the clipboard again after half a minute. What an app says of itself at a glance is its widget's on the home screen, through `glance` (`glance::show(card)`: a title, a value, a line, how much of a whole, and what is next), which the phone keeps and draws, the app running or not. An app whose page is to be in no picture says so with `secrecy::hide(true)`, where that is `offered`: no screenshot is taken while it is on the screen, a recording of the screen is black, and its card among the open apps is covered. An app that needs `microphone` and `files` records what is said near the phone through `recorder` (`recorder::start(path)`, `pause`, `resume`, `stop`, then `recorder::ended`), into a WAV file or, for a path ending `.ogg`, into a voice message as messengers send it (Ogg Opus), which `audio` plays too, quicker if the person likes (`audio::speed(150)`); the phone shows the person that the microphone listens. An app that takes photos and videos for the person, as a camera's does, says which its view is for (`camera::for_video(true)`), and asks for what the phone can do besides: a video held steady (`camera::can_steady`, `camera::steady`), a photo of every pixel of the sensor (`camera::can_all_pixels`, `camera::all_pixels`), a video in 4K (`camera::can_four_k`, `camera::four_k`), photos and videos that say where they were taken, for an app that needs `location` too (`camera::can_place`, `camera::place`); how large each comes out, and a video's frames a second, the phone says (`camera::photo_size`, `video_size`, `video_rate`). A video is made fit to be sent in the same way: `camera::start_film(path, side)` records the middle of what the camera sees, with the microphone's sound, into a file of the app's own (then `camera::film`, `stop_film`, `film_ended`), and `video::make(path, to, how)` makes one of another, cut, smaller or silent (then `video::made`); both are MP4 files, H.264 with AAC, which any phone plays. `video::frames(path, moments, side)` gives small pictures of a video, for the strip it is cut by. bek-preview does all three with the computer's `ffmpeg`; bek-browser does none, and says so by `false`, `0` and nothing. A picture that moves — a sticker's drawing (Lottie), a GIF, a WebP — is played by the device through `moving` (`bek_sdk::moving`: `moving::play(&bytes, side, Manner::Ever)`), its number shown by an `img` as any picture's: its frames are drawn beside the app, which is not updated for them, and only while it is seen. A gallery offers a picture for the phone's wallpaper through `wallpaper` (`wallpaper::offer(path)`), which the phone shows in its own editor for the person to set or leave; `wallpaper::offered` says whether the device has one: the phone does, bek-browser and bek-preview do not. A call by an app's own server goes through `rtc` (`bek_sdk::rtc`), for an app that needs `calls` and `microphone`: a line offered (`rtc::offer`) or another's taken (`rtc::answer`), whose words for the other (`rtc::heard`: its description, its ways) the app carries and gives the other's back (`rtc::answered`, `rtc::candidate`), as with a browser's `RTCPeerConnection`, which may be the other end; the device does the sound, at the ear or aloud (`rtc::speaker`), muted or not (`rtc::mute`). The device rings for who calls (`rtc::ring`) until the person chooses (`rtc::choice`, which also says that they hung up on the device's own screen) or the app says `rtc::quiet`; while a line is open the app is updated off the screen too. `examples/line` calls itself so. A line has pictures too when it is offered or taken with them (`rtc::offer_with_pictures`, `rtc::answer_with_pictures`): what the device's camera sees, for an app that needs `camera`, on and off by `rtc::film` and by the one on the front or the back by `rtc::film_front`, and what the other shows. Each is an image's number for an `img` (`rtc::own_picture`, `rtc::other_picture`), kept up to date by the device while it is seen, the app not run for it. bek-preview shows someone drawn in the other's place. A player hears what the person pressed on their headphones: play and pause the phone does itself, and the next song or the one before it leaves to the app whose song plays (`audio::skipped`), which it updates for it, and as its song ends, on the screen or not.

### In C

`bek-app new <name> --lang c` begins a C app: its page `ui/main.html` in Bek UI's components, its words named by `data-t`, and `src/app.c`, which calls the phone's world as wit-bindgen's C (`phone_app.h`, made at each build into `target/bek/c`): `bek_phone_resources_get` for its own files, `bek_phone_words_word` for its words, `bek_host_dom_*` for its page. It is built by wasi-sdk's clang for `wasm32-wasip2` (wasi-sdk 34 or later, which `WASI_SDK_PATH` names), and is held to `clang-format` (its `.clang-format`). `examples/hello-c` is the template's app.

### In Python

An app whose `src/app.py` is there is built by [componentize-py](https://github.com/bytecodealliance/componentize-py) (0.25 or later, which `COMPONENTIZE_PY` names, else the one on the path), CPython carried in the component (about 18 MB): `bek-app` writes the phone's world into `target/bek/py/wit` at each build, and componentize-py makes `src/app.py`, and the modules it imports from `src/`, a component of it. The app's class is `WitWorld` (`init`, `update`), and it calls the world's interfaces from `wit_world.imports`: `resources.get` for its own files, `words.word` for its words, `dom` for its page, `host_api.storage_*` for its storage. `bek-app lint` reads its strings as Python writes them. [bek-family/todo](https://github.com/bek-family/todo), the phone's Todo, is written so; there is no template for it yet.

### In C#

An app with a `.csproj` is built by the .NET SDK (10 or later, which `DOTNET` names, else the one on the path) with [componentize-dotnet](https://github.com/bytecodealliance/componentize-dotnet), compiled ahead of time by NativeAOT-LLVM (about 4 MB): `bek-app` writes the phone's world into `target/bek/cs/wit` at each build, which the project names (`<Wit Include="target/bek/cs/wit" World="phone-app" />`), runs `dotnet build -c Release`, and takes the component it publishes. Its `PhoneAppWorld.PhoneAppWorldExportsImpl` (`Init`, `Update`) is what the world exports; it calls the world from `PhoneAppWorld.wit.Imports` (`IDomImports`, `IWordsImports`, `IResourcesImports`, `IHostApiImports`). `bek-app lint` finds its words by `T("key")` too. [bek-family/todo-cs](https://github.com/bek-family/todo-cs) is the Python Todo written so, its screens bit for bit the same; there is no template for it yet.

The repository is private, as all of bek-family's are: cargo fetches it (and bek-host, for `bek-dom`) with git itself (`net.git-fetch-with-cli`), which has the credentials, and `cargo install --git https://github.com/bek-family/bek-sdk bek-preview` needs access to it.

## Build and test

Needs Rust (the toolchain in `rust-toolchain.toml` installs itself, with the `wasm32-wasip2` target).

```sh
cargo xtask check       # formatting, lints and unit tests: every change passes them
cargo xtask examples    # the example apps, built as bek-app builds them, in target/examples
cargo run -p bek-preview -- target/examples/counter.component.wasm
cargo deny check        # dependencies: no vulnerability, permissive licenses, known sources (deny.toml)
cargo audit             # the RustSec advisories against Cargo.lock
```

`cargo deny` and `cargo audit` come from `cargo install --locked cargo-deny cargo-audit`.

The code follows [docs/code-style.md](docs/code-style.md). The fonts are under their own licenses (`crates/render/fonts/LICENSE-*`); the rest is MIT.
