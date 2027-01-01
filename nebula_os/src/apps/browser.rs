use crate::graphics::Framebuffer;
use crate::network;
use crate::vga::{Color, ColorCode, ScreenChar};
use crate::vga::{BUFFER_HEIGHT, BUFFER_WIDTH};
use crate::window_manager::wm::Window;
use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

const RESPONSE_LIMIT: usize = 4096;

pub struct BrowserState {
    url: String,
    url_edited: bool,
    page: String,
    links: Vec<String>,
    message: String,
    history: Vec<String>,
}

impl BrowserState {
    pub fn new() -> Self {
        Self {
            url: String::from("http://10.0.2.2/"),
            url_edited: false,
            page: String::new(),
            links: Vec::new(),
            message: String::from("Enter loads HTTP; use a hostname or IPv4 address."),
            history: Vec::new(),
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
            b'g' | b'G' if !self.url_edited => {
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

    pub fn handle_click(&mut self, window: &mut Window, column: usize, row: usize) {
        let content_row = row.saturating_sub(window.y_pos + 1);
        let content_column = column.saturating_sub(window.x_pos);
        if content_row == 0 {
            if content_column < 4 {
                self.go_back();
            } else if content_column < 7 {
                self.navigate();
            } else if content_column < 10 {
                self.url = String::from("http://10.0.2.2/");
                self.url_edited = false;
                self.navigate();
            } else if content_column >= window.width.saturating_sub(8) {
                self.navigate();
            } else {
                self.url.clear();
                self.url_edited = true;
                self.message = String::from("Type an http:// address and press Enter.");
            }
        } else if content_row == window.height.saturating_sub(2) && !self.links.is_empty() {
            let index = content_column.saturating_mul(self.links.len()) / window.width;
            if let Some(link) = self.links.get(index) {
                self.url = link.clone();
                self.url_edited = false;
                self.navigate();
            }
        }
        self.refresh(window);
    }

    pub fn draw(&self, framebuffer: &mut Framebuffer, window: &Window) {
        if !window.is_open || window.is_minimized {
            return;
        }

        let left = window.x_pos * framebuffer.width() / BUFFER_WIDTH;
        let right = (window.x_pos + window.width) * framebuffer.width() / BUFFER_WIDTH;
        let top = (window.y_pos + 1) * framebuffer.height() / BUFFER_HEIGHT;
        let bottom = (window.y_pos + window.height) * framebuffer.height() / BUFFER_HEIGHT;
        let width = right.saturating_sub(left);
        let height = bottom.saturating_sub(top);
        if width < 200 || height < 140 {
            return;
        }

        framebuffer.fill_rect(left, top, width, height, [13, 20, 35]);

        let toolbar_y = top + 8;
        let button_y = toolbar_y;
        draw_browser_button(framebuffer, left + 8, button_y, 28, 28, "<", [47, 66, 98]);
        draw_browser_button(framebuffer, left + 40, button_y, 28, 28, "R", [47, 66, 98]);
        draw_browser_button(framebuffer, left + 72, button_y, 28, 28, "H", [47, 66, 98]);

        let address_left = left + 108;
        let address_right = right.saturating_sub(64);
        let address_width = address_right.saturating_sub(address_left);
        framebuffer.fill_rect(address_left, toolbar_y, address_width, 28, [31, 42, 61]);
        framebuffer.fill_rect(address_left, toolbar_y, address_width, 1, [84, 106, 142]);
        let address_text = if self.url_edited && self.url.is_empty() {
            "Type an http:// address"
        } else {
            &self.url
        };
        let address_limit = address_width.saturating_sub(14) / 9;
        let address_text: String = address_text
            .chars()
            .rev()
            .take(address_limit)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        framebuffer.draw_text(
            address_left + 8,
            toolbar_y + 10,
            &address_text,
            if self.url_edited {
                [194, 210, 238]
            } else {
                [232, 239, 250]
            },
        );
        draw_browser_button(
            framebuffer,
            address_right + 6,
            button_y,
            50,
            28,
            "Go",
            [45, 119, 177],
        );

        let status_y = top + 44;
        let status: String = self
            .message
            .chars()
            .take(width.saturating_sub(20) / 9)
            .collect();
        framebuffer.draw_text(left + 10, status_y, &status, [157, 180, 213]);
        let footer_y = bottom.saturating_sub(34);
        let content_top = top + 66;
        let content_bottom = footer_y.saturating_sub(8);
        let content_height = content_bottom.saturating_sub(content_top);
        framebuffer.fill_rect(
            left + 8,
            content_top,
            width.saturating_sub(16),
            content_height,
            [245, 247, 251],
        );
        draw_wrapped_page(
            framebuffer,
            &self.page,
            left + 20,
            content_top + 14,
            width.saturating_sub(40),
            content_height.saturating_sub(24),
        );

        framebuffer.fill_rect(
            left + 8,
            footer_y,
            width.saturating_sub(16),
            26,
            [25, 35, 52],
        );
        if self.links.is_empty() {
            framebuffer.draw_text(left + 18, footer_y + 9, "No page links", [154, 173, 200]);
        } else {
            let links_width = width.saturating_sub(20);
            let chip_width = links_width / self.links.len();
            for (index, link) in self.links.iter().enumerate() {
                let chip_x = left + 10 + index * chip_width;
                framebuffer.fill_rect(
                    chip_x,
                    footer_y + 3,
                    chip_width.saturating_sub(3),
                    20,
                    [39, 57, 82],
                );
                let label = format!("{} {}", index + 1, link);
                let label: String = label
                    .chars()
                    .take(chip_width.saturating_sub(12) / 9)
                    .collect();
                framebuffer.draw_text(chip_x + 5, footer_y + 9, &label, [207, 222, 245]);
            }
        }
    }

    fn navigate(&mut self) {
        self.url_edited = false;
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
                    if self.history.last().map(String::as_str) != Some(self.url.as_str()) {
                        self.history.push(self.url.clone());
                    }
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

    fn go_back(&mut self) {
        if self.history.len() > 1 {
            self.history.pop();
            if let Some(previous) = self.history.last() {
                self.url = previous.clone();
                self.navigate();
            }
        } else {
            self.message = String::from("No earlier page in this session.");
        }
    }

    fn refresh(&self, window: &mut Window) {
        clear(window);
        write_line(window, 2, 0, "Graphical web browser", Color::LightCyan);
        write_line(
            window,
            2,
            1,
            "Click the address bar or press g, type an HTTP URL, then press Enter.",
            Color::Yellow,
        );
        write_line(window, 2, 2, &self.message, Color::LightGray);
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

fn draw_browser_button(
    framebuffer: &mut Framebuffer,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    label: &str,
    color: [u8; 3],
) {
    framebuffer.fill_rect(x, y, width, height, color);
    framebuffer.fill_rect(x, y, width, 1, [104, 128, 164]);
    framebuffer.fill_rect(x, y + height.saturating_sub(1), width, 1, [23, 34, 53]);
    let text_width = label.len() * 9;
    framebuffer.draw_text(
        x + width.saturating_sub(text_width) / 2,
        y + height.saturating_sub(8) / 2,
        label,
        [239, 245, 255],
    );
}

fn draw_wrapped_page(
    framebuffer: &mut Framebuffer,
    page: &str,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
) {
    let max_chars = (width / 9).max(1);
    let line_height = 18;
    let bottom = y.saturating_add(height);
    let mut line = String::new();
    let mut cursor_y = y;

    for paragraph in page.split('\n') {
        if cursor_y.saturating_add(line_height) > bottom {
            return;
        }
        if paragraph.is_empty() {
            if !line.is_empty() {
                framebuffer.draw_text(x, cursor_y, &line, [35, 45, 61]);
                line.clear();
            }
            cursor_y = cursor_y.saturating_add(line_height);
            continue;
        }

        for word in paragraph.split_whitespace() {
            if word.len() > max_chars {
                if !line.is_empty() {
                    framebuffer.draw_text(x, cursor_y, &line, [35, 45, 61]);
                    line.clear();
                    cursor_y = cursor_y.saturating_add(line_height);
                }
                for chunk in word.as_bytes().chunks(max_chars) {
                    if cursor_y.saturating_add(line_height) > bottom {
                        return;
                    }
                    if let Ok(text) = core::str::from_utf8(chunk) {
                        framebuffer.draw_text(x, cursor_y, text, [35, 45, 61]);
                    }
                    cursor_y = cursor_y.saturating_add(line_height);
                }
            } else {
                let separator = usize::from(!line.is_empty());
                if line.len() + separator + word.len() > max_chars {
                    framebuffer.draw_text(x, cursor_y, &line, [35, 45, 61]);
                    line.clear();
                    cursor_y = cursor_y.saturating_add(line_height);
                    if cursor_y.saturating_add(line_height) > bottom {
                        return;
                    }
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
        }
        if !line.is_empty() {
            framebuffer.draw_text(x, cursor_y, &line, [35, 45, 61]);
            line.clear();
            cursor_y = cursor_y.saturating_add(line_height);
        }
    }
}
