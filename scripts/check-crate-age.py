"""Check the release time of each crates.io version in Cargo.lock."""

from concurrent.futures import ThreadPoolExecutor
from datetime import UTC, datetime, timedelta
import json
from pathlib import Path
import subprocess
import tomllib

LOCK = Path(__file__).resolve().parents[1] / "backend/Cargo.lock"
CUTOFF = datetime.now(UTC) - timedelta(days=7)


def sparse_path(name):
    if len(name) < 3:
        return f"{len(name)}/{name}"
    if len(name) == 3:
        return f"3/{name[0]}/{name}"
    return f"{name[:2]}/{name[2:4]}/{name}"


def check(package):
    name, version = package["name"], package["version"]
    # Cargo's crates.io sparse index includes the publication timestamp.
    data = subprocess.check_output([
        "curl", "--fail", "--silent", "--show-error", "--retry", "2",
        "--max-time", "20", f"https://index.crates.io/{sparse_path(name.lower())}",
    ])
    for line in data.splitlines():
        release = json.loads(line)
        if release["vers"] != version:
            continue
        published = datetime.fromisoformat(release["pubtime"])
        if published > CUTOFF:
            return f"{name} {version} was released on {published.isoformat()}"
        return None
    return f"{name} {version} was not found in the crates.io index"


def main():
    with LOCK.open("rb") as lock:
        packages = tomllib.load(lock)["package"]
    registry = "registry+https://github.com/rust-lang/crates.io-index"
    with ThreadPoolExecutor(max_workers=12) as executor:
        failures = [error for error in executor.map(check, (
            package for package in packages if package.get("source") == registry
        )) if error]
    if failures:
        raise SystemExit("Crate release age check failed:\n" + "\n".join(failures))
    print("All locked crates.io versions are at least seven days old.")


if __name__ == "__main__":
    main()
