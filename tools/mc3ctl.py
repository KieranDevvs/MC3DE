"""Client for the engine's agent control channel (`mc3 --control PORT`, docs/engine/runtime-model.md "Agent control channel").

  python tools/mc3ctl.py [--port N] state            # one command, its reply printed
  python tools/mc3ctl.py [--port N] "pad cross" "wait 1" "shot out.png"   # several, in order
  python tools/mc3ctl.py [--port N]                  # interactive: one command per line

Standard library only. Each command gets one reply line ("ok ...", "error: ...", or JSON for `state`).
"""
import argparse
import socket
import sys


def connect(port, timeout=120.0):
    s = socket.create_connection(("127.0.0.1", port), timeout=timeout)
    return s, s.makefile("r", encoding="utf-8", newline="\n")


def send(sock, reader, line):
    sock.sendall((line.strip() + "\n").encode("utf-8"))
    reply = reader.readline()
    if not reply:
        raise ConnectionError("the game closed the connection")
    return reply.rstrip("\n")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", type=int, default=7373)
    ap.add_argument("--timeout", type=float, default=120.0, help="seconds to wait for each reply")
    ap.add_argument("commands", nargs="*")
    a = ap.parse_args()
    sock, reader = connect(a.port, a.timeout)
    failed = False
    try:
        if a.commands:
            for c in a.commands:
                r = send(sock, reader, c)
                print(r)
                failed |= r.startswith("error")
        else:
            for line in sys.stdin:
                if not line.strip():
                    continue
                print(send(sock, reader, line), flush=True)
    finally:
        sock.close()
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
