"""Summarise matched isolated runs without retaining user or process identifiers."""
import json
from pathlib import Path
import re
import sys
from statistics import mean

for label, filename in zip(("baseline", "mod"), sys.argv[1:], strict=True):
    log = Path(filename).read_text()
    samples = re.findall(r"MSPT ns (\[[0-9, ]+\])", log)
    if len(samples) != 2 or "PROBE finished" not in log or "BUILD SUCCESSFUL" not in log:
        raise RuntimeError("Incomplete profile")
    for session, raw in enumerate(samples):
        times = sorted(json.loads(raw))
        print(json.dumps(dict(profile=label, session=session+1, count=len(times),
                              mean_ms=mean(times)/1e6,
                              percentiles_ms=[times[(len(times)*p+99)//100-1]/1e6 for p in (50,95,99)],
                              ticks_ns=times)))
    if label == "mod":
        ipc = re.findall(r"IPC calls=(\d+) mean_us=(\d+)", log)
        if len(ipc) != 2:
            raise RuntimeError("Missing IPC metrics")
        for calls, avg in ipc:
            print(json.dumps(dict(calls=int(calls), ipc_mean_us=int(avg))))
