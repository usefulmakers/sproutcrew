//! Puts finished documents side by side on what `quality::check` counts, such as a crew's final memo and one
//! model's single pass on the same brief (docs/plan/KNOWLEDGE_WORK_2026-11-27.md). Reads the files only.
//! Run: cargo run -p bff-core --example compare_docs -- <file.md> <file.md> ...

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        return println!("usage: compare_docs <file.md> ...");
    }
    println!(
        "{:44} {:>6} {:>7} {:>8} {:>7} {:>6} {:>8}  bad totals",
        "file", "words", "labels", "process", "marked", "dates", "counted"
    );
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        let r = bff_core::quality::check(&text);
        let name = std::path::Path::new(&f)
            .file_name()
            .map_or(f.clone(), |n| n.to_string_lossy().into_owned());
        println!(
            "{:44} {:>6} {:>7} {:>8} {:>7} {:>6} {:>8}  {}",
            name.chars().take(44).collect::<String>(),
            r.words,
            r.claim_labels,
            r.process_talk,
            r.missing_marked,
            r.dates,
            r.counted_times,
            if r.bad_totals.is_empty() {
                "none".to_string()
            } else {
                r.bad_totals.join("; ")
            }
        );
    }
}
