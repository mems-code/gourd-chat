# Logo 源文件

本目录只存设计源文件，不打进安装包。

| 文件 | 要求 | 用途 |
|---|---|---|
| `logo.svg` | 矢量，透明背景 | 设计源文件；界面 logo 和网页标签图标从它导出 |
| `app-icon.png` | 1024×1024，透明背景，主体在中间约 820×820 区域内 | 执行 `pnpm tauri icon design/logo/app-icon.png` 生成 `src-tauri/icons/` 下的全部应用图标 |
| `logo-dark.svg` | 可选，矢量，透明背景 | 深色模式下的界面 logo |

注意：iOS 图标不能有透明通道，生成 iOS 图标时加 `--ios-color "#背景色"`。

## 当前文件（2026-12-23 由 logo1.png 修复毛边，画风不变）

| 文件 | 说明 |
|---|---|
| `logo1.png` | 原图，当前 logo 的唯一来源（`logo1.jpg` 内容与它相同） |
| `emblem.png` | 圆形徽标，2048×2048，透明背景 |
| `app-icon.png` | 1024×1024 透明画布，徽标 820×820 居中，用于 `pnpm tauri icon` |
| `logo-full.png` | 徽标 + "葫芦娃 GOURD"，3678×1966，透明背景。"葫芦娃"有商标风险，正式使用前不要放进产品 |
| `clean.py` | 修复脚本：放大 4 倍，把每种颜色的锯齿边界修成平滑曲线，色块内部的颜色和渐变取自原图 |
| `logo.jpg` | 最早的参考图 |

重新生成：
1. `python -I clean.py logo1.png out.png 6 3` 处理徽标（边界平滑 sigma 6）；文字区域用 `2.5 2` 再跑一次，保持笔画锐利。
2. 按徽标外接正方形裁出 `emblem.png`，缩放到 820 放进 1024 画布得到 `app-icon.png`。
3. `pnpm tauri icon design/logo/app-icon.png --ios-color "#F2EFE1"`。

依赖：Pillow、numpy、scipy。之前手工重绘的矢量版画风偏卡通，已删除，需要时可从 git 历史（提交 8309ea8）找回。
