# spezado-receipts

The archive of receipts of spezado, on aktujo: photos and PDFs read, searched, and locked while they must be kept.

Part of **spezado** – free accounting for everyone: people, companies and non-profits. A
[falkOSS](https://falkoss.org) project: everything included, no telemetry.

A building block of the `spezado` command; its interface follows spezado's needs and is not stable before 1.0.

Files are read in processes of their own: a program calls `spezado_receipts::work_apart()` as the first thing in `main`,
tests open the archive with `ReadIn::ThisProcess`.

Documentation: https://spezado.dev/ · Source: https://github.com/spezado/spezado · Licence: AGPL-3.0-or-later.
