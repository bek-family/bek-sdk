# bek-preview

`bek-preview` runs an app of Bek OS on the computer as the phone runs it, without an emulator. Its page is drawn by the phone's own crates (`bek-page`, `bek-render`), so what the preview shows is what the phone shows, pixel for pixel.

```sh
cargo install --git https://github.com/bek-family/bek-sdk bek-preview

bek-preview app.component.wasm                     # live, at http://127.0.0.1:7300
bek-preview shot app.component.wasm out.png tap:268,244 --tree   # one screen, after the steps
```

The app's manifest is `--manifest <manifest.toml>`, or the one its package carries (bek-host's ADR-1), or the `manifest.toml` of the folder it was built in, the nearest above its component. That folder's `ui/` and `i18n/` are the app's own files, read as they are now. Its store is kept in a folder of the temporary one, or `--data <folder>`. Emoji, and the letters the phone's own typefaces have not, are drawn with the computer's Noto fonts where it has them, as the phone draws them with its own, or with the fonts of `--fonts <folder>`; `bek-app test` draws with none of them, so that a screen it holds to its golden is the same on every computer. `bek-preview --help` lists every option; `bek-app preview` builds an app and shows it so.

The phone's services the preview stands in for:
- `--phone <file>`: its contacts, calls and messages, JSON (`crates/preview/src/phone.rs` shows the shape). A dial is logged, a message sent is added, a contact saved or removed is so;
- `--place <lat,lon>`: where the phone is;
- `--files <folder>`: the shared files, else a folder beside the app's store; the app's own (`~/…`) are in `files` in its store's folder;
- `--camera <picture>`: what its camera sees; a photo is that picture among the shared files, a video its name alone (`VID_….mp4`), and a code (QR) in it is read. Its phone has every camera there is, holds a video steady and takes every pixel of its sensor; a test may give it another (`[cameras]`, `crates/preview/src/check.rs`);
- `--offers`: its pickers and wallpaper are said to be there; what the app asks of them is logged, and nothing is picked;
- a song plays without a sound and a video shows its first frame (an MP4, as the camera records, a QuickTime or a Matroska one when the computer has `ffmpeg`; the camera's older AVIs without it): paused, moved, as loud and as quick as the app asks, time not going on in them; the microphone hears a low hum, kept as a WAV file or, for a path ending `.ogg`, as a voice message (Ogg Opus);
- a call's line (`rtc`) is a real one, to a browser or a phone too, but its sound is not: the microphone hums, never the computer's own, nothing is played, and the log says how loud the other was heard; in one with pictures the phone's camera sees what `--camera` says, the other is sent someone drawn, and as theirs come the same one is shown in their place; who the app rings for is logged;
- notifications (with what each opens), alarms and wakes are logged; `--open <argument>` opens the app as a tap on one does;
- what the app shares (`share`) is logged; `--share <a file, or words>` shows the app as another shared that with it, if its manifest takes it (`takes`).

## The page

The page at `http://127.0.0.1:7300` shows the app in a phone. A click taps, a drag or the wheel scrolls, keys type into the field in focus, Esc is Back. The toolbar starts the app again (its store kept) or resets it (its store emptied), shares something invented with it, as another app would, and changes the theme, the phone's language, the text's size (as a phone's font size setting, `--text-size`), the page's size, whether time stands still, and the zoom. What the app's CSS moves (`transition`, `animation`) moves there as on the phone; where time stands still, as in `shot` and `bek-app test`, it is at once as it ends, and the app is told that it ended.

Beside the phone:
- **Elements:** the page's nodes. Inspect picks one on the screen; each shows its box and its computed style.
- **Log:** what the app logged, and what the preview did (started, stopped and why, a new build).
- **Store:** what the app keeps, by key.

A new build of the component, or a change of the app's own files (`ui/`, `i18n/`), is taken once the files have stayed the same for a moment, and the app starts again with its store kept: a word or a look changed shows without a new build.

## The API

The page uses an API, and so can an editor, a test or an agent. It answers only on 127.0.0.1, and only to requests for `127.0.0.1` or `localhost`. A POST from another site's page in a browser is refused. Places are in the page's pixels.

| Request | What it gives or does |
| --- | --- |
| `GET /api/state` | The state as JSON: `version`, `screen` (a new number when the pixels changed), `app` (`name`, `title`, `component`), `running`, `error`, `finger`, `settings` (`width`, `height`, `dark`, `locale`, `fixed_time`, `text_size`), `timing` (`start`, `update`, `draw` in ms; `updates`), `last_log` |
| `GET /api/state?after=N` | The same, once its version is past `N` (or after 20 seconds, as it is): a reader follows the app with it |
| `GET /api/screen.png` | The page as the phone draws it |
| `GET /api/tree` | The page's nodes as JSON: `id`, `depth`, `kind` (`element` with `tag`, `attributes`, `classes`, `listeners`, `value`, `focused`; or `text` with `text`), `rect` (`[x, y, width, height]` on the screen, scrolled), `style` |
| `GET /api/tree.txt` | The same as text, a node a line: `#7 p.count @248,106 40x89 \| font-size: 64px` |
| `GET /api/logs?after=N` | The log's lines after line `N`: `number`, `millis`, `source` (`app` or `preview`), `text` |
| `GET /api/store` | The app's store: `[[key, value], …]` |
| `POST /api/tap?x=&y=` | A tap |
| `POST /api/hold?x=&y=` | A finger held there and lifted: a tap where nothing listens for `hold` |
| `POST /api/scroll?x=&y=&dx=&dy=` | What is under `(x, y)` scrolled; a positive `dy` shows what is further down |
| `POST /api/drag?x=&y=&dx=&dy=` | A finger, now at `(x, y)`, moved by `(dx, dy)`: its first move decides whether it scrolls what is under it or, sideways, moves an element listening for `swipe` with it, or, to the left, a little way, one listening for `swipe-left`, or, to the right, turns back a page listening for `turn` |
| `POST /api/press?x=&y=` | A finger put down there and kept: what listens for a finger (`finger`) has it from then through every `/api/drag` until `/api/release`, which is also the only thing that ends it; where nothing does, the press is nothing yet. `finger` in the state says whether something has it |
| `POST /api/release` | The finger lifted after dragging: an element moved a third of its width or more is swiped (`swipe` with `left` or `right`), one moved 56 pixels to the left is told `swipe-left`, else put back; a page turned back a third of its width, or fast, goes on away |
| `POST /api/pinch?x=&y=&scale=&turn=` | Two fingers put down about `(x, y)`, moved until they are `scale` times as far apart and turned by `turn` degrees clockwise (none, left out), and lifted: told to what listens for `pinch` there. On the preview's page, the wheel with Ctrl held |
| `POST /api/back` | The phone's Back |
| `POST /api/type` | The body's text typed in the field in focus where its caret is, over what is selected: as on the phone, the caret is where the field was tapped, at its end when the app gave it the focus, and a hold selects the word there. It shows on the preview's page, and not in a shot or a test |
| `POST /api/key?name=` | `backspace`, `enter`, or a move of the caret, `left`, `right`, `start` or `end`, with `shift+` before it to select (written `%2B` in an address) |
| `POST /api/reload` | The app started again, its store kept |
| `POST /api/reset` | The app started again with its store emptied |
| `POST /api/share` | The body's text shared with the app, as another app would (`share`); with none, something invented that its manifest takes: a picture, a file, words |
| `POST /api/settings?…` | Any of `size=402x800`, `dark=true`, `locale=uz-UZ`, `fixed_time=true`, `text_size=115` |

Every POST answers with the state once its effect is on the screen. A request it cannot do is answered `400` with why.

```sh
curl -s -X POST 'http://127.0.0.1:7300/api/tap?x=268&y=244'
curl -s http://127.0.0.1:7300/api/tree.txt
curl -s -o screen.png http://127.0.0.1:7300/api/screen.png
```

## In Karvon Studio

Karvon's Bek OS Apps module runs bek-preview in its **Bek Preview** tool window. To open an app, right-click its component or its folder in Solution Explorer and choose **Preview on the Phone**. Claude Code works with the same preview through `bek_preview_open`, `bek_preview_screen`, `bek_preview_act` and `bek_preview_log`.
