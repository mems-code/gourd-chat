# Logo 源文件

本目录只存设计源文件，不打进安装包。

| 文件 | 要求 | 用途 |
|---|---|---|
| `logo.svg` | 矢量，透明背景 | 设计源文件；界面 logo 和网页标签图标从它导出 |
| `app-icon.png` | 1024×1024，透明背景，主体在中间约 820×820 区域内 | 执行 `pnpm tauri icon design/logo/app-icon.png` 生成 `src-tauri/icons/` 下的全部应用图标 |
| `logo-dark.svg` | 可选，矢量，透明背景 | 深色模式下的界面 logo |

注意：iOS 图标不能有透明通道，生成 iOS 图标时加 `--ios-color "#背景色"`。

## 当前文件（2026-12-23：图形布局取 logo.jpg，配色和元素取 logo1）

| 文件 | 说明 |
|---|---|
| `emblem.png` | 圆形徽标，2048×2048，透明背景 |
| `app-icon.png` | 1024×1024 透明画布，徽标 820×820 居中，用于 `pnpm tauri icon` |
| `logo-full.png` | 徽标 + "葫芦娃 GOURD"，3678×1966，透明背景。文字取自 logo1 修边后的版本。"葫芦娃"有商标风险，正式使用前不要放进产品 |
| `hybrid.py` | 徽标生成脚本：以 logo.jpg 的图形为底，红和奶白换成 logo1 的纯色并去掉纸纹，绿色保留明暗、色相换成 logo1 的绿，底部小山改为红色土丘，大葫芦加 3 条奶白条纹，最后平滑边界 |
| `clean.py` | logo1 修边脚本，文字部分用它处理（`clean.py logo1.png out.png 2.5 2`） |
| `logo.jpg`、`logo1.png` | 两张原图。`logo1.jpg` 与 `logo1.png` 内容相同 |

重新生成：`python -I hybrid.py logo.jpg emblem.png`，再按上面的尺寸生成 `app-icon.png`，最后执行 `pnpm tauri icon design/logo/app-icon.png --ios-color "#F2EFE1"`。依赖 Pillow、numpy、scipy。

脚本里写死了两个位置参数，换原图时要重新测量：徽标圆心和半径（`CX, CY, R`），大葫芦两个颈部的高度（`n1, n2`，4 倍坐标）。
