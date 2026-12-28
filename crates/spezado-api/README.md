# spezado-api

The open API of spezado – HTTP and JSON, described in OpenAPI – for the web app, which is embedded, and other apps.

Part of **spezado** – free accounting for everyone: people, companies and non-profits. A
[falkOSS](https://falkoss.org) project: everything included, no telemetry.

A building block of the `spezado` command; its interface follows spezado's needs and is not stable before 1.0.

A program that serves the API calls `spezado_service::work_apart()` as the first thing in `main`: receipts are read in
processes of their own, the program started again. Without it, `serve` refuses to start.

Documentation: https://spezado.dev/ · Source: https://github.com/spezado/spezado · Licence: AGPL-3.0-or-later.
