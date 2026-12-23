"""An isolated pulse monitor. The only effects are in-memory start receipts."""
import base64
import io
import os


class Monitor:
    def __init__(self, skip):
        self.skip = skip
        self.started = None
        self.t = 0
        self.phase = "Ready"
        self.effects = []
        self.focus = None
        self.point = None
        self.pressed = False

    def start(self, event=None):
        self.started = self.t
        self.effects.append({"action": "start", "t_ms": self.t})
        self.focus = "start"

    def advance(self, dt):
        self.t += dt
        if self.started is not None:
            elapsed = self.t - self.started
            if elapsed >= 60:
                self.phase = "Finished"
            elif elapsed >= 20 and not self.skip:
                self.phase = "Working"

    def observe(self, target):
        owned = "start" if self.pressed else None
        return dict(window=self.window,
                    state={"phase": self.phase},
                    route=dict(target=target, widget=target, layer="monitor", blocker=None,
                               capture=owned, consumed=target is not None),
                    interaction=dict(focus=self.focus, capture=owned, press=owned,
                                     hover=target if self.point else None, cursor=self.point,
                                     bounds=self.bounds, overlays=[], scroll=0),
                    effects=dict(counts={"start": len(self.effects)}, items=list(self.effects)))


class Terminal(Monitor):
    """The terminal is a key-driven screen buffer. No terminal emulator or PTY."""
    bounds = []

    def __init__(self, skip, side):
        super().__init__(skip)
        self.window = "screen-" + side

    def key(self, key):
        if key == "Enter":
            self.start()

    def screen(self):
        return [s.ljust(36) for s in (
            "+----------------------------------+",
            "|  PULSE MONITOR                   |",
            "|                                  |",
            f"|  State    {self.phase:<23}|",
            f"|  Starts   {len(self.effects):<23}|",
            "|                                  |",
            "|  [Enter] Start                   |",
            "+----------------------------------+",
        )]


class Gui(Monitor):
    """Real Tk canvas and Matplotlib Button. Read the canvas buffer before presentation."""
    def __init__(self, skip, root, size, dpr):
        from matplotlib.backends.backend_tkagg import FigureCanvasTkAgg
        from matplotlib.figure import Figure
        from matplotlib.widgets import Button
        super().__init__(skip)
        w, h = size
        figure = Figure(figsize=(w / (100*dpr), h / (100*dpr)), dpi=100*dpr, facecolor="#eff3fa")
        self.canvas = FigureCanvasTkAgg(figure, master=root)
        self.canvas.get_tk_widget().pack()
        self.window = self.canvas.get_tk_widget().winfo_id()
        self.dpr = dpr
        self.w, self.h = w/dpr, h/dpr
        figure.text(.08, .83, "PULSE MONITOR", size=10, weight="bold", color="#435572")
        self.value = figure.text(.08, .54, "", size=24, weight="bold", color="#15263e")
        self.note = figure.text(.08, .41, "", size=10, color="#435572")
        axes = figure.add_axes([.08, .11, .38, .19])
        for spine in axes.spines.values():
            spine.set_visible(False)
        self.button = Button(axes, "Start", color="#2354cc", hovercolor="#133da6", useblit=False)
        self.button.label.set_color("white")
        self.button.label.set_weight("bold")
        self.button.on_clicked(self.start)
        self.canvas.draw()
        x, y, width, height = axes.get_window_extent().bounds
        rect = [x/dpr, self.h-(y+height)/dpr, width/dpr, height/dpr]
        self.bounds = [dict(name="start", widget="start", layer="monitor", bounds=rect, clipped=rect)]

    def dispatch(self, phase):
        from matplotlib.backend_bases import MouseEvent, MouseButton
        x, y, w, h = self.bounds[0]["clipped"]
        self.point = {"x": x+w/2, "y": y+h/2}
        name = {"moved": "motion_notify_event", "down": "button_press_event", "up": "button_release_event"}[phase]
        event = MouseEvent(name, self.canvas, self.point["x"] * self.dpr,
                           (self.h-self.point["y"]) * self.dpr,
                           button=None if phase == "moved" else MouseButton.LEFT)
        self.canvas.callbacks.process(name, event)
        self.pressed = self.canvas.mouse_grabber is self.button.ax

    def screen(self):
        from PIL import Image
        self.value.set_text(self.phase)
        self.note.set_text(f"Starts   {len(self.effects)}")
        self.canvas.draw()
        return Image.frombuffer("RGBA", self.canvas.get_width_height(), self.canvas.buffer_rgba()).copy()


def encode(frame):
    result = io.BytesIO()
    frame.save(result, "PNG")
    return base64.b64encode(result.getvalue()).decode("ascii")


class Pair:
    """Small v1 adapter for these two fixtures only. No command execution."""
    def __init__(self, mode):
        self.mode = mode
        self.gui = mode == "gui"
        self.root = None
        self.case = None

    def close(self):
        if self.root is not None:
            self.root.destroy()
            self.root = None

    def load(self, case):
        self.close()
        if (case["component"] != "pulse" or case["renderer"] != ("tkagg" if self.gui else "cells")
                or case["a"]["implementation"] != "immediate" or case["b"]["implementation"] != "deferred"
                or case["a"]["defect"] != "none" or case["b"]["defect"] not in ("none", "skip-pulse")
                or case["initial_ms"] != 0 or len(case["steps"]) > 32):
            raise ValueError("unsupported fixture")
        v = case["viewport"]
        self.dpr = v["dpr"]
        self.size = tuple(int(v[k] * self.dpr + .5) for k in ("width", "height"))
        if self.size != ((500, 350) if self.gui else (320, 144)):
            raise ValueError("unsupported content viewport")
        self.case = case
        if self.gui:
            import tkinter as tk
            self.root = tk.Tk()
            self.root.withdraw()
        self.apps = {}
        for side in "ab":
            skip = case[side]["defect"] == "skip-pulse"
            self.apps[side] = Gui(skip, self.root, self.size, self.dpr) if self.gui else Terminal(skip, side)
        self.events = []
        self.first = self.target = None
        self.position = 0

    def step(self, step):
        verb, params = step["method"], step["params"]
        if self.gui and verb == "click" and params == {"target": "start"}:
            phases = ["moved", "down", "up"]
        elif not self.gui and verb == "key" and params == {"key": "Enter"}:
            phases = ["down", "up"]
        elif verb == "wait" and params == {"field": "effects.counts.start", "equals": 1, "timeout_ms": 0}:
            if any(len(app.effects) != 1 for app in self.apps.values()):
                raise ValueError("start did not fire exactly once")
            phases = ["wait"]
        else:
            raise ValueError("unsupported monitor operation")
        if step["mode"] != "semantic" or not 0 <= step["dt_ms"] <= 60000:
            raise ValueError("unsupported step")
        for app in self.apps.values():
            app.advance(step["dt_ms"])
        for phase in phases:
            self.target = None if phase == "wait" else "start"
            event = dict(case_id=self.case["id"], step_id=step["id"], seq=len(self.events)+1,
                         t_ms=self.apps["a"].t, mode="semantic", clocks=[app.t for app in self.apps.values()],
                         input={"side": "both", "method": verb, "target": self.target})
            for side, app in self.apps.items():
                if verb == "click":
                    app.dispatch(phase)
                    delivery = dict(kind="pointer", phase=phase, button="left", **app.point)
                elif verb == "key":
                    if phase == "down":
                        app.key("Enter")
                    delivery = dict(kind="key", key="Enter", phase=phase)
                else:
                    delivery = {"kind": "wait"}
                event["input"][side] = delivery
                event[side] = app.observe(self.target)
            self.events.append(event)
            expect = step.get("expect", {})
            fields = {"state.phase": lambda obs: obs["state"]["phase"],
                      "effects.counts.start": lambda obs: obs["effects"]["counts"]["start"]}
            if set(expect) - fields.keys():
                raise ValueError("unsupported expectation")
            for key, read in fields.items():
                a, b = read(event["a"]), read(event["b"])
                if self.first is None and (a != b or (phase == phases[-1] and key in expect and a != expect[key])):
                    self.first = dict(step_id=step["id"], seq=event["seq"], field=key, expected=expect.get(key),
                                      a=a, b=b, input=event["input"], has_expectation=key in expect)
        self.position += 1

    def command(self, req):
        if req.get("version") != 1:
            raise ValueError("unsupported version")
        op = req["op"]
        if op == "load":
            self.load(req["case"])
        elif op in ("reset", "replay"):
            self.load(self.case)
        elif op not in ("step", "inspect", "run", "pause", "capture"):
            raise ValueError("fixture supports scripted operations only")
        steps = self.case["steps"]
        if op in ("step", "replay", "run"):
            while self.position < len(steps):
                step = steps[self.position]
                self.step(step)
                if op == "step" or req.get("until") == step["id"]:
                    break
        status = "fail" if self.first else "pass" if self.position == len(steps) else "incomplete"
        r = dict(version=1, case_id=self.case["id"], status=status, position=self.position, total=len(steps),
                 viewport=self.case["viewport"], width=self.size[0], height=self.size[1], dpr=self.dpr,
                 variants={s:self.case[s] for s in "ab"}, clocks=[app.t for app in self.apps.values()],
                 events=self.events, first=self.first, missing=[], interactive=False, hits=None, pixels=None,
                 identity=dict(kind="python-gui" if self.gui else "python-terminal", process_id=os.getpid(),
                               renderer=self.case["renderer"], revision="pulse-1"),
                 capabilities=dict(synthetic=True, offscreen_rgba=self.gui, direct_cells=not self.gui,
                                   unsupported=["hit map", "manual input", "OS presentation", "IME", "GPU"]))
        for side, app in self.apps.items():
            r[side] = app.observe(self.target)
        if self.gui:
            from PIL import ImageChops
            a, b = (app.screen() for app in self.apps.values())
            changes = ImageChops.difference(a,b)
            channels = changes.split()
            maximum = channels[0]
            for ch in channels[1:]:
                maximum = ImageChops.lighter(maximum, ch)
            count = a.width*a.height
            r["pixels"] = dict(backend="tkagg", source="canvas-buffer", format="RGBA8", dpr=self.dpr,
                               seq=len(self.events), changed=count-maximum.histogram()[0],
                               max_delta=maximum.getextrema()[1], total=count)
            if req.get("images"):
                r["images"] = dict(a=encode(a), b=encode(b))
        else:
            for side, app in self.apps.items():
                r["cells_"+side] = app.screen()
        return r
