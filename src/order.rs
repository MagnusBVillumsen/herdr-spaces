//! Which agents each space lists, in which order and with which text. No
//! Herdr calls, so the rules can be tested on their own.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// Agent rows a space can show; more become one `+N more` row.
pub const SLOTS: usize = 8;
/// Herdr caps token values at 80 characters.
const MAX_TEXT: usize = 78;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Blocked,
    Done,
    Working,
    Idle,
    Unknown,
}

impl Status {
    fn parse(s: &str) -> Self {
        match s {
            "blocked" => Status::Blocked,
            "done" => Status::Done,
            "working" => Status::Working,
            "idle" => Status::Idle,
            _ => Status::Unknown,
        }
    }

    /// The first character of a row; sidebar rules color the row by it.
    pub fn glyph(self) -> char {
        match self {
            Status::Blocked => '▲',
            Status::Done => '●',
            Status::Working => '◐',
            Status::Idle => '○',
            Status::Unknown => '·',
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    pub pane: String,
    pub workspace: String,
    pub status: Status,
    /// Herdr's counter of state changes; higher changed later.
    pub seq: u64,
    pub name: String,
    /// Where the agent runs: its tab, and the pane's name when it has one.
    pub place: String,
}

pub struct Session {
    pub workspaces: Vec<String>,
    pub agents: Vec<Agent>,
    pub focused_pane: Option<String>,
}

/// The agent's own title when it set one (Claude names its conversation),
/// else the agent's name.
fn name(a: &Value) -> String {
    let agent = a["agent"].as_str().unwrap_or("agent");
    let title = a["terminal_title_stripped"].as_str().unwrap_or("").trim();
    if title.is_empty() || title.eq_ignore_ascii_case(agent) {
        agent.to_owned()
    } else {
        title.to_owned()
    }
}

/// `#2` for a numbered tab, else the tab's name; then `/name` for a named
/// pane.
fn place(a: &Value, tabs: &BTreeMap<String, String>, panes: &BTreeMap<String, String>) -> String {
    let tab = a["tab_id"]
        .as_str()
        .and_then(|t| tabs.get(t))
        .map(|l| {
            if !l.is_empty() && l.chars().all(|c| c.is_ascii_digit()) {
                format!("#{l}")
            } else {
                l.clone()
            }
        })
        .unwrap_or_default();
    let pane = a["pane_id"].as_str().and_then(|p| panes.get(p));
    match pane.map(|l| l.trim()).filter(|l| !l.is_empty()) {
        Some(pane) if tab.is_empty() => pane.to_owned(),
        Some(pane) => format!("{tab}/{pane}"),
        None => tab,
    }
}

/// Reads the `snapshot` object of `herdr api snapshot`.
pub fn parse(snapshot: &Value) -> Session {
    let list = |key: &str| snapshot[key].as_array().cloned().unwrap_or_default();
    let tabs: BTreeMap<String, String> = list("tabs")
        .iter()
        .filter_map(|t| Some((t["tab_id"].as_str()?.into(), t["label"].as_str()?.into())))
        .collect();
    let panes: BTreeMap<String, String> = list("panes")
        .iter()
        .filter_map(|p| Some((p["pane_id"].as_str()?.into(), p["label"].as_str()?.into())))
        .collect();
    let workspaces = list("workspaces")
        .iter()
        .filter_map(|w| w["workspace_id"].as_str().map(Into::into))
        .collect();
    let agents = list("agents")
        .iter()
        .filter_map(|a| {
            Some(Agent {
                pane: a["pane_id"].as_str()?.into(),
                workspace: a["workspace_id"].as_str()?.into(),
                status: Status::parse(a["agent_status"].as_str().unwrap_or("")),
                seq: a["state_change_seq"].as_u64().unwrap_or(0),
                name: name(a),
                place: place(a, &tabs, &panes),
            })
        })
        .collect();
    Session {
        workspaces,
        agents,
        focused_pane: snapshot["focused_pane_id"].as_str().map(Into::into),
    }
}

/// Each space's agents: pinned first, then blocked, done, working and idle,
/// and among equals the one that changed last.
pub fn order<'a>(
    session: &'a Session,
    pins: &BTreeSet<String>,
) -> BTreeMap<&'a str, Vec<&'a Agent>> {
    let mut spaces: BTreeMap<&str, Vec<&Agent>> = session
        .workspaces
        .iter()
        .map(|w| (w.as_str(), Vec::new()))
        .collect();
    for a in &session.agents {
        spaces.entry(a.workspace.as_str()).or_default().push(a);
    }
    for list in spaces.values_mut() {
        list.sort_by_key(|a| (!pins.contains(&a.pane), a.status, std::cmp::Reverse(a.seq)));
    }
    spaces
}

fn clip(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_owned(),
    }
}

/// The place comes before the name, so a narrow sidebar cuts the name.
pub fn row(a: &Agent) -> String {
    let text = if a.place.is_empty() {
        format!("{} {}", a.status.glyph(), a.name)
    } else {
        format!("{} {} {}", a.status.glyph(), a.place, a.name)
    };
    clip(&text, MAX_TEXT)
}

/// The token values for one space: `a1`…`a8` and `more`, `None` to clear.
pub fn tokens(list: &[&Agent]) -> Vec<(String, Option<String>)> {
    let mut out: Vec<_> = (0..SLOTS)
        .map(|i| (format!("a{}", i + 1), list.get(i).map(|a| row(a))))
        .collect();
    let more = list.len().saturating_sub(SLOTS);
    out.push(("more".into(), (more > 0).then(|| format!("+{more} more"))));
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn agent(pane: &str, status: &str, seq: u64, title: &str) -> Value {
        let ws = pane.split(':').next().unwrap();
        json!({
            "agent": "claude", "agent_status": status, "pane_id": pane,
            "workspace_id": ws, "tab_id": format!("{ws}:t1"), "state_change_seq": seq,
            "terminal_title_stripped": title,
        })
    }

    fn session() -> Session {
        parse(&json!({
            "focused_pane_id": "w1:p2",
            "workspaces": [{ "workspace_id": "w1" }, { "workspace_id": "w2" }],
            "tabs": [{ "tab_id": "w1:t1", "label": "2" }],
            "agents": [
                agent("w1:p1", "idle", 9, "Old idea"),
                agent("w1:p2", "working", 3, "Refactor"),
                agent("w1:p3", "blocked", 1, "Needs a yes"),
                agent("w1:p4", "done", 5, ""),
                agent("w1:p5", "idle", 12, "Newer idea"),
            ],
        }))
    }

    fn panes(list: &[&Agent]) -> Vec<String> {
        list.iter().map(|a| a.pane.clone()).collect()
    }

    #[test]
    fn urgent_agents_come_first() {
        let s = session();
        let spaces = order(&s, &BTreeSet::new());
        assert_eq!(
            panes(&spaces["w1"]),
            ["w1:p3", "w1:p4", "w1:p2", "w1:p5", "w1:p1"]
        );
        assert!(spaces["w2"].is_empty());
        assert_eq!(s.focused_pane.as_deref(), Some("w1:p2"));
    }

    #[test]
    fn pins_rise_within_their_space() {
        let s = session();
        let pins = BTreeSet::from(["w1:p1".to_owned()]);
        let spaces = order(&s, &pins);
        assert_eq!(panes(&spaces["w1"])[..2], ["w1:p1", "w1:p3"]);
    }

    #[test]
    fn rows_carry_the_status_glyph() {
        let s = session();
        let spaces = order(&s, &BTreeSet::new());
        let t = tokens(&spaces["w1"]);
        assert_eq!(t[0], ("a1".into(), Some("▲ #2 Needs a yes".into())));
        assert_eq!(t[1].1.as_deref(), Some("● #2 claude"));
        assert_eq!(t[5], ("a6".into(), None));
        assert_eq!(t[SLOTS], ("more".into(), None));
    }

    #[test]
    fn place_names_the_tab_and_a_named_pane() {
        let tabs = BTreeMap::from([
            ("w1:t1".to_owned(), "3".to_owned()),
            ("w1:t2".to_owned(), "api".to_owned()),
        ]);
        let panes = BTreeMap::from([("w1:p1".to_owned(), "parser".to_owned())]);
        let at = |tab: &str, pane: &str| {
            place(&json!({ "tab_id": tab, "pane_id": pane }), &tabs, &panes)
        };
        assert_eq!(at("w1:t1", "w1:p2"), "#3");
        assert_eq!(at("w1:t2", "w1:p2"), "api");
        assert_eq!(at("w1:t1", "w1:p1"), "#3/parser");
        assert_eq!(at("w9:t1", "w1:p1"), "parser");
    }

    #[test]
    fn overflow_becomes_one_row() {
        let a = Agent {
            pane: "w1:p1".into(),
            workspace: "w1".into(),
            status: Status::Idle,
            seq: 0,
            name: "x".repeat(200),
            place: String::new(),
        };
        let list = vec![&a; SLOTS + 3];
        let t = tokens(&list);
        assert_eq!(t[SLOTS].1.as_deref(), Some("+3 more"));
        assert_eq!(t[0].1.as_ref().unwrap().chars().count(), MAX_TEXT + 1);
    }
}
