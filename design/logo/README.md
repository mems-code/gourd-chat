# Logo 源文件

本目录只存设计源文件，不打进安装包。

| 文件 | 要求 | 用途 |
|---|---|---|
| `logo.svg` | 矢量，透明背景 | 设计源文件；界面 logo 和网页标签图标从它导出 |
| `app-icon.png` | 1024×1024，透明背景，主体在中间约 820×820 区域内 | 执行 `pnpm tauri icon design/logo/app-icon.png` 生成 `src-tauri/icons/` 下的全部应用图标 |
| `logo-dark.svg` | 可选，矢量，透明背景 | 深色模式下的界面 logo |

注意：iOS 图标不能有透明通道，生成 iOS 图标时加 `--ios-color "#背景色"`。
