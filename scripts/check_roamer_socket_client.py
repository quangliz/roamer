#!/usr/bin/env python3
import os
import socket
import sys
import tempfile


ROOT_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT_DIR, "agent"))

import agent as roamer_agent


def recv_line(conn):
    data = b""
    while not data.endswith(b"\n"):
        chunk = conn.recv(1024)
        if not chunk:
            break
        data += chunk
    return data


def main():
    with tempfile.TemporaryDirectory() as tmp:
        socket_path = os.path.join(tmp, "roamer.sock")
        server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        server.bind(socket_path)
        server.listen(2)
        server.settimeout(1.0)

        roamer_agent._close_roamer_socket()
        roamer_agent.SOCKET_PATH = socket_path

        roamer_agent.send_roamer_state("streaming")
        conn, _ = server.accept()
        conn.settimeout(1.0)
        assert recv_line(conn) == b"STATE streaming\n"

        roamer_agent.send_roamer_text("hi")
        assert recv_line(conn) == b"TEXT 6869\n"

        server.setblocking(False)
        try:
            server.accept()
        except BlockingIOError:
            pass
        else:
            raise AssertionError("agent opened a second socket for sequential updates")

        roamer_agent._close_roamer_socket()
        conn.close()
        server.close()

    print("roamer socket client checks passed")


if __name__ == "__main__":
    main()
