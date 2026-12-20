<div align="center">
<p align="center">
  <img src="https://img.shields.io/badge/Rust-1.85%2B-DEA584?logo=rust" alt="Rust 1.85+">
</p>
  <h1>dta — read and write Stata files in pure Rust</h1>
  <p><strong>What you save deserves to survive the next round-trip</strong></p>
  <p>Formats 113–119 · missing values / variable labels / value labels / strL preserved · zero dependencies · cross-checked against three tools</p>
  <p><em>read_file → DtaData → write_file: read it in, write it back out, unchanged.</em></p>
  <p><a href="README.md">简体中文</a> · <strong>English</strong></p>
</div>

<p align="center">
  <img src="https://img.shields.io/badge/crate-dta-2F6F9E" alt="crate dta">
  <img src="https://img.shields.io/badge/Rust-1.85%2B-DEA584" alt="Rust 1.85+">
  <img src="https://img.shields.io/badge/dta-113%2F114%2F115%2F117%2F118%2F119-0A84FF" alt="Formats 113 to 119">
  <img src="https://img.shields.io/badge/no-3rd--party-deps-8B5CF6" alt="No third-party dependencies">
  <img src="https://img.shields.io/badge/license-MIT-30D158" alt="MIT license">
  <img src="https://img.shields.io/badge/tests-9%20%2B%202%20passed-2E7D5B" alt="All tests passing">
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/hero-dark.svg">
    <img src="assets/hero.svg" width="100%" alt="The dta crate: reading and writing Stata .dta files">
  </picture>
</p>

`dta` is a Rust library for reading and writing Stata `.dta` files. It shells out to nothing and pulls in no third-party crates — the binary format is parsed byte by byte, and all read/write logic is implemented in Rust.

- Reads formats 113/114/115 (legacy fixed headers) and 117/118/119 (XML headers); writes 117/118/119, defaulting to 118
- Supports all seven Stata types: `byte`, `int`, `long`, `float`, `double`, `strN` and `strL`
- Preserves all 27 Stata missing values from `.` to `.z`, plus variable labels, value labels and the dataset label
- Uses Latin-1 for format 117 and UTF-8 for 118/119, so Chinese variable names, labels and long strings work
- Files written by Rust were verified readable by pandas 3.1.1, R haven 2.6.0 and StataNow 19.5 MP

## Name and purpose

**dta = the extension of Stata's data format.**

- No new data model is invented: `DtaData` is a columnar table that maps one-to-one onto Stata variables;
- Read, edit, write — no CSV stopover, no lost labels, no missing values silently turned into empty strings;
- Pure byte-level implementation, suitable for embedding in Rust programs, CLI tools or services that need to handle `.dta` directly.

## Supported formats

The format number is Stata's internal data-format version; it does not map neatly onto software releases, so referring to the number is safest.

| Format | Stata release | Header | Read | Write |
| --- | --- | --- | --- | --- |
| 113 | Stata 8/9 | fixed | ✅ | — |
| 114 | Stata 10/11 | fixed | ✅ | — |
| 115 | Stata 12 | fixed | ✅ | — |
| 117 | Stata 13 | XML | ✅ | ✅ |
| 118 | Stata 14/15/16 | XML | ✅ | ✅ (default) |
| 119 | Stata 15/16/17 and later | XML | ✅ | ✅ |

> Format 117 is Latin-1 only; write Chinese data as 118 or 119. Legacy formats 113/114/115 are read-only for now.

## Quick start

The crate is not on crates.io yet — reference it by local path in `Cargo.toml`:

```toml
[dependencies]
dta = { path = "../dta-rs" }
```

Read and write a dataset:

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

Files use the same API:

```rust
let d = dta::read_file("input.dta").unwrap();
dta::write_file(&d, "output.dta").unwrap();
```

## Data model

`DtaData` stores data column-wise: `variables[i]` holds the name, type and label, and `columns[i]` holds the corresponding values.

| Stata type | Rust enum | Width (bytes) | Notes |
| --- | --- | --- | --- |
| `byte` | `Value::Byte(i8)` | 1 | supports `.a`–`.z` missing values |
| `int` | `Value::Int(i16)` | 2 | same |
| `long` | `Value::Long(i32)` | 4 | same |
| `float` | `Value::Float(f32)` | 4 | same |
| `double` | `Value::Double(f64)` | 8 | same |
| `strN` | `Value::Str(String)` | N | fixed string, up to 2045 bytes in 117+ |
| `strL` | `Value::Str(String)` | 8 | long string stored via a GSO key, 117+ only |

Numeric missing values use `MissingCode`: `MissingCode(0)` is `.`, and `MissingCode(1)` through `MissingCode(26)` are `.a` through `.z`.

```rust
use dta::{MissingCode, Value};

let a = Value::Missing(MissingCode(1));
assert_eq!(a.to_string(), ".a");
assert_eq!(MissingCode(26).to_string(), ".z");
```

Value helpers: `as_f64()`, `as_str()`, `is_missing()`, `type_name()`. Dataset helpers: `nrows()`, `ncols()`, `column(name)` and `row(i)`.

## Labels and strL

Variable labels, value labels and the dataset label can all be written and read back unchanged:

```rust
use dta::{DtaData, DtaType, Value, Variable};

let data = DtaData::builder()
    .label("Survey data")
    .add_column_with(
        Variable::new("id", DtaType::Long)
            .with_label("Respondent ID")
            .with_value_label("yesno"),
        vec![Value::Long(1), Value::Long(2)],
    )
    .add_column(
        "note",
        DtaType::StrL,
        vec![Value::Str("a very long note".repeat(200)), Value::Str("short".into())],
    )
    .add_value_label("yesno", vec![(0, "No".into()), (1, "Yes".into())])
    .build()
    .unwrap();

dta::write_file(&data, "survey.dta").unwrap();
```

<p align="center">
  <img src="assets/hero.svg" width="100%" alt="Variable labels, value labels and strL long strings are all preserved">
</p>

## API at a glance

| What you want | What to use |
| --- | --- |
| Read from a path | `dta::read_file(path)` |
| Read from bytes | `dta::read_bytes(&bytes)` |
| Read from any `Read + Seek` | `dta::read_from_reader(reader)` |
| Write to a path | `dta::write_file(&data, path)` |
| Produce a byte vector | `dta::to_bytes(&data)` |
| Write to any `Write` | `dta::write_to_writer(&data, &mut writer)` |
| Build a dataset | `DtaData::builder()` / `DtaData::new(variables, columns)` |

Errors come back as `dta::Result<T>`; `DtaError` covers I/O failures, unsupported versions, invalid type codes, UTF-8 decoding and value mismatches.

## Examples and tests

```bash
cd dta-rs

cargo test                      # 9 integration tests + 2 doc tests
cargo run --example inspect     # inspect structure and values of sample files
cargo run --example roundtrip   # all types: write, read back, compare
cargo run --example test117     # exercise format 117 on its own
```

`testdata/` keeps sample files generated by pandas, Stata and this crate; `ref/pandas_stata.py` is the format reference consulted during implementation.

## Cross-validation

This is not a "write it myself, read it myself" exercise — both directions were checked against mainstream tools:

- Files generated by pandas (113/114/115/117/118/119, including strL) and by Stata itself (118/119) were read with this crate; values, labels and missing codes matched item by item
- Files written by this crate (117/118/119) were read by pandas 3.1.1, R haven 2.6.0 and StataNow 19.5 MP; numbers, Chinese strings, strL text, variable labels and value labels all came through correctly
- Format 117 was checked on the Latin-1 path; 118/119 were checked with Chinese text on the UTF-8 path

## Implementation notes

<details>
<summary>Expand for the code structure (about 2,000 lines of Rust)</summary>

- `src/types.rs` — data model: `DtaVersion`, `DtaType`, `Value`, `MissingCode`, `Variable`, `DtaData` and its builder
- `src/reader.rs` — parser: XML tag lookup, map offsets, legacy fixed headers, GSO table, value-label blocks and row decoding
- `src/writer.rs` — serializer: XML header generation, map offset backfilling, GSO records, value-label blocks and missing-value encoding
- `src/error.rs` — the unified `DtaError` type and `Result<T>`
- `src/lib.rs` — crate root and API docs
- `tests/integration.rs` — format reading, full missing-code coverage, strL, labels, round-trip equality and invalid inputs
- `examples/` — three runnable examples: structure inspection, full-type round-trip and format 117

</details>

Several details that needed care along the way:

- strL GSO keys are `v + o × 2^(8×(8−o_size))`, with shifts of 32/16/24 for 117/118/119; GSO records must be sorted by `(v, o)` or Stata refuses to read the file
- Fixed strings end at the first NUL byte — trimming trailing zero padding alone is not enough
- Stata writes timestamps without pandas' `0x11` prefix; copying that prefix triggers an R haven warning
- Legacy formats 113/114/115 use version-specific widths for the label and format fields
- 117 is Latin-1 and 118/119 are UTF-8; the same API encodes and decodes according to the version in use

## Known limitations

- Legacy formats 113/114/115 are read-only; convert them with Stata first if you need to write them
- Format 117 cannot represent Chinese characters — writing one returns an error; use 118 or 119
- `strL` is available only in format 117 and later
- Value labels store their numeric part as `i32`; large integer labels outside that range cannot be represented
- Stata characteristics (`_dta[]` characteristics) are neither parsed nor written; that section is emitted empty

## References

- pandas `io/stata.py` (v2.2.3): the main source for format constants and layout; a local copy lives in `ref/pandas_stata.py`
- ReadStat `readstat_dta*.c`: a cross-check on format versions and section order
- Test data was generated and verified with pandas 3.1.1, R haven 2.6.0 and StataNow 19.5 MP

## Credits

- The format specification comes from the open-source pandas and ReadStat implementations — this crate would have been much harder without them
- Cross-validation used the local Stata and R installations
