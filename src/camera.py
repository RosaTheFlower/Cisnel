# SPDX-License-Identifier: GPL-3.0-or-later
import sys
import json
sys.path.insert(0, sys.argv[1])
import cv2
import numpy as np

cv2.setNumThreads(3)
images = json.load(sys.stdin)
points = []
size = None
for path in images:
    gray = cv2.imdecode(np.fromfile(path, dtype=np.uint8), cv2.IMREAD_GRAYSCALE)
    if gray is None:
        sys.exit("Imagem ilegível")
    h, w = gray.shape
    if size and size != (w, h):
        sys.exit("Todas as imagens precisam da mesma resolução e orientação")
    size = (w, h)
    scale = min(1.0, 1600 / max(size))
    small = cv2.resize(gray, None, fx=scale, fy=scale)
    found, corners = cv2.findChessboardCornersSB(small, (9, 6))
    if found:
        points.append(corners / scale)
if len(points) < 3:
    sys.exit("Fotografe o padrão inteiro em pelo menos três ângulos diferentes")
target = np.zeros((54, 3), np.float32)
target[:, :2] = np.mgrid[:9, :6].T.reshape(-1, 2)
error, camera, coeffs, _, _ = cv2.calibrateCamera(
    [target] * len(points), points, size, None, None, flags=cv2.CALIB_FIX_K3)
if not np.isfinite(error) or error > max(size) * 0.002 or not 0.1 < camera[0,0] / max(size) < 8:
    sys.exit("Calibração imprecisa. Varie os ângulos e repita com fotos nítidas.")
json.dump(dict(size=size, error=error, matrix=camera.tolist(),
               distortion=coeffs.ravel().tolist(), views=len(points)), sys.stdout, allow_nan=False)

