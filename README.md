<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/svg/spezado-lockup-on-dark.svg">
    <img src="brand/svg/spezado-lockup-on-light.svg" alt="spezado" width="420">
  </picture>
</p>

# spezado

**Free accounting for everyone** – from private finances to freelancers, companies and non-profits.
<sub>a [falkOSS](https://falkoss.org) project</sub>

spezado keeps the books of as many organisations as you like – each person has one account and works in every
organisation they have access to. It runs on its own as an app, in the terminal or behind a server for larger
installations, and keeps working offline: data is local first and synchronised end-to-end encrypted.

Why spezado exists and what it wants to become is in the [whitepaper](https://github.com/spezado/whitepaper).

> **Status:** a preview ([what changed](CHANGELOG.md)) – a year of a freelancer or a small company in the terminal,
> in the web app and in the [desktop app](https://github.com/spezado/apps), in German and English: bank statements,
> receipts read by their text, e-invoices, invoices written as XRechnung or ZUGFeRD, fixed assets, payroll, the VAT
> returns, the Anlage EÜR and the balance sheet; synchronised between devices and shared with others, end-to-end
> encrypted, or on a server for several people; in the menu bar with `spezado tray`. Not yet for a real tax return –
> the German mappings are drafts until tax advisers have reviewed them. The documentation is at
> [spezado.dev](https://spezado.dev), the design in [docs/spec.md](docs/spec.md); data follows the open protocol
> [librotenado](https://github.com/librotenado/librotenado).

## Trying it out

Download the archive for your platform from the [releases](https://github.com/spezado/spezado/releases), unpack it and
run `spezado tui` for the terminal interface or `spezado serve` for the web app – or build it yourself:

```sh
cargo run -- tui                       # the terminal interface: set up books, book, read e-invoices, report
```

or as a web app and API on this device (the API is described in `api/openapi.json`):

```sh
(cd web && pnpm install && pnpm build) # the web app, embedded into the binary
cargo run -- serve                     # open the address it shows: it pairs this browser
```

or on the command line:

```sh
cargo run -- init
cargo run -- set-up --name "Ada" --from 2026-01-01 --accounting de-cash-basis --vat de-regular --chart de-skr03
cargo run -- book --date 2026-02-10 --text "Invoice 1" 1200=1190 8400=-1000@de-out-19 1776=-190@de-out-19
cargo run -- journal
cargo run -- report de-ustva --from 2026-01-01 --to 2026-03-31
```

The workspace lives in spezado's folder in your data directory, or wherever `--dir` or `SPEZADO_DIR` say.

## Planned

- **Bank connection** by FinTS.
- **Law as modules** – Germany is there, then Austria and Switzerland and further European countries; filings to
  tax authorities through adapters (ELSTER first).
- **One person, several activities** – businesses, a freelance practice and a salary, each in books of its own, joined
  for the VAT return, the income tax and reports ([docs/spec.md](docs/spec.md), section 5).
- **Mobile apps** beside the desktop app ([spezado/apps](https://github.com/spezado/apps)).

## The name

```
SPEZo + ADO → spezado
```

*spezado* is Esperanto. *Spezo* is turnover – money coming in and going out (*enspezo*, income; *elspezo*,
expenditure) – and *-ado* makes it an ongoing action: spezado is the turnover that goes on all year, and what an
accounting program keeps track of. Its protocol, librotenado, is Esperanto for bookkeeping. Esperanto belongs to no
nation and takes its roots mostly from European languages – fitting for software that keeps books across Europe.
Say *spe-ZA-do*.

## Same rules as falkOSS

- **Free licences** – AGPL-3.0-or-later; the protocol library and the apps under MIT.
- **Everything included** – one edition, every feature free; modules are never proprietary.
- **No telemetry** – nothing phones home.

## Licence

[GNU Affero General Public License v3.0 or later](LICENSE), except the description of the API, `api/openapi.json`
(MIT), the documentation's text in `docs/` ([CC BY 4.0](LICENSES/CC-BY-4.0.txt)), and the copies of the brand in `brand/`,
`crates/spezado-service/fonts/` and `crates/spezado/assets/` – the artwork under CC BY-ND 4.0, Domitian under OFL-1.1, from
[spezado/brand](https://github.com/spezado/brand); spezado's name and brand belong to falkOSS. Contributions with a
[DCO](https://developercertificate.org) sign-off (`git commit -s`), no CLA – see [CONTRIBUTING.md](CONTRIBUTING.md).

© 2026 falkOSS – Falcon Lake Open Source Software gUG (haftungsbeschränkt) i. G. and the spezado contributors
