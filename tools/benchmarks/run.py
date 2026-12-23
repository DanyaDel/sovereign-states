"""Run each sample in a new process. Save raw observations before summarising."""
import csv
import os
from pathlib import Path
import random
from statistics import median
import subprocess
import sys

os.chdir(Path(__file__).resolve().parent)
subprocess.run(["cargo", "build", "--release", "--locked"], check=True)
sizes = [1_000, 10_000, 100_000, 1_000_000]
stores = ["bevy", "hecs", "soa"]
pairs = [(n, store) for n in sizes for store in stores]
groups = {key: [] for key in pairs}
rng = random.Random(42)
cpus = os.environ.get("BENCH_CPUS", "0-3")
with Path(sys.argv[1]).open("x", encoding="utf-8") as file:
    writer = csv.writer(file, lineterminator="\n")
    writer.writerow(["store", "n", "rss_delta_kib", "create_ns", "seq_ns", "parallel_ns", "delete_ns"])
    for _ in range(7):
        rng.shuffle(pairs)
        for n, store in pairs:
            row = subprocess.check_output(
                ["taskset", "-c", cpus, "target/release/storage-bench", store, str(n)],
                text=True).strip().split(",")
            if row[:2] != [store, str(n)] or len(row) != 7:
                raise RuntimeError(row)
            writer.writerow(row)
            file.flush()
            groups[n, store].append(list(map(int, row[2:])))
for (n, store), rows in groups.items():
    rss, create, seq, par, delete = map(median, zip(*rows))
    print(f"| {n} | {store} | {rss/1024:.3f} | {create/1e6:.3f} | {seq/1e3:.2f} | {par/1e3:.2f} | {delete/1e6:.3f} |")
