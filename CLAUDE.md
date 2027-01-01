# CLAUDE.md – spezado

Rules for working in this repository. This file is public: nothing personal goes here.

## What this is

spezado – free accounting for private persons, sole traders and freelancers, companies and non-profits. One
monorepo for the Rust core, CLI/TUI, client, relay, backend, desktop app, progressive web app and the European law
modules. The data model and protocol live in [librotenado](https://github.com/librotenado/librotenado) (MIT library,
CC BY 4.0 specification); the design is in [docs/spec.md](docs/spec.md).

Version 0.6.0, a preview (`CHANGELOG.md`): milestones 0 to 3 and 5 – core, terminal interface, bank, API, web app and
synchronisation –, receipts, a server for several people and `spezado tray` with autostart, on librotenado, kernoid and
aktujo. The crates and what goes where are listed in CONTRIBUTING.md; the plan is in
[docs/spec.md](docs/spec.md). Releases: a tag `vX.Y.Z` on a commit of `main` runs `.github/workflows/release.yml` –
it builds the binaries with the web app for Linux, macOS and Windows, waits once for a maintainer's approval (environment
`release`), publishes the crates on crates.io (environment `crates-io`) and the container image, and makes the release
on GitHub with the notes of `CHANGELOG.md`; before 1.0 a pre-release. `scripts/release-check.sh X.Y.Z` says what is missing.

Documentation (`docs/`, Jekyll with Just the Docs, published to spezado.dev by `.github/workflows/docs.yml`): the
guides and the design (`docs/spec.md`, at `/design.html`) in `docs/`; `docs/prepare.sh` brings in the changelog and
`api/openapi.json` when the site is built – each has one home. Its own workflow rather than falkoss/starterpack's
`pages-jekyll.yml`, which builds a folder only; the same actions, pinned alike. Keep the guides in step with the
terminal, the web app, the command line and the API.

- `spezado-core` – pure: `Books` over librotenado's `EventSet`, `Command` → checked → one event payload, journal,
  review list. No I/O, no clock.
- `spezado-law` – the `LawModule` trait and the modules: `de`, German law (DATEV charts, tax table, reports per year,
  VAT periods; closed periods record it as `spezado-law-de`, its name as a crate). Which national chart an owner works
  with is part of its configuration (librotenado 0008).
- `spezado-store` – on kernoid's spaces (`Streams` over its SQLite store): one database for all books of a workspace,
  encrypted with SQLCipher; each set of books a space with the books' stream (librotenado's events alone) and the space
  stream (`Carried`: where the books and originals are, imported events). `folder.rs` the files, the key
  and the way from 0.3, `sharing.rs` relay, invitations, rights; what is written is sent when synchronising
  (`Streams::sending_at_sync`). `ahead.rs`: entries a space holds back for their time count all the same (`StreamLog::all`);
  a clock follows `shown` alone, one per books; `spezado-service/src/ahead.rs` says what is refused meanwhile,
  `confirm.rs` what a filing needs before it goes out.
  Tests make workspaces with `KeyPlace::Workspace` – never the key store of the machine – and take
  kernoid's relay in memory (`kernoid_relay::testing`, a development dependency only).
- `spezado-receipts` – the archive of receipts on `aktujo-service`: a space per books, reading (OCR), what a text says as a receipt,
  search, locks; `vat.rs` divides a total by rates of VAT. `spezado-service/src/receipts.rs` makes the booking proposal and
  keeps the archive in step with the books, which carry the originals. The published aktujo, not its checkout.
  Files are read in processes of their own: `spezado_service::work_apart()` (aktujo's) is the first thing in `main` of both
  programs, `spezado` and `spezado-tray`; without it the archive does not open and a server does not start. aktujo's `Worker`
  reads in the background; the API waits outside the workspace. Tests say `ReadIn::ThisProcess`;
  `crates/spezado/tests/apart.rs` tries the programs.
- `spezado-service` – `Workspace`: stamps (HLC, chain), stores and applies commands all or none, also across books;
  set-up, bookings across books (`transaction`), reports, export/import as JSON Lines; `opening.rs` opening balances
  against the opening balance sheet, `review.rs` the review list in words (German, English), `invoicing.rs` the
  seller's details and customers (settings per books), invoice numbers and invoices written as XRechnung (UBL).
  What a year has rules for stands in `YEARS` (`spezado-law/src/de/mod.rs`): a year is added when librotenado has its mapping
  or values; what is missing is listed and refused (`missing_reports`, `AppError::NoRules`). Tests that depend on the date set
  it (`spezado_service::testing::set_today`, feature `testing`) – never the clock of the machine. From 1 October on the
  daily check (`advisories.yml`) fails while the year to come lacks rules that are not entered in `AWAITED` beside it.
- `spezado-tui` – the terminal interface (ratatui): `app.rs` is the state and what each key and click does (tested
  without a terminal, `TestBackend`), `view.rs` draws it and returns what was drawn where (`Hits`) – a click is
  mapped to the key or row under it –, `form.rs` the forms and the account search, `i18n.rs` every text in
  English, the source, and German – a text missing a language does not build. The mouse is on by default, `m` switches it off (the
  terminal's own text selection then works without a modifier key).
- `spezado-service/src/bank.rs` – statements imported (one database document each, a bank account per IBAN opened on
  first sight), open entries with proposals (the payment booked before the statement – reversed and booked again
  on the bank account –, an unbooked invoice whose amount due matches, else the same party's last booking), booking
  entries, FinTS as a placeholder that waits for a product registration number (setting
  `fints-product`).
- `spezado-api` – the open API (axum): `spezado serve` on 127.0.0.1 (default port 8048), `/api/v1`, pairing by a
  code shown at start for a token per device (stored as its hash in the workspace setting `api-devices`), Server-Sent
  Events `/api/v1/events`, the workspace behind a mutex and `spawn_blocking`. Plain JSON types in `dto.rs` (amounts
  as `{value: "12.40", currency}`), routes with their OpenAPI in `routes.rs`, documents, bank and GoBD export in
  `records.rs` (files up to 32 MB as the raw body; a document read waits an hour for its decision under a pending
  id); `api/openapi.json` is written by `cargo run -- openapi > api/openapi.json` and a test fails when it is out of
  date. The web app is embedded from
  the crate's `web/`, which `pnpm build` writes (rust-embed, a strict Content-Security-Policy, any other path is the app); without a build the API is
  served alone.
  `server.rs`: `serve --server`, people instead of devices – sign-in by `kernoid-auth`, `asks` says for every route which
  right it takes (a route not named is closed: name new ones there), `WHO` carries the person to `Api::run`, which has the
  workspace act for them; `spezado-service/src/people.rs` keeps people and rights, the store who wrote what (`WrittenFor`).
- `web/` – the web app: Svelte 5 + Vite without SvelteKit, TypeScript 6, pnpm, Node 26. `pnpm api` writes
  `src/lib/api-types.ts` from `api/openapi.json` (CI checks it is current), `pnpm check` (svelte-check, no
  warnings), `pnpm build` → `crates/spezado-api/web/`. Own small components (the account search is a WAI-ARIA combobox), texts in
  `src/lib/i18n.ts` – English is the source, German must have every English key –, the brand in `src/brand.css`, a hash router
  (`#/overview`, `#/journal`, `#/bank`, `#/documents`, `#/invoices`, `#/accounts`, `#/reports`,
  `#/review`, `#/closing`, `#/book`), live updates by Server-Sent Events. Develop with `spezado serve` running and
  `pnpm dev`, which passes `/api` on to it. `spezado` – the command line; `spezado tui` creates a workspace on
  first start.

## Architecture

- **One core, many interfaces:** the terminal interface, the API and the command line work through `spezado-service`
  only. The web app (Svelte 5, TypeScript, served by the binary) and the Flutter apps use the API.
- **Nothing invented twice:** what is not accounting comes from [kernoid](https://kernoid.dev) (MIT kit; the relay
  AGPL, a program of its own) – encryption, spaces, relay, storage, keys, codecs, HTTP and TLS –, what is a document
  from [aktujo](https://aktujo.dev) (MIT). A gap there is closed there.
- **librotenado stays protocol only:** what every implementation must read, write and check the same way goes there
  (and may change while it is a draft); how spezado works stays here.
- **Books stay apart, linked by transactions:** one set of books per organisation or person, all in one database;
  a business transaction across books is one booking in each, linked by `transaction`, written in one transaction.

## Principles

- **Everything included:** one edition, every feature free; no paid tiers, licence keys or unlocks. External law
  modules must be free software under a licence compatible with the AGPL – never proprietary.
- **No telemetry.** Only connections that are technically needed or that users start themselves.
- **Local first:** the client holds the full core and works offline; relays only see encrypted events, a backend is
  a trusted peer.
- **Events are the truth:** bookings are never changed, only reversed; every period records the module versions it
  was computed with.
- **Our own model is the reference;** existing formats (EN 16931, SAF-T, camt, XBRL, national charts of accounts)
  are translations. The original document stays the receipt.
- **Money is never a float.** Multiple currencies from day one.

## Brand

The brand kit lives in its own repository, [spezado/brand](https://github.com/spezado/brand) (generator MIT, artwork
CC BY-ND 4.0, Domitian OFL-1.1): two folder spines, ink and copper bronze as equals; wordmark in Domitian. `brand/`
here holds copies of what spezado uses – `web/` for the documentation, the lockups for the README; the fonts for invoice
PDFs are in `crates/spezado-service/fonts/`, the icons of the menu bar in `crates/spezado/assets/`, as pixels, so
that the crates carry them. Change the brand there and copy; never edit the copies.

## Licences

- Everything here: **AGPL-3.0-or-later**, an SPDX header in every own source file. Exceptions (see `REUSE.toml`):
  the description of the API, `api/openapi.json`, is **MIT**, so that clients generated from it can be licensed
  freely; the documentation's text in `docs/` is **CC BY 4.0**, like librotenado's specification, so that text moves
  freely between them; the brand's artwork is CC BY-ND 4.0 and the Domitian fonts OFL-1.1, as in spezado/brand.
- Never copy core or business logic into the MIT repositories: the librotenado library, and the Flutter apps in
  `spezado/apps`, which talk to spezado through its open API only.

## Rules

- The licences of what others made are collected by `scripts/licenses.py` (kernoid's, copied as it is) after `licenses.toml`
  – `crates/spezado/licenses.txt`, `web/public/licenses.txt` –, printed by `spezado licenses` and linked in the web app; CI
  runs `--check` (CONTRIBUTING.md).
- `cargo fmt`, `cargo clippy --all-targets` (no warnings) and `cargo test` before every commit; keep
  `docs/spec.md` in step with what is decided. After changing dependencies: open ranges in `Cargo.toml`, versions at least 14 days old in
  `Cargo.lock` (`scripts/check-age.py`, pnpm's `minimumReleaseAge`), a reason for each in `dependencies.toml`, and `cargo deny check`.
- English in code, docs and commits; commits signed off (`git commit -s`).
- No personal data in tracked files (names, paths like `/Users/…`, hostnames, keys).
- Claims need a source; unverified statements are marked **OPEN**. Legal and tax content is a draft, not advice.
- No externally loaded fonts or scripts in anything web-based.
