//! What jobs leave behind: the job's refs. finish removes its own job's. A
//! job whose checkout was removed or moved leaves them until the user removes
//! them here, since a job hash alone cannot prove that its job is gone.

use std::collections::BTreeSet;
use std::path::Path;

use fair_base::JobHash;
use fair_protocol::{CallRefused, OnDisk, Unfound};

use crate::{Error, Jobs, LeftJob};

impl Jobs {
    /// The jobs of the repository holding `dir` whose refs remain while no checkout has their hash.
    ///
    /// # Errors
    /// When git fails.
    pub fn orphans(&self, dir: &Path) -> Result<Vec<LeftJob>, Error> {
        let repo = crate::opening::open(dir, &self.opening()?)?;
        let checkouts = checkout_jobs(dir)?;
        Ok((repo.refs_by_job()?.into_iter())
            .filter(|(job, _)| !checkouts.contains(job))
            .map(|(job, refs)| LeftJob::new(job, refs.count(), refs.design()))
            .collect())
    }

    /// Removes what the orphaned job `job` left in the repository holding `dir`, and gives what was removed. The removal claims the main checkout, or, for a bare repository, which has none, the checkout that holds `dir`.
    ///
    /// # Errors
    /// When a checkout has the job, it left nothing, a host holds the checkout the removal claims, or a removal fails.
    pub fn remove(&self, dir: &Path, job: JobHash) -> Result<LeftJob, Error> {
        if checkout_jobs(dir)?.contains(&job) {
            return Err(Error::from(CallRefused::JobCheckedOut(job)));
        }
        let orphan = (self.orphans(dir)?.into_iter())
            .find(|orphan| orphan.job == job)
            .ok_or_else(|| Error::from(Unfound::Leftovers(job)))?;
        let here = crate::opening::open(dir, &self.opening()?)?;
        let claim = (here.claim_whole()?).ok_or_else(|| Error::from(CallRefused::MainHeld))?;
        let claimed = crate::opening::open(claim.root(), &self.opening()?)?;
        claimed.writer(&claim)?.delete_job_refs(job)?;
        Ok(orphan)
    }
}

/// The job hash of each checkout of the repository that holds `dir`.
fn checkout_jobs(dir: &Path) -> Result<BTreeSet<JobHash>, Error> {
    Ok(OnDisk.jobs(dir)?.iter().map(JobHash::of).collect())
}
