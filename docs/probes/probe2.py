# Kitty graphics replies from Rex: which commands are accepted.
import os, sys, termios, tty, select, json, time, struct, zlib, base64
here = os.path.dirname(os.path.abspath(__file__))
fd = sys.stdin.fileno(); old = termios.tcgetattr(fd); out = {}
def ask(name, q, wait=0.5):
    os.write(1, q); buf = b""; end = time.time() + wait
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], 0.05)
        if r: buf += os.read(fd, 4096)
    out[name] = buf.decode("latin1")
def png(w, h):
    rows = b"".join(b"\x00" + bytes((x % 256, y % 256, 128, 255)) * 1 for y in range(h) for x in range(1)) 
    rows = b"".join(b"\x00" + b"".join(bytes((x % 256, y % 256, 128, 255)) for x in range(w)) for y in range(h))
    def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
def k(ctrl, payload=b""):
    return b"\x1b_G" + ctrl.encode() + (b";" + base64.b64encode(payload) if payload else b"") + b"\x1b\\"
img = png(40, 24); path = os.path.join(here, "probe.png"); open(path, "wb").write(img)
try:
    tty.setraw(fd)
    os.write(1, b"\x1b[?1049h\x1b[H")
    ask("transmit_png_direct", k("a=t,f=100,i=7", img))
    ask("place", k("a=p,i=7,p=1,c=10,r=3"))
    ask("place_crop", k("a=p,i=7,p=2,x=0,y=12,w=40,h=12,c=10,r=2"))
    ask("place_no_cursor_move", k("a=p,i=7,p=3,c=10,r=3,C=1"))
    ask("place_zindex_under_text", k("a=p,i=7,p=4,c=10,r=3,z=-1"))
    ask("delete_placement", k("a=d,d=i,i=7,p=2"))
    ask("transmit_file_path", k("a=t,f=100,t=f,i=8", path.encode()))
    ask("unicode_placeholder", k("a=p,U=1,i=7,p=9,c=10,r=3"))
    ask("place_missing_id", k("a=p,i=99,p=1,c=2,r=1"))
    ask("delete_all", k("a=d,d=A"))
    time.sleep(1.0)
    ask("osc11_after_1s", b"\x1b]11;?\x07"); ask("scheme_after_1s", b"\x1b[?996n")
    ask("da_kitty_kbd_push", b"\x1b[>1u\x1b[?u", 0.3); os.write(1, b"\x1b[<u")
finally:
    os.write(1, b"\x1b[?1049l"); termios.tcsetattr(fd, termios.TCSADRAIN, old)
json.dump(out, open(os.path.join(here, "probe2.json"), "w"), indent=1)
