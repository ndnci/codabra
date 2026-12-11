#!/usr/bin/env bash
# Runs the conformance suite against one target: generates the application of app/ with that
# target, builds and starts its Docker image, then runs the HTTP tests of tests/ with hurl.
#
#   conformance/run.sh go
#
# CODABRA is the codabra binary to use (default: target/debug/codabra, built if missing).
set -euo pipefail

target="${1:?usage: conformance/run.sh <target>}"
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(dirname "$here")"
codabra="${CODABRA:-$repo/target/debug/codabra}"
hurl_image="${HURL_IMAGE:-ghcr.io/orange-opensource/hurl:8.1.0}"

if [[ ! -x "$codabra" ]]; then
  cargo build --manifest-path "$repo/Cargo.toml" --package codabra-cli
fi

work="$(mktemp -d)"
name="codabra-conformance-$target-$$"
cleanup() {
  docker rm -f "$name" >/dev/null 2>&1 || true
  docker network rm "$name" >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

cp -R "$here/app/." "$work/"
"$codabra" --dir "$work" generate --target "$target"

# The pack's own check: formatting and static analysis with the language's tools.
check="$("$codabra" --dir "$work" targets --format json | jq -c --arg pack "$target" '.[] | select(.pack.name == $pack) | .check // empty')"
if [[ -n "$check" ]]; then
  echo "checking the generated code with $(jq -r .image <<<"$check")"
  docker run --rm --user "$(id -u):$(id -g)" --env HOME=/tmp --volume "$work/build/$target:/src" --workdir /src \
    --entrypoint sh "$(jq -r .image <<<"$check")" -c "$(jq -r .command <<<"$check")"
fi

docker build --quiet --tag "$name" "$work/build/$target" >/dev/null
docker network create "$name" >/dev/null
docker run --detach --name "$name" --network "$name" "$name" >/dev/null

status=0
docker run --rm --network "$name" --volume "$here/tests:/tests:ro" "$hurl_image" \
  --test --jobs 1 --color --variable "base=http://$name:8080" --glob "/tests/*.hurl" || status=$?
if [[ $status -ne 0 ]]; then
  echo "--- server log ---" >&2
  docker logs "$name" >&2 || true
fi
exit "$status"
