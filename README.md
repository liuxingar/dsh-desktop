# DSH Desktop 1.1.0 · Windows x64

Rust + Tauri 2 远程客户端。Windows 只负责管理连接及展示 WebView2 窗口。DSH、模型密钥、会话、工作区、工具和插件仍由 NAS 上的 DeepSeek Harness Web 服务管理。无需安装本地 DSH、Docker 或 Node.js 才能使用。

## 安装和首次连接

1. 使用 Windows 10/11 x64，安装 [Microsoft Edge WebView2 Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)。若系统已有，跳过此步。
2. 选择一种分发方式。GNU LLVM 交叉编译版提供当前用户中文安装程序，或将便携 ZIP 的 **全部内容** 解压至同一目录后启动 `dsh-desktop.exe`（旁边必须保留 `WebView2Loader.dll`）。GitHub Actions 的 MSVC 版本使用静态加载器，可单独使用 EXE。两个版本均需系统 WebView2。未签名版本可能触发 SmartScreen，请先验证来源、散列或自行构建。
3. 在“新增网关”中填写名称和 HTTPS 网关根地址，例如 `https://nas.example.com:36200/`。若代理挂在 `/ui/`，保留这个前缀。使用你信任的 NAS 地址，不要填模型 API 地址或单条会话的深层链接。
4. 选择登录方式。旧版配置默认仍为 Token，无需重新添加。两种方式对应不同服务端部署，不会自动降级或混用。
   - **账号密码**：适配 [deepseek-harness-browser 的 Caddy + Authelia 部署](https://github.com/liuxingar/deepseek-harness/blob/HEAD/docker/auth/README.zh.md)。网关填 DSH 首页，不填登录页。点“测试连接”自动识别 HTTPS 登录站点；若为独立域名，请核对域名与端口后再保存。也可手填登录站点（如 `https://auth.example.com:8443`，不带路径和查询参数）。连接后在客户端内的网关登录页输入账号密码，登录成功后返回 DSH。客户端设置不收集密码。若需跨重启保持登录，建议同时勾选网关页的“记住我”；有效期由网关控制。
   - **Token 授权**：粘贴 DSH 启动链接或单独输入启动 Token（不是 DeepSeek API Key）。不要公开或分享启动链接。仅保存配置不会保留令牌。
5. 点击“保存并连接”。未填写受信登录站点时，如果识别到跨域跳转，首次点击只会填入地址，核对后再点一次。每个网关独立使用 WebView2 会话目录；关闭保持登录将使用 InPrivate 模式。切换认证方式、登录站点或网关地址会更换会话目录，外部浏览器的登录状态不会复制进来。
6. 右击系统托盘图标打开“网关设置”切换服务器或重新认证。左击图标、重复启动或按 `Ctrl+Alt+D` 唤醒；全局快捷键冲突时改用托盘。默认关闭收至托盘，彻底退出请从托盘选择“退出”。卸载前请关闭开机启动并从托盘退出。

## 边界和故障排查

- 仅接受 HTTPS，Windows 必须信任网关和登录站点的证书。网关应正确转发外部地址和端口；Authelia 与 DSH 需按服务端文档设置共享 Cookie 父域。客户端探测不携带已登录 Cookie，也不会跟随跳转提交凭据。自动识别只检查首个跳转；存在同源中转时可手填受信登录站点。若会话过期，请通过托盘重新连接。登录账号共享的权限和数据由服务端决定。
- 本地设置与远程页面分窗，Rust 命令校验调用窗口。Token 模式只允许同源导航；账号模式只额外允许指定的 HTTPS 登录来源（精确匹配域名和端口）。不允许第三方弹窗。上传下载走 WebView2 默认机制。Token 采用 GET 根路径 `?token=` → 303 + Cookie，避免在代理日志中记录带参数的 URL。
- 测试不使用已保存的 WebView2 Cookie。无令牌的 401 只表示端点可达；带令牌测试会请求签发临时会话但不会保存。实际登录在远程窗口完成。“已打开”不代表认证或 WebSocket 已完成。遇到 401 或白底认证提示，请从托盘回到设置，重新粘贴有效启动链接。
- 遇到 403，核实反向代理保留 Host、DSH 接受该 trusted-host。若网页正常但对话断连，核实 WebSocket Upgrade 转发、代理超时及 Cookie 作用域。首次连接网络异常或 5xx 时按 2、5、10 秒重试；页面打开后的 WebSocket 恢复由 DSH 自身处理。客户端不会循环刷新会话内容。
- 配置存放于 `%APPDATA%\com.liuxingar.dshdesktop\config.json`；远程会话缓存位于 `%LOCALAPPDATA%\com.liuxingar.dshdesktop\profiles`。删除连接不等同于服务端撤销会话，不保证清除非活动缓存。彻底移除本机登录数据请先退出程序，确认无其他实例后清除对应应用的 profiles 目录；所有网关会要求重新登录。配置损坏时请备份后重命名配置文件再启动。

## 开发与构建

Windows 构建环境：Rust stable MSVC x64、Visual Studio Build Tools 的桌面 C++ 工作负载与 Windows SDK、WebView2、Node.js 22+。在仓库根目录运行：

```powershell
node --test tests/settings.test.cjs
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm exec --yes "--package=@tauri-apps/cli@2.13.1" -- tauri dev
# 或编译发布版
npm exec --yes "--package=@tauri-apps/cli@2.13.1" -- tauri build --bundles nsis
```

输出在 `src-tauri/target/release/` 和其 `bundle/nsis/` 子目录。本地前端为 `ui/` 中的静态资源，不需要前端开发服务器。推送、PR、手动触发 GitHub Actions 的 Windows x64 工作流会运行测试并上传两个 Artifact；只有推送 `v*` 标签才会创建或更新 GitHub Release。未配置代码签名或自动更新。

可选 Linux 交叉构建：另需 Rust `x86_64-pc-windows-gnullvm` 目标、LLVM MinGW（含 windres）、可用的宿主 C 链接器和 NSIS 3。将 LLVM MinGW 的 bin 加入 PATH。示例：

```sh
rustup target add x86_64-pc-windows-gnullvm
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang
export CC_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-clang
cargo build --manifest-path src-tauri/Cargo.toml --locked --release --target x86_64-pc-windows-gnullvm --features tauri/custom-protocol
makensis -DDIST="$PWD/src-tauri/target/x86_64-pc-windows-gnullvm/release" packaging/windows-gnu.nsi
```

## Windows 实机验收清单

- 安装、启动、窗口缩放、系统深浅色、托盘唤醒、快捷键、单实例、开机启动与卸载。
- 首次令牌登录、重启免登录、失效令牌、两个域名的会话隔离、取消保持登录。
- 流式对话、插件界面、文件选择与下载、断网恢复、睡眠唤醒和 NAS 容器重启。
- 远程窗口不得调用设置命令，不应在配置、错误提示或测试日志中出现启动令牌。
