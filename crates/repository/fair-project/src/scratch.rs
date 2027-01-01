//! A scratch space: a design project in a folder and git repository of its
//! own, none of whose deliverables ships, which holds each codebase it
//! reasons over as a submodule at `code/NAME`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use fair_base::{FileWrites, FilesWrite as _, Name, RepoPath};
use fair_checkout::Claimed;
use fair_git::{Git, Landed};
use fair_lang::{Design, LanguageVersion};
use fair_os::{Disk, Places, WorkingTree};
use serde::Serialize;

use crate::error::GitResult as _;
use crate::imports::{Imports, PlainText, project_version, read_plain};
use crate::{Folder, Opening, ProjectError, ProjectImport, ToolSaid};

/// The branch a scratch space is on, since a host commits on no default branch.
const BRANCH: &str = "scratch";

/// The folder of a scratch space that holds its codebases.
pub(crate) const CODE: &str = "code";

/// What a new scratch space ignores: what a host keeps in its checkout.
const IGNORED: &str = "/.fairbanks\n";

/// What a new scratch space says of itself where nobody said.
const NO_QUESTION: &str = "The question of this scratch space is still to be written.";

/// Why a scratch space is not made, or nothing is promoted from one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScratchRefused {
    /// A space's name that is no single step of a path.
    NoName(String),
    /// The folder of a new space is there already.
    Taken(PathBuf),
    /// A checkout whose default branch has no commit.
    Unborn(PathBuf),
    /// Two codebases of one name.
    TwoNamed(String),
    /// A folder that lies in no scratch space's checkout.
    NoSpace(PathBuf),
    /// A file of a design that does not parse.
    Unread(PathBuf),
    /// A project whose repository no codebase of the space is.
    AnotherRepository(String),
    /// A word that is no path of a design file.
    NoFile(String),
    /// A promote that names no node.
    NoNodes,
    /// A name of no node of the space.
    NoNode(String),
    /// A node under another, a section or a `via` line.
    NotTopLevel(String),
    /// A name the target's folder holds already.
    NameTaken(String),
    /// The nodes of the space that the named ones name and that are not named.
    Unnamed(Vec<String>),
    /// The imports the named nodes use that the target lacks.
    NoImport(Vec<String>),
    /// The target's text as the language would not take it.
    Untaken(String),
    /// The names that would mean something else in the target, each with its node.
    Rebound(Vec<String>),
    /// A new space's design that fmt refuses, in its words.
    Unformatted(String),
}

impl fmt::Display for ScratchRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScratchRefused::NoName(name) => {
                write!(f, "`{name}` is no name of a folder")
            }
            ScratchRefused::Taken(dir) => write!(f, "{} is there already", dir.display()),
            ScratchRefused::Unborn(dir) => {
                write!(f, "{}: its default branch has no commit", dir.display())
            }
            ScratchRefused::TwoNamed(name) => write!(f, "two codebases are named `{name}`"),
            ScratchRefused::NoSpace(dir) => {
                write!(f, "{} lies in no git checkout", dir.display())
            }
            ScratchRefused::Unread(file) => write!(f, "{} does not parse", file.display()),
            ScratchRefused::AnotherRepository(address) => {
                write!(f, "no codebase of this space is {address}")
            }
            ScratchRefused::NoFile(file) => {
                write!(f, "`{file}` is no `.fair` file under the design folder")
            }
            ScratchRefused::NoNodes => f.write_str("name a node to promote"),
            ScratchRefused::NoNode(name) => write!(f, "`{name}` is no node of the space"),
            ScratchRefused::NotTopLevel(name) => {
                write!(f, "`{name}` is no node at the top of a file")
            }
            ScratchRefused::NameTaken(name) => {
                write!(f, "the project's design holds `{name}` already")
            }
            ScratchRefused::Unnamed(names) => write!(
                f,
                "these name nodes of the space that are not promoted with them, so name those too or state them otherwise: {}",
                names.join(" ")
            ),
            ScratchRefused::NoImport(aliases) => write!(
                f,
                "the project's design has no import named {}",
                aliases.join(", ")
            ),
            ScratchRefused::Rebound(names) => write!(
                f,
                "in the project, names of these would mean something else, so rename the node that takes the name or promote into another folder: {}",
                names.join("; ")
            ),
            ScratchRefused::Unformatted(why) => {
                write!(f, "the new design does not format: {why}")
            }
            ScratchRefused::Untaken(text) => {
                write!(f, "the project's file would not read:\n{text}")
            }
        }
    }
}

/// A scratch space to make.
#[derive(Clone, Copy, Debug)]
pub struct NewScratch<'a> {
    /// The folder that holds it.
    pub into: &'a Path,
    /// Its name, and its folder's.
    pub name: &'a str,
    /// A folder of each codebase it reasons over; with none, the checkout around the working folder, where there is one.
    pub checkouts: &'a [PathBuf],
    /// Its question.
    pub about: Option<&'a str>,
}

/// A scratch space as it was made, which prints what it holds and the commands that come next.
#[derive(Clone, Debug)]
pub struct MadeScratch {
    /// Its folder.
    pub dir: PathBuf,
    codebases: Vec<Codebase>,
}

/// A codebase a new space holds.
#[derive(Clone, Debug)]
struct Codebase {
    name: String,
    landed: Landed,
    /// Its name in the design: its folder, and its import's alias.
    alias: Name,
    /// The folders of its design that hold a design file, where it has one, or why the design is not imported.
    design: Option<Result<Vec<String>, String>>,
}

impl fmt::Display for MadeScratch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let dir = self.dir.display();
        writeln!(f, "made the scratch space {dir}")?;
        for code in &self.codebases {
            let Codebase {
                name,
                landed,
                alias,
                design,
            } = code;
            writeln!(
                f,
                "{CODE}/{name} holds {} of {}, from {}",
                landed.commit, landed.address, landed.date
            )?;
            match design {
                None => writeln!(f, "  it has no design to import")?,
                Some(Err(why)) => writeln!(f, "  its design is not imported: {why}")?,
                Some(Ok(folders)) => {
                    writeln!(
                        f,
                        "  its design is imported: `use extra.{alias}.FOLDER {{ … }}`"
                    )?;
                    if !folders.is_empty() {
                        writeln!(f, "  folders: {}", folders.join(", "))?;
                    }
                }
            }
        }
        writeln!(f, "next:")?;
        writeln!(f, "  fairbanks check -C {dir} design")?;
        writeln!(
            f,
            "  fairbanks serve -C {dir}, or call `start` in a session there"
        )?;
        writeln!(
            f,
            "  fairbanks scratch promote NODE... -C {dir} --into CHECKOUT --file FILE"
        )
    }
}

/// The name in the design of the codebase `name`: a folder and an import's alias take no other character.
pub(crate) fn alias_of(name: &str) -> Name {
    let word = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let mut alias: String = name.chars().map(word).collect();
    // `meta` is the tables' folder, and `std` and `extra` are the language's.
    if matches!(alias.as_str(), "meta" | "std" | "extra") {
        alias.push('_');
    }
    alias
        .parse::<Name>()
        .or_else(|_| format!("code_{alias}").parse())
        .unwrap_or(fair_base::fixed!(Name, "code"))
}

/// `text` as a `.fair` text literal.
fn literal(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let line = line.replace('\\', "\\\\").replace('"', "\\\"");
    // A brace opens a hole in a text, and a doubled one is the brace.
    format!("\"{}\"", line.replace('{', "{{").replace('}', "}}"))
}

/// Writes each file of `files` under the folder `dir`.
fn write_under(dir: &Path, files: &[(String, String)]) -> Result<(), ProjectError> {
    let mut writes = FileWrites::new();
    for (path, text) in files {
        let path: RepoPath = (path.parse()).map_err(|_| crate::error::io(dir, &invalid()))?;
        writes
            .write(path, &PlainText(text.clone()))
            .map_err(ProjectError::from)?;
    }
    let tree = WorkingTree::at(dir.to_path_buf());
    tree.write_files(&writes).map_err(ProjectError::from)?;
    Ok(())
}

/// A path that is no path of a repository.
fn invalid() -> std::io::Error {
    std::io::ErrorKind::InvalidFilename.into()
}

/// Each folder of the design folder `design` that holds a design file, by its name in a `use` line, the top left out.
fn folders_of(design: &Path) -> Result<Vec<String>, ProjectError> {
    let meta = design.join("meta");
    let mut folders = BTreeSet::new();
    for file in Disk::files_under(design, |path| path == meta)? {
        if file.extension().is_none_or(|ending| ending != "fair") {
            continue;
        }
        let within = file.strip_prefix(design).unwrap_or(&file);
        let Some(folder) = within.parent() else {
            continue;
        };
        let steps: Vec<_> = (folder.iter())
            .map(|step| Path::new(step).display().to_string())
            .collect();
        if !steps.is_empty() {
            folders.insert(steps.join("."));
        }
    }
    Ok(folders.into_iter().collect())
}

/// A scratch space as `scratch list` shows it.
#[derive(Clone, Debug, Serialize)]
pub struct ListedScratch {
    /// Its folder's name.
    pub name: String,
    /// Its folder.
    pub folder: PathBuf,
    /// Its question.
    pub about: Option<String>,
    /// Each codebase it holds.
    pub codebases: Vec<HeldCodebase>,
    /// How many nodes it states, where its design reads.
    pub nodes: Option<usize>,
    /// Where a host of it stands.
    pub host: HostStands,
    /// Why it does not read whole.
    pub unread: Option<String>,
}

/// A codebase a scratch space holds.
#[derive(Clone, Debug, Serialize)]
pub struct HeldCodebase {
    /// Its name.
    pub name: String,
    /// The commit its submodule is at, where it is checked out.
    pub commit: Option<String>,
    /// The landed commit, as far as this machine knows.
    pub landed: Option<String>,
    /// How many commits the landed one holds that the submodule's does not.
    pub behind: Option<usize>,
}

/// Where a host of a checkout stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HostStands {
    /// None runs.
    None,
    /// One runs.
    Running,
    /// One replaces its process.
    Restarting,
}

impl HostStands {
    fn of(checkout: &Path) -> HostStands {
        // A restarting host holds no claim while its process is replaced, so its record is asked first.
        if Claimed::of(checkout).is_some_and(|claimed| claimed.restarts()) {
            HostStands::Restarting
        } else if Claimed::held(checkout) {
            HostStands::Running
        } else {
            HostStands::None
        }
    }
}

impl fmt::Display for ListedScratch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}  {}", self.name, self.folder.display())?;
        if let Some(about) = &self.about {
            write!(f, "\n  {about}")?;
        }
        for HeldCodebase {
            name,
            commit,
            landed,
            behind,
        } in &self.codebases
        {
            match commit {
                Some(commit) => write!(f, "\n  {CODE}/{name} holds {commit}")?,
                None => write!(f, "\n  {CODE}/{name} is not checked out")?,
            }
            match behind {
                Some(0) if commit == landed => write!(f, ", the landed commit")?,
                Some(0) => write!(f, ", ahead of what landed")?,
                Some(1) => write!(f, ", 1 commit behind what landed")?,
                Some(behind) => write!(f, ", {behind} commits behind what landed")?,
                None => {}
            }
        }
        match self.nodes {
            Some(1) => write!(f, "\n  1 node")?,
            Some(nodes) => write!(f, "\n  {nodes} nodes")?,
            None => {}
        }
        let host = match self.host {
            HostStands::None => "no host runs",
            HostStands::Running => "a host runs",
            HostStands::Restarting => "a host is restarting",
        };
        write!(f, "\n  {host}")?;
        if let Some(why) = &self.unread {
            write!(f, "\n  does not read: {why}")?;
        }
        Ok(())
    }
}

/// How many nodes `design` states at the top of its files, its sections and `via` lines left out.
fn stated_nodes(design: &Design) -> usize {
    let top = |key| {
        design
            .node(key)
            .is_some_and(|node| node.kind.name() == "section")
    };
    (design.parts().iter())
        .filter_map(|part| part.as_node())
        .filter(|node| !matches!(node.kind.name(), "section" | "via"))
        .filter(|node| node.parent.is_none_or(top))
        .count()
}

impl Opening {
    /// Each folder of `root` as a scratch space, by name; none where `root` is not there. A folder that does not read is listed with the reason.
    ///
    /// # Errors
    /// When `root` does not list.
    pub fn scratch_spaces(&self, root: &Path) -> Result<Vec<ListedScratch>, ProjectError> {
        let mut spaces = Vec::new();
        for entry in Disk::list(root)?.unwrap_or_default() {
            let folder = entry.path().to_path_buf();
            if !Disk::is_folder(&folder) {
                continue;
            }
            let mut space = ListedScratch {
                name: Path::new(entry.name()).display().to_string(),
                host: HostStands::of(&folder),
                folder,
                about: None,
                codebases: Vec::new(),
                nodes: None,
                unread: None,
            };
            if let Err(why) = self.read_space(&mut space) {
                space.unread = Some(why.to_string());
            }
            spaces.push(space);
        }
        spaces.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(spaces)
    }

    /// Reads into `space` what its folder holds.
    fn read_space(&self, space: &mut ListedScratch) -> Result<(), ProjectError> {
        let design = Folder::read(&space.folder.join("design"), self)?;
        let at = design.at()?;
        let design_of = at.design();
        space.about = (design_of.deliverables().iter())
            .filter(|one| one.kind.to_string() == "design")
            .map(|one| one.text_of(&fair_base::fixed!(Name, "about")).to_owned())
            .find(|about| !about.is_empty());
        // A node somebody just wrote has no row yet, and counts too.
        let keyed = design_of.keyed_whole(None).ok().flatten();
        space.nodes = Some(stated_nodes(keyed.as_ref().unwrap_or(design_of)));
        let left_out = design.left_out()?;
        if let Some(file) = left_out.first() {
            space.unread = Some(format!("{} does not parse", file.display()));
        }
        for module in fair_git::modules(&space.folder).git()? {
            let Some(name) = module.path.as_str().strip_prefix("code/") else {
                continue;
            };
            space
                .codebases
                .push(self.held_codebase(&space.folder.join(module.path.as_str()), name)?);
        }
        Ok(())
    }

    /// The codebase `name` as its submodule at `dir` holds it.
    fn held_codebase(&self, dir: &Path, name: &str) -> Result<HeldCodebase, ProjectError> {
        let mut held = HeldCodebase {
            name: name.to_owned(),
            commit: None,
            landed: None,
            behind: None,
        };
        // An empty folder lies in the space's own checkout.
        if !Disk::exists(&dir.join(".git")) {
            return Ok(held);
        }
        let git = Git::open(dir, self.caller().clone()).git()?;
        held.commit = git.head().git()?.commit.map(|commit| commit.to_string());
        // The repository it borrows from knows what landed since; its own refs are as they were cloned, which only a space that borrows from none can go by.
        let landed = match git.borrows_from() {
            None => git.landed().git()?,
            Some(store) => (store.ends_with(".git"))
                .then(|| store.parent())
                .flatten()
                .and_then(|checkout| Git::open(checkout, self.caller().clone()).ok())
                .filter(|source| source.common_dir() == store)
                .map(|source| source.landed())
                .transpose()
                .git()?
                .flatten(),
        };
        if let Some(landed) = landed {
            held.landed = Some(landed.commit.to_string());
            held.behind = git.past_head(&landed.commit).git()?;
        }
        Ok(held)
    }

    /// Makes the scratch space `asked` names: its repository on the branch `scratch`, each codebase as a submodule at its landed commit, its design, and one commit of them all.
    ///
    /// # Errors
    /// When git or a file write fails, or a checkout is no git checkout.
    pub fn new_scratch(
        &self,
        asked: NewScratch<'_>,
    ) -> Result<Result<MadeScratch, ScratchRefused>, ProjectError> {
        let NewScratch {
            into,
            name,
            checkouts,
            about,
        } = asked;
        if name.starts_with('.') || Path::new(name).file_name() != Some(name.as_ref()) {
            return Ok(Err(ScratchRefused::NoName(name.to_owned())));
        }
        let dir = Places::working()?.join(into).join(name);
        if Disk::facts(&dir)?.is_some() {
            return Ok(Err(ScratchRefused::Taken(dir)));
        }
        let codebases = match self.codebases(checkouts)? {
            Ok(codebases) => codebases,
            Err(why) => return Ok(Err(why)),
        };
        Disk::make_dir(&dir)?;
        let dir = Disk::resolved(&dir)?.map_or(dir, |there| there.to_path_buf());
        let made = self.make_space(&dir, name, about.unwrap_or(NO_QUESTION), codebases);
        // A space made in part would refuse the next try, and holds nothing of anyone's.
        if !matches!(made, Ok(Ok(_))) {
            let removed = Disk::remove_dir(&dir);
            if made.is_ok() {
                removed?;
            }
        }
        made
    }

    /// Makes the space `name` in its new folder `dir`.
    fn make_space(
        &self,
        dir: &Path,
        name: &str,
        about: &str,
        mut codebases: Vec<Codebase>,
    ) -> Result<Result<MadeScratch, ScratchRefused>, ProjectError> {
        let branch = fair_base::fixed!(fair_base::BranchName, BRANCH);
        fair_git::start_repository(dir, &branch, self.caller()).git()?;
        write_under(dir, &[(".gitignore".to_owned(), IGNORED.to_owned())])?;
        for code in &codebases {
            let at = format!("{CODE}/{}", code.name);
            let at: RepoPath = at.parse().map_err(|_| crate::error::io(dir, &invalid()))?;
            fair_git::add_submodule(dir, &at, &code.landed, self.caller()).git()?;
        }
        if let Err(why) = self.write_design(dir, about, &mut codebases)? {
            return Ok(Err(why));
        }
        fair_git::commit_everything(
            dir,
            &format!("Start the scratch space {name}"),
            self.caller(),
        )
        .git()?;
        Ok(Ok(MadeScratch {
            dir: dir.to_path_buf(),
            codebases,
        }))
    }

    /// The codebase each of `checkouts` is of, or with none that of the checkout around the working folder, where there is one.
    fn codebases(
        &self,
        checkouts: &[PathBuf],
    ) -> Result<Result<Vec<Codebase>, ScratchRefused>, ProjectError> {
        let around = match checkouts {
            [] => fair_checkout::Checkout::found(&Places::working()?)
                .map_err(|why| ProjectError::from_git(why.into()))?
                .map(|found| found.root().to_path_buf()),
            _ => None,
        };
        let mut codebases: Vec<Codebase> = Vec::new();
        for checkout in checkouts.iter().chain(&around) {
            let git = Git::open(checkout, self.caller().clone()).git()?;
            let Some(landed) = git.landed().git()? else {
                return Ok(Err(ScratchRefused::Unborn(checkout.clone())));
            };
            let name = landed.name().to_owned();
            let alias = alias_of(&name);
            if codebases.iter().any(|held| held.alias == alias) {
                return Ok(Err(ScratchRefused::TwoNamed(name)));
            }
            codebases.push(Codebase {
                name,
                landed,
                alias,
                design: None,
            });
        }
        Ok(Ok(codebases))
    }

    /// Writes the design of the new space in `dir`, formats it, and says of each codebase whether its design is imported.
    fn write_design(
        &self,
        dir: &Path,
        about: &str,
        codebases: &mut [Codebase],
    ) -> Result<Result<(), ScratchRefused>, ProjectError> {
        let design = dir.join("design");
        let version = LanguageVersion::CURRENT;
        let mut files = vec![(
            "design/project.fair".to_owned(),
            format!(
                "# fair {version}\nvia deliver.design {{ path = \"..\", about = {} }}\n",
                literal(about)
            ),
        )];
        for Codebase { name, alias, .. } in codebases.iter() {
            let path = literal(&format!("../{CODE}/{name}"));
            files.push((
                format!("design/{alias}/{alias}.fair"),
                format!("# fair\nvia deliver.code {{ path = {path}, ties_only = true }}\n"),
            ));
        }
        write_under(dir, &files)?;
        let mut imports = BTreeMap::new();
        let mut settings = String::new();
        for code in codebases {
            let theirs = dir.join(CODE).join(&code.name).join("design");
            let project = match read_plain(&theirs.join("project.fair")) {
                Ok(Some(project)) => project,
                Ok(None) => continue,
                Err(why) => {
                    code.design = Some(Err(why.to_string()));
                    continue;
                }
            };
            code.design = Some(match project_version(&project) {
                Err(found) => Err(format!("its first line reads {found}")),
                Ok(version) => {
                    let mut with: BTreeMap<Name, ProjectImport> = imports.clone();
                    with.insert(
                        code.alias.clone(),
                        ProjectImport {
                            path: theirs.clone(),
                            version,
                        },
                    );
                    match self.reads(&design, &with) {
                        Ok(()) => {
                            imports = with;
                            let quoted = |text: String| toml::Value::String(text).to_string();
                            settings.extend([
                                format!("[imports.{}]\n", code.alias),
                                format!("path = {}\n", quoted(theirs.display().to_string())),
                                format!("version = {}\n", quoted(version.to_string())),
                            ]);
                            Ok(folders_of(&theirs)?)
                        }
                        Err(why) => Err(why),
                    }
                }
            });
        }
        if !settings.is_empty() {
            write_under(dir, &[("design/meta/settings.toml".to_owned(), settings)])?;
        }
        let folder = Folder::read(&design, self)?;
        match folder.fmt()? {
            Ok(writes) => {
                folder.write(&writes)?;
                Ok(Ok(()))
            }
            Err(refused) => Ok(Err(ScratchRefused::Unformatted(
                ToolSaid::from(refused).to_string(),
            ))),
        }
    }

    /// Whether this build reads the projects `imports` names for the design at `design`, or why not, in its words.
    fn reads(&self, design: &Path, imports: &BTreeMap<Name, ProjectImport>) -> Result<(), String> {
        let read = Imports::read(design, imports, self.std()).map_err(|why| why.to_string())?;
        (self.std().with_imports(read.files()))
            .map(|_| ())
            .map_err(|why| why.to_string())
    }
}
