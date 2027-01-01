// SPDX-License-Identifier: AGPL-3.0-or-later
//! Books shared between devices and persons: the store does it on kernoid's spaces ([`spezado_store`]); here the
//! workspace takes in what arrived.

use std::collections::BTreeMap;

use librotenado::{BooksId, Date};
use spezado_store::{KeyPlace, Member, RecoveryCode, Report, Rights, books_of_invitation};

use crate::{AppError, Workspace};

impl Workspace {
    /// Where the key of the workspace is kept on this device.
    pub fn key_place(&self) -> KeyPlace {
        self.store.key_place()
    }

    /// The relay the books are synchronised through, if they are.
    pub fn sync_relay(&self, books: &BooksId) -> Result<Option<String>, AppError> {
        Ok(self.store.relay(books)?)
    }

    /// The books synchronised on this device, and those it has asked to join.
    pub fn synchronised(&self) -> Result<Vec<BooksId>, AppError> {
        Ok(self.store.synchronised()?)
    }

    /// What this device may do in synchronised books, as last seen; none when they are not synchronised.
    pub fn sync_rights(&self, books: &BooksId) -> Result<Option<Rights>, AppError> {
        if !self.books.contains_key(books) || self.store.relay(books)?.is_none() {
            return Ok(None);
        }
        Ok(Some(self.store.rights(books)?))
    }

    /// Starts synchronising books through a relay – with `key` where it asks for one to found a space – and sends
    /// everything. Returns the space's identity and the recovery code, which the person keeps on paper: together they
    /// bring the books back when every device is lost. `name` is what people call this device.
    pub fn start_sync(
        &mut self,
        books: &BooksId,
        relay: &str,
        key: Option<&str>,
        name: Option<&str>,
    ) -> Result<(String, RecoveryCode), AppError> {
        self.get(books)?;
        // What spezado 0.1 kept on this device only goes into the books, to travel with them.
        self.migrate_invoicing(books)?;
        let (space, code) = self.store.share(books, relay, key, name)?;
        // At a relay, other times count as too far ahead than on this device alone.
        self.take_in(books)?;
        Ok((space.to_string(), code))
    }

    /// An invitation for another device – the person's own, with `manage`, or another person's with less –, good for a
    /// day; the device joins with it, and the next synchronisation here adds it with these rights.
    pub fn invite(&self, books: &BooksId, rights: Rights, until: Option<Date>) -> Result<String, AppError> {
        self.get(books)?;
        Ok(self.store.invite(books, rights, until)?)
    }

    /// Asks to join books with an invitation from another device; the books arrive once that device has added this
    /// one, at a later synchronisation.
    pub fn join(&mut self, invitation: &str, name: Option<&str>) -> Result<BooksId, AppError> {
        Ok(self.store.join(invitation, name)?)
    }

    /// Brings books back to this device with their recovery code, when no other device is left. Returns which.
    pub fn recover(
        &mut self,
        relay: &str,
        space: &str,
        code: &RecoveryCode,
        name: Option<&str>,
    ) -> Result<(BooksId, Report), AppError> {
        let space =
            space.trim().parse().map_err(|_| AppError::Sync(format!("not the identity of a space: {space}")))?;
        let (books, mut report) = self.store.recover(relay, &space, code, name)?;
        self.take_in(&books)?;
        report.received = self.get(&books)?.events().len();
        Ok((books, report))
    }

    /// The devices of synchronised books, as last read from the relay.
    pub fn sync_members(&self, books: &BooksId) -> Result<Vec<Member>, AppError> {
        self.get(books)?;
        Ok(self.store.members(books)?)
    }

    /// Removes a device or person from the books – by its name, device name or identity: the books get a new key, which
    /// it does not. What it has read, it may have kept.
    pub fn remove_member(&mut self, books: &BooksId, who: &str) -> Result<String, AppError> {
        self.get(books)?;
        let name = self.store.remove_member(books, who)?;
        self.take_in(books)?;
        Ok(name)
    }

    /// Synchronises books: sends what this device wrote, adds devices that asked with an invitation from here, receives
    /// what others wrote.
    pub fn sync(&mut self, books: &BooksId) -> Result<Report, AppError> {
        let count = |workspace: &Self| workspace.books.get(books).map_or(0, |books| books.events().len());
        let before = count(self);
        let mut report = self.store.sync(books)?;
        // What is dated too far ahead is not among the received, and counts.
        if !report.waiting && (report.received > 0 || report.held_back > 0 || before == 0) {
            self.take_in(books)?;
        }
        // Of the books, without what spezado carries beside them.
        report.received = count(self).saturating_sub(before);
        Ok(report)
    }

    /// Synchronises every set of books that is: see [`Workspace::sync`]. What fails for one does not keep the others.
    pub fn sync_all(&mut self) -> Result<BTreeMap<BooksId, Result<Report, AppError>>, AppError> {
        let mut reports = BTreeMap::new();
        for books in self.synchronised()? {
            let report = self.sync(&books);
            reports.insert(books, report);
        }
        Ok(reports)
    }

    /// The books an invitation is to.
    pub fn invited_to(invitation: &str) -> Result<BooksId, AppError> {
        Ok(books_of_invitation(invitation)?)
    }
}
