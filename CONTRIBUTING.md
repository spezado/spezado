# Contributing to spezado

Thank you for helping. spezado is free accounting for everyone; its data follows the open protocol
[librotenado](https://github.com/librotenado/librotenado).

## How

1. Open an issue first for anything larger than a fix.
2. Fork, change, and open a pull request. CI checks format, lints, tests and licences.
3. Sign off every commit (`git commit -s`): with it you confirm the
   [Developer Certificate of Origin](https://developercertificate.org). There is no CLA.

## Setting up

spezado builds against the protocol library [librotenado](https://github.com/librotenado/librotenado), which Cargo
fetches from crates.io (`Cargo.toml`), and against [kernoid](https://kernoid.dev) and [aktujo](https://aktujo.dev). To
work on them at once, point the dependencies at local checkouts with a `[patch.crates-io]` section in your own
`.cargo/config.toml` – never commit it, nor the `Cargo.lock` it writes.

```sh
cargo fmt --check
cargo clippy --all-targets    # no warnings
cargo test
python3 scripts/licenses.py --check   # after the build of web/: the licences the programs and the web app bring along
cargo deny check              # dependencies: advisories, licences, sources
scripts/check-age.py          # after changing Cargo.lock: no crate younger than 14 days
cargo run -- --dir /tmp/spezado init
cargo run -- --dir /tmp/spezado set-up --name "Ada" --from 2026-01-01 --accounting de-cash-basis --vat de-regular --chart de-skr03
cargo run -- --dir /tmp/spezado book --date 2026-02-10 --text "Paper" 4930=12.40 1200=-12.40
```

The web app in `web/` needs Node 26 and pnpm:

```sh
cd web && pnpm install && pnpm api && pnpm check && pnpm build   # then cargo build embeds it
pnpm dev                                                         # while `cargo run -- serve` runs
```

`pnpm build` writes the web app into `crates/spezado-api/web/`, which git ignores and the crate on crates.io carries.

Dependencies have open ranges in `Cargo.toml` (`"1.0.230"`, not `"=1.0.230"`), pinned by `Cargo.lock`, and exact versions
in `web/package.json`; each is the newest that is at least 14 days old: `scripts/check-age.py --fix` for Cargo,
`minimumReleaseAge` in `web/pnpm-workspace.yaml` for pnpm. A fix for a security advisory may be younger. Each has its
reason in `dependencies.toml`: what kernoid or a few lines of our own can do needs none.

The programs bring the licences of what others made. After changing a dependency: `pnpm build` in `web/`,
`python3 scripts/licenses.py`, and `pnpm build` once more, which takes the web app's along. `licenses.toml` says what each is
built of. A crate without a text of its licence needs one in `scripts/licenses/`, and so do sources in C that come in a crate
only the build needs, like SQLCipher and OpenSSL: the script does not see them.

The command line is kept as test data in `crates/spezado/testdata/`: `UPDATE_TESTDATA=1 cargo test -p spezado
command_line` writes it anew, and the diff shows what changed for people and scripts. `before-0.4/` there
is a workspace spezado 0.3.0 wrote, with what that program said of it; it is never written anew.

## Where things go

| Crate | What belongs there |
|---|---|
| `spezado-core` | the books: commands checked into events, queries, the review list – pure, no I/O |
| `spezado-law` | the interface of law modules and the German one (`de`) – facts in, what follows out |
| `spezado-receipts` | the archive of receipts on aktujo: reading, recognising, search, locks |
| `spezado-store` | storage and synchronisation on kernoid's encrypted spaces |
| `spezado-service` | the workspace every interface works through: stamping and storing events, workflows |
| `spezado-tui`, `spezado-api`, `spezado` | the terminal interface, the API, the command line – thin, through `spezado-service` only |

What other implementations need to read and write the same way – events, fields, review rules – belongs in the
protocol, librotenado, not here.

## Rules

- **Licence:** AGPL-3.0-or-later, an SPDX header in every source file; files that cannot carry one are listed in
  `REUSE.toml`. The documentation's text in `docs/` is CC BY 4.0. Code that belongs in the protocol goes to librotenado (MIT) – written there, never copied from here.
  The brand is changed in [spezado/brand](https://github.com/spezado/brand) and copied to
  `brand/`, `crates/spezado-service/fonts/` and `crates/spezado/assets/`, never edited here.
- **Everything included:** no feature behind a payment, licence key or unlock; law modules are free software only.
- **No telemetry:** only connections that are technically needed or that users start themselves.
- **Events are the truth:** never change or delete a booking – reverse it. What does not fit goes to the review list.
- **Money is never a float.**
- **Sources:** legal and tax rules need a source; what is not verified is marked **OPEN**.
- English in code, docs and commits.
