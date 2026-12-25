//! The `design fmt` command over design files on disk.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{By, Disk, Exit, Processes, Run, Runner as _, Scratch, WholeFile as _};

const LOOSE: &str = "# fair\nenum a = x|y\nfn f(v: a) → int = 1\n";

/// The longest a run of `design fmt` takes.
const BOUND: Duration = Duration::from_secs(60);

/// Whether `design fmt` of `dir` exited 0, with no file it writes past `limit` blocks when one is given; a crash fails the test, since a refused write exits 1.
fn fmt(dir: &Path, limit: Option<u32>) -> bool {
    let bin = env!("CARGO_BIN_EXE_fairbanks");
    // A file size limit binds root too, and an ignored SIGXFSZ turns its signal into a failed write.
    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg(r#"trap '' XFSZ; ulimit -f "$1"; exec "$2" design fmt "$3""#)
        .arg("sh")
        .arg(limit.map_or_else(|| "unlimited".to_owned(), |blocks| blocks.to_string()))
        .arg(bin)
        .arg(dir);
    let ran = Processes.wait(Run::new(command, BOUND)).unwrap();
    let by = ran.by();
    let passed = *by == By::Exit(Exit::Code(0));
    assert!(
        passed || *by == By::Exit(Exit::Code(1)),
        "{by:?}: {}",
        ran.printed().err()
    );
    passed
}

/// The text of the file at `path`.
fn read(path: &Path) -> String {
    Disk::read::<Whole>(path)
        .unwrap()
        .present()
        .unwrap()
        .unwrap()
        .0
}

#[test]
fn a_file_that_cannot_be_written_leaves_every_file_as_it_was() {
    // The build's own temporary directory, so a run that fails or is killed leaves nothing in the system's.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("fairbanks-fmt-{}", std::process::id()));
    let _ = fair_os::Disk::remove_dir(&dir);
    fair_os::Disk::make_dir(&dir.join("sub")).unwrap();
    (dir.join("a.fair").write_whole(&Whole(LOOSE.to_owned()))).unwrap();
    // Enough nodes that b and the ids table each write past 4 KiB, while a writes under 512 bytes.
    let mut b = String::from("# fair\n");
    for n in 0..120 {
        writeln!(b, "fn g{n}(v: a)→int  =  2").unwrap();
    }
    dir.join("sub/b.fair").write_whole(&Whole(b)).unwrap();

    // One block, 512 or 1024 bytes as the shell counts them, lets a's part write and fails the ones after it.
    assert!(!fmt(&dir, Some(1)));
    assert_eq!(read(&dir.join("a.fair")), LOOSE);
    assert_eq!(names(&dir), ["a.fair", "sub"]);
    assert_eq!(names(&dir.join("sub")), ["b.fair"]);

    assert!(fmt(&dir, None));
    assert_ne!(read(&dir.join("a.fair")), LOOSE);
    assert_eq!(names(&dir.join("sub")), ["b.fair"]);
    let _ = fair_os::Disk::remove_dir(&dir);
}

/// The names in the folder `dir`, sorted.
fn names(dir: &Path) -> Vec<std::ffi::OsString> {
    let mut names: Vec<_> = Disk::list(dir)
        .unwrap()
        .unwrap()
        .iter()
        .map(|e| e.name().to_os_string())
        .collect();
    names.sort();
    names
}

#[test]
fn a_check_names_the_rows_in_doubt_beside_the_files_it_would_change() {
    let scratch = Scratch::new().unwrap();
    let dir = scratch.path().join("design");
    Disk::make_dir(&dir.join("meta")).unwrap();
    let of = |name: &str, text: &str| dir.join(name).write_whole(&Whole(text.to_owned())).unwrap();
    of("project.fair", "# fair 1.0\n");
    of(
        "pair.fair",
        "# fair\nconst one: int = 1\nconst two: int = 1\n",
    );
    assert!(fmt(&dir, None));
    let ids = read(&dir.join("meta/ids.tsv"));
    let row = (ids.lines().find(|line| line.contains("\tone"))).unwrap();
    let key = row.split('\t').next().unwrap();
    // A file that names the row of `one`, so the row stays, and `uno` could take it or the row of `two`.
    of(
        "meta/confirmed.tsv",
        &format!("# fair-confirmed 1\n{key}\t74b8c0f1\n"),
    );
    of("pair.fair", "# fair\nconst uno: int = 1\n");
    of("loose.fair", LOOSE);

    let mut check = Command::new(env!("CARGO_BIN_EXE_fairbanks"));
    check.args(["design", "fmt", "--check"]).arg(&dir);
    let ran = Processes.wait(Run::new(check, BOUND)).unwrap();
    assert_eq!(*ran.by(), By::Exit(Exit::Code(1)));
    assert!(ran.printed().out().to_string().contains("loose.fair"));
    let err = ran.printed().err().to_string();
    assert!(err.contains("names.row_ambiguous"), "{err}");
}
