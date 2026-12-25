//! The words the shared types are written in, which verification tables, writer claims, and
//! judge rulings read and write.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use fair_base::Unparsed;

use crate::{Direction, Failure, ItemPath, TestKind, TestTarget, Verdict};

impl fmt::Display for TestKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl FromStr for TestKind {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<TestKind, Unparsed> {
        todo!()
    }
}

/// `lib`, `test:<file>`, `bin:<name>` or `compile-fail`.
impl fmt::Display for TestTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl FromStr for TestTarget {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<TestTarget, Unparsed> {
        todo!()
    }
}

/// `<krate>::<path>`.
impl fmt::Display for ItemPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl FromStr for ItemPath {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<ItemPath, Unparsed> {
        todo!()
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl FromStr for Direction {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<Direction, Unparsed> {
        todo!()
    }
}

impl Verdict {
    /// Its call: `upheld`, `slip`, `contrived`, `typed:<type>` or `overturned`.
    #[must_use]
    pub fn call(&self) -> String {
        todo!()
    }

    /// Its rationale.
    #[must_use]
    pub fn rationale(&self) -> &str {
        todo!()
    }

    /// The verdict on a patch of `direction` whose call is `call`, with the rationale `why`.
    ///
    /// # Errors
    /// `call` is not `slip`, `contrived`, `typed:<type>` or `overturned` for a wrong patch, nor
    /// `upheld` or `overturned` for a permitted one.
    pub fn read(direction: Direction, call: &str, why: String) -> Result<Verdict, Unparsed> {
        todo!()
    }
}

impl Failure {
    /// Its call: `code` where the code is at fault, `test` where the test is.
    #[must_use]
    pub fn call(&self) -> &'static str {
        todo!()
    }

    /// Its rationale.
    #[must_use]
    pub fn rationale(&self) -> &str {
        todo!()
    }

    /// The ruling whose call is `call`, with the rationale `why`.
    ///
    /// # Errors
    /// `call` is neither `code` nor `test`.
    pub fn read(call: &str, why: String) -> Result<Failure, Unparsed> {
        todo!()
    }
}
