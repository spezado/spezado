// SPDX-License-Identifier: AGPL-3.0-or-later
//! Events dated more than a day ahead: by a device whose clock was wrong. A space at a
//! relay holds them back until their time has come (KPR 0012, 12). Books count them all the same – a sum without them would be
//! wrong, and an invoice number given twice –, and say so as long as it lasts.

use std::collections::BTreeMap;

use kernoid_core::log::{DeviceId, Hlc, Log};
use librotenado::{BooksId, Date, EventHash, EventSet};

use super::{Store, StoreError};

/// How far ahead of this device's clock an event is still taken as its time says, in milliseconds: as kernoid's spaces do.
const AHEAD: u64 = 24 * 60 * 60 * 1000;

/// Up to which time events count as dated rightly now, in milliseconds since 1970.
pub(crate) fn limit() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |since| since.as_millis() as u64).saturating_add(AHEAD)
}

/// An event dated too far ahead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ahead {
    /// The event – of the books, or of what is carried beside them.
    pub event: EventHash,
    /// The device that wrote it.
    pub device: DeviceId,
    /// Its time, in milliseconds since 1970.
    pub time: u64,
}

impl Ahead {
    pub(crate) fn new(event: EventHash, time: &Hlc) -> Self {
        Ahead { event, device: time.device.clone(), time: time.wall_ms }
    }

    /// Whether its time has not come yet.
    pub fn waits(&self) -> bool {
        self.time > limit()
    }
}

pub(crate) fn of(held_back: &Log) -> Vec<Ahead> {
    held_back.ordered().iter().map(|(hash, event)| Ahead::new(*hash, &event.time)).collect()
}

/// The events of a set of books ([`Store::load`]).
#[derive(Debug, Clone)]
pub struct Loaded {
    /// All of them.
    pub events: EventSet,
    /// The latest time of those not dated too far ahead: what this device writes comes after it.
    pub latest: Option<Hlc>,
    /// Those dated too far ahead, and what is carried beside the books and is.
    pub ahead: Vec<Ahead>,
}

/// What one device dated too far ahead in a set of books.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldBack {
    /// The device.
    pub device: DeviceId,
    /// What people call it.
    pub name: String,
    /// How many events.
    pub events: usize,
    /// The day the last of them is dated, where this device is; none if it is after the year 9999.
    pub until: Option<Date>,
}

impl std::fmt::Display for HeldBack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let HeldBack { name, events, .. } = self;
        match self.until {
            Some(until) => write!(f, "{events} by {name}, dated up to {until}"),
            None => write!(f, "{events} by {name}, dated after the year 9999"),
        }
    }
}

impl Store {
    /// Who dated what too far ahead in books, of the events [`Store::load`] named and whose time has not come since.
    pub fn held_back(&self, books: &BooksId, ahead: &[Ahead]) -> Result<Vec<HeldBack>, StoreError> {
        let mut devices: BTreeMap<&DeviceId, (usize, u64)> = BTreeMap::new();
        for event in ahead.iter().filter(|event| event.waits()) {
            let (events, last) = devices.entry(&event.device).or_default();
            *events += 1;
            *last = event.time.max(*last);
        }
        if devices.is_empty() {
            return Ok(Vec::new());
        }
        let kept = self.kept(books)?;
        let roster = self.streams.roster(&kept.space)?;
        let added: Vec<_> = roster.records().iter().flat_map(|record| &record.add_devices).collect();
        Ok(devices
            .into_iter()
            .map(|(device, (events, last))| HeldBack {
                device: device.clone(),
                name: added
                    .iter()
                    .find(|added| added.device == *device)
                    .map(|added| super::sharing::name_of(kept, added))
                    .or_else(|| kept.names.get(device).cloned())
                    .unwrap_or_else(|| device.to_string()),
                events,
                until: day(last),
            })
            .collect())
    }
}

fn day(ms: u64) -> Option<Date> {
    let moment = jiff::Timestamp::from_millisecond(i64::try_from(ms).ok()?).ok()?;
    let day = moment.to_zoned_datetime(jiff::tz::TimeZone::system()).date();
    Date::new(u16::try_from(day.year()).ok()?, day.month() as u8, day.day() as u8)
}
