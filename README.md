# Termora

Ultra-fast, text-first terminal web fetcher for macOS and Linux.  
Extract readable text from webpages in milliseconds, with optional image URL discovery and downloading.  

> **Focus**: minimal, low-level, and fast — perfect for terminal-based scraping, research, or quick content extraction.

---

## ✨ Features

- **Text-first**: Extracts human-readable content with minimal boilerplate.
- **Image support**: List and optionally download images (`--images`, `--download`).
- **Low overhead**: Blocking client with gzip/brotli/deflate compression.
- **Smart parsing**: Detects `<main>`, `<article>`, and other content-rich elements.
- **Terminal-native**: Pipe output directly into other CLI tools.

---

## 🚀 Installation

```bash
git clone https://github.com/makalin/termora.git
cd termora
cargo build --release
````

Binary will be at:

```
target/release/termora
```

---

## 📖 Usage

```bash
# Extract readable text
termora https://example.com

# Extract text and list image URLs
termora https://example.com --images

# Only list image URLs
termora https://example.com --images --no-text

# Download all images into ./imgs
termora https://example.com --images --download imgs

# Save text into a file
termora https://example.com --out page.txt
```

---

## ⚙️ Options

| Flag                | Description                           |
| ------------------- | ------------------------------------- |
| `--images`          | Also list image URLs                  |
| `--no-text`         | Suppress text output                  |
| `--download <dir>`  | Download images into directory        |
| `--timeout <sec>`   | Set request timeout (default: 15s)    |
| `--user-agent <ua>` | Custom User-Agent header              |
| `--max-images <n>`  | Limit number of images processed      |
| `--out <file>`      | Save text into file instead of stdout |

---

## 🛠 Example Workflows

* Save article text to `fzf` for quick searching:

  ```bash
  termora https://news.ycombinator.com | fzf
  ```

* Fetch and download only the first 10 images:

  ```bash
  termora https://unsplash.com --images --max-images 10 --download imgs
  ```

* Combine with `grep` to find keywords:

  ```bash
  termora https://example.com | grep "climate"
  ```

---

## 📦 Roadmap

* [ ] Support streaming output for very large pages
* [ ] Add CSS selector query mode (`--select "p.title"`)
* [ ] Add headless mode for JS-rendered pages (optional, via feature flag)

---

## 📜 License

MIT © [makalin](https://github.com/makalin)
