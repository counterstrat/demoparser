#!/usr/bin/env bash
# Regenerate ignored parser/src/protos/ from GameTracking-CS2 protos (upstream HEAD by default).
# Usage: tools/generate-protos.sh [BLOOD_SOURCE_DIR]
# Requires blood 0.0.29 and protoc 21.12 on PATH.
# BLOOD_SOURCE_DIR is a checkout of anomalyco/blood at v0.0.29; if omitted, one is cloned into a temp directory.
# Set GAMETRACKING_COMMIT=<full 40-char sha> to override the SteamTracking/GameTracking-CS2 upstream HEAD checkout
# (repo moved from SteamDatabase/GameTracking-CS2). The sha must be reachable from advertised refs; GitHub refuses
# fetching unadvertised history.
set -euo pipefail

ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
BLOOD_REPO="https://github.com/anomalyco/blood.git"
BLOOD_TAG="v0.0.29"
GAMETRACKING_REPO="https://github.com/SteamTracking/GameTracking-CS2.git"
GAMETRACKING_REF="${GAMETRACKING_COMMIT:-HEAD}"
PROTO_FILES=(networkbasetypes.proto netmessages.proto)

if [ "$#" -gt 1 ]; then
  echo "usage: tools/generate-protos.sh [BLOOD_SOURCE_DIR]" >&2
  exit 2
fi
command -v blood >/dev/null || { echo "generate-protos: blood is not on PATH" >&2; exit 1; }
command -v protoc >/dev/null || { echo "generate-protos: protoc is not on PATH" >&2; exit 1; }

workdir=$(mktemp -d "${TMPDIR:-/tmp}/generate-protos.XXXXXX")
trap 'rm -rf "$workdir"' EXIT

if [ "$#" -eq 1 ]; then
  blood_src=$(CDPATH='' cd -- "$1" && pwd)
else
  blood_src="$workdir/blood"
  git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$BLOOD_TAG" "$BLOOD_REPO" "$blood_src"
fi

game_dir="$workdir/GameTracking-CS2"
git init --quiet "$game_dir"
git -C "$game_dir" remote add origin "$GAMETRACKING_REPO"
git -C "$game_dir" fetch --quiet --depth 1 --filter=blob:none origin "$GAMETRACKING_REF"
git -C "$game_dir" sparse-checkout init --no-cone
git -C "$game_dir" sparse-checkout set '/Protobufs/'
git -C "$game_dir" -c advice.detachedHead=false checkout --quiet --detach FETCH_HEAD

resolved_commit=$(git -C "$game_dir" rev-parse HEAD)
commit_subject=$(git -C "$game_dir" log -1 --format=%s)
if [ "${#commit_subject}" -gt 100 ]; then
  commit_subject="${commit_subject:0:97}..."
fi
echo "Generating parser/src/protos from GameTracking-CS2 ${resolved_commit}: ${commit_subject}"
(cd "$blood_src/apps/bproto" && blood build bproto.main -o "$workdir/bproto")
(cd "$ROOT/tools/proto-normalize" && blood build proto_normalize.main -o "$workdir/proto-normalize")

rm -rf "$ROOT/parser/src/protos"
mkdir -p "$ROOT/parser/src/protos"
"$workdir/proto-normalize" regen \
  --bproto "$workdir/bproto" \
  --proto-path "$game_dir/Protobufs" \
  --out "$ROOT/parser/src/protos" \
  "${PROTO_FILES[@]}"
