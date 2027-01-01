//! A scratch space: a design project in a folder and git repository of its
//! own, none of whose deliverables ships, which holds each codebase it
//! reasons over as a submodule at `code/NAME`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use fair_base::{FileWrites, FilesWrite as _, Name, RepoPath};
use fair_form::{Fault, Format, Print, Printer, Raw};
use fair_git::{Git, Landed};
use fair_lang::LanguageVersion;
use fair_os::{Disk, Places, WorkingTree};

use crate::error::GitResult as _;
use crate::imports::{Imports, project_version};
use crate::{Folder, Opening, ProjectError, ProjectImport};

/// The branch a scratch space is on, since a host commits on no default branch.
const BRANCH: &str = "scratch";

/// The folder of a scratch space that holds its codebases.
const CODE: &str = "code";

/// What a new scratch space ignores: what a host keeps in its checkout.
const IGNORED: &str = "/.fairbanks\n";

/// What a new scratch space says of itself where nobody said.
const NO_QUESTION: &str = "The question of this scratch space is still to be written.";

/// A text this crate writes to a file, or reads whole from one.
struct Text(String);

impl Print for Text {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        out.text(&self.0);
        Ok(())
    }
}

impl Format for Text {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Text, Fault> {
        Ok(Text(raw.text()?.to_owned()))
    }
}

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
fn alias_of(name: &str) -> Name {
    let word = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let mut alias: String = name.chars().map(word).collect();
    // `meta` is the tables' folder, and `std` and `extra` are the language's.
    if matches!(alias.as_str(), "meta" | "std" | "extra") {
        alias.push('_');
    }
    alias
        .parse::<Name>()
        .or_else(|_| format!("code_{alias}").parse())
        .unwrap_or_else(|_| fair_base::fixed!(Name, "code"))
}

/// `text` as a `.fair` text literal.
fn literal(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("\"{}\"", line.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Writes each file of `files` under the folder `dir`.
fn write_under(dir: &Path, files: &[(String, String)]) -> Result<(), ProjectError> {
    let mut writes = FileWrites::new();
    for (path, text) in files {
        let path: RepoPath = (path.parse()).map_err(|_| crate::error::io(dir, &invalid()))?;
        writes
            .write(path, &Text(text.clone()))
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

/// The text of the file at `path`, where it is there.
fn text_of(path: &Path) -> Result<Option<String>, ProjectError> {
    let read = Disk::read::<Text>(path).map_err(|err| crate::error::io(path, &err))?;
    Ok((read.present().ok().flatten()).map(|Text(text)| text))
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
        let steps: Vec<_> = folder.iter().map(|step| step.to_string_lossy()).collect();
        if !steps.is_empty() {
            folders.insert(steps.join("."));
        }
    }
    Ok(folders.into_iter().collect())
}

impl Opening {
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
        let mut codebases = match self.codebases(checkouts)? {
            Ok(codebases) => codebases,
            Err(why) => return Ok(Err(why)),
        };
        Disk::make_dir(&dir)?;
        let dir = Disk::resolved(&dir)?.map_or(dir, |there| there.to_path_buf());
        let branch = fair_base::fixed!(fair_base::BranchName, BRANCH);
        fair_git::start_repository(&dir, &branch, self.caller()).git()?;
        write_under(&dir, &[(".gitignore".to_owned(), IGNORED.to_owned())])?;
        for code in &codebases {
            let at = format!("{CODE}/{}", code.name);
            let at: RepoPath = at.parse().map_err(|_| crate::error::io(&dir, &invalid()))?;
            fair_git::add_submodule(&dir, &at, &code.landed, self.caller()).git()?;
        }
        self.write_design(&dir, about.unwrap_or(NO_QUESTION), &mut codebases)?;
        fair_git::commit_everything(
            &dir,
            &format!("Start the scratch space {name}"),
            self.caller(),
        )
        .git()?;
        Ok(Ok(MadeScratch { dir, codebases }))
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
    ) -> Result<(), ProjectError> {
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
            let Some(project) = text_of(&theirs.join("project.fair"))? else {
                continue;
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
                            settings.push_str(&format!(
                                "[imports.{}]\npath = {}\nversion = {}\n",
                                code.alias,
                                quoted(theirs.display().to_string()),
                                quoted(version.to_string())
                            ));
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
        if let Ok(writes) = folder.fmt()? {
            folder.write(&writes)?;
        }
        Ok(())
    }

    /// Whether this build reads the projects `imports` names for the design at `design`, or why not, in its words.
    fn reads(&self, design: &Path, imports: &BTreeMap<Name, ProjectImport>) -> Result<(), String> {
        let read = Imports::read(design, imports, self.std()).map_err(|why| why.to_string())?;
        (self.std().with_imports(read.files()))
            .map(|_| ())
            .map_err(|why| why.to_string())
    }
}
