# FEFW Save Editor

[ **English** ](README.md) | [ **简体中文** ](README_zh.md)

> 专为《火焰纹章：命运之织》(Fire Emblem: Fortune's Weave) 打造的原生存档编辑器，
> 基于 Rust 2024 与 [Longbridge NSH](https://github.com/longbridge/nsh) 构建。

FEFW Save Editor 用于读取、分析和编辑 Switch 平台及 Eden、Ryujinx、Yuzu 模拟器的存档。
项目以无头核心库为中心，提供桌面应用、命令行工具和 RomFS 资产提取器三个入口。

## 核心功能

- **存档完整性**：解析 `0xCDEFBCDD` 容器与 24 位偏置指针 AST，校验头部 FNV-1a32 与负载
  FNV-1 32 双层哈希，写回时重建嵌套子存档校验和。
- **角色编辑**：九维成长值、等级/经验、HP、职业、武器熟练度、职业列表、随身道具与技能
  列表；支持单位复制/新建/删除及 JSON 配装预设。
- **运输队仓库**：固定 1329 格，支持存取、数量调整、道具修改与错位插槽抢救修复。
- **支援与 Flag**：12 字节支援点对、C/B/A/S 会话旗标，以及 5 字节窄 / 9 字节宽 Flag
  映射与自动升级。
- **经济与设定**：金币、名声、因果碎片、难度、模式与周目。
- **批量与检索**：跨存档同步货币/设置/运输队/单位，Nucleo 模糊搜索约 5 万个 Flag 及
  角色、道具字典。
- **工作区历史**：动态读取受管理文件，排除根目录 `Global` 内容；支持按范围放弃、
  纯 Rust redb 版本目录与 SHA-256 内容寻址、基于标记文件的保存回滚与一次性 `.bak` 备份、
  干净的原生存档导出包。保存逐个替换文件，完整交互与故障路径仍在验收中。
- **多语言数据**：运行时发现 `locales/` 语言包并按需加载；新增 YAML/JSON 语言包
  并重启即可生效，无需重新编译；实体字典仍按语言分区。

## 工程结构

| Crate | 用途 |
| :--- | :--- |
| `crates/fefw-core` | 领域聚合、应用命令与二进制存档引擎 |
| `crates/fefw-assets` | 语言无关的拓扑数据与按需加载的游戏字典 |
| `crates/fefw-ui` | Longbridge NSH 桌面应用 |
| `crates/fefw-cli` | `fefw-editor` 命令行检查与修复工具 |
| `crates/fefw-extractor` | RomFS/MSBT 资产提取器与 `data` 发布工具（`pack`、`verify`、`fetch`、`upload`） |

## 运行

生成的游戏目录数据（`crates/fefw-assets/data/`）不纳入 Git，作为 GitHub Release 资产
`fefw-assets-data.tar.zst` 发布；缺少该目录时 `crates/fefw-assets/build.rs` 会让构建直接失败。
每个检出先拉取一次：

```bash
tools/fetch_data.sh
```

在仓库根目录执行：

```bash
cargo run -p fefw-ui
cargo run -p fefw-cli -- detect
cargo run -p fefw-cli -- verify /path/to/save/Auto
cargo run -p fefw-extractor -- extract --rom /path/to/romfs --out crates/fefw-assets/data
FEFW_APP_DIR="$(mktemp -d)" cargo test --workspace
```

本地测试时将 `FEFW_APP_DIR` 指向临时目录，UI 配置测试会在那里写入 `config.json`。
Windows 上可先将同名环境变量设为临时目录，再运行 Cargo。

桌面应用面向 macOS、Windows 与 Linux（Linux 下编译 `fefw-ui` 需安装 GTK 4 与 GStreamer：`sudo apt install libgtk-4-dev libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev`）。工作区测试覆盖现有引擎和适配器；桌面面板读取已加载的存档数据并提供编辑控件。平台构建目标和单元测试通过不代表完整 UI 流程已验收。

## 开发

### AI 辅助与 Agent Skills

本项目支持代码图谱与 Agent Skills 辅助开发与代码评审：

- **代码图谱导航**：项目已配置 Codegraph（`.codegraph/` 知识库及 codegraph MCP 服务），支持在工作区多 crate 之间进行精准语义导航、调用链追踪与符号引用检索。


## 文档

- [设计系统](DESIGN.md) — 主题令牌、组件层、交互状态与动效清单
- [架构文档](docs/architecture/ARCHITECTURE.md)
- [存储格式规范](docs/architecture/save-format.md)
- [CLI 适配器与命令](docs/architecture/cli.md)
- [资产提取器指南](crates/fefw-extractor/README.md)

## 许可证

MIT，详见 [LICENSE](LICENSE)。
