"""Replay the two manifest cases against a user-supplied upstream SQLite file."""
import argparse
import hashlib
import json
import subprocess
import shutil
import tempfile
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    args = parser.parse_args()
    database = args.database.resolve(strict=True)
    directory = Path(__file__).resolve().parent
    manifest = json.loads((directory / "chinook-v1.4.5.json").read_text("utf-8"))

    def check_identity():
        with database.open("rb") as source:
            if hashlib.sha256(source.read()).hexdigest() != manifest["sha256"]:
                raise SystemExit("Chinook artifact SHA-256 mismatch")
        for suffix in ("-wal", "-shm", "-journal"):
            if Path(str(database) + suffix).exists():
                raise SystemExit(f"unexpected sidecar for standalone fixture: {suffix}")

    check_identity()
    for case in manifest["cases"]:
        run = subprocess.run(
            ["cargo", "run", "--quiet", "--locked", "--offline", "-p", "sqlite-to-tosumu",
             "--", "probe-table", str(database), case["table"]],
            cwd=directory.parents[2], capture_output=True, text=True, check=False,
        )
        observed = (run.returncode, run.stdout.strip(), run.stderr.strip())
        expected = (case["exit"], case["stdout"], case["stderr"])
        if observed != expected:
            raise SystemExit(f"{case['table']}: expected {expected!r}, observed {observed!r}")
        print(f"{case['table']}: {run.stdout.strip() or run.stderr.strip()}")
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work)
        export = folder / "genres.tsm"
        cargo = ["cargo", "run", "--quiet", "--locked", "--offline", "-p"]
        def invoke(package, *args):
            return subprocess.run(cargo + [package, "--", *map(str, args)], cwd=directory.parents[2],
                                  capture_output=True, text=True, check=False)

        refused = invoke("sqlite-to-tosumu", "export-table", database, "PlaylistTrack", export)
        if refused.returncode != 1 or refused.stderr.strip() != "composite primary keys are unsupported" or export.exists():
            raise SystemExit(f"unexpected composite-key publication outcome: {refused}")
        written = invoke("sqlite-to-tosumu", "export-table", database, "Genre", export)
        if written.returncode or written.stdout.strip() != f"Exported 25 verified rows to {export}":
            raise SystemExit(f"Genre export failed: {written}")
        recipient = folder / "recipient"
        recipient.mkdir()
        received = recipient / "received.tsm"
        shutil.copyfile(export, received)
        lookup = invoke("tosumu-cli", "sql", received, "SELECT GenreId, Name FROM Genre WHERE GenreId = 2")
        if lookup.returncode or lookup.stdout.splitlines()[-1:] != ["2 | 'Jazz'"]:
            raise SystemExit(f"unexpected recipient result: {lookup}")
        print("Export refused PlaylistTrack without output; fresh CLI read Genre 2 as Jazz.")
    check_identity()


if __name__ == "__main__":
    main()
