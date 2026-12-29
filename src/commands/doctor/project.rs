use super::{Discovery, Report, Tool, display_path, io};

pub(super) fn report_chain(report: &mut Report<'_>, discovery: &Discovery) -> io::Result<()> {
    report.inspection(format_args!("Project lookup (nearest first):"))?;
    for (path, file) in &discovery.chain {
        let source = display_path(path);
        let nearest = |tool| discovery.nearest.get(&tool).is_some_and(|(p, _)| p == path);
        let project = match file {
            Ok(None) => {
                report.inspection(format_args!("{source}: not found"))?;
                continue;
            }
            Err(error) => {
                // TOML's full diagnostic includes the original line, which can contain unrelated data.
                let error = error
                    .get_ref()
                    .and_then(|cause| cause.downcast_ref::<toml_edit::TomlError>())
                    .map_or_else(
                        || error.to_string(),
                        |parse| format!("invalid TOML: {}", parse.message()),
                    );
                let blocked = Tool::ALL
                    .into_iter()
                    .filter(|tool| nearest(*tool))
                    .map(|tool| tool.to_string())
                    .collect::<Vec<_>>();
                if blocked.is_empty() {
                    report.warning(format_args!("{source}: shadowed file error ({error})"))?;
                } else {
                    report.error(format_args!(
                        "{source}: blocks {} ({error})",
                        blocked.join(", ")
                    ))?;
                }
                continue;
            }
            Ok(Some(project)) => project,
        };
        report.inspection(format_args!("{source}:"))?;
        let mut declared = false;
        for (key, item) in project.document.as_table() {
            if key != "tools" {
                let kind = if item.is_table_like() || item.is_array_of_tables() {
                    "section"
                } else {
                    "key"
                };
                report.warning(format_args!("{source}: unknown {kind} {key:?}."))?;
                continue;
            }
            for (name, value) in item.as_table_like().expect("validated tools table").iter() {
                let Ok(tool) = name.parse::<Tool>() else {
                    report.warning(format_args!("{source}: unknown tool {name:?}."))?;
                    continue;
                };
                declared = true;
                let status = if nearest(tool) { "nearest" } else { "shadowed" };
                match project.declaration(tool) {
                    Ok(Some(request)) => report.inspection(format_args!("{request} ({status})"))?,
                    Ok(None) => unreachable!("declared tool"),
                    Err(error) => {
                        let value = value
                            .as_str()
                            .map(|v| format!(" = {v:?}"))
                            .unwrap_or_default();
                        let message = format!(
                            "{source}: invalid {status} declaration tools.{tool}{value} ({error})."
                        );
                        if nearest(tool) {
                            report.error(format_args!("{message}"))?;
                        } else {
                            report.warning(format_args!("{message}"))?;
                        }
                    }
                }
            }
        }
        if !declared {
            report.inspection(format_args!("No supported tool declarations."))?;
        }
    }
    Ok(())
}
