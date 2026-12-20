use std::collections::BTreeMap;
use std::fmt;

use crate::error::{DtaError, Result};

/// dta 文件的格式版本。数字即 Stata 数据格式的内部版本号。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DtaVersion {
    /// Stata 8/9
    V113,
    /// Stata 10/11
    V114,
    /// Stata 12
    V115,
    /// Stata 13
    V117,
    /// Stata 14/15/16
    V118,
    /// Stata 15/16/17 及以后（支持 32767 个以上变量）
    V119,
}

impl DtaVersion {
    pub fn from_code(code: u16) -> Result<Self> {
        match code {
            113 => Ok(DtaVersion::V113),
            114 => Ok(DtaVersion::V114),
            115 => Ok(DtaVersion::V115),
            117 => Ok(DtaVersion::V117),
            118 => Ok(DtaVersion::V118),
            119 => Ok(DtaVersion::V119),
            _ => Err(DtaError::UnsupportedVersion(code)),
        }
    }

    pub fn code(self) -> u16 {
        match self {
            DtaVersion::V113 => 113,
            DtaVersion::V114 => 114,
            DtaVersion::V115 => 115,
            DtaVersion::V117 => 117,
            DtaVersion::V118 => 118,
            DtaVersion::V119 => 119,
        }
    }

    /// 117 及以上为 XML 头部格式，以下为旧式定长头部格式。
    pub fn is_modern(self) -> bool {
        self.code() >= 117
    }
}

/// Stata 变量类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DtaType {
    Byte,
    Int,
    Long,
    Float,
    Double,
    /// 定长字符串，长度为字节数。117+ 上限 2045，旧格式上限 244。
    Str(u16),
    /// 长字符串，值以 8 字节 GSO 键保存。仅 117+ 支持。
    StrL,
}

impl DtaType {
    /// 该类型在一条观测中占用的字节数。
    pub fn width(self) -> usize {
        match self {
            DtaType::Byte => 1,
            DtaType::Int => 2,
            DtaType::Long => 4,
            DtaType::Float => 4,
            DtaType::Double => 8,
            DtaType::Str(n) => n as usize,
            DtaType::StrL => 8,
        }
    }

    /// 117/118/119 格式的类型代码（u16）。
    pub fn from_modern_code(code: u16) -> Result<Self> {
        match code {
            1..=2045 => Ok(DtaType::Str(code)),
            32768 => Ok(DtaType::StrL),
            65526 => Ok(DtaType::Double),
            65527 => Ok(DtaType::Float),
            65528 => Ok(DtaType::Long),
            65529 => Ok(DtaType::Int),
            65530 => Ok(DtaType::Byte),
            _ => Err(DtaError::InvalidTypeCode(code)),
        }
    }

    /// 117/118/119 格式的类型代码（u16）。
    pub fn to_modern_code(self) -> u16 {
        match self {
            DtaType::Byte => 65530,
            DtaType::Int => 65529,
            DtaType::Long => 65528,
            DtaType::Float => 65527,
            DtaType::Double => 65526,
            DtaType::Str(n) => n,
            DtaType::StrL => 32768,
        }
    }

    /// 旧格式（113/114/115）的类型代码（u8）。
    pub fn from_legacy_code(code: u8) -> Result<Self> {
        match code {
            1..=244 => Ok(DtaType::Str(code as u16)),
            251 => Ok(DtaType::Byte),
            252 => Ok(DtaType::Int),
            253 => Ok(DtaType::Long),
            254 => Ok(DtaType::Float),
            255 => Ok(DtaType::Double),
            _ => Err(DtaError::InvalidTypeCode(code as u16)),
        }
    }

    /// 旧格式（113/114/115）的类型代码（u8）。
    pub fn to_legacy_code(self) -> Result<u8> {
        match self {
            DtaType::Byte => Ok(251),
            DtaType::Int => Ok(252),
            DtaType::Long => Ok(253),
            DtaType::Float => Ok(254),
            DtaType::Double => Ok(255),
            DtaType::Str(n) if (1..=244).contains(&n) => Ok(n as u8),
            DtaType::Str(_) | DtaType::StrL => Err(DtaError::InvalidFormat(
                "旧格式不支持 strL 或超过 244 字节的定长字符串".into(),
            )),
        }
    }

    pub fn is_numeric(self) -> bool {
        matches!(
            self,
            DtaType::Byte | DtaType::Int | DtaType::Long | DtaType::Float | DtaType::Double
        )
    }
}

/// Stata 缺失值代码：`0` 表示 `.`，`1..=26` 依次表示 `.a` 至 `.z`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct MissingCode(pub u8);

impl MissingCode {
    pub fn is_valid(self) -> bool {
        self.0 <= 26
    }
}

impl fmt::Display for MissingCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == 0 {
            write!(f, ".")
        } else {
            write!(f, ".{}", (b'a' + self.0 - 1) as char)
        }
    }
}

/// 单个单元格的值。
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Byte(i8),
    Int(i16),
    Long(i32),
    Float(f32),
    Double(f64),
    Str(String),
    /// Stata 的数值型缺失值（`.`、`.a` … `.z`）。
    Missing(MissingCode),
}

impl Value {
    pub fn is_missing(&self) -> bool {
        matches!(self, Value::Missing(_))
    }

    /// 转换成 f64；缺失值与字符串返回 None。
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Byte(v) => Some(*v as f64),
            Value::Int(v) => Some(*v as f64),
            Value::Long(v) => Some(*v as f64),
            Value::Float(v) => Some(*v as f64),
            Value::Double(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Byte(_) => "byte",
            Value::Int(_) => "int",
            Value::Long(_) => "long",
            Value::Float(_) => "float",
            Value::Double(_) => "double",
            Value::Str(_) => "str",
            Value::Missing(_) => "missing",
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Byte(v) => write!(f, "{v}"),
            Value::Int(v) => write!(f, "{v}"),
            Value::Long(v) => write!(f, "{v}"),
            Value::Float(v) => write!(f, "{v}"),
            Value::Double(v) => write!(f, "{v}"),
            Value::Str(s) => write!(f, "{s}"),
            Value::Missing(c) => write!(f, "{c}"),
        }
    }
}

/// 变量元信息。
#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub name: String,
    pub var_type: DtaType,
    pub label: String,
    pub format: String,
    /// 关联的值标签集合名称，对应 `<lbllist>`。
    pub value_label: Option<String>,
}

impl Variable {
    pub fn new(name: impl Into<String>, var_type: DtaType) -> Self {
        let format = match var_type {
            DtaType::Byte | DtaType::Int => "%8.0g".to_string(),
            DtaType::Long => "%12.0g".to_string(),
            DtaType::Float => "%9.0g".to_string(),
            DtaType::Double => "%10.0g".to_string(),
            DtaType::Str(n) => format!("%{n}s"),
            DtaType::StrL => "%9s".to_string(),
        };
        Variable {
            name: name.into(),
            var_type,
            label: String::new(),
            format,
            value_label: None,
        }
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn with_format(mut self, format: impl Into<String>) -> Self {
        self.format = format.into();
        self
    }

    pub fn with_value_label(mut self, name: impl Into<String>) -> Self {
        self.value_label = Some(name.into());
        self
    }
}

/// 一份完整的 dta 数据集。列式存储：`columns[i]` 对应 `variables[i]`。
#[derive(Debug, Clone, PartialEq)]
pub struct DtaData {
    pub version: DtaVersion,
    pub label: String,
    pub timestamp: String,
    pub variables: Vec<Variable>,
    pub columns: Vec<Vec<Value>>,
    /// 值标签集合：集合名 -> [(数值, 标签)]。
    pub value_labels: BTreeMap<String, Vec<(i32, String)>>,
}

impl DtaData {
    pub fn new(variables: Vec<Variable>, columns: Vec<Vec<Value>>) -> Result<Self> {
        let data = DtaData {
            version: DtaVersion::V118,
            label: String::new(),
            timestamp: String::new(),
            variables,
            columns,
            value_labels: BTreeMap::new(),
        };
        data.validate()?;
        Ok(data)
    }

    pub fn builder() -> DtaDataBuilder {
        DtaDataBuilder::default()
    }

    pub fn nrows(&self) -> usize {
        self.columns.first().map_or(0, Vec::len)
    }

    pub fn ncols(&self) -> usize {
        self.variables.len()
    }

    pub fn column(&self, name: &str) -> Option<&[Value]> {
        self.variables
            .iter()
            .position(|v| v.name == name)
            .map(|i| self.columns[i].as_slice())
    }

    pub fn row(&self, i: usize) -> Vec<Value> {
        self.columns.iter().map(|c| c[i].clone()).collect()
    }

    fn validate(&self) -> Result<()> {
        if self.variables.len() != self.columns.len() {
            return Err(DtaError::InvalidFormat(format!(
                "变量数 {} 与列数 {} 不一致",
                self.variables.len(),
                self.columns.len()
            )));
        }
        let n = self.nrows();
        for (i, col) in self.columns.iter().enumerate() {
            if col.len() != n {
                return Err(DtaError::InvalidFormat(format!(
                    "列 `{}` 有 {} 条观测，应为 {n} 条",
                    self.variables[i].name,
                    col.len()
                )));
            }
        }
        Ok(())
    }
}

/// 用于逐步构造 [`DtaData`]。
#[derive(Debug, Default)]
pub struct DtaDataBuilder {
    version: Option<DtaVersion>,
    label: String,
    timestamp: String,
    variables: Vec<Variable>,
    columns: Vec<Vec<Value>>,
    value_labels: BTreeMap<String, Vec<(i32, String)>>,
}

impl DtaDataBuilder {
    pub fn version(mut self, v: DtaVersion) -> Self {
        self.version = v.into();
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn timestamp(mut self, ts: impl Into<String>) -> Self {
        self.timestamp = ts.into();
        self
    }

    pub fn add_column(
        self,
        name: impl Into<String>,
        var_type: DtaType,
        values: Vec<Value>,
    ) -> Self {
        self.add_column_with(Variable::new(name, var_type), values)
    }

    pub fn add_column_with(mut self, var: Variable, values: Vec<Value>) -> Self {
        self.variables.push(var);
        self.columns.push(values);
        self
    }

    pub fn add_value_label(
        mut self,
        name: impl Into<String>,
        labels: Vec<(i32, String)>,
    ) -> Self {
        self.value_labels.insert(name.into(), labels);
        self
    }

    pub fn build(self) -> Result<DtaData> {
        let data = DtaData {
            version: self.version.unwrap_or(DtaVersion::V118),
            label: self.label,
            timestamp: self.timestamp,
            variables: self.variables,
            columns: self.columns,
            value_labels: self.value_labels,
        };
        data.validate()?;
        Ok(data)
    }
}
