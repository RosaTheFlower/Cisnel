# SPDX-License-Identifier: GPL-3.0-or-later
import sys
sys.path.insert(0, sys.argv[1])
import cv2
import numpy as np

src = cv2.imdecode(np.frombuffer(sys.stdin.buffer.read(), np.uint8), cv2.IMREAD_COLOR)
import json
h, w = src.shape[:2]
profile = json.loads(sys.argv[4])
if profile:
    original_w, original_h = profile['size']
    if abs((w / h) / (original_w / original_h) - 1) > 0.01:
        sys.exit("Use a mesma orientação e proporção da calibração")
    camera = np.array(profile["matrix"], dtype=float)
    camera[0] *= w / original_w
    camera[1] *= h / original_h
    src = cv2.undistort(src, camera, np.array(profile["distortion"]))
ratio = min(1, 1600 / max(h, w))
small = cv2.resize(src, None, fx=ratio, fy=ratio)
gray = cv2.cvtColor(small, cv2.COLOR_BGR2GRAY)
edges = cv2.Canny(cv2.GaussianBlur(gray, (5, 5), 0), 35, 110)
edges = cv2.morphologyEx(edges, cv2.MORPH_CLOSE, np.ones((5, 5), np.uint8))
contours, _ = cv2.findContours(edges, cv2.RETR_LIST, cv2.CHAIN_APPROX_SIMPLE)
for c in sorted(contours, key=cv2.contourArea, reverse=True):
    if cv2.contourArea(c) < gray.size * 0.12:
        break
    corners = cv2.approxPolyDP(c, 0.02 * cv2.arcLength(c, True), True)
    if len(corners) != 4 or not cv2.isContourConvex(corners):
        continue
    pts = corners.reshape(4, 2).astype(np.float32) / ratio
    if cv2.contourArea(pts, oriented=True) < 0:
        pts = pts[::-1]
    pts = np.roll(pts, -pts.sum(axis=1).argmin(), axis=0)
    width, height = map(float, sys.argv[2:4])
    scale = min(12, 4000 / max(width, height))
    x, y = max(2,round(width*scale)), max(2,round(height*scale))
    dest = np.float32([[0,0],[x-1,0],[x-1,y-1],[0,y-1]])
    matrix = cv2.getPerspectiveTransform(pts, dest)
    corrected = cv2.warpPerspective(src, matrix, (x,y))
    sys.stdout.buffer.write(cv2.imencode(".png", corrected)[1].tobytes())
    break
else:
    sys.exit("Borda ausente")

