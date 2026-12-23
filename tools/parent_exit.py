"""Simulate abrupt JVM loss by closing both inherited channels without STOP."""
from pathlib import Path
import socket
import subprocess
import tempfile
import time

with tempfile.TemporaryDirectory(prefix="ss-parent-") as directory:
    path = Path(directory) / "core.sock"
    with subprocess.Popen(["core/target/debug/sovereign-core", path, "--managed"],
                          stdin=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        try:
            if child.stderr.readline() != b"core listening protocol=1\n":
                raise RuntimeError("Core did not start")
            with socket.socket(socket.AF_UNIX) as channel:
                channel.settimeout(2)
                channel.connect(str(path))
                # Protocol v1 HELLO, world=w, session=s, request=1
                frame = bytes.fromhex("0000000c 0801 120177 1a0173 2001 2801")
                channel.sendall(frame)
                with channel.makefile("rb") as reader:
                    if reader.read(len(frame)) != frame[:-1] + b"\x02":
                        raise RuntimeError("Invalid READY")
            start = time.monotonic()
            child.stdin.close()
            if child.wait(timeout=2) != 0 or path.exists():
                raise RuntimeError("Orphaned core or socket")
            print(f"PASS parent loss in {(time.monotonic() - start) * 1000:.1f} ms")
        finally:
            if child.poll() is None:
                child.kill()
