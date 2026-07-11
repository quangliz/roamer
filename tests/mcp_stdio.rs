use std::collections::BTreeMap;
use std::path::PathBuf;

use roamer::config::{Config, McpServerConfig, McpToolConfig};
use roamer::policy::Risk;
use serde_json::{Map, json};

fn config(mode: &str) -> Config {
    let mut config = Config::default();
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_mcp.sh");
    let mut server = McpServerConfig {
        command: "bash".to_string(),
        args: vec![fixture.to_string_lossy().to_string(), mode.to_string()],
        startup_timeout_seconds: 2,
        tool_timeout_seconds: 1,
        disabled_tools: vec!["disabled".to_string()],
        default_tool_risk: "unknown".to_string(),
        ..McpServerConfig::default()
    };
    server.tools.insert(
        "echo-value".to_string(),
        McpToolConfig {
            risk: "read".to_string(),
            approval: None,
        },
    );
    config.mcp_servers = BTreeMap::from([("fake".to_string(), server)]);
    config
}

#[tokio::test]
async fn official_sdk_initializes_paginates_filters_and_calls_stdio_tools() {
    let config = config("normal");
    let discovered = roamer::mcp::discover(&config).await;
    let tools = discovered
        .into_iter()
        .collect::<anyhow::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].original_name, "echo-value");
    assert_eq!(tools[0].risk, Risk::Read);
    assert_eq!(tools[0].input_schema["required"], json!(["value"]));
    let arguments = Map::from_iter([("value".to_string(), json!("hello"))]);
    let result = roamer::mcp::call(&config, &tools[0], arguments)
        .await
        .unwrap();
    assert_eq!(result["content"][0]["text"], "echo:hello");
}

#[tokio::test]
async fn stdio_tool_timeout_is_bounded() {
    let config = config("timeout");
    let mut discovered = roamer::mcp::discover(&config)
        .await
        .into_iter()
        .collect::<anyhow::Result<Vec<_>>>()
        .unwrap();
    let error = roamer::mcp::call(&config, &discovered.remove(0), Map::new())
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("timed out"));
}
