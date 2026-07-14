use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::config::{ApprovalPolicy, Config};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Read,
    NetworkRead,
    SensitiveRead,
    SideEffect,
    Unknown,
}

impl Risk {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "read" => Self::Read,
            "network_read" => Self::NetworkRead,
            "sensitive_read" => Self::SensitiveRead,
            "side_effect" => Self::SideEffect,
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RunMode {
    Chat,
    #[default]
    Assist,
    Act,
}

impl RunMode {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "chat" | "answer" | "qa" => Self::Chat,
            "act" | "agent" | "tool" | "tools" => Self::Act,
            _ => Self::Assist,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Assist => "assist",
            Self::Act => "act",
        }
    }

    pub fn exposes(self, risk: Risk) -> bool {
        match self {
            Self::Chat => false,
            Self::Assist => matches!(risk, Risk::Read | Risk::NetworkRead | Risk::SensitiveRead),
            Self::Act => true,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyDecision {
    pub tool_name: String,
    pub risk: Risk,
    pub allowed_in_mode: bool,
    pub requires_approval: bool,
    pub reason: String,
}

pub fn evaluate(
    tool_name: &str,
    declared_risk: Risk,
    arguments: &Value,
    mode: RunMode,
    config: &Config,
) -> PolicyDecision {
    if !mode.exposes(declared_risk) {
        return PolicyDecision {
            tool_name: tool_name.to_string(),
            risk: declared_risk,
            allowed_in_mode: false,
            requires_approval: false,
            reason: format!(
                "{} mode does not expose {} tools",
                mode.as_str(),
                risk_name(declared_risk)
            ),
        };
    }
    let (mut requires_approval, mut reason) = match declared_risk {
        Risk::Read => (false, "read-only operation".to_string()),
        Risk::NetworkRead => (
            config.network_read_approval_required,
            "public network read".to_string(),
        ),
        Risk::SensitiveRead => (true, "operation reads sensitive user data".to_string()),
        Risk::SideEffect => (
            true,
            "operation changes local or external state".to_string(),
        ),
        Risk::Unknown => (true, "tool risk is unknown".to_string()),
    };
    if tool_name == "run_command" {
        let command = arguments
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let classification = classify_shell(command);
        requires_approval = classification.0;
        reason = classification.1;
    } else if tool_name == "read_file" {
        let path = arguments
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if sensitive_path(path) {
            requires_approval = true;
            reason = "path looks credential- or secret-bearing".to_string();
        }
    } else if tool_name == "read_web_page" {
        let url = arguments
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if private_url(url) {
            requires_approval = true;
            reason = "URL targets a local or private host".to_string();
        }
    }
    PolicyDecision {
        tool_name: tool_name.to_string(),
        risk: declared_risk,
        allowed_in_mode: true,
        requires_approval,
        reason,
    }
}

pub fn approval_outcome(policy: ApprovalPolicy, decision: &PolicyDecision) -> ApprovalOutcome {
    if !decision.allowed_in_mode {
        return ApprovalOutcome::Deny;
    }
    if !decision.requires_approval {
        return ApprovalOutcome::Allow;
    }
    match policy {
        ApprovalPolicy::Deny => ApprovalOutcome::Deny,
        // auto_read never silently approves sensitive reads, side effects, or unknown tools.
        ApprovalPolicy::AutoRead | ApprovalPolicy::OnRequest => ApprovalOutcome::Prompt,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApprovalOutcome {
    Allow,
    Prompt,
    Deny,
}

fn classify_shell(command: &str) -> (bool, String) {
    if command.trim().is_empty() {
        return (true, "empty shell command".to_string());
    }
    if ["&&", "||", ";", "|", "`", "$(", ">", "<", "&", "\n", "\r"]
        .iter()
        .any(|token| command.contains(token))
    {
        return (true, "compound or redirected shell command".to_string());
    }
    let Ok(tokens) = shell_words::split(command) else {
        return (true, "shell command could not be parsed".to_string());
    };
    let Some(executable) = tokens
        .first()
        .and_then(|value| Path::new(value).file_name())
        .and_then(|value| value.to_str())
    else {
        return (true, "shell executable is missing".to_string());
    };
    let reads: HashSet<&str> = [
        "awk", "cat", "date", "df", "du", "file", "find", "free", "grep", "head", "id", "ls", "nl",
        "pgrep", "ps", "pwd", "rg", "sed", "stat", "tail", "test", "true", "uname", "uptime", "wc",
        "which", "whoami",
    ]
    .into_iter()
    .collect();
    if executable == "git" {
        let subcommand = tokens
            .iter()
            .skip(1)
            .find(|value| !value.starts_with('-'))
            .map(String::as_str)
            .unwrap_or_default();
        return if [
            "branch",
            "diff",
            "grep",
            "log",
            "ls-files",
            "rev-parse",
            "show",
            "status",
        ]
        .contains(&subcommand)
        {
            (false, "read-only git command".to_string())
        } else {
            (
                true,
                "git subcommand is not classified as read-only".to_string(),
            )
        };
    }
    if reads.contains(executable) && !tokens.iter().skip(1).any(|token| sensitive_path(token)) {
        (false, format!("read-only shell command: {executable}"))
    } else {
        (
            true,
            format!("shell command is not classified as read-only: {executable}"),
        )
    }
}

fn sensitive_path(path: &str) -> bool {
    if path.trim().is_empty() {
        return true;
    }
    let lower = path.to_ascii_lowercase();
    let name = Path::new(&lower)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    [
        ".env",
        ".env.local",
        ".netrc",
        "credentials",
        "id_rsa",
        "id_ed25519",
        "authorized_keys",
    ]
    .contains(&name)
        || [
            "/.ssh/",
            "/.aws/",
            "/.gnupg/",
            "/.kube/",
            "/.docker/",
            "/.config/openai/",
        ]
        .iter()
        .any(|part| lower.contains(part))
}

fn private_url(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return true;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return true;
    }
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    if matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return true;
    }
    host.parse::<std::net::IpAddr>()
        .map(|ip| match ip {
            std::net::IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
            std::net::IpAddr::V6(ip) => {
                ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
            }
        })
        .unwrap_or(false)
}

fn risk_name(risk: Risk) -> &'static str {
    match risk {
        Risk::Read => "read",
        Risk::NetworkRead => "network-read",
        Risk::SensitiveRead => "sensitive-read",
        Risk::SideEffect => "side-effect",
        Risk::Unknown => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn blocks_command_injection_with_background_or_newlines() {
        let config = Config::default();
        for bad_command in [
            "ls -la & echo hacked",
            "ls -la \n echo hacked",
            "ls -la \r echo hacked",
        ] {
            assert!(
                evaluate(
                    "run_command",
                    Risk::Unknown,
                    &json!({"command": bad_command}),
                    RunMode::Act,
                    &config
                )
                .requires_approval
            );
        }
    }

    #[test]
    fn covers_modes_risks_and_non_permissive_auto_read() {
        let config = Config::default();
        for risk in [
            Risk::Read,
            Risk::NetworkRead,
            Risk::SensitiveRead,
            Risk::SideEffect,
            Risk::Unknown,
        ] {
            assert!(!RunMode::Chat.exposes(risk));
        }
        assert!(!RunMode::Assist.exposes(Risk::SideEffect));
        assert!(RunMode::Assist.exposes(Risk::SensitiveRead));
        let sensitive = evaluate(
            "get_clipboard",
            Risk::SensitiveRead,
            &json!({}),
            RunMode::Assist,
            &config,
        );
        assert_eq!(
            approval_outcome(ApprovalPolicy::AutoRead, &sensitive),
            ApprovalOutcome::Prompt
        );
        let unknown = evaluate("mcp__x", Risk::Unknown, &json!({}), RunMode::Act, &config);
        assert_eq!(
            approval_outcome(ApprovalPolicy::AutoRead, &unknown),
            ApprovalOutcome::Prompt
        );
        assert_eq!(
            approval_outcome(ApprovalPolicy::Deny, &unknown),
            ApprovalOutcome::Deny
        );
    }

    #[test]
    fn classifies_shell_paths_and_private_network_reads() {
        let config = Config::default();
        assert!(
            !evaluate(
                "run_command",
                Risk::Unknown,
                &json!({"command":"git status --short"}),
                RunMode::Act,
                &config
            )
            .requires_approval
        );
        assert!(
            evaluate(
                "run_command",
                Risk::Unknown,
                &json!({"command":"cat ~/.ssh/id_rsa"}),
                RunMode::Act,
                &config
            )
            .requires_approval
        );
        assert!(
            evaluate(
                "read_web_page",
                Risk::NetworkRead,
                &json!({"url":"http://127.0.0.1/admin"}),
                RunMode::Assist,
                &config
            )
            .requires_approval
        );
        assert!(
            evaluate(
                "read_file",
                Risk::Read,
                &json!({"path":"~/.env"}),
                RunMode::Assist,
                &config
            )
            .requires_approval
        );
        let network_config = Config {
            network_read_approval_required: true,
            ..Config::default()
        };
        assert!(
            evaluate(
                "web_search",
                Risk::NetworkRead,
                &json!({"query":"current Rust release"}),
                RunMode::Assist,
                &network_config
            )
            .requires_approval
        );
    }
}
