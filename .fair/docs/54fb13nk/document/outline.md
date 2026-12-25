## Choose an example

```fair
enum Example = todo | a_check_finds_a_fault | lift_a_crate | a_page_from_a_design
```
```fair
const worked_examples: list[Example] = [
  a_check_finds_a_fault,
  a_page_from_a_design,
  lift_a_crate,
  todo
]
```

## Give an existing crate a design

```fair
pub enum Command =
| design { op: DesignOp via cli.positional }
| lift { ...LiftArgs }
| commit { message: text?, paths: list[NamedPath] via cli.positional }
| check { ...CheckArgs }
| attention
| why { at: FileLine via cli.positional }
| orphans { remove: JobHash? }
| mcp { carry: text?, check: bool }
| serve { ...ServeArgs }
| version
via cli.program { name = "fairbanks" }
```
tie: carries x72v04bd:src/app/values.rs job_hash
tie: carries x72v04bd:src/app/values.rs named_file
tie: carries x72v04bd:src/cli.rs Cli
tie: carries x72v04bd:src/cli.rs Command

## Write a page from a design

```fair
record DocConfig {
  about: text = "",
  kind: DocKind = guide,
  coverage: DocCoverage = complete,
  index_name: RepoPath = default_index,
  index_refused: text? = none,
  indexes: set[NodeKey] = {},
  exclude: set[PartKey] = {},
  diagrams: DocDiagramsMode = auto,
  polish: bool = true,
  findings: set[text] = {}
}
```
tie: carries hbbf71wb:src/page.rs DocConfig
tie: carries hbbf71wb:src/page.rs DocConfig::digest_key
tie: carries hbbf71wb:src/page.rs DocConfig::of
tie: carries hbbf71wb:src/target.rs ABOUT
tie: carries hbbf71wb:src/target.rs COVERAGE
tie: carries hbbf71wb:src/target.rs DIAGRAMS
tie: carries hbbf71wb:src/target.rs EXCLUDE
tie: carries hbbf71wb:src/target.rs FINDINGS
tie: carries hbbf71wb:src/target.rs INDEX
tie: carries hbbf71wb:src/target.rs INDEXES
tie: carries hbbf71wb:src/target.rs KIND
tie: carries hbbf71wb:src/target.rs POLISH

