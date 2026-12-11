//! The reader and validator against fsm-cli's test cases (`FSM_CASES`, else `../fsm-cli/tests/cases`): the same
//! problems, at the same lines, with the same ids. fsm-cli's own messages about files it can't read (a missing
//! submachine file, one that isn't valid) are its loader's: a submachine is then reported as not found. A layout
//! file's warnings are fsm-cli's layout reader's, on this crate's model of its machine.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use fsm_cli::layout::read_layout;
use fsm_editor_common::format::{Problem, ReadMachine, read_model};
use fsm_editor_common::model::{FsmModel, VertexType, machine_connection_points};
use fsm_editor_common::validate::{SubmachineInfo, at_once, to_cli_model, validate};
use serde_json::{Value, json};

fn cases() -> PathBuf {
    std::env::var("FSM_CASES").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("../fsm-cli/tests/cases"))
}

/// The summaries of the machines `model`'s submachine states reference, as an editor gives them: each one's `atOnce`
/// sees into its own submachines, except those already being summarized (`visiting`, from the machine validated down
/// to `model`), and it is `recursive` when it leads back to one of those. Also gives the machines of `visiting` reached.
fn summaries(
    model: &FsmModel,
    read: &HashMap<&String, Result<ReadMachine, Vec<Problem>>>,
    visiting: &mut Vec<String>,
) -> (HashMap<String, SubmachineInfo>, Vec<String>) {
    let mut info = HashMap::new();
    let mut reached = Vec::new();
    for v in &model.vertices {
        let Some(sub) = v.submachine.as_ref().filter(|s| v.vtype == VertexType::State && !s.is_empty()) else {
            continue;
        };
        let i = match read.get(sub) {
            Some(Ok(m)) => {
                let (at_once, recursive) = if visiting.contains(sub) {
                    reached.push(sub.clone());
                    (None, true)
                } else {
                    visiting.push(sub.clone());
                    let (inner, back) = summaries(&m.model, read, visiting);
                    visiting.pop();
                    let back: Vec<String> = back.into_iter().filter(|k| visiting.contains(k)).collect();
                    let recursive = !back.is_empty();
                    reached.extend(back);
                    (Some(at_once(&m.model, &inner)), recursive)
                };
                SubmachineInfo {
                    found: true,
                    name: Some(m.model.name().to_string()),
                    file: None,
                    points: machine_connection_points(&m.model),
                    default_entry: Some(fsm_cli::model::has_default_entry(&fsm_editor_common::validate::to_cli_model(
                        &m.model,
                    ))),
                    at_once,
                    recursive,
                }
            }
            _ => SubmachineInfo::default(),
        };
        info.insert(sub.clone(), i);
    }
    (info, reached)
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
            if let Some(model_file) = f.strip_suffix(".layout") {
                // A layout file: fsm-cli's reader on this crate's model of the machine beside it.
                let Some(Ok(r)) = read.iter().find(|(k, _)| k.as_str() == model_file).map(|(_, r)| r) else {
                    panic!("{}/{f}: no machine beside it", dir.display());
                };
                let layout = read_layout(&to_cli_model(&r.model), Some(&texts[f]));
                let found: Vec<Value> = layout
                    .problems
                    .iter()
                    .chain(&layout.warnings)
                    .map(|p| json!({ "line": p.line, "id": "", "severity": "warning", "message": p.message }))
                    .collect();
                assert_eq!(&found, list.as_array().unwrap(), "{}/{f}", dir.display());
                continue;
            }
            let found: Vec<Value> = match &read[f] {
                Err(problems) => problems
                    .iter()
                    .map(|p| json!({ "line": p.line, "id": "", "severity": "error", "message": p.message }))
                    .collect(),
                Ok(r) => {
                    let (info, _) = summaries(&r.model, &read, &mut vec![f.to_string()]);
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
