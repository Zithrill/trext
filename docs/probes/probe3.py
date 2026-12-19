# Does Rex report theme changes to a running program? Logs colour replies for 8 s.
import os, sys, termios, tty, select, time
here = os.path.dirname(os.path.abspath(__file__))
fd = sys.stdin.fileno(); old = termios.tcgetattr(fd); log = open(os.path.join(here, "probe3.log"), "w")
try:
    tty.setraw(fd); os.write(1, b"\x1b[?2031h"); start = time.time(); last = 0
    while time.time() - start < 8:
        if time.time() - last > 1: os.write(1, b"\x1b]11;?\x07"); last = time.time()
        r, _, _ = select.select([fd], [], [], 0.2)
        if r: log.write("%.1f %r\n" % (time.time() - start, os.read(fd, 4096))); log.flush()
finally:
    os.write(1, b"\x1b[?2031l"); termios.tcsetattr(fd, termios.TCSADRAIN, old)
