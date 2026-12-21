//! The embedded JSON is the reviewed snapshot. Only the explicit update test writes it.
use super::*;
use crate::terminal::progress::tests::spinner_frame;
use serde_json::{Value, json};
use std::fs;

const PREVIEW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/design/cli-preview.html");
const START: &str = r#"<script id="rust-output" type="application/json">"#;
const END: &str = "</script>";

fn samples(color: bool) -> Value {
    use CommandOutcome::*;
    let node: Target = "node@16.20.2".parse().unwrap();
    let yarn: Target = "yarn@4.9.2".parse().unwrap();
    let selected = [node, yarn];
    let installed = [node, "node@18.18.0".parse().unwrap(), yarn];
    let plain = |text: &str| logger::format_lines(Symbol::None, text, color);
    let result = |outcome| result_lines(outcome, true, color);
    let error = |text: &str| error_lines(text, true, color);
    let setup = |directory: &str| result(Configured(directory.into()));

    // Fix the OS message and path so this Windows example also renders on Unix.
    let warning = CleanupWarning::PreviousShim {
        path: r"C:\Users\admin\AppData\Local\verslot\.shims-previous\verslot.exe".into(),
        error: "Access is denied. (os error 5)".into(),
        code: Some(5),
    };
    let success = result(Installed(node));
    let mut remote = Vec::new();
    for version in ["v16.20.2", "v16.20.1", "v16.20.0"] {
        logger::write_plain_line(&mut remote, version).unwrap();
    }
    json!({
        "install": {"stdout": success},
        "install-cleanup-error": {"stderr": error(r"install node@16.20.2: installation succeeded but cleanup failed at C:\Users\admin\AppData\Local\verslot\tmp\install-123: Access denied (os error 5)")},
        "install-warning": {
            "stderr": warning_lines(&[warning], true, color),
            "stdout": success,
        },
        "install-existing": {"stdout": result(AlreadyInstalled(node))},
        "setup": {"stdout": setup(r"C:\Users\admin\AppData\Local\verslot\shims")},
        "setup-unix": {"stdout": setup("/home/admin/.verslot/shims")},
        "use": {"stdout": result(Selected(node))},
        "use-existing": {"stdout": result(AlreadySelected(node))},
        "unuse": {"stdout": result(Unselected(node.tool))},
        "unuse-empty": {"stdout": result(AlreadyUnselected(node.tool))},
        "use-missing": {"stderr": error("use node@16.20.2: not installed: node@16.20.2")},
        "list": {"stdout": inventory_lines(&installed, Some(&selected), true, color)},
        "list-empty": {"stdout": inventory_lines(&[], Some(&[]), true, color)},
        "current": {"stdout": inventory_lines(&selected, None, true, color)},
        "current-empty": {"stdout": inventory_lines(&[], None, true, color)},
        "uninstall": {"stdout": result(Uninstalled(node))},
        "uninstall-selected": {"stderr": error("uninstall node@16.20.2: cannot uninstall current version: node@16.20.2")},
        "shim-missing": {"stderr": error("node: No Node.js version selected.\nRun `verslot use node@<version>` to select an installed version.")},
        "remote": {"stdout": String::from_utf8(remote).unwrap()},
        "doctor": {"stdout": plain("No issues found.\n")},
        "self-update": {"stdout": result(NoUpdate { current: "0.10.1".into(), latest: "0.10.1".into() })},
        "self-newer": {"stdout": result(NoUpdate { current: "0.10.1".into(), latest: "0.10.0".into() })},
        "self-updated": {"stdout": result(Updated { from: "0.10.0".into(), to: "0.10.1".into() })},
        "progress": {"stderr": spinner_frame("Preparing node@18")},
    })
}

fn encode(value: &Value) -> String {
    // A literal closing script tag terminates even a non-executable data block.
    serde_json::to_string_pretty(value)
        .unwrap()
        .replace('<', r"\u003c")
}

fn snapshot() -> Value {
    json!({"ansi": samples(true), "plain": samples(false)})
}

fn parts(html: &str) -> (&str, &str, &str) {
    let (before, rest) = html.split_once(START).expect("missing Rust snapshot block");
    let (data, after) = rest.split_once(END).expect("unclosed Rust snapshot block");
    assert!(!after.contains(START), "duplicate Rust snapshot block");
    (before, data, after)
}

#[test]
fn cli_preview_matches_rust() {
    let html = fs::read_to_string(PREVIEW).unwrap();
    let (_, data, _) = parts(&html);
    let saved: Value = serde_json::from_str(data).unwrap();
    let actual = snapshot();
    for mode in ["ansi", "plain"] {
        for (id, sample) in actual[mode].as_object().unwrap() {
            assert_eq!(
                saved[mode][id], *sample,
                "{mode}/{id} changed. Review and run cargo test --lib update_cli_preview -- --ignored"
            );
        }
    }
    assert_eq!(saved, actual, "obsolete preview samples");
}

#[test]
fn preview_escapes_html_delimiters() {
    let sample = json!("</script><input>\u{1b}[0m");
    let encoded = encode(&sample);
    assert!(!encoded.contains('<'));
    assert_eq!(serde_json::from_str::<Value>(&encoded).unwrap(), sample);
}

#[test]
#[ignore = "explicitly refresh the reviewed HTML snapshots"]
fn update_cli_preview() {
    let html = fs::read_to_string(PREVIEW).unwrap();
    let (before, _, after) = parts(&html);
    let newline = if html.contains("\r\n") { "\r\n" } else { "\n" };
    let data = encode(&snapshot()).replace('\n', newline);
    let updated = format!("{before}{START}{newline}{data}{newline}{END}{after}");
    if html != updated {
        fs::write(PREVIEW, updated).unwrap();
    }
}
