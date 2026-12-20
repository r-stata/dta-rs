use std::collections::BTreeMap;
use std::io::{Read, Seek};
use std::ops::Range;

use crate::error::{DtaError, Result};
use crate::types::{DtaData, DtaType, DtaVersion, MissingCode, Value, Variable};

/// 从任意可读、可定位的流中读取 dta 数据。
pub fn read_from_reader<R: Read + Seek>(mut reader: R) -> Result<DtaData> {
    let mut buf = Vec::new();
    reader.read_to_end(&mut buf)?;
    parse(&buf)
}

/// 从文件路径读取 dta 数据。
pub fn read_file<P: AsRef<std::path::Path>>(path: P) -> Result<DtaData> {
    let file = std::fs::File::open(path)?;
    read_from_reader(file)
}

/// 从内存字节读取 dta 数据。
pub fn read_bytes(bytes: &[u8]) -> Result<DtaData> {
    parse(bytes)
}

// ---------------------------------------------------------------------------
// 底层字节工具
// ---------------------------------------------------------------------------

fn find_sub(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn u16_at(data: &[u8], pos: usize, le: bool) -> Result<u16> {
    let b = data
        .get(pos..pos + 2)
        .ok_or_else(|| DtaError::InvalidFormat("读取 u16 时越界".into()))?;
    Ok(if le {
        u16::from_le_bytes([b[0], b[1]])
    } else {
        u16::from_be_bytes([b[0], b[1]])
    })
}

fn u32_at(data: &[u8], pos: usize, le: bool) -> Result<u32> {
    let b = data
        .get(pos..pos + 4)
        .ok_or_else(|| DtaError::InvalidFormat("读取 u32 时越界".into()))?;
    Ok(if le {
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    } else {
        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
    })
}

fn u64_at(data: &[u8], pos: usize, le: bool) -> Result<u64> {
    let b = data
        .get(pos..pos + 8)
        .ok_or_else(|| DtaError::InvalidFormat("读取 u64 时越界".into()))?;
    let arr: [u8; 8] = b.try_into().unwrap();
    Ok(if le {
        u64::from_le_bytes(arr)
    } else {
        u64::from_be_bytes(arr)
    })
}

fn tag_range(data: &[u8], tag: &str, from: usize, to: usize) -> Result<Range<usize>> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let rel = find_sub(&data[from..to], open.as_bytes())
        .ok_or_else(|| DtaError::InvalidFormat(format!("缺少 <{tag}> 标签")))?;
    let start = from + rel + open.len();
    let rel_end = find_sub(&data[start..to], close.as_bytes())
        .ok_or_else(|| DtaError::InvalidFormat(format!("缺少 </{tag}> 标签")))?;
    Ok(start..start + rel_end)
}

fn decode_text(bytes: &[u8], modern: bool) -> Result<String> {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let s = &bytes[..end];
    if modern {
        std::str::from_utf8(s)
            .map(|x| x.to_string())
            .map_err(|e| {
                DtaError::InvalidFormat(format!(
                    "UTF-8 解码失败: {e}，原始字节 {:?}",
                    &s[..s.len().min(24)]
                ))
            })
    } else {
        // 旧格式按 Latin-1 解码，每个字节直接映射为一个 Unicode 码点。
        Ok(s.iter().map(|&b| b as char).collect())
    }
}

// ---------------------------------------------------------------------------
// 主解析入口
// ---------------------------------------------------------------------------

fn parse(data: &[u8]) -> Result<DtaData> {
    if data.first() == Some(&b'<') {
        parse_modern(data)
    } else {
        parse_legacy(data)
    }
}

// ---------------------------------------------------------------------------
// 117 / 118 / 119：XML 头部格式
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct Header117 {
    version: DtaVersion,
    le: bool,
    nvar: usize,
    nobs: usize,
    label: String,
    timestamp: String,
    map: Vec<u64>,
}

fn parse_header117(data: &[u8]) -> Result<Header117> {
    let head_end = tag_range(data, "header", 0, data.len())?.end
        + "</header>".len()
        - "</header>".len();
    let header = tag_range(data, "header", 0, data.len())?;
    // header 内容截止于 </header>，tag_range 已经定位到内容末尾。
    let _ = head_end;
    let h = &data[header.clone()];

    let rel = tag_range(h, "release", 0, h.len())?;
    let version = DtaVersion::from_code(
        std::str::from_utf8(&h[rel])
            .map_err(|_| DtaError::InvalidFormat("release 不是 ASCII 文本".into()))?
            .parse::<u16>()
            .map_err(|_| DtaError::InvalidFormat("release 不是合法版本号".into()))?,
    )?;

    let bo = tag_range(h, "byteorder", 0, h.len())?;
    let le = match &h[bo] {
        b"LSF" => true,
        b"MSF" => false,
        _ => return Err(DtaError::InvalidFormat("byteorder 既不是 LSF 也不是 MSF".into())),
    };

    let k = tag_range(h, "K", 0, h.len())?;
    let nvar = if version == DtaVersion::V119 {
        u32_at(h, k.start, le)? as usize
    } else {
        u16_at(h, k.start, le)? as usize
    };

    let n = tag_range(h, "N", 0, h.len())?;
    let nobs = if version == DtaVersion::V117 {
        u32_at(h, n.start, le)? as usize
    } else {
        u64_at(h, n.start, le)? as usize
    };

    // 117 使用 Latin-1，118/119 使用 UTF-8。
    let utf8 = version != DtaVersion::V117;
    let l = tag_range(h, "label", 0, h.len())?;
    let label = if version == DtaVersion::V117 {
        let len = h[l.start] as usize;
        decode_text(&h[l.start + 1..l.start + 1 + len], utf8)?
    } else {
        let len = u16_at(h, l.start, le)? as usize;
        decode_text(&h[l.start + 2..l.start + 2 + len], utf8)?
    };

    let t = tag_range(h, "timestamp", 0, h.len())?;
    let ts_len = h[t.start] as usize;
    let mut ts_bytes = h[t.start + 1..t.start + 1 + ts_len].to_vec();
    // Stata 在时间戳前写入 0x11 作为长度标记。
    if ts_bytes.first() == Some(&0x11) {
        ts_bytes.remove(0);
    }
    let timestamp = decode_text(&ts_bytes, utf8)?;

    let map_range = tag_range(data, "map", header.end, data.len())?;
    let map_bytes = &data[map_range.clone()];
    let count = map_bytes.len() / 8;
    if count < 12 {
        return Err(DtaError::InvalidFormat("<map> 区段过短".into()));
    }
    let map = (0..count)
        .map(|i| u64_at(map_bytes, i * 8, le))
        .collect::<Result<Vec<_>>>()?;

    Ok(Header117 {
        version,
        le,
        nvar,
        nobs,
        label,
        timestamp,
        map,
    })
}

fn section117<'a>(
    data: &'a [u8],
    h: &Header117,
    idx: usize,
    tag: &str,
) -> Result<&'a [u8]> {
    let pos = *h
        .map
        .get(idx)
        .ok_or_else(|| DtaError::InvalidFormat("map 缺少区段偏移".into()))?
        as usize;
    let open = format!("<{tag}>");
    let actual = data
        .get(pos..pos + open.len())
        .ok_or_else(|| DtaError::InvalidFormat(format!("map 指向的 <{tag}> 越界")))?;
    if actual != open.as_bytes() {
        return Err(DtaError::InvalidFormat(format!(
            "map 第 {idx} 项未指向 <{tag}>"
        )));
    }
    let r = tag_range(data, tag, pos, data.len())?;
    Ok(&data[r])
}

/// 117 的 variable_labels 区段在部分文件中未按 map 给出的偏移存放，
/// 与 pandas 一样回退到从 value_label_names 推算其位置。
fn variable_labels_section117<'a>(data: &'a [u8], h: &Header117) -> Result<&'a [u8]> {
    if h.version == DtaVersion::V117 {
        let vln = section117(data, h, 6, "value_label_names")?;
        // value_label_names 之后紧跟 </value_label_names>(20) 与 <variable_labels>(17)。
        let start = vln.as_ptr() as usize - data.as_ptr() as usize + vln.len() + 20 + 17;
        let r = tag_range(data, "variable_labels", start - 17, data.len())?;
        return Ok(&data[r]);
    }
    section117(data, h, 7, "variable_labels")
}

fn parse_modern(data: &[u8]) -> Result<DtaData> {
    let h = parse_header117(data)?;
    // 117 用 Latin-1，118/119 用 UTF-8。
    let modern = h.version != DtaVersion::V117;

    let type_bytes = section117(data, &h, 2, "variable_types")?;
    if type_bytes.len() < h.nvar * 2 {
        return Err(DtaError::InvalidFormat("<variable_types> 区段过短".into()));
    }
    let mut types = Vec::with_capacity(h.nvar);
    for i in 0..h.nvar {
        types.push(DtaType::from_modern_code(u16_at(type_bytes, i * 2, h.le)?)?);
    }

    let name_bytes = section117(data, &h, 3, "varnames")?;
    let name_width = if h.version == DtaVersion::V117 { 33 } else { 129 };

    let fmt_bytes = section117(data, &h, 5, "formats")?;
    let fmt_width = if h.version == DtaVersion::V117 { 49 } else { 57 };

    let lbl_bytes = section117(data, &h, 6, "value_label_names")?;
    let lbl_width = if h.version == DtaVersion::V117 { 33 } else { 129 };

    let vlabel_bytes = variable_labels_section117(data, &h)?;
    let vlabel_width = if h.version == DtaVersion::V117 { 81 } else { 321 };

    let mut variables = Vec::with_capacity(h.nvar);
    for (i, typ) in types.iter().enumerate() {
        let name = decode_text(
            name_bytes
                .get(i * name_width..i * name_width + name_width)
                .ok_or_else(|| DtaError::InvalidFormat("<varnames> 区段过短".into()))?,
            modern,
        )?;
        let format = decode_text(
            fmt_bytes
                .get(i * fmt_width..i * fmt_width + fmt_width)
                .ok_or_else(|| DtaError::InvalidFormat("<formats> 区段过短".into()))?,
            modern,
        )?;
        let value_label = decode_text(
            lbl_bytes
                .get(i * lbl_width..i * lbl_width + lbl_width)
                .ok_or_else(|| DtaError::InvalidFormat("<value_label_names> 区段过短".into()))?,
            modern,
        )?;
        let label = decode_text(
            vlabel_bytes
                .get(i * vlabel_width..i * vlabel_width + vlabel_width)
                .ok_or_else(|| DtaError::InvalidFormat("<variable_labels> 区段过短".into()))?,
            modern,
        )?;
        variables.push(Variable {
            name,
            var_type: *typ,
            label,
            format,
            value_label: if value_label.is_empty() {
                None
            } else {
                Some(value_label)
            },
        });
    }

    // 解析 strL 的 GSO 表。
    let gso = parse_gso(data, &h)?;

    let raw = section117(data, &h, 9, "data")?;
    let row_width: usize = types.iter().map(|t| t.width()).sum();
    if raw.len() < h.nobs * row_width {
        return Err(DtaError::InvalidFormat(format!(
            "<data> 区段只有 {} 字节，需要 {} 字节",
            raw.len(),
            h.nobs * row_width
        )));
    }

    let mut columns: Vec<Vec<Value>> = variables.iter().map(|_| Vec::with_capacity(h.nobs)).collect();
    let mut pos = 0;
    for _ in 0..h.nobs {
        for (j, typ) in types.iter().enumerate() {
            let val = decode_value(raw, &mut pos, *typ, h.le, modern, &gso)?;
            columns[j].push(val);
        }
    }

    let value_labels = parse_value_labels117(data, &h)?;

    Ok(DtaData {
        version: h.version,
        label: h.label,
        timestamp: h.timestamp,
        variables,
        columns,
        value_labels,
    })
}

fn parse_gso(data: &[u8], h: &Header117) -> Result<BTreeMap<u64, String>> {
    let utf8 = h.version != DtaVersion::V117;
    let mut table = BTreeMap::new();
    table.insert(0, String::new());
    let idx = match h.map.get(10) {
        Some(v) => *v as usize,
        None => return Ok(table),
    };
    let open = b"<strls>";
    if data.get(idx..idx + open.len()) != Some(open.as_slice()) {
        return Ok(table); // 没有 strLs 区段
    }
    let start = idx + open.len();
    let end = find_sub(&data[start..], b"</strls>")
        .map(|p| start + p)
        .unwrap_or(data.len());
    let mut p = start;
    while p + 3 <= end && &data[p..p + 3] == b"GSO" {
        p += 3;
        let v = u32_at(data, p, h.le)? as u64;
        p += 4;
        // GSO 键为 v + o * 2^(8*(8-o_size))，o_size 依次为 4/6/5。
        let shift = match h.version {
            DtaVersion::V117 => 32,
            DtaVersion::V118 => 16,
            DtaVersion::V119 => 24,
            _ => unreachable!(),
        };
        if h.version == DtaVersion::V117 {
            let o = u32_at(data, p, h.le)? as u64;
            p += 4;
            table.insert(v + (o << shift), String::new());
            let key = v + (o << shift);
            let typ = *data.get(p).ok_or_else(|| DtaError::InvalidFormat("GSO 缺少类型字节".into()))?;
            p += 1;
            let len = u32_at(data, p, h.le)? as usize;
            p += 4;
            let bytes = data
                .get(p..p + len)
                .ok_or_else(|| DtaError::InvalidFormat("GSO 内容越界".into()))?;
            let mut text = if typ == 130 {
                decode_text(bytes, utf8)?
            } else {
                // typ 129 可能为二进制，按 Latin-1 保留字节。
                bytes.iter().map(|&b| b as char).collect()
            };
            if text.ends_with('\0') {
                text.pop();
            }
            table.insert(key, text);
            p += len;
        } else {
            let o = u64_at(data, p, h.le)?;
            p += 8;
            let key = v + (o << shift);
            let typ = *data.get(p).ok_or_else(|| DtaError::InvalidFormat("GSO 缺少类型字节".into()))?;
            p += 1;
            let len = u32_at(data, p, h.le)? as usize;
            p += 4;
            let bytes = data
                .get(p..p + len)
                .ok_or_else(|| DtaError::InvalidFormat("GSO 内容越界".into()))?;
            let mut text = if typ == 130 {
                decode_text(bytes, utf8)?
            } else {
                bytes.iter().map(|&b| b as char).collect()
            };
            if text.ends_with('\0') {
                text.pop();
            }
            table.insert(key, text);
            p += len;
        }
    }
    Ok(table)
}

fn parse_value_labels117(data: &[u8], h: &Header117) -> Result<BTreeMap<String, Vec<(i32, String)>>> {
    let utf8 = h.version != DtaVersion::V117;
    let mut out = BTreeMap::new();
    let idx = match h.map.get(11) {
        Some(v) => *v as usize,
        None => return Ok(out),
    };
    if data.get(idx..idx + 14) != Some(b"<value_labels>") {
        return Ok(out);
    }
    let start = idx + 14;
    let end = find_sub(&data[start..], b"</value_labels>")
        .map(|p| start + p)
        .unwrap_or(data.len());
    let mut p = start;
    let name_width = if h.version == DtaVersion::V117 { 33 } else { 129 };
    while p + 5 <= end && &data[p..p + 5] == b"<lbl>" {
        p += 5;
        let _len = u32_at(data, p, h.le)?;
        p += 4;
        let name = decode_text(&data[p..p + name_width], utf8)?;
        p += name_width;
        p += 3; // 3 字节填充
        let n = u32_at(data, p, h.le)? as usize;
        p += 4;
        let text_len = u32_at(data, p, h.le)? as usize;
        p += 4;
        let mut offs = Vec::with_capacity(n);
        for _ in 0..n {
            offs.push(u32_at(data, p, h.le)? as usize);
            p += 4;
        }
        let mut vals = Vec::with_capacity(n);
        for _ in 0..n {
            vals.push(u32_at(data, p, h.le)? as i32);
            p += 4;
        }
        let text_end = p + text_len;
        let labels: Vec<(i32, String)> = vals
            .into_iter()
            .zip(offs)
            .map(|(v, off)| {
                let s = if off < text_len {
                    decode_text(&data[p + off..text_end], utf8).unwrap_or_default()
                } else {
                    String::new()
                };
                (v, s)
            })
            .collect();
        out.insert(name, labels);
        p = text_end;
        // 跳过 </lbl>
        if p + 6 <= end && &data[p..p + 6] == b"</lbl>" {
            p += 6;
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// 数值与字符串解码
// ---------------------------------------------------------------------------

fn decode_value(
    data: &[u8],
    pos: &mut usize,
    typ: DtaType,
    le: bool,
    modern: bool,
    gso: &BTreeMap<u64, String>,
) -> Result<Value> {
    let mut take = |n: usize| -> Result<&[u8]> {
        let s = data
            .get(*pos..*pos + n)
            .ok_or_else(|| DtaError::InvalidFormat("数据区段越界".into()))?;
        *pos += n;
        Ok(s)
    };

    match typ {
        DtaType::Byte => {
            let v = take(1)?[0] as i8;
            if v >= 101 {
                Ok(Value::Missing(MissingCode((v - 101) as u8)))
            } else {
                Ok(Value::Byte(v))
            }
        }
        DtaType::Int => {
            let v = u16_at(data, *pos, le)? as i16;
            *pos += 2;
            if v >= 32741 {
                Ok(Value::Missing(MissingCode((v - 32741) as u8)))
            } else {
                Ok(Value::Int(v))
            }
        }
        DtaType::Long => {
            let v = u32_at(data, *pos, le)? as i32;
            *pos += 4;
            if v >= 2147483621 {
                Ok(Value::Missing(MissingCode((v - 2147483621) as u8)))
            } else {
                Ok(Value::Long(v))
            }
        }
        DtaType::Float => {
            let bits = u32_at(data, *pos, le)?;
            *pos += 4;
            const BASE: u32 = 0x7F00_0000;
            const STEP: u32 = 0x0000_0800;
            if (BASE..=0x7F00_D000).contains(&bits) && (bits - BASE) % STEP == 0 {
                Ok(Value::Missing(MissingCode(((bits - BASE) / STEP) as u8)))
            } else {
                Ok(Value::Float(f32::from_bits(bits)))
            }
        }
        DtaType::Double => {
            let bits = u64_at(data, *pos, le)?;
            *pos += 8;
            const BASE: u64 = 0x7FE0_0000_0000_0000;
            const STEP: u64 = 0x0000_0100_0000_0000;
            const MAX: u64 = BASE + 26 * STEP;
            if (BASE..=MAX).contains(&bits) && (bits - BASE) % STEP == 0 {
                Ok(Value::Missing(MissingCode(((bits - BASE) / STEP) as u8)))
            } else {
                Ok(Value::Double(f64::from_bits(bits)))
            }
        }
        DtaType::Str(n) => {
            // Stata 定长字符串以首个 NUL 结束，后面的字节可能是残留内容。
            let b = take(n as usize)?;
            Ok(Value::Str(decode_text(b, modern)?))
        }
        DtaType::StrL => {
            let key = u64_at(data, *pos, le)?;
            *pos += 8;
            Ok(Value::Str(gso.get(&key).cloned().unwrap_or_default()))
        }
    }
}

// ---------------------------------------------------------------------------
// 113 / 114 / 115：旧式定长头部格式
// ---------------------------------------------------------------------------

fn parse_legacy(data: &[u8]) -> Result<DtaData> {
    let version = DtaVersion::from_code(*data.first().ok_or_else(|| {
        DtaError::InvalidFormat("空文件".into())
    })? as u16)?;
    if version.is_modern() {
        return Err(DtaError::InvalidFormat("格式版本号与头部类型不符".into()));
    }
    let le = data.get(1) != Some(&0x01);
    let mut p = 4usize;
    let nvar = u16_at(data, p, le)? as usize;
    p += 2;
    let nobs = u32_at(data, p, le)? as usize;
    p += 4;

    // 支持的旧版本均大于 105，数据集标签固定为 81 字节。
    let label_len = 81;
    let label = decode_text(
        data.get(p..p + label_len)
            .ok_or_else(|| DtaError::InvalidFormat("data label 越界".into()))?,
        false,
    )?;
    p += label_len;
    p += 18; // 时间戳

    let type_bytes = data
        .get(p..p + nvar)
        .ok_or_else(|| DtaError::InvalidFormat("变量类型区段越界".into()))?;
    let mut types = Vec::with_capacity(nvar);
    for &code in type_bytes {
        types.push(DtaType::from_legacy_code(code)?);
    }
    p += nvar;

    let name_width = 33;
    // 114/115 每个显示格式为 49 字节；113 为 12 字节。
    let fmt_width = if version == DtaVersion::V113 { 12 } else { 49 };
    let lbl_width = 33;
    let vlabel_width = 81;

    let name_bytes = data
        .get(p..p + nvar * name_width)
        .ok_or_else(|| DtaError::InvalidFormat("变量名区段越界".into()))?;
    p += nvar * name_width;
    p += 2 * (nvar + 1); // sortlist

    let fmt_bytes = data
        .get(p..p + nvar * fmt_width)
        .ok_or_else(|| DtaError::InvalidFormat("格式区段越界".into()))?;
    p += nvar * fmt_width;

    let lbl_bytes = data
        .get(p..p + nvar * lbl_width)
        .ok_or_else(|| DtaError::InvalidFormat("值标签名区段越界".into()))?;
    p += nvar * lbl_width;

    let vlabel_bytes = data
        .get(p..p + nvar * vlabel_width)
        .ok_or_else(|| DtaError::InvalidFormat("变量标签区段越界".into()))?;
    p += nvar * vlabel_width;

    // 跳过扩展字段。
    loop {
        let kind = *data
            .get(p)
            .ok_or_else(|| DtaError::InvalidFormat("扩展字段越界".into()))?;
        p += 1;
        let len = u32_at(data, p, le)? as usize;
        p += 4;
        if kind == 0 {
            break;
        }
        p += len;
    }

    let mut variables = Vec::with_capacity(nvar);
    for i in 0..nvar {
        let name = decode_text(&name_bytes[i * name_width..(i + 1) * name_width], false)?;
        let format = decode_text(&fmt_bytes[i * fmt_width..(i + 1) * fmt_width], false)?;
        let value_label =
            decode_text(&lbl_bytes[i * lbl_width..(i + 1) * lbl_width], false)?;
        let label = decode_text(
            &vlabel_bytes[i * vlabel_width..(i + 1) * vlabel_width],
            false,
        )?;
        variables.push(Variable {
            name,
            var_type: types[i],
            label,
            format,
            value_label: if value_label.is_empty() {
                None
            } else {
                Some(value_label)
            },
        });
    }

    let empty_gso = BTreeMap::new();
    let row_width: usize = types.iter().map(|t| t.width()).sum();
    if data.len() < p + nobs * row_width {
        return Err(DtaError::InvalidFormat("旧格式数据区段越界".into()));
    }
    let mut columns: Vec<Vec<Value>> = variables.iter().map(|_| Vec::with_capacity(nobs)).collect();
    let mut cur = p;
    for _ in 0..nobs {
        for (j, typ) in types.iter().enumerate() {
            columns[j].push(decode_value(data, &mut cur, *typ, le, false, &empty_gso)?);
        }
    }

    Ok(DtaData {
        version,
        label,
        timestamp: String::new(),
        variables,
        columns,
        value_labels: BTreeMap::new(),
    })
}
