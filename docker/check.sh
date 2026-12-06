#!/usr/bin/env bash
# Run the gate (or any command) in the build container, as the host user, on
# the mounted repository. Builds the image the first time and whenever
# docker/Dockerfile changes.
#
#   docker/check.sh                      # cargo xtask check
#   docker/check.sh cargo xtask check --quick
#   docker/check.sh cargo test -p diurna-app
#
# The container keeps its own target/ (the volume diurna-target, mounted over
# the repository's target/) and its own cargo registry (diurna-cargo), so host
# and container builds never overwrite each other. `docker volume rm
# diurna-target diurna-cargo` frees the space.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
tag="diurna-build:$(sha256sum "$root/docker/Dockerfile" | cut -c1-12)"
if ! docker image inspect "$tag" >/dev/null 2>&1; then
  docker build -t "$tag" -t diurna-build:latest "$root/docker"
fi
[ $# -gt 0 ] || set -- cargo xtask check
tty=()
[ -t 0 ] && [ -t 1 ] && tty=(-it)
exec docker run --rm "${tty[@]}" \
  --user "$(id -u):$(id -g)" \
  -v "$root:/work" \
  -v diurna-target:/work/target \
  -v diurna-cargo:/cargo \
  -w /work \
  "$tag" "$@"
