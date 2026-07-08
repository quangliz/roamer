import os
import subprocess
import base64
import json
import requests
import re
from typing import Annotated, Any
from langchain_core.tools import InjectedToolArg, tool
from config import load_config, get_api_key
from context_state import (
    add_work_item,
    apply_work_brief_proposal as apply_proposal_payload,
    add_working_note as add_note,
    clear_work_brief as clear_brief,
    clear_working_notes as clear_notes,
    format_work_brief,
    format_work_brief_proposal,
    format_context_health_report,
    format_session_recap,
    format_working_notes,
    load_work_brief_proposal,
    set_work_focus as save_work_focus,
    update_work_item,
)
from mcp_client import call_mcp_tool_from_config, list_mcp_tools_from_config
from memory import add_memory, forget_memory as delete_memory, format_memory_list, list_memories as recent_memories
from status_report import (
    format_harness_status,
    format_harness_components_report,
    format_skills_report,
    format_tool_policy_report,
    format_workspace_diff_report,
)
from trace_eval import format_recent_trace_summary

@tool
def run_command(command: str) -> str:
    """Execute a bash command in the user's shell and return stdout/stderr."""
    try:
        res = subprocess.run(command, shell=True, capture_output=True, text=True, timeout=15)
        out = res.stdout or ""
        err = res.stderr or ""
        if out and err:
            return f"Stdout:\n{out}\n\nStderr:\n{err}"
        return out if out else (err if err else "Command executed successfully (no output).")
    except subprocess.TimeoutExpired:
        return "Error: Command timed out after 15 seconds."
    except Exception as e:
        return f"Error executing command: {e}"

@tool
def read_file(path: str) -> str:
    """Read the contents of a file on the local filesystem. Truncates if size exceeds 1MB."""
    try:
        expanded_path = os.path.expanduser(path)
        stat = os.stat(expanded_path)
        limit = 1024 * 1024  # 1 MB
        if stat.st_size > limit:
            with open(expanded_path, 'r', errors='replace') as f:
                content = f.read(limit)
                return content + f"\n\n[Warning: File truncated after {limit} bytes (1MB limit)]"
        with open(expanded_path, 'r', errors='replace') as f:
            return f.read()
    except Exception as e:
        return f"Error reading file: {e}"

@tool
def write_file(path: str, content: str) -> str:
    """Create or overwrite a file with specific content."""
    try:
        expanded_path = os.path.expanduser(path)
        os.makedirs(os.path.dirname(expanded_path), exist_ok=True)
        with open(expanded_path, 'w') as f:
            f.write(content)
        return f"Successfully wrote to file: {path}"
    except Exception as e:
        return f"Error writing file: {e}"

@tool
def list_directory(path: str = ".") -> str:
    """List contents of a directory on the local filesystem."""
    try:
        expanded_path = os.path.expanduser(path)
        items = os.listdir(expanded_path)
        # Format list nicely
        dirs = []
        files = []
        for item in items:
            full = os.path.join(expanded_path, item)
            if os.path.isdir(full):
                dirs.append(item + "/")
            else:
                files.append(item)
        return f"Directories:\n" + "\n".join(sorted(dirs)) + "\n\nFiles:\n" + "\n".join(sorted(files))
    except Exception as e:
        return f"Error listing directory: {e}"

@tool
def open_app(app_name: str) -> str:
    """Open a Linux desktop application or URI (e.g. 'firefox', 'https://google.com')."""
    try:
        # Use xdg-open to open URLs or default apps
        if app_name.startswith("http") or app_name.startswith("/"):
            subprocess.Popen(["xdg-open", app_name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            return f"Opened URI: {app_name}"
        else:
            # Run app in background
            subprocess.Popen([app_name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            return f"Started application: {app_name}"
    except Exception as e:
        # Try running via shell
        try:
            subprocess.Popen(app_name, shell=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            return f"Started application via shell: {app_name}"
        except Exception as e2:
            return f"Error opening application: {e} / {e2}"

@tool
def get_clipboard() -> str:
    """Get the current contents of the X11 system clipboard."""
    try:
        res = subprocess.run(["xclip", "-selection", "clipboard", "-o"], capture_output=True, text=True, timeout=5)
        if res.returncode == 0:
            return res.stdout
    except (FileNotFoundError, subprocess.TimeoutExpired):
        try:
            res = subprocess.run(["xsel", "-b", "-o"], capture_output=True, text=True, timeout=5)
            if res.returncode == 0:
                return res.stdout
        except (FileNotFoundError, subprocess.TimeoutExpired):
            pass
    return "Error: xclip or xsel not installed or timed out. Unable to read clipboard."

@tool
def set_clipboard(text: str) -> str:
    """Set the system clipboard content."""
    try:
        p = subprocess.Popen(["xclip", "-selection", "clipboard"], stdin=subprocess.PIPE)
        try:
            p.communicate(input=text.encode('utf-8'), timeout=5)
            if p.returncode == 0:
                return "Successfully set clipboard content."
        except subprocess.TimeoutExpired:
            p.kill()
            p.communicate()
    except FileNotFoundError:
        try:
            p = subprocess.Popen(["xsel", "-b", "-i"], stdin=subprocess.PIPE)
            try:
                p.communicate(input=text.encode('utf-8'), timeout=5)
                if p.returncode == 0:
                    return "Successfully set clipboard content."
            except subprocess.TimeoutExpired:
                p.kill()
                p.communicate()
        except FileNotFoundError:
            pass
    return "Error: xclip or xsel not installed or timed out. Unable to set clipboard."

@tool
def notify(message: str) -> str:
    """Send a desktop notification to the user."""
    try:
        subprocess.run(["notify-send", "🐾 Clawd", message], timeout=5)
        return "Notification sent."
    except Exception as e:
        return f"Error sending notification: {e}"

@tool
def list_memories(limit: int = 10) -> str:
    """List recent long-term memories stored by Roamer."""
    try:
        safe_limit = max(1, min(int(limit), 50))
        return format_memory_list(recent_memories(limit=safe_limit))
    except Exception as e:
        return f"Error listing memories: {e}"

@tool
def forget_memory(memory_id: int) -> str:
    """Forget a long-term memory by numeric memory id."""
    try:
        deleted = delete_memory(int(memory_id))
        if deleted:
            return f"Forgot memory {memory_id}."
        return f"No active memory found with id {memory_id}."
    except Exception as e:
        return f"Error forgetting memory: {e}"

@tool
def remember_note(note: str, client_ref=None) -> str:
    """Store a user-approved note as a long-term memory."""
    if client_ref is None:
        return "Error: no memory client is configured."
    text = str(note).strip()
    if not text:
        return "Error: cannot store an empty memory."
    try:
        memory_id = add_memory(
            client_ref,
            text,
            {"type": "semantic", "source": "user_note"},
        )
        return f"Stored memory {memory_id}."
    except Exception as e:
        return f"Error storing memory: {e}"

@tool
def list_working_notes() -> str:
    """List short-term working notes for the current Roamer work context."""
    try:
        return format_working_notes()
    except Exception as e:
        return f"Error listing working notes: {e}"

@tool
def add_working_note(note: str) -> str:
    """Add a short-term working note for the current task or session."""
    try:
        note_id = add_note(note, source="tool")
        if note_id is None:
            return "Error: cannot add an empty working note."
        return f"Added working note {note_id}."
    except Exception as e:
        return f"Error adding working note: {e}"

@tool
def clear_working_notes() -> str:
    """Clear all short-term working notes for the current Roamer work context."""
    try:
        count = clear_notes()
        return f"Cleared {count} working note(s)."
    except Exception as e:
        return f"Error clearing working notes: {e}"

@tool
def list_work_brief() -> str:
    """List the structured short-term work brief: focus, tasks, blockers, decisions, and links."""
    try:
        return format_work_brief()
    except Exception as e:
        return f"Error listing work brief: {e}"

@tool
def set_work_focus(focus: str) -> str:
    """Set the current short-term work focus for Roamer's active work context."""
    try:
        saved = save_work_focus(focus)
        if not saved:
            return "Cleared work focus."
        return f"Work focus set: {saved}"
    except Exception as e:
        return f"Error setting work focus: {e}"

@tool
def add_work_task(task: str) -> str:
    """Add an open task to Roamer's short-term work brief."""
    try:
        item_id = add_work_item("task", task, status="open")
        if item_id is None:
            return "Error: cannot add an empty task."
        return f"Added work task {item_id}."
    except Exception as e:
        return f"Error adding work task: {e}"

@tool
def complete_work_task(task_id: int) -> str:
    """Mark a work brief task as done by numeric id."""
    try:
        if update_work_item(int(task_id), "done"):
            return f"Completed work task {task_id}."
        return f"No work task found with id {task_id}."
    except Exception as e:
        return f"Error completing work task: {e}"

@tool
def add_work_blocker(blocker: str) -> str:
    """Add a blocker to Roamer's short-term work brief."""
    try:
        item_id = add_work_item("blocker", blocker, status="open")
        if item_id is None:
            return "Error: cannot add an empty blocker."
        return f"Added work blocker {item_id}."
    except Exception as e:
        return f"Error adding work blocker: {e}"

@tool
def add_work_decision(decision: str) -> str:
    """Record a decision in Roamer's short-term work brief."""
    try:
        item_id = add_work_item("decision", decision, status="noted")
        if item_id is None:
            return "Error: cannot add an empty decision."
        return f"Added work decision {item_id}."
    except Exception as e:
        return f"Error adding work decision: {e}"

@tool
def add_work_link(label: str, target: str) -> str:
    """Record a useful link, file path, or reference in Roamer's short-term work brief."""
    try:
        text = f"{label}: {target}".strip(": ")
        item_id = add_work_item("link", text, status="noted")
        if item_id is None:
            return "Error: cannot add an empty link."
        return f"Added work link {item_id}."
    except Exception as e:
        return f"Error adding work link: {e}"

@tool
def clear_work_brief() -> str:
    """Clear the structured short-term work brief."""
    try:
        count = clear_brief()
        return f"Cleared {count} work brief entr{'y' if count == 1 else 'ies'}."
    except Exception as e:
        return f"Error clearing work brief: {e}"

@tool
def propose_work_brief_update(source_text: str) -> str:
    """Draft reviewed work-brief updates from text without applying them."""
    try:
        return format_work_brief_proposal(source_text, current_brief=format_work_brief())
    except Exception as e:
        return f"Error proposing work brief update: {e}"

@tool
def context_health_check() -> str:
    """Report health of Roamer's short-term work context without changing it."""
    try:
        return format_context_health_report()
    except Exception as e:
        return f"Error checking context health: {e}"

@tool
def session_recap() -> str:
    """Return a read-only recap of current work state, health, and recent context."""
    try:
        return format_session_recap()
    except Exception as e:
        return f"Error building session recap: {e}"

@tool
def harness_components() -> str:
    """List Roamer harness-agent components and their current local status."""
    try:
        return format_harness_components_report(load_config())
    except Exception as e:
        return f"Error checking harness components: {e}"

@tool
def harness_status() -> str:
    """Report Roamer harness, permissions, context, work, and observability status."""
    try:
        return format_harness_status(load_config())
    except Exception as e:
        return f"Error checking harness status: {e}"

@tool
def tool_policy_report() -> str:
    """Report local and external tool risk classes and approval behavior."""
    try:
        return format_tool_policy_report(load_config())
    except Exception as e:
        return f"Error checking tool policy: {e}"

@tool
def skills_report() -> str:
    """List discovered Roamer skills/workflows without loading full skill instructions."""
    try:
        return format_skills_report(load_config())
    except Exception as e:
        return f"Error listing skills: {e}"

@tool
def workspace_diff() -> str:
    """Show current git status, diff stats, tracked diff preview, and untracked file paths."""
    try:
        return format_workspace_diff_report()
    except Exception as e:
        return f"Error checking workspace diff: {e}"

@tool
def recent_traces(limit: int = 5) -> str:
    """Summarize recent Roamer traces without calling the model or executing tools."""
    try:
        config = load_config()
        return format_recent_trace_summary(
            config.get("trace_dir", "~/.roamer/traces"),
            feedback_path=config.get("trace_feedback_path", "~/.roamer/trace_feedback.jsonl"),
            limit=limit,
        )
    except Exception as e:
        return f"Error summarizing recent traces: {e}"

@tool
def apply_work_brief_proposal(proposal_json_path: str = "", force: bool = False) -> str:
    """Apply a reviewed work-brief proposal JSON sidecar."""
    try:
        config = load_config()
        path = os.path.expanduser(
            proposal_json_path.strip()
            or config.get("work_brief_proposal_json_path", "~/.roamer/work_brief_proposal.json")
        )
        counts = apply_proposal_payload(load_work_brief_proposal(path), allow_stale=bool(force))
        return (
            "Applied work brief proposal: "
            f"focus={counts['focus']}, tasks={counts['tasks']}, blockers={counts['blockers']}, "
            f"decisions={counts['decisions']}, links={counts['links']}, "
            f"done_task_notes_skipped={counts['done_tasks_skipped']}."
        )
    except Exception as e:
        return f"Error applying work brief proposal: {e}"

@tool
def list_mcp_tools(server_name: str = "") -> str:
    """List tools exposed by configured MCP stdio servers."""
    try:
        return list_mcp_tools_from_config(load_config(), server_name=server_name.strip())
    except Exception as e:
        return f"Error listing MCP tools: {e}"

@tool
def call_mcp_tool(server_name: str, tool_name: str, arguments_json: str = "{}") -> str:
    """Call a configured MCP stdio server tool. arguments_json must be a JSON object string."""
    if isinstance(arguments_json, dict):
        arguments = arguments_json
    else:
        try:
            arguments = json.loads(arguments_json or "{}")
        except Exception as e:
            return f"Error parsing arguments_json: {e}"
    if not isinstance(arguments, dict):
        return "Error: arguments_json must decode to a JSON object."
    return call_mcp_tool_from_config(
        load_config(),
        server_name=str(server_name).strip(),
        tool_name=str(tool_name).strip(),
        arguments=arguments,
    )

def encode_image(image_path):
    with open(image_path, "rb") as image_file:
        return base64.b64encode(image_file.read()).decode('utf-8')

@tool
def capture_and_analyze_screen(client_ref=None) -> str:
    """Take a screenshot of the primary screen and return a description of what is currently visible."""
    shot_path = "/tmp/roamer_screenshot.png"
    
    # Try multiple common screenshot tools
    screenshot_taken = False
    for cmd in [
        ["gnome-screenshot", "-f", shot_path],
        ["scrot", shot_path],
        ["import", "-window", "root", shot_path]
    ]:
        try:
            res = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5)
            if res.returncode == 0 and os.path.exists(shot_path):
                screenshot_taken = True
                break
        except (FileNotFoundError, subprocess.TimeoutExpired):
            continue
            
    if not screenshot_taken:
        return "Error: gnome-screenshot, scrot, or ImageMagick's import not found or timed out."
        
    if client_ref is None:
        return f"Screenshot saved to {shot_path}, but no vision client is configured to analyze it."
        
    try:
        # Use gpt-4o (multimodal) to describe the screen
        base64_image = encode_image(shot_path)
        response = client_ref.chat.completions.create(
            model="gpt-4o",
            messages=[
                {
                    "role": "user",
                    "content": [
                        {"type": "text", "text": "Describe what is currently visible in this screenshot of the user's desktop. List open windows, text, or any notable elements."},
                        {
                            "type": "image_url",
                            "image_url": {
                                "url": f"data:image/png;base64,{base64_image}"
                            }
                        }
                    ]
                }
            ],
            max_tokens=300
        )
        # Clean up screenshot file
        try:
            os.remove(shot_path)
        except:
            pass
        return f"Screenshot Description:\n{response.choices[0].message.content}"
    except Exception as e:
        return f"Error analyzing screenshot: {e}"

@tool
def get_system_info() -> str:
    """Get basic system utilization stats (memory, disk space, CPU load)."""
    try:
        mem = subprocess.run("free -h", shell=True, capture_output=True, text=True, timeout=5).stdout
        disk = subprocess.run("df -h /", shell=True, capture_output=True, text=True, timeout=5).stdout
        load = subprocess.run("uptime", shell=True, capture_output=True, text=True, timeout=5).stdout
        return f"CPU & Load:\n{load.strip()}\n\nMemory Usage:\n{mem.strip()}\n\nDisk Space:\n{disk.strip()}"
    except subprocess.TimeoutExpired:
        return "Error: System info command timed out."
    except Exception as e:
        return f"Error fetching system info: {e}"

def _positive_float(value, default: float) -> float:
    try:
        parsed = float(value)
        return parsed if parsed > 0 else default
    except (TypeError, ValueError):
        return default

def _positive_int(value, default: int) -> int:
    try:
        parsed = int(value)
        return parsed if parsed > 0 else default
    except (TypeError, ValueError):
        return default

def _web_search_client_from_config(config: dict):
    api_key = get_api_key(config)
    if not api_key:
        return None

    try:
        from openai import OpenAI
    except ModuleNotFoundError:
        return None

    return OpenAI(
        api_key=api_key,
        timeout=_positive_float(config.get("request_timeout_seconds"), 30.0),
        max_retries=_positive_int(config.get("max_retries"), 1),
    )

def _response_to_dict(response) -> dict:
    if hasattr(response, "model_dump"):
        return response.model_dump(exclude_none=True)
    if hasattr(response, "to_dict"):
        return response.to_dict()
    if isinstance(response, dict):
        return response
    return {}

def _extract_response_citations(response) -> list[tuple[str, str]]:
    data = _response_to_dict(response)
    citations = []
    seen_urls = set()

    for item in data.get("output", []) or []:
        for content in item.get("content", []) or []:
            for annotation in content.get("annotations", []) or []:
                citation = annotation.get("url_citation", annotation)
                url = citation.get("url")
                if not url or url in seen_urls:
                    continue
                title = citation.get("title") or url
                citations.append((str(title), str(url)))
                seen_urls.add(url)

    return citations

@tool
def web_search(query: str, client_ref: Annotated[Any, InjectedToolArg] = None) -> str:
    """Search the web with OpenAI's hosted web_search tool and return a sourced answer."""
    clean_query = str(query).strip()
    if not clean_query:
        return "Error: search query cannot be empty."

    config = load_config()
    client = client_ref or _web_search_client_from_config(config)
    if client is None:
        return "Error: no OpenAI client is configured for web search."

    context_size = str(config.get("web_search_context_size", "low")).strip().lower()
    if context_size not in ("low", "medium", "high"):
        context_size = "low"

    search_tool = {
        "type": "web_search",
        "search_context_size": context_size,
    }
    model = str(config.get("web_search_model") or "gpt-5.5").strip()

    try:
        response = client.responses.create(
            model=model,
            tools=[search_tool],
            tool_choice="required",
            input=(
                "Search the web for the user's query. Return a concise, factual "
                "answer and include source citations or source URLs.\n\n"
                f"Query: {clean_query}"
            ),
        )
    except Exception as e:
        return f"Web search error: {e}"

    text = str(getattr(response, "output_text", "") or "").strip()
    citations = _extract_response_citations(response)
    if citations:
        source_lines = [f"- {title}: {url}" for title, url in citations]
        sources = "Sources:\n" + "\n".join(source_lines)
        return f"{text}\n\n{sources}" if text else sources

    return text if text else "No search results found."

@tool
def read_web_page(url: str) -> str:
    """Fetch the content of a web page and return clean, readable plain text (truncated to 3000 characters)."""
    headers = {"User-Agent": "Mozilla/5.0 (X11; Linux x86_64; rv:109.0) Gecko/20100101 Firefox/119.0"}
    try:
        res = requests.get(url, headers=headers, timeout=10)
        if res.status_code != 200:
            return f"Error: Page returned status code {res.status_code}"
        
        html = res.text
        html = re.sub(r'<script.*?</script>', '', html, flags=re.DOTALL | re.IGNORECASE)
        html = re.sub(r'<style.*?</style>', '', html, flags=re.DOTALL | re.IGNORECASE)
        text = re.sub(r'<[^>]*>', ' ', html)
        text = re.sub(r'\s+', ' ', text).strip()
        if len(text) > 3000:
            return text[:3000] + "\n\n[Content truncated...]"
        return text
    except Exception as e:
        return f"Error reading web page: {e}"

ALL_TOOLS = [
    run_command,
    read_file,
    write_file,
    list_directory,
    open_app,
    get_clipboard,
    set_clipboard,
    notify,
    list_memories,
    forget_memory,
    remember_note,
    list_working_notes,
    add_working_note,
    clear_working_notes,
    list_work_brief,
    set_work_focus,
    add_work_task,
    complete_work_task,
    add_work_blocker,
    add_work_decision,
    add_work_link,
    clear_work_brief,
    propose_work_brief_update,
    context_health_check,
    session_recap,
    harness_components,
    harness_status,
    tool_policy_report,
    skills_report,
    workspace_diff,
    recent_traces,
    apply_work_brief_proposal,
    list_mcp_tools,
    call_mcp_tool,
    capture_and_analyze_screen,
    get_system_info,
    web_search,
    read_web_page
]
