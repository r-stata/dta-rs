<div align="center">
<p align="center">
  <img src="https://img.shields.io/badge/Rust-1.85%2B-DEA584?logo=rust" alt="Rust 1.85+">
</p>
  <h1>dta：纯 Rust 实现的 Stata 数据读写库</h1>
  <p><strong>让 .dta 文件在 Rust 里像呼吸一样自然</strong></p>
  <p>格式 113～119 · 缺失值 / 变量标签 / 值标签 / strL 全保留 · 零外部依赖 · 三方工具交叉验证</p>
  <p><em>read_file → DtaData → write_file，一次读进来，原样写出去。</em></p>
  <p><strong>简体中文</strong> · <a href="README.en.md">English</a></p>
</div>

<p align="center">
  <img src="https://img.shields.io/badge/crate-dta-2F6F9E" alt="crate dta">
  <img src="https://img.shields.io/badge/Rust-1.85%2B-DEA584" alt="Rust 1.85+">
  <img src="https://img.shields.io/badge/dta-113%2F114%2F115%2F117%2F118%2F119-0A84FF" alt="支持 113 至 119">
  <img src="https://img.shields.io/badge/no-3rd--party-deps-8B5CF6" alt="无第三方依赖">
  <img src="https://img.shields.io/badge/license-MIT-30D158" alt="MIT 许可">
  <img src="https://img.shields.io/badge/tests-9%20%2B%202%20passed-2E7D5B" alt="测试全部通过">
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/hero-dark.svg">
    <img src="assets/hero.svg" width="100%" alt="dta 库：读取与保存 Stata .dta 文件">
  </picture>
</p>

`dta` 是一个用于读写 Stata `.dta` 文件的 Rust 库。它不调用外部程序，也不依赖任何第三方 crate——文件格式直接按字节解析，读写逻辑全部用 Rust 实现。

- 读取格式 113/114/115（旧式定长头部）与 117/118/119（XML 头部）；保存格式 117/118/119，默认写出 118
- 支持 `byte`、`int`、`long`、`float`、`double`、`strN` 与 `strL` 七种类型
- 完整保留 `.` 到 `.z` 共 27 个 Stata 缺失值，以及变量标签、值标签、数据集标签
- 117 用 Latin-1 编码，118/119 用 UTF-8 编码，中文变量名、标签与长文本都能正常读写
- Rust 写出的文件经 pandas 3.1.1、R haven 2.6.0、StataNow 19.5 MP 三方验证可正常读取

## 名字与定位

**dta = Stata 的数据文件格式后缀。**

- 这个库不重新发明数据结构：`DtaData` 就是一张列式数据表，和 Stata 里的变量一一对应；
- 读进来、改一改、写出去，中间不经过 CSV、不丢标签、不把缺失值变成空字符串；
- 纯字节级实现，适合嵌进需要直接处理 `.dta` 的 Rust 程序、命令行工具或服务里。

## 支持的格式

版本号就是 Stata 数据格式的内部版本号，数字前后并不严格对应软件大版本，所以按号区分最稳妥。

| 格式号 | 对应 Stata 版本 | 文件头 | 读取 | 保存 |
| --- | --- | --- | --- | --- |
| 113 | Stata 8/9 | 定长头部 | ✅ | — |
| 114 | Stata 10/11 | 定长头部 | ✅ | — |
| 115 | Stata 12 | 定长头部 | ✅ | — |
| 117 | Stata 13 | XML 头部 | ✅ | ✅ |
| 118 | Stata 14/15/16 | XML 头部 | ✅ | ✅（默认） |
| 119 | Stata 15/16/17 及以后 | XML 头部 | ✅ | ✅ |

> 117 格式只支持 Latin-1 字符，中文请保存为 118 或 119。旧格式 113/114/115 目前只支持读取。

## 快速开始

crate 尚未发布到 crates.io，先在 `Cargo.toml` 里用本地路径引用：

```toml
[dependencies]
dta = { path = "../dta-rs" }
```

读写一段数据：

```rust
use dta::{DtaData, DtaType, Value};

let data = DtaData::builder()
    .add_column("id", DtaType::Long, vec![Value::Long(1), Value::Long(2)])
    .add_column(
        "name",
        DtaType::Str(6),
        vec![Value::Str("甲".into()), Value::Str("乙".into())],
    )
    .build()
    .unwrap();

let bytes = dta::to_bytes(&data).unwrap();
let back = dta::read_bytes(&bytes).unwrap();
assert_eq!(back.nrows(), 2);
assert_eq!(back.column("name").unwrap()[0], Value::Str("甲".into()));
```

直接读写文件也是同一套接口：

```rust
let d = dta::read_file("input.dta").unwrap();
dta::write_file(&d, "output.dta").unwrap();
```

## 数据模型

`DtaData` 按列存储，`variables[i]` 描述列名、类型与标签，`columns[i]` 存对应取值。

| Stata 类型 | Rust 枚举 | 宽度（字节） | 说明 |
| --- | --- | --- | --- |
| `byte` | `Value::Byte(i8)` | 1 | 可存 `.a`～`.z` 缺失值 |
| `int` | `Value::Int(i16)` | 2 | 同上 |
| `long` | `Value::Long(i32)` | 4 | 同上 |
| `float` | `Value::Float(f32)` | 4 | 同上 |
| `double` | `Value::Double(f64)` | 8 | 同上 |
| `strN` | `Value::Str(String)` | N | 定长字符串，117+ 上限 2045 字节 |
| `strL` | `Value::Str(String)` | 8 | 长字符串，以 GSO 键保存，仅 117+ 支持 |

数值型缺失值用 `MissingCode` 表示：`MissingCode(0)` 是 `.`，`MissingCode(1)` 到 `MissingCode(26)` 依次是 `.a` 到 `.z`。

```rust
use dta::{MissingCode, Value};

let a = Value::Missing(MissingCode(1));
assert_eq!(a.to_string(), ".a");
assert_eq!(MissingCode(26).to_string(), ".z");
```

常用取值方法：`as_f64()`、`as_str()`、`is_missing()`、`type_name()`；数据集层面有 `nrows()`、`ncols()`、`column(name)` 与 `row(i)`。

## 标签与 strL

变量标签、值标签、数据集标签都可以写进去，读回来时原样保留：

```rust
use dta::{DtaData, DtaType, Value, Variable};

let data = DtaData::builder()
    .label("问卷数据")
    .add_column_with(
        Variable::new("id", DtaType::Long)
            .with_label("编号")
            .with_value_label("yesno"),
        vec![Value::Long(1), Value::Long(2)],
    )
    .add_column(
        "note",
        DtaType::StrL,
        vec![Value::Str("很长很长的备注".repeat(200)), Value::Str("短备注".into())],
    )
    .add_value_label("yesno", vec![(0, "否".into()), (1, "是".into())])
    .build()
    .unwrap();

dta::write_file(&data, "survey.dta").unwrap();
```

<p align="center">
  <img src="assets/hero.svg" width="100%" alt="变量标签、值标签与 strL 长文本均完整保留">
</p>

## 读写入口一览

| 想做什么 | 用什么 |
| --- | --- |
| 从路径读取 | `dta::read_file(path)` |
| 从字节切片读取 | `dta::read_bytes(&bytes)` |
| 从任意 `Read + Seek` 读取 | `dta::read_from_reader(reader)` |
| 保存到路径 | `dta::write_file(&data, path)` |
| 生成字节数组 | `dta::to_bytes(&data)` |
| 写入任意 `Write` | `dta::write_to_writer(&data, &mut writer)` |
| 构造数据集 | `DtaData::builder()` / `DtaData::new(variables, columns)` |

出错时统一返回 `dta::Result<T>`，错误类型 `DtaError` 覆盖文件读写、格式版本、类型代码、UTF-8 解码与取值不匹配等情形。

## 运行示例与测试

```bash
cd dta-rs

cargo test                      # 9 项集成测试 + 2 项文档测试
cargo run --example inspect     # 查看 testdata/ 里各文件的结构与取值
cargo run --example roundtrip   # 全类型往返：写出 → 自读 → 逐项比对
cargo run --example test117     # 单独验证 117 格式
```

`testdata/` 里保留了 pandas、Stata 与本库生成的样本文件，`ref/pandas_stata.py` 是实现时对照的格式参考源码。

## 交叉验证

这不是「自己写自己读」的自说自话——读写两侧都和主流工具对过：

- 用本库读取 pandas 生成的 113/114/115/117/118/119 文件、含 strL 的文件，以及 Stata 亲自保存的 118/119 文件，取值、标签、缺失值逐项一致
- 用本库保存 117/118/119 文件，再交给 pandas 3.1.1、R haven 2.6.0 与 StataNow 19.5 MP 读取，数值、中文字符串、strL 长文本、变量标签与值标签都正确
- 117 格式按 Latin-1 编码验证；118/119 用中文文本验证 UTF-8 路径

## 实现要点

<details>
<summary>点开看代码结构（约 2,000 行 Rust）</summary>

- `src/types.rs` — 数据模型：`DtaVersion`、`DtaType`、`Value`、`MissingCode`、`Variable`、`DtaData` 与构造器
- `src/reader.rs` — 解析器：XML 头部标签定位、map 偏移表、旧式定长头部、GSO 表、值标签块与逐行解码
- `src/writer.rs` — 序列化器：XML 头部生成、map 偏移回填、GSO 记录、值标签块与缺失值编码
- `src/error.rs` — 统一错误类型 `DtaError` 与 `Result<T>`
- `src/lib.rs` — crate 入口与 API 文档
- `tests/integration.rs` — 集成测试：格式读取、缺失值全覆盖、strL、标签、往返一致性、非法输入
- `examples/` — 三个可运行示例：结构查看、全类型往返、117 格式验证

</details>

实现中踩过并处理的几个细节：

- strL 的 GSO 键按 `v + o × 2^(8×(8−o_size))` 计算，位移随版本变化（117/118/119 分别是 32/16/24），且 GSO 记录必须按 `(v, o)` 升序排列，否则 Stata 不认
- 定长字符串以首个 NUL 字节结束，不能只去掉尾部填充的 0
- Stata 自己写的时间戳不带 `0x11` 前缀，照抄 pandas 的前缀会让 R haven 报警告
- 旧格式 113/114/115 的标签字段、format 字段宽度按版本区分，不能共用一套常量
- 117 用 Latin-1，118/119 用 UTF-8，同一套 API 在读写两侧分别按版本编解码

## 已知限制

- 旧格式 113/114/115 只能读取，不能保存；需要写旧格式请先用 Stata 转换
- 117 格式不支持中文字符，写入时会直接报错；请用 118 或 119
- `strL` 仅 117 及以上格式支持
- 值标签的数值部分按 `i32` 存储，超出范围的大整数标签无法表示
- 不解析也不写出 Stata 的 characteristics（`_dta[]` 字符特性），写出时该区段为空

## 参考资料

- pandas `io/stata.py`（v2.2.3）：格式常量与读写布局的主要参考，本地副本在 `ref/pandas_stata.py`
- ReadStat `readstat_dta*.c`：格式版本与区段顺序的交叉参考
- 测试数据由 pandas 3.1.1、R haven 2.6.0 与 StataNow 19.5 MP 生成并验证

## 致谢

- 格式规范来自 pandas 与 ReadStat 的开源实现，没有它们这个库会难做很多
- 交叉验证用的 Stata 与 R 环境由本机提供
