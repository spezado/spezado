// SPDX-License-Identifier: AGPL-3.0-or-later
//! Books shared between devices and persons through a relay of kernoid's: bringing them there, inviting, joining,
//! recovering, removing. The encryption, the roster of devices and the protocol are kernoid's (KPR 0012).

use std::collections::BTreeSet;

use kernoid_base::SpaceId;
use kernoid_crypt::stream::{Device, DeviceKeyId, Permission};
use kernoid_spaces::streams::invitation_id;
use librotenado::{BooksId, Date};
use serde::{Deserialize, Serialize};

use super::{Carried, Kept, RecoveryCode, Store, StoreError, recovery_setting, refused};

/// Where the invitations are kept that let in for a time.
const LIMITED: &str = "limited invitations";
/// Where the books are kept that this device asked to join.
const JOINING: &str = "joining";
/// What tells the books of an invitation, behind what kernoid reads.
const BOOKS: &str = "&books=";

/// What a device may do in books.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rights {
    /// Read.
    Read,
    /// Read and write.
    Write,
    /// Also invite and remove devices and persons.
    Manage,
}

impl Rights {
    fn permissions(self) -> &'static [Permission] {
        match self {
            Rights::Read => &[],
            Rights::Write => &[Permission::Write],
            Rights::Manage => &[Permission::Write, Permission::Members, Permission::Purge],
        }
    }

    fn of(device: &Device) -> Self {
        if device.may(Permission::Members) {
            Rights::Manage
        } else if device.may(Permission::Write) {
            Rights::Write
        } else {
            Rights::Read
        }
    }

    /// `read`, `write` or `manage`.
    pub fn as_str(self) -> &'static str {
        match self {
            Rights::Read => "read",
            Rights::Write => "write",
            Rights::Manage => "manage",
        }
    }
}

impl std::str::FromStr for Rights {
    type Err = StoreError;

    fn from_str(text: &str) -> Result<Self, StoreError> {
        match text {
            "read" => Ok(Rights::Read),
            "write" => Ok(Rights::Write),
            "manage" => Ok(Rights::Manage),
            _ => Err(refused("rights are read, write or manage")),
        }
    }
}

/// What a synchronisation did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Records received: of the books and of what is carried beside them.
    pub received: usize,
    /// Events and originals sent.
    pub sent: usize,
    /// Devices added by invitation, by name.
    pub added: Vec<String>,
    /// Whether this device still waits to be added.
    pub waiting: bool,
    /// Devices removed because their time ran out.
    pub expired: usize,
    /// What the relay refused for good, in its words: it stays on this device, and nobody else sees it.
    pub rejected: Vec<String>,
    /// Records the relay handed out that were not taken – not authentic –, or that show one before them was left out.
    pub suspect: usize,
}

/// A device in shared books.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// Its identity, to remove it by.
    pub id: String,
    /// What it may do.
    pub rights: Rights,
    /// The last day it may read and write; none when unlimited.
    pub until: Option<Date>,
    /// What people call it.
    pub name: String,
    /// The device name it writes under; none for a recovery code.
    pub device: Option<String>,
    /// Whether it is a recovery code.
    pub recovery: bool,
    /// Whether it is this device.
    pub me: bool,
}

/// An invitation made here that lets in until a day.
#[derive(Debug, Serialize, Deserialize)]
struct Limited {
    space: SpaceId,
    invitation: String,
    until: Date,
}

/// The books an invitation is to, and the invitation as kernoid reads it.
fn read_invitation(text: &str) -> Result<(BooksId, &str), StoreError> {
    text.trim()
        .rsplit_once(BOOKS)
        .and_then(|(invitation, books)| Some((books.parse().ok()?, invitation)))
        .filter(|(_, invitation)| invitation_id(invitation).is_some())
        .ok_or_else(|| refused("not an invitation of spezado"))
}

/// The books an invitation is to.
pub fn books_of_invitation(text: &str) -> Result<BooksId, StoreError> {
    Ok(read_invitation(text)?.0)
}

impl Store {
    fn list<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<Vec<T>, StoreError> {
        let Some(json) = self.setting(None, key)? else { return Ok(Vec::new()) };
        serde_json::from_str(&json).map_err(refused)
    }

    fn set_list<T: Serialize>(&self, key: &str, list: &[T]) -> Result<(), StoreError> {
        self.set_setting(None, key, &serde_json::to_string(list).expect("JSON"))
    }

    /// The space of books here, or of books this device asked to join.
    fn space_of(&self, books: &BooksId) -> Result<Option<SpaceId>, StoreError> {
        let waiting = self.streams.waiting()?;
        let joining = self.list::<(BooksId, SpaceId)>(JOINING)?;
        let asked = joining.into_iter().find(|(of, space)| of == books && waiting.contains(space));
        Ok(asked.map(|(_, space)| space).or_else(|| self.books.get(books).map(|kept| kept.space.clone())))
    }

    /// The relay the books are synchronised through – also those this device asked to join –, if they are.
    pub fn relay(&self, books: &BooksId) -> Result<Option<String>, StoreError> {
        self.space_of(books)?.map(|space| Ok(self.streams.relay(&space)?)).transpose().map(Option::flatten)
    }

    /// The books that are synchronised, and those this device asked to join.
    pub fn synchronised(&self) -> Result<Vec<BooksId>, StoreError> {
        let joining = self.list::<(BooksId, SpaceId)>(JOINING)?;
        let all: BTreeSet<BooksId> = self.books.keys().cloned().chain(joining.into_iter().map(|(of, _)| of)).collect();
        let mut synchronised = Vec::new();
        for books in all {
            if self.relay(&books)?.is_some() {
                synchronised.push(books);
            }
        }
        Ok(synchronised)
    }

    /// What this device may do in books, as the roster said when it was last read.
    pub fn rights(&self, books: &BooksId) -> Result<Rights, StoreError> {
        let kept = self.kept(books)?;
        let me = self.streams.device_id(&kept.space)?;
        Ok(self.streams.roster(&kept.space)?.device(&me).map_or(Rights::Read, Rights::of))
    }

    /// Brings books to a relay – with `key` where the relay asks for one to found a space – and sends everything.
    /// Returns the space, which recovering asks for, and the recovery code: it is not kept here after that. `name` is
    /// what people call this device.
    pub fn share(
        &mut self,
        books: &BooksId,
        relay: &str,
        key: Option<&str>,
        name: Option<&str>,
    ) -> Result<(SpaceId, RecoveryCode), StoreError> {
        let space = self.kept(books)?.space.clone();
        let code = self
            .setting(None, &recovery_setting(&space))?
            .and_then(|code| code.parse().ok())
            .ok_or_else(|| refused("these books are synchronised already"))?;
        if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
            self.carry(&space, &Carried::DeviceNamed { name: name.trim().to_owned() })?;
        }
        let gate = self.gate.clone();
        // A publication that broke off goes on where it stopped; the code is kept until it is through.
        gate.with(|| self.streams.publish(&space, relay.trim(), key))?;
        self.set_setting(None, &recovery_setting(&space), "")?;
        self.read_spaces()?;
        Ok((space, code))
    }

    /// An invitation, good for a day: for another device of this device's person (`manage`), or for another person with
    /// less. The device is added when this one synchronises after it asked.
    pub fn invite(&self, books: &BooksId, rights: Rights, until: Option<Date>) -> Result<String, StoreError> {
        let kept = self.kept(books)?;
        if self.streams.relay(&kept.space)?.is_none() {
            return Err(refused("these books are not synchronised"));
        }
        if self.rights(books)? != Rights::Manage {
            return Err(refused("only a device that may manage the books invites"));
        }
        let invitation = self.streams.invite_with(&kept.space, rights != Rights::Manage, rights.permissions())?;
        if let Some(until) = until {
            let mut limited = self.list::<Limited>(LIMITED)?;
            let id = invitation_id(&invitation).expect("just made").to_string();
            limited.push(Limited { space: kept.space.clone(), invitation: id, until });
            self.set_list(LIMITED, &limited)?;
        }
        Ok(format!("{invitation}{BOOKS}{books}"))
    }

    /// Asks to join books with an invitation; they arrive with a synchronisation after the inviting device added this
    /// one. Books that are here already are joined only if they are on this device alone and it wrote nothing in them
    /// since they were taken over: what is only here then goes into the shared ones.
    pub fn join(&mut self, invitation: &str, name: Option<&str>) -> Result<BooksId, StoreError> {
        let (books, invitation) = read_invitation(invitation)?;
        if let Some(kept) = self.books.get(&books)
            && (self.streams.relay(&kept.space)?.is_some() || !self.streams.log(&kept.space, &kept.stream)?.is_empty())
        {
            return Err(refused("these books are on this device already"));
        }
        let gate = self.gate.clone();
        let space = gate.with(|| self.streams.join(invitation, name, name))?;
        let mut joining = self.list::<(BooksId, SpaceId)>(JOINING)?;
        joining.retain(|(of, _)| *of != books);
        joining.push((books.clone(), space));
        self.set_list(JOINING, &joining)?;
        Ok(books)
    }

    /// Brings books back to this device with their recovery code, when no other device is left. Returns which.
    pub fn recover(
        &mut self,
        relay: &str,
        space: &SpaceId,
        code: &RecoveryCode,
        name: Option<&str>,
    ) -> Result<(BooksId, Report), StoreError> {
        let gate = self.gate.clone();
        let _open = gate.open();
        let report = self.streams.recover(relay.trim(), space, code, name)?;
        self.read_spaces()?;
        let books = self.books.iter().find(|(_, kept)| kept.space == *space).map(|(books, _)| books.clone());
        let books = books.ok_or_else(|| refused("the space holds no books"))?;
        self.fetch_originals(&books)?;
        Ok((books, Report { received: report.received, ..Report::default() }))
    }

    /// Synchronises books: sends what this device wrote, adds devices that asked with an invitation from here,
    /// receives what others wrote with its originals, and removes devices whose time ran out by `today`.
    pub fn sync(&mut self, books: &BooksId, today: Date) -> Result<Report, StoreError> {
        let space = self.space_of(books)?.ok_or_else(|| refused(format!("no books {books} in the workspace")))?;
        if self.streams.relay(&space)?.is_none() {
            return Err(refused("these books are not synchronised"));
        }
        let gate = self.gate.clone();
        let _open = gate.open();
        let done = self.streams.sync(&space)?;
        let mut report = Report {
            received: done.received,
            sent: done.sent,
            waiting: done.waiting,
            rejected: done.rejected.iter().map(|rejected| rejected.reason.clone()).collect(),
            suspect: done.refused + done.missing,
            ..Report::default()
        };
        if report.waiting {
            return Ok(report);
        }
        let alone = self.books.get(books).filter(|kept| kept.space != space).cloned();
        self.read_spaces()?;
        if let Some(alone) = alone {
            self.take_in(books, &alone)?;
            report.sent += self.streams.sync(&space)?.sent;
        }
        let Some(kept) = self.books.get(books).cloned() else {
            return Err(refused("the space holds other books than the invitation said"));
        };

        // Until when a device may read is written once it is known which device came with the invitation.
        let mut limited = self.list::<Limited>(LIMITED)?;
        for (device, invitation) in done.added.iter().zip(&done.added_with) {
            let roster = self.streams.roster(&space)?;
            report.added.push(roster.device(device).map(|device| name_of(&kept, device)).unwrap_or_default());
            let invitation = invitation.to_string();
            if let Some(at) = limited.iter().position(|l| l.space == space && l.invitation == invitation) {
                self.carry(&space, &Carried::AccessEnds { device: *device, until: limited[at].until })?;
                limited.remove(at);
                self.set_list(LIMITED, &limited)?;
            }
        }
        if !done.added.is_empty() {
            self.read_spaces()?;
        }
        if self.rights(books)? == Rights::Manage {
            report.expired = self.remove_expired(books, today)?;
        }
        self.fetch_originals(books)?;
        Ok(report)
    }

    /// Removes the devices whose last day is over; returns how many.
    fn remove_expired(&mut self, books: &BooksId, today: Date) -> Result<usize, StoreError> {
        let kept = self.kept(books)?;
        let (space, ends) = (kept.space.clone(), kept.ends.clone());
        let roster = self.streams.roster(&space)?;
        let me = self.streams.device_id(&space)?;
        let over: Vec<&DeviceKeyId> = ends
            .iter()
            .filter(|(device, until)| **until < today && **device != me && roster.device(device).is_some())
            .map(|(device, _)| device)
            .collect();
        for device in &over {
            self.remove(&space, device)?;
        }
        if !over.is_empty() {
            self.streams.sync(&space)?;
        }
        Ok(over.len())
    }

    /// Removes a device; the only one of another person with that person.
    fn remove(&mut self, space: &SpaceId, device: &DeviceKeyId) -> Result<(), StoreError> {
        let roster = self.streams.roster(space)?;
        let person = roster.device(device).map(|device| device.person.clone());
        let person = person.ok_or_else(|| refused("no such device in these books"))?;
        if person != self.streams.person(space)? && roster.devices_of(&person).count() == 1 {
            self.streams.remove_person(space, &person)?;
        } else {
            self.streams.remove_device(space, device)?;
        }
        Ok(())
    }

    /// Fetches the originals of books this device does not hold yet, so that the books are whole without the relay.
    fn fetch_originals(&self, books: &BooksId) -> Result<(), StoreError> {
        let kept = self.kept(books)?;
        for parts in kept.originals.values().chain(&kept.imported) {
            if !self.streams.missing_originals(parts)?.is_empty() {
                self.streams.original(&kept.space, &kept.stream, parts)?;
            }
        }
        Ok(())
    }

    /// What is only in books that were on this device alone goes into the shared ones, and the space it was in is forgotten.
    fn take_in(&mut self, books: &BooksId, alone: &Kept) -> Result<(), StoreError> {
        let there = self.load(books)?;
        let mut only_here: Vec<Vec<u8>> = Vec::new();
        for parts in &alone.imported {
            let bundle = self.streams.original(&alone.space, &alone.stream, parts)?;
            for line in bundle.split(|byte| *byte == b'\n').filter(|line| !line.is_empty()) {
                if there.canonical(&librotenado::ContentHash::of(line)).is_none() {
                    only_here.push(line.to_vec());
                }
            }
        }
        if !only_here.is_empty() {
            if self.rights(books)? == Rights::Read {
                return Err(refused(
                    "this device has events of these books that the shared ones lack, and may not write there: export \
                     them and import them on a device that may",
                ));
            }
            for (hash, parts) in &alone.originals {
                let bytes = self.streams.original(&alone.space, &alone.stream, parts)?;
                debug_assert_eq!(librotenado::ContentHash::of(&bytes), *hash);
                self.put_original(&bytes)?;
            }
            let lines: Vec<&[u8]> = only_here.iter().map(Vec::as_slice).collect();
            self.import(books, &lines)?;
        }
        Ok(self.streams.forget(&alone.space)?)
    }

    /// The devices of shared books, as last synchronised.
    pub fn members(&self, books: &BooksId) -> Result<Vec<Member>, StoreError> {
        let kept = self.kept(books)?;
        let me = self.streams.device_id(&kept.space)?;
        Ok(self
            .streams
            .roster(&kept.space)?
            .devices()
            .map(|device| Member {
                id: device.id.to_string(),
                rights: Rights::of(device),
                until: kept.ends.get(&device.id).copied(),
                name: name_of(kept, device),
                device: device.proof.is_none().then(|| device.device.to_string()),
                recovery: device.proof.is_some(),
                me: device.id == me,
            })
            .collect())
    }

    /// Removes a device or person from the books, by its name, device name or identity: the books get a new key, which
    /// it does not. What it has read, it may have kept. Returns its name.
    pub fn remove_member(&mut self, books: &BooksId, who: &str) -> Result<String, StoreError> {
        let members = self.members(books)?;
        let mut matching = members.iter().filter(|m| m.id == who || m.name == who || m.device.as_deref() == Some(who));
        let member = matching.next().ok_or_else(|| refused(format!("no device {who:?} in these books")))?;
        if matching.next().is_some() {
            return Err(refused(format!("several devices are named {who:?}: name the one by its identity")));
        }
        if member.me {
            return Err(refused("this device cannot remove itself"));
        }
        let space = self.kept(books)?.space.clone();
        let gate = self.gate.clone();
        let _open = gate.open();
        self.remove(&space, &member.id.parse().map_err(|_| refused("not a device's identity"))?)?;
        // The next generation of every stream, so that nothing more reaches it.
        self.streams.sync(&space)?;
        Ok(member.name.clone())
    }
}

/// What people call a device: what it said, what the roster says, its device name.
fn name_of(kept: &Kept, device: &Device) -> String {
    let said = kept.names.get(&device.device).cloned();
    said.or_else(|| device.name.clone()).unwrap_or_else(|| device.device.to_string())
}
