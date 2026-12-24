"""Read the barrel, worker and machine in an isolated GameTest after Runtime.halt."""
import io
import struct
import sys
import uuid
import zlib
from pathlib import Path


def nbt(payload):
    stream = io.BytesIO(payload)

    def number(fmt):
        return struct.unpack(">" + fmt, stream.read(struct.calcsize(">" + fmt)))[0]

    def string():
        return stream.read(number("H")).decode("utf8", "replace")

    def read(kind):
        if 1 <= kind <= 6:
            return number("bhiqfd"[kind - 1])
        if kind == 8:
            return string()
        if kind == 10:
            data = {}
            while child := number("B"):
                key = string()
                data[key] = read(child)
            return data
        if kind == 9:
            child = number("B")
        else:
            child = {7: 1, 11: 3, 12: 4}[kind]
        return [read(child) for _ in range(number("i"))]

    tag = number("B")
    string()
    return read(tag)


def chunk(folder, x, z):
    path = folder / f"r.{x//512}.{z//512}.mca"
    with path.open("rb") as f:
        f.seek(4 * ((x//16 % 32) + 32 * (z//16 % 32)))
        offset = int.from_bytes(f.read(3), "big")
        assert offset >= 2
        f.seek(offset * 4096)
        size = int.from_bytes(f.read(4), "big")
        assert f.read(1) == b"\x02"
        return nbt(zlib.decompress(f.read(size - 1)))


def check(log):
    line, = [s for s in Path(log).read_text().splitlines() if s.startswith("MILLHALT ")]
    _, stage, x, y, z, worker, folder = line.split(maxsplit=6)
    stage, x, y, z = map(int, (stage, x, y, z))
    root = Path(folder) / "world"
    assert root.parent.name.startswith("gametest-")
    def block(bx):
        return next(b for b in chunk(root / "region", bx, z)["block_entities"]
                    if (b["x"], b["y"], b["z"]) == (bx, y, z))
    barrel = block(x)
    machine = block(x+1)
    actor, = [e for e in chunk(root / "entities", x+1, z+1)["Entities"]
              if e.get("UUID") == list(struct.unpack(">4i", uuid.UUID(worker).bytes))]
    tag = next(t for t in barrel.values() if isinstance(t, dict) and "sovereign_stage" in t)
    assert tag["sovereign_stage"] == stage
    assert ("sovereign_order" in tag) == (stage != 4)
    def count(items, name):
        return sum(item["count"] for item in items if item["id"] == name)
    inventories = [barrel["Items"], actor["Inventory"], machine["InputInventory"]["Items"],
                   machine["OutputInventory"]["Items"]]
    wheat = [count(inv, "minecraft:wheat") for inv in inventories]
    flour = [count(inv, "create:wheat_flour") for inv in inventories]
    assert wheat == [[2,0,0,0], [1,1,0,0], [1,0,1,0], [1,0,0,0], [1,0,0,0]][stage], wheat
    if stage < 3:
        assert sum(flour) == 0
    else:
        assert flour[4-stage] > 0 and sum(flour) == flour[4-stage], flour
    print("PASS JVM checkpoint", stage, "wheat", wheat, "flour", flour)


if __name__ == "__main__":
    for log in sys.argv[1:]:
        check(log)
