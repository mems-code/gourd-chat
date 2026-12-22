"""图形和布局取 logo.jpg，配色和标志元素取 logo1：
- 红 / 奶白改成 logo1 的纯色（去掉纸纹）
- 绿色保留 logo.jpg 的明暗渐变，色相映射到 logo1 的绿
- 底部绿色小山改成 logo1 的红色土丘
- 大葫芦中球加 1 条、大球加 2 条奶白条纹
- 边界平滑 + 抗锯齿，外圈裁成正圆
用法：python -I hybrid.py <logo.jpg> <输出 emblem.png>
"""
import sys
import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, label as cc_label

src, out = sys.argv[1], sys.argv[2]
CX, CY, R = 745.5, 658.0, 221.0
S = 4
size = int(2 * R * S)
im = Image.open(src).convert("RGB").crop((CX - R, CY - R, CX + R, CY + R)).resize((size, size), Image.LANCZOS)
rgb = np.asarray(im).astype(np.float32)
r, g, b = rgb[..., 0], rgb[..., 1], rgb[..., 2]
c = size / 2
yy, xx = np.mgrid[0:size, 0:size]
dist = np.hypot(xx - c + 0.5, yy - c + 0.5)
Rp = R * S

# 1. 分类：0 透明、1 红、2 奶白、3 绿
refs = np.array([[200, 30, 45], [244, 241, 230], [235, 232, 218],
                 [70, 185, 135], [30, 160, 112], [15, 130, 92], [8, 105, 75]], np.float32)
to_lab = np.array([1, 2, 2, 3, 3, 3, 3])
lab = to_lab[((rgb[:, :, None] - refs[None, None]) ** 2).sum(-1).argmin(-1)]
lab[dist > Rp - 2] = 0

# 2. 边界平滑
K = 4
score = np.stack([gaussian_filter((lab == k).astype(np.float32), 6.0) for k in range(K)])
sm = score.argmax(0)
sm[dist > Rp - 2] = 0

# 3. 绿色明暗：从原图绿色内部取亮度场
green_in = (lab == 3) & (gaussian_filter((lab == 3).astype(np.float32), 2.0) > 0.98)
lum = 0.3 * r + 0.59 * g + 0.11 * b
m = green_in.astype(np.float32)
lf = gaussian_filter(lum * m, 4) / np.maximum(gaussian_filter(m, 4), 1e-6)
lf2 = gaussian_filter(lum * m, 24) / np.maximum(gaussian_filter(m, 24), 1e-6)
lf = np.where(gaussian_filter(m, 4) > 0.05, lf, lf2)
lo, hi = np.percentile(lum[green_in], [2, 98])
t = np.clip((lf - lo) / (hi - lo), 0, 1)
dark, mid, light = (np.array(v, np.float32) for v in ([6, 120, 82], [12, 158, 106], [72, 190, 136]))
t3 = t[..., None]
green = np.where(t3 < 0.5, dark + (mid - dark) * (t3 / 0.5), mid + (light - mid) * ((t3 - 0.5) / 0.5))

# 4. 连通域：找底部小山和大葫芦
comps, n = cc_label(sm == 3)
def comp_at(x, y):
    return comps == comps[int(y), int(x)]
mound = comp_at(c, c + 0.80 * Rp)
gourd = comp_at(c, c + 0.25 * Rp)
print("mound px", mound.sum(), "gourd px", gourd.sum(), "disc px", (dist < Rp).sum())
assert gourd.sum() < 0.25 * (dist < Rp).sum(), "大葫芦和背景连通了，描边没闭合"
assert mound.sum() < 0.03 * (dist < Rp).sum(), "土丘和背景连通了"
sm[mound] = 1

# 5. 条纹：按宽度曲线找两个颈部，再在中球、大球画弧形条纹
rows = np.nonzero(gourd.any(1))[0]
top, bottom = rows.min(), rows.max()
width = gourd.sum(1).astype(float)
ws = gaussian_filter(width, 6)
# 两个颈部的位置（4 倍坐标），按 logo.jpg 量出：上颈约 590，下颈约 923
n1, n2 = 590, 923
print("gourd", top, bottom, "necks", n1, n2)
outline = 0.030 * Rp  # 条纹粗细接近奶白描边
def stripe(y0, sag):
    halfw = ws[int(y0)] / 2
    yc = y0 + sag * ((xx - c) / max(halfw, 1)) ** 2 * halfw
    return gourd & (np.abs(yy - yc) < outline / 2)
for y0 in [n1 + 0.58 * (n2 - n1), n2 + 0.34 * (bottom - n2), n2 + 0.64 * (bottom - n2)]:
    sm[stripe(y0, 0.10)] = 2

# 6. 合成
w = np.stack([gaussian_filter((sm == k).astype(np.float32), 1.2) for k in range(K)])
w /= np.maximum(w.sum(0, keepdims=True), 1e-6)
ring = np.clip(Rp - 1 - dist, 0, 1)  # 外缘正圆抗锯齿
red = np.array([195, 3, 26], np.float32)
cream = np.array([242, 239, 225], np.float32)
col = w[1, ..., None] * red + w[2, ..., None] * cream + w[3, ..., None] * green
op = (1 - w[0]) * ring
col = col / np.maximum(1 - w[0], 1e-6)[..., None]
img = np.dstack([np.clip(col, 0, 255), op * 255]).round().astype(np.uint8)
Image.fromarray(img, "RGBA").resize((2048, 2048), Image.LANCZOS).save(out)
print("saved", out)
