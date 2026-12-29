//! `cargo xtask site`: renders the static website mitmora.com into `target/site`.
//!
//! The home pages live in `site/`; the guides are the same Markdown files that GitHub shows, so
//! there is only one text to maintain. Links and anchors between the pages are checked, as a
//! renamed heading would otherwise break them unnoticed.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use pulldown_cmark::{CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};
use serde_json::{Map, Value, json};

use crate::output;

const ORIGIN: &str = "https://mitmora.com";
const REPOSITORY: &str = "https://github.com/nomukii/Mitmora";

/// Files and folders served as they are: path in the repository and on the website.
const ASSETS: &[(&str, &str)] = &[
    ("site/static", ""),
    ("docs/images", "images/"),
    ("docs/checkout.har", "checkout.har"),
];

/// The demo of the home page shows the words, colours and plugins of the app itself.
const DEMO: &str = "site/static/demo";

struct Page {
    /// Path on the website, without the leading slash.
    path: &'static str,
    /// HTML fragment, or Markdown file to be shown with a table of contents.
    source: &'static str,
    language: Language,
    /// `None` takes the first heading of a guide.
    title: Option<&'static str>,
    description: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Language {
    Chinese,
    English,
}

impl Language {
    fn code(self) -> &'static str {
        match self {
            Self::Chinese => "zh",
            Self::English => "en",
        }
    }
}

const PAGES: &[Page] = &[
    Page {
        path: "",
        source: "site/index.html",
        language: Language::Chinese,
        title: Some("Mitmora - HTTP/HTTPS 抓包工具"),
        description: "HTTP/HTTPS 抓包工具，支持 Windows、macOS 和 Linux。可以查看、修改和重放请求，也能抓手机的流量。",
    },
    Page {
        path: "guide/",
        source: "docs/user-guide.md",
        language: Language::Chinese,
        title: None,
        description: "Mitmora 的安装和使用说明。",
    },
    Page {
        path: "en/",
        source: "site/en/index.html",
        language: Language::English,
        title: Some("Mitmora - HTTP/HTTPS debugging proxy"),
        description: "An HTTP/HTTPS debugging proxy for Windows, macOS and Linux. View, edit and replay requests from your computer or phone.",
    },
    Page {
        path: "en/walkthrough/",
        source: "docs/har-example.en.md",
        language: Language::English,
        title: None,
        description: "Try Mitmora with a sample HAR file.",
    },
    Page {
        path: NOT_FOUND,
        source: "site/404.html",
        language: Language::Chinese,
        title: Some("没有这个页面 - Mitmora"),
        description: "这个页面不存在。",
    },
];

const NOT_FOUND: &str = "404.html";

/// Renders the website with download links to the given release into `out`.
pub(crate) fn build(root: &Path, version: &str, out: &Path) -> Result<()> {
    let version = version.strip_prefix('v').unwrap_or(version);
    if out.exists() {
        fs::remove_dir_all(out).with_context(|| format!("failed to clear {}", out.display()))?;
    }
    let mut assets = BTreeSet::new();
    for (from, to) in ASSETS {
        serve(&root.join(from), to, out, &mut assets)?;
    }
    for language in [Language::Chinese, Language::English] {
        let data = demo_data(root, version, language).context("failed to collect the demo data")?;
        write(
            &out.join(format!("demo/data.{}.json", language.code())),
            &data,
        )?;
    }

    let mut pages = BTreeMap::new();
    for page in PAGES {
        let html = render(root, page, version)
            .with_context(|| format!("failed to render {}", page.source))?;
        write(&out.join(file_name(page.path)), &html)?;
        pages.insert(page.path, html);
    }
    check_links(&pages, &assets)?;
    write(&out.join("sitemap.xml"), &sitemap())?;
    write(
        &out.join("robots.txt"),
        &format!("User-agent: *\nAllow: /\nSitemap: {ORIGIN}/sitemap.xml\n"),
    )?;
    output::info(&format!(
        "site: {} pages for {version} in {}",
        pages.len(),
        out.display()
    ));
    Ok(())
}

fn render(root: &Path, page: &Page, version: &str) -> Result<String> {
    let source = read(&root.join(page.source))?;
    let (title, body) = if page.source.ends_with(".md") {
        let guide = Guide::render(root, page.source, &source)?;
        let title = format!("{} - Mitmora", guide.title);
        (title, guide.page(page))
    } else {
        (page.title.unwrap_or("Mitmora").to_owned(), source)
    };
    let layout = read(&root.join(format!("site/layout.{}.html", page.language.code())))?;
    let html = layout
        .replace("{{links}}", &head_links(page))
        .replace("{{title}}", &escape(&title))
        .replace("{{description}}", &escape(page.description))
        .replace("{{body}}", &body)
        .replace(
            "{{release}}",
            &format!("{REPOSITORY}/releases/download/v{version}"),
        )
        .replace("{{version}}", version);
    if let Some(at) = html.find("{{") {
        let rest: String = html[at..].chars().take(30).collect();
        // Guides may show template variables such as `{{name}}`; only pages of `site/` use them.
        if !page.source.ends_with(".md") {
            bail!("unknown placeholder at `{rest}`");
        }
    }
    Ok(html)
}

/// Copies a file, or the files of a folder, and records their addresses.
fn serve(from: &Path, to: &str, out: &Path, assets: &mut BTreeSet<String>) -> Result<()> {
    if !from.is_dir() {
        assets.insert(to.to_owned());
        return copy(from, &out.join(to));
    }
    for entry in fs::read_dir(from).with_context(|| format!("failed to list {}", from.display()))? {
        let entry = entry?;
        let mut to = format!("{to}{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            to.push('/');
        }
        serve(&entry.path(), &to, out, assets)?;
    }
    Ok(())
}

/// The messages the demo uses, the official plugins and the themes, as JSON.
fn demo_data(root: &Path, version: &str, language: Language) -> Result<String> {
    let locale = match language {
        Language::Chinese => "zh-CN",
        Language::English => "en",
    };
    let messages = messages(&read(
        &root.join(format!("crates/mitmora-ui/assets/locales/{locale}.ftl")),
    )?);
    let mut strings = BTreeMap::new();
    for entry in fs::read_dir(root.join(DEMO))? {
        let path = entry?.path();
        if path.extension().is_none_or(|extension| extension != "js") {
            continue;
        }
        let code = read(&path)?;
        for key in quoted(&code) {
            if let Some(message) = messages.get(key) {
                strings.insert(key.to_owned(), message.clone());
            } else if code.contains(&format!("t(\"{key}\"")) {
                bail!("{} uses the unknown message `{key}`", path.display());
            }
        }
    }

    let mut themes = Vec::new();
    for id in ["light", "dark"] {
        let file = format!("crates/mitmora-ui/assets/themes/{id}.json");
        themes.push(theme(&root.join(file), id, false)?);
    }
    let mut plugins = Vec::new();
    let mut folders: Vec<_> = fs::read_dir(root.join("plugins/official"))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()?;
    folders.sort();
    for folder in folders.iter().filter(|path| path.is_dir()) {
        let manifest: Value = serde_json::from_str(&read(&folder.join("plugin.json"))?)?;
        let text = |name: &str| manifest[name].as_str().unwrap_or_default();
        let id = text("id");
        let translation = folder.join(format!("locales/{locale}.ftl"));
        let translated = if translation.exists() {
            self::messages(&read(&translation)?)
        } else {
            BTreeMap::new()
        };
        let own = |kind: &str, name: &str| {
            let key = format!("plugin-{kind}-{}", id.replace('.', "-"));
            translated
                .get(&key)
                .cloned()
                .unwrap_or_else(|| text(name).to_owned())
        };
        plugins.push(json!({
            "id": id,
            "name": own("name", "name"),
            "description": own("desc", "description"),
            "version": text("version"),
        }));
        for entry in manifest["extensions"]["mitmora.theme"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let (Some(id), Some(file)) = (entry["id"].as_str(), entry["resource"].as_str()) else {
                bail!("{} has a theme without id or file", folder.display());
            };
            themes.push(theme(&folder.join(file), id, true)?);
        }
    }
    Ok(serde_json::to_string(&json!({
        "version": version,
        "strings": strings,
        "plugins": plugins,
        "themes": themes,
    }))?)
}

/// The single-line messages of a Fluent file.
fn messages(fluent: &str) -> BTreeMap<String, String> {
    fluent
        .lines()
        .filter(|line| line.starts_with(|c: char| c.is_ascii_alphabetic()))
        .filter_map(|line| line.split_once(" = "))
        .map(|(key, value)| (key.to_owned(), value.trim().to_owned()))
        .collect()
}

/// The string literals of a script that could be the key of a message.
fn quoted(code: &str) -> impl Iterator<Item = &str> {
    code.lines()
        .flat_map(|line| line.split('"').skip(1).step_by(2))
        .filter(|text| {
            text.contains('-')
                && text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
}

/// A theme file with its colours apart from the sizes, which the website has its own of.
fn theme(path: &Path, id: &str, plugin: bool) -> Result<Value> {
    let theme: Map<String, Value> = serde_json::from_str(&read(path)?)?;
    let colors: Map<_, _> = theme
        .iter()
        .filter(|(_, value)| value.as_str().is_some_and(|value| value.starts_with('#')))
        .map(|(name, value)| {
            // Names of the first theme format, which the app still reads.
            let name = match name.as_str() {
                "text_on_accent" => "on_accent",
                "switch_off" => "track_off",
                name => name,
            };
            (name.to_owned(), value.clone())
        })
        .collect();
    Ok(json!({
        "id": id,
        "name": theme.get("name"),
        "dark": theme.get("dark"),
        "plugin": plugin,
        "colors": colors,
    }))
}

/// Canonical address and, for the two home pages, the one in the other language.
fn head_links(page: &Page) -> String {
    if page.path == NOT_FOUND {
        return r#"<meta name="robots" content="noindex">"#.into();
    }
    let mut links = format!(r#"<link rel="canonical" href="{ORIGIN}/{}">"#, page.path);
    if matches!(page.path, "" | "en/") {
        let _ = write!(
            links,
            "\n<link rel=\"alternate\" hreflang=\"zh-CN\" href=\"{ORIGIN}/\">\
             \n<link rel=\"alternate\" hreflang=\"en\" href=\"{ORIGIN}/en/\">"
        );
    }
    links
}

fn sitemap() -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for page in PAGES.iter().filter(|page| page.path != NOT_FOUND) {
        let _ = writeln!(xml, "<url><loc>{ORIGIN}/{}</loc></url>", page.path);
    }
    xml.push_str("</urlset>\n");
    xml
}

/// A Markdown file as HTML, with what its table of contents needs.
struct Guide {
    title: String,
    html: String,
    sections: Vec<Section>,
}

struct Section {
    level: HeadingLevel,
    id: String,
    title: String,
}

impl Guide {
    fn render(root: &Path, source: &str, markdown: &str) -> Result<Self> {
        let mut title = String::new();
        let mut sections = Vec::new();
        let mut events = Vec::new();
        let mut parser = Parser::new_ext(markdown, Options::ENABLE_TABLES);
        while let Some(event) = parser.next() {
            match event {
                Event::Start(Tag::Heading { level, .. }) => {
                    let inner: Vec<_> = parser
                        .by_ref()
                        .take_while(|event| !matches!(event, Event::End(TagEnd::Heading(_))))
                        .collect();
                    let text = plain_text(&inner);
                    if level == HeadingLevel::H1 {
                        events.push(raw("<h1>".into()));
                        events.extend(inner);
                        title = text;
                    } else {
                        let id = anchor(&text);
                        if sections.iter().any(|other: &Section| other.id == id) {
                            bail!("two headings share the anchor `{id}`");
                        }
                        events.push(raw(format!(
                            "<{level} id=\"{0}\"><a href=\"#{0}\">",
                            escape(&id)
                        )));
                        events.extend(inner);
                        events.push(raw("</a>".into()));
                        sections.push(Section {
                            level,
                            id,
                            title: text,
                        });
                    }
                    events.push(raw(format!("</{level}>\n")));
                }
                Event::Start(Tag::Image { dest_url, .. }) => {
                    let inner: Vec<_> = parser
                        .by_ref()
                        .take_while(|event| !matches!(event, Event::End(TagEnd::Image)))
                        .collect();
                    let file = resolve(source, &dest_url);
                    let (width, height) = png_size(&root.join(&file))?;
                    events.push(raw(format!(
                        "<img src=\"{}\" width=\"{width}\" height=\"{height}\" loading=\"lazy\" alt=\"{}\">",
                        address(root, source, &dest_url)?,
                        escape(&plain_text(&inner)),
                    )));
                }
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    title,
                    id,
                }) => events.push(Event::Start(Tag::Link {
                    link_type,
                    dest_url: address(root, source, &dest_url)?.into(),
                    title,
                    id,
                })),
                other => events.push(other),
            }
        }
        if title.is_empty() {
            bail!("the file has no main heading");
        }
        let mut rendered = String::new();
        html::push_html(&mut rendered, events.into_iter());
        Ok(Self {
            title,
            html: rendered,
            sections,
        })
    }

    fn page(&self, page: &Page) -> String {
        let (contents, edit) = match page.language {
            Language::Chinese => ("目录", "在 GitHub 上修改这一页"),
            Language::English => ("Contents", "Edit this page on GitHub"),
        };
        let class = if self.sections.is_empty() {
            ""
        } else {
            " class=\"guide\""
        };
        let mut html = format!("<main id=\"main\"{class}>\n");
        if !self.sections.is_empty() {
            let _ = writeln!(
                html,
                "<details class=\"contents\" open><summary>{contents}</summary>\n<ul>"
            );
            for section in &self.sections {
                let class = if section.level == HeadingLevel::H2 {
                    ""
                } else {
                    " class=\"sub\""
                };
                let _ = writeln!(
                    html,
                    "<li{class}><a href=\"#{}\">{}</a></li>",
                    escape(&section.id),
                    escape(&section.title)
                );
            }
            html.push_str("</ul></details>\n");
        }
        let _ = write!(
            html,
            "<article class=\"prose\">\n{}<p class=\"edit\"><a href=\"{REPOSITORY}/edit/main/{}\">{edit}</a></p>\n</article>\n</main>",
            self.html, page.source
        );
        html
    }
}

fn raw(html: String) -> Event<'static> {
    Event::InlineHtml(CowStr::from(html))
}

fn plain_text(events: &[Event<'_>]) -> String {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Text(text) | Event::Code(text) => Some(text.as_ref()),
            _ => None,
        })
        .collect()
}

/// The anchor GitHub gives a heading, so that links work there and on the website.
fn anchor(heading: &str) -> String {
    heading
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            _ if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect()
}

/// Where a link of a Markdown file leads on the website. Files that are not part of it are shown
/// on GitHub.
fn address(root: &Path, source: &str, link: &str) -> Result<String> {
    if link.starts_with('#') || link.contains("://") || link.starts_with("mailto:") {
        return Ok(link.to_owned());
    }
    let (file, fragment) = link
        .split_once('#')
        .map_or((link, String::new()), |(file, id)| (file, format!("#{id}")));
    let file = resolve(source, file);
    if !root.join(&file).exists() {
        bail!("link to missing file `{link}`");
    }
    if let Some(page) = PAGES.iter().find(|page| page.source == file) {
        return Ok(format!("/{}{fragment}", page.path));
    }
    for (from, to) in ASSETS {
        if let Some(rest) = file.strip_prefix(from) {
            return Ok(format!("/{to}{}", rest.trim_start_matches('/')));
        }
    }
    Ok(format!("{REPOSITORY}/blob/main/{file}{fragment}"))
}

/// Path in the repository of a link relative to `source`.
fn resolve(source: &str, link: &str) -> String {
    let mut path = PathBuf::from(source);
    path.pop();
    for part in Path::new(link).components() {
        match part {
            Component::ParentDir => {
                path.pop();
            }
            Component::Normal(name) => path.push(name),
            _ => {}
        }
    }
    path.to_string_lossy().replace('\\', "/")
}

/// Width and height from the header of a PNG file; browsers reserve the space with them.
fn png_size(path: &Path) -> Result<(u32, u32)> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    let field = |at: usize| {
        let bytes = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes))
    };
    match (bytes.starts_with(b"\x89PNG"), field(16), field(20)) {
        (true, Some(width), Some(height)) => Ok((width, height)),
        _ => bail!("{} is not a PNG image", path.display()),
    }
}

/// Fails if a link within the website leads nowhere.
fn check_links(pages: &BTreeMap<&str, String>, assets: &BTreeSet<String>) -> Result<()> {
    let mut broken = Vec::new();
    for (path, html) in pages {
        for link in ["href=\"", "src=\""]
            .iter()
            .flat_map(|attribute| html.split(attribute).skip(1))
            .filter_map(|rest| rest.split('"').next())
        {
            let target = decode(link);
            let (file, id) = target.split_once('#').unwrap_or((&target, ""));
            let file = match file.strip_prefix('/') {
                Some(file) => file,
                None if file.is_empty() => path,
                None if file.contains("://") => continue,
                None => {
                    broken.push(format!("/{path}: `{link}` must start with a slash"));
                    continue;
                }
            };
            let found = match pages.get(file) {
                Some(page) => id.is_empty() || page.contains(&format!("id=\"{id}\"")),
                None => id.is_empty() && assets.contains(file),
            };
            if !found {
                broken.push(format!("/{path}: `{target}` does not exist"));
            }
        }
    }
    if !broken.is_empty() {
        bail!("broken links:\n{}", broken.join("\n"));
    }
    Ok(())
}

/// Undoes the percent-encoding of non-ASCII anchors.
fn decode(link: &str) -> String {
    let mut bytes = Vec::with_capacity(link.len());
    let mut rest = link.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        let escaped = (first == b'%')
            .then(|| std::str::from_utf8(tail.get(..2)?).ok())
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        bytes.push(escaped.unwrap_or(first));
        rest = if escaped.is_some() { &tail[2..] } else { tail };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

fn file_name(path: &str) -> String {
    if path.is_empty() || path.ends_with('/') {
        format!("{path}index.html")
    } else {
        path.to_owned()
    }
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))
}

fn write(path: &Path, content: &str) -> Result<()> {
    create_parent(path)?;
    fs::write(path, content).with_context(|| format!("failed to write {}", path.display()))
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    create_parent(to)?;
    fs::copy(from, to).with_context(|| format!("failed to copy {}", from.display()))?;
    Ok(())
}

fn create_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Also covers every link and anchor of the real pages.
    #[test]
    fn the_website_builds_without_broken_links() {
        let out = tempfile::tempdir().unwrap();
        let out = out.path().join("site");
        build(&crate::workspace_root(), "v9.8.7", &out).unwrap();
        let home = fs::read_to_string(out.join("index.html")).unwrap();
        assert!(home.contains("/releases/download/v9.8.7/Mitmora_9.8.7_x64-setup.exe\""));
        let guide = fs::read_to_string(out.join("guide/index.html")).unwrap();
        assert!(guide.contains("<h2 id=\"mcp-接入\">"));
        assert!(guide.contains("src=\"/images/filter-zh.png\" width=\"1360\" height=\"760\""));
        assert!(guide.contains("/blob/main/plugins/sdk/mitmora-plugin.d.ts\""));
    }

    #[test]
    fn anchors_are_those_of_github() {
        assert_eq!(
            anchor("离线练习 · 对比两次支付请求"),
            "离线练习--对比两次支付请求"
        );
        assert_eq!(
            anchor("只抓指定的本机软件（Windows x64）"),
            "只抓指定的本机软件windows-x64"
        );
    }

    #[test]
    fn broken_links_are_reported() {
        let page = |html: &str| BTreeMap::from([("guide/", html.to_owned())]);
        let assets = BTreeSet::from(["style.css".to_owned()]);
        let good = "<h2 id=\"抓包\"><a href=\"#%E6%8A%93%E5%8C%85\"><a href=\"/style.css\">";
        check_links(&page(good), &assets).unwrap();
        for bad in ["#missing", "/missing", "/guide/#missing", "relative.png"] {
            let html = format!("<a href=\"{bad}\">");
            assert!(check_links(&page(&html), &assets).is_err(), "{bad}");
        }
    }
}
