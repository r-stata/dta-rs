use std::collections::BTreeMap;
use std::path::PathBuf;

use dta::{DtaData, DtaType, DtaVersion, MissingCode, Value, Variable};

fn main() {
    let dir = PathBuf::from("testdata");
    let long_text = "这是一段很长的中文文本，用于测试 strL  long string ".repeat(60);

    for version in [DtaVersion::V118, DtaVersion::V119] {
        let mut labels = BTreeMap::new();
        labels.insert(
            "yesno".to_string(),
            vec![(0, "否".to_string()), (1, "是".to_string())],
        );

        let data = DtaData::builder()
            .version(version)
            .label("Rust 库测试数据集")
            .timestamp("20 Dec 2026 12:00")
            .add_column_with(
                Variable::new("id", DtaType::Long)
                    .with_label("编号")
                    .with_value_label("yesno"),
                vec![Value::Long(1), Value::Long(2), Value::Long(3)],
            )
            .add_column(
                "b",
                DtaType::Byte,
                vec![
                    Value::Byte(-7),
                    Value::Missing(MissingCode(1)),
                    Value::Byte(100),
                ],
            )
            .add_column(
                "i",
                DtaType::Int,
                vec![
                    Value::Int(-1234),
                    Value::Int(0),
                    Value::Missing(MissingCode(0)),
                ],
            )
            .add_column(
                "f",
                DtaType::Float,
                vec![
                    Value::Float(1.5),
                    Value::Missing(MissingCode(26)),
                    Value::Float(-2.25),
                ],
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
                vec![
                    Value::Str("张三".into()),
                    Value::Str("李四".into()),
                    Value::Str("王五".into()),
                ],
            )
            .add_column(
                "note",
                DtaType::StrL,
                vec![
                    Value::Str(long_text.clone()),
                    Value::Str("短文本".into()),
                    Value::Str(long_text.clone()),
                ],
            )
            .add_value_label("yesno", labels["yesno"].clone())
            .build()
            .unwrap();

        let path = dir.join(format!("rust_{}.dta", version.code()));
        dta::write_file(&data, &path).unwrap();
        let back = dta::read_file(&path).unwrap();
        assert_eq!(back, data, "Rust 往返不一致: {path:?}");
        println!("{}: 写入并自读一致，{} 行 × {} 列", path.display(), back.nrows(), back.ncols());
    }
}
