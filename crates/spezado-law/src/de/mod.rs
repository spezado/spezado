// SPDX-License-Identifier: AGPL-3.0-or-later
//! German law – a first cut: the DATEV standard charts, the German tax codes, the VAT return, the
//! recapitulative statement, the income statement on a cash basis and the HGB statements, and the periods of advance
//! VAT returns. The data comes from librotenado; the rules of what applies when are here. All of it is a draft for
//! review by tax advisers.
//!
//! Sources: § 18 Abs. 1 and 2 UStG (advance returns, their periods and deadline), § 18a UStG (the recapitulative
//! statement), § 46 UStDV (the extension of the deadline), § 108 Abs. 3 AO (deadlines on a weekend or a public
//! holiday), § 4 Abs. 3 EStG (cash basis), §§ 266, 275 HGB (statements). What is not covered yet is marked OPEN
//! where it would apply.

use std::collections::BTreeMap;

use crate::{Facts, LawModule, Missing, Report, ReportBasis, StandardAccounts};
use librotenado::{
    AccountId, Chart, ChartTranslation, Date, FilingKind, ReportMapping, ReturnPeriod, TaxSubject, TaxTable,
};

use self::holidays::{next_day, weekday};

mod holidays;

/// The states: their code (ISO 3166-2), German and English name – the regions whose public holidays move deadlines.
pub const STATES: [(&str, &str, &str); 16] = [
    ("DE-BW", "Baden-Württemberg", "Baden-Württemberg"),
    ("DE-BY", "Bayern", "Bavaria"),
    ("DE-BE", "Berlin", "Berlin"),
    ("DE-BB", "Brandenburg", "Brandenburg"),
    ("DE-HB", "Bremen", "Bremen"),
    ("DE-HH", "Hamburg", "Hamburg"),
    ("DE-HE", "Hessen", "Hesse"),
    ("DE-MV", "Mecklenburg-Vorpommern", "Mecklenburg-Western Pomerania"),
    ("DE-NI", "Niedersachsen", "Lower Saxony"),
    ("DE-NW", "Nordrhein-Westfalen", "North Rhine-Westphalia"),
    ("DE-RP", "Rheinland-Pfalz", "Rhineland-Palatinate"),
    ("DE-SL", "Saarland", "Saarland"),
    ("DE-SN", "Sachsen", "Saxony"),
    ("DE-ST", "Sachsen-Anhalt", "Saxony-Anhalt"),
    ("DE-SH", "Schleswig-Holstein", "Schleswig-Holstein"),
    ("DE-TH", "Thüringen", "Thuringia"),
];

/// The reports with rules of their own for each year – a form, a tariff –, with the first and the last year this version
/// has them for. A year is added here when librotenado has its mapping or values, never before.
const YEARS: &[(&str, &str, u16, u16)] = &[
    ("de-ustva", "Umsatzsteuer-Voranmeldung", 2026, 2027),
    ("de-ust", "Umsatzsteuererklärung", 2026, 2027),
    ("de-zm", "Zusammenfassende Meldung", 2026, 2027),
    ("de-lsta", "Lohnsteuer-Anmeldung", 2026, 2027),
    // OPEN: the Anlagen EÜR and AVEÜR of 2027 are not published (the BMF publishes them in late summer).
    ("de-euer", "Anlage EÜR", 2025, 2026),
    ("de-aveuer", "Anlage AVEÜR", 2026, 2026),
    ("de-hgb-266", "Bilanz (§ 266 HGB)", 2026, 2027),
    ("de-hgb-275-gkv", "Gewinn- und Verlustrechnung (§ 275 Abs. 2 HGB)", 2026, 2027),
    // OPEN: the tariff of 2027 is not enacted (§ 32a EStG).
    ("de-est", "Einkommensteuer", 2025, 2026),
    ("de-anlage-g", "Anlage G", 2025, 2026),
    ("de-anlage-s", "Anlage S", 2025, 2026),
];

/// Whether this version has the rules of a report for a year.
fn known(report: &str, year: u16) -> bool {
    YEARS.iter().any(|(id, _, first, last)| *id == report && (*first..=*last).contains(&year))
}

/// Who pays the taxes on profit, by the legal form.
fn tax_subject(facts: &Facts) -> TaxSubject {
    match facts.legal_form {
        Some("de-gmbh" | "de-ug" | "de-ag" | "de-kgaa" | "de-se" | "de-eg") => TaxSubject::Corporation,
        Some("de-ev" | "de-stiftung") => TaxSubject::Association,
        Some("de-gbr" | "de-ohg" | "de-kg" | "de-gmbh-co-kg" | "de-partg") => TaxSubject::Partnership,
        _ => TaxSubject::Individual,
    }
}

/// Whether a period is a whole calendar year.
fn calendar_year(from: Date, to: Date) -> bool {
    from.year() == to.year() && (from.month(), from.day(), to.month(), to.day()) == (1, 1, 12, 31)
}

/// The German law module.
#[derive(Debug, Default)]
pub struct Germany;

impl LawModule for Germany {
    fn name(&self) -> &'static str {
        // Closed periods record it: it stays what it was when the module was a crate of its own.
        "spezado-law-de"
    }

    fn version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    fn applies(&self, facts: &Facts) -> bool {
        facts.country.is_some_and(|country| country.as_str() == "DE")
    }

    fn charts(&self, chart: &Chart) -> Vec<ChartTranslation> {
        let into = format!("{}/{}", chart.name, chart.version);
        [ChartTranslation::de_skr03(), ChartTranslation::de_skr04()]
            .into_iter()
            .filter(|translation| translation.into == into)
            .collect()
    }

    fn tax_table(&self, date: Date) -> Option<TaxTable> {
        let table = TaxTable::de();
        (table.valid_from <= date).then_some(table)
    }

    fn reports(&self, facts: &Facts, from: Date, to: Date) -> Vec<Report> {
        let configuration = facts.configuration;
        // The mappings are published per year ([`YEARS`]); a period across years has none.
        let year = (from.year() == to.year()).then_some(from.year());
        let mut reports = Vec::new();
        let regular = configuration.vat.as_ref().is_some_and(|vat| vat.scheme.as_str() == "de-regular");
        let in_year = |report: &str| year.is_some_and(|year| known(report, year));
        if regular && in_year("de-ustva") {
            let mapping =
                if year == Some(2026) { ReportMapping::de_ustva_2026() } else { ReportMapping::de_ustva_2027() };
            reports.push(Report {
                id: "de-ustva",
                name: "Umsatzsteuer-Voranmeldung",
                basis: ReportBasis::Period,
                mapping,
                filing: Some(FilingKind::VatReturn),
                shortened: None,
            });
            // The annual return over the calendar year (§ 18 Abs. 3 UStG), also filed when advance returns were.
            if calendar_year(from, to) {
                reports.push(Report {
                    id: "de-ust",
                    name: "Umsatzsteuererklärung",
                    basis: ReportBasis::Period,
                    mapping: if year == Some(2026) {
                        ReportMapping::de_ust_2026()
                    } else {
                        ReportMapping::de_ust_2027()
                    },
                    filing: Some(FilingKind::VatReturn),
                    shortened: None,
                });
            }
            // Supplies to businesses in other member states, per customer (§ 18a UStG); none for small businesses
            // (Abs. 4). Which period applies – month, quarter or year (Abs. 1, 2 and 9) – is the filer's. The mapping of
            // 2026 serves 2027, too: the law is the same.
            reports.push(Report {
                id: "de-zm",
                name: "Zusammenfassende Meldung",
                basis: ReportBasis::Customers,
                mapping: ReportMapping::de_zm_2026(),
                filing: Some(FilingKind::RecapitulativeStatement),
                shortened: None,
            });
        }
        // The wage tax an employer withheld (§ 41a EStG), from its payslips; which period applies – month, quarter or
        // year (Abs. 2) – is the filer's.
        if facts.employer && in_year("de-lsta") {
            reports.push(Report {
                id: "de-lsta",
                name: "Lohnsteuer-Anmeldung",
                basis: ReportBasis::Payroll,
                mapping: if year == Some(2026) { ReportMapping::de_lsta_2026() } else { ReportMapping::de_lsta_2027() },
                filing: Some(FilingKind::WageTaxReturn),
                shortened: None,
            });
        }
        match configuration.accounting.as_ref().map(|code| code.as_str()) {
            Some("de-cash-basis") if in_year("de-euer") => {
                let mapping =
                    if year == Some(2025) { ReportMapping::de_euer_2025() } else { ReportMapping::de_euer_2026() };
                reports.push(Report {
                    id: "de-euer",
                    name: "Anlage EÜR",
                    basis: ReportBasis::Period,
                    mapping,
                    filing: Some(FilingKind::CashBasisStatement),
                    shortened: None,
                });
                // The register of fixed assets, part of the Anlage EÜR. OPEN: filed together with it.
                if in_year("de-aveuer") {
                    reports.push(Report {
                        id: "de-aveuer",
                        name: "Anlage AVEÜR",
                        basis: ReportBasis::Assets,
                        mapping: ReportMapping::de_aveuer_2026(),
                        filing: None,
                        shortened: None,
                    });
                }
            }
            // §§ 266 and 275 HGB are the same in 2026 and 2027, and so are their mappings.
            Some("de-double-entry") if in_year("de-hgb-266") => {
                reports.push(Report {
                    id: "de-hgb-266",
                    name: "Bilanz (§ 266 HGB)",
                    basis: ReportBasis::Balances,
                    mapping: ReportMapping::de_hgb_266_2026(),
                    // Filed as the E-Bilanz, with mappings of their own (OPEN).
                    filing: None,
                    shortened: None,
                });
                // Corporations may file shortened balance sheets by their size (§ 266 Abs. 1 Satz 3 and 4, § 267,
                // § 267a HGB); which size applies is theirs to determine.
                if facts.legal_form.is_some_and(|form| CORPORATIONS.contains(&form)) {
                    for (id, name, size) in [
                        (
                            "de-hgb-266-small",
                            "Bilanz, verkürzt (kleine Kapitalgesellschaft)",
                            librotenado::HgbSize::Small,
                        ),
                        (
                            "de-hgb-266-micro",
                            "Bilanz, verkürzt (Kleinstkapitalgesellschaft)",
                            librotenado::HgbSize::Micro,
                        ),
                    ] {
                        reports.push(Report {
                            id,
                            name,
                            basis: ReportBasis::Balances,
                            mapping: ReportMapping::de_hgb_266_2026(),
                            filing: None,
                            shortened: Some(size),
                        });
                    }
                }
                // The capital accounts of the partners, part of the E-Bilanz of a partnership (taxonomy 6.10).
                if facts.legal_form.is_some_and(|form| PARTNERSHIPS.contains(&form)) {
                    reports.push(Report {
                        id: "de-ebilanz-kke",
                        name: "Kapitalkontenentwicklung",
                        basis: ReportBasis::CapitalAccounts,
                        mapping: ReportMapping { version: "6.10".into(), ..computed("de-ebilanz-kke") },
                        filing: None,
                        shortened: None,
                    });
                }
                reports.push(Report {
                    id: "de-hgb-275-gkv",
                    name: "Gewinn- und Verlustrechnung (§ 275 Abs. 2 HGB)",
                    basis: ReportBasis::Period,
                    mapping: ReportMapping::de_hgb_275_gkv_2026(),
                    filing: None,
                    shortened: None,
                });
            }
            _ => {}
        }
        // The taxes on profit of a business over a financial year (librotenado 0012): corporation tax for bodies
        // under the KStG, trade tax where the configuration names the multiplier of the municipality.
        if configuration.accounting.is_some() {
            let subject = tax_subject(facts);
            if matches!(subject, TaxSubject::Corporation | TaxSubject::Association) {
                reports.push(Report {
                    id: "de-kst",
                    name: "Körperschaftsteuer",
                    basis: ReportBasis::ProfitTax { subject, trade: false },
                    mapping: computed("de-kst"),
                    filing: None,
                    shortened: None,
                });
            }
            // The income tax of a person running the business, over a calendar year whose tariff is known (§§ 25, 32a
            // EStG).
            let calendar_year = calendar_year(from, to);
            if subject == TaxSubject::Individual && calendar_year && in_year("de-est") {
                reports.push(Report {
                    id: "de-est",
                    name: "Einkommensteuer",
                    basis: ReportBasis::IncomeTax,
                    mapping: computed("de-est"),
                    filing: None,
                    shortened: None,
                });
            }
            // The lines of the profit in the income tax return: the Anlage G of a trade, the Anlage S of a freelancer,
            // by the Kennzahlen of the forms of 2025 (those of 2026 are not published yet).
            if subject == TaxSubject::Individual && calendar_year && in_year("de-anlage-g") {
                let (id, name) = if configuration.trade_tax_multiplier.is_some() {
                    ("de-anlage-g", "Anlage G")
                } else {
                    ("de-anlage-s", "Anlage S")
                };
                reports.push(Report {
                    id,
                    name,
                    basis: ReportBasis::IncomeTaxForm,
                    mapping: ReportMapping { version: "2025".into(), ..computed(id) },
                    filing: None,
                    shortened: None,
                });
            }
            if configuration.trade_tax_multiplier.is_some() {
                reports.push(Report {
                    id: "de-gewst",
                    name: "Gewerbesteuer",
                    basis: ReportBasis::ProfitTax { subject, trade: true },
                    mapping: computed("de-gewst"),
                    filing: None,
                    shortened: None,
                });
            }
        }
        reports
    }

    fn missing(&self, facts: &Facts, from: Date, to: Date) -> Vec<Missing> {
        // A period across years has no form of its own.
        if from.year() != to.year() {
            return Vec::new();
        }
        let year = from.year();
        let configuration = facts.configuration;
        let whole = calendar_year(from, to);
        let accounting = configuration.accounting.as_ref().map(|code| code.as_str());
        let person = accounting.is_some() && whole && tax_subject(facts) == TaxSubject::Individual;
        let applies = |report: &str| match report {
            "de-ustva" | "de-zm" => configuration.vat.as_ref().is_some_and(|vat| vat.scheme.as_str() == "de-regular"),
            "de-ust" => whole && configuration.vat.as_ref().is_some_and(|vat| vat.scheme.as_str() == "de-regular"),
            "de-lsta" => facts.employer,
            "de-euer" | "de-aveuer" => accounting == Some("de-cash-basis"),
            "de-hgb-266" | "de-hgb-275-gkv" => accounting == Some("de-double-entry"),
            "de-est" => person,
            "de-anlage-g" => person && configuration.trade_tax_multiplier.is_some(),
            "de-anlage-s" => person && configuration.trade_tax_multiplier.is_none(),
            _ => false,
        };
        YEARS
            .iter()
            .filter(|(id, ..)| applies(id) && !known(id, year))
            .map(|&(id, name, _, last)| Missing { id, name, year, later: year > last })
            .collect()
    }

    fn vat_deadline(&self, facts: &Facts, end: Date) -> Date {
        // The tenth day after the end of the period (§ 18 Abs. 1 Satz 1 UStG), a month later with the permanent
        // extension (§ 46 UStDV); on a weekend or a public holiday where the tax office sits, the next working day
        // (§ 108 Abs. 3 AO).
        let months = if facts.configuration.vat.as_ref().is_some_and(|vat| vat.extended) { 2 } else { 1 };
        let index = u32::from(end.month()) - 1 + months;
        let (year, month) = (end.year() + (index / 12) as u16, (index % 12) as u8 + 1);
        let state = facts.configuration.region.as_ref().map(|region| region.as_str());
        let mut day = Date::new(year, month, 10).expect("the tenth exists");
        while weekday(day) >= 5 || holidays::is_holiday(day, state) {
            day = next_day(day);
        }
        day
    }

    fn customer_periods(
        &self,
        facts: &Facts,
        year: u16,
        fields: &dyn Fn(Date, Date) -> BTreeMap<String, i128>,
    ) -> Vec<(Date, Date, Date)> {
        let (Some(first), Some(last)) = (Date::new(year, 1, 1), Date::new(year, 12, 31)) else { return Vec::new() };
        if !self.reports(facts, first, last).iter().any(|report| report.basis == ReportBasis::Customers) {
            return Vec::new();
        }
        let state = facts.configuration.region.as_ref().map(|region| region.as_str());
        // Supplies of goods, triangular ones included, count towards the threshold; services do not (§ 18a Abs. 1
        // Satz 2 UStG).
        let goods = |(from, to): (Date, Date)| -> i128 {
            fields(from, to)
                .iter()
                .filter(|(field, _)| field.ends_with("/L") || field.ends_with("/D"))
                .map(|f| f.1)
                .sum()
        };
        let mut periods = Vec::new();
        for quarter in 0..4i32 {
            // Quarterly while goods stay at 50,000 euros at most in this quarter and each of the four before it;
            // monthly otherwise (§ 18a Abs. 1). Services alone are quarterly (Abs. 2). OPEN: a threshold crossed
            // within the quarter, which the law reports from the month of crossing on, is shown monthly for the
            // whole quarter; and the threshold in a functional currency other than the euro.
            let monthly = (0..5).any(|back| quarter_of(year, quarter - back).is_some_and(|q| goods(q) > 5_000_000));
            let Some((from, to)) = quarter_of(year, quarter) else { continue };
            if monthly {
                for month in from.month()..=to.month() {
                    let (Some(start), Some(end)) = (Date::new(year, month, 1), last_day(year, month)) else { continue };
                    periods.push((start, end, statement_deadline(end, state)));
                }
            } else {
                periods.push((from, to, statement_deadline(to, state)));
            }
        }
        periods
    }

    fn asset_accounts(
        &self,
        national: &ChartTranslation,
        asset: &librotenado::Asset,
    ) -> Option<(Option<AccountId>, AccountId)> {
        use librotenado::Depreciation;
        // The asset's account as SKR 03 numbers it – both charts translate the same harmonised accounts.
        let number: u16 = ChartTranslation::de_skr03().national(&asset.account)?.parse().ok()?;
        let (depreciation, disposal) = match (asset.depreciation, number) {
            (Depreciation::Immediate, _) => (Some("4855"), "2310"),
            (Depreciation::Pool, _) => (Some("4862"), "2310"),
            (Depreciation::None, 500..=599) => (None, "2312"),
            (Depreciation::None, _) => (None, "2310"),
            (_, 10..=48) => (Some("4822"), "2311"),
            (_, 149) => (Some("4833"), "2310"),
            (_, 80..=199) => (Some("4831"), "2310"),
            (_, 320 | 350) => (Some("4832"), "2310"),
            (_, 500..=599) => (None, "2312"),
            _ => (Some("4830"), "2310"),
        };
        let in_chart = |skr03: &str| -> Option<AccountId> {
            let number =
                if national.chart == "de-skr04" { SKR04_OF.iter().find(|(a, _)| *a == skr03)?.1 } else { skr03 };
            national.accounts.get(number).cloned()
        };
        Some((depreciation.and_then(in_chart), in_chart(disposal)?))
    }

    fn keep_until(&self, kind: librotenado::DocumentKind, date: Date) -> Option<Date> {
        use librotenado::DocumentKind::{
            Acknowledgement, BankStatement, CreditNote, Invoice, Notice, Receipt, Unknown,
        };
        // Documents a booking rests on eight years, others that matter for tax six (§ 147 Abs. 3 AO), from the end of the
        // year they are of (Abs. 4). It does not end while the tax may still be assessed (Abs. 3 Satz 5): a day to keep
        // them until at least, not one to delete them on.
        let years = match kind {
            Invoice | CreditNote | Receipt | BankStatement => 8,
            Acknowledgement | Notice => 6,
            Unknown => return None,
        };
        Date::new(date.year() + years, 12, 31)
    }

    fn standard_accounts(&self, national: &ChartTranslation) -> Option<StandardAccounts> {
        let column = match national.chart.as_str() {
            "de-skr03" => 1,
            "de-skr04" => 2,
            _ => return None,
        };
        let account = |role: &str| -> Option<AccountId> {
            let row = STANDARD.iter().find(|row| row.0 == role)?;
            national.accounts.get(if column == 1 { row.1 } else { row.2 }).cloned()
        };
        let vat: Option<BTreeMap<_, _>> = STANDARD
            .iter()
            .filter(|row| row.0.starts_with("de-"))
            .map(|row| Some((row.0.parse().ok()?, account(row.0)?)))
            .collect();
        Some(StandardAccounts {
            bank: account("bank")?,
            cash: account("cash")?,
            sales: account("sales")?,
            expenses: account("expenses")?,
            withdrawals: account("withdrawals")?,
            contributions: account("contributions")?,
            receivables: account("receivables")?,
            vat: vat?,
            vat_reverse_charge: account("reverse-charge")?,
            vat_reverse_charge_input: account("reverse-charge-input")?,
            // 70 per cent of business entertainment is deductible (§ 4 Abs. 5 Satz 1 Nr. 2 EStG); the VAT on it in
            // full (§ 15 Abs. 1a Satz 2 UStG).
            partly_deductible: [(account("entertainment")?, (account("entertainment-not-deductible")?, 70))].into(),
            transit: account("transit")?,
        })
    }

    fn wage_tax_periods(&self, facts: &Facts, year: u16, previous: i128) -> Vec<(Date, Date, Date)> {
        // A month where the wage tax of the year before was above 5,000 euros, a quarter above 1,080 euros, else the
        // year (§ 41a Abs. 2 EStG); due on the tenth day after it, on a weekend or holiday the next working day
        // (§ 41a Abs. 1, § 108 Abs. 3 AO).
        let months: u8 = if previous > 500_000 {
            1
        } else if previous > 108_000 {
            3
        } else {
            12
        };
        let state = facts.configuration.region.as_ref().map(|region| region.as_str());
        (1..=12)
            .step_by(usize::from(months))
            .filter_map(|first: u8| {
                let last = first + months - 1;
                let end = last_day(year, last)?;
                Some((Date::new(year, first, 1)?, end, working_day(after(end, 10)?, state)))
            })
            .collect()
    }

    fn contribution_deadlines(&self, facts: &Facts, year: u16, month: u8) -> Option<(Date, Date)> {
        // The contributions are due on the third last banking day of the month (§ 23 Abs. 1 Satz 2 SGB IV); their
        // statement must have arrived two working days before, by the beginning of the fifth last banking day
        // (§ 28f Abs. 3 SGB IV; Gemeinsame Grundsätze, Ziffer 11). Banking days: Monday to Friday but public holidays
        // of the employer's state and 24 and 31 December (OPEN: the holidays the insurers count).
        let state = facts.configuration.region.as_ref().map(|region| region.as_str());
        let banking = |day: Date| {
            weekday(day) < 5
                && !holidays::is_holiday(day, state)
                && !(day.month() == 12 && matches!(day.day(), 24 | 31))
        };
        let mut days = Vec::new();
        let mut day = last_day(year, month)?;
        while days.len() < 5 {
            if banking(day) {
                days.push(day);
            }
            day = day.previous()?;
        }
        Some((days[4], days[2]))
    }

    fn annual_deadline(&self, facts: &Facts, report: &str, year: u16) -> Option<Date> {
        let state = facts.configuration.region.as_ref().map(|region| region.as_str());
        match report {
            // Returns of a year: seven months after it (§ 149 Abs. 2 AO); with a tax adviser later (Abs. 3, OPEN).
            "de-ust" | "de-euer" | "de-est" | "de-kst" | "de-gewst" | "de-anlage-g" | "de-anlage-s" | "de-hgb-266"
            | "de-hgb-275-gkv" | "de-ebilanz-kke" => Some(working_day(Date::new(year + 1, 7, 31)?, state)),
            // The certificate of wage tax: by the last day of February (§ 41b Abs. 1 Satz 2 EStG).
            "de-lstb" => Some(working_day(last_day(year + 1, 2)?, state)),
            _ => None,
        }
    }

    fn vat_periods(&self, facts: &Facts, year: u16) -> Vec<(Date, Date)> {
        let Some(vat) = &facts.configuration.vat else { return Vec::new() };
        let months = match vat.period {
            ReturnPeriod::Month => 1,
            ReturnPeriod::Quarter => 3,
            ReturnPeriod::Year => return Vec::new(),
        };
        (1..=12)
            .step_by(months)
            .filter_map(|first: u8| {
                let last = first + months as u8 - 1;
                Some((Date::new(year, first, 1)?, last_day(year, last)?))
            })
            .collect()
    }
}

/// The standard accounts by number, in SKR 03 and SKR 04: (role, SKR 03, SKR 04). Names as DATEV lists them.
const STANDARD: &[(&str, &str, &str)] = &[
    ("bank", "1200", "1800"),
    ("cash", "1000", "1600"),
    ("sales", "8400", "4400"),
    ("expenses", "4900", "6300"),
    ("withdrawals", "1800", "2100"),
    ("contributions", "1890", "2180"),
    ("receivables", "1400", "1200"),
    ("de-out-19", "1776", "3806"),
    ("de-out-7", "1771", "3801"),
    ("de-in-19", "1576", "1406"),
    ("de-in-7", "1571", "1401"),
    ("reverse-charge", "1787", "3837"),
    ("reverse-charge-input", "1577", "1407"),
    ("entertainment", "4650", "6640"),
    ("entertainment-not-deductible", "4654", "6644"),
    ("transit", "1590", "1370"),
];

/// A calendar quarter, counted from the first of `year` (0) – earlier ones negative.
fn quarter_of(year: u16, quarter: i32) -> Option<(Date, Date)> {
    let index = i32::from(year) * 4 + quarter;
    let (year, first) = (u16::try_from(index.div_euclid(4)).ok()?, index.rem_euclid(4) as u8 * 3 + 1);
    Some((Date::new(year, first, 1)?, last_day(year, first + 2)?))
}

/// The day a statement per customer of a period ending on `end` is due: the 25th day after it (§ 18a Abs. 1 and 2
/// UStG) – not extended by § 46 UStDV, which names advance returns only –, on a weekend or a public holiday the next
/// working day (§ 108 Abs. 3 AO).
fn statement_deadline(end: Date, state: Option<&str>) -> Date {
    let index = u32::from(end.month());
    let (year, month) = (end.year() + (index / 12) as u16, (index % 12) as u8 + 1);
    let mut day = Date::new(year, month, 25).expect("the 25th exists");
    while weekday(day) >= 5 || holidays::is_holiday(day, state) {
        day = next_day(day);
    }
    day
}

/// The accounts of depreciation and disposal in SKR 03 and SKR 04, as DATEV numbers them.
const SKR04_OF: &[(&str, &str)] = &[
    ("4822", "6200"),
    ("4830", "6220"),
    ("4831", "6221"),
    ("4832", "6222"),
    ("4833", "6223"),
    ("4855", "6260"),
    ("4862", "6264"),
    ("2310", "6895"),
    ("2311", "6896"),
    ("2312", "6897"),
];

/// The legal forms of partnerships with capital accounts per partner.
const PARTNERSHIPS: [&str; 5] = ["de-gbr", "de-ohg", "de-kg", "de-gmbh-co-kg", "de-partg"];

/// The legal forms of corporations and of partnerships without a natural person fully liable, which the shortened
/// balance sheets of § 266 Abs. 1 HGB apply to (§ 264a HGB).
const CORPORATIONS: [&str; 5] = ["de-gmbh", "de-ug", "de-ag", "de-kgaa", "de-gmbh-co-kg"];

/// The mapping of a report computed rather than mapped – the taxes on profit –: only its name, which names its fields.
fn computed(report: &str) -> ReportMapping {
    serde_json::from_value(serde_json::json!({
        "report": report, "country": "DE", "version": "2026", "valid_from": "2026-01-01",
        "into": "librotenado/0.1", "status": "draft",
    }))
    .expect("a mapping without accounts")
}

/// The day `days` after `day`.
fn after(day: Date, days: u16) -> Option<Date> {
    let mut day = day;
    for _ in 0..days {
        day = next_day(day);
    }
    Some(day)
}

/// The day itself, or on a weekend or a public holiday of the state the next working day (§ 108 Abs. 3 AO).
fn working_day(mut day: Date, state: Option<&str>) -> Date {
    while weekday(day) >= 5 || holidays::is_holiday(day, state) {
        day = next_day(day);
    }
    day
}

/// The last day of a month.
fn last_day(year: u16, month: u8) -> Option<Date> {
    (28..=31).rev().find_map(|day| Date::new(year, month, day))
}

#[cfg(test)]
mod tests {
    use librotenado::Configuration;

    use super::*;

    fn configuration(accounting: &str, vat: Option<(&str, &str)>) -> Configuration {
        let mut json = serde_json::json!({
            "owner": "0192f1e4-0000-7000-8000-0000000000a1", "from": "2025-01-01", "currency": "EUR",
            "year_start": 1, "accounting": accounting,
        });
        if let Some((scheme, period)) = vat {
            json["vat"] = serde_json::json!({"scheme": scheme, "basis": "accrual", "period": period});
        }
        serde_json::from_value(json).unwrap()
    }

    fn date(text: &str) -> Date {
        text.parse().unwrap()
    }

    #[test]
    fn applies_by_the_codes_of_a_person_or_the_country_of_an_organisation() {
        let freelancer = configuration("de-cash-basis", None);
        assert!(Germany.applies(&Facts::new(&freelancer, None, None)));
        let french = configuration("fr-something", None);
        assert!(!Germany.applies(&Facts::new(&french, None, None)));
        assert!(Germany.applies(&Facts::new(&french, Some("DE".parse().unwrap()), Some("de-gmbh"))));
    }

    #[test]
    fn a_freelancer_files_vat_returns_and_the_anlage_euer() {
        let configuration = configuration("de-cash-basis", Some(("de-regular", "quarter")));
        let facts = Facts::new(&configuration, None, None);
        let ids = |from, to| -> Vec<&str> {
            Germany.reports(&facts, date(from), date(to)).iter().map(|report| report.id).collect()
        };
        assert_eq!(ids("2026-01-01", "2026-03-31"), ["de-ustva", "de-zm", "de-euer", "de-aveuer"]);
        assert_eq!(
            ids("2026-01-01", "2026-12-31"),
            ["de-ustva", "de-ust", "de-zm", "de-euer", "de-aveuer", "de-est", "de-anlage-s"]
        );
        assert_eq!(ids("2025-01-01", "2025-12-31"), ["de-euer", "de-est", "de-anlage-s"]);
        assert!(ids("2025-12-01", "2026-01-31").is_empty());
        assert_eq!(ids("2027-01-01", "2027-03-31"), ["de-ustva", "de-zm"]);
        assert_eq!(ids("2027-01-01", "2027-12-31"), ["de-ustva", "de-ust", "de-zm"]);
        let quarters = Germany.vat_periods(&facts, 2026);
        assert_eq!(quarters.len(), 4);
        assert_eq!(quarters[3], (date("2026-10-01"), date("2026-12-31")));
    }

    /// What applies by the law and has no rules yet is named, with the year, for every year before and after.
    #[test]
    fn rules_that_are_missing_are_named() {
        let books = configuration("de-cash-basis", Some(("de-regular", "quarter")));
        let mut facts = Facts::new(&books, None, None);
        let missing = |facts: &Facts, from, to| -> Vec<(&str, bool)> {
            Germany.missing(facts, date(from), date(to)).iter().map(|m| (m.id, m.later)).collect()
        };
        assert!(missing(&facts, "2026-01-01", "2026-12-31").is_empty());
        assert_eq!(
            missing(&facts, "2027-01-01", "2027-12-31"),
            [("de-euer", true), ("de-aveuer", true), ("de-est", true), ("de-anlage-s", true)]
        );
        assert_eq!(missing(&facts, "2027-01-01", "2027-03-31"), [("de-euer", true), ("de-aveuer", true)]);
        facts.employer = true;
        let all: Vec<&str> = missing(&facts, "2028-01-01", "2028-12-31").into_iter().map(|(id, _)| id).collect();
        assert_eq!(all, ["de-ustva", "de-ust", "de-zm", "de-lsta", "de-euer", "de-aveuer", "de-est", "de-anlage-s"]);
        assert!(missing(&facts, "2025-01-01", "2025-12-31").iter().all(|(_, later)| !later));
        // Nothing is both there and missing, whatever the year.
        let gmbh = configuration("de-double-entry", Some(("de-regular", "month")));
        for year in 2024..2031 {
            let (from, to) = (Date::new(year, 1, 1).unwrap(), Date::new(year, 12, 31).unwrap());
            for (books, form) in [(&books, None), (&gmbh, Some("de-gmbh"))] {
                let facts = Facts::new(books, Some("DE".parse().unwrap()), form);
                let there: Vec<&str> = Germany.reports(&facts, from, to).iter().map(|r| r.id).collect();
                let missing = Germany.missing(&facts, from, to);
                assert!(missing.iter().all(|m| !there.contains(&m.id)), "{year}: {there:?} {missing:?}");
            }
        }
    }

    /// The years of [`YEARS`] are those librotenado has rules for: a mapping of the year, or a tariff.
    #[test]
    fn the_years_are_those_librotenado_knows() {
        for year in 2024..2031 {
            assert_eq!(known("de-est", year), librotenado::income_tax_tariff(year, 50_000).is_some(), "{year}");
        }
        let books = configuration("de-cash-basis", Some(("de-regular", "quarter")));
        let mut facts = Facts::new(&books, None, None);
        facts.employer = true;
        for year in [2026, 2027] {
            let (from, to) = (Date::new(year, 1, 1).unwrap(), Date::new(year, 12, 31).unwrap());
            for report in Germany.reports(&facts, from, to) {
                if ["de-ustva", "de-ust", "de-lsta", "de-euer", "de-aveuer"].contains(&report.id) {
                    assert_eq!(report.mapping.version, year.to_string(), "{}", report.id);
                }
            }
        }
    }

    /// What is known to be missing, and why: what was looked for and is not published. An entry goes when the rules come.
    const AWAITED: &[(&str, u16, &str)] = &[
        ("de-euer", 2027, "the BMF publishes the Anlage EÜR in late summer"),
        ("de-aveuer", 2027, "published with the Anlage EÜR"),
        ("de-est", 2027, "the Einkommensteuerreformgesetz 2027 is not enacted (as of 1 January 2027)"),
        ("de-anlage-g", 2027, "the forms of a year are published in the year after it"),
        ("de-anlage-s", 2027, "the forms of a year are published in the year after it"),
    ];

    /// The reports without rules that nobody has entered as awaited, as of a day: of its year, and from 1 October of the
    /// year after.
    fn forgotten(day: Date) -> Vec<(&'static str, u16)> {
        let next = (day.month() >= 10).then_some(day.year() + 1);
        [Some(day.year()), next]
            .into_iter()
            .flatten()
            .flat_map(|year| YEARS.iter().map(move |(id, ..)| (*id, year)))
            .filter(|(id, year)| !known(id, *year) && !AWAITED.iter().any(|(a, y, _)| a == id && y == year))
            .collect()
    }

    #[test]
    fn a_year_nobody_thought_of_is_noticed_from_october_on() {
        assert!(forgotten(date("2026-10-01")).is_empty());
        assert!(forgotten(date("2027-09-30")).is_empty());
        assert_eq!(forgotten(date("2027-10-01")).len(), YEARS.len());
        // Nothing is awaited that is there.
        assert!(AWAITED.iter().all(|(id, year, why)| !known(id, *year) && !why.is_empty()));
    }

    /// Run every day by `.github/workflows/advisories.yml` with the day in `RULES_ON`, never with the other tests: a
    /// checkout from before stays as it was.
    #[test]
    #[ignore = "depends on the day: run daily"]
    fn rules_are_there_for_the_year_to_come() {
        let day = std::env::var("RULES_ON").expect("RULES_ON, the day as YYYY-MM-DD");
        let forgotten = forgotten(date(&day));
        assert!(
            forgotten.is_empty(),
            "no rules for {forgotten:?}: add them to YEARS, or to AWAITED with what was looked for"
        );
    }

    #[test]
    fn corporations_may_shorten_their_balance_sheet() {
        let books = configuration("de-double-entry", Some(("de-regular", "month")));
        let ids = |legal_form: Option<&str>| -> Vec<&str> {
            let facts = Facts::new(&books, Some("DE".parse().unwrap()), legal_form);
            Germany.reports(&facts, date("2026-01-01"), date("2026-12-31")).iter().map(|r| r.id).collect()
        };
        let gmbh = ids(Some("de-gmbh"));
        assert!(gmbh.contains(&"de-hgb-266-small") && gmbh.contains(&"de-hgb-266-micro"), "{gmbh:?}");
        assert!(!ids(Some("de-ek")).contains(&"de-hgb-266-small"));
    }

    #[test]
    fn small_businesses_file_no_advance_returns_and_months_end_on_their_last_day() {
        let small = configuration("de-cash-basis", Some(("de-small-business", "year")));
        let facts = Facts::new(&small, None, None);
        assert!(Germany.vat_periods(&facts, 2026).is_empty());
        // No VAT return, but the Anlage EÜR all the same.
        let reports = Germany.reports(&facts, date("2026-01-01"), date("2026-12-31"));
        assert_eq!(
            reports.iter().map(|report| report.id).collect::<Vec<_>>(),
            ["de-euer", "de-aveuer", "de-est", "de-anlage-s"]
        );
        let monthly = configuration("de-double-entry", Some(("de-regular", "month")));
        let months = Germany.vat_periods(&Facts::new(&monthly, None, None), 2028);
        assert_eq!(months.len(), 12);
        assert_eq!(months[1], (date("2028-02-01"), date("2028-02-29")));
    }

    #[test]
    fn advance_returns_are_due_on_the_tenth_or_the_next_working_day() {
        let configuration = configuration("de-cash-basis", Some(("de-regular", "quarter")));
        let facts = Facts::new(&configuration, None, None);
        // 10 April 2026 is a Friday; 10 January 2027 a Sunday; 10 October 2026 a Saturday.
        assert_eq!(Germany.vat_deadline(&facts, date("2026-03-31")), date("2026-04-10"));
        assert_eq!(Germany.vat_deadline(&facts, date("2026-12-31")), date("2027-01-11"));
        assert_eq!(Germany.vat_deadline(&facts, date("2026-09-30")), date("2026-10-12"));
    }

    #[test]
    fn the_standard_accounts_of_both_charts() {
        for translation in [ChartTranslation::de_skr03(), ChartTranslation::de_skr04()] {
            let accounts = Germany.standard_accounts(&translation).unwrap();
            let number = |id: &librotenado::AccountId| translation.national(id).unwrap().to_owned();
            let expected = if translation.chart == "de-skr03" { ("1200", "1576") } else { ("1800", "1406") };
            assert_eq!(
                (number(&accounts.bank), number(&accounts.vat[&"de-in-19".parse().unwrap()])),
                (expected.0.into(), expected.1.into())
            );
            assert_eq!(accounts.vat.len(), 4);
        }
        assert!(Germany.standard_accounts(&ChartTranslation::fr_pcg()).is_none());
    }

    #[test]
    fn holidays_and_the_permanent_extension_move_the_deadline() {
        let mut monthly = configuration("de-cash-basis", Some(("de-regular", "month")));
        let due = |c: &Configuration, end: &str| Germany.vat_deadline(&Facts::new(c, None, None), date(end));
        // The 10th of May 2029 is Ascension Day.
        assert_eq!(due(&monthly, "2029-04-30"), date("2029-05-11"));
        assert_eq!(due(&monthly, "2026-11-30"), date("2026-12-10"));
        assert_eq!(due(&monthly, "2026-12-31"), date("2027-01-11"));
        // A month later with the extension, across the year, too.
        monthly.vat.as_mut().unwrap().extended = true;
        assert_eq!(due(&monthly, "2029-03-31"), date("2029-05-11"));
        assert_eq!(due(&monthly, "2026-11-30"), date("2027-01-11"));
        assert_eq!(due(&monthly, "2026-12-31"), date("2027-02-10"));
        monthly.region = Some("DE-SN".parse().unwrap());
        assert_eq!(due(&monthly, "2026-10-31"), date("2026-12-10"));
    }

    #[test]
    fn recapitulative_statements_are_quarterly_unless_goods_exceed_50000_euros() {
        let regular = configuration("de-double-entry", Some(("de-regular", "month")));
        let facts = Facts::new(&regular, None, None);
        // Goods of 60,000 euros in the second quarter of 2026, services of 80,000 in the first.
        let fields = |from: Date, to: Date| -> BTreeMap<String, i128> {
            let mut fields = BTreeMap::new();
            if from <= date("2026-05-15") && date("2026-05-15") <= to {
                fields.insert("ATU12345678/L".into(), 6_000_000);
            }
            if from <= date("2026-02-15") && date("2026-02-15") <= to {
                fields.insert("FR40303265045/S".into(), 8_000_000);
            }
            fields
        };
        let periods = Germany.customer_periods(&facts, 2026, &fields);
        let ends: Vec<String> = periods.iter().map(|p| p.1.to_string()).collect();
        // Services alone stay quarterly; from the quarter with goods over the threshold on, monthly for the four
        // quarters after it, too – here the rest of the year.
        assert_eq!(
            ends,
            [
                "2026-03-31",
                "2026-04-30",
                "2026-05-31",
                "2026-06-30",
                "2026-07-31",
                "2026-08-31",
                "2026-09-30",
                "2026-10-31",
                "2026-11-30",
                "2026-12-31"
            ]
        );
        // The 25th day after the period; 25 April 2026 is a Saturday, 25 January 2027 a Monday.
        assert_eq!(periods[0].2, date("2026-04-27"));
        assert_eq!(periods[9].2, date("2027-01-25"));
        // Small businesses file none (§ 18a Abs. 4 UStG).
        let small = configuration("de-cash-basis", Some(("de-small-business", "year")));
        assert!(Germany.customer_periods(&Facts::new(&small, None, None), 2026, &fields).is_empty());
    }

    #[test]
    fn both_datev_charts_translate_the_harmonised_chart() {
        let charts = Germany.charts(&Chart::v0_1());
        let names: Vec<&str> = charts.iter().map(|t| t.chart.as_str()).collect();
        assert_eq!(names, ["de-skr03", "de-skr04"]);
    }
}
