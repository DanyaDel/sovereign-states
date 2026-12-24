"""Read-only independent SSIM v4 monetary audit. Use on a stopped test world."""
from collections import defaultdict
import json
from pathlib import Path
import sys
import zlib


def require(ok, message):
    if not ok:
        raise ValueError(message)


def account(raw):
    if raw == "issuer":
        return "issuer"
    ((kind, number),) = raw.items()
    require(number > 0, "missing owner ID")
    return kind, number


def audit(root):
    data = (root / "state").read_bytes()
    require(data[:4] == b"SSIM" and data[8] == 4, "format")
    require(zlib.crc32(data[8:]) == int.from_bytes(data[4:8], "little"), "snapshot CRC")
    meta = json.loads(data[9:])["meta"]
    ledger = meta["ledger"]
    prefix = ledger.get("prefix", {})
    net = defaultdict(int)
    tick = issued = destroyed = transferred = watermark = count = 0

    def apply(entries):
        nonlocal tick, issued, destroyed, transferred, watermark, count
        ids = set()
        for row in entries:
            o = row["order"]
            require(watermark < o["id"] and o["id"] not in ids, "repeated ID")
            require(tick <= row["tick"] <= meta["clock"]["tick"], "time")
            ids.add(o["id"])
            tick = row["tick"]
            a, b = account(o["from"]), account(o["to"])
            n = o["amount"]
            require(a != b and n > 0 and o["currency"] == 1 and o["reason"].strip(), "posting")
            if "issuer" not in (a, b):
                transferred += n
            if a == "issuer":
                issued += n
            else:
                net[a] -= n
                require(net[a] >= 0, "overdraft")
            if b == "issuer":
                destroyed += n
            else:
                net[b] += n
            require(0 <= issued - destroyed < 2**64, "supply")
            count += 1
        watermark = max(ids, default=watermark)

    archived_bytes = 0
    for last, crc in prefix.get("segments", []):
        segment = (root / f"money-{last}-{crc}.json").read_bytes()
        require(zlib.crc32(segment) == crc, "segment CRC")
        archived_bytes += len(segment)
        apply(json.loads(segment))
        require(last == watermark, "watermark")
    require(net == {account(k): v for k, v in prefix.get("balances", [])}, "archive balances")
    require(issued - destroyed == prefix.get("supply", 0), "archive supply")
    if "totals" in prefix:
        totals = prefix["totals"]
        require(totals["operations"] == count and totals["issued"] == issued
                and totals["burned"] == destroyed and totals["transferred"] == transferred and totals["bytes"] == archived_bytes, "aggregates")
    apply(ledger["entries"])
    held = defaultdict(int)
    for k, h in ledger.get("holds", {}).items():
        require(int(k) == h["id"] and h["amount"] > 0, "hold")
        held[account(h["owner"])] += h["amount"]
    require(all(v <= net[k] for k, v in held.items()), "over-reserved")
    require(sum(net.values()) == issued - destroyed, "conservation")
    return {"count": count, "issued": issued, "destroyed": destroyed, "supply": sum(net.values())}


if __name__ == "__main__":
    print(json.dumps(audit(Path(sys.argv[1]))))
