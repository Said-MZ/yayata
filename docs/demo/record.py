#!/usr/bin/env python3
"""Record the README demo: drive the real yayata binary in a pty with SGR mouse
sequences (vhs cannot click), save an asciicast, then render it with agg.
The demo uses a throwaway data file and config, never your todos.

    cargo build --release
    python3 docs/demo/record.py target/release/yayata docs/demo/demo.cast
    agg --font-size 16 --fps-cap 15 --last-frame-duration 3 docs/demo/demo.cast docs/demo.gif

A caption on a row below the app names each click, because a GIF cannot show the pointer.
"""
import fcntl, json, os, pty, select, shutil, signal, struct, subprocess, sys, tempfile, termios, time

COLS, ROWS = 90, 22  # the app's size; the cast has one more row for the captions
binary, out_path = sys.argv[1], sys.argv[2]
tmp = tempfile.mkdtemp()
config = os.path.join(tmp, "config.toml")
with open(config, "w") as f:
    f.write("[icons]\npreset = 'unicode'\n")  # no Nerd Font needed to render the GIF
env = dict(os.environ, YAYATA_DATA=os.path.join(tmp, "todos.json"), YAYATA_CONFIG=config, TERM="xterm-256color")

def cli(*args):
    subprocess.run([binary, *args], env=env, check=True, capture_output=True)

cli("todo", "add", "Plan the release")  # ids 1..5, in the order they are added
cli("todo", "add", "Write the changelog", "--under", "1")
cli("todo", "add", "Tag v0.5.0", "--under", "1")
cli("todo", "add", "Reply to issues")
cli("todo", "add", "Water the plants")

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

def caption(text):  # drawn on the extra row, outside the app's area
    events.append([round(time.time() - start, 3), "o", f"\x1b7\x1b[{ROWS + 1};1H\x1b[2K\x1b[1;33m {text}\x1b[0m\x1b8"])

def send(data, wait=0.12):
    os.write(fd, data)
    pump(wait)

def mouse(code, x, y, down=True):  # x, y are 0-based cells
    send(f"\x1b[<{code};{x + 1};{y + 1}{'M' if down else 'm'}".encode(), 0.05)

def click(x, y, hover=0.3, after=0.45):
    mouse(35, x, y)  # move first, so the hover highlight shows
    pump(hover)
    mouse(0, x, y)
    mouse(0, x, y, down=False)
    pump(after)

def type_text(text):
    for ch in text:
        send(ch.encode(), 0.07)

# layout of the unicode preset at 90 columns, with the seed above (see src/ui/list.rs)
CHEVRON, DUE, PRIO, MORE = 7, 72, 76, 86
ADD, SORT = (4, ROWS - 1), (72, 3)

pump(1.0)
caption("Click Add, type, Enter: add todos")
click(*ADD)
type_text("Book flights"); send(b"\r", 0.5)
type_text("Call the dentist"); send(b"\r", 0.5)
send(b"\x1b", 0.8)
caption("Click ⋯ on a row, then Indent: nest it under the todo above")
click(MORE, 14)
click(75, 6)
caption("Click the chevron: fold and unfold children")
click(CHEVRON, 4, after=0.9)
click(CHEVRON, 4, after=0.7)
caption("Click the flag, then a chip: set the priority")
click(PRIO, 12)
click(21, 12)  # P0
click(PRIO, 10)
click(31, 10)  # P2
caption("Click the clock, then a chip: set the due date")
click(DUE, 4)
click(19, 5)  # Tomorrow
click(DUE, 8)
click(11, 9)  # Today
caption("Click Sort, then a line: sort by priority (the dim line separates todos)")
click(*SORT)
click(35, 7)  # Sort once by Priority
pump(1.0)
caption("Click the checkbox: done")
click(10, 4)
pump(1.5)
pump(0.5)  # no quit key: the last frame stays on screen
os.kill(pid, signal.SIGTERM)
os.waitpid(pid, 0)
shutil.rmtree(tmp)

with open(out_path, "w") as f:
    f.write(json.dumps({"version": 2, "width": COLS, "height": ROWS + 1, "timestamp": int(start), "env": {"TERM": "xterm-256color"}}) + "\n")
    for e in events:
        f.write(json.dumps(e) + "\n")
print(f"{len(events)} events, {events[-1][0]}s")
