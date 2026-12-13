// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! A week of the calendar as a timetable (#32): its days side by side, the hours down the page,
//! each appointment a block as long as it lasts. What the blocks say is written by the caller,
//! in the owner's language and clock; here they are only placed and drawn, a week to a page.

use mailcraft_html::Rgb;

/// The most days one week's page has.
pub const MAX_WEEK_DAYS: usize = 7;
/// The most appointments drawn in one day of a week; what is past them is counted.
pub const MAX_DAY_ITEMS: usize = 64;
/// Minutes in a day: the latest an appointment's block reaches.
pub const DAY_MINUTES: u16 = 24 * 60;

/// One week, on a page of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Week {
    /// The line over it: its dates (and its number in the year).
    pub heading: String,
    /// Its days, left to right: at most [`MAX_WEEK_DAYS`].
    pub days: Vec<WeekDay>,
    /// The hours down the page: from the start of `first_hour` to the start of `last_hour`
    /// (at most 24, and after `first_hour`; anything else is mended when it is drawn).
    pub first_hour: u8,
    pub last_hour: u8,
    /// What each hour from `first_hour` on is called (`08:00`, `8 AM`); an hour without one
    /// is left unnamed.
    pub hour_labels: Vec<String>,
    /// What the colours mean, under the hours: each colour with its calendar's or category's
    /// name, in the order given (at most [`MAX_LEGEND`] are drawn).
    pub legend: Vec<(String, Rgb)>,
}

/// The most entries of a week's legend drawn.
pub const MAX_LEGEND: usize = 24;

/// A day of a week: a column.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeekDay {
    /// Its name over the column (`Mon 14.12.`).
    pub label: String,
    /// Shaded: outside the days asked for, or a day off.
    pub shaded: bool,
    /// What lasts all day (or several days), in the band under the day's name.
    pub all_day: Vec<WeekItem>,
    /// Appointments with times, in any order.
    pub items: Vec<WeekItem>,
}

/// An appointment as a block.
#[derive(Clone, Debug, PartialEq)]
pub struct WeekItem {
    /// When it starts and ends on this day, in minutes from midnight (`end` at most
    /// [`DAY_MINUTES`]); unused in the all-day band.
    pub start: u16,
    pub end: u16,
    /// Its times as said (`09:00 – 10:30`); empty for none.
    pub time: String,
    pub title: String,
    pub place: String,
    /// Its colour: its category's, or its calendar's.
    pub color: Rgb,
}

impl Default for WeekItem {
    fn default() -> WeekItem {
        WeekItem { start: 0, end: 0, time: String::new(), title: String::new(), place: String::new(), color: Rgb(0x3a, 0x6e, 0xc8) }
    }
}
