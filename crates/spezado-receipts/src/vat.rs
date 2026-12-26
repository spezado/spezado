// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the total of a receipt divides by rates of VAT. aktujo reads amounts; what they mean for VAT is accounting.

use aktujo_rules::text::amounts;
use aktujo_service::{Extraction, Line, Value};

/// A part of a total taxed at one rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vat {
    /// The rate in percent.
    pub rate: u32,
    /// The gross amount in hundredths.
    pub gross: i128,
}

/// A decimal number with two places as hundredths.
pub(crate) fn cents(amount: &str) -> Option<i128> {
    let (whole, places) = amount.split_once('.')?;
    if places.len() != 2 {
        return None;
    }
    format!("{whole}{places}").parse().ok()
}

/// The rows of a page: lines side by side – a label on the left, its amount on the right – as one.
fn rows(lines: &[Line]) -> Vec<String> {
    let mut lines: Vec<&Line> = lines.iter().collect();
    lines.sort_by(|a, b| (a.y0 + a.y1).total_cmp(&(b.y0 + b.y1)));
    let mut rows: Vec<Vec<&Line>> = Vec::new();
    for line in lines {
        let middle = (line.y0 + line.y1) / 2.0;
        match rows.last_mut() {
            Some(row) if row.iter().all(|l| l.y0 < middle && middle < l.y1) => row.push(line),
            _ => rows.push(vec![line]),
        }
    }
    rows.iter_mut()
        .map(|row| {
            row.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            row.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ")
        })
        .collect()
}

/// Whether a row names the rate `rate`: `19 %`, `19,0%`, `19,00 %`.
fn names(row: &str, rate: u32) -> bool {
    row.match_indices('%').any(|(at, _)| {
        let number: String =
            row[..at].trim_end().chars().rev().take_while(|c| c.is_ascii_digit() || matches!(c, ',' | '.')).collect();
        let number: String = number.chars().rev().collect::<String>().replace(',', ".");
        number.parse::<f64>().is_ok_and(|n| n == f64::from(rate))
    })
}

/// The gross amount of a row that gives, for a rate, the VAT with the net or the gross amount it belongs to.
fn gross(row: &str, rate: u32) -> Option<i128> {
    let found: Vec<i128> = amounts(row, Some("EUR"))
        .iter()
        .filter_map(|value| match value {
            Value::Money { amount, .. } => cents(amount),
            _ => None,
        })
        .collect();
    let rate = i128::from(rate);
    let near = |tax: i128, base: i128, of: i128| (tax * of - base * rate).abs() <= of;
    let pairs = || found.iter().flat_map(|a| found.iter().map(move |b| (*a, *b))).filter(|(a, b)| a > b && *b > 0);
    let net = pairs().find(|(net, tax)| near(*tax, *net, 100)).map(|(net, tax)| net + tax);
    net.or_else(|| pairs().find(|(gross, tax)| near(*tax, *gross, 100 + rate)).map(|(gross, _)| gross))
}

/// Divides `total` by those of `rates` the text gives amounts for, if the parts add up to it – to a cent for each rate,
/// which goes to the largest part –, or wholly to the one rate it names. Empty if neither holds: then a person says.
pub(crate) fn divide(text: &Extraction, total: i128, rates: &[u32]) -> Vec<Vat> {
    let rows: Vec<String> = text.pages.iter().flat_map(|page| rows(&page.lines)).collect();
    let named: Vec<u32> = rates.iter().copied().filter(|rate| rows.iter().any(|row| names(row, *rate))).collect();
    let mut parts: Vec<Vat> = named
        .iter()
        .filter_map(|rate| {
            let gross = rows.iter().filter(|row| names(row, *rate)).find_map(|row| gross(row, *rate))?;
            Some(Vat { rate: *rate, gross })
        })
        .collect();
    let rest = total - parts.iter().map(|part| part.gross).sum::<i128>();
    if !parts.is_empty() && parts.len() == named.len() && rest.abs() <= parts.len() as i128 {
        parts.iter_mut().max_by_key(|part| part.gross).expect("a part").gross += rest;
        return parts;
    }
    match named[..] {
        // One rate named, and no amounts that contradict it.
        [rate] if parts.is_empty() => vec![Vat { rate, gross: total }],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use aktujo_service::{Method, Page};

    use super::*;

    fn text(lines: &[&str]) -> Extraction {
        let line = |(i, text): (usize, &&str)| {
            let y0 = i as f32 / 100.0;
            Line { text: (*text).to_owned(), x0: 0.0, y0, x1: 1.0, y1: y0 + 0.009 }
        };
        let lines = lines.iter().enumerate().map(line).collect();
        Extraction { pages: vec![Page { width: 1.0, height: 1.0, lines, method: Method::None }] }
    }

    #[test]
    fn a_total_divides_by_the_rates_it_gives_amounts_for() {
        let both = text(&["SUMME EUR 12,39", "A 7 % MwSt. netto 7,94 MwSt. 0,56", "B 19 % netto 3,28 MwSt. 0,62"]);
        assert_eq!(divide(&both, 1239, &[19, 7]), [Vat { rate: 19, gross: 390 }, Vat { rate: 7, gross: 849 }]);
        let gross = text(&["19,00% brutto 119,00 MwSt 19,00"]);
        assert_eq!(divide(&gross, 11900, &[19, 7]), [Vat { rate: 19, gross: 11900 }]);
    }

    #[test]
    fn one_rate_named_is_the_rate_of_all() {
        assert_eq!(divide(&text(&["Gesamt inkl. 19% MwSt"]), 5000, &[19, 7]), [Vat { rate: 19, gross: 5000 }]);
    }

    #[test]
    fn what_does_not_add_up_is_left_to_a_person() {
        let off = text(&["7 % netto 7,94 MwSt. 0,56", "19 % netto 3,28 MwSt. 0,62"]);
        assert!(divide(&off, 2000, &[19, 7]).is_empty());
        assert!(divide(&text(&["7 % und 19 %"]), 2000, &[19, 7]).is_empty());
        assert!(divide(&text(&["Rabatt 5 %"]), 2000, &[19, 7]).is_empty());
    }
}
