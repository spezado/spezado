# spezado – brand (copies)

Copies from [spezado/brand](https://github.com/spezado/brand), the one source of spezado's brand – edit there and
copy, never here:

- `fonts/` – Domitian (OFL-1.1), embedded in invoice PDFs;
- `web/` – icons and web fonts for the documentation;
- `svg/` – the lockups shown in the README;
- `png/` – the icons of `spezado tray`: the mark in black (a template for the macOS menu bar) and the small icon.
  The program carries their pixels, in `crates/spezado/assets/`, made with ImageMagick:
  `magick spezado-mark-black-256.png -resize 36x36 -depth 8 rgba:spezado-mark-black-36.rgba`, the small icon at 32x32.

The artwork is licensed CC BY-ND 4.0, the fonts OFL-1.1; spezado's name and brand belong to falkOSS – see the brand
repository for the terms.
