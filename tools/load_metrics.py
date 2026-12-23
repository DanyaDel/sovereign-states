"""Extract only counters from the three Dev Flat profiles."""
import json
import re
import sys
from pathlib import Path
for label, filename in zip(("base","pack","mod"),sys.argv[1:],strict=True):
    log=Path(filename).read_text()
    if "PROBE finished" not in log or "BUILD SUCCESSFUL" not in log:
        raise RuntimeError("incomplete "+label)
    results=re.findall(r"NPCLOAD (\d+) (\d+) (\d+) (\d+) nav_ns=(\d+) calls=(\d+) gc_ms=(\d+) .VmHWM:\s+(\d+) kB, VmRSS:\s+(\d+)",log)
    if not results:
        raise RuntimeError("no measurements")
    for row in results:
        n,p50,p95,p99,nav,calls,gc,peak,rss=map(int,row)
        print(json.dumps(dict(profile=label,n=n,mspt=[x/1e6 for x in (p50,p95,p99)],
            nav_ns=nav,calls=calls,gc_ms=gc,peak_kib=peak,rss_kib=rss)))
