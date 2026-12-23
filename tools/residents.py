"""Isolated resident lifecycle and LOD 2 benchmark."""
import subprocess
import tempfile
subprocess.run(["cargo", "build", "--release", "--locked", "--example", "residents"], cwd="core", check=True)
for n in (1000, 10000, 100000, 1000000):
    with tempfile.TemporaryDirectory() as path:
        subprocess.run(["core/target/release/examples/residents", str(n), path], check=True)
