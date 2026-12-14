# 星布谷地 · 博物志悬浮窗（Petit Planet Wiki Overlay）

基于 **Tauri 2 + Rust + Windows OCR** 打造的《星布谷地》游戏内悬浮窗快速检索工具。按下快捷键（默认 **`F4`**）自动识别当前游戏画面选中的物品、烹饪菜肴、自由探索材料或居民送礼界面，匹配并在居中悬浮窗内展示完整在线图鉴。

> 本项目为第三方玩家制作的辅助查询工具，仅通过系统窗口截图与 Windows 自带 OCR 进行文字/图标识别，**不会读取或修改游戏内存、进程与本地游戏文件**。游戏相关的名称、角色及素材版权均归原开发商及运营方所有。

## 主要功能

- **多场景自动识别**：
  - **背包 / 图鉴卡片**：识别当前点选的鱼类、昆虫、赶海生物、作物、花卉、家具、服饰、道具，直接打开对应 Wiki 条目。
  - **烹饪列表与探索菜肴**：识别已解锁菜谱详情，或在「探索菜肴」界面同时识别目标菜肴与当前点选食材，实时提示是否为所需材料。
  - **自由探索烹饪**：识别选中材料并自动检测右侧剩余槽位数量（2~4 格）与底部厨具（煮锅 / 烤箱 / 榨汁机），反查并筛选可制作菜谱。
  - **居民赠礼识别**：识别左上角当前赠送居民；未点选礼品时展示该居民的赠礼偏好清单，点选礼品后直接判定属于 **最爱 / 好感 / 反感 / 普通礼物**。
- **游戏窗口锁定与多比例自适应**：
  - 优先锁定《星布谷地》游戏窗口纯客户区（无运行中游戏时自动回退前台窗口），并自动裁剪切换分辨率产生的纯黑边。
  - 内置 16:9 / 16:10 / 21:9 等跨纵横比 UI 锚点自动换算；弹出后的悬浮窗也会按当前显示器/游戏窗口尺寸与 DPI 自动居中缩放。
- **单文件免配置、索引热更与版本检测**：
  - 仓库**不包含游戏原图与 `data/` 数据文件**，Release 仅直接发布单个 **`petit-planet-wiki-overlay.exe`**。
  - 详细图鉴通过内嵌在线 Wiki（默认 `https://petit-planet-wiki.wuiris.com`）实时加载；启动时后台自动拉取并增量热更 `search_index.json`、`recipes.json`、`npc_gifts.json`、`icon_index.bin` 至 `%LOCALAPPDATA%\PetitPlanetWiki\data`，同时检测程序新版本并在顶栏及「首选项」提供一键跳转下载。
- **自定义热键与可靠收起**：
  - 右键系统托盘图标 → **首选项**，支持录制或手动组合任意快捷键，持久化保存至 `%LOCALAPPDATA%\PetitPlanetWiki\settings.json`。
  - 除全局快捷键切换外，无论焦点在顶栏还是下方图鉴内，按 `ESC` 或点击右上角「ESC 收起」均可立即收起悬浮窗。

## 目录结构

```text
pepit-planet-wiki-app/
└── app/
    ├── ui/                    # 原生轻量悬浮窗外壳（顶部栏 / 识别横幅 / 首选项弹窗 / 在线图鉴承载框）
    │   ├── index.html
    │   ├── styles.css
    │   ├── app.js
    │   └── icon.png
    └── src-tauri/
        ├── build.rs           # Release 自动内嵌 UAC 管理员权限清单（requireAdministrator）
        └── src/
            ├── main.rs        # 二进制入口
            ├── lib.rs         # Tauri 应用初始化、托盘菜单、视口适配与 IPC 命令
            ├── hotkey.rs      # 全局热键注册、兼容轮询、全局 ESC 检测与配置持久化
            ├── capture.rs     # 游戏窗口捕获、黑边自动裁剪与跨纵横比坐标换算
            ├── ocr.rs         # Windows OCR (zh-Hans-CN) 封装与图像预处理
            ├── matcher.rs     # 文本与视觉图标混合匹配、烹饪/送礼上下文判定
            ├── recognize.rs   # 多模式屏幕识别编排
            ├── updater.rs     # 启动静默增量热更识别索引与程序新版检测（WinHttp + SHA-256）
            └── assets.rs      # 索引目录探测（优先读取 %LOCALAPPDATA% 热更缓存）
```

## 环境要求与使用说明

### 直接运行（推荐）

- **系统要求**：Windows 10 / 11，需要系统简体中文 OCR（`zh-Hans-CN`）与 WebView2 运行时；悬浮窗内置「运行环境检测」，在托盘右键 **首选项** 中支持一键检测并自动安装缺失组件。
- **推荐分辨率**：游戏建议运行在 **`1280×720` 及以上**分辨率（720p / 1080p / 2K / 4K 及 16:10 / 21:9 均表现良好；极低分辨率如 `640×480` 因字高像素不足会明显影响 OCR 精度）。
- **运行方式**：直接下载并双击运行 **`petit-planet-wiki-overlay.exe`**（会有一次 UAC 管理员授权确认，用于兼容以管理员身份运行的游戏热键捕获与窗口置顶）。首次启动无本地 `data/` 时会自动联网下载全套识别索引至 `%LOCALAPPDATA%\PetitPlanetWiki\data`。
- **运行日志**：位于 `%LOCALAPPDATA%\PetitPlanetWiki\overlay.log`。

### 从源码编译

纯 Rust + 原生 WebView2，**无需安装 Node.js**，仅需 **Rust 工具链**：

```powershell
cd app/src-tauri

# 静态检查（可选）
cargo clippy --all-targets

# 编译 Release 版悬浮窗可执行文件（自动内嵌 UAC 管理员清单）
cargo build --release
```

编译产物位于 `app/src-tauri/target/release/petit-planet-wiki-overlay.exe`。如需指向自定义图鉴或更新源地址，可通过环境变量 `PETIT_WIKI_ASSET_BASE` 指定。

## 开源协议

[MIT License](./LICENSE)
