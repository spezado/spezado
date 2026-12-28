// SPDX-License-Identifier: AGPL-3.0-or-later
//! Books synchronised through a relay, end-to-end encrypted: a laptop starts, a phone joins by invitation, both
//! write, a tablet comes back with the recovery code; a stranger without an invitation stays out.

use std::fs;
use std::path::PathBuf;

use librotenado::{BooksId, InvoiceSide, Money, Person};
use spezado_service::{
    Customer, InvoiceFormat, InvoiceProfile, KeyPlace, NewInvoice, NewLine, Party, ReadIn, Rights, Workspace, new_id,
    today,
};
use spezado_store::DOMAIN;

const OCTOBER: &[u8] = include_bytes!("data/statement-001.08.xml");

/// A temporary directory, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("spezado-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A device whose keys stay in its workspace – tests leave the key store of the machine alone.
fn device(scratch: &Scratch, name: &str) -> Workspace {
    let mut workspace = Workspace::create_with(&scratch.0, name.parse().unwrap(), KeyPlace::Workspace).unwrap();
    workspace.read_receipts_in(ReadIn::ThisProcess);
    workspace
}

/// The hashes of all events of the books, for comparing devices.
fn events(workspace: &Workspace, books: &BooksId) -> Vec<String> {
    workspace.get(books).unwrap().events().ordered().iter().map(|(hash, _)| hash.to_string()).collect()
}

#[test]
fn own_devices_share_books_through_a_relay() {
    let (laptop_dir, phone_dir, tablet_dir, stranger_dir) =
        (Scratch::new("laptop"), Scratch::new("phone"), Scratch::new("tablet"), Scratch::new("stranger"));
    let relay = kernoid_relay::testing::start(DOMAIN.scheme);

    // The laptop keeps books with a bank statement, and starts synchronising them.
    let mut laptop = device(&laptop_dir, "laptop");
    let ada: librotenado::PartyId = new_id();
    let configuration = serde_json::from_value(serde_json::json!({
        "owner": ada.as_str(), "from": "2026-01-01", "currency": "EUR", "year_start": 1, "chart": "de-skr03",
        "accounting": "de-cash-basis", "vat": {"scheme": "de-regular", "basis": "cash", "period": "quarter"},
    }))
    .unwrap();
    let person = Person {
        id: ada.clone(),
        name: "Ada".into(),
        tax_ids: vec![],
        roles: vec![],
        contact: None,
        bank_accounts: vec![],
    };
    let books = laptop.set_up(Party::Person(person), configuration).unwrap();
    laptop.import_statements(&books, &ada, OCTOBER, Some("oktober.xml"), None).unwrap();
    let profile = InvoiceProfile {
        name: "Ada".into(),
        street: "Musterweg 1".into(),
        postcode: "10115".into(),
        city: "Berlin".into(),
        country: "DE".into(),
        vat_id: Some("DE123456789".into()),
        tax_number: None,
        contact: "Ada".into(),
        phone: "+49 30 1234567".into(),
        email: "ada@example.org".into(),
        iban: "DE02120300000000202051".into(),
        payment_days: 14,
        prefix: "RE-".into(),
    };
    laptop.set_invoice_profile(&books, &profile).unwrap();
    let customer = Customer {
        name: "Kunde A GmbH".into(),
        street: "Hauptstraße 5".into(),
        postcode: "80331".into(),
        city: "München".into(),
        country: "DE".into(),
        email: "rechnung@kunde-a.example".into(),
        ..Customer::default()
    };
    let kunde = laptop.save_customer(&books, customer).unwrap();
    let invoice = |day: &str| NewInvoice {
        customer: kunde.clone(),
        date: day.parse().unwrap(),
        delivery: None,
        lines: vec![NewLine {
            name: "Beratung".into(),
            quantity: "1".parse().unwrap(),
            unit: "HUR".into(),
            price: Money::new(10_000, "EUR".parse().unwrap()).unwrap(),
            tax: Some("de-out-19".parse().unwrap()),
        }],
        note: None,
        exemption: None,
        format: InvoiceFormat::XRechnung,
    };
    assert_eq!(
        laptop.issue_invoice(&books, &ada, &invoice("2026-10-01")).unwrap().document.number.as_deref(),
        Some("RE-2026-001")
    );
    let (space, code) = laptop.start_sync(&books, &relay, None, Some("Laptop")).unwrap();
    assert_eq!(laptop.key_place(), KeyPlace::Workspace);
    assert!(laptop.start_sync(&books, &relay, None, None).is_err(), "only once");

    // The phone joins by invitation: it waits until the laptop has added it, then receives everything.
    let invitation = laptop.invite(&books, Rights::Manage, None).unwrap();
    let mut phone = device(&phone_dir, "phone");
    assert_eq!(phone.join(&invitation, Some("Phone")).unwrap(), books);
    assert!(phone.sync(&books).unwrap().waiting);
    // A stranger who guessed the books but has no invitation is not added.
    let mut stranger = device(&stranger_dir, "stranger");
    let mut parts: Vec<&str> = invitation.split('.').collect();
    let secret = parts.len() - 3;
    let guessed = "A".repeat(parts[secret].len());
    parts[secret] = &guessed;
    let forged = parts.join(".");
    assert_ne!(forged, invitation);
    stranger.join(&forged, None).unwrap();
    let added = laptop.sync(&books).unwrap();
    assert_eq!((added.added, added.received), (vec!["Phone".to_owned()], 0), "its own envelopes are not received");
    let report = phone.sync(&books).unwrap();
    assert!(!report.waiting && report.received > 0);
    assert_eq!(events(&phone, &books), events(&laptop, &books));
    let statement = &phone.documents(&books).unwrap()[0].1;
    assert!(phone.original(&statement.original.hash).unwrap().is_some(), "the original came along");
    assert!(stranger.sync(&books).unwrap().waiting);

    // The seller's details and the customers came along; the phone writes invoices in a series of its own.
    assert_eq!(phone.invoice_profile(&books).unwrap(), Some(profile));
    assert_eq!(phone.customers(&books).unwrap().len(), 1);
    let numbered = phone.issue_invoice(&books, &ada, &invoice("2026-10-02")).unwrap();
    assert_eq!(numbered.document.number.as_deref(), Some("RE-2026-B001"));
    assert_eq!(laptop.next_invoice_number(&books, 2026).unwrap(), "RE-2026-002");
    phone.sync(&books).unwrap();
    laptop.sync(&books).unwrap();

    // Both write; each receives the other's.
    let close = spezado_core::Command::Close {
        owner: ada.clone(),
        to: "2026-01-31".parse().unwrap(),
        software: Default::default(),
    };
    phone.execute(&books, close).unwrap();
    assert_eq!(phone.sync(&books).unwrap().sent, 1);
    assert_eq!(laptop.sync(&books).unwrap().received, 1);
    assert_eq!(events(&phone, &books), events(&laptop, &books));
    assert_eq!(laptop.sync(&books).unwrap(), Default::default(), "nothing travels twice");
    let names: Vec<String> = laptop.sync_members(&books).unwrap().into_iter().map(|m| m.name).collect();
    assert_eq!(names.len(), 3, "{names:?}");

    // Every device lost: the recovery code brings the books to a new one.
    let mut tablet = device(&tablet_dir, "tablet");
    tablet.recover(&relay, &space, &code, Some("Tablet")).unwrap();
    assert_eq!(events(&tablet, &books), events(&laptop, &books));
    assert_eq!(tablet.review(&books).unwrap(), laptop.review(&books).unwrap(), "{:?}", laptop.review(&books).unwrap());
}

/// A person's books, set up on a device.
fn ada(device: &mut Workspace) -> (BooksId, librotenado::PartyId) {
    let ada: librotenado::PartyId = new_id();
    let configuration = serde_json::from_value(serde_json::json!({
        "owner": ada.as_str(), "from": "2026-01-01", "currency": "EUR", "year_start": 1, "chart": "de-skr03",
        "accounting": "de-cash-basis", "vat": {"scheme": "de-regular", "basis": "cash", "period": "quarter"},
    }))
    .unwrap();
    let person = Person {
        id: ada.clone(),
        name: "Ada".into(),
        tax_ids: vec![],
        roles: vec![],
        contact: None,
        bank_accounts: vec![],
    };
    (device.set_up(Party::Person(person), configuration).unwrap(), ada)
}

#[test]
fn receipts_come_along_and_are_found_on_the_other_device() {
    const PHOTO: &[u8] = include_bytes!("../../spezado-receipts/tests/data/receipt.jpg");
    let (laptop_dir, phone_dir) = (Scratch::new("receipts-laptop"), Scratch::new("receipts-phone"));
    let relay = kernoid_relay::testing::start(DOMAIN.scheme);
    let mut laptop = device(&laptop_dir, "laptop");
    let (books, ada) = ada(&mut laptop);
    let bank = laptop.standard_accounts(&books, &ada, today()).unwrap().bank;
    let read = laptop.read_document(&books, &ada, PHOTO, Some("bon.jpg"), InvoiceSide::Purchase, &bank).unwrap();
    let document = read.document.id.clone();
    let stationery = laptop.national_chart(&books, &ada, today()).unwrap().unwrap().accounts["4930"].clone();
    let reading = read.reading.expect("read");
    let booking =
        laptop.receipt_booking(&books, &ada, &read.document, &reading, &bank, Some(stationery.clone())).unwrap();
    laptop.record_document(&books, read.document, booking).unwrap();

    // One invitation, that of the books.
    laptop.start_sync(&books, &relay, None, None).unwrap();
    let mut phone = device(&phone_dir, "phone");
    phone.join(&laptop.invite(&books, Rights::Write, None).unwrap(), Some("Phone")).unwrap();
    laptop.sync(&books).unwrap();
    phone.sync(&books).unwrap();
    assert!(phone.find_documents(&books, "laugenbrezel").unwrap().is_empty(), "not read here yet");
    assert!(phone.read_receipts(std::time::Duration::from_secs(60)).unwrap());
    assert_eq!(phone.find_documents(&books, "laugenbrezel").unwrap().into_iter().collect::<Vec<_>>(), [document]);

    // The next receipt of the same shop is proposed on the account a person booked the last one on.
    let other = phone.read_document(&books, &ada, PHOTO, None, InvoiceSide::Purchase, &bank).unwrap();
    let proposal = other.proposal.expect("proposed");
    assert_eq!((proposal.postings.len(), &proposal.postings[0].account), (5, &stationery));
}

#[test]
fn books_are_shared_with_rights_and_members_removed() {
    let (owner_dir, adviser_dir, bookkeeper_dir) =
        (Scratch::new("owner"), Scratch::new("adviser"), Scratch::new("bookkeeper"));
    let relay = kernoid_relay::testing::start(DOMAIN.scheme);
    let mut owner = device(&owner_dir, "laptop");
    let ada: librotenado::PartyId = new_id();
    let configuration = serde_json::from_value(serde_json::json!({
        "owner": ada.as_str(), "from": "2026-01-01", "currency": "EUR", "year_start": 1, "chart": "de-skr03",
        "accounting": "de-cash-basis", "vat": {"scheme": "de-regular", "basis": "cash", "period": "quarter"},
    }))
    .unwrap();
    let person = Person {
        id: ada.clone(),
        name: "Ada".into(),
        tax_ids: vec![],
        roles: vec![],
        contact: None,
        bank_accounts: vec![],
    };
    let books = owner.set_up(Party::Person(person), configuration).unwrap();
    owner.start_sync(&books, &relay, None, Some("Laptop")).unwrap();

    // A tax adviser may read, a bookkeeper may write.
    let mut adviser = device(&adviser_dir, "adviser");
    adviser.join(&owner.invite(&books, Rights::Read, None).unwrap(), Some("Steuerberaterin")).unwrap();
    let mut bookkeeper = device(&bookkeeper_dir, "bookkeeper");
    bookkeeper.join(&owner.invite(&books, Rights::Write, None).unwrap(), Some("Buchhalter")).unwrap();
    assert_eq!(owner.sync(&books).unwrap().added.len(), 2);
    adviser.sync(&books).unwrap();
    bookkeeper.sync(&books).unwrap();
    assert_eq!(adviser.sync_rights(&books).unwrap(), Some(Rights::Read));
    let close = |to: &str| spezado_core::Command::Close {
        owner: ada.clone(),
        to: to.parse().unwrap(),
        software: Default::default(),
    };
    assert!(matches!(adviser.execute(&books, close("2026-01-31")), Err(spezado_service::AppError::ReadOnly(_))));
    assert!(adviser.invite(&books, Rights::Read, None).is_err(), "only who manages invites");
    bookkeeper.execute(&books, close("2026-01-31")).unwrap();
    bookkeeper.sync(&books).unwrap();
    assert_eq!(owner.sync(&books).unwrap().received, 1);

    // An auditor reads until a day, which everyone sees; a day that is over lets nobody in.
    let auditor_dir = Scratch::new("auditor");
    let mut auditor = device(&auditor_dir, "auditor");
    assert!(owner.invite(&books, Rights::Read, Some("2026-01-31".parse().unwrap())).is_err());
    let last = Some("2099-03-31".parse().unwrap());
    auditor.join(&owner.invite(&books, Rights::Read, last).unwrap(), Some("Prüferin")).unwrap();
    let report = owner.sync(&books).unwrap();
    assert_eq!((report.added.len(), report.expired), (1, 0));
    auditor.sync(&books).unwrap();
    for device in [&owner, &auditor] {
        let members = device.sync_members(&books).unwrap();
        assert_eq!(members.iter().filter(|m| m.until == last).count(), 1);
        assert_eq!(members.iter().filter(|m| m.until.is_some()).count(), 1);
    }
    owner.remove_member(&books, "Prüferin").unwrap();
    assert!(auditor.sync(&books).is_err(), "removed");

    // A device removed before it ever synchronised learns it, too.
    let latecomer_dir = Scratch::new("latecomer");
    let mut latecomer = device(&latecomer_dir, "latecomer");
    latecomer.join(&owner.invite(&books, Rights::Read, None).unwrap(), Some("Aushilfe")).unwrap();
    owner.sync(&books).unwrap();
    owner.remove_member(&books, "Aushilfe").unwrap();
    assert!(latecomer.sync(&books).is_err(), "removed, not waiting");

    // The adviser is removed: the key changes, and nothing new reaches her.
    assert_eq!(owner.remove_member(&books, "Steuerberaterin").unwrap(), "Steuerberaterin");
    assert!(owner.remove_member(&books, "Laptop").is_err(), "not itself");
    owner.execute(&books, close("2026-02-28")).unwrap();
    owner.sync(&books).unwrap();
    assert!(adviser.sync(&books).is_err(), "removed");
    assert_eq!(bookkeeper.sync(&books).unwrap().received, 1, "the others read on with the new key");
    assert_eq!(events(&bookkeeper, &books), events(&owner, &books));
    let rights: Vec<_> = owner.sync_members(&books).unwrap().into_iter().map(|m| (m.name, m.rights)).collect();
    assert!(rights.contains(&("Buchhalter".into(), Rights::Write)), "{rights:?}");
}

/// Books both devices have already, from before they were in a space – as after an update of two devices that were
/// synchronised by spezado 0.3 –: one shares them, the other joins, and what only it had goes along.
#[test]
fn books_that_are_on_both_devices_already_are_joined() {
    let (old_dir, one_dir, two_dir) = (Scratch::new("old"), Scratch::new("one"), Scratch::new("two"));
    let mut old = device(&old_dir, "laptop");
    let ada: librotenado::PartyId = new_id();
    let configuration = serde_json::from_value(serde_json::json!({
        "owner": ada.as_str(), "from": "2026-01-01", "currency": "EUR", "year_start": 1, "chart": "de-skr03",
        "accounting": "de-cash-basis", "vat": {"scheme": "de-regular", "basis": "cash", "period": "quarter"},
    }))
    .unwrap();
    let person = Person {
        id: ada.clone(),
        name: "Ada".into(),
        tax_ids: vec![],
        roles: vec![],
        contact: None,
        bank_accounts: vec![],
    };
    let books = old.set_up(Party::Person(person), configuration).unwrap();
    let before = old.export(&books).unwrap();
    let close = |to: &str| spezado_core::Command::Close {
        owner: ada.clone(),
        to: to.parse().unwrap(),
        software: Default::default(),
    };
    old.execute(&books, close("2026-01-31")).unwrap();

    let (mut one, mut two) = (device(&one_dir, "laptop-2"), device(&two_dir, "phone-2"));
    one.import(&before).unwrap();
    two.import(&old.export(&books).unwrap()).unwrap();
    assert_eq!(two.import(&before).unwrap().1, 0, "nothing twice");
    one.start_sync(&books, &kernoid_relay::testing::start(DOMAIN.scheme), None, None).unwrap();
    two.join(&one.invite(&books, Rights::Manage, None).unwrap(), None).unwrap();
    // While it waits, its own copy stays readable.
    assert!(two.sync(&books).unwrap().waiting);
    assert_eq!(events(&two, &books), events(&old, &books));
    one.sync(&books).unwrap();
    two.sync(&books).unwrap();
    one.sync(&books).unwrap();
    assert_eq!(events(&one, &books), events(&old, &books), "what only the other had came along");
    assert_eq!(events(&two, &books), events(&old, &books));
    two.execute(&books, close("2026-02-28")).unwrap();
    two.sync(&books).unwrap();
    assert_eq!(one.sync(&books).unwrap().received, 1);
    drop(two);
    let two = Workspace::open(&two_dir.0).unwrap();
    assert_eq!(events(&two, &books), events(&one, &books));
}
