# radio_panel

Shared Rust code for the Flipper One mesh apps. It does not depend on the panel framework, so it builds and is tested on a PC too.

- `serial` — the LoRa module's USB serial ports, found by interface (CLI and Mesh Console), opened raw (termios on the Flipper One, `serialport` elsewhere), and the module CLI's `mode` command.
- `text` — title font widths, wrapping, fitting and mixed-font conversation lines (GNU Unifont fallback, Arabic joining, Hebrew/Arabic right-to-left, combining marks).
- `unifont` — glyph lookup in `assets/unifont.bin`.

```sh
python3 scripts/pack_unifont.py              # assets/unifont.bin from the pinned Unifont release
python3 scripts/gen_glyphs.py ../../<app>    # the app's ui/pages.slint glyph list
cargo test
```

`assets/unifont.bin` is generated and not committed: GNU Unifont 17.0.05, fetched by pinned checksum (licence in `assets/UNIFONT-LICENSE.txt`).
