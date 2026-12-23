use std::io::{self, Write as _};
use std::path::Path;

use fair_base::Digest;
use fair_facts::LiftCompile;
use fair_form::{Fault, Format, Print, Printer, Raw};
use fair_os::{Disk, Program};
use serde::{Deserialize, Serialize};

/// What the driver writes beside one compile's metadata: the digest of the driver's own build, and what the lift reads of the compile. Only this driver writes and reads it.
#[derive(Serialize, Deserialize)]
pub(crate) struct Compiled {
    driver: Digest,
    lift: LiftCompile,
}

impl Compiled {
    /// `lift`, written by the driver build `driver`.
    pub(crate) fn new(driver: Digest, lift: LiftCompile) -> Compiled {
        Compiled { driver, lift }
    }

    /// The file it is written to beside the compile's metadata `metadata`.
    pub(crate) fn beside(metadata: &Path) -> std::path::PathBuf {
        metadata.with_extension("lift")
    }

    /// What the lift reads of the compile, when the driver build `driver` wrote it; none for another build's.
    pub(crate) fn of(self, driver: Digest) -> Option<LiftCompile> {
        (self.driver == driver).then_some(self.lift)
    }
}

/// The file's postcard bytes.
impl Format for Compiled {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Compiled, Fault> {
        postcard::from_bytes(raw.bytes()).map_err(Fault::misspelled)
    }
}

impl Print for Compiled {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        let bytes = postcard::to_allocvec(self).map_err(io::Error::other)?;
        out.write_all(&bytes)
    }
}

/// The digest of this driver's own build, read from its binary; none when the binary does not read.
pub(crate) fn own_build() -> Option<Digest> {
    let this = Program::this().ok()?;
    Disk::read::<Digest>(this.path())
        .ok()?
        .present()
        .ok()
        .flatten()
}
