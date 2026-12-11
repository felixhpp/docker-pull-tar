# DockerPull · Tauri 版

无需安装 Docker 或 Python 环境，直接从 Docker Registry 拉取镜像并打包成 `docker load` 可用的 `.tar` 文件。本目录是原 Python 工具（`../app.py`、`../docker_image_puller*.py`）的 Rust + Vue 重写版。

## 技术栈

Vite + Tauri 2 + Rust + Vue 3 + TypeScript

## 要求与落实

- **尽可能别引入过于臃肿的 UI 库**：未使用任何 UI 组件库，样式为纯 CSS；Tauri 仅启用 `dialog` / `opener` 两个插件。
- **打包后保持小体积**：实测 macOS `.app` 5.48 MiB、`.dmg` 2.21 MiB。
- **跨平台**：Tauri 2 配置 `targets: "all"`，可产出 Windows / macOS / Linux 安装包。

## 功能

- 镜像搜索、分页、Tag / 架构选择，支持 Docker Hub 官方源、1ms 加速源、CNB 镜像源、华为云 SWR 源与自定义仓库。
  - 华为云 SWR 使用 `swr.cn-north-4.myhuaweicloud.com` 的 `ddn-k8s/docker.io` 代理命名空间，匿名 Bearer 拉取，选源后自动给仓库名加前缀。
- 下载目录默认取系统 Downloads（macOS / Windows / Linux 自动适配），可在界面直接输入或用「浏览」按钮更改。
- Bearer / Basic 认证，支持仓库账号密码、代理（不使用 / 系统 / 自定义）、SSL 校验开关。
- 层并发下载（8 路），基于本地文件大小的 `Range` 断点续传，失败指数退避重试，SHA256 校验。
- 生成 `docker load` 兼容的 tar：逐层 `layer.tar` / `json`、`manifest.json`、`repositories`。
- 本地 `.tar` 包列表、定位目录与删除。
- 下载阶段、总进度、各层实时速度与进度通过 Tauri 事件推送到界面。
- 界面主题支持「跟随系统 / 亮色 / 暗色」三态切换，默认跟随系统；用户选择保存在本地，系统主题变化时会自动同步。

## 目录结构

```
src/                     Vue 3 前端
  api.ts                 Tauri invoke / 事件封装
  App.vue                布局与状态编排
  components/            搜索、下载配置、进度、本地文件
  style.css              纯 CSS 设计系统
src-tauri/
  src/commands.rs        Tauri 命令与下载流程编排
  src/registry.rs        认证、manifest、断点续传下载与校验
  src/packager.rs        docker load tar 生成
  src/search.rs          镜像搜索与 Tag 接口
  src/progress.rs        进度聚合与事件推送
  tests/pull_image.rs    外网端到端测试（默认忽略）
```

## 开发

```bash
npm install
npm run tauri dev
```

## 构建

```bash
npm run tauri build
```

产物位于 `src-tauri/target/release/bundle/`。

## 测试

```bash
npm test                                        # 前端单元测试（需要 Node 22+）
npm run build                                   # vue-tsc + vite build
cd src-tauri && cargo test                       # 单元测试
cargo test --test pull_image -- --ignored --nocapture   # 需要外网
```

> 环境说明：若本机 `~/.cargo/config` 指向失效镜像，项目内 `.cargo/config.toml` 已用 rsproxy 覆盖，不修改全局配置。

## 与 Python 版的兼容性

- 逐层 fake layer id 采用相同算法 `sha256(parentid + "\n" + digest + "\n")`。
- tar 内 `manifest.json` / `repositories` / 每层 `json` 结构保持一致。
- 续传偏移取自本地文件大小，兼容旧版遗留的半成品文件。
- 认证挑战解析尊重引号（兼容 `Bearer realm=...`、首个参数连写与 realm 内含逗号）。
- 架构识别兼容 `arm/v7` 变体并统一输出 `armv7`；自定义仓库支持显式 `http://` / `https://` 地址。
- 修正了原 Web 版传入 `expected_digest` 却不校验 SHA256 的缺陷：Rust 版统一校验并在失败时删除重下。

## 验证记录

- `cargo test`：15 项单元测试通过；`npm test`：5 项通过。
- 端到端：从 1ms 源拉取 `alpine:3.20/amd64` 并生成 tar，经 `docker load -i` 成功加载为 `alpine:3.20`。
- `npm run build`：Vue 类型检查与 Vite 构建通过。
- `npm run tauri build`：macOS `.app`（5.48 MiB）与 `.dmg`（2.21 MiB）构建成功。

## 相关说明

### macOS 提示「DockerPull 已损坏，无法打开，你应该将它移到废纸篓」

从网络下载的 macOS 应用首次打开时可能被系统的 Gatekeeper 拦截，弹出上述提示。如果弹窗中找不到「仍要打开」按钮，或者点击后无效，可以用命令移除它的隔离标记。

打开「终端」（Terminal），输入以下命令（注意 `quarantine` 后面有一个空格），然后将 DockerPull 从「应用程序」文件夹拖入终端窗口，按下回车：

```bash
sudo xattr -rd com.apple.quarantine 
```

拖入后，命令看起来会像这样：

```bash
sudo xattr -rd com.apple.quarantine /Applications/DockerPull.app
```

回车后输入你的 Mac 登录密码（输入时屏幕不显示），再回车即可。之后再去双击打开 DockerPull 应该就正常了。

#### 若执行后报错 `xattr: [Errno 1] Operation not permitted`

即使使用 `sudo`，终端若没有「完全磁盘访问权限」，系统仍会阻止修改应用的扩展属性。按下面任一方式处理：

**方式一：给终端授权后重试（最直接的修复）**

1. 打开「系统设置」→「隐私与安全性」→「完全磁盘访问权限」。
2. 点 `+`，把「终端」（Terminal，或你用的 iTerm）加进去并打开开关。
3. 完全退出终端再重新打开，然后重新执行：

```bash
sudo xattr -rd com.apple.quarantine /Applications/DockerPull.app
```

可用 `xattr -l /Applications/DockerPull.app` 验证，`com.apple.quarantine` 消失就说明成功了。

**方式二：不用终端，走系统设置放行**

首次双击被拦截后，打开「系统设置」→「隐私与安全性」，在「安全性」区域找到 DockerPull 被阻止的记录，点「仍要打开」/「打开无论如何」。

**方式三：去掉递归参数再试**

隔离属性通常只加在 `.app` 根目录，内层文件本来就没有，去掉 `-r` 可以避免触碰被保护的内部文件：

```bash
sudo xattr -d com.apple.quarantine /Applications/DockerPull.app
```

建议先试方式一，成功后双击打开即可。
