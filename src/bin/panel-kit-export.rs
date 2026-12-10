//! Paint one panel to a static SVG or HTML file: a statechart from model
//! files, or any spec-authored `ContentSpec` with inline values.

use std::path::Path;
use std::process::ExitCode;

use panel_kit::export::{Export, Format};
use panel_kit_core::theme::ThemeTokens;
use panel_kit_core::widgets::statechart::layout::Outline;
use panel_kit_core::widgets::statechart::open::open;
use panel_kit_core::widgets::ContentSpec;

const USAGE: &str = "usage:
  panel-kit-export statechart FILE... [OPTIONS]  TLC .dot dump (+ its .tla), .qmodel or Statechart .json
  panel-kit-export content SPEC.json [OPTIONS]   one ContentSpec with inline values

options:
  -o, --out PATH       output file (default: stdout)
  --format svg|html    default: the --out extension, else svg
  --title TEXT         panel title (default: model name / content kind)
  --theme dark|paper   default: dark
  --outline all|N      statechart: everything open (default), or states at depth N folded
  --size WxH           content: body size in CSS px (default: 640x360)";

struct Args {
    command: String,
    inputs: Vec<String>,
    out: Option<String>,
    format: Option<Format>,
    title: Option<String>,
    theme: ThemeTokens,
    outline: Outline,
    size: (f64, f64),
}

fn parse(mut argv: impl Iterator<Item = String>) -> Result<Args, String> {
    let command = argv.next().ok_or("missing command")?;
    let mut args = Args {
        command,
        inputs: Vec::new(),
        out: None,
        format: None,
        title: None,
        theme: ThemeTokens::dark(),
        outline: Outline::All,
        size: (640.0, 360.0),
    };
    while let Some(arg) = argv.next() {
        let mut value = || argv.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "-o" | "--out" => args.out = Some(value()?),
            "--format" => args.format = Some(format_named(&value()?)?),
            "--title" => args.title = Some(value()?),
            "--theme" => {
                args.theme = match value()?.as_str() {
                    "dark" => ThemeTokens::dark(),
                    "paper" => ThemeTokens::paper(),
                    other => return Err(format!("unknown theme `{other}`")),
                }
            }
            "--outline" => {
                args.outline = match value()?.as_str() {
                    "all" => Outline::All,
                    depth => Outline::Level(
                        depth
                            .parse()
                            .map_err(|_| format!("--outline: `{depth}` is not all or a depth"))?,
                    ),
                }
            }
            "--size" => {
                let size = value()?;
                let (w, h) = size
                    .split_once('x')
                    .ok_or_else(|| format!("--size: `{size}` is not WxH"))?;
                let px = |v: &str| {
                    v.parse::<f64>()
                        .map_err(|_| format!("--size: `{size}` is not WxH"))
                };
                args.size = (px(w)?, px(h)?);
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`")),
            _ => args.inputs.push(arg),
        }
    }
    Ok(args)
}

fn format_named(name: &str) -> Result<Format, String> {
    match name {
        "svg" => Ok(Format::Svg),
        "html" => Ok(Format::Html),
        other => Err(format!("unknown format `{other}`")),
    }
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn run(args: Args) -> Result<(), String> {
    let format = match (
        args.format,
        args.out
            .as_deref()
            .and_then(|out| Path::new(out).extension()),
    ) {
        (Some(format), _) => format,
        (None, Some(ext)) => format_named(&ext.to_string_lossy())?,
        (None, None) => Format::Svg,
    };
    let document = match args.command.as_str() {
        "statechart" => {
            if args.inputs.is_empty() {
                return Err("statechart needs model files".to_owned());
            }
            let files = args
                .inputs
                .iter()
                .map(|p| Ok((p.clone(), read(p)?)))
                .collect::<Result<Vec<_>, String>>()?;
            let opened = open(&files)?;
            let title = args.title.unwrap_or(opened.name);
            Export {
                title: &title,
                theme: &args.theme,
                format,
            }
            .statechart(&opened.chart, &args.outline)
        }
        "content" => {
            let [path] = args.inputs.as_slice() else {
                return Err("content needs one spec file".to_owned());
            };
            let content: ContentSpec =
                serde_json::from_str(&read(path)?).map_err(|e| format!("{path}: {e}"))?;
            let title = args.title.unwrap_or_else(|| content.kind().to_owned());
            let (w, h) = args.size;
            Export {
                title: &title,
                theme: &args.theme,
                format,
            }
            .content(w, h, "export", &content)?
        }
        other => return Err(format!("unknown command `{other}`")),
    };
    match args.out {
        Some(out) => std::fs::write(&out, document).map_err(|e| format!("{out}: {e}")),
        None => {
            print!("{document}");
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let args = match parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("panel-kit-export: {error}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("panel-kit-export: {error}");
            ExitCode::FAILURE
        }
    }
}
