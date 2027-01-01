use rustviews::execute;

fn load(case: &str, csv: &str) -> Result<String, String> {
    let folder = std::env::temp_dir().join(format!("rustviews_csv_{case}"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("data.csv"), csv).unwrap();
    execute(&["wfopen data.csv".into()], folder.to_str().unwrap())
}

#[test]
fn duplicate_and_empty_headers_are_rejected() {
    assert!(load("duplicate", "x,X\n1,2\n").unwrap_err().contains("duplicate CSV column"));
    assert!(load("empty", "x,\n1,2\n").unwrap_err().contains("empty CSV column"));
}

#[test]
fn malformed_csv_is_not_silently_accepted() {
    assert!(load("unclosed", "x\n\"1\n").unwrap_err().contains("unclosed quoted"));
    assert!(load("after_quote", "x\n\"1\"2\n").unwrap_err().contains("after quoted"));
    assert!(load("no_rows", "x,y\n").unwrap_err().contains("no observations"));
    assert!(load("bad_name", "x value\n2\n").unwrap_err().contains("unsupported numeric CSV column name"));
}

#[test]
fn quoted_text_and_missing_values_load_correctly() {
    let csv = "label,\"X\"\n\"a,b\",\"1\"\n\"a\"\"b\",na\nthird,\n";
    assert_eq!(load("quoted", csv).unwrap(), "x\n1\nNA\nNA\n");
}
