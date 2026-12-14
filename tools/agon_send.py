#!/usr/bin/env python3
"""Send files to the Agon over its USB cable (YMODEM-1K, 115200 baud).

Start this first (opening the port may reset the VDP), then on the Agon
the receiver (tools/recv.lz80n, compiled to recv.bin) in the folder the
files should go to:

    python3 tools/agon_send.py [-p PORT] FILE[=NAME] ...

NAME is the name on the Agon, relative to the folder recv runs in (it may
contain folders that exist: `examples/fps.bin`); the default is the file's
own name. Needs pyserial (`pip install pyserial`).
"""
import argparse
import glob
import os
import sys
import time

import serial

SOH, STX, EOT, ACK, NAK, CAN, CRC = 0x01, 0x02, 0x04, 0x06, 0x15, 0x18, 0x43


def crc16(data):
    c = 0
    for b in data:
        c ^= b << 8
        for _ in range(8):
            c = (c << 1 ^ 0x1021) if c & 0x8000 else c << 1
            c &= 0xFFFF
    return c


def block(num, data, size):
    data = data.ljust(size, b"\x1a" if num else b"\0")
    head = bytes([SOH if size == 128 else STX, num & 0xFF, 255 - (num & 0xFF)])
    c = crc16(data)
    return head + data + bytes([c >> 8, c & 0xFF])


def wait_for(port, wanted, seconds):
    end = time.time() + seconds
    seen = b""
    while time.time() < end:
        b = port.read(1)
        if not b:
            continue
        if b[0] in wanted:
            return b[0], seen
        seen += b
    return None, seen


def send_block(port, data, what):
    for _ in range(10):
        port.write(data)
        port.flush()
        r, seen = wait_for(port, (ACK, NAK, CAN), 5)
        if r == ACK:
            return
        if r == CAN:
            sys.exit(f"the Agon cancelled ({what})")
    sys.exit(f"no answer from the Agon ({what}); is recv running?")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("-p", "--port", help="serial port (default: the only /dev/cu.usbserial*)")
    ap.add_argument("-w", "--wait", type=int, default=60, help="seconds to wait for recv (default 60)")
    ap.add_argument("files", nargs="+")
    a = ap.parse_args()
    port = a.port
    if not port:
        ports = glob.glob("/dev/cu.usbserial*") + glob.glob("/dev/cu.wchusbserial*") + glob.glob("/dev/ttyUSB*")
        if len(ports) != 1:
            sys.exit(f"give the port with -p (found: {ports or 'none'})")
        port = ports[0]
    files = []
    for f in a.files:
        path, _, name = f.partition("=")
        files.append((path, name or os.path.basename(path)))

    s = serial.Serial()
    s.port, s.baudrate, s.timeout = port, 115200, 0.2
    s.rtscts = s.dsrdtr = False     # (else the ESP32 may reset)
    s.dtr = s.rts = False
    s.open()
    time.sleep(3)                   # (the boot messages of a reset VDP)
    s.reset_input_buffer()
    print(f"{port}: now start recv on the Agon (waiting {a.wait} s)...")
    first = True
    for path, name in files:
        data = open(path, "rb").read()
        r, _ = wait_for(s, (CRC,), a.wait if first else 10)
        first = False
        if r is None:
            sys.exit("the Agon does not ask for a file: start recv on the Agon first")
        head = name.encode() + b"\0" + str(len(data)).encode() + b" "
        send_block(s, block(0, head, 128), name)
        r, _ = wait_for(s, (CRC,), 10)
        for i in range(0, max(len(data), 1), 1024):
            send_block(s, block(i // 1024 + 1, data[i:i + 1024], 1024), name)
        send_block(s, bytes([EOT]), name)
        print(f"  {name}: {len(data)} bytes")
    wait_for(s, (CRC,), 10)
    send_block(s, block(0, b"", 128), "the end")
    # the VDP now hands the files to recv, which writes them
    _, rest = wait_for(s, (), 3 + sum(os.path.getsize(p) for p, _ in files) / 20000)
    s.close()
    print("sent; the Agon writes them to the SD card now")


if __name__ == "__main__":
    main()
