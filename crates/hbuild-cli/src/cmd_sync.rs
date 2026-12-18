//! `hbuild` git source lane: fetch, fast-forward pull, report whether worker files changed.
//! Contract: SPEC 6.6, 7 (L1).

use crate::git;
use hbuild_core::manifest::load_app_config;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum SyncOutcome {
    UpToDate,
    Pulled {
        commit: String,
        worker_changed: bool,
    },
    Error(String),
}

/// One sync pass for the app repo at `app_dir`:
/// `git fetch --quiet`; if HEAD is behind `@{u}` -> `git merge --ff-only @{u}`;
/// `worker_changed` = `git diff --name-only <old>..<new>` touched a watch path or
/// the worker manifest. Never resolves conflicts.
pub fn sync_once(app_dir: &Path) -> SyncOutcome {
    match sync_inner(app_dir) {
        Ok(outcome) => outcome,
        Err(error) => SyncOutcome::Error(error),
    }
}

fn sync_inner(app_dir: &Path) -> Result<SyncOutcome, String> {
    // Not a git repo with a commit, or no upstream: nothing to sync.
    if !git::ok(app_dir, &["rev-parse", "--verify", "HEAD"])? {
        return Ok(SyncOutcome::UpToDate);
    }
    if !git::ok(
        app_dir,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    )? {
        return Ok(SyncOutcome::UpToDate);
    }

    git::run(app_dir, &["fetch", "--quiet"])?;

    let head = git::run(app_dir, &["rev-parse", "HEAD"])?
        .trim()
        .to_string();
    let upstream = git::run(app_dir, &["rev-parse", "@{u}"])?
        .trim()
        .to_string();
    if head == upstream {
        return Ok(SyncOutcome::UpToDate);
    }
    if !git::ok(app_dir, &["merge-base", "--is-ancestor", "HEAD", "@{u}"])? {
        if git::ok(app_dir, &["merge-base", "--is-ancestor", "@{u}", "HEAD"])? {
            // Local is ahead of upstream: nothing to pull.
            return Ok(SyncOutcome::UpToDate);
        }
        return Err(
            "local branch and upstream diverged; not pulling (hbuild never merges or resolves conflicts)"
                .to_string(),
        );
    }

    git::run(app_dir, &["merge", "--ff-only", "@{u}"])?;

    let commit = git::run(app_dir, &["rev-parse", "--short", "HEAD"])?
        .trim()
        .to_string();

    let cfg = load_app_config(app_dir)?;
    let mut paths: Vec<String> = Vec::new();
    for path in cfg
        .watch
        .iter()
        .chain(std::iter::once(&cfg.worker_manifest))
    {
        if let Ok(relative) = path.strip_prefix(app_dir) {
            let text = relative.to_string_lossy().replace('\\', "/");
            if !text.is_empty() && !paths.contains(&text) {
                paths.push(text);
            }
        }
    }
    let range = format!("{head}..{upstream}");
    let mut diff_args: Vec<&str> = vec!["diff", "--name-only", range.as_str(), "--"];
    for path in &paths {
        diff_args.push(path.as_str());
    }
    let changed = git::run(app_dir, &diff_args)?;
    let worker_changed = !changed.trim().is_empty();
    Ok(SyncOutcome::Pulled {
        commit,
        worker_changed,
    })
}
