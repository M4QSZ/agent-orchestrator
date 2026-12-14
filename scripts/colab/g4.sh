# Runs inside a freshly allocated Colab G4. Never run the desktop launcher
# in Colab: Cockpit already owns the session and opens its own SSH tunnel.
set -euo pipefail
mkdir -p /content/maya
cd /content/maya
curl -fsSL --retry 2 --max-time 60 -o start.sh https://raw.githubusercontent.com/alesha-pro/tools/f097202af13ba588b4b2decc556a39de8e8e8dd0/colab-g4-glm53/start.sh
echo 'd3e55d503fc7e88152eacb99e34c162d637fb815153d2c57d281d2ecf22baaac  start.sh' | sha256sum -c -
# Extract only the tier mapping and the remote provisioning block from
# the checked revision. No local allocation, account access, or other tunnels.
sed -n '/^case "\$TIER" in$/,/^esac$/p' start.sh >tiers.sh
awk "/^cat > .*<<'REMOTE_EOF'\$/{block=1;next} /^REMOTE_EOF\$/{exit} block" start.sh >remote.sh
test -s tiers.sh && test -s remote.sh
grep -Fq -- "--host $MAYA_HOST" remote.sh
grep -Fq -- "--port $MAYA_PORT" remote.sh
# Use the exact alias registered in Cockpit. This VM has no previous model to kill.
sed -i -e 's/glm-5.3-flash-uncensored-{tier}bpw/glm-5.3-flash-colab-{tier}/g' -e '/^pkill -f /d' remote.sh
grep -Fq 'glm-5.3-flash-colab-{tier}' remote.sh
bash -n remote.sh
TIER="$MAYA_TIER"
source ./tiers.sh
bash remote.sh "$HF_REPO" "$MODEL_DIR" "$MAYA_CTX" "$SPEC_MIN_P" "$TIER" 0 >server.log 2>&1 || { tail -c 1200 server.log; exit 1; }
curl -fsS --max-time 15 "http://$MAYA_HOST:$MAYA_PORT/v1/models" | grep -Fq "glm-5.3-flash-colab-$TIER"
