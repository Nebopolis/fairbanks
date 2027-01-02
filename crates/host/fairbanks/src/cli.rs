//! The command line: each command and op with its arguments, each read
//! once into its type where clap reads it.

use std::num::{NonZeroU64, NonZeroUsize};
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use fair_base::{JobHash, NamedPath, RepoDir, RepoPath};
use fair_host::DesignTool;
use fair_lang::NodeName;

use crate::app::values::{file_line, job_hash, named_file, repo_dir, repo_file};

/// The version this binary prints, which the build script writes.
pub(crate) const VERSION: &str = env!("FAIRBANKS_VERSION");

/// Compact .fair designs carried to code, docs, and verification artifacts by subagents or an external orchestrator.
#[derive(Parser)]
#[command(name = "fairbanks", version = VERSION, arg_required_else_help = true)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,
}

/// What outside the design `check design` compares it with. Write each before NAME.
#[derive(Args)]
#[command(group = clap::ArgGroup::new("outside")
    .args(["traces", "probes", "probes_dir", "write_probes"])
    .multiple(true))]
pub(crate) struct OutsideArgs {
    /// Compare the steps of this `# fair-trace 1` JSONL trace file with the design's state machines.
    #[arg(long, value_name = "FILE")]
    pub(crate) traces: Option<PathBuf>,
    /// Run each deliver.verify folder's probes and require its observed nodes to be grounded.
    /// Without declarations, read `<design>/../verify/probes`.
    #[arg(long)]
    pub(crate) probes: bool,
    /// Use one directory of `*.toml` probe specs in place of the declared directories (implies `--probes`).
    #[arg(long, value_name = "DIR")]
    pub(crate) probes_dir: Option<PathBuf>,
    /// Carry grounded probe observations back into the design's `meta/probes.tsv` and `meta/sizes.tsv` (implies `--probes`).
    #[arg(long)]
    pub(crate) write_probes: bool,
    /// Fail when `--traces` or `--probes` leaves any covered state, transition, or observed node uncovered. Needs one of them.
    #[arg(long, requires = "outside")]
    pub(crate) require_coverage: bool,
}

impl OutsideArgs {
    /// Whether the design is compared with nothing.
    pub(crate) const fn is_empty(&self) -> bool {
        self.traces.is_none() && !self.runs_probes()
    }

    /// Whether its probes run.
    pub(crate) const fn runs_probes(&self) -> bool {
        self.probes || self.probes_dir.is_some() || self.write_probes
    }
}

/// A subcommand of `fairbanks`.
#[derive(Subcommand)]
pub(crate) enum Command {
    /// Format, check, read or edit a project's design.
    Design(DesignArgs),
    /// Lift Rust code into a design folder, or write the folder in the form a lift adds to.
    ///
    /// Lifts a Rust file, module, crate or workspace into DESIGN, whose
    /// parent holds the code, and writes each design file the lift changes,
    /// whole: the .fair files, the ids table and the ties table. `normalize`
    /// writes each file fmt or the ties table's writer would change, as they
    /// write it, so a lift then adds to the folder. Only a lift takes a
    /// folder that holds no design yet, and it fails when it states nothing
    /// there.
    Lift(LiftArgs),
    /// Make a design beside your projects that ships nothing.
    Scratch(ScratchArgs),
    /// Have git merge the tables of a design by row.
    Merge(MergeArgs),
    /// Commit a tooled job's local files on its design branch.
    ///
    /// Git ignores those files. With no path it takes every local file that
    /// differs. Needs no host. A running host reads the commit as it reads
    /// any other. A native project refuses it: use git commit there. A
    /// message whose trailers hold `Fair-Answer: <event> <choice>` answers
    /// that event, and needs no file to differ.
    Commit {
        /// What the edit means; by default the message names the files.
        #[arg(short, long)]
        message: Option<fair_project::CommitMessage>,
        /// The local files to commit.
        #[arg(value_parser = named_file)]
        paths: Vec<NamedPath>,
    },
    /// Run the design check, or another check in the list `checks` gives, on this checkout as it stands.
    ///
    /// Inside a checkout it runs on the checkout's files, committed or not,
    /// with the job's local files, in a check checkout of the job's pool
    /// under the check wrapper. A running host's queue takes it, so it
    /// shares the host's limit and shows in status; with no host this
    /// process runs it. Outside any repository only `design` runs, on the
    /// folder's design, with no design to compare interfaces against. In a
    /// project below the repository's top, which holds its own design, only
    /// `design` runs, on that design. A design check that finds no design
    /// gives no verdict. It exits 0 when the check passes, 1 when it fails
    /// and 2 with no verdict. The design check fails on an error or a
    /// warning.
    ///
    /// With `--traces` or a probe option, `design` is also compared with
    /// recorded steps or with the world, on the files as they stand. What
    /// departs is printed after the check and is no finding of the design:
    /// the code, the world or the design may be what is wrong. It exits 1
    /// then too, and 2 when there is nothing to compare.
    Check {
        /// Run as if started in DIR.
        #[arg(short = 'C', long, value_name = "DIR", default_value = ".")]
        dir: PathBuf,
        /// Print the run as JSON.
        #[arg(long, conflicts_with = "outside")]
        json: bool,
        /// Print the run cut to the first and last few KiB of its findings or
        /// output, with a line that counts what it leaves out, as an agent's
        /// context keeps it. Write it before NAME.
        #[arg(long)]
        cut: bool,
        /// Per-goal solver work budget override for `design` (default 20000000). Write it before NAME.
        #[arg(long)]
        work_limit: Option<NonZeroU64>,
        /// Per-start progress timeline point budget override for `design` (default 2048). Write it before NAME.
        #[arg(long)]
        timeline_limit: Option<NonZeroUsize>,
        /// Ask one part of the goals of `design`, such as `1/4` for the first of four. The design
        /// passes its check where each of the four passes. Write it before NAME.
        #[arg(long, value_name = "NTH/COUNT")]
        part: Option<fair_lang::CheckPart>,
        #[command(flatten)]
        outside: OutsideArgs,
        /// `design`, or the name of another check in the list `checks` gives.
        name: String,
        /// For `design`, one node or folder whose findings and verdict it
        /// gives, `.` for the design folder itself; for a declared check, words added
        /// to its command, before any --, to run less of it, as in
        /// `check test --test host`.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        words: Vec<String>,
    },
    /// List the checks that `check` runs by name.
    ///
    /// They are the design check, those the project declares, and a docs
    /// and a doctest check of each Cargo package the design ships. A host
    /// runs all of them before its job settles. Each line gives a name,
    /// then a tab and the command the check runs. Exits 1 outside a
    /// repository, and in a project below its top.
    Checks {
        /// Run as if started in DIR.
        #[arg(short = 'C', long, value_name = "DIR", default_value = ".")]
        dir: PathBuf,
    },
    /// List what waits on you in this checkout's job, with no host.
    ///
    /// Findings that need an edit on a concrete layer, open events, the
    /// other open findings, and what holds the job from settling. Reads
    /// the job's saved state. Exits 1 when a part of the job does not read,
    /// after it prints the rest.
    Attention,
    /// Say which commit, cause and decision a line comes from.
    ///
    /// Names the commit that last changed the line, the cause the host
    /// recorded when it landed that commit, and the decisions made on that
    /// change while the job's state lasts. A commit with no host trailer
    /// shows the open findings on the file instead. Needs no host. Exits 1
    /// when a part of the job does not read, after it prints the rest.
    Why {
        /// The line, as `FILE:LINE` with lines from 1.
        #[arg(value_parser = file_line)]
        at: (RepoPath, NonZeroUsize),
    },
    /// List the refs of jobs no checkout has, or remove one job's.
    ///
    /// Lists each job of this repository whose checkout is gone, with its
    /// refs, a tooled job's design branch included. A checkout that was moved
    /// shows here too, so check a job before removing it.
    Orphans {
        /// Delete that job's refs.
        #[arg(long, value_parser = job_hash)]
        remove: Option<JobHash>,
    },
    /// Serve the MCP server on stdio (the plugin starts it).
    Mcp {
        /// What the process this one replaced carried.
        #[arg(long)]
        carry: Option<String>,
        /// Only read the carried state.
        #[arg(long)]
        check: bool,
    },
    /// Serve an external work-slot host on a Unix socket for an external orchestrator.
    Serve {
        /// Checkout directory to serve. Default: current directory.
        #[arg(short = 'C', long, value_name = "DIR", default_value = ".")]
        dir: PathBuf,
        /// Explicit Unix socket path to bind. Default: the checkout's `.fairbanks/host.sock`.
        #[arg(long, value_name = "PATH")]
        socket: Option<PathBuf>,
        /// Start the host paused until resumed.
        #[arg(long)]
        paused: bool,
        /// Deliverables to work on, comma-separated: kinds (code, workspace, page, design, verify), design folders whose `via` line declares one, or paths of named values. Default: all, or those the job already has.
        #[arg(long, value_name = "WORD", value_delimiter = ',', num_args = 1..)]
        deliverables: Vec<String>,
    },
    /// Print the version.
    Version,
}

/// `design`: the formatter, the reference, and the design tool.
///
/// Every op but `reference` takes DIR, the project's design folder, first.
/// A NODE is a name qualified from that folder, such as jobs.job, or an id.
/// A FILE is a path under that folder. An op exits non-zero
/// when DIR holds no `.fair` file, or when a word it is given matches
/// nothing. An edit writes only when the check finds no error it adds, and
/// exits non-zero when refused.
#[derive(Args)]
#[command(subcommand_value_name = "OP")]
pub(crate) struct DesignArgs {
    #[command(subcommand)]
    pub(crate) op: DesignOp,
}

/// `scratch`: design projects that ship nothing.
///
/// A scratch space is a design project in a folder and git repository of its
/// own. It holds each codebase it reasons over as a submodule at
/// `code/NAME`, and imports that codebase's design where it has one. None of
/// its deliverables ships. Something in it reaches a project only by
/// `promote`.
#[derive(Args)]
#[command(subcommand_value_name = "OP")]
pub(crate) struct ScratchArgs {
    #[command(subcommand)]
    pub(crate) op: ScratchOp,
}

/// An op of `scratch`.
#[derive(Subcommand)]
pub(crate) enum ScratchOp {
    /// Make a scratch space over each CHECKOUT.
    ///
    /// Each codebase is held at the commit that landed on its default
    /// branch, as this machine knows it. It needs no network.
    New {
        /// Its name, and its folder's.
        name: String,
        /// A folder in a git checkout of each codebase. With none, the checkout around the current directory, where there is one.
        checkouts: Vec<PathBuf>,
        /// The question the space is for.
        #[arg(long, value_name = "TEXT")]
        about: Option<String>,
        /// The folder to make it in. Default: `fairbanks/scratch` in your data folder (`XDG_DATA_HOME` when it is an absolute path, else `~/.local/share`).
        #[arg(long = "in", value_name = "DIR")]
        into: Option<PathBuf>,
    },
    /// List your scratch spaces, in `fairbanks/scratch` of your data folder.
    ///
    /// Each with its question, the commit of each codebase and how far the
    /// landed one is ahead of it as this machine knows, how many nodes it
    /// states and whether a host runs on it.
    List {
        /// Print the list as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Take named nodes of a scratch space into a project's design, and
    /// without --write only say what that would do.
    ///
    /// It prints the text it adds, the findings of the design check it
    /// adds and clears, the ties it brings, and what a host working on all
    /// deliverables would then write. A name of the space's import of that
    /// project becomes the project's own. It is refused where a node names
    /// another of the space that is not named here. Where it adds an error it
    /// exits 1, and --write writes nothing. The nodes stay in the space.
    Promote {
        /// Each node at the top of a file, by its name in the space's design.
        #[arg(required = true, value_name = "NODE")]
        nodes: Vec<NodeName>,
        /// A folder of the project, whose design is `design` in it.
        #[arg(long, value_name = "CHECKOUT")]
        into: PathBuf,
        /// The file that takes them, under the project's design folder.
        #[arg(long, value_name = "FILE")]
        file: String,
        /// A folder of the scratch space. Default: the current directory.
        #[arg(short = 'C', long, value_name = "DIR", default_value = ".")]
        dir: PathBuf,
        /// Write it into the project's working tree. Nothing is committed.
        #[arg(long)]
        write: bool,
    },
}

/// `merge`: git's merge of the ids, ties and confirmed tables under a design's `meta/`.
#[derive(Args)]
pub(crate) struct MergeArgs {
    #[command(subcommand)]
    pub(crate) op: MergeOp,
}

/// An op of `merge`.
#[derive(Subcommand)]
pub(crate) enum MergeOp {
    /// Write the config that has git merge the tables by row in a repository.
    ///
    /// Every checkout of the repository shares the config. Git reads which
    /// files to merge so from `.gitattributes`, and this prints the lines to
    /// add where it names none. `design fmt` and each design op that writes
    /// do the same where `.gitattributes` names them.
    Setup {
        /// A folder of the repository, or a bare one.
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    /// Merge one table, as git runs it.
    ///
    /// Writes the merge over OURS. It exits 0 when every row is settled, 1
    /// when it leaves rows between conflict markers, and 2, with OURS as it
    /// was, when a version does not read.
    Driver {
        /// The table as both sides last shared it (git's `%O`).
        base: PathBuf,
        /// The table of the side merged into (git's `%A`).
        ours: PathBuf,
        /// The table of the side merged in (git's `%B`).
        theirs: PathBuf,
        /// The table's path in the repository (git's `%P`).
        path: PathBuf,
    },
}

/// What `lift` reads: the design folder, what to lift, and an index of the code.
#[derive(Args)]
pub(crate) struct LiftArgs {
    /// The design folder, made where it is not, whose parent holds the code.
    pub(crate) design: PathBuf,
    /// What to lift, each path from the design folder's parent, or `normalize`.
    #[command(subcommand)]
    pub(crate) what: LiftWhat,
    /// A SCIP index of the code, such as `rust-analyzer scip` writes, whose
    /// references join the index's. With it each lifted effect states the
    /// other lifted effects it may call. Without it or `--rustc` no effect
    /// states its calls.
    #[arg(long, global = true, conflicts_with = "rustc")]
    pub(crate) scip: Option<PathBuf>,
    /// The rustc driver's index of the code, such as `fair-facts-driver
    /// index` writes for this repository, whose calls, mentions and
    /// writes join the index's. With it each lifted effect states the
    /// other lifted effects it calls by how it makes them: a `do` where it
    /// always makes each of them, else a rule for those it always makes, one
    /// for those it makes where its result is `ok`, and one for those it may
    /// make.
    #[arg(long, global = true)]
    pub(crate) rustc: Option<PathBuf>,
    /// Lifts every item of the crates it reads, whatever its visibility: what each crate's root gives, and every type those nodes name, as nodes marked `pub`; every other item as a node of its crate's folder not marked `pub`. With `--rustc`, each lifted effect states its calls of the others, private ones included.
    #[arg(long, global = true)]
    pub(crate) inside: bool,
}

/// What `lift` lifts, or the folder's normalizing.
#[derive(Subcommand)]
pub(crate) enum LiftWhat {
    /// Writes each design file that fmt or the ties table's writer would
    /// change, as they write it, so a lift then adds to the folder. Takes
    /// no option.
    Normalize,
    /// The members of the workspace whose manifest is in PATH.
    Workspace {
        /// The workspace's folder.
        #[arg(value_parser = repo_dir)]
        path: RepoDir,
    },
    /// The package whose manifest is in PATH.
    Crate {
        /// The package's folder.
        #[arg(value_parser = repo_dir)]
        path: RepoDir,
    },
    /// The module MODULE, as `reader::index`, of the package in PATH.
    Module {
        /// The package's folder.
        #[arg(value_parser = repo_dir)]
        path: RepoDir,
        /// The module's path from the crate's root.
        module: fair_project::ModulePath,
    },
    /// The Rust file at PATH.
    File {
        /// The file.
        #[arg(value_parser = repo_file)]
        path: RepoPath,
    },
}

/// Where `design view` reads a command's output: standard input, written `-`, or a file.
#[derive(Clone, Debug)]
pub(crate) enum OutputFrom {
    /// Standard input.
    Stdin,
    /// The file at the path.
    File(PathBuf),
}

impl std::str::FromStr for OutputFrom {
    type Err = std::convert::Infallible;

    fn from_str(written: &str) -> Result<OutputFrom, Self::Err> {
        Ok(if written == "-" {
            OutputFrom::Stdin
        } else {
            OutputFrom::File(PathBuf::from(written))
        })
    }
}

impl OutputFrom {
    /// The command's output, read whole as text.
    ///
    /// # Errors
    /// When the source cannot be read, is no file, or is not text.
    pub(crate) fn read(&self) -> std::io::Result<fair_lang::CommandOutput> {
        match self {
            OutputFrom::Stdin => {
                fair_os::Stdin::read::<fair_lang::CommandOutput>()?.map_err(std::io::Error::other)
            }
            OutputFrom::File(path) => fair_os::Disk::read::<fair_lang::CommandOutput>(path)?
                .present()
                .map_err(std::io::Error::other)?
                .ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        format!("{} is not there", path.display()),
                    )
                }),
        }
    }
}

/// An op of `design`.
#[derive(Subcommand)]
pub(crate) enum DesignOp {
    /// Write each file in its stored spelling and give every node a row in
    /// meta/ids.tsv; writes nothing while a file does not parse.
    Fmt {
        /// The project's design folder.
        dir: PathBuf,
        /// Write nothing, name each file fmt would change, and exit non-zero
        /// when there is one.
        #[arg(long)]
        check: bool,
    },
    /// Print the deterministic read-only derived `surface` view of a design folder.
    Surface {
        /// The project's design folder.
        dir: PathBuf,
        /// Limit output to one named `deliver.code` deliverable.
        #[arg(long)]
        deliverable: Option<String>,
        /// Include live upstream tied signatures (`ties.tsv` + `fair-code`) and live downstream caller examples from other deliverables.
        #[arg(long)]
        with_ties: bool,
    },
    /// Print the statement set of a design folder: each statement with its id, kind and input condition.
    Obligations {
        /// The project's design folder.
        dir: PathBuf,
        /// Show the whole code deliverable by folder or slug, with each statement's class, declarations and verification assignments.
        #[arg(long)]
        deliverable: Option<String>,
        /// Print the deliverable's set as JSON.
        #[arg(long, requires = "deliverable")]
        json: bool,
        /// Compare statements, assignments and named tests with the same deliverable in this earlier design folder.
        #[arg(long, requires = "deliverable")]
        against: Option<PathBuf>,
    },
    /// Make each small change of a design in turn, and list those that no rule or type notices.
    ///
    /// Nothing the design claims rests on what such a change changes. Rules and attributes are not
    /// changed.
    Poke {
        /// The project's design folder.
        dir: PathBuf,
        /// The folder or node to change (`.` for the whole design).
        scope: Option<String>,
        /// Only what the edit of the design left unnoticed: its nodes and those a changed rule reads.
        #[arg(long, conflicts_with = "scope")]
        changed: bool,
        /// The design folder before the edit; where the branch forked by default.
        #[arg(long, requires = "changed")]
        base: Option<PathBuf>,
    },
    /// Read a design from its entrypoints down, one layer at a time.
    ///
    /// A folder prints its nodes by layer: first the entrypoints, then what each layer reads. A
    /// node prints its lines, the rules it is held to, what it trusts, and what to open next.
    Walk {
        /// The project's design folder.
        dir: PathBuf,
        /// The folder or node to read (`.` for the whole design).
        scope: Option<String>,
    },
    /// Print a design as one JSON value, for a program that shows it.
    ///
    /// It holds the text of each file with what each name in it stands for, each node with what it
    /// reads and where each rule stands, each machine, finding and open item, and what the design
    /// delivers.
    Map {
        /// The project's design folder.
        dir: PathBuf,
        /// Ask no goal, so that a large design prints at once and no rule has a standing.
        #[arg(long)]
        unproved: bool,
    },
    /// Write a copy of a design that explains nothing: opaque names, other letters in each text, and no comment.
    ///
    /// Prints what each name of the copy stands for. Fails when the folder to write holds anything.
    Blind {
        /// The project's design folder.
        dir: PathBuf,
        /// The folder to write the copy into, a new or an empty one.
        out: PathBuf,
    },
    /// Audit formality across a design folder: prose rules, facts of the outside, open obligations, `tests` tie reasons, and dangling Rust items.
    Audit {
        /// The project's design folder.
        dir: PathBuf,
        /// List per-crate dangling non-test Rust items that have no `carries` tie in `meta/ties.tsv`.
        #[arg(long)]
        dangling: bool,
        /// Filter dangling-item output to crates whose path contains this substring (implies listing every dangling symbol in matched crates).
        #[arg(long = "crate")]
        crate_filter: Option<String>,
    },
    /// Write example runs of the design's state machines: `# fair-trace 1` traces that together take every transition.
    ///
    /// Fails where no run is found to take a transition, and names it. Writes nothing for a design with an error or no state machine.
    WriteTraces {
        /// The project's design folder.
        dir: PathBuf,
        /// The file to write.
        out: PathBuf,
    },
    /// Write the suites derived from the design: `obligations.jsonl`, `vectors.jsonl`, `negative.jsonl` and `boundaries.tsv`.
    WriteSuites {
        /// The project's design folder.
        dir: PathBuf,
        /// The folder to write them into.
        out: PathBuf,
    },
    /// Compare a command's rendered output with the layout of the view at that command, and print each line that departs from it.
    View {
        /// The project's design folder.
        dir: PathBuf,
        /// The view, by its name or path.
        view: fair_lang::NodeName,
        /// The file that holds the command's output, `-` for standard input.
        output: OutputFrom,
    },
    /// The language's sections and the std modules with no topic; else `grammar`, `kinds`, `std`, or `std.NAME`.
    Reference {
        /// The topic.
        topic: Option<fair_lang::TopicWord>,
    },
    #[command(flatten)]
    Tool(DesignTool),
}
