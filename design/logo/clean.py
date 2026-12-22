"""保留 logo1 画风，只修复锯齿和毛边，输出 4 倍高清透明 PNG。

思路：
1. Lanczos 放大 4 倍。
2. 每个像素归到 透明 / 红 / 奶白 / 绿 四类之一。
3. 每一类的二值图做高斯模糊再取最大值，锯齿状的边界变成平滑曲线（色块形状不变）。
4. 每一类内部的颜色用"归一化卷积"从原图同类像素里取，保留渐变和明暗，去掉边缘混色。
5. 按平滑后的类别加 1 像素抗锯齿合成。

用法：python -I clean.py <logo1.png> <输出.png> [边界平滑 sigma] [颜色平滑 sigma]
"""
import sys
import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter

src, out = sys.argv[1], sys.argv[2]
edge_sigma = float(sys.argv[3]) if len(sys.argv) > 3 else 6.0
color_sigma = float(sys.argv[4]) if len(sys.argv) > 4 else 3.0
SCALE = 4

im = Image.open(src).convert("RGBA").crop((490, 400, 1440, 920))  # 徽标 + 文字
im = im.resize((im.width * SCALE, im.height * SCALE), Image.LANCZOS)
a = np.asarray(im).astype(np.float32)
rgb, alpha = a[..., :3], a[..., 3]

# 2. 分类：0 透明、1 红、2 奶白、3 绿（三档绿都算绿）
refs = np.array([[196, 3, 26], [241, 239, 225], [72, 190, 136], [12, 158, 106], [6, 120, 82]], np.float32)
to_label = np.array([1, 2, 3, 3, 3])
nearest = to_label[((rgb[:, :, None] - refs[None, None]) ** 2).sum(-1).argmin(-1)]
label = np.where(alpha < 128, 0, nearest)

# 3. 平滑边界
K = 4
score = np.stack([gaussian_filter((label == k).astype(np.float32), edge_sigma) for k in range(K)])
smooth = score.argmax(0)

# 4. 每类的颜色场：只用原图里"确实属于这一类、且不在边缘"的像素
interior = [(label == k) & (gaussian_filter((label == k).astype(np.float32), 2.0) > 0.98) for k in range(K)]
fields = np.zeros((K,) + rgb.shape, np.float32)
for k in range(1, K):
    m = interior[k].astype(np.float32)
    num = np.stack([gaussian_filter(rgb[..., c] * m, color_sigma) for c in range(3)], -1)
    den = gaussian_filter(m, color_sigma)[..., None]
    # 远离同类像素的地方（新长出来的平滑边缘）用更大范围取色补齐
    num2 = np.stack([gaussian_filter(rgb[..., c] * m, color_sigma * 6) for c in range(3)], -1)
    den2 = gaussian_filter(m, color_sigma * 6)[..., None]
    f = np.where(den > 0.05, num / np.maximum(den, 1e-6), num2 / np.maximum(den2, 1e-6))
    fields[k] = np.clip(f, 0, 255)

# 5. 抗锯齿合成
w = np.stack([gaussian_filter((smooth == k).astype(np.float32), 1.0) for k in range(K)])
w /= w.sum(0, keepdims=True)
opaque = 1 - w[0]
color = (w[1:, ..., None] * fields[1:]).sum(0) / np.maximum(opaque, 1e-6)[..., None]
outimg = np.dstack([np.clip(color, 0, 255), opaque * 255]).round().astype(np.uint8)
Image.fromarray(outimg, "RGBA").save(out)
print("saved", out, outimg.shape)
