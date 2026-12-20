use std::fmt;

/// 库内统一错误类型。
#[derive(Debug)]
pub enum DtaError {
    /// 底层读写错误。
    Io(std::io::Error),
    /// 遇到不支持的 dta 格式版本。
    UnsupportedVersion(u16),
    /// 文件结构不符合规范。
    InvalidFormat(String),
    /// 无法识别的变量类型代码。
    InvalidTypeCode(u16),
    /// 字符串不是合法的 UTF-8。
    Utf8(std::string::FromUtf8Error),
    /// 字符串切片不是合法的 UTF-8。
    Utf8Ref(std::str::Utf8Error),
    /// 数据内容与变量声明不一致。
    ValueMismatch {
        column: String,
        expected: &'static str,
    },
}

impl fmt::Display for DtaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DtaError::Io(e) => write!(f, "读写文件失败: {e}"),
            DtaError::UnsupportedVersion(v) => {
                write!(f, "不支持的 dta 格式版本: {v}")
            }
            DtaError::InvalidFormat(s) => write!(f, "dta 文件格式错误: {s}"),
            DtaError::InvalidTypeCode(c) => write!(f, "无法识别的变量类型代码: {c}"),
            DtaError::Utf8(e) => write!(f, "字符串不是合法的 UTF-8: {e}"),
            DtaError::Utf8Ref(e) => write!(f, "字符串不是合法的 UTF-8: {e}"),
            DtaError::ValueMismatch { column, expected } => {
                write!(f, "列 `{column}` 的值不是 {expected}")
            }
        }
    }
}

impl std::error::Error for DtaError {}

impl From<std::io::Error> for DtaError {
    fn from(e: std::io::Error) -> Self {
        DtaError::Io(e)
    }
}

impl From<std::string::FromUtf8Error> for DtaError {
    fn from(e: std::string::FromUtf8Error) -> Self {
        DtaError::Utf8(e)
    }
}

impl From<std::str::Utf8Error> for DtaError {
    fn from(e: std::str::Utf8Error) -> Self {
        DtaError::Utf8Ref(e)
    }
}

/// 库内统一结果类型。
pub type Result<T> = std::result::Result<T, DtaError>;
