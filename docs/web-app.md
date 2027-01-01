---
title: The web app
nav_order: 4
---

# The web app

`spezado serve` serves the web app and the [API](api.md) on this device, at `http://127.0.0.1:8048` (another port with
`--port`). Nothing is loaded from elsewhere – no fonts, no scripts, no tracking.

```sh
spezado serve
# spezado serves at http://127.0.0.1:8048
# Pair a device with the code 6958d36774 – or open http://127.0.0.1:8048/#pair=6958d36774
```

## In the menu bar

`spezado tray` runs the same server with an icon in the menu bar (macOS) or the system tray (Windows, Linux):
**Open spezado** opens the web app, **Pair a device …** makes a new pairing code and opens the pairing link, **Start at
login** starts it whenever you log in, **Quit spezado** stops it. Like `serve`, it creates the workspace if there is
none. On Linux it needs no library, only a desktop that shows such icons (KDE Plasma does, GNOME with the extension
AppIndicator); without one, spezado says so and serves on without the icon. On Windows the release has `spezado-tray.exe` beside `spezado.exe`: the same as `spezado tray`, but without a console window – it is
what starts at login there, and it writes errors to `spezado-tray.log` in the workspace directory.

```sh
spezado tray
spezado autostart on      # start at login: `tray` where there is one, else `serve`; `off` to stop, none to ask
```

Apps that start spezado themselves give it the pairing code in `SPEZADO_PAIRING_CODE` – at least 16 letters, digits,
`-` or `_` – and pair with it at once.

## Other devices

To reach spezado from a phone, a tablet or an app in the same network, let it listen there – only over TLS:

```sh
spezado serve --listen 0.0.0.0:8443 --host laptop.local
```

It makes a certificate of the workspace's own for the host name and keeps it. The pairing link carries the
certificate's fingerprint and is printed as a QR code: an app checks the fingerprint, a browser asks once whether to
trust the certificate. A server with a domain can put a reverse proxy with a certificate of its own in front instead
([Synchronisation](sync.md), running a relay).

## Pairing

Every browser is paired once: open the address with `#pair=…` that `serve` shows, or enter the code on the page. The
code is valid for a quarter of an hour and for one device; a new start of `serve` shows a new one. The browser keeps
the token it receives; another browser needs a code of its own.

## The pages

| Page | |
|---|---|
| Overview | bank and cash, income, expenses and result of the year, the next advance VAT return and when it is due; the state and the permanent extension that move deadlines, changed from a date on; synchronisation – starting it, the devices, inviting one, synchronising now ([Synchronisation](sync.md)) |
| Journal | every booking, reversals |
| Bank | read statements, book entries or accept the proposals |
| Documents | read e-invoices, PDFs and photos of receipts into booking proposals – what was read from a text is to be checked, the account can be changed –, file documents, find them by the words in them, see how long to keep them, download every original |
| Invoices | the seller's details, customers, invoices written as XRechnung or ZUGFeRD ([Invoices](invoices.md)) |
| Contacts | customers and suppliers with numbers, contact persons and bank account ([Contacts](contacts.md)) |
| Accounts | balances, ledgers, opening balances |
| Assets | the fixed assets with their book values, a new one, a disposal, the depreciation of the year ([Fixed assets](assets.md)) |
| Payroll | employees, payslips with corrections, the Beitragsnachweis, the Lohnsteuerbescheinigung ([Payroll and taxes](payroll.md)) |
| Taxes | the trade tax multiplier of your municipality by the time it applies; what the books do not hold of the taxes of a year; the capital accounts of partners ([Payroll and taxes](payroll.md)) |
| Reports | the reports of the year, as CSV, too; the filings prepared from them ([Filings](filings.md)) |
| Review | what needs review, in words |
| Closing | closing periods and reopening the latest, the GoBD data transfer |

Without books, the web app sets up new ones – or brings them from another device, with an invitation or the recovery
code. While `serve` runs, it synchronises every minute.

`+ Buchen` / `+ Book` books from a gross amount or in lines. The language (German, English) and light or dark – or
like the system – are chosen at the top and kept in the browser. What another browser, the terminal or the command
line writes shows up at once.
