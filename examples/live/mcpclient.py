#!/usr/bin/env python3
# Copyright (c) 2026 Rolid spol. s r.o.
# SPDX-License-Identifier: AGPL-3.0-only
"""A scripted client of the MCP server of Rolidium: it starts `rolidium mcp [--live]` and makes the same JSON-RPC calls that an AI agent (Claude Code, Claude Desktop) makes:
initialize, tools/list and tools/call. Used by the window tests of the live MCP and to build the examples (chassis.py, aircraft.py next to it): the calls are exactly what an agent would send."""
import base64, json, os, subprocess, sys, threading, time


class Mcp:
    def __init__(self, binary, root, live=True, env=None, timeout=600, extra=None):
        e = dict(os.environ)
        if env:
            e.update(env)
        args = [binary, "mcp", "--root", root]
        if live:
            args.insert(2, "--live")
        # more options of the server (`--timeout 5`: a long call becomes a job sooner)
        args += list(extra or [])
        self.p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=e, text=True, bufsize=1)
        self.next_id = 1
        self.timeout = timeout
        self.log = []   # (tool, args, text, is_error)
        self.lock = threading.Lock()
        threading.Thread(target=self._drain_err, daemon=True).start()
        self.stderr_text = []
        r = self.rpc("initialize", {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "scripted-agent", "version": "1"}})
        self.server_info = r.get("serverInfo")
        self._send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def _drain_err(self):
        for line in self.p.stderr:
            self.stderr_text.append(line)

    def _send(self, msg):
        self.p.stdin.write(json.dumps(msg) + "\n")
        self.p.stdin.flush()

    def rpc(self, method, params=None):
        with self.lock:
            i = self.next_id
            self.next_id += 1
            self._send({"jsonrpc": "2.0", "id": i, "method": method, "params": params or {}})
            t0 = time.time()
            while True:
                line = self.p.stdout.readline()
                if not line:
                    raise RuntimeError("the server ended: " + "".join(self.stderr_text)[-400:])
                msg = json.loads(line)
                if msg.get("id") == i:
                    if "error" in msg:
                        raise RuntimeError(f"{method}: {msg['error']}")
                    return msg["result"]
                if time.time() - t0 > self.timeout:
                    raise RuntimeError("timeout")

    def tools(self):
        return self.rpc("tools/list")["tools"]

    def call(self, tool, **args):
        """Returns (text, is_error, image_png_bytes_or_None)."""
        t0 = time.time()
        r = self.rpc("tools/call", {"name": tool, "arguments": args})
        if os.environ.get("MCP_TIMES") and time.time() - t0 > 1.0:
            print(f"  [{time.time() - t0:.1f} s] {tool} {json.dumps(args)[:100]}", flush=True)
        text = "\n".join(c.get("text", "") for c in r.get("content", []) if c.get("type") == "text")
        img = None
        for c in r.get("content", []):
            if c.get("type") == "image":
                img = base64.b64decode(c["data"])
        self.log.append((tool, args, text, bool(r.get("isError"))))
        return text, bool(r.get("isError")), img

    def ok(self, tool, **args):
        text, err, img = self.call(tool, **args)
        if err:
            raise RuntimeError(f"{tool} {args}: {text}")
        return text

    def bodies_named(self):
        """The bodies (number -> name) as the answers of the calls so far tell them, without asking describe_model: a call that changes the model answers with `body N 'Name' new` for what
        it made and `Deleted: body N 'Name'` for what it took away (the numbers do not change when another body is deleted). Learned from the log, so the cost is nothing."""
        import re
        done = getattr(self, "_learned", 0)
        names = getattr(self, "_names", {})
        for tool, args, text, err in self.log[done:]:
            if err:
                continue
            if tool == "new_document" or tool == "open_document":
                names.clear()
            m = re.search(r"Changed: (.*?)(?:\. Deleted:|\. Now |$)", text, re.S)
            if not m and text.startswith("body "):
                # a tool that makes a body starts with the body: "body 3 'Box' new (...). Now ..."
                m = re.match(r"(.*?)(?:\. Deleted:|\. Now |$)", text, re.S)
            if m:
                for num, name in re.findall(r"body (\d+) '([^']*)' ", m.group(1)):
                    names[int(num)] = name
            m = re.search(r"Deleted: (.*?)\. Now ", text, re.S)
            if m:
                for num in re.findall(r"(\d+) '", m.group(1)):
                    names.pop(int(num), None)
        self._learned = len(self.log)
        self._names = names
        return names

    def number(self, name, last=False):
        """The number of the body with this name (the first, or the last one made)."""
        found = sorted(n for n, nm in self.bodies_named().items() if nm == name)
        if not found:
            raise RuntimeError(f"no body named {name}: {sorted(self.bodies_named().values())}")
        return found[-1] if last else found[0]

    def trim_overlaps(self, rules):
        """Bodies of a finished model must not share volume: the check of collisions lists the overlapping pairs, and for each pair that a rule names the overlap is cut out of the first body
        (the second stays whole: `keep`). `rules` is a list of (name begins with, name begins with): the first kind is cut by the second. Returns the number of cuts; the answer of
        `check_collisions` is told the model has no overlap left (a pair that no rule names stays, and is an error)."""
        import json
        names = {b["number"]: b["name"] for b in json.loads(self.ok("describe_model"))["bodies"]}
        pairs = [p for p in json.loads(self.ok("check_collisions"))["pairs"] if p["kind"] == "overlap"]
        cuts = 0
        for p in pairs:
            for target, tool in ((p["a"], p["b"]), (p["b"], p["a"])):
                if any(names[target].startswith(t) and names[tool].startswith(u) for t, u in rules):
                    text, err, _ = self.call("combine_bodies", op="cut", target=target, tools=[tool], keep=True)
                    if err and "lie on each other" in text:
                        # the program's own advice: faces that lie on each other make the kernel fail; the body moves by a hundredth of a millimetre and the cut is made again
                        self.ok("move_body", dx=0, dy=0, dz=0.011, body=target)
                        self.ok("combine_bodies", op="cut", target=target, tools=[tool], keep=True)
                    elif err:
                        raise RuntimeError(text)
                    cuts += 1
                    break
            else:
                raise RuntimeError(f"no rule for the overlap of {names[p['a']]} and {names[p['b']]}")
        left = json.loads(self.ok("check_collisions"))["overlapping"]
        if left:
            raise RuntimeError(f"{left} pairs still share volume")
        return cuts

    def close(self):
        try:
            self.p.stdin.close()
            self.p.wait(timeout=5)
        except Exception:
            self.p.kill()


def stats(a):
    """What a build cost an agent: the number of calls, the characters of all the answers (what fills the context of the agent) and the number of failed calls."""
    return {
        "calls": len(a.log),
        "chars": sum(len(t[2]) for t in a.log),
        "errors": sum(1 for t in a.log if t[3]),
        "largest": max((len(t[2]) for t in a.log), default=0),
    }
