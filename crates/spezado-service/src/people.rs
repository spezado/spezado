// SPDX-License-Identifier: AGPL-3.0-or-later
//! People on a server (`docs/server.md`): who has been here, and what each may do in which books. While the workspace
//! acts for someone, what is written says so ([`Author`]) and books they set up are theirs to manage. Whether someone
//! may do what they ask is for whoever lets them ask – the API – to check, with [`Workspace::rights_of`].

use std::collections::BTreeMap;

use librotenado::{BooksId, EventHash};
use serde::{Deserialize, Serialize};
use spezado_store::{Author, Rights};

use crate::{AppError, Workspace};

/// Where the people are kept in the workspace.
const PEOPLE: &str = "people";
/// The most characters of a name that are kept.
const NAME: usize = 200;

/// Someone who has signed in at the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerPerson {
    /// The identity of their account at the provider.
    pub account: String,
    /// Their name; the address or the account where the provider says none.
    pub name: String,
    /// Their address, if the provider has checked it.
    pub address: Option<String>,
    /// What they may do in which books.
    #[serde(default)]
    pub books: BTreeMap<BooksId, Rights>,
}

impl Workspace {
    /// Everyone who has signed in here, by name.
    pub fn people(&self) -> Result<Vec<ServerPerson>, AppError> {
        let stored = self.workspace_setting(PEOPLE)?.unwrap_or_else(|| "[]".into());
        serde_json::from_str(&stored).map_err(|error| AppError::People(error.to_string()))
    }

    fn keep_people(&self, mut people: Vec<ServerPerson>) -> Result<(), AppError> {
        people.sort_by(|a, b| (&a.name, &a.account).cmp(&(&b.name, &b.account)));
        self.set_workspace_setting(PEOPLE, &serde_json::to_string(&people).expect("people in JSON"))
    }

    /// Notes who signed in, if anything about them is new, and returns them. What the provider does not say this time
    /// stays as it was; an address that is theirs now is nobody else's.
    pub fn person_seen(
        &self,
        account: &str,
        name: Option<&str>,
        address: Option<&str>,
    ) -> Result<ServerPerson, AppError> {
        let mut people = self.people()?;
        let known = people.iter().position(|person| person.account == account);
        let mut person = known.map_or_else(
            || ServerPerson { account: account.into(), name: String::new(), address: None, books: BTreeMap::new() },
            |at| people.remove(at),
        );
        let before = known.is_some().then(|| person.clone());
        if let Some(address) = address {
            person.address = Some(address.to_lowercase());
        }
        let name = name.map(|name| name.trim().chars().take(NAME).collect::<String>()).filter(|name| !name.is_empty());
        if let Some(name) = name {
            person.name = name;
        } else if person.name.is_empty() {
            person.name = person.address.clone().unwrap_or_else(|| account.to_owned());
        }
        if before.as_ref() != Some(&person) {
            for other in people.iter_mut().filter(|other| person.address.is_some() && other.address == person.address) {
                other.address = None;
            }
            people.push(person.clone());
            self.keep_people(people)?;
        }
        Ok(person)
    }

    /// What an account may do in books; none: it does not see them.
    pub fn rights_of(&self, account: &str, books: &BooksId) -> Result<Option<Rights>, AppError> {
        Ok(self.people()?.iter().find(|person| person.account == account).and_then(|p| p.books.get(books).copied()))
    }

    /// Lets someone who has signed in here – named by their address or their account – into books, or changes what they
    /// may do there; `None` takes it away. Books that somebody manages keep somebody who does.
    pub fn set_rights(&mut self, books: &BooksId, who: &str, rights: Option<Rights>) -> Result<(), AppError> {
        self.get(books)?;
        let mut people = self.people()?;
        let who = who.trim();
        // An account is never taken for an address.
        let named = |person: &ServerPerson| {
            if who.contains('@') {
                person.address.as_deref() == Some(who.to_lowercase().as_str())
            } else {
                person.account == who
            }
        };
        let at = people.iter().position(named).ok_or_else(|| AppError::UnknownPerson(who.into()))?;
        let managers =
            |people: &[ServerPerson]| people.iter().filter(|p| p.books.get(books) == Some(&Rights::Manage)).count();
        let before = managers(&people);
        match rights {
            Some(rights) => _ = people[at].books.insert(books.clone(), rights),
            None => _ = people[at].books.remove(books),
        }
        if before > 0 && managers(&people) == 0 {
            return Err(AppError::LastManager);
        }
        self.keep_people(people)
    }

    /// Whom the workspace acts for from now on: a person of a server, or – none – whoever has the device.
    pub fn act_for(&mut self, person: Option<Author>) {
        self.acting = person;
    }

    /// The person the workspace acts for.
    pub fn acting(&self) -> Option<&Author> {
        self.acting.as_ref()
    }

    /// Everyone for whom events of books were written on a server, by event.
    pub fn authors(&self, books: &BooksId) -> Result<BTreeMap<EventHash, Author>, AppError> {
        let events = self.get(books)?.events().ordered();
        let of = |(hash, event): (EventHash, &librotenado::Event)| {
            Some((hash, self.store.author(books, &hash, event.device())?.clone()))
        };
        Ok(events.into_iter().filter_map(of).collect())
    }
}
