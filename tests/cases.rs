//! The reader and validator against fsm-cli's test cases (`FSM_CASES`, else `../fsm-cli/tests/cases`): the same
//! problems, at the same lines, with the same ids. fsm-cli's own messages about files it can't read (a missing
//! submachine file, one that isn't valid) are its loader's: a submachine is then reported as not found.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use fsm_editor_common::format::{Problem, ReadMachine, read_model};
use fsm_editor_common::model::{FsmModel, VertexType, machine_connection_points};
use fsm_editor_common::validate::{SubmachineInfo, at_once, validate};
use serde_json::{Value, json};

fn cases() -> PathBuf {
    std::env::var("FSM_CASES").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("../fsm-cli/tests/cases"))
}

/// The summaries of the machines `model`'s submachine states reference, as an editor gives them: each one's `atOnce`
/// sees into its own submachines, except those already being summarized (`visiting`).
fn summaries(
    model: &FsmModel,
    read: &HashMap<&String, Result<ReadMachine, Vec<Problem>>>,
    visiting: &mut Vec<String>,
) -> HashMap<String, SubmachineInfo> {
    let mut info = HashMap::new();
    for v in &model.vertices {
        let Some(sub) = v.submachine.as_ref().filter(|s| v.vtype == VertexType::State && !s.is_empty()) else {
            continue;
        };
        let i = match read.get(sub) {
            Some(Ok(m)) => {
                let at_once = if visiting.contains(sub) {
                    None
                } else {
                    visiting.push(sub.clone());
                    let inner = summaries(&m.model, read, visiting);
                    visiting.pop();
                    Some(at_once(&m.model, &inner))
                };
                SubmachineInfo {
                    found: true,
                    name: Some(m.model.name.clone()),
                    file: None,
                    points: machine_connection_points(&m.model),
                    default_entry: Some(fsm_cli::model::has_default_entry(&fsm_editor_common::validate::to_cli_model(
                        &m.model,
                    ))),
                    at_once,
                }
            }
            _ => SubmachineInfo::default(),
        };
        info.insert(sub.clone(), i);
    }
    info
}

#[test]
fn fsm_cli_cases() {
    let root = cases();
    let mut folders = 0;
    for entry in fs::read_dir(&root).expect("fsm-cli's test cases").flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        folders += 1;
        let expected: serde_json::Map<String, Value> =
            serde_json::from_str(&fs::read_to_string(dir.join("expected.json")).unwrap()).unwrap();
        let texts: HashMap<&String, String> =
            expected.keys().map(|f| (f, fs::read_to_string(dir.join(f)).unwrap())).collect();
        let read: HashMap<&String, _> = texts.iter().map(|(f, t)| (*f, read_model(t))).collect();
        for (f, list) in &expected {
            let found: Vec<Value> = match &read[f] {
                Err(problems) => problems
                    .iter()
                    .map(|p| json!({ "line": p.line, "id": "", "severity": "error", "message": p.message }))
                    .collect(),
                Ok(r) => {
                    let info = summaries(&r.model, &read, &mut vec![f.to_string()]);
                    validate(&r.model, &info)
                        .into_iter()
                        .map(|i| {
                            json!({ "line": r.lines.get(&i.id).copied().unwrap_or(1), "id": i.id, "severity": i.severity, "message": i.message })
                        })
                        .collect()
                }
            };
            let wanted: Vec<Value> = list
                .as_array()
                .unwrap()
                .iter()
                .filter(|i| {
                    let m = i["message"].as_str().unwrap();
                    !m.ends_with(" does not exist or cannot be read.")
                        && !m.ends_with(" is not a valid state machine file.")
                })
                .cloned()
                .collect();
            assert_eq!(found, wanted, "{}/{f}", dir.display());
        }
    }
    assert!(folders >= 4);
}
