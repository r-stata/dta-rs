// 117 格式使用 Latin-1 编码，非 Latin-1 字符会报错。
// 中文数据请使用 118 或 119 格式。
fn main() {
    let d = dta::DtaData::builder()
        .version(dta::DtaVersion::V117)
        .label("117 test")
        .timestamp("20 Dec 2026 12:00")
        .add_column(
            "id",
            dta::DtaType::Long,
            vec![dta::Value::Long(1), dta::Value::Long(2)],
        )
        .add_column(
            "s",
            dta::DtaType::Str(6),
            vec![dta::Value::Str("alpha".into()), dta::Value::Str("beta".into())],
        )
        .build()
        .unwrap();
    dta::write_file(&d, "testdata/rust_117.dta").unwrap();
    let back = dta::read_file("testdata/rust_117.dta").unwrap();
    assert_eq!(back, d);
    println!("117 往返一致: {:?}", back.column("s").unwrap());
}
