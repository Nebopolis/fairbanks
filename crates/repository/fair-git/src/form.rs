//! The forms this crate reads git's answers into and prints what it writes
//! for git from: the bytes it makes, and a text git holds that this crate
//! shows or patches.

use std::io;

use fair_form::{Fault, Format, Print, Printer, Raw};

/// Bytes this crate makes for git, such as a line of a git directory's file, printed as they are.
pub(crate) struct Written<'b>(pub(crate) &'b [u8]);

impl Print for Written<'_> {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        io::Write::write_all(out, self.0)
    }
}

/// A text git holds that this crate shows or patches itself, such as a blamed line or a file a patch applies to.
pub(crate) struct GitText(pub(crate) String);

impl Format for GitText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<GitText, Fault> {
        Ok(GitText(raw.text()?.to_owned()))
    }
}
