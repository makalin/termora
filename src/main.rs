// src/main.rs
// Project: Termora
// A fast, low-level terminal “browser” focused on text-first extraction with optional image listing/downloading.
//
// Build:
//   cargo build --release
//
// Examples:
//   # print cleaned text to stdout
//   termora https://example.com
//
//   # print text and list image URLs
//   termora https://example.com --images
//
//   # only list image URLs (no text)
//   termora https://example.com --images --no-text
//
//   # download images into ./imgs
//   termora https://example.com --images --download imgs
//
// Notes:
//   - Defaults to a fast, text-first output.
//   - Minimal deps, blocking client for low overhead per run.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use clap::{ArgAction, Parser};
use mime_guess::MimeGuess;
use reqwest::blocking::{Client, Response};
use reqwest::header::{ACCEPT, ACCEPT_LANGUAGE};
use scraper::{Html, Selector};
use url::Url;

#[derive(Parser, Debug)]
#[command(name = "termora", version, about = "Text-first terminal web extractor")]
struct Args {
    /// URL to fetch
    url: String,

    /// Also list image URLs found on the page
    #[arg(long, action=ArgAction::SetTrue)]
    images: bool,

    /// Only list images (suppress text output)
    #[arg(long, action=ArgAction::SetTrue)]
    no_text: bool,

    /// Download images into directory
    #[arg(long)]
    download: Option<PathBuf>,

    /// Request timeout (seconds)
    #[arg(long, default_value_t = 15)]
    timeout: u64,

    /// Custom User-Agent
    #[arg(long)]
    user_agent: Option<String>,

    /// Maximum images to process (0 = unlimited)
    #[arg(long, default_value_t = 0)]
    max_images: usize,

    /// Output file for text (defaults to stdout)
    #[arg(long)]
    out: Option<PathBuf>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let start_url = normalize_url(&args.url)?;

    let client = Client::builder()
        .timeout(Duration::from_secs(args.timeout))
        .user_agent(args.user_agent.clone().unwrap_or_else(default_ua))
        .build()
        .context("building HTTP client")?;

    let (final_url, body) = fetch_html(&client, &start_url)?;
    let (base_url, html) = (final_url, body);

    // Text extraction (unless suppressed)
    if !args.no_text {
        let text = extract_visible_text(&html);
        if let Some(path) = args.out {
            fs::write(path, text)?;
        } else {
            println!("{text}");
        }
    }

    // Image listing/downloading
    if args.images || args.download.is_some() {
        let mut imgs = extract_images(&html, &base_url)?;
        if args.max_images > 0 {
            imgs.truncate(args.max_images);
        }

        if !imgs.is_empty() {
            for (i, u) in imgs.iter().enumerate() {
                eprintln!("[img {i:03}] {u}");
            }
        }

        if let Some(dir) = args.download {
            download_images(&client, &imgs, &dir)?;
        }
    }

    Ok(())
}

fn normalize_url(input: &str) -> Result<Url> {
    if let Ok(u) = Url::parse(input) {
        return Ok(u);
    }
    // If missing scheme, assume https
    Url::parse(&format!("https://{input}")).context("invalid URL")
}

fn fetch_html(client: &Client, url: &Url) -> Result<(Url, String)> {
    let mut req = client.get(url.clone());
    req = req
        .header(ACCEPT, "text/html,application/xhtml+xml;q=0.9,*/*;q=0.8")
        .header(ACCEPT_LANGUAGE, "tr-TR,tr;q=0.9,en;q=0.8");

    let resp = req.send().context("request failed")?;
    ensure_success(&resp)?;

    let final_url = resp.url().clone();
    let text = resp.text().context("reading body")?;
    Ok((final_url, text))
}

fn ensure_success(resp: &Response) -> Result<()> {
    if !resp.status().is_success() {
        Err(anyhow!(
            "HTTP {} for {}",
            resp.status(),
            resp.url().as_str()
        ))
    } else {
        Ok(())
    }
}

/// Extracts human-visible text by focusing on common content blocks
/// and ignoring typical boilerplate containers.
fn extract_visible_text(html: &str) -> String {
    let doc = Html::parse_document(html);

    // Prefer main/article if present
    let main_sel = Selector::parse("main, article, [role=main], .content, .post, .entry, .article, .post-content, .page-content").unwrap();
    let body_sel = Selector::parse("body").unwrap();

    let roots: Vec<_> = doc
        .select(&main_sel)
        .collect();

    let containers = if !roots.is_empty() {
        roots
    } else {
        doc.select(&body_sel).collect()
    };

    let block_tags: HashSet<&'static str> = [
        "h1","h2","h3","h4","h5","h6",
        "p","li","blockquote","pre","code","figure","figcaption",
        "section","article","div","table","thead","tbody","tr","td"
    ].into_iter().collect();

    // Elements to skip entirely
    let skip_sel = Selector::parse("script,style,noscript,template,svg,canvas,iframe,nav,footer,header,form").unwrap();

    // Build up lines with simple normalization
    let mut lines = Vec::new();

    for c in containers {
        // Remove obviously non-content nodes by just skipping them during selection
        for el in c.descendants().filter_map(|n| n.value().as_element().and_then(|_| scraper::ElementRef::wrap(n))) {
            let name = el.value().name();
            // Check if element matches skip selector by checking if it's selected by the skip selector
            if skip_sel.matches(&el) {
                continue;
            }
            if block_tags.contains(name) {
                let text = el.text().collect::<Vec<_>>().join(" ");
                let cleaned = normalize_whitespace(&text);
                if !cleaned.is_empty() {
                    lines.push(cleaned);
                }
            }
        }
    }

    // Deduplicate adjacent lines and collapse empties
    let mut out = String::new();
    let mut last_nonempty = false;
    for line in lines {
        let ln = line.trim();
        if ln.is_empty() {
            if last_nonempty {
                out.push('\n');
            }
            last_nonempty = false;
        } else {
            out.push_str(ln);
            out.push('\n');
            last_nonempty = true;
        }
    }
    out.trim().to_string()
}

fn normalize_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn extract_images(html: &str, base: &Url) -> Result<Vec<Url>> {
    let doc = Html::parse_document(html);
    let img_sel = Selector::parse("img").unwrap();

    // detect <base href="...">
    let base_sel = Selector::parse("base[href]").unwrap();
    let page_base = doc
        .select(&base_sel)
        .filter_map(|b| b.value().attr("href"))
        .filter_map(|h| base.join(h).ok())
        .next()
        .unwrap_or_else(|| base.clone());

    let mut urls = Vec::new();
    let mut seen = HashSet::<String>::new();

    for img in doc.select(&img_sel) {
        if let Some(src) = best_img_src(&img) {
            if let Ok(u) = page_base.join(&src) {
                let key = u.as_str().to_string();
                if seen.insert(key.clone()) {
                    urls.push(u);
                }
            }
        }
    }
    Ok(urls)
}

fn best_img_src(img: &scraper::ElementRef) -> Option<String> {
    if let Some(ss) = img.value().attr("srcset") {
        // pick the largest candidate by descriptor
        // e.g. "a.jpg 320w, b.jpg 640w, c.jpg 1024w"
        let mut best: Option<(u32, &str)> = None;
        for cand in ss.split(',') {
            let t = cand.trim();
            let mut parts = t.rsplitn(2, ' ');
            let desc = parts.next();
            let url = parts.next().unwrap_or(t).trim();
            if let Some(desc) = desc {
                let w = desc.trim_end_matches('w').parse::<u32>().ok().unwrap_or(0);
                if best.map(|(bw, _)| w > bw).unwrap_or(true) {
                    best = Some((w, url));
                }
            }
        }
        if let Some((_, u)) = best {
            return Some(u.to_string());
        }
    }
    img.value().attr("src").map(|s| s.to_string())
}

fn download_images(client: &Client, urls: &[Url], dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("creating dir {:?}", dir))?;
    for (idx, u) in urls.iter().enumerate() {
        let resp = client.get(u.clone())
            .header(ACCEPT, "image/avif,image/webp,image/*,*/*;q=0.8")
            .send()
            .with_context(|| format!("GET {}", u))?;
        ensure_success(&resp)?;
        let ctype = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let guessed = MimeGuess::from_ext(extension_from_mime(ctype))
            .first_or_octet_stream();

        let mut bytes = resp.bytes().context("reading image body")?.to_vec();

        // filename strategy
        let name = file_name_for(u, idx, guessed.essence_str());
        let path = dir.join(&name);

        let mut f = File::create(&path)
            .with_context(|| format!("creating file {:?}", path))?;
        f.write_all(&mut bytes)?;
        eprintln!("saved {:?}", path);
    }
    Ok(())
}

fn extension_from_mime(ctype: &str) -> &str {
    if ctype.contains("png") { "png" }
    else if ctype.contains("jpeg") || ctype.contains("jpg") { "jpg" }
    else if ctype.contains("webp") { "webp" }
    else if ctype.contains("gif") { "gif" }
    else if ctype.contains("svg") { "svg" }
    else if ctype.contains("avif") { "avif" }
    else { "bin" }
}

fn file_name_for(u: &Url, idx: usize, mime: &str) -> String {
    // prefer last path segment
    if let Some(seg) = u.path_segments().and_then(|mut s| s.next_back()) {
        let seg = seg.trim_matches(|c: char| c == '/' || c == '\\');
        if !seg.is_empty() && seg.len() < 64 {
            let mut name = seg.to_string();
            // ensure extension consistent with content-type if present
            if !name.contains('.') {
                let ext = match mime {
                    "image/png" => "png",
                    "image/jpeg" => "jpg",
                    "image/webp" => "webp",
                    "image/gif" => "gif",
                    "image/svg+xml" => "svg",
                    "image/avif" => "avif",
                    _ => "bin",
                };
                name.push('.');
                name.push_str(ext);
            }
            return name;
        }
    }
    // fallback deterministic name
    format!("img_{idx:04}.{}", match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/svg+xml" => "svg",
        "image/avif" => "avif",
        _ => "bin",
    })
}

fn default_ua() -> String {
    format!("Termora/0.1 (+https://github.com/makalin/termora)")
}
