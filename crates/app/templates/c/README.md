# {{title}}

A Bek OS app, written in C: its page is `ui/main.html` in Bek UI's
components, its look `ui/style.css`, its words its translations (`i18n/`).
It is built with wasi-sdk (34 or later), which `WASI_SDK_PATH` names.

```sh
bek-app preview          # on this computer, as the phone shows it
bek-app test             # its tests (tests/*.toml), headless
bek-app lint             # the rules every Bek OS app keeps
bek-app pack --key KEY   # signed by its publisher, for a repository
```
