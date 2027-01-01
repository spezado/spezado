// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the API reads and writes: plain JSON for any client – identities, dates and amounts as strings, amounts as
//! decimal numbers with a point (`"12.40"`) in their currency.

use librotenado::Money;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// An amount of money.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Amount {
    /// The amount with a decimal point, as many places as the currency has: `"-12.40"`.
    pub value: String,
    /// The currency, ISO 4217: `"EUR"`.
    pub currency: String,
}

impl From<&Money> for Amount {
    fn from(money: &Money) -> Self {
        Amount { value: spezado_core::format_amount(money), currency: money.currency().to_string() }
    }
}

/// An error: what was refused or went wrong.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Problem {
    /// What happened, in English.
    pub error: String,
}

/// Exchanging a pairing code for a token.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PairRequest {
    /// The code `spezado serve` shows.
    pub code: String,
    /// What the device is called, to recognise it later: `"Laptop browser"`.
    pub name: String,
}

/// A token for a device, to send as `Authorization: Bearer <token>`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Paired {
    /// The token; shown once, stored only as its hash.
    pub token: String,
    /// The device's identity, to revoke it.
    pub device: String,
}

/// A device paired with the API.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Device {
    /// Its identity.
    pub id: String,
    /// What it is called.
    pub name: String,
    /// When it was paired, `YYYY-MM-DD`.
    pub paired: String,
}

/// A set of books of the workspace.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BooksSummary {
    /// The identity of the books.
    pub id: String,
    /// The owner shown – the first.
    pub owner: Option<String>,
    /// The owner's name.
    pub owner_name: Option<String>,
    /// The national chart of accounts: `"de-skr03"`.
    pub chart: Option<String>,
    /// On a server, what the person signed in may do there: `read`, `write` or `manage`.
    pub rights: Option<String>,
    /// Entries dated more than a day ahead, by device: they count, and until their time has come the books take no closing,
    /// and a filing is submitted only when confirmed. Show it. Empty nearly always.
    #[serde(default)]
    pub held_back: Vec<HeldBack>,
}

/// What one device dated more than a day ahead in a set of books.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct HeldBack {
    /// What people call the device.
    pub name: String,
    /// How many entries.
    pub events: usize,
    /// The day the last of them is dated; none if that is after the year 9999.
    pub until: Option<String>,
}

impl From<spezado_service::HeldBack> for HeldBack {
    fn from(held: spezado_service::HeldBack) -> Self {
        HeldBack { name: held.name, events: held.events, until: held.until.map(|day| day.to_string()) }
    }
}

/// Whether people sign in here, and who has.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Session {
    /// A server people sign in at, by `/auth/login?next=/`; else devices pair.
    pub server: bool,
    /// Who is signed in.
    pub person: Option<PersonView>,
}

/// A person who has signed in at the server.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PersonView {
    /// The identity of their account.
    pub account: String,
    /// Their name.
    pub name: String,
    /// Their address, if the provider has checked it.
    pub address: Option<String>,
    /// What they may do in the books asked about: `read`, `write` or `manage`.
    pub rights: Option<String>,
}

/// Letting a person into books.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LetIn {
    /// Their address or account; they have signed in before.
    pub person: String,
    /// `read`, `write` or `manage`.
    pub rights: String,
}

/// Setting up books for a person.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SetUp {
    /// The person's name.
    pub name: String,
    /// The first day, `YYYY-MM-DD`.
    pub from: String,
    /// `de-cash-basis` or `de-double-entry`.
    pub accounting: String,
    /// `de-regular` or `de-small-business`.
    pub vat_scheme: String,
    /// `accrual` or `cash`.
    pub vat_basis: String,
    /// `month`, `quarter` or `year`.
    pub vat_period: String,
    /// `de-skr03` or `de-skr04`.
    pub chart: String,
    /// Whether the deadlines of advance returns are extended for good (§ 46 UStDV).
    #[serde(default)]
    pub vat_extended: bool,
    /// The state whose public holidays move deadlines, ISO 3166-2 (`DE-BY`); none when not given.
    #[serde(default)]
    pub region: Option<String>,
}

/// A state whose public holidays move deadlines.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RegionView {
    /// Its code, ISO 3166-2: `DE-BY`.
    pub code: String,
    /// Its name in the language asked for.
    pub name: String,
}

/// The facts that move an owner's deadlines.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Deadlines {
    /// From when they apply, `YYYY-MM-DD`: when changing, today if none.
    #[serde(default)]
    pub from: Option<String>,
    /// The state whose public holidays move deadlines, ISO 3166-2 (`DE-BY`); none for holidays of all states only.
    #[serde(default)]
    pub region: Option<String>,
    /// Whether advance VAT returns are due a month later for good (§ 46 UStDV).
    #[serde(default)]
    pub vat_extended: bool,
}

/// What a person states for income tax of a year beside the books.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct IncomeTaxFacts {
    /// Assessed jointly with a spouse (splitting).
    #[serde(default)]
    pub joint: bool,
    /// Other positive income, with a decimal point.
    #[serde(default)]
    pub other_income: Option<String>,
    /// Special expenses, extraordinary burdens, allowances.
    #[serde(default)]
    pub deductions: Option<String>,
    /// Losses carried forward, not yet used.
    #[serde(default)]
    pub losses: Option<String>,
    /// The rate of church tax in percent, 8 or 9; none without.
    #[serde(default)]
    pub church_rate: Option<u8>,
    /// The allowances for children in tenths: 10 a child in full, 5 half of one.
    #[serde(default)]
    pub child_allowances: u32,
    /// The child benefit received for the year.
    #[serde(default)]
    pub child_benefit: Option<String>,
    /// Extraordinary income taxed by the fifth (§ 34 EStG).
    #[serde(default)]
    pub extraordinary: Option<String>,
    /// Shares of profits of partnerships, and their trade tax base amounts and trade tax (§ 35 Abs. 2 EStG).
    #[serde(default)]
    pub partnership_income: Option<String>,
    /// The share of the trade tax base amounts of those partnerships.
    #[serde(default)]
    pub partnership_trade_base: Option<String>,
    /// The share of their trade tax.
    #[serde(default)]
    pub partnership_trade_tax: Option<String>,
    /// Capital income not taxed at source (§ 32d EStG).
    #[serde(default)]
    pub capital_income: Option<String>,
    /// Children of a single parent (§ 24b EStG); 0 for none.
    #[serde(default)]
    pub single_parent_children: u8,
}

/// The trade tax multiplier of the owner's municipality.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TradeTax {
    /// From when it applies, `YYYY-MM-DD`: when changing, today if none.
    #[serde(default)]
    pub from: Option<String>,
    /// The multiplier in percent, at least 200, from 2027 at least 280; none when the owner is not subject to trade tax.
    #[serde(default)]
    pub multiplier: Option<u32>,
}

/// The trade tax multiplier of today, those of other times, and the least the law allows.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TradeTaxView {
    /// From when the configuration of today applies, `YYYY-MM-DD`.
    #[serde(default)]
    pub from: Option<String>,
    /// The multiplier of today in percent; none when the owner is not subject to trade tax.
    #[serde(default)]
    pub multiplier: Option<u32>,
    /// The multipliers with the time each applies, the earliest first.
    #[serde(default)]
    pub periods: Vec<TradeTaxPeriod>,
    /// The least multiplier a municipality may set, from the first day of the years it changed, the earliest first.
    #[serde(default)]
    pub least: Vec<LeastMultiplier>,
}

/// A trade tax multiplier and the time it applies.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TradeTaxPeriod {
    /// The first day, `YYYY-MM-DD`.
    pub from: String,
    /// The last day; none while it applies until further notice.
    #[serde(default)]
    pub to: Option<String>,
    /// The multiplier in percent; none while the owner is not subject to trade tax.
    #[serde(default)]
    pub multiplier: Option<u32>,
    /// From when it is below what the law allows: from then on trade tax is refused until another is set.
    #[serde(default)]
    pub too_low_from: Option<String>,
}

/// The least trade tax multiplier from a day on (§ 16 Abs. 4 GewStG).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LeastMultiplier {
    /// The first day it applies, `YYYY-MM-DD`.
    pub from: String,
    /// The multiplier in percent.
    pub multiplier: u32,
}

/// An advance VAT return and when it is due.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct VatReturnDue {
    /// The first day of its period.
    pub from: String,
    /// The last day of its period.
    pub to: String,
    /// The day it is due.
    pub due: String,
}

/// The books at a glance.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Overview {
    /// The year.
    pub year: u16,
    /// The bank balance today.
    pub bank: Option<Amount>,
    /// The cash balance today.
    pub cash: Option<Amount>,
    /// Income of the year.
    pub income: Option<Amount>,
    /// Expenses of the year.
    pub expenses: Option<Amount>,
    /// The next advance VAT return from today.
    pub next_vat_return: Option<VatReturnDue>,
    /// Entries of bank statements not booked yet.
    pub open_entries: usize,
    /// Items on the review list.
    pub issues: usize,
    /// The last day closed.
    pub closed_until: Option<String>,
}

/// A line of a booking.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PostingView {
    /// The account's identity.
    pub account: String,
    /// Its national number.
    pub number: Option<String>,
    /// Its name.
    pub name: String,
    /// Debit positive, credit negative.
    pub amount: Amount,
    /// The tax code.
    pub tax: Option<String>,
}

/// A booking as the journal shows it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct JournalEntry {
    /// The event that recorded it.
    pub event: String,
    /// On a server, the name of the person who recorded it.
    pub by: Option<String>,
    /// Its date.
    pub date: String,
    /// Its text.
    pub text: String,
    /// What moved: the sum of its debits.
    pub amount: Amount,
    /// For a reversal, the event it reverses.
    pub reverses: Option<String>,
    /// The event that reversed it.
    pub reversed_by: Option<String>,
    /// Its lines.
    pub postings: Vec<PostingView>,
    /// The documents it rests on.
    pub documents: Vec<String>,
}

/// An account to choose from.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AccountView {
    /// Its identity.
    pub id: String,
    /// Its national number.
    pub number: Option<String>,
    /// Its name.
    pub name: String,
    /// `asset`, `liability`, `equity`, `income`, `expense`, `memo`.
    pub kind: String,
    /// The tax code postings on it carry, where it has one – an automatic account of DATEV.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax: Option<String>,
}

/// The balance of an account.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BalanceView {
    /// The account.
    pub account: String,
    /// Its national number.
    pub number: Option<String>,
    /// Its name.
    pub name: String,
    /// Debit positive.
    pub balance: Amount,
}

/// A tax code to choose from.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaxCodeView {
    /// The code: `de-in-19`.
    pub code: String,
    /// Its name.
    pub name: String,
}

/// A booking from a gross amount.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SimpleBooking {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// What it is about.
    pub text: String,
    /// The account: its national number or identity.
    pub account: String,
    /// The gross amount, VAT included, with a decimal point; negative for a refund.
    pub gross: String,
    /// The tax code; none for what VAT does not touch.
    pub tax: Option<String>,
    /// `bank` or `cash`.
    pub payment: String,
    /// The documents it rests on: identities of documents recorded.
    #[serde(default)]
    pub documents: Vec<String>,
    /// `YYYY-MM-DD`: the day it counts on where profit is determined by receipts and payments, if not its date – a
    /// regularly recurring payment within ten days of the turn of the year (§ 11 EStG).
    #[serde(default)]
    pub attributed: Option<String>,
}

/// A line of a booking to write.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Line {
    /// The account: its national number or identity.
    pub account: String,
    /// Debit positive, credit negative, with a decimal point.
    pub amount: String,
    /// The tax code.
    pub tax: Option<String>,
}

/// A booking in lines.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LinesBooking {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// What it is about.
    pub text: String,
    /// The lines; they balance.
    pub lines: Vec<Line>,
    /// `commercial` or `tax` for a booking that counts in that balance sheet only – where the tax balance sheet
    /// departs from the commercial one; absent for both.
    #[serde(default)]
    pub basis: Option<String>,
}

/// A reversal of a booking.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Reversal {
    /// The event that recorded the booking.
    pub event: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// Why.
    pub text: String,
}

/// What was written.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Written {
    /// The events, `sha256:…`.
    pub events: Vec<String>,
}

/// A report of the year.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ReportItem {
    /// Its identity: `de-ustva`.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The first day of its period.
    pub from: String,
    /// The last day of its period.
    pub to: String,
    /// When an advance VAT return is due.
    pub due: Option<String>,
    /// Whether this version lacks the rules of the year for it: it applies, but there are no figures yet.
    #[serde(default)]
    pub missing: bool,
}

/// A field of a report.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Field {
    /// The field: `81`, `1.112`.
    pub field: String,
    /// Its name on the form.
    pub name: Option<String>,
    /// Its amount.
    pub amount: Amount,
}

/// The figures of a report – a draft until tax advisers have reviewed its mapping.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Figures {
    /// Its identity.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The law module it was derived with, `name/version`.
    pub law: String,
    /// The fields with an amount.
    pub fields: Vec<Field>,
    /// For a balance sheet: the remaining terms of the positions (§ 268 Abs. 4 and 5 HGB).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terms: Vec<Terms>,
    /// For a balance sheet: how the tax balance sheet differs per position (Überleitungsrechnung).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reconciliation: Vec<Field>,
}

/// The remaining terms of a position of the balance sheet.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Terms {
    /// The position.
    pub field: String,
    /// Due within a year.
    pub up_to_one_year: Amount,
    /// Due after more than a year – those after five included.
    pub over_one_year: Amount,
    /// Due after more than five years.
    pub over_five_years: Amount,
    /// On accounts without a remaining term: to be divided by whoever draws up the balance sheet.
    pub unknown: Amount,
}

/// Closing the books up to a date.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Close {
    /// The last day closed, `YYYY-MM-DD`.
    pub to: String,
}

/// Reopening the latest closing.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Reopen {
    /// Why it is reopened.
    pub reason: String,
}

/// Something changed in a set of books – read again what is shown.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Change {
    /// The books.
    pub books: String,
}

/// A document recorded, or read and waiting to be recorded.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DocumentView {
    /// Its identity.
    pub id: String,
    /// `invoice`, `credit_note`, `receipt`, `bank_statement` …
    pub kind: String,
    /// Its number, e.g. the invoice number.
    pub number: Option<String>,
    /// The date it bears.
    pub date: String,
    /// The format of its original: `en16931-ubl`, `iso20022-camt.053` …
    pub format: Option<String>,
    /// The media type of its original.
    pub media_type: String,
    /// The file name it came with.
    pub name: Option<String>,
    /// The size of its original in bytes.
    pub size: u64,
    /// The amount due, for an invoice.
    pub due: Option<Amount>,
    /// Whether a booking rests on it.
    pub booked: bool,
    /// For an invoice: the other party as the invoice names it – the buyer of one an owner wrote, else the seller.
    pub party_name: Option<String>,
    /// The identity of the contact the other party is, once known.
    pub contact: Option<String>,
    /// The last day the law wants it kept, at least, `YYYY-MM-DD`.
    pub keep_until: Option<String>,
}

/// The contact the other party of an invoice is.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DocumentContact {
    /// A contact's identity; null for none.
    pub contact: Option<String>,
}

/// A booking proposed, not written.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BookingView {
    /// Its date.
    pub date: String,
    /// Its text.
    pub text: String,
    /// Its lines.
    pub postings: Vec<PostingView>,
}

/// What was read from the text of a receipt.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Reading {
    /// Who wrote it.
    pub issuer: Option<String>,
    /// The total.
    pub total: Option<Amount>,
    /// Whether it shows how the total divides by rates of VAT; if not, the proposal is without VAT.
    pub vat_read: bool,
}

/// A file read as a document: waiting to be recorded, with a booking proposal if one could be made.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ReadDocument {
    /// What to name when recording it, within the hour.
    pub pending: String,
    /// The document.
    pub document: DocumentView,
    /// The booking proposed.
    pub proposal: Option<BookingView>,
    /// What the text of a photo or a PDF without an e-invoice said; then the proposal rests on it and is to be checked.
    pub reading: Option<Reading>,
    /// Why an XML file was not read as an e-invoice.
    pub not_an_invoice: Option<String>,
    /// The contacts the other party of an e-invoice may be, the most certain first; the first is named already.
    pub contacts: Vec<ContactSuggestion>,
    /// The other party as a new contact, kept when `contact` is `new` on recording.
    pub new_contact: Option<Contact>,
}

/// Recording a document read: alone, or with its proposal – dated and worded as given.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Record {
    /// Whether to book the proposal with it.
    pub book: bool,
    /// The booking's date, `YYYY-MM-DD` – on a cash basis the day paid.
    pub date: Option<String>,
    /// The booking's text.
    pub text: Option<String>,
    /// For a receipt read from its text: the account of expense to book on instead of the one proposed, by number or
    /// identity.
    #[serde(default)]
    pub account: Option<String>,
    /// The contact of the other party of an e-invoice: a contact's identity, `new` to keep the new contact, empty
    /// for none; left out, the first suggestion stays.
    #[serde(default)]
    pub contact: Option<String>,
}

/// What reading a file of statements did.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Imported {
    /// The statements recorded.
    pub documents: Vec<String>,
    /// Statements read before, left out.
    pub known: usize,
    /// Entries new to the books.
    pub entries: usize,
    /// Entries an earlier statement showed already.
    pub shown_before: usize,
}

/// A proposal for an entry.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SuggestionView {
    /// `booked` – the payment booked before the statement came, booked again naming the entry –, `invoice` – an
    /// unbooked invoice it pays – or `history` – as the same party's last entry.
    pub source: String,
    /// The invoice's number, for `invoice`.
    pub number: Option<String>,
    /// The booking proposed.
    pub booking: BookingView,
}

/// An entry of a bank statement not booked yet.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OpenEntry {
    /// The statement.
    pub document: String,
    /// The entry's position in it, from 1.
    pub entry: u32,
    /// The IBAN of the account.
    pub iban: String,
    /// The day booked.
    pub date: String,
    /// The other party and the purpose.
    pub text: String,
    /// Positive money in, negative money out.
    pub amount: Amount,
    /// A proposal.
    pub suggestion: Option<SuggestionView>,
}

/// An entry of a bank statement.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EntryRef {
    /// The statement.
    pub document: String,
    /// The entry's position in it, from 1.
    pub entry: u32,
}

/// Booking an entry on an account, its amount as the gross amount.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BookEntry {
    /// The statement.
    pub document: String,
    /// The entry's position in it, from 1.
    pub entry: u32,
    /// The account: national number or identity.
    pub account: String,
    /// The tax code.
    pub tax: Option<String>,
    /// The text.
    pub text: String,
}

/// How many proposals were booked.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Accepted {
    /// Their number.
    pub count: usize,
}

/// An opening balance to book.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OpeningLine {
    /// The account: its national number or identity.
    pub account: String,
    /// What it held on the first day, with a decimal point: holdings positive, debts negative.
    pub amount: String,
}

/// Opening balances to book, once, against the opening balance sheet.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Opening {
    /// `YYYY-MM-DD`; the first day of the books when none.
    pub date: Option<String>,
    /// The text of the booking; "Anfangsbestände" when none.
    pub text: Option<String>,
    /// One per account.
    pub lines: Vec<OpeningLine>,
}

/// An opening balance booked.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OpeningBalance {
    /// The account's identity.
    pub account: String,
    /// Its national number, if it has one.
    pub number: Option<String>,
    /// Its name.
    pub name: String,
    /// What it held, debit positive.
    pub amount: Amount,
}

/// The opening balances of the books.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OpeningView {
    /// The first day of the books, `YYYY-MM-DD`.
    pub start: Option<String>,
    /// The balances booked, by account.
    pub balances: Vec<OpeningBalance>,
}

/// The seller's details on invoices.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct InvoiceProfile {
    /// The seller's name.
    pub name: String,
    /// Street and number.
    pub street: String,
    /// The postcode.
    pub postcode: String,
    /// The city.
    pub city: String,
    /// The country, ISO 3166-1 alpha-2: `DE`.
    pub country: String,
    /// The VAT identification number, if there is one.
    pub vat_id: Option<String>,
    /// The tax number at the tax office.
    pub tax_number: Option<String>,
    /// Whom to contact.
    pub contact: String,
    /// The phone number.
    pub phone: String,
    /// The e-mail address.
    pub email: String,
    /// The account to pay to.
    pub iban: String,
    /// The days until payment is due.
    pub payment_days: u16,
    /// What invoice numbers start with: `RE-`.
    pub prefix: String,
}

impl From<spezado_service::InvoiceProfile> for InvoiceProfile {
    fn from(p: spezado_service::InvoiceProfile) -> Self {
        let spezado_service::InvoiceProfile {
            name,
            street,
            postcode,
            city,
            country,
            vat_id,
            tax_number,
            contact,
            phone,
            email,
            iban,
            payment_days,
            prefix,
        } = p;
        InvoiceProfile {
            name,
            street,
            postcode,
            city,
            country,
            vat_id,
            tax_number,
            contact,
            phone,
            email,
            iban,
            payment_days,
            prefix,
        }
    }
}

impl From<InvoiceProfile> for spezado_service::InvoiceProfile {
    fn from(p: InvoiceProfile) -> Self {
        let InvoiceProfile {
            name,
            street,
            postcode,
            city,
            country,
            vat_id,
            tax_number,
            contact,
            phone,
            email,
            iban,
            payment_days,
            prefix,
        } = p;
        spezado_service::InvoiceProfile {
            name,
            street,
            postcode,
            city,
            country,
            vat_id,
            tax_number,
            contact,
            phone,
            email,
            iban,
            payment_days,
            prefix,
        }
    }
}

/// A customer.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Customer {
    /// Its identity; empty for a new one.
    #[serde(default)]
    pub id: String,
    /// The name.
    pub name: String,
    /// Street and number.
    pub street: String,
    /// The postcode.
    pub postcode: String,
    /// The city.
    pub city: String,
    /// The country, ISO 3166-1 alpha-2.
    pub country: String,
    /// Where invoices are sent: an e-mail address.
    pub email: String,
    /// The VAT identification number, if there is one.
    pub vat_id: Option<String>,
    /// The reference the customer asked for – a Leitweg-ID; the invoice number when none.
    pub reference: Option<String>,
}

impl From<spezado_service::Customer> for Customer {
    fn from(c: spezado_service::Customer) -> Self {
        let spezado_service::Customer { id, name, street, postcode, city, country, email, vat_id, reference } = c;
        Customer { id, name, street, postcode, city, country, email, vat_id, reference }
    }
}

impl From<Customer> for spezado_service::Customer {
    fn from(c: Customer) -> Self {
        let Customer { id, name, street, postcode, city, country, email, vat_id, reference } = c;
        spezado_service::Customer { id, name, street, postcode, city, country, email, vat_id, reference }
    }
}

/// A customer or a supplier of the owner, or both.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct Contact {
    /// Its identity; empty for a new one.
    #[serde(default)]
    pub id: String,
    /// The name.
    pub name: String,
    /// The owner supplies it.
    #[serde(default)]
    pub customer: bool,
    /// It supplies the owner.
    #[serde(default)]
    pub supplier: bool,
    /// The owner's number for it; a new one gets the next free one when left out.
    #[serde(default)]
    pub number: Option<String>,
    /// Street and number.
    #[serde(default)]
    pub street: String,
    /// The postcode.
    #[serde(default)]
    pub postcode: String,
    /// The city.
    #[serde(default)]
    pub city: String,
    /// The country, ISO 3166-1 alpha-2.
    #[serde(default)]
    pub country: String,
    /// The e-mail address.
    #[serde(default)]
    pub email: String,
    /// The telephone number.
    #[serde(default)]
    pub phone: String,
    /// The VAT identification number.
    #[serde(default)]
    pub vat_id: Option<String>,
    /// Another tax number.
    #[serde(default)]
    pub tax_number: Option<String>,
    /// The bank account, an IBAN.
    #[serde(default)]
    pub iban: Option<String>,
    /// The BIC.
    #[serde(default)]
    pub bic: Option<String>,
    /// What it asks to be named on invoices – a Leitweg-ID.
    #[serde(default)]
    pub reference: Option<String>,
    /// Whom to contact there.
    #[serde(default)]
    pub persons: Vec<ContactPerson>,
}

/// Whom to contact at a customer or a supplier.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct ContactPerson {
    /// Their identity; empty for a new one.
    #[serde(default)]
    pub id: String,
    /// The name.
    pub name: String,
    /// The e-mail address.
    #[serde(default)]
    pub email: String,
    /// The telephone number.
    #[serde(default)]
    pub phone: String,
}

impl From<spezado_service::ContactCard> for Contact {
    fn from(c: spezado_service::ContactCard) -> Self {
        let persons = c
            .persons
            .into_iter()
            .map(|p| ContactPerson { id: p.id, name: p.name, email: p.email, phone: p.phone })
            .collect();
        Contact {
            id: c.id,
            name: c.name,
            customer: c.customer,
            supplier: c.supplier,
            number: c.number,
            street: c.street,
            postcode: c.postcode,
            city: c.city,
            country: c.country,
            email: c.email,
            phone: c.phone,
            vat_id: c.vat_id,
            tax_number: c.tax_number,
            iban: c.iban,
            bic: c.bic,
            reference: c.reference,
            persons,
        }
    }
}

impl From<Contact> for spezado_service::ContactCard {
    fn from(c: Contact) -> Self {
        let persons = c
            .persons
            .into_iter()
            .map(|p| spezado_service::ContactPerson { id: p.id, name: p.name, email: p.email, phone: p.phone })
            .collect();
        spezado_service::ContactCard {
            id: c.id,
            name: c.name,
            customer: c.customer,
            supplier: c.supplier,
            number: c.number,
            street: c.street,
            postcode: c.postcode,
            city: c.city,
            country: c.country,
            email: c.email,
            phone: c.phone,
            vat_id: c.vat_id,
            tax_number: c.tax_number,
            iban: c.iban,
            bic: c.bic,
            reference: c.reference,
            persons,
        }
    }
}

/// A contact the other party of a document may be.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ContactSuggestion {
    /// The contact's identity.
    pub party: String,
    /// Its name.
    pub name: String,
    /// What matched: `vat_id`, `tax_number`, `bank_account` or `name`.
    pub by: String,
}

/// A fixed asset as the register shows it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AssetView {
    /// Its identity.
    pub id: String,
    /// What it is.
    pub name: String,
    /// The account it is kept on: its national number.
    pub account: String,
    /// `YYYY-MM-DD`.
    pub acquired: String,
    /// Its cost, without deductible VAT.
    pub cost: Amount,
    /// `straight_line`, `immediate`, `pool` or `none`.
    pub method: String,
    /// The useful life in months, on a straight line.
    pub months: Option<u16>,
    /// `YYYY-MM-DD`: the day it left, if it did.
    pub disposed: Option<String>,
    /// The book value at the day asked for.
    pub book_value: Amount,
}

/// A fixed asset to register.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NewAsset {
    /// What it is.
    pub name: String,
    /// The account of fixed assets: its national number or identity.
    pub account: String,
    /// `YYYY-MM-DD`.
    pub acquired: String,
    /// Its cost without deductible VAT, with a decimal point.
    pub cost: String,
    /// `straight_line`, `immediate`, `pool` or `none`.
    pub method: String,
    /// The useful life in months, for `straight_line`.
    #[serde(default)]
    pub months: Option<u16>,
}

/// A fixed asset leaving the business.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AssetDisposal {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// What it was sold for, without VAT, with a decimal point; absent when not sold.
    #[serde(default)]
    pub proceeds: Option<String>,
}

/// The year whose depreciation to book.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DepreciationYear {
    /// The calendar year.
    pub year: u16,
}

/// A customer kept.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Saved {
    /// Its identity.
    pub id: String,
}

/// A line of a new invoice.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct InvoiceLineInput {
    /// What was supplied.
    pub name: String,
    /// How much, with a decimal point: `2.5`.
    pub quantity: String,
    /// The unit, UN/ECE Recommendation 20: `HUR` hour, `DAY` day, `C62` piece.
    pub unit: String,
    /// The net price of one unit, with a decimal point.
    pub price: String,
    /// `de-out-19`, `de-out-7`, `de-out-0`, `de-out-exempt`, `de-out-13b`, `de-out-eu-service`, `de-out-ig-supply`
    /// or `de-out-export`; none for a small business.
    pub tax: Option<String>,
}

/// A new invoice.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NewInvoice {
    /// The customer's identity.
    pub customer: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// When the supply was made, `YYYY-MM-DD`; the invoice date when none.
    pub delivery: Option<String>,
    /// A note on the invoice.
    pub note: Option<String>,
    /// Why exempt lines (`de-out-exempt`) are exempt; a general statement when none.
    #[serde(default)]
    pub exemption: Option<String>,
    /// `xrechnung` – XML – or `zugferd` – a PDF with the XRechnung attached; `xrechnung` when none.
    #[serde(default)]
    pub format: Option<String>,
    /// The lines.
    pub lines: Vec<InvoiceLineInput>,
}

/// An invoice issued.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Issued {
    /// The document, whose original is the XRechnung or the ZUGFeRD PDF.
    pub document: String,
    /// The invoice number.
    pub number: String,
    /// The file name of its original: `RE-2026-001.xml`, `RE-2026-001.pdf`.
    pub name: String,
    /// The amount due.
    pub due: Amount,
}

/// The number the next invoice gets.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NextNumber {
    /// `RE-2026-004`.
    pub number: String,
}

/// Whether books are synchronised.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SyncStatus {
    /// The relay they are synchronised through; none when they are not.
    pub relay: Option<String>,
}

/// What a synchronisation did.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SyncReport {
    /// Events and originals received.
    pub received: usize,
    /// Events and originals sent.
    pub sent: usize,
    /// Devices added by invitation.
    pub added: Vec<String>,
    /// Whether this device still waits to be added.
    pub waiting: bool,
    /// What the relay refused for good, in its words: it stays on this device.
    pub rejected: Vec<String>,
}

/// Starting to synchronise books.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SyncStart {
    /// The address of the relay: `https://relay.example.org/relay/spezado`.
    pub relay: String,
    /// The key the relay asks for to found something new on it, if it does.
    #[serde(default)]
    pub key: Option<String>,
    /// What to call this device: `Laptop`.
    #[serde(default)]
    pub name: Option<String>,
}

/// The recovery code of books, shown once.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RecoveryCode {
    /// The space the books are in at the relay: recovering asks for it, too.
    pub space: String,
    /// 53 characters in groups of four.
    pub code: String,
}

/// An invitation for another device, good for a day.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SyncInvitation {
    /// The text to carry to the other device.
    pub invitation: String,
}

/// What an invited device may do.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct SyncInvite {
    /// `read`, `write` or `manage` – the person's own devices; `manage` when none.
    #[serde(default)]
    pub rights: Option<String>,
    /// The last day the device may read and write – an auditor's –; unlimited when absent.
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Date)]
    pub until: Option<librotenado::Date>,
}

/// A member removed.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Removed {
    /// Its name.
    pub name: String,
}

/// A device of synchronised books.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SyncDevice {
    /// Its identity, to remove it by.
    pub id: String,
    /// What it may do: `read`, `write` or `manage`.
    pub rights: String,
    /// What people call it.
    pub name: String,
    /// The device name it writes under; none for the recovery code.
    pub device: Option<String>,
    /// Whether it is the recovery code.
    pub recovery: bool,
    /// Whether it is this device.
    pub me: bool,
}

/// Joining books with an invitation.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SyncJoin {
    /// The invitation from the other device.
    pub invitation: String,
    /// What to call this device.
    #[serde(default)]
    pub name: Option<String>,
}

/// Recovering books with their recovery code.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SyncRecover {
    /// The address of the relay.
    pub relay: String,
    /// The space of the books, as starting to synchronise answered it with the code.
    pub space: String,
    /// The recovery code.
    pub code: String,
    /// What to call this device.
    #[serde(default)]
    pub name: Option<String>,
}

/// A set of books, by identity.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BooksRef {
    /// The identity of the books.
    pub books: String,
}

/// A filing of the books and where it stands.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct FilingView {
    /// Its identity.
    pub id: String,
    /// What it is: `vat_return`, `cash_basis_statement`, `annual_accounts`, `recapitulative_statement`.
    pub kind: String,
    /// The report it carries: `de-ustva`.
    pub report: String,
    /// The first day of its period.
    pub from: String,
    /// The last day of its period.
    pub to: String,
    /// `prepared`, `submitted`, `accepted` or `rejected`.
    pub state: String,
    /// The books changed since it was prepared so that its content would differ now.
    pub outdated: bool,
    /// The filing it corrects.
    pub corrects: Option<String>,
    /// The documents of what the authority returned.
    pub documents: Vec<String>,
    /// Its fields with an amount.
    pub fields: Vec<Field>,
    /// An entry about this filing is dated more than a day ahead: one not submitted is prepared again, as another.
    #[serde(default)]
    pub held_back: bool,
    /// What a person has to be shown and to confirm before it is submitted; none nearly always.
    pub warning: Option<FilingWarning>,
    /// The confirmations given on this device; the filing was sent after each, even if its answer never arrived.
    #[serde(default)]
    pub confirmations: Vec<Confirmation>,
}

/// What to show before a filing is submitted although entries are dated more than a day ahead.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct FilingWarning {
    /// Stands for exactly this warning; who confirms it sends it as `confirmed`.
    pub code: String,
    /// The entries, by device.
    pub held_back: Vec<HeldBack>,
    /// Filings of the same kind and period that may have been submitted already.
    pub maybe_sent: Vec<MaybeSent>,
}

/// A filing of which it is not certain whether it was submitted.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MaybeSent {
    /// Its identity.
    pub filing: String,
    /// What people call the device that prepared it.
    pub by: String,
}

/// A confirmation that a filing be submitted in spite of a warning.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Confirmation {
    /// Who: the person signed in, or the device.
    pub by: String,
    /// When, UTC: `2026-04-10T08:15:00Z`.
    pub at: String,
    /// What was shown, in English.
    pub shown: String,
}

/// Preparing the filing of a report.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PrepareFiling {
    /// The report: `de-ustva`, `de-zm`, `de-euer`.
    pub report: String,
    /// The first day of the period, `YYYY-MM-DD`.
    pub from: String,
    /// The last day of the period, `YYYY-MM-DD`.
    pub to: String,
}

/// Submitting a prepared filing.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Submit {
    /// A test submission the authority does not process; nothing is recorded.
    #[serde(default)]
    pub test: bool,
    /// The `code` of the filing's `warning`, once a person was shown it and confirmed; without it, or if the warning is
    /// another by now, the answer is 409.
    #[serde(default)]
    pub confirmed: Option<String>,
}

/// What the adapter answered.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SubmissionView {
    /// `submitted`, `accepted` or `rejected`.
    pub state: String,
    /// Whether it was a test submission.
    pub test: bool,
    /// How the authority explained a rejection.
    pub message: Option<String>,
    /// The file names of what the authority returned.
    pub receipts: Vec<String>,
}

/// The adapter of a country.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdapterView {
    /// The country, ISO 3166-1 alpha-2.
    pub country: String,
    /// Its address, if one is set.
    pub url: Option<String>,
}

/// Setting the adapter of a country.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SetAdapter {
    /// Its address: `https://…`, or `http://127.0.0.1:…` on this device.
    pub url: String,
    /// The token spezado authenticates itself with.
    pub token: String,
}

/// An employment as a list shows it (librotenado spec part 0013).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EmploymentView {
    /// Its identity.
    pub id: String,
    /// The employee, a person of the books.
    pub employee: String,
    /// The employee's name.
    pub name: String,
    /// The first day, `YYYY-MM-DD`.
    pub start: String,
    /// The last day, if it ends.
    pub end: Option<String>,
    /// The employer's number for the employee.
    pub number: Option<String>,
    /// The tax class; none with the flat tax.
    pub class: Option<u8>,
    /// The company number of the health insurer.
    pub insurer: Option<String>,
    /// The key of the contribution groups.
    pub contribution_group: Option<String>,
    /// The key of the group of persons.
    pub person_group: Option<String>,
}

/// A new employment under German law; the employee is described as a person by name.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NewEmployment {
    /// The employee's name.
    pub name: String,
    /// The first day, `YYYY-MM-DD`.
    pub start: String,
    /// The last day, if it ends.
    #[serde(default)]
    pub end: Option<String>,
    /// The employer's number for the employee.
    #[serde(default)]
    pub number: Option<String>,
    /// The employee's day of birth.
    #[serde(default)]
    pub born: Option<String>,
    /// The tax class, 1 to 6; none with `flat`.
    #[serde(default)]
    pub class: Option<u8>,
    /// Taxed at the flat rate of 2 % (minor employment).
    #[serde(default)]
    pub flat: bool,
    /// Taxed at the flat rate of 25 % (short-term employment, person group 110).
    #[serde(default)]
    pub short_term: bool,
    /// A minor employment in a private household.
    #[serde(default)]
    pub household: bool,
    /// For pensions paid: the year they began.
    #[serde(default)]
    pub pension_start_year: Option<u16>,
    /// For pensions paid: the pension of the first whole month.
    #[serde(default)]
    pub pension_start_monthly: Option<String>,
    /// Work after the standard retirement age with pension contributions of the employer (Aktivrente).
    #[serde(default)]
    pub active_pension: bool,
    /// The number of child allowances, e.g. `"1.5"`.
    #[serde(default)]
    pub children: Option<String>,
    /// The religious community that levies church tax: `ev`, `rk`, …
    #[serde(default)]
    pub church: Option<String>,
    /// The company number of the health insurer – for a minor employment the Minijob-Zentrale.
    pub insurer: String,
    /// The key of the contribution groups; default `1111`.
    #[serde(default)]
    pub contribution_group: Option<String>,
    /// The key of the group of persons; default `101`.
    #[serde(default)]
    pub person_group: Option<String>,
    /// The insurer's additional rate in percent, e.g. `"2.9"`.
    #[serde(default)]
    pub additional_rate: Option<String>,
    /// The employee pays the care surcharge for having no children.
    #[serde(default)]
    pub childless: bool,
    /// The children under 25 the care insurance counts.
    #[serde(default)]
    pub care_children: u8,
    /// The employee works in Saxony.
    #[serde(default)]
    pub saxony: bool,
    /// The rate of the levy U1 in percent.
    #[serde(default)]
    pub u1: Option<String>,
    /// The rate of the levy U2 in percent.
    #[serde(default)]
    pub u2: Option<String>,
}

/// A part of the wages.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PayItem {
    /// `wage`, `one_off`, `compensation`, `in_kind`, `tax_free` or `deduction`.
    pub kind: String,
    /// Its name on the payslip.
    pub name: String,
    /// Its amount in euros, with a decimal point.
    pub amount: String,
}

/// The payslip of an employment for a month, to compute or to record.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PayslipRequest {
    /// The employment.
    pub employment: String,
    /// The month, `YYYY-MM`.
    pub month: String,
    /// What the wages are made of.
    pub items: Vec<PayItem>,
    /// Records the payslip and books it; otherwise it is only computed.
    #[serde(default)]
    pub record: bool,
    /// The payslip this one corrects (Rückrechnung): its employment and month are taken; `employment` and `month`
    /// are then ignored.
    #[serde(default)]
    pub corrects: Option<String>,
    /// For a correction, the day the difference is paid, `YYYY-MM-DD`; default today.
    #[serde(default)]
    pub paid: Option<String>,
}

/// A payslip with its figures.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PayslipView {
    /// Its identity.
    pub id: String,
    /// The employment.
    pub employment: String,
    /// The first day of its period.
    pub from: String,
    /// The last day.
    pub to: String,
    /// The day paid.
    pub paid: String,
    /// What the wages are made of.
    pub items: Vec<PayItem>,
    /// The figures by name (librotenado spec part 0013), in euros.
    pub figures: std::collections::BTreeMap<String, String>,
    /// Whether it was recorded and booked.
    pub recorded: bool,
    /// The payslip it corrects, if it is a correction.
    pub replaces: Option<String>,
    /// Whether its wage tax is provisional: by the rules of the year before, as those of the year are not published; as
    /// a rule to be corrected when they are (§ 41c EStG).
    #[serde(default)]
    pub provisional: bool,
}

/// What the books do not hold of the taxes on profit of a year (librotenado spec part 0012).
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct ProfitTaxFacts {
    /// Losses carried forward for corporation or income tax, in euros.
    #[serde(default)]
    pub income_losses: Option<String>,
    /// Trade losses carried forward.
    #[serde(default)]
    pub trade_losses: Option<String>,
    /// The reduction for land (§ 9 Nr. 1 GewStG).
    #[serde(default)]
    pub land_reduction: Option<String>,
    /// Turnover and wages of the year, for the cap of donations; none if not stated.
    #[serde(default)]
    pub turnover_and_wages: Option<String>,
    /// The share held in corporations: `at_least_15`, `10_to_15`, `below_10`.
    #[serde(default)]
    pub holding: Option<String>,
    /// Hidden profit distributions (§ 8 Abs. 3 KStG).
    #[serde(default)]
    pub hidden_distributions: Option<String>,
    /// Hidden contributions booked as income.
    #[serde(default)]
    pub hidden_contributions: Option<String>,
    /// The part in a tax group: `member` or `parent`; none outside one.
    #[serde(default)]
    pub group: Option<String>,
    /// For a member: the compensation paid to outside shareholders.
    #[serde(default)]
    pub group_compensation: Option<String>,
    /// For a parent: the income attributed from the members.
    #[serde(default)]
    pub group_income: Option<String>,
    /// For a parent: their trade income.
    #[serde(default)]
    pub group_trade_income: Option<String>,
    /// Interest carried forward by the interest barrier.
    #[serde(default)]
    pub interest_carryforward: Option<String>,
    /// EBITDA carried forward.
    #[serde(default)]
    pub ebitda_carryforward: Option<String>,
    /// An exception of the interest barrier applies (§ 4h Abs. 2 EStG).
    #[serde(default)]
    pub interest_exception: bool,
}

/// Something to file or to pay, for a period, by a day.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Obligation {
    /// The report or what it is: `de-ustva`, `de-zm`, `de-lsta`, `de-bn`, `de-lstb`, an annual report.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The first day of its period, `YYYY-MM-DD`.
    pub from: String,
    /// The last day of its period.
    pub to: String,
    /// The day it is due; none where the law sets none.
    pub due: Option<String>,
    /// Whether this version lacks the rules of the year for it: it is due all the same, but there are no figures yet.
    #[serde(default)]
    pub missing: bool,
}
