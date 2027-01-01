// SPDX-License-Identifier: AGPL-3.0-or-later
//! Entries dated more than a day ahead, in books synchronised through a relay (`docs/sync.md`): they count, and the books
//! say so. What is written now stands before them in the agreed order of events, so that it cannot close the books, nor
//! change what one of them is about.

use std::collections::BTreeSet;

use librotenado::{BooksId, Payload};
use spezado_store::HeldBack;

use crate::{AppError, Workspace};

impl Workspace {
    /// Which devices dated entries of these books too far ahead, how many, and up to when; empty nearly always. As long as
    /// it is not, a program shows it, the books take no closing, and a filing is submitted only when confirmed
    /// ([`Workspace::filing_warning`]).
    pub fn held_back(&self, books: &BooksId) -> Result<Vec<HeldBack>, AppError> {
        match self.ahead.get(books) {
            Some(ahead) if !ahead.is_empty() => Ok(self.store.held_back(books, ahead)?),
            _ => Ok(Vec::new()),
        }
    }

    /// Refuses what needs the order of the books to be certain.
    pub(crate) fn nothing_held_back(&self, books: &BooksId, what: &'static str) -> Result<(), AppError> {
        let by = self.held_back(books)?;
        if by.is_empty() { Ok(()) } else { Err(AppError::HeldBack { what, by: by.into() }) }
    }

    /// What the entries of these books dated too far ahead are about.
    pub(crate) fn held_subjects(&self, books: &BooksId) -> BTreeSet<String> {
        let Some(events) = self.books.get(books).map(|books| books.events()) else { return BTreeSet::new() };
        let ahead = self.ahead.get(books).into_iter().flatten().filter(|event| event.waits());
        ahead
            .filter_map(|ahead| {
                let payload = &events.get(&ahead.event)?.payload;
                // A reopening names the event of the closing.
                let closing =
                    matches!(payload, Payload::PeriodClosed { .. }).then(|| format!("closing {}", ahead.event));
                closing.or_else(|| subject(payload))
            })
            .collect()
    }
}

/// What an event is about, if of several about the same one the order decides – the latest, or the first, or that one comes
/// before the other. None where it does not matter: a booking and its reversal count wherever they stand.
pub(crate) fn subject(payload: &Payload) -> Option<String> {
    Some(match payload {
        Payload::OrganisationDescribed { organisation } => format!("party {}", organisation.id),
        Payload::PersonDescribed { person } => format!("party {}", person.id),
        Payload::RelationDescribed { relation } => format!("relation {} {}", relation.owner, relation.party),
        Payload::OwnerAdded { owner } | Payload::OwnerRemoved { owner } => format!("owner {owner}"),
        Payload::OwnerConfigured { configuration } => {
            format!("configuration {} {}", configuration.owner, configuration.from)
        }
        Payload::InvoicingConfigured { invoicing } => format!("invoicing {}", invoicing.owner),
        Payload::SeriesAssigned { series } => format!("series {} {}", series.owner, series.device),
        Payload::DocumentRecorded { document } | Payload::DocumentCorrected { document, .. } => {
            format!("document {}", document.id)
        }
        Payload::AssetAcquired { asset } => format!("asset {}", asset.id),
        Payload::AssetDisposed { disposal } => format!("asset {}", disposal.asset),
        Payload::EmploymentDescribed { employment } => format!("employment {}", employment.id),
        Payload::PayslipRecorded { payslip } => format!("payslips {}", payslip.employment),
        Payload::PeriodReopened { closing, .. } => format!("closing {closing}"),
        Payload::FilingPrepared { filing } => format!("filing {}", filing.id),
        Payload::FilingSubmitted { filing, .. }
        | Payload::FilingAccepted { filing, .. }
        | Payload::FilingRejected { filing, .. } => format!("filing {filing}"),
        _ => return None,
    })
}
