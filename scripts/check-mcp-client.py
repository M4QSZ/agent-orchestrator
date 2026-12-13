"""Exercise discovery, delegated reads and Codex startup without making a model request."""

import argparse
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import time
import uuid


def check(binary, home, codex):
    env = {k: v for k, v in os.environ.items() if not k.startswith("COCKPIT_")}
    env.update(HOME=str(home), USERPROFILE=str(home), LOCALAPPDATA=str(home),
               XDG_STATE_HOME=str(home), CODEX_HOME=str(home / ".codex"),
               COCKPIT_PERMISSION_PROFILE="read_only", COCKPIT_DELEGATE_DEPTH="1",
               COCKPIT_LEAN_SUBAGENT="1")
    (home / ".codex").mkdir()
    secret = str(uuid.uuid4())
    (home / "fixture.txt").write_text(secret, encoding="utf-8")
    meta = {"io.modelcontextprotocol/protocolVersion": "2026-07-28"}

    def rpc(method, **params):
        request = dict(jsonrpc="2.0", id=str(uuid.uuid4()), method=method,
                       params=dict(params, _meta=meta))
        process.stdin.write(json.dumps(request) + "\n")
        process.stdin.flush()
        response = json.loads(process.stdout.readline())
        assert response["id"] == request["id"] and "error" not in response, method
        return response["result"]

    def start():
        return subprocess.Popen([binary, "--mcp-bridge"], cwd=home, env=env,
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                text=True, encoding="utf-8")

    with start() as process:
        discover = rpc("server/discover")
        assert discover["cacheScope"] == "private" and discover["ttlMs"] == 0
        assert discover["resultType"] == "complete"
        assert meta["io.modelcontextprotocol/protocolVersion"] in discover["supportedVersions"]
        assert discover["_meta"]["io.modelcontextprotocol/serverInfo"]["name"] == "cockpit"
        listed = rpc("tools/list")
        tools = {tool["name"] for tool in listed["tools"]}
        assert {"fs_tree", "fs_read_range", "fs_fast_context"} <= tools
        assert not tools.intersection({"fs_patch", "cockpit_delegate_agent", "pc_act"})
        read = rpc("tools/call", name="fs_read_range", arguments={"path": "fixture.txt"})
        assert secret in read["content"][0]["text"]
        assert rpc("resources/list")["resources"] == []
        process.stdin.close()
        assert process.wait(timeout=10) == 0
    print("Discovery and delegated read OK")

    env.update(COCKPIT_DELEGATE_DEPTH="0", COCKPIT_LEAN_SUBAGENT="0")
    with start() as process:
        init = rpc("initialize", protocolVersion="2025-03-26", capabilities={},
                   clientInfo={"name": "cockpit-smoke", "version": "1"})
        assert init["protocolVersion"] == "2025-03-26"
        queries = ["fs_tree", "fs_read_range", "cockpit_tool_search", "cockpit_doc"]
        timings = []
        for query in queries * 20:
            before = time.perf_counter_ns()
            result = rpc("tools/call", name="cockpit_tool_search", arguments={"query": query})
            timings.append((time.perf_counter_ns() - before) / 1000)
            assert [t["name"] for t in json.loads(result["content"][0]["text"])] == [query]
        process.stdin.close()
        assert process.wait(timeout=10) == 0
    print(f"Legacy initialization and exact lookup OK, median {statistics.median(timings[1:]):.0f} us")

    if codex:
        # An optional server can fail silently. Mark it required for this check only.
        for nested in ["0", "1"]:
            args = [codex, "debug", "prompt-input",
                    "-c", "mcp_servers.cockpit.required=true",
                    "-c", "mcp_servers.cockpit.command=" + json.dumps(str(binary), ensure_ascii=False),
                    "-c", 'mcp_servers.cockpit.args=["--mcp-bridge"]',
                    "-c", 'mcp_servers.cockpit.env={COCKPIT_PERMISSION_PROFILE="read_only",'
                    f'COCKPIT_DELEGATE_DEPTH="{nested}",COCKPIT_LEAN_SUBAGENT="{nested}"}}',
                    "QA"]
            out = subprocess.run(args, cwd=home, env=env, check=True, timeout=60,
                                 stdout=subprocess.PIPE, stdin=subprocess.DEVNULL)
            assert b"mcp__cockpit" in out.stdout
        print("Codex required-server checks OK")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--codex", action="store_true", help="Also require Codex CLI")
    options = parser.parse_args()
    cli = shutil.which("codex") if options.codex else None
    if options.codex and not cli:
        parser.error("codex is not installed")
    with tempfile.TemporaryDirectory(prefix="cockpit-mcp-qa-") as directory:
        check(options.binary.resolve(strict=True), Path(directory), cli)
