//! 逐条核对迁移模型 TSV 与 .qj 的一元、二元、三元数据。

use std::error::Error;
use std::path::PathBuf;

use glimmer_lm::NgramModel;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(2..=3).contains(&args.len()) {
        return Err("usage: verify_lm <source-directory> <packed.qj> [preserved-base.qj]".into());
    }
    let directory = PathBuf::from(&args[0]);
    let trigram = directory.join("lm-trigram.tsv");
    let tsv = NgramModel::from_paths(
        &directory.join("lm-unigram.tsv"),
        &directory.join("lm-bigram.tsv"),
        trigram.is_file().then_some(trigram.as_path()),
    )?;
    let packed = NgramModel::from_path(&PathBuf::from(&args[1]))?;
    if !tsv.unigrams().eq(packed.unigrams())
        || !tsv.bigrams().eq(packed.bigrams())
        || !tsv.trigrams().eq(packed.trigrams())
    {
        return Err("packed model changed words or counts".into());
    }
    println!(
        "verified {} words, {} bigrams, {} trigrams",
        packed.word_count(),
        packed.bigram_count(),
        packed.trigram_count()
    );
    if let Some(base) = args.get(2) {
        let base = NgramModel::from_path(&PathBuf::from(base))?;
        let count = base.word_count();
        if !base.unigrams().eq(packed.unigrams().take(count)) {
            return Err("extension changed original word IDs or unigram counts".into());
        }
        let mut pairs = base.bigrams();
        for row in packed
            .bigrams()
            .filter(|(a, b, _)| (*a as usize) < count && (*b as usize) < count)
        {
            if pairs.next() != Some(row) {
                return Err("extension changed original bigram counts".into());
            }
        }
        if pairs.next().is_some() {
            return Err("extension removed original bigrams".into());
        }
        let mut triples = base.trigrams();
        for row in packed.trigrams().filter(|(a, b, c, _)| {
            (*a as usize) < count && (*b as usize) < count && (*c as usize) < count
        }) {
            if triples.next() != Some(row) {
                return Err("extension changed original trigram counts".into());
            }
        }
        if triples.next().is_some() {
            return Err("extension removed original trigrams".into());
        }
        println!(
            "preserved {} original words, {} bigrams, {} trigrams",
            count,
            base.bigram_count(),
            base.trigram_count()
        );
    }
    Ok(())
}
