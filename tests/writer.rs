//! The model hash and the files the writer gives: fsm-cli computes the hash from the model file, so the file holds no
//! hash, and what is only drawing goes to the layout file, leaving the model file, and its hash, as they were.

use std::fs;
use std::path::Path;

use fsm_editor_common::format::{read_machine, write_machine};
use fsm_editor_common::model::{FsmModel, Point, RegionLayout};

fn example(name: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/examples").join(name)).unwrap()
}

/// MediaPlayer, as an editor reads it.
fn media_player() -> FsmModel {
    let (read, _) = read_machine(&example("MediaPlayer.fsm"), Some(&example("MediaPlayer.fsm.layout"))).unwrap();
    read.model
}

/// The model hash fsm-cli gives a model file.
fn hash(model_text: &str) -> String {
    match fsm_cli::format::read_machine(model_text) {
        Ok(read) => read.hash,
        Err(problems) => panic!("{:?}", problems.iter().map(|p| &p.message).collect::<Vec<_>>()),
    }
}

/// A change of the drawing, named.
type Change = (&'static str, fn(&mut FsmModel));

/// Every object key of a JSON text, at any depth.
fn keys(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                out.push(k.clone());
                keys(v, out);
            }
        }
        serde_json::Value::Array(list) => list.iter().for_each(|v| keys(v, out)),
        _ => {}
    }
}

#[test]
fn the_model_file_holds_no_model_hash() {
    let written = write_machine(&media_player());
    let mut found = Vec::new();
    keys(&serde_json::from_str(&written.model).unwrap(), &mut found);
    let hashes: Vec<_> = found.iter().filter(|k| k.to_lowercase().contains("hash")).collect();
    assert!(hashes.is_empty(), "{hashes:?}");
    assert_eq!(hash(&written.model).len(), 16);
}

#[test]
fn a_change_of_the_drawing_leaves_the_model_file_and_its_hash() {
    let base = media_player();
    let written = write_machine(&base);
    let changes: Vec<Change> = vec![
        ("place", |m| {
            let i = m.vertices.iter().position(|v| v.name == "Off").unwrap();
            m.vertices[i].x += 50.0;
        }),
        ("bend point", |m| m.transitions[0].points = Some(vec![Point { x: 10.0, y: 400.0 }])),
        ("color", |m| {
            m.vertices[0].color = Some("#ff0000".into());
            m.transitions[0].item_colors = Some([("guard".to_string(), "#00ff00".to_string())].into());
        }),
        ("region layout", |m| {
            let i = m.vertices.iter().position(|v| v.name == "Playing").unwrap();
            m.vertices[i].region_layout = Some(RegionLayout::Horizontal);
        }),
    ];
    for (what, change) in changes {
        let mut m = base.clone();
        change(&mut m);
        let changed = write_machine(&m);
        assert_ne!(changed.layout, written.layout, "{what}: the layout file changes");
        assert_eq!(changed.model, written.model, "{what}: the model file stays");
        assert_eq!(hash(&changed.model), hash(&written.model), "{what}: the model hash stays");
    }
}
