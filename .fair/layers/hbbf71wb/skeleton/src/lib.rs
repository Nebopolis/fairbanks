//! The docs target: unified Markdown documentation deliverables (single pages and multi-page
//! folders with indexes) built from covered `.fair` objects/items with opaque ties, cross-page
//! catalogs and link/anchor validation, deterministic Mermaid diagram scaffolds and validation,
//! post-generation editorial polish (`Audits`), and full carry-back (`Direction::Back`).

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// Information architecture layer for multi-page folder deliverables.
mod doc_map;
/// The document layer: drafting, validation, editorial polish, and carry-back.
mod document;
/// Deterministic dossier renderer (item specs, Mermaid scaffolds, code/CLI, catalog, findings).
mod dossier;
/// Resolved layout of a single-file or multi-page folder deliverable.
mod layout;
/// Project-wide doc catalog and GFM link/anchor validator.
mod links;
/// CommonMark/GFM parsing, heading cuts, slugification, link/fence extraction, and hygiene.
mod markdown;
/// Deterministic Mermaid diagram scaffolds and pure-Rust structural validator.
mod mermaid;
/// Unified deliverable configuration, opaque `DocPlace` ties, and Markdown I/O.
mod page;
/// Structured documentation plan (`DocPlan`) seeding and validation.
mod plan;
/// Target and unified `deliver.page` kind registration.
mod target;

pub use target::Docs;
