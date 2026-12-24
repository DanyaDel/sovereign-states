"""Cross the actual save rotation boundary and damage a segment in a temporary world."""
from audit_money import audit
from pathlib import Path
import tempfile
import json
import subprocess as sp

cli = ["core/target/debug/sovereign-core", "cli"]
world = json.loads(Path("core/scenario.json").read_text())
world["actions"] = []
with tempfile.TemporaryDirectory() as root:
    stats = json.loads(sp.check_output(cli + ["create-world", root],
                                      input=json.dumps(world).encode()))["stats"]
    a = {"citizen": stats["first_citizen"]}
    b = {"nation": stats["first_nation"]}
    args = cli + ["load-world", root]
    for base in range(0, 50000, 1000):
        batch = [{"post": {"id": i + 1, "currency": 1, "amount": 1, "reason": "cycle",
                           "from": "issuer" if not i else (a if i % 2 else b),
                           "to": b if i % 2 else a}} for i in range(base, base + 1000)]
        sp.check_output(args, input=json.dumps(batch).encode())
    assert audit(Path(root)) == dict(count=50000, issued=1, destroyed=0, supply=1)
    result = json.loads(sp.check_output(args, input=json.dumps([{"balance": b}]).encode()))
    assert result["output"] == [{"balance": 1}]
    segment, = Path(root).glob("money-*.json")
    segment.write_bytes(b"[]")
    failed = sp.run(args, input=b"[]", capture_output=True)
    assert failed.returncode and json.loads(failed.stdout)["error"] == "ledger restore: archive checksum", failed
    print("PASS 50000 postings, independent archive audit, refusal after corruption")
