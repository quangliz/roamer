#!/usr/bin/env python3
import json
import os
import stat
import subprocess
import sys
import tempfile
import textwrap

ROOT_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT_DIR, "agent"))

from mcp_client import (
    call_mcp_tool_from_config,
    discover_mcp_tool_catalog,
    format_mcp_tool_catalog,
    get_mcp_server_configs,
    list_mcp_tools_from_config,
)


FAKE_SERVER = r'''
#!/usr/bin/env python3
import json
import sys

TOOLS = [
    {
        "name": "echo",
        "title": "Echo",
        "description": "Echo a message.",
        "inputSchema": {
            "type": "object",
            "properties": {"message": {"type": "string"}},
            "required": ["message"],
        },
    },
    {
        "name": "hidden",
        "title": "Hidden",
        "description": "Should be filtered by the client config.",
        "inputSchema": {"type": "object", "properties": {}},
    },
]

for raw in sys.stdin:
    message = json.loads(raw)
    method = message.get("method")
    if method == "notifications/initialized":
        continue
    response = {"jsonrpc": "2.0", "id": message.get("id")}
    if method == "initialize":
        response["result"] = {
            "protocolVersion": "2025-06-18",
            "capabilities": {"tools": {"listChanged": False}},
            "serverInfo": {"name": "fake", "version": "1.0"},
        }
    elif method == "tools/list":
        response["result"] = {"tools": TOOLS}
    elif method == "tools/call":
        params = message.get("params", {})
        if params.get("name") == "echo":
            response["result"] = {
                "content": [{"type": "text", "text": "echo:" + params.get("arguments", {}).get("message", "")}],
                "structuredContent": {"ok": True},
            }
        else:
            response["error"] = {"code": -32602, "message": "unknown tool"}
    else:
        response["error"] = {"code": -32601, "message": "unknown method"}
    print(json.dumps(response), flush=True)
'''


def main():
    with tempfile.TemporaryDirectory() as tmp:
        server_path = os.path.join(tmp, "fake_mcp_server.py")
        with open(server_path, "w", encoding="utf-8") as f:
            f.write(textwrap.dedent(FAKE_SERVER).strip() + "\n")
        os.chmod(server_path, os.stat(server_path).st_mode | stat.S_IXUSR)

        config = {
            "mcp_servers": {
                "fake": {
                    "command": sys.executable,
                    "args": [server_path],
                    "enabled": True,
                    "enabled_tools": ["echo"],
                    "tool_timeout_sec": 3,
                    "startup_timeout_sec": 3,
                },
                "disabled": {
                    "command": sys.executable,
                    "args": [server_path],
                    "enabled": False,
                },
            }
        }

        servers = get_mcp_server_configs(config)
        assert servers["fake"].command == sys.executable
        assert servers["fake"].enabled_tools == ["echo"]

        listed = list_mcp_tools_from_config(config, "fake")
        assert "[fake] echo" in listed
        assert "hidden" not in listed

        called = call_mcp_tool_from_config(config, "fake", "echo", {"message": "hello"})
        assert "echo:hello" in called
        assert '"ok": true' in called

        blocked = call_mcp_tool_from_config(config, "fake", "hidden", {})
        assert "not enabled" in blocked

        catalog = discover_mcp_tool_catalog(config, schema_max_chars=500)
        assert catalog[0]["server"] == "fake"
        assert catalog[0]["tools"][0]["name"] == "echo"
        rendered_catalog = format_mcp_tool_catalog(catalog, max_chars=2000)
        assert "Discovered MCP tool catalog" in rendered_catalog
        assert "[fake] echo" in rendered_catalog
        assert '"message"' in rendered_catalog
        truncated_catalog = format_mcp_tool_catalog(catalog, max_chars=120)
        assert "catalog truncated" in truncated_catalog

        assert "not configured" in list_mcp_tools_from_config(config, "missing")
        assert "disabled" in list_mcp_tools_from_config(config, "disabled")

        home_dir = os.path.join(tmp, "home")
        roamer_dir = os.path.join(home_dir, ".roamer")
        os.makedirs(roamer_dir)
        with open(os.path.join(roamer_dir, "config.json"), "w", encoding="utf-8") as f:
            json.dump(config, f)
        env = os.environ.copy()
        env["HOME"] = home_dir
        cli_result = subprocess.run(
            [sys.executable, os.path.join(ROOT_DIR, "agent", "agent.py"), "--mcp-tools", "fake"],
            env=env,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=10,
        )
        assert cli_result.returncode == 0, cli_result.stdout
        assert "[fake] echo" in cli_result.stdout
        assert "hidden" not in cli_result.stdout

    print("mcp client checks passed")


if __name__ == "__main__":
    main()
