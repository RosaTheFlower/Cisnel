# SPDX-License-Identifier: GPL-3.0-or-later
"""Read machine stitches in 0.1 mm units. Keep jumps separate from drawn paths."""
import json
import sys

sys.path.insert(0, sys.argv[1])
import pyembroidery as emb

pattern = emb.read(sys.argv[2])
if not pattern or len(pattern.stitches) > 3000000:
    raise ValueError("Bordado vazio ou acima de 3 milhões de pontos")

blocks = []
paths = []
line = []
thread = 0
last = None

def end_line():
    if len(line) >= 2:
        paths.append(line.copy())
    line.clear()

def end_color():
    end_line()
    if paths:
        rgb = None
        if thread < len(pattern.threadlist):
            value = pattern.threadlist[thread].color
            rgb = [(value >> shift) & 255 for shift in (16, 8, 0)]
        blocks.append([thread, rgb, paths.copy()])
        paths.clear()

for x, y, flags in pattern.stitches:
    command = flags & emb.COMMAND_MASK
    point = [x / 10, y / 10]
    if command == emb.STITCH:
        if not line and last is not None:
            line.append(last)
        if not line or line[-1] != point:
            line.append(point)
        last = point
    elif command in (emb.COLOR_CHANGE, emb.NEEDLE_SET):
        end_color()
        thread += 1
        last = None
    elif command == emb.END:
        break
    else:
        end_line()
        last = point if command == emb.JUMP else None
end_color()
json.dump(blocks, sys.stdout, allow_nan=False, separators=(",", ":"))
