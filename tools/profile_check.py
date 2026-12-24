"""Validate the packaged profile, killing only its first confirmed child on request."""
import json
import os
from pathlib import Path
import re
import signal
import sys

profile = Path(sys.argv[1]).resolve(strict=True)
map_test = sys.argv[2].startswith("--map")
crash = sys.argv[2] in ("--crash","--map-crash","--map-ru")
before_reload = None
def territory():
    atlas = json.loads((profile / "saves/Dev Flat/sovereign-core/state").read_bytes()[9:])["meta"]["atlas"]
    lands = {k:v["land"] for k,v in atlas["dimensions"]["minecraft:overworld"].items()
             if v["land"]["sovereignty"]}
    return atlas["towns"],atlas["countries"],lands
sessions = []
stops = 0
events = []
sockets = []
first_fd = None
checkpoints = []
paused_ticks = []
terrain_steps=[]
stores=[]
delivered=False
before_crash = None
def residents():
    snap=json.loads((profile/"saves/Dev Flat/sovereign-core/state").read_bytes()[9:])
    data=[(i,r["Resident"]) for i,r in snap["rows"] if "Resident" in r]
    if len({r["uuid"] for i,r in data})!=len(data): raise RuntimeError("Duplicate NPC")
    return {r["uuid"]:(i,r["person"]["name"],r["lod"],r["elapsed"],r["status"]) for i,r in data}
for line in sys.stdin:
    print(line, end="", flush=True)
    if "STORE verified delivery" in line:
        delivered=True
    match_store = re.search(r"STORE (reserved|unloaded|recovered) ([a-f0-9-]+)",line)
    if match_store:
        stores.append(match_store.groups())
    if "TRAVEL away=" in line:
        terrain_steps.append(residents())
    paused = re.search(r"Tick (\d+) checkpoint \d+ paused true", line)
    if paused:
        paused_ticks.append(int(paused[1]))
    checkpoint = re.search(r"Core checkpoint=(\d+) players=1 citizens=\d+", line)
    if checkpoint:
        checkpoints.append(int(checkpoint[1]))
    if "MAPTEST shot=5 " in line:
        before_reload = territory()
    if first_fd is not None and (("Territory result OK #2" in line) if map_test else (checkpoint and checkpoints[-1] > 0)):
        if map_test:
            before_crash = residents()
        signal.pidfd_send_signal(first_fd, signal.SIGKILL)
        os.close(first_fd)
        first_fd = None
        print("Injected crash after player checkpoint", checkpoints[-1], flush=True)
    if "PROBE " in line:
        events.append(line.split("PROBE ")[1].strip().split(" /")[0].removesuffix(" .baseline"))
    if "Sovereign Core stopped cleanly" in line:
        stops += 1
    match = re.search(r"handshake and pong OK pid=(\d+) world=([a-f0-9-]+) session=([a-f0-9-]+)", line)
    if not match:
        continue
    pid, world, session = match.groups()
    if stops != int(len(sessions) == (2 if crash else 1)):
        raise RuntimeError("Unexpected handshake order")
    sessions.append((pid, world, session))
    proc = Path("/proc") / pid
    fd = os.pidfd_open(int(pid))
    try:
        if (proc / "cwd").resolve() != profile or not (proc / "exe").samefile("../core/target/debug/sovereign-core"):
            raise RuntimeError("Unexpected process")
        sockets.append(Path(os.fsdecode((proc / "cmdline").read_bytes().split(b"\0")[1])))
        if crash and len(sessions) == 1:
            first_fd = os.dup(fd)
    finally:
        os.close(fd)

if sys.argv[2] in ("--baseline","--load-base","--load-pack"):
    if events != ["packaged", "marker placed", "marker restored", "finished"] or sessions:
        raise RuntimeError("baseline")
    sys.exit(0)
expected = 3 if crash else 2
if events != ["packaged", "marker placed", "marker restored", "finished"] or stops != 2:
    raise RuntimeError((events, stops))
if (len(sessions) != expected or len({s[0] for s in sessions}) != expected
        or len({s[1] for s in sessions}) != 1 or len({s[2] for s in sessions}) != expected):
    raise RuntimeError(sessions)
if any((Path("/proc") / pid).exists() for pid, _, _ in sessions) or any(p.parent.exists() for p in sockets):
    raise RuntimeError("Core process or socket directory survived")
snapshot = json.loads((profile / "saves/Dev Flat/sovereign-core/state").read_bytes()[9:])
rows = snapshot["rows"]
if (len(checkpoints) < 3 or checkpoints != sorted(checkpoints)
        or snapshot["meta"]["checkpoint"] != checkpoints[-1]
        or snapshot["meta"]["world"] != sessions[-1][1]
        or len({i for i, _ in rows}) != len(rows)
        or sum("Citizen" in data for _, data in rows) != 0
        or sum("PlayerCitizen" in data for _, data in rows) != 1):
    raise RuntimeError("Checkpoint verification failed")
if sys.argv[2] == "--pause":
    if len(paused_ticks) < 2 or len(set(paused_ticks)) != 1 or checkpoints[-1] <= paused_ticks[0]:
        raise RuntimeError(("pause failure", paused_ticks))
    print("PASS pause/resume", paused_ticks)
if map_test:
    towns, countries, lands = territory()
    if (before_reload != (towns,countries,lands) or not towns["1"]["village"]
            or countries["2"]["members"] != [1,3] or len(towns)!=2
            or countries["2"]["capital"]!=1 or len(lands)<=41
            or any(not (profile/"screenshots"/f"atlas-{n}.png").exists() for n in (3,4,5,8))):
        raise RuntimeError("Map reload failed")
    print("PASS village, federation, land and reload",len(lands))
print("PASS packaged profile, world round trip and cleanup", expected, "processes")
if sys.argv[2]=="--terrain":
    if [k for k,_ in stores]!=["reserved","unloaded","recovered"] or len(set(v for _,v in stores))!=1:
        raise RuntimeError(("warehouse unload", stores))
    print("PASS warehouse unload, identity and release")
    trade=snapshot["meta"]["trades"]["records"]["1"]
    assert delivered and trade["phase"]=={"Settled":2}
    ledger=snapshot["meta"]["ledger"]
    assert not ledger["holds"] and len(ledger["entries"])==2
    payment=ledger["entries"][1]["order"]
    assert payment["amount"]==20 and payment["from"]==trade["terms"]["buyer"] and payment["to"]==trade["terms"]["seller"]
    print("PASS physical sale and ledger after reload")
    start,away=terrain_steps
    end=residents()
    stable=[u for u in start if u in away and u in end and start[u][2]<2 and away[u][2]==2 and end[u][2]<2
        and start[u][:2]==away[u][:2]==end[u][:2] and start[u][3]<end[u][3]]
    if not stable:
        raise RuntimeError(("No round trip",len(start),len(away),len(end)))
    print("PASS natural terrain LOD round trip",len(stable))
if map_test:
    if crash:
        after = residents()
        if not before_crash or any(after.get(u, ())[:2] != record[:2] for u, record in before_crash.items()):
            raise RuntimeError("Lost NPC identity across crash")
        print("PASS stable identities across SIGKILL and reload", len(before_crash))
    assert snapshot["meta"]["passports"] and residents()
    firm = snapshot["meta"]["companies"]["firms"]["1"]
    assert firm["state"] == "Active" and firm["name"] == "Coast Mill"
    entries = [e["order"] for e in snapshot["meta"]["ledger"]["entries"]]
    assert [o["amount"] for o in entries] == [50,40,10]
    assert entries[1]["to"] == entries[2]["from"] == {"enterprise":1}
    print("PASS registered enterprise, pause/resume, capital 30 after reload")
    assert all((profile/"screenshots"/(name+".png")).exists() for name in ("citizen","demography"))
    print("PASS citizens, player citizenship and UI",len(residents()))
if sys.argv[2]=="--society":
    data=[r["Resident"] for _,r in rows if "Resident" in r]
    school=snapshot["meta"]["schools"]["2"]
    assert school["lessons"]>0
    assert snapshot["meta"]["atlas"]["towns"]["2"]["y"]>=90
    assert any(r["status"]=="DEATH" for r in data)
    assert any(len(r["person"].get("parents",[]))==2 and r["person"].get("education",0)>0 for r in data)
    assert any(r["person"].get("home")==1 and r["person"].get("previous_home")==2 for r in data)
    print("PASS island school, birth, lesson, migration and death",school["lessons"])
if sys.argv[2]=="--factory":
    assert (profile/"screenshots/wallet.png").is_file()
    job=snapshot["meta"]["labor"]["records"]["1"]
    assert job["input"]=="minecraft:wheat" and job["output"][0]=="create:wheat_flour" and 1<=job["output"][1]<=3, job
    assert job["status"]=={"Paid":3}, job
    ledger=snapshot["meta"]["ledger"]
    assert not ledger["holds"] and len(ledger["entries"])==5
    payment=ledger["entries"][2]["order"]
    assert payment["from"]=={"enterprise":1} and payment["amount"]==12
    assert payment["to"]=={"citizen":job["worker"]}
    assert delivered and dict(rows)[job["worker"]]["Resident"]["deliveries"]==1
    flour,bread=[e["order"] for e in ledger["entries"][3:]]
    assert flour["from"]==ledger["entries"][0]["order"]["to"] and flour["amount"]==6
    assert bread["from"]==payment["to"] and bread["amount"]==4
    assert flour["to"]==bread["to"]==payment["from"]
    assert dict(rows)[job["worker"]]["Resident"]["person"]["needs"][0]>=90
    print("PASS mill shift, wage 12, flour sold for 6, bread consumed for 4, reload")
