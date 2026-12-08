#![allow(unused)]

use crossterm::event::{self, Event as TermEvent, KeyCode, KeyEventKind, KeyModifiers};
use pulldown_cmark::{Alignment, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block as UiBlock, Borders, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};
use std::fs;

const TEXT_PATH: &str = "example.md";

struct Theme {
    title_color: Color,
    text_color: Color,
    bold_color: Color,
    code_fg_color: Color,
    code_bg_color: Color,
}

impl Theme {
    fn light() -> Self {
        Self {
            title_color: Color::Rgb(0, 95, 175),      // 深蓝色
            text_color: Color::Rgb(40, 40, 40),       // 深灰色（正文）
            bold_color: Color::Rgb(200, 0, 0),        // 深红色（加粗强调）
            code_fg_color: Color::Rgb(175, 0, 0),     // 深红/深褐
            code_bg_color: Color::Rgb(230, 230, 230), // 浅灰背景块
        }
    }

    fn tokyo_night() -> Self {
        Self {
            title_color: Color::Rgb(122, 162, 247),
            text_color: Color::Rgb(169, 177, 214),
            bold_color: Color::Rgb(125, 207, 255),
            code_fg_color: Color::Rgb(255, 158, 100),
            code_bg_color: Color::Rgb(36, 40, 59),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Pos {
    row: usize,
    col: usize,
}

#[derive(Clone, Copy, Debug)]
struct Selection {
    start: Pos,
    end: Pos,
}

impl Selection {
    fn normalized(self) -> (Pos, Pos) {
        if self.start <= self.end {
            (self.start, self.end)
        } else {
            (self.end, self.start)
        }
    }
}

struct Editor {
    lines: Vec<String>,
    row: usize,
    col: usize,
    selection: Option<Selection>,
}

impl Editor {
    fn new(text: String) -> Self {
        let lines: Vec<String> = text.split('\n').map(ToString::to_string).collect();
        let lines = if lines.is_empty() {
            vec![String::new()]
        } else {
            lines
        };

        Self {
            lines,
            row: 0,
            col: 0,
            selection: None,
        }
    }

    fn text(&self) -> String {
        self.lines.join("\n")
    }

    fn end_pos(&self) -> Pos {
        Pos {
            row: self.lines.len() - 1,
            col: self.lines.last().map(|line| line.chars().count()).unwrap_or(0),
        }
    }

    fn select_all(&mut self) {
        self.selection = Some(Selection {
            start: Pos { row: 0, col: 0 },
            end: self.end_pos(),
        });
    }

    fn clear_selection(&mut self) {
        self.selection = None;
    }

    fn selection_range_on_row(&self, row: usize) -> Option<(usize, usize)> {
        let (start, end) = self.selection?.normalized();
        if row < start.row || row > end.row {
            return None;
        }

        let line_len = self.lines[row].chars().count();
        let from = if row == start.row { start.col } else { 0 };
        let to = if row == end.row {
            end.col.min(line_len)
        } else {
            line_len
        };

        if from < to {
            Some((from, to))
        } else {
            None
        }
    }

    fn delete_selection(&mut self) -> bool {
        let Some(selection) = self.selection.take() else {
            return false;
        };

        let (start, end) = selection.normalized();
        if start == end {
            return false;
        }

        if start.row == end.row {
            let line = &mut self.lines[start.row];
            let from = Self::byte_index(line, start.col);
            let to = Self::byte_index(line, end.col);
            line.replace_range(from..to, "");
        } else {
            let tail = {
                let line = &mut self.lines[end.row];
                let index = Self::byte_index(line, end.col);
                line.split_off(index)
            };

            {
                let line = &mut self.lines[start.row];
                let index = Self::byte_index(line, start.col);
                line.truncate(index);
                line.push_str(&tail);
            }

            self.lines.drain(start.row + 1..=end.row);
        }

        self.row = start.row;
        self.col = start.col;
        true
    }

    fn line_len(&self) -> usize {
        self.lines[self.row].chars().count()
    }

    fn byte_index(line: &str, col: usize) -> usize {
        line.char_indices()
            .nth(col)
            .map(|(index, _)| index)
            .unwrap_or(line.len())
    }

    fn insert_str(&mut self, text: &str) {
        self.delete_selection();
        let line = &mut self.lines[self.row];
        let index = Self::byte_index(line, self.col);
        line.insert_str(index, text);
        self.col += text.chars().count();
    }

    fn insert_char(&mut self, ch: char) {
        self.insert_str(&ch.to_string());
    }

    fn split_line(&mut self) {
        self.delete_selection();
        let index = Self::byte_index(&self.lines[self.row], self.col);
        let rest = self.lines[self.row].split_off(index);
        self.row += 1;
        self.lines.insert(self.row, rest);
        self.col = 0;
    }

    fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }

        if self.col > 0 {
            let line = &mut self.lines[self.row];
            let end = Self::byte_index(line, self.col);
            if let Some((start, _)) = line[..end].char_indices().next_back() {
                line.remove(start);
                self.col -= 1;
            }
            return;
        }

        if self.row > 0 {
            let current = self.lines.remove(self.row);
            self.row -= 1;
            let previous = &mut self.lines[self.row];
            self.col = previous.chars().count();
            previous.push_str(&current);
        }
    }

    fn delete(&mut self) {
        if self.delete_selection() {
            return;
        }

        let len = self.line_len();

        if self.col < len {
            let line = &mut self.lines[self.row];
            let index = Self::byte_index(line, self.col);
            if line[index..].chars().next().is_some() {
                line.remove(index);
            }
            return;
        }

        if self.row + 1 < self.lines.len() {
            let next = self.lines.remove(self.row + 1);
            self.lines[self.row].push_str(&next);
        }
    }

    fn clamp_col(&mut self) {
        self.col = self.col.min(self.line_len());
    }

    fn handle_key(&mut self, code: KeyCode) {
        if matches!(
            code,
            KeyCode::Left
                | KeyCode::Right
                | KeyCode::Up
                | KeyCode::Down
                | KeyCode::Home
                | KeyCode::End
                | KeyCode::PageUp
                | KeyCode::PageDown
        ) {
            self.clear_selection();
        }

        match code {
            KeyCode::Char(ch) => self.insert_char(ch),
            KeyCode::Tab => self.insert_str("  "),
            KeyCode::Enter => self.split_line(),
            KeyCode::Backspace => self.backspace(),
            KeyCode::Delete => self.delete(),

            KeyCode::Left => {
                if self.col > 0 {
                    self.col -= 1;
                } else if self.row > 0 {
                    self.row -= 1;
                    self.col = self.line_len();
                }
            }

            KeyCode::Right => {
                if self.col < self.line_len() {
                    self.col += 1;
                } else if self.row + 1 < self.lines.len() {
                    self.row += 1;
                    self.col = 0;
                }
            }

            KeyCode::Up => {
                self.row = self.row.saturating_sub(1);
                self.clamp_col();
            }

            KeyCode::Down => {
                self.row = (self.row + 1).min(self.lines.len() - 1);
                self.clamp_col();
            }

            KeyCode::Home => self.col = 0,

            KeyCode::End => self.col = self.line_len(),

            KeyCode::PageUp => {
                self.row = self.row.saturating_sub(10);
                self.clamp_col();
            }

            KeyCode::PageDown => {
                self.row = (self.row + 10).min(self.lines.len() - 1);
                self.clamp_col();
            }

            _ => {}
        }
    }
}

#[derive(Clone, Copy)]
struct ListState {
    ordered: bool,
    index: u64,
}

struct TableState {
    alignments: Vec<Alignment>,
    header: Vec<String>,
    rows: Vec<Vec<String>>,
    in_head: bool,
    current_row: Vec<String>,
    current_cell: Vec<Span<'static>>,
}

struct MarkdownRenderer<'a> {
    colors: &'a Theme,
    lines: Vec<Line<'static>>,
    spans: Vec<Span<'static>>,
    lists: Vec<ListState>,
    blockquote_depth: usize,
    heading: Option<HeadingLevel>,
    is_strong: bool,
    is_italic: bool,
    is_strike: bool,
    is_in_code: bool,
    code_buf: String,
    prefix: String,
    prefix_used: bool,
    link_dest: Vec<String>,
    table: Option<TableState>,
}

impl<'a> MarkdownRenderer<'a> {
    fn new(colors: &'a Theme) -> Self {
        Self {
            colors,
            lines: Vec::new(),
            spans: Vec::new(),
            lists: Vec::new(),
            blockquote_depth: 0,
            heading: None,
            is_strong: false,
            is_italic: false,
            is_strike: false,
            is_in_code: false,
            code_buf: String::new(),
            prefix: String::new(),
            prefix_used: false,
            link_dest: Vec::new(),
            table: None,
        }
    }

    fn push_span(&mut self, span: Span<'static>) {
        if let Some(table) = &mut self.table {
            table.current_cell.push(span);
        } else {
            self.spans.push(span);
        }
    }

    fn text_style(&self) -> Style {
        let mut style = Style::default().fg(self.colors.text_color);
        if self.is_strong {
            style = style.add_modifier(Modifier::BOLD).fg(self.colors.bold_color);
        }
        if self.is_italic {
            style = style.add_modifier(Modifier::ITALIC);
        }
        if self.is_strike {
            style = style.add_modifier(Modifier::CROSSED_OUT);
        }
        style
    }

    fn flush_line(&mut self, style: Style) {
        if self.spans.is_empty() && self.prefix.is_empty() {
            return;
        }

        let mut spans = Vec::new();
        let mut prefix = String::new();

        if self.blockquote_depth > 0 {
            prefix.push_str(&"> ".repeat(self.blockquote_depth));
        }
        if !self.lists.is_empty() {
            prefix.push_str(&self.prefix);
        }

        if !prefix.is_empty() {
            spans.push(
                Span::raw(prefix)
                    .style(Style::default().fg(self.colors.title_color)),
            );
        }

        spans.append(&mut self.spans);
        self.lines.push(Line::from(spans).style(style));

        if !self.lists.is_empty() && !self.prefix.is_empty() {
            if !self.prefix_used {
                let width = Span::raw(self.prefix.as_str()).width();
                self.prefix = " ".repeat(width);
                self.prefix_used = true;
            }
        }
    }

    fn push_blank(&mut self) {
        if self.lists.is_empty() && self.blockquote_depth == 0 && self.table.is_none() {
            self.lines.push(Line::from(""));
        }
    }

    fn start_item(&mut self) {
        let depth = self.lists.len().saturating_sub(1);
        let Some(list) = self.lists.last_mut() else {
            return;
        };

        let indent = "  ".repeat(depth);
        let marker = if list.ordered {
            let number = list.index;
            list.index = list.index.saturating_add(1);
            format!("{number}. ")
        } else {
            "- ".to_string()
        };

        self.prefix = format!("{indent}{marker}");
        self.prefix_used = false;
    }

    fn table_text(&self) -> String {
        self.table
            .as_ref()
            .map(|table| {
                table
                    .current_cell
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .unwrap_or_default()
    }

    fn render_table(&mut self, table: &TableState) {
        let columns = table
            .header
            .len()
            .max(table.rows.iter().map(Vec::len).max().unwrap_or(0));
        if columns == 0 {
            return;
        }

        let mut widths = vec![3usize; columns];
        for row in std::iter::once(&table.header).chain(table.rows.iter()) {
            for (index, cell) in row.iter().enumerate() {
                widths[index] = widths[index].max(Span::raw(cell.as_str()).width());
            }
        }

        let border = |left: &str, middle: &str, right: &str| {
            let parts: Vec<String> = widths
                .iter()
                .map(|width| "─".repeat(width + 2))
                .collect();
            format!("{}{}{}", left, parts.join(middle), right)
        };

        let border_style = Style::default().fg(self.colors.title_color);
        self.lines
            .push(Line::from(border("┌", "┬", "┐")).style(border_style));
        self.lines.push(
            Line::from(format_row(&table.header, &widths, &table.alignments))
                .style(Style::default().fg(self.colors.text_color)),
        );
        self.lines
            .push(Line::from(border("├", "┼", "┤")).style(border_style));

        for row in &table.rows {
            self.lines.push(
                Line::from(format_row(row, &widths, &table.alignments))
                    .style(Style::default().fg(self.colors.text_color)),
            );
        }

        self.lines
            .push(Line::from(border("└", "┴", "┘")).style(border_style));
        self.lines.push(Line::from(""));
    }
}

fn format_row(row: &[String], widths: &[usize], alignments: &[Alignment]) -> String {
    let mut cells = Vec::with_capacity(widths.len());

    for index in 0..widths.len() {
        let text = row.get(index).map(String::as_str).unwrap_or("");
        let width = Span::raw(text).width();
        let padding = widths[index].saturating_sub(width);
        let alignment = alignments.get(index).copied().unwrap_or(Alignment::None);

        let padded = match alignment {
            Alignment::Right => format!("{}{}", " ".repeat(padding), text),
            Alignment::Center => {
                let left = padding / 2;
                let right = padding - left;
                format!("{}{}{}", " ".repeat(left), text, " ".repeat(right))
            }
            _ => format!("{}{}", text, " ".repeat(padding)),
        };

        cells.push(padded);
    }

    format!("│ {} │", cells.join(" │ "))
}

fn render_markdown(input: &str, colors: &Theme) -> Vec<Line<'static>> {
    let options = Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_TABLES;
    let parser = Parser::new_ext(input, options);
    let mut renderer = MarkdownRenderer::new(colors);

    for event in parser {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                renderer.heading = Some(level);
                renderer.spans.clear();
            }

            Event::End(TagEnd::Heading(_)) => {
                let style = Style::default()
                    .fg(colors.title_color)
                    .add_modifier(Modifier::BOLD);
                renderer.flush_line(style);
                renderer.heading = None;
                renderer.push_blank();
            }

            Event::Start(Tag::Paragraph) => {
                renderer.spans.clear();
            }

            Event::End(TagEnd::Paragraph) => {
                renderer.flush_line(Style::default().fg(colors.text_color));
                if renderer.lists.is_empty() {
                    renderer.push_blank();
                }
            }

            Event::Start(Tag::Strong) => renderer.is_strong = true,
            Event::End(TagEnd::Strong) => renderer.is_strong = false,

            Event::Start(Tag::Emphasis) => renderer.is_italic = true,
            Event::End(TagEnd::Emphasis) => renderer.is_italic = false,

            Event::Start(Tag::Strikethrough) => renderer.is_strike = true,
            Event::End(TagEnd::Strikethrough) => renderer.is_strike = false,

            Event::Start(Tag::CodeBlock(_)) => {
                renderer.is_in_code = true;
                renderer.code_buf.clear();
            }

            Event::End(TagEnd::CodeBlock) => {
                renderer.is_in_code = false;
                let style = Style::default()
                    .fg(colors.code_fg_color)
                    .bg(colors.code_bg_color);
                for line in std::mem::take(&mut renderer.code_buf).lines() {
                    renderer
                        .lines
                        .push(Line::from(line.to_string()).style(style));
                }
                renderer.push_blank();
            }

            Event::Start(Tag::List(first)) => {
                renderer.lists.push(ListState {
                    ordered: first.is_some(),
                    index: first.unwrap_or(1),
                });
            }

            Event::End(TagEnd::List(_)) => {
                renderer.lists.pop();
                if renderer.lists.is_empty() {
                    renderer.push_blank();
                }
            }

            Event::Start(Tag::Item) => renderer.start_item(),

            Event::End(TagEnd::Item) => {
                if !renderer.spans.is_empty() {
                    renderer.flush_line(Style::default().fg(colors.text_color));
                }
                renderer.prefix.clear();
                renderer.prefix_used = false;
            }

            Event::TaskListMarker(checked) => {
                let marker = if checked { "[x] " } else { "[ ] " };
                renderer.prefix.push_str(marker);
            }

            Event::Start(Tag::BlockQuote(_)) => {
                renderer.blockquote_depth += 1;
            }

            Event::End(TagEnd::BlockQuote(_)) => {
                renderer.blockquote_depth = renderer.blockquote_depth.saturating_sub(1);
                renderer.push_blank();
            }

            Event::Rule => {
                let style = Style::default().fg(colors.title_color);
                renderer
                    .lines
                    .push(Line::from("─".repeat(32)).style(style));
                renderer.push_blank();
            }

            Event::Start(Tag::Link { dest_url, .. }) => {
                let style = Style::default().fg(colors.title_color);
                renderer.push_span(Span::raw("[").style(style));
                renderer.link_dest.push(dest_url.to_string());
            }

            Event::End(TagEnd::Link) => {
                let style = Style::default().fg(colors.title_color);
                if let Some(dest) = renderer.link_dest.pop() {
                    renderer.push_span(Span::raw(format!("]({dest})")).style(style));
                }
            }

            Event::Start(Tag::Image { dest_url, .. }) => {
                let style = Style::default().fg(colors.title_color);
                renderer.push_span(Span::raw("![").style(style));
                renderer.link_dest.push(dest_url.to_string());
            }

            Event::End(TagEnd::Image) => {
                let style = Style::default().fg(colors.title_color);
                if let Some(dest) = renderer.link_dest.pop() {
                    renderer.push_span(Span::raw(format!("]({dest})")).style(style));
                }
            }

            Event::Start(Tag::Table(alignments)) => {
                renderer.table = Some(TableState {
                    alignments,
                    header: Vec::new(),
                    rows: Vec::new(),
                    in_head: false,
                    current_row: Vec::new(),
                    current_cell: Vec::new(),
                });
            }

            Event::Start(Tag::TableHead) => {
                if let Some(table) = &mut renderer.table {
                    table.in_head = true;
                    table.current_row.clear();
                }
            }

            Event::End(TagEnd::TableHead) => {
                if let Some(table) = &mut renderer.table {
                    table.header = std::mem::take(&mut table.current_row);
                    table.in_head = false;
                }
            }

            Event::Start(Tag::TableRow) => {
                if let Some(table) = &mut renderer.table {
                    table.current_row.clear();
                }
            }

            Event::End(TagEnd::TableRow) => {
                if let Some(table) = &mut renderer.table {
                    let row = std::mem::take(&mut table.current_row);
                    if table.in_head {
                        table.header = row;
                    } else {
                        table.rows.push(row);
                    }
                }
            }

            Event::Start(Tag::TableCell) => {
                if let Some(table) = &mut renderer.table {
                    table.current_cell.clear();
                }
            }

            Event::End(TagEnd::TableCell) => {
                if let Some(table) = &mut renderer.table {
                    let text = table
                        .current_cell
                        .iter()
                        .map(|span| span.content.as_ref())
                        .collect::<String>();
                    table.current_row.push(text);
                    table.current_cell.clear();
                }
            }

            Event::End(TagEnd::Table) => {
                if let Some(table) = renderer.table.take() {
                    renderer.render_table(&table);
                }
            }

            Event::Text(text) => {
                if renderer.is_in_code {
                    renderer.code_buf.push_str(&text);
                } else if renderer.table.is_some() {
                    renderer.push_span(Span::raw(text.to_string()).style(renderer.text_style()));
                } else {
                    renderer.push_span(Span::raw(text.to_string()).style(renderer.text_style()));
                }
            }

            Event::Code(text) => {
                let style = Style::default()
                    .fg(colors.code_fg_color)
                    .bg(colors.code_bg_color);
                renderer.push_span(Span::raw(text.to_string()).style(style));
            }

            Event::SoftBreak | Event::HardBreak => {
                if renderer.table.is_none() {
                    renderer.flush_line(Style::default().fg(colors.text_color));
                }
            }

            _ => {}
        }
    }

    renderer.lines
}

fn main() -> color_eyre::Result<()> {
    let colors = Theme::light();

    let markdown_bytes = match fs::read(TEXT_PATH) {
        Ok(b) => b,
        Err(_) => panic!("Failed to load {}", TEXT_PATH),
    };

    let markdown_input = match String::from_utf8(markdown_bytes) {
        Ok(s) => s,
        Err(_) => panic!("File is not UTF-8"),
    };

    let editor = Editor::new(markdown_input);

    color_eyre::install()?;
    ratatui::run(|terminal| app(terminal, editor, &colors))?;
    Ok(())
}

fn app(
    terminal: &mut DefaultTerminal,
    mut editor: Editor,
    colors: &Theme,
) -> std::io::Result<()> {
    let mut preview_scroll: u16 = 0;

    loop {
        let size = terminal.size()?;
        let chunks = horizontal_layout(size.into());

        let markdown = editor.text();
        let preview_lines = render_markdown(&markdown, colors);
        let preview = build_paragraph(preview_lines, colors);

        let preview_width = chunks[1].width.saturating_sub(2);
        let preview_height = chunks[1].height.saturating_sub(2);
        let max_preview_scroll = preview
            .line_count(preview_width)
            .saturating_sub(preview_height as usize)
            .min(u16::MAX as usize) as u16;
        preview_scroll = preview_scroll.min(max_preview_scroll);

        terminal.draw(|frame| {
            render(frame, &editor, &preview, colors, preview_scroll);
        })?;

        match event::read()? {
            TermEvent::Key(key) if key.kind == KeyEventKind::Press => {
                if key.modifiers.contains(KeyModifiers::CONTROL) {
                    let page = chunks[1].height.saturating_sub(2).max(1);

                    match key.code {
                        KeyCode::Char('c') => return Ok(()),

                        KeyCode::Char('a') => editor.select_all(),

                        KeyCode::Char('s') => {
                            fs::write(TEXT_PATH, editor.text())?;
                        }

                        KeyCode::Up => {
                            preview_scroll = preview_scroll.saturating_sub(1);
                        }

                        KeyCode::Down => {
                            preview_scroll = preview_scroll.saturating_add(1);
                        }

                        KeyCode::PageUp => {
                            preview_scroll = preview_scroll.saturating_sub(page);
                        }

                        KeyCode::PageDown => {
                            preview_scroll = preview_scroll.saturating_add(page);
                        }

                        KeyCode::Home => preview_scroll = 0,

                        KeyCode::End => preview_scroll = max_preview_scroll,

                        _ => {}
                    }

                    continue;
                }

                editor.handle_key(key.code);
            }

            _ => {}
        }
    }
}

fn horizontal_layout(area: Rect) -> Vec<Rect> {
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area)
        .to_vec()
}

fn render(
    frame: &mut Frame,
    editor: &Editor,
    preview: &Paragraph<'static>,
    colors: &Theme,
    preview_scroll: u16,
) {
    let chunks = horizontal_layout(frame.area());

    let editor_block = UiBlock::default()
        .borders(Borders::ALL)
        .title(" 编辑  Ctrl+A 全选  Ctrl+S 保存  Ctrl+C 退出 ")
        .border_style(Style::default().fg(colors.title_color));

    let editor_inner = editor_block.inner(chunks[0]);
    let editor_height = editor_inner.height.saturating_sub(1) as usize;
    let editor_y = editor
        .row
        .saturating_sub(editor_height)
        .min(u16::MAX as usize) as u16;

    let line = &editor.lines[editor.row];
    let before_cursor = &line[..Editor::byte_index(line, editor.col)];
    let cursor_width = Span::raw(before_cursor).width();
    let editor_x = cursor_width
        .saturating_sub(editor_inner.width.saturating_sub(1) as usize)
        .min(u16::MAX as usize) as u16;

    let editor_paragraph = Paragraph::new(Text::from(editor_lines(editor, colors)))
        .block(editor_block)
        .style(Style::default().fg(colors.text_color))
        .scroll((editor_y, editor_x));

    frame.render_widget(editor_paragraph, chunks[0]);

    let preview_block = UiBlock::default()
        .borders(Borders::ALL)
        .title(" 实时预览  Ctrl+↑/↓ 滚动 ")
        .border_style(Style::default().fg(colors.title_color));

    frame.render_widget(
        preview
            .clone()
            .block(preview_block)
            .scroll((preview_scroll, 0)),
        chunks[1],
    );
}

fn editor_lines(editor: &Editor, colors: &Theme) -> Vec<Line<'static>> {
    let mut lines = Vec::with_capacity(editor.lines.len());

    for (index, text) in editor.lines.iter().enumerate() {
        let chars: Vec<char> = text.chars().collect();
        let cursor = if index == editor.row {
            Some(editor.col.min(chars.len()))
        } else {
            None
        };
        let selection = editor.selection_range_on_row(index);

        let style_at = |pos: usize| {
            let mut style = Style::default().fg(colors.text_color);

            if let Some((from, to)) = selection {
                if pos >= from && pos < to {
                    style = Style::default().fg(Color::White).bg(colors.title_color);
                }
            }

            if cursor == Some(pos) {
                style = style.add_modifier(Modifier::REVERSED);
            }

            style
        };

        let mut spans = Vec::new();
        let mut buffer = String::new();
        let mut current_style = style_at(0);

        for (pos, ch) in chars.iter().enumerate() {
            let style = style_at(pos);
            if style != current_style && !buffer.is_empty() {
                spans.push(Span::raw(std::mem::take(&mut buffer)).style(current_style));
            }
            current_style = style;
            buffer.push(*ch);
        }

        if !buffer.is_empty() {
            spans.push(Span::raw(buffer).style(current_style));
        }

        if cursor == Some(chars.len()) {
            spans.push(
                Span::raw(" ")
                    .style(Style::default().fg(colors.text_color).add_modifier(Modifier::REVERSED)),
            );
        }

        lines.push(Line::from(spans).style(Style::default().fg(colors.text_color)));
    }

    lines
}

fn build_paragraph(lines: Vec<Line<'static>>, colors: &Theme) -> Paragraph<'static> {
    Paragraph::new(Text::from(lines))
        .style(Style::default().fg(colors.text_color))
        .wrap(Wrap { trim: true })
}
