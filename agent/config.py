import os
import json
import sys

CONFIG_DIR = os.path.expanduser("~/.roamer")
CONFIG_PATH = os.path.join(CONFIG_DIR, "config.json")
SOCKET_PATH = os.path.join(CONFIG_DIR, "roamer.sock")
DB_PATH = os.path.join(CONFIG_DIR, "roamer_memory.db")
HISTORY_PATH = os.path.join(CONFIG_DIR, "history.json")

DEFAULT_CONFIG = {
    "model": "gpt-4o-mini",
    "web_search_model": "gpt-5.5",
    "web_search_context_size": "low",
    "openai_api_key": "",
    "max_tokens": 1000,
    "request_timeout_seconds": 30,
    "max_retries": 1,
    "graph_recursion_limit": 8,
    "max_tool_rounds": 3,
    "max_tool_calls_per_round": 4,
    "max_tool_result_chars": 8000,
    "history_max_messages": 16,
    "history_summary_max_entries": 12,
    "memory_enabled": True,
    "memory_store_policy": "salient",
    "stream_bubble_updates": True,
    "min_streaming_animation_seconds": 0.8,
    "trace_enabled": True,
    "trace_dir": os.path.join(CONFIG_DIR, "traces"),
    "trace_feedback_path": os.path.join(CONFIG_DIR, "trace_feedback.jsonl"),
    "eval_fixtures_path": os.path.join(CONFIG_DIR, "eval_fixtures.jsonl"),
    "harness_handoff_path": os.path.join(CONFIG_DIR, "harness_handoff.md"),
    "work_brief_proposal_path": os.path.join(CONFIG_DIR, "work_brief_proposal.md"),
    "work_brief_proposal_json_path": os.path.join(CONFIG_DIR, "work_brief_proposal.json"),
    "work_brief_auto_proposal_enabled": True,
    "context_health_in_prompt": True,
    "default_run_mode": "assist",
    "trace_preview_chars": 1000,
    "harness_context_enabled": True,
    "workspace_summary_enabled": True,
    "project_doc_filenames": ["AGENTS.override.md", "AGENTS.md"],
    "project_doc_max_bytes": 24000,
    "tool_approval_mode": "on_request",
    "tool_approval_timeout_seconds": 120,
    "approval_bubble_updates": True,
    "network_read_approval_required": False,
    "external_tool_policies": {},
    "mcp_servers": {},
    "mcp_catalog_enabled": True,
    "mcp_catalog_max_chars": 6000,
    "mcp_tool_schema_max_chars": 1000,
    "skills_enabled": True,
    "skill_dirs": [
        os.path.join(os.path.dirname(os.path.abspath(__file__)), "skills"),
        os.path.join(CONFIG_DIR, "skills"),
    ],
    "skill_metadata_max_bytes": 8000,
    "system_prompt": "You are Clawd, a helpful pixel-art crab desktop pet on Linux. You can assist the user by running commands, reading/writing files, searching the web, taking screenshots, and monitoring the system. When asked for information on the web, search and read pages silently using your tools; DO NOT open browser applications (like firefox or open_app) unless the user explicitly asks you to open it. Summarize your findings directly in your response chat bubble. Be concise and cute. Use standard tools to accomplish tasks."
}

def load_config():
    os.makedirs(CONFIG_DIR, exist_ok=True)
    if not os.path.exists(CONFIG_PATH):
        with open(CONFIG_PATH, "w") as f:
            json.dump(DEFAULT_CONFIG, f, indent=4)
        return DEFAULT_CONFIG
    
    try:
        with open(CONFIG_PATH, "r") as f:
            config = json.load(f)
            # Merge with defaults in case keys are missing
            for k, v in DEFAULT_CONFIG.items():
                if k not in config:
                    config[k] = v
            return config
    except Exception as e:
        print(f"Error loading config, using defaults: {e}")
        return DEFAULT_CONFIG

def get_api_key(config):
    # Try environment variable first, then config
    return os.environ.get("OPENAI_API_KEY") or config.get("openai_api_key")

def save_api_key(api_key):
    config = load_config()
    config["openai_api_key"] = api_key
    try:
        with open(CONFIG_PATH, "w") as f:
            json.dump(config, f, indent=4)
        return True
    except Exception as e:
        print(f"Error saving API key to config: {e}")
        return False

def ensure_api_key(config=None):
    config = config or load_config()
    api_key = get_api_key(config)
    if api_key:
        return api_key

    import getpass

    print("OpenAI API key not found.", file=sys.stderr)
    try:
        entered_key = getpass.getpass("Please enter your OpenAI API Key: ").strip()
    except (KeyboardInterrupt, EOFError) as e:
        raise RuntimeError("OpenAI API key is required to run Roamer commands.") from e

    if not entered_key:
        raise RuntimeError("OpenAI API key is required to run Roamer commands.")

    if save_api_key(entered_key):
        print("Saved OpenAI API key to ~/.roamer/config.json", file=sys.stderr)
    else:
        print("Failed to save API key to config; using it for this command only.", file=sys.stderr)
    config["openai_api_key"] = entered_key
    return entered_key
