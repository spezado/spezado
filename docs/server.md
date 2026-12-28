---
title: A server for several people
nav_order: 8.5
---

# A server for several people

`spezado serve --server server.toml` serves people instead of devices: they sign in with their account and see the
books somebody let them into. For an office, an association, a family – whoever wants the books in one place rather
than on every device ([Synchronisation](sync.md) does that).

A server **reads the books**: unlike a relay, it holds their keys. Run it yourself, or have somebody run it you trust
with your books.

## Setting it up

Accounts are at an OpenID provider: a [kernoid](https://kernoid.dev), or any other. Register an application there with
the address `<public_url>/auth/callback` to come back to, `<public_url>/auth/backchannel-logout` for logouts, and
`<public_url>/` to go to after one.

```toml
public_url = "https://books.example.org"
listen = "127.0.0.1:8048"
trusted_proxies = ["127.0.0.1/32"]   # the proxy that speaks TLS – or [tls] below

# [tls]
# certificate = "/etc/spezado/chain.pem"
# key = "/etc/spezado/key.pem"

[provider]
issuer = "https://id.example.org"
client_id = "spezado"
role = "bookkeeper"                  # who has it comes in – or everyone = true
# roles_claim = "roles"              # at another provider than kernoid
```

The application's secret comes from the environment, `SPEZADO__PROVIDER__CLIENT_SECRET`; every other key can be given
the same way. A server without TLS starts on `127.0.0.1` only. The workspace is where `--dir` says; on a machine
without a key store, `SPEZADO_KEYCHAIN=0` keeps its key beside it.

## Who may do what

Whoever is let in may set up books, and manages those. People who manage books let others in on the *Overview* – by the
address they have signed in with once before.

| Right | What it allows |
|---|---|
| read | see everything in the books |
| write | also book, file documents, write invoices, close periods |
| manage | also let people in and take them out, submit filings to an authority, reopen a period |

Books always keep somebody who manages them. Books nobody was let into – those of a workspace that was there before –
are given to somebody on the command line, while the server is stopped:

```sh
spezado people                                       # who has signed in
spezado --books <id> people ada@example.org --rights manage
```

The journal names who recorded each booking. The note is encrypted with the books and travels with them; that the
person did it is what the server says, not something they signed.

## What only the operator does

Synchronising, joining and recovering books, paired devices, and the adapters filings go through are closed over the
API of a server: whoever runs it does this on the command line, while the server is stopped.

## Good to know

- The text of photos and PDFs is read in processes of their own with limits, at most 2 GiB each, less on a small machine:
  one that takes too much is a document without a proposal. Whoever reads one in waits two minutes at most; what takes
  longer is read in the background, and proposed when it is read in again.
- A server is **one process on one workspace**, a database in SQLite. Do not start a second one or the terminal
  on the same folder while it runs. PostgreSQL and several processes: **OPEN**.
- Sessions are in memory and last up to eight hours: after a restart people sign in again. A role taken away at the
  provider counts from the next sign-in on; taking somebody out of books counts at once.
- An app sends the provider's access token as `Authorization: Bearer …`; pairing is off.
- Notices about deadlines by mail or push, through kernoid's inbox: **OPEN**.
