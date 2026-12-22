# Logo 源文件

本目录只存设计源文件，不打进安装包。

| 文件 | 要求 | 用途 |
|---|---|---|
| `logo.svg` | 矢量，透明背景 | 设计源文件；界面 logo 和网页标签图标从它导出 |
| `app-icon.png` | 1024×1024，透明背景，主体在中间约 820×820 区域内 | 执行 `pnpm tauri icon design/logo/app-icon.png` 生成 `src-tauri/icons/` 下的全部应用图标 |
| `logo-dark.svg` | 可选，矢量，透明背景 | 深色模式下的界面 logo |

注意：iOS 图标不能有透明通道，生成 iOS 图标时加 `--ios-color "#背景色"`。

## 当前文件（2026-12-22 由 logo.jpg 生成）

| 文件 | 说明 |
|---|---|
| `logo.jpg` | 原图（米色纸纹背景，右下角有"元宝 AI生成"水印） |
| `emblem.png` | 圆形徽标，透明背景，446×446 |
| `app-icon.png` | 1024×1024 透明画布，徽标缩放到 820×820 居中，用于 `pnpm tauri icon` |
| `logo-full.png` | 徽标 + "葫芦娃 HULU"文字，透明背景。文字含"葫芦娃"，有商标风险，正式使用前不要放进产品 |

iOS 图标已用 `--ios-color "#FCFBEE"`（原图纸色）填充背景。还没有矢量版 `logo.svg`，需要设计师按徽标重绘。
