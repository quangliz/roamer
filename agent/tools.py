import os
import subprocess
import base64
import requests
import re
from langchain_core.tools import tool

def confirm_command(command: str) -> bool:
    dangerous = ["rm ", "sudo ", "shutdown", "reboot", "poweroff", "dd ", "mkfs", "> /dev", "chmod", "chown"]
    if any(p in command for p in dangerous):
        try:
            # Pop up a GUI warning dialog
            res = subprocess.run([
                "zenity", "--question",
                "--title=🐾 Roamer Safety Gate",
                f"--text=The agent wants to run a potentially dangerous command:\n\n{command}\n\nAllow execution?",
                "--width=400"
            ])
            return res.returncode == 0
        except FileNotFoundError:
            # CLI fallback
            print(f"\n⚠️ DANGEROUS COMMAND REQUESTED: {command}")
            ans = input("Allow execution? (yes/no): ")
            return ans.lower().strip() in ["yes", "y"]
    return True

@tool
def run_command(command: str) -> str:
    """Execute a bash command in the user's shell and return stdout/stderr."""
    if not confirm_command(command):
        return "Error: Command execution rejected by user for safety."
        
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
    """Read the contents of a file on the local filesystem."""
    try:
        expanded_path = os.path.expanduser(path)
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
        res = subprocess.run(["xclip", "-selection", "clipboard", "-o"], capture_output=True, text=True)
        if res.returncode == 0:
            return res.stdout
    except FileNotFoundError:
        try:
            res = subprocess.run(["xsel", "-b", "-o"], capture_output=True, text=True)
            if res.returncode == 0:
                return res.stdout
        except FileNotFoundError:
            pass
    return "Error: xclip or xsel not installed. Unable to read clipboard."

@tool
def set_clipboard(text: str) -> str:
    """Set the system clipboard content."""
    try:
        p = subprocess.Popen(["xclip", "-selection", "clipboard"], stdin=subprocess.PIPE)
        p.communicate(input=text.encode('utf-8'))
        if p.returncode == 0:
            return "Successfully set clipboard content."
    except FileNotFoundError:
        try:
            p = subprocess.Popen(["xsel", "-b", "-i"], stdin=subprocess.PIPE)
            p.communicate(input=text.encode('utf-8'))
            if p.returncode == 0:
                return "Successfully set clipboard content."
        except FileNotFoundError:
            pass
    return "Error: xclip or xsel not installed. Unable to set clipboard."

@tool
def notify(message: str) -> str:
    """Send a desktop notification to the user."""
    try:
        subprocess.run(["notify-send", "🐾 Clawd", message])
        return "Notification sent."
    except Exception as e:
        return f"Error sending notification: {e}"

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
            res = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            if res.returncode == 0 and os.path.exists(shot_path):
                screenshot_taken = True
                break
        except FileNotFoundError:
            continue
            
    if not screenshot_taken:
        return "Error: gnome-screenshot, scrot, or ImageMagick's import not found."
        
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
        mem = subprocess.run("free -h", shell=True, capture_output=True, text=True).stdout
        disk = subprocess.run("df -h /", shell=True, capture_output=True, text=True).stdout
        load = subprocess.run("uptime", shell=True, capture_output=True, text=True).stdout
        return f"CPU & Load:\n{load.strip()}\n\nMemory Usage:\n{mem.strip()}\n\nDisk Space:\n{disk.strip()}"
    except Exception as e:
        return f"Error fetching system info: {e}"

@tool
def web_search(query: str) -> str:
    """Search the web for information. Tries general web search, and falls back to Wikipedia search if blocked."""
    headers = {"User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/110.0.0.0 Safari/537.36"}
    try:
        res = requests.get(f"https://html.duckduckgo.com/html/?q={query}", headers=headers, timeout=10)
        if res.status_code == 200:
            html = res.text
            results = []
            snippets = re.findall(r'<a class="result__snippet"[^>]*>(.*?)</a>', html, re.DOTALL)
            links = re.findall(r'<a class="result__url"[^>]* href="([^"]*)"', html)
            titles = re.findall(r'<a class="result__a"[^>]*>(.*?)</a>', html, re.DOTALL)
            
            for i in range(min(5, len(titles))):
                title = re.sub(r'<[^>]*>', '', titles[i]).strip()
                snippet = re.sub(r'<[^>]*>', '', snippets[i]).strip() if i < len(snippets) else ""
                link = links[i].strip() if i < len(links) else ""
                title = title.replace("&amp;", "&").replace("&quot;", '"').replace("&#x27;", "'")
                snippet = snippet.replace("&amp;", "&").replace("&quot;", '"').replace("&#x27;", "'")
                results.append(f"Title: {title}\nURL: {link}\nSnippet: {snippet}\n")
            
            if results:
                return "\n".join(results)
    except:
        pass

    # Wikipedia search fallback
    try:
        wiki_res = requests.get(
            f"https://en.wikipedia.org/w/api.php?action=opensearch&search={query}&limit=5&format=json",
            headers={"User-Agent": "RoamerDesktopPet/1.0"},
            timeout=10
        )
        if wiki_res.status_code == 200:
            data = wiki_res.json()
            titles = data[1]
            links = data[3]
            results = []
            for i in range(len(titles)):
                results.append(f"Title: {titles[i]}\nURL: {links[i]}\nSnippet: Wikipedia article about {titles[i]}.\n")
            if results:
                return "DuckDuckGo was temporarily unavailable. Fell back to Wikipedia search results:\n\n" + "\n".join(results)
    except Exception as e:
        return f"Web search error: {e}"

    return "No search results found."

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
    capture_and_analyze_screen,
    get_system_info,
    web_search,
    read_web_page
]
