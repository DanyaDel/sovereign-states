"""Check the exact saved sale boundary in a disposable single-player profile."""
import gzip
import json
import re
from pathlib import Path
import sys
from audit_money import audit, require
from mill_checkpoint import chunk, nbt

lines = Path(sys.argv[1]).read_text().splitlines()
profile, = [Path(s) for s in lines if re.fullmatch(r"/.*/build/profile-[a-zA-Z0-9]{8}", s)]
require((profile / ".isolated-probe").is_file(), "not a probe")
line, = [s for s in lines if s.startswith("SALEHALT ")]
_, phase, *coords = line.split()
x, y, z, produced = map(int, coords)
require(phase == (profile / ".halt-sale").read_text().strip(), "wrong boundary")
world = profile / "saves/Dev Flat"
root = world / "sovereign-core"
totals = audit(root)
meta = json.loads((root / "state").read_bytes()[9:])["meta"]
deal = meta["trades"]["records"]["1"]
paid = phase == "Settled"
require(deal["phase"] == ({"Settled": 4} if paid else phase), "phase mismatch")
require(totals["supply"] == 50 and totals["count"] == 3 + paid, "money mismatch")
holds = meta["ledger"]["holds"]
require(len(holds) == int(not paid), "unexpected holds")
if not paid:
    require(holds[str(deal["hold"])]["amount"] == 6, "wrong escrow")
barrel, = [b for b in chunk(world / "region", x, z)["block_entities"]
           if (b["x"], b["y"], b["z"]) == (x, y, z)]
player, = (world / "playerdata").glob("*.dat")
inventory = nbt(gzip.decompress(player.read_bytes()))["Inventory"]

def flour(items):
    return sum(i["count"] for i in items if i["id"] == "create:wheat_flour")

stock, owned = flour(barrel["Items"]), flour(inventory)
require(owned == int(paid) and stock + owned == produced > 0, "inventory mismatch")
print("PASS", phase, totals, "flour", stock, owned)
