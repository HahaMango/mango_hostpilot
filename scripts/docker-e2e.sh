#!/usr/bin/env bash
set -uo pipefail
cd /mnt/d/work/mango_hostpilot
export PATH="$HOME/.cargo/bin:$PATH"
BIN=/home/chiva/.cache/hostpilot-target/debug/hostpilot
PORT=18081
BASE="http://127.0.0.1:${PORT}"
PASS="testpass123"
CFG=/tmp/hp-docker.toml
COOKIE=/tmp/hp-docker-cookie.txt

HASH=$(printf '%s\n' "$PASS" | "$BIN" hash-password) || exit 1
cat > "$CFG" <<EOF
listen = "127.0.0.1:${PORT}"
username = "admin"
password_hash = "${HASH}"
session_ttl_hours = 1
docker_socket = "/var/run/docker.sock"
EOF

"$BIN" serve --config "$CFG" >/tmp/hp-docker.log 2>&1 &
PID=$!
trap 'kill $PID 2>/dev/null' EXIT
for i in $(seq 1 50); do curl -sf "$BASE/healthz" >/dev/null && break; sleep 0.2; done

LOGIN=$(curl -s -c "$COOKIE" -H 'Content-Type: application/json' \
  -d "{\"username\":\"admin\",\"password\":\"${PASS}\"}" "$BASE/api/login")
CSRF=$(printf '%s' "$LOGIN" | python3 -c 'import json,sys; print(json.load(sys.stdin)["csrf"])')
H=(-b "$COOKIE" -H "X-CSRF-Token: $CSRF")

code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }

echo "== docker info =="
curl -s -b "$COOKIE" "$BASE/api/system/info" | python3 -c 'import json,sys; print(json.load(sys.stdin)["docker"])'

echo "== summary =="
curl -s -b "$COOKIE" "$BASE/api/docker/summary"; echo

echo "== fixtures via CLI =="
docker rm -f hp-test >/dev/null 2>&1 || true
docker pull -q busybox:latest >/dev/null 2>&1 || true
docker run -d --name hp-test busybox sh -c 'echo hp-ready; sleep 600' >/dev/null
docker network create hp-test-net >/dev/null 2>&1 || true
docker volume create hp-test-vol >/dev/null

echo "== containers =="
curl -s -b "$COOKIE" "$BASE/api/docker/containers?all=true&q=hp-test" \
  | python3 -c 'import json,sys; d=json.load(sys.stdin)["containers"]; print("count:",len(d)); print({k:d[0][k] for k in ("state","status","image")})'
CID=$(docker inspect -f '{{.Id}}' hp-test)

echo "== inspect =="
curl -s -b "$COOKIE" "$BASE/api/docker/containers/$CID" \
  | python3 -c 'import json,sys; d=json.load(sys.stdin); print({k:d[k] for k in ("name","status","running","restart_count")})'

echo "== lifecycle =="
echo "stop: $(code "${H[@]}" -X POST "$BASE/api/docker/containers/$CID/stop")"
echo "start: $(code "${H[@]}" -X POST "$BASE/api/docker/containers/$CID/start")"
echo "restart: $(code "${H[@]}" -X POST "$BASE/api/docker/containers/$CID/restart")"
echo "pause: $(code "${H[@]}" -X POST "$BASE/api/docker/containers/$CID/pause")"
echo "unpause: $(code "${H[@]}" -X POST "$BASE/api/docker/containers/$CID/unpause")"
echo "conflict (pause stopped): $(code "${H[@]}" -X POST "$BASE/api/docker/containers/$CID/stop") then pause: $(code "${H[@]}" -X POST "$BASE/api/docker/containers/$CID/pause")"

echo "== logs =="
curl -s -b "$COOKIE" "$BASE/api/docker/containers/$CID/logs?lines=5" \
  | python3 -c 'import json,sys; d=json.load(sys.stdin); print("count:",d["count"], "truncated:",d["truncated"]); print(d["lines"][:2])'

echo "== logs stream (2s) =="
timeout 2 curl -s -N -b "$COOKIE" "$BASE/api/docker/containers/$CID/logs/stream" > /tmp/hp-dlog.txt || true
echo "events: $(grep -c '^event:' /tmp/hp-dlog.txt || true)"

echo "== delete running without force =="
echo "status: $(code "${H[@]}" -X DELETE "$BASE/api/docker/containers/$CID")"
echo "force delete: $(code "${H[@]}" -X DELETE "$BASE/api/docker/containers/$CID?force=true&volumes=true")"
echo "container gone: $(docker ps -a --filter name=hp-test --format '{{.Names}}' | wc -l)"

echo "== images =="
curl -s -b "$COOKIE" "$BASE/api/docker/images" \
  | python3 -c 'import json,sys; d=json.load(sys.stdin)["images"]; print("count:",len(d)); print([i["tags"] for i in d][:3])'

echo "== pull via SSE (hello-world) =="
timeout 40 curl -s -N -b "$COOKIE" "$BASE/api/docker/images/pull/stream?image=hello-world:latest" > /tmp/hp-pull.txt || true
echo "events: $(grep -c '^event:' /tmp/hp-pull.txt || true) end: $(grep -c '^event: end' /tmp/hp-pull.txt || true)"
docker images hello-world --format '{{.Repository}}:{{.Tag}}'

echo "== networks =="
curl -s -b "$COOKIE" "$BASE/api/docker/networks" \
  | python3 -c 'import json,sys; d=json.load(sys.stdin)["networks"]; print("count:",len(d)); print([n for n in d if n["name"]=="hp-test-net"])'
NID=$(docker network inspect -f '{{.Id}}' hp-test-net)
echo "delete network: $(code "${H[@]}" -X DELETE "$BASE/api/docker/networks/$NID")"
echo "delete bridge (in use): $(code "${H[@]}" -X DELETE "$BASE/api/docker/networks/$(docker network inspect -f '{{.Id}}' bridge)")"

echo "== volumes =="
curl -s -b "$COOKIE" "$BASE/api/docker/volumes" \
  | python3 -c 'import json,sys; d=json.load(sys.stdin)["volumes"]; print("count:",len(d)); print([v for v in d if v["name"]=="hp-test-vol"])'
echo "delete volume: $(code "${H[@]}" -X DELETE "$BASE/api/docker/volumes/hp-test-vol")"

echo "== static SPA =="
echo "index: $(code "$BASE/")  asset-free 404: $(code "$BASE/api/nope")"
curl -s "$BASE/" | head -c 120; echo

tail -3 /tmp/hp-docker.log
