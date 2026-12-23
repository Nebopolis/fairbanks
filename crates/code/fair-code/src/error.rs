//! What code reading returns when a text or bytes do not read in the format
//! a call reads them in: a manifest, or a SCIP index. A file that does not
//! read is foundation's [`fair_base::Unreadable`], which the calls that read
//! files return.

use std::mem::discriminant;
use std::sync::Arc;

/// Every error fair-code returns of its own: text or bytes that do not read
/// in the format of the call, each call failing in its one case. Two errors
/// are alike when they are of one case: a library's message is no part of
/// the comparison.
#[derive(Debug, Clone)]
pub struct CodeError(pub(crate) CodeFault);

/// Each case of [`CodeError`].
#[derive(Debug, Clone)]
pub(crate) enum CodeFault {
    /// The bytes do not read as a SCIP index, with the decoder's error as
    /// the source. Produced by [`crate::Scip`]'s `Format` implementation.
    Scip(LibraryError),
    /// A manifest's text does not read as one, with the schema's error as
    /// the source. Produced by [`crate::Manifest`], [`crate::ManifestText`],
    /// and `From<fair_form::Fault>`.
    Manifest(LibraryError),
}

/// The error of a library code reading reads through, which a
/// [`CodeError`] gives as its source.
#[derive(Debug, Clone)]
pub(crate) struct LibraryError(Arc<dyn std::error::Error + Send + Sync>);

impl CodeError {
    pub(crate) fn scip(why: impl std::error::Error + Send + Sync + 'static) -> CodeError {
        CodeError(CodeFault::Scip(LibraryError(Arc::new(why))))
    }

    pub(crate) fn manifest(why: impl std::error::Error + Send + Sync + 'static) -> CodeError {
        CodeError(CodeFault::Manifest(LibraryError(Arc::new(why))))
    }
}

/// A manifest that is not text is no manifest.
impl From<fair_form::Fault> for CodeError {
    fn from(why: fair_form::Fault) -> CodeError {
        CodeError::manifest(why)
    }
}

impl PartialEq for CodeError {
    fn eq(&self, other: &CodeError) -> bool {
        discriminant(&self.0) == discriminant(&other.0)
    }
}

impl Eq for CodeError {}

// What a code reader's failure says: the format it does not read in, and the library's words.
fair_base::error!(CodeError(CodeFault): fair_base::Cited {
    CodeFault::Scip(why) => ["not a SCIP index: ", foreign(&*why.0)],
    CodeFault::Manifest(why) => ["not a manifest: ", foreign(&*why.0)],
});
