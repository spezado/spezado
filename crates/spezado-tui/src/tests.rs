// SPDX-License-Identifier: AGPL-3.0-or-later
//! The interface driven by keys, drawn on a test terminal.

use std::{fs, path::PathBuf};

use ratatui::{
    Terminal,
    backend::TestBackend,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
};
use spezado_service::Workspace;
use spezado_store::DOMAIN;

use crate::{
    App, Lang,
    app::{Mode, Tab},
    view,
};

/// A temporary directory, removed when dropped.
struct Scratch(PathBuf);

/// The days the tests of what depends on the year run on: in 2026, around the turn of the year, and in 2027. The clock of
/// the machine is never asked, so that a new year breaks none of them.
const DAYS: [&str; 4] = ["2026-11-15", "2026-12-31", "2027-01-01", "2027-02-15"];

impl Scratch {
    fn new(name: &str) -> Self {
        Self::on(name, DAYS[0])
    }

    /// The same with `day` as today.
    fn on(name: &str, day: &str) -> Self {
        spezado_service::testing::set_today(Some(day.parse().unwrap()));
        let path = std::env::temp_dir().join(format!("spezado-tui-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn press(app: &mut App, code: KeyCode) {
    app.handle(KeyEvent::from(code));
}

fn type_in(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

/// What the screen shows, as text.
fn screen(app: &App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    terminal
        .draw(|frame| {
            view::draw(frame, app);
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    let width = buffer.area.width as usize;
    buffer.content().chunks(width).map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>() + "\n").collect()
}

/// Sets up Ada's books through the form shown on first start: name typed, everything else as offered.
fn set_up(app: &mut App) {
    assert!(matches!(app.mode, Mode::Form(..)), "the set-up form on first start");
    type_in(app, "Ada Beispiel");
    for _ in 0..9 {
        press(app, KeyCode::Enter);
    }
    assert!(app.books.is_some(), "{:?}", app.status);
}

#[test]
fn a_freelancer_sets_up_books_and_books_a_receipt() {
    let scratch = Scratch::new("book");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    assert!(screen(&app).contains("Bücher einrichten"));
    set_up(&mut app);
    let shown = screen(&app);
    assert!(shown.contains("Ada Beispiel") && shown.contains("SKR 03") && shown.contains("Übersicht"), "{shown}");

    // Office paper for 119,00 €, input VAT 19 %, paid from the bank.
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Enter); // today
    type_in(&mut app, "Papier");
    press(&mut app, KeyCode::Enter);
    type_in(&mut app, "büro");
    assert!(screen(&app).contains("Bürobedarf"), "accounts are offered by name");
    press(&mut app, KeyCode::Enter); // takes the account; the tax code follows its kind
    press(&mut app, KeyCode::Enter);
    type_in(&mut app, "119,00");
    for _ in 0..3 {
        press(&mut app, KeyCode::Enter);
    }
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    assert_eq!(app.view.journal.len(), 1);
    let postings: Vec<i128> = app.view.journal[0].booking.postings.iter().map(|p| p.amount.base_units()).collect();
    assert_eq!(postings, [10_000, 1_900, -11_900]);

    press(&mut app, KeyCode::Char('2'));
    let shown = screen(&app);
    assert!(
        shown.contains("Papier") && shown.contains("119,00") && shown.contains("Abziehbare Vorsteuer 19 %"),
        "{shown}"
    );

    // And in English.
    press(&mut app, KeyCode::Char('s'));
    let shown = screen(&app);
    assert!(shown.contains("Journal") && shown.contains("119.00") && shown.contains("Office supplies"), "{shown}");
    assert_eq!(app.workspace.language().unwrap().as_deref(), Some("en"));
}

#[test]
fn a_booking_is_reversed_and_the_vat_return_shows_it() {
    for day in DAYS {
        reversed_on(day);
    }
}

fn reversed_on(day: &str) {
    let scratch = Scratch::on("reverse", day);
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::En);
    set_up(&mut app);
    // A sale in lines, then the same as a gross amount.
    press(&mut app, KeyCode::Char('z'));
    press(&mut app, KeyCode::Enter);
    type_in(&mut app, "Invoice 1");
    press(&mut app, KeyCode::Enter);
    type_in(&mut app, "1200=1,190.00 8400=-1000@de-out-19 1776=-190@de-out-19");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    press(&mut app, KeyCode::Char('2'));
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Enter); // today
    type_in(&mut app, "typo");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.view.journal.len(), 2, "{:?}", app.status);
    assert!(screen(&app).contains("reversed"));
    assert!(app.view.issues.is_empty(), "{:?}", app.view.issues);

    // The reports of the year: four advance returns, the annual return, the Anlage EÜR and AVEÜR, the income tax, the Anlage S.
    press(&mut app, KeyCode::Char('6'));
    assert_eq!(app.view.reports.len(), 9, "{:?}", app.view.reports);
    // In 2027 the last four have no rules yet: they are listed and say so, and open no figures.
    let missing: Vec<usize> =
        app.view.reports.iter().enumerate().filter(|(_, r)| r.missing).map(|(row, _)| row).collect();
    assert_eq!(missing.len(), if day.starts_with("2026") { 0 } else { 4 }, "{:?}", app.view.reports);
    if let Some(row) = missing.first() {
        assert!(screen(&app).contains("does not have the rules of the year"), "{}", screen(&app));
        app.selected[5] = *row;
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Normal));
        assert!(app.status.as_ref().is_some_and(|(error, text)| *error && text.contains("2027")), "{:?}", app.status);
    }
    let quarter = (
        crate::app::App::rows(&app),
        app.view.reports.iter().position(|r| r.from <= spezado_service::today() && spezado_service::today() <= r.to),
    );
    app.selected[5] = quarter.1.unwrap_or(0);
    press(&mut app, KeyCode::Enter);
    let shown = screen(&app);
    assert!(shown.contains("Draft") && shown.contains("spezado-law-de") && shown.contains("p prepare"), "{shown}");

    // Prepared as a filing – with nothing to report, after the reversal –, listed after the reports.
    press(&mut app, KeyCode::Char('p'));
    assert!(matches!(app.mode, Mode::Figures(_)), "{:?}", app.status);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.tab, Tab::Reports);
    assert_eq!(app.view.filings.len(), 1, "{:?}", app.status);
    assert!(app.view.filings[0].filing.content[0].fields.is_empty());
    assert!(screen(&app).contains("Filing de-ustva"), "{}", screen(&app));
    // Submitting asks: a test, or for real; without an adapter, nothing goes out.
    app.selected[5] = app.view.reports.len();
    press(&mut app, KeyCode::Enter);
    assert!(screen(&app).contains("Submit filing"), "{}", screen(&app));
    press(&mut app, KeyCode::Enter);
    assert!(app.status.as_ref().is_some_and(|(_, text)| text.contains("no adapter set for DE")), "{:?}", app.status);
    // The books read back with the filing in them.
    drop(app);
    let reopened = Workspace::open(&scratch.0).unwrap();
    assert_eq!(reopened.filings(reopened.books().keys().next().unwrap()).unwrap().len(), 1);
}

#[test]
fn an_e_invoice_is_read_into_a_proposal_and_booked() {
    let scratch = Scratch::new("invoice");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    set_up(&mut app);
    let invoice =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spezado-service/tests/data/01.01a-INVOICE_ubl.xml");
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('i'));
    type_in(&mut app, invoice.to_str().unwrap());
    for _ in 0..3 {
        press(&mut app, KeyCode::Enter);
    }
    assert!(matches!(app.mode, Mode::Proposal(_)), "{:?}", app.status);
    assert!(screen(&app).contains("Buchungsvorschlag"));
    // Date, text, and the contact: a new one from the invoice, as no contact matches yet.
    assert!(screen(&app).contains("neuer Kontakt: [Seller name]"), "{}", screen(&app));
    for _ in 0..3 {
        press(&mut app, KeyCode::Enter);
    }
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    assert_eq!((app.view.documents.len(), app.view.journal.len()), (1, 1));
    // The seller is a supplier now, and the document names it.
    assert_eq!(app.view.contacts.len(), 1);
    assert!(app.view.contacts[0].supplier);
    let seller = app.view.documents[0].1.invoice.as_ref().unwrap().seller.party.clone();
    assert_eq!(seller.map(|p| p.to_string()), Some(app.view.contacts[0].id.clone()));
    assert_eq!(app.view.journal[0].booking.documents, [app.view.documents[0].1.id.clone()]);
    assert!(screen(&app).contains("123456XX"));
}

#[test]
fn a_photo_of_a_receipt_is_proposed_booked_and_found() {
    let scratch = Scratch::new("receipt");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    workspace.read_receipts_in(spezado_service::ReadIn::ThisProcess);
    let mut app = App::new(&mut workspace, Lang::De);
    set_up(&mut app);
    press(&mut app, KeyCode::Char('4'));
    press(&mut app, KeyCode::Char('i'));
    type_in(&mut app, concat!(env!("CARGO_MANIFEST_DIR"), "/../spezado-receipts/tests/data/receipt.jpg"));
    for _ in 0..3 {
        press(&mut app, KeyCode::Enter);
    }
    let shown = screen(&app);
    assert!(shown.contains("04.11.2026") && shown.contains("Sonnenkorn") && shown.contains("Aus dem Text"), "{shown}");
    for _ in 0..4 {
        press(&mut app, KeyCode::Enter);
    }
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    let postings = app.view.journal[0].booking.postings.iter().map(|p| p.amount.base_units());
    assert_eq!(postings.collect::<Vec<_>>(), [328, 62, 793, 56, -1_239]);
    for (words, count) in [("currywurst", 0), ("laugenbrezel", 1)] {
        press(&mut app, KeyCode::Char('/'));
        for _ in 0..12 {
            press(&mut app, KeyCode::Backspace);
        }
        type_in(&mut app, words);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.view.listed.len(), count, "{words}: {:?}", app.status);
    }
}

#[test]
fn contacts_are_kept_and_changed() {
    let scratch = Scratch::new("contacts");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    set_up(&mut app);
    press(&mut app, KeyCode::Char('9'));
    assert!(screen(&app).contains("Noch keine Kontakte"));
    press(&mut app, KeyCode::Char('k'));
    type_in(&mut app, "Kunde A GmbH");
    for _ in 0..14 {
        press(&mut app, KeyCode::Enter);
    }
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    assert_eq!(app.view.contacts.len(), 1);
    assert_eq!(app.view.contacts[0].number.as_deref(), Some("10001"));
    assert!(screen(&app).contains("Kunde A GmbH"));
    // Opened again: a supplier, too.
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Left);
    for _ in 0..13 {
        press(&mut app, KeyCode::Enter);
    }
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    let contact = &app.view.contacts[0];
    assert_eq!((contact.customer, contact.supplier, contact.number.as_deref()), (true, true, Some("10001")));
}

#[test]
fn an_employee_is_hired_and_paid_in_the_terminal() {
    for day in DAYS {
        hired_on(day);
    }
}

fn hired_on(day: &str) {
    let scratch = Scratch::on("payroll", day);
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    set_up(&mut app);
    press(&mut app, KeyCode::Char('0'));
    assert!(screen(&app).contains("Keine Lohnabrechnungen"), "{}", screen(&app));
    // A new employee: name, start, class, church, insurer, groups, person group, additional rate.
    press(&mut app, KeyCode::Char('b'));
    type_in(&mut app, "Erika Muster");
    for _ in 0..4 {
        press(&mut app, KeyCode::Enter);
    }
    type_in(&mut app, "12345678");
    for _ in 0..4 {
        press(&mut app, KeyCode::Enter);
    }
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    assert_eq!(app.view.employments.len(), 1);
    // A payslip of this month with 3,000: recorded and booked, shown with its figures.
    press(&mut app, KeyCode::Char('a'));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    type_in(&mut app, "3000");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    assert_eq!(app.view.payslips.len(), 1, "{:?}", app.status);
    assert!(screen(&app).contains("Erika Muster"));
    // The wage tax of 2027 is computed by the rules of 2026, and says so.
    let provisional = day.starts_with("2027");
    assert_eq!(
        app.status.as_ref().is_some_and(|(_, text)| text.contains("vorläufig")),
        provisional,
        "{:?}",
        app.status
    );
    press(&mut app, KeyCode::Enter);
    assert!(screen(&app).contains("wage_tax"), "{}", screen(&app));
    assert_eq!(screen(&app).contains("vorläufig"), provisional, "{}", screen(&app));
}

#[test]
fn a_period_is_closed_and_the_data_transfer_written() {
    let scratch = Scratch::new("close");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    set_up(&mut app);
    press(&mut app, KeyCode::Char('8'));
    press(&mut app, KeyCode::Char('c'));
    press(&mut app, KeyCode::Enter);
    assert!(app.view.closed.is_some(), "{:?}", app.status);
    press(&mut app, KeyCode::Char('g'));
    for _ in 0..10 {
        press(&mut app, KeyCode::Backspace);
    }
    type_in(&mut app, scratch.0.join("gobd").to_str().unwrap());
    for _ in 0..3 {
        press(&mut app, KeyCode::Enter);
    }
    assert!(scratch.0.join("gobd/index.xml").exists(), "{:?}", app.status);
    assert!(screen(&app).contains("Festgeschrieben bis"));
}

#[test]
fn amounts_and_dates_in_both_languages() {
    let eur = "EUR".parse().unwrap();
    let money = |units| librotenado::Money::new(units, "EUR".parse().unwrap()).unwrap();
    assert_eq!(Lang::De.amount(&money(12_345_678)), "123.456,78");
    assert_eq!(Lang::En.amount(&money(-12_345_678)), "-123,456.78");
    assert_eq!(Lang::De.parse_amount("1.234,5", &eur).unwrap().base_units(), 123_450);
    assert_eq!(Lang::De.parse_amount("12.40", &eur).unwrap().base_units(), 1_240);
    assert_eq!(Lang::En.parse_amount("1,234.50", &eur).unwrap().base_units(), 123_450);
    let date = "2026-10-29".parse().unwrap();
    assert_eq!((Lang::De.date(date), Lang::En.date(date)), ("29.10.2026".into(), "2026-10-29".into()));
    assert_eq!(Lang::De.parse_date("29.10.", 2026), Some(date));
    assert_eq!(Lang::De.parse_date("2026-10-29", 2000), Some(date));
}

#[test]
#[ignore = "prints the screens, for looking at them"]
fn print_screens() {
    let scratch = Scratch::new("print");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    set_up(&mut app);
    for (text, account, gross) in
        [("Papier", "4930", "119,00"), ("Telefon Oktober", "4920", "59,50"), ("Honorar Kunde A", "8400", "2.380,00")]
    {
        press(&mut app, KeyCode::Char('n'));
        press(&mut app, KeyCode::Enter);
        type_in(&mut app, text);
        press(&mut app, KeyCode::Enter);
        type_in(&mut app, account);
        press(&mut app, KeyCode::Enter);
        type_in(&mut app, gross);
        press(&mut app, KeyCode::Enter);
        let tax = if account == "8400" { 3 } else { 1 };
        for _ in 0..tax {
            press(&mut app, KeyCode::Right);
        }
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Enter);
    }
    println!("{}", screen(&app));
    press(&mut app, KeyCode::Char('2'));
    println!("{}", screen(&app));
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    type_in(&mut app, "reise");
    println!("{}", screen(&app));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spezado-service/tests/data");
    press(&mut app, KeyCode::Char('3'));
    for file in ["statement-001.08.xml", "statement.mt940"] {
        press(&mut app, KeyCode::Char('i'));
        type_in(&mut app, data.join(file).to_str().unwrap());
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Enter);
    }
    println!("{}", screen(&app));
}

/// Draws the screen, then clicks on the first place that shows `text`, as a terminal reports it.
fn click(app: &mut App, text: &str) {
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    let mut hits = view::Hits::default();
    terminal.draw(|frame| hits = view::draw(frame, app)).unwrap();
    app.hits = hits;
    let buffer = terminal.backend().buffer();
    let width = buffer.area.width as usize;
    let rows: Vec<Vec<&str>> =
        buffer.content().chunks(width).map(|row| row.iter().map(|c| c.symbol()).collect()).collect();
    let found = rows.iter().enumerate().find_map(|(y, row)| {
        let line: String = row.concat();
        let byte = line.find(text)?;
        Some((line[..byte].chars().count() as u16, y as u16))
    });
    let (column, row) = found.unwrap_or_else(|| panic!("{text:?} is not on the screen:\n{}", screen(app)));
    let kind = MouseEventKind::Down(MouseButton::Left);
    app.handle_mouse(MouseEvent { kind, column: column + 1, row, modifiers: KeyModifiers::NONE });
}

fn scroll(app: &mut App, kind: MouseEventKind) {
    app.handle_mouse(MouseEvent { kind, column: 10, row: 10, modifiers: KeyModifiers::NONE });
}

#[test]
fn everything_can_be_clicked() {
    for day in DAYS {
        clicked_on(day);
    }
}

fn clicked_on(day: &str) {
    let scratch = Scratch::on("mouse", day);
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    // While the set-up form is open, the tabs wait.
    click(&mut app, "2 Journal");
    assert!(matches!(app.mode, Mode::Form(..)) && app.tab == Tab::Overview);
    // Setting up: click into the name, choose SKR 04 by clicking the choice, confirm by the button.
    click(&mut app, "Name");
    type_in(&mut app, "Ada");
    click(&mut app, "‹ SKR 03 ›");
    assert!(screen(&app).contains("‹ SKR 04 ›"));
    click(&mut app, "↵ übernehmen");
    assert!(app.books.is_some(), "{:?}", app.status);

    click(&mut app, "2 Journal");
    assert_eq!(app.tab, Tab::Journal);
    click(&mut app, "n neu");
    click(&mut app, "Konto");
    type_in(&mut app, "telefon");
    click(&mut app, "6805 Telefon");
    click(&mut app, "Brutto");
    type_in(&mut app, "59,50");
    click(&mut app, "↵ übernehmen");
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    let postings: Vec<i128> = app.view.journal[0].booking.postings.iter().map(|p| p.amount.base_units()).collect();
    assert_eq!(postings, [5_000, 950, -5_950], "the tax code followed the account clicked");

    // Rows: a click selects, a second opens; the wheel moves.
    let first = format!("Umsatzsteuer-Voranmeldung  01.01.{}", &day[..4]);
    click(&mut app, "6 Berichte");
    scroll(&mut app, MouseEventKind::ScrollDown);
    assert_eq!(app.selected[5], 1);
    click(&mut app, &first);
    assert_eq!(app.selected[5], 0);
    click(&mut app, &first);
    assert!(matches!(app.mode, Mode::Figures(_)));
    click(&mut app, "Esc zurück");
    assert!(matches!(app.mode, Mode::Normal));

    // The mouse can be switched off.
    click(&mut app, "m Maus aus");
    assert!(!app.mouse);
    assert!(screen(&app).contains("m Maus an"));
    let kind = MouseEventKind::Down(MouseButton::Left);
    app.handle_mouse(MouseEvent { kind, column: 20, row: 1, modifiers: KeyModifiers::NONE });
    assert_eq!(app.tab, Tab::Reports, "no clicks while the mouse is off");
    press(&mut app, KeyCode::Char('m'));
    assert!(app.mouse);
}

#[test]
fn bank_entries_are_read_booked_and_proposed() {
    let scratch = Scratch::new("bank");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    set_up(&mut app);
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spezado-service/tests/data");
    press(&mut app, KeyCode::Char('3'));
    assert!(screen(&app).contains("Keine offenen Umsätze"));
    press(&mut app, KeyCode::Char('i'));
    type_in(&mut app, data.join("statement-001.08.xml").to_str().unwrap());
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.view.open_entries.len(), 3, "{:?}", app.status);
    assert!(screen(&app).contains("Telefon AG – Kundennummer 123 Oktober"));
    assert!(screen(&app).contains("Offene Bankumsätze") || app.tab == Tab::Bank);

    // The telephone, booked by hand on 4920 with input VAT.
    app.selected[2] = 1;
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    type_in(&mut app, "4920");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Right); // de-in-19
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    assert_eq!(app.view.open_entries.len(), 2);

    // January brings the telephone again – proposed as before, booked with the others' proposals.
    press(&mut app, KeyCode::Char('i'));
    type_in(&mut app, data.join("statement.mt940").to_str().unwrap());
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(screen(&app).contains("wie zuletzt"), "{}", screen(&app));
    let before = app.view.open_entries.len();
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.view.open_entries.len(), before - 1, "{:?}", app.status);

    // Fetching from the bank waits for the registration.
    press(&mut app, KeyCode::Char('f'));
    assert!(app.status.as_ref().is_some_and(|(error, text)| *error && text.contains("FinTS")), "{:?}", app.status);
}

#[test]
fn opening_balances_are_booked_on_the_accounts_tab() {
    let scratch = Scratch::new("opening");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    set_up(&mut app);
    press(&mut app, KeyCode::Char('5'));
    assert_eq!(app.tab, Tab::Accounts);
    press(&mut app, KeyCode::Char('o'));
    assert!(screen(&app).contains("Anfangsbestände"));
    press(&mut app, KeyCode::Enter); // the first day of the books
    type_in(&mut app, "1200=3.160,50 1000=200");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    let shown = screen(&app);
    assert!(shown.contains("3.160,50") && shown.contains("200,00"), "{shown}");
    assert!(app.view.issues.is_empty(), "{:?}", app.view.issues);
}

#[test]
fn deadlines_are_changed_on_the_overview() {
    let scratch = Scratch::new("deadlines");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    set_up(&mut app);
    assert_eq!(app.tab, Tab::Overview);
    press(&mut app, KeyCode::Char('d'));
    assert!(screen(&app).contains("Fristen ändern"));
    press(&mut app, KeyCode::Enter); // from today
    press(&mut app, KeyCode::Right); // the first state
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Right); // extended
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    let (books, owner) = (app.books.clone().unwrap(), app.owner.clone().unwrap());
    let set = app.workspace.get(&books).unwrap();
    let configuration = set.events().configuration(&owner, spezado_service::today()).cloned().unwrap();
    assert!(configuration.region.is_some() && configuration.vat.unwrap().extended);
}

#[test]
fn an_invoice_is_written_in_the_terminal() {
    let scratch = Scratch::new("writing");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    set_up(&mut app);
    press(&mut app, KeyCode::Char('4'));
    assert_eq!(app.tab, Tab::Documents);
    // Without the seller's details, the form for them comes first.
    press(&mut app, KeyCode::Char('r'));
    assert!(screen(&app).contains("Absender auf Rechnungen"));
    press(&mut app, KeyCode::Enter); // the name of the books' owner
    for text in ["Musterweg 1", "10115", "Berlin"] {
        type_in(&mut app, text);
        press(&mut app, KeyCode::Enter);
    }
    press(&mut app, KeyCode::Enter); // DE
    type_in(&mut app, "DE123456789");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter); // no tax number
    for text in ["Ada Beispiel", "+49 30 1234567", "ada@example.org", "DE02120300000000202051"] {
        type_in(&mut app, text);
        press(&mut app, KeyCode::Enter);
    }
    press(&mut app, KeyCode::Enter); // 14 days
    press(&mut app, KeyCode::Enter); // RE-
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    // A customer, then the invoice.
    press(&mut app, KeyCode::Char('k'));
    for text in ["Kunde A GmbH", "Hauptstraße 5", "80331", "München"] {
        type_in(&mut app, text);
        press(&mut app, KeyCode::Enter);
    }
    press(&mut app, KeyCode::Enter); // DE
    type_in(&mut app, "rechnung@kunde-a.example");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Enter); // the customer
    press(&mut app, KeyCode::Enter); // today
    type_in(&mut app, "Beratung");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Backspace);
    type_in(&mut app, "2,5");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter); // hours
    type_in(&mut app, "80,00");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter); // 19 %
    press(&mut app, KeyCode::Right); // ZUGFeRD
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.status);
    let shown = screen(&app);
    assert!(shown.contains("RE-"), "{shown}");
    assert_eq!(app.view.documents.len(), 1);
    let (_, document) = &app.view.documents[0];
    assert_eq!(document.original.media_type, "application/pdf");
}

#[test]
fn synchronisation_is_set_up_on_the_overview() {
    let (scratch, relay) = (Scratch::new("sync"), kernoid_relay::testing::start(DOMAIN.scheme));
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    set_up(&mut app);
    assert!(screen(&app).contains("nur auf diesem Gerät"));
    press(&mut app, KeyCode::Char('y'));
    assert!(screen(&app).contains("Synchronisation einrichten"));
    for _ in 0.."https://".len() {
        press(&mut app, KeyCode::Backspace);
    }
    type_in(&mut app, &relay);
    press(&mut app, KeyCode::Enter);
    type_in(&mut app, "Laptop");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Notice(crate::i18n::Text::RecoveryCode, _)), "{:?}", app.status);
    press(&mut app, KeyCode::Esc);
    assert!(screen(&app).contains(&relay));
    press(&mut app, KeyCode::Char('v'));
    let Mode::Notice(crate::i18n::Text::Invitation, lines) = &app.mode else { panic!("{:?}", app.status) };
    assert!(lines[0].contains("#streams="));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('y'));
    assert!(
        app.status.as_ref().is_some_and(|(error, text)| !error && text.starts_with("Synchronisiert")),
        "{:?}",
        app.status
    );
}

/// As long as entries are dated too far ahead, every tab says so.
#[test]
fn entries_dated_ahead_are_told_of_on_every_tab() {
    let scratch = Scratch::new("ahead");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let mut app = App::new(&mut workspace, Lang::De);
    set_up(&mut app);
    assert!(!screen(&app).contains("Datum in der Zukunft"));
    let held = |until: Option<&str>| spezado_service::HeldBack {
        device: "phone".parse().unwrap(),
        name: "Phone".into(),
        events: 3,
        until: until.map(|day| day.parse().unwrap()),
    };
    app.view.held_back = vec![held(Some("2028-01-31")), held(None)];
    for tab in Tab::ALL {
        app.tab = tab;
        let shown = screen(&app);
        for text in [
            "3 Einträge mit Datum in der Zukunft: Phone 31.01.2028",
            "nach dem Jahr 9999",
            "Meldungen nur mit Bestätigung",
        ] {
            assert!(shown.contains(text), "{text}: {shown}");
        }
    }
}

/// Writes an entry into books as if the clock of this device went a year fast, and synchronises them through a relay.
fn one_entry_a_year_ahead(directory: &std::path::Path, books: &librotenado::BooksId) -> Workspace {
    use librotenado::{Chart, Event, Hlc};
    let mut store = spezado_store::Store::open(directory, spezado_service::KeyPlace::Workspace).unwrap();
    let device = store.device().clone();
    let mut set = spezado_core::Books::from_events(store.load(books).unwrap().events);
    let person = serde_json::from_value(
        serde_json::json!({"id": spezado_service::new_id::<librotenado::PartyId>().as_str(), "name": "Bob"}),
    );
    let payload = set.decide(spezado_core::Command::DescribePerson(person.unwrap()), &Chart::v0_1()).unwrap();
    let (seq, prev) = set.events().chain_head(&device);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let time = Hlc { wall_ms: now + 365 * 24 * 60 * 60 * 1000, counter: 0, device };
    let (hash, _) = set.insert(Event { time, seq, prev, payload });
    store.append(&[(books.clone(), set.events().canonical(&hash).unwrap().to_vec())], None).unwrap();
    drop(store);
    let mut workspace = Workspace::open(directory).unwrap();
    let relay = kernoid_relay::testing::start(spezado_store::DOMAIN.scheme);
    workspace.start_sync(books, &relay, None, Some("Laptop")).unwrap();
    workspace
}

#[test]
fn a_filing_is_sent_only_after_confirming_what_is_dated_ahead() {
    let scratch = Scratch::new("confirm");
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let owner: librotenado::PartyId = spezado_service::new_id();
    let person = serde_json::from_value(serde_json::json!({"id": owner.as_str(), "name": "Ada"})).unwrap();
    let configuration = serde_json::from_value(serde_json::json!({
        "owner": owner.as_str(), "from": "2026-01-01", "currency": "EUR", "year_start": 1, "chart": "de-skr03",
        "accounting": "de-cash-basis", "vat": {"scheme": "de-regular", "basis": "cash", "period": "quarter"},
    }))
    .unwrap();
    let books = workspace.set_up(spezado_service::Party::Person(person), configuration).unwrap();
    drop(workspace);
    let mut workspace = one_entry_a_year_ahead(&scratch.0, &books);
    // Nobody listens there: what is confirmed gets as far as the adapter.
    workspace.set_adapter("DE".parse().unwrap(), "http://127.0.0.1:9", "a-token").unwrap();
    let (from, to) = ("2026-01-01".parse().unwrap(), "2026-03-31".parse().unwrap());
    let filing = workspace.prepare_filing(&books, &owner, "de-ustva", from, to).unwrap();

    let mut app = App::new(&mut workspace, Lang::De);
    app.tab = Tab::Reports;
    app.selected[Tab::Reports.index()] = app.view.reports.len();
    press(&mut app, KeyCode::Enter);
    let shown = screen(&app);
    for text in ["1 Einträge mit Datum in der Zukunft: Laptop", "Trotzdem senden", "nein"] {
        assert!(shown.contains(text), "{text}: {shown}");
    }
    press(&mut app, KeyCode::Right); // for real
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter); // but not confirmed
    assert!(screen(&app).contains("nicht gesendet"), "{:?}", app.status);
    assert!(app.workspace.confirmations(&books, &filing.id).unwrap().is_empty());
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter);
    assert!(screen(&app).contains("127.0.0.1:9"), "{:?}", app.status);
    assert_eq!(app.workspace.confirmations(&books, &filing.id).unwrap().len(), 1, "kept before it was sent");
}
