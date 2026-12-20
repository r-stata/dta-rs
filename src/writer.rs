use std::collections::BTreeMap;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{DtaError, Result};
use crate::types::{DtaData, DtaType, DtaVersion, MissingCode, Value};

/// 将数据集保存到任意可写流。统一使用小端字节序（LSF）。
pub fn write_to_writer<W: Write>(data: &DtaData, writer: &mut W) -> Result<()> {
    let bytes = serialize(data)?;
    writer.write_all(&bytes)?;
    Ok(())
}

/// 将数据集保存到指定路径的文件。
pub fn write_file<P: AsRef<std::path::Path>>(data: &DtaData, path: P) -> Result<()> {
    let mut file = std::fs::File::create(path)?;
    write_to_writer(data, &mut file)
}

/// 将数据集序列化为 dta 字节序列。
pub fn to_bytes(data: &DtaData) -> Result<Vec<u8>> {
    serialize(data)
}

// ---------------------------------------------------------------------------
// 工具函数
// ---------------------------------------------------------------------------

fn tag(name: &str, content: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len() + name.len() * 2 + 5);
    out.extend_from_slice(format!("<{name}>").as_bytes());
    out.extend_from_slice(&content);
    out.extend_from_slice(format!("</{name}>").as_bytes());
    out
}

/// 按版本编码文本：117 使用 Latin-1，118/119 使用 UTF-8。
fn encode_text(s: &str, version: DtaVersion) -> Result<Vec<u8>> {
    if version == DtaVersion::V117 {
        s.chars()
            .map(|c| {
                if (c as u32) <= 255 {
                    Ok(c as u8)
                } else {
                    Err(DtaError::InvalidFormat(format!(
                        "117 格式只支持 Latin-1 字符，无法保存 `{c}`"
                    )))
                }
            })
            .collect()
    } else {
        Ok(s.as_bytes().to_vec())
    }
}

fn padded(bytes: &[u8], width: usize) -> Vec<u8> {
    let mut out = vec![0u8; width];
    let n = bytes.len().min(width.saturating_sub(1));
    out[..n].copy_from_slice(&bytes[..n]);
    out
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn months() -> [&'static str; 12] {
    [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
}

/// 由 Unix 天数换算公历年月日（Hinnant 算法）。
fn civil_from_days(days: i64) -> (i64, usize, usize) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    if m <= 2 {
        y += 1;
    }
    (y, m as usize, d as usize)
}

fn now_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{d:02} {} {y:04} {:02}:{:02}",
        months()[m - 1],
        rem / 3600,
        (rem % 3600) / 60
    )
}

// ---------------------------------------------------------------------------
// 主序列化流程
// ---------------------------------------------------------------------------

fn serialize(data: &DtaData) -> Result<Vec<u8>> {
    let version = data.version;
    if !version.is_modern() {
        return Err(DtaError::InvalidFormat(
            "写入仅支持 117/118/119 格式".into(),
        ));
    }
    let nvar = data.ncols();
    let nobs = data.nrows();

    let mut out = Vec::new();
    out.extend_from_slice(b"<stata_dta>");

    // ---- 头部 ----
    let mut header = Vec::new();
    header.extend_from_slice(format!("<release>{}</release>", version.code()).as_bytes());
    header.extend_from_slice(b"<byteorder>LSF</byteorder>");

    let mut k = Vec::new();
    if version == DtaVersion::V119 {
        put_u32(&mut k, nvar as u32);
    } else {
        put_u16(&mut k, nvar as u16);
    }
    header.extend_from_slice(&tag("K", k));

    let mut n = Vec::new();
    if version == DtaVersion::V117 {
        put_u32(&mut n, nobs as u32);
    } else {
        put_u64(&mut n, nobs as u64);
    }
    header.extend_from_slice(&tag("N", n));

    let label_bytes = encode_text(&data.label, version)?;
    let mut label = Vec::new();
    if version == DtaVersion::V117 {
        label.push(label_bytes.len().min(255) as u8);
    } else {
        put_u16(&mut label, label_bytes.len().min(65535) as u16);
    }
    label.extend_from_slice(&label_bytes[..label_bytes.len().min(65535)]);
    header.extend_from_slice(&tag("label", label));

    let ts = if data.timestamp.is_empty() {
        now_timestamp()
    } else {
        data.timestamp.clone()
    };
    // Stata 自身写入的长度字节不含前缀；pandas 某些版本会加 0x11，
    // 这里与 Stata 保持一致，读取侧两种都能兼容。
    let ts_bytes = ts.as_bytes();
    let mut ts_content = vec![ts_bytes.len().min(255) as u8];
    ts_content.extend_from_slice(ts_bytes);
    header.extend_from_slice(&tag("timestamp", ts_content));

    out.extend_from_slice(&tag("header", header));

    // ---- map 占位（14 个 u64）----
    let map_pos = out.len();
    out.extend_from_slice(b"<map>");
    out.extend_from_slice(&[0u8; 14 * 8]);
    out.extend_from_slice(b"</map>");

    let mut map = [0u64; 14];
    map[0] = 0;
    map[1] = map_pos as u64;

    // ---- 变量类型 ----
    map[2] = out.len() as u64;
    let mut types_content = Vec::new();
    for var in &data.variables {
        put_u16(&mut types_content, var.var_type.to_modern_code());
    }
    out.extend_from_slice(&tag("variable_types", types_content));

    // ---- 变量名 ----
    map[3] = out.len() as u64;
    let name_width = if version == DtaVersion::V117 { 33 } else { 129 };
    let mut names = Vec::new();
    for var in &data.variables {
        names.extend_from_slice(&padded(&encode_text(&var.name, version)?, name_width));
    }
    out.extend_from_slice(&tag("varnames", names));

    // ---- sortlist ----
    map[4] = out.len() as u64;
    let sort_width = if version == DtaVersion::V119 { 4 } else { 2 };
    out.extend_from_slice(&tag(
        "sortlist",
        vec![0u8; sort_width * (nvar + 1)],
    ));

    // ---- 显示格式 ----
    map[5] = out.len() as u64;
    let fmt_width = if version == DtaVersion::V117 { 49 } else { 57 };
    let mut formats = Vec::new();
    for var in &data.variables {
        formats.extend_from_slice(&padded(&encode_text(&var.format, version)?, fmt_width));
    }
    out.extend_from_slice(&tag("formats", formats));

    // ---- 值标签名 ----
    map[6] = out.len() as u64;
    let lbl_width = if version == DtaVersion::V117 { 33 } else { 129 };
    let mut label_names = Vec::new();
    for var in &data.variables {
        let name = var.value_label.as_deref().unwrap_or("");
        label_names.extend_from_slice(&padded(&encode_text(name, version)?, lbl_width));
    }
    out.extend_from_slice(&tag("value_label_names", label_names));

    // ---- 变量标签 ----
    map[7] = out.len() as u64;
    let vlabel_width = if version == DtaVersion::V117 { 81 } else { 321 };
    let mut var_labels = Vec::new();
    for var in &data.variables {
        var_labels.extend_from_slice(&padded(&encode_text(&var.label, version)?, vlabel_width));
    }
    out.extend_from_slice(&tag("variable_labels", var_labels));

    // ---- characteristics（空）----
    map[8] = out.len() as u64;
    out.extend_from_slice(b"<characteristics></characteristics>");

    // ---- strL 的 GSO 表 ----
    let (gso_table, strl_keys) = build_gso(data, version);
    // ---- 数据区（按观测逐行、行内按变量顺序）----
    map[9] = out.len() as u64;
    out.extend_from_slice(b"<data>");
    let mut cell = Vec::new();
    for row in 0..nobs {
        for (j, var) in data.variables.iter().enumerate() {
            cell.clear();
            encode_value(
                &data.columns[j][row],
                var.var_type,
                &mut cell,
                strl_keys.get(&(j, row)).copied(),
                version,
            )?;
            out.extend_from_slice(&cell);
        }
    }
    out.extend_from_slice(b"</data>");

    // ---- strLs ----
    map[10] = out.len() as u64;
    let mut strls = Vec::new();
    // Stata 要求 GSO 记录按 (v, o) 升序排列。
    let mut gso_sorted: Vec<_> = gso_table
        .iter()
        .map(|(s, vo)| (vo.0, vo.1, s))
        .collect();
    gso_sorted.sort_by_key(|&(v, o, _)| (v, o));
    for (v, o, s) in gso_sorted {
        strls.extend_from_slice(b"GSO");
        put_u32(&mut strls, v);
        if version == DtaVersion::V117 {
            put_u32(&mut strls, o as u32);
        } else {
            put_u64(&mut strls, o);
        }
        let sb = encode_text(s, version)?;
        strls.push(130);
        put_u32(&mut strls, sb.len() as u32 + 1);
        strls.extend_from_slice(&sb);
        strls.push(0);
    }
    out.extend_from_slice(&tag("strls", strls));

    // ---- 值标签 ----
    map[11] = out.len() as u64;
    let mut labels_section = Vec::new();
    for (name, labels) in &data.value_labels {
        let mut text = Vec::new();
        let mut offs = Vec::new();
        for (_, lab) in labels {
            offs.push(text.len() as u32);
            text.extend_from_slice(&encode_text(lab, version)?);
            text.push(0);
        }
        let n_labels = labels.len() as u32;
        let total = 8 + 8 * n_labels + text.len() as u32;

        let mut block = Vec::new();
        put_u32(&mut block, total);
        block.extend_from_slice(&padded(&encode_text(name, version)?, lbl_width));
        block.extend_from_slice(&[0u8; 3]);
        put_u32(&mut block, n_labels);
        put_u32(&mut block, text.len() as u32);
        for off in &offs {
            put_u32(&mut block, *off);
        }
        for (v, _) in labels {
            put_u32(&mut block, *v as u32);
        }
        block.extend_from_slice(&text);
        labels_section.extend_from_slice(&tag("lbl", block));
    }
    out.extend_from_slice(&tag("value_labels", labels_section));

    // ---- 收尾 ----
    map[12] = out.len() as u64;
    out.extend_from_slice(b"</stata_dta>");
    map[13] = out.len() as u64;

    let map_start = map_pos + "<map>".len();
    for (i, v) in map.iter().enumerate() {
        let p = map_start + i * 8;
        out[p..p + 8].copy_from_slice(&v.to_le_bytes());
    }

    Ok(out)
}

/// 构造 strL 的 GSO 表，返回 (表, (列, 行) -> 键)。
type GsoTable = BTreeMap<String, (u32, u64)>;
type GsoKeys = BTreeMap<(usize, usize), u64>;

fn build_gso(data: &DtaData, version: DtaVersion) -> (GsoTable, GsoKeys) {
    // GSO 键为 v + o * 2^(8*(8-o_size))，o_size 依次为 4/6/5。
    let shift = match version {
        DtaVersion::V117 => 32,
        DtaVersion::V118 => 16,
        DtaVersion::V119 => 24,
        _ => unreachable!(),
    };
    let mut table: BTreeMap<String, (u32, u64)> = BTreeMap::new();
    let mut keys = BTreeMap::new();
    for (j, var) in data.variables.iter().enumerate() {
        if var.var_type != DtaType::StrL {
            continue;
        }
        for (i, val) in data.columns[j].iter().enumerate() {
            let s = val.as_str().unwrap_or("");
            let entry = table
                .entry(s.to_string())
                .or_insert_with(|| ((j + 1) as u32, (i + 1) as u64));
            let key = entry.0 as u64 + (entry.1 << shift);
            keys.insert((j, i), key);
        }
    }
    (table, keys)
}

/// 把单个值编码为对应类型的字节。
fn encode_value(
    value: &Value,
    typ: DtaType,
    out: &mut Vec<u8>,
    strl_key: Option<u64>,
    version: DtaVersion,
) -> Result<()> {
    if let Value::Missing(code) = value {
        if !typ.is_numeric() {
            return Err(DtaError::InvalidFormat("字符串变量不能保存缺失值代码".into()));
        }
        encode_missing(*code, typ, out)?;
        return Ok(());
    }

    match typ {
        DtaType::Byte => {
            let v = numeric_as_i64(value)? as i8;
            out.push(v as u8);
        }
        DtaType::Int => {
            let v = numeric_as_i64(value)? as i16;
            out.extend_from_slice(&v.to_le_bytes());
        }
        DtaType::Long => {
            let v = numeric_as_i64(value)? as i32;
            out.extend_from_slice(&v.to_le_bytes());
        }
        DtaType::Float => {
            let v = numeric_as_f64(value)? as f32;
            out.extend_from_slice(&v.to_bits().to_le_bytes());
        }
        DtaType::Double => {
            let v = numeric_as_f64(value)?;
            out.extend_from_slice(&v.to_bits().to_le_bytes());
        }
        DtaType::Str(n) => {
            let s = value
                .as_str()
                .ok_or_else(|| DtaError::InvalidFormat("字符串列出现了非字符串值".into()))?;
            let b = encode_text(s, version)?;
            if b.len() > n as usize {
                return Err(DtaError::InvalidFormat(format!(
                    "字符串 `{}` 长 {} 字节，超过 str{} 的宽度",
                    s,
                    b.len(),
                    n
                )));
            }
            out.extend_from_slice(&padded(&b, n as usize));
        }
        DtaType::StrL => {
            let key = strl_key
                .ok_or_else(|| DtaError::InvalidFormat("strL 缺少 GSO 键".into()))?;
            out.extend_from_slice(&key.to_le_bytes());
        }
    }
    Ok(())
}

fn encode_missing(code: MissingCode, typ: DtaType, out: &mut Vec<u8>) -> Result<()> {
    if !code.is_valid() {
        return Err(DtaError::InvalidFormat("缺失值代码超出 .a-.z 范围".into()));
    }
    let c = code.0 as u64;
    match typ {
        DtaType::Byte => out.push(101 + code.0),
        DtaType::Int => out.extend_from_slice(&((32741 + code.0 as i16) as u16).to_le_bytes()),
        DtaType::Long => out.extend_from_slice(&((2_147_483_621i64 + c as i64) as i32).to_le_bytes()),
        DtaType::Float => {
            let bits: u32 = 0x7F00_0000 + (c as u32) * 0x0000_0800;
            out.extend_from_slice(&bits.to_le_bytes());
        }
        DtaType::Double => {
            let bits: u64 = 0x7FE0_0000_0000_0000 + c * 0x0000_0100_0000_0000;
            out.extend_from_slice(&bits.to_le_bytes());
        }
        _ => return Err(DtaError::InvalidFormat("非数值类型不能保存缺失值".into())),
    }
    Ok(())
}

fn numeric_as_i64(value: &Value) -> Result<i64> {
    match value {
        Value::Byte(v) => Ok(*v as i64),
        Value::Int(v) => Ok(*v as i64),
        Value::Long(v) => Ok(*v as i64),
        Value::Float(v) => Ok(*v as i64),
        Value::Double(v) => Ok(*v as i64),
        _ => Err(DtaError::InvalidFormat("期望数值，实际为字符串或缺失值".into())),
    }
}

fn numeric_as_f64(value: &Value) -> Result<f64> {
    match value {
        Value::Byte(v) => Ok(*v as f64),
        Value::Int(v) => Ok(*v as f64),
        Value::Long(v) => Ok(*v as f64),
        Value::Float(v) => Ok(*v as f64),
        Value::Double(v) => Ok(*v),
        _ => Err(DtaError::InvalidFormat("期望数值，实际为字符串或缺失值".into())),
    }
}
