// SPDX-License-Identifier: AGPL-3.0-or-later
//! For tests: a day of their own, so that they say the same in every year.

use std::cell::Cell;

use librotenado::Date;

thread_local! {
    static TODAY: Cell<Option<Date>> = const { Cell::new(None) };
}

/// Makes `day` today for this thread, until another is set; none for the day of the clock.
pub fn set_today(day: Option<Date>) {
    TODAY.set(day);
}

/// The day set for this thread.
pub(crate) fn today() -> Option<Date> {
    TODAY.get()
}
