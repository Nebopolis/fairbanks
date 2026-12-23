//! The docs target: each page a project declares, written section by
//! section from the parts its scope covers, with its outline and the page
//! rows that place its sections. The engine reaches it only as a
//! [`fair_layer::Target`].

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// The page's one layer, which carries its sections to the page and back.
mod document;
/// A page's shape: its head and each section, with their headings.
mod layout;
/// The one `CommonMark` cut of a page at its headings.
mod markdown;
/// A page deliverable, its Markdown file and its outline.
mod page;
/// The target and its kind.
mod target;

pub use target::Docs;
