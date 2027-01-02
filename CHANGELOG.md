# Changelog

## [Unreleased]

## [0.7.0] – 2027-01-02

On kernoid 0.14, aktujo 0.12 and librotenado 0.30. Update spezado on every device of synchronised books. The workspace stays as
it is: replace the program and start it.

### Changed

- **Entries dated more than a day ahead** in synchronised books – a device's clock was wrong – keep that time, and every
  device goes on with its own. They count in every sum as before, also those that are there already. Until their time has come,
  the web app, the terminal and the command line say on every page and with every command which device wrote them, how
  many there are and up to when they are dated, and meanwhile
  - a period cannot be closed;
  - a filing is submitted only after a person was shown the devices, the entries and their dates and confirmed it, for each
    filing anew; who did, when and what was shown is kept on the device. A filing that is dated ahead itself is prepared
    again, and the new one says that the first may have been submitted already;
  - what such an entry is about cannot be changed: the change would have no effect. Bookings and reversals go on.
- A filing is not submitted when another for the same period was, unless it corrects that one.
- API: `held_back` in the list of books; `held_back`, `warning` and `confirmations` of a filing, `confirmed` when submitting: without
  it, a filing with a warning is answered with 409. Command line: `spezado filing submit --confirm`.
- For programs on `spezado-store`: `Store::load` gives a `Loaded`: the events, the latest time a clock follows, and what is dated
  ahead. `Report::held_back`, `Store::held_back`, `Workspace::held_back`, `Workspace::filing_warning`, `Workspace::submit_confirmed`,
  `Workspace::confirmations`, `AppError::HeldBack` and `AppError::Unconfirmed` are new.
- Built on kernoid 0.14.1, aktujo 0.12.0 and librotenado 0.30.0. What `spezado-core` and the crates above it hand on of librotenado
  keeps its path, but to Rust it is another type than that of 0.29: a program that names librotenado, kernoid's or aktujo's
  crates itself raises them together with this version.

## [0.6.1] – 2027-01-02

The trade tax multiplier in the web app. The workspace stays as it is: replace the program and start it.

### Added

- The web app shows the trade tax multiplier by the time it applies, on the page *Taxes*, and changes it from a date on – not
  below the least of that year, 280 % from 2027. Until now only `spezado trade-tax` did.
- Where a multiplier set before is too low from 2027, the pages *Taxes* and *Reports* say so, from when, and what to do – also
  before 2027 begins.
- API: `GET …/trade-tax` also tells the multipliers by their time (`periods`, with `too_low_from`) and the least the law allows
  (`least`). What it told before stays.

### Changed

- **The relay of `deploy/compose.yaml` is kernoid-relay 0.14.1. Whoever runs a relay should update it**, with Docker Compose by
  the new file and `docker compose up -d`; why, and what else to look at, says the
  [changelog of kernoid](https://github.com/kernoid/kernoid/blob/main/CHANGELOG.md). Books, devices and founding keys at the
  relay stay, and spezado itself works with it as it is. Back up the relay's volume before.

### Fixed

- A new multiplier ended where something else was configured anew from a later date – the deadlines, say –, and the old one
  applied again from there. It applies until the next date the multiplier itself was changed for.

## [0.6.0] – 2027-01-01

The rules of 2027. Whoever keeps German books for 2027 updates; the workspace stays as it is.

### Before updating

- **A trade tax multiplier below 280 %**: from 2027 no municipality may set one (§ 16 Abs. 4 GewStG). spezado does not
  change yours by itself. Until you state the new one, trade tax and corporation tax of 2027 are refused; 2026 and the
  years before stay as they are. Whether it concerns you shows `spezado report de-gewst --from 2027-01-01 --to
  2027-12-31`, which then names the multiplier that is too low. Take the new one from your municipality – 280 % is the
  least, not what applies by itself – and state it once per owner, e.g. for 300 %:

  ```
  spezado trade-tax 300 --from 2027-01-01
  ```

  End a server that runs on the workspace first. With several owners in the books, name the one with `--owner`. Always
  give the number: without one, the command says that the owner pays no trade tax. The web app and the desktop app
  have no field for it yet.
- Figures of trade tax for 2027 that an earlier version computed with such a multiplier are too low: compute them again.

### Added

- 2027: the VAT returns (Voranmeldung and annual return), the recapitulative statement, the wage tax return, and the balance
  sheet and profit and loss account of the HGB.
- 2027: payslips with the contribution ceilings, rates and limits of the year. **The wage tax is provisional**: the BMF has
  not published the rules of 2027 and has employers compute by those of 2026 until then. spezado says so with each payslip; it
  is as a rule to be corrected later (§ 41c EStG).
- What applies to a business but has no rules for the year in this version is listed as such – in `spezado report`,
  `spezado obligations`, the terminal, the web app and the API (`missing`) – and refused with that reason. Until now it was
  left out of the lists, and the report was said not to apply.

### Not yet for 2027

- The Anlagen EÜR and AVEÜR (no form is published), income tax (no tariff is enacted), and payslips of minor and short-term
  employments (the levies U1 and U2 of the Minijob-Zentrale are missing in this version).

### Fixed

- Trade tax from 2027 was computed with a multiplier below 280 %, the least since then (§ 16 Abs. 4 GewStG), and so too low. It
  is refused now; what to do is said above.
- The wage tax certificate left compensation out of line 3, where the forms of 2025, 2026 and 2027 count it. **Certificates of
  employees with a compensation are to be computed anew**; those of 2026 are due by the end of February 2027.
- `spezado check` did not say that supplies to other member states are not checked in a year it has no rules for. It names the
  year now.

### Changed

- Built on kernoid 0.13.3 and librotenado 0.29.0. What `spezado-core` and the crates above it hand on of librotenado keeps its
  path, but to Rust it is another type than that of 0.28: a program that names librotenado itself raises it together with
  this version.
- From 1 October on, a daily check fails while the rules of the year to come are missing and not entered as awaited.
- For programs on the crates: new variants `Issue::NoRules`, `AppError::NoRules`, `AppError::Tax` and
  `AppError::Multiplier`, and new fields `missing` and `provisional`.

## [0.5.0] – 2026-12-31

On kernoid 0.13, aktujo 0.11 and librotenado 0.28. The workspace stays as it is: replace the program and start it.

Upgrading from 0.4.2 needs nothing else. A relay of 0.12 goes on working; `deploy/compose.yaml` names that of 0.13.2.

### Fixed

- A server told to stop in the moment it said that it serves ended at once instead of in order.

### Changed

- Built on kernoid 0.13.2, aktujo 0.11.0 and librotenado 0.28.0. What `spezado-core` and the crates above it hand on of
  librotenado keeps its path, but to Rust it is another type than that of 0.27: a program that names librotenado itself raises
  it together with this version.
- For programs on `spezado-api`: `serve` and `serve_people` take what makes the signal to stop, not the signal itself –
  `spezado_api::shutdown_signal` instead of `spezado_api::shutdown_signal()` – and call it in their runtime.

## [0.4.2] – 2026-12-28

Payroll, taxes, receipts read by their text, fixed assets and contacts, and a server for several people – with the
workspace encrypted on the device. Still a preview: the German mappings are drafts until tax advisers have reviewed them.
**Books synchronised before are shared anew after the update**, see below.
The tags v0.4.0 and v0.4.1 did not become releases: a build for Windows and the container image failed. Six of the eight
crates of 0.4.1 are on crates.io; use 0.4.2.

### Security

- A small PDF made for it could take all memory when spezado looked for an e-invoice in it, and end the program. All versions
  up to 0.3.0 are affected (librotenado 0.27.1, GHSA-wc6w-p65v-rcr4). An encrypted PDF is no longer read as an e-invoice.
- Receipts are read in a process of their own, with limits for memory and time.

### Before updating

- **spezado stands on [kernoid](https://kernoid.dev)** for everything that is not accounting: encrypted spaces, their
  relay and storage. The workspace is encrypted on the device – the database with SQLCipher, each original with a key of
  its own, the key in the key store of the system; where that stays locked, no workspace is made; where there is none,
  or a Secret Service without a collection, the key is a file beside the books, and spezado says so. A workspace of 0.3
  is taken over when it is first opened, every event with its hash; the device writes on under a new name, the old files
  stay in `before-0.4`, unencrypted, to be removed by hand ([Synchronisation](docs/sync.md)).
- **Synchronisation through `kernoid-relay`** instead of `spezado relay`, which is gone: books synchronised before are
  shared anew. `spezado sync start --key` for relays that ask for one; it shows the space of the books, which `spezado
  sync recover` takes instead of `--books` (API: `space` in the answer of `/sync/start` and in `/sync/recover`, `key`,
  `rejected`). What fails for one set of books no longer keeps the others from synchronising. The relay reads the
  names devices join with.
- The keys that 0.3 kept in the key store of the system for synchronised books are no longer used and stay there; they
  can be removed by hand: the entries of the service `spezado` whose account is a set of books and the device's name.

### Receipts, documents and contacts

- **Receipts are read**, on [aktujo](https://aktujo.dev): a photo or a PDF without an e-invoice is read by its text,
  by OCR on the device if need be, and becomes a booking proposal – issuer, date, total, divided by the rates of VAT
  it shows, on the account of the last booking with the same issuer –, to be checked; the account can be changed.
  Documents are found by the words in them (`/` in the terminal, a search field in the web app, `search` in the API)
  and show how long they must be kept at least (§ 147 AO); in the archive they are locked. API: `reading` in a
  document read, `account` on recording it, `keep_until`.
- The text of a receipt is read in a process of its own, with limits (aktujo 0.9): one that takes too much memory or time
  is a document without a proposal and does not take the program with it. What takes long is read after the rest, and
  through the API nobody waits longer than two minutes for it.
- **Contacts – customers and suppliers** after librotenado 0008 (0.13): with a number (customers from 10001, suppliers
  from 70001), address, e-mail and phone, VAT identification and tax number, bank account and contact persons; in the
  terminal (tab 9), the web app (*Contacts*) and the API. The customers of the invoice form are the contacts that are
  customers. **Reading an e-invoice offers its seller or buyer** among the contacts – by VAT identification number,
  tax number, IBAN or name, the most certain first – or keeps it as a new contact; the document names the contact
  chosen. The review list names a number given to two contacts.
- **A contact for a document recorded already:** in the web app's list of documents, and the API; a correction of the
  document after librotenado 0005, its original unchanged. Invoices written name their customer as a contact.
- **Payments for third parties** of an XRechnung booked on transit items (SKR 03 1590, SKR 04 1370).

### Payroll

- **Payroll and taxes in the web app and the terminal:** the pages *Payroll* (employees, payslips computed and booked,
  corrections, Beitragsnachweis, Lohnsteuerbescheinigung) and *Taxes* (what the books do not hold of the taxes on
  profit and income tax; the capital accounts of partners, opened for the E-Bilanz), the terminal's tab `0` *Payroll*.
  API: `GET /payslips`, `/partners`, `/partners/{partner}/capital-accounts`.
- **Payroll** after librotenado 0013: employments (`spezado employment add --name … --start … --class 1 --insurer …
  --groups 1111 --person-group 101 --additional-rate 2.9`, `/employments` in the API) and a payslip per month
  (`spezado payslip --employment … --month 2026-01 --wage 4000.00 [--one-off …] [--record]`, `/payslips`): the wage
  tax by the BMF's Programmablaufplan 2026, the solidarity surcharge and church tax by the state of the employer, the
  social insurance with its ceilings, the transition range and minor employment, the levies. Recording books it on
  Gehälter or Aushilfslöhne, gesetzliche soziale Aufwendungen and the liabilities; a payslip whose figures are not
  those of the rules is refused. The report `de-lsta` (Lohnsteuer-Anmeldung, filed as `wage_tax_return`) for an
  employer, and the Beitragsnachweis per insurer (`spezado contributions --insurer … --from … --to …`,
  `/contributions`).
- **Payroll completed** after librotenado 0.21: corrections of a recorded payslip (`spezado payslip --corrects …
  --wage … --record`, `corrects` in `/payslips`) booked as the difference; the Lohnsteuerbescheinigung (`spezado
  wage-tax-certificate --employment … --year 2026`, `/employments/{id}/certificate`); short-term employment
  (`--short-term --person-group 110 --groups 0000`) and minor employment in a private household (`--household`); the
  Märzklausel, the church taxes of all communities in `de-lsta`. Beitragsnachweis and DEÜV notifications are computed
  but not transmitted: that needs a program approved by the GKV-Spitzenverband (§ 95b SGB IV) – enter them in the
  SV-Meldeportal.

### Taxes and filings

- **Income tax** after librotenado 0012: the report `de-est` over a calendar year for a person running a business –
  the profit of the books, other income, deductions and losses, the tariff of 2026, the reduction for trade tax (§ 35
  EStG), the solidarity surcharge, church tax and the advance payments. What the person states beside the books:
  `spezado income-tax --year 2026 --other-income … --deductions … --losses … --joint true --church 9`, and
  `/income-tax` in the API; kept on this device, not in the books' events.
- Income tax and the Anlage G/S from 2025 (librotenado 0.24).
- **Corporation tax and trade tax** after librotenado 0012: the reports `de-kst` (Körperschaftsteuer and solidarity
  surcharge, for GmbH, UG, AG, KGaA, SE, cooperatives, associations) and `de-gewst` (Gewerbesteuer, with the additions
  of § 8 and reductions of § 9 GewStG, the allowance and the base amount) over a financial year, from the tax balance
  sheet. The multiplier of the municipality: `spezado set-up --trade-tax-multiplier`, `spezado trade-tax 410 --from
  2026-01-01`, and `/trade-tax` in the API; without one, no trade tax – a freelancer.
- **Taxes on profit:** what the books do not hold – losses carried forward, trade losses, a reduction for land beside
  the land tax booked, turnover and wages, the share held – `spezado profit-tax --year …`, `/profit-tax`; the reports
  `de-anlage-g` and `de-anlage-s` with the lines of the income tax forms (Kennzahlen of 2025).
- **The gaps of German law closed** after librotenado 0.22: the interest barrier, hidden profit distributions and
  contributions, tax groups (`spezado profit-tax --hidden-distributions … --group member|parent …
  --interest-carryforward … --interest-exception true`); children with the test against the child benefit, single
  parents, the fifth of § 34, shares of partnerships and capital income in `de-est` (`spezado income-tax
  --child-allowances 10 --child-benefit … --capital-income …`); pensions paid by the employer (`--pension` on a
  payslip, `--pension-start-year/-monthly` on the employment) with the pensioner's health and care contributions;
  trainees with low pay (person group 121); the Aktivrente (`--active-pension`); the report `de-ebilanz-kke`, the
  capital accounts of the partners of a partnership by the accounts opened with `partner`, `liability`, `capital`.
- **The annual VAT return** (`de-ust`, Umsatzsteuererklärung 2026) as a report and a filing over the calendar year.
- **The recapitulative statement** (Zusammenfassende Meldung, § 18a UStG) as a report and a filing, `de-zm`: supplies
  to businesses in other EU member states per customer's VAT identification number, after librotenado 0009. The review
  list names a booking it cannot place – no VAT identification number of the customer, or several. The reports list
  its quarters – or months, above 50,000 euros of goods – with something to report and their deadlines.
- **Filings** after librotenado 0007: the advance VAT return and the Anlage EÜR prepared from the books – again as a
  correction once one was submitted, outdated when the books change –, submitted through the adapter of their country,
  also as a test, and asked about; what the authority returns becomes a document. In the terminal, the web app, the
  API and with `spezado filing` and `spezado adapter`. There is no adapter for ELSTER yet (**OPEN**).
- **What is due:** wage tax returns by the wage tax of the year before, the Beitragsnachweis by the banking days, the
  certificates by the end of February, the annual returns by 31 July – `/obligations`, `spezado obligations`, the
  overview of the web app and the reports tab of the terminal.
- Public holidays checked against the law of every state; Berlin's 17 June 2028 added.

### Bookkeeping and reports

- **Fixed assets** after librotenado 0011: register an asset with its cost and how it is depreciated – on a straight
  line by month, at once, in a pool, or not at all –, book the depreciation of a year once, and book an asset out at
  its book value when it leaves; the report **Anlage AVEÜR**. In the terminal (*Accounts*: `a`, `f`), the web app
  (*Assets*) and the API.
- **Reopening a period:** the latest closing is reopened with a reason – in the terminal (`u`), the web app, the API
  and with `spezado reopen`; nothing is deleted, the reopening is an event of its own.
- **The balance sheet shows the result on equity:** the result of the financial year so far as the result for the
  year, earlier years as retained earnings – without a closing booking (librotenado 0004). It balances now, also as a
  filing.
- **Shortened balance sheets** for small and micro corporations (§ 266 Abs. 1 HGB): `de-hgb-266-small` and
  `de-hgb-266-micro`.
- **Remaining terms** on the balance sheet (§ 268 Abs. 4 and 5 HGB): per position, what is due within a year and after
  more than a year, in the command line, the web app and the API.
- **Bookings in one balance sheet only** (`basis` of a booking in lines, API) and the **reconciliation to the tax
  balance sheet** with the balance sheet.
- **A financial year from the middle of a month:** `--year-start-day`.
- **Short financial years:** a configuration that changes the start of the financial year ends the current one early
  (librotenado 0008); the review list names a change on a day that does not begin the new year.
- **Tax codes of automatic accounts:** choosing an account of SKR 03 or SKR 04 on which DATEV computes VAT (AM, AV)
  proposes its tax code – `8400` `de-out-19`, `3736` `de-in-19` –, in the terminal, the web app and the API (`tax` of
  an account).
- **Cash discounts:** the accounts of cash discounts granted and received (SKR 03 3730 ff., 8730 ff.; SKR 04 5730 ff.,
  4730 ff.) are there; librotenado had left them out.
- **Business entertainment** booked from a gross amount is split: 70 % on the account of entertainment, 30 % on the
  one not deductible, the VAT in full (§ 4 Abs. 5 Satz 1 Nr. 2 EStG, § 15 Abs. 1a UStG).
- **Ten days around the turn of the year:** a regularly recurring payment – the VAT of the last quarter, paid on 8
  January – can count in the year it belongs to (§ 11 EStG); in the web app and the API.
- The tax codes for the exempt letting of land (§ 4 Nr. 12 UStG) and for new vehicles supplied to buyers without a VAT
  identification number, in bookings and – letting – invoices.
- Bank files in **camt.052 and camt.054** are read like camt.053.
- The data transfer of the GoBD names the accounts' numbers of SKR 03 or SKR 04.
- The review list names a reopening of something that is not a closing, and a closing reopened twice (librotenado
  0002).

### Several people, other devices, the desktop

- **A server for several people**: `spezado serve --server server.toml`. They sign in at an OpenID provider – a
  kernoid or any other –, see the books somebody let them into, to read, write or manage them, and the journal names
  who recorded what ([A server for several people](docs/server.md)). `spezado people` on the command line; API:
  `/session`, `/books/{books}/people`, `rights` of books, `by` in the journal.
- **Access for a time:** `spezado sync invite --until`, and `until` in the API; the relay ends it after the day,
  whether or not a device that manages the books is running.
- The web app shows several sets of books: a choice at the top, and new ones beside those there are.
- **`spezado-tray` on Windows:** the server with its icon in the system tray as a program of its own, without a
  console window; it starts at login (`Start at login`, `spezado autostart on`).
- **`spezado tray` on Linux, too**: the icon speaks to the desktop over D-Bus and needs no GTK, so the programs of a
  release have it there as well, and `spezado autostart on` starts it at login. Where the desktop shows no icons,
  spezado says so and serves without one.
- The browser keeps the web app and asks only whether it changed.
- Serving, TLS, tokens, QR codes and ZIP files are kernoid's, too: `serve --listen` speaks HTTP/2, bounds what one
  address may ask, and a new certificate holds for 20 years; paired devices and certificates made before stay valid.

### Installing, and for developers

- **On crates.io:** from this release on, spezado is published there with all its crates: `cargo install --locked
  spezado` builds the program with the web app.
- **The licences of what others made** and is in the program: `spezado licenses` prints them, the archives have them in
  `licenses.txt`, and the web app leads to its own from the foot of every page.
- **A container image** for servers with every release, `ghcr.io/spezado/spezado` for Linux on amd64 and arm64: it
  runs `spezado serve`; `deploy/compose.yaml` starts kernoid's relay.
- **The command line is read by kernoid's `kernoid-runtime`** instead of clap: the same commands, options, answers and
  exit codes; only the help looks a little different. `spezado employment`, `spezado filing` and `spezado sync` may
  say what they do without more: `employment list`, `filing list`, `sync all`.
- On kernoid 0.12, aktujo 0.9 and librotenado 0.27, all from crates.io.
- Less from outside: the icon, the embedded web app, the folders of the system and the web app's typed client are
  kernoid's now (`kernoid-desktop`, `kernoid-embed`, `kernoid-runtime`, `@kernoid/sdk/openapi`).
- The description of the API, `api/openapi.json`, names its licence: MIT.
- For those who work on spezado: the crates are named and cut as in every falkOSS project. `spezado-app` is now
  `spezado-service`, `spezado-law-de` the module `de` of `spezado-law`. Closed periods name the German module
  `spezado-law-de` as before. `spezado-test-relay` is gone: the tests take their relay from `kernoid-relay`, feature
  `testing`.
- The documentation at spezado.dev is built with Jekyll and Just the Docs, as falkOSS projects build theirs; the
  addresses stay, the old introduction forwards.

## [0.3.0] – 2026-10-29

spezado in the menu bar, and for apps that install it themselves. Still a preview – the German mappings are drafts
until tax advisers have reviewed them.

- **`spezado tray`:** the server with an icon in the menu bar (macOS) or the system tray (Windows) – open the web
  app, pair a device, start at login, quit. Built into the releases for macOS and Windows; Linux keeps `serve`
  without GTK.
- **`spezado autostart on|off`:** starts spezado at login – a launch agent on macOS, the Run key on Windows, an XDG
  autostart entry on Linux.
- **For apps that start spezado themselves:** `serve` and `tray` create the workspace if there is none and take the
  pairing code from `SPEZADO_PAIRING_CODE` (at least 16 letters, digits, `-` or `_`) – in the environment rather
  than on the command line, where others on the device could read it.

## [0.2.0] – 2026-10-29

Books on several devices, and shared with other people: synchronised through a relay, end-to-end encrypted. Still a
preview – the German mappings are drafts until tax advisers have reviewed them. Data follows librotenado 0.6.

- **Synchronisation** between a person's own devices through a relay, end-to-end encrypted after librotenado 0006:
  `spezado relay`; starting it for books with a recovery code, inviting another device, joining, recovering;
  `spezado sync`, `y` and `v` in the terminal, the panel on the web app's overview, and every minute while
  `spezado serve` runs.
- **Sharing** books with other people – read, write or manage, set by the invitation –, **removing** a device or a
  person (the key of the books changes), and books a device may only read refuse to book.
- The **keys** of synchronised books in the key store of the system, else in the workspace.
- The **seller's details, customers and invoice numbers** in the books: they travel with them, and every device
  writes its own series of numbers (`RE-2026-B001`).
- **Other devices** reach `spezado serve --listen` over TLS, with a certificate of the workspace's own whose
  fingerprint the pairing link carries, also as a QR code.
- **Licences:** the description of the API (`api/openapi.json`) is MIT, so that clients generated from it can be
  licensed freely. The brand kit moved to its own repository, spezado/brand; `brand/` keeps copies of what spezado
  uses, the artwork under CC BY-ND 4.0, Domitian under OFL-1.1.

## [0.1.0] – 2026-10-29

The first release, a preview: a freelancer's year in the terminal and in the web app, in German and English. Not for
a real tax return yet – the German mappings (VAT return, Anlage EÜR, SKR 03/04) are drafts until tax advisers have
reviewed them. Data follows librotenado 0.4.1.

- **Books** for a person: cash basis or double entry, standard VAT or small business, SKR 03 or 04, the state whose
  public holidays move deadlines and the permanent extension of VAT returns – both can be changed from a date on;
  opening balances.
- **Booking** from a gross amount and a tax code or in lines; reversals; the journal, balances and ledgers.
- **Bank statements** read from camt.053, MT940 and CSV files, a bank account per IBAN, entries booked by hand or by
  a proposal – the payment booked before the statement came, the invoice it pays, or as the same party's last entry.
- **Documents**: e-invoices (XRechnung, ZUGFeRD) read into booking proposals, other documents filed; the originals
  kept by their hash.
- **Invoices** written as XRechnung 3.0 or as ZUGFeRD – a PDF/A-3 with the XRechnung attached – with the seller's
  details, customers and numbers in sequence – with VAT,
  exempt, under reverse charge (§ 13b UStG, services to businesses in other EU countries), intra-Community supplies,
  exports, or as a small business.
- **Reports**: the advance VAT returns with their deadlines, the Anlage EÜR 2025 and 2026, the HGB statements; CSV.
- **Review list** in words, **closing** periods, the **GoBD** data transfer (Z3).
- **Interfaces**: the terminal (keyboard and mouse), the command line, the open API (`spezado serve`, OpenAPI,
  Server-Sent Events, pairing per device) and the web app it serves.
