# TRPG Chat 桌面客户端

这个 Tauri 2 客户端的 React 前端独立维护在本仓的 `src/`。初版沿用 Web 前端的 `36e2132`，随桌面应用打包 HTML、JavaScript、样式和主题图片。

在服务器设置中可选择官方站点或兼容的自托管实例。开发模式默认连接 `http://localhost:4173`，正式构建默认连接官方站点。本机回环服务加载应用内的界面，并将 API 和实时事件转发到所选实例。登录会话与本地偏好按实例保存。离线时仍会显示内置界面，登录和跑团数据需要与实例连接。

## 本地开发

准备 Node.js 22、Rust 和当前平台的 Tauri 系统依赖。

```sh
npm ci
npm run dev
npm test
npm run build:frontend
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run tauri -- build --no-bundle -- --locked
```

提交前用 `npm run format:check` 和 `cargo fmt --manifest-path src-tauri/Cargo.toml --check` 检查界面和 Rust 的代码格式。界面格式可用 `npm run format` 修正。

默认构建使用社区版的应用标识和图标，更新检查默认关闭。自行分发时，可以配置自己的更新地址和签名公钥。
开发和打包命令都会先编译本仓前端。编辑前端后可重启 `npm run dev` 加载新构建。Windows 安装包可通过 `npm run tauri -- build --bundles nsis -- --locked` 生成。

官方安装包也从本仓源码构建。发布流程通过 `--config src-tauri/tauri.official.conf.json` 保留原官方名称和应用标识，并启用本仓 Releases 的更新源。此配置只含验签公钥，发布签名所需的私钥由发布环境提供。

## 许可证

本仓的源码、文档和独立图标采用 [Apache License 2.0](LICENSE)。团录及其名称和标志的商标权保留。第三方依赖各自适用其许可证。

[Tauri 系统依赖](https://v2.tauri.app/start/prerequisites/) · [本仓 Releases](https://github.com/trpg-chat/trpg-chat-desktop-client/releases) · [官网桌面端下载](https://trpg-chat.guyuemochen.tech/download/)
