//! `hbuild` CLI entry point (owned by the integrator).

use std::path::PathBuf;
use std::process::ExitCode;

use hbuild_cli::{cmd_push, cmd_status, cmd_watch};

const USAGE: &str = "\
hbuild - hot build: rebuild a worker, put it in the app inbox, let the app swap it

Usage:
  hbuild watch    [--app DIR] [--once] [--repo] [--poll-ms N] [--sync-poll-ms N] [--release]
  hbuild status   [--app DIR] [--json]
  hbuild rollback [--app DIR]
  hbuild push     --to <inbox-dir> [--app DIR] [--artifact PATH] [--release]
  hbuild --help

Exit codes: 0 ok, 1 error, 2 usage.
";

#[derive(Default, Debug)]
struct Flags {
    app: Option<PathBuf>,
    to: Option<PathBuf>,
    artifact: Option<PathBuf>,
    once: bool,
    repo: bool,
    release: bool,
    json: bool,
    poll_ms: Option<u64>,
    sync_poll_ms: Option<u64>,
    help: bool,
}

fn take(args: &[String], i: &mut usize, name: &str) -> Result<String, String> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or_else(|| format!("{name} needs a value"))
}

fn parse(args: &[String]) -> Result<Flags, String> {
    let mut f = Flags::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--app" => f.app = Some(PathBuf::from(take(args, &mut i, "--app")?)),
            "--to" => f.to = Some(PathBuf::from(take(args, &mut i, "--to")?)),
            "--artifact" => f.artifact = Some(PathBuf::from(take(args, &mut i, "--artifact")?)),
            "--poll-ms" => {
                f.poll_ms = Some(
                    take(args, &mut i, "--poll-ms")?
                        .parse()
                        .map_err(|_| "--poll-ms must be a number".to_string())?,
                )
            }
            "--sync-poll-ms" => {
                f.sync_poll_ms = Some(
                    take(args, &mut i, "--sync-poll-ms")?
                        .parse()
                        .map_err(|_| "--sync-poll-ms must be a number".to_string())?,
                )
            }
            "--once" => f.once = true,
            "--repo" => f.repo = true,
            "--release" => f.release = true,
            "--json" => f.json = true,
            "-h" | "--help" => f.help = true,
            other => return Err(format!("unknown option {other}")),
        }
        i += 1;
    }
    Ok(f)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        print!("{USAGE}");
        return ExitCode::from(2);
    };
    if cmd == "-h" || cmd == "--help" {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let flags = match parse(&args[1..]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("hbuild: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    if flags.help {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let app = flags.app.as_deref().and_then(|p| p.to_str());
    let result = match cmd.as_str() {
        "watch" => cmd_watch::run(
            app,
            flags.once,
            flags.repo,
            flags.poll_ms.unwrap_or(250),
            flags.sync_poll_ms.unwrap_or(3000),
            flags.release,
        ),
        "status" => cmd_status::status(app, flags.json).map(|text| println!("{text}")),
        "rollback" => cmd_status::rollback(app),
        "push" => match flags.to.as_deref() {
            Some(to) => cmd_push::run(to, app, flags.artifact.as_deref(), flags.release),
            None => Err("push needs --to <inbox-dir>".to_string()),
        },
        other => Err(format!("unknown command {other}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hbuild: {e}");
            ExitCode::from(1)
        }
    }
}
