# TRPG Chat 桌面客户端

这个 Tauri 2 客户端在本地窗口中加载团录聊天站点。启动后，可在服务器设置中连接官方站点或兼容的自托管实例。开发模式默认尝试 http://localhost:4173，正式构建默认尝试官方站点。站点管理登录和消息，客户端通过 WebView 保持登录会话。

## 本地开发

准备 Node.js 22、Rust 和当前平台的 Tauri 系统依赖。

```sh
npm ci
npm run dev
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run tauri -- build --no-bundle -- --locked
```

本仓使用独立的应用标识和图标。自行分发构建时，可在 src-tauri/tauri.conf.json 中配置自己的更新地址和签名公钥来启用更新。官方安装包及其更新通过官方发布仓分发。

## 许可证

本仓的源码、文档和独立图标采用 [Apache License 2.0](LICENSE)。团录及其名称和标志的商标权保留。第三方依赖各自适用其许可证。

[Tauri 系统依赖](https://v2.tauri.app/start/prerequisites/) · [官方桌面端下载](https://github.com/trpg-chat/trpg-chat-downloads/releases)
