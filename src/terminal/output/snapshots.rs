//! The embedded JSON is the reviewed snapshot. Only the explicit update test writes it.
use super::*;
use crate::terminal::{
    doctor::{Doctor, Selection},
    progress::{Progress, tests::frame},
};
use serde_json::{Value, json};
use std::fs;

const PREVIEW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/design/cli-preview.html");
const START: &str = r#"<script id="rust-output" type="application/json">"#;
const END: &str = "</script>";

fn doctor_sample(id: &str, windows: bool, color: bool) -> String {
    let mut report = Doctor::new(color);
    let (root, dir, ext, found) = if windows {
        (
            r"C:\Users\admin\AppData\Local\verslot",
            r"\shims\",
            ".exe",
            r"C:\Program Files\nodejs\node.exe",
        )
    } else {
        ("/home/admin/.verslot", "/shims/", "", "/usr/local/bin/node")
    };
    let shim = |name: &str| format!("{root}{dir}{name}{ext}");
    let shims = format!("{root}{}", dir.trim_end_matches(['/', '\\']));
    match id {
        "shadow" | "verbose" => {
            report.shadow("node", found, &shim("node"));
            report.path_hint(&shims, windows);
            report.directories = Some((root.into(), shims));
            let (cwd, parent) = if windows {
                (r"C:\app", r"C:\verslot.toml")
            } else {
                ("/app", "/verslot.toml")
            };
            let project = format!("{cwd}{}verslot.toml", if windows { "\\" } else { "/" });
            report.details = vec![
                format!("Working directory: {cwd}"),
                "Project lookup (nearest first):".into(),
                format!("{project}:"),
                "node@22 (nearest)".into(),
                format!("{parent}:"),
                "node@16 (shadowed)".into(),
                "Effective starting versions:".into(),
                format!("node@22.0.0 ({project})"),
                "pnpm: unselected".into(),
                "yarn@4.9.2 (global)".into(),
                format!("Yarn Node.js: {found} (external Node.js)"),
            ];
            report.selections = [
                Selection::Selected("node@16.20.2".parse::<Target>().unwrap().version),
                Selection::Unselected,
                Selection::Selected("yarn@4.9.2".parse::<Target>().unwrap().version),
            ];
            for (name, _) in crate::shim::COMMANDS {
                report.matches.push((
                    name,
                    if name == "node" {
                        found.into()
                    } else {
                        shim(name)
                    },
                ));
            }
        }
        "missing-shims" => report.missing(&["npm", "npx"], &[shim("npm"), shim("npx")], false),
        "incomplete" => report.incomplete(),
        "doctor" => {}
        _ => unreachable!(),
    }
    report.render(id == "verbose")
}

fn redirected_install() -> Value {
    let mut log = Vec::new();
    let mut progress = Progress::plain(&mut log);
    let target = "node@18.20.8".parse().unwrap();
    progress.stage("Preparing node@18");
    progress.set_target(&target);
    progress.stage("Downloading");
    progress.set_download_total(Some(24_000_000));
    progress.downloaded(12_000_000, true);
    progress.downloaded(24_000_000, true);
    progress.complete_download();
    progress.stage("Installing");
    progress.finish();
    drop(progress);
    json!({"stderr":String::from_utf8(log).unwrap(),"stdout":result_lines(CommandOutcome::Installed(target),false,false)})
}

fn samples(color: bool) -> Value {
    use CommandOutcome::*;
    let node: Target = "node@16.20.2".parse().unwrap();
    let yarn: Target = "yarn@4.9.2".parse().unwrap();
    let selected = [node, yarn];
    let requests = [
        Request {
            tool: node.tool,
            version: Some(node.version),
            source: "/work/verslot.toml".into(),
            requested: "16".into(),
        },
        Request {
            tool: crate::target::Tool::Pnpm,
            version: None,
            source: "/work/verslot.toml".into(),
            requested: "11".into(),
        },
        Request {
            tool: yarn.tool,
            version: Some(yarn.version),
            source: "global".into(),
            requested: "4.9.2".into(),
        },
    ];
    let installed = [node, "node@18.18.0".parse().unwrap(), yarn];

    let result = |outcome| result_lines(outcome, true, color);
    let error = |text: &str| error_lines(text, true, color);
    let setup = |directory: &str, status| result(Configured(directory.into(), status));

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
    let mut samples = json!({
        "install": {"stdout": success},
        "install-cleanup-error": {"stderr": error(r"install node@16.20.2: installation succeeded but cleanup failed at C:\Users\admin\AppData\Local\verslot\tmp\install-123: Access denied (os error 5)")},
        "install-warning": {
            "stderr": warning_lines(&[warning], true, color),
            "stdout": success,
        },
        "install-existing": {"stdout": result(AlreadyInstalled(node))},
        "pnpm-minimum": {"stderr": error(&format!("install pnpm@10.12.0: {}", crate::tools::pnpm::unsupported_version_message()))},
        "setup": {"stdout": setup(r"C:\Users\admin\AppData\Local\verslot\shims", PathStatus::Updated)},
        "setup-unix": {"stdout": setup("/home/admin/.verslot/shims", PathStatus::Updated)},
        "use": {"stdout": result(Selected { target: node, global: false, changed: true })},
        "use-global": {"stdout": result(Selected { target: node, global: true, changed: true })},
        "use-existing": {"stdout": result(Selected { target: node, global: true, changed: false })},
        "unuse-project-empty": {"stdout": project_removal_lines(node.tool, EditResult { path: Some("/work/verslot.toml".into()), changed: false }, color)},
        "unuse": {"stdout": result(Unselected(node.tool))},
        "unuse-empty": {"stdout": result(AlreadyUnselected(node.tool))},
        "use-missing": {"stderr": error("use node@16.20.2: not installed: node@16.20.2")},
        "list": {"stdout": inventory_lines(&installed, Some(&requests), Some(160), color)},
        "list-empty": {"stdout": inventory_lines(&[], Some(&[]), Some(160), color)},
        "current": {"stdout": inventory_lines(&selected, None, Some(160), color)},
        "current-empty": {"stdout": inventory_lines(&[], None, Some(160), color)},
        "uninstall": {"stdout": result(Uninstalled(node))},
        "uninstall-selected": {"stderr": error("uninstall node@16.20.2: cannot uninstall current version: node@16.20.2")},
        "shim-missing": {"stderr": error("node: No Node.js version selected.\nRun `verslot use node@<version>` to select an installed version.")},
        "remote": {"stdout": String::from_utf8(remote).unwrap()},
        "log": redirected_install(),
        "download": {"stderr":frame("Downloading node@18.20.8",color,Some(80))},
        "download-40": {"stderr":frame("Downloading node@18.20.8",color,Some(40))},
        "unknown": {"stderr":frame("Downloading node@18.20.8 14.40 MB",color,None)},
        "self-update": {"stdout": result(NoUpdate { current: "0.10.1".into(), latest: "0.10.1".into() })},
        "self-newer": {"stdout": result(NoUpdate { current: "0.10.1".into(), latest: "0.10.0".into() })},
        "self-updated": {"stdout": result(Updated { from: "0.10.0".into(), to: "0.10.1".into() })},
        "progress": {"stderr": frame("Preparing node@18",color,None)},
    });
    for id in ["doctor", "incomplete", "shadow", "verbose", "missing-shims"] {
        samples[id] = json!({"stdout":doctor_sample(id,true,color)});
        if matches!(id, "shadow" | "verbose" | "missing-shims") {
            samples[format!("{id}-unix")] = json!({"stdout":doctor_sample(id,false,color)});
        }
    }
    samples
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
