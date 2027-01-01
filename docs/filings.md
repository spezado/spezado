---
title: Filings
nav_order: 7
---

# Filings

A filing is what goes to an authority: in Germany the advance VAT return (`de-ustva`), the annual VAT return
(`de-ust`, over the calendar year), the recapitulative statement (`de-zm`, Zusammenfassende Meldung) and the Anlage
EÜR (`de-euer`; the Anlage AVEÜR `de-aveuer` is shown with it, filing it together is OPEN).
spezado derives it from the books, records it, and submits it through an **adapter** – a service of its own per
country that talks to the authority, after
[librotenado 0007](https://librotenado.dev/spec/0007-filings.html). spezado itself never talks to ELSTER.

**OPEN:** there is no adapter for ELSTER yet. It needs ERiC, the library of the German tax administration, which is
handed out to registered developers only; falkOSS registers once it is founded. Until then filings are prepared and
recorded, and can be tried with any adapter that follows librotenado 0007.

## Preparing

A filing is prepared from a report and its period: its fields as the books give them now, and the state of the books
they were derived from. It is never changed afterwards.

The recapitulative statement lists supplies to businesses in other EU member states per customer, as
`<VAT identification number>/<kind>` – `L` goods, `S` services, `D` triangular transactions
([§ 18a UStG](https://www.gesetze-im-internet.de/ustg_1980/__18a.html)). The VAT identification number is the one on
the invoice the booking is based on, or that of the customer's organisation. A booking that names none, or several,
is left out and named on the review list. The reports list it per quarter, due on the 25th day after it; per month
once supplies of goods have exceeded 50,000 euros in the quarter or one of the four before it (Abs. 1 and 2) – and only
the periods with something to report. Small businesses file none (Abs. 4).

**OPEN:** a threshold crossed within a quarter is reported from the month of crossing on; spezado lists the whole
quarter by month. The yearly statement (Abs. 9) is prepared from the command line or the API, for any period.

- Asked again while nothing changed, spezado returns the same filing.
- When the books change so that the fields would differ – a booking in the period, a reversal –, the filing is
  **outdated**: it is not submitted; prepare it again.
- A filing prepared after one was submitted or accepted is a **correction** of it (in German a *berichtigte
  Voranmeldung*).
- A VAT return with nothing to report is a filing too.

## Submitting

The adapter is set per country: its address – `https://…`, or `http://127.0.0.1:…` on this device – and the token
spezado authenticates itself with. The token goes into the key store of the system where there is one.

A **test submission** goes to the adapter marked as a test, which the authority does not process; nothing is recorded
in the books. A real one moves the filing on: *submitted*, then *accepted* or *rejected* as the authority answers.
What it returns – a protocol of the transfer, a notice – becomes a document of the books, with its original. A
rejected filing is submitted again, or corrected.

### While entries are dated ahead

Entries of synchronised books can be dated more than a day ahead, when the clock of a device was wrong
([Synchronisation](sync.md)). The figures of a filing count them. Before it is submitted – other than as a test – spezado shows
which device wrote them, how many there are and up to when they are dated, and sends the filing only once you confirm
that: for every filing anew, and again if anything of it changed meanwhile. Who confirmed, when, and what was shown
is kept on that device, before the filing is sent, and listed with the filing.

A filing that is dated ahead itself cannot be submitted, as nothing new could be recorded about it. Prepare it again: the
new one names the first and the device it comes from. **Look there first whether it was submitted already** –
spezado cannot know, and it would go out twice.

**OPEN:** the confirmation is not part of the books, and other devices do not see it; librotenado has no place for it yet.

| | Terminal | Web app | Command line |
|---|---|---|---|
| prepare | `p` on a report's figures | *Prepare as a filing* on a report | `spezado filing prepare de-ustva --from … --to …` |
| list | the filings after the reports | *Filings* under the reports | `spezado filing` |
| submit | `↵` on a filing: a test or for real | *Submit as a test*, *Submit* | `spezado filing submit <id> [--test] [--confirm <code>]` |
| ask where it stands | `↵` on a submitted filing | *Ask where it stands* | `spezado filing refresh <id>` |
| set the adapter | – | *Filings*, *change* | `SPEZADO_ADAPTER_TOKEN=… spezado adapter DE <url>` |
