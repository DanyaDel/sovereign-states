"""Block CLI output after commit, kill the child and retry the identical batch."""
import json
from pathlib import Path
import subprocess as sp
import tempfile

cli = ["core/target/debug/sovereign-core", "cli"]
world = json.loads(Path("core/scenario.json").read_text())
world["actions"] = []
with tempfile.TemporaryDirectory() as root:
    stats = json.loads(sp.check_output(cli + ["create-world", root],
                                      input=json.dumps(world).encode()))["stats"]
    citizen = {"citizen": stats["first_citizen"]}
    nation = {"nation": stats["first_nation"]}
    def post(i, source, target, amount):
        return {"post": {"id": i, "from": source, "to": target, "amount": amount,
                         "currency": 1, "reason": "test " + "x" * 100}}
    orders = [post(1, "issuer", nation, 1000)]
    orders.extend(post(i, nation, citizen, 1) for i in range(2, 801))
    orders.append(post(801, citizen, "issuer", 30))
    args = cli + ["load-world", root]
    batch = json.dumps(orders).encode()
    with sp.Popen(args, stdin=sp.PIPE, stdout=sp.PIPE, pipesize=4096) as child:
        child.stdin.write(batch)
        child.stdin.close()
        assert child.stdout.read(1) == b"{"
        child.kill()
        assert child.wait(timeout=5) == -9
    sp.check_output(args, input=batch)
    queries = [{"balance": a} for a in [nation, citizen, "issuer"]]
    queries.extend({"history": i} for i in range(0, len(orders), 64))
    out = json.loads(sp.check_output(args, input=json.dumps(queries).encode()))["output"]
    assert [v["balance"] for v in out[:3]] == [201, 769, 970]
    assert [e["order"] for page in out[3:] for e in page] == [o["post"] for o in orders]
    print("PASS SIGKILL after commit, 801 unique postings, supply 970")
    from audit_money import audit
    assert audit(Path(root)) == dict(count=801, issued=1000, destroyed=30, supply=970)
    print("PASS independent CRC and monetary audit")
