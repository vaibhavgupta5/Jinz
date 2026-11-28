//! Flow graphs: what the builder saves and what the engine walks. Pure code, no database.
//!
//! A graph is `{"nodes": [{"id", "type", "data", "position"}], "edges": [{"id", "source", "target", "sourceHandle"}]}`.

use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};

pub const MAX_NODES: usize = 60;
pub const MAX_EDGES: usize = 200;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Problem {
    pub node_id: Option<String>,
    pub message: String,
}

fn problem(node: Option<&str>, message: impl Into<String>) -> Problem {
    Problem {
        node_id: node.map(String::from),
        message: message.into(),
    }
}

pub fn is_trigger(t: &str) -> bool {
    t.starts_with("trigger_")
}

/// The output handles a step must have a next step for. "out" is the single default exit.
pub fn handles(t: &str) -> &'static [&'static str] {
    match t {
        "wait_reply" => &["replied", "timeout"],
        "condition" => &["yes", "no"],
        "split" => &["a", "b"],
        "end" => &[],
        _ => &["out"],
    }
}

pub fn label(t: &str) -> &'static str {
    match t {
        "trigger_keyword" => "When someone writes a word",
        "trigger_new" => "When a new person messages",
        "trigger_tag" => "When a tag is added",
        "trigger_time" => "At a date and time",
        "send" => "Send a message",
        "tag" => "Add or remove a tag",
        "wait" => "Wait",
        "wait_reply" => "Wait for a reply",
        "condition" => "Check something",
        "split" => "Split into two groups",
        "end" => "End",
        _ => "Step",
    }
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|x| !x.is_empty())
}

fn minutes(v: &Value) -> Option<i64> {
    v.get("minutes").and_then(Value::as_i64)
}

fn check_data(id: &str, t: &str, d: &Value, out: &mut Vec<Problem>) {
    let bad = |m: &str, out: &mut Vec<Problem>| out.push(problem(Some(id), m));
    match t {
        "trigger_keyword" => {
            let ok = d.get("words").and_then(Value::as_array).is_some_and(|w| {
                !w.is_empty()
                    && w.iter()
                        .all(|x| x.as_str().is_some_and(|y| !y.trim().is_empty()))
            });
            if !ok {
                bad("Add at least one word to listen for.", out);
            }
        }
        "trigger_tag" => {
            if s(d, "tag").is_none() {
                bad("Choose the tag that starts this flow.", out);
            }
        }
        "trigger_time" => {
            if s(d, "at")
                .and_then(|a| chrono::DateTime::parse_from_rfc3339(a).ok())
                .is_none()
            {
                bad("Pick the date and time it should start.", out);
            }
        }
        "send" => {
            if s(d, "body").is_none() && s(d, "template_id").is_none() {
                bad("Write a message or pick a saved one.", out);
            }
        }
        "tag" => {
            if s(d, "tag").is_none() {
                bad("Type the tag name.", out);
            }
        }
        "wait" | "wait_reply" => {
            if !minutes(d).is_some_and(|m| (1..=60 * 24 * 30).contains(&m)) {
                bad("Wait time must be between 1 minute and 30 days.", out);
            }
        }
        "condition" => match s(d, "kind") {
            Some("replied") => {}
            Some("has_tag") if s(d, "tag").is_some() => {}
            Some("has_tag") => bad("Type the tag to look for.", out),
            Some("field") if s(d, "field").is_some() && d.get("equals").is_some() => {}
            Some("field") => bad("Choose the detail and the value to compare.", out),
            _ => bad("Choose what to check.", out),
        },
        "split" => {
            if !d
                .get("percent")
                .and_then(Value::as_i64)
                .is_some_and(|p| (1..=99).contains(&p))
            {
                bad("Choose a percentage between 1 and 99 for group A.", out);
            }
        }
        "end" | "trigger_new" => {}
        _ => bad("Unknown step.", out),
    }
}

/// Everything wrong with a graph, in plain words. Empty means it can be turned on.
pub fn validate(g: &Value) -> Vec<Problem> {
    let mut out = Vec::new();
    let empty = vec![];
    let nodes = g.get("nodes").and_then(Value::as_array).unwrap_or(&empty);
    let edges = g.get("edges").and_then(Value::as_array).unwrap_or(&empty);
    if nodes.is_empty() {
        return vec![problem(None, "Add a starting step.")];
    }
    if nodes.len() > MAX_NODES || edges.len() > MAX_EDGES {
        return vec![problem(
            None,
            format!("A flow can have up to {MAX_NODES} steps."),
        )];
    }
    let mut types: HashMap<&str, &str> = HashMap::new();
    for n in nodes {
        let (Some(id), Some(t)) = (
            n.get("id").and_then(Value::as_str),
            n.get("type").and_then(Value::as_str),
        ) else {
            out.push(problem(None, "A step is missing its id or type."));
            continue;
        };
        if types.insert(id, t).is_some() {
            out.push(problem(Some(id), "Two steps share an id."));
        }
        check_data(id, t, n.get("data").unwrap_or(&Value::Null), &mut out);
    }
    let triggers: Vec<&str> = types
        .iter()
        .filter(|(_, t)| is_trigger(t))
        .map(|(i, _)| *i)
        .collect();
    match triggers.len() {
        0 => out.push(problem(
            None,
            "Add a starting step: what makes people enter this flow?",
        )),
        1 => {}
        _ => out.push(problem(None, "A flow can only have one starting step.")),
    }
    // Edges: each exit used once, pointing at a real step.
    let mut used: HashSet<(String, String)> = HashSet::new();
    let mut next: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in edges {
        let (Some(a), Some(b)) = (
            e.get("source").and_then(Value::as_str),
            e.get("target").and_then(Value::as_str),
        ) else {
            continue;
        };
        let h = e
            .get("sourceHandle")
            .and_then(Value::as_str)
            .unwrap_or("out");
        let (Some(ta), Some(_)) = (types.get(a), types.get(b)) else {
            out.push(problem(
                None,
                "A line points at a step that no longer exists.",
            ));
            continue;
        };
        if !handles(ta).contains(&h) {
            out.push(problem(
                Some(a),
                "A line leaves this step from the wrong place.",
            ));
        }
        if is_trigger(types.get(b).copied().unwrap_or("")) {
            out.push(problem(Some(b), "Nothing can lead into the starting step."));
        }
        if !used.insert((a.to_string(), h.to_string())) {
            out.push(problem(
                Some(a),
                "Two lines leave the same exit. Each exit goes to one step.",
            ));
        }
        next.entry(a).or_default().push(b);
    }
    for (id, t) in &types {
        for h in handles(t) {
            if !used.contains(&((*id).to_string(), (*h).to_string())) {
                let what = match *h {
                    "replied" => "what happens when they reply",
                    "timeout" => "what happens if they do not reply",
                    "yes" => "the Yes path",
                    "no" => "the No path",
                    "a" => "group A",
                    "b" => "group B",
                    _ => "the next step",
                };
                out.push(problem(
                    Some(id),
                    format!("{}: connect {what}, or end the flow.", label(t)),
                ));
            }
        }
    }
    // Everything must be reachable from the start.
    if let [start] = triggers[..] {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut q = VecDeque::from([start]);
        while let Some(n) = q.pop_front() {
            if seen.insert(n) {
                q.extend(next.get(n).into_iter().flatten().copied());
            }
        }
        for (id, t) in &types {
            if !seen.contains(id) {
                out.push(problem(
                    Some(id),
                    format!("{} is not connected to the start.", label(t)),
                ));
            }
        }
    }
    // A loop must contain a wait of an hour or more, or it would send in a tight circle.
    let long_wait = |id: &str| {
        nodes.iter().any(|n| {
            n["id"] == id
                && matches!(n["type"].as_str(), Some("wait" | "wait_reply"))
                && minutes(&n["data"]).is_some_and(|m| m >= 60)
        })
    };
    let mut indeg: HashMap<&str, usize> = types.keys().map(|k| (*k, 0)).collect();
    for (a, bs) in &next {
        if long_wait(a) {
            continue;
        }
        for b in bs {
            *indeg.entry(b).or_default() += 1;
        }
    }
    let mut q: VecDeque<&str> = indeg
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(k, _)| *k)
        .collect();
    let mut visited = 0;
    while let Some(n) = q.pop_front() {
        visited += 1;
        if long_wait(n) {
            continue;
        }
        for b in next.get(n).into_iter().flatten() {
            if let Some(d) = indeg.get_mut(b) {
                *d -= 1;
                if *d == 0 {
                    q.push_back(b);
                }
            }
        }
    }
    if visited < types.len() {
        out.push(problem(
            None,
            "These steps loop back on themselves. Put a wait of at least an hour inside the loop.",
        ));
    }
    out
}

pub fn node<'a>(g: &'a Value, id: &str) -> Option<&'a Value> {
    g.get("nodes")?.as_array()?.iter().find(|n| n["id"] == id)
}

pub fn trigger(g: &Value) -> Option<&Value> {
    g.get("nodes")?
        .as_array()?
        .iter()
        .find(|n| n["type"].as_str().is_some_and(is_trigger))
}

/// The step an exit leads to.
pub fn next_node(g: &Value, from: &str, handle: &str) -> Option<String> {
    g.get("edges")?
        .as_array()?
        .iter()
        .find(|e| {
            e["source"] == from
                && e.get("sourceHandle")
                    .and_then(Value::as_str)
                    .unwrap_or("out")
                    == handle
        })
        .and_then(|e| e["target"].as_str().map(String::from))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn good() -> Value {
        json!({
          "nodes": [
            {"id": "t", "type": "trigger_keyword", "data": {"words": ["price"]}},
            {"id": "s1", "type": "send", "data": {"body": "Hi {name:there}"}},
            {"id": "w", "type": "wait_reply", "data": {"minutes": 1440}},
            {"id": "s2", "type": "send", "data": {"body": "Thanks!"}},
            {"id": "s3", "type": "send", "data": {"body": "Still interested?"}},
            {"id": "e", "type": "end", "data": {}}
          ],
          "edges": [
            {"id": "1", "source": "t", "target": "s1"},
            {"id": "2", "source": "s1", "target": "w"},
            {"id": "3", "source": "w", "target": "s2", "sourceHandle": "replied"},
            {"id": "4", "source": "w", "target": "s3", "sourceHandle": "timeout"},
            {"id": "5", "source": "s2", "target": "e"},
            {"id": "6", "source": "s3", "target": "e"}
          ]
        })
    }

    #[test]
    fn a_complete_flow_is_valid() {
        assert_eq!(validate(&good()), vec![]);
        assert_eq!(next_node(&good(), "w", "timeout").as_deref(), Some("s3"));
        assert_eq!(next_node(&good(), "t", "out").as_deref(), Some("s1"));
        assert!(trigger(&good()).is_some());
    }

    #[test]
    fn missing_pieces_are_named() {
        let mut g = good();
        g["edges"]
            .as_array_mut()
            .unwrap()
            .retain(|e| e["id"] != "4");
        let p = validate(&g);
        assert!(
            p.iter()
                .any(|x| x.node_id.as_deref() == Some("w") && x.message.contains("do not reply")),
            "{p:?}"
        );
        let mut g = good();
        g["nodes"][1]["data"]["body"] = json!("  ");
        assert!(validate(&g)
            .iter()
            .any(|x| x.node_id.as_deref() == Some("s1")));
        assert_eq!(
            validate(&json!({"nodes": [], "edges": []}))[0].message,
            "Add a starting step."
        );
    }

    #[test]
    fn rules_about_the_start_and_lines() {
        let mut g = good();
        g["nodes"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "t2", "type": "trigger_new", "data": {}}));
        assert!(validate(&g)
            .iter()
            .any(|x| x.message.contains("only have one starting")));
        let mut g = good();
        g["nodes"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "lonely", "type": "end", "data": {}}));
        assert!(
            validate(&g)
                .iter()
                .any(|x| x.node_id.as_deref() == Some("lonely")
                    && x.message.contains("not connected"))
        );
        let mut g = good();
        g["edges"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "x", "source": "s2", "target": "s3"}));
        assert!(validate(&g).iter().any(|x| x.message.contains("same exit")));
    }

    #[test]
    fn loops_need_a_long_wait() {
        let looped = |mins: i64| {
            json!({
              "nodes": [
                {"id": "t", "type": "trigger_new", "data": {}},
                {"id": "s", "type": "send", "data": {"body": "hi"}},
                {"id": "w", "type": "wait", "data": {"minutes": mins}}
              ],
              "edges": [
                {"id": "1", "source": "t", "target": "s"},
                {"id": "2", "source": "s", "target": "w"},
                {"id": "3", "source": "w", "target": "s"}
              ]
            })
        };
        assert!(validate(&looped(5))
            .iter()
            .any(|x| x.message.contains("loop back")));
        assert_eq!(validate(&looped(120)), vec![]);
    }

    #[test]
    fn step_settings_are_checked() {
        for (t, d) in [
            ("trigger_keyword", json!({"words": []})),
            ("wait", json!({"minutes": 0})),
            ("split", json!({"percent": 100})),
            ("condition", json!({"kind": "has_tag"})),
            ("trigger_time", json!({"at": "nope"})),
        ] {
            let g = json!({"nodes": [{"id": "a", "type": t, "data": d}], "edges": []});
            assert!(
                validate(&g)
                    .iter()
                    .any(|p| p.node_id.as_deref() == Some("a")),
                "{t}"
            );
        }
    }
}
