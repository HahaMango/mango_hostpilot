#!/usr/bin/env bash
set -uo pipefail
cd /mnt/d/work/mango_hostpilot
export PATH="$HOME/.cargo/bin:$PATH"

BIN=/home/chiva/.cache/hostpilot-target/debug/hostpilot
PORT=18080
BASE="http://127.0.0.1:${PORT}"
PASS="testpass123"
CFG=/tmp/hp-test.toml
COOKIE=/tmp/hp-cookie.txt

echo "== build =="
cargo build --target-dir /home/chiva/.cache/hostpilot-target --message-format short 2>&1 | tail -2 || exit 1

echo "== hash-password (stdin) =="
HASH=$(printf '%s\n' "$PASS" | "$BIN" hash-password) || exit 1
case "$HASH" in
  \$argon2id\$*) echo "hash ok: ${HASH:0:24}..." ;;
  *) echo "bad hash: $HASH"; exit 1 ;;
esac

cat > "$CFG" <<EOF
listen = "127.0.0.1:${PORT}"
username = "admin"
password_hash = "${HASH}"
session_ttl_hours = 1
docker_socket = "/var/run/docker.sock"
EOF

echo "== start server =="
RUST_LOG=info "$BIN" serve --config "$CFG" >/tmp/hp.log 2>&1 &
PID=$!
trap 'kill $PID 2>/dev/null' EXIT

for i in $(seq 1 50); do
  if curl -sf "$BASE/healthz" >/dev/null; then break; fi
  sleep 0.2
done
echo "healthz: $(curl -s "$BASE/healthz")"

echo "== unauthenticated =="
echo "units no cookie: $(curl -s -o /dev/null -w '%{http_code}' "$BASE/api/systemd/units")"
echo "session no cookie: $(curl -s -o /dev/null -w '%{http_code}' "$BASE/api/session")"

echo "== login =="
LOGIN=$(curl -s -c "$COOKIE" -H 'Content-Type: application/json' \
  -d "{\"username\":\"admin\",\"password\":\"${PASS}\"}" "$BASE/api/login")
echo "login body: $LOGIN"
CSRF=$(printf '%s' "$LOGIN" | python3 -c 'import json,sys; print(json.load(sys.stdin)["csrf"])')
echo "csrf len: ${#CSRF}"

echo "== wrong password =="
echo "status: $(curl -s -o /dev/null -w '%{http_code}' -H 'Content-Type: application/json' -d '{"username":"admin","password":"wrong"}' "$BASE/api/login")"

echo "== session =="
curl -s -b "$COOKIE" "$BASE/api/session"; echo

echo "== system info =="
curl -s -b "$COOKIE" "$BASE/api/system/info" | python3 -m json.tool | head -20

echo "== units =="
curl -s -b "$COOKIE" "$BASE/api/systemd/units?q=journald" | python3 -c 'import json,sys; d=json.load(sys.stdin); print("count:", len(d["units"])); print(d["units"][:1])'

echo "== summary =="
curl -s -b "$COOKIE" "$BASE/api/systemd/summary"; echo

echo "== unit detail =="
curl -s -b "$COOKIE" "$BASE/api/systemd/units/systemd-journald.service" | python3 -c 'import json,sys; d=json.load(sys.stdin); print({k: d[k] for k in ("active_state","sub_state","unit_file_state","main_pid")})'

echo "== csrf enforcement =="
echo "post without csrf: $(curl -s -o /dev/null -w '%{http_code}' -b "$COOKIE" -X POST "$BASE/api/systemd/units/systemd-journald.service/restart")"
echo "post with csrf: $(curl -s -o /dev/null -w '%{http_code}' -b "$COOKIE" -H "X-CSRF-Token: $CSRF" -X POST "$BASE/api/systemd/units/systemd-journald.service/restart")"

echo "== invalid unit name =="
echo "status: $(curl -s -o /dev/null -w '%{http_code}' -b "$COOKIE" "$BASE/api/systemd/units/..%2Fetc%2Fpasswd")"

echo "== logs =="
curl -s -b "$COOKIE" "$BASE/api/systemd/units/systemd-journald.service/logs?lines=3" | python3 -c 'import json,sys; d=json.load(sys.stdin); print("lines:", d["count"], "truncated:", d["truncated"]); print(d["lines"][:1])'

echo "== sse stream (2s) =="
timeout 2 curl -s -N -b "$COOKIE" "$BASE/api/systemd/units/systemd-journald.service/logs/stream" > /tmp/hp-sse.txt || true
echo "sse bytes: $(wc -c < /tmp/hp-sse.txt) events: $(grep -c '^event:' /tmp/hp-sse.txt || true)"

echo "== logout =="
echo "logout: $(curl -s -o /dev/null -w '%{http_code}' -b "$COOKIE" -H "X-CSRF-Token: $CSRF" -X POST "$BASE/api/logout")"
echo "after logout: $(curl -s -o /dev/null -w '%{http_code}' -b "$COOKIE" "$BASE/api/session")"

echo "== docker (daemon may be down) =="
echo "containers: $(curl -s -o /dev/null -w '%{http_code}' -b "$COOKIE" "$BASE/api/docker/containers")"

echo "== server log tail =="
tail -5 /tmp/hp.log
