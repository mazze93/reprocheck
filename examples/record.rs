fn main() {
    let mut record = serde_json::json!({"counts":[5,8],"attribution":"unresolved"});
    if std::env::args().nth(1).as_deref() != Some("--unsorted") {
        record.sort_all_objects();
    }
    println!("{record}");
}
