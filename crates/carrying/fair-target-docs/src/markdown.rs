use std::collections::BTreeMap;
use std::ops::Range;

use fair_base::Cell;
use fair_lang::ConstLiteral;
use pulldown_cmark::{Event, Parser, Tag, TagEnd};

/// A page cut at its headings, as `CommonMark` reads them: the text above its first heading, then each heading with its own text up to the next heading.
pub(crate) struct Cut<'t> {
    pieces: Vec<Piece<'t>>,
}

/// One piece of a cut page.
pub(crate) struct Piece<'t> {
    /// Its heading's level, 0 for the text above the first heading.
    pub(crate) level: usize,
    /// Its heading as written, without its marks; empty above the first heading.
    pub(crate) heading: &'t str,
    /// Its own text, up to the next heading.
    text: &'t str,
}

/// One heading of a page: its level, its text as written and where that lies, and its lines.
struct Heading<'t> {
    level: usize,
    text: &'t str,
    at: Range<usize>,
    lines: Range<usize>,
}

impl<'t> Cut<'t> {
    /// `page` cut at its headings.
    pub(crate) fn of(page: &'t str) -> Cut<'t> {
        let mut pieces = Vec::new();
        let mut at = 0;
        let (mut level, mut heading) = (0, "");
        for next in headings(page) {
            pieces.push(Piece {
                level,
                heading,
                text: &page[at..next.lines.start],
            });
            (level, heading, at) = (next.level, next.text, next.lines.end);
        }
        pieces.push(Piece {
            level,
            heading,
            text: &page[at..],
        });
        Cut { pieces }
    }

    /// Its pieces, in order.
    pub(crate) fn pieces(&self) -> &[Piece<'t>] {
        &self.pieces
    }

    /// Whether it has a level-1 heading, a title.
    pub(crate) fn titled(&self) -> bool {
        self.pieces.iter().any(|piece| piece.level == 1)
    }

    /// The headings of its sections, those below its title, as the ties table's cells.
    pub(crate) fn headings(&self) -> Vec<Cell> {
        (self.pieces.iter())
            .filter(|piece| piece.level > 1)
            .filter_map(|piece| piece.heading.parse::<Cell>().ok())
            .collect()
    }

    /// The text under `heading`, its subheadings' text included; empty where it has no such heading.
    pub(crate) fn under(&self, heading: &str) -> String {
        let mut text = String::new();
        for (at, piece) in self.pieces.iter().enumerate() {
            if piece.level > 1 && piece.heading == heading {
                let deeper =
                    (self.pieces[at + 1..].iter()).take_while(|next| next.level > piece.level);
                text.push_str(piece.text);
                deeper.for_each(|next| text.push_str(next.text));
            }
        }
        text
    }

    /// The places of its pieces that `other` does not hold as they are.
    pub(crate) fn differing(&self, other: &Cut<'_>) -> Vec<usize> {
        let same = |one: &Piece<'_>, two: &Piece<'_>| {
            one.level == two.level
                && one.heading == two.heading
                && one.text.trim() == two.text.trim()
        };
        (0..self.pieces.len())
            .filter(|&at| !(other.pieces.iter()).any(|piece| same(&self.pieces[at], piece)))
            .collect()
    }
}

/// `page` with each section heading, below its title, whose text `renames` holds written as the text it maps to; none where `page` has no such heading.
pub(crate) fn renamed(page: &str, renames: &BTreeMap<&str, &str>) -> Option<String> {
    let mut out = String::new();
    let mut from = None;
    for heading in headings(page).iter().filter(|heading| heading.level > 1) {
        let Some(to) = renames.get(heading.text) else {
            continue;
        };
        out.push_str(&page[from.unwrap_or(0)..heading.at.start]);
        out.push_str(to);
        from = Some(heading.at.end);
    }
    let from = from?;
    out.push_str(&page[from..]);
    Some(out)
}

/// The headings of `page`, in order, each with the lines it takes.
fn headings(page: &str) -> Vec<Heading<'_>> {
    let mut found = Vec::new();
    let mut open: Option<(usize, Range<usize>, Option<Range<usize>>)> = None;
    for (event, range) in Parser::new(page).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => open = Some((level as usize, range, None)),
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, block, inner)) = open.take() {
                    let inner = inner.unwrap_or(block.end..block.end);
                    let raw = &page[inner.clone()];
                    let start = inner.start + (raw.len() - raw.trim_start().len());
                    let text = raw.trim();
                    found.push(Heading {
                        level,
                        text,
                        at: start..start + text.len(),
                        lines: lines_of(page, block),
                    });
                }
            }
            _ => {
                if let Some((_, _, inner)) = &mut open {
                    let start = inner
                        .as_ref()
                        .map_or(range.start, |had| had.start.min(range.start));
                    let end = inner
                        .as_ref()
                        .map_or(range.end, |had| had.end.max(range.end));
                    *inner = Some(start..end);
                }
            }
        }
    }
    found
}

/// The whole lines of `page` that `block` touches, the last line's end included.
fn lines_of(page: &str, block: Range<usize>) -> Range<usize> {
    let start = page[..block.start].rfind('\n').map_or(0, |at| at + 1);
    let end = if page[..block.end].ends_with('\n') {
        block.end
    } else {
        (page[block.end..].find('\n')).map_or(page.len(), |at| block.end + at + 1)
    };
    start..end
}

/// Whether `text` states the constant's value `literal`. A duration is stated in any units that add up to it, such as `90m`, `90 minutes` or `1h30m` for 90 minutes, or by its number of milliseconds.
pub(crate) fn states_value(text: &str, literal: &ConstLiteral) -> bool {
    match literal {
        ConstLiteral::Word(word) => states(text, word),
        ConstLiteral::Millis(ms) => {
            states(text, &ms.to_string()) || spans(text).iter().any(|span| span.millis == *ms)
        }
    }
}

/// A duration a text writes.
struct Span {
    millis: i128,
    /// The milliseconds of its last term's unit.
    unit: i128,
    /// Where it ends in the text.
    end: usize,
}

/// Each duration `text` writes. Terms side by side in falling units, as `1h30m` and `1 hour and 30 minutes`, are one duration.
fn spans(text: &str) -> Vec<Span> {
    let mut found: Vec<Span> = Vec::new();
    let mut at = 0;
    while let Some(start) = text[at..].find(|c: char| c.is_ascii_digit()) {
        let start = at + start;
        let rest = &text[start..];
        let number = &rest[..(rest
            .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ','))))
        .unwrap_or(rest.len())];
        let after = &rest[number.len()..];
        let named = after.strip_prefix([' ', '\u{a0}', '-']).unwrap_or(after);
        let word = &named
            [..(named.find(|c: char| !(c.is_alphabetic() || c == '_'))).unwrap_or(named.len())];
        at = start + number.len();
        let Some((unit, millis)) =
            unit_millis(word).and_then(|unit| Some((unit, millis_of(number, unit)?)))
        else {
            continue;
        };
        let end = at + (after.len() - named.len()) + word.len();
        let joined = |last: &Span| {
            unit < last.unit && matches!(&text[last.end..start], "" | " " | ", " | " and ")
        };
        if let Some(last) = found.last_mut().filter(|last| joined(last)) {
            *last = Span {
                millis: last.millis.saturating_add(millis),
                unit,
                end,
            };
        } else if !text[..start].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.'))
        {
            found.push(Span { millis, unit, end });
        }
        at = end;
    }
    found
}

/// The milliseconds of the unit of time `word` names.
fn unit_millis(word: &str) -> Option<i128> {
    Some(match word {
        "ms" | "msec" | "millisecond" | "milliseconds" => 1,
        "s" | "sec" | "secs" | "second" | "seconds" => 1000,
        "m" | "min" | "mins" | "minute" | "minutes" => 60_000,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3_600_000,
        "d" | "day" | "days" => 86_400_000,
        "week" | "weeks" => 604_800_000,
        _ => return None,
    })
}

/// The whole milliseconds of `number` units of `unit` milliseconds, where `number` may hold thousands separators and a fraction.
fn millis_of(number: &str, unit: i128) -> Option<i128> {
    let number = number.replace(',', "");
    let (whole, part) = number.split_once('.').unwrap_or((&number, ""));
    let scale = 10_i128.checked_pow(u32::try_from(part.len()).ok()?)?;
    let digits: i128 = format!("{whole}{part}").parse().ok()?;
    let scaled = digits.checked_mul(unit)?;
    (scaled % scale == 0).then_some(scaled / scale)
}

/// Whether `text` states `literal` as a word of its own. A literal that starts with a number, such as `30s`, may be stated by that number, with or without thousands separators. A number inside a longer one, as 100 in 100.5 or 1,100, is not stated.
pub(crate) fn states(text: &str, literal: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let alone = text.match_indices(literal).any(|(at, _)| {
        let (before, after) = (&text[..at], &text[at + literal.len()..]);
        let (mut back, mut on) = (before.chars().rev(), after.chars());
        let joined_before = digit(literal.chars().next())
            && matches!(back.next(), Some('.' | ','))
            && digit(back.next());
        let joined_after = digit(literal.chars().last())
            && matches!(on.next(), Some('.' | ','))
            && digit(on.next());
        !before.ends_with(word) && !after.starts_with(word) && !joined_before && !joined_after
    });
    let number: String = (literal.chars())
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let number = number.trim_end_matches('.');
    alone
        || (!number.is_empty()
            && (text.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')))
                .any(|one| one.trim_end_matches(['.', ',']).replace(',', "") == number))
}
