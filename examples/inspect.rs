use dta::read_file;

fn main() {
    let files = [
        "testdata/pandas_118.dta",
        "testdata/pandas_119.dta",
        "testdata/pandas_strl_118.dta",
        "testdata/pandas_strl_119.dta",
        "testdata/stata_118.dta",
        "testdata/stata_119.dta",
        "testdata/pandas_114.dta",
        "testdata/pandas_117.dta",
    ];
    for path in files {
        match read_file(path) {
            Ok(d) => {
                println!("=== {path} === version={:?} {}x{} label={:?}", d.version, d.nrows(), d.ncols(), d.label);
                for v in &d.variables {
                    println!("  {:?} name={:?} label={:?} fmt={:?} vlabel={:?}", v.var_type, v.name, v.label, v.format, v.value_label);
                }
                for r in 0..d.nrows().min(3) {
                    println!("  row {r}: {:?}", d.row(r));
                }
                for (k, v) in &d.value_labels {
                    println!("  value label {k}: {v:?}");
                }
            }
            Err(e) => println!("=== {path} === ERROR: {e}"),
        }
    }
}
