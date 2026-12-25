# radio_panel

What the Flipper One mesh apps share, none of it tied to the panel's framework, so it
builds and is tested on a PC as well:

- `serial` - the radio modem's USB serial ports, found by interface (CLI on 2, mesh console
  on 4), opened raw (termios on the Flipper One, the `serialport` crate elsewhere), and
  the modem CLI's `mode` command.
- `text` - the panel's title font widths, wrapping, fitting, and conversation lines that
  mix the panel's font with GNU Unifont: Arabic letters joined, Hebrew and Arabic right to
  left, combining marks over their letters.
- `unifont` - glyph lookup in `assets/unifont.bin`.

```sh
python3 scripts/pack_unifont.py              # assets/unifont.bin, from the pinned Unifont release
python3 scripts/gen_glyphs.py ../../<app>    # the app's ui/pages.slint glyph list
cargo test
```

`assets/unifont.bin` is generated, not kept in git: GNU Unifont 17.0.05, fetched by its
pinned checksum (licence in `assets/UNIFONT-LICENSE.txt`).
