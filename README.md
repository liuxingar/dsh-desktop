# DSH Desktop 1.3.4 · Windows x64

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

## v1.3.4 图标与更新

- 应用、托盘和网关设置页改用 DeepSeek Harness 的鲸鱼图标。
- 会话过期后，客户端会识别登录页，关闭失效远程窗口并回到网关设置，提示“登录已过期，请重新登录”。
- 客户端启动 30 秒后及运行期间每 12 小时检查一次 [GitHub Releases](https://github.com/liuxingar/dsh-desktop/releases) 的最新公开稳定版。也可在“桌面偏好”下点击“检查更新”。若仓库私有或没有公开稳定版，GitHub 可能返回 404。
- 自动检查失败不提示；发现新版后窗口最顶部标题栏的齿轮左侧出现下载图标。点击图标或通过托盘“检查更新”手动检查，有新版时 Windows 会弹出确认框。确认后，客户端下载安装包和签名，验证 Ed25519 签名。验证通过后才启动 NSIS 安装向导并退出客户端；请按向导完成安装。签名验证失败时不会运行安装包。此签名不是 Windows Authenticode，SmartScreen 仍可能提示未知发布者。
- **便携版接受更新后会转为安装版**。如需保持便携使用，请取消更新，点击“发布页”手动下载新版便携程序，退出旧版后再替换。

## 软件更新代理

点击窗口顶部齿轮 → 桌面偏好 → 软件更新代理。默认跟随系统，支持 Windows 手动代理和进程环境变量；浏览器扩展和 PAC 脚本不能保证生效。也可选择直接连接、HTTP 或 SOCKS5（代理端解析域名）。自定义模式填写主机和实际监听端口，不填协议或凭据。

“测试 GitHub 连接”使用当前输入查询公开版本并下载签名文件，不会安装或保存。点击“保存”后，下次检查、下载签名和安装包使用同一套配置。此选项不修改系统代理或 WebView2 设置，NAS 连接探测直连。

## 后台提醒

- 统计和通知以当前网关的完整会话列表为准，包含所有工作区、未分组及正常显示的自动化会话，不受搜索、折叠或分页影响。排除归档、已删除、空白、子代理及内部侧会话。每个会话在每项指标中最多计一次，取消归档不会重发历史提醒。
- 手动升级前从托盘退出旧客户端。沿用原有网关、登录方式和会话目录。后台提醒默认开启，可在“桌面偏好”关闭横幅或单独发送测试通知。若测试通知不可见，检查 Windows 通知权限和勿扰模式。
- 当前网关连接成功后，设置页及托盘悬停提示显示运行、未读和待处理会话数。红点表示未读，橙点表示待授权、待回答或计划审核，优先显示橙点。按 DSH 实际已读状态清除，不会代你标记已读。
- DSH 远程窗口不在前台时，新未读结果、失败或待处理事项可触发系统通知。点击通知唤醒当前窗口，不直接切换会话。首次同步不为历史消息弹窗，5 秒内限制重复提醒。退出程序、登录过期、断开连接时没有离线推送。
- 通过客户端 WebView 初始化脚本观察 DSH 0.4.0-alpha.1 会话状态模块，Rust 每 3 秒读取汇总数字，不采集对话、标题或账号信息。仅作用于网关顶层页面，不在独立认证域名运行。该适配依赖 DSH 内部模块协议，若升级后持续显示“等待会话状态”，请核对网关版本；仍可正常聊天。

## 边界和故障排查

- 仅接受 HTTPS，Windows 必须信任网关和登录站点的证书。网关应正确转发外部地址和端口；Authelia 与 DSH 需按服务端文档设置共享 Cookie 父域。客户端探测不携带已登录 Cookie，也不会跟随跳转提交凭据。自动识别只检查首个跳转；存在同源中转时可手填受信登录站点。若会话过期，请通过托盘重新连接。登录账号共享的权限和数据由服务端决定。
- 本地设置与远程页面分窗，Rust 命令校验调用窗口。Token 模式只允许同源导航；账号模式只额外允许指定的 HTTPS 登录来源（精确匹配域名和端口）。不允许第三方弹窗。网页新窗口请求中，普通 HTTP(S) 链接经确认后交给默认浏览器；标题栏最小化按钮左侧的齿轮打开网关设置。上传下载走 WebView2 默认机制。Token 采用 GET 根路径 `?token=` → 303 + Cookie，避免在代理日志中记录带参数的 URL。
- 测试不使用已保存的 WebView2 Cookie。无令牌的 401 只表示端点可达；带令牌测试会请求签发临时会话但不会保存。实际登录在远程窗口完成。“已打开”不代表认证或 WebSocket 已完成。遇到 401 或白底认证提示，请从托盘回到设置，重新粘贴有效启动链接。
- 遇到 403，核实反向代理保留 Host、DSH 接受该 trusted-host。若网页正常但对话断连，核实 WebSocket Upgrade 转发、代理超时及 Cookie 作用域。首次连接网络异常或 5xx 时按 2、5、10 秒重试；页面打开后的 WebSocket 恢复由 DSH 自身处理。客户端不会循环刷新会话内容。
- 配置存放于 `%APPDATA%\com.liuxingar.dshdesktop\config.json`；远程会话缓存位于 `%LOCALAPPDATA%\com.liuxingar.dshdesktop\profiles`。删除连接不等同于服务端撤销会话，不保证清除非活动缓存。彻底移除本机登录数据请先退出程序，确认无其他实例后清除对应应用的 profiles 目录；所有网关会要求重新登录。配置损坏时请备份后重命名配置文件再启动。

## 开发与构建

Windows 构建环境：Rust stable MSVC x64、Visual Studio Build Tools 的桌面 C++ 工作负载与 Windows SDK、WebView2、Node.js 22+。在仓库根目录运行：

```powershell
node --test tests/settings.test.cjs tests/proxy.test.cjs
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm exec --yes "--package=@tauri-apps/cli@2.13.1" -- tauri dev
# 或编译发布版
npm exec --yes "--package=@tauri-apps/cli@2.13.1" -- tauri build --bundles nsis
```

输出在 `src-tauri/target/release/` 和其 `bundle/nsis/` 子目录。本地前端为 `ui/` 中的静态资源，不需要前端开发服务器。GitHub Actions 的 Windows x64 工作流只负责测试、构建和上传构建产物，不签名、不发布 Release。

可选 Linux 交叉构建：另需 Rust `x86_64-pc-windows-gnullvm` 目标、LLVM MinGW（含 windres）、可用的宿主 C 链接器和 NSIS 3。将 LLVM MinGW 的 bin 加入 PATH。示例：

```sh
rustup target add x86_64-pc-windows-gnullvm
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang
export CC_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-clang
cargo build --manifest-path src-tauri/Cargo.toml --locked --release --target x86_64-pc-windows-gnullvm --features tauri/custom-protocol
makensis -DDIST="$PWD/src-tauri/target/x86_64-pc-windows-gnullvm/release" packaging/windows-gnu.nsi
```

## 签名与发布

1. 从同一次通过测试的 Windows 构建中取出便携版 `dsh-desktop.exe` 和 NSIS 安装包，将安装包命名为 `DSH-Desktop-1.3.4-x64-Setup.exe`。创建对应标签 `v1.3.4` 的 Release 草稿。
2. 在本地仓库根目录运行以下命令，将占位符替换为实际路径。使用与客户端内置公钥配对的 Ed25519 私钥，私钥保存在仓库外，不提交、不上传。

   ```sh
   node packaging/sign.cjs "<私钥 PEM 路径>" "<DSH-Desktop-1.3.4-x64-Setup.exe 路径>"
   ```

3. 确认生成 `DSH-Desktop-1.3.4-x64-Setup.exe.sig`，为最终发布文件生成 `SHA256SUMS.txt`。签名后不要修改安装包。
4. 将安装包、对应的 `.exe.sig`、便携版和 `SHA256SUMS.txt` 四个附件全部上传至草稿，核对版本、文件名及散列后再发布为公开稳定版。仅在私有仓库发布不会让匿名客户端获得更新。

## Windows 实机验收清单

- 安装、启动、窗口缩放、系统深浅色、托盘唤醒、快捷键、单实例、开机启动与卸载。
- 检查新图标、启动和手动检查更新、取消更新、签名无效时拒绝安装，以及验签成功后启动向导并退出客户端。
- 首次令牌登录、重启免登录、失效令牌、两个域名的会话隔离、取消保持登录。
- 流式对话、插件界面、文件选择与下载、断网恢复、睡眠唤醒和 NAS 容器重启。
- 远程窗口不得调用设置命令，不应在配置、错误提示或测试日志中出现启动令牌。
