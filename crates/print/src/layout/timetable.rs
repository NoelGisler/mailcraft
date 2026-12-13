// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! A week drawn as a timetable (#32): a row of day names, a band of what lasts all day, and a
//! grid of hours under them, each appointment a block from its start to its end. Appointments
//! that overlap share their day's column side by side. The whole week is one slab: it fills the
//! room it is given and is never cut across pages.

use mailcraft_html::{LineStyle, Rgb, Span};

use super::{Ctx, MUTED, Op, Para, Slab, TEXT, TextLine, paragraph, text_line};
use crate::font::Style;
use crate::week::{DAY_MINUTES, MAX_DAY_ITEMS, MAX_LEGEND, MAX_WEEK_DAYS, Week, WeekItem};

/// A working day's name: a soft blue pill with dark blue text.
const HEAD: Rgb = Rgb(0xe1, 0xea, 0xfa);
const HEAD_TEXT: Rgb = Rgb(0x23, 0x45, 0x7a);
/// A day off's name, and its column: warm instead of blue.
const OFF_HEAD: Rgb = Rgb(0xf7, 0xea, 0xd9);
const OFF_TEXT: Rgb = Rgb(0x7a, 0x52, 0x24);
const SHADE: Rgb = Rgb(0xfd, 0xf8, 0xf1);
/// Every other hour, faintly: the eye follows a row across the week.
const BAND: Rgb = Rgb(0xf6, 0xf8, 0xfc);
const OFF_BAND: Rgb = Rgb(0xfa, 0xf2, 0xe7);
const GRID: Rgb = Rgb(0xd9, 0xdf, 0xe8);
const HALF: Rgb = Rgb(0xe8, 0xec, 0xf2);
const HOUR_TEXT: Rgb = Rgb(0x6f, 0x7d, 0x92);
const WHITE: Rgb = Rgb(0xff, 0xff, 0xff);
/// How round the corners are, in points.
const ROUND: f32 = 4.0;
/// Rows of the all-day band, at most; past them a day says how many more it has.
const MAX_ALL_DAY_ROWS: usize = 4;
/// The most characters of a label drawn: more never fits a column.
const MAX_CHARS: usize = 300;
/// Text sizes, in points.
const SMALL: f32 = 7.0;
const TITLE: f32 = 7.5;
/// The least height of an appointment's block: one line of text.
const LEAST_BLOCK: f32 = 10.0;

/// `c` mixed with white, `keep` of it left: a block's fill, light enough to write on.
fn tint(c: Rgb, keep: f32) -> Rgb {
    let mix = |v: u8| (255.0 - (255.0 - f32::from(v)) * keep).round().clamp(0.0, 255.0) as u8;
    Rgb(mix(c.0), mix(c.1), mix(c.2))
}

/// `c` darkened, `keep` of it left: a block's text, in its own colour but dark enough to read.
fn shade(c: Rgb, keep: f32) -> Rgb {
    let mix = |v: u8| (f32::from(v) * keep).round().clamp(0.0, 255.0) as u8;
    Rgb(mix(c.0), mix(c.1), mix(c.2))
}

/// `text` on one line: control characters as spaces, at most [`MAX_CHARS`].
fn one_line(text: &str) -> String {
    text.trim().chars().take(MAX_CHARS).map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// `text` on one line no wider than `width`, cut short with `…` when it is wider; nothing when
/// not even that fits.
fn fitted(ctx: &mut Ctx, text: &str, style: Style, size: f32, color: Rgb, width: f32) -> TextLine {
    let text = one_line(text);
    let whole = text_line(ctx.faces, &[Span::plain(text.as_str())], style, size, color);
    if whole.width <= width {
        return whole;
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |n: usize| -> String {
        let mut t: String = chars.iter().take(n).collect();
        t.truncate(t.trim_end().len());
        t.push('…');
        t
    };
    // The most characters that fit with the ellipsis: halved, a dozen measures at most.
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if text_line(ctx.faces, &[Span::plain(cut(mid))], style, size, color).width <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let line = text_line(ctx.faces, &[Span::plain(cut(lo))], style, size, color);
    if line.width <= width { line } else { TextLine::default() }
}

/// For appointments sorted by start (`start`, `end` in minutes), the lane each takes and how many
/// lanes its group of overlapping ones has: those that overlap stand side by side.
pub(crate) fn lanes(items: &[(u16, u16)]) -> Vec<(usize, usize)> {
    let mut out = vec![(0usize, 1usize); items.len()];
    let mut group_start = 0usize;
    let mut group_end = 0u16;
    let mut lane_ends: Vec<u16> = Vec::new();
    let close = |out: &mut Vec<(usize, usize)>, from: usize, to: usize, count: usize| {
        for slot in out.iter_mut().take(to).skip(from) {
            slot.1 = count.max(1);
        }
    };
    for (k, &(start, end)) in items.iter().enumerate() {
        if !lane_ends.is_empty() && start >= group_end {
            close(&mut out, group_start, k, lane_ends.len());
            group_start = k;
            lane_ends.clear();
        }
        let lane = match lane_ends.iter().position(|&e| e <= start) {
            Some(lane) => {
                if let Some(e) = lane_ends.get_mut(lane) {
                    *e = end;
                }
                lane
            }
            None => {
                lane_ends.push(end);
                lane_ends.len() - 1
            }
        };
        if let Some(slot) = out.get_mut(k) {
            slot.0 = lane;
        }
        group_end = if group_start == k { end } else { group_end.max(end) };
    }
    close(&mut out, group_start, items.len(), lane_ends.len());
    out
}

/// `week` as one slab `width` wide and `height` high.
pub(super) fn slab(ctx: &mut Ctx, week: &Week, width: f32, height: f32) -> Slab {
    let mut ops = Vec::new();
    let days: Vec<_> = week.days.iter().take(MAX_WEEK_DAYS).collect();
    let first = week.first_hour.min(23);
    let last = week.last_hour.clamp(first + 1, 24);
    let hours = usize::from(last - first);
    let mut y = 0.0;
    if !week.heading.trim().is_empty() {
        let line = fitted(ctx, &week.heading, Style::Bold, 11.0, TEXT, width);
        ops.extend(line.ops(0.0, 11.0));
        y = 20.0;
    }
    let gutter = week
        .hour_labels
        .iter()
        .take(hours)
        .map(|l| text_line(ctx.faces, &[Span::plain(one_line(l))], Style::Regular, SMALL, MUTED).width)
        .fold(0.0, f32::max)
        .min(width / 6.0)
        + 8.0;
    let columns = days.len().max(1) as f32;
    let col = ((width - gutter) / columns).max(1.0);
    let x_of = |i: usize| gutter + col * i as f32;

    // The day names.
    let head = 18.0;
    for (i, d) in days.iter().enumerate() {
        let (fill, ink) = if d.shaded { (OFF_HEAD, OFF_TEXT) } else { (HEAD, HEAD_TEXT) };
        ops.push(Op::Round { x: x_of(i) + 1.5, y, w: (col - 3.0).max(0.5), h: head, r: ROUND + 1.0, color: fill });
        let line = fitted(ctx, &d.label, Style::Bold, 8.5, ink, col - 8.0);
        ops.extend(line.ops(x_of(i) + ((col - line.width) / 2.0).max(4.0), y + 12.2));
    }
    y += head + 3.0;

    // What lasts all day.
    let rows = days.iter().map(|d| d.all_day.len()).max().unwrap_or(0).min(MAX_ALL_DAY_ROWS);
    if rows > 0 {
        let row = 11.0;
        let band = row * rows as f32 + 2.0;
        for (i, d) in days.iter().enumerate() {
            if d.shaded {
                ops.push(Op::Rect { x: x_of(i), y, w: col, h: band, color: SHADE });
            }
            let room = if d.all_day.len() > MAX_ALL_DAY_ROWS { MAX_ALL_DAY_ROWS - 1 } else { MAX_ALL_DAY_ROWS };
            for (r, item) in d.all_day.iter().take(room).enumerate() {
                let at = y + 1.0 + row * r as f32;
                ops.push(Op::Round { x: x_of(i) + 0.25, y: at, w: (col - 1.75).max(0.5), h: row - 1.5, r: ROUND, color: tint(item.color, 0.45) });
                let line = fitted(ctx, &item.title, Style::Bold, SMALL, shade(item.color, 0.45), col - 10.0);
                ops.extend(line.ops(x_of(i) + 4.5, at + 7.4));
            }
            let more = d.all_day.len().saturating_sub(room);
            if more > 0 {
                let line = fitted(ctx, &format!("+{more}"), Style::Regular, SMALL, MUTED, col - 8.0);
                ops.extend(line.ops(x_of(i) + 5.0, y + 1.0 + row * room as f32 + 7.6));
            }
        }
        y += band + 2.0;
    }

    // The legend's rows, under the hours: laid out first, to know how much room they take.
    let legend = legend(ctx, week, gutter, width);
    let legend_height = legend.last().map_or(0.0, |(row, _, _)| (*row as f32 + 1.0) * LEGEND_ROW + 6.0);

    // The hours.
    let grid_top = y;
    let grid_height = (height - y - legend_height).max(24.0);
    let per_hour = grid_height / hours as f32;
    let per_minute = per_hour / 60.0;
    let first_minute = u16::from(first) * 60;
    let last_minute = u16::from(last) * 60;
    for (i, d) in days.iter().enumerate() {
        if d.shaded {
            ops.push(Op::Rect { x: x_of(i), y: grid_top, w: col, h: grid_height, color: SHADE });
        }
        for h in (1..hours).step_by(2) {
            let color = if d.shaded { OFF_BAND } else { BAND };
            ops.push(Op::Rect { x: x_of(i), y: grid_top + per_hour * h as f32, w: col, h: per_hour, color });
        }
    }
    for h in 0..=hours {
        let at = grid_top + per_hour * h as f32;
        ops.push(Op::Line { x1: gutter - 3.0, y1: at, x2: width, y2: at, width: 0.5, color: GRID, style: LineStyle::Solid });
        if h == hours {
            break;
        }
        if per_hour >= 20.0 {
            let half = at + per_hour / 2.0;
            ops.push(Op::Line { x1: gutter, y1: half, x2: width, y2: half, width: 0.4, color: HALF, style: LineStyle::Dotted });
        }
        if let Some(label) = week.hour_labels.get(h) {
            let line = text_line(ctx.faces, &[Span::plain(one_line(label))], Style::Regular, SMALL, HOUR_TEXT);
            ops.extend(line.ops((gutter - 5.0 - line.width).max(0.0), at + SMALL + 1.5));
        }
    }
    let bottom = grid_top + grid_height;
    for i in 0..=days.len() {
        let x = x_of(i);
        ops.push(Op::Line { x1: x, y1: grid_top, x2: x, y2: bottom, width: 0.5, color: GRID, style: LineStyle::Solid });
    }

    // The appointments.
    let least_minutes = (LEAST_BLOCK / per_minute.max(0.01)).ceil().clamp(1.0, 1440.0) as u16;
    for (i, d) in days.iter().enumerate() {
        let mut items: Vec<(u16, u16, &WeekItem)> = d
            .items
            .iter()
            .take(MAX_DAY_ITEMS)
            .filter_map(|item| {
                let start = item.start.clamp(first_minute, last_minute);
                let end = item.end.min(DAY_MINUTES).clamp(first_minute, last_minute);
                // Out of the hours shown (they can be chosen): left out. One partly in them is
                // cut to them.
                (start < last_minute && item.end.min(DAY_MINUTES) > first_minute).then_some((start, end.max(start), item))
            })
            .collect();
        items.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        // A short appointment is drawn a line high, and overlaps what that line covers.
        let spans: Vec<(u16, u16)> = items.iter().map(|(s, e, _)| (*s, (*e).max(s.saturating_add(least_minutes)))).collect();
        let lanes = lanes(&spans);
        for ((start, end, item), (lane, count)) in items.iter().zip(lanes) {
            // Flush with the day's left line, a little room kept on the right.
            let lane_width = (col - 1.0) / count as f32;
            let x = x_of(i) + 0.25 + lane_width * lane as f32;
            let w = (lane_width - 1.0).max(0.5);
            let y0 = grid_top + f32::from(start - first_minute) * per_minute;
            let y1 = grid_top + f32::from(end - first_minute) * per_minute;
            let h = (y1 - y0).max(LEAST_BLOCK).min(bottom - y0).max(1.0);
            // A rounded block in a light tint of its colour, the colour itself as a strip down
            // its left edge (the block drawn whole in it, the tint over all but the strip).
            let (bx, bw, bh) = (x, (w - 0.5).max(0.5), (h - 1.5).max(0.5));
            let strip = 3.0_f32.min(bw / 2.0);
            ops.push(Op::Round { x: bx, y: y0 + 0.75, w: bw, h: bh, r: ROUND, color: item.color });
            ops.push(Op::Round { x: bx + strip, y: y0 + 0.75, w: bw - strip, h: bh, r: ROUND - 1.0, color: tint(item.color, 0.32) });
            ops.extend(block_text(ctx, item, bx + strip + 3.0, y0 + 1.5, bw - strip - 4.5, bh - 1.5));
        }
        let more = d.items.len().saturating_sub(MAX_DAY_ITEMS);
        if more > 0 {
            let line = fitted(ctx, &format!("+{more}"), Style::Bold, SMALL, MUTED, col - 4.0);
            ops.push(Op::Round { x: x_of(i) + 1.0, y: bottom - 10.0, w: col - 2.0, h: 9.5, r: ROUND, color: WHITE });
            ops.extend(line.ops(x_of(i) + 3.0, bottom - 2.5));
        }
    }
    let legend_top = grid_top + grid_height + 6.0;
    for (row, x, entry) in legend {
        let at = legend_top + row as f32 * LEGEND_ROW;
        ops.push(Op::Round { x, y: at + 1.5, w: 9.0, h: 9.0, r: 2.5, color: entry.color });
        ops.extend(entry.line.ops(x + 12.0, at + 8.8));
    }
    Slab { height, ops, ..Slab::default() }
}

/// A row of the legend, in points.
const LEGEND_ROW: f32 = 13.0;

/// An entry of the legend: its swatch's colour and its name.
struct Entry {
    color: Rgb,
    line: TextLine,
}

/// The legend's entries, each with its row and where it starts, filling rows from `left` to
/// `right` as words fill lines.
fn legend(ctx: &mut Ctx, week: &Week, left: f32, right: f32) -> Vec<(usize, f32, Entry)> {
    let mut out = Vec::new();
    let (mut row, mut x) = (0usize, left);
    for (name, color) in week.legend.iter().take(MAX_LEGEND) {
        let line = fitted(ctx, name, Style::Regular, SMALL + 0.5, HOUR_TEXT, ((right - left) / 2.0).max(20.0));
        let w = 12.0 + line.width;
        if x > left && x + w > right {
            row += 1;
            x = left;
        }
        let next = x + w + 14.0;
        out.push((row, x, Entry { color: *color, line }));
        x = next;
    }
    out
}

/// What an appointment's block says, from (`x`, `y`) in a box `width` × `height`: its title,
/// then its times and its place, as many lines as the box holds; a block a line high says only
/// its title.
fn block_text(ctx: &mut Ctx, item: &WeekItem, x: f32, y: f32, width: f32, height: f32) -> Vec<Op> {
    let mut ops = Vec::new();
    if width < 6.0 {
        return ops;
    }
    let line_height = TITLE * 1.3;
    if height < 2.0 * line_height {
        // A size smaller rather than cut short, when that makes it fit.
        let title = one_line(&item.title);
        let ink = shade(item.color, 0.42);
        let whole = text_line(ctx.faces, &[Span::plain(title.as_str())], Style::Bold, TITLE, ink).width;
        let size = if whole > width && whole * SMALL / TITLE <= width { SMALL } else { TITLE };
        let line = fitted(ctx, &title, Style::Bold, size, ink, width);
        ops.extend(line.ops(x, y + (height.min(line_height) + TITLE * 0.7) / 2.0));
        return ops;
    }
    let mut used = 0.0;
    let mut lines: Vec<Slab> = Vec::new();
    let title = one_line(&item.title);
    lines.extend(paragraph(
        ctx,
        &[Span::plain(title)],
        &Para { style: Style::Bold, size: TITLE, width, color: shade(item.color, 0.42), ..Para::default() },
    ));
    let time = one_line(&item.time);
    if !time.is_empty() {
        // Too narrow for both times: the start alone.
        let ink = shade(item.color, 0.6);
        let whole = text_line(ctx.faces, &[Span::plain(time.as_str())], Style::Regular, SMALL, ink);
        let time = match time.split_once('–') {
            Some((start, _)) if whole.width > width => start.trim_end().to_string(),
            _ => time,
        };
        let line = fitted(ctx, &time, Style::Regular, SMALL, ink, width);
        lines.push(Slab { height: SMALL * 1.3, ops: line.ops(0.0, SMALL), ..Slab::default() });
    }
    let place = one_line(&item.place);
    if !place.is_empty() {
        lines.extend(paragraph(
            ctx,
            &[Span::plain(place)],
            &Para { style: Style::Regular, size: SMALL, width, color: shade(item.color, 0.6), ..Para::default() },
        ));
    }
    for line in lines {
        if used + line.height > height {
            break;
        }
        ops.extend(line.ops.into_iter().map(|op| op.moved(x, y + used)));
        used += line.height;
    }
    ops
}
