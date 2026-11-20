# Code style

Every change keeps the code as clean as the code around it. `cargo xtask check` must pass before a commit: formatting, clippy's `all` and `pedantic` lints with warnings refused, and the unit tests.

## Shape

- **Formatting:** `rustfmt`, lines of at most 100 characters, short structs and calls kept on one line while they fit (`rustfmt.toml`).
- **Functions:** short, at most 40 lines (`clippy.toml`). A long function is split by what its parts do, not by line count.
- **Arguments:** at most 6. Values that travel together are a struct (`render::Icon`, `view::Painter`).
- **Files:** one concern each. A module that grows two concerns becomes two modules.
- **Names:** full words (`battery`, not `bat`; `navigation_bar`, not `nav`), except the conventional `x`, `y`, `dx`.

## Meaning

- **Types over strings:** an action, a mode or a button is an enum, never a string compared by hand.
- **No magic numbers:** a value that means something is a named constant with a comment saying what it is and why it is that.
- **Errors:** libraries return typed errors (`thiserror`). Only `xtask`, a developer's tool, uses `Box<dyn Error>`. System programs do not panic on bad input or a missing device; they report and go on, or end with a message. `expect` is for invariants, and its message says which.
- **`unsafe` is forbidden** in the whole workspace (`unsafe_code = "forbid"`). Hardware goes through safe crates (`drm`, `evdev`, `rustix`). A crate that truly needs `unsafe` gets an exception in its own manifest, and every block gets a `// SAFETY:` comment.

## Documentation and comments

- Every module starts with a `//!` paragraph saying what it is for.
- Every public item has a `///` comment saying what it is, not how it is built. Functions returning `Result` say when they fail (`# Errors`).
- Comments explain why, and what the code cannot say. They do not repeat the code.
- English throughout the code and the README. The plan and the sprints are in Uzbek (`docs/plan.md`, `docs/sprints.md`).

## Tests

- Unit tests sit next to the code (`#[cfg(test)] mod tests`). Their names are sentences: `a_tap_is_a_down_and_an_up_where_the_finger_was`.
- Logic is kept apart from what it drives so that it can be tested alone: the preview's session does not touch the network; its API's routes are tested without a socket.
- An app's screens are checked with `bek-preview shot` against screens a person has looked at; Bek OS's own phone test (`cargo xtask test` in bek-os) boots the phone in QEMU.

## Apps

Apps follow the same rules, and more (Bek OS's `docs/plan.md`, "Ilova UI madaniyati"): styles, templates and translations in files of their own; no HTML or CSS built in code; helpers shared through the SDK, never copied into each app.
