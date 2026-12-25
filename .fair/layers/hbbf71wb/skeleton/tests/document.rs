//! The page's layer over a design folder with one page, through the engine's face of the layer contract: the units it states, the rules it holds a worker's page to, what a land writes, and the page's finding.

#![allow(clippy::expect_used, reason = "test helpers fail loudly")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use fair_form::Whole;
use fair_os::WholeFile as _;

use fair_base::{DesignFile, DesignPath, NodeKey, RepoPath, TextFile};
use fair_lang::{Design, DesignFiles};
use fair_layer::engine::{EditBlobs, InUse, Made, StageAt, StatedUnit, UnitPaths};
use fair_layer::{
    ChangeId, ChangedFiles, Direction, HandEdit, LandFacts, LandKind, Target, TaskFacts, Unit,
    UnitKey,
};
use fair_project::{Folder, GitCaller, Identity, Opening, ProjectAt, Repository, Submitted};
use fair_target_docs::Docs;
use fair_ties::TieRows as _;

/// The page, which covers the section `limits` and the function `next_item`.
const PROJECT: &str = "# fair 1.0\ndeliver.page guide { path = \"../guide.md\", about = \"A guide to the list.\", covers = { limits, next_item } }\n";
/// A section with a constant whose value the page states.
const ITEMS: &str = "# fair\nsection limits\nconst max_items: int = 100\n";
/// A function the page covers alone.
const NEXT: &str = "# fair\nfn next_item(n: int) → int = n + 1\n";
/// The page as a worker wrote it, one section under each heading.
const GUIDE: &str = "# Guide\n\nA guide to the list.\n\n## limits\n\nThe list holds at most 100 items.\n\n## next_item\n\nIt adds one.\n";

/// The language over the docs target's kinds.
fn opening() -> Opening {
    todo!()
}

/// A folder holding the design folder with `files` and the ids fmt mints them, and the page `guide.md` holding `guide`.
fn project(opening: &Opening, files: &[(&str, &str)], guide: &str) -> fair_os::Scratch {
    todo!()
}

/// An empty repository in `dir`, which holds a person's blobs.
fn repository(dir: &fair_os::Scratch, opening: &Opening) -> Repository {
    todo!()
}

/// The design folder with the page and its two files, the page holding `guide`.
fn guide_project(opening: &Opening, guide: &str) -> fair_os::Scratch {
    todo!()
}

/// The project in `dir`.
fn folder(dir: &fair_os::Scratch, opening: &Opening) -> Folder {
    todo!()
}

/// A named stage (`doc_map` or `document`) over `at`, read through `in_use`, handed to `then`.
fn with_named_stage<T>(
    in_use: &InUse,
    at: ProjectAt<'_>,
    layer: &str,
    then: impl FnOnce(&dyn StageAt, &ProjectAt<'_>) -> T,
) -> T {
    todo!()
}

/// The page's `document` stage over `at`, read through the kinds `in_use`, handed to `then`.
fn with_stage<T>(
    in_use: &InUse,
    at: ProjectAt<'_>,
    then: impl FnOnce(&dyn StageAt, &ProjectAt<'_>) -> T,
) -> T {
    todo!()
}

/// The key of the node `name` in `at`'s design.
fn node(at: &ProjectAt<'_>, name: &str) -> NodeKey {
    todo!()
}

/// The unit of `units` that reads the node `node`.
fn unit_reading(units: &BTreeMap<UnitKey, std::sync::Arc<Unit>>, node: NodeKey) -> UnitKey {
    todo!()
}

/// The page's path.
fn guide() -> RepoPath {
    todo!()
}

#[test]
fn a_page_is_its_head_and_a_section_per_covered_part_and_an_edit_stales_one_section() {
    todo!()
}

#[test]
fn a_carry_states_each_constant_and_writes_only_its_own_sections() {
    todo!()
}

#[test]
fn a_page_states_a_duration_in_any_units_that_come_to_it() {
    todo!()
}

#[test]
fn a_land_writes_the_rows_and_the_outline_under_a_heading_the_worker_renamed() {
    todo!()
}

#[test]
fn no_task_writes_the_outline_and_an_edit_of_it_reaches_the_section_under_its_heading() {
    todo!()
}

#[test]
fn a_heading_a_person_renamed_in_the_outline_is_renamed_on_the_page() {
    todo!()
}

/// The page's outline in `at`.
fn outline(at: &ProjectAt<'_>) -> RepoPath {
    todo!()
}

#[test]
fn a_standing_cascade_on_a_tracked_page_opens_doc_behind_with_each_sections_suggestion() {
    todo!()
}

#[test]
fn removing_a_section_drops_its_page_row_and_removing_a_page_opens_doc_uncovered() {
    todo!()
}

#[test]
fn covering_a_part_the_design_lacks_gives_a_refusal_without_failing_units() {
    todo!()
}

#[test]
fn free_natural_headings_with_stated_page_ties_accept_and_persist_without_fair_names() {
    todo!()
}

#[test]
fn folder_deliverable_plans_pages_orders_index_after_topics_and_carries_back_edits() {
    todo!()
}

fn refuses_a_broken_page_it_was_not_sent_for(
    read: &Folder,
    in_use: &InUse,
    topic_key: &UnitKey,
    topic_path: &RepoPath,
) {
    todo!()
}

/// Every plan of a folder holds its index as a Markdown page, so one that names no Markdown file is said at the design, and no plan is asked for.
#[test]
fn a_folder_whose_index_is_no_markdown_file_is_a_finding_and_asks_for_no_plan() {
    todo!()
}

fn verify_folder_carry_back(
    dir: &fair_os::Scratch,
    opening: &Opening,
    in_use: &InUse,
    topic_key: &UnitKey,
    topic_path: &RepoPath,
) {
    todo!()
}

#[test]
fn links_and_mermaid_validation_refuse_broken_output_and_report_check_findings() {
    todo!()
}

#[test]
fn selective_coverage_exclude_and_index_ordering_work_across_overlapping_docs() {
    todo!()
}

/// A folder deliverable on `docs/`, whose design covers the two items.
const HANDBOOK: &str = "# fair 1.0\ndeliver.page handbook { path = \"../docs\", polish = false, covers = { limits, next_item } }\n";

/// A project whose folder deliverable `docs/` holds `files`, its saved plan the JSON `plan` gives over its revision.
fn handbook(
    opening: &Opening,
    files: &[(&str, &str)],
    plan: impl FnOnce(&ProjectAt<'_>) -> String,
) -> fair_os::Scratch {
    todo!()
}

/// One planned page as JSON, a section under each heading with its items.
fn planned(file: &str, is_index: bool, sections: &[(&str, &[NodeKey])]) -> String {
    todo!()
}

/// A plan of `pages` as JSON.
fn plan_json(pages: &[String]) -> String {
    todo!()
}

#[test]
fn a_land_removes_the_pages_it_wrote_that_left_the_plan_and_no_other_file() {
    todo!()
}

/// What `stage` refuses of a carry of the units `due` that leaves the guide as `page`.
fn refusals(stage: &dyn StageAt, at: &ProjectAt<'_>, due: &[UnitKey], page: &str) -> Vec<String> {
    todo!()
}

/// Writes the page rows that tie each node of `ties` to its place on the design's one page.
fn tie_pages(dir: &fair_os::Scratch, opening: &Opening, ties: &[(&str, &str)]) {
    todo!()
}

#[test]
fn a_section_no_item_owns_stays_as_the_person_wrote_it() {
    todo!()
}

#[test]
fn an_item_under_two_headings_gives_each_section_its_own_unit() {
    todo!()
}

#[test]
fn two_pages_whose_names_spell_alike_have_a_unit_each() {
    todo!()
}

#[test]
fn an_outline_edit_renames_the_one_heading_it_changes() {
    todo!()
}

#[test]
fn the_root_page_of_a_folder_is_its_index_whatever_the_plan_says() {
    todo!()
}

#[test]
fn a_seeded_plan_names_each_file_once() {
    todo!()
}

#[test]
fn a_page_with_two_dots_inside_its_name_is_planned_and_one_that_climbs_is_not() {
    todo!()
}

#[test]
fn an_index_page_is_out_of_date_only_for_pages_it_waits_for() {
    todo!()
}

#[test]
fn a_brief_for_several_pages_gives_the_links_of_each() {
    todo!()
}
