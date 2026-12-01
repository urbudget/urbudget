#!/usr/bin/env python3
"""A stand-in for OpenAI's Responses API, to watch the assistant write a reply without an account.

A debug engine sends its OpenAI requests here when URBUDGET_OPENAI_API names it:

    python3 scripts/assistant-standin.py            # listens on 127.0.0.1:8796
    URBUDGET_OPENAI_API=http://127.0.0.1:8796/v1    # desktop (npm run tauri dev) or the iOS Simulator
    adb reverse tcp:8796 tcp:8796                   # an Android debug copy (-PrustDebug):
    adb shell setprop debug.urbudget.openai http://127.0.0.1:8796/v1

Then choose OpenAI (API key) in the assistant's settings and give any key. Each message is answered
the way a real reply comes: a moment of thinking, a look at the month (a real tool call, so the
"Working…" line shows what it's doing), then a long formatted reply written a few words at a time.
A message with "quick" in it skips the thinking and the tool; "short" gets a two-line reply; and
"cover" (Help me cover overspending) looks at the month, then puts a card of budget moves up to
apply, built from the month it was given, before a short reply.
"""

import json
import random
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8796

THINKING = ["Looking at this month's plan", " and what's been spent so far", ", to see which categories need money."]

LONG = """Here's where your budget stands this month.

## What's covered

- **Groceries** has 412.50 left of 1,200.00, which is about right for the middle of the month.
- **Rent** is fully funded and already paid.
- **Fuel** is a little ahead of last month: 180.00 spent against a usual 150.00.

## What needs attention

1. **Dining out** is overspent by 64.20. You could move that from *Fun money*, which still has 220.00.
2. **Car insurance** is due on the 28th and has 300.00 of the 900.00 it needs.
3. Three transactions from the bank are still waiting to be categorized.

| Category | Assigned | Spent | Left |
| --- | ---: | ---: | ---: |
| Groceries | 1,200.00 | 787.50 | 412.50 |
| Dining out | 250.00 | 314.20 | -64.20 |
| Fuel | 200.00 | 180.00 | 20.00 |

If you'd like, I can move 64.20 from Fun money to Dining out, and set aside the rest of the insurance from what's still unassigned. Just say the word and I'll put both changes on a card for you to check first."""

SHORT = "All set. Nothing in this month needs your attention right now."


def last_user_text(body):
    for item in reversed(body.get("input", [])):
        if item.get("type") == "message" and item.get("role") == "user":
            return " ".join(part.get("text", "") for part in item.get("content", []) if isinstance(part, dict))
    return ""


def tool_results(body):
    """What the tools called since the user's last message gave back, in order."""
    items = body.get("input", [])
    last_user = max((i for i, item in enumerate(items) if item.get("role") == "user"), default=-1)
    results = []
    for item in items[last_user + 1:]:
        if item.get("type") == "function_call_output":
            out = item.get("output")
            try:
                results.append(json.loads(out) if isinstance(out, str) else out)
            except ValueError:
                results.append(out)
    return results


def answered_tool(body):
    return bool(tool_results(body))


def money(text):
    try:
        return float(str(text).replace(",", ""))
    except ValueError:
        return 0.0


def cover_moves(month):
    """Moves that cover each overspent category from the ones with most to spare."""
    overspent = [(c["id"], -money(c["available"])) for c in month.get("overspent", [])][:3]
    spare = sorted(((c["id"], money(c["available"])) for g in month.get("groups", []) for c in g.get("categories", [])
                    if money(c["available"]) > 0), key=lambda c: -c[1])
    moves = []
    for target, need in overspent:
        for i, (source, left) in enumerate(spare):
            if left >= need and source != target:
                moves.append({"from": source, "to": target, "amount": round(need, 2)})
                spare[i] = (source, left - need)
                break
    if not moves and len(spare) > 2:
        # Nothing overspent: top up the two emptiest categories a little from the one with most to spare.
        richest = spare[0]
        emptiest = sorted(spare[1:], key=lambda c: c[1])[:2]
        moves = [{"from": richest[0], "to": c[0], "amount": 5.0} for c in emptiest]
    return moves


def pieces(text):
    """The text a few characters at a time, as tokens arrive."""
    i = 0
    while i < len(text):
        n = random.randint(2, 7)
        yield text[i:i + n]
        i += n


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, fmt, *args):
        sys.stderr.write("standin: " + fmt % args + "\n")

    def send_json(self, value, status=200):
        data = json.dumps(value).encode()
        self.send_response(status)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path.rstrip("/").endswith("/models"):
            self.send_json({"data": [{"id": "gpt-5.5"}, {"id": "gpt-5.5-mini"}]})
        else:
            self.send_json({"error": {"message": "not here"}}, 404)

    def event(self, kind, **fields):
        fields["type"] = kind
        self.wfile.write(f"event: {kind}\ndata: {json.dumps(fields)}\n\n".encode())
        self.wfile.flush()

    def do_POST(self):
        length = int(self.headers.get("content-length", 0))
        body = json.loads(self.rfile.read(length) or b"{}")
        if not self.path.rstrip("/").endswith("/responses"):
            self.send_json({"error": {"message": "not here"}}, 404)
            return
        asked = last_user_text(body).lower()
        quick = "quick" in asked
        results = tool_results(body)
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.send_header("cache-control", "no-cache")
        self.send_header("connection", "close")
        self.end_headers()
        self.close_connection = True
        try:
            self.event("response.created", response={"id": "resp_standin"})
            if "cover" in asked and len(results) == 1 and isinstance(results[0], dict):
                # Looked at the month: the moves, on a card.
                time.sleep(0.6)
                month = results[0]
                args = {"month": month.get("month", ""), "title": "Cover overspending", "moves": cover_moves(month)}
                call = {"type": "function_call", "call_id": f"call_{random.randint(1000, 9999)}", "name": "budget.propose_budget_moves", "arguments": json.dumps(args)}
                self.event("response.output_item.done", item=call)
                self.event("response.completed", response={"usage": {"input_tokens": 1500, "output_tokens": 60}})
                return
            if "cover" in asked and len(results) >= 2:
                text = "Here's a card that covers the overspending from categories with money to spare. Check the amounts, untick any move you don't want, then apply it."
                for piece in pieces(text):
                    self.event("response.output_text.delta", delta=piece)
                    time.sleep(random.uniform(0.015, 0.045))
                self.event("response.output_item.done", item={"type": "message", "content": [{"type": "output_text", "text": text}]})
                self.event("response.completed", response={"usage": {"input_tokens": 1600, "output_tokens": 40}})
                return
            if not quick and not answered_tool(body):
                # Thinking, then a look at the month: the engine runs the tool and asks again.
                self.event("response.reasoning_summary_part.added")
                for line in THINKING:
                    for piece in pieces(line):
                        self.event("response.reasoning_summary_text.delta", delta=piece)
                        time.sleep(0.05)
                time.sleep(0.4)
                call = {"type": "function_call", "call_id": f"call_{random.randint(1000, 9999)}", "name": "budget.get_month", "arguments": "{}"}
                self.event("response.output_item.done", item=call)
                self.event("response.completed", response={"usage": {"input_tokens": 1000, "output_tokens": 40}})
                return
            text = SHORT if "short" in asked else LONG
            for piece in pieces(text):
                self.event("response.output_text.delta", delta=piece)
                time.sleep(random.uniform(0.015, 0.045))
            self.event("response.output_item.done", item={"type": "message", "content": [{"type": "output_text", "text": text}]})
            self.event("response.completed", response={"usage": {"input_tokens": 1200, "output_tokens": len(text) // 4}})
        except (BrokenPipeError, ConnectionResetError):
            pass  # Stopped from the app.


if __name__ == "__main__":
    print(f"Assistant stand-in on http://127.0.0.1:{PORT}/v1", flush=True)
    ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
