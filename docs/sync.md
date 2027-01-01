---
title: Synchronisation
nav_order: 8
---

# Synchronisation

A set of books starts on one device. Through a **relay** it reaches the person's other devices – end-to-end
encrypted. Each set of books is a *space* of [kernoid](https://kernoid.dev)'s: every device encrypts what it writes with
the keys of the space, which only its devices hold; the relay stores and passes on what it cannot read. The protocol is
kernoid's [KPR 0012](https://github.com/kernoid/kernoid/blob/main/kpr/0012-streams.md), the relay its program; what is
in the books is [librotenado](https://librotenado.dev)'s.

The relay sees which spaces it holds, which device sends when and how much, which devices there are, what each may do,
and **the name a device joined with** – not the books. Choose a name you do not mind it reading.

Books are shared the same way with other people – a tax adviser who reads, a bookkeeper who books –, each with
what they may do.

## Starting

On the device that holds the books:

```sh
spezado sync start https://relay.example.org/relay/spezado --name Laptop
```

A relay may ask for a key before it takes something new: `--key`. spezado sends every event and original, encrypted, and
prints the **space** of the books and their **recovery code**. **Write both down and keep them safe.** If every device
is lost, they bring the books back to a new one; without them and without a device, the books are lost. The code is shown
this once.
In the terminal it is `y` on *Overview*, in the web app the panel *Synchronisation* on the overview.

## Another device

On the device that holds the books, make an invitation – good for a day:

```sh
spezado sync invite
# https://relay.example.org/relay/spezado#streams=01a1…
```

On the new device – a workspace of its own, with a device name the books do not have yet:

```sh
spezado init --device phone
spezado sync join 'https://relay.example.org/relay/spezado#streams=01a1…' --name Phone
```

The next synchronisation on the first device adds it – it checks that the request was made with its invitation –,
and the next one on the new device brings the books. `spezado serve` synchronises every minute by itself; the web app
offers *join* when setting up, the terminal shows the invitation with `v` on *Overview*.

```sh
spezado sync            # every set of books that is synchronised
spezado sync devices    # the devices of the books
```

## Other people and what they may do

An invitation says what the device it brings may do:

| Rights | |
|---|---|
| `manage` | everything: read, book, invite and remove – the person's own devices (the default) |
| `write` | read and book – a bookkeeper |
| `read` | only read – a tax adviser; on such a device, spezado refuses to book |

```sh
spezado sync invite --rights read      # for the tax adviser
spezado sync invite --rights read --until 2027-03-31   # an auditor, for the time of the audit
```

With `--until`, access ends with that day, where the inviting device is: the relay hands the invited device nothing after
it, and takes nothing from it, whether or not another device is running. A device invited for a time cannot invite another
for longer. At its next synchronisation, a device that may manage the books removes the invited one, and the keys change.
The relay sees the day, and has to be of a version of kernoid that knows such ends.

The web app offers the same when inviting and shows what every device may do.

## When the clock of a device was wrong

Every entry carries the time of the device that wrote it, and the order of the entries follows from it. An entry dated
**more than a day ahead** keeps its place in the future, and the other devices go on with the right
time. It counts in every sum, every report and for the next invoice number, as any other. Until its time has come, spezado
says so on every page and with every command: which device, how many entries, up to which day. Meanwhile

- **no period can be closed** – the closing would stand before entries it was decided on;
- **a filing goes out only when you confirm it** ([Filings](filings.md)): its figures count these entries;
- **what such an entry is about cannot be changed** – the details of a customer, a document, a fixed asset –, as the later
  entry would overrule the change. Bookings and reversals go on.

Set the clock of that device right, and update spezado on every device. Entries on one device alone are never held apart.

## Removing a device or a person

```sh
spezado sync remove Steuerberaterin    # by name or device name
```

The books get new keys, which the device removed does not receive: nothing written afterwards reaches it. What it has read,
it may have kept – removing protects the future, not the past. In the web app, every device but this one
has *remove*.

## Where the keys are

The workspace on each device is encrypted: its database with SQLCipher, the originals each with a key of its own. The
key of the database is in the key store of the system – the macOS keychain, the Windows credential manager, the Secret
Service on Linux. Where there is none – a server, a container, a Secret Service without a collection –, or with
`SPEZADO_KEYCHAIN=0` when the workspace is made, it is a file in the workspace, `workspace.key`, and whoever has the
folder can read the books; spezado says so when it makes the workspace, and `spezado sync start` says which. Protect the
workspace's folder then. A key store that is there but stays locked, or refuses, is an error: no workspace is made, and
nothing is written beside the books.

**A backup** of the folder alone cannot be read when the key is in the key store. Export the books (`spezado export`) or
keep them synchronised with a second device or a relay, with the recovery code on paper.

## Recovery

When no device is left:

```sh
spezado init --device tablet
spezado sync recover https://relay.example.org/relay/spezado 01a1… WFXE-TNQP-…
```

After the relay come the space and the recovery code, as starting to synchronise showed them. The new device is added to
the books and receives everything.

## Coming from version 0.3

A workspace of an earlier version is taken over when 0.4 first opens it. Every event keeps its content and its hash;
from then on the device writes under a new name (`laptop` → `laptop-2`), and invoices get a series of their own for it.
The old files are moved to `before-0.4` in the workspace, **unencrypted**: remove them once you have seen that your books
are complete.

Relays of `spezado relay` are not used any more, and synchronised books are on each device alone after the update. On
one device, start again with `spezado sync start`; join the others by invitation. A device that has the same books joins
them as long as it wrote nothing in them since the update – what only it had goes along.

## Running a relay

The relay is kernoid's, a program of its own for anyone's spaces
([A relay by itself](https://kernoid.dev/relay/)). The spaces of spezado have the scheme `spezado`:

```sh
cargo install kernoid-relay --locked --no-default-features --features program
kernoid-relay --data relay-data --domain spezado serve
kernoid-relay --data relay-data keys add "Ada"        # a key to found spaces with: spezado sync start --key …
```

Or as a container, with [deploy/compose.yaml](https://github.com/spezado/spezado/blob/main/deploy/compose.yaml) next to
you:

```sh
docker compose up -d
docker compose exec relay kernoid-relay keys add "Ada"
```

It listens on `127.0.0.1:8480` and is meant to run behind a reverse proxy that speaks TLS. With
[Caddy](https://caddyserver.com/docs/quick-starts/reverse-proxy), which fetches certificates by itself:

```text
relay.example.org {
    reverse_proxy 127.0.0.1:8480
}
```

The address to give spezado is then `https://relay.example.org/relay/spezado`. A
[kernoid](https://kernoid.dev) with its service `relay` serves as well, its accounts founding the spaces.
