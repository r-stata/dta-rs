//! 一个用于读写 Stata `.dta` 文件的 Rust 库。
//!
//! # 支持范围
//!
//! - 读取：格式 113/114/115（旧式定长头部）与 117/118/119（XML 头部）。
//! - 保存：格式 117/118/119，默认写出 118。
//! - 类型：`byte`、`int`、`long`、`float`、`double`、`strN` 与 `strL`。
//! - 保留 Stata 的 `.`、`.a` … `.z` 缺失值、变量标签、值标签。
//!
//! # 快速开始
//!
//! ```
//! use dta::{DtaData, DtaType, Value};
//!
//! let data = DtaData::builder()
//!     .add_column("id", DtaType::Long, vec![Value::Long(1), Value::Long(2)])
//!     .add_column(
//!         "name",
//!         DtaType::Str(6),
//!         vec![Value::Str("甲".into()), Value::Str("乙".into())],
//!     )
//!     .build()
//!     .unwrap();
//!
//! let bytes = dta::to_bytes(&data).unwrap();
//! let back = dta::read_bytes(&bytes).unwrap();
//! assert_eq!(back.nrows(), 2);
//! assert_eq!(back.column("name").unwrap()[0], Value::Str("甲".into()));
//! ```
//!
//! 从文件读写：
//!
//! ```no_run
//! # let data = dta::DtaData::builder().build().unwrap();
//! let d = dta::read_file("input.dta").unwrap();
//! dta::write_file(&data, "output.dta").unwrap();
//! ```

pub mod error;
pub mod reader;
pub mod types;
pub mod writer;

pub use error::{DtaError, Result};
pub use reader::{read_bytes, read_file, read_from_reader};
pub use types::{
    DtaData, DtaDataBuilder, DtaType, DtaVersion, MissingCode, Value, Variable,
};
pub use writer::{to_bytes, write_file, write_to_writer};
