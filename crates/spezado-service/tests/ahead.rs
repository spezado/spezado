// SPDX-License-Identifier: AGPL-3.0-or-later
//! Entries dated far ahead in synchronised books: they count, no clock follows them, the books say so and take no closing and
//! no filing meanwhile, and nothing is accepted that would have no effect.

use std::{
    fs,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use librotenado::{BooksId, Chart, Date, Document, Event, EventHash, Hlc, Money, PartyId, Payload, Person};
use spezado_core::{Books, Command, Issue};
use spezado_service::{AppError, KeyPlace, Party, Rights, SimpleEntry, Workspace, new_id};
use spezado_store::{DOMAIN, Store};

const DAY: u64 = 24 * 60 * 60 * 1000;
const YEAR: u64 = 365 * DAY;

/// A temporary directory, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("spezado-ahead-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

fn device(scratch: &Scratch, name: &str) -> Workspace {
    Workspace::create_with(&scratch.0, name.parse().unwrap(), KeyPlace::Workspace).unwrap()
}

/// Opens a workspace whose key is in its folder.
fn open(scratch: &Scratch) -> Workspace {
    Workspace::open(&scratch.0).unwrap()
}

fn freelancer(workspace: &mut Workspace) -> (BooksId, PartyId) {
    let ada: PartyId = new_id();
    let configuration = serde_json::from_value(serde_json::json!({
        "owner": ada.as_str(), "from": "2026-01-01", "currency": "EUR", "year_start": 1, "chart": "de-skr03",
        "accounting": "de-cash-basis", "vat": {"scheme": "de-regular", "basis": "cash", "period": "quarter"},
    }))
    .unwrap();
    let books = workspace.set_up(Party::Person(person(&ada, "Ada")), configuration).unwrap();
    (books, ada)
}

fn person(id: &PartyId, name: &str) -> Person {
    Person { id: id.clone(), name: name.into(), tax_ids: vec![], roles: vec![], contact: None, bank_accounts: vec![] }
}

/// A sale at 19 % in the first quarter of 2026.
fn sale(workspace: &Workspace, books: &BooksId, ada: &PartyId, gross: i128) -> Command {
    let standard = workspace.standard_accounts(books, ada, day("2026-02-01")).unwrap();
    let entry = SimpleEntry {
        attributed: None,
        owner: ada.clone(),
        date: day("2026-02-01"),
        text: format!("a sale of {gross}"),
        account: standard.sales.clone(),
        gross: Money::new(gross, "EUR".parse().unwrap()).unwrap(),
        tax: Some("de-out-19".parse().unwrap()),
        payment: standard.bank,
        documents: vec![],
    };
    Command::Book(workspace.simple_booking(books, &entry).unwrap())
}

fn invoice(number: &str) -> Document {
    serde_json::from_value(serde_json::json!({
        "id": new_id::<librotenado::DocumentId>().as_str(), "kind": "invoice", "number": number,
        "date": "2026-02-01", "received": "2026-02-01",
        "original": {
            "hash": librotenado::ContentHash::of(number.as_bytes()).to_string(), "size": number.len(), "media_type": "text/plain",
        },
    }))
    .unwrap()
}

/// This device writes into books that are on it alone as if its clock showed `time`. Returns the events.
fn write_at(scratch: &Scratch, books: &BooksId, time: u64, commands: Vec<Command>) -> Vec<EventHash> {
    let mut store = Store::open(&scratch.0, KeyPlace::Workspace).unwrap();
    let device = store.device().clone();
    let mut set = Books::from_events(store.load(books).unwrap().events);
    let (mut rows, mut hashes) = (Vec::new(), Vec::new());
    for (counter, command) in (0..).zip(commands) {
        let payload = set.decide(command, &Chart::v0_1()).unwrap();
        let (seq, prev) = set.events().chain_head(&device);
        let time = Hlc { wall_ms: time, counter, device: device.clone() };
        let (hash, _) = set.insert(Event { time, seq, prev, payload });
        rows.push((books.clone(), set.events().canonical(&hash).unwrap().to_vec()));
        hashes.push(hash);
    }
    store.append(&rows, None).unwrap();
    hashes
}

/// What the books add up to.
fn figures(workspace: &Workspace, books: &BooksId, ada: &PartyId) -> (i128, i128, usize, Option<Date>) {
    let set = workspace.get(books).unwrap();
    let (income, expenses) = set.income_and_expenses(workspace.chart(), ada, day("2026-01-01"), day("2026-12-31"));
    (income, expenses, workspace.documents(books).unwrap().len(), set.events().closed_until(ada))
}

fn held(workspace: &Workspace, books: &BooksId) -> Vec<(String, usize)> {
    workspace.held_back(books).unwrap().into_iter().map(|held| (held.name, held.events)).collect()
}

fn refused<T: std::fmt::Debug>(result: Result<T, AppError>) {
    assert!(matches!(result, Err(AppError::HeldBack { .. })), "{result:?}");
}

/// Of these books, on a laptop: a sale of today; then, by a clock a year ahead, a sale, an invoice and a closing of January.
/// Shared after that, with a phone.
struct Shared {
    dirs: [Scratch; 2],
    laptop: Workspace,
    phone: Workspace,
    books: BooksId,
    ada: PartyId,
    /// The sale and the invoice dated ahead.
    sale: EventHash,
    invoice: Document,
    before: (i128, i128, usize, Option<Date>),
}

fn shared(name: &str, ahead: u64) -> Shared {
    let dirs = [Scratch::new(&format!("{name}-laptop")), Scratch::new(&format!("{name}-phone"))];
    let mut laptop = device(&dirs[0], "laptop");
    let (books, ada) = freelancer(&mut laptop);
    let (first, second) = (sale(&laptop, &books, &ada, 11_900), sale(&laptop, &books, &ada, 2_380));
    laptop.execute(&books, first).unwrap();
    drop(laptop);
    let invoice = invoice("RE-2026-001");
    let close = Command::Close { owner: ada.clone(), to: day("2026-01-31"), software: Default::default() };
    let written =
        write_at(&dirs[0], &books, now_ms() + ahead, vec![second, Command::RecordDocument(invoice.clone()), close]);

    let mut laptop = open(&dirs[0]);
    assert_eq!(held(&laptop, &books), [], "on this device alone, everything is as it is dated");
    let before = figures(&laptop, &books, &ada);
    assert_eq!(before, (12_000, 0, 1, Some(day("2026-01-31"))));
    laptop.start_sync(&books, &kernoid_relay::testing::start(DOMAIN.scheme), None, Some("Laptop")).unwrap();
    let mut phone = device(&dirs[1], "phone");
    phone.join(&laptop.invite(&books, Rights::Manage, None).unwrap(), Some("Phone")).unwrap();
    laptop.sync(&books).unwrap();
    phone.sync(&books).unwrap();
    Shared { dirs, laptop, phone, books, ada, sale: written[0], invoice, before }
}

#[test]
fn what_is_dated_far_ahead_counts_on_every_device() {
    let Shared { dirs, laptop, phone, books, ada, before, .. } = shared("counts", YEAR);
    for workspace in [&laptop, &phone] {
        assert_eq!(figures(workspace, &books, &ada), before);
        assert_eq!(held(workspace, &books), [("Laptop".to_owned(), 3)]);
        assert!(workspace.held_back(&books).unwrap()[0].until.is_some());
        assert!(workspace.get(&books).unwrap().events().verify().is_empty(), "no gap in a chain");
    }
    assert_eq!(laptop.next_invoice_number(&books, 2026).unwrap(), "RE-2026-002", "no number twice");
    drop((laptop, phone));
    let laptop = open(&dirs[0]);
    assert_eq!((figures(&laptop, &books, &ada), held(&laptop, &books).len()), (before, 1), "opened again");
}

#[test]
fn no_clock_follows_it_and_booking_goes_on() {
    let Shared { dirs, mut laptop, mut phone, books, ada, .. } = shared("clock", YEAR);
    for workspace in [&mut laptop, &mut phone] {
        let command = sale(workspace, &books, &ada, 1_190);
        let hash = workspace.execute(&books, command).unwrap();
        let time = workspace.get(&books).unwrap().events().get(&hash).unwrap().time.wall_ms;
        assert!(time <= now_ms() + 1_000, "dated now");
        workspace.sync(&books).unwrap();
    }
    laptop.sync(&books).unwrap();
    assert_eq!(figures(&laptop, &books, &ada).0, 14_000);
    assert_eq!(figures(&phone, &books, &ada).0, 14_000);
    assert_eq!(held(&laptop, &books), [("Laptop".to_owned(), 3)], "nothing new is held back");

    // Other books of this device, not synchronised, whose times are what they are: they draw the shared ones not along.
    let (other, bob) = freelancer(&mut laptop);
    let ahead = sale(&laptop, &other, &bob, 5_950);
    drop(laptop);
    write_at(&dirs[0], &other, now_ms() + YEAR, vec![ahead]);
    let mut laptop = open(&dirs[0]);
    let (here, there) = (sale(&laptop, &books, &ada, 1_190), sale(&laptop, &other, &bob, 1_190));
    laptop.execute_all(vec![(other.clone(), there), (books.clone(), here)]).unwrap();
    assert_eq!(laptop.get(&other).unwrap().events().ordered().len(), 7, "both are there");
}

#[test]
fn closing_and_filing_wait() {
    let Shared { mut laptop, mut phone, books, ada, .. } = shared("waits", YEAR);
    let (from, to) = (day("2026-01-01"), day("2026-03-31"));
    for workspace in [&mut laptop, &mut phone] {
        let close = Command::Close { owner: ada.clone(), to, software: Default::default() };
        let before = workspace.get(&books).unwrap().events().len();
        refused(workspace.execute(&books, close));
        refused(workspace.prepare_filing(&books, &ada, "de-ustva", from, to));
        refused(workspace.submit_filing(&books, &new_id(), false));
        assert_eq!(workspace.get(&books).unwrap().events().len(), before, "nothing was written");
        assert!(workspace.report(&books, &ada, "de-ustva", from, to).is_ok(), "the figures are there to be read");
    }
}

/// What is written now comes before what is dated ahead: a change of the same would be overruled without a word.
#[test]
fn what_would_have_no_effect_is_refused_and_a_reversal_is_not() {
    let Shared { mut laptop, books, ada, sale, invoice, .. } = shared("effect", YEAR);
    let corrected = Document { number: Some("RE-2026-009".into()), ..invoice };
    refused(laptop.execute(&books, Command::CorrectDocument { document: corrected, reason: "a slip".into() }));
    refused(laptop.execute(&books, Command::Reopen { owner: ada.clone(), reason: "too early".into() }));

    // The closing dated ahead applies, so the reversal falls into an open month.
    let reverse = Command::Reverse { event: sale, date: day("2026-02-01"), text: "not sold".into() };
    laptop.execute(&books, reverse).unwrap();
    assert_eq!(figures(&laptop, &books, &ada).0, 10_000);
    // Of something else the latest still applies.
    laptop.execute(&books, Command::DescribePerson(person(&ada, "Ada Lovelace"))).unwrap();
    let events = laptop.get(&books).unwrap().events();
    assert_eq!(events.parties().1[&ada].name, "Ada Lovelace");
}

#[test]
fn once_its_time_has_come_all_goes_on() {
    // Short, as the test waits for it, but longer than this machine takes to share the books.
    let mut shared = [15_000, 60_000, 240_000]
        .into_iter()
        .map(|margin| shared(&format!("due-{margin}"), DAY + margin))
        .find(|shared| !held(&shared.laptop, &shared.books).is_empty())
        .expect("a machine fast enough");
    let (laptop, books, ada) = (&mut shared.laptop, &shared.books, &shared.ada);
    while !held(laptop, books).is_empty() {
        std::thread::sleep(Duration::from_millis(200));
    }
    // Without a synchronisation in between: what is written comes after it.
    let close = Command::Close { owner: ada.clone(), to: day("2026-03-31"), software: Default::default() };
    let hash = laptop.execute(books, close).unwrap();
    let events = laptop.get(books).unwrap().events();
    let last = events.ordered().last().map(|(hash, _)| *hash);
    assert_eq!(last, Some(hash));
    assert!(matches!(events.get(&hash).unwrap().payload, Payload::PeriodClosed { .. }));
    let issues = laptop.review(books).unwrap();
    assert!(!issues.iter().any(|issue| matches!(issue, Issue::Closing(_))), "{issues:?}");
    laptop.sync(books).unwrap();
    shared.phone.sync(books).unwrap();
    assert_eq!(figures(&shared.phone, books, ada).3, Some(day("2026-03-31")));
}

/// Events exported elsewhere go past the space: the same limit holds for them.
#[test]
fn imported_events_dated_far_ahead_are_told_of_too() {
    let (from_dir, to_dir) = (Scratch::new("export"), Scratch::new("import"));
    let mut from = device(&from_dir, "desk");
    let (books, ada) = freelancer(&mut from);
    let ahead = sale(&from, &books, &ada, 11_900);
    drop(from);
    write_at(&from_dir, &books, now_ms() + YEAR, vec![ahead]);
    let exported = open(&from_dir).export(&books).unwrap();

    let mut laptop = device(&to_dir, "laptop");
    laptop.import(&exported).unwrap();
    laptop.start_sync(&books, &kernoid_relay::testing::start(DOMAIN.scheme), None, None).unwrap();
    assert_eq!(held(&laptop, &books), [("desk".to_owned(), 1)]);
    let command = sale(&laptop, &books, &ada, 1_190);
    laptop.execute(&books, command).unwrap();
    assert_eq!(figures(&laptop, &books, &ada).0, 11_000);
    let close = Command::Close { owner: ada.clone(), to: day("2026-03-31"), software: Default::default() };
    refused(laptop.execute(&books, close));
}
