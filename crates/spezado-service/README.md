# spezado-service

The service layer of spezado: a workspace of books, executing commands, workflows – the one layer its interfaces
use.

Part of **spezado** – free accounting for everyone: people, companies and non-profits. A
[falkOSS](https://falkoss.org) project: everything included, no telemetry.

A building block of the `spezado` command; its interface follows spezado's needs and is not stable before 1.0.

The text of photos and PDFs is read in processes of their own: the program, started again. A program that reads receipts
calls `spezado_service::work_apart()` as the first thing in `main`; without it no archive of receipts opens. Tests say
`Workspace::read_receipts_in(ReadIn::ThisProcess)` instead.

The fonts in `fonts/` are Domitian, for the PDFs of invoices, under OFL-1.1.

Documentation: https://spezado.dev/ · Source: https://github.com/spezado/spezado · Licence: AGPL-3.0-or-later.
