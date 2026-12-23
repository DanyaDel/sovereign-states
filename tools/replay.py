"""Black-box deterministic scenario and CLI validation."""
from pathlib import Path
import json
import subprocess as sp
import tempfile

cli = ["core/target/debug/sovereign-core", "cli"]
world = json.loads(Path("core/scenario.json").read_text())
player = {"register": "11111111-2222-3333-4444-555555555555"}
idea = {"ideology": {"name": "Custom", "axes": {"trade": 5}, "principles": ["a"], "parents": [1, 2]}}
world["actions"] = [idea, player, player, "pause", "step", "resume", {"advance": 59}, "validate"]


def run(args, data):
    return json.loads(sp.check_output(cli + args, input=json.dumps(data).encode()))


first = run(["replay"], world)
assert first == run(["replay"], world)
assert first["stats"]["tick"] == 60 and first["stats"]["players"] == 1
with tempfile.TemporaryDirectory() as root:
    run(["create-world", root], world)
    snapshot = run(["load-world", root], ["export"])["output"][0]
    assert snapshot["meta"]["clock"]["tick"] == 60
    assert snapshot["rows"][-2][1]["Ideology"] == idea["ideology"]
    assert snapshot["rows"][-1][1]["PlayerCitizen"]["uuid"] == player["register"]
    assert run(["load-world", root], [player])["stats"]["players"] == 1
    bad = sp.run(cli + ["load-world", root], input=b'[{"citizen":4}]', capture_output=True)
    assert bad.returncode and "error" in json.loads(bad.stdout)
print("PASS replay, hybrid, persistent player, export and invalid query")
