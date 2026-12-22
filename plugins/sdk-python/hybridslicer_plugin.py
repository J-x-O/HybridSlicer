"""What a HybridSlicer plugin written in Python needs (see docs/plugins.md, "Runtimes").

Copy this one file next to your plugin's main.py; nothing needs installing. HybridSlicer starts
the script once, keeps it running and talks to it over its standard input and output (protocol
hs-stdio/1). Write your work as functions and hand them over:

    import hybridslicer_plugin as hs

    @hs.mesh_tool
    def run(mesh, params):
        return mesh

    hs.main()

Decorators, one of them for the work and `event` for cards, menu items and buttons:

    @hs.run        fn(input: bytes, params: Params) -> bytes | str | dict | list | Mesh
    @hs.mesh_tool  fn(mesh: Mesh, params: Params) -> Mesh          (kind mesh-tool)
    @hs.generator  fn(params: Params) -> Mesh                      (kind generator)
    @hs.gcode      fn(gcode: str, params: Params) -> str           (kind gcode)
    @hs.json_run   fn(doc, params: Params) -> doc                  (kinds fdm-layers, resin-layers)
    @hs.support    fn(mesh: Mesh, job: dict, params: Params) -> Supports | None   (kind support)
    @hs.event      fn(event: dict) -> dict                         (cards, menus, buttons)

While working, `hs.progress(done, total)`, `hs.log(text, level=2)` and `hs.cancelled()` talk to
the host, and `hs.language()` says the window's language ("en", "de", "fr", "es"); with the "settings" permission, `hs.settings_get/set/delete` keep values between runs.
An exception fails the call with its message; the traceback goes to the log.

Print nothing to standard output yourself: it carries the protocol. Use `hs.log` or stderr.

MIT OR Apache-2.0, like HybridSlicer.
"""

import json
import queue
import struct
import sys
import threading
import traceback

PROTOCOL = "hs-stdio/1"

__all__ = ["Mesh", "Params", "Supports", "PART", "SUPPORT", "INTERFACE",
           "run", "mesh_tool", "generator", "gcode", "json_run", "support", "event",
           "progress", "log", "cancelled", "language", "settings_get", "settings_set", "settings_delete", "main"]


class Mesh:
    """A triangle mesh in mm: `vertices` as (x, y, z), `triangles` as (a, b, c) vertex numbers,
    counter-clockwise seen from outside. Goes to and from HybridSlicer's HSM1 form."""

    def __init__(self, vertices=None, triangles=None):
        self.vertices = list(vertices or [])
        self.triangles = list(triangles or [])

    @classmethod
    def from_bytes(cls, b):
        if len(b) < 12 or b[:4] != b"HSM1":
            raise ValueError("the input isn't a model (HSM1)")
        nv, nt = struct.unpack_from("<II", b, 4)
        need = 12 + nv * 12 + nt * 12
        if len(b) < need:
            raise ValueError("the model ends early")
        flat = struct.unpack_from("<%df" % (nv * 3), b, 12)
        idx = struct.unpack_from("<%dI" % (nt * 3), b, 12 + nv * 12)
        return cls([flat[i:i + 3] for i in range(0, len(flat), 3)],
                   [idx[i:i + 3] for i in range(0, len(idx), 3)])

    def to_bytes(self):
        out = bytearray(b"HSM1")
        out += struct.pack("<II", len(self.vertices), len(self.triangles))
        out += struct.pack("<%df" % (len(self.vertices) * 3), *(c for v in self.vertices for c in v))
        out += struct.pack("<%dI" % (len(self.triangles) * 3), *(i for t in self.triangles for i in t))
        return bytes(out)


# How a piece of the supports prints: like the model and joined to it, as support, or as the
# dense support right under the model.
PART, SUPPORT, INTERFACE = 0, 1, 2


class Supports:
    """What a support plugin answers for one model: pieces, each a Mesh in plate coordinates with
    its role (PART, SUPPORT or INTERFACE), warnings to show under WORTH CHECKING, lines saying
    what was built (report, shown on the Support tab) and faces of the model to paint on the
    plate (marks, each with a tone: "bad" red, "warn" amber, "info" blue)."""

    def __init__(self):
        self.pieces = []
        self.warnings = []
        self.report = []
        self.marks = []

    def add(self, mesh, role=SUPPORT):
        if role not in (PART, SUPPORT, INTERFACE):
            raise ValueError("a role is PART, SUPPORT or INTERFACE")
        self.pieces.append((mesh, role))
        return self

    def warn(self, text):
        self.warnings.append(str(text))
        return self

    def tell(self, text):
        self.report.append(str(text))
        return self

    def mark(self, faces, tone="warn"):
        if tone not in ("bad", "warn", "info"):
            raise ValueError('a tone is "bad", "warn" or "info"')
        self.marks.append({"faces": [int(f) for f in faces], "tone": tone})
        return self

    def to_bytes(self):
        whole, roles = Mesh(), bytearray()
        for mesh, role in self.pieces:
            base = len(whole.vertices)
            whole.vertices += mesh.vertices
            whole.triangles += [(a + base, b + base, c + base) for a, b, c in mesh.triangles]
            roles += bytes([role]) * len(mesh.triangles)
        blobs = [whole.to_bytes(), bytes(roles)] if whole.triangles else []
        return _container(b"HSO1", {"warnings": self.warnings, "report": self.report, "marks": self.marks}, blobs)


def _container(magic, header, blobs):
    head = json.dumps(header, separators=(",", ":")).encode("utf-8")
    out = bytearray(magic) + struct.pack("<I", len(head)) + head + struct.pack("<I", len(blobs))
    for b in blobs:
        out += struct.pack("<I", len(b)) + b
    return bytes(out)


def _read_container(magic, b):
    if len(b) < 12 or b[:4] != magic:
        raise ValueError("the input doesn't start with %r" % magic.decode())
    (head_len,) = struct.unpack_from("<I", b, 4)
    header = json.loads(b[8:8 + head_len].decode("utf-8"))
    at = 8 + head_len
    (count,) = struct.unpack_from("<I", b, at)
    at += 4
    blobs = []
    for _ in range(count):
        (n,) = struct.unpack_from("<I", b, at)
        blobs.append(b[at + 4:at + 4 + n])
        at += 4 + n
    return header, blobs


class Params(dict):
    """The values the print gave the plugin, checked against its manifest, and `_context`."""

    def number(self, name):
        v = self.get(name)
        if isinstance(v, bool) or not isinstance(v, (int, float)):
            raise ValueError("no number %s" % name)
        return float(v)

    def int(self, name):
        return int(round(self.number(name)))

    def flag(self, name):
        v = self.get(name)
        if not isinstance(v, bool):
            raise ValueError("no yes/no value %s" % name)
        return v

    def text(self, name):
        v = self.get(name)
        if not isinstance(v, str):
            raise ValueError("no text %s" % name)
        return v

    choice = text

    @property
    def context(self):
        """What the host is asking for (kind, mode, block, layer, ...)."""
        return self.get("_context") or {}


# ------------------------------------------------------------------ the conversation

_out_lock = threading.Lock()
_frames = queue.Queue()        # frames for the main loop: run, event, shutdown
_replies = {}                  # settings replies by request number
_replies_ready = threading.Condition()
_cancelled = set()             # ids of calls the host cancelled
_current = [None]              # id of the call being worked on
_next_req = [1]
_closed = [False]               # set once the host closed its side
_handlers = {"run": None, "event": None}


def _write(header, payload=b""):
    h = json.dumps(header, separators=(",", ":")).encode("utf-8")
    with _out_lock:
        out = sys.stdout.buffer
        out.write(struct.pack("<I", len(h)))
        out.write(h)
        if payload:
            out.write(payload)
        out.flush()


def _read_exact(stream, n):
    buf = bytearray()
    while len(buf) < n:
        chunk = stream.read(n - len(buf))
        if not chunk:
            return None
        buf += chunk
    return bytes(buf)


def _reader():
    """Reads the host's frames: cancels and settings replies are handled here at once, the
    rest goes to the main loop."""
    stream = sys.stdin.buffer
    while True:
        head = _read_exact(stream, 4)
        if head is None:
            break
        n = struct.unpack("<I", head)[0]
        raw = _read_exact(stream, n)
        if raw is None:
            break
        header = json.loads(raw.decode("utf-8"))
        payload = b""
        if header.get("len"):
            payload = _read_exact(stream, int(header["len"]))
            if payload is None:
                break
        kind = header.get("type")
        if kind == "cancel":
            _cancelled.add(header.get("id"))
        elif kind == "settings.reply":
            with _replies_ready:
                _replies[header.get("req")] = (header, payload)
                _replies_ready.notify_all()
        else:
            _frames.put((header, payload))
    # The host is gone: nothing more will answer a setting that is waited on.
    with _replies_ready:
        _closed[0] = True
        _replies_ready.notify_all()
    _frames.put(({"type": "shutdown"}, b""))


def progress(done, total):
    """Says how far the work is; needs the "progress" permission."""
    _write({"type": "progress", "id": _current[0], "done": int(done), "total": int(total)})


def log(text, level=2):
    """Writes a line to HybridSlicer's log: level 0 error, 1 warning, 2 info, 3 debug."""
    _write({"type": "log", "level": int(level), "text": str(text)})


def cancelled():
    """True once the person pressed Cancel for the call being worked on."""
    return _current[0] in _cancelled


def _settings(kind, key, value=b""):
    with _replies_ready:
        req = _next_req[0]
        _next_req[0] += 1
    header = {"type": kind, "req": req, "key": key}
    if value:
        header["len"] = len(value)
    _write(header, value)
    with _replies_ready:
        while req not in _replies:
            if _closed[0]:
                raise RuntimeError("HybridSlicer closed the connection")
            _replies_ready.wait()
        reply, payload = _replies.pop(req)
    if not reply.get("ok"):
        raise RuntimeError(reply.get("message", "the setting couldn't be used"))
    return None if reply.get("found") is False else payload


def settings_get(key):
    """The value kept under `key` (bytes), or None; needs the "settings" permission."""
    return _settings("settings.get", key)


def settings_set(key, value):
    """Keeps `value` (bytes or text, at most 1 MiB) under `key`."""
    _settings("settings.set", key, value.encode("utf-8") if isinstance(value, str) else bytes(value))


def settings_delete(key):
    _settings("settings.delete", key)


# ------------------------------------------------------------------ decorators

def _as_bytes(answer):
    if isinstance(answer, Mesh):
        return answer.to_bytes()
    if isinstance(answer, (bytes, bytearray)):
        return bytes(answer)
    if isinstance(answer, str):
        return answer.encode("utf-8")
    return json.dumps(answer, separators=(",", ":")).encode("utf-8")


def run(fn):
    """The plugin's work: fn(input: bytes, params: Params) gives the answer."""
    _handlers["run"] = fn
    return fn


def mesh_tool(fn):
    """A model tool: fn(mesh, params) gives the changed model."""
    _handlers["run"] = lambda data, p: fn(Mesh.from_bytes(data), p)
    return fn


def generator(fn):
    """A model generator: fn(params) gives the new model."""
    _handlers["run"] = lambda data, p: fn(p)
    return fn


def gcode(fn):
    """A G-code plugin: fn(gcode text, params) gives the changed text."""
    _handlers["run"] = lambda data, p: fn(data.decode("utf-8"), p)
    return fn


def json_run(fn):
    """A layer plugin: fn(layer as JSON, params) gives the changed layer."""
    _handlers["run"] = lambda data, p: fn(json.loads(data.decode("utf-8")), p)
    return fn


def _support_answer(answer):
    return (answer or Supports()).to_bytes()


def support(fn):
    """A support plugin: fn(mesh, job, params) gives the Supports for one model, or None for
    none. The mesh is the model where it prints, in mm; `job` holds the print's layer tops
    (`levels`), layer heights, nozzle, line width, gaps, the bed and the model's name."""
    def handle(data, p):
        job, blobs = _read_container(b"HSS1", data)
        return _support_answer(fn(Mesh.from_bytes(blobs[0]), job, p))
    _handlers["run"] = handle
    return fn


def event(fn):
    """Answers the window's events: fn(event dict) gives the answer dict."""
    _handlers["event"] = fn
    return fn


_hello = {}


def language():
    """The language the window shows ("en", "de", "fr" or "es"), for text the plugin draws
    itself; texts in the manifest are translated by HybridSlicer."""
    return _hello.get("language") or "en"


def main():
    """Talks to HybridSlicer until it closes the conversation. Call it last."""
    threading.Thread(target=_reader, daemon=True).start()
    while True:
        header, payload = _frames.get()
        kind = header.get("type")
        if kind == "hello":
            _hello.update(header)
            _write({"type": "ready", "protocol": PROTOCOL})
        elif kind == "shutdown":
            return
        elif kind in ("run", "event"):
            call = header.get("id")
            _current[0] = call
            try:
                if kind == "run":
                    if _handlers["run"] is None:
                        raise RuntimeError("the plugin has no work function (@run)")
                    answer = _as_bytes(_handlers["run"](payload, Params(header.get("params") or {})))
                else:
                    if _handlers["event"] is None:
                        raise RuntimeError("the plugin doesn't answer events (@event)")
                    answer = _as_bytes(_handlers["event"](header.get("event") or {}))
                _write({"type": "result", "id": call, "len": len(answer)}, answer)
            except Exception as e:  # the call fails, the plugin keeps running
                traceback.print_exc(file=sys.stderr)
                _write({"type": "error", "id": call, "message": str(e) or type(e).__name__})
            finally:
                _cancelled.discard(call)
                _current[0] = None
