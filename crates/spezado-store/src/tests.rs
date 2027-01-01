// SPDX-License-Identifier: AGPL-3.0-or-later

use std::fs;

use librotenado::{Clock, Payload};

use super::*;

fn books(n: u8) -> BooksId {
    format!("0192f1e4-0000-7000-8000-0000000000{n:02x}").parse().unwrap()
}

/// A temporary directory, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("spezado-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn create(scratch: &Scratch, device: &str) -> Store {
    Store::create(&scratch.0, device.parse().unwrap(), KeyPlace::Workspace).unwrap()
}

/// The next event of the clock's device in a set.
fn next(set: &mut EventSet, clock: &mut Clock, payload: Payload) -> Vec<u8> {
    let (seq, prev) = set.chain_head(clock.device());
    let (hash, _) = set.insert(librotenado::Event { time: clock.now(1_000), seq, prev, payload });
    set.canonical(&hash).unwrap().to_vec()
}

/// Everything in the files of a directory.
fn bytes_below(directory: &Path) -> Vec<u8> {
    let mut all = Vec::new();
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { all.extend(bytes_below(&path)) } else { all.extend(fs::read(path).unwrap()) }
    }
    all
}

#[test]
fn events_are_kept_per_books_encrypted_and_survive_reopening() {
    let scratch = Scratch::new("events");
    let mut clock = Clock::new("laptop".parse().unwrap());
    let (mut one, mut two) = (EventSet::new(), EventSet::new());
    let first = next(&mut one, &mut clock, Payload::BooksFounded { books: books(1) });
    let second = next(&mut two, &mut clock, Payload::BooksFounded { books: books(2) });
    {
        let mut store = create(&scratch, "laptop");
        assert!(Store::create(&scratch.0, "other".parse().unwrap(), KeyPlace::Workspace).is_err());
        store.append(&[(books(1), first.clone()), (books(2), second)], None).unwrap();
        // An event that does not follow keeps the other out, too.
        let good = next(&mut one.clone(), &mut clock, Payload::BooksFounded { books: books(1) });
        assert!(store.append(&[(books(1), good), (books(1), first)], None).is_err());
        store.set_setting(Some(&books(1)), "chart", "de-skr03").unwrap();
        store.set_setting(Some(&books(1)), "chart", "de-skr04").unwrap();
    }
    let store = Store::open(&scratch.0, KeyPlace::Workspace).unwrap();
    assert_eq!(store.device().as_str(), "laptop");
    assert_eq!(store.books().cloned().collect::<Vec<_>>(), [books(1), books(2)]);
    assert_eq!(store.load(&books(1)).unwrap().events, one);
    assert_eq!(store.load(&books(2)).unwrap().events, two);
    assert_eq!(store.setting(Some(&books(1)), "chart").unwrap().as_deref(), Some("de-skr04"));
    assert_eq!(store.setting(None, "chart").unwrap(), None);
    assert_eq!(store.moved(), None);
    drop(store);
    let all = bytes_below(&scratch.0);
    for plain in [&b"books_founded"[..], b"SQLite format 3", b"de-skr04", books(1).as_str().as_bytes()] {
        assert!(!all.windows(plain.len()).any(|w| w == plain), "{} is readable", String::from_utf8_lossy(plain));
    }
    // Without its key, a workspace does not open – and says why.
    fs::rename(scratch.0.join("workspace.key"), scratch.0.join("elsewhere")).unwrap();
    assert!(matches!(Store::open(&scratch.0, KeyPlace::Workspace), Err(StoreError::KeyMissing(_))));
}

/// An event of a kind no version knows, naming an original.
fn naming(set: &mut EventSet, clock: &mut Clock, original: &ContentHash) -> Vec<u8> {
    let (seq, prev) = set.chain_head(clock.device());
    let payload = serde_json::json!({ "kind": "some_later_kind", "original": original.to_string() });
    let event = Event::new(clock.now(1_000), seq, prev, &payload).unwrap().to_canonical().unwrap();
    set.receive(&event).unwrap();
    event
}

#[test]
fn originals_go_with_the_books_that_name_them() {
    let scratch = Scratch::new("originals");
    let mut clock = Clock::new("laptop".parse().unwrap());
    let (mut one, mut two) = (EventSet::new(), EventSet::new());
    let mut store = create(&scratch, "laptop");
    let hash = store.put_original(b"<Invoice/>").unwrap();
    assert_eq!(store.put_original(b"<Invoice/>").unwrap(), hash);
    assert_eq!(store.original(&hash).unwrap().as_deref(), Some(&b"<Invoice/>"[..]), "read, not booked");
    assert_eq!(store.original(&ContentHash::of(b"other")).unwrap(), None);
    store.append(&[(books(1), naming(&mut one, &mut clock, &hash))], None).unwrap();
    // The other books keep it, too: each can be shared alone.
    store.append(&[(books(2), naming(&mut two, &mut clock, &hash))], None).unwrap();
    drop(store);
    let store = Store::open(&scratch.0, KeyPlace::Workspace).unwrap();
    assert_eq!(store.original(&hash).unwrap().as_deref(), Some(&b"<Invoice/>"[..]));
    assert!(store.books.values().all(|kept| kept.originals.contains_key(&hash)));
    let staged: i64 =
        store.connection().query_row("SELECT count(*) FROM spezado_staged", [], |row| row.get(0)).unwrap();
    assert_eq!(staged, 0);
}

/// A workspace as spezado 0.3 left it.
fn before(directory: &Path, events: &[(BooksId, Vec<u8>)], original: &[u8]) {
    fs::create_dir_all(directory.join("originals")).unwrap();
    let database = rusqlite::Connection::open(directory.join("spezado.sqlite")).unwrap();
    database
        .execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE settings (books TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY (books, key)) STRICT;
             CREATE TABLE events (books TEXT NOT NULL, hash TEXT NOT NULL, canonical BLOB NOT NULL, PRIMARY KEY (books, hash)) STRICT;
             CREATE TABLE sent (books TEXT NOT NULL, kind TEXT NOT NULL, id TEXT NOT NULL, PRIMARY KEY (books, kind, id)) STRICT;
             INSERT INTO settings VALUES ('', 'device', 'laptop'), ('', 'language', 'de');",
        )
        .unwrap();
    for (books, canonical) in events {
        let hash = ContentHash::of(canonical).to_string();
        database.execute("INSERT INTO events VALUES (?1, ?2, ?3)", params![books.as_str(), hash, canonical]).unwrap();
        database.execute("INSERT OR REPLACE INTO settings VALUES (?1, 'sync', '{}')", [books.as_str()]).unwrap();
        database.execute("INSERT OR REPLACE INTO settings VALUES (?1, 'income', '7')", [books.as_str()]).unwrap();
    }
    let name = ContentHash::of(original).to_string().replace(':', "-");
    fs::write(directory.join("originals").join(name), original).unwrap();
}

#[test]
fn a_workspace_before_0_4_is_taken_over_with_every_hash() {
    let scratch = Scratch::new("before");
    let (mut laptop, mut phone) = (Clock::new("laptop".parse().unwrap()), Clock::new("phone".parse().unwrap()));
    let mut set = EventSet::new();
    let original = b"%PDF a receipt";
    let events = [
        (books(1), next(&mut set, &mut laptop, Payload::BooksFounded { books: books(1) })),
        (books(1), naming(&mut set, &mut laptop, &ContentHash::of(original))),
        (books(1), next(&mut set, &mut phone, Payload::BooksFounded { books: books(1) })),
    ];
    before(&scratch.0, &events, original);
    assert!(Store::exists(&scratch.0));
    assert_eq!(Store::device_in(&scratch.0).unwrap().unwrap().as_str(), "laptop");

    let mut store = Store::open(&scratch.0, KeyPlace::Workspace).unwrap();
    assert_eq!(store.load(&books(1)).unwrap().events, set, "the same events, the same hashes");
    assert_eq!(store.device().as_str(), "laptop-2");
    assert_eq!(store.original(&ContentHash::of(original)).unwrap().as_deref(), Some(&original[..]));
    assert_eq!(store.setting(None, "language").unwrap().as_deref(), Some("de"));
    assert_eq!(store.setting(Some(&books(1)), "income").unwrap().as_deref(), Some("7"));
    assert_eq!((store.setting(Some(&books(1)), "sync").unwrap(), store.relay(&books(1)).unwrap()), (None, None));
    // The old files are aside, whole.
    let left = store.moved().unwrap().to_path_buf();
    assert!(left.join("spezado.sqlite").exists() && left.join("originals").exists());
    assert!(!scratch.0.join("spezado.sqlite").exists() && !scratch.0.join("taking-over").exists());

    // It writes on, after everything that is there; nobody speaks for it.
    let mut clock = Clock::new("laptop-2".parse().unwrap());
    set.ordered().iter().for_each(|(_, event)| clock.observe(&event.time, 1_000));
    let more = next(&mut set, &mut clock, Payload::BooksFounded { books: books(1) });
    store.append(&[(books(1), more)], None).unwrap();
    let mut forged = set.clone();
    let forged = next(&mut forged, &mut clock, Payload::BooksFounded { books: books(1) });
    assert!(store.import(&books(1), &[&forged]).is_err());
    drop(store);
    let store = Store::open(&scratch.0, KeyPlace::Workspace).unwrap();
    assert_eq!(store.load(&books(1)).unwrap().events, set);
    assert!(set.verify().is_empty() && store.moved().is_none());
}

#[test]
fn a_take_over_that_broke_off_begins_again() {
    let scratch = Scratch::new("broken-off");
    let mut set = EventSet::new();
    let mut clock = Clock::new("laptop".parse().unwrap());
    let events = [(books(1), next(&mut set, &mut clock, Payload::BooksFounded { books: books(1) }))];
    before(&scratch.0, &events, b"x");
    fs::create_dir_all(scratch.0.join("taking-over")).unwrap();
    fs::write(scratch.0.join("taking-over/books.sqlite"), b"half").unwrap();
    let store = Store::open(&scratch.0, KeyPlace::Workspace).unwrap();
    assert_eq!(store.load(&books(1)).unwrap().events, set);
}

/// Access for a time ends at the relay, whether or not a device that manages the books is there to end it.
#[test]
fn the_relay_ends_access_for_a_time() {
    let (owner_dir, auditor_dir) = (Scratch::new("ends-owner"), Scratch::new("ends-auditor"));
    let (mut owner, books) = (create(&owner_dir, "laptop"), books(7));
    owner.found(&books).unwrap();
    owner.share(&books, &kernoid_relay::testing::start(DOMAIN.scheme), None, None).unwrap();
    // Long enough for a busy machine to invite, join and synchronise before it.
    let end = now_s() as u64 + 12;
    let invitation = owner.invite_ending(&books, Rights::Read, Some(end)).unwrap();
    let mut auditor = create(&auditor_dir, "auditor");
    auditor.join(&invitation, Some("Auditor")).unwrap();
    assert_eq!(owner.sync(&books).unwrap().added, ["Auditor"]);
    auditor.sync(&books).unwrap();
    while now_s() as u64 <= end {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let refused = auditor.sync(&books).unwrap_err().to_string();
    assert!(refused.contains("ended"), "{refused}");
    // The next synchronisation of a device that manages them takes it out, so that the keys change.
    assert_eq!(owner.sync(&books).unwrap().expired, 1);
    assert_eq!(owner.members(&books).unwrap().iter().filter(|member| !member.recovery).count(), 1);
    assert_eq!(owner.sync(&books).unwrap().expired, 0);
}

/// What a space says about its books counts when it is dated far ahead, too: or the books would seem to be gone.
#[test]
fn books_named_by_an_event_dated_far_ahead_are_there() {
    let scratch = Scratch::new("ahead");
    let (mut store, books) = (create(&scratch, "laptop"), books(8));
    let (space, _) = store.streams.found_local(None, None).unwrap();
    let above = store.streams.space_stream(&space).unwrap();
    let stream = store.streams.new_stream(&space, &Parent::Stream(above.clone())).unwrap();
    store.streams.publish(&space, &kernoid_relay::testing::start(DOMAIN.scheme), None).unwrap();
    for (seq, wall_ms) in [(1, ahead::limit() + 60_000), (2, (1 << 53) - 1)] {
        // As if it had arrived from a phone; the last one with the last time there is.
        let carried = Carried::BooksKept { books: books.clone(), stream: stream.clone() };
        let time = Hlc { wall_ms, counter: 0, device: format!("phone-{seq}").parse().unwrap() };
        let event = Event::new(time, 1, None, &carried).unwrap().to_canonical().unwrap();
        let hash = ContentHash::of(&event).to_string();
        store.streams.store().add_stream_event(&space, &above, &hash, &event).unwrap();
    }
    store.read_spaces().unwrap();
    assert_eq!(store.books().collect::<Vec<_>>(), [&books]);
    let loaded = store.load(&books).unwrap();
    assert_eq!((loaded.events.len(), loaded.latest, loaded.ahead.len()), (0, None, 2));
    let held = store.held_back(&books, &loaded.ahead).unwrap();
    let told: Vec<_> = held.iter().map(|held| (held.name.as_str(), held.until.is_some())).collect();
    assert_eq!(told, [("phone-1", true), ("phone-2", false)]);
}
