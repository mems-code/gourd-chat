# Logo 源文件

本目录只存设计源文件，不打进安装包。

| 文件 | 要求 | 用途 |
|---|---|---|
| `logo.svg` | 矢量，透明背景 | 设计源文件；界面 logo 和网页标签图标从它导出 |
| `app-icon.png` | 1024×1024，透明背景，主体在中间约 820×820 区域内 | 执行 `pnpm tauri icon design/logo/app-icon.png` 生成 `src-tauri/icons/` 下的全部应用图标 |
| `logo-dark.svg` | 可选，矢量，透明背景 | 深色模式下的界面 logo |

注意：iOS 图标不能有透明通道，生成 iOS 图标时加 `--ios-color "#背景色"`。

## 当前文件（2026-12-23 按 logo1 细节修订：尖顶、领口、三段式大葫芦、细长小葫芦、藤蔓卷须）

| 文件 | 说明 |
|---|---|
| `logo.svg` | 徽标矢量源文件，1000×1000 画布，所有图形都是贝塞尔曲线。改图只改这个文件 |
| `app-icon.svg` / `app-icon.png` | 1024×1024 透明画布，徽标 820×820 居中，用于 `pnpm tauri icon` |
| `emblem.png` | 徽标 2048×2048，透明背景 |
| `logo-full.svg` / `logo-full.png` | 徽标 + "葫芦娃 GOURD"，3120 宽，透明背景。文字是 `<text>`，依赖本机的 Noto Sans SC 字体，交给别人用请给 PNG 或先转曲。"葫芦娃"有商标风险，正式使用前不要放进产品 |
| `logo.jpg`、`logo1.jpg`、`logo1.png` | 原始参考图。`logo1.jpg` 和 `logo1.png` 内容完全相同，实际都是 PNG |

重新出图：用 resvg 渲染 `logo.svg`，再执行 `pnpm tauri icon design/logo/app-icon.png --ios-color "#F5F2E4"`。
