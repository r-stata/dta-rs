use std::collections::BTreeMap;
use std::path::PathBuf;

use dta::{
    read_bytes, read_file, to_bytes, DtaData, DtaError, DtaType, DtaVersion, MissingCode, Value,
    Variable,
};

fn testdata(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

fn sample() -> DtaData {
    let mut labels = BTreeMap::new();
    labels.insert(
        "yesno".to_string(),
        vec![(0, "否".to_string()), (1, "是".to_string())],
    );
    DtaData::builder()
        .version(DtaVersion::V118)
        .label("测试数据集")
        .timestamp("20 Dec 2026 12:00")
        .add_column_with(
            Variable::new("id", DtaType::Long).with_label("编号").with_value_label("yesno"),
            vec![Value::Long(1), Value::Long(2), Value::Long(3)],
        )
        .add_column(
            "b",
            DtaType::Byte,
            vec![Value::Byte(-7), Value::Missing(MissingCode(1)), Value::Byte(100)],
        )
        .add_column(
            "i",
            DtaType::Int,
            vec![Value::Int(-1234), Value::Int(0), Value::Missing(MissingCode(0))],
        )
        .add_column(
            "f",
            DtaType::Float,
            vec![Value::Float(1.5), Value::Missing(MissingCode(26)), Value::Float(-2.25)],
        )
        .add_column(
            "d",
            DtaType::Double,
            vec![
                Value::Double(std::f64::consts::PI),
                Value::Missing(MissingCode(5)),
                Value::Double(-0.0),
            ],
        )
        .add_column_with(
            Variable::new("name", DtaType::Str(9)).with_label("姓名"),
            vec![Value::Str("张三".into()), Value::Str("李四".into()), Value::Str("王五".into())],
        )
        .add_column(
            "note",
            DtaType::StrL,
            vec![
                Value::Str("很长的中文文本".repeat(100)),
                Value::Str("短文本".into()),
                Value::Str("很长的中文文本".repeat(100)),
            ],
        )
        .add_value_label("yesno", labels["yesno"].clone())
        .build()
        .unwrap()
}

#[test]
fn roundtrip_118_and_119() {
    for version in [DtaVersion::V118, DtaVersion::V119] {
        let mut data = sample();
        data.version = version;
        let bytes = to_bytes(&data).unwrap();
        let back = read_bytes(&bytes).unwrap();
        assert_eq!(back, data, "格式 {} 往返不一致", version.code());
        assert_eq!(back.nrows(), 3);
        assert_eq!(back.ncols(), 7);
    }
}

#[test]
fn all_missing_codes_roundtrip() {
    for typ in [DtaType::Byte, DtaType::Int, DtaType::Long, DtaType::Float, DtaType::Double] {
        let values: Vec<Value> = (0..=26)
            .map(|c| Value::Missing(MissingCode(c)))
            .collect();
        let data = DtaData::builder()
            .add_column("m", typ, values.clone())
            .build()
            .unwrap();
        let back = read_bytes(&to_bytes(&data).unwrap()).unwrap();
        assert_eq!(back.column("m").unwrap(), values.as_slice(), "类型 {typ:?} 的缺失值不一致");
    }
}

#[test]
fn missing_code_display() {
    assert_eq!(MissingCode(0).to_string(), ".");
    assert_eq!(MissingCode(1).to_string(), ".a");
    assert_eq!(MissingCode(26).to_string(), ".z");
}

#[test]
fn type_codes_roundtrip() {
    for typ in [
        DtaType::Byte,
        DtaType::Int,
        DtaType::Long,
        DtaType::Float,
        DtaType::Double,
        DtaType::Str(1),
        DtaType::Str(2045),
        DtaType::StrL,
    ] {
        let code = typ.to_modern_code();
        assert_eq!(DtaType::from_modern_code(code).unwrap(), typ);
    }
    for typ in [DtaType::Byte, DtaType::Int, DtaType::Long, DtaType::Float, DtaType::Double, DtaType::Str(244)] {
        let code = typ.to_legacy_code().unwrap();
        assert_eq!(DtaType::from_legacy_code(code).unwrap(), typ);
    }
}

#[test]
fn read_pandas_modern_files() {
    for name in ["pandas_118.dta", "pandas_119.dta"] {
        let d = read_file(testdata(name)).unwrap();
        assert_eq!(d.nrows(), 3);
        assert_eq!(d.ncols(), 4);
        assert_eq!(d.column("id").unwrap()[0], Value::Long(1));
        assert_eq!(d.column("x").unwrap()[1], Value::Missing(MissingCode(0)));
        assert_eq!(d.column("name").unwrap()[0], Value::Str("甲".into()));
        assert_eq!(d.column("flag").unwrap()[2], Value::Byte(1));
    }
    let d117 = read_file(testdata("pandas_117.dta")).unwrap();
    assert_eq!(d117.version, DtaVersion::V117);
    assert_eq!(d117.nrows(), 2);
    assert_eq!(d117.column("s").unwrap()[0], Value::Str("abc".into()));
}

#[test]
fn read_stata_files() {
    for name in ["stata_118.dta", "stata_119.dta"] {
        let d = read_file(testdata(name)).unwrap();
        assert_eq!(d.label, "Stata 测试数据集");
        assert_eq!(d.variables[0].label, "编号");
        assert_eq!(d.value_labels["yesno"], vec![(0, "否".into()), (1, "是".into())]);
        assert_eq!(d.column("b").unwrap()[1], Value::Missing(MissingCode(1)));
        assert_eq!(d.column("i").unwrap()[2], Value::Missing(MissingCode(26)));
        assert_eq!(d.column("name").unwrap()[0], Value::Str("张三".into()));
        assert_eq!(d.column("name").unwrap()[2], Value::Str("".into()));
        assert_eq!(
            d.column("note").unwrap()[0],
            Value::Str("这是一段很长的中文文本，用于测试 strL".into())
        );
    }
}

#[test]
fn read_pandas_strl_files() {
    for name in ["pandas_strl_118.dta", "pandas_strl_119.dta"] {
        let d = read_file(testdata(name)).unwrap();
        let txt = d.column("txt").unwrap();
        assert!(txt[0].as_str().unwrap().len() > 1000);
        assert_eq!(txt[1], Value::Str("short".into()));
    }
}

#[test]
fn read_legacy_114() {
    let d = read_file(testdata("pandas_114.dta")).unwrap();
    assert_eq!(d.version, DtaVersion::V114);
    assert_eq!(d.column("id").unwrap()[0], Value::Long(1));
    assert_eq!(d.column("x").unwrap()[1], Value::Missing(MissingCode(0)));
    assert_eq!(d.column("s").unwrap()[0], Value::Str("abc".into()));
}

#[test]
fn invalid_inputs() {
    assert!(matches!(
        read_bytes(b"not a dta file"),
        Err(DtaError::UnsupportedVersion(_))
    ));
    assert!(DtaData::new(
        vec![Variable::new("a", DtaType::Byte)],
        vec![vec![Value::Byte(1)], vec![Value::Byte(2)]],
    )
    .is_err());
    let bad = DtaData::builder()
        .add_column("s", DtaType::Str(2), vec![Value::Str("太长了".into())])
        .build()
        .unwrap();
    assert!(to_bytes(&bad).is_err());
    let legacy_unsupported = DtaData::builder().version(DtaVersion::V115).build().unwrap();
    assert!(to_bytes(&legacy_unsupported).is_err());
}
