use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use plcpak_core::cancel::{CancelToken, Cancelled};
use plcpak_core::compress::Format;
use plcpak_core::events::{Progress, Sink};
use plcpak_core::paths::AppPaths;
use plcpak_core::pipeline::{Engine, Options, PathResult, item_label};
use plcpak_core::scan::{MatchKind, ScanItem, ScanReport};
use plcpak_core::version::tui_display_name;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Gauge, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};

use crate::banner;
use crate::input::parse_dropped;

enum Msg {
    Log(String),
    Progress(Progress),
    Confirm(String, Sender<bool>),
    RunDone(Box<Engine>, i32, Vec<PathResult>),
    PreviewDone(Box<Engine>, PathBuf, Result<ScanReport, Cancelled>),
}

struct ChannelSink(Sender<Msg>);

impl Sink for ChannelSink {
    fn log(&self, line: &str) {
        let _ = self.0.send(Msg::Log(line.to_string()));
    }
    fn progress(&self, progress: Progress) {
        let _ = self.0.send(Msg::Progress(progress));
    }
}

enum Screen {
    Main,
    Running,
    Confirm(String, Sender<bool>),
    Preview(String, Vec<String>),
    Config,
}

struct PreviewState {
    path: PathBuf,
    items: Vec<ScanItem>,
}

const CONFIG_FIELDS: [&str; 7] = [
    "分卷大小（MB）",
    "广告确认阈值",
    "扫描超时（秒）",
    "压缩线程（0=自动）",
    "哈希上限（MB，0=不限）",
    "使用回收站",
    "压缩预设",
];

struct App {
    engine: Option<Box<Engine>>,
    queue: Vec<PathBuf>,
    selected: usize,
    input: String,
    format: Format,
    notice: Option<(String, bool)>,
    screen: Screen,
    logs: Vec<String>,
    progress: Option<Progress>,
    cancel: CancelToken,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    config_cursor: usize,
    editing: Option<String>,
    preview: Option<PreviewState>,
    quit: bool,
}

pub fn run() -> i32 {
    let engine = Engine::open(AppPaths::for_tool_executable());
    let (tx, rx) = mpsc::channel();
    let mut app = App {
        engine: Some(Box::new(engine)),
        queue: Vec::new(),
        selected: 0,
        input: String::new(),
        format: Format::SevenZ,
        notice: None,
        screen: Screen::Main,
        logs: Vec::new(),
        progress: None,
        cancel: CancelToken::new(),
        tx,
        rx,
        config_cursor: 0,
        editing: None,
        preview: None,
        quit: false,
    };
    let mut terminal = ratatui::init();
    let _ = execute!(io::stdout(), EnableBracketedPaste);
    let result = main_loop(&mut terminal, &mut app);
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("致命错误: {e}");
            1
        }
    }
}

fn main_loop(terminal: &mut DefaultTerminal, app: &mut App) -> io::Result<()> {
    while !app.quit {
        while let Ok(msg) = app.rx.try_recv() {
            app.on_msg(msg);
        }
        terminal.draw(|frame| draw(frame, app))?;
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => app.on_key(key),
                Event::Paste(text) => app.on_paste(&text),
                _ => {}
            }
        }
    }
    Ok(())
}

impl App {
    fn notice(&mut self, text: impl Into<String>, error: bool) {
        self.notice = Some((text.into(), error));
    }

    fn add_paths(&mut self, text: &str) {
        for raw in parse_dropped(text) {
            let path = PathBuf::from(raw.trim_matches('"'));
            if !path.exists() {
                self.notice(format!("路径不存在: {}", path.display()), true);
                continue;
            }
            if self.queue.iter().any(|p| p == &path) {
                continue;
            }
            self.queue.push(path);
            self.selected = self.queue.len() - 1;
            self.notice(format!("已加入，共 {} 项", self.queue.len()), false);
        }
    }

    fn on_paste(&mut self, text: &str) {
        if matches!(self.screen, Screen::Main) {
            self.add_paths(text);
        } else if matches!(self.screen, Screen::Config)
            && let Some(edit) = self.editing.as_mut()
        {
            edit.extend(text.trim().chars().filter(char::is_ascii_digit));
        }
    }

    fn on_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Log(line) => {
                self.logs.push(line);
                if self.logs.len() > 500 {
                    self.logs.drain(..100);
                }
            }
            Msg::Progress(progress) => self.progress = Some(progress),
            Msg::Confirm(text, reply) => self.screen = Screen::Confirm(text, reply),
            Msg::RunDone(engine, code, results) => {
                self.engine = Some(engine);
                self.screen = Screen::Main;
                self.progress = None;
                let done: Vec<String> = results
                    .iter()
                    .filter(|r| r.compress_ok)
                    .map(|r| r.path.clone())
                    .collect();
                self.queue
                    .retain(|p| !done.contains(&p.display().to_string()));
                self.selected = self.selected.min(self.queue.len().saturating_sub(1));
                if code == 0 {
                    self.notice(format!("完成：{} 项", results.len()), false);
                } else {
                    let reason = results
                        .iter()
                        .find_map(|r| r.error.clone())
                        .unwrap_or_else(|| "有项目失败或被跳过，详见日志".into());
                    self.notice(reason, true);
                }
            }
            Msg::PreviewDone(engine, path, result) => {
                self.engine = Some(engine);
                match result {
                    Ok(report) => {
                        let mut lines: Vec<String> = report
                            .items
                            .iter()
                            .map(|i| match i.kind {
                                MatchKind::Hash => format!("[将删] {}", item_label(i)),
                                MatchKind::NameOnly => {
                                    format!("[仅名字，默认保留] {}", item_label(i))
                                }
                            })
                            .collect();
                        if lines.is_empty() {
                            lines.push(
                                "没有找到广告。可把漏检文件用命令行 -AddSample 加入样本库。".into(),
                            );
                        } else {
                            lines.push("A 把「仅名字匹配」加入样本库，然后重新扫描。".into());
                        }
                        if report.incomplete {
                            lines.push("[警告] 扫描超时，结果不完整".into());
                        }
                        let title = format!(
                            " 预览 {}：扫描 {} 个文件，将删 {}，仅名字 {} ",
                            path.display(),
                            report.scanned,
                            report.count(MatchKind::Hash),
                            report.count(MatchKind::NameOnly)
                        );
                        self.preview = Some(PreviewState {
                            path,
                            items: report.items,
                        });
                        self.screen = Screen::Preview(title, lines);
                    }
                    Err(Cancelled) => {
                        self.screen = Screen::Main;
                        self.notice("预览已取消", true);
                    }
                }
            }
        }
    }

    fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            if matches!(self.screen, Screen::Confirm(..)) {
                self.cancel.cancel();
                if let Screen::Confirm(_, reply) =
                    std::mem::replace(&mut self.screen, Screen::Running)
                {
                    let _ = reply.send(false);
                }
                self.notice("运行已取消", true);
            } else if matches!(self.screen, Screen::Running) {
                self.cancel.cancel();
            } else {
                self.quit = true;
            }
            return;
        }
        // 先只判断当前是哪个界面，不持有 self.screen 的借用，分支里才能调用 &mut self 方法。
        if matches!(self.screen, Screen::Main) {
            self.on_main_key(key);
        } else if matches!(self.screen, Screen::Running) {
            if key.code == KeyCode::Esc {
                self.cancel.cancel();
                self.notice("正在取消…", true);
            }
        } else if matches!(self.screen, Screen::Confirm(..)) {
            let answer = match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => Some(true),
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => Some(false),
                _ => None,
            };
            if let Some(answer) = answer
                && let Screen::Confirm(_, reply) =
                    std::mem::replace(&mut self.screen, Screen::Running)
            {
                let _ = reply.send(answer);
            }
        } else if matches!(self.screen, Screen::Preview(..)) {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => {
                    self.preview = None;
                    self.screen = Screen::Main;
                }
                KeyCode::Char('a') | KeyCode::Char('A') => self.add_preview_samples(),
                _ => {}
            }
        } else {
            self.on_config_key(key);
        }
    }

    fn on_main_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char(c) => self.input.push(c),
            KeyCode::Backspace => {
                self.input.pop();
            }
            KeyCode::Enter => {
                if !self.input.trim().is_empty() {
                    let text = std::mem::take(&mut self.input);
                    self.add_paths(&text);
                } else if !self.queue.is_empty() {
                    self.start_run();
                } else {
                    self.notice("先输入或拖入路径", true);
                }
            }
            KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down => {
                if self.selected + 1 < self.queue.len() {
                    self.selected += 1;
                }
            }
            KeyCode::Delete => {
                if self.selected < self.queue.len() {
                    self.queue.remove(self.selected);
                    self.selected = self.selected.min(self.queue.len().saturating_sub(1));
                }
            }
            KeyCode::F(2) => self.start_preview(),
            KeyCode::F(3) => {
                self.config_cursor = 0;
                self.editing = None;
                self.screen = Screen::Config;
            }
            KeyCode::F(4) => {
                self.format = self.format.next();
                self.notice(format!("格式 {}", self.format.label()), false);
            }
            KeyCode::F(5) => {
                let outcome = self.engine.as_mut().map(|engine| {
                    engine.config.preset = engine.config.preset.next();
                    (engine.config.preset.label(), engine.save_config())
                });
                match outcome {
                    Some((label, Ok(()))) => self.notice(format!("预设 {label}"), false),
                    Some((_, Err(e))) => self.notice(format!("保存配置失败: {e}"), true),
                    None => {}
                }
            }
            KeyCode::Esc => {
                if self.input.is_empty() {
                    self.quit = true;
                } else {
                    self.input.clear();
                }
            }
            _ => {}
        }
    }

    fn start_run(&mut self) {
        let Some(mut engine) = self.engine.take() else {
            return;
        };
        let inputs = self.queue.clone();
        let options = Options {
            preview: false,
            clean: true,
            compress: true,
            force: false,
            format: self.format,
            preset: engine.config.preset,
            include_name_only: false,
            selected_rels: None,
        };
        self.cancel = CancelToken::new();
        let cancel = self.cancel.clone();
        let tx = self.tx.clone();
        self.logs.clear();
        self.progress = None;
        self.screen = Screen::Running;
        thread::spawn(move || {
            let sink = ChannelSink(tx.clone());
            let confirm_tx = tx.clone();
            let mut confirm = move |message: &str| -> bool {
                let (reply_tx, reply_rx) = mpsc::channel();
                if confirm_tx
                    .send(Msg::Confirm(message.to_string(), reply_tx))
                    .is_err()
                {
                    return false;
                }
                reply_rx.recv().unwrap_or(false)
            };
            let (code, results) = engine.run(&inputs, &options, &mut confirm, &sink, &cancel);
            let _ = tx.send(Msg::RunDone(engine, code, results));
        });
    }

    fn add_preview_samples(&mut self) {
        let Some(preview) = self.preview.as_ref() else {
            return;
        };
        let paths: Vec<PathBuf> = preview
            .items
            .iter()
            .filter(|item| item.kind == MatchKind::NameOnly)
            .map(|item| item.path.clone())
            .collect();
        if paths.is_empty() {
            self.notice("没有可加入样本库的「仅名字匹配」项", true);
            return;
        }
        let Some(engine) = self.engine.as_mut() else {
            return;
        };
        match engine.import_samples(&paths) {
            Ok(stats) => {
                self.notice(
                    format!("已加入样本库：新增 {}，跳过 {}", stats.added, stats.skipped),
                    false,
                );
                self.start_preview();
            }
            Err(e) => self.notice(format!("加入样本库失败: {e}"), true),
        }
    }

    fn start_preview(&mut self) {
        let Some(path) = self
            .preview
            .as_ref()
            .map(|preview| preview.path.clone())
            .or_else(|| self.queue.get(self.selected).cloned())
        else {
            self.notice("队列为空", true);
            return;
        };
        let Some(mut engine) = self.engine.take() else {
            return;
        };
        self.cancel = CancelToken::new();
        let cancel = self.cancel.clone();
        let tx = self.tx.clone();
        self.screen = Screen::Running;
        self.logs = vec![format!("正在扫描 {} …", path.display())];
        thread::spawn(move || {
            let result = engine.preview(&path, &cancel);
            let _ = tx.send(Msg::PreviewDone(engine, path, result));
        });
    }

    fn config_value(&self, index: usize) -> String {
        let Some(engine) = self.engine.as_ref() else {
            return String::new();
        };
        let c = &engine.config;
        match index {
            0 => c.volume_size_mb.to_string(),
            1 => c.ad_confirm_threshold.to_string(),
            2 => c.ad_scan_timeout_sec.to_string(),
            3 => c.compress_threads.to_string(),
            4 => c.hash_max_file_mb.to_string(),
            5 => {
                if c.use_recycle_bin {
                    "是".into()
                } else {
                    "否".into()
                }
            }
            _ => c.preset.label().into(),
        }
    }

    fn on_config_key(&mut self, key: KeyEvent) {
        if self.editing.is_some() {
            match key.code {
                KeyCode::Char(c) if c.is_ascii_digit() => {
                    if let Some(edit) = self.editing.as_mut() {
                        edit.push(c);
                    }
                }
                KeyCode::Backspace => {
                    if let Some(edit) = self.editing.as_mut() {
                        edit.pop();
                    }
                }
                KeyCode::Esc => self.editing = None,
                KeyCode::Enter => {
                    let text = self.editing.take().unwrap_or_default();
                    self.apply_numeric(&text);
                }
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Up => self.config_cursor = self.config_cursor.saturating_sub(1),
            KeyCode::Down => {
                self.config_cursor = (self.config_cursor + 1).min(CONFIG_FIELDS.len() - 1)
            }
            KeyCode::Esc => self.screen = Screen::Main,
            KeyCode::Enter | KeyCode::Char(' ') => match self.config_cursor {
                5 | 6 => {
                    if let Some(engine) = self.engine.as_mut() {
                        if self.config_cursor == 5 {
                            engine.config.use_recycle_bin = !engine.config.use_recycle_bin;
                        } else {
                            engine.config.preset = engine.config.preset.next();
                        }
                    }
                    self.save_config();
                }
                _ => self.editing = Some(String::new()),
            },
            _ => {}
        }
    }

    fn apply_numeric(&mut self, text: &str) {
        let Ok(value) = text.parse::<i32>() else {
            self.notice("请输入整数", true);
            return;
        };
        let (min, max) = match self.config_cursor {
            0 => (1, 100_000),
            1 => (0, 1_000_000),
            2 => (1, 86_400),
            3 => (0, 256),
            _ => (0, 100_000),
        };
        if !(min..=max).contains(&value) {
            self.notice(format!("需要 {min} 到 {max} 的整数"), true);
            return;
        }
        if let Some(engine) = self.engine.as_mut() {
            let c = &mut engine.config;
            match self.config_cursor {
                0 => c.volume_size_mb = value,
                1 => c.ad_confirm_threshold = value,
                2 => c.ad_scan_timeout_sec = value,
                3 => c.compress_threads = value,
                _ => c.hash_max_file_mb = value,
            }
        }
        self.save_config();
    }

    fn save_config(&mut self) {
        let result = self.engine.as_ref().map(|e| e.save_config());
        match result {
            Some(Ok(())) => self.notice("已保存压缩配置", false),
            Some(Err(e)) => self.notice(format!("保存配置失败: {e}"), true),
            None => {}
        }
    }
}

fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let banner_height: u16 = if area.height >= 34 {
        16
    } else if area.height >= 26 {
        8
    } else {
        0
    };
    let [top, body, input, status] = Layout::vertical([
        Constraint::Length(banner_height),
        Constraint::Min(5),
        Constraint::Length(3),
        Constraint::Length(1),
    ])
    .areas(area);
    if banner_height > 0 {
        draw_banner(frame, top, if banner_height == 16 { 1 } else { 2 }, app);
    }
    match &app.screen {
        Screen::Main => draw_queue(frame, body, app),
        Screen::Running | Screen::Confirm(..) => draw_running(frame, body, app),
        Screen::Preview(title, lines) => {
            let items: Vec<ListItem> = lines.iter().map(|l| ListItem::new(l.as_str())).collect();
            frame.render_widget(
                List::new(items).block(Block::bordered().title(title.as_str())),
                body,
            );
        }
        Screen::Config => draw_config(frame, body, app),
    }
    let input_title = " 路径：拖入或输入后 Enter 加入；队列非空时空输入 Enter 开始 ";
    frame.render_widget(
        Paragraph::new(format!("{}▏", app.input)).block(Block::bordered().title(input_title)),
        input,
    );
    let preset = app
        .engine
        .as_ref()
        .map(|e| e.config.preset.label())
        .unwrap_or("…");
    let status_line = match &app.notice {
        Some((text, true)) => Line::from(Span::styled(
            text.as_str(),
            Style::default().fg(Color::LightRed),
        )),
        Some((text, false)) => Line::from(Span::styled(
            text.as_str(),
            Style::default().fg(Color::LightGreen),
        )),
        None => Line::from(format!(
            "Enter 开始  F2 预览  F3 设置  F4 格式:{}  F5 预设:{preset}  Del 移除  Esc 退出",
            app.format.label()
        )),
    };
    frame.render_widget(Paragraph::new(status_line), status);
    if let Screen::Confirm(text, _) = &app.screen {
        let popup = centered(area, 50, 7);
        frame.render_widget(Clear, popup);
        frame.render_widget(
            Paragraph::new(format!("{text}\n\nY 删除    N 跳过"))
                .wrap(Wrap { trim: true })
                .block(Block::bordered().title(" 确认删除 ")),
            popup,
        );
    }
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn draw_banner(frame: &mut Frame, area: Rect, stride: usize, app: &App) {
    let [left, right] = Layout::horizontal([
        Constraint::Length(banner::COLUMNS as u16 + 2),
        Constraint::Min(10),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(banner::lines(stride)), left);
    let (seven_zip, data) = match app.engine.as_ref() {
        Some(e) => (
            e.seven_zip
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "未找到（只能用 tar.zst）".into()),
            e.paths.data_root.display().to_string(),
        ),
        None => ("…".into(), "…".into()),
    };
    let text = vec![
        Line::from(""),
        Line::from(Span::styled(
            "PLCPak",
            Style::default()
                .fg(Color::Rgb(110, 225, 220))
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            tui_display_name(),
            Style::default().fg(Color::Rgb(210, 228, 236)),
        )),
        Line::from(Span::styled(
            "快速处理 · 去广告 · 压缩",
            Style::default().fg(Color::Rgb(168, 184, 196)),
        )),
        Line::from(""),
        Line::from(format!("7z: {seven_zip}")),
        Line::from(format!("数据: {data}")),
    ];
    frame.render_widget(Paragraph::new(text), right);
}

fn draw_queue(frame: &mut Frame, area: Rect, app: &App) {
    let items: Vec<ListItem> = if app.queue.is_empty() {
        vec![ListItem::new(
            "队列为空。把文件夹拖进窗口，或在下方输入路径。",
        )]
    } else {
        app.queue
            .iter()
            .map(|p| ListItem::new(p.display().to_string()))
            .collect()
    };
    let mut state =
        ListState::default().with_selected((!app.queue.is_empty()).then_some(app.selected));
    let list = List::new(items)
        .block(Block::bordered().title(format!(" 队列（{}） ", app.queue.len())))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("› ");
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_running(frame: &mut Frame, area: Rect, app: &App) {
    let [logs, gauge] = Layout::vertical([Constraint::Min(3), Constraint::Length(3)]).areas(area);
    let visible = logs.height.saturating_sub(2) as usize;
    let start = app.logs.len().saturating_sub(visible);
    let items: Vec<ListItem> = app.logs[start..]
        .iter()
        .map(|l| ListItem::new(l.as_str()))
        .collect();
    frame.render_widget(
        List::new(items).block(Block::bordered().title(" 处理中（Esc 取消） ")),
        logs,
    );
    let (ratio, label) = match app.progress {
        Some(p) => (f64::from(p.percent) / 100.0, p.summary()),
        None => (0.0, "准备中…".to_string()),
    };
    frame.render_widget(
        Gauge::default()
            .block(Block::bordered())
            .gauge_style(Style::default().fg(Color::Rgb(110, 225, 220)))
            .ratio(ratio)
            .label(label),
        gauge,
    );
}

fn draw_config(frame: &mut Frame, area: Rect, app: &App) {
    let items: Vec<ListItem> = CONFIG_FIELDS
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let value = match (&app.editing, i == app.config_cursor) {
                (Some(edit), true) => format!("{edit}▏"),
                _ => app.config_value(i),
            };
            ListItem::new(format!("{name:<20} {value}"))
        })
        .collect();
    let mut state = ListState::default().with_selected(Some(app.config_cursor));
    let list = List::new(items)
        .block(Block::bordered().title(" 压缩配置：↑↓ 选择，Enter 修改/切换，Esc 返回 "))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("› ");
    frame.render_stateful_widget(list, area, &mut state);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> App {
        let (tx, rx) = mpsc::channel();
        App {
            engine: None,
            queue: Vec::new(),
            selected: 0,
            input: String::new(),
            format: Format::SevenZ,
            notice: None,
            screen: Screen::Main,
            logs: Vec::new(),
            progress: None,
            cancel: CancelToken::new(),
            tx,
            rx,
            config_cursor: 0,
            editing: None,
            preview: None,
            quit: false,
        }
    }

    #[test]
    fn ctrl_c_on_confirm_unblocks_worker_without_deleting() {
        let mut app = test_app();
        let (reply_tx, reply_rx) = mpsc::channel();
        app.screen = Screen::Confirm("匹配 1 项，输入 Y 确认删除".into(), reply_tx);

        app.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));

        assert!(app.cancel.is_cancelled());
        assert_eq!(reply_rx.try_recv(), Ok(false));
        assert!(matches!(app.screen, Screen::Running));
        let notice = app.notice.as_ref().expect("cancelled notice");
        assert!(notice.0.contains("取消"));
        assert!(notice.1);
    }

    #[test]
    fn preview_a_without_name_only_items_does_not_import() {
        let mut app = test_app();
        app.preview = Some(PreviewState {
            path: PathBuf::from("game"),
            items: Vec::new(),
        });
        app.screen = Screen::Preview("预览".into(), vec!["没有找到广告。".into()]);
        app.on_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        let notice = app.notice.as_ref().expect("notice");
        assert!(notice.0.contains("仅名字匹配"));
        assert!(notice.1);
        assert!(matches!(app.screen, Screen::Preview(..)));
    }
}
