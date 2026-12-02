# MewZich

基于 Rust / GPUI 的音乐播放器原型，目标为 Windows、macOS、Android、iOS。当前提供桌面源码与 Windows x64 / macOS ARM64 发行工作流，**桌面尚未完成完整依赖编译、类型检查与运行验收**；四端尚未实现，没有 Android/iOS 后端或手机安装包。工作流存在不代表已有可用发行版。

主应用仓库：`adoin/MewZich`（GitHub repository ID `1478646208`）。声明式面板 / DSP 插件独立维护于 `adoin/MewZich-plugins`（ID `1478676940`）；主应用发行包不捆绑插件源码。解码器使用独立 SDK 与 `mewzich-codec-host`，不能把 foobar DLL 当成兼容插件直接载入。

## Windows 低资源入口

需要 PowerShell 7、Node.js、Rust 工具链；CI 固定 Rust `1.96.0`。首次安装 JS 校验依赖使用 `npm ci --ignore-scripts`。仓库旁可放置 MewZich-plugins，或设置 `MEWZICH_PLUGIN_ROOT`。

```powershell
./dev.ps1                       # 默认 Validate，不编译 Cargo 依赖
./dev.ps1 -Action CheckCore      # 四个纯 std 模块串行 rustc --test
./dev.ps1 -Action Check          # 显式完整 workspace cargo check
./dev.ps1 -Action Test           # 显式 workspace cargo test
./dev.ps1 -Action Build          # 显式 workspace cargo build
./dev.ps1 -Action Run            # 先构建播放器和 helper，再运行
./dev.ps1 -Action Build -MemoryMiB 4096 -CpuPercent 20 -LogicalProcessors 2
./dev.ps1 -SmokeTest             # 仅 C# 启动器和 exit 0 小进程
```

默认 `jobs=1`、禁用增量、BelowNormal、Job Object CPU hard cap 20%、2 个逻辑处理器亲和性、整棵进程树提交内存 2048 MiB。限制配置失败立即退出，没有无上限回退。CPU 百分比以 Windows Job Object 调度语义为准；亲和性进一步限制可用核。资源上限**不保证构建成功**，GPUI 和链接阶段可能需要更多内存。Job Object 是资源控制，不是安全沙箱。

`npm run check` 执行格式、离线无依赖 metadata、JS 语法、常见秘密模式扫描、外部插件 schema 校验，以及 lyrics/paths/dsp/identity 四个独立 std 模块测试。输出目录使用 `PI_SCRATCH_DIR` 或系统临时目录并清理；这不是完整 Rust 类型检查，也不编译第三方依赖。扫描仅报告命中文件名，不输出秘密值；它不能替代全面秘密审计。

## 发行与维护

见 [维护与发行](docs/maintenance.md)、[插件接口边界](docs/plugin-ecosystem.md)、[第三方声明](THIRD_PARTY_NOTICES.md)。仅 `v*` tag 或显式手动运行触发应用发行；插件仓 push 不触发应用构建。发行工作流尚未在远端运行验证。不要把未签名、未公证的构建称作平台认证安装包。
