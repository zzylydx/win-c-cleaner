# C 盘清理助手 · Win C Cleaner

> 安全优先、审核优先、可逆的磁盘清理助手。Windows 为主，同时支持 macOS / Linux。

**当前状态：v0.1.0 已实现（M0–M2）。桌面端可运行，CI 与 GitHub Release 自动发布已接入。**

[产品需求文档](docs/PRD.md) · [真实清理案例](docs/case-study.md) · [交互 Demo](demo/index.html) · [Releases](https://github.com/zzylydx/win-c-cleaner/releases) · [Apache-2.0](LICENSE)

![仪表盘 Demo](docs/assets/demo-dashboard.png)

---

## 这是什么

C 盘满了，但大多数清理工具要么“一键全删”让人不敢点，要么只清 Temp 和回收站，完全不懂开发者缓存。

这个项目想解决三个问题：

1. **看得懂**：每个项目展示路径、大小、最后使用时间、删除影响。
2. **敢点**：扫描只读；安全项默认勾选，需确认项默认不勾选，受保护项不可选；删除默认进回收站。
3. **清得准**：覆盖 npm / pip / Gradle / Maven / JetBrains / VS Code / Android AVD 等真实大头；系统级操作只走官方路径（如 DISM），不手删 WinSxS。

**明确不做：** 注册表清理、系统“优化”、驱动更新、捆绑安装、广告、默认遥测、自动关闭安全软件。

---

## 评审材料

| 材料 | 说明 |
|---|---|
| [PRD](docs/PRD.md) | 背景、目标、竞品调研、功能需求、规则引擎、安全模型、技术方案、验收标准、里程碑 |
| [真实清理案例](docs/case-study.md) | 本机实测：C 盘 7.2GB → 36.4GB，释放 33.7GB；DISM 被安全软件拦截的复盘 |
| [交互 Demo](demo/index.html) | 可直接打开的前端原型，所有操作均为模拟 |

### 打开 Demo

**方式一：直接打开**

双击 `demo/index.html`。

**方式二：本地服务（推荐）**

```bash
cd demo
python -m http.server 8765
# 浏览器访问 http://127.0.0.1:8765/
```

**评审快捷入口：**

| URL | 内容 |
|---|---|
| `?demo=review` | 审核弹窗（默认只勾安全项） |
| `?demo=scan` | 扫描中状态 |
| `?demo=success` | 清理成功页 |
| `?view=scan` | 扫描清理页 |
| `?view=large` | 大文件页 |
| `?view=history` | 历史记录页 |
| `?view=settings` | 设置页 |
| `?view=safety` | 安全中心 |

> Demo 使用模拟数据，不会扫描或删除真实文件。

### 更多截图

| 审核弹窗 | 扫描中 |
|---|---|
| ![审核](docs/assets/demo-review.png) | ![扫描](docs/assets/demo-scan.png) |

---

## 运行与构建

### 环境要求

| 依赖 | 版本 |
|---|---|
| Node.js | ≥ 20（CI 使用 22） |
| Rust | ≥ 1.77.2 |
| 系统依赖 | Windows：WebView2；macOS：Xcode Command Line Tools；Linux：WebKitGTK 4.1 等（见 CI 安装列表） |

### 常用命令

```bash
npm install          # 安装前端依赖
npm run tauri dev    # 开发模式启动桌面应用
npm run typecheck    # TypeScript 类型检查
npm run build        # 构建前端
npm run tauri build  # 构建安装包（当前平台）

cd src-tauri
cargo test                              # Rust 单元测试
cargo clippy --all-targets -- -D warnings
cargo fmt --all -- --check
```

### 跨平台

| 平台 | 状态 | 产物 |
|---|---|---|
| Windows 10/11 x64 | 已构建验证 | `.msi` / NSIS `.exe` |
| macOS（Intel + Apple Silicon） | CI 构建，universal 包 | `.dmg` / `.app` |
| Linux x64 | CI 构建 | `.AppImage` / `.deb` |

扫描规则按平台过滤：Windows 规则覆盖 Temp、浏览器、npm/pip/Gradle/Maven/JetBrains/VS Code/AVD 等；macOS / Linux 规则覆盖用户缓存、浏览器缓存与常见开发缓存。受保护路径清单同样按平台区分。

### 自动发布

- 推送 `v*` 标签（如 `v0.1.0`）或手动触发 `Release` workflow；
- GitHub Actions 在 Windows / macOS / Ubuntu 上并行构建，并上传产物到对应 GitHub Release；
- 常规提交与 PR 由 `CI` workflow 执行类型检查、构建、格式检查、Clippy 与测试。

---

## 核心设计

### 三层风险模型

| 风险 | 默认 | 典型项目 |
|---|---|---|
| 安全 | 勾选 | 临时文件、浏览器缓存、包管理器缓存、IDE 索引、旧更新包 |
| 需确认 | 不勾选 | Android AVD、Maven 仓库、Docker/WSL、大文件、WinSxS |
| 受保护 | 禁用 | System32、WinSxS 手删、Program Files、个人文档、浏览器登录数据、注册表 |

### 安全不变量

- 扫描只读，不修改文件；
- 删除前必须确认；
- 默认回收站，永久删除二次输入；
- 不跟随符号链接/junction 越界；
- 不删除白名单根之外的文件；
- 不执行任意 shell 命令；
- 管理员助手只接受固定操作 ID；
- 不自动关闭安全软件。

### 推荐技术栈

- **Tauri 2 + Rust**：小安装包、低内存、安全的系统边界；
- **Vue 3 + TypeScript + Vite**：UI 开发效率；
- **本地 JSON 存储**：设置与历史，无需数据库服务；
- **TOML 规则**：可读、可审、可测试。

详见 [PRD 技术方案](docs/PRD.md#11-技术方案)。

---

## 仓库结构

```
.
├─ README.md
├─ LICENSE
├─ package.json
├─ index.html
├─ src/                      # Vue 3 前端
│  ├─ App.vue
│  ├─ api.ts
│  ├─ types.ts
│  └─ styles.css
├─ src-tauri/                # Rust 桌面后端
│  ├─ src/
│  │  ├─ main.rs             # 入口
│  │  ├─ commands.rs         # Tauri 命令
│  │  ├─ scanner.rs          # 只读扫描
│  │  ├─ cleaner.rs          # 审核后清理
│  │  ├─ path_safety.rs      # 路径白名单与受保护路径
│  │  ├─ builtin.toml        # 内置清理规则
│  │  └─ ...
│  ├─ Cargo.toml
│  └─ tauri.conf.json
├─ .github/workflows/
│  ├─ ci.yml                 # 多平台 CI
│  └─ release.yml            # 标签触发自动发布
├─ docs/
│  ├─ PRD.md                 # 产品需求文档
│  ├─ case-study.md          # 真实清理复盘
│  └─ assets/                # 截图
└─ demo/                     # 纯前端交互 Demo
```

---

## 里程碑

| 阶段 | 内容 | 状态 |
|---|---|---|
| M0 | PRD + Demo 评审 | 完成 |
| M1 | Rust 扫描核心 + 规则引擎 + 仪表盘 | 完成 |
| M2 | 审核 + 回收站 + 历史 + 设置 | 完成 |
| M3 | 管理员助手 + 系统缓存 + DISM | 规划中（规则已覆盖部分系统缓存，尚未接入独立提权助手） |
| M4 | 浏览器/开发/应用规则扩充 + 大文件 | 部分完成（内置 37 条规则；大文件页为展示态） |
| M5 | 签名、安装包、更新、Beta | 部分完成（安装包与自动发布已接入，签名/自动更新待配置证书） |

---

## 如何参与

1. 阅读 [PRD](docs/PRD.md)，了解安全边界与设计取舍；
2. 按上方“运行与构建”在本地启动应用，先扫描、再审核；
3. 在 Issue 中反馈规则缺失、误报或 UI 问题；
4. 欢迎提交规则改进与跨平台适配。

**特别想听你的意见：**

- 哪些开发缓存最该优先覆盖？
- 审核弹窗的信息密度是否合适？
- macOS / Linux 上还应补充哪些清理路径？
- 是否需要独立的管理员助手来处理 Windows 系统级缓存？

---

## 许可

[Apache-2.0](LICENSE)。Demo 与文档可自由用于评审与讨论。
