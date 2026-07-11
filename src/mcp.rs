use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use rmcp::model::CallToolRequestParams;
use rmcp::transport::TokioChildProcess;
use rmcp::{ServiceExt, model::Tool};
use serde_json::{Map, Value};
use tokio::process::Command;

use crate::config::{ApprovalPolicy, Config, McpServerConfig};
use crate::policy::Risk;

#[derive(Clone, Debug)]
pub struct McpTool {
    pub server: String,
    pub original_name: String,
    pub model_name: String,
    pub title: Option<String>,
    pub description: String,
    pub input_schema: Value,
    pub risk: Risk,
    pub approval: ApprovalPolicy,
}

pub async fn discover(config: &Config) -> Vec<Result<McpTool>> {
    let mut results = Vec::new();
    let mut used_names = HashSet::new();
    for (server_name, server) in &config.mcp_servers {
        if !server.enabled {
            continue;
        }
        match list_server_tools(server_name, server).await {
            Ok(tools) => {
                for tool in tools {
                    if !tool_enabled(server, tool.name.as_ref()) {
                        continue;
                    }
                    let base = sanitize_model_name(&format!("mcp__{server_name}__{}", tool.name));
                    let model_name = unique_name(base, &mut used_names);
                    let policy = server.tools.get(tool.name.as_ref());
                    let risk = policy
                        .map(|policy| Risk::parse(&policy.risk))
                        .filter(|risk| *risk != Risk::Unknown)
                        .unwrap_or_else(|| Risk::parse(&server.default_tool_risk));
                    let approval = policy
                        .and_then(|policy| policy.approval)
                        .unwrap_or(server.default_tools_approval);
                    results.push(Ok(McpTool {
                        server: server_name.clone(),
                        original_name: tool.name.to_string(),
                        model_name,
                        title: tool.title,
                        description: tool.description.map(Cow::into_owned).unwrap_or_default(),
                        input_schema: Value::Object((*tool.input_schema).clone()),
                        risk,
                        approval,
                    }));
                }
            }
            Err(error) => results.push(Err(error.context(format!("MCP server {server_name}")))),
        }
    }
    results
}

pub async fn list(config: &Config, selected: Option<&str>) -> Result<String> {
    if config.mcp_servers.is_empty() {
        return Ok("No MCP servers configured.".to_string());
    }
    if let Some(name) = selected
        && !config.mcp_servers.contains_key(name)
    {
        return Err(anyhow!("MCP server is not configured: {name}"));
    }
    let mut lines = Vec::new();
    for (name, server) in &config.mcp_servers {
        if selected.is_some_and(|selected| selected != name) {
            continue;
        }
        if !server.enabled {
            lines.push(format!("[{name}] disabled"));
            continue;
        }
        if server.url.as_deref().is_some_and(|url| !url.is_empty()) {
            lines.push(format!(
                "[{name}] Error: streamable HTTP MCP is out of scope; configure a stdio command"
            ));
            continue;
        }
        match list_server_tools(name, server).await {
            Ok(tools) if tools.is_empty() => {
                lines.push(format!("[{name}] No enabled tools exposed."))
            }
            Ok(tools) => {
                for tool in tools
                    .into_iter()
                    .filter(|tool| tool_enabled(server, tool.name.as_ref()))
                {
                    lines.push(format!(
                        "[{name}] {}: {}",
                        tool.name,
                        tool.description.as_deref().unwrap_or_default()
                    ));
                }
            }
            Err(error) => lines.push(format!("[{name}] Error: {error:#}")),
        }
    }
    Ok(lines.join("\n"))
}

pub async fn call(config: &Config, tool: &McpTool, arguments: Map<String, Value>) -> Result<Value> {
    let server = config
        .mcp_servers
        .get(&tool.server)
        .ok_or_else(|| anyhow!("MCP server is no longer configured"))?;
    if !tool_enabled(server, &tool.original_name) {
        return Err(anyhow!("MCP tool is disabled by current config"));
    }
    if server.url.as_deref().is_some_and(|url| !url.is_empty()) {
        return Err(anyhow!("streamable HTTP MCP is out of scope"));
    }
    let transport = child_transport(server)?;
    let mut client = tokio::time::timeout(
        Duration::from_secs(server.startup_timeout_seconds),
        ().serve(transport),
    )
    .await
    .context("MCP initialization timed out")??;
    let params = CallToolRequestParams::new(tool.original_name.clone()).with_arguments(arguments);
    let result = tokio::time::timeout(
        Duration::from_secs(server.tool_timeout_seconds),
        client.call_tool(params),
    )
    .await
    .context("MCP tool call timed out")??;
    let value = serde_json::to_value(result)?;
    let _ = client.close_with_timeout(Duration::from_secs(2)).await;
    Ok(value)
}

async fn list_server_tools(_name: &str, server: &McpServerConfig) -> Result<Vec<Tool>> {
    if server.url.as_deref().is_some_and(|url| !url.is_empty()) {
        return Err(anyhow!("streamable HTTP MCP is out of scope"));
    }
    let transport = child_transport(server)?;
    let mut client = tokio::time::timeout(
        Duration::from_secs(server.startup_timeout_seconds),
        ().serve(transport),
    )
    .await
    .context("MCP initialization timed out")??;
    let result = tokio::time::timeout(
        Duration::from_secs(server.tool_timeout_seconds),
        client.list_all_tools(),
    )
    .await
    .context("MCP tools/list timed out")??;
    let _ = client.close_with_timeout(Duration::from_secs(2)).await;
    Ok(result)
}

fn child_transport(server: &McpServerConfig) -> Result<TokioChildProcess> {
    if server.command.trim().is_empty() {
        return Err(anyhow!("stdio command is empty"));
    }
    let mut command = Command::new(&server.command);
    command
        .args(&server.args)
        .envs(&server.env)
        .kill_on_drop(true);
    if let Some(cwd) = &server.cwd {
        command.current_dir(cwd);
    }
    TokioChildProcess::new(command).context("spawn MCP stdio server")
}

fn tool_enabled(server: &McpServerConfig, name: &str) -> bool {
    (server.enabled_tools.is_empty() || server.enabled_tools.iter().any(|item| item == name))
        && !server.disabled_tools.iter().any(|item| item == name)
}

fn sanitize_model_name(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '_' | '-') {
            result.push(character);
        } else {
            result.push('_');
        }
    }
    if result.len() <= 64 {
        return result;
    }
    let hash = fnv1a(result.as_bytes());
    format!("{}_{hash:08x}", &result[..55])
}

fn unique_name(base: String, used: &mut HashSet<String>) -> String {
    if used.insert(base.clone()) {
        return base;
    }
    for sequence in 2usize.. {
        let suffix = format!("_{sequence}");
        let keep = 64usize.saturating_sub(suffix.len());
        let candidate = format!("{}{}", &base[..base.len().min(keep)], suffix);
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
    unreachable!("unbounded MCP name sequence")
}

fn fnv1a(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c9dc5u32, |hash, byte| {
        (hash ^ *byte as u32).wrapping_mul(0x01000193)
    })
}

pub fn index(catalog: impl IntoIterator<Item = McpTool>) -> BTreeMap<String, McpTool> {
    catalog
        .into_iter()
        .map(|tool| (tool.model_name.clone(), tool))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_and_bounds_openai_function_names() {
        let name = sanitize_model_name(&format!("mcp__server name__{}", "x".repeat(100)));
        assert!(name.len() <= 64);
        assert!(
            name.chars().all(
                |character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-')
            )
        );
    }

    #[test]
    fn gives_every_colliding_sanitized_name_a_unique_suffix() {
        let mut used = HashSet::new();
        let names = (0..3)
            .map(|_| unique_name("mcp__same_name".to_string(), &mut used))
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            ["mcp__same_name", "mcp__same_name_2", "mcp__same_name_3"]
        );
    }
}
