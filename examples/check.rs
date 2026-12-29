//! Prints what is in a file and what is wrong with it: `cargo run --example check -- FILE`.

use std::{fs::File, io::BufReader, process::ExitCode};

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: check FILE");
        return ExitCode::from(2);
    };
    let checked = File::open(&path)
        .map_err(siri_transit::Error::Io)
        .and_then(|file| siri_transit::check(BufReader::with_capacity(1 << 16, file)));
    let summary = match checked {
        Ok(summary) => summary,
        Err(error) => {
            eprintln!("{path}: {error}");
            return ExitCode::from(2);
        }
    };
    println!(
        "{path}: SIRI {}, {} journeys, {} vehicles, {} situations, {} other elements, {} findings",
        summary.header.version.as_deref().unwrap_or("without version"),
        summary.journeys,
        summary.vehicles,
        summary.situations,
        summary.others,
        summary.findings.total(),
    );
    for finding in &summary.findings {
        println!("  {finding}");
    }
    for (kind, count) in summary.findings.counts() {
        println!("  {count} x {kind}");
    }
    ExitCode::from(u8::from(!summary.findings.is_empty()))
}
