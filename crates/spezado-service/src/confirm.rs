// SPDX-License-Identifier: AGPL-3.0-or-later
//! Submitting a filing while entries of the books are dated too far ahead (`docs/filings.md`): the figures count them, and a
//! deadline does not wait for a clock, so a person decides – for each filing anew, having been shown what there is.

use librotenado::{BooksId, ContentHash, Filing, FilingId, FilingState};
use serde::{Deserialize, Serialize};
use spezado_store::HeldBack;

use crate::{AppError, FilingItem, Workspace};

/// The setting of a set of books with the confirmations of a filing, on this device.
fn setting_key(filing: &FilingId) -> String {
    format!("filing-confirmed:{filing}")
}

/// What is shown before a filing is submitted although entries are dated too far ahead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilingWarning {
    /// The filing it is about.
    pub filing: FilingId,
    /// The entries, by device.
    pub held_back: Vec<HeldBack>,
    /// Filings of the same kind and period that may have been submitted already.
    pub maybe_sent: Vec<MaybeSent>,
}

/// A filing dated too far ahead itself: whether it was submitted is not certain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaybeSent {
    /// The filing.
    pub filing: FilingId,
    /// What people call the device that prepared it.
    pub by: String,
}

impl FilingWarning {
    /// Stands for exactly this warning: who confirms gives it back. Another as soon as anything in it changes.
    pub fn code(&self) -> String {
        let hash = ContentHash::of(format!("{} {self}", self.filing).as_bytes()).to_string();
        hash[hash.len() - 12..].to_owned()
    }
}

impl std::fmt::Display for FilingWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "entries of these books are dated more than a day ahead – {}", crate::listed(&self.held_back))?;
        for sent in &self.maybe_sent {
            write!(
                f,
                "; filing {} of the same period, prepared by {}, may have been submitted already",
                sent.filing, sent.by
            )?;
        }
        Ok(())
    }
}

/// A confirmation that a filing be submitted in spite of a [`FilingWarning`]: kept on the device it was given on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirmation {
    /// Who: the person signed in to a server, or else this device.
    pub by: String,
    /// The identity of their account, on a server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// When, UTC: `2026-04-10T08:15:00Z`. The filing was sent after that.
    pub at: String,
    /// What was shown, in English.
    pub shown: String,
}

/// Whether two filings are of the same kind, for the same filer and period.
pub(crate) fn alike(a: &Filing, b: &Filing) -> bool {
    a.filer == b.filer && a.kind == b.kind && a.from == b.from && a.to == b.to
}

/// Of filings of one kind and period, the one that stands at the authority: submitted or accepted, and not corrected by
/// another that is.
pub(crate) fn standing<'a>(alike: impl Iterator<Item = &'a FilingItem>) -> Option<&'a FilingItem> {
    let filed: Vec<_> =
        alike.filter(|item| matches!(item.state, FilingState::Submitted | FilingState::Accepted)).collect();
    let corrected = |id: &FilingId| filed.iter().any(|item| item.filing.corrects.as_ref() == Some(id));
    filed.iter().rev().find(|item| !corrected(&item.filing.id)).copied()
}

impl Workspace {
    /// What to show before this filing is submitted; none if nothing is dated too far ahead. It is submitted with
    /// [`Workspace::submit_confirmed`].
    pub fn filing_warning(&self, books: &BooksId, filing: &FilingId) -> Result<Option<FilingWarning>, AppError> {
        let held_back = self.held_back(books)?;
        if held_back.is_empty() {
            return Ok(None);
        }
        let items = self.filings(books)?;
        let Some(this) = items.iter().find(|item| item.filing.id == *filing) else { return Ok(None) };
        let events = self.get(books)?.events();
        let maybe_sent = items
            .iter()
            .filter(|item| item.held_back && item.filing.id != *filing && alike(&item.filing, &this.filing))
            .filter(|item| matches!(item.state, FilingState::Prepared | FilingState::Rejected))
            .map(|item| {
                let device = events.ordered().iter().find_map(|(_, event)| match &event.payload {
                    librotenado::Payload::FilingPrepared { filing } if filing.id == item.filing.id => {
                        Some(event.time.device.clone())
                    }
                    _ => None,
                });
                let named = held_back.iter().find(|held| Some(&held.device) == device.as_ref());
                let by = named.map(|held| held.name.clone()).or_else(|| device.map(|device| device.to_string()));
                MaybeSent { filing: item.filing.id.clone(), by: by.unwrap_or_default() }
            })
            .collect();
        Ok(Some(FilingWarning { filing: filing.clone(), held_back, maybe_sent }))
    }

    /// The confirmations given on this device for a filing, in the order given.
    pub fn confirmations(&self, books: &BooksId, filing: &FilingId) -> Result<Vec<Confirmation>, AppError> {
        let Some(json) = self.store.setting(Some(books), &setting_key(filing))? else { return Ok(Vec::new()) };
        serde_json::from_str(&json).map_err(|e| AppError::Adapter(format!("the confirmations of {filing}: {e}")))
    }

    /// Refuses to submit a filing whose warning was not confirmed as it is now.
    pub(crate) fn confirmed(
        &self,
        books: &BooksId,
        filing: &FilingId,
        code: Option<&str>,
    ) -> Result<Option<FilingWarning>, AppError> {
        match self.filing_warning(books, filing)? {
            Some(warning) if code != Some(warning.code().as_str()) => Err(AppError::Unconfirmed(Box::new(warning))),
            warning => Ok(warning),
        }
    }

    /// Keeps who confirmed what, before the filing is sent.
    pub(crate) fn keep_confirmation(&self, books: &BooksId, warning: &FilingWarning) -> Result<(), AppError> {
        let mut all = self.confirmations(books, &warning.filing)?;
        let person = self.acting();
        all.push(Confirmation {
            by: person.map_or_else(|| self.device.to_string(), |person| person.name.clone()),
            account: person.map(|person| person.account.clone()),
            at: jiff::Timestamp::now().round(jiff::Unit::Second).unwrap_or_else(|_| jiff::Timestamp::now()).to_string(),
            shown: warning.to_string(),
        });
        let json = serde_json::to_string(&all).map_err(|e| AppError::Adapter(e.to_string()))?;
        Ok(self.store.set_setting(Some(books), &setting_key(&warning.filing), &json)?)
    }
}
