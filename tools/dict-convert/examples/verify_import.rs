//! 在独立目录实测 TSV / Rime / .qj 导入，并逐条比较词、读音和权重。

use std::error::Error;
use std::path::PathBuf;

use glimmer_dictionary::{Dictionary, import};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 3 {
        return Err("usage: verify_import <reference.tsv> <source> <new-destination-dir>".into());
    }
    let reference = Dictionary::from_path(PathBuf::from(&args[0]))?;
    let source = PathBuf::from(&args[1]);
    let destination = PathBuf::from(&args[2]);
    if destination.exists() {
        return Err("destination already exists".into());
    }
    let imported = import::import(&source, &destination)?;
    let actual = Dictionary::from_path(&imported.path)?;
    let equal = reference.len() == actual.len()
        && reference
            .entries()
            .zip(actual.entries())
            .all(|(a, b)| a.text == b.text && a.pinyin == b.pinyin && a.frequency == b.frequency);
    if !equal {
        return Err("import changed entries, readings or weights".into());
    }
    println!(
        "verified {} entries: {}",
        actual.len(),
        imported.path.display()
    );
    Ok(())
}
