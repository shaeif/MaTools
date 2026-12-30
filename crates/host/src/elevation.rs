//! Changes that need administrator rights, for a MaTools that runs without
//! its service (the Microsoft Store version, ADR 0007).
//!
//! There, each change is a short script for Windows' own PowerShell, which
//! Windows runs as administrator after asking the user (UAC). A change that
//! takes several steps is one script, so the user is asked once.
//!
//! A script calls .NET, COM and programs in System32. A cmdlet only after
//! [`WINDOWS_MODULES`], so no PowerShell module from a folder the user can
//! write to is loaded with administrator rights. Values go in only through [`quote`] or as numbers.

use std::io;

/// Said by the error for a prompt the user answered No to. The service
/// turns it into the error code `permission_declined`.
pub const DECLINED: &str = "the Windows permission prompt was declined";

/// Has PowerShell load modules only from Windows' own folder.
pub const WINDOWS_MODULES: &str = "$env:PSModulePath=$PSHOME+'\\Modules'";

/// Exit codes from here up say which step failed (`FIRST_STEP` + its index).
const FIRST_STEP: u32 = 100;

/// Windows' limit for the arguments of a program it is asked to open,
/// with some room to spare.
const LONGEST: usize = 30_000;

/// The steps of one change, carried out in order until one fails.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Script {
    steps: Vec<(String, String)>,
}

impl Script {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Adds a step: `what` names it in errors, `code` is its PowerShell.
    pub fn step(&mut self, what: impl Into<String>, code: impl Into<String>) -> &mut Self {
        self.steps.push((what.into(), code.into()));
        self
    }

    /// Adds a step that runs a System32 program and needs it to succeed.
    pub fn run(&mut self, program: &str, arguments: &[impl AsRef<str>]) -> &mut Self {
        let arguments: Vec<&str> = arguments.iter().map(AsRef::as_ref).collect();
        let what = format!("{program} {}", arguments.join(" "));
        let code = format!(
            "$o=& {} {}; if($LASTEXITCODE -ne 0){{throw 'failed'}}",
            system_program(program),
            arguments
                .iter()
                .map(|a| quote(a))
                .collect::<Vec<_>>()
                .join(" ")
        );
        self.step(what, code)
    }

    /// The whole script as PowerShell source.
    pub fn source(&self) -> String {
        let mut source = String::from("$ErrorActionPreference='Stop';$step=0;try{");
        for (index, (_, code)) in self.steps.iter().enumerate() {
            source.push_str(&format!("$step={index};{code};"));
        }
        source.push_str(&format!("}}catch{{exit ({FIRST_STEP}+$step)}};exit 0"));
        source
    }

    /// The arguments that have `powershell.exe` run this script.
    pub fn arguments(&self) -> io::Result<String> {
        let arguments = format!(
            "-NoLogo -NoProfile -NonInteractive -Command {}",
            argument(&self.source())
        );
        if arguments.encode_utf16().count() > LONGEST {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the change is too long to carry out in one go",
            ));
        }
        Ok(arguments)
    }

    /// What the exit code of a finished script amounts to.
    pub fn outcome(&self, code: u32) -> io::Result<()> {
        if code == 0 {
            return Ok(());
        }
        let step = code
            .checked_sub(FIRST_STEP)
            .and_then(|index| self.steps.get(index as usize));
        Err(io::Error::other(match step {
            Some((what, _)) => format!("Windows did not carry out: {what}"),
            None => format!("Windows PowerShell ended with code {code}"),
        }))
    }
}

/// The error for a prompt answered with No.
pub fn declined() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, DECLINED)
}

/// Whether this is the error for a prompt answered with No, so nothing was
/// changed.
pub fn was_declined(error: &io::Error) -> bool {
    error.to_string().contains(DECLINED)
}

/// A System32 program by its full path, as a PowerShell expression.
pub fn system_program(name: &str) -> String {
    format!(
        "([Environment]::SystemDirectory+{})",
        quote(&format!(r"\{name}.exe"))
    )
}

/// `text` as a PowerShell string that stands for exactly that text.
/// PowerShell also takes the typographic single quotes as quotes, so those
/// are doubled too.
pub fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('\'');
    for c in text.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            quoted.push(c);
        }
        quoted.push(c);
    }
    quoted.push('\'');
    quoted
}

/// `text` as one command-line argument, by the rules Windows programs
/// split their command line with.
pub(crate) fn argument(text: &str) -> String {
    let mut argument = String::with_capacity(text.len() + 2);
    argument.push('"');
    let mut backslashes = 0;
    for c in text.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                argument.push_str(&"\\".repeat(backslashes * 2 + 1));
                argument.push('"');
                backslashes = 0;
            }
            _ => {
                argument.push_str(&"\\".repeat(backslashes));
                argument.push(c);
                backslashes = 0;
            }
        }
    }
    argument.push_str(&"\\".repeat(backslashes * 2));
    argument.push('"');
    argument
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_cannot_end_its_quotes() {
        assert_eq!(quote("Web test"), "'Web test'");
        assert_eq!(quote("x'; bad"), "'x''; bad'");
        assert_eq!(quote("x\u{2019}; bad"), "'x\u{2019}\u{2019}; bad'");
        assert_eq!(quote("$(bad) `n"), "'$(bad) `n'");
    }

    #[test]
    fn the_script_reaches_powershell_as_one_argument() {
        assert_eq!(argument(r#"a "b" c\"#), r#""a \"b\" c\\""#);
        assert_eq!(argument(r#"C:\x\"y"#), r#""C:\x\\\"y""#);
    }

    #[test]
    fn a_failure_names_the_step_that_failed() {
        let mut script = Script::new();
        script
            .run("netsh", &["winsock", "reset"])
            .step("second", "x");

        assert!(script.outcome(0).is_ok());
        let first = script.outcome(100).unwrap_err().to_string();
        assert!(first.contains("netsh winsock reset"), "{first}");
        assert!(
            script
                .outcome(101)
                .unwrap_err()
                .to_string()
                .contains("second")
        );
        assert!(
            script
                .outcome(1)
                .unwrap_err()
                .to_string()
                .contains("code 1")
        );
    }

    #[test]
    fn a_change_too_long_for_windows_is_refused_before_asking() {
        let mut script = Script::new();
        script.step("long", "x".repeat(LONGEST));
        assert!(script.arguments().is_err());
    }
}
