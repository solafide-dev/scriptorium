//! The `scriptorium` command-line tool.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use scriptorium::model::Bible;
use scriptorium::{open_with, Format, OpenOptions};

#[derive(Parser)]
#[command(
    name = "scriptorium",
    version,
    about = "Read any Bible file (OSIS, USFM, USX, Zefania, SWORD) into one model.",
    long_about = "Scriptorium reads Bible files in many formats into one model.\n\n\
        <file> can be a single file (a USFM book, an OSIS, USX or Zefania document), a folder of\n\
        books, a zip of any of these, or a SWORD module folder or zip. The format is detected\n\
        automatically."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum DumpFormat {
    Json,
    Text,
}

#[derive(Subcommand)]
enum Command {
    /// Show the detected format, metadata, and book and verse counts.
    Info {
        /// Bible file, folder or zip.
        file: PathBuf,
        /// Force the input format instead of detecting it.
        #[arg(long)]
        format: Option<String>,
        /// Print JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Look up a reference, such as "John 3:16", "Ps 23:1-6" or "Genesis 1-2".
    Ref {
        /// Bible file, folder or zip.
        file: PathBuf,
        /// The reference.
        reference: String,
        /// Force the input format instead of detecting it.
        #[arg(long)]
        format: Option<String>,
        /// Print JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Write the whole Bible as JSON or plain text.
    Dump {
        /// Bible file, folder or zip.
        file: PathBuf,
        /// Output format.
        #[arg(long, value_enum, default_value_t = DumpFormat::Json)]
        format: DumpFormat,
        /// Force the input format instead of detecting it.
        #[arg(long = "input-format")]
        input_format: Option<String>,
    },
    /// List the supported formats.
    Formats,
}

fn options(format: &Option<String>) -> Result<OpenOptions, String> {
    match format {
        None => Ok(OpenOptions::default()),
        Some(f) => Format::parse(f)
            .map(|f| OpenOptions { format: Some(f) })
            .ok_or_else(|| {
                format!("unknown format \"{f}\"; use usfm, usx, osis, zefania or sword")
            }),
    }
}

fn load(file: &PathBuf, format: &Option<String>) -> Result<Bible, String> {
    let opts = options(format)?;
    open_with(file, &opts).map_err(|e| e.to_string())
}

fn opt(v: &Option<String>) -> &str {
    v.as_deref().unwrap_or("-")
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    match cli.command {
        Command::Info { file, format, json } => {
            let b = load(&file, &format)?;
            if json {
                let books: Vec<serde_json::Value> = b
                    .books
                    .iter()
                    .map(|bk| {
                        serde_json::json!({
                            "code": bk.code,
                            "name": bk.name,
                            "chapters": bk.chapters.len(),
                            "verses": bk.verse_count(),
                        })
                    })
                    .collect();
                let v = serde_json::json!({
                    "format": b.format,
                    "metadata": b.metadata,
                    "books": b.book_count(),
                    "verses": b.verse_count(),
                    "extra_books": b.extra_books(),
                    "warnings": b.warnings,
                    "book_list": books,
                });
                writeln!(out, "{}", serde_json::to_string_pretty(&v).unwrap()).ok();
                return Ok(());
            }
            writeln!(out, "Format: {}", b.format).ok();
            writeln!(out, "Name: {}", opt(&b.metadata.name)).ok();
            writeln!(out, "Abbreviation: {}", opt(&b.metadata.abbreviation)).ok();
            writeln!(out, "Language: {}", opt(&b.metadata.language)).ok();
            writeln!(out, "Versification: {}", opt(&b.metadata.versification)).ok();
            writeln!(out, "Copyright: {}", opt(&b.metadata.copyright)).ok();
            writeln!(out, "Books: {}", b.book_count()).ok();
            writeln!(out, "Verses: {}", b.verse_count()).ok();
            let extras = b.extra_books();
            if !extras.is_empty() {
                writeln!(out, "Books outside the 66: {}", extras.join(", ")).ok();
            }
            for w in &b.warnings {
                writeln!(out, "Warning: {w}").ok();
            }
            writeln!(out).ok();
            writeln!(
                out,
                "{:<6} {:<24} {:>8} {:>7}",
                "Code", "Book", "Chapters", "Verses"
            )
            .ok();
            for bk in &b.books {
                writeln!(
                    out,
                    "{:<6} {:<24} {:>8} {:>7}",
                    bk.code,
                    bk.name,
                    bk.chapters.len(),
                    bk.verse_count()
                )
                .ok();
            }
        }
        Command::Ref {
            file,
            reference,
            format,
            json,
        } => {
            let b = load(&file, &format)?;
            let found = b.lookup(&reference).map_err(|e| e.to_string())?;
            if json {
                writeln!(out, "{}", serde_json::to_string_pretty(&found).unwrap()).ok();
            } else {
                for f in found {
                    writeln!(
                        out,
                        "{} {}:{:<3} {}",
                        f.book, f.chapter, f.verse.number, f.verse.text
                    )
                    .ok();
                }
            }
        }
        Command::Dump {
            file,
            format,
            input_format,
        } => {
            let b = load(&file, &input_format)?;
            match format {
                DumpFormat::Json => {
                    let mut v = serde_json::to_value(&b).map_err(|e| e.to_string())?;
                    if let Some(obj) = v.as_object_mut() {
                        let mut ordered = serde_json::Map::new();
                        ordered.insert("schema".into(), serde_json::json!("scriptorium/1"));
                        for (k, val) in obj.iter() {
                            ordered.insert(k.clone(), val.clone());
                        }
                        v = serde_json::Value::Object(ordered);
                    }
                    writeln!(out, "{}", serde_json::to_string_pretty(&v).unwrap()).ok();
                }
                DumpFormat::Text => {
                    for bk in &b.books {
                        for ch in &bk.chapters {
                            for v in &ch.verses {
                                let num = match v.end_number {
                                    Some(e) => format!("{}-{}", v.number, e),
                                    None => v.number.to_string(),
                                };
                                writeln!(out, "{} {}:{}\t{}", bk.code, ch.number, num, v.text).ok();
                            }
                        }
                    }
                }
            }
        }
        Command::Formats => {
            writeln!(
                out,
                "Input formats (detected automatically from a file, folder or zip):"
            )
            .ok();
            writeln!(
                out,
                "  usfm     USFM, Unified Standard Format Markers (.usfm, .sfm)"
            )
            .ok();
            writeln!(out, "  usx      USX, Unified Scripture XML (.usx)").ok();
            writeln!(
                out,
                "  osis     OSIS XML (.xml, .osis), container or milestone verses"
            )
            .ok();
            writeln!(out, "  zefania  Zefania XML (.xml)").ok();
            writeln!(out, "  sword    CrossWire SWORD modules (mods.d/*.conf with zText, zText4, rawText or rawText4 data)").ok();
            writeln!(out).ok();
            writeln!(out, "Output formats for `dump`: json, text. Scriptorium reads; it does not write Bible formats.").ok();
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            if e.contains("Broken pipe") {
                return ExitCode::SUCCESS;
            }
            eprintln!("scriptorium: {e}");
            ExitCode::FAILURE
        }
    }
}
