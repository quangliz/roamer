import socket
import atexit
from config import SOCKET_PATH
from display import markdown_to_display_text

_roamer_socket: socket.socket | None = None

def _close_roamer_socket():
    global _roamer_socket
    if _roamer_socket is not None:
        try:
            _roamer_socket.close()
        except OSError:
            pass
        _roamer_socket = None

atexit.register(_close_roamer_socket)

def send_roamer_lines(lines: list[str]):
    global _roamer_socket
    import agent
    active_socket_path = getattr(agent, "SOCKET_PATH", SOCKET_PATH)
    payload = "".join(f"{line}\n" for line in lines).encode("utf-8")
    for _ in range(2):
        try:
            if _roamer_socket is None:
                _roamer_socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                _roamer_socket.connect(active_socket_path)
            _roamer_socket.sendall(payload)
            return
        except OSError:
            _close_roamer_socket()

def send_roamer_state(state: str):
    send_roamer_lines([f"STATE {state}"])

def send_roamer_text(text: str):
    hex_text = text.encode("utf-8").hex()
    send_roamer_lines([f"TEXT {hex_text}"])

def send_roamer_text_and_state(text: str, state: str):
    hex_text = text.encode("utf-8").hex()
    send_roamer_lines([f"TEXT {hex_text}", f"STATE {state}"])

def maybe_send_approval_bubble(decision, status: str, source: str = "", settings=None, tracer=None):
    if not getattr(settings, "approval_bubble_updates", True):
        return
    if not getattr(decision, "requires_approval", False):
        return
    from harness import format_tool_approval_bubble
    text = format_tool_approval_bubble(decision, status, source=source)
    display_text = markdown_to_display_text(text)
    send_roamer_text_and_state(display_text, "looping")
    if tracer is not None:
        tracer.emit(
            "approval_bubble_update",
            name=decision.tool_name,
            status=status,
            source=source,
            chars=len(display_text),
        )
