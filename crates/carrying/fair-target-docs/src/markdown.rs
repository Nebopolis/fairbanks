//! CommonMark / GitHub-Flavored Markdown parsing: heading cuts, GFM anchor slugification,
//! link extraction, fenced code block extraction, constant fidelity checks, and hygiene checks.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use fair_base::Cell;
use fair_lang::ConstLiteral;
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

/// A Markdown page cut at its headings, as `CommonMark` reads them: text above the first heading,
/// then each heading with its own text up to the next heading.
pub(crate) struct Cut<'t> {
    pieces: Vec<Piece<'t>>,
}

/// One piece of a cut page.
pub(crate) struct Piece<'t> {
    /// Heading level (`0` for text above the first heading).
    pub(crate) level: usize,
    /// Heading text as written without `#` markers; empty above the first heading.
    pub(crate) heading: &'t str,
    /// Body text immediately following this heading up to the next heading.
    text: &'t str,
}

/// One heading of a page: level, its text as written, the text a reader sees of it, byte range of its text, and full line range.
struct Heading<'t> {
    level: usize,
    text: &'t str,
    shown: String,
    at: Range<usize>,
    lines: Range<usize>,
}

/// One Markdown link extracted from a page (inline, reference, or autolink).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DocLink {
    /// Raw destination URL/path as written in Markdown (before splitting `#fragment`).
    pub(crate) dest: String,
    /// Visible link label text.
    pub(crate) label: String,
    /// 1-based starting line number in the file.
    pub(crate) line: usize,
}

/// One fenced code block extracted from a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CodeFence {
    /// Fence info string (such as `"mermaid"`, `"rust"`, `"sh"`, or empty).
    pub(crate) info: String,
    /// Code block body text.
    pub(crate) body: String,
    /// 1-based starting line number of the opening fence.
    pub(crate) line: usize,
}

impl<'t> Cut<'t> {
    /// Cuts `page` at its `CommonMark` headings.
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

    /// Its pieces, in document order.
    pub(crate) fn pieces(&self) -> &[Piece<'t>] {
        &self.pieces
    }

    /// Whether it has a level-1 heading (title).
    pub(crate) fn titled(&self) -> bool {
        self.pieces.iter().any(|piece| piece.level == 1)
    }

    /// Count of level-1 headings in the page.
    pub(crate) fn title_count(&self) -> usize {
        self.pieces.iter().filter(|piece| piece.level == 1).count()
    }

    /// First level-1 heading text, if present.
    pub(crate) fn title(&self) -> Option<&'t str> {
        self.pieces
            .iter()
            .find(|piece| piece.level == 1)
            .map(|piece| piece.heading)
    }

    /// The headings below the title (`level > 1`) as tie cells.
    pub(crate) fn headings(&self) -> Vec<Cell> {
        (self.pieces.iter())
            .filter(|piece| piece.level > 1)
            .filter_map(|piece| piece.heading.parse::<Cell>().ok())
            .collect()
    }

    /// Text under `heading` (including deeper subheadings); empty when absent.
    pub(crate) fn under(&self, heading: &str) -> String {
        let mut text = String::new();
        for (at, piece) in self.pieces.iter().enumerate() {
            if piece.level > 1 && piece.heading == heading {
                let deeper =
                    (self.pieces[at + 1..].iter()).take_while(|next| next.level > piece.level);
                text.push_str(piece.text);
                for next in deeper {
                    text.push('\n');
                    text.push_str(next.heading);
                    text.push('\n');
                    text.push_str(next.text);
                }
            }
        }
        text
    }

    /// Its sections under none of the headings `own`, each whole as its headings with their levels and texts, less any part under a heading of `own`.
    pub(crate) fn sections_beside(&self, own: &BTreeSet<Cell>) -> Vec<Vec<(usize, &'t str, &str)>> {
        let is_own = |piece: &Piece<'_>| own.iter().any(|cell| cell.as_str() == piece.heading);
        let end_of = |at: usize| {
            let level = self.pieces[at].level;
            (self.pieces[at + 1..].iter())
                .position(|next| next.level <= level)
                .map_or(self.pieces.len(), |past| at + 1 + past)
        };
        let mut found = Vec::new();
        let mut at = 0;
        while at < self.pieces.len() {
            if self.pieces[at].level <= 1 {
                at += 1;
                continue;
            }
            let end = end_of(at);
            let mut section = Vec::new();
            while at < end {
                let piece = &self.pieces[at];
                if is_own(piece) {
                    at = end_of(at);
                    continue;
                }
                section.push((piece.level, piece.heading, piece.text.trim()));
                at += 1;
            }
            if !section.is_empty() {
                found.push(section);
            }
        }
        found
    }

    /// Indices of pieces in `self` not held verbatim by `other`.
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

/// Computes the GitHub-Flavored Markdown (GFM) heading anchor slug for `heading`.
///
/// Matches GitHub's `github-slugger` rules: lowercase Unicode text, remove punctuation other
/// than ASCII hyphens (`-`), underscores (`_`), and spaces, and turn each space into `-`.
pub(crate) fn gfm_slug(heading: &str) -> String {
    let mut slug = String::with_capacity(heading.len());
    for ch in heading.trim().chars() {
        for lower in ch.to_lowercase() {
            if lower.is_alphanumeric() || lower == '-' || lower == '_' {
                slug.push(lower);
            } else if lower == ' ' {
                slug.push('-');
            }
        }
    }
    slug
}

/// Returns all heading anchor slugs in `page` (including H1..H6) with GitHub's duplicate
/// disambiguation (`slug`, `slug-1`, `slug-2`, ...), in document order.
pub(crate) fn heading_anchors(page: &str) -> Vec<(usize, String, String)> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut out = Vec::new();
    for h in headings(page) {
        let base = gfm_slug(&h.shown);
        let count = seen.entry(base.clone()).or_insert(0);
        let slug = if *count == 0 {
            base
        } else {
            format!("{base}-{count}")
        };
        *count += 1;
        out.push((h.level, h.text.to_owned(), slug));
    }
    out
}

/// Every `#anchor` of `page`: each heading's slug, and each `id` or `name` its HTML marks a place with.
pub(crate) fn page_anchors(page: &str) -> BTreeSet<String> {
    let mut anchors: BTreeSet<String> = (heading_anchors(page).into_iter())
        .map(|(_, _, slug)| slug)
        .collect();
    for event in Parser::new_ext(page, gfm_options()) {
        if let Event::Html(html) | Event::InlineHtml(html) = event {
            anchors.extend(html_marks(&html));
        }
    }
    anchors
}

/// The places `html`, raw HTML of a page, marks with an `id` or a `name`.
fn html_marks(html: &str) -> Vec<String> {
    if html.trim_start().starts_with("<!--") {
        return Vec::new();
    }
    let spelled = html.to_ascii_lowercase().replace(['\n', '\t'], " ");
    let mut marks = Vec::new();
    for attribute in [" id=", " name="] {
        for (at, _) in spelled.match_indices(attribute) {
            let value = &html[at + attribute.len()..];
            let mark = match value.chars().next() {
                Some(quote @ ('"' | '\'')) => value[1..].split(quote).next(),
                _ => value.split([' ', '>', '/']).next(),
            };
            marks.extend(mark.filter(|mark| !mark.is_empty()).map(str::to_owned));
        }
    }
    marks
}

/// Extracts all Markdown links (`[label](dest)`, reference links, autolinks) from `page`.
pub(crate) fn extract_links(page: &str) -> Vec<DocLink> {
    let mut out = Vec::new();
    let mut active: Option<(String, String, usize)> = None;
    for (event, range) in Parser::new_ext(page, gfm_options()).into_offset_iter() {
        match event {
            Event::Start(Tag::Link { dest_url, .. }) => {
                let line = line_number(page, range.start);
                active = Some((dest_url.into_string(), String::new(), line));
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some((_, label, _)) = &mut active {
                    label.push_str(&text);
                }
            }
            Event::End(TagEnd::Link) => {
                if let Some((dest, label, line)) = active.take() {
                    out.push(DocLink { dest, label, line });
                }
            }
            _ => {}
        }
    }
    out
}

/// Extracts all fenced code blocks (such as ```` ```mermaid ```` or ```` ```rust ````) from `page`.
pub(crate) fn extract_fences(page: &str) -> Vec<CodeFence> {
    let mut out = Vec::new();
    let mut active: Option<(String, String, usize)> = None;
    for (event, range) in Parser::new_ext(page, gfm_options()).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                let line = line_number(page, range.start);
                active = Some((info.into_string(), String::new(), line));
            }
            Event::Text(text) => {
                if let Some((_, body, _)) = &mut active {
                    body.push_str(&text);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some((info, body, line)) = active.take() {
                    out.push(CodeFence { info, body, line });
                }
            }
            _ => {}
        }
    }
    out
}

/// Checks Markdown structural hygiene: unbalanced code fences, multiple H1 titles, or leaked
/// paths of the shared folder, which the host keeps. The design's tables are a person's to commit, so a page may name them.
pub(crate) fn hygiene_problems(file: &str, page: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let cut = Cut::of(page);
    if cut.title_count() > 1 {
        problems.push(format!(
            "{file}: has {} level-1 (`#`) titles; keep exactly one `#` title at the top and use `##` for sections",
            cut.title_count()
        ));
    }
    if let Some(open_line) = unclosed_fence_line(page) {
        problems.push(format!(
            "{file}: unclosed fenced code block opened at line {open_line}"
        ));
    }
    for leaked in [
        ".fair/docs/",
        ".fair/layers/",
        ".fair/carry",
        ".fair/findings",
    ] {
        if page.contains(leaked) {
            problems.push(format!(
                "{file}: cites internal host path `{leaked}`; remove host-internal paths from user documentation"
            ));
        }
    }
    problems
}

/// Detects an unclosed backtick or tilde fenced code block, returning its 1-based opening line.
fn unclosed_fence_line(page: &str) -> Option<usize> {
    let mut open: Option<(char, usize, usize)> = None;
    for (idx, raw) in page.lines().enumerate() {
        let trimmed = raw.trim_start();
        let leading = raw.len() - trimmed.len();
        if leading > 3 {
            continue;
        }
        let Some(first) = trimmed.chars().next() else {
            continue;
        };
        if first != '`' && first != '~' {
            continue;
        }
        let count = trimmed.chars().take_while(|&c| c == first).count();
        if count < 3 {
            continue;
        }
        let rest = &trimmed[count..];
        match open {
            None => {
                // Backtick info strings cannot contain backticks in CommonMark.
                if first == '`' && rest.contains('`') {
                    continue;
                }
                open = Some((first, count, idx + 1));
            }
            Some((ch, len, _)) => {
                if ch == first && count >= len && rest.trim().is_empty() {
                    open = None;
                }
            }
        }
    }
    open.map(|(_, _, line)| line)
}

/// Rewrites each section heading (`level > 1`) in `page` whose text appears in `renames`.
pub(crate) fn renamed(page: &str, renames: &BTreeMap<&str, Cell>) -> Option<String> {
    let mut out = String::new();
    let mut from = None;
    for heading in headings(page).iter().filter(|heading| heading.level > 1) {
        let Some(to) = renames.get(heading.text) else {
            continue;
        };
        out.push_str(&page[from.unwrap_or(0)..heading.at.start]);
        out.push_str(to.as_str());
        from = Some(heading.at.end);
    }
    let from = from?;
    out.push_str(&page[from..]);
    Some(out)
}

fn gfm_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
}

fn line_number(page: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(page.len());
    page[..clamped].bytes().filter(|&b| b == b'\n').count() + 1
}

/// Parses every heading in `page` using CommonMark/GFM rules, stripping inline markup cleanly
/// for the heading's visible text when needed.
fn headings(page: &str) -> Vec<Heading<'_>> {
    let mut found = Vec::new();
    let mut open: Option<(usize, Range<usize>, Option<Range<usize>>)> = None;
    let (mut shown, mut images) = (String::new(), 0_usize);
    for (event, range) in Parser::new_ext(page, gfm_options()).into_offset_iter() {
        // A picture shows no text, so its label is none of the heading's.
        match &event {
            Event::Start(Tag::Image { .. }) => images += 1,
            Event::End(TagEnd::Image) => images = images.saturating_sub(1),
            Event::Text(text) | Event::Code(text) if images == 0 => shown.push_str(text),
            Event::SoftBreak | Event::HardBreak => shown.push(' '),
            _ => {}
        }
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                shown.clear();
                open = Some((level as usize, range, None));
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, block, inner)) = open.take() {
                    let inner = inner.unwrap_or(block.end..block.end);
                    let raw = &page[inner.clone()];
                    let start = inner.start + (raw.len() - raw.trim_start().len());
                    let text = raw.trim();
                    found.push(Heading {
                        level,
                        text,
                        shown: std::mem::take(&mut shown),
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

fn lines_of(page: &str, block: Range<usize>) -> Range<usize> {
    let start = page[..block.start].rfind('\n').map_or(0, |at| at + 1);
    let end = if page[..block.end].ends_with('\n') {
        block.end
    } else {
        (page[block.end..].find('\n')).map_or(page.len(), |at| block.end + at + 1)
    };
    start..end
}

/// Whether `text` states the constant's value `literal`. A duration is stated in any units that
/// add up to it, such as `90m`, `90 minutes`, or `1h30m` for 90 minutes, or in milliseconds.
pub(crate) fn states_value(text: &str, literal: &ConstLiteral) -> bool {
    match literal {
        ConstLiteral::Word(word) => states(text, word),
        ConstLiteral::Millis(ms) => {
            states(text, &ms.to_string()) || spans(text).iter().any(|span| span.millis == *ms)
        }
    }
}

struct Span {
    millis: i128,
    unit: i128,
    end: usize,
}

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

fn millis_of(number: &str, unit: i128) -> Option<i128> {
    let number = number.replace(',', "");
    let (whole, part) = number.split_once('.').unwrap_or((&number, ""));
    let scale = 10_i128.checked_pow(u32::try_from(part.len()).ok()?)?;
    let digits: i128 = format!("{whole}{part}").parse().ok()?;
    let scaled = digits.checked_mul(unit)?;
    (scaled % scale == 0).then_some(scaled / scale)
}

/// Whether `text` states `literal` as a standalone word or numeric value.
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
    alone
        || SaidNumber::of(literal)
            .is_some_and(|meant| numbers(text).iter().any(|said| said.says(&meant)))
}

/// A number as a text writes it, without its thousands separators, and what follows it: a unit, an ordinal's ending or any other word.
struct SaidNumber<'t> {
    digits: String,
    after: &'t str,
}

impl<'t> SaidNumber<'t> {
    /// The number a constant's `literal` starts with, and the rest of it.
    fn of(literal: &'t str) -> Option<SaidNumber<'t>> {
        let run = literal
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(literal.len());
        let digits = literal[..run].trim_end_matches('.');
        (!digits.is_empty()).then(|| SaidNumber {
            digits: digits.to_owned(),
            after: &literal[digits.len()..],
        })
    }

    /// Whether it states the number `meant`: the same digits, and with a unit where `meant` has one, by the unit's first letter. An ordinal states no number.
    fn says(&self, meant: &SaidNumber<'_>) -> bool {
        let first = |unit: &str| unit.chars().next().map(|c| c.to_ascii_lowercase());
        self.digits == meant.digits
            && match meant.after {
                "" => !(["st", "nd", "rd", "th"].iter())
                    .any(|ending| self.after.eq_ignore_ascii_case(ending)),
                "%" => matches!(self.after, "%" | "percent"),
                unit => first(self.after).is_some() && first(self.after) == first(unit),
            }
    }
}

/// Each number of `text` that stands apart from the letters before it, as in `100MB` and not in `v100` or `100_000`.
fn numbers(text: &str) -> Vec<SaidNumber<'_>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = text[at..].find(|c: char| c.is_ascii_digit()) {
        let start = at + start;
        let rest = &text[start..];
        let run = rest
            .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',')))
            .unwrap_or(rest.len());
        at = start + run;
        let written = rest[..run].trim_end_matches(['.', ',']);
        let after = &rest[written.len()..];
        if text[..start].ends_with(|c: char| c.is_alphanumeric() || c == '_')
            || after.starts_with('_')
        {
            continue;
        }
        let named = after.strip_prefix([' ', '\u{a0}', '-']).unwrap_or(after);
        let word = if named.starts_with('%') {
            1
        } else {
            (named.find(|c: char| !c.is_alphabetic())).unwrap_or(named.len())
        };
        found.push(SaidNumber {
            digits: written.replace(',', ""),
            after: &named[..word],
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gfm_slug_matches_github_rules_including_duplicates() {
        assert_eq!(
            gfm_slug("Job lifecycle & retries!"),
            "job-lifecycle--retries"
        );
        assert_eq!(gfm_slug("API_v2 (beta)"), "api_v2-beta");
        let md = "# Title\n\n## Overview\n\nText.\n\n## Overview\n\nMore.\n";
        let slugs = page_anchors(md);
        assert!(slugs.contains("title"));
        assert!(slugs.contains("overview"));
        assert!(slugs.contains("overview-1"));
    }

    #[test]
    fn extract_links_and_fences_reads_inline_reference_and_mermaid() {
        let md = "# Guide\n\nSee [Architecture](./arch.md#state-machine) and [ref].\n\n```mermaid\nflowchart LR\n  a[\"Start\"] --> b[\"End\"]\n```\n\n[ref]: #guide\n";
        let links = extract_links(md);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].dest, "./arch.md#state-machine");
        assert_eq!(links[1].dest, "#guide");
        let fences = extract_fences(md);
        assert_eq!(fences.len(), 1);
        assert_eq!(fences[0].info, "mermaid");
        assert!(fences[0].body.contains("flowchart LR"));
    }

    #[test]
    fn hygiene_catches_unclosed_fences_multiple_h1_and_kept_paths() {
        let bad = "# One\n\n# Two\n\nSee `.fair/docs/abc/document/outline.md`.\n\n```mermaid\nflowchart LR\n";
        let probs = hygiene_problems("guide.md", bad);
        assert_eq!(probs.len(), 3, "{probs:?}");
    }

    #[test]
    fn a_page_may_name_the_tables_a_person_commits() {
        let page = "# Files\n\nCommit `design/meta/ids.tsv` and `design/meta/ties.tsv`.\n";
        assert_eq!(hygiene_problems("files.md", page), Vec::<String>::new());
    }

    #[test]
    fn a_number_is_stated_where_it_stands_as_a_number() {
        for (text, literal) in [
            ("at most 100 items", "100"),
            ("a cap of 100.", "100"),
            ("1,000 rows", "1000"),
            ("a 100MB file", "100"),
            ("100% of it", "100"),
            ("(100)", "100"),
            ("10 MiB", "10mib"),
            ("10 mebibytes", "10mib"),
            ("7z archives", "7z"),
        ] {
            assert!(states(text, literal), "{text} states {literal}");
        }
        for (text, literal) in [
            ("since v100", "100"),
            ("the 100th item", "100"),
            ("the 1st item", "1"),
            ("item_100", "100"),
            ("100_000 rows", "100"),
            ("1,100 rows", "100"),
            ("release 1.100", "100"),
            ("chapter 7", "7z"),
            ("10 rows", "10mib"),
        ] {
            assert!(!states(text, literal), "{text} does not state {literal}");
        }
    }

    #[test]
    fn a_heading_answers_to_the_text_a_reader_sees_of_it() {
        let page = "# See [the guide](guide.md)\n\n## The `max_items` *limit*\n\n## A ![shelf](shelf.png) picture\n\n## _Now_ & [then][ref]\n\n[ref]: #x\n";
        let slugs: Vec<String> = (heading_anchors(page).into_iter())
            .map(|(_, _, slug)| slug)
            .collect();
        assert_eq!(
            slugs,
            [
                "see-the-guide",
                "the-max_items-limit",
                "a--picture",
                "now--then"
            ]
        );
    }
}
