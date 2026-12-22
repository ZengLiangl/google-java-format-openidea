# google-java-format for OpenIDEA

IntelliJ [google-java-format](https://github.com/google/google-java-format) 插件的 OpenIDEA 移植版，用于按照 Google Java Style 或 AOSP Style 格式化 Java 源码。

由于 IDEA 插件是 JVM 字节码，而 OpenIDEA 插件是 WebAssembly 组件，本插件使用 OpenIDEA Rust SDK 重新实现：将上游 `google-java-format` jar 嵌入组件，首次使用时自动释放到插件私有目录，再通过本地 Java 命令行执行格式化，并将结果转换为最小行级差异（`TextEdit`）写回编辑器。

## 分支说明

| 分支 | 适用 JDK | 内置 google-java-format 版本 | 插件包 |
| --- | --- | --- | --- |
| `master` | JDK 8+ | `1.7`（all-deps shaded jar） | `aliang.google-java-format-2.1.0.oiplugin` |
| `2.0.0` | JDK 21+ | `2.0.0`（含 `--max-line-length` 与 cleanup） | `google-java-format-2.0.0.oiplugin` |

> 当前分支为 **`master`**（JDK 8+）。如果需要最新上游 2.0.0 排版引擎、Java 21 语法支持或自定义最大行宽，请切换到 `2.0.0` 分支。

## 功能

- Java 文件格式化（`Reformat Code` / `Format Document` 及选区格式化）
- **项目级开关**：在 **Settings → Plugins → google-java-format** 按项目独立配置（保存在项目的 `.openidea/settings.toml`）：
  - `Enable google-java-format`：默认关闭；未开启的项目自动回退到 OpenIDEA 默认的 Java 语言服务器格式化
  - `Code style`：`Default Google Java style`（2 空格）/ `AOSP style`（4 空格）
- 仅输出最小行级差异编辑，避免整屏闪烁与光标跳转

## 安装与使用

1. 打开 OpenIDEA → **Settings → Plugins → Install Plugin from Package File…**（或 Available 里搜索）
2. 选择本分支对应的 `.oiplugin` 包安装并重启窗口
3. 在插件详情的 **Permissions** 中确认 `process:java` 指向可用的 Java 可执行文件（`master` 分支使用 JDK 8+ 即可）

### 必做步骤：设置格式化程序路由

> **注意**：仅安装插件还不够。OpenIDEA 默认只使用内置的 Java 语言服务器（jdtls）格式化；只有在 **Plugin Formatters** 中显式选择本插件后，格式化请求才会转给 google-java-format。

4. 打开 **Settings → Editor → Code Style → Plugin Formatters**，将 **java** 从 `Automatic (language server first)` 改为 `google-java-format`。此设置只需配置一次，**未选择时本插件不会被调用**。

### 项目级开关

5. 在需要使用本插件的项目中，打开 **Settings → Plugins → google-java-format**（确保右上角为 `This project`），勾选 **Enable google-java-format**。
   - 未勾选的项目会自动回退到 OpenIDEA 默认的 Java 语言服务器格式化，互不影响。
   - 本插件的设置只保存在项目的 `.openidea/settings.toml` 中，不需要任何全局配置。

## 权限说明

- `process:java`（High risk）：调用本地 `java` 执行格式化。IDE 会记录所选可执行文件路径并校验哈希。
- `project.read`：读取当前打开的 Java 源码文本。

## 从源码构建

前置条件：已安装 Rust 工具链与 `wasm32-wasip2` target，并确保同级目录存在 `../openidea`（或自行调整 `Cargo.toml` 中的 `openidea-plugin` 依赖路径）。

```bash
cargo test
openidea-plugin build
openidea-plugin pack . --key aliang.key --publisher aliang --out aliang.google-java-format-2.1.0.oiplugin
openidea-plugin check aliang.google-java-format-2.1.0.oiplugin
```

## 发布（插件市场）

插件通过 [l0ng-ai/openidea-plugins](https://github.com/l0ng-ai/openidea-plugins) 注册表上架（PR 审核制）。发布新版流程：

1. `openidea-plugin pack . --key aliang.key --publisher aliang`（密钥不入库，见 `.gitignore`）
2. 把 `.oiplugin` 附到本仓库 GitHub Release，记录 `shasum -a 256` 结果
3. 向 openidea-plugins 仓库提 PR：
   - `publishers/aliang.toml`（首次）：

     ```toml
     name = "aliang"
     owners = ["ZengLiangl"]
     keys = ["mTrZA+M0Yc46XLk/yEbX3g49hDnfwrdHqIy5iivT0pE="]
     revoked-keys = []
     ```

   - `plugins/aliang.google-java-format.toml`：

     ```toml
     repository = "https://github.com/ZengLiangl/google-java-format-openidea"

     [[versions]]
     version = "2.1.0"
     package = "https://github.com/ZengLiangl/google-java-format-openidea/releases/download/v2.1.0/aliang.google-java-format-2.1.0.oiplugin"
     sha256 = "f60d76eb775aa8304cbbcad15f2c87561e094fab8a4f8a3e3a5e26905605be7b"
     ```

### 权限说明（高风险能力用途）

- `process:java`（High risk）：通过本地 `java` 运行打包的 google-java-format jar 执行格式化——这是把 JVM 格式化器跑在 WASM 沙箱外唯一可行的方式；可执行文件由用户在 Permissions 中确认并记录哈希。
- `project.read`（Low risk）：读取当前打开的 Java 源码文本用于格式化。
