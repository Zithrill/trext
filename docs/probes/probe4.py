# Focus reporting (1004), bracketed paste (2004) and the resume token, in a Rex pane.
import os, sys, termios, tty, select, json, time
here = os.path.dirname(os.path.abspath(__file__))
fd = sys.stdin.fileno(); old = termios.tcgetattr(fd); out = {}
def ask(name, q, wait=0.3):
    os.write(1, q); buf = b""; end = time.time() + wait
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], 0.05)
        if r: buf += os.read(fd, 4096)
    out[name] = buf.decode("latin1")
try:
    tty.setraw(fd)
    ask("decrqm_1004", b"\x1b[?1004$p"); ask("decrqm_2004", b"\x1b[?2004$p")
    ask("status_query_7501", b"\x1b]7501;?\x1b\\\x1b[c")
finally:
    termios.tcsetattr(fd, termios.TCSADRAIN, old)
out["env"] = {k: ("<set, %d chars>" % len(v) if "TOKEN" in k else v) for k, v in os.environ.items() if k.startswith(("OSC", "REX", "EDITOR", "VISUAL"))}
json.dump(out, open(os.path.join(here, "probe4.json"), "w"), indent=1)
