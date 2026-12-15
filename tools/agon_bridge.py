#!/usr/bin/env python3
"""Drive the Agon from the computer over its USB cable.

Keeps the serial port open (opening it may reset the VDP, so it is opened
once), logs everything the Agon sends, and takes commands from a FIFO.

    python3 tools/agon_bridge.py [-p PORT] [-d DIR]

DIR (default /tmp/agon) gets:
    in      a FIFO: write command lines to it
    raw.log every byte from the Agon
    out.log the same, printable text only
Commands:
    type TEXT        TEXT as key presses (\\r Enter, \\e Escape, \\xNN a byte)
    send FILE[=NAME] ...   YMODEM to a receiver running on the Agon
                           (recv, or `ymodem -r`)
    quit

On the Agon, once after a reset of the VDP: `SET Console 1` (MOS 3) or
`VDU 23,0,254,1`: the VDP then takes the bytes from the USB port as key
presses and copies its VDU input to the USB port. Byte 0x1A (Ctrl-Z) is
never sent: the VDP would enter its ZDI debugger.
"""
import argparse
import glob
import os
import select
import sys
import time

import serial

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import agon_send  # noqa: E402


def unescape(t):
    out = bytearray()
    i = 0
    while i < len(t):
        c = t[i]
        if c == "\\" and i + 1 < len(t):
            n = t[i + 1]
            if n == "r":
                out.append(13); i += 2; continue
            if n == "n":
                out.append(13); i += 2; continue
            if n == "e":
                out.append(27); i += 2; continue
            if n == "\\":
                out.append(92); i += 2; continue
            if n == "x" and i + 3 < len(t) + 1:
                out.append(int(t[i + 2:i + 4], 16)); i += 4; continue
        out += c.encode("latin-1")
        i += 1
    return bytes(b for b in out if b != 0x1A)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("-p", "--port")
    ap.add_argument("-d", "--dir", default="/tmp/agon")
    a = ap.parse_args()
    port = a.port
    if not port:
        ports = glob.glob("/dev/cu.usbserial*") + glob.glob("/dev/cu.wchusbserial*") + glob.glob("/dev/ttyUSB*")
        if len(ports) != 1:
            sys.exit(f"give the port with -p (found: {ports or 'none'})")
        port = ports[0]
    os.makedirs(a.dir, exist_ok=True)
    fifo = os.path.join(a.dir, "in")
    if not os.path.exists(fifo):
        os.mkfifo(fifo)
    raw = open(os.path.join(a.dir, "raw.log"), "ab", buffering=0)
    txt = open(os.path.join(a.dir, "out.log"), "a", buffering=1)

    s = serial.Serial()
    s.port, s.baudrate, s.timeout = port, 115200, 0
    s.rtscts = s.dsrdtr = False
    s.dtr = s.rts = False
    s.open()
    print(f"{port} open; commands to {fifo}", flush=True)
    fd = os.open(fifo, os.O_RDONLY | os.O_NONBLOCK)
    pending = b""

    def log(data):
        raw.write(data)
        txt.write("".join(chr(b) if 32 <= b < 127 or b in (10, 13) else "" for b in data).replace("\r\n", "\n").replace("\r", "\n"))

    while True:
        try:
            r, _, _ = select.select([s.fileno(), fd], [], [], 1.0)
            if s.fileno() in r:
                data = s.read(4096)
                if data:
                    log(data)
        except (serial.SerialException, OSError) as e:
            # the USB adapter went away for a moment (a reset can do it):
            # open the port again when it is back
            txt.write(f"\n[bridge] port lost ({e}); waiting for it\n")
            print(f"port lost: {e}", flush=True)
            try:
                s.close()
            except Exception:  # noqa: BLE001
                pass
            while True:
                time.sleep(1)
                try:
                    s.open()
                    break
                except (serial.SerialException, OSError):
                    pass
            txt.write("\n[bridge] port open again\n")
            print("port open again", flush=True)
            continue
        if fd in r:
            chunk = os.read(fd, 4096)
            if not chunk:                    # the writer closed: reopen
                os.close(fd)
                fd = os.open(fifo, os.O_RDONLY | os.O_NONBLOCK)
                continue
            pending += chunk
            while b"\n" in pending:
                line, pending = pending.split(b"\n", 1)
                cmd = line.decode("utf-8", "replace").rstrip("\n").lstrip()
                if not cmd:
                    continue
                txt.write(f"\n[bridge] {cmd}\n")
                verb, _, rest = cmd.partition(" ")
                if verb == "type":
                    s.write(unescape(rest))
                    s.flush()
                elif verb == "send":
                    s.timeout = 0.2
                    try:
                        files = []
                        for f in rest.split():
                            path, _, name = f.partition("=")
                            files.append((path, name or os.path.basename(path)))
                        msg = send_files(s, files, log)
                    except SystemExit as e:
                        msg = f"send failed: {e}"
                    except Exception as e:  # noqa: BLE001
                        msg = f"send failed: {e!r}"
                    s.timeout = 0
                    txt.write(f"\n[bridge] {msg}\n")
                elif verb == "quit":
                    s.close()
                    return
                else:
                    txt.write(f"[bridge] unknown command: {verb}\n")


def send_files(s, files, log):
    """YMODEM batch, the same as agon_send.py; what else comes is logged."""
    r, seen = agon_send.wait_for_c(s, 30)
    log(seen)
    if r is None:
        return "no receiver (start recv on the Agon first)"
    first = True
    for path, name in files:
        data = open(path, "rb").read()
        if not first:
            r, seen = agon_send.wait_for(s, (agon_send.CRC,), 10)
            log(seen)
        first = False
        head = name.encode() + b"\0" + str(len(data)).encode() + b" "
        agon_send.send_block(s, agon_send.block(0, head, 128), name)
        agon_send.wait_for(s, (agon_send.CRC,), 10)
        for i in range(0, max(len(data), 1), 1024):
            agon_send.send_block(s, agon_send.block(i // 1024 + 1, data[i:i + 1024], 1024), name)
        agon_send.send_block(s, bytes([agon_send.EOT]), name)
    agon_send.wait_for(s, (agon_send.CRC,), 10)
    agon_send.send_block(s, agon_send.block(0, b"", 128), "the end")
    return "sent: " + ", ".join(n for _, n in files)


if __name__ == "__main__":
    main()
