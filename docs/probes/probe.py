# Terminal capability probe for Rex. Run inside a Rex pane.
import os, sys, termios, tty, select, json, time, fcntl, struct, zlib, base64
here = os.path.dirname(os.path.abspath(__file__))
fd = sys.stdin.fileno()
old = termios.tcgetattr(fd)
out = {}
def ask(name, q, wait=0.5):
    os.write(1, q.encode()); buf = b""; end = time.time() + wait
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], 0.05)
        if r: buf += os.read(fd, 4096)
    out[name] = buf.decode("latin1")
def png(w, h):
    rows = b""
    for y in range(h):
        row = b"\x00"
        for x in range(w):
            g = (x // 20 + y // 20) % 2
            row += bytes((int(255 * x / w), int(255 * y / h), 200 if g else 60, 255))
        rows += row
    def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
def kitty(ctrl, payload=b""):
    data = base64.b64encode(payload); first = True; s = b""
    if not data: return b"\x1b_G" + ctrl.encode() + b"\x1b\\"
    while data:
        part, data = data[:4096], data[4096:]
        m = b"1" if data else b"0"
        s += b"\x1b_G" + ((ctrl + ",").encode() if first else b"") + b"m=" + m + b";" + part + b"\x1b\\"
        first = False
    return s
try:
    tty.setraw(fd)
    ask("osc11_bel", "\x1b]11;?\x07"); ask("osc10_bel", "\x1b]10;?\x07"); ask("osc11_st", "\x1b]11;?\x1b\\")
    ask("osc4", "\x1b]4;0;?\x07\x1b]4;7;?\x07\x1b]4;8;?\x07\x1b]4;15;?\x07")
    for m in (1000, 1002, 1006, 1007, 2004, 2026, 2027, 2031, 2048, 1049):
        ask("decrqm_%d" % m, "\x1b[?%d$p" % m, 0.25)
    ask("color_scheme_996", "\x1b[?996n", 0.3)
    ask("csi14t", "\x1b[14t", 0.3); ask("csi16t", "\x1b[16t", 0.3); ask("csi18t", "\x1b[18t", 0.3)
finally:
    termios.tcsetattr(fd, termios.TCSADRAIN, old)
out["winsize(rows,cols,xpx,ypx)"] = struct.unpack("HHHH", fcntl.ioctl(1, termios.TIOCGWINSZ, b"\0" * 8))
json.dump(out, open(os.path.join(here, "probe.json"), "w"), indent=1)
w = sys.stdout.buffer.write
w(b"\x1b[2J\x1b[H")
w(b"styles: \x1b[1mbold\x1b[0m \x1b[3mitalic\x1b[0m \x1b[9mstrike\x1b[0m \x1b[4munder\x1b[0m \x1b[4:3mcurly\x1b[0m \x1b[2mdim\x1b[0m \x1b[7minverse\x1b[0m \x1b]8;;https://example.com\x1b\\osc8-link\x1b]8;;\x1b\\ \x1b[38;2;200;80;20mtruecolor\x1b[0m\r\n")
w(b"palette: " + b"".join(b"\x1b[48;5;%dm  " % i for i in range(16)) + b"\x1b[0m\r\n")
img = png(200, 120)
w(b"A: full image scaled to 20x6 cells:\r\n")
w(kitty("a=t,f=100,i=7,q=2", img))
w(kitty("a=p,i=7,p=1,c=20,r=6,q=2") + b"\r\n")
w(b"B: bottom half only (y=60,h=60) in 20x3 cells:\r\n")
w(kitty("a=p,i=7,p=2,y=60,h=60,c=20,r=3,q=2") + b"\r\n")
w(b"C: C=1 (no cursor move) then text to the right:\r\n")
w(kitty("a=p,i=7,p=3,c=10,r=3,C=1,q=2") + b"\x1b[12Ctext beside image\r\n\r\n\r\n")
w(b"end of probe\r\n")
sys.stdout.flush()
time.sleep(600)
