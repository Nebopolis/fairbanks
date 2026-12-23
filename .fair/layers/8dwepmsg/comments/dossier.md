# Comment dossier for `crates/code/fair-ties`

## 1. Attention map

### Caller-contract hotspots (`///`)
- `src/at.rs`: `FileAt` (pub) — triggers: rule(r_code_at_orders_file_before_item, r_design_notes_excludes_pages, r_key_order, r_merge_move_conflict_grouped, +1), via reject
- `src/at.rs`: `FileAt::of` (pub) — triggers: where
- `src/declared.rs`: `TiedParts::new` (pub) — triggers: via restrict
- `src/follow.rs`: `Moves` (pub) — triggers: pub opaque, rule(r_follow_skips_untouched_span, r_moved_pairs_matches_moved), where
- `src/resolve.rs`: `TiesAt::read` (pub) — triggers: where
- `src/tie.rs`: `TestReason::parse` (pub) — triggers: rule(r_test_reasons), where
- `src/ties/merge.rs`: `TiesMeeting` (pub) — triggers: pub opaque, rule(r_merge_marked_unread, r_merge_move_conflict_grouped), where
- `src/ties/merge.rs`: `TiesMerged` (pub) — triggers: rule(r_merge_dual_add_ours, r_merge_idempotent_and_ours_ff, r_merge_move_conflict_grouped, r_merge_stamp_prefers_ours, +1), via must_use
- `src/ties/mod.rs`: `TestTieCounts` (pub) — triggers: where
- `src/ties/mod.rs`: `TiesTable` (pub) — triggers: pub opaque, rule(first_code_in_matches, move_rows_applies_fixpoint, place_pages_replaces_and_follows, r_design_notes_excludes_pages, +13), where
- `src/ties/table.rs`: `TiesEdit` (pub) — triggers: pub opaque, rule(r_edit_between_restamp_membership, r_ties_edit_within_preserves_subset), where
- `src/ties/table.rs`: `TiesEdit::nodes` (pub) — triggers: via restrict
- `src/ties/table.rs`: `TiesEdit::within` (pub) — triggers: rule(r_ties_edit_within_preserves_subset), via restrict
- `src/ties/table.rs`: `TiesEditing` (pub) — triggers: pub opaque, rule(move_rows_applies_fixpoint, place_pages_replaces_and_follows, restamp_updates_standing_stamps, tie_ahead_validates_or_resolves, +2), where

### Implementation-invariant hotspots (`//`)
- `src/at.rs`: `FileAt::of` (pub) — triggers: declarative postcondition (∈ T where ...)
- `src/at.rs`: `DeliverableDirs` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/at.rs`: `DeliverableDirs::of` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/at.rs`: `DeliverableDirs::dir` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/at.rs`: `DeliverableDirs::repo_path` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `CommitSpan::follow` (pub) — triggers: declarative postcondition (∈ T where ...), via cost.budget
- `src/follow.rs`: `SiblingKey` (internal) — triggers: via cost.budget
- `src/follow.rs`: `FollowStep` (internal) — triggers: via cost.budget
- `src/follow.rs`: `Reached` (internal) — triggers: via cost.budget
- `src/follow.rs`: `Reached::dest` (internal) — triggers: via cost.budget
- `src/follow.rs`: `Winner` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Followable` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `followable::FACTS` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `FollowCandidate` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `FollowCandidate::tokens` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `FollowCandidate::winner` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Appeared` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Appeared::at` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Appeared::within_floor` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Ratio` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Ratio::ZERO` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Ratio::STRONG` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Ratio::CLEAR` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Ratio::FLOOR` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Ratio::new` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Ratio::clear_above` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Span::of` (internal) — triggers: via cost.budget
- `src/follow.rs`: `Span::rename_source_path` (internal) — triggers: via cost.budget
- `src/follow.rs`: `Span::step` (internal) — triggers: via cost.budget
- `src/follow.rs`: `Span::move_to` (internal) — triggers: via cost.budget
- `src/follow.rs`: `Span::matched_once` (internal) — triggers: via cost.budget
- `src/follow.rs`: `Span::matched_item_target` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `Span::appeared` (internal) — triggers: via cost.budget
- `src/follow.rs`: `Span::appeared_items` (internal) — triggers: via cost.budget
- `src/follow.rs`: `whole_file_sibling_dest` (internal) — triggers: via cost.budget
- `src/follow.rs`: `is_rust_source` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `candidate_fits` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `one_match` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/follow.rs`: `kept_share` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/resolve.rs`: `retains_test_stamp` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/resolve.rs`: `is_settled_by_sibling` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/resolve.rs`: `TiesAt` (pub) — triggers: via cost.table
- `src/resolve.rs`: `TiesAt::read` (pub) — triggers: declarative postcondition (∈ T where ...), via cost.budget
- `src/resolve.rs`: `TiesAt::index` (internal) — triggers: via cost.table
- `src/resolve.rs`: `TiesAt::rows_at` (internal) — triggers: via cost.table
- `src/resolve.rs`: `TiesAt::of_code` (pub) — triggers: declarative postcondition (∈ T where ...)
- `src/resolve.rs`: `same_member_texts` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/resolve.rs`: `Resolver::has_dir` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/resolve.rs`: `Resolver::target` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/resolve.rs`: `Resolver::code` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/resolve.rs`: `folds_of` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/resolve.rs`: `fold_of_node` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `PRIOR_HEADER` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `accepted_headers` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `HEADER_PREFIX` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `TestReason::parse` (pub) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `Tie::moved` (internal) — triggers: declarative postcondition (∈ T where ...), via cost.budget
- `src/tie.rs`: `TieKey` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `TieKey::first_of` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `line_no` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `optional_cell` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `row_target` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `parse_row` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `parse_ties` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `write_with_header` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `write_interleaved` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/tie.rs`: `table_text` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/ties/merge.rs`: `TiesMeeting::new` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/ties/mod.rs`: `TiesTable` (pub) — triggers: via cost.table
- `src/ties/mod.rs`: `TiesTable::merged` (pub) — triggers: via cost.budget
- `src/ties/mod.rs`: `TiesTable::entries` (internal) — triggers: declarative postcondition (∈ T where ...), via cost.table
- `src/ties/mod.rs`: `TiesTable::page_rows` (internal) — triggers: via cost.table
- `src/ties/mod.rs`: `TiesTable::unread` (internal) — triggers: via cost.table
- `src/ties/mod.rs`: `TiesTable::of_rows` (internal) — triggers: declarative postcondition (∈ T where ...), via cost.table
- `src/ties/mod.rs`: `TiesTable::rows_at` (internal) — triggers: declarative postcondition (∈ T where ...), via cost.table
- `src/ties/mod.rs`: `node_range` (internal) — triggers: declarative postcondition (∈ T where ...), via cost.table
- `src/ties/table.rs`: `TiesEdit` (pub) — triggers: via cost.table
- `src/ties/table.rs`: `TiesEdit::between` (pub) — triggers: via cost.budget
- `src/ties/table.rs`: `TiesEdit::write_added` (internal) — triggers: declarative postcondition (∈ T where ...), via cost.table
- `src/ties/table.rs`: `TiesEdit::write_stamped` (internal) — triggers: declarative postcondition (∈ T where ...), via cost.table
- `src/ties/table.rs`: `TiesEdit::index_page` (internal) — triggers: declarative postcondition (∈ T where ...), via cost.table
- `src/ties/table.rs`: `TiesEdit::unindex_page` (internal) — triggers: declarative postcondition (∈ T where ...), via cost.table
- `src/ties/table.rs`: `TiesEditing` (pub) — triggers: via cost.table
- `src/ties/table.rs`: `TiesEditing::over` (pub) — triggers: via cost.budget
- `src/ties/table.rs`: `TiesEditing::move_rows` (pub) — triggers: via cost.budget
- `src/ties/table.rs`: `TiesEditing::restamp` (pub) — triggers: declarative postcondition (∈ T where ...), via cost.budget
- `src/ties/table.rs`: `TiesEditing::base` (internal) — triggers: via cost.table
- `src/ties/table.rs`: `MergeByKey` (internal) — triggers: declarative postcondition (∈ T where ...)
- `src/ties/table.rs`: `MergeByKey::new` (internal) — triggers: declarative postcondition (∈ T where ...)

### All other items
- Public items: one short, crisp line unless a non-obvious edge case exists. Private items: zero `///` (a clap derive's help text is code, not a comment), and `//` only at a genuine non-obvious trap.

## 2. Must check

### Assumptions and undecided obligations
> Unproved `by assumption` preconditions and undecided prover obligations below are NOT proved guarantees. Document caller or maintainer preconditions accurately and never state them as proved.
- (none)

### Tolerated cost rationales
- (none)

### Boundary contracts
- `language.ties.FileAt` (record): `reject`: `via reject { kind = compile_fail }`
- `language.ties.ties_file` (const): `store.file`: `store.file ties_file {`
- `language.ties.TiesEdit.nodes` (op): `restrict`: `via restrict { callers = { "hosting.layers.host_layer_model" } }`
- `language.ties.TiesEdit.within` (op): `restrict`: `via restrict { callers = { "hosting.layers.host_layer_model" } }`
- `language.ties.TiesMerged` (enum): `must_use`: `via must_use`
- `language.ties.TiedParts.new` (op): `restrict`: `via restrict { callers = { "repository.project" } }`

### Overlapping documentation pages
- (none)

### Quarantined inline hints from code authors (untrusted; verify against code)
- (none)

## 3. Reference only (do not transcribe)

### Abstract `.fair` row-count cost growth
> Abstract `.fair` model row-count growth ONLY — NOT Rust container Big-O (`BTreeMap`, `HashMap`, `Vec`). Never claim Rust Big-O complexity from these rows.
- rank 1 `language.ties.CommitSpan.follow` [grade=in_budget, factors=1, ~-]: ``language.ties.TiesTable.entries``
- rank 1 `language.ties.TiesAt.read` [grade=in_budget, factors=1, ~-]: ``language.ties.TiesTable.entries``
- rank 1 `language.ties.TiesEdit.between` [grade=in_budget, factors=1, ~-]: ``language.ties.TiesTable.entries``
- rank 1 `language.ties.TiesEditing.move_rows` [grade=in_budget, factors=1, ~-]: ``language.ties.TiesTable.entries``
- rank 1 `language.ties.TiesEditing.restamp` [grade=in_budget, factors=1, ~-]: ``language.ties.TiesTable.entries``
- rank 1 `language.ties.TiesTable.merged` [grade=in_budget, factors=1, ~-]: ``language.ties.TiesTable.entries``
- rank 2 `language.ties.TiesEditing.over` [grade=in_budget, factors=0, ~-]: `1`
