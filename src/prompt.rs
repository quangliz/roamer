use std::io::{self, IsTerminal, Write};
use std::time::Duration;

use anyhow::Result;
use clap::ValueEnum;
use serde_json::Value;

use crate::policy::{PolicyDecision, RunMode};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
pub enum InputBackend {
    #[default]
    Auto,
    #[value(alias = "gtk", alias = "qt")]
    X11,
    Cli,
}

#[derive(Clone, Debug)]
pub struct PromptOptions {
    pub backend: InputBackend,
    pub choose_mode: bool,
    pub initial_mode: RunMode,
    pub placeholder: String,
    pub password: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PromptAnswer {
    pub text: String,
    pub mode: RunMode,
}

#[derive(Clone, Debug)]
pub struct InputState {
    pub text: String,
    pub mode: RunMode,
    pub password: bool,
    pub submitted: bool,
    pub cancelled: bool,
}

impl InputState {
    pub fn new(mode: RunMode, password: bool) -> Self {
        Self {
            text: String::new(),
            mode,
            password,
            submitted: false,
            cancelled: false,
        }
    }

    pub fn submit(&mut self, text: &str, mode: RunMode) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        self.text = text.to_string();
        self.mode = mode;
        self.submitted = true;
        self.cancelled = false;
        true
    }

    pub fn cancel(&mut self) {
        self.cancelled = true;
        self.submitted = false;
    }
}

pub fn collect(options: &PromptOptions) -> Result<Option<PromptAnswer>> {
    match options.backend {
        InputBackend::Cli => collect_cli(options),
        InputBackend::X11 => crate::x11_prompt::collect(options),
        InputBackend::Auto => match crate::x11_prompt::collect(options) {
            Ok(answer) => Ok(answer),
            Err(error) => {
                eprintln!(
                    "roamer: X11 input unavailable ({error}); falling back to terminal input"
                );
                collect_cli(options)
            }
        },
    }
}

pub fn collect_secret(backend: InputBackend, prompt: &str) -> Result<Option<String>> {
    let options = PromptOptions {
        backend,
        choose_mode: false,
        initial_mode: RunMode::Assist,
        placeholder: prompt.to_string(),
        password: true,
    };
    Ok(collect(&options)?.map(|answer| answer.text))
}

#[derive(Clone, Debug)]
pub struct ApprovalRequest {
    pub decision: PolicyDecision,
    pub arguments: Value,
    pub timeout: Duration,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApprovalResult {
    pub approved: bool,
    pub source: String,
}

pub trait ApprovalProvider: Send + Sync {
    fn request(&self, request: &ApprovalRequest) -> ApprovalResult;
}

#[derive(Clone, Debug)]
pub struct InteractiveApproval {
    pub backend: InputBackend,
}

impl ApprovalProvider for InteractiveApproval {
    fn request(&self, request: &ApprovalRequest) -> ApprovalResult {
        if matches!(self.backend, InputBackend::X11 | InputBackend::Auto) {
            match crate::x11_prompt::approve(request) {
                Ok(approved) => {
                    return ApprovalResult {
                        approved,
                        source: "x11".to_string(),
                    };
                }
                Err(error) if self.backend == InputBackend::X11 => {
                    return ApprovalResult {
                        approved: false,
                        source: format!("x11_error:{error}"),
                    };
                }
                Err(_) => {}
            }
        }
        terminal_approval(request)
    }
}

fn terminal_approval(request: &ApprovalRequest) -> ApprovalResult {
    if io::stdin().is_terminal() {
        let preview =
            serde_json::to_string_pretty(&request.arguments).unwrap_or_else(|_| "{}".to_string());
        eprintln!(
            "\nRoamer tool approval\nTool: {}\nRisk: {:?}\nReason: {}\nArguments:\n{}",
            request.decision.tool_name, request.decision.risk, request.decision.reason, preview
        );
        eprint!("Approve? [y/N] ");
        let _ = io::stderr().flush();
        let mut answer = String::new();
        let approved = io::stdin().read_line(&mut answer).is_ok()
            && matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes");
        ApprovalResult {
            approved,
            source: "tty".to_string(),
        }
    } else {
        ApprovalResult {
            approved: false,
            source: "no_interactive_approval".to_string(),
        }
    }
}

fn collect_cli(options: &PromptOptions) -> Result<Option<PromptAnswer>> {
    if io::stdin().is_terminal() {
        eprint!("{}: ", options.placeholder);
        io::stderr().flush()?;
    }
    let text = if options.password && io::stdin().is_terminal() {
        read_password_line()?
    } else {
        let mut text = String::new();
        if io::stdin().read_line(&mut text)? == 0 {
            return Ok(None);
        }
        text
    };
    let text = text.trim().to_string();
    if text.is_empty() {
        return Ok(None);
    }
    let mode = if options.choose_mode && !options.password && io::stdin().is_terminal() {
        eprint!(
            "mode [chat/assist/act] ({}): ",
            options.initial_mode.as_str()
        );
        io::stderr().flush()?;
        let mut value = String::new();
        io::stdin().read_line(&mut value)?;
        if value.trim().is_empty() {
            options.initial_mode
        } else {
            RunMode::parse(&value)
        }
    } else {
        options.initial_mode
    };
    Ok(Some(PromptAnswer { text, mode }))
}

fn read_password_line() -> Result<String> {
    use nix::sys::termios::{LocalFlags, SetArg, tcgetattr, tcsetattr};
    let stdin = io::stdin();
    let original = tcgetattr(&stdin)?;
    let mut hidden = original.clone();
    hidden.local_flags.remove(LocalFlags::ECHO);
    tcsetattr(&stdin, SetArg::TCSANOW, &hidden)?;
    let mut text = String::new();
    let read_result = stdin.read_line(&mut text);
    let _ = tcsetattr(&stdin, SetArg::TCSANOW, &original);
    eprintln!();
    read_result?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_state_separates_presentation_from_submit_cancel_logic() {
        let mut state = InputState::new(RunMode::Assist, true);
        assert!(!state.submit("  ", RunMode::Act));
        assert!(state.submit(" hello ", RunMode::Act));
        assert_eq!(state.text, "hello");
        assert_eq!(state.mode, RunMode::Act);
        assert!(state.password);
        state.cancel();
        assert!(state.cancelled);
        assert!(!state.submitted);
    }

    #[test]
    fn legacy_gtk_backend_name_routes_to_native_x11() {
        assert_eq!(
            InputBackend::from_str("gtk", true).unwrap(),
            InputBackend::X11
        );
        assert_eq!(
            InputBackend::from_str("x11", true).unwrap(),
            InputBackend::X11
        );
    }
}
