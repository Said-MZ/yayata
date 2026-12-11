#!/usr/bin/env python3
"""Record the README demo: drive the real yayata binary in a pty with SGR mouse
sequences (vhs cannot click), save an asciicast, then render it with agg.

    cargo build --release
    python3 docs/demo/record.py target/release/yayata docs/demo/demo.cast
    agg --font-size 16 --fps-cap 20 docs/demo/demo.cast docs/demo.gif
"""
import fcntl, json, os, pty, select, struct, sys, tempfile, termios, time

COLS, ROWS = 90, 22
binary, out_path = sys.argv[1], sys.argv[2]
tmp = tempfile.mkdtemp()
config = os.path.join(tmp, "config.toml")
with open(config, "w") as f:
    f.write("[icons]\npreset = 'unicode'\n")  # no Nerd Font needed to render the GIF
env = dict(os.environ, YAYATA_DATA=os.path.join(tmp, "todos.json"), YAYATA_CONFIG=config, TERM="xterm-256color")

pid, fd = pty.fork()
if pid == 0:
    os.execve(binary, [binary], env)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))

events, start = [], time.time()

def pump(seconds):
    end = time.time() + seconds
    while time.time() < end:
        ready, _, _ = select.select([fd], [], [], 0.02)
        if ready:
            try:
                data = os.read(fd, 65536)
            except OSError:
                return
            if not data:  # EOF: the app has exited
                return
            events.append([round(time.time() - start, 3), "o", data.decode("utf-8", "replace")])

def send(data, wait=0.12):
    os.write(fd, data)
    pump(wait)

def mouse(code, x, y, down=True):  # x, y are 0-based cells
    send(f"\x1b[<{code};{x + 1};{y + 1}{'M' if down else 'm'}".encode(), 0.05)

def move(x, y, wait=0.25):
    mouse(35, x, y)
    pump(wait)

def click(x, y):
    move(x, y, 0.15)
    mouse(0, x, y)
    mouse(0, x, y, down=False)
    pump(0.35)

def double_click(x, y):  # both clicks inside the app's 400 ms window
    move(x, y, 0.15)
    for _ in range(2):
        mouse(0, x, y)
        mouse(0, x, y, down=False)
        pump(0.05)
    pump(0.4)

def type_text(text):
    for ch in text:
        send(ch.encode(), 0.07)

# layout of the unicode preset at 90 columns (see src/ui/list.rs)
HANDLE, CHECK, TEXT, EDIT, DELETE = 5, 8, 20, 82, 86
ROW0, BTN_Y = 4, ROWS - 1
ADD, UNDO, THEME = 4, 11, 26

pump(1.2)
move(TEXT, ROW0 + 1, 0.6)                    # hover highlight
click(CHECK, ROW0 + 1)                        # check
click(ADD, BTN_Y)                             # add by button
type_text("Buy oat milk"); send(b"\r", 0.4)
type_text("Call mom"); send(b"\r", 0.4)
send(b"\x1b", 0.5)
double_click(TEXT, ROW0 + 2)                  # double-click: edit inline
type_text(" (today)"); send(b"\r", 0.7)
# drag the last todo to the top by its handle
last = ROW0 + 5
move(HANDLE, last, 0.4)
mouse(0, HANDLE, last)
for y in range(last, ROW0 - 1, -1):
    mouse(32, HANDLE, y); pump(0.18)
mouse(0, HANDLE, ROW0, down=False); pump(0.8)
click(THEME, BTN_Y); pump(0.8)                # theme switch
click(THEME, BTN_Y); pump(0.8)
click(UNDO, BTN_Y); pump(0.8)                 # undo
move(DELETE, ROW0 + 3, 0.9)                   # hover the delete icon
send(b"q", 0.3)

with open(out_path, "w") as f:
    f.write(json.dumps({"version": 2, "width": COLS, "height": ROWS, "timestamp": int(start), "env": {"TERM": "xterm-256color"}}) + "\n")
    for e in events:
        f.write(json.dumps(e) + "\n")
print(f"{len(events)} events, {events[-1][0]}s")
