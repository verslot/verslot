use std::io::{self, IsTerminal, Write};

pub(crate) const SYMBOL_WIDTH: usize = 2;

#[derive(Clone, Copy)]
pub(crate) enum Symbol {
    None,
    Success,
    Info,
    Warning,
    Error,
}

#[derive(Clone, Copy)]
pub(crate) enum Style {
    Green,
    Cyan,
    Yellow,
    Red,
    Detail,
    TableHeader,
}

impl Style {
    pub(crate) fn paint(self, text: &str, color: bool) -> String {
        if !color || text.is_empty() {
            return text.to_owned();
        }
        let code = match self {
            Self::Green => "32",
            Self::Cyan => "36",
            Self::Yellow => "33",
            Self::Red => "31",
            Self::Detail => "90",
            Self::TableHeader => "3;35",
        };
        format!("\x1b[{code}m{text}\x1b[0m")
    }
}

pub(crate) fn color_enabled(terminal: bool) -> bool {
    terminal
        && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
        && std::env::var_os("TERM").is_none_or(|value| value != "dumb")
}

#[cfg(windows)]
fn enable_windows_ansi(console: io::Result<winapi_util::console::Console>) -> bool {
    console
        .and_then(|mut console| console.set_virtual_terminal_processing(true))
        .is_ok()
}

pub(crate) fn stdout_color_enabled() -> bool {
    let color = color_enabled(io::stdout().is_terminal());
    #[cfg(windows)]
    let color = color && enable_windows_ansi(winapi_util::console::Console::stdout());
    color
}

pub(crate) fn stderr_color_enabled() -> bool {
    let color = color_enabled(io::stderr().is_terminal());
    #[cfg(windows)]
    let color = color && enable_windows_ansi(winapi_util::console::Console::stderr());
    color
}

fn format_prefix(symbol: Symbol, color: bool) -> String {
    // All symbols used here occupy one terminal column; the empty field occupies two.
    let (glyph, style) = match symbol {
        Symbol::None => return " ".repeat(SYMBOL_WIDTH + 1),
        Symbol::Success => ("✔", Style::Green),
        Symbol::Info => ("○", Style::Cyan),
        Symbol::Warning => ("⚠", Style::Yellow),
        Symbol::Error => ("✘", Style::Red),
    };
    let field = format!("{glyph:<SYMBOL_WIDTH$}");
    format!("{} ", style.paint(&field, color))
}

pub(crate) fn format_lines(symbol: Symbol, message: &str, color: bool) -> String {
    let mut output = String::new();
    for (index, line) in message.split_inclusive('\n').enumerate() {
        let symbol = if index == 0 { symbol } else { Symbol::None };
        output.push_str(&format_prefix(symbol, color));
        output.push_str(line);
    }
    output
}

pub(crate) fn print_stdout(symbol: Symbol, message: &str) {
    print!("{}", format_lines(symbol, message, stdout_color_enabled()));
}

pub(crate) fn message_lines(
    symbol: Symbol,
    summary: &str,
    details: &[&str],
    hints: &[&str],
    color: bool,
) -> String {
    let mut output = format_lines(symbol, &format!("{summary}\n"), color);
    for line in details.iter().flat_map(|detail| detail.lines()) {
        let text = Style::Detail.paint(line, color);
        output.push_str(&format_lines(Symbol::None, &format!("{text}\n"), color));
    }
    if !hints.is_empty() {
        output.push('\n');
        for hint in hints {
            output.push_str(&format_lines(Symbol::None, &format!("{hint}\n"), color));
        }
    }
    output
}

pub(crate) fn write_message(
    writer: &mut (impl Write + ?Sized),
    symbol: Symbol,
    message: &str,
    color: bool,
) -> io::Result<()> {
    writer.write_all(format_lines(symbol, message, color).as_bytes())
}

pub(crate) fn write_plain_line(
    writer: &mut (impl Write + ?Sized),
    message: &str,
) -> io::Result<()> {
    write_message(writer, Symbol::None, &format!("{message}\n"), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_and_empty_fields_reserve_the_same_columns() {
        for (symbol, expected) in [
            (Symbol::None, "   message\n"),
            (Symbol::Success, "✔  message\n"),
            (Symbol::Info, "○  message\n"),
            (Symbol::Warning, "⚠  message\n"),
            (Symbol::Error, "✘  message\n"),
        ] {
            assert_eq!(format_lines(symbol, "message\n", false), expected);
        }
    }

    #[test]
    fn message_sections_align_and_separate_hints_once() {
        for color in [false, true] {
            let command = Style::Cyan.paint("verslot setup", color);
            let message = message_lines(
                Symbol::Warning,
                "Cleanup pending",
                &["Access denied\nC:\\shims"],
                &["Check permissions.", &format!("Run {command}.")],
                color,
            );
            let expected = if color {
                concat!(
                    "\x1b[33m⚠ \x1b[0m Cleanup pending\n",
                    "   \x1b[90mAccess denied\x1b[0m\n   \x1b[90mC:\\shims\x1b[0m\n\n",
                    "   Check permissions.\n   Run \x1b[36mverslot setup\x1b[0m.\n"
                )
            } else {
                "⚠  Cleanup pending\n   Access denied\n   C:\\shims\n\n   Check permissions.\n   Run verslot setup.\n"
            };
            assert_eq!(message, expected);
        }
    }

    #[test]
    fn continuation_and_blank_lines_keep_their_original_content() {
        assert_eq!(
            format_lines(
                Symbol::Error,
                "error: failed\n  cause\n\nRun next.\n",
                false
            ),
            "✘  error: failed\n     cause\n   \n   Run next.\n"
        );
    }

    #[test]
    fn empty_output_stays_empty() {
        assert_eq!(format_lines(Symbol::None, "", false), "");
    }

    #[test]
    fn explicitly_written_blank_lines_reserve_the_empty_symbol_field() {
        let mut output = Vec::new();
        write_plain_line(&mut output, "").unwrap();
        assert_eq!(output, b"   \n");
    }

    #[test]
    fn formatting_preserves_unicode_ansi_and_missing_final_newlines() {
        assert_eq!(
            format_lines(Symbol::None, "\x1b[36mnode\x1b[0m  版本", false),
            "   \x1b[36mnode\x1b[0m  版本"
        );
    }

    #[test]
    fn colors_do_not_change_prefix_padding() {
        assert_eq!(
            format_lines(Symbol::Success, "Installed node@22.0.0\n", true),
            "\x1b[32m✔ \x1b[0m Installed node@22.0.0\n"
        );
        assert_eq!(format_lines(Symbol::None, "plain\n", true), "   plain\n");
    }

    #[cfg(windows)]
    #[test]
    fn unavailable_windows_console_disables_ansi() {
        assert!(!enable_windows_ansi(Err(io::Error::other("no console"))));
    }
}
