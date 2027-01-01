// SPDX-License-Identifier: AGPL-3.0-or-later
//! The turn of the year: what 2026 and 2027 have rules for is computed by those of the year, and what a year has none for
//! is named and refused – never computed by those of another.

use std::{fs, path::PathBuf};

use librotenado::payroll::{GermanEmployment, PayItem, PayItemKind};
use librotenado::{BooksId, Date, Money, Organisation, PartyId, Person};
use spezado_core::{Command, Issue};
use spezado_service::{AppError, NewEmployment, Party, SimpleEntry, Workspace, is_provisional, new_id};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("spezado-years-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

fn year(year: u16) -> (Date, Date) {
    (Date::new(year, 1, 1).unwrap(), Date::new(year, 12, 31).unwrap())
}

fn eur(units: i128) -> Money {
    Money::new(units, "EUR".parse().unwrap()).unwrap()
}

/// Books from 2026 on, with VAT per quarter and trade tax at 250 %, which 2026 allows and 2027 does not.
fn set_up(scratch: &Scratch, gmbh: bool) -> (Workspace, BooksId, PartyId) {
    let mut workspace =
        Workspace::create_with(&scratch.0, "laptop".parse().unwrap(), spezado_service::KeyPlace::Workspace).unwrap();
    let owner: PartyId = new_id();
    let configuration = serde_json::from_value(serde_json::json!({
        "owner": owner.as_str(), "from": "2026-01-01", "currency": "EUR", "year_start": 1, "chart": "de-skr03",
        "accounting": if gmbh { "de-double-entry" } else { "de-cash-basis" }, "region": "DE-NW",
        "vat": {"scheme": "de-regular", "basis": "accrual", "period": "quarter"}, "trade_tax_multiplier": 250,
    }))
    .unwrap();
    let party = if gmbh {
        let organisation: Organisation = serde_json::from_value(serde_json::json!({
            "id": owner.as_str(), "name": "Beispiel GmbH", "legal_form": "de-gmbh", "country": "DE",
        }))
        .unwrap();
        Party::Organisation(organisation)
    } else {
        let person: Person = serde_json::from_value(serde_json::json!({"id": owner.as_str(), "name": "Ada"})).unwrap();
        Party::Person(person)
    };
    let books = workspace.set_up(party, configuration).unwrap();
    (workspace, books, owner)
}

/// A sale at 19 % on a day, paid by the bank.
fn sell(workspace: &mut Workspace, books: &BooksId, owner: &PartyId, date: Date, gross: i128) {
    let standard = workspace.standard_accounts(books, owner, date).unwrap();
    let entry = SimpleEntry {
        attributed: None,
        owner: owner.clone(),
        date,
        text: "sale".into(),
        account: standard.sales,
        gross: eur(gross),
        tax: Some("de-out-19".parse().unwrap()),
        payment: standard.bank,
        documents: vec![],
    };
    let booking = workspace.simple_booking(books, &entry).unwrap();
    workspace.execute(books, Command::Book(booking)).unwrap();
}

#[test]
fn a_vat_return_on_each_side_of_the_turn_of_the_year() {
    let scratch = Scratch::new("vat");
    let (mut workspace, books, ada) = set_up(&scratch, false);
    sell(&mut workspace, &books, &ada, day("2026-12-31"), 11_900);
    sell(&mut workspace, &books, &ada, day("2027-01-01"), 23_800);
    let base =
        |from: &str, to: &str| workspace.report(&books, &ada, "de-ustva", day(from), day(to)).unwrap().fields["81"];
    assert_eq!(base("2026-10-01", "2026-12-31"), 10_000);
    assert_eq!(base("2027-01-01", "2027-03-31"), 20_000);
    for of in [2026, 2027] {
        let (from, to) = year(of);
        assert!(workspace.report(&books, &ada, "de-ust", from, to).is_ok());
        assert!(workspace.report(&books, &ada, "de-zm", from, to).is_ok());
    }
    let filing = workspace.prepare_filing(&books, &ada, "de-ustva", day("2027-01-01"), day("2027-03-31"));
    assert!(filing.is_ok(), "{filing:?}");
    assert!(workspace.review(&books).unwrap().is_empty());
}

/// A supply to another member state without a VAT identification number of the customer: named for 2027 as for 2026, and
/// the recapitulative statement is due in both.
#[test]
fn a_supply_without_a_vat_number_is_found_in_every_year() {
    let scratch = Scratch::new("supply");
    let (mut workspace, books, ada) = set_up(&scratch, false);
    for (number, date) in ["2026-12-31", "2027-01-01"].into_iter().enumerate() {
        let date = day(date);
        let bank = workspace.standard_accounts(&books, &ada, date).unwrap().bank;
        let choices = workspace.account_choices(&books, &ada, date, "de").unwrap();
        let sales = choices.into_iter().find(|c| c.number.as_deref() == Some("8125")).unwrap().id;
        let booking = serde_json::from_value(serde_json::json!({
            "date": date, "text": "supply to France",
            "postings": [
                {"owner": ada.as_str(), "account": bank, "amount": {"currency": "EUR", "base_units": "10000"}},
                {"owner": ada.as_str(), "account": sales, "amount": {"currency": "EUR", "base_units": "-10000"},
                    "tax": "de-out-ig-supply"},
            ],
        }))
        .unwrap();
        workspace.execute(&books, Command::Book(booking)).unwrap();
        let issues = workspace.review(&books).unwrap();
        let found = issues.iter().filter(|issue| matches!(issue, Issue::Customer(_))).count();
        assert_eq!(found, number + 1, "{issues:?}");
    }
    for (of, due) in [(2026, "2027-01-25"), (2027, "2027-04-26")] {
        let obligations = workspace.obligations(&books, &ada, of).unwrap();
        let statements: Vec<_> = obligations.iter().filter(|o| o.id == "de-zm").collect();
        assert!(matches!(statements[..], [only] if only.due == Some(day(due)) && !only.missing), "{statements:?}");
        // Every annual return of the year is there, with figures or without.
        for id in ["de-ust", "de-euer", "de-anlage-g", "de-gewst", "de-est"] {
            assert!(obligations.iter().any(|o| o.id == id && o.due.is_some()), "{id} {of}: {obligations:?}");
        }
    }
}

#[test]
fn a_form_not_published_is_named_and_refused() {
    let scratch = Scratch::new("forms");
    let (mut workspace, books, ada) = set_up(&scratch, false);
    sell(&mut workspace, &books, &ada, day("2027-02-01"), 11_900);
    let (from, to) = year(2027);
    for id in ["de-euer", "de-aveuer", "de-est", "de-anlage-g"] {
        let error = workspace.report(&books, &ada, id, from, to).unwrap_err();
        assert!(matches!(&error, AppError::NoRules(missing) if missing.year == 2027), "{error}");
        assert!(error.to_string().contains("does not have the rules of 2027"), "{error}");
    }
    let error = workspace.prepare_filing(&books, &ada, "de-euer", from, to).unwrap_err();
    assert!(matches!(error, AppError::NoRules(_)), "{error}");
    // What does not apply at all is said so as before.
    let error = workspace.report(&books, &ada, "de-kst", from, to).unwrap_err();
    assert!(matches!(error, AppError::UnknownReport(_)), "{error}");

    // They are due all the same, and the list says what has no figures.
    let due = workspace.obligations(&books, &ada, 2027).unwrap();
    let missing: Vec<&str> = due.iter().filter(|o| o.missing).map(|o| o.id).collect();
    assert_eq!(missing.len(), 4, "{missing:?}");
    let euer = due.iter().find(|o| o.id == "de-euer").unwrap();
    assert_eq!(euer.due, Some(day("2028-07-31")));
    assert!(workspace.obligations(&books, &ada, 2026).unwrap().iter().all(|o| !o.missing));
}

#[test]
fn a_year_without_any_rules_says_so_everywhere() {
    let scratch = Scratch::new("later");
    let (mut workspace, books, owner) = set_up(&scratch, true);
    let (from, to) = year(2028);
    for id in ["de-ustva", "de-ust", "de-zm", "de-hgb-266", "de-hgb-266-small", "de-hgb-275-gkv"] {
        let error = workspace.report(&books, &owner, id, from, to).unwrap_err();
        assert!(matches!(error, AppError::NoRules(_)), "{id}: {error}");
        let (from, to) = year(2027);
        assert!(workspace.report(&books, &owner, id, from, to).is_ok(), "{id}");
    }
    // The advance returns are listed with their days, without figures.
    let due = workspace.obligations(&books, &owner, 2028).unwrap();
    assert_eq!(due.iter().filter(|o| o.id == "de-ustva" && o.missing && o.due.is_some()).count(), 4);
    assert!(due.iter().any(|o| o.id == "de-zm" && o.missing));
    // The review does not pass over bookings it cannot check.
    assert!(workspace.review(&books).unwrap().is_empty());
    sell(&mut workspace, &books, &owner, day("2028-01-03"), 11_900);
    let issues = workspace.review(&books).unwrap();
    assert!(matches!(issues[..], [Issue::NoRules { year: 2028, .. }]), "{issues:?}");
    let words = workspace.review_in(&books, Some(&owner), "de").unwrap();
    assert!(words[0].contains("Regeln für 2028"), "{words:?}");
}

#[test]
fn the_least_multiplier_of_trade_tax_follows_the_year() {
    let scratch = Scratch::new("multiplier");
    let (mut workspace, books, owner) = set_up(&scratch, true);
    for date in ["2026-06-30", "2027-06-30"] {
        sell(&mut workspace, &books, &owner, day(date), 11_900_000);
    }
    // 100,000 at 3.5 %: 250 % in 2026. The multiplier kept from then is refused for 2027, not used and not raised.
    let tax = |workspace: &Workspace, of| {
        let (from, to) = year(of);
        workspace.report(&books, &owner, "de-gewst", from, to).map(|figures| figures.fields["tax"])
    };
    assert_eq!(tax(&workspace, 2026).unwrap(), 875_000);
    let error = tax(&workspace, 2027).unwrap_err();
    assert!(matches!(&error, AppError::Tax(..)) && error.to_string().contains("280 %"), "{error}");
    let set = |workspace: &mut Workspace, from: &str, multiplier| {
        workspace.change_trade_tax(&books, &owner, day(from), Some(multiplier))
    };
    assert!(matches!(set(&mut workspace, "2027-01-01", 279), Err(AppError::Multiplier { least: 280, .. })));
    assert!(matches!(set(&mut workspace, "2026-07-01", 199), Err(AppError::Multiplier { least: 200, .. })));
    set(&mut workspace, "2027-01-01", 280).unwrap();
    assert_eq!(tax(&workspace, 2027).unwrap(), 980_000);
    assert_eq!(tax(&workspace, 2026).unwrap(), 875_000);
}

/// Each multiplier with its time, the one too low from 2027 on said before 2027 – and a new one reaches past a later
/// change of something else, but not past another multiplier.
#[test]
fn the_multipliers_are_listed_by_their_time() {
    let scratch = Scratch::new("periods");
    let (mut workspace, books, owner) = set_up(&scratch, true);
    type Period = (String, Option<String>, Option<u32>, Option<String>);
    let periods = |workspace: &Workspace| -> Vec<Period> {
        let periods = workspace.trade_tax_periods(&books, &owner).unwrap();
        let text = |day: Option<Date>| day.map(|day| day.to_string());
        periods.into_iter().map(|p| (p.from.to_string(), text(p.to), p.multiplier, text(p.too_low_from))).collect()
    };
    let some = |text: &str| Some(text.to_owned());
    assert_eq!(periods(&workspace), [("2026-01-01".into(), None, Some(250), some("2027-01-01"))]);
    // The deadlines change in between: the same multiplier, one period.
    workspace.change_deadlines(&books, &owner, day("2027-02-01"), None, true).unwrap();
    assert_eq!(periods(&workspace).len(), 1);
    workspace.change_trade_tax(&books, &owner, day("2028-01-01"), Some(410)).unwrap();
    workspace.change_trade_tax(&books, &owner, day("2027-01-01"), Some(300)).unwrap();
    assert_eq!(
        periods(&workspace),
        [
            ("2026-01-01".into(), some("2026-12-31"), Some(250), None),
            ("2027-01-01".into(), some("2027-12-31"), Some(300), None),
            ("2028-01-01".into(), None, Some(410), None),
        ]
    );
    let later = workspace.get(&books).unwrap().events().configuration(&owner, day("2027-03-01")).unwrap();
    assert!(later.vat.as_ref().unwrap().extended, "the deadlines stay as changed");
    workspace.change_trade_tax(&books, &owner, day("2028-01-01"), None).unwrap();
    assert_eq!(periods(&workspace)[2], ("2028-01-01".into(), None, None, None));
}

fn hire(
    workspace: &mut Workspace,
    books: &BooksId,
    owner: &PartyId,
    minor: bool,
) -> librotenado::payroll::EmploymentId {
    let employee: PartyId = new_id();
    let person: Person =
        serde_json::from_value(serde_json::json!({"id": employee.as_str(), "name": "Erika Muster"})).unwrap();
    workspace.execute(books, Command::DescribePerson(person)).unwrap();
    let (group, kind) = if minor { ("6100", "109") } else { ("1111", "101") };
    let mut de: GermanEmployment = serde_json::from_value(serde_json::json!({
        "tax": {"class": 1},
        "insurance": {"insurer": "87654321", "contribution_group": group, "person_group": kind,
            "additional_rate": "2.9", "childless": true},
    }))
    .unwrap();
    de.tax.flat = minor;
    let start = day("2026-01-01");
    let new = NewEmployment { owner: owner.clone(), employee, start, end: None, number: None, born: None, de };
    workspace.add_employment(books, new).unwrap()
}

#[test]
fn wages_on_each_side_of_the_turn_of_the_year() {
    let scratch = Scratch::new("wages");
    let (mut workspace, books, owner) = set_up(&scratch, true);
    let employment = hire(&mut workspace, &books, &owner, false);
    let wage = |units| vec![PayItem { kind: PayItemKind::Wage, name: "Gehalt".into(), amount: eur(units) }];
    let december = workspace.payslip(&books, &employment, 2026, 12, wage(1_000_000)).unwrap();
    let january = workspace.payslip(&books, &employment, 2027, 1, wage(1_000_000)).unwrap();
    let figure = |payslip: &librotenado::payroll::Payslip, name: &str| payslip.figures[name].base_units();
    assert_eq!((figure(&december, "health_base"), figure(&december, "pension_base")), (581_250, 845_000));
    assert_eq!((figure(&january, "health_base"), figure(&january, "pension_base")), (637_500, 885_000));
    assert_eq!((is_provisional(&december), is_provisional(&january)), (false, true));
    workspace.record_payslip(&books, january).unwrap();
    assert!(workspace.review(&books).unwrap().is_empty(), "{:?}", workspace.review(&books).unwrap());
    let lsta = workspace.report(&books, &owner, "de-lsta", day("2027-01-01"), day("2027-01-31")).unwrap();
    assert!(lsta.fields["42"] > 0);
    let error = workspace.payslip(&books, &employment, 2028, 1, wage(300_000)).unwrap_err();
    assert!(error.to_string().contains("2028"), "{error}");

    // A minor employment of 2027 waits for what the Minijob-Zentrale publishes, by name.
    let minor = hire(&mut workspace, &books, &owner, true);
    assert!(workspace.payslip(&books, &minor, 2026, 12, wage(50_000)).is_ok());
    let error = workspace.payslip(&books, &minor, 2027, 1, wage(50_000)).unwrap_err().to_string();
    assert!(error.contains("U1") && error.contains("U2") && error.contains("2027"), "{error}");
}
