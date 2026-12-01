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
  列表；支持单位新建/删除及 JSON 配装预设。
- **运输队仓库**：固定 1329 格分为常规槽（0–998）与固定堆叠槽（999–1328），
  支持逐槽添加/替换/调整/清空；错位或带扩展状态的槽位只做诊断与写保护，不做重写。
- **支援与 Flag**：12 字节支援点对、C/B/A/S 会话旗标，以及 5 字节窄 / 9 字节宽 Flag
  映射与自动升级。
- **经济与设定**：金币、名声、因果碎片、难度、模式与周目。
- **批量与检索**：单文件内的批处理（单位等级、支援点数与会话、已持有的运输队堆叠），
  Nucleo 模糊搜索约 5 万个 Flag 及角色、道具字典。
- **工作区历史**：动态读取受管理文件，排除根目录 `Global` 内容；支持按范围放弃、
  纯 Rust redb 版本目录与 SHA-256 内容寻址、基于标记文件的保存回滚与一次性 `.bak` 备份、
  干净的原生存档导出包。保存逐个替换文件，并提供中断事务恢复。
- **多语言数据**：运行时发现 `locales/` 语言包并按需加载；新增 YAML 语言包
  并重启即可生效，无需重新编译；实体字典仍按语言分区。

## 工程结构

| Crate | 用途 |
| :--- | :--- |
| `crates/fefw-core` | 存档格式引擎：领域聚合、二进制编解码与工作区标识词汇 |
| `crates/fefw-assets` | 语言无关的拓扑数据与按需加载的游戏字典 |
| `crates/fefw-catalog-bridge` | 共享字典规则转换与基于存档观测的运输队拓扑 |
| `crates/fefw-ui` | Longbridge NSH 桌面应用 |
| `crates/fefw-cli` | `fefw-editor` 命令行检查与修复工具 |
| `crates/fefw-extractor` | RomFS/MSBT 资产提取器与 `data` 发布工具（`pack`、`verify`、`fetch`、`upload`） |

## 运行

生成的游戏目录数据（`crates/fefw-assets/data/`）不纳入 Git，随 catalog 版本发布为
`fefw-assets-data.tar.zst` 资产；应用版本 Release 只包含桌面安装包。缺少该目录时
`crates/fefw-assets/build.rs` 会让构建直接失败，因此每个检出先拉取一次：

```bash
tools/fetch_data.sh
```

在仓库根目录执行：

```bash
cargo run -p fefw-ui
cargo run -p fefw-cli -- verify /path/to/save/Auto
cargo run -p fefw-extractor -- extract --rom /path/to/romfs --profile /path/to/verified-profile.json --out /path/to/catalog-staging
cargo test --workspace
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

目录提取需要原始资源及绑定源文件 SHA-256 的 GameData 布局 profile；工具不会自动推断
真实二进制布局，也不能自动修复 `data-v1`。JSON profile 只是提取配置，生成目录仍为
`rkyv`。旧目录继续提供名称查询，但在安装包含已验证实体定义的新目录前，不提供物品／技能
添加候选。所需输入与独立输出目录的使用方式见[提取器指南](crates/fefw-extractor/README.md)。

测试自行创建隔离的临时配置与存档目录。如需以独立配置和历史启动桌面应用，
可在启动前将 `FEFW_APP_DIR` 指向临时目录。

桌面应用面向 macOS、Windows 与 Linux（Linux 下编译 `fefw-ui` 需安装 GTK 4.14 及以上与 GStreamer：`sudo apt install libgtk-4-dev libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev`）。Rust 无头测试覆盖编辑流程、保存和历史的失败路径、响应式几何及虚拟列表节点预算。原生视觉由 `tools/ui-visual` 在对应桌面平台独立检查。

## 开发

### AI 辅助与 Agent Skills

本项目支持代码图谱与 Agent Skills 辅助开发与代码评审：

- **代码图谱导航**：项目已配置 Codegraph（`.codegraph/` 知识库及 codegraph MCP 服务），支持在工作区多 crate 之间进行精准语义导航、调用链追踪与符号引用检索。


## 文档

- [架构文档](docs/architecture/ARCHITECTURE.md)：分层、源码位置、存档格式与 CLI 适配器
- [资产提取器指南](crates/fefw-extractor/README.md)
- [测试指南](docs/testing/README.md)：验证命令、覆盖范围与限制
- [工具说明](tools/README.md)：目录数据获取、CI 检查与原生视觉验证

## 许可证

MIT，详见 [LICENSE](LICENSE)。
