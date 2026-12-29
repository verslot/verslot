//! Keep findings ahead of the optional inspection tables, regardless of check order.
use super::logger::{self, Style, Symbol};
use crate::target::{Tool, Version};

#[derive(Clone, Copy, Default)]
pub(crate) enum Selection {
    Selected(Version),
    #[default]
    Unselected,
    Unavailable,
}

#[derive(Default)]
pub(crate) struct Doctor {
    color: bool,
    pub directories: Option<(String, String)>,
    pub details: Vec<String>,
    pub selections: [Selection; 3],
    pub matches: Vec<(&'static str, String)>,
    conflicts: Vec<&'static str>,
    findings: String,
}

impl Doctor {
    pub fn new(color: bool) -> Self {
        Self {
            color,
            ..Self::default()
        }
    }

    pub fn finding(&mut self, symbol: Symbol, title: &str, details: &[&str], hints: &[&str]) {
        if !self.findings.is_empty() {
            self.findings.push('\n');
        }
        self.findings.push_str(&logger::message_lines(
            symbol, title, details, hints, self.color,
        ));
    }

    pub fn incomplete(&mut self) {
        let cmd = Style::Cyan.paint("verslot setup", self.color);
        self.finding(
            Symbol::Info,
            "Verslot setup is incomplete",
            &[],
            &[&format!("Run {cmd} and follow its PATH instructions.")],
        );
    }

    pub fn shadow(&mut self, name: &'static str, found: &str, expected: &str) {
        self.conflicts.push(name);
        self.finding(
            Symbol::Error,
            &format!("PATH resolves {name} outside Verslot"),
            &[
                &format!("Found     {found}"),
                &format!("Expected  {expected}"),
            ],
            &[],
        );
    }

    pub fn path_hint(&mut self, shims: &str, windows: bool) {
        let command = Style::Cyan.paint("verslot doctor", self.color);
        let directory = Style::Detail.paint(shims, self.color);
        let mut hint = format!("Move this directory to the front of PATH:\n{directory}\n");
        if windows {
            hint.push_str("Check the extension order in PATHEXT.\n");
        }
        hint.push_str(&format!("Run {command} again to verify the change.\n"));
        self.findings.push('\n');
        self.findings
            .push_str(&logger::format_lines(Symbol::None, &hint, false));
    }

    pub fn missing(&mut self, names: &[&str], paths: &[String], setup_missing: bool) {
        let title = match names {
            [one] => format!("Missing shim for {one}"),
            [a, b] => format!("Missing shims for {a} and {b}"),
            _ => format!("Missing shims for {}", names.join(", ")),
        };
        let cmd = Style::Cyan.paint("verslot setup", self.color);
        let hint = format!("Run {cmd} from the installed Verslot executable.");
        let hints = if setup_missing {
            vec![]
        } else {
            vec![hint.as_str()]
        };
        self.finding(
            Symbol::Error,
            &title,
            &paths.iter().map(String::as_str).collect::<Vec<_>>(),
            &hints,
        );
    }

    pub fn render(mut self, verbose: bool) -> String {
        if self.findings.is_empty() {
            self.finding(Symbol::Success, "No issues found", &[], &[]);
        }
        let mut output = self.findings;
        if !verbose {
            return output;
        }
        if !self.details.is_empty() {
            output.push('\n');
        }
        for line in self.details {
            output.push_str(&logger::format_lines(
                Symbol::None,
                &format!("{line}\n"),
                false,
            ));
        }
        let paint = |style: Style, s: &str| style.paint(s, self.color);
        let mut rows = vec![paint(Style::TableHeader, "Tool    Global selection")];
        for (tool, state) in Tool::ALL.into_iter().zip(self.selections) {
            let value = match state {
                Selection::Selected(version) => paint(Style::Green, &version.to_string()),
                Selection::Unselected => paint(Style::Detail, "unselected"),
                Selection::Unavailable => paint(Style::Red, "unavailable"),
            };
            rows.push(format!(
                "{}    {value}",
                paint(Style::Cyan, &tool.to_string())
            ));
        }
        output.push('\n');
        output.push_str(&logger::format_lines(
            Symbol::None,
            &(rows.join("\n") + "\n"),
            false,
        ));
        let mut rows = vec![paint(Style::TableHeader, "Command    First match on PATH")];
        for (name, path) in self.matches {
            let style = if self.conflicts.contains(&name) {
                Style::Red
            } else {
                Style::Detail
            };
            rows.push(format!(
                "{}{}",
                paint(Style::Cyan, &format!("{name:<11}")),
                paint(style, &path)
            ));
        }
        output.push('\n');
        output.push_str(&logger::format_lines(
            Symbol::None,
            &(rows.join("\n") + "\n"),
            false,
        ));
        let (storage, shims) = self
            .directories
            .unwrap_or_else(|| ("unavailable".into(), "unavailable".into()));
        output.push('\n');
        for line in [format!("Storage   {storage}"), format!("Shims     {shims}")] {
            output.push_str(&logger::format_lines(
                Symbol::None,
                &paint(Style::Detail, &line),
                false,
            ));
            output.push('\n');
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_preserves_failed_checks_and_shares_path_advice() {
        let mut doctor = Doctor::new(false);
        doctor.selections[0] = Selection::Unavailable;
        doctor.shadow("node", "/bin/node", "/shims/node");
        doctor.shadow("npm", "/bin/npm", "/shims/npm");
        doctor.path_hint("/shims", false);
        let text = doctor.render(true);
        assert_eq!(text.matches("Run verslot doctor").count(), 1);
        assert!(!text.contains("PATHEXT"));
        assert!(text.contains("node    unavailable"));
        assert!(text.contains("pnpm    unselected"));
        assert!(text.starts_with("✘  PATH resolves node outside Verslot\n   Found     /bin/node\n   Expected  /shims/node\n"));
    }

    #[test]
    fn missing_directory_has_one_setup_hint() {
        let mut doctor = Doctor::new(false);
        doctor.incomplete();
        doctor.missing(&["node"], &["/shims/node".into()], true);
        let text = doctor.render(false);
        assert_eq!(text.matches("Run verslot setup").count(), 1);
        assert!(text.contains("✘  Missing shim for node"));
        assert!(!text.contains("Selection"));
    }
}
