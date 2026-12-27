//! Launch a user-typed command from Run new task.
//!
//! Parsing stays free of a shell: quotes group tokens, and the first token is
//! the program. Windows uses `ShellExecuteW` so PATH and App Paths resolve;
//! other hosts spawn with [`std::process::Command`]. The child is not waited on.

use crate::services::ServiceActionOutcome;

#[cfg(windows)]
mod windows;

/// Program plus arguments parsed from one Run new task line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunCommand {
    pub program: String,
    pub args: Vec<String>,
}

/// Split a Run new task line into a program and arguments.
///
/// Empty input and an unclosed quote are errors. Control characters are
/// rejected so a pasted command cannot hide extra tokens.
pub fn parse_run_command(line: &str) -> Result<RunCommand, String> {
    if line.chars().any(|c| c.is_control()) {
        return Err("The command contains a control character.".into());
    }
    let tokens = split_command_line(line)?;
    let Some((program, args)) = tokens.split_first() else {
        return Err("Type a command to run.".into());
    };
    if program.is_empty() {
        return Err("Type a command to run.".into());
    }
    Ok(RunCommand { program: program.clone(), args: args.to_vec() })
}

fn split_command_line(line: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quote = false;
    let mut saw_token = false;
    for ch in line.chars() {
        match ch {
            '"' => {
                in_quote = !in_quote;
                saw_token = true;
            }
            c if c.is_whitespace() && !in_quote => {
                if saw_token {
                    tokens.push(std::mem::take(&mut current));
                    saw_token = false;
                }
            }
            c => {
                current.push(c);
                saw_token = true;
            }
        }
    }
    if in_quote {
        return Err("The command has an unclosed quote.".into());
    }
    if saw_token {
        tokens.push(current);
    }
    Ok(tokens)
}

/// Spawn `line` without waiting. Failures are returned for a toast.
pub fn spawn_run_command(line: &str) -> ServiceActionOutcome {
    let parsed = match parse_run_command(line) {
        Ok(parsed) => parsed,
        Err(_) => return ServiceActionOutcome::Failed,
    };
    match spawn_parsed(&parsed) {
        Ok(()) => ServiceActionOutcome::Ok,
        Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => ServiceActionOutcome::ElevationRequired,
        Err(_) => ServiceActionOutcome::Failed,
    }
}

fn spawn_parsed(command: &RunCommand) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        windows::shell_execute(&command.program, &command.args)
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new(&command.program).args(&command.args).spawn().map(|_| ())
    }
}

/// Display name for a successful Mock row: file stem of the program token.
pub fn run_command_name(program: &str) -> String {
    std::path::Path::new(program)
        .file_stem()
        .or_else(|| std::path::Path::new(program).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| program.to_string())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn parse_splits_program_and_args() {
        let parsed = parse_run_command("  notepad.exe  readme.txt ").expect("parse");
        assert_eq!(parsed.program, "notepad.exe");
        assert_eq!(parsed.args, vec!["readme.txt"]);
    }

    #[test]
    fn parse_keeps_quoted_paths() {
        let parsed = parse_run_command(r#""C:\Program Files\App\app.exe" --flag"#).expect("parse");
        assert_eq!(parsed.program, r"C:\Program Files\App\app.exe");
        assert_eq!(parsed.args, vec!["--flag"]);
    }

    #[test]
    fn parse_rejects_empty_unclosed_and_control() {
        assert!(parse_run_command("   ").is_err());
        assert!(parse_run_command("\"notepad").is_err());
        assert!(parse_run_command("note\npad").is_err());
    }

    #[test]
    fn run_command_name_uses_file_stem() {
        assert_eq!(run_command_name("/usr/bin/sleep"), "sleep");
        assert_eq!(run_command_name("notepad.exe"), "notepad");
    }

    #[cfg(not(windows))]
    #[test]
    fn spawn_missing_program_fails() {
        assert_eq!(spawn_run_command("rektor-missing-run-task-bin"), ServiceActionOutcome::Failed);
    }

    #[cfg(not(windows))]
    #[test]
    fn spawn_true_succeeds() {
        assert_eq!(spawn_run_command("/bin/true"), ServiceActionOutcome::Ok);
    }
}
