use crate::network;
use crate::vga::{Color, ColorCode, ScreenChar};
use crate::window_manager::wm::Window;
use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const RESPONSE_LIMIT: usize = 4096;
const CONTENT_START_ROW: usize = 5;

pub struct BrowserState {
    url: String,
    url_edited: bool,
    page: String,
    links: Vec<String>,
    message: String,
}

impl BrowserState {
    pub fn new() -> Self {
        Self {
            url: String::from("http://10.0.2.2/"),
            url_edited: false,
            page: String::new(),
            links: Vec::new(),
            message: String::from("Enter loads HTTP; use a hostname or IPv4 address."),
        }
    }

    pub fn create_window(&mut self) -> Window {
        let mut window = Window::new("Browser".to_owned(), 2, 2, 76, 22);
        self.refresh(&mut window);
        window
    }

    pub fn handle_key(&mut self, window: &mut Window, key: u8) {
        match key {
            b'\n' => self.navigate(),
            0x08 | 0x7F => {
                if !self.url_edited {
                    self.url.clear();
                    self.url_edited = true;
                }
                self.url.pop();
            }
            0x1B => {
                self.url = String::from("http://10.0.2.2/");
                self.url_edited = false;
                self.page.clear();
                self.links.clear();
                self.message = String::from("URL reset.");
            }
            b'1'..=b'9' if !self.url_edited && !self.links.is_empty() => {
                let index = usize::from(key - b'1');
                if let Some(link) = self.links.get(index) {
                    self.url = resolve_relative(&self.url, link);
                    self.url_edited = false;
                    self.navigate();
                }
            }
            b'g' | b'G' => {
                self.url.clear();
                self.url_edited = true;
            }
            character if character.is_ascii_graphic() || character == b' ' => {
                if !self.url_edited {
                    self.url.clear();
                    self.url_edited = true;
                }
                if self.url.len() < 240 {
                    self.url.push(character as char);
                }
            }
            _ => {}
        }
        self.refresh(window);
    }

    fn navigate(&mut self) {
        for redirect in 0..=3 {
            let parsed = match parse_url(&self.url) {
                Ok(parsed) => parsed,
                Err(error) => {
                    self.page.clear();
                    self.links.clear();
                    self.message = String::from(error);
                    return;
                }
            };
            let mut response = alloc::vec![0; RESPONSE_LIMIT];
            match network::http_get_host(parsed.0, parsed.1, &parsed.2, &mut response) {
                Ok(length) => {
                    let response = &response[..length];
                    let body_offset = response
                        .windows(4)
                        .position(|bytes| bytes == b"\r\n\r\n")
                        .map_or(0, |offset| offset + 4);
                    let headers = &response[..body_offset.min(response.len())];
                    if let Some(location) = redirect_location(headers) {
                        if redirect == 3 {
                            self.message = String::from("Too many HTTP redirects.");
                            self.page.clear();
                            self.links.clear();
                            return;
                        }
                        self.url = resolve_relative(&self.url, location);
                        continue;
                    }
                    (self.page, self.links) = html_to_text(&response[body_offset..], &self.url);
                    self.message = String::from_utf8_lossy(headers)
                        .lines()
                        .next()
                        .unwrap_or("HTTP response received")
                        .to_owned();
                    return;
                }
                Err(error) => {
                    self.page.clear();
                    self.links.clear();
                    self.message = format!("Load failed: {}", error);
                    return;
                }
            }
        }
    }

    fn refresh(&self, window: &mut Window) {
        clear(window);
        write_line(window, 2, 0, "URL:", Color::LightCyan);
        write_line(window, 7, 0, &self.url, Color::White);
        write_line(
            window,
            2,
            1,
            "HTTP over virtio-net | Enter: Go | g: edit URL | 1-9: links",
            Color::Yellow,
        );
        if let Some(status) = network::status() {
            write_line(
                window,
                2,
                2,
                &format!(
                    "NIC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x} TX {} RX {}",
                    status.mac_address[0],
                    status.mac_address[1],
                    status.mac_address[2],
                    status.mac_address[3],
                    status.mac_address[4],
                    status.mac_address[5],
                    status.transmitted_packets,
                    status.received_packets,
                ),
                Color::LightGray,
            );
        } else {
            write_line(
                window,
                2,
                2,
                "No supported virtio network device.",
                Color::LightRed,
            );
        }
        write_line(window, 2, 3, &self.message, Color::LightGray);
        render_page(window, &self.page, &self.links);
        window.needs_redraw = true;
    }
}

fn parse_url(url: &str) -> Result<(&str, u16, String), &'static str> {
    let url = if let Some(url) = url.strip_prefix("http://") {
        url
    } else if url.starts_with("https://") {
        return Err("HTTPS/TLS is not supported yet.");
    } else {
        return Err("Use an http:// URL.");
    };
    let authority_end = url.find(['/', '?', '#']).unwrap_or(url.len());
    let authority = &url[..authority_end];
    if authority.is_empty() {
        return Err("URL host is missing");
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !host.contains(']') => (
            host,
            port.parse::<u16>().map_err(|_| "URL port is invalid")?,
        ),
        _ => (authority, 80),
    };
    let suffix = &url[authority_end..];
    let path = if suffix.is_empty() {
        String::from("/")
    } else if suffix.starts_with('?') {
        alloc::format!("/{}", suffix)
    } else if suffix.starts_with('#') {
        String::from("/")
    } else {
        String::from(suffix.split('#').next().unwrap_or("/"))
    };
    Ok((host, port, path))
}

fn redirect_location(headers: &[u8]) -> Option<&str> {
    let headers = core::str::from_utf8(headers).ok()?;
    let status = headers.lines().next()?;
    if !(status.contains(" 301 ")
        || status.contains(" 302 ")
        || status.contains(" 303 ")
        || status.contains(" 307 ")
        || status.contains(" 308 "))
    {
        return None;
    }
    headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("location")
            .then(|| value.trim())
            .filter(|value| !value.is_empty())
    })
}

fn resolve_relative(base: &str, location: &str) -> String {
    if location.starts_with("http://") || location.starts_with("https://") {
        return String::from(location);
    }
    let base = base.split(['?', '#']).next().unwrap_or(base);
    let scheme_end = base.find("://").map_or(0, |index| index + 3);
    let authority_end = base[scheme_end..]
        .find('/')
        .map_or(base.len(), |index| scheme_end + index);
    if location.starts_with("//") {
        return alloc::format!("http:{}", location);
    }
    if location.starts_with('/') {
        return alloc::format!("{}{}", &base[..authority_end], location);
    }
    let path_end = base.rfind('/').filter(|index| *index >= authority_end);
    let directory_end = path_end.map_or(authority_end, |index| index + 1);
    alloc::format!("{}{}", &base[..directory_end], location)
}

fn html_to_text(bytes: &[u8], base_url: &str) -> (String, Vec<String>) {
    let mut text = String::new();
    let mut links = Vec::new();
    let source = String::from_utf8_lossy(bytes);
    let mut tag_buffer = String::new();
    let mut in_tag = false;
    let mut skipped_tag: Option<&str> = None;
    let mut hidden_depth = 0usize;
    let mut active_link = None;
    for character in source.chars() {
        match character {
            '<' => {
                in_tag = true;
                tag_buffer.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                let tag = tag_buffer.trim();
                let closing = tag.starts_with('/');
                let tag = tag.trim_start_matches('/').trim_start();
                let name = tag
                    .split(|character: char| character.is_ascii_whitespace() || character == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if closing && skipped_tag == Some(name.as_str()) {
                    skipped_tag = None;
                } else if skipped_tag.is_none() && hidden_depth > 0 {
                    if closing {
                        hidden_depth -= 1;
                    } else if !is_void_element(&name) {
                        hidden_depth += 1;
                    }
                } else if skipped_tag.is_none() {
                    if !closing && (name == "script" || name == "style") {
                        skipped_tag = Some(if name == "script" { "script" } else { "style" });
                    } else if !closing
                        && html_attribute(tag, "style").is_some_and(|style| {
                            style
                                .bytes()
                                .filter(|byte| !byte.is_ascii_whitespace())
                                .map(|byte| byte.to_ascii_lowercase())
                                .collect::<Vec<_>>()
                                .windows(12)
                                .any(|part| part == b"display:none")
                        })
                    {
                        if !is_void_element(&name) {
                            hidden_depth = 1;
                        }
                    } else if name == "a" && !closing {
                        if let Some(href) = html_attribute(tag, "href") {
                            if links.len() < 9 {
                                links.push(resolve_relative(base_url, &decode_entities(href)));
                                active_link = Some(links.len());
                            }
                        }
                    } else if name == "a" && closing {
                        if let Some(link) = active_link.take() {
                            push_text(&mut text, &alloc::format!("[{}]", link));
                        }
                    } else if name == "img" && !closing {
                        if let Some(alt) = html_attribute(tag, "alt") {
                            push_text(&mut text, &alloc::format!("[image: {}]", alt));
                        }
                    } else if matches!(
                        name.as_str(),
                        "br" | "hr" | "p" | "div" | "li" | "h1" | "h2" | "h3" | "tr"
                    ) {
                        if !text.ends_with('\n') {
                            text.push('\n');
                        }
                        if name == "li" && !closing {
                            text.push_str("* ");
                        }
                    }
                }
            }
            _ if in_tag => tag_buffer.push(character),
            _ if skipped_tag.is_some() => {}
            _ if hidden_depth > 0 => {}
            character => push_text(&mut text, &character.to_string()),
        }
    }
    (text, links)
}

fn is_void_element(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn html_attribute<'a>(tag: &'a str, attribute: &str) -> Option<&'a str> {
    let bytes = tag.as_bytes();
    let mut offset = 0;
    while offset < bytes.len() {
        while offset < bytes.len() && bytes[offset].is_ascii_whitespace() {
            offset += 1;
        }
        let start = offset;
        while offset < bytes.len()
            && (bytes[offset].is_ascii_alphanumeric() || bytes[offset] == b'-')
        {
            offset += 1;
        }
        if start == offset {
            offset += 1;
            continue;
        }
        let name = &tag[start..offset];
        while offset < bytes.len() && bytes[offset].is_ascii_whitespace() {
            offset += 1;
        }
        if offset >= bytes.len() || bytes[offset] != b'=' {
            continue;
        }
        offset += 1;
        while offset < bytes.len() && bytes[offset].is_ascii_whitespace() {
            offset += 1;
        }
        let value_start;
        let value_end;
        if offset < bytes.len() && matches!(bytes[offset], b'\'' | b'"') {
            let quote = bytes[offset];
            offset += 1;
            value_start = offset;
            while offset < bytes.len() && bytes[offset] != quote {
                offset += 1;
            }
            value_end = offset;
            offset = offset.saturating_add(1);
        } else {
            value_start = offset;
            while offset < bytes.len()
                && !bytes[offset].is_ascii_whitespace()
                && bytes[offset] != b'>'
            {
                offset += 1;
            }
            value_end = offset;
        }
        if name.eq_ignore_ascii_case(attribute) {
            return tag.get(value_start..value_end);
        }
    }
    None
}

fn push_text(output: &mut String, value: &str) {
    for character in value.chars() {
        if character.is_ascii_whitespace() {
            if !output.ends_with(' ') && !output.ends_with('\n') {
                output.push(' ');
            }
        } else if character.is_ascii() {
            output.push(character);
        }
    }
}

fn decode_entities(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn render_page(window: &mut Window, page: &str, links: &[String]) {
    let right_edge = window.width.saturating_sub(2);
    let height = window.contents.len().saturating_sub(CONTENT_START_ROW);
    let mut row = CONTENT_START_ROW;
    let mut column = 2;
    for paragraph in page.split('\n') {
        if paragraph.is_empty() {
            row += 1;
            column = 2;
            continue;
        }
        for word in paragraph.split_whitespace() {
            if column > 2 && column + word.len() + 1 > right_edge {
                row += 1;
                column = 2;
            }
            if row >= CONTENT_START_ROW + height {
                break;
            }
            if column > 2 {
                write_line(window, column, row, " ", Color::White);
                column += 1;
            }
            let mut remaining = word;
            while !remaining.is_empty() && row < CONTENT_START_ROW + height {
                let available = right_edge.saturating_sub(column);
                if available == 0 {
                    row += 1;
                    column = 2;
                    continue;
                }
                let count = remaining.len().min(available);
                let (line, rest) = remaining.split_at(count);
                write_line(window, column, row, line, Color::White);
                column += line.len();
                remaining = rest;
                if !remaining.is_empty() {
                    row += 1;
                    column = 2;
                }
            }
        }
    }
    if !links.is_empty() {
        row = row.min(window.contents.len().saturating_sub(1));
        if row < CONTENT_START_ROW + height {
            write_line(window, 2, row, "Links: press 1-9 to open", Color::LightCyan);
            row += 1;
        }
        for (index, link) in links.iter().enumerate() {
            if row >= CONTENT_START_ROW + height || index == 9 {
                break;
            }
            write_line(
                window,
                2,
                row,
                &alloc::format!("{}: {}", index + 1, link),
                Color::Yellow,
            );
            row += 1;
        }
    }
}

fn clear(window: &mut Window) {
    for row in &mut window.contents {
        row.fill(ScreenChar::new(
            b' ',
            ColorCode::new(Color::White, Color::Black),
        ));
    }
}

fn write_line(window: &mut Window, column: usize, row: usize, text: &str, color: Color) {
    if let Some(line) = window.contents.get_mut(row) {
        for (offset, character) in text
            .bytes()
            .take(window.width.saturating_sub(column))
            .enumerate()
        {
            line[column + offset] = ScreenChar::new(character, ColorCode::new(color, Color::Black));
        }
    }
}
