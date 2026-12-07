mod order;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde_json::Value;

const SOURCE: &str = "herdr-spaces";

fn herdr() -> Command {
    Command::new(std::env::var("HERDR_BIN_PATH").unwrap_or_else(|_| "herdr".into()))
}

fn run(cmd: &mut Command) -> Result<Vec<u8>> {
    let out = cmd.output().context("running herdr")?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out.stdout)
}

fn snapshot() -> Result<Value> {
    let out = run(herdr().args(["api", "snapshot"]))?;
    let v: Value = serde_json::from_slice(&out).context("parsing the snapshot")?;
    Ok(v["result"]["snapshot"].clone())
}

fn state_dir() -> PathBuf {
    std::env::var_os("HERDR_PLUGIN_STATE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            std::env::var_os("XDG_STATE_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".local/state"))
                .join(SOURCE)
        })
}

fn load_pins() -> BTreeSet<String> {
    std::fs::read(state_dir().join("pins.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_pins(pins: &BTreeSet<String>) -> Result<()> {
    let dir = state_dir();
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!("pins.json.{}", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec(pins)?)?;
    std::fs::rename(tmp, dir.join("pins.json"))?;
    Ok(())
}

/// Milliseconds since the epoch, so Herdr drops a report that a later run
/// has already overtaken.
fn seq() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Writes every space's agent rows as workspace metadata.
fn sync() -> Result<()> {
    let seq = seq().to_string();
    let session = order::parse(&snapshot()?);
    let mut pins = load_pins();
    let live: BTreeSet<&str> = session.agents.iter().map(|a| a.pane.as_str()).collect();
    if pins.iter().any(|p| !live.contains(p.as_str())) {
        pins.retain(|p| live.contains(p.as_str()));
        save_pins(&pins)?;
    }
    let mut failed = Vec::new();
    for (workspace, list) in order::order(&session, &pins) {
        let mut cmd = herdr();
        cmd.args([
            "workspace",
            "report-metadata",
            workspace,
            "--source",
            SOURCE,
        ]);
        cmd.args(["--seq", &seq]);
        for (name, value) in order::tokens(&list) {
            match value {
                Some(v) => cmd.arg("--token").arg(format!("{name}={v}")),
                None => cmd.args(["--clear-token", &name]),
            };
        }
        if let Err(e) = run(&mut cmd) {
            failed.push(format!("{workspace}: {e}"));
        }
    }
    if !failed.is_empty() {
        bail!("{}", failed.join("\n"));
    }
    Ok(())
}

/// Pins the focused agent to the top of its space, or unpins it.
fn pin() -> Result<()> {
    let session = order::parse(&snapshot()?);
    let pane = std::env::var("HERDR_PANE_ID")
        .ok()
        .filter(|p| !p.is_empty())
        .or(session.focused_pane.clone())
        .context("no focused pane")?;
    let Some(agent) = session.agents.iter().find(|a| a.pane == pane) else {
        notify("No agent here", "Pin works on panes that run an agent.");
        return Ok(());
    };
    let mut pins = load_pins();
    let title = if pins.remove(&pane) {
        "Unpinned"
    } else {
        pins.insert(pane);
        "Pinned to the top"
    };
    save_pins(&pins)?;
    notify(title, &agent.name);
    sync()
}

fn notify(title: &str, body: &str) {
    let _ = herdr()
        .args(["notification", "show", title, "--body", &format!(" {body}")])
        .output();
}

fn main() -> Result<()> {
    match std::env::args().nth(1).as_deref() {
        None | Some("sync") => sync(),
        Some("pin") => pin(),
        Some("print") => {
            let session = order::parse(&snapshot()?);
            for (workspace, list) in order::order(&session, &load_pins()) {
                println!("{workspace}");
                for a in list {
                    println!("  {}", order::row(a));
                }
            }
            Ok(())
        }
        Some(other) => bail!("unknown command {other}: use sync, pin or print"),
    }
}
