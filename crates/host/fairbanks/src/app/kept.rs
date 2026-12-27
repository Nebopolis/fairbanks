//! Where this binary keeps the checks of the designs it reads: the user's
//! cache folder, which costs time and nothing else to lose.

use std::sync::Arc;

use fair_kept::KeptChecks;
use fair_lang::{Design, KeepsChecks, Shown};
use fair_os::Places;

/// The fewest files of a design whose checks are kept. A smaller one is checked about as soon as a kept check is read, and would push the check of a large one out.
const FEWEST_FILES: usize = 20;

/// The kept checks of designs large enough to be worth it.
struct LargeDesigns(KeptChecks);

/// The commit of fair-lang this program is built with. A build that takes fair-lang from a folder has none.
const FAIR_LANG: Option<&str> = option_env!("FAIR_LANG_COMMIT");

/// Where the checks are kept, for each program built with the same fair-lang, or for this program alone where its fair-lang has no commit; none where the system names no cache folder or this program's own file does not read.
pub(crate) fn checks() -> Option<Arc<dyn KeepsChecks>> {
    let dir = Places::cache_dir()?.join("fairbanks/checks");
    let kept = match FAIR_LANG {
        Some(commit) => KeptChecks::of_source(dir, commit),
        None => KeptChecks::in_dir(dir).ok().flatten()?,
    };
    Some(Arc::new(LargeDesigns(kept)))
}

fn is_large(design: &Design) -> bool {
    design.files().paths().nth(FEWEST_FILES - 1).is_some()
}

impl KeepsChecks for LargeDesigns {
    fn nearest(&self, design: &Design) -> Option<Shown> {
        (is_large(design).then(|| KeepsChecks::nearest(&self.0, design))).flatten()
    }

    fn keep(&self, design: &Design, shown: &Shown) {
        if is_large(design) {
            KeepsChecks::keep(&self.0, design, shown);
        }
    }
}
