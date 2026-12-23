"""Exercise the actual CLI lock, interrupted write and fallback."""
import json
import signal
from pathlib import Path
import subprocess as sp
import tempfile
import time

binary = "core/target/release/sovereign-core"
with tempfile.TemporaryDirectory() as root:
    path = Path(root)
    load = [binary, "cli", "load-world", root]
    scenario = json.loads(Path("core/scenario.json").read_text())
    scenario["config"]["population"] = 300000
    scenario["actions"] = []
    sp.check_output([binary, "cli", "create-world", root], input=json.dumps(scenario).encode())
    cmd = sp.Popen(load, stdin=sp.PIPE, stdout=sp.PIPE)
    try:
        cmd.stdin.write(b'[{"advance":20}]')
        cmd.stdin.close()
        deadline = time.monotonic() + 10
        while not (path / "pending").exists():
            if cmd.poll() is not None or time.monotonic() > deadline:
                raise RuntimeError("Missed write")
            time.sleep(.0002)
        cmd.send_signal(signal.SIGSTOP)
        other = sp.run(load, input=b'["step"]', capture_output=True, timeout=3)
        assert other.returncode and "writer lock" in json.loads(other.stdout)["error"]
        cmd.kill()
        cmd.wait()
        if not (path / "pending").exists():
            raise RuntimeError("Missed pending file")
    finally:
        if cmd.poll() is None:
            cmd.kill()
            cmd.wait()
    def read(actions):
        return json.loads(sp.check_output(load, input=actions))["stats"]
    old = read(b'["validate"]')
    assert old["tick"] == 0 and old["citizens"] == 300000
    assert read(b'["step"]')["tick"] == 1
    (path / "state").write_bytes(b"damaged")
    assert read(b'["validate"]') == old
    print("PASS competing writer, SIGKILL, corruption, fallback, 300000 citizens")
