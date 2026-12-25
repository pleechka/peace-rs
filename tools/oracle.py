"""Compares peace-core with the original Peace source on random presets.

The original functions are translated from Peace.au3 to Python on the fly, so
the expected output comes from the AutoIt code and not from a second port.
Usage: python tools/oracle.py [presets] [seed]
       python tools/oracle.py golden    (rewrites tests/fixtures/golden)
"""
import math, pathlib, random, re, subprocess, sys, tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCE = ROOT / "reference/au3/Peace17012.au3"
FUNCS = ["ReadFile", "AddToFilterFile", "Effects", "SurroundEffect", "UpmixBass", "ReverseChannels",
         "IsCopySpeakerCommand", "CalculateQuality", "StringMax", "Clamp"]
TOKEN = re.compile(r'''\s*(?:(?P<num>\d+\.?\d*|\.\d+)|(?P<str>"[^"]*"|'[^']*')|(?P<var>\$\w+)|(?P<mac>@\w+)|(?P<id>[A-Za-z_]\w*)|(?P<op><>|<=|>=|==|[-+*/^&=<>?:(),\[\]]))''')
DIMS = re.compile(r'\[([^\]]*)\]')
LEVEL = {"or": 1, "and": 1, "=": 2, "==": 2, "<>": 2, "<": 2, ">": 2, "<=": 2, ">=": 2, "&": 3, "+": 4, "-": 4, "*": 5, "/": 5, "^": 6}

class Arr:
    """AutoIt array: fixed shape, empty string where nothing was stored."""
    def __init__(self, *shape): self.shape, self.d = shape, {}
    def __getitem__(self, k): return self.d.get(k, "")
    def __setitem__(self, k, v): self.d[k] = v
    @staticmethod
    def of(rows):
        a = Arr(len(rows))
        for i, r in enumerate(rows):
            if isinstance(r, (list, tuple)):
                for j, v in enumerate(r): a[i, j] = v
            else: a[(i,)] = r
        return a

def num(v):
    if isinstance(v, bool): return int(v)
    if isinstance(v, (int, float)): return v
    m = re.match(r"\s*([+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?)", v)
    if not m: return 0
    return int(m[1]) if re.fullmatch(r"[+-]?\d+", m[1]) else float(m[1])
def s(v):
    if isinstance(v, bool): return "True" if v else "False"
    if isinstance(v, int): return str(v)
    if isinstance(v, float): return "0" if v == 0 else "%.15g" % v
    return v if isinstance(v, str) else ""
def truth(v): return v != "" if isinstance(v, str) else bool(v)
def eq(a, b): return a.lower() == b.lower() if isinstance(a, str) and isinstance(b, str) else num(a) == num(b)
def instr(a, b): return s(a).lower().find(s(b).lower()) + 1
def strip(v, flags):
    v = s(v)
    if flags & 8: return re.sub(r"\s", "", v)
    if flags & 1: v = v.lstrip()
    return v.rstrip() if flags & 2 else v

LIB = {"number": lambda v, *a: num(v), "string": s, "stringlen": lambda v: len(s(v)), "stringleft": lambda v, n: s(v)[:max(0, n)],
       "stringtrimleft": lambda v, n: s(v)[max(0, n):], "stringtrimright": lambda v, n: s(v)[:-n] if n > 0 else s(v),
       "stringinstr": lambda a, b, *c: instr(a, b), "stringstripws": strip, "stringreplace": lambda v, a, b: s(v).replace(a, b),
       "stringformat": lambda f, *a: f % tuple(num(x) for x in a), "floor": lambda v: math.floor(num(v)), "mod": lambda a, b: math.fmod(a, b),
       "sqrt": lambda v: math.sqrt(v), "cos": math.cos, "abs": lambda v: abs(num(v)), "bitand": lambda a, b: int(num(a)) & int(num(b)),
       "ubound": lambda a: a.shape[0], "min": lambda a, b: min(num(a), num(b)), "max": lambda a, b: max(num(a), num(b)),
       "writetolog": lambda *a: 0, "fileexists": lambda *a: False, "voicemeeterdevice": lambda *a: False, "devicestring": lambda: "",
       "iniread": lambda f, sec, key, d: f.get(sec.lower(), {}).get(key.lower(), s(d))}

class Expr:
    def __init__(self, text, local):
        self.t, self.i, self.local, pos = [], 0, local, 0
        text = text.strip()
        while pos < len(text):
            m = TOKEN.match(text, pos)
            if not m: raise SyntaxError(text[pos:])
            self.t.append((m.lastgroup, m[m.lastgroup])); pos = m.end()
    def peek(self): return self.t[self.i][1].lower() if self.i < len(self.t) else None
    def take(self, want=None):
        k = self.t[self.i]; self.i += 1
        if want and k[1].lower() != want: raise SyntaxError(f"{want} expected, got {k}")
        return k
    def ternary(self):
        c = self.binary(1)
        if self.peek() != "?": return c
        self.take(); a = self.ternary(); self.take(":"); b = self.ternary()
        return f"({a} if truth({c}) else {b})"
    def binary(self, level):
        a = self.unary()
        while (op := self.peek()) in LEVEL and LEVEL[op] >= level:
            self.take(); b = self.binary(LEVEL[op] + 1)
            a = {"or": f"(truth({a}) or truth({b}))", "and": f"(truth({a}) and truth({b}))", "=": f"eq({a},{b})", "==": f"({a}=={b})",
                 "<>": f"(not eq({a},{b}))", "&": f"(s({a})+s({b}))", "^": f"(num({a})**num({b}))"}.get(op, f"(num({a}){op}num({b}))")
        return a
    def unary(self):
        op = self.peek()
        if op == "not": self.take(); return f"(not truth({self.unary()}))"
        if op in ("-", "+"): self.take(); return f"({op}num({self.unary()}))"
        return self.atom()
    def args(self, close):
        out = []
        while self.peek() != close:
            out.append(self.ternary())
            if self.peek() == ",": self.take()
        self.take(close); return out
    def atom(self):
        kind, v = self.take()
        if kind == "num": return v.lstrip("0") or "0" if "." not in v else v
        if kind == "str": return repr(v[1:-1])
        if kind == "mac": return {"@crlf": r"'\r\n'", "@tab": r"'\t'", "@lf": r"'\n'"}[v.lower()]
        if v == "(": e = self.ternary(); self.take(")"); return f"({e})"
        if kind == "id":
            low = v.lower()
            if low in ("true", "false"): return low.capitalize()
            self.take("("); return f"F['{low}']({','.join(self.args(')'))})"
        name = v[1:].lower(); ref = "v_" + name if name in self.local else f"G['{name}']"
        idx = []
        while self.peek() == "[": self.take(); idx += self.args("]")
        return ref + (f"[{','.join(idx)},]" if len(idx) == 1 else f"[{','.join(idx)}]" if idx else "")

def split_top(text):
    parts, depth, quote, cur = [], 0, None, ""
    for c in text:
        if quote: quote = None if c == quote else quote
        elif c in "\"'": quote = c
        elif c in "([": depth += 1
        elif c in ")]": depth -= 1
        elif c == "," and depth == 0: parts.append(cur); cur = ""; continue
        cur += c
    return parts + [cur]

def uncomment(line):
    quote = None
    for i, c in enumerate(line):
        if quote: quote = None if c == quote else quote
        elif c in "\"'": quote = c
        elif c == ";": return line[:i].rstrip()
    return line.rstrip()

def translate(lines):
    head = re.match(r"\s*Func\s+(\w+)\((.*)\)\s*$", lines[0], re.I)
    params = [re.sub(r"(?i)^\s*(byref\s+)?\$", "", p) for p in split_top(head[2]) if p.strip()]
    local = {p.split("=")[0].strip().lower() for p in params}
    for l in lines[1:]:
        if m := re.match(r"\s*Local\s+(?:Const\s+)?(.*)", l, re.I): local |= {re.match(r"\s*\$(\w+)", p)[1].lower() for p in split_top(m[1])}
        if m := re.match(r"\s*For\s+\$(\w+)", l, re.I): local.add(m[1].lower())
    ex = lambda t: Expr(t, local).ternary()
    out, ind, switches = [], 1, []
    put = lambda t: out.append("    " * ind + t)
    def declare(p):
        m = re.match(r"\s*\$(\w+)((?:\[.*\])*)\s*(?:=(.*))?$", p)
        name = "v_" + m[1].lower() if m[1].lower() in local else f"G['{m[1].lower()}']"
        return m, name
    def simple(t):
        if m := re.match(r"Local\s+(.*)", t, re.I):
            for p in split_top(m[1]):
                d, name = declare(p)
                put(f"{name} = " + (f"Arr({','.join(ex(x) for x in DIMS.findall(d[2]))})" if d[2] else ex(d[3]) if d[3] else "''"))
        elif m := re.match(r"ReDim\s+(.*)", t, re.I):
            for p in split_top(m[1]):
                d, name = declare(p); put(f"{name}.shape = ({','.join(ex(x) for x in DIMS.findall(d[2]))},)")
        elif re.match(r"ContinueLoop$", t, re.I): put("continue")
        elif re.match(r"ExitLoop$", t, re.I): put("break")
        elif m := re.match(r"Return\b\s*(.*)", t, re.I): put("return " + (ex(m[1]) if m[1] else "0"))
        elif m := re.match(r"(\$\w+(?:\[.*?\])*)\s*(&=|\+=|-=|\*=|/=|=)\s*(.*)$", t):
            target = ex(m[1]); value = ex(m[3])
            put(f"{target} = " + (value if m[2] == "=" else f"s({target})+s({value})" if m[2] == "&=" else f"num({target}){m[2][0]}num({value})"))
        else: put(ex(t))
    for raw in lines[1:]:
        t = raw.strip()
        if not t: continue
        if m := re.match(r"If\s+(.*?)\s+Then\s*(.*)$", t, re.I):
            put(f"if truth({ex(m[1])}):"); ind += 1
            if m[2]: simple(m[2]); ind -= 1
        elif m := re.match(r"ElseIf\s+(.*?)\s+Then$", t, re.I): put("pass"); ind -= 1; put(f"elif truth({ex(m[1])}):"); ind += 1
        elif re.match(r"Else$", t, re.I): put("pass"); ind -= 1; put("else:"); ind += 1
        elif m := re.match(r"Switch\s+(.*)", t, re.I): switches.append(0); put(f"sw{len(switches)} = {ex(m[1])}"); put("if False:"); ind += 1
        elif m := re.match(r"Case\s+(.*)", t, re.I):
            put("pass"); ind -= 1; put("elif " + " or ".join(f"eq(sw{len(switches)},{ex(c)})" for c in split_top(m[1])) + ":"); ind += 1
        elif m := re.match(r"For\s+\$(\w+)\s*=\s*(.*?)\s+To\s+(.*?)(?:\s+Step\s+(.*))?$", t, re.I):
            put(f"for v_{m[1].lower()} in span({ex(m[2])},{ex(m[3])},{ex(m[4]) if m[4] else 1}):"); ind += 1
        elif m := re.match(r"While\s+(.*)", t, re.I): put(f"while truth({ex(m[1])}):"); ind += 1
        elif re.match(r"Do$", t, re.I): put("while True:"); ind += 1
        elif m := re.match(r"Until\s+(.*)", t, re.I): put(f"if truth({ex(m[1])}): break"); ind -= 1
        elif re.match(r"(EndIf|EndSwitch|Next|WEnd)$", t, re.I):
            put("pass"); ind -= 1
            if t.lower() == "endswitch": switches.pop()
        else: simple(t)
    names = []
    for p in params:
        n, _, d = p.partition("="); names.append("v_" + n.strip().lower() + (f"={ex(d)}" if d else ""))
    return f"def f_{head[1].lower()}({','.join(names)}):\n" + "\n".join(out) + "\n    return 0\n"

def span(a, b, step):
    a, b = num(a), num(b)
    while (a <= b) if step > 0 else (a >= b): yield a; a += step

def load():
    src = [uncomment(l) for l in SOURCE.read_text("utf-8-sig").splitlines()]
    joined = []
    for l in src:
        if joined and joined[-1].endswith(" _"): joined[-1] = joined[-1][:-1] + l.strip()
        else: joined.append(l)
    code = ""
    for f in FUNCS:
        a = next(i for i, l in enumerate(joined) if re.match(rf"\s*Func\s+{f}\(", l, re.I))
        b = next(i for i in range(a, len(joined)) if re.match(r"\s*EndFunc", joined[i], re.I))
        code += translate(joined[a:b])
    types = re.search(r"\$FilterTypes = (\[\[.*?\]\])", "\n".join(joined))[1]
    g = {"pi": math.pi, "slidersmaxnumber": 31, "slidersminnumber": 7, "propertymaximum": 6, "sliderpropertymaximum": 7, "maxsliderfrequency": 22050,
         "dblimit": 30, "dbpreamplimit": 30, "qualitydefault": 1.41, "defaultbassfrequency": 100, "defaulttreblefrequency": 6000,
         "basspreampfactor": -0.4, "treblepreampfactor": -0.2, "nodevices": True, "configurationeditorpid": 0, "themeinifile": "",
         "str_stripleading": 1, "str_striptrailing": 2, "str_stripall": 8, "writeall": 0, "filtertypes": Arr.of(eval(types)),
         "speakertypes": Arr.of(["all", "L", "R", "C", "SUB", "RL", "RR", "SL", "SR", "RC"]), "text": Arr(9150), "sliders": Arr(31, 7)}
    env = dict(globals(), G=g, F=dict(LIB)); exec(compile(code, "peace.au3", "exec"), env)
    for f in FUNCS: env["F"][f.lower()] = env["f_" + f.lower()]
    return g, env["F"]

def original(g, f, text, write_all):
    ini, cur = {}, None
    for l in text.splitlines():
        l = l.strip()
        if l.startswith("["): cur = ini.setdefault(l[1:].split("]")[0].strip().lower(), {})
        elif "=" in l and cur is not None: k, v = l.split("=", 1); cur.setdefault(k.strip().lower(), v.strip())
    for name, shape in [("equalizer", (1, 6, 31)), ("effects", (19, 4)), ("surroundeffect", (10, 8)), ("upmixeffect", (6,)), ("midsideeffect", (6,)), ("acommands", (7,))]:
        g[name] = Arr(*shape)
    g["writeall"] = write_all
    f["readfile"](ini)
    c = Arr(5); f["addtofilterfile"](c)
    return "".join(c[(i,)] for i in range(5))

def preset(r):
    some = lambda p=0.12: r.random() < p
    dec = lambda a, b, d=1: s(round(r.uniform(a, b), d))
    frac = lambda: s(round(r.random(), 2))
    gen, out = [], []
    def g(k, v, p=0.12):
        if some(p): gen.append(f"{k}={v}")
    for k in ("Crossfeed", "Dampen Left", "Dampen Right"): g(k, frac())
    for k in ("Stereo Balance", "Spatial Balance"): g(k, s(round(r.uniform(-0.5, 0.5), 2)), 0.2)
    g("Stereo Amplifying", dec(1, 2, 2)); g("Spatial Setup", r.choice("01"), 0.5); g("Reverse", 1); g("Reverse when", r.choice("01"), 0.5)
    g("Upmix", r.choice("12")); g("Upmix Way", r.choice("01"), 0.5); g("Downmix 5.1", 1); g("Downmix 7.1", 1); g("Downmix Way", 1, 0.5)
    g("Stereo Widening", dec(1, 40)); g("Echo Count", r.randint(1, 6)); g("Echo Delay", dec(10, 900), 0.5); g("Fake Stereo", 1)
    g("Fake Stereo Delay", dec(1, 40), 0.5); g("Fake Stereo Frequency", r.randint(200, 5000), 0.5); g("Channels Delay", dec(1, 50))
    g("Stereo Shift", dec(-20, 20)); g("Spatial Shift", dec(-20, 20)); g("Routing", r.choice(["R=1.000*L", "L=0.5*R+0.5*C R=L", "SUB=0.25*L+0.25*R"]))
    g("Muting", r.choice(["L", "R C", "SUB RL RR"])); g("Muting Type", 1, 0.3); g("Effects when", 1, 0.4); g("Crossfeed Simulation", r.choice("12"))
    g("Bass Gain", dec(-15, 15)); g("Bass Frequency", r.randint(30, 300), 0.5); g("Bass Target", 1, 0.3); g("Treble Gain", dec(-15, 15))
    g("Treble Frequency", r.randint(2000, 12000), 0.5); g("Swap Speakers", r.choice("12")); g("Stereo Expanding", dec(1, 30)); g("Mixing Stage", 1)
    if some(0.2):
        out += ["[Surround]", "Surround On=1", f"Surround Way={r.choice('01')}"]
        for n in ("Center", "Side", "Rear"): out += [f"{n} Delay {i}={dec(1, 20)}" for i in range(1, 9) if some(0.5)]
        out += [f"{k}={dec(0, 2, 2)}" for k in ("Front Width", "Side Width", "Rear Width", "Front Level", "Side Level", "Rear Level", "Center Level", "Subwoofer Level") if some(0.5)]
        out += [f"Crossover {k}={r.randint(40, 9000)}" for k in ("Sub", 1, 2, 3, 4, 5, 6, 7) if some(0.5)] + [f"Front Delay={dec(1, 20)}", f"Bass Frequency={r.randint(100, 500)}"]
    if some(0.35):
        out += ["[Upmix]", "Upmix On=1", f"Upmix Way={r.choice('01')}", f"Upmix Speakers={r.randint(-1, 5)}", f"Upmix Bass Redirect={r.choice(['0', '1', '0.4', '1.5'])}"]
        out += [f"Upmix {k}={dec(-3, 3, 2)}" for k in ("Front Rear", "Left Right") if some(0.7)]
    if some():
        q = dec(0.1, 5, 2)  # Peace reads the mid quality from the side key, so keep them equal
        out += ["[Midside]", f"Midside Gain Mid={dec(-12, 12)}", f"Midside Frequency Mid={r.randint(50, 9000)}", f"Midside Quality Mid={q}",
                f"Midside Gain Side={dec(-12, 12)}", f"Midside Frequency Side={r.randint(50, 9000)}", f"Midside Quality Side={q}"]
    if some(): out += ["[Commands]", "0=Preamp: -1 dB\tChannel: L", "1=Include: extra.txt", "2=Channel: all"]
    n = r.randint(0, 5)
    if n:
        out.append("[Speakers]")
        for i in range(n): out += [f"SpeakerId{i}={i}", f"SpeakerTargets{i}={r.choice(['all', 'L', 'R', 'L R', 'SUB', 'V1=L+R', 'RL RR SL SR', 'All', 'rc'])}", f"SpeakerName{i}=x"]
    for i in range(n or 9):
        x = i or ""
        g(f"PreAmp{x}", dec(-40, 40), 0.4); g(f"Delay{x}", dec(0, 30), 0.2); g(f"Delay Unit{x}", 1, 0.3); g(f"Off{x}", 1, 0.1); g(f"GraphicEQ{x}", 1, 0.15)
        bands = [b for b in range(1, 32) if some(0.3)]
        kind = {b: r.choice([0, 0, r.randint(0, 17)]) for b in bands}
        out += [f"[Frequencies{x}]"] + [f"Frequency{b}={r.choice([r.randint(10, 23000), dec(20, 900, 2)])}" for b in bands]
        out += [f"[Gains{x}]"] + [f"Gain{b}={dec(-35, 35)}" for b in bands if some(0.8)]
        out += [f"[Qualities{x}]"] + [f"Quality{b}={r.randint(2, 24) if 10 <= kind[b] <= 13 else dec(0.1, 20, 3)}" for b in bands if 10 <= kind[b] <= 13 or some(0.8)]
        out += [f"[Filters{x}]"] + [f"Filter{b}={kind[b]}" for b in bands if kind[b]]
        out += [f"[Disabled{x}]"] + [f"Disabled{b}=1" for b in bands if some(0.05)]
    return "\r\n".join(out + ["[General]"] + gen) + "\r\n"

def main():
    golden = sys.argv[1:] == ["golden"]
    if golden: sys.argv.pop()
    count, seed = int(sys.argv[1]) if len(sys.argv) > 1 else 2000, int(sys.argv[2]) if len(sys.argv) > 2 else 1
    g, f = load(); r = random.Random(seed)
    fix = ROOT / "crates/peace-core/tests/fixtures"
    if (fix / "local/peace.txt").exists():
        real = original(g, f, (fix / "local/Last Configuration.peace").read_text("ascii"), 0)
        assert real == (fix / "local/peace.txt").read_bytes().decode(), "the translated original does not reproduce Peace's own file"
        print("translated original reproduces the real peace.txt")
    if golden:
        for i in range(40):
            text = preset(r)
            (fix / f"golden/{i:02}.peace").write_bytes(text.encode())
            (fix / f"golden/{i:02}.txt").write_bytes(original(g, f, text, 0).encode())
        return print("40 golden presets written")
    subprocess.run(["cargo", "build", "-q", "--release", "-p", "peace-core", "--example", "build_many"], cwd=ROOT, check=True)
    exe = next((ROOT / "target/release").rglob("build_many.exe"))
    bad, lines, kinds = 0, 0, set()
    for write_all in (0, 1):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d); want = {}
            for i in range(count // 2):
                text = preset(r); (d / f"{i}.peace").write_bytes(text.encode()); want[i] = (text, original(g, f, text, write_all))
            subprocess.run([exe, d, str(write_all)], check=True)
            for i, (text, w) in want.items():
                got = (d / f"{i}.rust.txt").read_bytes().decode()
                lines += w.count("\r\n"); kinds |= {re.sub(r"-?\d+(\.\d+)?", "#", l) for l in w.split("\r\n")}
                if got != w:
                    bad += 1
                    if bad <= 5:
                        a, b = w.split("\r\n"), got.split("\r\n"); k = next((k for k, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
                        print(f"DIFF preset {i} write_all={write_all} line {k}\n  peace: {a[k:k+2]}\n  rust : {b[k:k+2]}")
    print(f"{count // 2 * 2} presets, {lines} lines, {len(kinds)} kinds of line, {bad} presets differ")
    sys.exit(bad > 0)

if __name__ == "__main__": main()
