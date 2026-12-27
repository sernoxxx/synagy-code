"""A stand-in for an agent: draws what stands in its state file, and shows what is typed. Usage: fake.py <file>"""
import sys, os, time, threading, shutil
F = sys.argv[1]
try: sys.stdout.reconfigure(encoding="utf-8")
except Exception: pass
if os.name == "nt":
    import ctypes; k = ctypes.windll.kernel32; k.SetConsoleMode(k.GetStdHandle(-11), 7)
got = []
def keys():
    if os.name == "nt":
        import msvcrt
        while True: open(F + '.in', 'a', encoding='utf-8').write(msvcrt.getwch())
    import tty; tty.setcbreak(0)
    while True:
        b = os.read(0, 4096)
        if not b: return
        got.append(b.decode("utf-8", "replace"))
        open(F + ".in", "a").write(b.decode("utf-8", "replace"))
threading.Thread(target=keys, daemon=True).start()
last = None
while True:
    t = open(F, encoding="utf-8").read(); size = shutil.get_terminal_size()
    if (t, size) != last:
        last = (t, size); w = size.columns
        body = t.rstrip("\n").split("\n")
        ask = body and body[0] == "#ask"
        body = body[1:] if ask else body
        foot = [] if ask else ["", "\x1b[90m" + "─" * w + "\x1b[0m", "❯ ", "\x1b[90m" + "─" * w + "\x1b[0m", "  \x1b[90m? for shortcuts\x1b[0m"]
        rows = (body + foot)[-size.lines:]
        sys.stdout.write("\x1b[2J\x1b[H" + "\r\n".join(rows)); sys.stdout.flush()
    time.sleep(.1)
