// SPDX-License-Identifier: AGPL-3.0-or-later
//! Receipts: a photo or a PDF is read in the archive ([`spezado_receipts`], on aktujo) and becomes a booking proposal;
//! once recorded it is locked for as long as the law wants it kept, and found again by its words.
//!
//! The archive only adds to the books: they carry each original themselves, and what the archive lacks – after a
//! synchronisation, an import, a failure – is taken in from there.

use std::{
    cell::{RefCell, RefMut},
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use librotenado::{
    AccountId, AccountKind, Booking, BooksId, ContentHash, CurrencyTable, Date, Document, DocumentId, DocumentKind,
    Money, PartyId, Payload, Posting,
};
use spezado_receipts::{ReadIn, Reading, ReceiptError, Receipts, SpaceId, is_readable};

use crate::{AppError, SimpleEntry, Workspace, now_ms};

/// The folder of the archive in a workspace.
const FOLDER: &str = "receipts";
/// The workspace setting that holds the key of the archive, inside the encrypted database.
const KEY: &str = "receipts-key";
/// The rates of VAT in percent that are looked for on a receipt.
const RATES: [u32; 2] = [19, 7];

/// How long whoever reads a file in waits for it to be read, unless [`Workspace::receipt_patience`] says otherwise. After that
/// it is a document without a proposal; it is read all the same, in the background.
const PATIENCE: Duration = Duration::from_secs(5 * 60);

/// The archive, opened when it is first needed.
#[derive(Debug)]
pub(crate) struct Archive {
    receipts: RefCell<Option<Receipts>>,
    read_in: ReadIn,
    patience: Duration,
    /// The originals known to be there and locked.
    kept: BTreeSet<(BooksId, ContentHash)>,
}

impl Default for Archive {
    fn default() -> Self {
        let (receipts, kept) = Default::default();
        Archive { receipts, read_in: ReadIn::OwnProcess, patience: PATIENCE, kept }
    }
}

impl From<ReceiptError> for AppError {
    fn from(error: ReceiptError) -> Self {
        AppError::Receipts(error.to_string())
    }
}

/// The hash of an original as the archive writes it: SHA-256 as well.
fn hash_of(hash: &ContentHash) -> spezado_receipts::Sha256Hash {
    hash.to_string().parse().expect("a SHA-256 in hexadecimal digits")
}

impl Workspace {
    /// Where receipts are read; without a word, in processes of their own. For tests, which cannot start themselves again.
    pub fn read_receipts_in(&mut self, read_in: ReadIn) {
        self.archive.read_in = read_in;
    }

    /// How long [`Workspace::read_document`] waits for a receipt to be read. Who serves several people waits outside the
    /// workspace, with [`Workspace::receipt_waits`], and says zero here.
    pub fn receipt_patience(&mut self, patience: Duration) {
        self.archive.patience = patience;
    }

    fn receipts(&self) -> Result<RefMut<'_, Receipts>, AppError> {
        let mut opened = self.archive.receipts.borrow_mut();
        if opened.is_none() {
            let key = match self.store.setting(None, KEY)? {
                Some(key) => {
                    key.parse::<spezado_receipts::Sha256Hash>().map_err(|e| AppError::Receipts(e.to_string()))?
                }
                None => {
                    // 32 random bytes, written the way a hash is.
                    let key = spezado_receipts::Sha256Hash(kernoid_core::random());
                    self.store.set_setting(None, KEY, &key.to_string())?;
                    key
                }
            };
            *opened = Some(Receipts::open(&self.store.directory().join(FOLDER), key.0, self.archive.read_in)?);
        }
        Ok(RefMut::map(opened, |opened| opened.as_mut().expect("opened")))
    }

    fn receipts_of(&self, books: &BooksId) -> Result<(RefMut<'_, Receipts>, SpaceId), AppError> {
        let receipts = self.receipts()?;
        let space = receipts.space(books.as_str())?;
        Ok((receipts, space))
    }

    /// Puts a file that is to be read as a document into the archive, unless it carries an e-invoice, and says under
    /// which hash it waits to be read, if it does: whoever serves several people asks [`Workspace::receipt_waits`] until it
    /// no longer does, without holding the workspace meanwhile, and then calls [`Workspace::read_document`].
    pub fn take_receipt(
        &self,
        books: &BooksId,
        name: Option<&str>,
        bytes: &[u8],
    ) -> Result<Option<ContentHash>, AppError> {
        let media_type = crate::workflows::media_type(bytes);
        let carries_invoice = || librotenado::en16931::read_pdf(bytes, &CurrencyTable::v0_1()).is_ok();
        if !is_readable(media_type) || (media_type == "application/pdf" && carries_invoice()) {
            return Ok(None);
        }
        self.get(books)?;
        let (receipts, space) = self.receipts_of(books)?;
        receipts.take(&space, name.unwrap_or_default(), media_type, bytes)?;
        let hash = ContentHash::of(bytes);
        Ok(receipts.waits(&space, &hash_of(&hash))?.then_some(hash))
    }

    /// Whether a file in the archive still waits to be read.
    pub fn receipt_waits(&self, books: &BooksId, hash: &ContentHash) -> Result<bool, AppError> {
        self.get(books)?;
        let (receipts, space) = self.receipts_of(books)?;
        Ok(receipts.waits(&space, &hash_of(hash))?)
    }

    /// Reads a photo or a PDF that carries no e-invoice; none if there is nothing to read in it.
    pub(crate) fn read_receipt(
        &self,
        books: &BooksId,
        name: Option<&str>,
        document: &Document,
        bytes: &[u8],
    ) -> Result<Option<Reading>, AppError> {
        if !is_readable(&document.original.media_type) {
            return Ok(None);
        }
        let (receipts, space) = self.receipts_of(books)?;
        receipts.sweep(&space, now_ms())?;
        receipts.take(&space, name.unwrap_or_default(), &document.original.media_type, bytes)?;
        Ok(receipts.read(&space, &hash_of(&document.original.hash), &RATES, self.archive.patience)?)
    }

    /// The booking proposed from a receipt read: its total, divided by the rates of VAT it shows, on the account the
    /// last booking with the same issuer went to unless `account` says another, else on the standard account of expenses – paid on the day of the
    /// receipt. None without a total in the owner's currency.
    pub fn receipt_booking(
        &self,
        books: &BooksId,
        owner: &PartyId,
        document: &Document,
        reading: &Reading,
        payment: &AccountId,
        account: Option<AccountId>,
    ) -> Result<Option<Booking>, AppError> {
        let date = document.date;
        let (configuration, ..) = self.law_for(books, owner, date)?;
        let Some((total, currency)) = &reading.total else { return Ok(None) };
        // Totals are read in hundredths.
        let places = CurrencyTable::v0_1().get(&configuration.currency).and_then(|c| c.base_units_per_unit());
        if *total <= 0 || *currency != configuration.currency.to_string() || places != Some(100) {
            return Ok(None);
        }
        let standard = self.standard_accounts(books, owner, date)?;
        let account = match (account, &reading.issuer) {
            (Some(account), _) => account,
            (None, Some(issuer)) => self.account_of_issuer(books, owner, issuer)?.unwrap_or(standard.expenses),
            (None, None) => standard.expenses,
        };
        // Input tax only for who deducts it.
        let deducts = configuration.vat.as_ref().is_some_and(|vat| vat.scheme.as_str() == "de-regular");
        let parts: Vec<(i128, Option<librotenado::TaxCode>)> = if deducts && !reading.vat.is_empty() {
            let code = |rate: u32| format!("de-in-{rate}").parse().ok();
            reading.vat.iter().map(|part| (part.gross, code(part.rate))).collect()
        } else {
            vec![(*total, None)]
        };
        let text = [reading.issuer.as_deref(), reading.number.as_deref()].into_iter().flatten().collect::<Vec<_>>();
        let text = if text.is_empty() { document.original.name.clone().unwrap_or_default() } else { text.join(" ") };
        let money = |units| Money::new(units, configuration.currency.clone()).expect("within the total");
        let mut whole: Option<Booking> = None;
        for (gross, tax) in parts {
            let entry = SimpleEntry {
                owner: owner.clone(),
                date,
                text: text.clone(),
                account: account.clone(),
                gross: money(gross),
                tax,
                payment: payment.clone(),
                documents: vec![document.id.clone()],
                attributed: None,
            };
            let mut part = self.simple_booking(books, &entry)?;
            match &mut whole {
                None => whole = Some(part),
                Some(whole) => {
                    // One payment for all parts: the last line of each.
                    whole.postings.pop();
                    part.postings.pop();
                    whole.postings.append(&mut part.postings);
                    whole.postings.push(payment_posting(owner, payment, money(-*total)));
                }
            }
        }
        Ok(whole)
    }

    /// The account of expense the last booking went to whose text names `issuer`.
    fn account_of_issuer(&self, books: &BooksId, owner: &PartyId, issuer: &str) -> Result<Option<AccountId>, AppError> {
        let events = self.get(books)?.events();
        let kinds = events.account_kinds(&self.chart);
        let issuer = issuer.to_lowercase();
        Ok(events.ordered().into_iter().rev().find_map(|(_, event)| {
            let Payload::BookingRecorded { booking } = &event.payload else { return None };
            if !booking.text.to_lowercase().contains(&issuer) {
                return None;
            }
            let expense = |p: &&Posting| p.owner == *owner && kinds.get(&p.account) == Some(&AccountKind::Expense);
            booking.postings.iter().find(expense).map(|p| p.account.clone())
        }))
    }

    /// The last day a document must be kept, by the law that applies to the owner; none where it says nothing.
    pub fn keep_until(&self, books: &BooksId, owner: &PartyId, kind: DocumentKind, date: Date) -> Option<Date> {
        // A document may be older than the books: the law of today then.
        let module = self.law_for(books, owner, date).or_else(|_| self.law_for(books, owner, crate::today())).ok()?.3;
        module.keep_until(kind, date)
    }

    /// Brings the archive up to the books: takes in what was recorded and is missing, and locks it while it must be
    /// kept. What cannot be fetched now stays for the next time.
    pub fn archive_receipts(&mut self, books: &BooksId) -> Result<(), AppError> {
        let recorded: BTreeMap<ContentHash, Document> = self
            .documents(books)?
            .into_iter()
            .map(|(_, document)| (document.original.hash, document))
            .filter(|(hash, document)| {
                is_readable(&document.original.media_type) && !self.archive.kept.contains(&(books.clone(), *hash))
            })
            .collect();
        if recorded.is_empty() {
            return Ok(());
        }
        let owner = self.get(books)?.events().owners().first().map(|owner| (*owner).clone());
        let mut kept = Vec::new();
        {
            let (receipts, space) = self.receipts_of(books)?;
            for (hash, document) in recorded {
                let there = hash_of(&hash);
                if !receipts.holds(&space, &there)? {
                    let Ok(Some(bytes)) = self.store.original(&hash) else { continue };
                    let name = document.original.name.as_deref().unwrap_or_default();
                    receipts.take(&space, name, &document.original.media_type, &bytes)?;
                }
                let until = owner.as_ref().and_then(|o| self.keep_until(books, o, document.kind, document.date));
                let reason =
                    until.map_or_else(|| "in the books".to_owned(), |day| format!("in the books, kept until {day}"));
                receipts.keep(&space, &there, &reason)?;
                kept.push((books.clone(), hash));
            }
        }
        self.archive.kept.extend(kept);
        Ok(())
    }

    /// Brings the archive up to all books and has it read what waits, for at most `patience`; whether all is read. The
    /// rest is read in the background, as long as the workspace is open.
    pub fn read_receipts(&mut self, patience: Duration) -> Result<bool, AppError> {
        for books in self.books.keys().cloned().collect::<Vec<_>>() {
            self.archive_receipts(&books)?;
        }
        if self.archive.receipts.borrow().is_none() && !self.store.directory().join(FOLDER).exists() {
            return Ok(true);
        }
        Ok(self.receipts()?.read_all(patience)?)
    }

    /// The documents recorded that hold `words`: in the text of the receipt – aktujo's query language, `"two words"`,
    /// `-without`, `one OR other` –, or in the number, the file name or the other party's name.
    pub fn find_documents(&self, books: &BooksId, words: &str) -> Result<BTreeSet<DocumentId>, AppError> {
        let documents = self.documents(books)?;
        let found = if documents.iter().any(|(_, d)| is_readable(&d.original.media_type)) {
            let (receipts, space) = self.receipts_of(books)?;
            receipts.search(&space, words)?
        } else {
            BTreeMap::new()
        };
        let words = words.to_lowercase();
        let says = |text: &str| text.to_lowercase().contains(&words);
        Ok(documents
            .into_iter()
            .filter(|(_, d)| {
                found.contains_key(&hash_of(&d.original.hash))
                    || d.number.as_deref().is_some_and(says)
                    || d.original.name.as_deref().is_some_and(says)
                    || d.invoice.as_ref().is_some_and(|i| says(&i.seller.name) || says(&i.buyer.name))
            })
            .map(|(_, d)| d.id)
            .collect())
    }
}

fn payment_posting(owner: &PartyId, account: &AccountId, amount: Money) -> Posting {
    Posting { owner: owner.clone(), account: account.clone(), amount, note: None, tax: None, exchange: None }
}
