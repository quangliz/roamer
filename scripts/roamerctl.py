#!/usr/bin/env python3
"""Small control client for the roamer Unix socket."""

import argparse
import os
import socket
import sys


DEFAULT_SOCKET = os.path.expanduser("~/.roamer/roamer.sock")
VALID_STATES = ("thinking", "looping", "streaming", "done", "idle", "walking", "rest")
TARGET_FPS = 20


def repo_root() -> str:
    return os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def pets_dir() -> str:
    env_dir = os.environ.get("ROAMER_PETS_DIR")
    if env_dir:
        return os.path.expanduser(env_dir)
    return os.path.join(repo_root(), "assets", "pets")


def send_line(socket_path: str, line: str, timeout: float) -> None:
    client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    client.settimeout(timeout)
    try:
        client.connect(socket_path)
        client.sendall(line.encode("utf-8"))
    finally:
        client.close()


def encode_text(text: str) -> str:
    return text.encode("utf-8").hex()


def normalize_emote_name(name: str) -> str:
    value = name.strip().lower()
    if value.startswith("clawd-"):
        value = value[len("clawd-") :]
    if value.endswith(".svg"):
        value = value[: -len(".svg")]
    return value


def list_emotes() -> list[str]:
    directory = pets_dir()
    try:
        entries = os.listdir(directory)
    except OSError:
        return []
    emotes = []
    for entry in entries:
        if not entry.startswith("clawd-") or not entry.endswith(".svg"):
            continue
        emotes.append(normalize_emote_name(entry))
    return sorted(set(emotes))


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Send state and speech commands to a running roamer."
    )
    parser.add_argument(
        "--socket",
        default=DEFAULT_SOCKET,
        help=f"Unix socket path. Defaults to {DEFAULT_SOCKET}",
    )
    parser.add_argument(
        "--timeout",
        type=float,
        default=2.0,
        help="Socket connect/send timeout in seconds.",
    )

    subcommands = parser.add_subparsers(dest="command", required=True)

    state_parser = subcommands.add_parser("state", help="Set roamer state.")
    state_parser.add_argument("name", choices=VALID_STATES)

    text_parser = subcommands.add_parser("text", help="Show a speech bubble.")
    text_parser.add_argument("message")

    music_parser = subcommands.add_parser("music", help="Toggle music notes overlay.")
    music_parser.add_argument("status", type=int, choices=(0, 1))

    emote_parser = subcommands.add_parser("emote", help="Show an asset-backed pet emote.")
    emote_parser.add_argument("name", help="Emote slug, asset filename, or 'clear'.")
    emote_parser.add_argument(
        "--seconds",
        type=float,
        default=0.0,
        help="Optional duration before clearing the emote. Defaults to persistent.",
    )

    subcommands.add_parser("emotes", help="List available pet emote slugs.")

    args = parser.parse_args()

    if args.command == "emotes":
        for name in list_emotes():
            print(name)
        return 0

    try:
        if args.command == "state":
            send_line(args.socket, f"STATE {args.name}\n", args.timeout)
        elif args.command == "text":
            send_line(args.socket, f"TEXT {encode_text(args.message)}\n", args.timeout)
        elif args.command == "music":
            send_line(args.socket, f"MUSIC {args.status}\n", args.timeout)
        elif args.command == "emote":
            name = normalize_emote_name(args.name)
            frames = max(0, int(args.seconds * TARGET_FPS))
            suffix = f" {frames}" if frames > 0 and name not in {"clear", "none", "off"} else ""
            send_line(args.socket, f"EMOTE {name}{suffix}\n", args.timeout)
    except OSError as exc:
        print(f"roamerctl: failed to send command to {args.socket}: {exc}", file=sys.stderr)
        return 1

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
