//! The one reading of a Markdown page, as GitHub reads it, and the headings a tie names.

use std::ops::Range;

use pulldown_cmark::{Event, OffsetIter, Options, Parser, Tag, TagEnd};

/// One heading of a page: level, its text as written, the text a reader sees of it, byte range of its text, and full line range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading<'t> {
    /// Its level, 1 for a title.
    pub level: usize,
    /// Its text as written, without the `#` marks.
    pub text: &'t str,
    /// The text a reader sees of it.
    pub shown: String,
    /// The byte range of its text.
    pub at: Range<usize>,
    /// The byte range of its whole lines.
    pub lines: Range<usize>,
}

/// Returns the events of `page`, each with its byte range.
#[must_use]
pub fn events(page: &str) -> OffsetIter<'_> {
    let dialect = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    Parser::new_ext(page, dialect).into_offset_iter()
}

/// Returns every heading of `page` in order.
#[must_use]
pub fn headings(page: &str) -> Vec<Heading<'_>> {
    let mut found = Vec::new();
    let mut open: Option<(usize, Range<usize>, Option<Range<usize>>)> = None;
    let (mut shown, mut images) = (String::new(), 0_usize);
    for (event, range) in events(page) {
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
                    let mut inner = inner.unwrap_or(block.end..block.end);
                    // The text of an escaped mark starts behind its backslash.
                    if page[block.start..inner.start].ends_with('\\') {
                        inner.start -= 1;
                    }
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
